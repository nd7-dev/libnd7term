//! `GhosttySgrParser` C ABI implementation backed by `nd7term::sgr`.
//!
//! Translated from Ghostty's `src/terminal/c/sgr.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_char;
use core::ptr;

use nd7term::parser::MAX_PARAMS;
use nd7term::sgr::{Attribute, Rgb, Underline};

use crate::types::*;

struct SgrHandle {
    params: Vec<u16>,
    params_sep: u32,
    idx: usize,
}

fn rgb_to_c(rgb: Rgb) -> GhosttyColorRgb {
    GhosttyColorRgb {
        r: rgb.r,
        g: rgb.g,
        b: rgb.b,
    }
}

fn underline_to_c(u: Underline) -> GhosttySgrUnderline {
    match u {
        Underline::None => GHOSTTY_SGR_UNDERLINE_NONE,
        Underline::Single => GHOSTTY_SGR_UNDERLINE_SINGLE,
        Underline::Double => GHOSTTY_SGR_UNDERLINE_DOUBLE,
        Underline::Curly => GHOSTTY_SGR_UNDERLINE_CURLY,
        Underline::Dotted => GHOSTTY_SGR_UNDERLINE_DOTTED,
        Underline::Dashed => GHOSTTY_SGR_UNDERLINE_DASHED,
    }
}

fn attr_to_c(attr: Attribute<'_>) -> GhosttySgrAttribute {
    let mut out = GhosttySgrAttribute {
        tag: GHOSTTY_SGR_ATTR_UNSET,
        value: GhosttySgrAttributeValue { _padding: [0; 8] },
    };
    match attr {
        Attribute::Unset => out.tag = GHOSTTY_SGR_ATTR_UNSET,
        Attribute::Unknown { full, partial } => {
            out.tag = GHOSTTY_SGR_ATTR_UNKNOWN;
            out.value.unknown = GhosttySgrUnknown {
                full_ptr: full.as_ptr(),
                full_len: full.len(),
                partial_ptr: partial.as_ptr(),
                partial_len: partial.len(),
            };
        }
        Attribute::Bold => out.tag = GHOSTTY_SGR_ATTR_BOLD,
        Attribute::ResetBold => out.tag = GHOSTTY_SGR_ATTR_RESET_BOLD,
        Attribute::Italic => out.tag = GHOSTTY_SGR_ATTR_ITALIC,
        Attribute::ResetItalic => out.tag = GHOSTTY_SGR_ATTR_RESET_ITALIC,
        Attribute::Faint => out.tag = GHOSTTY_SGR_ATTR_FAINT,
        Attribute::Underline(u) => {
            out.tag = GHOSTTY_SGR_ATTR_UNDERLINE;
            out.value.underline = underline_to_c(u);
        }
        Attribute::UnderlineColor(rgb) => {
            out.tag = GHOSTTY_SGR_ATTR_UNDERLINE_COLOR;
            out.value.underline_color = rgb_to_c(rgb);
        }
        Attribute::UnderlineColor256(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_UNDERLINE_COLOR_256;
            out.value.underline_color_256 = idx;
        }
        Attribute::ResetUnderlineColor => out.tag = GHOSTTY_SGR_ATTR_RESET_UNDERLINE_COLOR,
        Attribute::Overline => out.tag = GHOSTTY_SGR_ATTR_OVERLINE,
        Attribute::ResetOverline => out.tag = GHOSTTY_SGR_ATTR_RESET_OVERLINE,
        Attribute::Blink => out.tag = GHOSTTY_SGR_ATTR_BLINK,
        Attribute::ResetBlink => out.tag = GHOSTTY_SGR_ATTR_RESET_BLINK,
        Attribute::Inverse => out.tag = GHOSTTY_SGR_ATTR_INVERSE,
        Attribute::ResetInverse => out.tag = GHOSTTY_SGR_ATTR_RESET_INVERSE,
        Attribute::Invisible => out.tag = GHOSTTY_SGR_ATTR_INVISIBLE,
        Attribute::ResetInvisible => out.tag = GHOSTTY_SGR_ATTR_RESET_INVISIBLE,
        Attribute::Strikethrough => out.tag = GHOSTTY_SGR_ATTR_STRIKETHROUGH,
        Attribute::ResetStrikethrough => out.tag = GHOSTTY_SGR_ATTR_RESET_STRIKETHROUGH,
        Attribute::DirectColorFg(rgb) => {
            out.tag = GHOSTTY_SGR_ATTR_DIRECT_COLOR_FG;
            out.value.direct_color_fg = rgb_to_c(rgb);
        }
        Attribute::DirectColorBg(rgb) => {
            out.tag = GHOSTTY_SGR_ATTR_DIRECT_COLOR_BG;
            out.value.direct_color_bg = rgb_to_c(rgb);
        }
        Attribute::Bg8(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_BG_8;
            out.value.bg_8 = idx;
        }
        Attribute::Fg8(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_FG_8;
            out.value.fg_8 = idx;
        }
        Attribute::ResetFg => out.tag = GHOSTTY_SGR_ATTR_RESET_FG,
        Attribute::ResetBg => out.tag = GHOSTTY_SGR_ATTR_RESET_BG,
        Attribute::BrightBg8(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_BRIGHT_BG_8;
            out.value.bright_bg_8 = idx;
        }
        Attribute::BrightFg8(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_BRIGHT_FG_8;
            out.value.bright_fg_8 = idx;
        }
        Attribute::Bg256(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_BG_256;
            out.value.bg_256 = idx;
        }
        Attribute::Fg256(idx) => {
            out.tag = GHOSTTY_SGR_ATTR_FG_256;
            out.value.fg_256 = idx;
        }
    }
    out
}

