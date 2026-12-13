//! SGR (Select Graphic Rendition) attribute parser.
//!
//! Translated from Ghostty's `src/terminal/sgr.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::parser::MAX_PARAMS;

/// 24-bit sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Underline style variants matching `GhosttySgrUnderline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Underline {
    None = 0,
    Single = 1,
    Double = 2,
    Curly = 3,
    Dotted = 4,
    Dashed = 5,
}

/// A parsed SGR attribute referencing the parser's parameter slice when unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute<'a> {
    Unset,
    Unknown { full: &'a [u16], partial: &'a [u16] },
    Bold,
    ResetBold,
    Italic,
    ResetItalic,
    Faint,
    Underline(Underline),
    UnderlineColor(Rgb),
    UnderlineColor256(u8),
    ResetUnderlineColor,
    Overline,
    ResetOverline,
    Blink,
    ResetBlink,
    Inverse,
    ResetInverse,
    Invisible,
    ResetInvisible,
    Strikethrough,
    ResetStrikethrough,
    DirectColorFg(Rgb),
    DirectColorBg(Rgb),
    Bg8(u8),
    Fg8(u8),
    ResetFg,
    ResetBg,
    BrightBg8(u8),
    BrightFg8(u8),
    Bg256(u8),
    Fg256(u8),
}

/// Streaming SGR attribute parser over a CSI parameter slice and colon separator bitset.
#[derive(Debug, Clone, Default)]
pub struct SgrParser<'a> {
    params: &'a [u16],
    params_sep: u32,
    idx: usize,
}

impl<'a> SgrParser<'a> {
    /// Create a parser over `params` with colon-separator bitset `params_sep`
    /// (bit `i` set means parameter `i` was followed by `:`).
    pub const fn new(params: &'a [u16], params_sep: u32) -> Self {
        Self {
            params,
            params_sep,
            idx: 0,
        }
    }

    /// Reset iteration back to the first parameter.
    #[inline]
    pub fn reset(&mut self) {
        self.idx = 0;
    }

    #[inline]
    fn is_colon_at(&self, index: usize) -> bool {
        index < MAX_PARAMS && (self.params_sep & (1u32 << index)) != 0
    }

    fn count_colon(&self) -> usize {
        let mut count = 0usize;
        let mut idx = self.idx;
        while idx + 1 < self.params.len() && self.is_colon_at(idx) {
            count += 1;
            idx += 1;
        }
        count
    }

    fn consume_unknown_colon(&mut self) {
        let count = self.count_colon();
        self.idx = (self.idx + count + 1).min(self.params.len());
    }

    fn parse_direct_color(
        &mut self,
        slice: &'a [u16],
        colon: bool,
        make: fn(Rgb) -> Attribute<'a>,
    ) -> Option<Attribute<'a>> {
        if slice.len() < 5 {
            return None;
        }
        debug_assert_eq!(slice[1], 2);

        if !colon {
            self.idx += 4;
            return Some(make(Rgb {
                r: slice[2] as u8,
                g: slice[3] as u8,
                b: slice[4] as u8,
            }));
        }

