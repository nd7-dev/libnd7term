//! UTF-8 decoding VT stream with a safe-Rust printable-ASCII fast path.
//!
//! Translated from Ghostty's `src/terminal/UTF8Decoder.zig` and
//! `src/terminal/stream.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! The UTF-8 DFA tables are based on Bjoern Hoehrmann's MIT-licensed decoder
//! (`http://bjoern.hoehrmann.de/utf-8/decoder/dfa`). See `THIRD_PARTY_NOTICES`.

use std::io;

use crate::parser::{Csi, Dcs, Esc, Parser, ParserSink, State};
use crate::stream_continuation::{Pending, Tracker};

#[rustfmt::skip]
const CHAR_CLASSES: [u8; 256] = [
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,  0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,  0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,  0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,  0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,  9,9,9,9,9,9,9,9,9,9,9,9,9,9,9,9,
    7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,  7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,
    8,8,2,2,2,2,2,2,2,2,2,2,2,2,2,2,  2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
   10,3,3,3,3,3,3,3,3,3,3,3,3,4,3,3, 11,6,6,6,5,8,8,8,8,8,8,8,8,8,8,8,
];

#[rustfmt::skip]
const TRANSITIONS: [u8; 108] = [
    0,12,24,36,60,96,84,12,12,12,48,72, 12,12,12,12,12,12,12,12,12,12,12,12,
   12, 0,12,12,12,12,12, 0,12, 0,12,12, 12,24,12,12,12,12,12,24,12,24,12,12,
   12,12,12,12,12,12,12,24,12,12,12,12, 12,24,12,12,12,12,12,12,12,24,12,12,
   12,12,12,12,12,12,12,36,12,36,12,12, 12,36,12,12,12,12,12,36,12,36,12,12,
   12,36,12,12,12,12,12,12,12,12,12,12,
];

const ACCEPT_STATE: u8 = 0;
const REJECT_STATE: u8 = 12;

/// Non-allocating, error-replacing UTF-8 DFA decoder matching Ghostty's `UTF8Decoder`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Utf8Decoder {
    acc: u32,
    state: u8,
}

impl Utf8Decoder {
    /// Create a fresh decoder in the accept state.
    pub const fn new() -> Self {
        Self {
            acc: 0,
            state: ACCEPT_STATE,
        }
    }

    /// Returns true if no multi-byte UTF-8 sequence is currently in progress.
    #[inline]
    pub const fn is_ground(&self) -> bool {
        self.state == ACCEPT_STATE
    }

    /// Raw internal DFA state byte (`0` = ground / accept).
    #[inline]
    pub const fn state_raw(&self) -> u8 {
        self.state
    }

    /// Feed one byte, returning `(Option<char>, consumed)`.
    ///
    /// When `consumed == false`, an in-progress multi-byte sequence was aborted
    /// by `byte`; `U+FFFD` is emitted and the caller must feed `byte` again.
    #[inline]
    pub fn next(&mut self, byte: u8) -> (Option<char>, bool) {
        let class = CHAR_CLASSES[byte as usize];
        let initial = self.state;

        if self.state != ACCEPT_STATE {
            self.acc = (self.acc << 6) | u32::from(byte & 0x3F);
        } else {
            self.acc = (0xFFu32 >> class) & u32::from(byte);
        }

        self.state = TRANSITIONS[usize::from(self.state) + usize::from(class)];

        if self.state == ACCEPT_STATE {
            let cp = self.acc;
            self.acc = 0;
            (Some(char::from_u32(cp).unwrap_or('\u{FFFD}')), true)
        } else if self.state == REJECT_STATE {
            self.acc = 0;
            self.state = ACCEPT_STATE;
            (Some('\u{FFFD}'), initial == ACCEPT_STATE)
        } else {
            (None, true)
        }
    }
}

/// High-level VT stream handler receiving decoded text and control sequences.
pub trait Handler {
    /// Print a single decoded Unicode scalar value.
    fn print(&mut self, ch: char);

    /// Print a single printable ASCII byte (`0x20..=0x7E`).
    #[inline]
    fn print_ascii_byte(&mut self, byte: u8) {
        self.print_ascii(&[byte]);
    }

