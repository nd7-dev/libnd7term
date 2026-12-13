//! Codepoint display width helpers backed by the 3-stage Unicode LUT (`crate::unicode`).

/// Return the terminal display width (`0`, `1`, or `2`) of a Unicode codepoint,
/// matching `libghostty-vt` 1.1.0 across `0..=u32::MAX` (ADR-0006).
#[inline]
pub fn codepoint_width(cp: u32) -> u8 {
    crate::unicode::codepoint_width(cp)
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
