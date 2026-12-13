//! Provisional codepoint display width table for the S1 prototype.
//!
//! NOTE: This table is provisional. Milestone T1 will replace it with a
//! 3-stage lookup table generated from Ghostty's `uucode`-based Unicode data
//! (`src/unicode/`) so every codepoint and mode-2027 grapheme cluster matches
//! `libghostty-vt` identically.

/// Return the provisional terminal cell width (0, 1, or 2) of a Unicode codepoint.
#[inline]
pub fn codepoint_width(cp: u32) -> u8 {
    // Fast path for printable ASCII.
    if (0x20..=0x7E).contains(&cp) {
        return 1;
    }
    // C0, DEL, C1 controls.
    if cp < 0x20 || (0x7F..=0x9F).contains(&cp) {
        return 0;
    }
    // Surrogates.
    if (0xD800..=0xDFFF).contains(&cp) {
        return 0;
    }
    // Common zero-width combining marks, format characters, ZWJ, variation selectors.
    if matches!(
        cp,
        0x00AD
            | 0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFEFF
            | 0xE0100..=0xE01EF
    ) {
        return 0;
    }
    // East Asian Wide / Fullwidth, Hangul, CJK, common Emoji, Regional Indicators.
    if matches!(
        cp,
        0x1100..=0x115F
            | 0x231A..=0x231B
            | 0x2329..=0x232A
            | 0x23E9..=0x23EC
            | 0x23F0
            | 0x23F3
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0xA4CF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F1E6..=0x1F1FF
            | 0x1F300..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F900..=0x1FAFF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    ) {
        return 2;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_widths() {
        assert_eq!(codepoint_width('a' as u32), 1);
        assert_eq!(codepoint_width(0x00), 0);
        assert_eq!(codepoint_width(0x0301), 0);
        assert_eq!(codepoint_width('中' as u32), 2);
        assert_eq!(codepoint_width('😄' as u32), 2);
        assert_eq!(codepoint_width(0x110000), 1);
    }
}
