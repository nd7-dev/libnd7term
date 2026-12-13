//! OSC (Operating System Command) parser with bounded memory caps.
//!
//! Translated from Ghostty's `src/terminal/osc.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::color::Rgb;

/// Inline buffer cap for standard OSC sequences (matches Ghostty `osc.zig::MAX_BUF`).
pub const MAX_BUF: usize = 2048;

/// Hard upper bound for allocating OSC payloads such as OSC 52 clipboard writes
/// (matches Ghostty `osc.zig::MAX_ALLOCATING_BUF`).
pub const MAX_ALLOCATING_BUF: usize = 8 * 1024 * 1024;

/// How an OSC sequence was terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminator {
    /// Terminated by ST (`ESC \` or `0x9C`).
    St,
    /// Terminated by BEL (`0x07`).
    Bel,
}

impl Terminator {
    #[inline]
    pub const fn from_byte(byte: u8) -> Self {
        if byte == 0x07 { Self::Bel } else { Self::St }
    }

    #[inline]
    pub const fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Bel => b"\x07",
            Self::St => b"\x1b\\",
        }
    }
}

/// Target of an OSC 4/5/10..19/104/105/110..119 color operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTarget {
    Palette(u8),
    /// Dynamic color code `10..=19` (10 = fg, 11 = bg, 12 = cursor, ...).
    Dynamic(u8),
    /// XTerm special color `0..=4` (bold/underline/blink/reverse/italic).
    Special(u8),
}

/// Individual request inside an OSC color operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRequest {
    Set(ColorTarget, Rgb),
    Reset(ColorTarget),
    Query(ColorTarget),
    ResetPalette,
    ResetSpecial,
}

/// ConEmu / OSC 9;4 progress report state (matches `GhosttyTerminalProgressState`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    Remove = 0,
    Set = 1,
    Error = 2,
    Indeterminate = 3,
    Pause = 4,
}

/// Parsed OSC command produced by `OscParser::end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscCommand {
    /// OSC 0 or OSC 2: set window title (raw bytes; embedder/terminal decides UTF-8 policy).
    ChangeWindowTitle(Vec<u8>),
    /// OSC 1: set window icon name.
    ChangeWindowIcon(Vec<u8>),
    /// OSC 4/5/10..19/104/105/110..119: color query/set/reset operations.
    ColorOperation {
        requests: Vec<ColorRequest>,
        terminator: Terminator,
    },
    /// OSC 7: report current working directory.
    ReportPwd(Vec<u8>),
    /// OSC 8: start hyperlink (`id` optional, `uri` non-empty).
    HyperlinkStart { id: Option<Vec<u8>>, uri: Vec<u8> },
    /// OSC 8 with empty URI: end active hyperlink.
    HyperlinkEnd,
    /// OSC 22: mouse cursor shape name.
    MouseShape(Vec<u8>),
    /// OSC 52: clipboard read (`"?"`) or base64 write payload.
    ClipboardContents {
        kind: u8,
        data: Vec<u8>,
        terminator: Terminator,
    },
    /// OSC 5522: Kitty clipboard protocol.
    KittyClipboard {
        metadata: Vec<u8>,
        payload: Option<Vec<u8>>,
        terminator: Terminator,
    },
    /// OSC 133: semantic prompt command payload (parsed further in T4).
    SemanticPrompt(Vec<u8>),
    /// OSC 9 or OSC 777: desktop notification.
    ShowDesktopNotification { title: Vec<u8>, body: Vec<u8> },
    /// OSC 9;4: progress report (`state`, optional `0..=100` percentage).
    ProgressReport {
        state: ProgressState,
        progress: Option<u8>,
    },
    /// OSC 7501: program status protocol payload.
    ProgramStatus {
        payload: Vec<u8>,
        terminator: Terminator,
    },
    /// Unknown OSC sequence captured when `unknown_max_bytes > 0`.
    Unknown {
        content: Vec<u8>,
        truncated: bool,
        terminator: Terminator,
    },
}

