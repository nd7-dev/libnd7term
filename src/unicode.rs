//! Unicode codepoint display width and UAX #29 grapheme segmentation (ADR-0006).
//!
//! Translated from Ghostty's `src/unicode/props.zig`, `src/unicode/grapheme.zig`,
//! and `src/unicode/main.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT), together with
//! `uucode` 0.2.0 (`src/grapheme.zig`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::unicode_table::{STAGE1, STAGE2, STAGE3};

/// Maximum valid Unicode scalar value (`U+10FFFF`).
pub const MAX_CODEPOINT: u32 = 0x10FFFF;

/// Grapheme cluster break class (control-free, matching `uucode.types.GraphemeBreakNoControl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GraphemeBreak {
    Other = 0,
    Prepend = 1,
    RegionalIndicator = 2,
    SpacingMark = 3,
    L = 4,
    V = 5,
    T = 6,
    Lv = 7,
    Lvt = 8,
    Zwj = 9,
    Zwnj = 10,
    ExtendedPictographic = 11,
    EmojiModifierBase = 12,
    EmojiModifier = 13,
    IndicConjunctBreakExtend = 14,
    IndicConjunctBreakLinkerExtend = 15,
    IndicConjunctBreakLinkerOther = 16,
    IndicConjunctBreakConsonant = 17,
}

impl GraphemeBreak {
    const COUNT: usize = 18;

    #[inline]
    const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Other,
            1 => Self::Prepend,
            2 => Self::RegionalIndicator,
            3 => Self::SpacingMark,
            4 => Self::L,
            5 => Self::V,
            6 => Self::T,
            7 => Self::Lv,
            8 => Self::Lvt,
            9 => Self::Zwj,
            10 => Self::Zwnj,
            11 => Self::ExtendedPictographic,
            12 => Self::EmojiModifierBase,
            13 => Self::EmojiModifier,
            14 => Self::IndicConjunctBreakExtend,
            15 => Self::IndicConjunctBreakLinkerExtend,
            16 => Self::IndicConjunctBreakLinkerOther,
            17 => Self::IndicConjunctBreakConsonant,
            _ => Self::Other,
        }
    }

    #[inline]
    const fn is_extend(self) -> bool {
        matches!(
            self,
            Self::Zwnj | Self::IndicConjunctBreakExtend | Self::IndicConjunctBreakLinkerExtend
        )
    }

    #[inline]
    const fn is_extended_pictographic(self) -> bool {
        matches!(self, Self::ExtendedPictographic | Self::EmojiModifierBase)
    }

    #[inline]
    const fn is_incb_extend(self) -> bool {
        matches!(self, Self::IndicConjunctBreakExtend | Self::Zwj)
    }

    #[inline]
    const fn is_incb_linker(self) -> bool {
        matches!(
            self,
            Self::IndicConjunctBreakLinkerExtend | Self::IndicConjunctBreakLinkerOther
        )
    }
}

/// Bit-packed per-codepoint properties matching Ghostty `unicode/props.zig::Properties`.
///
/// Layout (16 bits):
/// - bits 0..2: `width` (`0`, `1`, or `2`)
/// - bit 2: `width_zero_in_grapheme`
/// - bits 3..8: `grapheme_break` (`GraphemeBreak as u8`)
/// - bit 8: `emoji_vs_base`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Properties(u16);

impl Properties {
    /// Out-of-range fallback matching Ghostty `props_uucode.zig`.
    pub const OUT_OF_RANGE: Self = Self::new(1, true, GraphemeBreak::Other, false);

    #[inline]
    pub const fn new(
        width: u8,
        width_zero_in_grapheme: bool,
        grapheme_break: GraphemeBreak,
        emoji_vs_base: bool,
    ) -> Self {
        let bits = ((width as u16) & 0x3)
            | ((width_zero_in_grapheme as u16) << 2)
            | (((grapheme_break as u8) as u16) << 3)
            | ((emoji_vs_base as u16) << 8);
        Self(bits)
    }

    /// Standalone terminal display width (`0`, `1`, or `2`).
    #[inline]
    pub const fn width(self) -> u8 {
        (self.0 & 0x3) as u8
    }

    /// Whether this codepoint contributes zero width when continuing a grapheme cluster.
    #[inline]
    pub const fn width_zero_in_grapheme(self) -> bool {
        (self.0 & (1 << 2)) != 0
    }