/// Allocate a new standalone SGR parser.
///
/// # Safety
/// `parser` must be non-null and writable (or NULL, returning `GHOSTTY_INVALID_VALUE`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_new(
    _allocator: *const GhosttyAllocator,
    parser: *mut GhosttySgrParser,
) -> GhosttyResult {
    if parser.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let handle = Box::new(SgrHandle {
        params: Vec::new(),
        params_sep: 0,
        idx: 0,
    });
    let raw = Box::into_raw(handle).cast::<GhosttySgrParserImpl>();
    // SAFETY: Caller guarantees `parser` is writable when non-null.
    unsafe { *parser = raw };
    GHOSTTY_SUCCESS
}

/// Free an SGR parser created by `ghostty_sgr_new`.
///
/// # Safety
/// `parser` must be NULL or a live handle returned by `ghostty_sgr_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_free(parser: GhosttySgrParser) {
    if parser.is_null() {
        return;
    }
    // SAFETY: `parser` was allocated via `Box::into_raw` in `ghostty_sgr_new`.
    let _ = unsafe { Box::from_raw(parser.cast::<SgrHandle>()) };
}

/// Reset an SGR parser's iteration index back to the beginning.
///
/// # Safety
/// `parser` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_reset(parser: GhosttySgrParser) {
    if parser.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `parser` is a live `SgrHandle`.
    let handle = unsafe { &mut *parser.cast::<SgrHandle>() };
    handle.idx = 0;
}

/// Set the CSI parameters and optional separator bytes (`;` / `:`) for an SGR parser.
///
/// # Safety
/// `params` must be readable for `len` `u16` elements; `separators`, when non-null,
/// must be readable for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_set_params(
    parser: GhosttySgrParser,
    params: *const u16,
    separators: *const c_char,
    len: usize,
) -> GhosttyResult {
    if parser.is_null() || params.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `parser` is a live `SgrHandle`.
    let handle = unsafe { &mut *parser.cast::<SgrHandle>() };
    // SAFETY: Caller guarantees `params` has `len` readable `u16` values.
    let slice = unsafe { core::slice::from_raw_parts(params, len) };

    let mut sep_bits = 0u32;
    if !separators.is_null() {
        if len > MAX_PARAMS {
            return GHOSTTY_INVALID_VALUE;
        }
        // SAFETY: Caller guarantees `separators` has `len` readable bytes.
        let seps = unsafe { core::slice::from_raw_parts(separators.cast::<u8>(), len) };
        for (i, &s) in seps.iter().enumerate() {
            if s == b':' {
                sep_bits |= 1u32 << i;
            }
        }
    }

    handle.params.clear();
    handle.params.extend_from_slice(slice);
    handle.params_sep = sep_bits;
    handle.idx = 0;
    GHOSTTY_SUCCESS
}

/// Advance the SGR parser and write the next attribute into `attr`.
///
/// # Safety
/// `parser` must be NULL or live; `attr` must be NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_next(
    parser: GhosttySgrParser,
    attr: *mut GhosttySgrAttribute,
) -> bool {
    if parser.is_null() || attr.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `parser` is a live `SgrHandle`.
    let handle = unsafe { &mut *parser.cast::<SgrHandle>() };
    let (next_attr, next_idx) =
        nd7term::sgr::step_at(&handle.params, handle.params_sep, handle.idx);
    handle.idx = next_idx;
    if let Some(a) = next_attr {
        // SAFETY: Caller guarantees `attr` is writable.
        unsafe { *attr = attr_to_c(a) };
        true
    } else {
        false
    }
}

/// Return the full parameter slice of an unknown SGR attribute.
///
/// # Safety
/// `ptr` must be NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_unknown_full(
    unknown: GhosttySgrUnknown,
    ptr_out: *mut *const u16,
) -> usize {
    if !ptr_out.is_null() {
        // SAFETY: Caller guarantees `ptr_out` is writable.
        unsafe { *ptr_out = unknown.full_ptr };
    }
    unknown.full_len
}

/// Return the partial (failing) parameter slice of an unknown SGR attribute.
///
/// # Safety
/// `ptr` must be NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_unknown_partial(
    unknown: GhosttySgrUnknown,
    ptr_out: *mut *const u16,
) -> usize {
    if !ptr_out.is_null() {
        // SAFETY: Caller guarantees `ptr_out` is writable.
        unsafe { *ptr_out = unknown.partial_ptr };
    }
    unknown.partial_len
}

/// Return the tag of a `GhosttySgrAttribute` (or `GHOSTTY_SGR_ATTR_UNSET` if NULL).
///
/// # Safety
/// `attr` must be NULL or a valid readable `GhosttySgrAttribute`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_attribute_tag(
    attr: *const GhosttySgrAttribute,
) -> GhosttySgrAttributeTag {
    if attr.is_null() {
        return GHOSTTY_SGR_ATTR_UNSET;
    }
    // SAFETY: Caller guarantees `attr` is readable when non-null.
    unsafe { (*attr).tag }
}

/// Return a pointer to the union payload of a `GhosttySgrAttribute` (or NULL if `attr` is NULL).
///
/// # Safety
/// `attr` must be NULL or a valid `GhosttySgrAttribute`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_attribute_value(
    attr: *mut GhosttySgrAttribute,
) -> *mut GhosttySgrAttributeValue {
    if attr.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `value` is a field within the valid `GhosttySgrAttribute` struct.
    unsafe { ptr::addr_of_mut!((*attr).value) }
}