/// Stateful, bounded-memory OSC parser matching Ghostty's `osc.Parser` contract.
#[derive(Debug, Clone)]
pub struct OscParser {
    unknown_max_bytes: usize,
    buf: Vec<u8>,
    overflowed: bool,
    /// Cached command storage for C ABI callers returning borrowed `GhosttyOscCommand`.
    last_command: Option<OscCommand>,
}

impl Default for OscParser {
    fn default() -> Self {
        Self::new()
    }
}

impl OscParser {
    /// Create a new OSC parser with unknown-sequence capture disabled (`unknown_max_bytes = 0`).
    pub fn new() -> Self {
        Self {
            unknown_max_bytes: 0,
            buf: Vec::new(),
            overflowed: false,
            last_command: None,
        }
    }

    /// Configure the maximum number of raw bytes captured for unrecognized OSC sequences.
    /// Setting `0` disables unknown capture (the default).
    pub fn set_unknown_max_bytes(&mut self, max_bytes: usize) {
        self.unknown_max_bytes = max_bytes;
    }

    /// Current unknown-OSC capture byte cap (`0` = disabled).
    pub fn unknown_max_bytes(&self) -> usize {
        self.unknown_max_bytes
    }

    /// Reset parser state to accept a new OSC sequence.
    pub fn reset(&mut self) {
        self.buf.clear();
        self.overflowed = false;
        self.last_command = None;
    }

    /// Effective cap for the OSC number currently being accumulated.
    #[inline]
    fn current_cap(&self) -> usize {
        // OSC 52, 1337, 5522, and 7501 payloads may allocate up to MAX_ALLOCATING_BUF (8 MiB).
        if self.buf.starts_with(b"52;")
            || self.buf.starts_with(b"1337;")
            || self.buf.starts_with(b"5522;")
            || self.buf.starts_with(b"7501;")
        {
            MAX_ALLOCATING_BUF
        } else {
            MAX_BUF.max(self.unknown_max_bytes)
        }
    }

    /// Feed a single byte into the OSC parser.
    #[inline]
    pub fn next(&mut self, byte: u8) {
        if self.overflowed {
            return;
        }
        let cap = self.current_cap();
        if self.buf.len() < cap {
            self.buf.push(byte);
        } else {
            self.overflowed = true;
        }
    }

    /// Feed a slice of bytes into the OSC parser.
    pub fn next_slice(&mut self, bytes: &[u8]) {
        if self.overflowed || bytes.is_empty() {
            return;
        }
        // Check header bytes first so allocating prefixes (`52;`, `5522;`, `7501;`)
        // unlock MAX_ALLOCATING_BUF before bulk copy.
        let mut idx = 0usize;
        while idx < bytes.len() && self.buf.len() < 5 {
            self.next(bytes[idx]);
            idx += 1;
        }
        if self.overflowed || idx >= bytes.len() {
            return;
        }
        let cap = self.current_cap();
        let avail = cap.saturating_sub(self.buf.len());
        let rest = &bytes[idx..];
        if rest.len() <= avail {
            self.buf.extend_from_slice(rest);
        } else {
            self.buf.extend_from_slice(&rest[..avail]);
            self.overflowed = true;
        }
    }

    /// Finish the current OSC sequence with the terminating byte (`0x07` for BEL, else ST)
    /// and return the parsed `OscCommand`, if valid.
    pub fn end(&mut self, terminator_byte: u8) -> Option<&OscCommand> {
        if terminator_byte == 0x18 || terminator_byte == 0x1A {
            self.last_command = None;
            return None;
        }
        let terminator = Terminator::from_byte(terminator_byte);
        let cmd = self.parse_buffer(terminator);
        self.last_command = cmd;
        self.last_command.as_ref()
    }