    /// Control-free grapheme break property.
    #[inline]
    pub const fn grapheme_break(self) -> GraphemeBreak {
        GraphemeBreak::from_u8(((self.0 >> 3) & 0x1F) as u8)
    }

    /// Whether this codepoint is a valid base for emoji variation selectors (`U+FE0E`/`U+FE0F`).
    #[inline]
    pub const fn emoji_vs_base(self) -> bool {
        (self.0 & (1 << 8)) != 0
    }
}

/// Bitset over 2-byte UTF-8 codepoints (`U+0000..=U+07FF`, indexed by `cp >> 6` = `b0 & 0x1F`
/// and bit `cp & 63` = `b1 & 0x3F`) where every set bit is guaranteed to have
/// `cp >= 0xA0`, `width == 1`, and `GraphemeBreak::Other` (verified exhaustively against
/// `unicode_table.rs` by unit test).
pub(crate) const NARROW_2BYTE_MASK: [u64; 32] = [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0xFFFF_BDFF_0000_0000,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0x0000_0000_0000_0000,
    0xFFFF_0000_0000_0000,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FC07,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF_FFFF,
    0x4000_0000_0001_FFFF,
    0xFFFF_FFFF_FFFF_FC49,
    0xFFFF_FFFF_E800_FFC0,
    0xFFFE_FFFF_0000_07FF,
    0xFFFF_FFFF_FFFF_FFFF,
    0xFFFF_C260_403F_FFFF,
    0x0000_FFFF_FFFD_7FFF,
    0xFFFF_FFFF_FFFF_F800,
    0xFFFE_003F_FFFF_FFFF,
    0xDFF0_07FF_FFFF_FFFF,
];

/// Bitset over 2-byte UTF-8 codepoints (`U+0000..=U+07FF`, indexed by `cp >> 6` = `b0 & 0x1F`
/// and bit `cp & 63` = `b1 & 0x3F`) where every set bit is guaranteed to have
/// `cp > 0xFF`, `width == 0`, `width_zero_in_grapheme == true`, and
/// `GraphemeBreak::IndicConjunctBreakExtend` (covering combining diacritics, Hebrew niqqud,
/// and Arabic harakat; verified exhaustively against `unicode_table.rs` by unit test).
pub(crate) const MARK_2BYTE_MASK: [u64; 32] = [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0xFFFF_FFFF_FFFF_FFFF,
    0x0000_FFFF_FFFF_FFFF,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_03F8,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0xBFFF_FFFF_FFFE_0000,
    0x0000_0000_0000_03B6,
    0x0000_0000_07FF_0000,
    0x0001_0000_FFFF_F800,
    0x0000_0000_0000_0000,
    0x0000_3D9F_9FC0_0000,
    0xFFFF_0000_0002_0000,
    0x0000_0000_0000_07FF,
    0x0001_FFC0_0000_0000,
    0x200F_F800_0000_0000,
];

/// Look up Ghostty's Unicode properties for `cp` in O(1) via the 3-stage table.
#[inline(always)]
pub fn properties(cp: u32) -> Properties {
    if cp > MAX_CODEPOINT {
        return Properties::OUT_OF_RANGE;
    }
    let hi = (cp >> 8) as usize;
    let lo = (cp & 0xFF) as usize;
    let s2_idx = STAGE1[hi] as usize + lo;
    let s3_idx = STAGE2[s2_idx] as usize;
    STAGE3[s3_idx]
}

/// Return the terminal display width (`0`, `1`, or `2`) of `cp`, matching
/// `ghostty_unicode_codepoint_width` across `0..=u32::MAX`.
#[inline]
pub fn codepoint_width(cp: u32) -> u8 {
    if (0x20..=0x7E).contains(&cp) {
        return 1;
    }
    properties(cp).width()
}

/// Stateful grapheme-break machine state matching `uucode.grapheme.BreakState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BreakState(u8);

impl BreakState {
    const BASE_DEFAULT: u8 = 0;
    const BASE_EXTENDED_PICTOGRAPHIC: u8 = 1;
    const BASE_REGIONAL_INDICATOR: u8 = 2;

    /// Initial break state.
    pub const DEFAULT: Self = Self(0);

    #[inline]
    const fn from_parts(after_linker: bool, base: u8) -> Self {
        Self((after_linker as u8) | (base << 1))
    }

    #[inline]
    const fn after_linker(self) -> bool {
        (self.0 & 1) != 0
    }

