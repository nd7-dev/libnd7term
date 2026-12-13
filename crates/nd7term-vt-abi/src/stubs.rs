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
pub unsafe extern "C" fn ghostty_color_contrast(
    _a: *const GhosttyColorRgb,
    _b: *const GhosttyColorRgb,
) -> f64 {
    0.0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_luminance(_color: *const GhosttyColorRgb) -> f64 {
    0.0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_palette_default(_out: *mut GhosttyColorRgb) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_palette_generate(
    _base: *const GhosttyColorRgb,
    _skip: *const GhosttyColorPaletteMask,
    _bg: *const GhosttyColorRgb,
    _fg: *const GhosttyColorRgb,
    _harmonious: bool,
    _out: *mut GhosttyColorRgb,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse(
    _value: *const core::ffi::c_char,
    _len: usize,
    _out: *mut GhosttyColorRgb,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse_palette_entry(
    _value: *const core::ffi::c_char,
    _len: usize,
    _out_index: *mut u8,
    _out_rgb: *mut GhosttyColorRgb,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_parse_x11(
    _name: *const core::ffi::c_char,
    _len: usize,
    _out: *mut GhosttyColorRgb,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_perceived_luminance(_color: *const GhosttyColorRgb) -> f64 {
    0.0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_rgb_get(
    _color: *const GhosttyColorRgb,
    _r: *mut u8,
    _g: *mut u8,
    _b: *mut u8,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_scheme_report_encode(
    _scheme: GhosttyColorScheme,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_x11_name_count() -> usize {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_color_x11_names() -> *const GhosttyColorX11Entry {
    core::ptr::null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_focus_encode(
    _event: GhosttyFocusEvent,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format(
    _formatter: GhosttyFormatter,
    _writer: GhosttyWriter,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format_alloc(
    _formatter: GhosttyFormatter,
    _allocator: *const GhosttyAllocator,
    _out_ptr: *mut *mut u8,
    _out_len: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format_buf(
    _formatter: GhosttyFormatter,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_free(_formatter: GhosttyFormatter) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_get(
    _formatter: GhosttyFormatter,
    _option: GhosttyFormatterOption,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_set(
    _formatter: GhosttyFormatter,
    _option: GhosttyFormatterOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_terminal_new(
    _allocator: *const GhosttyAllocator,
    _formatter: *mut GhosttyFormatter,
    _terminal: GhosttyTerminal,
) -> GhosttyResult {
    if !_formatter.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_formatter = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_cell(
    _ref: *const GhosttyGridRef,
    _out_cell: *mut GhosttyCell,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_graphemes(
    _ref: *const GhosttyGridRef,
    _buf: *mut u32,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_hyperlink_uri(
    _ref: *const GhosttyGridRef,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_row(
    _ref: *const GhosttyGridRef,
    _out_row: *mut GhosttyRow,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_style(
    _ref: *const GhosttyGridRef,
    _out_style: *mut GhosttyStyle,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_encoder_encode(
    _encoder: GhosttyKeyEncoder,
    _event: GhosttyKeyEvent,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_encoder_free(_encoder: GhosttyKeyEncoder) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_encoder_new(
    _allocator: *const GhosttyAllocator,
    _encoder: *mut GhosttyKeyEncoder,
) -> GhosttyResult {
    if !_encoder.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_encoder = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_encoder_set(
    _encoder: GhosttyKeyEncoder,
    _option: GhosttyKeyEncoderOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_encoder_set_from_terminal(
    _encoder: GhosttyKeyEncoder,
    _terminal: GhosttyTerminal,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_free(_event: GhosttyKeyEvent) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_action(_event: GhosttyKeyEvent) -> GhosttyKeyAction {
    GhosttyKeyAction(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_composing(_event: GhosttyKeyEvent) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_consumed_mods(
    _event: GhosttyKeyEvent,
) -> GhosttyMods {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_key(_event: GhosttyKeyEvent) -> GhosttyKey {
    GhosttyKey(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_mods(_event: GhosttyKeyEvent) -> GhosttyMods {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_unshifted_codepoint(_event: GhosttyKeyEvent) -> u32 {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_utf8(_event: GhosttyKeyEvent) -> GhosttyString {
    GhosttyString {
        ptr: core::ptr::null(),
        len: 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_get_win32(
    _event: GhosttyKeyEvent,
) -> GhosttyKeyEventWin32 {
    GhosttyKeyEventWin32 {
        virtual_key: 0,
        scan_code: 0,
        extended: false,
        has_unicode_char: false,
        unicode_char: 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_new(
    _allocator: *const GhosttyAllocator,
    _event: *mut GhosttyKeyEvent,
) -> GhosttyResult {
    if !_event.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_event = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_action(
    _event: GhosttyKeyEvent,
    _action: GhosttyKeyAction,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_composing(
    _event: GhosttyKeyEvent,
    _composing: bool,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_consumed_mods(
    _event: GhosttyKeyEvent,
    _consumed_mods: GhosttyMods,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_key(
    _event: GhosttyKeyEvent,
    _key: GhosttyKey,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_mods(
    _event: GhosttyKeyEvent,
    _mods: GhosttyMods,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_unshifted_codepoint(
    _event: GhosttyKeyEvent,
    _codepoint: u32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_utf8(
    _event: GhosttyKeyEvent,
    _utf8: GhosttyString,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_key_event_set_win32(
    _event: GhosttyKeyEvent,
    _win32: GhosttyKeyEventWin32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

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
pub unsafe extern "C" fn ghostty_mode_report_encode(
    _mode: GhosttyMode,
    _state: GhosttyModeReportState,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_encode(
    _encoder: GhosttyMouseEncoder,
    _event: GhosttyMouseEvent,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_free(_encoder: GhosttyMouseEncoder) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_new(
    _allocator: *const GhosttyAllocator,
    _encoder: *mut GhosttyMouseEncoder,
) -> GhosttyResult {
    if !_encoder.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_encoder = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_reset(
    _encoder: GhosttyMouseEncoder,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_set(
    _encoder: GhosttyMouseEncoder,
    _option: GhosttyMouseEncoderOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_set_from_terminal(
    _encoder: GhosttyMouseEncoder,
    _terminal: GhosttyTerminal,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_clear_button(
    _event: GhosttyMouseEvent,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_free(_event: GhosttyMouseEvent) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_action(
    _event: GhosttyMouseEvent,
) -> GhosttyMouseAction {
    GhosttyMouseAction(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_button(
    _event: GhosttyMouseEvent,
    _out_button: *mut GhosttyMouseButton,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_mods(_event: GhosttyMouseEvent) -> GhosttyMods {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_position(
    _event: GhosttyMouseEvent,
) -> GhosttyMousePosition {
    GhosttyMousePosition { x: 0.0, y: 0.0 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_new(
    _allocator: *const GhosttyAllocator,
    _event: *mut GhosttyMouseEvent,
) -> GhosttyResult {
    if !_event.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_event = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_action(
    _event: GhosttyMouseEvent,
    _action: GhosttyMouseAction,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_button(
    _event: GhosttyMouseEvent,
    _button: GhosttyMouseButton,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_mods(
    _event: GhosttyMouseEvent,
    _mods: GhosttyMods,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_position(
    _event: GhosttyMouseEvent,
    _position: GhosttyMousePosition,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_command_data(
    _command: GhosttyOscCommand,
    _data: GhosttyOscCommandData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_command_type(
    _command: GhosttyOscCommand,
) -> GhosttyOscCommandType {
    GhosttyOscCommandType(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_end(
    _parser: GhosttyOscParser,
    _terminator: u8,
) -> GhosttyOscCommand {
    core::ptr::null_mut()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_free(_parser: GhosttyOscParser) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_new(
    _allocator: *const GhosttyAllocator,
    _parser: *mut GhosttyOscParser,
) -> GhosttyResult {
    if !_parser.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_parser = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_next(_parser: GhosttyOscParser, _byte: u8) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_reset(_parser: GhosttyOscParser) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_set(
    _parser: GhosttyOscParser,
    _option: GhosttyOscOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_paste_encode(
    _data: *mut core::ffi::c_char,
    _data_len: usize,
    _bracketed: bool,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_paste_is_safe(
    _data: *const core::ffi::c_char,
    _len: usize,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_begin_update(
    _state: GhosttyRenderState,
    _terminal: GhosttyTerminal,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_clean(_state: GhosttyRenderState) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_end_update(
    _state: GhosttyRenderState,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_free(_state: GhosttyRenderState) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_get(
    _state: GhosttyRenderState,
    _data: GhosttyRenderStateData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_get_multi(
    _state: GhosttyRenderState,
    _count: usize,
    _keys: *const GhosttyRenderStateData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_get(
    _iterator: GhosttyRenderStateImageIterator,
    _data: GhosttyRenderStateImageData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_get_multi(
    _iterator: GhosttyRenderStateImageIterator,
    _count: usize,
    _keys: *const GhosttyRenderStateImageData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_iterator_free(
    _iterator: GhosttyRenderStateImageIterator,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_iterator_new(
    _allocator: *const GhosttyAllocator,
    _out_iterator: *mut GhosttyRenderStateImageIterator,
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
pub unsafe extern "C" fn ghostty_render_state_image_iterator_next(
    _iterator: GhosttyRenderStateImageIterator,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_new(
    _allocator: *const GhosttyAllocator,
    _state: *mut GhosttyRenderState,
) -> GhosttyResult {
    if !_state.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_state = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_free(_cells: GhosttyRenderStateRowCells) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_get(
    _cells: GhosttyRenderStateRowCells,
    _data: GhosttyRenderStateRowCellsData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_get_multi(
    _cells: GhosttyRenderStateRowCells,
    _count: usize,
    _keys: *const GhosttyRenderStateRowCellsData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_new(
    _allocator: *const GhosttyAllocator,
    _out_cells: *mut GhosttyRenderStateRowCells,
) -> GhosttyResult {
    if !_out_cells.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_out_cells = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_next(
    _cells: GhosttyRenderStateRowCells,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_select(
    _cells: GhosttyRenderStateRowCells,
    _x: u16,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_get(
    _iterator: GhosttyRenderStateRowIterator,
    _data: GhosttyRenderStateRowData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_get_multi(
    _iterator: GhosttyRenderStateRowIterator,
    _count: usize,
    _keys: *const GhosttyRenderStateRowData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_free(
    _iterator: GhosttyRenderStateRowIterator,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_new(
    _allocator: *const GhosttyAllocator,
    _out_iterator: *mut GhosttyRenderStateRowIterator,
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
pub unsafe extern "C" fn ghostty_render_state_row_iterator_next(
    _iterator: GhosttyRenderStateRowIterator,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_next_dirty(
    _iterator: GhosttyRenderStateRowIterator,
    _out_y: *mut u16,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_set(
    _iterator: GhosttyRenderStateRowIterator,
    _option: GhosttyRenderStateRowOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_set(
    _state: GhosttyRenderState,
    _option: GhosttyRenderStateOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_update(
    _state: GhosttyRenderState,
    _terminal: GhosttyTerminal,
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
pub unsafe extern "C" fn ghostty_selection_gesture_event(
    _gesture: GhosttySelectionGesture,
    _terminal: GhosttyTerminal,
    _event: GhosttySelectionGestureEvent,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_free(
    _event: GhosttySelectionGestureEvent,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_new(
    _allocator: *const GhosttyAllocator,
    _out_event: *mut GhosttySelectionGestureEvent,
    _type: GhosttySelectionGestureEventType,
) -> GhosttyResult {
    if !_out_event.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_out_event = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_set(
    _event: GhosttySelectionGestureEvent,
    _option: GhosttySelectionGestureEventOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_free(
    _gesture: GhosttySelectionGesture,
    _terminal: GhosttyTerminal,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_get(
    _gesture: GhosttySelectionGesture,
    _terminal: GhosttyTerminal,
    _data: GhosttySelectionGestureData,
    _value: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_get_multi(
    _gesture: GhosttySelectionGesture,
    _terminal: GhosttyTerminal,
    _count: usize,
    _keys: *const GhosttySelectionGestureData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_new(
    _allocator: *const GhosttyAllocator,
    _out_gesture: *mut GhosttySelectionGesture,
) -> GhosttyResult {
    if !_out_gesture.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_out_gesture = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_reset(
    _gesture: GhosttySelectionGesture,
    _terminal: GhosttyTerminal,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_attribute_tag(
    _attr: *const GhosttySgrAttribute,
) -> GhosttySgrAttributeTag {
    GhosttySgrAttributeTag(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_attribute_value(
    _attr: *mut GhosttySgrAttribute,
) -> *mut GhosttySgrAttributeValue {
    core::ptr::null_mut()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_free(_parser: GhosttySgrParser) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_new(
    _allocator: *const GhosttyAllocator,
    _parser: *mut GhosttySgrParser,
) -> GhosttyResult {
    if !_parser.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_parser = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_next(
    _parser: GhosttySgrParser,
    _attr: *mut GhosttySgrAttribute,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_reset(_parser: GhosttySgrParser) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_set_params(
    _parser: GhosttySgrParser,
    _params: *const u16,
    _separators: *const core::ffi::c_char,
    _len: usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_unknown_full(
    _unknown: GhosttySgrUnknown,
    _ptr: *mut *const u16,
) -> usize {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sgr_unknown_partial(
    _unknown: GhosttySgrUnknown,
    _ptr: *mut *const u16,
) -> usize {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_size_report_encode(
    _style: GhosttySizeReportStyle,
    _size: *const GhosttySizeReportSize,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compress(
    _terminal: GhosttyTerminal,
    _mode: GhosttyTerminalCompressionMode,
    _out_result: *mut GhosttyTerminalCompressionResult,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compression_activity(
    _terminal: GhosttyTerminal,
    _out_activity: *mut u64,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_alloc(
    _terminal: GhosttyTerminal,
    _allocator: *const GhosttyAllocator,
    _out_ptr: *mut *mut u8,
    _out_len: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_buf(
    _terminal: GhosttyTerminal,
    _buf: *mut u8,
    _buf_len: usize,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_write(
    _terminal: GhosttyTerminal,
    _writer: GhosttyWriter,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_free(_terminal: GhosttyTerminal) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get(
    _terminal: GhosttyTerminal,
    _data: GhosttyTerminalData,
    _out: *mut core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get_multi(
    _terminal: GhosttyTerminal,
    _count: usize,
    _keys: *const GhosttyTerminalData,
    _values: *mut *mut core::ffi::c_void,
    _out_written: *mut usize,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref(
    _terminal: GhosttyTerminal,
    _point: GhosttyPoint,
    _out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref_track(
    _terminal: GhosttyTerminal,
    _point: GhosttyPoint,
    _out_ref: *mut GhosttyTrackedGridRef,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_new(
    _allocator: *const GhosttyAllocator,
    _terminal: *mut GhosttyTerminal,
    _cols: u16,
    _rows: u16,
) -> GhosttyResult {
    if !_terminal.is_null() {
        // SAFETY: caller passed a valid out-pointer or NULL.
        unsafe {
            *_terminal = core::ptr::null_mut();
        }
    }
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_paste(
    _terminal: GhosttyTerminal,
    _paste: *const GhosttyPaste,
    _out_pasted: *mut bool,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_point_from_grid_ref(
    _terminal: GhosttyTerminal,
    _ref: *const GhosttyGridRef,
    _tag: GhosttyPointTag,
    _out: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_reset(_terminal: GhosttyTerminal) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_resize(
    _terminal: GhosttyTerminal,
    _cols: u16,
    _rows: u16,
    _cell_width_px: u32,
    _cell_height_px: u32,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_scroll_viewport(
    _terminal: GhosttyTerminal,
    _behavior: GhosttyTerminalScrollViewport,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_all(
    _terminal: GhosttyTerminal,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_line(
    _terminal: GhosttyTerminal,
    _options: *const GhosttyTerminalSelectLineOptions,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_output(
    _terminal: GhosttyTerminal,
    _ref: *const GhosttyGridRef,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_word(
    _terminal: GhosttyTerminal,
    _options: *const GhosttyTerminalSelectWordOptions,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_word_between(
    _terminal: GhosttyTerminal,
    _options: *const GhosttyTerminalSelectWordBetweenOptions,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_adjust(
    _terminal: GhosttyTerminal,
    _selection: *mut GhosttySelection,
    _adjustment: GhosttySelectionAdjust,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_contains(
    _terminal: GhosttyTerminal,
    _selection: *const GhosttySelection,
    _point: GhosttyPoint,
    _out_contains: *mut bool,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_equal(
    _terminal: GhosttyTerminal,
    _a: *const GhosttySelection,
    _b: *const GhosttySelection,
    _out_equal: *mut bool,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_order(
    _terminal: GhosttyTerminal,
    _selection: *const GhosttySelection,
    _out_order: *mut GhosttySelectionOrder,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_ordered(
    _terminal: GhosttyTerminal,
    _selection: *const GhosttySelection,
    _desired: GhosttySelectionOrder,
    _out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_set(
    _terminal: GhosttyTerminal,
    _option: GhosttyTerminalOption,
    _value: *const core::ffi::c_void,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write(
    _terminal: GhosttyTerminal,
    _data: *const u8,
    _len: usize,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write_until(
    _terminal: GhosttyTerminal,
    _data: *const u8,
    _len: usize,
    _boundaries: u32,
    _out: *mut GhosttyTerminalWriteStop,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_free(_ref: GhosttyTrackedGridRef) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_has_value(_ref: GhosttyTrackedGridRef) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_point(
    _ref: GhosttyTrackedGridRef,
    _tag: GhosttyPointTag,
    _out_point: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_set(
    _ref: GhosttyTrackedGridRef,
    _terminal: GhosttyTerminal,
    _point: GhosttyPoint,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_snapshot(
    _ref: GhosttyTrackedGridRef,
    _out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    GHOSTTY_UNSUPPORTED
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_unicode_codepoint_width(_cp: u32) -> u8 {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_unicode_grapheme_width(
    _cps: *const u32,
    _len: usize,
    _width: *mut u8,
) -> usize {
    0
}
