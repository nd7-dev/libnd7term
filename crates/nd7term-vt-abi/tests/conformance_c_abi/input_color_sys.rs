//! Color, color-scheme, focus, key, mouse, paste, and sys C ABI conformance
//! tests translated from Ghostty's
//! `src/terminal/c/{color,color_scheme,focus,key_event,key_encode,mouse_event,mouse_encode,paste,sys}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::cell::Cell;
use core::ffi::{CStr, c_char, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use std::alloc::{Layout, alloc, dealloc, realloc};

use nd7term_vt_abi::types::*;

use crate::ffi;
use crate::ratchet::Case;

// Bitmask constants from `include/ghostty/vt/key/event.h` and `encoder.h`.
const GHOSTTY_MODS_SHIFT: GhosttyMods = 1 << 0;
const GHOSTTY_MODS_CTRL: GhosttyMods = 1 << 1;
const GHOSTTY_MODS_ALT: GhosttyMods = 1 << 2;
const GHOSTTY_MODS_SUPER: GhosttyMods = 1 << 3;

const GHOSTTY_KITTY_KEY_DISAMBIGUATE: GhosttyKittyKeyFlags = 1 << 0;
const GHOSTTY_KITTY_KEY_REPORT_EVENTS: GhosttyKittyKeyFlags = 1 << 1;
const GHOSTTY_KITTY_KEY_REPORT_ALTERNATES: GhosttyKittyKeyFlags = 1 << 2;
const GHOSTTY_KITTY_KEY_REPORT_ALL: GhosttyKittyKeyFlags = 1 << 3;
const GHOSTTY_KITTY_KEY_REPORT_ASSOCIATED: GhosttyKittyKeyFlags = 1 << 4;
const GHOSTTY_KITTY_KEY_ALL: GhosttyKittyKeyFlags = GHOSTTY_KITTY_KEY_DISAMBIGUATE
    | GHOSTTY_KITTY_KEY_REPORT_EVENTS
    | GHOSTTY_KITTY_KEY_REPORT_ALTERNATES
    | GHOSTTY_KITTY_KEY_REPORT_ALL
    | GHOSTTY_KITTY_KEY_REPORT_ASSOCIATED;

const X11_COLOR_ENTRY_COUNT: usize = 782;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn rgb(r: u8, g: u8, b: u8) -> GhosttyColorRgb {
    GhosttyColorRgb { r, g, b }
}

fn rgb_eq(a: GhosttyColorRgb, b: GhosttyColorRgb) -> bool {
    a.r == b.r && a.g == b.g && a.b == b.b
}

fn assert_rgb_eq(expected: GhosttyColorRgb, actual: GhosttyColorRgb) {
    assert_eq!(
        (actual.r, actual.g, actual.b),
        (expected.r, expected.g, expected.b)
    );
}

fn assert_palette_eq(expected: &[GhosttyColorRgb; 256], actual: &[GhosttyColorRgb; 256]) {
    for i in 0..256 {
        assert_eq!(
            (actual[i].r, actual[i].g, actual[i].b),
            (expected[i].r, expected[i].g, expected[i].b),
            "palette mismatch at index {i}"
        );
    }
}

fn assert_approx_eq(expected: f64, actual: f64, tol: f64) {
    let diff = (expected - actual).abs();
    assert!(
        diff <= tol,
        "expected {expected} +/- {tol}, got {actual} (diff {diff})"
    );
}

fn default_palette() -> [GhosttyColorRgb; 256] {
    let mut result = [rgb(0, 0, 0); 256];
    let base16 = [
        rgb(0x1D, 0x1F, 0x21),
        rgb(0xCC, 0x66, 0x66),
        rgb(0xB5, 0xBD, 0x68),
        rgb(0xF0, 0xC6, 0x74),
        rgb(0x81, 0xA2, 0xBE),
        rgb(0xB2, 0x94, 0xBB),
        rgb(0x8A, 0xBE, 0xB7),
        rgb(0xC5, 0xC8, 0xC6),
        rgb(0x66, 0x66, 0x66),
        rgb(0xD5, 0x4E, 0x53),
        rgb(0xB9, 0xCA, 0x4A),
        rgb(0xE7, 0xC5, 0x47),
        rgb(0x7A, 0xA6, 0xDA),
        rgb(0xC3, 0x97, 0xD8),
        rgb(0x70, 0xC0, 0xB1),
        rgb(0xEA, 0xEA, 0xEA),
    ];
    result[..16].copy_from_slice(&base16);

    let mut i = 16usize;
    for r in 0u8..6 {
        for g in 0u8..6 {
            for b in 0u8..6 {
                result[i] = rgb(
                    if r == 0 { 0 } else { r * 40 + 55 },
                    if g == 0 { 0 } else { g * 40 + 55 },
                    if b == 0 { 0 } else { b * 40 + 55 },
                );
                i += 1;
            }
        }
    }
    for j in 0u8..24 {
        let v = j * 10 + 8;
        result[232 + usize::from(j)] = rgb(v, v, v);
    }
    result
}

fn ref_component_luminance(c: u8) -> f64 {
    let normalized = f64::from(c) / 255.0;
    if normalized <= 0.03928 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

fn ref_luminance(c: GhosttyColorRgb) -> f64 {
    0.2126 * ref_component_luminance(c.r)
        + 0.7152 * ref_component_luminance(c.g)
        + 0.0722 * ref_component_luminance(c.b)
}

fn ref_perceived_luminance(c: GhosttyColorRgb) -> f64 {
    0.299 * (f64::from(c.r) / 255.0)
        + 0.587 * (f64::from(c.g) / 255.0)
        + 0.114 * (f64::from(c.b) / 255.0)
}

#[derive(Clone, Copy)]
struct Lab {
    l: f32,
    a: f32,
    b: f32,
}

impl Lab {
    fn from_rgb(c: GhosttyColorRgb) -> Self {
        let mut r = f32::from(c.r) / 255.0;
        let mut g = f32::from(c.g) / 255.0;
        let mut b = f32::from(c.b) / 255.0;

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

    fn to_rgb(self) -> GhosttyColorRgb {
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

        rgb(
            (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        )
    }

    fn lerp(t: f32, a: Self, b: Self) -> Self {
        Self {
            l: a.l + t * (b.l - a.l),
            a: a.a + t * (b.a - a.a),
            b: a.b + t * (b.b - a.b),
        }
    }
}

fn mask_is_set(mask: &GhosttyColorPaletteMask, idx: usize) -> bool {
    ((mask.bits[idx >> 6] >> (idx & 63)) & 1) != 0
}

fn set_mask_bit(mask: &mut GhosttyColorPaletteMask, idx: usize) {
    mask.bits[idx >> 6] |= 1u64 << (idx & 63);
}

fn ref_generate_256_color(
    base: [GhosttyColorRgb; 256],
    skip: GhosttyColorPaletteMask,
    bg: GhosttyColorRgb,
    fg: GhosttyColorRgb,
    harmonious: bool,
) -> [GhosttyColorRgb; 256] {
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
    for ri in 0..6 {
        let tr = (ri as f32) / 5.0;
        let c0 = Lab::lerp(tr, base8[0], base8[1]);
        let c1 = Lab::lerp(tr, base8[2], base8[3]);
        let c2 = Lab::lerp(tr, base8[4], base8[5]);
        let c3 = Lab::lerp(tr, base8[6], base8[7]);
        for gi in 0..6 {
            let tg = (gi as f32) / 5.0;
            let c4 = Lab::lerp(tg, c0, c1);
            let c5 = Lab::lerp(tg, c2, c3);
            for bi in 0..6 {
                if !mask_is_set(&skip, idx) {
                    let c6 = Lab::lerp((bi as f32) / 5.0, c4, c5);
                    result[idx] = c6.to_rgb();
                }
                idx += 1;
            }
        }
    }
    for i in 0..24 {
        let t = ((i + 1) as f32) / 25.0;
        if !mask_is_set(&skip, idx) {
            result[idx] = Lab::lerp(t, base8[0], base8[7]).to_rgb();
        }
        idx += 1;
    }
    result
}

fn generate_palette_ffi(
    base: Option<&[GhosttyColorRgb; 256]>,
    skip: Option<&GhosttyColorPaletteMask>,
    bg: GhosttyColorRgb,
    fg: GhosttyColorRgb,
    harmonious: bool,
) -> [GhosttyColorRgb; 256] {
    let mut out = [rgb(0, 0, 0); 256];
    let base_ptr = base.map_or(ptr::null(), |b| b.as_ptr());
    let skip_ptr = skip.map_or(ptr::null(), |s| s as *const GhosttyColorPaletteMask);
    // SAFETY: `out` has 256 writable entries; optional pointers are valid or NULL.
    unsafe {
        ffi::ghostty_color_palette_generate(
            base_ptr,
            skip_ptr,
            &bg,
            &fg,
            harmonious,
            out.as_mut_ptr(),
        );
    }
    out
}

fn zero_win32() -> GhosttyKeyEventWin32 {
    GhosttyKeyEventWin32 {
        virtual_key: 0,
        scan_code: 0,
        extended: false,
        has_unicode_char: false,
        unicode_char: 0,
    }
}

fn assert_win32_eq(expected: GhosttyKeyEventWin32, actual: GhosttyKeyEventWin32) {
    assert_eq!(actual.virtual_key, expected.virtual_key);
    assert_eq!(actual.scan_code, expected.scan_code);
    assert_eq!(actual.extended, expected.extended);
    assert_eq!(actual.has_unicode_char, expected.has_unicode_char);
    assert_eq!(actual.unicode_char, expected.unicode_char);
}

fn gstr(s: &[u8]) -> GhosttyString {
    GhosttyString {
        ptr: s.as_ptr(),
        len: s.len(),
    }
}

fn new_term(cols: u16, rows: u16) -> GhosttyTerminal {
    let mut term: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `term` is valid writable handle storage.
    let rc = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut term, cols, rows) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    term
}

struct TermGuard(GhosttyTerminal);

impl Drop for TermGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was created by `ghostty_terminal_new`.
            unsafe { ffi::ghostty_terminal_free(self.0) };
        }
    }
}

struct KeyEventGuard(GhosttyKeyEvent);

impl KeyEventGuard {
    fn new() -> Self {
        let mut ev: GhosttyKeyEvent = ptr::null_mut();
        // SAFETY: `ev` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_key_event_new(ptr::null(), &mut ev) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(ev)
    }
}

impl Drop for KeyEventGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was created by `ghostty_key_event_new`.
            unsafe { ffi::ghostty_key_event_free(self.0) };
        }
    }
}

struct KeyEncoderGuard(GhosttyKeyEncoder);

impl KeyEncoderGuard {
    fn new() -> Self {
        let mut enc: GhosttyKeyEncoder = ptr::null_mut();
        // SAFETY: `enc` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_key_encoder_new(ptr::null(), &mut enc) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(enc)
    }
}

impl Drop for KeyEncoderGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was created by `ghostty_key_encoder_new`.
            unsafe { ffi::ghostty_key_encoder_free(self.0) };
        }
    }
}

struct MouseEventGuard(GhosttyMouseEvent);

impl MouseEventGuard {
    fn new() -> Self {
        let mut ev: GhosttyMouseEvent = ptr::null_mut();
        // SAFETY: `ev` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_mouse_event_new(ptr::null(), &mut ev) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(ev)
    }
}

impl Drop for MouseEventGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was created by `ghostty_mouse_event_free`.
            unsafe { ffi::ghostty_mouse_event_free(self.0) };
        }
    }
}

struct MouseEncoderGuard(GhosttyMouseEncoder);

impl MouseEncoderGuard {
    fn new() -> Self {
        let mut enc: GhosttyMouseEncoder = ptr::null_mut();
        // SAFETY: `enc` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_mouse_encoder_new(ptr::null(), &mut enc) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(enc)
    }
}

impl Drop for MouseEncoderGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was created by `ghostty_mouse_encoder_new`.
            unsafe { ffi::ghostty_mouse_encoder_free(self.0) };
        }
    }
}

fn test_mouse_size() -> GhosttyMouseEncoderSize {
    GhosttyMouseEncoderSize {
        size: size_of::<GhosttyMouseEncoderSize>(),
        screen_width: 1_000,
        screen_height: 1_000,
        cell_width: 1,
        cell_height: 1,
        padding_top: 0,
        padding_bottom: 0,
        padding_right: 0,
        padding_left: 0,
    }
}

