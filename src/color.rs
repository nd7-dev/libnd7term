//! Terminal color types, 256-color palette generation, X11/RGB/OSC color parsing,
//! WCAG contrast & luminance, and color scheme reporting.
//!
//! Translated from Ghostty's `src/terminal/{color,x11_color,fraction}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::CStr;

use crate::x11_color_table::{X11_ENTRIES as RAW_X11_ENTRIES, X11_LOOKUP};

/// All X11 color entries in exact `rgb.txt` file order (`(name, r, g, b)`).
pub const X11_ENTRIES: &[(&CStr, u8, u8, u8)] = &RAW_X11_ENTRIES;

/// 24-bit RGB color (matching Ghostty `color.RGB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// 256-entry terminal color palette.
pub type Palette = [Rgb; 256];

/// 256-bit palette index mask (4 x `u64`, bit `i` = `bits[i >> 6] & (1 << (i & 63))`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PaletteMask {
    pub bits: [u64; 4],
}

impl PaletteMask {
    pub const EMPTY: Self = Self { bits: [0; 4] };

    #[inline]
    pub const fn is_set(&self, idx: usize) -> bool {
        if idx >= 256 {
            return false;
        }
        ((self.bits[idx >> 6] >> (idx & 63)) & 1) != 0
    }

    #[inline]
    pub fn set(&mut self, idx: usize) {
        if idx < 256 {
            self.bits[idx >> 6] |= 1u64 << (idx & 63);
        }
    }

    #[inline]
    pub fn unset(&mut self, idx: usize) {
        if idx < 256 {
            self.bits[idx >> 6] &= !(1u64 << (idx & 63));
        }
    }

    #[inline]
    pub const fn count(&self) -> usize {
        (self.bits[0].count_ones()
            + self.bits[1].count_ones()
            + self.bits[2].count_ones()
            + self.bits[3].count_ones()) as usize
    }
}

/// Default 256-color palette matching Ghostty `color.default`.
pub const DEFAULT_PALETTE: Palette = {
    let mut result = [Rgb { r: 0, g: 0, b: 0 }; 256];
    let base16: [Rgb; 16] = [
        Rgb {
            r: 0x1D,
            g: 0x1F,
            b: 0x21,
        }, // black
        Rgb {
            r: 0xCC,
            g: 0x66,
            b: 0x66,
        }, // red
        Rgb {
            r: 0xB5,
            g: 0xBD,
            b: 0x68,
        }, // green
        Rgb {
            r: 0xF0,
            g: 0xC6,
            b: 0x74,
        }, // yellow
        Rgb {
            r: 0x81,
            g: 0xA2,
            b: 0xBE,
        }, // blue
        Rgb {
            r: 0xB2,
            g: 0x94,
            b: 0xBB,
        }, // magenta
        Rgb {
            r: 0x8A,
            g: 0xBE,
            b: 0xB7,
        }, // cyan
        Rgb {
            r: 0xC5,
            g: 0xC8,
            b: 0xC6,
        }, // white
        Rgb {
            r: 0x66,
            g: 0x66,
            b: 0x66,
        }, // bright_black
        Rgb {
            r: 0xD5,
            g: 0x4E,
            b: 0x53,
        }, // bright_red
        Rgb {
            r: 0xB9,
            g: 0xCA,
            b: 0x4A,
        }, // bright_green
        Rgb {
            r: 0xE7,
            g: 0xC5,
            b: 0x47,
        }, // bright_yellow
        Rgb {
            r: 0x7A,
            g: 0xA6,
            b: 0xDA,
        }, // bright_blue
        Rgb {
            r: 0xC3,
            g: 0x97,
            b: 0xD8,
        }, // bright_magenta
        Rgb {
            r: 0x70,
            g: 0xC0,
            b: 0xB1,
        }, // bright_cyan
        Rgb {
            r: 0xEA,
            g: 0xEA,
            b: 0xEA,
        }, // bright_white
    ];

    let mut i: usize = 0;
    while i < 16 {
        result[i] = base16[i];
        i += 1;
    }

    let mut r: u8 = 0;
    while r < 6 {
        let mut g: u8 = 0;
        while g < 6 {
            let mut b: u8 = 0;
            while b < 6 {
                result[i] = Rgb {
                    r: if r == 0 { 0 } else { r * 40 + 55 },
                    g: if g == 0 { 0 } else { g * 40 + 55 },
                    b: if b == 0 { 0 } else { b * 40 + 55 },
                };
                i += 1;
                b += 1;
            }
            g += 1;
        }
        r += 1;
    }

    let mut gray: u8 = 0;
    while gray < 24 {
        let value = gray * 10 + 8;
        result[232 + gray as usize] = Rgb {
            r: value,
            g: value,
            b: value,
        };
        gray += 1;
    }

    result
};

