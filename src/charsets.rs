//! G0–G3 character set slots, GL/GR active banks, single shifts (SS2/SS3), and mapping tables.
//!
//! Translated from Ghostty's `src/terminal/charsets.zig`
//! (pinned reference: tag `vt-1.1.0`, commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{ActiveCharsetBank, Charset, CharsetSlot};

/// Per-screen charset state (G0–G3 designated charsets, active GL/GR slots, single-shift).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharsetState {
    slots: [Charset; 4],
    gl: CharsetSlot,
    gr: CharsetSlot,
    single_shift: Option<CharsetSlot>,
}

impl Default for CharsetState {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl CharsetState {
    /// Default UTF-8/ASCII state: all G0–G3 set to `Utf8`, `GL = G0`, `GR = G1`, no single shift.
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: [Charset::Utf8; 4],
            gl: CharsetSlot::G0,
            gr: CharsetSlot::G1,
            single_shift: None,
        }
    }

    #[inline]
    const fn slot_index(slot: CharsetSlot) -> usize {
        match slot {
            CharsetSlot::G0 => 0,
            CharsetSlot::G1 => 1,
            CharsetSlot::G2 => 2,
            CharsetSlot::G3 => 3,
        }
    }

    /// Designate `charset` into `slot` (`ESC ( / ) / * / + <final>`).
    #[inline]
    pub fn configure(&mut self, slot: CharsetSlot, charset: Charset) {
        self.slots[Self::slot_index(slot)] = charset;
    }

    /// Read the charset currently designated to `slot`.
    #[inline]
    pub const fn get(&self, slot: CharsetSlot) -> Charset {
        self.slots[Self::slot_index(slot)]
    }

    /// Invoke `slot` into `bank` (`SI`/`SO`/`LS2`/`LS3`/`LS1R`/`LS2R`/`LS3R`) or as a
    /// single shift (`SS2`/`SS3` when `single == true`).
    #[inline]
    pub fn invoke(&mut self, bank: ActiveCharsetBank, slot: CharsetSlot, single: bool) {
        if single {
            self.single_shift = Some(slot);
            return;
        }
        match bank {
            ActiveCharsetBank::Gl => self.gl = slot,
            ActiveCharsetBank::Gr => self.gr = slot,
        }
    }

    /// Consume any pending single shift and return the [`Charset`] to use for the next character.
    #[inline]
    pub fn take_active(&mut self) -> Charset {
        let key = self.single_shift.take().unwrap_or(self.gl);
        self.slots[Self::slot_index(key)]
    }

    /// True if ASCII fast-path printing can bypass per-character charset mapping.
    #[inline]
    pub const fn is_ascii_identity(&self) -> bool {
        if self.single_shift.is_some() {
            return false;
        }
        matches!(
            self.slots[Self::slot_index(self.gl)],
            Charset::Utf8 | Charset::Ascii
        )
    }

    #[inline]
    pub const fn gl(&self) -> CharsetSlot {
        self.gl
    }

    #[inline]
    pub const fn gr(&self) -> CharsetSlot {
        self.gr
    }

    #[inline]
    pub const fn single_shift(&self) -> Option<CharsetSlot> {
        self.single_shift
    }

    /// Raw byte representation `[g0, g1, g2, g3, gl, gr, single_shift]` for snapshots.
    pub(crate) const fn to_raw(self) -> [u8; 7] {
        const fn cs_u8(c: Charset) -> u8 {
            match c {
                Charset::Utf8 => 0,
                Charset::Ascii => 1,
                Charset::British => 2,
                Charset::DecSpecial => 3,
            }
        }
        const fn slot_u8(s: CharsetSlot) -> u8 {
            match s {
                CharsetSlot::G0 => 0,
                CharsetSlot::G1 => 1,
                CharsetSlot::G2 => 2,
                CharsetSlot::G3 => 3,
            }
        }
        [
            cs_u8(self.slots[0]),
            cs_u8(self.slots[1]),
            cs_u8(self.slots[2]),
            cs_u8(self.slots[3]),
            slot_u8(self.gl),
            slot_u8(self.gr),
            match self.single_shift {
                None => 0xFF,
                Some(s) => slot_u8(s),
            },
        ]
    }

    /// Reconstruct `CharsetState` from raw snapshot bytes.
    pub(crate) const fn from_raw(raw: [u8; 7]) -> Self {
        const fn u8_cs(v: u8) -> Charset {
            match v {
                1 => Charset::Ascii,
                2 => Charset::British,
                3 => Charset::DecSpecial,
                _ => Charset::Utf8,
            }
        }
        const fn u8_slot(v: u8) -> CharsetSlot {
            match v {
                1 => CharsetSlot::G1,
                2 => CharsetSlot::G2,
                3 => CharsetSlot::G3,
                _ => CharsetSlot::G0,
            }
        }
        Self {
            slots: [u8_cs(raw[0]), u8_cs(raw[1]), u8_cs(raw[2]), u8_cs(raw[3])],
            gl: u8_slot(raw[4]),
            gr: u8_slot(raw[5]),
            single_shift: if raw[6] <= 3 {
                Some(u8_slot(raw[6]))
            } else {
                None
            },
        }
    }
}

