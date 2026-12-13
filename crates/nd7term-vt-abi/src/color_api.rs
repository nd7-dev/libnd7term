//! Color utility and color-scheme report C ABI implementations backed by `nd7term::color`.
//!
//! Translated from Ghostty's `src/terminal/c/{color,color_scheme}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_char;
use core::ptr;

use nd7term::color::{
    self, DEFAULT_PALETTE, Palette, PaletteMask, Rgb, X11_ENTRIES, generate_256_color,
};

use crate::types::*;

const X11_COUNT: usize = X11_ENTRIES.len();

#[repr(transparent)]
struct StaticX11Table([GhosttyColorX11Entry; X11_COUNT + 1]);

// SAFETY: Every `name` pointer in `StaticX11Table` points to a `'static` NUL-terminated
// string literal (or NULL for the final sentinel) and is read-only.
unsafe impl Sync for StaticX11Table {}

static X11_TABLE: StaticX11Table = {
    let mut table = [GhosttyColorX11Entry {
        name: ptr::null(),
        color: GhosttyColorRgb { r: 0, g: 0, b: 0 },
    }; X11_COUNT + 1];
    let mut i = 0usize;
    while i < X11_COUNT {
        let (name, r, g, b) = X11_ENTRIES[i];
        table[i] = GhosttyColorX11Entry {
            name: name.as_ptr().cast::<u8>(),
            color: GhosttyColorRgb { r, g, b },
        };
        i += 1;
    }
    StaticX11Table(table)
};

#[inline]
pub(crate) const fn rgb_to_c(c: Rgb) -> GhosttyColorRgb {
    GhosttyColorRgb {
        r: c.r,
        g: c.g,
        b: c.b,
    }
}

#[inline]
pub(crate) const fn rgb_from_c(c: GhosttyColorRgb) -> Rgb {
    Rgb {
        r: c.r,
        g: c.g,
        b: c.b,
    }
}

/// Extract R, G, B components from a `GhosttyColorRgb`.
///
/// # Safety
/// Non-null pointers must be valid for read/write of their respective types.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_rgb_get(
    color: *const GhosttyColorRgb,
    r: *mut u8,
    g: *mut u8,
    b: *mut u8,
) {
    if color.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `color` is readable when non-null.
    let c = unsafe { *color };
    if !r.is_null() {
        // SAFETY: Caller guarantees `r` is writable when non-null.
        unsafe { *r = c.r };
    }
    if !g.is_null() {
        // SAFETY: Caller guarantees `g` is writable when non-null.
        unsafe { *g = c.g };
    }
    if !b.is_null() {
        // SAFETY: Caller guarantees `b` is writable when non-null.
        unsafe { *b = c.b };
    }
}

/// Parse an X11 color name into `out`.
///
/// # Safety
/// `name` must be readable for `len` bytes when non-null; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse_x11(
    name: *const c_char,
    len: usize,
    out: *mut GhosttyColorRgb,
) -> GhosttyResult {
    if name.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `name` is readable for `len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(name.cast::<u8>(), len) };
    let Some(rgb) = color::parse_x11(slice) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out` is writable.
    unsafe { *out = rgb_to_c(rgb) };
    GHOSTTY_SUCCESS
}

/// Parse any supported color specification into `out`.
///
/// # Safety
/// `value` must be readable for `len` bytes when non-null; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse(
    value: *const c_char,
    len: usize,
    out: *mut GhosttyColorRgb,
) -> GhosttyResult {
    if value.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `value` is readable for `len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(value.cast::<u8>(), len) };
    let Some(rgb) = Rgb::parse(slice) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out` is writable.
    unsafe { *out = rgb_to_c(rgb) };
    GHOSTTY_SUCCESS
}

/// Parse a `"N=COLOR"` palette entry into `out_index` and `out_rgb`.
///
/// # Safety
/// `value` must be readable for `len` bytes when non-null; `out_index` and `out_rgb` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse_palette_entry(
    value: *const c_char,
    len: usize,
    out_index: *mut u8,
    out_rgb: *mut GhosttyColorRgb,
) -> GhosttyResult {
    if value.is_null() || out_index.is_null() || out_rgb.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `value` is readable for `len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(value.cast::<u8>(), len) };
    let Some((idx, rgb)) = color::parse_palette_entry(slice) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out_index` and `out_rgb` are writable.
    unsafe {
        *out_index = idx;
        *out_rgb = rgb_to_c(rgb);
    }
    GHOSTTY_SUCCESS
}

