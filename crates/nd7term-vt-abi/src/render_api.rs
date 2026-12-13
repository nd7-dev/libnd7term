//! `GhosttyRenderState` and row/cell/image iterator C ABI implementations backed by `nd7term::render`.
//!
//! Translated from Ghostty's `src/terminal/c/render.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::ptr;

use nd7term::grid::PackedCell;
use nd7term::render::{RenderCursorStyle, RenderDirty, RenderOverscan, RenderState};

use crate::color_api::rgb_to_c;
use crate::terminal_api::{TerminalHandle, style_to_c};
use crate::types::*;

const POSITION_NONE: usize = usize::MAX;

struct RenderStateHandle {
    state: RenderState,
    /// Pending overscan request copied into `state` at the start of each update
    /// (matches Ghostty `RenderStateWrapper.overscan_request`).
    overscan_request: RenderOverscan,
}

impl RenderStateHandle {
    fn apply_options(&mut self) {
        self.state.set_overscan_request(self.overscan_request);
    }
}

struct RowIteratorHandle {
    state: *mut RenderStateHandle,
    y: usize,
    viewport_y_base: i32,
}

struct RowCellsHandle {
    state: *const RenderStateHandle,
    row_idx: usize,
    x: usize,
}

struct ImageIteratorHandle {
    _unused: u8,
}

#[inline]
fn dirty_to_c(d: RenderDirty) -> GhosttyRenderStateDirty {
    match d {
        RenderDirty::False => GHOSTTY_RENDER_STATE_DIRTY_FALSE,
        RenderDirty::Partial => GHOSTTY_RENDER_STATE_DIRTY_PARTIAL,
        RenderDirty::Full => GHOSTTY_RENDER_STATE_DIRTY_FULL,
    }
}

#[inline]
fn dirty_from_c(d: GhosttyRenderStateDirty) -> Option<RenderDirty> {
    match d {
        GHOSTTY_RENDER_STATE_DIRTY_FALSE => Some(RenderDirty::False),
        GHOSTTY_RENDER_STATE_DIRTY_PARTIAL => Some(RenderDirty::Partial),
        GHOSTTY_RENDER_STATE_DIRTY_FULL => Some(RenderDirty::Full),
        _ => None,
    }
}

#[inline]
fn cursor_style_to_c(s: RenderCursorStyle) -> GhosttyCursorStyle {
    match s {
        RenderCursorStyle::Bar => GHOSTTY_CURSOR_STYLE_BAR,
        RenderCursorStyle::Block => GHOSTTY_CURSOR_STYLE_BLOCK,
        RenderCursorStyle::Underline => GHOSTTY_CURSOR_STYLE_UNDERLINE,
        RenderCursorStyle::BlockHollow => GHOSTTY_CURSOR_STYLE_BLOCK_HOLLOW,
    }
}

// ---------------------------------------------------------------------------
// RenderState lifecycle & updates
// ---------------------------------------------------------------------------