    /// Print a contiguous run of printable ASCII bytes (`0x20..=0x7E`).
    /// Implementations may override this for bulk row writes.
    #[inline]
    fn print_ascii(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.print(b as char);
        }
    }

    /// Consume a leading printable ASCII run of length `first_run` followed by `\r\n`
    /// (optionally batching subsequent `\r\n`-delimited ASCII lines), returning total bytes
    /// consumed (`0` falls back to printing `bytes[..first_run]` via `print_ascii`).
    #[inline]
    fn print_ascii_lines(&mut self, _bytes: &[u8], _first_run: usize) -> usize {
        0
    }

    /// Print a validated UTF-8 run containing no C0 controls (`< 0x20`) or DEL (`0x7F`).
    /// May contain UTF-8-encoded C1 controls (`U+0080..=U+009F`), which must be ignored.
    /// Implementations may override this for bulk multi-byte row writes.
    #[inline]
    fn print_utf8(&mut self, s: &str) {
        for ch in s.chars() {
            let code = ch as u32;
            if !(0x80..=0x9F).contains(&code) {
                self.print(ch);
            }
        }
    }

    /// Consume a leading run of valid non-control UTF-8 bytes directly from `bytes`,
    /// returning the number of bytes consumed (`0` falls back to byte-by-byte UTF-8 decoding).
    #[inline]
    fn print_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        let run = count_non_control(bytes);
        let slice = &bytes[..run];
        match core::str::from_utf8(slice) {
            Ok(s) => {
                self.print_utf8(s);
                run
            }
            Err(err) => {
                let valid = err.valid_up_to();
                if valid > 0
                    && let Ok(s) = core::str::from_utf8(&slice[..valid])
                {
                    self.print_utf8(s);
                }
                valid
            }
        }
    }

    /// Execute a C0 control byte (`0x00..=0x1F`).
    fn execute(&mut self, byte: u8);

    /// Dispatch a CSI sequence.
    fn csi_dispatch(&mut self, csi: Csi<'_>);

    /// Fast-path semicolon-only SGR (`CSI Ps ; ... m`, `params_sep == 0`).
    #[inline]
    fn csi_sgr_semi(&mut self, params: &[u16]) {
        self.csi_dispatch(Csi {
            intermediates: &[],
            params,
            params_sep: 0,
            final_byte: b'm',
        });
    }

    /// Fast-path cursor position (`CSI row ; col H` / `f`, 1-based raw params where `0` means `1`).
    #[inline]
    fn csi_cup(&mut self, row: u16, col: u16) {
        let params = [row, col];
        self.csi_dispatch(Csi {
            intermediates: &[],
            params: &params,
            params_sep: 0,
            final_byte: b'H',
        });
    }

    /// Dispatch an ESC sequence.
    fn esc_dispatch(&mut self, esc: Esc<'_>);

    /// Start an OSC string.
    fn osc_start(&mut self) {}

    /// Receive a single OSC payload byte (`>= 0x20`).
    fn osc_put(&mut self, _byte: u8) {}

    /// Receive a contiguous slice of OSC payload bytes (`>= 0x20`).
    #[inline]
    fn osc_put_slice(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.osc_put(b);
        }
    }

    /// End an OSC string with its exiting byte (`0x07`, `0x1B`, `0x18`, `0x1A`, etc.).
    fn osc_end(&mut self, _terminator: u8) {}

    /// Dispatch an OSC payload.
    fn osc_dispatch(&mut self, _data: &[u8], _truncated: bool, _terminator: u8) {}

    /// Hook a DCS sequence.
    fn dcs_hook(&mut self, _dcs: Dcs<'_>) {}

    /// Receive a DCS payload byte.
    fn dcs_put(&mut self, _byte: u8) {}

    /// Unhook a DCS sequence.
    fn dcs_unhook(&mut self) {}

    /// Start an APC/SOS/PM string.
    fn apc_start(&mut self) {}

    /// Receive an APC/SOS/PM byte.
    fn apc_put(&mut self, _byte: u8) {}

    /// End an APC/SOS/PM string.
    fn apc_end(&mut self) {}

    /// APC/SOS/PM string cancelled by CAN (`0x18`) or SUB (`0x1A`).
    fn apc_cancel(&mut self) {}
}

struct ParserAdapter<'a, H: Handler> {
    handler: &'a mut H,
}

impl<H: Handler> ParserSink for ParserAdapter<'_, H> {
    #[inline]
    fn print(&mut self, byte: u8) {
        if byte != 0x7F {
            self.handler.print(byte as char);
        }
    }

    #[inline]
    fn execute(&mut self, byte: u8) {
        if byte <= 0x1F {
            self.handler.execute(byte);
        }
    }

    #[inline]
    fn csi_dispatch(&mut self, csi: Csi<'_>) {
        self.handler.csi_dispatch(csi);
    }

    #[inline]
    fn esc_dispatch(&mut self, esc: Esc<'_>) {
        self.handler.esc_dispatch(esc);
    }

    #[inline]
    fn osc_start(&mut self) {
        self.handler.osc_start();
    }

    #[inline]
    fn osc_put(&mut self, byte: u8) {
        self.handler.osc_put(byte);
    }

    #[inline]
    fn osc_end(&mut self, terminator: u8) {
        self.handler.osc_end(terminator);
    }

    #[inline]
    fn osc_dispatch(&mut self, data: &[u8], truncated: bool, terminator: u8) {
        self.handler.osc_dispatch(data, truncated, terminator);
    }

    #[inline]
    fn dcs_hook(&mut self, dcs: Dcs<'_>) {
        self.handler.dcs_hook(dcs);
    }

    #[inline]
    fn dcs_put(&mut self, byte: u8) {
        self.handler.dcs_put(byte);
    }

    #[inline]
    fn dcs_unhook(&mut self) {
        self.handler.dcs_unhook();
    }

    #[inline]
    fn apc_start(&mut self) {
        self.handler.apc_start();
    }

    #[inline]
    fn apc_put(&mut self, byte: u8) {
        self.handler.apc_put(byte);
    }

    #[inline]
    fn apc_end(&mut self) {
        self.handler.apc_end();
    }

    fn apc_cancel(&mut self) {
        self.handler.apc_cancel();
    }
}

