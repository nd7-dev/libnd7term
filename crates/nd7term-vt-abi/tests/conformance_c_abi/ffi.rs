//! Extern C declarations for all 211 exported `ghostty_*` ABI symbols.
//!
//! Linked directly against `nd7term_vt_abi` so every conformance test verifies
//! both symbol export and C calling convention.

#![allow(dead_code)]

use core::ffi::{c_char, c_void};
use nd7term_vt_abi::types::*;

unsafe extern "C" {
    pub fn ghostty_alloc(allocator: *const GhosttyAllocator, len: usize) -> *mut u8;
    pub fn ghostty_build_info(data: GhosttyBuildInfo, out: *mut c_void) -> GhosttyResult;
    pub fn ghostty_cell_get(
        cell: GhosttyCell,
        data: GhosttyCellData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_cell_get_multi(
        cell: GhosttyCell,
        count: usize,
        keys: *const GhosttyCellData,
        values: *mut *mut c_void,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_color_contrast(_a: *const GhosttyColorRgb, _b: *const GhosttyColorRgb) -> f64;
    pub fn ghostty_color_luminance(_color: *const GhosttyColorRgb) -> f64;
    pub fn ghostty_color_palette_default(_out: *mut GhosttyColorRgb);
    pub fn ghostty_color_palette_generate(
        _base: *const GhosttyColorRgb,
        _skip: *const GhosttyColorPaletteMask,
        _bg: *const GhosttyColorRgb,
        _fg: *const GhosttyColorRgb,
        _harmonious: bool,
        _out: *mut GhosttyColorRgb,
    );
    pub fn ghostty_color_parse(
        _value: *const core::ffi::c_char,
        _len: usize,
        _out: *mut GhosttyColorRgb,
    ) -> GhosttyResult;
    pub fn ghostty_color_parse_palette_entry(
        _value: *const core::ffi::c_char,
        _len: usize,
        _out_index: *mut u8,
        _out_rgb: *mut GhosttyColorRgb,
    ) -> GhosttyResult;
    pub fn ghostty_color_parse_x11(
        _name: *const core::ffi::c_char,
        _len: usize,
        _out: *mut GhosttyColorRgb,
    ) -> GhosttyResult;
    pub fn ghostty_color_perceived_luminance(_color: *const GhosttyColorRgb) -> f64;
    pub fn ghostty_color_rgb_get(
        _color: *const GhosttyColorRgb,
        _r: *mut u8,
        _g: *mut u8,
        _b: *mut u8,
    );
    pub fn ghostty_color_scheme_report_encode(
        _scheme: GhosttyColorScheme,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_color_x11_name_count() -> usize;
    pub fn ghostty_color_x11_names() -> *const GhosttyColorX11Entry;
    pub fn ghostty_focus_encode(
        _event: GhosttyFocusEvent,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_format(
        formatter: GhosttyFormatter,
        writer: GhosttyWriter,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_format_alloc(
        formatter: GhosttyFormatter,
        allocator: *const GhosttyAllocator,
        out_ptr: *mut *mut u8,
        out_len: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_format_buf(
        formatter: GhosttyFormatter,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_free(formatter: GhosttyFormatter);
    pub fn ghostty_formatter_get(
        formatter: GhosttyFormatter,
        option: GhosttyFormatterOption,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_set(
        formatter: GhosttyFormatter,
        option: GhosttyFormatterOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_terminal_new(
        _allocator: *const GhosttyAllocator,
        formatter: *mut GhosttyFormatter,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_free(allocator: *const GhosttyAllocator, ptr_val: *mut u8, len: usize);
    pub fn ghostty_grid_ref_cell(
        ref_: *const GhosttyGridRef,
        out_cell: *mut GhosttyCell,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_graphemes(
        ref_: *const GhosttyGridRef,
        buf: *mut u32,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_hyperlink_uri(
        ref_: *const GhosttyGridRef,
        _buf: *mut u8,
        _buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_row(
        ref_: *const GhosttyGridRef,
        out_row: *mut GhosttyRow,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_style(
        ref_: *const GhosttyGridRef,
        out_style: *mut GhosttyStyle,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_encode(
        _encoder: GhosttyKeyEncoder,
        _event: GhosttyKeyEvent,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_free(_encoder: GhosttyKeyEncoder);
    pub fn ghostty_key_encoder_new(
        _allocator: *const GhosttyAllocator,
        _encoder: *mut GhosttyKeyEncoder,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_set(
        _encoder: GhosttyKeyEncoder,
        _option: GhosttyKeyEncoderOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_set_from_terminal(
        _encoder: GhosttyKeyEncoder,
        _terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_free(_event: GhosttyKeyEvent);
    pub fn ghostty_key_event_get_action(_event: GhosttyKeyEvent) -> GhosttyKeyAction;
    pub fn ghostty_key_event_get_composing(_event: GhosttyKeyEvent) -> bool;
    pub fn ghostty_key_event_get_consumed_mods(_event: GhosttyKeyEvent) -> GhosttyMods;
    pub fn ghostty_key_event_get_key(_event: GhosttyKeyEvent) -> GhosttyKey;
    pub fn ghostty_key_event_get_mods(_event: GhosttyKeyEvent) -> GhosttyMods;
    pub fn ghostty_key_event_get_unshifted_codepoint(_event: GhosttyKeyEvent) -> u32;
    pub fn ghostty_key_event_get_utf8(_event: GhosttyKeyEvent) -> GhosttyString;
    pub fn ghostty_key_event_get_win32(_event: GhosttyKeyEvent) -> GhosttyKeyEventWin32;
    pub fn ghostty_key_event_new(
        _allocator: *const GhosttyAllocator,
        _event: *mut GhosttyKeyEvent,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_action(
        _event: GhosttyKeyEvent,
        _action: GhosttyKeyAction,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_composing(
        _event: GhosttyKeyEvent,
        _composing: bool,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_consumed_mods(
        _event: GhosttyKeyEvent,
        _consumed_mods: GhosttyMods,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_key(_event: GhosttyKeyEvent, _key: GhosttyKey) -> GhosttyResult;
    pub fn ghostty_key_event_set_mods(_event: GhosttyKeyEvent, _mods: GhosttyMods)
    -> GhosttyResult;
    pub fn ghostty_key_event_set_unshifted_codepoint(
        _event: GhosttyKeyEvent,
        _codepoint: u32,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_utf8(
        _event: GhosttyKeyEvent,
        _utf8: GhosttyString,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_win32(
        _event: GhosttyKeyEvent,
        _win32: GhosttyKeyEventWin32,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_animation_tick(
        _graphics: GhosttyKittyGraphics,
        _now_ms: u64,
        _next_ms: *mut u64,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_get(
        _graphics: GhosttyKittyGraphics,
        _data: GhosttyKittyGraphicsData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_image(
        _graphics: GhosttyKittyGraphics,
        _image_id: u32,
    ) -> GhosttyKittyGraphicsImage;
    pub fn ghostty_kitty_graphics_image_get(
        _image: GhosttyKittyGraphicsImage,
        _data: GhosttyKittyGraphicsImageData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_image_get_multi(
        _image: GhosttyKittyGraphicsImage,
        _count: usize,
        _keys: *const GhosttyKittyGraphicsImageData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_get(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _data: GhosttyKittyGraphicsPlacementData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_get_multi(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _count: usize,
        _keys: *const GhosttyKittyGraphicsPlacementData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_grid_size(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _terminal: GhosttyTerminal,
        _out_cols: *mut u32,
        _out_rows: *mut u32,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_iterator_free(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
    );
    pub fn ghostty_kitty_graphics_placement_iterator_new(
        _allocator: *const GhosttyAllocator,
        _out_iterator: *mut GhosttyKittyGraphicsPlacementIterator,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_iterator_set(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _option: GhosttyKittyGraphicsPlacementIteratorOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_next(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
    ) -> bool;
    pub fn ghostty_kitty_graphics_placement_pixel_size(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _terminal: GhosttyTerminal,
        _out_width: *mut u32,
        _out_height: *mut u32,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_rect(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _terminal: GhosttyTerminal,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_render_info(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _terminal: GhosttyTerminal,
        _out_info: *mut GhosttyKittyGraphicsPlacementRenderInfo,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_source_rect(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _out_x: *mut u32,
        _out_y: *mut u32,
        _out_width: *mut u32,
        _out_height: *mut u32,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_placement_viewport_pos(
        _iterator: GhosttyKittyGraphicsPlacementIterator,
        _image: GhosttyKittyGraphicsImage,
        _terminal: GhosttyTerminal,
        _out_col: *mut i32,
        _out_row: *mut i32,
    ) -> GhosttyResult;
    pub fn ghostty_mode_report_encode(
        _mode: GhosttyMode,
        _state: GhosttyModeReportState,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_encode(
        _encoder: GhosttyMouseEncoder,
        _event: GhosttyMouseEvent,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_free(_encoder: GhosttyMouseEncoder);
    pub fn ghostty_mouse_encoder_new(
        _allocator: *const GhosttyAllocator,
        _encoder: *mut GhosttyMouseEncoder,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_reset(_encoder: GhosttyMouseEncoder) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_set(
        _encoder: GhosttyMouseEncoder,
        _option: GhosttyMouseEncoderOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_set_from_terminal(
        _encoder: GhosttyMouseEncoder,
        _terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_clear_button(_event: GhosttyMouseEvent) -> GhosttyResult;
    pub fn ghostty_mouse_event_free(_event: GhosttyMouseEvent);
    pub fn ghostty_mouse_event_get_action(_event: GhosttyMouseEvent) -> GhosttyMouseAction;
    pub fn ghostty_mouse_event_get_button(
        _event: GhosttyMouseEvent,
        _out_button: *mut GhosttyMouseButton,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_get_mods(_event: GhosttyMouseEvent) -> GhosttyMods;
    pub fn ghostty_mouse_event_get_position(_event: GhosttyMouseEvent) -> GhosttyMousePosition;
    pub fn ghostty_mouse_event_new(
        _allocator: *const GhosttyAllocator,
        _event: *mut GhosttyMouseEvent,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_action(
        _event: GhosttyMouseEvent,
        _action: GhosttyMouseAction,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_button(
        _event: GhosttyMouseEvent,
        _button: GhosttyMouseButton,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_mods(
        _event: GhosttyMouseEvent,
        _mods: GhosttyMods,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_position(
        _event: GhosttyMouseEvent,
        _position: GhosttyMousePosition,
    ) -> GhosttyResult;
    pub fn ghostty_osc_command_data(
        _command: GhosttyOscCommand,
        _data: GhosttyOscCommandData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_osc_command_type(_command: GhosttyOscCommand) -> GhosttyOscCommandType;
    pub fn ghostty_osc_end(_parser: GhosttyOscParser, _terminator: u8) -> GhosttyOscCommand;
    pub fn ghostty_osc_free(_parser: GhosttyOscParser);
    pub fn ghostty_osc_new(
        _allocator: *const GhosttyAllocator,
        _parser: *mut GhosttyOscParser,
    ) -> GhosttyResult;
    pub fn ghostty_osc_next(_parser: GhosttyOscParser, _byte: u8);
    pub fn ghostty_osc_reset(_parser: GhosttyOscParser);
    pub fn ghostty_osc_set(
        _parser: GhosttyOscParser,
        _option: GhosttyOscOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_paste_encode(
        _data: *mut core::ffi::c_char,
        _data_len: usize,
        _bracketed: bool,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_paste_is_safe(_data: *const core::ffi::c_char, _len: usize) -> bool;
    pub fn ghostty_render_state_begin_update(
        _state: GhosttyRenderState,
        _terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_clean(_state: GhosttyRenderState) -> GhosttyResult;
    pub fn ghostty_render_state_end_update(_state: GhosttyRenderState) -> GhosttyResult;
    pub fn ghostty_render_state_free(_state: GhosttyRenderState);
    pub fn ghostty_render_state_get(
        _state: GhosttyRenderState,
        _data: GhosttyRenderStateData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_get_multi(
        _state: GhosttyRenderState,
        _count: usize,
        _keys: *const GhosttyRenderStateData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_image_get(
        _iterator: GhosttyRenderStateImageIterator,
        _data: GhosttyRenderStateImageData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_image_get_multi(
        _iterator: GhosttyRenderStateImageIterator,
        _count: usize,
        _keys: *const GhosttyRenderStateImageData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_image_iterator_free(_iterator: GhosttyRenderStateImageIterator);
    pub fn ghostty_render_state_image_iterator_new(
        _allocator: *const GhosttyAllocator,
        _out_iterator: *mut GhosttyRenderStateImageIterator,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_image_iterator_next(
        _iterator: GhosttyRenderStateImageIterator,
    ) -> bool;
    pub fn ghostty_render_state_new(
        _allocator: *const GhosttyAllocator,
        _state: *mut GhosttyRenderState,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_free(_cells: GhosttyRenderStateRowCells);
    pub fn ghostty_render_state_row_cells_get(
        _cells: GhosttyRenderStateRowCells,
        _data: GhosttyRenderStateRowCellsData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_get_multi(
        _cells: GhosttyRenderStateRowCells,
        _count: usize,
        _keys: *const GhosttyRenderStateRowCellsData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_new(
        _allocator: *const GhosttyAllocator,
        _out_cells: *mut GhosttyRenderStateRowCells,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_next(_cells: GhosttyRenderStateRowCells) -> bool;
    pub fn ghostty_render_state_row_cells_select(
        _cells: GhosttyRenderStateRowCells,
        _x: u16,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_get(
        _iterator: GhosttyRenderStateRowIterator,
        _data: GhosttyRenderStateRowData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_get_multi(
        _iterator: GhosttyRenderStateRowIterator,
        _count: usize,
        _keys: *const GhosttyRenderStateRowData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_iterator_free(_iterator: GhosttyRenderStateRowIterator);
    pub fn ghostty_render_state_row_iterator_new(
        _allocator: *const GhosttyAllocator,
        _out_iterator: *mut GhosttyRenderStateRowIterator,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_iterator_next(_iterator: GhosttyRenderStateRowIterator)
    -> bool;
    pub fn ghostty_render_state_row_iterator_next_dirty(
        _iterator: GhosttyRenderStateRowIterator,
        _out_y: *mut u16,
    ) -> bool;
    pub fn ghostty_render_state_row_set(
        _iterator: GhosttyRenderStateRowIterator,
        _option: GhosttyRenderStateRowOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_set(
        _state: GhosttyRenderState,
        _option: GhosttyRenderStateOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_update(
        _state: GhosttyRenderState,
        _terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_row_get(
        row: GhosttyRow,
        data: GhosttyRowData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_row_get_multi(
        row: GhosttyRow,
        count: usize,
        keys: *const GhosttyRowData,
        values: *mut *mut c_void,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_search_feed(_search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_free(_search: GhosttySearch);
    pub fn ghostty_search_get(
        _search: GhosttySearch,
        _data: GhosttySearchData,
        _value: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_search_get_multi(
        _search: GhosttySearch,
        _count: usize,
        _keys: *const GhosttySearchData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_search_new(
        _allocator: *const GhosttyAllocator,
        _out_search: *mut GhosttySearch,
        _terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_search_run(_search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_select_next(_search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_select_prev(_search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_set(
        _search: GhosttySearch,
        _option: GhosttySearchOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_search_tick(
        _search: GhosttySearch,
        _out_status: *mut GhosttySearchStatus,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_event(
        _gesture: GhosttySelectionGesture,
        _terminal: GhosttyTerminal,
        _event: GhosttySelectionGestureEvent,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_event_free(_event: GhosttySelectionGestureEvent);
    pub fn ghostty_selection_gesture_event_new(
        _allocator: *const GhosttyAllocator,
        _out_event: *mut GhosttySelectionGestureEvent,
        _type: GhosttySelectionGestureEventType,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_event_set(
        _event: GhosttySelectionGestureEvent,
        _option: GhosttySelectionGestureEventOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_free(
        _gesture: GhosttySelectionGesture,
        _terminal: GhosttyTerminal,
    );
    pub fn ghostty_selection_gesture_get(
        _gesture: GhosttySelectionGesture,
        _terminal: GhosttyTerminal,
        _data: GhosttySelectionGestureData,
        _value: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_get_multi(
        _gesture: GhosttySelectionGesture,
        _terminal: GhosttyTerminal,
        _count: usize,
        _keys: *const GhosttySelectionGestureData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_new(
        _allocator: *const GhosttyAllocator,
        _out_gesture: *mut GhosttySelectionGesture,
    ) -> GhosttyResult;
    pub fn ghostty_selection_gesture_reset(
        _gesture: GhosttySelectionGesture,
        _terminal: GhosttyTerminal,
    );
    pub fn ghostty_sgr_attribute_tag(_attr: *const GhosttySgrAttribute) -> GhosttySgrAttributeTag;
    pub fn ghostty_sgr_attribute_value(
        _attr: *mut GhosttySgrAttribute,
    ) -> *mut GhosttySgrAttributeValue;
    pub fn ghostty_sgr_free(_parser: GhosttySgrParser);
    pub fn ghostty_sgr_new(
        _allocator: *const GhosttyAllocator,
        _parser: *mut GhosttySgrParser,
    ) -> GhosttyResult;
    pub fn ghostty_sgr_next(_parser: GhosttySgrParser, _attr: *mut GhosttySgrAttribute) -> bool;
    pub fn ghostty_sgr_reset(_parser: GhosttySgrParser);
    pub fn ghostty_sgr_set_params(
        _parser: GhosttySgrParser,
        _params: *const u16,
        _separators: *const core::ffi::c_char,
        _len: usize,
    ) -> GhosttyResult;
    pub fn ghostty_sgr_unknown_full(_unknown: GhosttySgrUnknown, _ptr: *mut *const u16) -> usize;
    pub fn ghostty_sgr_unknown_partial(_unknown: GhosttySgrUnknown, _ptr: *mut *const u16)
    -> usize;
    pub fn ghostty_size_report_encode(
        _style: GhosttySizeReportStyle,
        _size: *const GhosttySizeReportSize,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_sized_init(ptr_val: *mut c_void, size: usize);
    pub fn ghostty_snapshot_decoder_decode(
        _decoder: GhosttySnapshotDecoder,
        _terminal: *mut GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_free(_decoder: GhosttySnapshotDecoder);
    pub fn ghostty_snapshot_decoder_get(
        _decoder: GhosttySnapshotDecoder,
        _data: GhosttySnapshotDecoderData,
        _out: *mut core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_get_multi(
        _decoder: GhosttySnapshotDecoder,
        _count: usize,
        _keys: *const GhosttySnapshotDecoderData,
        _values: *mut *mut core::ffi::c_void,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_new(
        _allocator: *const GhosttyAllocator,
        _decoder: *mut GhosttySnapshotDecoder,
        _reader: GhosttyReader,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_new_buf(
        _allocator: *const GhosttyAllocator,
        _decoder: *mut GhosttySnapshotDecoder,
        _ptr: *const u8,
        _len: usize,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_next(_decoder: GhosttySnapshotDecoder) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_ready(
        _decoder: GhosttySnapshotDecoder,
        _terminal: *mut GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_decoder_set(
        _decoder: GhosttySnapshotDecoder,
        _option: GhosttySnapshotDecoderOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_encode(
        _terminal: GhosttyTerminal,
        _writer: GhosttyWriter,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_encode_alloc(
        _terminal: GhosttyTerminal,
        _allocator: *const GhosttyAllocator,
        _out_ptr: *mut *mut u8,
        _out_len: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_snapshot_encode_buf(
        _terminal: GhosttyTerminal,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_style_default(style: *mut GhosttyStyle);
    pub fn ghostty_style_is_default(style: *const GhosttyStyle) -> bool;
    pub fn ghostty_sys_log_stderr(
        _userdata: *mut c_void,
        level: GhosttySysLogLevel,
        scope: *const u8,
        scope_len: usize,
        message: *const u8,
        message_len: usize,
    );
    pub fn ghostty_sys_set(option: GhosttySysOption, _value: *const c_void) -> GhosttyResult;
    pub fn ghostty_terminal_compress(
        terminal: GhosttyTerminal,
        mode: GhosttyTerminalCompressionMode,
        out_result: *mut GhosttyTerminalCompressionResult,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_compression_activity(
        terminal: GhosttyTerminal,
        out_activity: *mut u64,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_continuation_alloc(
        _terminal: GhosttyTerminal,
        _allocator: *const GhosttyAllocator,
        _out_ptr: *mut *mut u8,
        _out_len: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_continuation_buf(
        _terminal: GhosttyTerminal,
        _buf: *mut u8,
        _buf_len: usize,
        _out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_continuation_write(
        _terminal: GhosttyTerminal,
        _writer: GhosttyWriter,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_free(terminal: GhosttyTerminal);
    pub fn ghostty_terminal_get(
        terminal: GhosttyTerminal,
        data: GhosttyTerminalData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_get_multi(
        terminal: GhosttyTerminal,
        count: usize,
        keys: *const GhosttyTerminalData,
        values: *mut *mut c_void,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_grid_ref(
        terminal: GhosttyTerminal,
        point: GhosttyPoint,
        out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_grid_ref_track(
        _terminal: GhosttyTerminal,
        _point: GhosttyPoint,
        _out_ref: *mut GhosttyTrackedGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_new(
        _allocator: *const GhosttyAllocator,
        terminal: *mut GhosttyTerminal,
        cols: u16,
        rows: u16,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_paste(
        _terminal: GhosttyTerminal,
        _paste: *const GhosttyPaste,
        _out_pasted: *mut bool,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_point_from_grid_ref(
        terminal: GhosttyTerminal,
        ref_: *const GhosttyGridRef,
        tag: GhosttyPointTag,
        out: *mut GhosttyPointCoordinate,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_reset(_terminal: GhosttyTerminal);
    pub fn ghostty_terminal_resize(
        _terminal: GhosttyTerminal,
        _cols: u16,
        _rows: u16,
        _cell_width_px: u32,
        _cell_height_px: u32,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_scroll_viewport(
        _terminal: GhosttyTerminal,
        _behavior: GhosttyTerminalScrollViewport,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_all(
        _terminal: GhosttyTerminal,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_line(
        _terminal: GhosttyTerminal,
        _options: *const GhosttyTerminalSelectLineOptions,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_output(
        _terminal: GhosttyTerminal,
        _ref: *const GhosttyGridRef,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_word(
        _terminal: GhosttyTerminal,
        _options: *const GhosttyTerminalSelectWordOptions,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_word_between(
        _terminal: GhosttyTerminal,
        _options: *const GhosttyTerminalSelectWordBetweenOptions,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_adjust(
        _terminal: GhosttyTerminal,
        _selection: *mut GhosttySelection,
        _adjustment: GhosttySelectionAdjust,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_contains(
        _terminal: GhosttyTerminal,
        _selection: *const GhosttySelection,
        _point: GhosttyPoint,
        _out_contains: *mut bool,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_equal(
        _terminal: GhosttyTerminal,
        _a: *const GhosttySelection,
        _b: *const GhosttySelection,
        _out_equal: *mut bool,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_order(
        _terminal: GhosttyTerminal,
        _selection: *const GhosttySelection,
        _out_order: *mut GhosttySelectionOrder,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_ordered(
        _terminal: GhosttyTerminal,
        _selection: *const GhosttySelection,
        _desired: GhosttySelectionOrder,
        _out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_set(
        _terminal: GhosttyTerminal,
        _option: GhosttyTerminalOption,
        _value: *const core::ffi::c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_vt_write(terminal: GhosttyTerminal, data: *const u8, len: usize);
    pub fn ghostty_terminal_vt_write_until(
        _terminal: GhosttyTerminal,
        _data: *const u8,
        _len: usize,
        _boundaries: u32,
        _out: *mut GhosttyTerminalWriteStop,
    ) -> GhosttyResult;
    pub fn ghostty_tracked_grid_ref_free(_ref: GhosttyTrackedGridRef);
    pub fn ghostty_tracked_grid_ref_has_value(_ref: GhosttyTrackedGridRef) -> bool;
    pub fn ghostty_tracked_grid_ref_point(
        _ref: GhosttyTrackedGridRef,
        _tag: GhosttyPointTag,
        _out_point: *mut GhosttyPointCoordinate,
    ) -> GhosttyResult;
    pub fn ghostty_tracked_grid_ref_set(
        _ref: GhosttyTrackedGridRef,
        _terminal: GhosttyTerminal,
        _point: GhosttyPoint,
    ) -> GhosttyResult;
    pub fn ghostty_tracked_grid_ref_snapshot(
        _ref: GhosttyTrackedGridRef,
        _out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_type_json() -> *const c_char;
    pub fn ghostty_unicode_codepoint_width(cp: u32) -> u8;
    pub fn ghostty_unicode_grapheme_width(_cps: *const u32, _len: usize, _width: *mut u8) -> usize;
    pub fn ghostty_version() -> *const c_char;
}
