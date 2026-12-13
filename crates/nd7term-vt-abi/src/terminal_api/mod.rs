//! Terminal lifecycle, state queries, VT streaming, and report encoders C ABI.
//!
//! Translated from Ghostty's `src/terminal/c/{terminal,grid_ref,unicode}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

mod effects;
mod grid_ref;
mod set;

pub(crate) use effects::{CCallbacks, sized_input_check};
pub(crate) use grid_ref::{TrackedGridRefHandle, resolve_point_to_screen_y};
pub use grid_ref::{
    ghostty_grid_ref_cell, ghostty_grid_ref_graphemes, ghostty_grid_ref_hyperlink_uri,
    ghostty_grid_ref_row, ghostty_grid_ref_style, ghostty_terminal_grid_ref,
    ghostty_terminal_grid_ref_track, ghostty_terminal_point_from_grid_ref,
    ghostty_tracked_grid_ref_free, ghostty_tracked_grid_ref_has_value,
    ghostty_tracked_grid_ref_point, ghostty_tracked_grid_ref_set,
    ghostty_tracked_grid_ref_snapshot,
};
pub use set::ghostty_terminal_set;

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use nd7term::action::Mode;
use nd7term::grid::{Config, ScreenId, ScrollViewport, Style, StyleColor, Terminal};
use nd7term::modes::ModeTag;
use nd7term::size_report::{self, Size as SizeReportSize, Style as SizeReportStyle};
use nd7term::stream::{BoundarySet, EndReason, Introducer, StringKind};

use crate::color_api::rgb_to_c;
use crate::core_api::ghostty_alloc;
use crate::search_api::SearchHandle;
use crate::selection_api::selection_to_c;
use crate::types::*;

use effects::CAbiEffects;

#[inline]
fn slice_to_gstr(bytes: &[u8]) -> GhosttyString {
    GhosttyString {
        ptr: if bytes.is_empty() {
            ptr::null()
        } else {
            bytes.as_ptr()
        },
        len: bytes.len(),
    }
}

/// Internal handle backing `GhosttyTerminal`.
pub(crate) struct TerminalHandle {
    pub(crate) term: Terminal,
    pub(crate) cbs: CCallbacks,
    pub(crate) allocator: Option<GhosttyAllocator>,
    pub(crate) vt_processing_error: bool,
    pub(crate) tracked_refs: Vec<*mut TrackedGridRefHandle>,
    pub(crate) searches: Vec<*mut SearchHandle>,
}

pub(crate) fn style_to_c(s: Style) -> GhosttyStyle {
    GhosttyStyle {
        fg_color: style_color_to_c(s.fg),
        bg_color: style_color_to_c(s.bg),
        underline_color: style_color_to_c(s.underline_color),
        flags: s.flags,
        reserved: 0,
    }
}

fn style_color_to_c(c: StyleColor) -> GhosttyStyleColor {
    match c {
        StyleColor::None => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_NONE.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: 0, g: 0, b: 0 },
            },
        },
        StyleColor::Palette(idx) => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_PALETTE.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: idx, g: 0, b: 0 },
            },
        },
        StyleColor::Rgb(r, g, b) => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_RGB.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r, g, b },
            },
        },
    }
}

/// Allocate a `GhosttyTerminal` handle wrapping an existing `Terminal`.
pub(crate) fn alloc_terminal_handle(
    term: Terminal,
    allocator: Option<GhosttyAllocator>,
) -> GhosttyTerminal {
    let boxed = Box::new(TerminalHandle {
        term,
        cbs: CCallbacks::default(),
        allocator,
        vt_processing_error: false,
        tracked_refs: Vec::new(),
        searches: Vec::new(),
    });
    Box::into_raw(boxed).cast::<GhosttyTerminalImpl>()
}