/// Count leading bytes in `0x20..=0x7E` using a safe-Rust 8-byte SWAR scan.
#[inline]
pub(crate) fn count_printable_ascii(bytes: &[u8]) -> usize {
    const HIGH: u64 = 0x8080_8080_8080_8080;
    const LO: u64 = 0x2020_2020_2020_2020;
    const ONE: u64 = 0x0101_0101_0101_0101;

    let mut i = 0;
    let (chunks, _) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let w = u64::from_ne_bytes(chunk);
        let fail = (w | w.wrapping_sub(LO) | w.wrapping_add(ONE)) & HIGH;
        if fail != 0 {
            #[cfg(target_endian = "little")]
            {
                return i + ((fail.trailing_zeros() as usize) >> 3);
            }
            #[cfg(not(target_endian = "little"))]
            {
                break;
            }
        }
        i += 8;
    }
    while i < bytes.len() {
        let b = bytes[i];
        if !(0x20..=0x7E).contains(&b) {
            break;
        }
        i += 1;
    }
    i
}

/// Scan the length of a contiguous non-control slice (`b >= 0x20 && b != 0x7F`),
/// using safe 8-byte SWAR checks.
#[inline]
fn count_non_control(bytes: &[u8]) -> usize {
    const LO_BITS: u64 = 0x0101_0101_0101_0101;
    const HI_BITS: u64 = 0x8080_8080_8080_8080;

    let mut i = 0usize;
    let (chunks, _) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let w = u64::from_ne_bytes(*chunk);
        // Bytes >= 0x20 never borrow when subtracting 0x20; bytes < 0x20 set bit 7
        // while having bit 7 clear in `w`.
        let has_lt_0x20 = w.wrapping_sub(0x20 * LO_BITS) & !w & HI_BITS;
        let xdel = w ^ (0x7F * LO_BITS);
        let has_del = xdel.wrapping_sub(LO_BITS) & !xdel & HI_BITS;
        if (has_lt_0x20 | has_del) != 0 {
            break;
        }
        i += 8;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x20 || b == 0x7F {
            break;
        }
        i += 1;
    }
    i
}