    fn parse_buffer(&self, terminator: Terminator) -> Option<OscCommand> {
        if self.buf.is_empty() {
            return None;
        }

        // Split leading decimal OSC command number before first `;`.
        let semi = self.buf.iter().position(|&b| b == b';');
        let (num_bytes, payload) = match semi {
            Some(pos) => (&self.buf[..pos], &self.buf[pos + 1..]),
            None => (&self.buf[..], &[][..]),
        };

        let num = parse_u32_ascii(num_bytes);
        match num {
            Some(0) | Some(2) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ChangeWindowTitle(payload.to_vec()))
                }
            }
            Some(1) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ChangeWindowIcon(payload.to_vec()))
                }
            }
            Some(op @ (4 | 5 | 10..=19)) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ColorOperation {
                        requests: parse_color_op(op, payload),
                        terminator,
                    })
                }
            }
            Some(op @ (104 | 105 | 110..=119)) => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ColorOperation {
                        requests: parse_color_op(op, payload),
                        terminator,
                    })
                }
            }
            Some(7) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ReportPwd(payload.to_vec()))
                }
            }
            Some(8) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    parse_osc_8(payload)
                }
            }
            Some(9) if semi.is_some() => {
                if self.overflowed {
                    return None;
                }
                if let Some(rest) = payload.strip_prefix(b"4;") {
                    parse_osc_9_4(rest)
                } else if payload.starts_with(b"1;")
                    || payload.starts_with(b"2;")
                    || payload.starts_with(b"3;")
                    || payload == b"5"
                {
                    self.capture_unknown(terminator)
                } else {
                    Some(OscCommand::ShowDesktopNotification {
                        title: Vec::new(),
                        body: payload.to_vec(),
                    })
                }
            }
            Some(22) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::MouseShape(payload.to_vec()))
                }
            }
            Some(52) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    parse_osc_52(payload, terminator)
                }
            }
            Some(133) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::SemanticPrompt(payload.to_vec()))
                }
            }
            Some(1337) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    parse_osc_1337(payload, terminator)
                }
            }
            Some(777) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    parse_osc_777(payload)
                }
            }
            Some(5522) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(parse_osc_5522(payload, terminator))
                }
            }
            Some(7501) if semi.is_some() => {
                if self.overflowed {
                    None
                } else {
                    Some(OscCommand::ProgramStatus {
                        payload: payload.to_vec(),
                        terminator,
                    })
                }
            }
            _ => self.capture_unknown(terminator),
        }
    }

    fn capture_unknown(&self, terminator: Terminator) -> Option<OscCommand> {
        if self.unknown_max_bytes == 0 {
            return None;
        }
        let truncated = self.overflowed || self.buf.len() > self.unknown_max_bytes;
        let len = self.buf.len().min(self.unknown_max_bytes);
        Some(OscCommand::Unknown {
            content: self.buf[..len].to_vec(),
            truncated,
            terminator,
        })
    }
}

fn parse_u32_ascii(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(u32::from(b - b'0'))?;
    }
    Some(acc)
}

fn parse_osc_8(payload: &[u8]) -> Option<OscCommand> {
    let semi = payload.iter().position(|&b| b == b';')?;
    let params = &payload[..semi];
    let uri = &payload[semi + 1..];
    if uri.is_empty() {
        return Some(OscCommand::HyperlinkEnd);
    }
    let mut id = None;
    for kv in params.split(|&b| b == b':') {
        if let Some(val) = kv.strip_prefix(b"id=")
            && !val.is_empty()
        {
            id = Some(val.to_vec());
        }
    }
    Some(OscCommand::HyperlinkStart {
        id,
        uri: uri.to_vec(),
    })
}

fn parse_osc_52(payload: &[u8], terminator: Terminator) -> Option<OscCommand> {
    let semi = payload.iter().position(|&b| b == b';')?;
    let kind_bytes = &payload[..semi];
    if kind_bytes.len() > 1 {
        return None;
    }
    let data = &payload[semi + 1..];
    // Ghostty uses first byte of selection kind (defaulting to b'c' when empty).
    let kind = kind_bytes.first().copied().unwrap_or(b'c');
    Some(OscCommand::ClipboardContents {
        kind,
        data: data.to_vec(),
        terminator,
    })
}

