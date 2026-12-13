//! Grid reference (`GhosttyGridRef`) and tracked grid reference (`GhosttyTrackedGridRef`) C ABI.
//!
//! Translated from Ghostty's `src/terminal/c/{terminal,grid_ref}.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::ptr;

use nd7term::grid::{Page, Terminal, TrackedPin};

use crate::types::*;

use super::{TerminalHandle, style_to_c};

/// Internal handle backing `GhosttyTrackedGridRef`.
pub(crate) struct TrackedGridRefHandle {
    pub(super) terminal: GhosttyTerminal,
    pub(super) pin: TrackedPin,
}

/// Resolve a `GhosttyPoint` to a `GhosttyGridRef`.
///
/// # Safety
/// `terminal` must be a live handle; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref(
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
    out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;
    // SAFETY: All `GhosttyPointTag` variants store `coordinate` in `point.value`.
    let coord = unsafe { point.value.coordinate };
    if coord.x >= term.cols() {
        return GHOSTTY_INVALID_VALUE;
    }

    let resolved = match point.tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if coord.y >= u32::from(term.rows()) {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_active_page(coord.y as u16)
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if coord.y >= u32::from(term.rows()) {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_viewport_page(coord.y as u16)
        }
        GHOSTTY_POINT_TAG_SCREEN => term.resolve_screen_page(coord.y as usize),
        GHOSTTY_POINT_TAG_HISTORY => {
            if (coord.y as usize) >= term.scrollback_rows() {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_screen_page(coord.y as usize)
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };

    let Some((page, local_y)) = resolved else {
        return GHOSTTY_INVALID_VALUE;
    };

    if !out_ref.is_null() {
        // SAFETY: Caller guarantees `out_ref` is writable.
        unsafe {
            *out_ref = GhosttyGridRef {
                node: (page as *const Page).cast::<c_void>().cast_mut(),
                x: coord.x,
                y: local_y,
            };
        }
    }
    GHOSTTY_SUCCESS
}

/// Convert a `GhosttyGridRef` back to coordinates in the requested coordinate system.
///
/// # Safety
/// `terminal` and `ref_` must be valid; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_point_from_grid_ref(
    terminal: GhosttyTerminal,
    ref_: *const GhosttyGridRef,
    tag: GhosttyPointTag,
    out: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    if terminal.is_null() || ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is readable.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;

    let Some(screen_y) = term.screen_y_from_page_ptr(gref.node.cast::<Page>(), gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let scrollback = term.scrollback_rows();

    let y = match tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if screen_y < scrollback {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - scrollback) as u32
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            let vp_off = term.viewport_row_offset();
            if screen_y < vp_off {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - vp_off) as u32
        }
        GHOSTTY_POINT_TAG_SCREEN => screen_y as u32,
        GHOSTTY_POINT_TAG_HISTORY => {
            if screen_y >= scrollback {
                return GHOSTTY_NO_VALUE;
            }
            screen_y as u32
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };

    if !out.is_null() {
        // SAFETY: Caller guarantees `out` is writable.
        unsafe {
            *out = GhosttyPointCoordinate { x: gref.x, y };
        }
    }
    GHOSTTY_SUCCESS
}

pub(crate) fn resolve_point_to_screen_y(
    term: &Terminal,
    point: GhosttyPoint,
) -> Option<(usize, u16)> {
    // SAFETY: All `GhosttyPointTag` variants store `coordinate` in `point.value`.
    let coord = unsafe { point.value.coordinate };
    if coord.x >= term.cols() {
        return None;
    }
    let screen_y = match point.tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if coord.y >= u32::from(term.rows()) {
                return None;
            }
            term.scrollback_rows() + coord.y as usize
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if coord.y >= u32::from(term.rows()) {
                return None;
            }
            term.viewport_row_offset() + coord.y as usize
        }
        GHOSTTY_POINT_TAG_SCREEN => {
            let sy = coord.y as usize;
            if sy >= term.total_rows() {
                return None;
            }
            sy
        }
        GHOSTTY_POINT_TAG_HISTORY => {
            let sy = coord.y as usize;
            if sy >= term.scrollback_rows() {
                return None;
            }
            sy
        }
        _ => return None,
    };
    Some((screen_y, coord.x))
}