/// Fast-path parser for common Ground-state CSI sequences (`\x1b[ <digits/';'> <final>`).
/// Parses 1..=3 parameters directly in registers before spilling to a stack array for 4..=8.
/// Returns total bytes consumed (including `\x1b[`), or `0` to fall back to `Parser::advance`.
#[inline]
fn try_fast_csi(input: &[u8], handler: &mut impl Handler) -> usize {
    let len = input.len();
    if len < 3 || input[1] != b'[' {
        return 0;
    }
    // Ultra-common SGR reset shortcuts (`\x1b[m` and `\x1b[0m`).
    let b2 = input[2];
    if b2 == b'm' {
        handler.csi_sgr_semi(&[]);
        return 3;
    }
    if b2 == b'0' && len >= 4 && input[3] == b'm' {
        const ZERO: [u16; 1] = [0];
        handler.csi_sgr_semi(&ZERO);
        return 4;
    }

    // Param 0 in register.
    let mut j = 2usize;
    let mut p0 = 0u32;
    let mut has_d0 = false;
    while j < len {
        let d = input[j].wrapping_sub(b'0');
        if d <= 9 {
            if p0 <= u32::from(u16::MAX) {
                p0 = p0 * 10 + u32::from(d);
            }
            has_d0 = true;
            j += 1;
        } else {
            break;
        }
    }
    if j >= len {
        return 0;
    }
    let c0 = input[j];
    let v0 = p0.min(u32::from(u16::MAX)) as u16;
    if (0x40..=0x7E).contains(&c0) {
        if c0 == b'm' {
            if has_d0 {
                handler.csi_sgr_semi(&[v0]);
            } else {
                handler.csi_sgr_semi(&[]);
            }
        } else {
            let p = [v0];
            handler.csi_dispatch(Csi {
                intermediates: &[],
                params: if has_d0 { &p[..] } else { &[] },
                params_sep: 0,
                final_byte: c0,
            });
        }
        return j + 1;
    }
    if c0 != b';' {
        return 0;
    }
    j += 1;

    // Param 1 in register (covers `\x1b[r;cH` and 2-param SGR).
    let mut p1 = 0u32;
    while j < len {
        let d = input[j].wrapping_sub(b'0');
        if d <= 9 {
            if p1 <= u32::from(u16::MAX) {
                p1 = p1 * 10 + u32::from(d);
            }
            j += 1;
        } else {
            break;
        }
    }
    if j >= len {
        return 0;
    }
    let c1 = input[j];
    let v1 = p1.min(u32::from(u16::MAX)) as u16;
    if (0x40..=0x7E).contains(&c1) {
        if c1 == b'H' {
            handler.csi_cup(v0, v1);
        } else if c1 == b'm' {
            handler.csi_sgr_semi(&[v0, v1]);
        } else {
            let p = [v0, v1];
            handler.csi_dispatch(Csi {
                intermediates: &[],
                params: &p,
                params_sep: 0,
                final_byte: c1,
            });
        }
        return j + 1;
    }
    if c1 != b';' {
        return 0;
    }
    j += 1;

    // Param 2 in register (covers `\x1b[bold;fg;bg m` and `\x1b[38;5;N m`).
    let mut p2 = 0u32;
    while j < len {
        let d = input[j].wrapping_sub(b'0');
        if d <= 9 {
            if p2 <= u32::from(u16::MAX) {
                p2 = p2 * 10 + u32::from(d);
            }
            j += 1;
        } else {
            break;
        }
    }
    if j >= len {
        return 0;
    }
    let c2 = input[j];
    let v2 = p2.min(u32::from(u16::MAX)) as u16;
    if (0x40..=0x7E).contains(&c2) {
        if c2 == b'm' {
            handler.csi_sgr_semi(&[v0, v1, v2]);
        } else {
            let p = [v0, v1, v2];
            handler.csi_dispatch(Csi {
                intermediates: &[],
                params: &p,
                params_sep: 0,
                final_byte: c2,
            });
        }
        return j + 1;
    }
    if c2 != b';' {
        return 0;
    }
    j += 1;

    // 4..=8 params (e.g. `\x1b[38;2;r;g;b m`).
    const FAST_PARAMS: usize = 8;
    let mut params = [v0, v1, v2, 0, 0, 0, 0, 0];
    let mut nparams = 3usize;
    let mut acc = 0u32;
    while j < len {
        let c = input[j];
        let d = c.wrapping_sub(b'0');
        if d <= 9 {
            if acc <= u32::from(u16::MAX) {
                acc = acc * 10 + u32::from(d);
            }
            j += 1;
        } else if c == b';' {
            if nparams + 1 >= FAST_PARAMS {
                return 0;
            }
            params[nparams] = acc.min(u32::from(u16::MAX)) as u16;
            nparams += 1;
            acc = 0;
            j += 1;
        } else if (0x40..=0x7E).contains(&c) {
            params[nparams] = acc.min(u32::from(u16::MAX)) as u16;
            nparams += 1;
            if c == b'm' {
                handler.csi_sgr_semi(&params[..nparams]);
            } else {
                handler.csi_dispatch(Csi {
                    intermediates: &[],
                    params: &params[..nparams],
                    params_sep: 0,
                    final_byte: c,
                });
            }
            return j + 1;
        } else {
            return 0;
        }
    }
    0
}

/// Scan the length of a contiguous OSC payload slice (`b >= 0x20`),
/// using safe 8-byte SWAR checks.
#[inline]
fn count_osc_payload(bytes: &[u8]) -> usize {
    const LO_BITS: u64 = 0x0101_0101_0101_0101;
    const HI_BITS: u64 = 0x8080_8080_8080_8080;

    let mut i = 0usize;
    let (chunks, _) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let w = u64::from_ne_bytes(*chunk);
        let has_lt_0x20 = w.wrapping_sub(0x20 * LO_BITS) & !w & HI_BITS;
        if has_lt_0x20 != 0 {
            break;
        }
        i += 8;
    }

    while i < bytes.len() && bytes[i] >= 0x20 {
        i += 1;
    }
    i
}

/// A point in the byte stream where [`Stream::feed_until`] can stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Boundary {
    Ground = 1 << 0,
    ApcStart = 1 << 1,
    ApcEnd = 1 << 2,
    DcsStart = 1 << 3,
    DcsEnd = 1 << 4,
    OscStart = 1 << 5,
    OscEnd = 1 << 6,
}

/// Bitmask of requested or reached [`Boundary`] flags matching `GhosttyTerminalBoundary`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BoundarySet(u32);