/// Allocate a new empty `GhosttyRenderState`.
///
/// # Safety
/// `state` must be valid writable storage when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_new(
    _allocator: *const GhosttyAllocator,
    state: *mut GhosttyRenderState,
) -> GhosttyResult {
    if state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let raw = Box::into_raw(Box::new(RenderStateHandle {
        state: RenderState::new(),
        overscan_request: RenderOverscan::default(),
    }));
    // SAFETY: Caller guarantees `state` is writable.
    unsafe { *state = raw.cast::<GhosttyRenderStateImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttyRenderState`.
///
/// # Safety
/// `state` must be NULL or a live handle from `ghostty_render_state_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_free(state: GhosttyRenderState) {
    if state.is_null() {
        return;
    }
    // SAFETY: `state` was allocated by `Box::into_raw` in `ghostty_render_state_new`.
    let _ = unsafe { Box::from_raw(state.cast::<RenderStateHandle>()) };
}

/// Perform a complete render-state update from `terminal`.
///
/// # Safety
/// `state` and `terminal` must be live handles when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_update(
    state: GhosttyRenderState,
    terminal: GhosttyTerminal,
) -> GhosttyResult {
    if state.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `state` and `terminal` are live handles.
    let rs = unsafe { &mut *state.cast::<RenderStateHandle>() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let th = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    rs.apply_options();
    rs.state.update(&mut th.term);
    GHOSTTY_SUCCESS
}

/// Phase 1 of a two-phase update: snapshot state while holding `terminal`.
///
/// # Safety
/// `state` and `terminal` must be live handles when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_begin_update(
    state: GhosttyRenderState,
    terminal: GhosttyTerminal,
) -> GhosttyResult {
    if state.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `state` and `terminal` are live handles.
    let rs = unsafe { &mut *state.cast::<RenderStateHandle>() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let th = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    rs.apply_options();
    rs.state.begin_update(&mut th.term);
    GHOSTTY_SUCCESS
}

/// Phase 2 of a two-phase update: finalize deferred work without accessing `terminal`.
///
/// # Safety
/// `state` must be a live handle when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_end_update(
    state: GhosttyRenderState,
) -> GhosttyResult {
    if state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `state` is a live `RenderStateHandle`.
    let rs = unsafe { &mut *state.cast::<RenderStateHandle>() };
    rs.state.end_update();
    GHOSTTY_SUCCESS
}

/// Clear global and per-row dirty flags on `state`.
///
/// # Safety
/// `state` must be a live handle when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_clean(state: GhosttyRenderState) -> GhosttyResult {
    if state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `state` is a live `RenderStateHandle`.
    let rs = unsafe { &mut *state.cast::<RenderStateHandle>() };
    rs.state.clean();
    GHOSTTY_SUCCESS
}

/// Set an option on `state`.
///
/// # Safety
/// `state` must be a live handle; `value` must match `option`'s documented type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_set(
    state: GhosttyRenderState,
    option: GhosttyRenderStateOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_RENDER_STATE_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_OPT_DIRTY | GHOSTTY_RENDER_STATE_OPT_OVERSCAN => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `state` is a live `RenderStateHandle`.
    let rs = unsafe { &mut *state.cast::<RenderStateHandle>() };

    match option {
        GHOSTTY_RENDER_STATE_OPT_DIRTY => {
            if value.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: Caller passes `*const GhosttyRenderStateDirty`.
            let raw = unsafe { *value.cast::<GhosttyRenderStateDirty>() };
            let Some(d) = dirty_from_c(raw) else {
                return GHOSTTY_INVALID_VALUE;
            };
            rs.state.set_dirty(d);
        }
        GHOSTTY_RENDER_STATE_OPT_OVERSCAN => {
            if value.is_null() {
                rs.overscan_request = RenderOverscan::default();
            } else {
                // SAFETY: Caller passes `*const GhosttyRenderStateOverscan`.
                let raw = unsafe { *value.cast::<GhosttyRenderStateOverscan>() };
                rs.overscan_request = RenderOverscan {
                    above: raw.above,
                    below: raw.below,
                };
            }
        }
        _ => unreachable!(),
    }
    GHOSTTY_SUCCESS
}