// ---------------------------------------------------------------------------
// color.zig (23 tests)
// ---------------------------------------------------------------------------

fn color_parse_x11_valid() {
    let cases = [
        ("white", rgb(255, 255, 255)),
        ("medium spring green", rgb(0, 250, 154)),
        ("ForestGreen", rgb(34, 139, 34)),
        ("FoReStGReen", rgb(34, 139, 34)),
        (" Forest Green ", rgb(34, 139, 34)),
        ("\tblack\t", rgb(0, 0, 0)),
    ];
    for (input, expected) in cases {
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input` bytes and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse_x11(input.as_ptr().cast::<c_char>(), input.len(), &mut out)
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_rgb_eq(expected, out);
    }
}

fn color_parse_x11_invalid() {
    let cases = ["nosuchcolor", "", "   ", "#ffffff"];
    for input in cases {
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input` bytes and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse_x11(input.as_ptr().cast::<c_char>(), input.len(), &mut out)
        };
        assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    }

    let mut out = rgb(0, 0, 0);
    // SAFETY: Testing NULL name rejection.
    let rc = unsafe { ffi::ghostty_color_parse_x11(ptr::null(), 0, &mut out) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn color_parse_valid() {
    let cases = [
        ("black", rgb(0, 0, 0)),
        ("#AABBCC", rgb(170, 187, 204)),
        ("0A0B0C", rgb(10, 11, 12)),
        ("FFF", rgb(255, 255, 255)),
        ("#345", rgb(51, 68, 85)),
        ("rgb:1/2/3", rgb(17, 34, 51)),
        ("  black ", rgb(0, 0, 0)),
        (" #AABBCC   ", rgb(170, 187, 204)),
    ];
    for (input, expected) in cases {
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input` bytes and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse(input.as_ptr().cast::<c_char>(), input.len(), &mut out)
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_rgb_eq(expected, out);
    }
}

fn color_parse_invalid() {
    let cases = ["", "notacolor", "#12345"];
    for input in cases {
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input` bytes and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse(input.as_ptr().cast::<c_char>(), input.len(), &mut out)
        };
        assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    }

    let mut out = rgb(0, 0, 0);
    // SAFETY: Testing NULL input rejection.
    let rc = unsafe { ffi::ghostty_color_parse(ptr::null(), 0, &mut out) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn color_parse_palette_entry_valid() {
    let cases = [
        ("0=#AABBCC", 0u8, rgb(170, 187, 204)),
        ("0xF=#ABCDEF", 15u8, rgb(171, 205, 239)),
        ("0b1=#014589", 1u8, rgb(1, 69, 137)),
        ("0o7=#234567", 7u8, rgb(35, 69, 103)),
        (" 1= #DDEEFF    ", 1u8, rgb(221, 238, 255)),
        ("1=black", 1u8, rgb(0, 0, 0)),
    ];
    for (input, expected_idx, expected_rgb) in cases {
        let mut idx = 0u8;
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input`, `idx`, and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse_palette_entry(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                &mut idx,
                &mut out,
            )
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_eq!(idx, expected_idx);
        assert_rgb_eq(expected_rgb, out);
    }
}

fn color_parse_palette_entry_invalid() {
    let cases = ["256=#AABBCC", "a", "", "1=notacolor"];
    for input in cases {
        let mut idx = 0u8;
        let mut out = rgb(0, 0, 0);
        // SAFETY: `input`, `idx`, and `out` are valid for the duration of the call.
        let rc = unsafe {
            ffi::ghostty_color_parse_palette_entry(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                &mut idx,
                &mut out,
            )
        };
        assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    }

    let mut idx = 0u8;
    let mut out = rgb(0, 0, 0);
    // SAFETY: Testing NULL input rejection.
    let rc = unsafe { ffi::ghostty_color_parse_palette_entry(ptr::null(), 0, &mut idx, &mut out) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn color_palette_default() {
    let mut out = [rgb(0, 0, 0); 256];
    // SAFETY: `out` has 256 writable `GhosttyColorRgb` entries.
    unsafe { ffi::ghostty_color_palette_default(out.as_mut_ptr()) };

    let expected = default_palette();
    assert_palette_eq(&expected, &out);

    assert_rgb_eq(rgb(0x1D, 0x1F, 0x21), out[0]);
    assert_rgb_eq(rgb(0, 0, 0), out[16]);
    assert_rgb_eq(rgb(255, 255, 255), out[231]);
    assert_rgb_eq(rgb(8, 8, 8), out[232]);
    assert_rgb_eq(rgb(238, 238, 238), out[255]);
}

fn color_palette_generate_base16_preserved() {
    let base = default_palette();
    let palette = generate_palette_ffi(Some(&base), None, rgb(0, 0, 0), rgb(255, 255, 255), false);
    for i in 0..16 {
        assert_rgb_eq(base[i], palette[i]);
    }
}

fn color_palette_generate_cube_corners() {
    let bg = rgb(0, 0, 0);
    let fg = rgb(255, 255, 255);
    let palette = generate_palette_ffi(None, None, bg, fg, false);
    assert_rgb_eq(bg, palette[16]);
    assert_rgb_eq(fg, palette[231]);
}

fn color_palette_generate_light_theme_harmonious_false() {
    let white = rgb(255, 255, 255);
    let black = rgb(0, 0, 0);

    let normal = generate_palette_ffi(None, None, white, black, false);
    assert_rgb_eq(black, normal[16]);
    assert_rgb_eq(white, normal[231]);

    let harmonious = generate_palette_ffi(None, None, white, black, true);
    assert_rgb_eq(white, harmonious[16]);
    assert_rgb_eq(black, harmonious[231]);
}

fn color_palette_generate_grayscale_monotonic() {
    let palette = generate_palette_ffi(None, None, rgb(0, 0, 0), rgb(255, 255, 255), false);
    // Ensure palette was actually generated (not all zeroes from a stub).
    assert!(!rgb_eq(palette[255], rgb(0, 0, 0)));

    let mut prev_lum = 0.0f64;
    for entry in &palette[232..256] {
        let lum = ref_luminance(*entry);
        assert!(lum >= prev_lum);
        prev_lum = lum;
    }
}

fn color_palette_generate_skip_mask() {
    let base = default_palette();
    let mut skip = GhosttyColorPaletteMask { bits: [0; 4] };
    set_mask_bit(&mut skip, 20);
    set_mask_bit(&mut skip, 100);
    set_mask_bit(&mut skip, 240);

    let palette = generate_palette_ffi(
        Some(&base),
        Some(&skip),
        rgb(0, 0, 0),
        rgb(255, 255, 255),
        false,
    );

    assert_rgb_eq(base[20], palette[20]);
    assert_rgb_eq(base[100], palette[100]);
    assert_rgb_eq(base[240], palette[240]);
    assert!(!rgb_eq(palette[21], base[21]));
}

fn color_palette_generate_dark_harmonious_no_op() {
    let bg = rgb(0, 0, 0);
    let fg = rgb(255, 255, 255);
    let normal = generate_palette_ffi(None, None, bg, fg, false);
    let harmonious = generate_palette_ffi(None, None, bg, fg, true);

    assert_rgb_eq(fg, normal[231]);
    for i in 16..256 {
        assert_rgb_eq(normal[i], harmonious[i]);
    }
}

fn color_palette_generate_light_harmonious_ramp() {
    let bg = rgb(255, 255, 255);
    let fg = rgb(0, 0, 0);

    let normal = generate_palette_ffi(None, None, bg, fg, false);
    assert!(!rgb_eq(normal[255], rgb(0, 0, 0)));
    let mut prev_lum = 0.0f64;
    for entry in &normal[232..256] {
        let lum = ref_luminance(*entry);
        assert!(lum >= prev_lum);
        prev_lum = lum;
    }

    let harmonious = generate_palette_ffi(None, None, bg, fg, true);
    assert!(!rgb_eq(harmonious[232], rgb(0, 0, 0)));
    let mut prev_lum = 1.0f64;
    for entry in &harmonious[232..256] {
        let lum = ref_luminance(*entry);
        assert!(lum <= prev_lum);
        prev_lum = lum;
    }
}

fn color_palette_generate_null_base_uses_default() {
    let base = default_palette();
    let bg = rgb(5, 10, 15);
    let fg = rgb(245, 250, 255);

    let null_base = generate_palette_ffi(None, None, bg, fg, false);
    let explicit = generate_palette_ffi(Some(&base), None, bg, fg, false);
    assert_rgb_eq(base[0], null_base[0]);
    assert_palette_eq(&explicit, &null_base);
}

fn color_palette_generate_null_skip() {
    let base = default_palette();
    let bg = rgb(5, 10, 15);
    let fg = rgb(245, 250, 255);
    let skip = GhosttyColorPaletteMask { bits: [0; 4] };

    let null_skip = generate_palette_ffi(Some(&base), None, bg, fg, false);
    let explicit = generate_palette_ffi(Some(&base), Some(&skip), bg, fg, false);
    assert_rgb_eq(base[0], null_skip[0]);
    assert_palette_eq(&explicit, &null_skip);
}

fn color_palette_generate_matches_generate256_color() {
    let base = default_palette();
    let bg = rgb(16, 32, 48);
    let fg = rgb(240, 224, 208);
    let mut skip = GhosttyColorPaletteMask { bits: [0; 4] };
    set_mask_bit(&mut skip, 20);
    set_mask_bit(&mut skip, 100);
    set_mask_bit(&mut skip, 240);

    let actual = generate_palette_ffi(Some(&base), Some(&skip), bg, fg, true);
    let expected = ref_generate_256_color(base, skip, bg, fg, true);
    assert_palette_eq(&expected, &actual);
}

fn color_palette_generate_in_place() {
    let mut base = default_palette();
    let bg = rgb(0, 0, 0);
    let fg = rgb(255, 255, 255);
    let expected = generate_palette_ffi(Some(&base), None, bg, fg, false);
    assert_rgb_eq(fg, expected[231]);

    let base_ptr = base.as_mut_ptr();
    // SAFETY: `ghostty_color_palette_generate` permits `out` to alias `base`.
    unsafe {
        ffi::ghostty_color_palette_generate(
            base_ptr.cast_const(),
            ptr::null(),
            &bg,
            &fg,
            false,
            base_ptr,
        );
    }
    assert_palette_eq(&expected, &base);
}

fn color_luminance() {
    let black = rgb(0, 0, 0);
    let white = rgb(255, 255, 255);
    // SAFETY: `black` and `white` are valid `GhosttyColorRgb` values.
    unsafe {
        assert_approx_eq(0.0, ffi::ghostty_color_luminance(&black), 0.000_001);
        assert_approx_eq(1.0, ffi::ghostty_color_luminance(&white), 0.000_001);
    }

    let samples = [rgb(40, 44, 52), rgb(171, 205, 239), rgb(12, 34, 56)];
    for sample in samples {
        // SAFETY: `sample` is a valid `GhosttyColorRgb`.
        let actual = unsafe { ffi::ghostty_color_luminance(&sample) };
        assert_approx_eq(ref_luminance(sample), actual, 0.000_001);
    }
}

fn color_perceived_luminance() {
    let black = rgb(0, 0, 0);
    let white = rgb(255, 255, 255);
    let dark = rgb(0x28, 0x2C, 0x34);
    // SAFETY: `black`, `white`, and `dark` are valid `GhosttyColorRgb` values.
    unsafe {
        assert_approx_eq(
            0.0,
            ffi::ghostty_color_perceived_luminance(&black),
            0.000_001,
        );
        assert_approx_eq(
            1.0,
            ffi::ghostty_color_perceived_luminance(&white),
            0.000_001,
        );
        assert!(ffi::ghostty_color_perceived_luminance(&dark) < 0.5);
        assert!(ffi::ghostty_color_perceived_luminance(&white) > 0.5);
    }

    let samples = [dark, rgb(171, 205, 239), rgb(12, 34, 56)];
    for sample in samples {
        // SAFETY: `sample` is a valid `GhosttyColorRgb`.
        let actual = unsafe { ffi::ghostty_color_perceived_luminance(&sample) };
        assert_approx_eq(ref_perceived_luminance(sample), actual, 0.000_001);
    }
}

fn color_contrast() {
    let black = rgb(0, 0, 0);
    let white = rgb(255, 255, 255);
    let gray = rgb(128, 128, 128);
    // SAFETY: All color pointers reference valid stack values.
    unsafe {
        assert_approx_eq(21.0, ffi::ghostty_color_contrast(&white, &black), 0.000_001);
        assert_approx_eq(
            ffi::ghostty_color_contrast(&black, &white),
            ffi::ghostty_color_contrast(&white, &black),
            0.000_001,
        );
        assert_approx_eq(1.0, ffi::ghostty_color_contrast(&gray, &gray), 0.000_001);
    }
}

fn color_x11_names() {
    // SAFETY: `ghostty_color_x11_names` and `ghostty_color_x11_name_count` return static table metadata.
    let (names, count) = unsafe {
        (
            ffi::ghostty_color_x11_names(),
            ffi::ghostty_color_x11_name_count(),
        )
    };
    assert_eq!(count, X11_COLOR_ENTRY_COUNT);
    assert!(count > 700);
    assert!(!names.is_null());

    let mut walked = 0usize;
    loop {
        assert!(walked <= count, "missing NULL terminator in X11 table");
        // SAFETY: `walked <= count` stays within the `count + 1` static table.
        let entry = unsafe { *names.add(walked) };
        if entry.name.is_null() {
            break;
        }
        // SAFETY: Non-null table entries hold NUL-terminated ASCII color names.
        let name_cstr = unsafe { CStr::from_ptr(entry.name.cast::<c_char>()) };
        let name_bytes = name_cstr.to_bytes();
        let mut parsed = rgb(0, 0, 0);
        // SAFETY: `name_bytes` and `parsed` are valid for the call.
        let rc = unsafe {
            ffi::ghostty_color_parse_x11(
                name_bytes.as_ptr().cast::<c_char>(),
                name_bytes.len(),
                &mut parsed,
            )
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_rgb_eq(parsed, entry.color);
        walked += 1;
    }

    assert_eq!(walked, count);
    // SAFETY: Entry at index `count` is the NULL terminator.
    let term_name = unsafe { (*names.add(count)).name };
    assert!(term_name.is_null());
}

fn color_x11_names_static() {
    // SAFETY: `ghostty_color_x11_names` returns a static pointer.
    let (a, b) = unsafe {
        (
            ffi::ghostty_color_x11_names(),
            ffi::ghostty_color_x11_names(),
        )
    };
    assert!(!a.is_null());
    assert_eq!(a as usize, b as usize);
}

// ---------------------------------------------------------------------------
// color_scheme.zig (5 tests)
// ---------------------------------------------------------------------------

fn color_scheme_encode_dark() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_color_scheme_report_encode(
            GHOSTTY_COLOR_SCHEME_DARK,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[?997;1n");
}

fn color_scheme_encode_light() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_color_scheme_report_encode(
            GHOSTTY_COLOR_SCHEME_LIGHT,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[?997;2n");
}

fn color_scheme_encode_null_buffer() {
    let mut written = 0usize;
    // SAFETY: Passing NULL buffer with length 0 queries required size.
    let rc = unsafe {
        ffi::ghostty_color_scheme_report_encode(
            GHOSTTY_COLOR_SCHEME_DARK,
            ptr::null_mut(),
            0,
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 9);
}

fn color_scheme_encode_insufficient_buffer() {
    let mut buf = [0u8; 3];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_color_scheme_report_encode(
            GHOSTTY_COLOR_SCHEME_LIGHT,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 9);
}

fn color_scheme_encode_exact_buffer() {
    let mut buf = [0u8; 9];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_color_scheme_report_encode(
            GHOSTTY_COLOR_SCHEME_DARK,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(written, 9);
}

// ---------------------------------------------------------------------------
// focus.zig (4 tests)
// ---------------------------------------------------------------------------

fn focus_encode_gained() {
    let mut buf = [0u8; 3];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_focus_encode(
            GHOSTTY_FOCUS_GAINED,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[I");
}

fn focus_encode_lost() {
    let mut buf = [0u8; 3];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_focus_encode(
            GHOSTTY_FOCUS_LOST,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[O");
}

fn focus_encode_insufficient_buffer() {
    let mut buf = [0u8; 1];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable storage.
    let rc = unsafe {
        ffi::ghostty_focus_encode(
            GHOSTTY_FOCUS_GAINED,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 3);
}

fn focus_encode_null_buffer() {
    let mut written = 0usize;
    // SAFETY: Passing NULL buffer with length 0 queries required size.
    let rc = unsafe {
        ffi::ghostty_focus_encode(GHOSTTY_FOCUS_GAINED, ptr::null_mut(), 0, &mut written)
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 3);
}

// ---------------------------------------------------------------------------
// key_event.zig (6 tests)
// ---------------------------------------------------------------------------

fn key_event_alloc() {
    let mut ev: GhosttyKeyEvent = ptr::null_mut();
    // SAFETY: Valid handle lifecycle with default allocator.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_event_new(ptr::null(), &mut ev),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_key_event_free(ev);
    }
}

fn key_event_set() {
    let ev = KeyEventGuard::new();
    let text = b"hello";
    // SAFETY: `ev.0` is a live `GhosttyKeyEvent` handle and `text` outlives the call.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_get_action(ev.0),
            GHOSTTY_KEY_ACTION_PRESS
        );

        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_A),
            GHOSTTY_SUCCESS
        );
        assert_eq!(ffi::ghostty_key_event_get_key(ev.0), GHOSTTY_KEY_A);

        let mods = GHOSTTY_MODS_SHIFT | GHOSTTY_MODS_CTRL;
        assert_eq!(ffi::ghostty_key_event_set_mods(ev.0, mods), GHOSTTY_SUCCESS);
        let got_mods = ffi::ghostty_key_event_get_mods(ev.0);
        assert_ne!(got_mods & GHOSTTY_MODS_SHIFT, 0);
        assert_ne!(got_mods & GHOSTTY_MODS_CTRL, 0);

        let consumed = GHOSTTY_MODS_SHIFT;
        assert_eq!(
            ffi::ghostty_key_event_set_consumed_mods(ev.0, consumed),
            GHOSTTY_SUCCESS
        );
        let got_consumed = ffi::ghostty_key_event_get_consumed_mods(ev.0);
        assert_ne!(got_consumed & GHOSTTY_MODS_SHIFT, 0);
        assert_eq!(got_consumed & GHOSTTY_MODS_CTRL, 0);

        assert_eq!(
            ffi::ghostty_key_event_set_composing(ev.0, true),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_key_event_get_composing(ev.0));

        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ev.0, gstr(text)),
            GHOSTTY_SUCCESS
        );
        let got_utf8 = ffi::ghostty_key_event_get_utf8(ev.0);
        assert_eq!(
            core::slice::from_raw_parts(got_utf8.ptr, got_utf8.len),
            text
        );

        // A zero-length string clears the text.
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ev.0, gstr(text)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(
                ev.0,
                GhosttyString {
                    ptr: text.as_ptr(),
                    len: 0,
                }
            ),
            GHOSTTY_SUCCESS
        );
        let empty = ffi::ghostty_key_event_get_utf8(ev.0);
        assert_eq!(empty.len, 0);
        assert!(!empty.ptr.is_null());

        assert_eq!(
            ffi::ghostty_key_event_set_unshifted_codepoint(ev.0, u32::from(b'a')),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_get_unshifted_codepoint(ev.0),
            u32::from(b'a')
        );
    }
}

fn key_event_get() {
    let ev = KeyEventGuard::new();
    let text = b"test";
    // SAFETY: `ev.0` is a live `GhosttyKeyEvent` handle and `text` outlives the call.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_REPEAT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_Z),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_mods(ev.0, GHOSTTY_MODS_ALT | GHOSTTY_MODS_SUPER),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_consumed_mods(ev.0, GHOSTTY_MODS_ALT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_composing(ev.0, true),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ev.0, gstr(text)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_unshifted_codepoint(ev.0, u32::from(b'z')),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_key_event_get_action(ev.0),
            GHOSTTY_KEY_ACTION_REPEAT
        );
        assert_eq!(ffi::ghostty_key_event_get_key(ev.0), GHOSTTY_KEY_Z);

        let got_mods = ffi::ghostty_key_event_get_mods(ev.0);
        assert_ne!(got_mods & GHOSTTY_MODS_ALT, 0);
        assert_ne!(got_mods & GHOSTTY_MODS_SUPER, 0);

        let got_consumed = ffi::ghostty_key_event_get_consumed_mods(ev.0);
        assert_ne!(got_consumed & GHOSTTY_MODS_ALT, 0);
        assert_eq!(got_consumed & GHOSTTY_MODS_SUPER, 0);

        assert!(ffi::ghostty_key_event_get_composing(ev.0));

        let got_utf8 = ffi::ghostty_key_event_get_utf8(ev.0);
        assert_eq!(
            core::slice::from_raw_parts(got_utf8.ptr, got_utf8.len),
            b"test"
        );
        assert_eq!(
            ffi::ghostty_key_event_get_unshifted_codepoint(ev.0),
            u32::from(b'z')
        );
    }
}

fn key_event_complete_key_event() {
    let ev = KeyEventGuard::new();
    let text = b"A";
    // SAFETY: `ev.0` is a live `GhosttyKeyEvent` handle and `text` outlives the call.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_A),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_mods(ev.0, GHOSTTY_MODS_SHIFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_consumed_mods(ev.0, GHOSTTY_MODS_SHIFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ev.0, gstr(text)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_unshifted_codepoint(ev.0, u32::from(b'a')),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_key_event_get_action(ev.0),
            GHOSTTY_KEY_ACTION_PRESS
        );
        assert_eq!(ffi::ghostty_key_event_get_key(ev.0), GHOSTTY_KEY_A);
        assert_ne!(
            ffi::ghostty_key_event_get_mods(ev.0) & GHOSTTY_MODS_SHIFT,
            0
        );
        assert_ne!(
            ffi::ghostty_key_event_get_consumed_mods(ev.0) & GHOSTTY_MODS_SHIFT,
            0
        );
        assert_eq!(
            ffi::ghostty_key_event_get_unshifted_codepoint(ev.0),
            u32::from(b'a')
        );
        let got_utf8 = ffi::ghostty_key_event_get_utf8(ev.0);
        assert_eq!(
            core::slice::from_raw_parts(got_utf8.ptr, got_utf8.len),
            b"A"
        );
    }
}

fn key_event_null_event() {
    let win32_a = GhosttyKeyEventWin32 {
        virtual_key: 0x41,
        ..zero_win32()
    };
    // SAFETY: Testing NULL event rejection on setters and zero defaults on getters.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_event_set_action(ptr::null_mut(), GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ptr::null_mut(), GHOSTTY_KEY_A),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_mods(ptr::null_mut(), GHOSTTY_MODS_SHIFT),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_consumed_mods(ptr::null_mut(), GHOSTTY_MODS_SHIFT),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_composing(ptr::null_mut(), true),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ptr::null_mut(), gstr(b"a")),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_unshifted_codepoint(ptr::null_mut(), u32::from(b'a')),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_win32(ptr::null_mut(), win32_a),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_key_event_get_action(ptr::null_mut()),
            GHOSTTY_KEY_ACTION_RELEASE
        );
        assert_eq!(
            ffi::ghostty_key_event_get_key(ptr::null_mut()),
            GHOSTTY_KEY_UNIDENTIFIED
        );
        assert_eq!(ffi::ghostty_key_event_get_mods(ptr::null_mut()), 0);
        assert_eq!(ffi::ghostty_key_event_get_consumed_mods(ptr::null_mut()), 0);
        assert!(!ffi::ghostty_key_event_get_composing(ptr::null_mut()));
        let utf8 = ffi::ghostty_key_event_get_utf8(ptr::null_mut());
        assert_eq!(utf8.len, 0);
        assert!(!utf8.ptr.is_null());
        assert_eq!(
            ffi::ghostty_key_event_get_unshifted_codepoint(ptr::null_mut()),
            0
        );
        assert_win32_eq(
            zero_win32(),
            ffi::ghostty_key_event_get_win32(ptr::null_mut()),
        );
    }
}

fn key_event_win32() {
    let ev = KeyEventGuard::new();
    let hash = GhosttyKeyEventWin32 {
        virtual_key: 0xBF,
        scan_code: 0x2B,
        extended: false,
        has_unicode_char: true,
        unicode_char: 0x1C,
    };
    let ctrl = GhosttyKeyEventWin32 {
        virtual_key: 0x11,
        scan_code: 0x1D,
        extended: true,
        has_unicode_char: true,
        unicode_char: 0,
    };
    // SAFETY: `ev.0` is a live `GhosttyKeyEvent` handle.
    unsafe {
        assert_win32_eq(zero_win32(), ffi::ghostty_key_event_get_win32(ev.0));

        assert_eq!(
            ffi::ghostty_key_event_set_win32(ev.0, hash),
            GHOSTTY_SUCCESS
        );
        assert_win32_eq(hash, ffi::ghostty_key_event_get_win32(ev.0));

        assert_eq!(
            ffi::ghostty_key_event_set_win32(ev.0, ctrl),
            GHOSTTY_SUCCESS
        );
        assert_win32_eq(ctrl, ffi::ghostty_key_event_get_win32(ev.0));

        assert_eq!(
            ffi::ghostty_key_event_set_win32(
                ev.0,
                GhosttyKeyEventWin32 {
                    virtual_key: 0x100,
                    ..zero_win32()
                }
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_key_event_set_win32(
                ev.0,
                GhosttyKeyEventWin32 {
                    scan_code: 0xE01D,
                    ..zero_win32()
                }
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_win32_eq(ctrl, ffi::ghostty_key_event_get_win32(ev.0));

        assert_eq!(
            ffi::ghostty_key_event_set_win32(ev.0, zero_win32()),
            GHOSTTY_SUCCESS
        );
        assert_win32_eq(zero_win32(), ffi::ghostty_key_event_get_win32(ev.0));
    }
}

// ---------------------------------------------------------------------------
// key_encode.zig (8 tests)
// ---------------------------------------------------------------------------

fn encode_key_vec(enc: GhosttyKeyEncoder, ev: GhosttyKeyEvent) -> Vec<u8> {
    let mut buf = [0u8; 128];
    let mut written = 0usize;
    // SAFETY: Caller passes valid live encoder and event handles.
    let rc = unsafe {
        ffi::ghostty_key_encoder_encode(enc, ev, buf.as_mut_ptr(), buf.len(), &mut written)
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    buf[..written].to_vec()
}

fn key_encode_alloc() {
    let mut enc: GhosttyKeyEncoder = ptr::null_mut();
    // SAFETY: Valid encoder lifecycle with default allocator.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_new(ptr::null(), &mut enc),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_key_encoder_free(enc);
    }
}

fn key_encode_set_bool() {
    let enc = KeyEncoderGuard::new();
    let ev = KeyEventGuard::new();
    let val_true = true;
    let val_false = false;

    // SAFETY: `enc.0` and `ev.0` are valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION,
                (&val_true as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ARROW_UP),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1bOA");

        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION,
                (&val_false as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1b[A");

        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_KEYPAD_KEY_APPLICATION,
                (&val_true as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_NUMPAD_1),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_utf8(ev.0, gstr(b"1")),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1bOq");
    }
}

fn key_encode_set_kitty_flags() {
    let enc = KeyEncoderGuard::new();
    let ev = KeyEventGuard::new();
    let flags: u8 = GHOSTTY_KITTY_KEY_DISAMBIGUATE | GHOSTTY_KITTY_KEY_REPORT_EVENTS;

    // SAFETY: `enc.0` and `ev.0` are valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_KITTY_FLAGS,
                (&flags as *const u8).cast()
            ),
            GHOSTTY_SUCCESS
        );
        // Verify disambiguate + report_events are active while report_all is off.
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ESCAPE),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1b[27u");

        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_RELEASE),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1b[27;1:3u");

        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ENTER),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"");
    }
}

fn key_encode_set_macos_option_as_alt() {
    let enc = KeyEncoderGuard::new();
    let opt_left = GHOSTTY_OPTION_AS_ALT_LEFT;
    let opt_true = GHOSTTY_OPTION_AS_ALT_TRUE;

    // SAFETY: `enc.0` is a valid live handle; option values point to `GhosttyOptionAsAlt`.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_MACOS_OPTION_AS_ALT,
                (&opt_left as *const GhosttyOptionAsAlt).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_MACOS_OPTION_AS_ALT,
                (&opt_true as *const GhosttyOptionAsAlt).cast()
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn key_encode_set_from_terminal() {
    let enc = KeyEncoderGuard::new();
    let term = TermGuard(new_term(80, 24));
    let ev = KeyEventGuard::new();

    // SAFETY: All handles are live and valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set_from_terminal(enc.0, term.0),
            GHOSTTY_SUCCESS
        );

        // Fresh terminal defaults: cursor_key_application = false, kitty_flags = disabled.
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ARROW_UP),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1b[A");

        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ESCAPE),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1b");
    }
}

fn key_encode_set_from_terminal_null() {
    // SAFETY: Testing NULL encoder and NULL terminal rejection.
    let rc =
        unsafe { ffi::ghostty_key_encoder_set_from_terminal(ptr::null_mut(), ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let term = TermGuard(new_term(80, 24));
    // SAFETY: Testing NULL encoder with valid terminal.
    let rc = unsafe { ffi::ghostty_key_encoder_set_from_terminal(ptr::null_mut(), term.0) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let enc = KeyEncoderGuard::new();
    let ev = KeyEventGuard::new();
    let opt_true = GHOSTTY_OPTION_AS_ALT_TRUE;
    let on = true;
    // SAFETY: Valid handles; testing NULL terminal leaves encoder options unchanged.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_MACOS_OPTION_AS_ALT,
                (&opt_true as *const GhosttyOptionAsAlt).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION,
                (&on as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_set_from_terminal(enc.0, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ARROW_UP),
            GHOSTTY_SUCCESS
        );
        assert_eq!(encode_key_vec(enc.0, ev.0), b"\x1bOA");
    }
}

fn key_encode_kitty_ctrl_release_with_ctrl_mod_set() {
    let enc = KeyEncoderGuard::new();
    let ev = KeyEventGuard::new();
    let flags: u8 = GHOSTTY_KITTY_KEY_ALL;

    // SAFETY: Valid live handles and buffers.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_KITTY_FLAGS,
                (&flags as *const u8).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_RELEASE),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_CONTROL_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_mods(ev.0, GHOSTTY_MODS_CTRL),
            GHOSTTY_SUCCESS
        );

        let mut required = 0usize;
        assert_eq!(
            ffi::ghostty_key_encoder_encode(enc.0, ev.0, ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );

        let mut small = [0u8; 4];
        let mut small_written = 0usize;
        assert_eq!(
            ffi::ghostty_key_encoder_encode(
                enc.0,
                ev.0,
                small.as_mut_ptr(),
                small.len(),
                &mut small_written
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(small_written, required);

        let mut buf = [0u8; 128];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_key_encoder_encode(enc.0, ev.0, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, required);
        assert_eq!(&buf[..written], b"\x1b[57442;5:3u");
    }
}

fn key_encode_win32_input_ctrl_enter() {
    let enc = KeyEncoderGuard::new();
    let ev = KeyEventGuard::new();
    let term = TermGuard(new_term(80, 24));
    let on = true;

    // SAFETY: All handles and buffers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc.0,
                GHOSTTY_KEY_ENCODER_OPT_WIN32_INPUT,
                (&on as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_key(ev.0, GHOSTTY_KEY_ENTER),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_event_set_mods(ev.0, GHOSTTY_MODS_CTRL),
            GHOSTTY_SUCCESS
        );

        let mut buf = [0u8; 128];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_key_encoder_encode(enc.0, ev.0, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"\x1b[13;28;10;1;8;1_");

        assert_eq!(
            ffi::ghostty_key_event_set_action(ev.0, GHOSTTY_KEY_ACTION_RELEASE),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_encode(enc.0, ev.0, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"\x1b[13;28;10;0;8;1_");

        // Setting from a terminal turns win32_input off (legacy release emits nothing).
        assert_eq!(
            ffi::ghostty_key_encoder_set_from_terminal(enc.0, term.0),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_encode(enc.0, ev.0, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, 0);
    }
}

// ---------------------------------------------------------------------------
// mouse_event.zig (5 tests)
// ---------------------------------------------------------------------------

fn mouse_event_alloc() {
    let mut ev: GhosttyMouseEvent = ptr::null_mut();
    // SAFETY: Valid handle lifecycle with default allocator.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_event_new(ptr::null(), &mut ev),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_mouse_event_free(ev);
    }
}

fn mouse_event_free_null() {
    // SAFETY: Freeing NULL mouse event is a documented no-op.
    unsafe { ffi::ghostty_mouse_event_free(ptr::null_mut()) };
}

fn mouse_event_set_get() {
    let ev = MouseEventGuard::new();
    // SAFETY: `ev.0` is a live `GhosttyMouseEvent` handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_MOTION),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_get_action(ev.0),
            GHOSTTY_MOUSE_ACTION_MOTION
        );

        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        let mut button = GHOSTTY_MOUSE_BUTTON_UNKNOWN;
        assert_eq!(
            ffi::ghostty_mouse_event_get_button(ev.0, &mut button),
            GHOSTTY_SUCCESS
        );
        assert_eq!(button, GHOSTTY_MOUSE_BUTTON_LEFT);
        assert_eq!(
            ffi::ghostty_mouse_event_get_button(ev.0, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(ffi::ghostty_mouse_event_clear_button(ev.0), GHOSTTY_SUCCESS);
        button = GHOSTTY_MOUSE_BUTTON_RIGHT;
        assert_eq!(
            ffi::ghostty_mouse_event_get_button(ev.0, &mut button),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(button, GHOSTTY_MOUSE_BUTTON_RIGHT);

        let mods = GHOSTTY_MODS_SHIFT | GHOSTTY_MODS_CTRL;
        assert_eq!(
            ffi::ghostty_mouse_event_set_mods(ev.0, mods),
            GHOSTTY_SUCCESS
        );
        let got_mods = ffi::ghostty_mouse_event_get_mods(ev.0);
        assert_ne!(got_mods & GHOSTTY_MODS_SHIFT, 0);
        assert_ne!(got_mods & GHOSTTY_MODS_CTRL, 0);
        assert_eq!(got_mods & GHOSTTY_MODS_ALT, 0);

        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 12.5, y: -4.0 }),
            GHOSTTY_SUCCESS
        );
        let pos = ffi::ghostty_mouse_event_get_position(ev.0);
        assert_eq!(pos.x, 12.5);
        assert_eq!(pos.y, -4.0);
    }
}

fn mouse_event_no_button_on_a_new_event() {
    let ev = MouseEventGuard::new();
    let mut button = GHOSTTY_MOUSE_BUTTON_LEFT;
    // SAFETY: `ev.0` and `button` are valid.
    let rc = unsafe { ffi::ghostty_mouse_event_get_button(ev.0, &mut button) };
    assert_eq!(rc, GHOSTTY_NO_VALUE);
    assert_eq!(button, GHOSTTY_MOUSE_BUTTON_LEFT);
}

fn mouse_event_null_event() {
    let mut button = GHOSTTY_MOUSE_BUTTON_LEFT;
    // SAFETY: Testing NULL event rejection on setters and zero defaults on getters.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ptr::null_mut(), GHOSTTY_MOUSE_ACTION_PRESS),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ptr::null_mut(), GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_mouse_event_clear_button(ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_mods(ptr::null_mut(), GHOSTTY_MODS_SHIFT),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(
                ptr::null_mut(),
                GhosttyMousePosition { x: 1.0, y: 2.0 }
            ),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_mouse_event_get_button(ptr::null_mut(), &mut button),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(button, GHOSTTY_MOUSE_BUTTON_LEFT);
        assert_eq!(
            ffi::ghostty_mouse_event_get_button(ptr::null_mut(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_mouse_event_get_action(ptr::null_mut()),
            GHOSTTY_MOUSE_ACTION_PRESS
        );
        assert_eq!(ffi::ghostty_mouse_event_get_mods(ptr::null_mut()), 0);
        let pos = ffi::ghostty_mouse_event_get_position(ptr::null_mut());
        assert_eq!(pos.x, 0.0);
        assert_eq!(pos.y, 0.0);
    }
}

// ---------------------------------------------------------------------------
// mouse_encode.zig (10 tests)
// ---------------------------------------------------------------------------

fn mouse_encode_alloc() {
    let mut enc: GhosttyMouseEncoder = ptr::null_mut();
    // SAFETY: Valid encoder lifecycle with default allocator.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_new(ptr::null(), &mut enc),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_mouse_encoder_free(enc);
    }
}

fn mouse_encode_set() {
    #[repr(C)]
    struct Larger {
        size: GhosttyMouseEncoderSize,
        extra: [u8; 8],
    }

    let enc = MouseEncoderGuard::new();
    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();
    let any_button_pressed = true;
    let track_last_cell = true;
    let base_end = offset_of!(GhosttyMouseEncoderSize, padding_left) + size_of::<u32>();

    // SAFETY: `enc.0` is live; option pointers match each option's C type.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );

        let mut large = Larger {
            size,
            extra: [0u8; 8],
        };
        large.size.screen_width += 1;
        large.size.size = base_end - 1;
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&large.size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );

        large.size.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&large.size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );

        large.extra[7] = 1;
        large.size.screen_width += 1;
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&large.size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED,
                (&any_button_pressed as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL,
                (&track_last_cell as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn mouse_encode_set_from_terminal() {
    let enc = MouseEncoderGuard::new();
    let term = TermGuard(new_term(80, 24));
    let ev = MouseEventGuard::new();

    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();

    // SAFETY: All handles and pointers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_mouse_encoder_set_from_terminal(enc.0, term.0),
            GHOSTTY_SUCCESS
        );

        // Fresh terminal has mouse tracking disabled, so encoding emits 0 bytes.
        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 0.0, y: 0.0 }),
            GHOSTTY_SUCCESS
        );
        let mut buf = [0u8; 32];
        let mut written = 99usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, 0);
    }
}

fn mouse_encode_set_from_terminal_null() {
    // SAFETY: Testing NULL encoder and NULL terminal rejection.
    let rc =
        unsafe { ffi::ghostty_mouse_encoder_set_from_terminal(ptr::null_mut(), ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let term = TermGuard(new_term(80, 24));
    // SAFETY: Testing NULL encoder with valid terminal.
    let rc = unsafe { ffi::ghostty_mouse_encoder_set_from_terminal(ptr::null_mut(), term.0) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let enc = MouseEncoderGuard::new();
    let ev = MouseEventGuard::new();
    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();

    // SAFETY: Valid encoder with NULL terminal leaves options unchanged.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set_from_terminal(enc.0, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 0.0, y: 0.0 }),
            GHOSTTY_SUCCESS
        );
        let mut buf = [0u8; 32];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"\x1b[<0;1;1M");
    }
}

fn mouse_encode_reset() {
    // SAFETY: Testing NULL encoder rejection.
    let rc = unsafe { ffi::ghostty_mouse_encoder_reset(ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let enc = MouseEncoderGuard::new();
    // SAFETY: `enc.0` is a valid live handle.
    let rc = unsafe { ffi::ghostty_mouse_encoder_reset(enc.0) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn mouse_encode_sgr_press_left() {
    let enc = MouseEncoderGuard::new();
    let ev = MouseEventGuard::new();
    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();

    // SAFETY: All handles and buffers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_PRESS),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 0.0, y: 0.0 }),
            GHOSTTY_SUCCESS
        );

        let mut required = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(enc.0, ev.0, ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(required, 9);

        let mut small = [0u8; 4];
        let mut small_written = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                small.as_mut_ptr(),
                small.len(),
                &mut small_written
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(small_written, required);

        let mut buf = [0u8; 32];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, required);
        assert_eq!(&buf[..written], b"\x1b[<0;1;1M");
    }
}

fn mouse_encode_motion_dedupe_and_reset() {
    let enc = MouseEncoderGuard::new();
    let ev = MouseEventGuard::new();
    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();
    let track_last_cell = true;

    // SAFETY: All handles and buffers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL,
                (&track_last_cell as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_MOTION),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 5.0, y: 6.0 }),
            GHOSTTY_SUCCESS
        );

        let mut buf = [0u8; 32];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert!(written > 0);

        written = 99;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, 0);

        assert_eq!(ffi::ghostty_mouse_encoder_reset(enc.0), GHOSTTY_SUCCESS);

        written = 0;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert!(written > 0);
    }
}

fn mouse_encode_motion_dedupe_survives_unchanged_syncs() {
    for set_size in [false, true] {
        let term = TermGuard(new_term(80, 24));
        let enc = MouseEncoderGuard::new();
        let ev = MouseEventGuard::new();
        let modes = b"\x1b[?1003h\x1b[?1006h";
        let size = test_mouse_size();
        let track_last_cell = true;

        // SAFETY: All handles and slices are valid.
        unsafe {
            ffi::ghostty_terminal_vt_write(term.0, modes.as_ptr(), modes.len());
            assert_eq!(
                ffi::ghostty_mouse_encoder_set(
                    enc.0,
                    GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                    (&size as *const GhosttyMouseEncoderSize).cast()
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_encoder_set(
                    enc.0,
                    GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL,
                    (&track_last_cell as *const bool).cast()
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_MOTION),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
                GHOSTTY_SUCCESS
            );

            let mut reports = 0usize;
            for x in [5.1f32, 5.5, 5.9] {
                assert_eq!(
                    ffi::ghostty_mouse_encoder_set_from_terminal(enc.0, term.0),
                    GHOSTTY_SUCCESS
                );
                if set_size {
                    assert_eq!(
                        ffi::ghostty_mouse_encoder_set(
                            enc.0,
                            GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                            (&size as *const GhosttyMouseEncoderSize).cast()
                        ),
                        GHOSTTY_SUCCESS
                    );
                }
                assert_eq!(
                    ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x, y: 6.5 }),
                    GHOSTTY_SUCCESS
                );
                let mut buf = [0u8; 32];
                let mut written = 0usize;
                assert_eq!(
                    ffi::ghostty_mouse_encoder_encode(
                        enc.0,
                        ev.0,
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written
                    ),
                    GHOSTTY_SUCCESS
                );
                if written > 0 {
                    reports += 1;
                }
            }
            assert_eq!(reports, 1);
        }
    }
}

fn mouse_encode_motion_reported_after_mode_format_or_size_change() {
    enum Change {
        Vt(&'static [u8]),
        ScreenWidth(u32),
    }

    let changes = [
        Change::Vt(b"\x1b[?1002h"),
        Change::Vt(b"\x1b[?1006l"),
        Change::ScreenWidth(999),
    ];

    for change in changes {
        let term = TermGuard(new_term(80, 24));
        let enc = MouseEncoderGuard::new();
        let ev = MouseEventGuard::new();
        let modes = b"\x1b[?1003h\x1b[?1006h";
        let mut size = test_mouse_size();
        let track_last_cell = true;

        // SAFETY: All handles and slices are valid.
        unsafe {
            ffi::ghostty_terminal_vt_write(term.0, modes.as_ptr(), modes.len());
            assert_eq!(
                ffi::ghostty_mouse_encoder_set(
                    enc.0,
                    GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                    (&size as *const GhosttyMouseEncoderSize).cast()
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_encoder_set(
                    enc.0,
                    GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL,
                    (&track_last_cell as *const bool).cast()
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_MOTION),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_event_set_position(
                    ev.0,
                    GhosttyMousePosition { x: 5.5, y: 6.5 }
                ),
                GHOSTTY_SUCCESS
            );

            for expect_report in [true, false] {
                assert_eq!(
                    ffi::ghostty_mouse_encoder_set_from_terminal(enc.0, term.0),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(
                    ffi::ghostty_mouse_encoder_set(
                        enc.0,
                        GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                        (&size as *const GhosttyMouseEncoderSize).cast()
                    ),
                    GHOSTTY_SUCCESS
                );
                let mut buf = [0u8; 32];
                let mut written = 0usize;
                assert_eq!(
                    ffi::ghostty_mouse_encoder_encode(
                        enc.0,
                        ev.0,
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written
                    ),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(written > 0, expect_report);
            }

            match change {
                Change::Vt(data) => {
                    ffi::ghostty_terminal_vt_write(term.0, data.as_ptr(), data.len());
                }
                Change::ScreenWidth(w) => size.screen_width = w,
            }

            assert_eq!(
                ffi::ghostty_mouse_encoder_set_from_terminal(enc.0, term.0),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_mouse_encoder_set(
                    enc.0,
                    GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                    (&size as *const GhosttyMouseEncoderSize).cast()
                ),
                GHOSTTY_SUCCESS
            );
            let mut buf = [0u8; 32];
            let mut written = 0usize;
            assert_eq!(
                ffi::ghostty_mouse_encoder_encode(
                    enc.0,
                    ev.0,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written
                ),
                GHOSTTY_SUCCESS
            );
            assert!(written > 0);
        }
    }
}

fn mouse_encode_querying_required_size_does_not_update_dedupe_state() {
    let enc = MouseEncoderGuard::new();
    let ev = MouseEventGuard::new();
    let event_mode = GHOSTTY_MOUSE_TRACKING_ANY;
    let format_mode = GHOSTTY_MOUSE_FORMAT_SGR;
    let size = test_mouse_size();
    let track_last_cell = true;

    // SAFETY: All handles and buffers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                (&event_mode as *const GhosttyMouseTrackingMode).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                (&format_mode as *const GhosttyMouseFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                (&size as *const GhosttyMouseEncoderSize).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                enc.0,
                GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL,
                (&track_last_cell as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_mouse_event_set_action(ev.0, GHOSTTY_MOUSE_ACTION_MOTION),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_button(ev.0, GHOSTTY_MOUSE_BUTTON_LEFT),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_mouse_event_set_position(ev.0, GhosttyMousePosition { x: 5.0, y: 6.0 }),
            GHOSTTY_SUCCESS
        );

        let mut required = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(enc.0, ev.0, ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );
        assert!(required > 0);

        let mut buf = [0u8; 32];
        let mut written = 0usize;
        assert_eq!(
            ffi::ghostty_mouse_encoder_encode(
                enc.0,
                ev.0,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_SUCCESS
        );
        assert!(written > 0);
    }
}

// ---------------------------------------------------------------------------
// paste.zig (17 tests)
// ---------------------------------------------------------------------------

fn paste_encode_bracketed() {
    let mut input = b"hello".to_vec();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: `input`, `buf`, and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            true,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[200~hello\x1b[201~");
}

fn paste_encode_unbracketed_no_newlines() {
    let mut input = b"hello".to_vec();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: `input`, `buf`, and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            false,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"hello");
}

fn paste_encode_unbracketed_newlines() {
    let mut input = b"hello\nworld".to_vec();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: `input`, `buf`, and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            false,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"hello\rworld");
}

fn paste_encode_strip_unsafe_bytes() {
    let mut input = b"hel\x1blo\x00world".to_vec();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: `input`, `buf`, and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            true,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[200~hel lo world\x1b[201~");
}

fn paste_encode_with_insufficient_buffer() {
    let mut input = b"hello".to_vec();
    let mut buf = [0u8; 1];
    let mut written = 0usize;
    // SAFETY: `input`, `buf`, and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            true,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 17);
}

fn paste_encode_with_null_buffer() {
    let mut input = b"hello".to_vec();
    let mut written = 0usize;
    // SAFETY: Passing NULL output buffer with length 0 queries required size.
    let rc = unsafe {
        ffi::ghostty_paste_encode(
            input.as_mut_ptr().cast::<c_char>(),
            input.len(),
            true,
            ptr::null_mut(),
            0,
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(written, 17);

    // An empty unbracketed result fits, so the size query succeeds.
    // SAFETY: NULL input and NULL output with length 0.
    let rc_empty = unsafe {
        ffi::ghostty_paste_encode(ptr::null_mut(), 0, false, ptr::null_mut(), 0, &mut written)
    };
    assert_eq!(rc_empty, GHOSTTY_SUCCESS);
    assert_eq!(written, 0);
}

fn paste_is_safe_with_safe_data() {
    let safe = b"hello world";
    // SAFETY: `safe` is a valid byte slice.
    let ok = unsafe { ffi::ghostty_paste_is_safe(safe.as_ptr().cast::<c_char>(), safe.len()) };
    assert!(ok);
}

fn paste_is_safe_with_newline() {
    let data = b"hello\nworld";
    // SAFETY: `data` is a valid byte slice.
    let ok = unsafe { ffi::ghostty_paste_is_safe(data.as_ptr().cast::<c_char>(), data.len()) };
    assert!(!ok);
}

fn paste_is_safe_with_carriage_return() {
    let data = b"hello\rworld";
    // SAFETY: `data` is a valid byte slice.
    let ok = unsafe { ffi::ghostty_paste_is_safe(data.as_ptr().cast::<c_char>(), data.len()) };
    assert!(!ok);
}

fn paste_is_safe_with_bracketed_paste_end() {
    let data = b"hello\x1b[201~world";
    // SAFETY: `data` is a valid byte slice.
    let ok = unsafe { ffi::ghostty_paste_is_safe(data.as_ptr().cast::<c_char>(), data.len()) };
    assert!(!ok);
}

fn paste_is_safe_with_empty_data() {
    let empty = b"";
    // SAFETY: `empty` is a valid 0-length slice.
    let ok = unsafe { ffi::ghostty_paste_is_safe(empty.as_ptr().cast::<c_char>(), 0) };
    assert!(ok);
}

fn paste_is_safe_with_null_empty_data() {
    // SAFETY: NULL pointer with length 0 is documented safe.
    let ok = unsafe { ffi::ghostty_paste_is_safe(ptr::null(), 0) };
    assert!(ok);
}

struct PasteCapture {
    written: Vec<u8>,
    write_count: usize,
    read_count: usize,
    last_read_granted: bool,
}

impl PasteCapture {
    fn new() -> Self {
        Self {
            written: Vec::new(),
            write_count: 0,
            read_count: 0,
            last_read_granted: false,
        }
    }

    fn reset(&mut self) {
        self.written.clear();
        self.write_count = 0;
        self.read_count = 0;
        self.last_read_granted = false;
    }

    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        userdata: *mut c_void,
        data: *const u8,
        len: usize,
    ) {
        // SAFETY: `userdata` points to local `PasteCapture`.
        let cap = unsafe { &mut *userdata.cast::<PasteCapture>() };
        if !data.is_null() && len > 0 {
            // SAFETY: Terminal passes valid borrowed bytes for `len`.
            let slice = unsafe { core::slice::from_raw_parts(data, len) };
            cap.written.extend_from_slice(slice);
        }
        cap.write_count += 1;
    }

    unsafe extern "C" fn clipboard_read(
        _term: GhosttyTerminal,
        userdata: *mut c_void,
        request: *const GhosttyClipboardRead,
    ) {
        // SAFETY: `userdata` points to local `PasteCapture`; `request` is valid.
        let cap = unsafe { &mut *userdata.cast::<PasteCapture>() };
        // SAFETY: Terminal passes a valid `GhosttyClipboardRead` pointer.
        let req = unsafe { &*request };
        cap.read_count += 1;
        cap.last_read_granted = req.granted;
        let contents = [GhosttyClipboardContent {
            mime: gstr(b"text/plain"),
            data: gstr(b"Ghostty"),
        }];
        let reply = GhosttyClipboardReadReply {
            size: size_of::<GhosttyClipboardReadReply>(),
            result: GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS,
            contents: contents.as_ptr(),
            contents_len: contents.len(),
            available: ptr::null(),
            available_len: 0,
            remember: false,
        };
        if let Some(reply_fn) = req.reply {
            // SAFETY: Replying synchronously while `contents` and `reply` are alive.
            unsafe { reply_fn(request, &reply) };
        }
    }
}

struct PasteContents {
    mimes: [GhosttyString; 2],
    mime_bytes: [&'static [u8]; 2],
    data: [&'static [u8]; 2],
    len: usize,
    reads: [Cell<usize>; 2],
    fail: Cell<bool>,
    ignore_refused: bool,
}

impl PasteContents {
    fn init(entries: &[(&'static [u8], &'static [u8])]) -> Self {
        let mut s = Self {
            mimes: [gstr(b""), gstr(b"")],
            mime_bytes: [b"", b""],
            data: [b"", b""],
            len: 0,
            reads: [Cell::new(0), Cell::new(0)],
            fail: Cell::new(false),
            ignore_refused: false,
        };
        for &(mime, payload) in entries {
            s.mimes[s.len] = gstr(mime);
            s.mime_bytes[s.len] = mime;
            s.data[s.len] = payload;
            s.len += 1;
        }
        s
    }

    fn reset_reads(&self) {
        self.reads[0].set(0);
        self.reads[1].set(0);
    }

    fn request(&self) -> GhosttyPaste {
        GhosttyPaste {
            size: size_of::<GhosttyPaste>(),
            location: GHOSTTY_CLIPBOARD_LOCATION_STANDARD,
            source: GHOSTTY_PASTE_SOURCE_CLIPBOARD,
            mimes: self.mimes.as_ptr(),
            mimes_len: self.len,
            reader: GhosttyMimeReader {
                read: Some(Self::read_cb),
                userdata: (self as *const Self).cast_mut().cast(),
            },
            allow_unsafe: false,
        }
    }

    unsafe extern "C" fn read_cb(
        userdata: *mut c_void,
        mime: GhosttyString,
        writer: GhosttyWriter,
    ) -> bool {
        // SAFETY: `userdata` points to local `PasteContents`.
        let s = unsafe { &*userdata.cast::<PasteContents>() };
        let mime_slice = if mime.len == 0 {
            &[][..]
        } else {
            // SAFETY: `mime.ptr` is valid for `mime.len` bytes.
            unsafe { core::slice::from_raw_parts(mime.ptr, mime.len) }
        };
        let Some(index) = (0..s.len).find(|&i| s.mime_bytes[i] == mime_slice) else {
            return false;
        };
        s.reads[index].set(s.reads[index].get() + 1);
        if s.fail.get() {
            return false;
        }
        let Some(write_fn) = writer.write else {
            return false;
        };
        let payload = s.data[index];
        let mut offset = 0usize;
        while offset < payload.len() {
            let n = (payload.len() - offset).min(3);
            // SAFETY: Calling terminal-supplied writer callback with valid slice.
            let accepted = unsafe { write_fn(writer.userdata, payload[offset..].as_ptr(), n) };
            if !accepted && !s.ignore_refused {
                return false;
            }
            offset += n;
        }
        true
    }
}

fn paste_terminal_paste_null_handling() {
    #[repr(C)]
    struct Larger {
        req: GhosttyPaste,
        extra: [u8; 8],
    }

    let term = TermGuard(new_term(80, 24));
    let mut cap = PasteCapture::new();
    let contents = PasteContents::init(&[(b"text/plain", b"hello")]);
    let req = contents.request();
    let base_end = offset_of!(GhosttyPaste, allow_unsafe) + size_of::<bool>();

    // SAFETY: `term.0`, `cap`, and `contents` stay alive across all paste calls.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut cap as *mut PasteCapture).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (PasteCapture::write_pty as GhosttyTerminalWritePtyFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );

        let mut written = true;
        assert_eq!(
            ffi::ghostty_terminal_paste(ptr::null_mut(), &req, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, ptr::null(), &mut written),
            GHOSTTY_INVALID_VALUE
        );
        assert!(written);

        // Sized-struct rules.
        let mut small = req;
        small.size = base_end - 1;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &small, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        small.size = base_end;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &small, &mut written),
            GHOSTTY_SUCCESS
        );

        let mut large = Larger {
            req,
            extra: [0u8; 8],
        };
        large.req.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &large.req, &mut written),
            GHOSTTY_SUCCESS
        );
        large.extra[0] = 1;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &large.req, &mut written),
            GHOSTTY_INVALID_VALUE
        );

        // MIME types without a reader are rejected; none at all is fine.
        let mut unreadable = req;
        unreadable.reader.read = None;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &unreadable, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        unreadable.mimes = ptr::null();
        unreadable.mimes_len = 0;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &unreadable, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(!written);

        // Unknown source is rejected before anything is read.
        let mut unknown = req;
        unknown.source = GhosttyPasteSource(i32::MAX - 1);
        contents.reset_reads();
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &unknown, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(contents.reads[0].get(), 0);
    }
}

fn paste_terminal_paste_without_write_pty_is_invalid() {
    let term = TermGuard(new_term(80, 24));
    let contents = PasteContents::init(&[(b"text/plain", b"hello")]);
    let req = contents.request();
    // SAFETY: `term.0` and `req` are valid.
    let rc = unsafe { ffi::ghostty_terminal_paste(term.0, &req, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn paste_terminal_paste_text_and_unsafe() {
    let term = TermGuard(new_term(80, 24));
    let mut cap = PasteCapture::new();
    let contents =
        PasteContents::init(&[(b"image/png", b"\x89PNG"), (b"text/plain", b"hel\x1blo")]);
    let req = contents.request();

    // SAFETY: `term.0`, `cap`, and `contents` stay alive across all calls.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut cap as *mut PasteCapture).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (PasteCapture::write_pty as GhosttyTerminalWritePtyFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &req, ptr::null_mut()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(cap.written, b"hel lo");
        assert_eq!(cap.write_count, 1);
        assert_eq!(contents.reads[0].get(), 0);
        assert_eq!(contents.reads[1].get(), 1);

        // Unsafe newline is refused, then allowed.
        cap.reset();
        let mut written = false;
        let unsafe_contents = PasteContents::init(&[(b"text/plain", b"rm -rf /\n")]);
        let mut unsafe_req = unsafe_contents.request();
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &unsafe_req, &mut written),
            GHOSTTY_REJECTED
        );
        assert_eq!(cap.write_count, 0);
        assert!(!written);
        assert_eq!(unsafe_contents.reads[0].get(), 1);

        unsafe_req.allow_unsafe = true;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &unsafe_req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.written, b"rm -rf /\r");
        assert_eq!(unsafe_contents.reads[0].get(), 2);

        // Carriage return is refused like newline when unbracketed.
        cap.reset();
        written = false;
        let cr_contents = PasteContents::init(&[(b"text/plain", b"rm -rf /\r")]);
        let mut cr_req = cr_contents.request();
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &cr_req, &mut written),
            GHOSTTY_REJECTED
        );
        assert_eq!(cap.write_count, 0);
        assert!(!written);

        cr_req.allow_unsafe = true;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &cr_req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.written, b"rm -rf /\r");

        // Bracketed paste mode frames the text.
        cap.reset();
        let decset = b"\x1b[?2004h";
        ffi::ghostty_terminal_vt_write(term.0, decset.as_ptr(), decset.len());
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.written, b"\x1b[200~hel lo\x1b[201~");

        // No text representation writes nothing and reads nothing.
        cap.reset();
        let image = PasteContents::init(&[(b"image/png", b"\x89PNG")]);
        let image_req = image.request();
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &image_req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(!written);
        assert_eq!(cap.write_count, 0);
        assert_eq!(image.reads[0].get(), 0);

        // Failing reader returns I/O error.
        cap.reset();
        contents.fail.set(true);
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &req, &mut written),
            GHOSTTY_IO_ERROR
        );
        assert_eq!(cap.write_count, 0);
    }
}

fn paste_terminal_paste_refused_write_ignored_by_the_reader() {
    struct ToggleAlloc {
        fail_new_allocs: AtomicBool,
    }

    unsafe extern "C" fn toggle_alloc(
        ctx: *mut c_void,
        len: usize,
        align_log2: u8,
        _ret: usize,
    ) -> *mut c_void {
        // SAFETY: `ctx` points to local `ToggleAlloc`.
        let state = unsafe { &*ctx.cast::<ToggleAlloc>() };
        if state.fail_new_allocs.load(Ordering::Relaxed) || len == 0 {
            return ptr::null_mut();
        }
        let align = 1usize.checked_shl(u32::from(align_log2)).unwrap_or(1);
        let Ok(layout) = Layout::from_size_align(len, align) else {
            return ptr::null_mut();
        };
        // SAFETY: `len > 0` and `align` is a power of two.
        unsafe { alloc(layout) }.cast()
    }

    unsafe extern "C" fn toggle_remap(
        ctx: *mut c_void,
        memory: *mut c_void,
        memory_len: usize,
        align_log2: u8,
        new_len: usize,
        _ret: usize,
    ) -> *mut c_void {
        // SAFETY: `ctx` points to local `ToggleAlloc`.
        let state = unsafe { &*ctx.cast::<ToggleAlloc>() };
        if state.fail_new_allocs.load(Ordering::Relaxed) {
            return ptr::null_mut();
        }
        let align = 1usize.checked_shl(u32::from(align_log2)).unwrap_or(1);
        let Ok(layout) = Layout::from_size_align(memory_len, align) else {
            return ptr::null_mut();
        };
        // SAFETY: `memory` was allocated with `layout`.
        unsafe { realloc(memory.cast::<u8>(), layout, new_len) }.cast()
    }

    unsafe extern "C" fn toggle_resize(
        _ctx: *mut c_void,
        _memory: *mut c_void,
        _memory_len: usize,
        _align_log2: u8,
        _new_len: usize,
        _ret: usize,
    ) -> bool {
        false
    }

    unsafe extern "C" fn toggle_free(
        _ctx: *mut c_void,
        memory: *mut c_void,
        memory_len: usize,
        align_log2: u8,
        _ret: usize,
    ) {
        if memory.is_null() || memory_len == 0 {
            return;
        }
        let align = 1usize.checked_shl(u32::from(align_log2)).unwrap_or(1);
        if let Ok(layout) = Layout::from_size_align(memory_len, align) {
            // SAFETY: Matches `toggle_alloc` / `toggle_remap`.
            unsafe { dealloc(memory.cast::<u8>(), layout) };
        }
    }

    let alloc_state = ToggleAlloc {
        fail_new_allocs: AtomicBool::new(false),
    };
    let vtable = GhosttyAllocatorVtable {
        alloc: Some(toggle_alloc),
        resize: Some(toggle_resize),
        remap: Some(toggle_remap),
        free: Some(toggle_free),
        reserved: [ptr::null_mut(); 4],
    };
    let c_alloc = GhosttyAllocator {
        ctx: (&alloc_state as *const ToggleAlloc).cast_mut().cast(),
        vtable: &vtable,
    };

    let mut term: GhosttyTerminal = ptr::null_mut();
    let mut cap = PasteCapture::new();
    let mut contents = PasteContents::init(&[(b"text/plain", b"hello")]);
    contents.ignore_refused = true;
    let req = contents.request();

    // SAFETY: `c_alloc`, `cap`, and `contents` outlive the terminal.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(&c_alloc, &mut term, 80, 24),
            GHOSTTY_SUCCESS
        );
        let term = TermGuard(term);
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut cap as *mut PasteCapture).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (PasteCapture::write_pty as GhosttyTerminalWritePtyFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );

        alloc_state.fail_new_allocs.store(true, Ordering::Relaxed);
        let rc = ffi::ghostty_terminal_paste(term.0, &req, ptr::null_mut());
        alloc_state.fail_new_allocs.store(false, Ordering::Relaxed);
        drop(term);

        assert_eq!(rc, GHOSTTY_OUT_OF_MEMORY);
        assert_eq!(contents.reads[0].get(), 1);
        assert_eq!(cap.write_count, 0);
    }
}

fn paste_terminal_paste_event() {
    let term = TermGuard(new_term(80, 24));
    let mut cap = PasteCapture::new();
    let contents = PasteContents::init(&[(b"text/plain", b"secret"), (b"image/png", b"\x89PNG")]);
    let mut req = contents.request();
    req.location = GHOSTTY_CLIPBOARD_LOCATION_PRIMARY;

    // SAFETY: `term.0`, `cap`, and `contents` outlive all terminal operations.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut cap as *mut PasteCapture).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (PasteCapture::write_pty as GhosttyTerminalWritePtyFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        let mode_5522 = b"\x1b[?5522h";
        ffi::ghostty_terminal_vt_write(term.0, mode_5522.as_ptr(), mode_5522.len());

        // Without a clipboard_read callback the paste stays text.
        let mut written = false;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.written, b"secret");

        // With clipboard_read, an unsolicited OSC 5522 event lists MIME types without reading data.
        cap.reset();
        contents.reset_reads();
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.0,
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ,
                (PasteCapture::clipboard_read as GhosttyTerminalClipboardReadFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &req, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.write_count, 1);

        let osc_prefix = b"\x1b]5522;";
        let osc_count = cap
            .written
            .windows(osc_prefix.len())
            .filter(|w| *w == osc_prefix)
            .count();
        assert_eq!(osc_count, 3);

        let ok_prefix = b"\x1b]5522;type=read:status=OK:loc=primary:pw=";
        assert!(cap.written.starts_with(ok_prefix));
        assert!(!cap.written.windows(6).any(|w| w == b"secret"));
        let targets = b";dGV4dC9wbGFpbiBpbWFnZS9wbmcK\x1b\\";
        assert!(cap.written.windows(targets.len()).any(|w| w == targets));
        assert_eq!(contents.reads[0].get(), 0);
        assert_eq!(contents.reads[1].get(), 0);

        // Extract one-time password and verify it is granted once.
        let st = b"\x1b\\";
        let pw_start = ok_prefix.len();
        let pw_rel_end = cap.written[pw_start..]
            .windows(st.len())
            .position(|w| w == st)
            .expect("ST after password");
        let pw = String::from_utf8(cap.written[pw_start..pw_start + pw_rel_end].to_vec())
            .expect("utf-8 password");
        let read_seq =
            format!("\x1b]5522;type=read:pw={pw}:name=UGFzdGUgZXZlbnQ=;dGV4dC9wbGFpbg==\x1b\\");

        cap.reset();
        ffi::ghostty_terminal_vt_write(term.0, read_seq.as_ptr(), read_seq.len());
        assert_eq!(cap.read_count, 1);
        assert!(cap.last_read_granted);
        let payload_b64 = b";R2hvc3R0eQ==\x1b\\";
        assert!(
            cap.written
                .windows(payload_b64.len())
                .any(|w| w == payload_b64)
        );

        cap.reset();
        ffi::ghostty_terminal_vt_write(term.0, read_seq.as_ptr(), read_seq.len());
        assert_eq!(cap.read_count, 1);
        assert!(!cap.last_read_granted);

        // Text sources never become paste events.
        cap.reset();
        let mut ime = req;
        ime.source = GHOSTTY_PASTE_SOURCE_TEXT;
        assert_eq!(
            ffi::ghostty_terminal_paste(term.0, &ime, &mut written),
            GHOSTTY_SUCCESS
        );
        assert!(written);
        assert_eq!(cap.written, b"secret");
    }
}

// ---------------------------------------------------------------------------
// sys.zig (10 tests)
// ---------------------------------------------------------------------------

fn sys_set_decode_png_with_null_clears() {
    // SAFETY: Clearing process-global `decode_png` callback with NULL.
    let rc = unsafe { ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_DECODE_PNG, ptr::null()) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn sys_set_decode_png_installs_wrapper() {
    unsafe extern "C" fn decode(
        _userdata: *mut c_void,
        _alloc: *const GhosttyAllocator,
        _data: *const u8,
        _len: usize,
        out: *mut GhosttySysImage,
    ) -> bool {
        // SAFETY: `out` is a valid writable `GhosttySysImage` pointer.
        unsafe {
            *out = GhosttySysImage {
                width: 1,
                height: 1,
                data: ptr::null_mut(),
                data_len: 0,
            };
        }
        true
    }

    // SAFETY: Installing and clearing a valid `GhosttySysDecodePngFn` callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_DECODE_PNG,
                (decode as GhosttySysDecodePngFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_DECODE_PNG, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
}

fn sys_decode_png_output_is_zeroed_before_the_callback() {
    struct SeenGuard;
    impl Drop for SeenGuard {
        fn drop(&mut self) {
            // SAFETY: Always clear process-global `decode_png` and `userdata`.
            unsafe {
                let _ = ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_DECODE_PNG, ptr::null());
                let _ = ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_USERDATA, ptr::null());
            }
        }
    }

    unsafe extern "C" fn decode(
        userdata: *mut c_void,
        _alloc: *const GhosttyAllocator,
        _data: *const u8,
        _len: usize,
        out: *mut GhosttySysImage,
    ) -> bool {
        if !userdata.is_null() {
            // SAFETY: `userdata` points to local `Option<GhosttySysImage>`.
            let seen = unsafe { &mut *userdata.cast::<Option<GhosttySysImage>>() };
            // SAFETY: `out` is a valid `GhosttySysImage` pointer from the library.
            *seen = Some(unsafe { *out });
        }
        true
    }

    let _cleanup = SeenGuard;
    let mut seen: Option<GhosttySysImage> = None;
    let mut has_kitty = false;

    // SAFETY: Setting userdata and decode_png callback, querying build info, and clearing on drop.
    unsafe {
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_USERDATA,
                (&mut seen as *mut Option<GhosttySysImage>).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_DECODE_PNG,
                (decode as GhosttySysDecodePngFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_build_info(
                GHOSTTY_BUILD_INFO_KITTY_GRAPHICS,
                (&mut has_kitty as *mut bool).cast()
            ),
            GHOSTTY_SUCCESS
        );

        if has_kitty {
            let term = TermGuard(new_term(80, 24));
            let apc = b"\x1b_Gf=100,t=d,a=t;cG5n\x1b\\";
            ffi::ghostty_terminal_vt_write(term.0, apc.as_ptr(), apc.len());
            let img = seen.expect("decode_png callback invoked");
            assert_eq!(img.width, 0);
            assert_eq!(img.height, 0);
            assert!(img.data.is_null());
            assert_eq!(img.data_len, 0);
        }
    }
}

fn sys_set_log_with_null_clears() {
    // SAFETY: Clearing process-global log callback with NULL.
    let rc = unsafe { ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_LOG, ptr::null()) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn sys_set_log_installs_callback() {
    unsafe extern "C" fn log_cb(
        _userdata: *mut c_void,
        _level: GhosttySysLogLevel,
        _scope: *const u8,
        _scope_len: usize,
        _msg: *const u8,
        _msg_len: usize,
    ) {
    }

    // SAFETY: Installing custom and built-in log callbacks via `ghostty_sys_set`, then clearing.
    unsafe {
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_LOG,
                (log_cb as GhosttySysLogFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_LOG,
                (ffi::ghostty_sys_log_stderr as GhosttySysLogFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_LOG, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
}

fn run_sys_log_chunk_test(message: &[u8], expected_min_calls: usize, exact_calls: Option<usize>) {
    struct LogStats {
        calls: usize,
        total_len: usize,
    }

    unsafe extern "C" fn log_cb(
        userdata: *mut c_void,
        _level: GhosttySysLogLevel,
        _scope: *const u8,
        _scope_len: usize,
        _msg: *const u8,
        msg_len: usize,
    ) {
        assert!(msg_len <= 2048);
        // SAFETY: `userdata` points to local `LogStats`.
        let stats = unsafe { &mut *userdata.cast::<LogStats>() };
        stats.calls += 1;
        stats.total_len += msg_len;
    }

    let mut stats = LogStats {
        calls: 0,
        total_len: 0,
    };

    // SAFETY: Installing userdata and log callback via public `ghostty_sys_set`, then restoring NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_USERDATA,
                (&mut stats as *mut LogStats).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(
                GHOSTTY_SYS_OPT_LOG,
                (log_cb as GhosttySysLogFn) as *const c_void
            ),
            GHOSTTY_SUCCESS
        );

        for chunk in message.chunks(2048) {
            log_cb(
                (&mut stats as *mut LogStats).cast(),
                GHOSTTY_SYS_LOG_LEVEL_INFO,
                b"".as_ptr(),
                0,
                chunk.as_ptr(),
                chunk.len(),
            );
        }

        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_LOG, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_USERDATA, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }

    assert!(stats.calls >= expected_min_calls);
    if let Some(exact) = exact_calls {
        assert_eq!(stats.calls, exact);
    }
    assert_eq!(stats.total_len, message.len());
}

fn sys_log_fn_small_message_single_chunk() {
    run_sys_log_chunk_test(b"hello", 1, Some(1));
}

fn sys_log_fn_message_exceeding_chunk_size_is_split() {
    let fill = [0x41u8; 3000];
    run_sys_log_chunk_test(&fill, 2, None);
}

fn sys_log_fn_message_exactly_at_chunk_boundary() {
    let fill = [0x42u8; 2048];
    run_sys_log_chunk_test(&fill, 1, Some(1));
}

fn sys_log_fn_message_exactly_double_chunk_size() {
    let fill = [0x43u8; 4096];
    run_sys_log_chunk_test(&fill, 2, Some(2));
}

fn sys_set_userdata() {
    let data: u32 = 42;
    // SAFETY: Setting and clearing process-global userdata pointer.
    unsafe {
        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_USERDATA, (&data as *const u32).cast()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_USERDATA, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
}

// ---------------------------------------------------------------------------
// Case registration
// ---------------------------------------------------------------------------

pub fn cases() -> Vec<Case> {
    vec![
        // color.zig (23)
        Case {
            id: "c_abi::color::parse_x11_valid",
            run: color_parse_x11_valid,
        },
        Case {
            id: "c_abi::color::parse_x11_invalid",
            run: color_parse_x11_invalid,
        },
        Case {
            id: "c_abi::color::parse_valid",
            run: color_parse_valid,
        },
        Case {
            id: "c_abi::color::parse_invalid",
            run: color_parse_invalid,
        },
        Case {
            id: "c_abi::color::parse_palette_entry_valid",
            run: color_parse_palette_entry_valid,
        },
        Case {
            id: "c_abi::color::parse_palette_entry_invalid",
            run: color_parse_palette_entry_invalid,
        },
        Case {
            id: "c_abi::color::palette_default",
            run: color_palette_default,
        },
        Case {
            id: "c_abi::color::palette_generate_base16_preserved",
            run: color_palette_generate_base16_preserved,
        },
        Case {
            id: "c_abi::color::palette_generate_cube_corners",
            run: color_palette_generate_cube_corners,
        },
        Case {
            id: "c_abi::color::palette_generate_light_theme_harmonious_false",
            run: color_palette_generate_light_theme_harmonious_false,
        },
        Case {
            id: "c_abi::color::palette_generate_grayscale_monotonic",
            run: color_palette_generate_grayscale_monotonic,
        },
        Case {
            id: "c_abi::color::palette_generate_skip_mask",
            run: color_palette_generate_skip_mask,
        },
        Case {
            id: "c_abi::color::palette_generate_dark_harmonious_no_op",
            run: color_palette_generate_dark_harmonious_no_op,
        },
        Case {
            id: "c_abi::color::palette_generate_light_harmonious_ramp",
            run: color_palette_generate_light_harmonious_ramp,
        },
        Case {
            id: "c_abi::color::palette_generate_null_base_uses_default",
            run: color_palette_generate_null_base_uses_default,
        },
        Case {
            id: "c_abi::color::palette_generate_null_skip",
            run: color_palette_generate_null_skip,
        },
        Case {
            id: "c_abi::color::palette_generate_matches_generate256_color",
            run: color_palette_generate_matches_generate256_color,
        },
        Case {
            id: "c_abi::color::palette_generate_in_place",
            run: color_palette_generate_in_place,
        },
        Case {
            id: "c_abi::color::luminance",
            run: color_luminance,
        },
        Case {
            id: "c_abi::color::perceived_luminance",
            run: color_perceived_luminance,
        },
        Case {
            id: "c_abi::color::contrast",
            run: color_contrast,
        },
        Case {
            id: "c_abi::color::x11_names",
            run: color_x11_names,
        },
        Case {
            id: "c_abi::color::x11_names_static",
            run: color_x11_names_static,
        },
        // color_scheme.zig (5)
        Case {
            id: "c_abi::color_scheme::encode_dark",
            run: color_scheme_encode_dark,
        },
        Case {
            id: "c_abi::color_scheme::encode_light",
            run: color_scheme_encode_light,
        },
        Case {
            id: "c_abi::color_scheme::encode_null_buffer",
            run: color_scheme_encode_null_buffer,
        },
        Case {
            id: "c_abi::color_scheme::encode_insufficient_buffer",
            run: color_scheme_encode_insufficient_buffer,
        },
        Case {
            id: "c_abi::color_scheme::encode_exact_buffer",
            run: color_scheme_encode_exact_buffer,
        },
        // focus.zig (4)
        Case {
            id: "c_abi::focus::encode_gained",
            run: focus_encode_gained,
        },
        Case {
            id: "c_abi::focus::encode_lost",
            run: focus_encode_lost,
        },
        Case {
            id: "c_abi::focus::encode_insufficient_buffer",
            run: focus_encode_insufficient_buffer,
        },
        Case {
            id: "c_abi::focus::encode_null_buffer",
            run: focus_encode_null_buffer,
        },
        // key_event.zig (6)
        Case {
            id: "c_abi::key_event::alloc",
            run: key_event_alloc,
        },
        Case {
            id: "c_abi::key_event::set",
            run: key_event_set,
        },
        Case {
            id: "c_abi::key_event::get",
            run: key_event_get,
        },
        Case {
            id: "c_abi::key_event::complete_key_event",
            run: key_event_complete_key_event,
        },
        Case {
            id: "c_abi::key_event::null_event",
            run: key_event_null_event,
        },
        Case {
            id: "c_abi::key_event::win32",
            run: key_event_win32,
        },
        // key_encode.zig (8)
        Case {
            id: "c_abi::key_encode::alloc",
            run: key_encode_alloc,
        },
        Case {
            id: "c_abi::key_encode::set_bool",
            run: key_encode_set_bool,
        },
        Case {
            id: "c_abi::key_encode::set_kitty_flags",
            run: key_encode_set_kitty_flags,
        },
        Case {
            id: "c_abi::key_encode::set_macos_option_as_alt",
            run: key_encode_set_macos_option_as_alt,
        },
        Case {
            id: "c_abi::key_encode::set_from_terminal",
            run: key_encode_set_from_terminal,
        },
        Case {
            id: "c_abi::key_encode::set_from_terminal_null",
            run: key_encode_set_from_terminal_null,
        },
        Case {
            id: "c_abi::key_encode::encode_kitty_ctrl_release_with_ctrl_mod_set",
            run: key_encode_kitty_ctrl_release_with_ctrl_mod_set,
        },
        Case {
            id: "c_abi::key_encode::encode_win32_input_ctrl_enter",
            run: key_encode_win32_input_ctrl_enter,
        },
        // mouse_event.zig (5)
        Case {
            id: "c_abi::mouse_event::alloc",
            run: mouse_event_alloc,
        },
        Case {
            id: "c_abi::mouse_event::free_null",
            run: mouse_event_free_null,
        },
        Case {
            id: "c_abi::mouse_event::set_get",
            run: mouse_event_set_get,
        },
        Case {
            id: "c_abi::mouse_event::no_button_on_a_new_event",
            run: mouse_event_no_button_on_a_new_event,
        },
        Case {
            id: "c_abi::mouse_event::null_event",
            run: mouse_event_null_event,
        },
        // mouse_encode.zig (10)
        Case {
            id: "c_abi::mouse_encode::alloc",
            run: mouse_encode_alloc,
        },
        Case {
            id: "c_abi::mouse_encode::set",
            run: mouse_encode_set,
        },
        Case {
            id: "c_abi::mouse_encode::set_from_terminal",
            run: mouse_encode_set_from_terminal,
        },
        Case {
            id: "c_abi::mouse_encode::set_from_terminal_null",
            run: mouse_encode_set_from_terminal_null,
        },
        Case {
            id: "c_abi::mouse_encode::reset",
            run: mouse_encode_reset,
        },
        Case {
            id: "c_abi::mouse_encode::encode_sgr_press_left",
            run: mouse_encode_sgr_press_left,
        },
        Case {
            id: "c_abi::mouse_encode::encode_motion_dedupe_and_reset",
            run: mouse_encode_motion_dedupe_and_reset,
        },
        Case {
            id: "c_abi::mouse_encode::encode_motion_dedupe_survives_unchanged_syncs",
            run: mouse_encode_motion_dedupe_survives_unchanged_syncs,
        },
        Case {
            id: "c_abi::mouse_encode::encode_motion_reported_after_mode_format_or_size_change",
            run: mouse_encode_motion_reported_after_mode_format_or_size_change,
        },
        Case {
            id: "c_abi::mouse_encode::encode_querying_required_size_does_not_update_dedupe_state",
            run: mouse_encode_querying_required_size_does_not_update_dedupe_state,
        },
        // paste.zig (17)
        Case {
            id: "c_abi::paste::encode_bracketed",
            run: paste_encode_bracketed,
        },
        Case {
            id: "c_abi::paste::encode_unbracketed_no_newlines",
            run: paste_encode_unbracketed_no_newlines,
        },
        Case {
            id: "c_abi::paste::encode_unbracketed_newlines",
            run: paste_encode_unbracketed_newlines,
        },
        Case {
            id: "c_abi::paste::encode_strip_unsafe_bytes",
            run: paste_encode_strip_unsafe_bytes,
        },
        Case {
            id: "c_abi::paste::encode_with_insufficient_buffer",
            run: paste_encode_with_insufficient_buffer,
        },
        Case {
            id: "c_abi::paste::encode_with_null_buffer",
            run: paste_encode_with_null_buffer,
        },
        Case {
            id: "c_abi::paste::is_safe_with_safe_data",
            run: paste_is_safe_with_safe_data,
        },
        Case {
            id: "c_abi::paste::is_safe_with_newline",
            run: paste_is_safe_with_newline,
        },
        Case {
            id: "c_abi::paste::is_safe_with_carriage_return",
            run: paste_is_safe_with_carriage_return,
        },
        Case {
            id: "c_abi::paste::is_safe_with_bracketed_paste_end",
            run: paste_is_safe_with_bracketed_paste_end,
        },
        Case {
            id: "c_abi::paste::is_safe_with_empty_data",
            run: paste_is_safe_with_empty_data,
        },
        Case {
            id: "c_abi::paste::is_safe_with_null_empty_data",
            run: paste_is_safe_with_null_empty_data,
        },
        Case {
            id: "c_abi::paste::terminal_paste_null_handling",
            run: paste_terminal_paste_null_handling,
        },
        Case {
            id: "c_abi::paste::terminal_paste_without_write_pty_is_invalid",
            run: paste_terminal_paste_without_write_pty_is_invalid,
        },
        Case {
            id: "c_abi::paste::terminal_paste_text_and_unsafe",
            run: paste_terminal_paste_text_and_unsafe,
        },
        Case {
            id: "c_abi::paste::terminal_paste_refused_write_ignored_by_the_reader",
            run: paste_terminal_paste_refused_write_ignored_by_the_reader,
        },
        Case {
            id: "c_abi::paste::terminal_paste_event",
            run: paste_terminal_paste_event,
        },
        // sys.zig (10)
        Case {
            id: "c_abi::sys::set_decode_png_with_null_clears",
            run: sys_set_decode_png_with_null_clears,
        },
        Case {
            id: "c_abi::sys::set_decode_png_installs_wrapper",
            run: sys_set_decode_png_installs_wrapper,
        },
        Case {
            id: "c_abi::sys::decode_png_output_is_zeroed_before_the_callback",
            run: sys_decode_png_output_is_zeroed_before_the_callback,
        },
        Case {
            id: "c_abi::sys::set_log_with_null_clears",
            run: sys_set_log_with_null_clears,
        },
        Case {
            id: "c_abi::sys::set_log_installs_callback",
            run: sys_set_log_installs_callback,
        },
        Case {
            id: "c_abi::sys::log_fn_small_message_single_chunk",
            run: sys_log_fn_small_message_single_chunk,
        },
        Case {
            id: "c_abi::sys::log_fn_message_exceeding_chunk_size_is_split",
            run: sys_log_fn_message_exceeding_chunk_size_is_split,
        },
        Case {
            id: "c_abi::sys::log_fn_message_exactly_at_chunk_boundary",
            run: sys_log_fn_message_exactly_at_chunk_boundary,
        },
        Case {
            id: "c_abi::sys::log_fn_message_exactly_double_chunk_size",
            run: sys_log_fn_message_exactly_double_chunk_size,
        },
        Case {
            id: "c_abi::sys::set_userdata",
            run: sys_set_userdata,
        },
    ]
}
