//! Terminal paste safety checks and bracketed/unbracketed paste encoding.
//!
//! Translated from Ghostty's `src/input/paste.zig` and `src/terminal/paste.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

/// Bracketed paste (DEC mode 2004) start sequence.
pub const BRACKETED_PREFIX: &[u8] = b"\x1b[200~";
/// Bracketed paste (DEC mode 2004) end sequence.
pub const BRACKETED_SUFFIX: &[u8] = b"\x1b[201~";
/// Maximum framing overhead added around pasted bytes.
pub const MAX_FRAME_SIZE: usize = BRACKETED_PREFIX.len() + BRACKETED_SUFFIX.len();

/// Length of a Kitty paste-event one-time password.
pub const KITTY_OTP_LEN: usize = 22;
/// Kitty paste-event OTP alphabet (unambiguous alphanumeric characters).
pub const KITTY_OTP_ALPHABET: &[u8; 57] =
    b"23456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";
/// Maximum MIME types reported in a Kitty paste event targets listing.
pub const KITTY_MAX_LISTING_MIMES: usize = 16;

/// Bytes always replaced with ASCII space during paste encoding (xterm behavior).
const STRIP_BYTES: &[u8] = &[
    0x00, // NUL
    0x08, // BS
    0x05, // ENQ
    0x04, // EOT
    0x1B, // ESC
    0x7F, // DEL
    0x03, // VINTR
    0x1C, // VQUIT
    0x15, // VKILL
    0x1A, // VSUSP
    0x11, // VSTART
    0x13, // VSTOP
    0x17, // VWERASE
    0x16, // VLNEXT
    0x12, // VREPRINT
    0x0F, // VDISCARD
];

/// Options controlling paste safety and encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PasteOptions {
    /// True if DEC mode 2004 (bracketed paste) is active.
    pub bracketed: bool,
}

#[inline]
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Conservative paste safety check (independent of terminal state).
/// Returns `false` if `data` contains `\n`, `\r`, or `\x1b[201~`.
#[inline]
pub fn is_safe(data: &[u8]) -> bool {
    !data.iter().any(|&b| b == b'\r' || b == b'\n') && !contains_subslice(data, BRACKETED_SUFFIX)
}

/// Terminal-state-aware paste safety check.
/// - Bracketed (mode 2004 on): unsafe only if `data` contains `\x1b[201~`.
/// - Unbracketed: same conservative rule as [`is_safe`].
#[inline]
pub fn is_safe_with(data: &[u8], opts: PasteOptions) -> bool {
    if opts.bracketed {
        !contains_subslice(data, BRACKETED_SUFFIX)
    } else {
        is_safe(data)
    }
}

/// Sanitize paste bytes in place: replace xterm unsafe control bytes with `' '`,
/// and when `!opts.bracketed`, replace `'\n'` with `'\r'`.
pub fn sanitize_in_place(data: &mut [u8], opts: PasteOptions) {
    for byte in data.iter_mut() {
        if STRIP_BYTES.contains(byte) {
            *byte = b' ';
        } else if !opts.bracketed && *byte == b'\n' {
            *byte = b'\r';
        }
    }
}

/// Encode `data` (modifying it in place) and return the 3 `[prefix, body, suffix]` slices.
pub fn encode_in_place(data: &mut [u8], opts: PasteOptions) -> [&[u8]; 3] {
    sanitize_in_place(data, opts);
    if opts.bracketed {
        [BRACKETED_PREFIX, data, BRACKETED_SUFFIX]
    } else {
        [b"", data, b""]
    }
}

/// Encode `data` into `out` (appending prefix, sanitized bytes, and suffix).
pub fn encode_into(data: &[u8], opts: PasteOptions, out: &mut Vec<u8>) {
    let extra = if opts.bracketed { MAX_FRAME_SIZE } else { 0 };
    out.reserve(data.len() + extra);
    if opts.bracketed {
        out.extend_from_slice(BRACKETED_PREFIX);
    }
    let start = out.len();
    out.extend_from_slice(data);
    sanitize_in_place(&mut out[start..], opts);
    if opts.bracketed {
        out.extend_from_slice(BRACKETED_SUFFIX);
    }
}

/// Derive a 22-byte Kitty paste-event OTP from caller-supplied random bytes
/// using rejection sampling (matching Ghostty `clipboard_grants.zig::generateOtp`).
/// Returns `None` if `random` did not contain enough unbiased bytes.
pub fn otp_from_random(random: &[u8]) -> Option<[u8; KITTY_OTP_LEN]> {
    let limit = (256usize / KITTY_OTP_ALPHABET.len()) * KITTY_OTP_ALPHABET.len();
    let mut out = [0u8; KITTY_OTP_LEN];
    let mut len = 0usize;
    for &b in random {
        if usize::from(b) >= limit {
            continue;
        }
        out[len] = KITTY_OTP_ALPHABET[usize::from(b) % KITTY_OTP_ALPHABET.len()];
        len += 1;
        if len == KITTY_OTP_LEN {
            return Some(out);
        }
    }
    None
}