/// Query a single data field on `state`.
///
/// # Safety
/// `state` and `out` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_get(
    state: GhosttyRenderState,
    data: GhosttyRenderStateData,
    out: *mut c_void,
) -> GhosttyResult {
    if state.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    match data {
        GHOSTTY_RENDER_STATE_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_DATA_COLS
        | GHOSTTY_RENDER_STATE_DATA_ROWS
        | GHOSTTY_RENDER_STATE_DATA_DIRTY
        | GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR
        | GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND
        | GHOSTTY_RENDER_STATE_DATA_COLOR_FOREGROUND
        | GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR
        | GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR_HAS_VALUE
        | GHOSTTY_RENDER_STATE_DATA_COLOR_PALETTE
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VISIBLE
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_BLINKING
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_PASSWORD_INPUT
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_HAS_VALUE
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_X
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_Y
        | GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_WIDE_TAIL
        | GHOSTTY_RENDER_STATE_DATA_CURSOR
        | GHOSTTY_RENDER_STATE_DATA_COLORS
        | GHOSTTY_RENDER_STATE_DATA_OVERSCAN
        | GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST
        | GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR
        | GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }

    let state_ptr = state.cast::<RenderStateHandle>();
    // SAFETY: Caller guarantees `state` is a live `RenderStateHandle`.
    let rs = unsafe { &*state_ptr };
    let st = &rs.state;

    // SAFETY: Caller guarantees `out` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_RENDER_STATE_DATA_COLS => *out.cast::<u16>() = st.cols(),
            GHOSTTY_RENDER_STATE_DATA_ROWS => *out.cast::<u16>() = st.rows(),
            GHOSTTY_RENDER_STATE_DATA_DIRTY => {
                *out.cast::<GhosttyRenderStateDirty>() = dirty_to_c(st.dirty());
            }
            GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR => {
                let it_ptr = *out.cast::<GhosttyRenderStateRowIterator>();
                if it_ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                }
                let it = &mut *it_ptr.cast::<RowIteratorHandle>();
                it.state = state_ptr;
                it.y = POSITION_NONE;
                it.viewport_y_base = st.viewport_y_base();
            }
            GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND => {
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(st.colors().background);
            }
            GHOSTTY_RENDER_STATE_DATA_COLOR_FOREGROUND => {
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(st.colors().foreground);
            }
            GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR => {
                let Some(c) = st.colors().cursor else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR_HAS_VALUE => {
                *out.cast::<bool>() = st.colors().cursor.is_some();
            }
            GHOSTTY_RENDER_STATE_DATA_COLOR_PALETTE => {
                let dst = &mut *out.cast::<[GhosttyColorRgb; 256]>();
                for (d, s) in dst.iter_mut().zip(st.colors().palette.iter()) {
                    *d = rgb_to_c(*s);
                }
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE => {
                *out.cast::<GhosttyCursorStyle>() = cursor_style_to_c(st.cursor().visual_style);
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VISIBLE => {
                *out.cast::<bool>() = st.cursor().visible;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_BLINKING => {
                *out.cast::<bool>() = st.cursor().blinking;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_PASSWORD_INPUT => {
                *out.cast::<bool>() = st.cursor().password_input;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_HAS_VALUE => {
                *out.cast::<bool>() = st.cursor().viewport.is_some();
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_X => {
                let Some(vp) = st.cursor().viewport else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u16>() = vp.x;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_Y => {
                let Some(vp) = st.cursor().viewport else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u16>() = vp.y;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_WIDE_TAIL => {
                let Some(vp) = st.cursor().viewport else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<bool>() = vp.wide_tail;
            }
            GHOSTTY_RENDER_STATE_DATA_CURSOR => {
                let cur_ptr = out.cast::<GhosttyRenderStateCursor>();
                let base_end = offset_of!(GhosttyRenderStateCursor, visual_style)
                    + size_of::<GhosttyCursorStyle>();
                let sz = ptr::read(ptr::addr_of!((*cur_ptr).size));
                if sz < base_end {
                    return GHOSTTY_INVALID_VALUE;
                }
                let c = st.cursor();
                ptr::write(
                    ptr::addr_of_mut!((*cur_ptr).viewport_has_value),
                    c.viewport.is_some(),
                );
                if let Some(vp) = c.viewport {
                    ptr::write(ptr::addr_of_mut!((*cur_ptr).viewport_x), vp.x);
                    ptr::write(ptr::addr_of_mut!((*cur_ptr).viewport_y), vp.y);
                    ptr::write(ptr::addr_of_mut!((*cur_ptr).wide_tail), vp.wide_tail);
                }
                ptr::write(ptr::addr_of_mut!((*cur_ptr).visible), c.visible);
                ptr::write(ptr::addr_of_mut!((*cur_ptr).blinking), c.blinking);
                ptr::write(
                    ptr::addr_of_mut!((*cur_ptr).password_input),
                    c.password_input,
                );
                ptr::write(
                    ptr::addr_of_mut!((*cur_ptr).visual_style),
                    cursor_style_to_c(c.visual_style),
                );
            }
            GHOSTTY_RENDER_STATE_DATA_COLORS => {
                let col_ptr = out.cast::<GhosttyRenderStateColors>();
                let base_end = offset_of!(GhosttyRenderStateColors, palette)
                    + size_of::<[GhosttyColorRgb; 256]>();
                let sz = ptr::read(ptr::addr_of!((*col_ptr).size));
                if sz < base_end {
                    return GHOSTTY_INVALID_VALUE;
                }
                let cols = st.colors();
                ptr::write(
                    ptr::addr_of_mut!((*col_ptr).background),
                    rgb_to_c(cols.background),
                );
                ptr::write(
                    ptr::addr_of_mut!((*col_ptr).foreground),
                    rgb_to_c(cols.foreground),
                );
                if let Some(c) = cols.cursor {
                    ptr::write(ptr::addr_of_mut!((*col_ptr).cursor), rgb_to_c(c));
                }
                ptr::write(
                    ptr::addr_of_mut!((*col_ptr).cursor_has_value),
                    cols.cursor.is_some(),
                );
                let pal_ptr = ptr::addr_of_mut!((*col_ptr).palette);
                for (i, rgb) in cols.palette.iter().enumerate() {
                    ptr::write((*pal_ptr).as_mut_ptr().add(i), rgb_to_c(*rgb));
                }
            }
            GHOSTTY_RENDER_STATE_DATA_OVERSCAN => {
                let o = st.overscan();
                *out.cast::<GhosttyRenderStateOverscan>() = GhosttyRenderStateOverscan {
                    above: o.above,
                    below: o.below,
                };
            }
            GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST => {
                let o = rs.overscan_request;
                *out.cast::<GhosttyRenderStateOverscan>() = GhosttyRenderStateOverscan {
                    above: o.above,
                    below: o.below,
                };
            }
            GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR => {
                let it_ptr = *out.cast::<GhosttyRenderStateImageIterator>();
                if it_ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                }
                // Kitty graphics is a v1 non-goal (`docs/EXCEPTIONS.md`), so iterator is empty.
                let _ = &mut *it_ptr.cast::<ImageIteratorHandle>();
            }
            GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION => {
                // Always 0 when Kitty graphics are disabled (matches Ghostty `render.zig:176`).
                *out.cast::<u64>() = 0;
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on `state`, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_get_multi(
    state: GhosttyRenderState,
    count: usize,
    keys: *const GhosttyRenderStateData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_render_state_get`.
        let rc = unsafe { ghostty_render_state_get(state, k, v) };
        if rc != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable.
                unsafe { *out_written = i };
            }
            return rc;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

// ---------------------------------------------------------------------------
// RowIterator
// ---------------------------------------------------------------------------

/// Allocate a new `GhosttyRenderStateRowIterator`.
///
/// # Safety
/// `out_iterator` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_new(
    _allocator: *const GhosttyAllocator,
    out_iterator: *mut GhosttyRenderStateRowIterator,
) -> GhosttyResult {
    if out_iterator.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let raw = Box::into_raw(Box::new(RowIteratorHandle {
        state: ptr::null_mut(),
        y: POSITION_NONE,
        viewport_y_base: 0,
    }));
    // SAFETY: Caller guarantees `out_iterator` is writable.
    unsafe { *out_iterator = raw.cast::<GhosttyRenderStateRowIteratorImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttyRenderStateRowIterator`.
///
/// # Safety
/// `iterator` must be NULL or a live handle from `ghostty_render_state_row_iterator_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_free(
    iterator: GhosttyRenderStateRowIterator,
) {
    if iterator.is_null() {
        return;
    }
    // SAFETY: `iterator` was allocated by `Box::into_raw`.
    let _ = unsafe { Box::from_raw(iterator.cast::<RowIteratorHandle>()) };
}

/// Advance `iterator` to the next captured row.
///
/// # Safety
/// `iterator` must be NULL or a live iterator populated from a live render state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_next(
    iterator: GhosttyRenderStateRowIterator,
) -> bool {
    if iterator.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `iterator` is a live `RowIteratorHandle`.
    let it = unsafe { &mut *iterator.cast::<RowIteratorHandle>() };
    if it.state.is_null() {
        return false;
    }
    // SAFETY: `it.state` is a live `RenderStateHandle` borrowed until the next update.
    let rs = unsafe { &*it.state };
    let next_y = it.y.wrapping_add(1);
    if next_y >= rs.state.row_data().len() {
        return false;
    }
    it.y = next_y;
    true
}

/// Advance `iterator` to the next dirty row, writing its 0-based index into `out_y`.
///
/// # Safety
/// `iterator` and `out_y` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_iterator_next_dirty(
    iterator: GhosttyRenderStateRowIterator,
    out_y: *mut u16,
) -> bool {
    if iterator.is_null() || out_y.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `iterator` is a live `RowIteratorHandle`.
    let it = unsafe { &mut *iterator.cast::<RowIteratorHandle>() };
    if it.state.is_null() {
        return false;
    }
    // SAFETY: `it.state` is a live `RenderStateHandle` borrowed until the next update.
    let rs = unsafe { &*it.state };
    let rows = rs.state.row_data();

    match rs.state.dirty() {
        RenderDirty::False => false,
        RenderDirty::Full => {
            let next_y = it.y.wrapping_add(1);
            if next_y >= rows.len() {
                return false;
            }
            it.y = next_y;
            // SAFETY: Caller guarantees `out_y` is writable.
            unsafe { *out_y = next_y as u16 };
            true
        }
        RenderDirty::Partial => {
            let mut next_y = it.y.wrapping_add(1);
            while next_y < rows.len() {
                if rows[next_y].dirty {
                    it.y = next_y;
                    // SAFETY: Caller guarantees `out_y` is writable.
                    unsafe { *out_y = next_y as u16 };
                    return true;
                }
                next_y += 1;
            }
            false
        }
    }
}

/// Query a data field on the current row of `iterator`.
///
/// # Safety
/// `iterator` and `out` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_get(
    iterator: GhosttyRenderStateRowIterator,
    data: GhosttyRenderStateRowData,
    out: *mut c_void,
) -> GhosttyResult {
    if iterator.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    match data {
        GHOSTTY_RENDER_STATE_ROW_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY
        | GHOSTTY_RENDER_STATE_ROW_DATA_RAW
        | GHOSTTY_RENDER_STATE_ROW_DATA_CELLS
        | GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION
        | GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW
        | GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y
        | GHOSTTY_RENDER_STATE_ROW_DATA_ID => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }

    // SAFETY: Caller guarantees `iterator` is a live `RowIteratorHandle`.
    let it = unsafe { &*iterator.cast::<RowIteratorHandle>() };
    if it.state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `it.state` points to a live `RenderStateHandle`.
    let rs = unsafe { &*it.state };
    let Some(row) = rs.state.row_data().get(it.y) else {
        return GHOSTTY_INVALID_VALUE;
    };

    // SAFETY: Caller guarantees `out` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY => *out.cast::<bool>() = row.dirty,
            GHOSTTY_RENDER_STATE_ROW_DATA_RAW => *out.cast::<GhosttyRow>() = row.raw.raw(),
            GHOSTTY_RENDER_STATE_ROW_DATA_CELLS => {
                let cells_ptr = *out.cast::<GhosttyRenderStateRowCells>();
                if cells_ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                }
                let cells = &mut *cells_ptr.cast::<RowCellsHandle>();
                cells.state = it.state.cast_const();
                cells.row_idx = it.y;
                cells.x = POSITION_NONE;
            }
            GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION => {
                let sel_ptr = out.cast::<GhosttyRenderStateRowSelection>();
                let base_end = offset_of!(GhosttyRenderStateRowSelection, end_x) + size_of::<u16>();
                let sz = ptr::read(ptr::addr_of!((*sel_ptr).size));
                if sz < base_end {
                    return GHOSTTY_INVALID_VALUE;
                }
                let Some((sx, ex)) = row.selection else {
                    return GHOSTTY_NO_VALUE;
                };
                ptr::write(ptr::addr_of_mut!((*sel_ptr).start_x), sx);
                ptr::write(ptr::addr_of_mut!((*sel_ptr).end_x), ex);
            }
            GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW => {
                // `PackedCell` is `#[repr(transparent)]` over `u64` (`GhosttyCell`).
                *out.cast::<GhosttyCellsView>() = GhosttyCellsView {
                    ptr: row.raws.as_ptr().cast::<GhosttyCell>(),
                    len: row.raws.len(),
                };
            }
            GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y => {
                *out.cast::<i32>() = it.viewport_y_base + it.y as i32;
            }
            GHOSTTY_RENDER_STATE_ROW_DATA_ID => {
                *out.cast::<GhosttyRenderStateRowId>() = GhosttyRenderStateRowId { bits: row.id };
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on the current row, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_get_multi(
    iterator: GhosttyRenderStateRowIterator,
    count: usize,
    keys: *const GhosttyRenderStateRowData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_render_state_row_get`.
        let rc = unsafe { ghostty_render_state_row_get(iterator, k, v) };
        if rc != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable.
                unsafe { *out_written = i };
            }
            return rc;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

/// Set an option (currently `dirty`) on the current row of `iterator`.
///
/// # Safety
/// `iterator` and `value` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_set(
    iterator: GhosttyRenderStateRowIterator,
    option: GhosttyRenderStateRowOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_RENDER_STATE_ROW_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if iterator.is_null() || value.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `iterator` is a live `RowIteratorHandle`.
    let it = unsafe { &mut *iterator.cast::<RowIteratorHandle>() };
    if it.state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `it.state` points to a live `RenderStateHandle`.
    let rs = unsafe { &mut *it.state };
    let Some(row) = rs.state.row_data_mut().get_mut(it.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller passes `*const bool` for `GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY`.
    row.dirty = unsafe { *value.cast::<bool>() };
    GHOSTTY_SUCCESS
}

// ---------------------------------------------------------------------------
// RowCells
// ---------------------------------------------------------------------------

/// Allocate a new `GhosttyRenderStateRowCells` iterator.
///
/// # Safety
/// `out_cells` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_new(
    _allocator: *const GhosttyAllocator,
    out_cells: *mut GhosttyRenderStateRowCells,
) -> GhosttyResult {
    if out_cells.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let raw = Box::into_raw(Box::new(RowCellsHandle {
        state: ptr::null(),
        row_idx: 0,
        x: POSITION_NONE,
    }));
    // SAFETY: Caller guarantees `out_cells` is writable.
    unsafe { *out_cells = raw.cast::<GhosttyRenderStateRowCellsImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttyRenderStateRowCells` iterator.
///
/// # Safety
/// `cells` must be NULL or a live handle from `ghostty_render_state_row_cells_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_free(cells: GhosttyRenderStateRowCells) {
    if cells.is_null() {
        return;
    }
    // SAFETY: `cells` was allocated by `Box::into_raw`.
    let _ = unsafe { Box::from_raw(cells.cast::<RowCellsHandle>()) };
}

/// Advance `cells` to the next column.
///
/// # Safety
/// `cells` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_next(
    cells: GhosttyRenderStateRowCells,
) -> bool {
    if cells.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `cells` is a live `RowCellsHandle`.
    let c = unsafe { &mut *cells.cast::<RowCellsHandle>() };
    if c.state.is_null() {
        return false;
    }
    // SAFETY: `c.state` points to a live `RenderStateHandle`.
    let rs = unsafe { &*c.state };
    let Some(row) = rs.state.row_data().get(c.row_idx) else {
        return false;
    };
    let next_x = c.x.wrapping_add(1);
    if next_x >= row.raws.len() {
        return false;
    }
    c.x = next_x;
    true
}

/// Position `cells` directly at column `x`.
///
/// # Safety
/// `cells` must be a live handle when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_select(
    cells: GhosttyRenderStateRowCells,
    x: u16,
) -> GhosttyResult {
    if cells.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `cells` is a live `RowCellsHandle`.
    let c = unsafe { &mut *cells.cast::<RowCellsHandle>() };
    if c.state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `c.state` points to a live `RenderStateHandle`.
    let rs = unsafe { &*c.state };
    let Some(row) = rs.state.row_data().get(c.row_idx) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if usize::from(x) >= row.raws.len() {
        return GHOSTTY_INVALID_VALUE;
    }
    c.x = usize::from(x);
    GHOSTTY_SUCCESS
}

/// Query a single data field on the current cell of `cells`.
///
/// # Safety
/// `cells` and `out` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_get(
    cells: GhosttyRenderStateRowCells,
    data: GhosttyRenderStateRowCellsData,
    out: *mut c_void,
) -> GhosttyResult {
    if cells.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    match data {
        GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING
        | GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8 => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }

    // SAFETY: Caller guarantees `cells` is a live `RowCellsHandle`.
    let c = unsafe { &*cells.cast::<RowCellsHandle>() };
    if c.state.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `c.state` points to a live `RenderStateHandle`.
    let rs = unsafe { &*c.state };
    let Some(row) = rs.state.row_data().get(c.row_idx) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(&cell) = row.raws.get(c.x) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let palette = &rs.state.colors().palette;

    // SAFETY: Caller guarantees `out` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW => {
                *out.cast::<GhosttyCell>() = cell.raw();
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE => {
                let st = if cell.style_id() != 0 {
                    row.styles[c.x]
                } else {
                    nd7term::grid::Style::default()
                };
                *out.cast::<GhosttyStyle>() = style_to_c(st);
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN => {
                let len = if !cell.has_text() {
                    0u32
                } else if cell.has_grapheme() {
                    (1 + row.graphemes[c.x].len()) as u32
                } else {
                    1u32
                };
                *out.cast::<u32>() = len;
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF => {
                let buf = &mut *out.cast::<GhosttyCodepointBuffer>();
                if !cell.has_text() {
                    buf.len = 0;
                    return GHOSTTY_SUCCESS;
                }
                let extra: &[u32] = if cell.has_grapheme() {
                    &row.graphemes[c.x]
                } else {
                    &[]
                };
                buf.len = 1 + extra.len();
                if buf.ptr.is_null() {
                    return GHOSTTY_OUT_OF_SPACE;
                }
                let n = buf.cap.min(buf.len);
                if n > 0 {
                    *buf.ptr = cell.cp();
                    for (i, &cp) in extra.iter().take(n - 1).enumerate() {
                        *buf.ptr.add(1 + i) = cp;
                    }
                }
                if buf.len > buf.cap {
                    return GHOSTTY_OUT_OF_SPACE;
                }
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR => {
                let Some(rgb) = row.cell_bg_rgb(c.x, palette) else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(rgb);
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR => {
                let Some(rgb) = row.cell_fg_rgb(c.x, palette) else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(rgb);
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED => {
                let selected = match row.selection {
                    Some((sx, ex)) => c.x >= usize::from(sx) && c.x <= usize::from(ex),
                    None => false,
                };
                *out.cast::<bool>() = selected;
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING => {
                *out.cast::<bool>() = cell.style_id() != 0;
            }
            GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8 => {
                let buf = &mut *out.cast::<GhosttyBuffer>();
                let extra: &[u32] = if cell.has_grapheme() {
                    &row.graphemes[c.x]
                } else {
                    &[]
                };
                return write_cell_graphemes_utf8(cell, extra, buf);
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Encode `cell` + `extra` suffix codepoints into `out` (`GhosttyBuffer`), matching Ghostty `render.zig`.
///
/// # Safety
/// If `out.ptr` is non-null, it must be writable for `out.cap` bytes.
unsafe fn write_cell_graphemes_utf8(
    cell: PackedCell,
    extra: &[u32],
    out: &mut GhosttyBuffer,
) -> GhosttyResult {
    if !cell.has_text() {
        out.len = 0;
        return GHOSTTY_SUCCESS;
    }
    let Some(first) = char::from_u32(cell.cp()) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let mut needed = first.len_utf8();
    for &cp in extra {
        let Some(ch) = char::from_u32(cp) else {
            return GHOSTTY_INVALID_VALUE;
        };
        needed += ch.len_utf8();
    }
    out.len = needed;
    if out.ptr.is_null() || out.cap < needed {
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `out.ptr` is writable for `out.cap >= needed` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(out.ptr, out.cap) };
    let mut pos = first.encode_utf8(&mut dst[..]).len();
    for &cp in extra {
        let Some(ch) = char::from_u32(cp) else {
            return GHOSTTY_INVALID_VALUE;
        };
        pos += ch.encode_utf8(&mut dst[pos..]).len();
    }
    out.len = pos;
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on the current cell, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_row_cells_get_multi(
    cells: GhosttyRenderStateRowCells,
    count: usize,
    keys: *const GhosttyRenderStateRowCellsData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_render_state_row_cells_get`.
        let rc = unsafe { ghostty_render_state_row_cells_get(cells, k, v) };
        if rc != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable.
                unsafe { *out_written = i };
            }
            return rc;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

// ---------------------------------------------------------------------------
// ImageIterator (empty when Kitty graphics are disabled, matching Ghostty)
// ---------------------------------------------------------------------------

/// Allocate a new `GhosttyRenderStateImageIterator`.
///
/// # Safety
/// `out_iterator` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_iterator_new(
    _allocator: *const GhosttyAllocator,
    out_iterator: *mut GhosttyRenderStateImageIterator,
) -> GhosttyResult {
    if out_iterator.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let raw = Box::into_raw(Box::new(ImageIteratorHandle { _unused: 0 }));
    // SAFETY: Caller guarantees `out_iterator` is writable.
    unsafe { *out_iterator = raw.cast::<GhosttyRenderStateImageIteratorImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttyRenderStateImageIterator`.
///
/// # Safety
/// `iterator` must be NULL or a live handle from `ghostty_render_state_image_iterator_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_iterator_free(
    iterator: GhosttyRenderStateImageIterator,
) {
    if iterator.is_null() {
        return;
    }
    // SAFETY: `iterator` was allocated by `Box::into_raw`.
    let _ = unsafe { Box::from_raw(iterator.cast::<ImageIteratorHandle>()) };
}

/// Advance `iterator` to the next image placement (always false with Kitty graphics disabled).
///
/// # Safety
/// `iterator` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_iterator_next(
    _iterator: GhosttyRenderStateImageIterator,
) -> bool {
    false
}

/// Query a data field on the current image placement.
///
/// # Safety
/// `iterator` and `out` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_get(
    iterator: GhosttyRenderStateImageIterator,
    data: GhosttyRenderStateImageData,
    out: *mut c_void,
) -> GhosttyResult {
    match data {
        GHOSTTY_RENDER_STATE_IMAGE_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_Z
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_Y
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_X
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_Y
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_WIDTH
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID
        | GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_KIND => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if iterator.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // No current placement exists because `next()` always returns false without Kitty graphics.
    GHOSTTY_INVALID_VALUE
}

/// Query multiple data fields on the current image placement.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_render_state_image_get_multi(
    iterator: GhosttyRenderStateImageIterator,
    count: usize,
    keys: *const GhosttyRenderStateImageData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_render_state_image_get`.
        let rc = unsafe { ghostty_render_state_image_get(iterator, k, v) };
        if rc != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable.
                unsafe { *out_written = i };
            }
            return rc;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}