/// Dynamic palette supporting OSC 4 overrides and OSC 104 resets while preserving
/// user-configured default palette entries (matches Ghostty `color.DynamicPalette`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicPalette {
    pub current: Palette,
    pub original: Palette,
    pub mask: PaletteMask,
}

impl Default for DynamicPalette {
    fn default() -> Self {
        Self {
            current: DEFAULT_PALETTE,
            original: DEFAULT_PALETTE,
            mask: PaletteMask::EMPTY,
        }
    }
}

impl DynamicPalette {
    pub fn set(&mut self, idx: u8, color: Rgb) {
        self.current[usize::from(idx)] = color;
        self.mask.set(usize::from(idx));
    }

    pub fn reset(&mut self, idx: u8) {
        let i = usize::from(idx);
        self.current[i] = self.original[i];
        self.mask.unset(i);
    }

    pub fn reset_all(&mut self) {
        self.current = self.original;
        self.mask = PaletteMask::EMPTY;
    }

    /// Change the default palette while preserving explicitly overridden entries.
    pub fn change_default(&mut self, def: Palette) {
        self.original = def;
        if self.mask.count() == 0 {
            self.current = def;
            return;
        }
        for (i, &c) in def.iter().enumerate() {
            if !self.mask.is_set(i) {
                self.current[i] = c;
            }
        }
    }

    /// Reset default palette back to `DEFAULT_PALETTE`, preserving overrides.
    pub fn reset_default(&mut self) {
        self.change_default(DEFAULT_PALETTE);
    }
}

/// Dynamic RGB color with separate default and OSC override (matches Ghostty `color.DynamicRGB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DynamicRgb {
    pub override_val: Option<Rgb>,
    pub default: Option<Rgb>,
}

impl DynamicRgb {
    pub const UNSET: Self = Self {
        override_val: None,
        default: None,
    };

    #[inline]
    pub const fn get(&self) -> Option<Rgb> {
        match self.override_val {
            Some(c) => Some(c),
            None => self.default,
        }
    }

    #[inline]
    pub fn set(&mut self, color: Rgb) {
        self.override_val = Some(color);
    }

    #[inline]
    pub fn reset(&mut self) {
        self.override_val = None;
    }
}