        match self.count_colon() {
            3 => {
                self.idx += 4;
                Some(make(Rgb {
                    r: slice[2] as u8,
                    g: slice[3] as u8,
                    b: slice[4] as u8,
                }))
            }
            4 => {
                if slice.len() < 6 {
                    self.consume_unknown_colon();
                    return None;
                }
                self.idx += 5;
                Some(make(Rgb {
                    r: slice[3] as u8,
                    g: slice[4] as u8,
                    b: slice[5] as u8,
                }))
            }
            _ => {
                self.consume_unknown_colon();
                None
            }
        }
    }

    /// Yield the next `Attribute`, or `None` when all parameters are consumed.
    pub fn next_attr(&mut self) -> Option<Attribute<'a>> {
        if self.idx >= self.params.len() {
            let was_zero = self.idx == 0;
            self.idx += 1;
            return if was_zero {
                Some(Attribute::Unset)
            } else {
                None
            };
        }

        let slice = &self.params[self.idx..];
        let colon = self.is_colon_at(self.idx);
        self.idx += 1;

        if slice.is_empty() {
            return None;
        }

        if colon && !matches!(slice[0], 4 | 38 | 48 | 58) {
            let start = self.idx;
            while self.idx < self.params.len() && self.is_colon_at(self.idx) {
                self.idx += 1;
            }
            self.idx = (self.idx + 1).min(self.params.len());
            let partial_len = (self.idx - start + 1).min(slice.len());
            return Some(Attribute::Unknown {
                full: self.params,
                partial: &slice[..partial_len],
            });
        }

        match slice[0] {
            0 => return Some(Attribute::Unset),
            1 => return Some(Attribute::Bold),
            2 => return Some(Attribute::Faint),
            3 => return Some(Attribute::Italic),
            4 => {
                if colon {
                    if slice.len() >= 2 {
                        if self.is_colon_at(self.idx) {
                            self.consume_unknown_colon();
                        } else {
                            self.idx += 1;
                            let style = match slice[1] {
                                0 => Underline::None,
                                1 => Underline::Single,
                                2 => Underline::Double,
                                3 => Underline::Curly,
                                4 => Underline::Dotted,
                                5 => Underline::Dashed,
                                _ => Underline::Single,
                            };
                            return Some(Attribute::Underline(style));
                        }
                    }
                } else {
                    return Some(Attribute::Underline(Underline::Single));
                }
            }
            5 | 6 => return Some(Attribute::Blink),
            7 => return Some(Attribute::Inverse),
            8 => return Some(Attribute::Invisible),
            9 => return Some(Attribute::Strikethrough),
            21 => return Some(Attribute::Underline(Underline::Double)),
            22 => return Some(Attribute::ResetBold),
            23 => return Some(Attribute::ResetItalic),
            24 => return Some(Attribute::Underline(Underline::None)),
            25 => return Some(Attribute::ResetBlink),
            27 => return Some(Attribute::ResetInverse),
            28 => return Some(Attribute::ResetInvisible),
            29 => return Some(Attribute::ResetStrikethrough),
            30..=37 => return Some(Attribute::Fg8((slice[0] - 30) as u8)),
            38 => {
                if slice.len() >= 2 {
                    match slice[1] {
                        2 => {
                            if let Some(a) =
                                self.parse_direct_color(slice, colon, Attribute::DirectColorFg)
                            {
                                return Some(a);
                            }
                        }
                        5 if slice.len() >= 3 => {
                            self.idx += 2;
                            return Some(Attribute::Fg256(slice[2] as u8));
                        }
                        _ => {}
                    }
                }
            }
            39 => return Some(Attribute::ResetFg),
            40..=47 => return Some(Attribute::Bg8((slice[0] - 40) as u8)),
            48 => {
                if slice.len() >= 2 {
                    match slice[1] {
                        2 => {
                            if let Some(a) =
                                self.parse_direct_color(slice, colon, Attribute::DirectColorBg)
                            {
                                return Some(a);
                            }
                        }
                        5 if slice.len() >= 3 => {
                            self.idx += 2;
                            return Some(Attribute::Bg256(slice[2] as u8));
                        }
                        _ => {}
                    }
                }
            }
            49 => return Some(Attribute::ResetBg),
            53 => return Some(Attribute::Overline),
            55 => return Some(Attribute::ResetOverline),
            58 => {
                if slice.len() >= 2 {
                    match slice[1] {
                        2 => {
                            if let Some(a) =
                                self.parse_direct_color(slice, colon, Attribute::UnderlineColor)
                            {
                                return Some(a);
                            }
                        }
                        5 if slice.len() >= 3 => {
                            self.idx += 2;
                            return Some(Attribute::UnderlineColor256(slice[2] as u8));
                        }
                        _ => {}
                    }
                }
            }
            59 => return Some(Attribute::ResetUnderlineColor),
            // Match Ghostty (`sgr.zig`): 90..=97 map to palette indices 8..=15.
            90..=97 => return Some(Attribute::BrightFg8((slice[0] - 82) as u8)),
            100..=107 => return Some(Attribute::BrightBg8((slice[0] - 92) as u8)),
            _ => {}
        }

        Some(Attribute::Unknown {
            full: self.params,
            partial: slice,
        })
    }
}

impl<'a> Iterator for SgrParser<'a> {
    type Item = Attribute<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_attr()
    }
}

/// Advance one SGR attribute step starting from `idx`, returning `(attribute, next_idx)`.
///
/// Useful for FFI handles that own `Vec<u16>` and cannot hold self-referential borrows.
pub fn step_at<'a>(
    params: &'a [u16],
    params_sep: u32,
    idx: usize,
) -> (Option<Attribute<'a>>, usize) {
    let mut p = SgrParser {
        params,
        params_sep,
        idx,
    };
    let attr = p.next_attr();
    (attr, p.idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_params_yields_single_unset() {
        let mut p = SgrParser::new(&[], 0);
        assert_eq!(p.next(), Some(Attribute::Unset));
        assert_eq!(p.next(), None);
        assert_eq!(p.next(), None);
    }

    #[test]
    fn parses_direct_and_colon_colors() {
        let params = [4, 3, 38, 2, 0, 255, 128, 64, 48, 5, 200];
        let sep = (1 << 0) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6);
        let attrs: Vec<_> = SgrParser::new(&params, sep).collect();
        assert_eq!(
            attrs,
            vec![
                Attribute::Underline(Underline::Curly),
                Attribute::DirectColorFg(Rgb {
                    r: 255,
                    g: 128,
                    b: 64
                }),
                Attribute::Bg256(200),
            ]
        );
    }

    #[test]
    fn unsupported_colon_consumes_group_and_continues() {
        let params = [0, 4, 2, 1];
        let sep = (1 << 0) | (1 << 1);
        let attrs: Vec<_> = SgrParser::new(&params, sep).collect();
        assert_eq!(
            attrs,
            vec![
                Attribute::Unknown {
                    full: &params,
                    partial: &[0, 4, 2],
                },
                Attribute::Bold,
            ]
        );
    }
}