/// Fill `out` with the built-in default 256-color palette.
///
/// # Safety
/// `out` must point to 256 writable `GhosttyColorRgb` entries when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_palette_default(out: *mut GhosttyColorRgb) {
    if out.is_null() {
        return;
    }
    for (i, rgb) in DEFAULT_PALETTE.iter().enumerate() {
        // SAFETY: Caller guarantees `out` holds 256 writable entries.
        unsafe { *out.add(i) = rgb_to_c(*rgb) };
    }
}

/// Generate a 256-color palette (output `out` may alias `base`).
///
/// # Safety
/// `out`, `bg`, `fg`, and (when non-null) `base` (256 entries) and `skip` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_palette_generate(
    base: *const GhosttyColorRgb,
    skip: *const GhosttyColorPaletteMask,
    bg: *const GhosttyColorRgb,
    fg: *const GhosttyColorRgb,
    harmonious: bool,
    out: *mut GhosttyColorRgb,
) {
    if out.is_null() || bg.is_null() || fg.is_null() {
        return;
    }
    let base_pal: Palette = if base.is_null() {
        DEFAULT_PALETTE
    } else {
        let mut p = DEFAULT_PALETTE;
        for (i, dst) in p.iter_mut().enumerate() {
            // SAFETY: Caller guarantees `base` holds 256 readable entries.
            *dst = rgb_from_c(unsafe { *base.add(i) });
        }
        p
    };
    let skip_mask = if skip.is_null() {
        PaletteMask::EMPTY
    } else {
        // SAFETY: Caller guarantees `skip` is readable when non-null.
        let raw = unsafe { *skip };
        PaletteMask { bits: raw.bits }
    };
    // SAFETY: Caller guarantees `bg` and `fg` are readable.
    let bg_rgb = rgb_from_c(unsafe { *bg });
    // SAFETY: Caller guarantees `fg` is readable.
    let fg_rgb = rgb_from_c(unsafe { *fg });
    let generated = generate_256_color(base_pal, skip_mask, bg_rgb, fg_rgb, harmonious);
    for (i, rgb) in generated.iter().enumerate() {
        // SAFETY: Caller guarantees `out` holds 256 writable entries.
        unsafe { *out.add(i) = rgb_to_c(*rgb) };
    }
}

/// Return the WCAG 2.0 relative luminance of `color` in `[0.0, 1.0]`.
///
/// # Safety
/// `color` must be readable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_luminance(color: *const GhosttyColorRgb) -> f64 {
    if color.is_null() {
        return 0.0;
    }
    // SAFETY: Caller guarantees `color` is readable.
    rgb_from_c(unsafe { *color }).luminance()
}

/// Return the W3C AERT perceived luminance of `color` in `[0.0, 1.0]`.
///
/// # Safety
/// `color` must be readable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_perceived_luminance(color: *const GhosttyColorRgb) -> f64 {
    if color.is_null() {
        return 0.0;
    }
    // SAFETY: Caller guarantees `color` is readable.
    rgb_from_c(unsafe { *color }).perceived_luminance()
}

/// Return the WCAG 2.0 contrast ratio between `a` and `b` in `[1.0, 21.0]`.
///
/// # Safety
/// `a` and `b` must be readable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_contrast(
    a: *const GhosttyColorRgb,
    b: *const GhosttyColorRgb,
) -> f64 {
    if a.is_null() || b.is_null() {
        return 0.0;
    }
    // SAFETY: Caller guarantees `a` and `b` are readable.
    let ca = rgb_from_c(unsafe { *a });
    // SAFETY: Caller guarantees `b` is readable.
    let cb = rgb_from_c(unsafe { *b });
    ca.contrast(cb)
}

/// Return the number of X11 named colors in the static table (excluding NULL sentinel).
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_color_x11_name_count() -> usize {
    X11_COUNT
}

/// Return a pointer to the static NULL-terminated X11 named color table.
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_color_x11_names() -> *const GhosttyColorX11Entry {
    X11_TABLE.0.as_ptr()
}

/// Encode a color scheme DSR report (`CSI ? 997 ; 1 n` / `CSI ? 997 ; 2 n`).
///
/// # Safety
/// `out_written` must be writable when non-null; `buf` writable for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_scheme_report_encode(
    scheme: GhosttyColorScheme,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let bytes: &[u8] = match scheme {
        GHOSTTY_COLOR_SCHEME_DARK => b"\x1b[?997;1n",
        GHOSTTY_COLOR_SCHEME_LIGHT => b"\x1b[?997;2n",
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if buf.is_null() || buf_len < bytes.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = bytes.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` holds at least `bytes.len()` writable bytes
    // and `out_written` is writable.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *out_written = bytes.len();
    }
    GHOSTTY_SUCCESS
}
