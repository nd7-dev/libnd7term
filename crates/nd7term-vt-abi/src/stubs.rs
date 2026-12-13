//! Unimplemented `libghostty-vt` 1.1.0 C ABI symbol stubs.
//!
//! Translated from Ghostty's `include/ghostty/vt/*.h` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.
//!
//! Every stub returns `GHOSTTY_UNSUPPORTED` (or a safe zero/null/false default
//! for non-`GhosttyResult` functions). Symbols move out of this file into
//! wired implementation modules as milestones advance.

use crate::types::*;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_animation_tick(
    _graphics: GhosttyKittyGraphics,
    _now_ms: u64,
    _next_ms: *mut u64,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_get(
    _graphics: GhosttyKittyGraphics,
    _data: GhosttyKittyGraphicsData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_image(
    _graphics: GhosttyKittyGraphics,
    _image_id: u32,
) -> GhosttyKittyGraphicsImage {
    core::ptr::null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_image_get(
    _image: GhosttyKittyGraphicsImage,
    _data: GhosttyKittyGraphicsImageData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_image_get_multi(
    _image: GhosttyKittyGraphicsImage,
    _count: usize,
    _keys: *const GhosttyKittyGraphicsImageData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_get(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _data: GhosttyKittyGraphicsPlacementData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_get_multi(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _count: usize,
    _keys: *const GhosttyKittyGraphicsPlacementData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_grid_size(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _terminal: GhosttyTerminal,
    _out_cols: *mut u32,
    _out_rows: *mut u32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_iterator_free(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_iterator_new(
    _allocator: *const GhosttyAllocator,
    _out_iterator: *mut GhosttyKittyGraphicsPlacementIterator,
) -> GhosttyResult {
    if !_out_iterator.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_out_iterator = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_iterator_set(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _option: GhosttyKittyGraphicsPlacementIteratorOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_next(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_pixel_size(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _terminal: GhosttyTerminal,
    _out_width: *mut u32,
    _out_height: *mut u32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_rect(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _terminal: GhosttyTerminal,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_render_info(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _terminal: GhosttyTerminal,
    _out_info: *mut GhosttyKittyGraphicsPlacementRenderInfo,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_source_rect(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _out_x: *mut u32,
    _out_y: *mut u32,
    _out_width: *mut u32,
    _out_height: *mut u32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_kitty_graphics_placement_viewport_pos(
    _iterator: GhosttyKittyGraphicsPlacementIterator,
    _image: GhosttyKittyGraphicsImage,
    _terminal: GhosttyTerminal,
    _out_col: *mut i32,
    _out_row: *mut i32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}