/// Map a codepoint through `charset` (matching Ghostty `Terminal.printCell` + `charsets.zig`).
/// Codepoints above `0xFF` are always returned unmapped.
#[inline]
pub fn map_codepoint(cp: u32, charset: Charset) -> u32 {
    if matches!(charset, Charset::Utf8 | Charset::Ascii) || cp > 0xFF {
        return cp;
    }
    let idx = cp as usize;
    match charset {
        Charset::British => u32::from(BRITISH_TABLE[idx]),
        Charset::DecSpecial => u32::from(DEC_SPECIAL_TABLE[idx]),
        Charset::Utf8 | Charset::Ascii => cp,
    }
}

const fn init_ascii_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as u16;
        i += 1;
    }
    t
}

/// UK NRC / British charset (`ESC ( A`): maps `#` (`0x23`) to `£` (`U+00A3`).
const BRITISH_TABLE: [u16; 256] = {
    let mut t = init_ascii_table();
    t[0x23] = 0x00A3;
    t
};

/// DEC Special Graphics / Line Drawing (`ESC ( 0`).
const DEC_SPECIAL_TABLE: [u16; 256] = {
    let mut t = init_ascii_table();
    t[0x60] = 0x25C6; // ◆
    t[0x61] = 0x2592; // ▒
    t[0x62] = 0x2409; // ␉
    t[0x63] = 0x240C; // ␌
    t[0x64] = 0x240D; // ␍
    t[0x65] = 0x240A; // ␊
    t[0x66] = 0x00B0; // °
    t[0x67] = 0x00B1; // ±
    t[0x68] = 0x2424; // ␤
    t[0x69] = 0x240B; // ␋
    t[0x6A] = 0x2518; // ┘
    t[0x6B] = 0x2510; // ┐
    t[0x6C] = 0x250C; // ┌
    t[0x6D] = 0x2514; // └
    t[0x6E] = 0x253C; // ┼
    t[0x6F] = 0x23BA; // ⎺
    t[0x70] = 0x23BB; // ⎻
    t[0x71] = 0x2500; // ─
    t[0x72] = 0x23BC; // ⎼
    t[0x73] = 0x23BD; // ⎽
    t[0x74] = 0x251C; // ├
    t[0x75] = 0x2524; // ┤
    t[0x76] = 0x2534; // ┴
    t[0x77] = 0x252C; // ┬
    t[0x78] = 0x2502; // │
    t[0x79] = 0x2264; // ≤
    t[0x7A] = 0x2265; // ≥
    t[0x7B] = 0x03C0; // π
    t[0x7C] = 0x2260; // ≠
    t[0x7D] = 0x00A3; // £
    t[0x7E] = 0x00B7; // ·
    t
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_british_and_dec_special() {
        assert_eq!(map_codepoint(b'#' as u32, Charset::British), 0x00A3);
        assert_eq!(map_codepoint(b'A' as u32, Charset::British), b'A' as u32);
        assert_eq!(map_codepoint(b'q' as u32, Charset::DecSpecial), 0x2500);
        assert_eq!(map_codepoint(b'l' as u32, Charset::DecSpecial), 0x250C);
        assert_eq!(map_codepoint(b'x' as u32, Charset::DecSpecial), 0x2502);
        // Above 0xFF passes through unmapped.
        assert_eq!(map_codepoint('中' as u32, Charset::DecSpecial), '中' as u32);
    }

    #[test]
    fn single_shift_consumes_once() {
        let mut st = CharsetState::new();
        st.configure(CharsetSlot::G2, Charset::DecSpecial);
        st.invoke(ActiveCharsetBank::Gl, CharsetSlot::G2, true);
        assert!(!st.is_ascii_identity());
        assert_eq!(st.take_active(), Charset::DecSpecial);
        assert!(st.is_ascii_identity());
        assert_eq!(st.take_active(), Charset::Utf8);
    }
}