impl BoundarySet {
    pub const EMPTY: Self = Self(0);
    pub const ALL: Self = Self(0x7F);

    #[inline]
    pub const fn empty() -> Self {
        Self(0)
    }

    #[inline]
    pub const fn one(b: Boundary) -> Self {
        Self(b as u32)
    }

    #[inline]
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if (bits & !Self::ALL.0) != 0 {
            None
        } else {
            Some(Self(bits))
        }
    }

    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn contains(self, b: Boundary) -> bool {
        (self.0 & (b as u32)) != 0
    }

    #[inline]
    pub const fn with(self, b: Boundary) -> Self {
        Self(self.0 | (b as u32))
    }

    #[inline]
    pub fn insert(&mut self, b: Boundary) {
        self.0 |= b as u32;
    }
}

/// The kind of control string that started or ended at a boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StringKind {
    Apc = 0,
    Dcs = 1,
    Osc = 2,
}

impl StringKind {
    #[inline]
    const fn start_boundary(self) -> Boundary {
        match self {
            Self::Apc => Boundary::ApcStart,
            Self::Dcs => Boundary::DcsStart,
            Self::Osc => Boundary::OscStart,
        }
    }

    #[inline]
    const fn end_boundary(self) -> Boundary {
        match self {
            Self::Apc => Boundary::ApcEnd,
            Self::Dcs => Boundary::DcsEnd,
            Self::Osc => Boundary::OscEnd,
        }
    }
}

/// How a control string was introduced (7-bit `ESC` vs 8-bit C1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Introducer {
    Esc = 0,
    C1 = 1,
}

/// How a control string ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EndReason {
    StEsc = 0,
    StC1 = 1,
    Cancelled = 2,
    Aborted = 3,
    Bel = 4,
}

/// Details for a string start boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopStart {
    pub kind: StringKind,
    pub introducer: Introducer,
    pub byte: u8,
}

/// Details for a string end boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopEnd {
    pub kind: StringKind,
    pub reason: EndReason,
    pub byte: u8,
}

/// Where [`Stream::feed_until`] stopped and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    pub consumed: usize,
    pub reached: BoundarySet,
    pub start: Option<StopStart>,
    pub end: Option<StopEnd>,
}

#[inline]
const fn state_string_family(state: State) -> Option<StringKind> {
    match state {
        State::SosPmApcString => Some(StringKind::Apc),
        State::DcsEntry
        | State::DcsParam
        | State::DcsIntermediate
        | State::DcsPassthrough
        | State::DcsIgnore => Some(StringKind::Dcs),
        State::OscString => Some(StringKind::Osc),
        _ => None,
    }
}

#[inline]
const fn classify_end_reason(byte: u8) -> EndReason {
    match byte {
        0x07 => EndReason::Bel,
        0x18 | 0x1A => EndReason::Cancelled,
        0x1B => EndReason::StEsc,
        0x9C => EndReason::StC1,
        _ => EndReason::Aborted,
    }
}

/// Stateful UTF-8 + VT stream combining `Parser` and `Utf8Decoder`.
#[derive(Default)]
pub struct Stream {
    parser: Parser,
    utf8: Utf8Decoder,
    continuation: Option<Tracker>,
}

impl Stream {
    /// Create a new stream in the ground state.
    pub fn new() -> Self {
        Self {
            parser: Parser::new(),
            utf8: Utf8Decoder::new(),
            continuation: None,
        }
    }

    /// Enable or reconfigure bounded continuation tracking (pass `0` to disable).
    /// Reconfiguring an active tracker preserves its retained suffix (or marks it
    /// broken if the new cap is smaller than the retained suffix). Enabling while
    /// mid-sequence marks the new tracker broken until a replay start or ground.
    pub fn enable_continuation(&mut self, max_bytes: usize) {
        if max_bytes == 0 {
            self.continuation = None;
            return;
        }
        if let Some(tracker) = self.continuation.as_mut() {
            tracker.set_max_bytes(max_bytes);
        } else {
            let mut tracker = Tracker::new(max_bytes);
            if !self.is_ground() {
                tracker.mark_broken();
            }
            self.continuation = Some(tracker);
        }
    }

    /// Enable continuation tracking with a simulated single allocation failure (for tests).
    pub fn enable_continuation_failing_once(&mut self, max_bytes: usize) {
        self.continuation = Some(Tracker::new_failing_once(max_bytes));
    }

    /// Disable continuation tracking.
    pub fn disable_continuation(&mut self) {
        self.continuation = None;
    }

    /// True if continuation tracking is enabled.
    #[inline]
    pub fn continuation_enabled(&self) -> bool {
        self.continuation.is_some()
    }

    /// Configured continuation byte cap (`0` when disabled).
    #[inline]
    pub fn continuation_max_bytes(&self) -> usize {
        self.continuation.as_ref().map_or(0, Tracker::max_bytes)
    }

