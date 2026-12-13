//! Terminal size report encoding (mode 2048 and XTWINOPS `CSI 14/16/18/19 t`).
//!
//! Translated from Ghostty's `src/terminal/size_report.zig`
//! (pinned reference: tag `vt-1.1.0`, commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::fmt::Write;

/// Output formats for terminal size reports written to the PTY.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// In-band size reports (DEC mode 2048): `CSI 48 ; rows ; cols ; height_px ; width_px t`.
    Mode2048 = 0,
    /// XTWINOPS: text area size in pixels (`CSI 4 ; height_px ; width_px t`).
    Csi14T = 1,
    /// XTWINOPS: cell size in pixels (`CSI 6 ; cell_height ; cell_width t`).
    Csi16T = 2,
    /// XTWINOPS: text area size in characters (`CSI 8 ; rows ; cols t`).
    Csi18T = 3,
    /// XTWINOPS: screen size in characters (`CSI 9 ; rows ; cols t`).
    Csi19T = 4,
}

impl Style {
    #[inline]
    pub const fn from_i32(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Mode2048),
            1 => Some(Self::Csi14T),
            2 => Some(Self::Csi16T),
            3 => Some(Self::Csi18T),
            4 => Some(Self::Csi19T),
            _ => None,
        }
    }
}

/// Runtime size values used to encode terminal size reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub columns: u16,
    pub cell_width: u32,
    pub cell_height: u32,
}

impl Size {
    #[inline]
    pub const fn width_pixels(self) -> u64 {
        (self.columns as u64) * (self.cell_width as u64)
    }

    #[inline]
    pub const fn height_pixels(self) -> u64 {
        (self.rows as u64) * (self.cell_height as u64)
    }
}

/// Encode a terminal size report sequence into a `String`.
pub fn encode_string(style: Style, size: Size) -> String {
    let mut s = String::with_capacity(64);
    match style {
        Style::Mode2048 => {
            let _ = write!(
                s,
                "\x1b[48;{};{};{};{}t",
                size.rows,
                size.columns,
                size.height_pixels(),
                size.width_pixels(),
            );
        }
        Style::Csi14T => {
            let _ = write!(
                s,
                "\x1b[4;{};{}t",
                size.height_pixels(),
                size.width_pixels()
            );
        }
        Style::Csi16T => {
            let _ = write!(s, "\x1b[6;{};{}t", size.cell_height, size.cell_width);
        }
        Style::Csi18T => {
            let _ = write!(s, "\x1b[8;{};{}t", size.rows, size.columns);
        }
        Style::Csi19T => {
            let _ = write!(s, "\x1b[9;{};{}t", size.rows, size.columns);
        }
    }
    s
}

/// Encode into `out`, returning `Ok(written)` or `Err(required_len)` if `out` is too small.
pub fn encode(style: Style, size: Size, out: &mut [u8]) -> Result<usize, usize> {
    let encoded = encode_string(style, size);
    let bytes = encoded.as_bytes();
    if out.len() < bytes.len() {
        return Err(bytes.len());
    }
    out[..bytes.len()].copy_from_slice(bytes);
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Size {
        Size {
            rows: 24,
            columns: 80,
            cell_width: 9,
            cell_height: 18,
        }
    }

    #[test]
    fn encodes_all_five_styles_and_max_values() {
        assert_eq!(
            encode_string(Style::Mode2048, sample()),
            "\x1b[48;24;80;432;720t"
        );
        assert_eq!(encode_string(Style::Csi14T, sample()), "\x1b[4;432;720t");
        assert_eq!(encode_string(Style::Csi16T, sample()), "\x1b[6;18;9t");
        assert_eq!(encode_string(Style::Csi18T, sample()), "\x1b[8;24;80t");
        assert_eq!(encode_string(Style::Csi19T, sample()), "\x1b[9;24;80t");

        let max = Size {
            rows: u16::MAX,
            columns: u16::MAX,
            cell_width: u32::MAX,
            cell_height: u32::MAX,
        };
        assert_eq!(
            encode_string(Style::Mode2048, max),
            "\x1b[48;65535;65535;281470681677825;281470681677825t"
        );
    }
}
