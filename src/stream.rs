//! UTF-8 decoding VT stream with a safe-Rust printable-ASCII fast path.
//!
//! Translated from Ghostty's `src/terminal/UTF8Decoder.zig` and
//! `src/terminal/stream.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! The UTF-8 DFA tables are based on Bjoern Hoehrmann's MIT-licensed decoder
//! (`http://bjoern.hoehrmann.de/utf-8/decoder/dfa`). See `THIRD_PARTY_NOTICES`.

use crate::parser::{Csi, Dcs, Esc, Parser, ParserSink};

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

    /// Print a contiguous run of printable ASCII bytes (`0x20..=0x7E`).
    /// Implementations may override this for bulk row writes.
    #[inline]
    fn print_ascii(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.print(b as char);
        }
    }

    /// Execute a C0 control byte (`0x00..=0x1F`).
    fn execute(&mut self, byte: u8);

    /// Dispatch a CSI sequence.
    fn csi_dispatch(&mut self, csi: Csi<'_>);

    /// Dispatch an ESC sequence.
    fn esc_dispatch(&mut self, esc: Esc<'_>);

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
}

/// Count leading bytes in `0x20..=0x7E` using a safe-Rust 8-byte SWAR scan.
#[inline]
fn count_printable_ascii(bytes: &[u8]) -> usize {
    const HIGH: u64 = 0x8080_8080_8080_8080;
    const LO: u64 = 0x2020_2020_2020_2020;
    const ONE: u64 = 0x0101_0101_0101_0101;

    let mut i = 0;
    let (chunks, _) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let w = u64::from_ne_bytes(chunk);
        if ((w | w.wrapping_sub(LO) | w.wrapping_add(ONE)) & HIGH) != 0 {
            break;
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

/// Stateful UTF-8 + VT stream combining `Parser` and `Utf8Decoder`.
#[derive(Default)]
pub struct Stream {
    parser: Parser,
    utf8: Utf8Decoder,
}

impl Stream {
    /// Create a new stream in the ground state.
    pub fn new() -> Self {
        Self {
            parser: Parser::new(),
            utf8: Utf8Decoder::new(),
        }
    }

    /// Returns true if neither a VT sequence nor a multi-byte UTF-8 character is in flight.
    #[inline]
    pub fn is_ground(&self) -> bool {
        self.parser.is_ground() && self.utf8.is_ground()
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
                    self.parser.advance(input[i], &mut adapter);
                    i += 1;
                }
                continue;
            }

            // 3. Ground state fast path: batch printable ASCII runs (0x20..=0x7E).
            let ascii_run = count_printable_ascii(&input[i..]);
            if ascii_run > 0 {
                handler.print_ascii(&input[i..i + ascii_run]);
                i += ascii_run;
                if i >= len {
                    break;
                }
            }

            // 4. Handle the next non-printable-ASCII byte in Ground.
            let b = input[i];
            if b == 0x1B {
                let mut adapter = ParserAdapter { handler };
                self.parser.advance(b, &mut adapter);
                i += 1;
            } else if b < 0x20 {
                handler.execute(b);
                i += 1;
            } else if b == 0x7F {
                // DEL is ignored in ground state (matching Ghostty Terminal.print).
                i += 1;
            } else {
                // High byte (>= 0x80): bulk UTF-8 validation in ground state,
                // falling back to Hoehrmann DFA on split or ill-formed sequences.
                let run = count_non_control(&input[i..]);
                let slice = &input[i..i + run];
                match core::str::from_utf8(slice) {
                    Ok(s) => {
                        for ch in s.chars() {
                            let code = ch as u32;
                            if !(0x80..=0x9F).contains(&code) {
                                handler.print(ch);
                            }
                        }
                        i += run;
                    }
                    Err(err) => {
                        let valid = err.valid_up_to();
                        if valid > 0 {
                            if let Ok(s) = core::str::from_utf8(&slice[..valid]) {
                                for ch in s.chars() {
                                    let code = ch as u32;
                                    if !(0x80..=0x9F).contains(&code) {
                                        handler.print(ch);
                                    }
                                }
                            }
                            i += valid;
                        } else {
                            self.feed_utf8_byte(b, handler);
                            i += 1;
                        }
                    }
                }
            }
        }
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