/// Trim leading and trailing ASCII spaces and tabs (`' '` and `'\t'`).
#[inline]
fn trim_space_tab(mut s: &[u8]) -> &[u8] {
    while let Some(&first) = s.first() {
        if first == b' ' || first == b'\t' {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if last == b' ' || last == b'\t' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

/// Parse an X11 color name (case-insensitive ASCII, leading/trailing spaces & tabs ignored).
pub fn parse_x11(name: &[u8]) -> Option<Rgb> {
    let trimmed = trim_space_tab(name);
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let mut lower = [0u8; 64];
    for (dst, &b) in lower.iter_mut().zip(trimmed.iter()) {
        *dst = b.to_ascii_lowercase();
    }
    let key = &lower[..trimmed.len()];
    let idx = X11_LOOKUP
        .binary_search_by_key(&key, |entry| entry.0)
        .ok()?;
    let (_, r, g, b) = X11_LOOKUP[idx];
    Some(Rgb { r, g, b })
}

/// Parse a decimal fraction in `[0.0, 1.0]` (translated from Ghostty `fraction.zig`).
pub fn parse_fraction(value: &[u8]) -> Option<f64> {
    let mut v = value;
    let mut negative = false;
    if let Some(&first) = v.first() {
        if first == b'+' {
            v = &v[1..];
        } else if first == b'-' {
            negative = true;
            v = &v[1..];
        }
    }

    let mut i = 0usize;
    let mut int_part = 0.0f64;
    while i < v.len() && v[i] != b'.' {
        let d = v[i];
        if !d.is_ascii_digit() {
            return None;
        }
        int_part = int_part * 10.0 + f64::from(d - b'0');
        i += 1;
    }

    let mut digits = i;
    let mut frac: u64 = 0;
    let mut scale: u64 = 1;
    if i < v.len() {
        i += 1; // skip '.'
        while i < v.len() {
            let d = v[i];
            if !d.is_ascii_digit() {
                return None;
            }
            if scale < 1_000_000_000_000_000 {
                frac = frac * 10 + u64::from(d - b'0');
                scale *= 10;
            }
            digits += 1;
            i += 1;
        }
    }
    if digits == 0 {
        return None;
    }

    let magnitude = int_part + (frac as f64) / (scale as f64);
    let result = if negative { -magnitude } else { magnitude };
    if !(0.0..=1.0).contains(&result) {
        return None;
    }
    Some(result)
}

fn parse_hex_channel(value: &[u8]) -> Option<u8> {
    if value.is_empty() || value.len() > 4 {
        return None;
    }
    let mut acc: u16 = 0;
    for &b in value {
        let digit = match b {
            b'0'..=b'9' => u16::from(b - b'0'),
            b'a'..=b'f' => u16::from(b - b'a' + 10),
            b'A'..=b'F' => u16::from(b - b'A' + 10),
            _ => return None,
        };
        acc = (acc << 4) | digit;
    }
    let divisor: usize = match value.len() {
        1 => 0xF,
        2 => 0xFF,
        3 => 0xFFF,
        4 => 0xFFFF,
        _ => return None,
    };
    Some(((usize::from(acc) * 255) / divisor) as u8)
}

fn parse_intensity_channel(value: &[u8]) -> Option<u8> {
    let f = parse_fraction(value)?;
    Some((f * 255.0) as u8)
}

impl Rgb {
    #[inline]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Encode as `rgb:rr/gg/bb` (8-bit hex per channel).
    pub fn encode_rgb8(self) -> String {
        format!("rgb:{:02x}/{:02x}/{:02x}", self.r, self.g, self.b)
    }

    /// Encode as `rgb:rrrr/gggg/bbbb` (16-bit hex per channel, matching X11/XTerm responses).
    pub fn encode_rgb16(self) -> String {
        format!(
            "rgb:{:04x}/{:04x}/{:04x}",
            u16::from(self.r) * 257,
            u16::from(self.g) * 257,
            u16::from(self.b) * 257,
        )
    }

    /// WCAG 2.0 relative luminance in `[0.0, 1.0]`.
    pub fn luminance(self) -> f64 {
        fn comp(c: u8) -> f64 {
            let normalized = f64::from(c) / 255.0;
            if normalized <= 0.03928 {
                normalized / 12.92
            } else {
                ((normalized + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * comp(self.r) + 0.7152 * comp(self.g) + 0.0722 * comp(self.b)
    }

    /// W3C AERT perceived luminance in `[0.0, 1.0]`.
    pub fn perceived_luminance(self) -> f64 {
        0.299 * (f64::from(self.r) / 255.0)
            + 0.587 * (f64::from(self.g) / 255.0)
            + 0.114 * (f64::from(self.b) / 255.0)
    }

    /// WCAG 2.0 contrast ratio in `[1.0, 21.0]`.
    pub fn contrast(self, other: Self) -> f64 {
        let a = self.luminance();
        let b = other.luminance();
        let (lighter, darker) = if a > b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// Parse `#rgb`/`#rrggbb`/`#rrrgggbbb`/`#rrrrggggbbbb`, bare `rgb`/`rrggbb`,
    /// `rgb:r/g/b`, `rgbi:r/g/b`, or X11 named color (matching Ghostty `color.RGB.parse`).
    pub fn parse(value: &[u8]) -> Option<Self> {
        let input = trim_space_tab(value);
        if input.is_empty() {
            return None;
        }

        if input[0] == b'#' {
            return match input.len() {
                4 => Some(Self {
                    r: parse_hex_channel(&input[1..2])?,
                    g: parse_hex_channel(&input[2..3])?,
                    b: parse_hex_channel(&input[3..4])?,
                }),
                7 => Some(Self {
                    r: parse_hex_channel(&input[1..3])?,
                    g: parse_hex_channel(&input[3..5])?,
                    b: parse_hex_channel(&input[5..7])?,
                }),
                10 => Some(Self {
                    r: parse_hex_channel(&input[1..4])?,
                    g: parse_hex_channel(&input[4..7])?,
                    b: parse_hex_channel(&input[7..10])?,
                }),
                13 => Some(Self {
                    r: parse_hex_channel(&input[1..5])?,
                    g: parse_hex_channel(&input[5..9])?,
                    b: parse_hex_channel(&input[9..13])?,
                }),
                _ => None,
            };
        }

        if let Some(rgb) = parse_x11(input) {
            return Some(rgb);
        }

        if input.len() == 3 {
            return Some(Self {
                r: parse_hex_channel(&input[0..1])?,
                g: parse_hex_channel(&input[1..2])?,
                b: parse_hex_channel(&input[2..3])?,
            });
        }
        if input.len() == 6 {
            return Some(Self {
                r: parse_hex_channel(&input[0..2])?,
                g: parse_hex_channel(&input[2..4])?,
                b: parse_hex_channel(&input[4..6])?,
            });
        }

        if input.len() < "rgb:a/a/a".len() || &input[0..3] != b"rgb" {
            return None;
        }
        let mut i = 3usize;
        let use_intensity = if input[i] == b'i' {
            i += 1;
            true
        } else {
            false
        };
        if i >= input.len() || input[i] != b':' {
            return None;
        }
        i += 1;

        let rest = &input[i..];
        let s1 = rest.iter().position(|&b| b == b'/')?;
        let r_slice = &rest[..s1];
        let rest2 = &rest[s1 + 1..];
        let s2 = rest2.iter().position(|&b| b == b'/')?;
        let g_slice = &rest2[..s2];
        let b_slice = &rest2[s2 + 1..];

        let (r, g, b) = if use_intensity {
            (
                parse_intensity_channel(r_slice)?,
                parse_intensity_channel(g_slice)?,
                parse_intensity_channel(b_slice)?,
            )
        } else {
            (
                parse_hex_channel(r_slice)?,
                parse_hex_channel(g_slice)?,
                parse_hex_channel(b_slice)?,
            )
        };
        Some(Self { r, g, b })
    }
}

/// Parse a Ghostty palette entry (`"N=COLOR"`, where `N` is `0..=255` in decimal,
/// `0x`, `0o`, or `0b` base-0 notation).
pub fn parse_palette_entry(value: &[u8]) -> Option<(u8, Rgb)> {
    let eql = value.iter().position(|&b| b == b'=')?;
    let idx_raw = trim_space_tab(&value[..eql]);
    let index = parse_u8_base0(idx_raw)?;
    let rgb = Rgb::parse(&value[eql + 1..])?;
    Some((index, rgb))
}

fn parse_u8_base0(s: &[u8]) -> Option<u8> {
    if s.is_empty() {
        return None;
    }
    let (radix, digits) =
        if let Some(rest) = s.strip_prefix(b"0x").or_else(|| s.strip_prefix(b"0X")) {
            (16u32, rest)
        } else if let Some(rest) = s.strip_prefix(b"0o").or_else(|| s.strip_prefix(b"0O")) {
            (8u32, rest)
        } else if let Some(rest) = s.strip_prefix(b"0b").or_else(|| s.strip_prefix(b"0B")) {
            (2u32, rest)
        } else {
            (10u32, s)
        };
    if digits.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for &b in digits {
        let d = match b {
            b'0'..=b'9' => u32::from(b - b'0'),
            b'a'..=b'f' => u32::from(b - b'a' + 10),
            b'A'..=b'F' => u32::from(b - b'A' + 10),
            _ => return None,
        };
        if d >= radix {
            return None;
        }
        acc = acc.checked_mul(radix)?.checked_add(d)?;
        if acc > 255 {
            return None;
        }
    }
    Some(acc as u8)
}

#[derive(Clone, Copy)]
struct Lab {
    l: f32,
    a: f32,
    b: f32,
}

impl Lab {
    fn from_rgb(rgb: Rgb) -> Self {
        let mut r = f32::from(rgb.r) / 255.0;
        let mut g = f32::from(rgb.g) / 255.0;
        let mut b = f32::from(rgb.b) / 255.0;

        r = if r > 0.04045 {
            ((r + 0.055) / 1.055).powf(2.4)
        } else {
            r / 12.92
        };
        g = if g > 0.04045 {
            ((g + 0.055) / 1.055).powf(2.4)
        } else {
            g / 12.92
        };
        b = if b > 0.04045 {
            ((b + 0.055) / 1.055).powf(2.4)
        } else {
            b / 12.92
        };

        let mut x = (r * 0.4124564 + g * 0.3575761 + b * 0.1804375) / 0.95047;
        let mut y = r * 0.2126729 + g * 0.7151522 + b * 0.0721750;
        let mut z = (r * 0.0193339 + g * 0.119_192 + b * 0.9503041) / 1.08883;

        x = if x > 0.008856 {
            x.cbrt()
        } else {
            7.787 * x + 16.0 / 116.0
        };
        y = if y > 0.008856 {
            y.cbrt()
        } else {
            7.787 * y + 16.0 / 116.0
        };
        z = if z > 0.008856 {
            z.cbrt()
        } else {
            7.787 * z + 16.0 / 116.0
        };

        Self {
            l: 116.0 * y - 16.0,
            a: 500.0 * (x - y),
            b: 200.0 * (y - z),
        }
    }

    fn to_rgb(self) -> Rgb {
        let y = (self.l + 16.0) / 116.0;
        let x = self.a / 500.0 + y;
        let z = y - self.b / 200.0;

        let x3 = x * x * x;
        let y3 = y * y * y;
        let z3 = z * z * z;
        let xf = (if x3 > 0.008856 {
            x3
        } else {
            (x - 16.0 / 116.0) / 7.787
        }) * 0.95047;
        let yf = if y3 > 0.008856 {
            y3
        } else {
            (y - 16.0 / 116.0) / 7.787
        };
        let zf = (if z3 > 0.008856 {
            z3
        } else {
            (z - 16.0 / 116.0) / 7.787
        }) * 1.08883;

        let mut r = xf * 3.2404542 - yf * 1.5371385 - zf * 0.4985314;
        let mut g = -xf * 0.969_266 + yf * 1.8760108 + zf * 0.0415560;
        let mut b = xf * 0.0556434 - yf * 0.2040259 + zf * 1.0572252;

        r = if r > 0.0031308 {
            1.055 * r.powf(1.0 / 2.4) - 0.055
        } else {
            12.92 * r
        };
        g = if g > 0.0031308 {
            1.055 * g.powf(1.0 / 2.4) - 0.055
        } else {
            12.92 * g
        };
        b = if b > 0.0031308 {
            1.055 * b.powf(1.0 / 2.4) - 0.055
        } else {
            12.92 * b
        };

        Rgb {
            r: (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            g: (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            b: (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        }
    }

    #[inline]
    fn lerp(t: f32, a: Self, b: Self) -> Self {
        Self {
            l: a.l + t * (b.l - a.l),
            a: a.a + t * (b.a - a.a),
            b: a.b + t * (b.b - a.b),
        }
    }
}

/// Generate a 256-color palette from `base` (preserving 0..16 and any `skip`ped entries)
/// using CIELAB trilinear interpolation (translated from Ghostty `color.generate256Color`).
pub fn generate_256_color(
    base: Palette,
    skip: PaletteMask,
    bg: Rgb,
    fg: Rgb,
    harmonious: bool,
) -> Palette {
    let mut base8 = [
        Lab::from_rgb(bg),
        Lab::from_rgb(base[1]),
        Lab::from_rgb(base[2]),
        Lab::from_rgb(base[3]),
        Lab::from_rgb(base[4]),
        Lab::from_rgb(base[5]),
        Lab::from_rgb(base[6]),
        Lab::from_rgb(fg),
    ];

    let is_light_theme = base8[7].l < base8[0].l;
    if is_light_theme && !harmonious {
        base8.swap(0, 7);
    }

    let mut result = base;
    let mut idx = 16usize;
    for ri in 0..6usize {
        let tr = (ri as f32) / 5.0;
        let c0 = Lab::lerp(tr, base8[0], base8[1]);
        let c1 = Lab::lerp(tr, base8[2], base8[3]);
        let c2 = Lab::lerp(tr, base8[4], base8[5]);
        let c3 = Lab::lerp(tr, base8[6], base8[7]);
        for gi in 0..6usize {
            let tg = (gi as f32) / 5.0;
            let c4 = Lab::lerp(tg, c0, c1);
            let c5 = Lab::lerp(tg, c2, c3);
            for bi in 0..6usize {
                if !skip.is_set(idx) {
                    let c6 = Lab::lerp((bi as f32) / 5.0, c4, c5);
                    result[idx] = c6.to_rgb();
                }
                idx += 1;
            }
        }
    }

    for i in 0..24usize {
        let t = ((i + 1) as f32) / 25.0;
        if !skip.is_set(idx) {
            result[idx] = Lab::lerp(t, base8[0], base8[7]).to_rgb();
        }
        idx += 1;
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_colors_and_x11() {
        assert_eq!(Rgb::parse(b"rgbi:1.0/0/0"), Some(Rgb::new(255, 0, 0)));
        assert_eq!(Rgb::parse(b"rgb:7f/a0a0/0"), Some(Rgb::new(127, 160, 0)));
        assert_eq!(Rgb::parse(b"#AABBCC"), Some(Rgb::new(170, 187, 204)));
        assert_eq!(Rgb::parse(b" Forest Green "), Some(Rgb::new(34, 139, 34)));
        assert_eq!(Rgb::parse(b"rgb:f_f/0/0"), None);
        assert_eq!(
            parse_palette_entry(b"0xF=#ABCDEF"),
            Some((15, Rgb::new(171, 205, 239)))
        );
    }

    #[test]
    fn contrast_and_luminance_extremes() {
        let black = Rgb::new(0, 0, 0);
        let white = Rgb::new(255, 255, 255);
        assert!((black.luminance() - 0.0).abs() < 1e-9);
        assert!((white.luminance() - 1.0).abs() < 1e-9);
        assert!((white.contrast(black) - 21.0).abs() < 1e-9);
    }
}