fn parse_osc_1337(payload: &[u8], terminator: Terminator) -> Option<OscCommand> {
    let eq = payload.iter().position(|&b| b == b'=')?;
    let key = &payload[..eq];
    let val = &payload[eq + 1..];
    if key.eq_ignore_ascii_case(b"Copy") {
        // Must be prefixed by ':' and have non-empty, non-'?' base64 payload.
        let rest = val.strip_prefix(b":")?;
        if rest.is_empty() || rest == b"?" {
            return None;
        }
        Some(OscCommand::ClipboardContents {
            kind: b'c',
            data: rest.to_vec(),
            terminator,
        })
    } else if key.eq_ignore_ascii_case(b"CurrentDir") {
        if val.is_empty() {
            return None;
        }
        Some(OscCommand::ReportPwd(val.to_vec()))
    } else {
        None
    }
}

fn parse_osc_5522(payload: &[u8], terminator: Terminator) -> OscCommand {
    match payload.iter().position(|&b| b == b';') {
        Some(pos) => OscCommand::KittyClipboard {
            metadata: payload[..pos].to_vec(),
            payload: Some(payload[pos + 1..].to_vec()),
            terminator,
        },
        None => OscCommand::KittyClipboard {
            metadata: payload.to_vec(),
            payload: None,
            terminator,
        },
    }
}

fn parse_osc_9_4(rest: &[u8]) -> Option<OscCommand> {
    let mut parts = rest.split(|&b| b == b';');
    let state_bytes = parts.next()?;
    let state = match state_bytes {
        b"0" => ProgressState::Remove,
        b"1" => ProgressState::Set,
        b"2" => ProgressState::Error,
        b"3" => ProgressState::Indeterminate,
        b"4" => ProgressState::Pause,
        _ => return None,
    };
    let progress = match state {
        ProgressState::Remove | ProgressState::Indeterminate => None,
        ProgressState::Set | ProgressState::Error | ProgressState::Pause => {
            if let Some(p_bytes) = parts.next() {
                if p_bytes.is_empty() {
                    None
                } else {
                    let v = parse_u32_ascii(p_bytes)?;
                    Some(v.min(100) as u8)
                }
            } else {
                None
            }
        }
    };
    Some(OscCommand::ProgressReport { state, progress })
}

/// Standard base64 decoder (RFC 4648, tolerates missing trailing `=` padding).
pub fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let trimmed = input
        .strip_suffix(b"==")
        .or_else(|| input.strip_suffix(b"="))
        .unwrap_or(input);
    if trimmed.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((trimmed.len() / 4) * 3 + 2);
    let mut i = 0;
    while i + 4 <= trimmed.len() {
        let a = val(trimmed[i])?;
        let b = val(trimmed[i + 1])?;
        let c = val(trimmed[i + 2])?;
        let d = val(trimmed[i + 3])?;
        out.push((a << 2) | (b >> 4));
        out.push((b << 4) | (c >> 2));
        out.push((c << 6) | d);
        i += 4;
    }
    match trimmed.len() - i {
        0 => {}
        2 => {
            let a = val(trimmed[i])?;
            let b = val(trimmed[i + 1])?;
            out.push((a << 2) | (b >> 4));
        }
        3 => {
            let a = val(trimmed[i])?;
            let b = val(trimmed[i + 1])?;
            let c = val(trimmed[i + 2])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        }
        _ => return None,
    }
    Some(out)
}