    /// True if continuation tracking is enabled and currently broken (exceeded cap or OOM).
    #[inline]
    pub fn continuation_broken(&self) -> bool {
        self.continuation.as_ref().is_some_and(Tracker::is_broken)
    }

    /// Write normalized continuation bytes to `writer`.
    /// Returns `Ok(true)` if written, `Ok(false)` if continuation tracking is disabled or broken.
    pub fn write_continuation<W: io::Write>(&self, writer: &mut W) -> io::Result<bool> {
        match &self.continuation {
            Some(tracker) if !tracker.is_broken() => {
                tracker.write(writer)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Return normalized continuation bytes, or `None` if disabled or broken.
    pub fn continuation_bytes(&self) -> Option<Vec<u8>> {
        let tracker = self.continuation.as_ref()?;
        if tracker.is_broken() {
            return None;
        }
        Some(tracker.to_bytes())
    }

    /// Current VT parser state.
    #[inline]
    pub fn parser_state(&self) -> State {
        self.parser.state()
    }

    /// Returns true if neither a VT sequence nor a multi-byte UTF-8 character is in flight.
    #[inline]
    pub fn is_ground(&self) -> bool {
        self.parser.is_ground() && self.utf8.is_ground()
    }

    /// Reset parser, UTF-8 decoder, and any continuation tracker back to ground.
    pub fn reset(&mut self) {
        self.parser = Parser::new();
        self.utf8 = Utf8Decoder::new();
        if let Some(tracker) = &mut self.continuation {
            tracker.reset();
        }
    }

    #[inline]
    fn record_continuation(&mut self, consumed_slice: &[u8]) {
        let parser_ground = self.parser.is_ground();
        let utf8_ground = self.utf8.is_ground();
        let Some(tracker) = &mut self.continuation else {
            return;
        };
        if parser_ground && utf8_ground {
            tracker.reset();
        } else if !parser_ground {
            tracker.append(Pending::Vt, consumed_slice);
        } else {
            tracker.append(Pending::Utf8, consumed_slice);
        }
    }

    /// Feed a byte slice into the stream, dispatching actions to `handler`.
    pub fn feed(&mut self, input: &[u8], handler: &mut impl Handler) {
        let mut i = 0;
        let len = input.len();

        while i < len {
            // 1. Finish any in-progress multi-byte UTF-8 sequence first.
            if !self.utf8.is_ground() {
                self.feed_utf8_byte(input[i], handler);
                i += 1;
                continue;
            }

            // 2. If inside a VT escape sequence, stay in the state machine until Ground.
            if !self.parser.is_ground() {
                let mut adapter = ParserAdapter { handler };
                while i < len && !self.parser.is_ground() {
                    if self.parser.state() == State::OscString {
                        let run = count_osc_payload(&input[i..]);
                        if run > 0 {
                            let slice = &input[i..i + run];
                            self.parser.osc_put_slice(slice);
                            adapter.handler.osc_put_slice(slice);
                            i += run;
                            continue;
                        }
                    }
                    self.parser.advance(input[i], &mut adapter);
                    i += 1;
                }
                continue;
            }

            // 3. Ground state fast path: batch printable ASCII runs (0x20..=0x7E).
            let b0 = input[i];
            if (0x20..=0x7E).contains(&b0) {
                if i + 1 < len && !(0x20..=0x7E).contains(&input[i + 1]) {
                    let next = input[i + 1];
                    if next == b'\r' && i + 2 < len && input[i + 2] == b'\n' {
                        let consumed = handler.print_ascii_lines(&input[i..], 1);
                        if consumed > 0 {
                            i += consumed;
                        } else {
                            handler.print_ascii(&input[i..i + 1]);
                            i += 1;
                        }
                    } else {
                        handler.print_ascii_byte(b0);
                        i += 1;
                    }
                } else {
                    let ascii_run = count_printable_ascii(&input[i..]);
                    let after = i + ascii_run;
                    if after + 1 < len && input[after] == b'\r' && input[after + 1] == b'\n' {
                        let consumed = handler.print_ascii_lines(&input[i..], ascii_run);
                        if consumed > 0 {
                            i += consumed;
                        } else {
                            handler.print_ascii(&input[i..after]);
                            i = after;
                        }
                    } else {
                        handler.print_ascii(&input[i..after]);
                        i = after;
                    }
                }
                if i >= len {
                    break;
                }
            }

            // 4. Handle the next non-printable-ASCII byte in Ground.
            let b = input[i];
            if b == 0x1B {
                loop {
                    let consumed = try_fast_csi(&input[i..], handler);
                    if consumed > 0 {
                        i += consumed;
                        if i < len && input[i] == 0x1B {
                            continue;
                        }
                        break;
                    }
                    let mut adapter = ParserAdapter { handler };
                    self.parser.advance(0x1B, &mut adapter);
                    i += 1;
                    break;
                }
            } else if b < 0x20 {
                handler.execute(b);
                i += 1;
                while i < len {
                    let nb = input[i];
                    if nb < 0x20 && nb != 0x1B {
                        handler.execute(nb);
                        i += 1;
                    } else {
                        break;
                    }
                }
            } else if b == 0x7F {
                // DEL is ignored in ground state (matching Ghostty Terminal.print).
                i += 1;
            } else {
                // High byte (>= 0x80): single-pass UTF-8 decoding in ground state,
                // falling back to Hoehrmann DFA on split or ill-formed sequences.
                let consumed = handler.print_utf8_bytes(&input[i..]);
                if consumed > 0 {
                    i += consumed;
                } else {
                    self.feed_utf8_byte(b, handler);
                    i += 1;
                }
            }
        }

        self.record_continuation(input);
    }

    /// Feed a single byte through the scalar per-byte path, dispatching actions to `handler`.
    pub fn feed_byte(&mut self, byte: u8, handler: &mut impl Handler) {
        if !self.utf8.is_ground() {
            self.feed_utf8_byte(byte, handler);
        } else if !self.parser.is_ground() || byte == 0x1B {
            let mut adapter = ParserAdapter { handler };
            self.parser.advance(byte, &mut adapter);
        } else if byte < 0x20 {
            handler.execute(byte);
        } else if byte == 0x7F {
            // DEL is ignored in ground state.
        } else if byte < 0x80 {
            handler.print(byte as char);
        } else {
            self.feed_utf8_byte(byte, handler);
        }

        self.record_continuation(&[byte]);
    }

    /// Feed `input` until one of the requested `boundaries` is reached, returning
    /// `Some(Stop)` describing the stopping point or `None` if all of `input` was
    /// consumed without hitting any requested boundary.
    pub fn feed_until(
        &mut self,
        input: &[u8],
        boundaries: BoundarySet,
        handler: &mut impl Handler,
    ) -> Option<Stop> {
        if boundaries.is_empty() {
            self.feed(input, handler);
            return None;
        }
        if boundaries.contains(Boundary::Ground) && self.is_ground() {
            return Some(Stop {
                consumed: 0,
                reached: BoundarySet::one(Boundary::Ground),
                start: None,
                end: None,
            });
        }

        let mut i = 0;
        let len = input.len();
        while i < len {
            let old_state = self.parser.state();

            // When at ground and `Boundary::Ground` is not requested, we can still
            // use the printable ASCII fast path (printable ASCII never changes parser state).
            if self.is_ground() && !boundaries.contains(Boundary::Ground) {
                let ascii_run = count_printable_ascii(&input[i..]);
                if ascii_run > 0 {
                    handler.print_ascii(&input[i..i + ascii_run]);
                    i += ascii_run;
                    continue;
                }
            }

            let b = input[i];
            if !self.utf8.is_ground() {
                self.feed_utf8_byte(b, handler);
            } else if !self.parser.is_ground() || b == 0x1B {
                let mut adapter = ParserAdapter { handler };
                self.parser.advance(b, &mut adapter);
            } else if b < 0x20 {
                handler.execute(b);
            } else if b == 0x7F {
                // Ignored in ground state.
            } else if b < 0x80 {
                handler.print_ascii(&input[i..i + 1]);
            } else {
                self.feed_utf8_byte(b, handler);
            }

            i += 1;

            let new_state = self.parser.state();
            let mut reached = BoundarySet::EMPTY;
            let mut stop_start = None;
            let mut stop_end = None;

            if old_state != new_state {
                let from = state_string_family(old_state);
                let to = state_string_family(new_state);
                if let Some(kind) = from
                    && to != Some(kind)
                {
                    let eb = kind.end_boundary();
                    if boundaries.contains(eb) {
                        reached.insert(eb);
                        stop_end = Some(StopEnd {
                            kind,
                            reason: classify_end_reason(b),
                            byte: b,
                        });
                    }
                }
                if let Some(kind) = to
                    && from != Some(kind)
                {
                    let sb = kind.start_boundary();
                    if boundaries.contains(sb) {
                        reached.insert(sb);
                        stop_start = Some(StopStart {
                            kind,
                            introducer: if b >= 0x80 {
                                Introducer::C1
                            } else {
                                Introducer::Esc
                            },
                            byte: b,
                        });
                    }
                }
            }

            if boundaries.contains(Boundary::Ground) && self.is_ground() {
                reached.insert(Boundary::Ground);
            }

            if !reached.is_empty() {
                self.record_continuation(&input[..i]);
                return Some(Stop {
                    consumed: i,
                    reached,
                    start: stop_start,
                    end: stop_end,
                });
            }
        }

        self.record_continuation(input);
        None
    }

    #[inline]
    fn feed_utf8_byte(&mut self, byte: u8, handler: &mut impl Handler) {
        loop {
            let (cp, consumed) = self.utf8.next(byte);
            if let Some(ch) = cp {
                let code = ch as u32;
                if code == 0x1B {
                    let mut adapter = ParserAdapter { handler };
                    self.parser.advance(0x1B, &mut adapter);
                } else if code < 0x20 {
                    handler.execute(code as u8);
                } else if (0x80..=0x9F).contains(&code) || code == 0x7F {
                    // UTF-8-decoded C1 controls and DEL are ignored (matching Ghostty).
                } else {
                    handler.print(ch);
                }
            }
            if consumed {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct LogHandler {
        text: String,
        ascii_calls: usize,
        execs: Vec<u8>,
        csi_finals: Vec<u8>,
    }

    impl Handler for LogHandler {
        fn print(&mut self, ch: char) {
            self.text.push(ch);
        }

        fn print_ascii(&mut self, bytes: &[u8]) {
            self.ascii_calls += 1;
            for &b in bytes {
                self.text.push(b as char);
            }
        }

        fn execute(&mut self, byte: u8) {
            self.execs.push(byte);
        }

        fn csi_dispatch(&mut self, csi: Csi<'_>) {
            self.csi_finals.push(csi.final_byte);
        }

        fn esc_dispatch(&mut self, _esc: Esc<'_>) {}
    }

    #[test]
    fn ascii_fast_path_batches_long_runs() {
        let mut stream = Stream::new();
        let mut h = LogHandler::default();
        stream.feed(b"Hello, world! 0123456789abcdefgh", &mut h);
        assert_eq!(h.text, "Hello, world! 0123456789abcdefgh");
        assert_eq!(h.ascii_calls, 1);
    }

    #[test]
    fn decodes_multibyte_utf8_across_chunks() {
        let mut stream = Stream::new();
        let mut h = LogHandler::default();
        let input = "😄✤ÁA".as_bytes();
        for chunk in input.chunks(1) {
            stream.feed(chunk, &mut h);
        }
        assert_eq!(h.text, "😄✤ÁA");
        assert!(stream.is_ground());
    }

    #[test]
    fn replaces_invalid_utf8_and_reprocesses_following_byte() {
        let mut stream = Stream::new();
        let mut h = LogHandler::default();
        // Matches Ghostty UTF8Decoder test: truncated 4-byte, valid emoji, surrogate bytes.
        stream.feed(b"\xF0\x9F\xF0\x9F\x98\x84\xED\xA0\x80\x1b[31m!", &mut h);
        assert_eq!(h.text, "\u{FFFD}😄\u{FFFD}\u{FFFD}\u{FFFD}!");
        assert_eq!(h.csi_finals, vec![b'm']);
    }

    #[test]
    fn ignores_utf8_decoded_c1_in_ground() {
        let mut stream = Stream::new();
        let mut h = LogHandler::default();
        // U+009B (C1 CSI) encoded in UTF-8 is 0xC2 0x9B — ignored in Ghostty ground state.
        stream.feed(b"a\xC2\x9Bb", &mut h);
        assert_eq!(h.text, "ab");
        assert!(h.csi_finals.is_empty());
    }

    #[test]
    fn swar_stops_on_del_and_controls() {
        assert_eq!(count_printable_ascii(b"abcdefgh\x7Fxyz"), 8);
        assert_eq!(count_printable_ascii(b"abcdefg\x7Fxyz"), 7);
        assert_eq!(count_printable_ascii(b"abcdefg\x1Fxyz"), 7);
        assert_eq!(count_printable_ascii(b"abcdefg\x80xyz"), 7);
        assert_eq!(count_printable_ascii(b"abcdefghijklmno"), 15);
    }

    #[test]
    fn bulk_utf8_handles_cjk_c1_and_split_sequences() {
        let mut stream = Stream::new();
        let mut h = LogHandler::default();
        // Mix of valid CJK/emoji, UTF-8 C1 (U+009B = C2 9B), and a split 3-byte char across feeds.
        let mut part1 = "日本語🦀".as_bytes().to_vec();
        part1.extend_from_slice(b"\xC2\x9B");
        part1.extend_from_slice(&"中".as_bytes()[..2]);
        let part2 = &"中".as_bytes()[2..];

        stream.feed(&part1, &mut h);
        assert!(!stream.is_ground());
        stream.feed(part2, &mut h);
        assert!(stream.is_ground());
        assert_eq!(h.text, "日本語🦀中");

        assert_eq!(count_non_control("日本語\x1babc".as_bytes()), 9);
        assert_eq!(count_non_control("日本語12345\x7F".as_bytes()), 14);
    }
}