    #[inline]
    const fn base(self) -> u8 {
        (self.0 >> 1) & 0x3
    }

    #[inline]
    const fn raw(self) -> u8 {
        self.0 & 0x7
    }
}

/// Pure `const` implementation of `uucode.grapheme.computeGraphemeBreakNoControl`.
const fn compute_grapheme_break_no_control(
    gb1: GraphemeBreak,
    gb2: GraphemeBreak,
    state: BreakState,
) -> (bool, BreakState) {
    let after_linker = gb1.is_incb_linker() || (state.after_linker() && gb1.is_incb_extend());
    let next_after_linker = after_linker && gb2.is_incb_extend();
    let mut base = state.base();

    match base {
        BreakState::BASE_REGIONAL_INDICATOR => {
            if !matches!(gb1, GraphemeBreak::RegionalIndicator)
                || !matches!(gb2, GraphemeBreak::RegionalIndicator)
            {
                base = BreakState::BASE_DEFAULT;
            }
        }
        BreakState::BASE_EXTENDED_PICTOGRAPHIC => {
            let keep1 = matches!(
                gb1,
                GraphemeBreak::IndicConjunctBreakExtend
                    | GraphemeBreak::IndicConjunctBreakLinkerExtend
                    | GraphemeBreak::Zwnj
                    | GraphemeBreak::Zwj
                    | GraphemeBreak::ExtendedPictographic
                    | GraphemeBreak::EmojiModifierBase
                    | GraphemeBreak::EmojiModifier
            );
            if !keep1 {
                base = BreakState::BASE_DEFAULT;
            }
            let keep2 = matches!(
                gb2,
                GraphemeBreak::IndicConjunctBreakExtend
                    | GraphemeBreak::IndicConjunctBreakLinkerExtend
                    | GraphemeBreak::Zwnj
                    | GraphemeBreak::Zwj
                    | GraphemeBreak::ExtendedPictographic
                    | GraphemeBreak::EmojiModifierBase
                    | GraphemeBreak::EmojiModifier
            );
            if !keep2 {
                base = BreakState::BASE_DEFAULT;
            }
        }
        _ => {}
    }

    // GB6: L x (L | V | LV | LVT)
    if matches!(gb1, GraphemeBreak::L)
        && matches!(
            gb2,
            GraphemeBreak::L | GraphemeBreak::V | GraphemeBreak::Lv | GraphemeBreak::Lvt
        )
    {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB7: (LV | V) x (V | T)
    if matches!(gb1, GraphemeBreak::Lv | GraphemeBreak::V)
        && matches!(gb2, GraphemeBreak::V | GraphemeBreak::T)
    {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB8: (LVT | T) x T
    if matches!(gb1, GraphemeBreak::Lvt | GraphemeBreak::T) && matches!(gb2, GraphemeBreak::T) {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB9a: SpacingMark
    if matches!(gb2, GraphemeBreak::SpacingMark) {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB9b: Prepend
    if matches!(gb1, GraphemeBreak::Prepend) {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB9c: InCB=Linker InCB=Extend* x InCB=Consonant
    if after_linker && matches!(gb2, GraphemeBreak::IndicConjunctBreakConsonant) {
        return (
            false,
            BreakState::from_parts(next_after_linker, BreakState::BASE_DEFAULT),
        );
    }

    // GB11: Emoji ZWJ sequence and Emoji modifier sequence (UTS #51)
    if gb1.is_extended_pictographic() {
        if gb2.is_extend() || matches!(gb2, GraphemeBreak::Zwj) {
            return (
                false,
                BreakState::from_parts(next_after_linker, BreakState::BASE_EXTENDED_PICTOGRAPHIC),
            );
        }
        if matches!(gb1, GraphemeBreak::EmojiModifierBase)
            && matches!(gb2, GraphemeBreak::EmojiModifier)
        {
            return (
                false,
                BreakState::from_parts(next_after_linker, BreakState::BASE_EXTENDED_PICTOGRAPHIC),
            );
        }
    } else if base == BreakState::BASE_EXTENDED_PICTOGRAPHIC {
        if (gb1.is_extend() || matches!(gb1, GraphemeBreak::EmojiModifier))
            && (gb2.is_extend() || matches!(gb2, GraphemeBreak::Zwj))
        {
            return (false, BreakState::from_parts(next_after_linker, base));
        } else if matches!(gb1, GraphemeBreak::Zwj) && gb2.is_extended_pictographic() {
            return (
                false,
                BreakState::from_parts(next_after_linker, BreakState::BASE_DEFAULT),
            );
        } else {
            base = BreakState::BASE_DEFAULT;
        }
    }

    // GB12 and GB13: Regional Indicator
    if matches!(gb1, GraphemeBreak::RegionalIndicator)
        && matches!(gb2, GraphemeBreak::RegionalIndicator)
    {
        if base == BreakState::BASE_DEFAULT {
            return (
                false,
                BreakState::from_parts(next_after_linker, BreakState::BASE_REGIONAL_INDICATOR),
            );
        } else {
            return (
                true,
                BreakState::from_parts(next_after_linker, BreakState::BASE_DEFAULT),
            );
        }
    }

    // GB9: x (Extend | ZWJ)
    if gb2.is_extend() || matches!(gb2, GraphemeBreak::Zwj) {
        return (false, BreakState::from_parts(next_after_linker, base));
    }

    // GB999: Otherwise, break everywhere
    (true, BreakState::from_parts(next_after_linker, base))
}

/// Precomputed 8 KiB lookup table matching Ghostty `grapheme.zig::Precompute`.
///
/// Key: `(gb2 << 8) | (gb1 << 3) | state` (13 bits -> 8192 entries).
/// Value: `(is_break as u8) | (next_state.raw() << 1)`.
const GRAPHEME_BREAK_TABLE: [u8; 8192] = {
    let mut table = [0u8; 8192];
    let mut st = 0u8;
    while st < 6 {
        let mut g1 = 0usize;
        while g1 < GraphemeBreak::COUNT {
            let mut g2 = 0usize;
            while g2 < GraphemeBreak::COUNT {
                let (brk, next_st) = compute_grapheme_break_no_control(
                    GraphemeBreak::from_u8(g1 as u8),
                    GraphemeBreak::from_u8(g2 as u8),
                    BreakState(st),
                );
                let idx = (g2 << 8) | (g1 << 3) | (st as usize);
                table[idx] = (brk as u8) | (next_st.raw() << 1);
                g2 += 1;
            }
            g1 += 1;
        }
        st += 1;
    }
    table
};

/// Return `true` if there is a grapheme cluster break between `gb1` and `gb2`,
/// advancing `state` in place (O(1) table lookup).
#[inline]
pub fn grapheme_break(gb1: GraphemeBreak, gb2: GraphemeBreak, state: &mut BreakState) -> bool {
    let idx = ((gb2 as usize) << 8) | ((gb1 as usize) << 3) | (state.raw() as usize);
    let val = GRAPHEME_BREAK_TABLE[idx];
    *state = BreakState(val >> 1);
    (val & 1) != 0
}

/// Width change requested by a codepoint continuing a grapheme cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphemeWidthEffect {
    /// Invalid emoji variation selector: do not append and restore break state.
    Ignore,
    /// Append the codepoint without changing cluster width.
    NoChange,
    /// Widen the cluster to 2 cells.
    Wide,
    /// Narrow the cluster to 1 cell.
    Narrow,
}

/// Shared width-decision kernel for streaming terminal print and `grapheme_width`.
#[inline]
pub fn grapheme_width_effect(prev: u32, cp: u32) -> GraphemeWidthEffect {
    if cp == 0xFE0F || cp == 0xFE0E {
        let prev_props = properties(prev);
        if !prev_props.emoji_vs_base() {
            return GraphemeWidthEffect::Ignore;
        }
        return if cp == 0xFE0F {
            GraphemeWidthEffect::Wide
        } else {
            GraphemeWidthEffect::Narrow
        };
    }
    if !properties(cp).width_zero_in_grapheme() {
        return GraphemeWidthEffect::Wide;
    }
    GraphemeWidthEffect::NoChange
}

/// Result of measuring the first grapheme cluster in a codepoint slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphemeWidth {
    /// Number of codepoints consumed from the input slice.
    pub len: usize,
    /// Display width in terminal cells (`0`, `1`, or `2`).
    pub width: u8,
}

/// Measure the first grapheme cluster in `cps` using Ghostty's mode-2027 segmentation
/// and width rules (matching `ghostty_unicode_grapheme_width`).
pub fn grapheme_width(cps: &[u32]) -> GraphemeWidth {
    if cps.is_empty() {
        return GraphemeWidth { len: 0, width: 0 };
    }
    if cps[0] > MAX_CODEPOINT {
        return GraphemeWidth { len: 1, width: 1 };
    }

    let mut len = 1usize;
    let mut prev = cps[0];
    let mut width = properties(prev).width();
    let mut state = BreakState::DEFAULT;

    while len < cps.len() {
        let cp = cps[len];
        if cp > MAX_CODEPOINT {
            break;
        }
        let state_before = state;
        if grapheme_break(
            properties(prev).grapheme_break(),
            properties(cp).grapheme_break(),
            &mut state,
        ) {
            break;
        }
        match grapheme_width_effect(prev, cp) {
            GraphemeWidthEffect::Ignore => state = state_before,
            GraphemeWidthEffect::NoChange => prev = cp,
            GraphemeWidthEffect::Wide => {
                width = 2;
                prev = cp;
            }
            GraphemeWidthEffect::Narrow => {
                width = 1;
                prev = cp;
            }
        }
        len += 1;
    }

    GraphemeWidth { len, width }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Translated from Ghostty `src/unicode/grapheme.zig` (8 tests).

    #[test]
    fn grapheme_break_emoji_modifier() {
        // Emoji and modifier
        let mut state = BreakState::DEFAULT;
        assert!(!grapheme_break(
            properties(0x261D).grapheme_break(),
            properties(0x1F3FF).grapheme_break(),
            &mut state,
        ));

        // Non-emoji and emoji modifier
        let mut state = BreakState::DEFAULT;
        assert!(grapheme_break(
            properties(0x22).grapheme_break(),
            properties(0x1F3FF).grapheme_break(),
            &mut state,
        ));
    }

    #[test]
    fn long_emoji_zwj_sequences() {
        let mut state = BreakState::DEFAULT;
        // 👩‍👩‍👧‍👦_
        let cps = [
            0x1F469u32,
            0x200D,
            0x1F469,
            0x200D,
            0x1F467,
            0x200D,
            0x1F466,
            b'_' as u32,
        ];
        for i in 0..cps.len() - 1 {
            let brk = grapheme_break(
                properties(cps[i]).grapheme_break(),
                properties(cps[i + 1]).grapheme_break(),
                &mut state,
            );
            if i + 2 == cps.len() {
                assert!(brk, "expected break before trailing '_'");
            } else {
                assert!(!brk, "unexpected break at pair {i}");
            }
        }
    }

    #[test]
    fn grapheme_width_variation_selectors() {
        assert_eq!(
            grapheme_width_effect(0x2764, 0xFE0F),
            GraphemeWidthEffect::Wide
        );
        assert_eq!(
            grapheme_width_effect(0x23, 0xFE0E),
            GraphemeWidthEffect::Narrow
        );
        assert_eq!(
            grapheme_width_effect('x' as u32, 0xFE0F),
            GraphemeWidthEffect::Ignore
        );

        assert_eq!(
            grapheme_width(&[0x2764, 0xFE0F]),
            GraphemeWidth { len: 2, width: 2 }
        );
        assert_eq!(
            grapheme_width(&[0x23, 0xFE0F]),
            GraphemeWidth { len: 2, width: 2 }
        );
        assert_eq!(
            grapheme_width(&['x' as u32, 0xFE0F]),
            GraphemeWidth { len: 2, width: 1 }
        );
        assert_eq!(
            grapheme_width(&['x' as u32, 0xFE0F, 0xFE0F]),
            GraphemeWidth { len: 3, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x23, 0xFE0E]),
            GraphemeWidth { len: 2, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x231A, 0xFE0E]),
            GraphemeWidth { len: 2, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x231A, 0xFE0E, 0xFE0F]),
            GraphemeWidth { len: 3, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x1F3F4, 0x200D, 0x2620, 0xFE0F]),
            GraphemeWidth { len: 4, width: 2 }
        );
    }

    #[test]
    fn grapheme_width_emoji_sequences() {
        assert_eq!(
            grapheme_width(&[0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467]),
            GraphemeWidth { len: 5, width: 2 }
        );
        assert_eq!(
            grapheme_width(&[0x23, 0xFE0F, 0x20E3]),
            GraphemeWidth { len: 3, width: 2 }
        );
        assert_eq!(
            grapheme_width(&['1' as u32, 0x20E3]),
            GraphemeWidth { len: 2, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x1F44B, 0x1F3FF]),
            GraphemeWidth { len: 2, width: 2 }
        );
    }

    #[test]
    fn grapheme_width_emoji_modifiers_widen_text_default_bases() {
        let bases = [
            0x261Du32, 0x26F9, 0x270C, 0x270D, 0x1F3CB, 0x1F3CC, 0x1F574, 0x1F575, 0x1F590,
        ];
        for base in bases {
            assert_eq!(grapheme_width(&[base]), GraphemeWidth { len: 1, width: 1 });
            for modifier in 0x1F3FB..=0x1F3FF {
                assert_eq!(
                    grapheme_width_effect(base, modifier),
                    GraphemeWidthEffect::Wide
                );
                assert_eq!(
                    grapheme_width(&[base, modifier]),
                    GraphemeWidth { len: 2, width: 2 }
                );
            }
        }
        assert_eq!(
            grapheme_width(&['a' as u32, 0x1F3FB]),
            GraphemeWidth { len: 1, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x1F3FB]),
            GraphemeWidth { len: 1, width: 2 }
        );
        assert_eq!(
            grapheme_width(&[0x0600, 'a' as u32]),
            GraphemeWidth { len: 2, width: 2 }
        );
        assert_eq!(
            grapheme_width(&[0x0600, 0x1F3FB]),
            GraphemeWidth { len: 2, width: 2 }
        );
    }

    #[test]
    fn grapheme_width_spacing_marks_can_widen_narrow_clusters() {
        let mut mark = None;
        for cp in 0..=MAX_CODEPOINT {
            let p = properties(cp);
            if p.width() != 1 || p.width_zero_in_grapheme() {
                continue;
            }
            let mut state = BreakState::DEFAULT;
            if !grapheme_break(
                properties('a' as u32).grapheme_break(),
                p.grapheme_break(),
                &mut state,
            ) {
                mark = Some(cp);
                break;
            }
        }
        let cp = mark.expect("expected at least one spacing mark");
        assert_eq!(properties(cp).width(), 1);
        assert!(!properties(cp).width_zero_in_grapheme());
        assert_eq!(
            grapheme_width(&['a' as u32, cp]),
            GraphemeWidth { len: 2, width: 2 }
        );
    }

    #[test]
    fn grapheme_width_segmentation() {
        assert_eq!(
            grapheme_width(&['a' as u32]),
            GraphemeWidth { len: 1, width: 1 }
        );
        assert_eq!(
            grapheme_width(&['a' as u32, 'b' as u32]),
            GraphemeWidth { len: 1, width: 1 }
        );
        assert_eq!(
            grapheme_width(&[0x1F1E6, 0x1F1E7, 0x1F1E8]),
            GraphemeWidth { len: 2, width: 2 }
        );
        assert_eq!(
            grapheme_width(&[0x1F1E8]),
            GraphemeWidth { len: 1, width: 2 }
        );
        assert_eq!(grapheme_width(&[]), GraphemeWidth { len: 0, width: 0 });
        assert_eq!(
            grapheme_width(&[0x0301, 0x0302]),
            GraphemeWidth { len: 2, width: 0 }
        );
    }

    #[test]
    fn grapheme_width_u32_invalid_codepoints_stand_alone() {
        assert_eq!(
            grapheme_width(&[0x110000, 0x0301]),
            GraphemeWidth { len: 1, width: 1 }
        );
        assert_eq!(
            grapheme_width(&['a' as u32, 0x110000]),
            GraphemeWidth { len: 1, width: 1 }
        );
    }

    #[test]
    fn narrow_2byte_mask_matches_unicode_table_exhaustively() {
        for cp in 0u32..0x0800 {
            let p = properties(cp);
            let expected_narrow =
                cp >= 0xA0 && p.width() == 1 && p.grapheme_break() == GraphemeBreak::Other;
            let actual_narrow = ((NARROW_2BYTE_MASK[(cp >> 6) as usize] >> (cp & 63)) & 1) != 0;
            assert_eq!(
                actual_narrow, expected_narrow,
                "narrow mismatch at U+{cp:04X}"
            );

            let expected_mark = cp > 0xFF
                && p.width() == 0
                && p.width_zero_in_grapheme()
                && p.grapheme_break() == GraphemeBreak::IndicConjunctBreakExtend;
            let actual_mark = ((MARK_2BYTE_MASK[(cp >> 6) as usize] >> (cp & 63)) & 1) != 0;
            assert_eq!(actual_mark, expected_mark, "mark mismatch at U+{cp:04X}");
        }
    }
}