/// Create a new terminal instance.
///
/// # Safety
/// `terminal` must be a valid writable pointer (or NULL, returning `GHOSTTY_INVALID_VALUE`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_new(
    allocator: *const GhosttyAllocator,
    terminal: *mut GhosttyTerminal,
    cols: u16,
    rows: u16,
) -> GhosttyResult {
    if terminal.is_null() || cols == 0 || rows == 0 {
        return GHOSTTY_INVALID_VALUE;
    }
    let custom_alloc = if allocator.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `allocator` is readable when non-null.
        let a = unsafe { *allocator };
        if a.vtable.is_null() { None } else { Some(a) }
    };
    let boxed = Box::new(TerminalHandle {
        term: Terminal::new(Config::new(cols, rows)),
        cbs: CCallbacks::default(),
        allocator: custom_alloc,
        vt_processing_error: false,
        tracked_refs: Vec::new(),
        searches: Vec::new(),
    });
    let raw = Box::into_raw(boxed).cast::<GhosttyTerminalImpl>();
    // SAFETY: Caller guarantees `terminal` is writable when non-null.
    unsafe { *terminal = raw };
    GHOSTTY_SUCCESS
}

/// Free a terminal instance created by `ghostty_terminal_new`.
///
/// # Safety
/// `terminal` must be NULL or a live handle returned by `ghostty_terminal_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_free(terminal: GhosttyTerminal) {
    if terminal.is_null() {
        return;
    }
    // SAFETY: `terminal` was allocated by `Box::into_raw` in `ghostty_terminal_new`.
    let mut handle = unsafe { Box::from_raw(terminal.cast::<TerminalHandle>()) };
    for tref in handle.tracked_refs.drain(..) {
        if !tref.is_null() {
            // SAFETY: Every pointer in `tracked_refs` is a live `TrackedGridRefHandle`
            // unregistered on `ghostty_tracked_grid_ref_free`.
            unsafe { (*tref).terminal = ptr::null_mut() };
        }
    }
    for s in handle.searches.drain(..) {
        if !s.is_null() {
            // SAFETY: Every pointer in `searches` is a live `SearchHandle`
            // unregistered on `ghostty_search_free`.
            unsafe { (*s).terminal = ptr::null_mut() };
        }
    }
}