/// Create a tracked grid reference anchored to `point` on the active screen.
///
/// # Safety
/// `terminal` must be valid when non-null; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref_track(
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
    out_ref: *mut GhosttyTrackedGridRef,
) -> GhosttyResult {
    if terminal.is_null() || out_ref.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_ref` is writable.
    unsafe { *out_ref = ptr::null_mut() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x)) = resolve_point_to_screen_y(&handle.term, point) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(pin) = handle.term.track_pin(screen_y, x) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let boxed = Box::new(TrackedGridRefHandle { terminal, pin });
    let raw = Box::into_raw(boxed);
    handle.tracked_refs.push(raw);
    // SAFETY: Caller guarantees `out_ref` is writable.
    unsafe { *out_ref = raw.cast::<GhosttyTrackedGridRefImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a tracked grid reference created by `ghostty_terminal_grid_ref_track`.
///
/// # Safety
/// `ref_` must be NULL or a live handle from `ghostty_terminal_grid_ref_track`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_free(ref_: GhosttyTrackedGridRef) {
    if ref_.is_null() {
        return;
    }
    let raw = ref_.cast::<TrackedGridRefHandle>();
    // SAFETY: `ref_` was allocated by `Box::into_raw` in `ghostty_terminal_grid_ref_track`.
    let handle_box = unsafe { Box::from_raw(raw) };
    if !handle_box.terminal.is_null() {
        // SAFETY: `terminal` is still live because `ghostty_terminal_free` nulls this pointer.
        let term_handle = unsafe { &mut *handle_box.terminal.cast::<TerminalHandle>() };
        if let Some(pos) = term_handle.tracked_refs.iter().position(|&p| p == raw) {
            term_handle.tracked_refs.swap_remove(pos);
        }
        term_handle.term.untrack_pin(handle_box.pin);
    }
}

/// Return whether `ref_` currently points to a live, non-evicted cell.
///
/// # Safety
/// `ref_` must be NULL or a live handle from `ghostty_terminal_grid_ref_track`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_has_value(ref_: GhosttyTrackedGridRef) -> bool {
    if ref_.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return false;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    term_handle.term.tracked_pin_has_value(tref.pin)
}

/// Resolve a tracked grid reference into a transient `GhosttyGridRef` snapshot.
///
/// # Safety
/// `ref_` must be valid when non-null; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_snapshot(
    ref_: GhosttyTrackedGridRef,
    out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return GHOSTTY_NO_VALUE;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    let Some((page, local_y, x)) = term_handle.term.resolve_tracked_pin(tref.pin) else {
        return GHOSTTY_NO_VALUE;
    };
    if !out_ref.is_null() {
        // SAFETY: Caller guarantees `out_ref` is writable.
        unsafe {
            *out_ref = GhosttyGridRef {
                node: (page as *const Page).cast::<c_void>().cast_mut(),
                x,
                y: local_y,
            };
        }
    }
    GHOSTTY_SUCCESS
}

/// Convert a tracked grid reference to coordinates in the requested coordinate system.
///
/// # Safety
/// `ref_` must be valid when non-null; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_point(
    ref_: GhosttyTrackedGridRef,
    tag: GhosttyPointTag,
    out: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    if tag != GHOSTTY_POINT_TAG_ACTIVE
        && tag != GHOSTTY_POINT_TAG_VIEWPORT
        && tag != GHOSTTY_POINT_TAG_SCREEN
        && tag != GHOSTTY_POINT_TAG_HISTORY
    {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return GHOSTTY_NO_VALUE;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x, _total, scrollback, vp_off)) =
        term_handle.term.tracked_pin_location(tref.pin)
    else {
        return GHOSTTY_NO_VALUE;
    };
    let y = match tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if screen_y < scrollback {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - scrollback) as u32
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if screen_y < vp_off {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - vp_off) as u32
        }
        GHOSTTY_POINT_TAG_SCREEN => screen_y as u32,
        GHOSTTY_POINT_TAG_HISTORY => {
            if screen_y >= scrollback {
                return GHOSTTY_NO_VALUE;
            }
            screen_y as u32
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if !out.is_null() {
        // SAFETY: Caller guarantees `out` is writable.
        unsafe {
            *out = GhosttyPointCoordinate { x, y };
        }
    }
    GHOSTTY_SUCCESS
}

/// Re-anchor an existing tracked grid reference to a new point on the same terminal.
///
/// # Safety
/// `ref_` and `terminal` must be valid live handles when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_set(
    ref_: GhosttyTrackedGridRef,
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
) -> GhosttyResult {
    if ref_.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &mut *ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal != terminal {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `tref.terminal == terminal` and non-null, so `terminal` is live.
    let term_handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x)) = resolve_point_to_screen_y(&term_handle.term, point) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(new_pin) = term_handle.term.track_pin(screen_y, x) else {
        return GHOSTTY_INVALID_VALUE;
    };
    term_handle.term.untrack_pin(tref.pin);
    tref.pin = new_pin;
    GHOSTTY_SUCCESS
}

/// Read the packed cell at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_cell` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_cell(
    ref_: *const GhosttyGridRef,
    out_cell: *mut GhosttyCell,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>` until the next mutating terminal call.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(cell) = page.cell(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_cell.is_null() {
        // SAFETY: Caller guarantees `out_cell` is writable.
        unsafe { *out_cell = cell.raw() };
    }
    GHOSTTY_SUCCESS
}

/// Read the packed row at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_row` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_row(
    ref_: *const GhosttyGridRef,
    out_row: *mut GhosttyRow,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>` until the next mutating terminal call.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(row) = page.row(gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_row.is_null() {
        // SAFETY: Caller guarantees `out_row` is writable.
        unsafe { *out_row = row.raw() };
    }
    GHOSTTY_SUCCESS
}

/// Read the grapheme codepoints at a `GhosttyGridRef` (single codepoint in S1).
///
/// # Safety
/// `ref_` must be valid; `buf` must hold `buf_len` `u32` elements when non-null;
/// `out_written` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_graphemes(
    ref_: *const GhosttyGridRef,
    buf: *mut u32,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if ref_.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(cell) = page.cell(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let cp = cell.cp();
    if cp == 0 {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
        return GHOSTTY_SUCCESS;
    }
    let suffix = page.cell_graphemes(gref.x, gref.y).unwrap_or(&[]);
    let total = 1 + suffix.len();
    if buf.is_null() || buf_len < total {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = total };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `total` `u32` values
    // and `out_written` is writable.
    unsafe {
        *buf = cp;
        if !suffix.is_empty() {
            core::ptr::copy_nonoverlapping(suffix.as_ptr(), buf.add(1), suffix.len());
        }
        *out_written = total;
    }
    GHOSTTY_SUCCESS
}

/// Read the hyperlink URI at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid; `out_written` must be non-null and writable;
/// `buf` must have space for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_hyperlink_uri(
    ref_: *const GhosttyGridRef,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if ref_.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(uri) = page.cell_hyperlink_uri(gref.x, gref.y) else {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
        return GHOSTTY_SUCCESS;
    };
    if buf.is_null() || buf_len < uri.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = uri.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `uri.len()` bytes
    // and `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(uri.as_ptr(), buf, uri.len());
        *out_written = uri.len();
    }
    GHOSTTY_SUCCESS
}

/// Read the `GhosttyStyle` at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_style` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_style(
    ref_: *const GhosttyGridRef,
    out_style: *mut GhosttyStyle,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(style) = page.cell_style(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_style.is_null() {
        // SAFETY: Caller guarantees `out_style` is writable.
        unsafe { *out_style = style_to_c(style) };
    }
    GHOSTTY_SUCCESS
}