/// Standard base64 encoder (RFC 4648 with `=` padding).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n =
            (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8) | u32::from(input[i + 2]);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    match input.len() - i {
        1 => {
            let n = u32::from(input[i]) << 16;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8);
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn parse_osc_777(payload: &[u8]) -> Option<OscCommand> {
    let rest = payload.strip_prefix(b"notify;")?;
    let semi = rest.iter().position(|&b| b == b';')?;
    Some(OscCommand::ShowDesktopNotification {
        title: rest[..semi].to_vec(),
        body: rest[semi + 1..].to_vec(),
    })
}

fn parse_color_op(op: u32, payload: &[u8]) -> Vec<ColorRequest> {
    // Match Zig `std.mem.tokenizeScalar(u8, buf, ';')` (skips empty tokens).
    let mut tokens = payload.split(|&b| b == b';').filter(|s| !s.is_empty());
    let mut out = Vec::new();
    match op {
        4 | 5 => {
            while let (Some(c_str), Some(spec_str)) = (tokens.next(), tokens.next()) {
                let Some(color) = parse_u32_ascii(c_str) else {
                    break;
                };
                let target = if op == 5 {
                    if color <= 4 {
                        ColorTarget::Special(color as u8)
                    } else {
                        break;
                    }
                } else if color <= 255 {
                    ColorTarget::Palette(color as u8)
                } else if color <= 260 {
                    ColorTarget::Special((color - 256) as u8)
                } else {
                    break;
                };
                if spec_str == b"?" {
                    out.push(ColorRequest::Query(target));
                } else if let Some(rgb) = Rgb::parse(spec_str) {
                    out.push(ColorRequest::Set(target, rgb));
                } else {
                    break;
                }
            }
        }
        104 | 105 => {
            for c_str in tokens {
                let Some(color) = parse_u32_ascii(c_str) else {
                    continue;
                };
                let target = if op == 105 {
                    if color <= 4 {
                        ColorTarget::Special(color as u8)
                    } else {
                        continue;
                    }
                } else if color <= 255 {
                    ColorTarget::Palette(color as u8)
                } else if color <= 260 {
                    ColorTarget::Special((color - 256) as u8)
                } else {
                    continue;
                };
                out.push(ColorRequest::Reset(target));
            }
            if out.is_empty() {
                out.push(if op == 104 {
                    ColorRequest::ResetPalette
                } else {
                    ColorRequest::ResetSpecial
                });
            }
        }
        10..=19 => {
            for (dyn_code, spec_str) in (op as u8..=19).zip(tokens) {
                if spec_str == b"?" {
                    out.push(ColorRequest::Query(ColorTarget::Dynamic(dyn_code)));
                } else if let Some(rgb) = Rgb::parse(spec_str) {
                    out.push(ColorRequest::Set(ColorTarget::Dynamic(dyn_code), rgb));
                } else {
                    break;
                }
            }
        }
        110..=119 if tokens.next().is_none() => {
            out.push(ColorRequest::Reset(ColorTarget::Dynamic((op - 100) as u8)));
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_window_title_and_unknown_capture() {
        let mut p = OscParser::new();
        p.next_slice(b"0;hello");
        assert_eq!(
            p.end(0x07),
            Some(&OscCommand::ChangeWindowTitle(b"hello".to_vec()))
        );

        p.reset();
        p.next_slice(b"7400;payload");
        assert_eq!(p.end(0x07), None);

        p.set_unknown_max_bytes(8);
        p.reset();
        p.next_slice(b"7400;payload");
        assert_eq!(
            p.end(0x07),
            Some(&OscCommand::Unknown {
                content: b"7400;pay".to_vec(),
                truncated: true,
                terminator: Terminator::Bel,
            })
        );
    }

    #[test]
    fn parses_osc_52_large_payload() {
        let mut p = OscParser::new();
        p.next_slice(b"52;c;");
        let chunk = vec![b'A'; 4096];
        p.next_slice(&chunk);
        match p.end(0x1b) {
            Some(OscCommand::ClipboardContents {
                kind,
                data,
                terminator,
            }) => {
                assert_eq!(*kind, b'c');
                assert_eq!(data.len(), 4096);
                assert_eq!(*terminator, Terminator::St);
            }
            other => panic!("unexpected OSC 52 result: {other:?}"),
        }
    }
}