/// Feed raw VT bytes into the terminal.
///
/// # Safety
/// `terminal` must be NULL or a valid `GhosttyTerminal`; `data` must be valid
/// for `len` readable bytes when non-null and `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write(
    terminal: GhosttyTerminal,
    data: *const u8,
    len: usize,
) {
    if terminal.is_null() || data.is_null() || len == 0 {
        return;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `data` is valid for `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    if handle.cbs.has_any() || handle.allocator.is_some() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle.term.feed_with_effects(bytes, &mut effects);
    } else {
        handle.term.feed(bytes);
    }
}

/// Resize the terminal grid and pixel geometry (matching `ghostty_terminal_resize`).
///
/// # Safety
/// `terminal` must be NULL or a live handle from `ghostty_terminal_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_resize(
    terminal: GhosttyTerminal,
    cols: u16,
    rows: u16,
    cell_width_px: u32,
    cell_height_px: u32,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let res = if handle.cbs.has_any() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle.term.resize_with_effects(
            cols,
            rows,
            Some((cell_width_px, cell_height_px)),
            &mut effects,
        )
    } else {
        handle
            .term
            .resize(cols, rows, Some((cell_width_px, cell_height_px)))
    };
    match res {
        Ok(()) => GHOSTTY_SUCCESS,
        Err(_) => GHOSTTY_INVALID_VALUE,
    }
}

/// Scroll the terminal's viewport (top, bottom, delta, absolute row, or delta prompt).
///
/// # Safety
/// `terminal` must be a live handle from `ghostty_terminal_new` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_scroll_viewport(
    terminal: GhosttyTerminal,
    behavior: GhosttyTerminalScrollViewport,
) -> GhosttyResult {
    let scroll = match behavior.tag {
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP => ScrollViewport::Top,
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM => ScrollViewport::Bottom,
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA => {
            // SAFETY: Tag is `DELTA`, so `value.delta` is active.
            ScrollViewport::Delta(unsafe { behavior.value.delta })
        }
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW => {
            // SAFETY: Tag is `ROW`, so `value.row` is active.
            ScrollViewport::Row(unsafe { behavior.value.row })
        }
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA_PROMPT => {
            // SAFETY: Tag is `DELTA_PROMPT`, so `value.delta_prompt` is active.
            ScrollViewport::DeltaPrompt(unsafe { behavior.value.delta_prompt })
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    handle.term.scroll_viewport(scroll);
    GHOSTTY_SUCCESS
}

/// Reset the terminal to its initial state (matching `RIS` / `ghostty_terminal_reset`).
///
/// # Safety
/// `terminal` must be a valid handle from `ghostty_terminal_new` or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_reset(terminal: GhosttyTerminal) {
    if terminal.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let was_sync = handle.term.get_mode(Mode::SynchronizedOutput);
    handle.term.full_reset();
    if was_sync && let Some(cb) = handle.cbs.render_hold {
        // SAFETY: Invoking caller-registered C callback.
        unsafe { cb(terminal, handle.cbs.userdata, false) };
    }
}

/// Read a single data field from a terminal.
///
/// # Safety
/// `terminal` must be a valid handle (or NULL); `out` must point to storage
/// matching the output type of `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get(
    terminal: GhosttyTerminal,
    data: GhosttyTerminalData,
    out: *mut c_void,
) -> GhosttyResult {
    // Check key validity before dereferencing handle (matching Ghostty's contract).
    if data.0 < 0 || data.0 > GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2.0 {
        return GHOSTTY_UNSUPPORTED;
    }
    if data == GHOSTTY_TERMINAL_DATA_INVALID || terminal.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;

    // SAFETY: Caller guarantees `out` points to valid storage for the queried key.
    unsafe {
        match data {
            GHOSTTY_TERMINAL_DATA_COLS => *out.cast::<u16>() = term.cols(),
            GHOSTTY_TERMINAL_DATA_ROWS => *out.cast::<u16>() = term.rows(),
            GHOSTTY_TERMINAL_DATA_CURSOR_X => *out.cast::<u16>() = term.cursor_x(),
            GHOSTTY_TERMINAL_DATA_CURSOR_Y => *out.cast::<u16>() = term.cursor_y(),
            GHOSTTY_TERMINAL_DATA_CURSOR_PENDING_WRAP => {
                *out.cast::<bool>() = term.pending_wrap();
            }
            GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN => {
                *out.cast::<GhosttyTerminalScreen>() = match term.active_screen() {
                    ScreenId::Primary => GHOSTTY_TERMINAL_SCREEN_PRIMARY,
                    ScreenId::Alternate => GHOSTTY_TERMINAL_SCREEN_ALTERNATE,
                };
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE => {
                *out.cast::<bool>() = term.cursor_visible();
            }
            GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS => {
                *out.cast::<u8>() = term.kitty_keyboard_flags();
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_SGR_STYLE => {
                *out.cast::<GhosttyStyle>() = style_to_c(term.cursor_sgr_style());
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING => {
                *out.cast::<bool>() = term.get_mode(Mode::MouseEventX10)
                    || term.get_mode(Mode::MouseEventNormal)
                    || term.get_mode(Mode::MouseEventButton)
                    || term.get_mode(Mode::MouseEventAny);
            }
            GHOSTTY_TERMINAL_DATA_TOTAL_ROWS => *out.cast::<usize>() = term.total_rows(),
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS => {
                *out.cast::<usize>() = term.scrollback_rows();
            }
            GHOSTTY_TERMINAL_DATA_SCROLLBAR => {
                let sb = term.scrollbar();
                *out.cast::<GhosttyTerminalScrollbar>() = GhosttyTerminalScrollbar {
                    total: sb.total as u64,
                    offset: sb.offset as u64,
                    len: sb.len as u64,
                };
            }
            GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE => {
                *out.cast::<bool>() = term.viewport_active();
            }
            GHOSTTY_TERMINAL_DATA_SELECTION => {
                let Some(sel) = term.selection() else {
                    return GHOSTTY_NO_VALUE;
                };
                let Some(c_sel) = selection_to_c(term, sel) else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttySelection>() = c_sel;
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT => {
                *out.cast::<bool>() = term.cursor_is_at_prompt();
            }
            GHOSTTY_TERMINAL_DATA_WIDTH_PX => *out.cast::<u32>() = term.width_px(),
            GHOSTTY_TERMINAL_DATA_HEIGHT_PX => *out.cast::<u32>() = term.height_px(),
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES => {
                let Some(max) = term.scrollback_max_bytes() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<usize>() = max;
            }
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES => {
                let Some(max) = term.scrollback_max_lines() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<usize>() = max;
            }
            GHOSTTY_TERMINAL_DATA_VT_GROUND => *out.cast::<bool>() = term.is_vt_ground(),
            GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES => {
                *out.cast::<usize>() = term.continuation_max_bytes();
            }
            GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES => {
                *out.cast::<usize>() = term.clipboard_write_max_bytes();
            }
            GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR => {
                *out.cast::<bool>() = handle.vt_processing_error;
            }
            GHOSTTY_TERMINAL_DATA_MODE => {
                let cfg = out.cast::<GhosttyTerminalModeConfig>();
                let Some(mode) = ModeTag::from_packed((*cfg).mode).to_mode() else {
                    return GHOSTTY_INVALID_VALUE;
                };
                (*cfg).value = term.get_mode(mode);
            }
            GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2 => {
                *out.cast::<bool>() = term.modify_other_keys_2();
            }
            GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND => {
                let Some(c) = term.colors().foreground.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND => {
                let Some(c) = term.colors().background.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_CURSOR => {
                let Some(c) = term.colors().cursor.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_PALETTE => {
                let dst = out.cast::<GhosttyColorRgb>();
                for (i, c) in term.colors().palette.current.iter().enumerate() {
                    *dst.add(i) = rgb_to_c(*c);
                }
            }
            GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND_DEFAULT => {
                let Some(c) = term.colors().foreground.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND_DEFAULT => {
                let Some(c) = term.colors().background.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_CURSOR_DEFAULT => {
                let Some(c) = term.colors().cursor.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_PALETTE_DEFAULT => {
                let dst = out.cast::<GhosttyColorRgb>();
                for (i, c) in term.colors().palette.original.iter().enumerate() {
                    *dst.add(i) = rgb_to_c(*c);
                }
            }
            GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS => return GHOSTTY_UNSUPPORTED,
            GHOSTTY_TERMINAL_DATA_TITLE => {
                let s = term.title();
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: if s.is_empty() {
                        ptr::null()
                    } else {
                        s.as_ptr()
                    },
                    len: s.len(),
                };
            }
            GHOSTTY_TERMINAL_DATA_PWD => {
                let s = term.pwd();
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: if s.is_empty() {
                        ptr::null()
                    } else {
                        s.as_ptr()
                    },
                    len: s.len(),
                };
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE => {
                *out.cast::<GhosttyMouseShape>() = GhosttyMouseShape(term.mouse_shape() as i32);
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_SHIFT_CAPTURE => {
                let Some(v) = term.mouse_shift_capture() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<bool>() = v;
            }
            GHOSTTY_TERMINAL_DATA_MEMORY_USAGE => {
                let usage = out.cast::<GhosttyTerminalMemoryUsage>();
                let sz = (*usage).size;
                if sz < size_of::<GhosttyTerminalMemoryUsage>() {
                    return GHOSTTY_INVALID_VALUE;
                }
                let mem = term.memory_usage();
                let (alt_pages, alt_virt, alt_res) = match mem.alternate {
                    Some(a) => (a.pages, a.virtual_bytes, a.resident_bytes),
                    None => (0, 0, 0),
                };
                *usage = GhosttyTerminalMemoryUsage {
                    size: sz,
                    compression_supported: false,
                    primary_pages: mem.primary.pages,
                    primary_virtual_bytes: mem.primary.virtual_bytes,
                    primary_resident_bytes: mem.primary.resident_bytes,
                    primary_compressed_pages: 0,
                    primary_compressed_bytes: 0,
                    primary_image_bytes: 0,
                    alternate_pages: alt_pages,
                    alternate_virtual_bytes: alt_virt,
                    alternate_resident_bytes: alt_res,
                    alternate_compressed_pages: 0,
                    alternate_compressed_bytes: 0,
                    alternate_image_bytes: 0,
                };
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Read multiple data fields from a terminal.
///
/// # Safety
/// `keys` and `values` must hold at least `count` entries when `count > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get_multi(
    terminal: GhosttyTerminal,
    count: usize,
    keys: *const GhosttyTerminalData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` hold at least `count` entries.
        let key = unsafe { *keys.add(i) };
        // SAFETY: Caller guarantees `values[i]` is valid for `key`.
        let val = unsafe { *values.add(i) };
        // SAFETY: Forwarding validated key and value pointer.
        let res = unsafe { ghostty_terminal_get(terminal, key, val) };
        if res != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable when non-null.
                unsafe { *out_written = i };
            }
            return res;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable when non-null.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

/// Return the compression activity token (constant 0 while compression is unsupported).
///
/// # Safety
/// `terminal` must be valid and `out_activity` writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compression_activity(
    terminal: GhosttyTerminal,
    out_activity: *mut u64,
) -> GhosttyResult {
    if terminal.is_null() || out_activity.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `out_activity` is writable.
    unsafe { *out_activity = handle.term.compression_activity() };
    GHOSTTY_SUCCESS
}

/// Report scrollback compression as unsupported in v1 (documented valid ABI response).
///
/// # Safety
/// `terminal` must be valid and `out_result` writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compress(
    terminal: GhosttyTerminal,
    mode: GhosttyTerminalCompressionMode,
    out_result: *mut GhosttyTerminalCompressionResult,
) -> GhosttyResult {
    if terminal.is_null() || out_result.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    if mode != GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL
        && mode != GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL
    {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_result` is writable.
    unsafe { *out_result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED };
    GHOSTTY_SUCCESS
}

/// Return the terminal display width of a Unicode codepoint (3-stage LUT, ADR-0006).
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_unicode_codepoint_width(cp: u32) -> u8 {
    nd7term::unicode::codepoint_width(cp)
}

/// Measure the first grapheme cluster in `cps[0..len]` and optionally write its display width.
///
/// # Safety
/// When `len > 0` and `cps` is non-null, `cps` must point to `len` readable `u32` elements.
/// When `width` is non-null, it must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_unicode_grapheme_width(
    cps: *const u32,
    len: usize,
    width: *mut u8,
) -> usize {
    if len == 0 || cps.is_null() {
        if !width.is_null() {
            // SAFETY: caller guarantees `width` is writable when non-null.
            unsafe { *width = 0 };
        }
        return 0;
    }
    // SAFETY: caller guarantees `cps` points to `len` readable `u32` values.
    let slice = unsafe { core::slice::from_raw_parts(cps, len) };
    let res = nd7term::unicode::grapheme_width(slice);
    if !width.is_null() {
        // SAFETY: caller guarantees `width` is writable when non-null.
        unsafe { *width = res.width };
    }
    res.len
}

/// Encode a DECRPM mode report (`CSI [?] Ps ; Pm $ y`) into `buf`.
///
/// # Safety
/// `out_written` must be writable when non-null; when `buf` is non-null, it must be writable
/// for at least `buf_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mode_report_encode(
    mode: GhosttyMode,
    state: GhosttyModeReportState,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(report_state) = nd7term::modes::ModeReportState::from_i32(state.0) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let report = nd7term::modes::ModeReport {
        tag: nd7term::modes::ModeTag::from_packed(mode),
        state: report_state,
    };
    let (encoded, len) = report.encode_array();
    if buf.is_null() || buf_len < len {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = len };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` is writable for at least `len` bytes and
    // `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(encoded.as_ptr(), buf, len);
        *out_written = len;
    }
    GHOSTTY_SUCCESS
}

/// Encode a terminal size report (`mode_2048` or `CSI 14/16/18/19 t`) into `buf`.
///
/// # Safety
/// `size` must be readable when non-null; `out_written` must be writable when non-null;
/// `buf` must be writable for at least `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_size_report_encode(
    style: GhosttySizeReportStyle,
    size: *const GhosttySizeReportSize,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() || size.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(report_style) = SizeReportStyle::from_i32(style.0) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `size` is readable.
    let sz = unsafe { *size };
    let encoded = size_report::encode_string(
        report_style,
        SizeReportSize {
            rows: sz.rows,
            columns: sz.columns,
            cell_width: sz.cell_width,
            cell_height: sz.cell_height,
        },
    );
    let bytes = encoded.as_bytes();
    if buf.is_null() || buf_len < bytes.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = bytes.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `bytes.len()` bytes
    // and `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *out_written = bytes.len();
    }
    GHOSTTY_SUCCESS
}

/// Feed VT bytes until one of the requested `boundaries` is reached.
///
/// # Safety
/// `out` must point to a `GhosttyTerminalWriteStop` with `size` initialized;
/// `data` must be readable for `len` bytes when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write_until(
    terminal: GhosttyTerminal,
    data: *const u8,
    len: usize,
    boundaries: u32,
    out: *mut GhosttyTerminalWriteStop,
) -> GhosttyResult {
    if out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end = core::mem::offset_of!(GhosttyTerminalWriteStop, byte) + size_of::<u8>();
    // SAFETY: Caller guarantees `out` points to storage with at least `size_of::<usize>()` bytes.
    let out_size = unsafe { (*out).size };
    if out_size < base_end {
        return GHOSTTY_INVALID_VALUE;
    }
    let write_len = out_size.min(size_of::<GhosttyTerminalWriteStop>());

    // Zero output fields while preserving caller's `size` field and any trailing bytes.
    let zeroed = GhosttyTerminalWriteStop {
        size: out_size,
        consumed: 0,
        reached: 0,
        kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
        introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
        end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
        byte: 0,
    };
    // SAFETY: `out` has at least `write_len` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(
            (&zeroed as *const GhosttyTerminalWriteStop).cast::<u8>(),
            out.cast::<u8>(),
            write_len,
        );
    }

    if terminal.is_null() || (data.is_null() && len > 0) {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(requested) = BoundarySet::from_bits(boundaries) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if requested.is_empty() {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let input: &[u8] = if len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `data` is readable for `len` bytes.
        unsafe { core::slice::from_raw_parts(data, len) }
    };

    let stop_opt = if handle.cbs.has_any() || handle.allocator.is_some() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle
            .term
            .feed_until_with_effects(input, requested, &mut effects)
    } else {
        handle.term.feed_until(input, requested)
    };
    let Some(stop) = stop_opt else {
        let mut res = zeroed;
        res.consumed = len;
        // SAFETY: `out` has at least `write_len` writable bytes.
        unsafe {
            ptr::copy_nonoverlapping(
                (&res as *const GhosttyTerminalWriteStop).cast::<u8>(),
                out.cast::<u8>(),
                write_len,
            );
        }
        return GHOSTTY_NO_VALUE;
    };

    let mut res = zeroed;
    res.consumed = stop.consumed;
    res.reached = stop.reached.bits();
    if let Some(st) = stop.start {
        res.kind = match st.kind {
            StringKind::Apc => GHOSTTY_TERMINAL_STRING_KIND_APC,
            StringKind::Dcs => GHOSTTY_TERMINAL_STRING_KIND_DCS,
            StringKind::Osc => GHOSTTY_TERMINAL_STRING_KIND_OSC,
        };
        res.introducer = match st.introducer {
            Introducer::Esc => GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
            Introducer::C1 => GHOSTTY_TERMINAL_STRING_INTRODUCER_C1,
        };
        res.byte = st.byte;
    }
    // When a single byte both ends one string and starts another, the end's kind wins.
    if let Some(en) = stop.end {
        res.kind = match en.kind {
            StringKind::Apc => GHOSTTY_TERMINAL_STRING_KIND_APC,
            StringKind::Dcs => GHOSTTY_TERMINAL_STRING_KIND_DCS,
            StringKind::Osc => GHOSTTY_TERMINAL_STRING_KIND_OSC,
        };
        res.end = match en.reason {
            EndReason::StEsc => GHOSTTY_TERMINAL_STRING_END_ST_ESC,
            EndReason::StC1 => GHOSTTY_TERMINAL_STRING_END_ST_C1,
            EndReason::Cancelled => GHOSTTY_TERMINAL_STRING_END_CANCELLED,
            EndReason::Aborted => GHOSTTY_TERMINAL_STRING_END_ABORTED,
            EndReason::Bel => GHOSTTY_TERMINAL_STRING_END_BEL,
        };
        res.byte = en.byte;
    }

    // SAFETY: `out` has at least `write_len` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(
            (&res as *const GhosttyTerminalWriteStop).cast::<u8>(),
            out.cast::<u8>(),
            write_len,
        );
    }
    GHOSTTY_SUCCESS
}

/// Write the terminal's normalized replay-safe continuation to a `GhosttyWriter`.
///
/// # Safety
/// `terminal` must be valid when non-null; `writer.write` must be a valid callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_write(
    terminal: GhosttyTerminal,
    writer: GhosttyWriter,
) -> GhosttyResult {
    let Some(write_fn) = writer.write else {
        return GHOSTTY_INVALID_VALUE;
    };
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Invoking caller-supplied writer callback with borrowed slice.
    let ok = unsafe { write_fn(writer.userdata, bytes.as_ptr(), bytes.len()) };
    if ok {
        GHOSTTY_SUCCESS
    } else {
        GHOSTTY_IO_ERROR
    }
}

/// Write the terminal's normalized replay-safe continuation into a caller buffer
/// (or query required length when `buf` is NULL and `buf_len == 0`).
///
/// # Safety
/// `out_written` must be non-null and writable; `buf` must be writable for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_buf(
    terminal: GhosttyTerminal,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_written` is writable.
    unsafe { *out_written = 0 };
    if (buf.is_null() && buf_len != 0) || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out_written` is writable.
    unsafe { *out_written = bytes.len() };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    if buf.is_null() || buf_len < bytes.len() {
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: `buf` has at least `bytes.len()` writable bytes and does not overlap `bytes`.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
    }
    GHOSTTY_SUCCESS
}

/// Allocate and return the terminal's normalized replay-safe continuation
/// (freed with `ghostty_free`).
///
/// # Safety
/// `out_ptr` and `out_len` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_alloc(
    terminal: GhosttyTerminal,
    allocator: *const GhosttyAllocator,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> GhosttyResult {
    if out_ptr.is_null() || out_len.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_ptr` and `out_len` are writable.
    unsafe {
        *out_ptr = ptr::null_mut();
        *out_len = 0;
    }
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Forwarding allocator to `ghostty_alloc`.
    let dst = unsafe { ghostty_alloc(allocator, bytes.len()) };
    if dst.is_null() {
        return GHOSTTY_OUT_OF_MEMORY;
    }
    // SAFETY: `dst` points to `bytes.len()` freshly allocated writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        *out_ptr = dst;
        *out_len = bytes.len();
    }
    GHOSTTY_SUCCESS
}
