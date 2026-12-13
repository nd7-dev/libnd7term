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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_feed(_search: GhosttySearch) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_free(_search: GhosttySearch) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_get(
    _search: GhosttySearch,
    _data: GhosttySearchData,
    _value: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_get_multi(
    _search: GhosttySearch,
    _count: usize,
    _keys: *const GhosttySearchData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_new(
    _allocator: *const GhosttyAllocator,
    _out_search: *mut GhosttySearch,
    _terminal: GhosttyTerminal,
) -> GhosttyResult {
    if !_out_search.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_out_search = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_run(_search: GhosttySearch) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_select_next(_search: GhosttySearch) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_select_prev(_search: GhosttySearch) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_set(
    _search: GhosttySearch,
    _option: GhosttySearchOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_tick(
    _search: GhosttySearch,
    _out_status: *mut GhosttySearchStatus,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_decode(
    _decoder: GhosttySnapshotDecoder,
    _terminal: *mut GhosttyTerminal,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_free(_decoder: GhosttySnapshotDecoder) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_get(
    _decoder: GhosttySnapshotDecoder,
    _data: GhosttySnapshotDecoderData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_get_multi(
    _decoder: GhosttySnapshotDecoder,
    _count: usize,
    _keys: *const GhosttySnapshotDecoderData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_new(
    _allocator: *const GhosttyAllocator,
    _decoder: *mut GhosttySnapshotDecoder,
    _reader: GhosttyReader,
) -> GhosttyResult {
    if !_decoder.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_decoder = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_new_buf(
    _allocator: *const GhosttyAllocator,
    _decoder: *mut GhosttySnapshotDecoder,
    _ptr: *const u8,
    _len: usize,
) -> GhosttyResult {
    if !_decoder.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_decoder = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_next(
    _decoder: GhosttySnapshotDecoder,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_ready(
    _decoder: GhosttySnapshotDecoder,
    _terminal: *mut GhosttyTerminal,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_set(
    _decoder: GhosttySnapshotDecoder,
    _option: GhosttySnapshotDecoderOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode(
    _terminal: GhosttyTerminal,
    _writer: GhosttyWriter,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode_alloc(
    _terminal: GhosttyTerminal,
    _allocator: *const GhosttyAllocator,
    _out_ptr: *mut *mut u8,
    _out_len: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode_buf(
    _terminal: GhosttyTerminal,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}
