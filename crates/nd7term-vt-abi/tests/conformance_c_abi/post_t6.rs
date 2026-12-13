//! Post-T6 C ABI conformance tests (render state, search, selection gesture,
//! and snapshot) translated from Ghostty's
//! `src/terminal/c/{render,search,selection_gesture,snapshot}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::{c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use std::collections::BTreeMap;

use nd7term_vt_abi::types::*;

use crate::ffi;
use crate::ratchet::Case;

const DEFAULT_MAX_CONTINUATION_BYTES: usize = 65 * 1024 * 1024;
const ROW_SELECTION_BASE_END: usize =
    offset_of!(GhosttyRenderStateRowSelection, end_x) + size_of::<u16>();
const CURSOR_BASE_END: usize =
    offset_of!(GhosttyRenderStateCursor, visual_style) + size_of::<GhosttyCursorStyle>();
const COLORS_BASE_END: usize =
    offset_of!(GhosttyRenderStateColors, palette) + size_of::<[GhosttyColorRgb; 256]>();

// ---------------------------------------------------------------------------
// RAII handle guards (guarantee cleanup even on assertion panics)
// ---------------------------------------------------------------------------

struct TermGuard(GhosttyTerminal);
impl TermGuard {
    fn new(cols: u16, rows: u16) -> Self {
        let mut term: GhosttyTerminal = ptr::null_mut();
        // SAFETY: `term` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut term, cols, rows) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(term)
    }

    fn from_raw(term: GhosttyTerminal) -> Self {
        Self(term)
    }

    fn get(&self) -> GhosttyTerminal {
        self.0
    }

    fn take(&mut self) -> GhosttyTerminal {
        let h = self.0;
        self.0 = ptr::null_mut();
        h
    }
}
impl Drop for TermGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live terminal handle owned by this guard.
            unsafe { ffi::ghostty_terminal_free(self.0) };
        }
    }
}

struct RenderStateGuard(GhosttyRenderState);
impl RenderStateGuard {
    fn new() -> Self {
        let mut state: GhosttyRenderState = ptr::null_mut();
        // SAFETY: `state` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_render_state_new(ptr::null(), &mut state) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(state)
    }

    fn get(&self) -> GhosttyRenderState {
        self.0
    }
}
impl Drop for RenderStateGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live render state handle owned by this guard.
            unsafe { ffi::ghostty_render_state_free(self.0) };
        }
    }
}

struct RowIterGuard(GhosttyRenderStateRowIterator);
impl RowIterGuard {
    fn new() -> Self {
        let mut iter: GhosttyRenderStateRowIterator = ptr::null_mut();
        // SAFETY: `iter` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_render_state_row_iterator_new(ptr::null(), &mut iter) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(iter)
    }

    fn get(&self) -> GhosttyRenderStateRowIterator {
        self.0
    }

    fn as_mut_ptr(&mut self) -> *mut GhosttyRenderStateRowIterator {
        &mut self.0
    }
}
impl Drop for RowIterGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live row iterator handle owned by this guard.
            unsafe { ffi::ghostty_render_state_row_iterator_free(self.0) };
        }
    }
}

struct RowCellsGuard(GhosttyRenderStateRowCells);
impl RowCellsGuard {
    fn new() -> Self {
        let mut cells: GhosttyRenderStateRowCells = ptr::null_mut();
        // SAFETY: `cells` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_render_state_row_cells_new(ptr::null(), &mut cells) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(cells)
    }

    fn get(&self) -> GhosttyRenderStateRowCells {
        self.0
    }

    fn as_mut_ptr(&mut self) -> *mut GhosttyRenderStateRowCells {
        &mut self.0
    }
}
impl Drop for RowCellsGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live row cells handle owned by this guard.
            unsafe { ffi::ghostty_render_state_row_cells_free(self.0) };
        }
    }
}

struct ImageIterGuard(GhosttyRenderStateImageIterator);
impl ImageIterGuard {
    fn new() -> Self {
        let mut iter: GhosttyRenderStateImageIterator = ptr::null_mut();
        // SAFETY: `iter` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_render_state_image_iterator_new(ptr::null(), &mut iter) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(iter)
    }

    fn get(&self) -> GhosttyRenderStateImageIterator {
        self.0
    }

    fn as_mut_ptr(&mut self) -> *mut GhosttyRenderStateImageIterator {
        &mut self.0
    }
}
impl Drop for ImageIterGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live image iterator handle owned by this guard.
            unsafe { ffi::ghostty_render_state_image_iterator_free(self.0) };
        }
    }
}

struct SearchGuard(GhosttySearch);
impl SearchGuard {
    fn new(term: GhosttyTerminal) -> Self {
        let mut search: GhosttySearch = ptr::null_mut();
        // SAFETY: `search` is valid writable handle storage and `term` is a live terminal.
        let rc = unsafe { ffi::ghostty_search_new(ptr::null(), &mut search, term) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(search)
    }

    fn with_needle(term: GhosttyTerminal, needle: &str) -> Self {
        let guard = Self::new(term);
        let s = ghostty_str(needle);
        // SAFETY: `guard.0` is live and `s` points to valid UTF-8 bytes for the call.
        let rc = unsafe {
            ffi::ghostty_search_set(guard.0, GHOSTTY_SEARCH_OPT_NEEDLE, (&raw const s).cast())
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        guard
    }

    fn get(&self) -> GhosttySearch {
        self.0
    }

    fn take(&mut self) -> GhosttySearch {
        let h = self.0;
        self.0 = ptr::null_mut();
        h
    }
}
impl Drop for SearchGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live search handle owned by this guard.
            unsafe { ffi::ghostty_search_free(self.0) };
        }
    }
}

struct GestureGuard(GhosttySelectionGesture, GhosttyTerminal);
impl GestureGuard {
    fn new(term: GhosttyTerminal) -> Self {
        let mut gesture: GhosttySelectionGesture = ptr::null_mut();
        // SAFETY: `gesture` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_selection_gesture_new(ptr::null(), &mut gesture) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(gesture, term)
    }

    fn get(&self) -> GhosttySelectionGesture {
        self.0
    }
}
impl Drop for GestureGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live gesture and terminal handles owned for this scope.
            unsafe { ffi::ghostty_selection_gesture_free(self.0, self.1) };
        }
    }
}

struct GestureEventGuard(GhosttySelectionGestureEvent);
impl GestureEventGuard {
    fn new(ty: GhosttySelectionGestureEventType) -> Self {
        let mut event: GhosttySelectionGestureEvent = ptr::null_mut();
        // SAFETY: `event` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_selection_gesture_event_new(ptr::null(), &mut event, ty) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(event)
    }

    fn get(&self) -> GhosttySelectionGestureEvent {
        self.0
    }
}
impl Drop for GestureEventGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live gesture event handle owned by this guard.
            unsafe { ffi::ghostty_selection_gesture_event_free(self.0) };
        }
    }
}

struct DecoderGuard(GhosttySnapshotDecoder);
impl DecoderGuard {
    fn new_buf(data: &[u8]) -> Self {
        let mut decoder: GhosttySnapshotDecoder = ptr::null_mut();
        let ptr_val = if data.is_empty() {
            ptr::null()
        } else {
            data.as_ptr()
        };
        // SAFETY: `decoder` is valid writable storage and `data` is readable for `data.len()`.
        let rc = unsafe {
            ffi::ghostty_snapshot_decoder_new_buf(ptr::null(), &mut decoder, ptr_val, data.len())
        };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(decoder)
    }

    fn new_reader(reader: GhosttyReader) -> Self {
        let mut decoder: GhosttySnapshotDecoder = ptr::null_mut();
        // SAFETY: `decoder` is valid writable storage and `reader` holds valid callback pointers.
        let rc = unsafe { ffi::ghostty_snapshot_decoder_new(ptr::null(), &mut decoder, reader) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        Self(decoder)
    }

    fn get(&self) -> GhosttySnapshotDecoder {
        self.0
    }

    fn free_now(&mut self) {
        if !self.0.is_null() {
            let h = self.0;
            self.0 = ptr::null_mut();
            // SAFETY: Valid live snapshot decoder handle owned by this guard.
            unsafe { ffi::ghostty_snapshot_decoder_free(h) };
        }
    }
}
impl Drop for DecoderGuard {
    fn drop(&mut self) {
        self.free_now();
    }
}

struct AllocBufGuard {
    ptr: *mut u8,
    len: usize,
}
impl AllocBufGuard {
    fn as_slice(&self) -> &[u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            // SAFETY: Library allocated `self.len` readable bytes at `self.ptr`.
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}
impl Drop for AllocBufGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: Buffer was allocated by the library's default allocator.
            unsafe { ffi::ghostty_free(ptr::null(), self.ptr, self.len) };
        }
    }
}

struct FormatterGuard(GhosttyFormatter);
impl Drop for FormatterGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live formatter handle owned by this guard.
            unsafe { ffi::ghostty_formatter_free(self.0) };
        }
    }
}

struct KittyPlacementIterGuard(GhosttyKittyGraphicsPlacementIterator);
impl Drop for KittyPlacementIterGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid live placement iterator handle owned by this guard.
            unsafe { ffi::ghostty_kitty_graphics_placement_iterator_free(self.0) };
        }
    }
}

// ---------------------------------------------------------------------------
// Shared test helpers
// ---------------------------------------------------------------------------

fn active_pt(x: u16, y: u32) -> GhosttyPoint {
    GhosttyPoint {
        tag: GHOSTTY_POINT_TAG_ACTIVE,
        value: GhosttyPointValue {
            coordinate: GhosttyPointCoordinate { x, y },
        },
    }
}

fn empty_ref() -> GhosttyGridRef {
    GhosttyGridRef {
        node: ptr::null_mut(),
        x: 0,
        y: 0,
    }
}

fn empty_selection() -> GhosttySelection {
    GhosttySelection {
        start: empty_ref(),
        end: empty_ref(),
        rectangle: false,
    }
}

fn ghostty_str(s: &str) -> GhosttyString {
    GhosttyString {
        ptr: s.as_ptr(),
        len: s.len(),
    }
}

fn vt_write(term: GhosttyTerminal, data: &[u8]) {
    // SAFETY: `term` is live and `data` is readable for `data.len()` bytes.
    unsafe { ffi::ghostty_terminal_vt_write(term, data.as_ptr(), data.len()) };
}

fn scroll_viewport_delta(term: GhosttyTerminal, delta: isize) {
    let behavior = GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA,
        value: GhosttyTerminalScrollViewportValue { delta },
    };
    // SAFETY: `term` is live.
    let rc = unsafe { ffi::ghostty_terminal_scroll_viewport(term, behavior) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn scroll_viewport_top(term: GhosttyTerminal) {
    let behavior = GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP,
        value: GhosttyTerminalScrollViewportValue { _padding: [0; 2] },
    };
    // SAFETY: `term` is live.
    let rc = unsafe { ffi::ghostty_terminal_scroll_viewport(term, behavior) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn rgb_eq(a: GhosttyColorRgb, b: GhosttyColorRgb) -> bool {
    a.r == b.r && a.g == b.g && a.b == b.b
}

fn overscan_eq(a: GhosttyRenderStateOverscan, b: GhosttyRenderStateOverscan) -> bool {
    a.above == b.above && a.below == b.below
}

fn test_terminal_with_lines(cols: u16, rows: u16, lines: usize) -> TermGuard {
    let term = TermGuard::new(cols, rows);
    for i in 0..lines {
        let line = if i == 0 {
            format!("line {i}")
        } else {
            format!("\r\nline {i}")
        };
        vt_write(term.get(), line.as_bytes());
    }
    term
}

#[derive(Clone, Copy)]
struct TestRowEntry {
    id: GhosttyRenderStateRowId,
    viewport_y: i32,
}

fn test_collect_rows(state: GhosttyRenderState) -> Vec<TestRowEntry> {
    let mut it = RowIterGuard::new();
    // SAFETY: `state` and `it` are valid live handles.
    let rc = unsafe {
        ffi::ghostty_render_state_get(
            state,
            GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
            it.as_mut_ptr().cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    let mut list = Vec::new();
    // SAFETY: `it` is initialized from `state` and valid for iteration.
    while unsafe { ffi::ghostty_render_state_row_iterator_next(it.get()) } {
        let mut id = GhosttyRenderStateRowId { bits: [0, 0] };
        let mut viewport_y: i32 = 0;
        // SAFETY: Iterator is positioned on a row; output pointers match the key types.
        unsafe {
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_ID,
                    (&raw mut id).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                    (&raw mut viewport_y).cast(),
                ),
                GHOSTTY_SUCCESS
            );
        }
        list.push(TestRowEntry { id, viewport_y });
    }
    list
}

fn test_kitty_image_terminal(cols: u16, rows: u16) -> TermGuard {
    let term = TermGuard::new(cols, rows);
    // SAFETY: `term` is live.
    let rc = unsafe { ffi::ghostty_terminal_resize(term.get(), cols, rows, 10, 10) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    vt_write(term.get(), b"\x1b_Ga=t,t=d,f=24,i=1,s=1,v=1,q=2;AAAA\x1b\\");
    term
}

fn test_enable_continuation(term: GhosttyTerminal) {
    let limit: usize = 4096;
    // SAFETY: `term` is live and `limit` is valid for the option call.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            term,
            GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
            (&raw const limit).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn snapshot_encode_alloc(term: GhosttyTerminal) -> AllocBufGuard {
    let mut ptr_val: *mut u8 = ptr::null_mut();
    let mut len: usize = 0;
    // SAFETY: `term` is live and output pointers are valid writable storage.
    let rc =
        unsafe { ffi::ghostty_snapshot_encode_alloc(term, ptr::null(), &mut ptr_val, &mut len) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    AllocBufGuard { ptr: ptr_val, len }
}

fn terminal_plain_text(term: GhosttyTerminal) -> String {
    let mut fmt_raw: GhosttyFormatter = ptr::null_mut();
    // SAFETY: `term` is live and `fmt_raw` is valid writable storage.
    let rc = unsafe { ffi::ghostty_formatter_terminal_new(ptr::null(), &mut fmt_raw, term) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let fmt = FormatterGuard(fmt_raw);

    let mut ptr_val: *mut u8 = ptr::null_mut();
    let mut len: usize = 0;
    // SAFETY: `fmt.0` is live and output pointers are valid writable storage.
    let rc =
        unsafe { ffi::ghostty_formatter_format_alloc(fmt.0, ptr::null(), &mut ptr_val, &mut len) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let buf = AllocBufGuard { ptr: ptr_val, len };
    String::from_utf8(buf.as_slice().to_vec()).expect("valid utf8 from plain formatter")
}

// ---------------------------------------------------------------------------
// render.zig (63 tests)
// ---------------------------------------------------------------------------

fn render_new_free() {
    let mut state: GhosttyRenderState = ptr::null_mut();
    // SAFETY: `state` is valid writable storage.
    let rc = unsafe { ffi::ghostty_render_state_new(ptr::null(), &mut state) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(!state.is_null());
    // SAFETY: `state` was allocated by `ghostty_render_state_new`.
    unsafe { ffi::ghostty_render_state_free(state) };
}

fn render_free_null() {
    // SAFETY: Freeing a NULL render state is a documented no-op.
    unsafe { ffi::ghostty_render_state_free(ptr::null_mut()) };
}

fn render_update_invalid_value() {
    let state = RenderStateGuard::new();
    // SAFETY: Testing NULL argument rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(ptr::null_mut(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_begin_end_update_invalid_value() {
    let state = RenderStateGuard::new();
    // SAFETY: Testing NULL argument rejection and unmatched `end_update`.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_begin_update(ptr::null_mut(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_begin_update(state.get(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_end_update(ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_end_update(state.get()),
            GHOSTTY_SUCCESS
        );
    }
}

fn render_begin_end_update() {
    let term = TermGuard::new(10, 3);
    vt_write(term.get(), b"\x1b[1mAB");

    let state = RenderStateGuard::new();
    // SAFETY: Both `state` and `term` are valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_begin_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_end_update(state.get()),
            GHOSTTY_SUCCESS
        );
    }

    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();
    // SAFETY: Valid live handles and matching output pointer types.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        for x in 0..2u16 {
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), x),
                GHOSTTY_SUCCESS
            );
            let mut style = core::mem::zeroed::<GhosttyStyle>();
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE,
                    (&raw mut style).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_ne!(style.flags & GHOSTTY_STYLE_FLAG_BOLD, 0);
        }
    }
}

fn render_get_invalid_value() {
    let mut cols: u16 = 0;
    // SAFETY: Testing NULL state rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_get(
            ptr::null_mut(),
            GHOSTTY_RENDER_STATE_DATA_COLS,
            (&raw mut cols).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let state = RenderStateGuard::new();
    // SAFETY: Testing NULL output pointer rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_get(state.get(), GHOSTTY_RENDER_STATE_DATA_COLS, ptr::null_mut())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_get_invalid_data() {
    let state = RenderStateGuard::new();
    // SAFETY: Testing invalid data key rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_get(
            state.get(),
            GHOSTTY_RENDER_STATE_DATA_INVALID,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_aggregate_get_invalid_value() {
    let state = RenderStateGuard::new();
    // SAFETY: Zeroed C structs are valid; testing NULL and undersized struct rejection.
    unsafe {
        let mut colors = core::mem::zeroed::<GhosttyRenderStateColors>();
        colors.size = size_of::<GhosttyRenderStateColors>();

        assert_eq!(
            ffi::ghostty_render_state_get(
                ptr::null_mut(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut colors).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                ptr::null_mut(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        colors.size = COLORS_BASE_END - 1;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut colors).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        let mut cursor = core::mem::zeroed::<GhosttyRenderStateCursor>();
        cursor.size = size_of::<GhosttyRenderStateCursor>();

        assert_eq!(
            ffi::ghostty_render_state_get(
                ptr::null_mut(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                ptr::null_mut(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        cursor.size = CURSOR_BASE_END - 1;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_get_set_dirty_invalid_value() {
    let mut dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
    let dirty_full = GHOSTTY_RENDER_STATE_DIRTY_FULL;
    // SAFETY: Testing NULL state rejection on dirty get/set.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_get(
                ptr::null_mut(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_set(
                ptr::null_mut(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const dirty_full).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_get_set_dirty() {
    let state = RenderStateGuard::new();
    let mut dirty = GHOSTTY_RENDER_STATE_DIRTY_FULL;
    // SAFETY: `state` is live and pointers match `GhosttyRenderStateDirty`.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FALSE);

        let dirty_partial = GHOSTTY_RENDER_STATE_DIRTY_PARTIAL;
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const dirty_partial).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_PARTIAL);

        let dirty_full = GHOSTTY_RENDER_STATE_DIRTY_FULL;
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const dirty_full).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FULL);
    }
}

fn render_clean() {
    let term = TermGuard::new(10, 3);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles and matching output pointers.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_clean(ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        let mut dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FULL);

        assert_eq!(
            ffi::ghostty_render_state_clean(state.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FALSE);

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        while ffi::ghostty_render_state_row_iterator_next(it.get()) {
            let mut row_dirty = true;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                    (&raw mut row_dirty).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(!row_dirty);
        }

        // Cleaning is idempotent, and an unchanged update remains clean.
        assert_eq!(
            ffi::ghostty_render_state_clean(state.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FALSE);

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        while ffi::ghostty_render_state_row_iterator_next(it.get()) {
            let mut row_dirty = true;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                    (&raw mut row_dirty).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(!row_dirty);
        }
    }
}

fn render_set_null_value() {
    let state = RenderStateGuard::new();
    // SAFETY: Testing NULL value rejection for `OPT_DIRTY`.
    let rc = unsafe {
        ffi::ghostty_render_state_set(state.get(), GHOSTTY_RENDER_STATE_OPT_DIRTY, ptr::null())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_iterator_get_invalid_value() {
    let mut it = RowIterGuard::new();
    // SAFETY: Testing NULL state rejection when fetching row iterator.
    let rc = unsafe {
        ffi::ghostty_render_state_get(
            ptr::null_mut(),
            GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
            it.as_mut_ptr().cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_iterator_new_free() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert!(!it.get().is_null());
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut dirty = false;
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        let mut count = 0usize;
        while ffi::ghostty_render_state_row_iterator_next(it.get()) {
            count += 1;
        }
        assert_eq!(count, 24);
    }
}

fn render_row_iterator_free_null() {
    // SAFETY: Freeing a NULL row iterator is a documented no-op.
    unsafe { ffi::ghostty_render_state_row_iterator_free(ptr::null_mut()) };
}

fn render_row_iterator_next_null() {
    // SAFETY: Calling `next` on NULL returns false.
    let has_next = unsafe { ffi::ghostty_render_state_row_iterator_next(ptr::null_mut()) };
    assert!(!has_next);
}

fn render_row_get_null() {
    let mut dirty = false;
    // SAFETY: Testing NULL iterator rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_row_get(
            ptr::null_mut(),
            GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
            (&raw mut dirty).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_get_invalid_data() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_INVALID,
                ptr::null_mut(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_row_set_null() {
    let dirty = false;
    // SAFETY: Testing NULL iterator rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_row_set(
            ptr::null_mut(),
            GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY,
            (&raw const dirty).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_set_before_iteration() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let dirty = false;

    // SAFETY: Valid live handles; testing row_set before advancing iterator.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_set(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY,
                (&raw const dirty).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_row_get_before_iteration() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut dirty = false;

    // SAFETY: Valid live handles; testing row_get before advancing iterator.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_row_get_set_dirty() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut it2 = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        vt_write(term.get(), b"hello");
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        let mut dirty = false;
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(dirty);

        let dirty_false = false;
        assert_eq!(
            ffi::ghostty_render_state_row_set(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY,
                (&raw const dirty_false).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it2.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it2.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it2.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                (&raw mut dirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!dirty);
    }
}

fn render_row_get_selection() {
    let term = TermGuard::new(10, 3);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles and grid refs.
    unsafe {
        let mut start = empty_ref();
        let mut end = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(2, 1), &mut start),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(4, 1), &mut end),
            GHOSTTY_SUCCESS
        );
        let term_sel = GhosttySelection {
            start,
            end,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.get(),
                GHOSTTY_TERMINAL_OPT_SELECTION,
                (&raw const term_sel).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut sel = GhosttyRenderStateRowSelection {
            size: size_of::<GhosttyRenderStateRowSelection>(),
            start_x: 0,
            end_x: 0,
        };
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut sel).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        sel = GhosttyRenderStateRowSelection {
            size: size_of::<GhosttyRenderStateRowSelection>(),
            start_x: 0,
            end_x: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut sel).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sel.start_x, 2);
        assert_eq!(sel.end_x, 4);

        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        sel = GhosttyRenderStateRowSelection {
            size: size_of::<GhosttyRenderStateRowSelection>(),
            start_x: 0,
            end_x: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut sel).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        // Size rule on the selected row.
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));

        sel = GhosttyRenderStateRowSelection {
            size: ROW_SELECTION_BASE_END - 1,
            start_x: 9,
            end_x: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut sel).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(sel.start_x, 9);

        sel = GhosttyRenderStateRowSelection {
            size: ROW_SELECTION_BASE_END,
            start_x: 0,
            end_x: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut sel).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sel.start_x, 2);
        assert_eq!(sel.end_x, 4);

        #[repr(C)]
        struct Larger {
            sel: GhosttyRenderStateRowSelection,
            extra: [u8; 8],
        }
        let mut large = Larger {
            sel: GhosttyRenderStateRowSelection {
                size: size_of::<Larger>(),
                start_x: 0,
                end_x: 0,
            },
            extra: [0xaa; 8],
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION,
                (&raw mut large.sel).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(large.sel.size, size_of::<Larger>());
        assert_eq!(large.sel.start_x, 2);
        assert_eq!(large.sel.end_x, 4);
        assert_eq!(large.extra, [0xaa; 8]);
    }
}

fn render_row_get_cells_raw() {
    let term = TermGuard::new(10, 3);
    vt_write(term.get(), b"AB");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut view = GhosttyCellsView {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW,
                (&raw mut view).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW,
                (&raw mut view).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(view.len, 10);
        assert!(!view.ptr.is_null());

        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let raw_slice = core::slice::from_raw_parts(view.ptr, view.len);
        for (x, &expected_raw) in raw_slice.iter().enumerate() {
            let mut raw: GhosttyCell = 0;
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), x as u16),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW,
                    (&raw mut raw).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(raw, expected_raw);
        }

        let mut cp0: u32 = 0;
        let mut cp1: u32 = 0;
        assert_eq!(
            ffi::ghostty_cell_get(
                raw_slice[0],
                GHOSTTY_CELL_DATA_CODEPOINT,
                (&raw mut cp0).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_cell_get(
                raw_slice[1],
                GHOSTTY_CELL_DATA_CODEPOINT,
                (&raw mut cp1).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(cp0, u32::from(b'A'));
        assert_eq!(cp1, u32::from(b'B'));
    }
}

fn render_row_cells_get_selected() {
    let term = TermGuard::new(10, 3);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        let mut start = empty_ref();
        let mut end = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(2, 1), &mut start),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(4, 1), &mut end),
            GHOSTTY_SUCCESS
        );
        let term_sel = GhosttySelection {
            start,
            end,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                term.get(),
                GHOSTTY_TERMINAL_OPT_SELECTION,
                (&raw const term_sel).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut selected = true;
        assert_eq!(
            ffi::ghostty_render_state_row_cells_select(cells.get(), 0),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED,
                (&raw mut selected).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!selected);

        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        for (x, expected) in [(1u16, false), (2, true), (4, true), (5, false)] {
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), x),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED,
                    (&raw mut selected).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(selected, expected);
        }

        assert_eq!(
            ffi::ghostty_render_state_row_cells_select(cells.get(), 3),
            GHOSTTY_SUCCESS
        );
        selected = false;
        let mut written: usize = 0;
        let keys = [GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED];
        let mut values: [*mut c_void; 1] = [(&raw mut selected).cast()];
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get_multi(
                cells.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert!(selected);
    }
}

fn render_row_cells_get_has_styling() {
    let term = TermGuard::new(10, 3);
    vt_write(term.get(), b"A\x1b[31mB");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut has_styling = true;
        assert_eq!(
            ffi::ghostty_render_state_row_cells_select(cells.get(), 0),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING,
                (&raw mut has_styling).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!has_styling);

        assert_eq!(
            ffi::ghostty_render_state_row_cells_select(cells.get(), 1),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING,
                (&raw mut has_styling).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(has_styling);

        has_styling = false;
        let mut written: usize = 0;
        let keys = [GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING];
        let mut values: [*mut c_void; 1] = [(&raw mut has_styling).cast()];
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get_multi(
                cells.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert!(has_styling);
    }
}

fn render_row_cells_get_graphemes_utf8() {
    let cases = [
        ("e\u{0301}", "e\u{0301}"),
        ("\x1b[?2027h\u{1F1FA}\u{1F1F8}", "\u{1F1FA}\u{1F1F8}"),
        (
            "\x1b[?2027h\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        ),
    ];

    for (input, expected) in cases {
        let term = TermGuard::new(10, 3);
        vt_write(term.get(), input.as_bytes());
        let state = RenderStateGuard::new();
        let mut it = RowIterGuard::new();
        let mut cells = RowCellsGuard::new();

        // SAFETY: Valid live handles and buffers.
        unsafe {
            assert_eq!(
                ffi::ghostty_render_state_update(state.get(), term.get()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_get(
                    state.get(),
                    GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                    it.as_mut_ptr().cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                    cells.as_mut_ptr().cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), 0),
                GHOSTTY_SUCCESS
            );

            let mut text = GhosttyBuffer {
                ptr: ptr::null_mut(),
                cap: 0,
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8,
                    (&raw mut text).cast(),
                ),
                GHOSTTY_OUT_OF_SPACE
            );
            assert_eq!(text.len, expected.len());

            let mut small = [b'x'; 32];
            let small_cap = expected.len() - 1;
            text = GhosttyBuffer {
                ptr: small.as_mut_ptr(),
                cap: small_cap,
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8,
                    (&raw mut text).cast(),
                ),
                GHOSTTY_OUT_OF_SPACE
            );
            assert_eq!(text.len, expected.len());
            assert_eq!(small, [b'x'; 32]);

            let mut buf = [0u8; 32];
            text = GhosttyBuffer {
                ptr: buf.as_mut_ptr(),
                cap: expected.len(),
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8,
                    (&raw mut text).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(text.len, expected.len());
            assert_eq!(&buf[..text.len], expected.as_bytes());
        }
    }

    let term = TermGuard::new(10, 3);
    vt_write(term.get(), "e\u{0301}".as_bytes());
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles and stack buffer.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_cells_select(cells.get(), 1),
            GHOSTTY_SUCCESS
        );
        let mut buf = [0u8; 8];
        let mut text = GhosttyBuffer {
            ptr: buf.as_mut_ptr(),
            cap: buf.len(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8,
                (&raw mut text).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(text.len, 0);
    }
}

fn render_row_cells_get_graphemes_buf() {
    let cases: [(&str, &[u32]); 3] = [
        ("A", &[u32::from(b'A')]),
        ("e\u{0301}", &[u32::from(b'e'), 0x0301]),
        (
            "\x1b[?2027h\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
            &[0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467],
        ),
    ];

    for (input, expected) in cases {
        let term = TermGuard::new(10, 3);
        vt_write(term.get(), input.as_bytes());
        let state = RenderStateGuard::new();
        let mut it = RowIterGuard::new();
        let mut cells = RowCellsGuard::new();

        // SAFETY: Valid live handles and buffers.
        unsafe {
            assert_eq!(
                ffi::ghostty_render_state_update(state.get(), term.get()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_get(
                    state.get(),
                    GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                    it.as_mut_ptr().cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                    cells.as_mut_ptr().cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), 0),
                GHOSTTY_SUCCESS
            );

            // Size query.
            let mut out = GhosttyCodepointBuffer {
                ptr: ptr::null_mut(),
                cap: 0,
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF,
                    (&raw mut out).cast(),
                ),
                GHOSTTY_OUT_OF_SPACE
            );
            assert_eq!(out.len, expected.len());

            // A NULL ptr has no capacity whatever cap says.
            out = GhosttyCodepointBuffer {
                ptr: ptr::null_mut(),
                cap: 8,
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF,
                    (&raw mut out).cast(),
                ),
                GHOSTTY_OUT_OF_SPACE
            );
            assert_eq!(out.len, expected.len());

            // Cap below the count: prefix written, tail untouched, len is full count.
            let mut small = [0xAAAAu32; 8];
            let small_cap = expected.len() - 1;
            out = GhosttyCodepointBuffer {
                ptr: small.as_mut_ptr(),
                cap: small_cap,
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF,
                    (&raw mut out).cast(),
                ),
                GHOSTTY_OUT_OF_SPACE
            );
            assert_eq!(out.len, expected.len());
            assert_eq!(&small[..small_cap], &expected[..small_cap]);
            for &v in &small[small_cap..] {
                assert_eq!(v, 0xAAAA);
            }

            // Exact fit.
            let mut buf = [0u32; 8];
            out = GhosttyCodepointBuffer {
                ptr: buf.as_mut_ptr(),
                cap: expected.len(),
                len: 0,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF,
                    (&raw mut out).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(&buf[..out.len], expected);

            // A cell with no text needs no space.
            assert_eq!(
                ffi::ghostty_render_state_row_cells_select(cells.get(), 9),
                GHOSTTY_SUCCESS
            );
            out = GhosttyCodepointBuffer {
                ptr: ptr::null_mut(),
                cap: 0,
                len: 99,
            };
            assert_eq!(
                ffi::ghostty_render_state_row_cells_get(
                    cells.get(),
                    GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF,
                    (&raw mut out).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(out.len, 0);
        }
    }
}

fn render_row_iterator_next() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        let mut rows: u16 = 0;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROWS,
                (&raw mut rows).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(rows, 24);

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        for i in 0..rows {
            assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
            let mut vy: i32 = -1;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                    (&raw mut vy).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(vy, i32::from(i));
        }

        assert!(!ffi::ghostty_render_state_row_iterator_next(it.get()));
        let mut vy: i32 = -1;
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                (&raw mut vy).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(vy, i32::from(rows - 1));
    }
}

fn render_row_iterator_next_dirty() {
    let term = TermGuard::new(10, 4);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        // Invalid arguments neither write the output nor advance the iterator.
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut out_y: u16 = 0xCAFE;
        assert!(!ffi::ghostty_render_state_row_iterator_next_dirty(
            ptr::null_mut(),
            &mut out_y,
        ));
        assert_eq!(out_y, 0xCAFE);
        assert!(!ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            ptr::null_mut(),
        ));
        let mut row_dirty = false;
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                (&raw mut row_dirty).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        // A full redraw returns every row, even if its row flag was cleared.
        let dirty_false = false;
        while ffi::ghostty_render_state_row_iterator_next(it.get()) {
            assert_eq!(
                ffi::ghostty_render_state_row_set(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY,
                    (&raw const dirty_false).cast(),
                ),
                GHOSTTY_SUCCESS
            );
        }
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut expected_y: u16 = 0;
        while ffi::ghostty_render_state_row_iterator_next_dirty(it.get(), &mut out_y) {
            assert_eq!(out_y, expected_y);
            expected_y += 1;
        }
        assert_eq!(expected_y, 4);
        assert_eq!(out_y, 3);

        // A partial redraw skips clean rows without consuming dirty flags.
        assert_eq!(
            ffi::ghostty_render_state_clean(state.get()),
            GHOSTTY_SUCCESS
        );
        let dirty_partial = GHOSTTY_RENDER_STATE_DIRTY_PARTIAL;
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const dirty_partial).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let dirty_true = true;
        for row_idx in 0..4u16 {
            assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
            if row_idx == 1 || row_idx == 3 {
                assert_eq!(
                    ffi::ghostty_render_state_row_set(
                        it.get(),
                        GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY,
                        (&raw const dirty_true).cast(),
                    ),
                    GHOSTTY_SUCCESS
                );
            }
        }

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            &mut out_y
        ));
        assert_eq!(out_y, 1);
        assert!(ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            &mut out_y
        ));
        assert_eq!(out_y, 3);
        assert!(!ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            &mut out_y
        ));
        assert_eq!(out_y, 3);

        // Verify dirty flags were not consumed.
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        for row_idx in 0..4u16 {
            assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
            let mut d = false;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
                    (&raw mut d).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(d, row_idx == 1 || row_idx == 3);
        }

        // The global clean state is authoritative, even if stale row flags exist.
        let global_false = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const global_false).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        out_y = 0xCAFE;
        assert!(!ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            &mut out_y
        ));
        assert_eq!(out_y, 0xCAFE);

        // Existing iterators observe cleaning through their borrowed state.
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_DIRTY,
                (&raw const dirty_partial).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_clean(state.get()),
            GHOSTTY_SUCCESS
        );
        assert!(!ffi::ghostty_render_state_row_iterator_next_dirty(
            it.get(),
            &mut out_y
        ));
    }
}

fn render_update() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        vt_write(term.get(), b"hello");
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut cols: u16 = 0;
        let mut rows_val: u16 = 0;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLS,
                (&raw mut cols).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROWS,
                (&raw mut rows_val).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(cols, 80);
        assert_eq!(rows_val, 24);
    }
}

fn render_colors_data_get() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles and zeroed C structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut colors = core::mem::zeroed::<GhosttyRenderStateColors>();
        colors.size = size_of::<GhosttyRenderStateColors>();
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut colors).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut bg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        let mut fg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        let mut cursor_has_value = false;
        let mut palette = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND,
                (&raw mut bg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_FOREGROUND,
                (&raw mut fg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR_HAS_VALUE,
                (&raw mut cursor_has_value).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_PALETTE,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert!(rgb_eq(colors.background, bg));
        assert!(rgb_eq(colors.foreground, fg));
        assert_eq!(colors.cursor_has_value, cursor_has_value);
        if cursor_has_value {
            let mut cursor_color = GhosttyColorRgb { r: 0, g: 0, b: 0 };
            assert_eq!(
                ffi::ghostty_render_state_get(
                    state.get(),
                    GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR,
                    (&raw mut cursor_color).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(rgb_eq(colors.cursor, cursor_color));
        }
        for (actual, expected) in colors.palette.iter().zip(palette.iter()) {
            assert!(rgb_eq(*actual, *expected));
        }
    }
}

fn render_cursor_data_get_matches_scalar_getters() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles and zeroed C struct.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut cursor = core::mem::zeroed::<GhosttyRenderStateCursor>();
        cursor.size = size_of::<GhosttyRenderStateCursor>();
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut viewport_has_value = false;
        let mut viewport_x: u16 = 0;
        let mut viewport_y: u16 = 0;
        let mut wide_tail = false;
        let mut visible = false;
        let mut blinking = false;
        let mut password_input = false;
        let mut visual_style = GHOSTTY_CURSOR_STYLE_BLOCK;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_HAS_VALUE,
                (&raw mut viewport_has_value).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_X,
                (&raw mut viewport_x).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_Y,
                (&raw mut viewport_y).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_WIDE_TAIL,
                (&raw mut wide_tail).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VISIBLE,
                (&raw mut visible).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_BLINKING,
                (&raw mut blinking).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_PASSWORD_INPUT,
                (&raw mut password_input).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE,
                (&raw mut visual_style).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(cursor.viewport_has_value, viewport_has_value);
        assert_eq!(cursor.viewport_x, viewport_x);
        assert_eq!(cursor.viewport_y, viewport_y);
        assert_eq!(cursor.wide_tail, wide_tail);
        assert_eq!(cursor.visible, visible);
        assert_eq!(cursor.blinking, blinking);
        assert_eq!(cursor.password_input, password_input);
        assert_eq!(cursor.visual_style, visual_style);
    }
}

fn render_cursor_data_get_without_viewport() {
    // Scroll into scrollback so the cursor is outside the viewport, with blinking underline.
    let term = test_terminal_with_lines(10, 5, 20);
    vt_write(term.get(), b"\x1b[3 q");
    scroll_viewport_top(term.get());

    let state = RenderStateGuard::new();
    // SAFETY: Valid live handles and zeroed C struct.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut cursor = core::mem::zeroed::<GhosttyRenderStateCursor>();
        cursor.size = size_of::<GhosttyRenderStateCursor>();
        cursor.viewport_x = 0xAAAA;
        cursor.viewport_y = 0xBBBB;
        cursor.wide_tail = true;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert!(!cursor.viewport_has_value);
        assert_eq!(cursor.viewport_x, 0xAAAA);
        assert_eq!(cursor.viewport_y, 0xBBBB);
        assert!(cursor.wide_tail);
        assert!(cursor.visible);
        assert!(cursor.blinking);
        assert_eq!(cursor.visual_style, GHOSTTY_CURSOR_STYLE_UNDERLINE);
    }
}

fn render_cursor_data_get_size_rule() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles and sized C structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut expected_visible = false;
        let mut expected_style = GHOSTTY_CURSOR_STYLE_BLOCK;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VISIBLE,
                (&raw mut expected_visible).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE,
                (&raw mut expected_style).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Below the base layout: rejected and nothing written.
        let mut cursor = core::mem::zeroed::<GhosttyRenderStateCursor>();
        cursor.size = CURSOR_BASE_END - 1;
        cursor.visible = !expected_visible;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(cursor.visible, !expected_visible);

        // Exactly the base layout.
        cursor.size = CURSOR_BASE_END;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut cursor).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(cursor.visible, expected_visible);
        assert_eq!(cursor.visual_style, expected_style);

        // A newer caller's tail is left untouched.
        #[repr(C)]
        struct Larger {
            cursor: GhosttyRenderStateCursor,
            extra: [u8; 8],
        }
        let mut large = Larger {
            cursor: core::mem::zeroed(),
            extra: [0xaa; 8],
        };
        large.cursor.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR,
                (&raw mut large.cursor).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(large.cursor.size, size_of::<Larger>());
        assert_eq!(large.cursor.visible, expected_visible);
        assert_eq!(large.extra, [0xaa; 8]);
    }
}

fn render_absent_cursor_values_return_no_value() {
    let term = test_terminal_with_lines(10, 5, 20);
    scroll_viewport_top(term.get());
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR,
                (&raw mut rgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut pos: u16 = 0;
        let mut wide_tail = false;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_X,
                (&raw mut pos).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_Y,
                (&raw mut pos).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_WIDE_TAIL,
                (&raw mut wide_tail).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn render_row_cells_bg_color_no_background() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"hello");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut bg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR,
                (&raw mut bg).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn render_row_cells_bg_color_from_style() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"\x1b[48;2;10;20;30mA");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut bg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR,
                (&raw mut bg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!((bg.r, bg.g, bg.b), (10, 20, 30));
    }
}

fn render_row_cells_bg_color_from_content_tag() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"\x1b[48;2;10;20;30m\x1b[2K");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut bg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR,
                (&raw mut bg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!((bg.r, bg.g, bg.b), (10, 20, 30));
    }
}

fn render_row_cells_fg_color_no_foreground() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"hello");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut fg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR,
                (&raw mut fg).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn render_row_cells_fg_color_from_style() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"\x1b[38;2;10;20;30mA");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut fg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get(
                cells.get(),
                GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR,
                (&raw mut fg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!((fg.r, fg.g, fg.b), (10, 20, 30));
    }
}

fn render_colors_data_get_size_rule() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let sentinel = GhosttyColorRgb {
        r: 0xAA,
        g: 0xBB,
        b: 0xCC,
    };

    // SAFETY: Valid live handles and sized C structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut expected_bg = GhosttyColorRgb { r: 0, g: 0, b: 0 };
        let mut expected_palette = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND,
                (&raw mut expected_bg).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLOR_PALETTE,
                expected_palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Below the base layout: rejected and nothing written.
        let mut colors = core::mem::zeroed::<GhosttyRenderStateColors>();
        colors.palette.fill(sentinel);
        colors.size = COLORS_BASE_END - 1;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut colors).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert!(rgb_eq(colors.palette[0], sentinel));

        // Exactly the base layout.
        colors.size = COLORS_BASE_END;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut colors).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(rgb_eq(colors.palette[0], expected_palette[0]));
        assert!(rgb_eq(colors.palette[255], expected_palette[255]));

        // A newer caller's tail is left untouched.
        #[repr(C)]
        struct Larger {
            colors: GhosttyRenderStateColors,
            extra: [u8; 8],
        }
        let mut large = Larger {
            colors: core::mem::zeroed(),
            extra: [0xaa; 8],
        };
        large.colors.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_COLORS,
                (&raw mut large.colors).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(large.colors.size, size_of::<Larger>());
        assert!(rgb_eq(large.colors.background, expected_bg));
        assert!(rgb_eq(large.colors.palette[255], expected_palette[255]));
        assert_eq!(large.extra, [0xaa; 8]);
    }
}

fn render_get_multi_success() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        let mut cols: u16 = 0;
        let mut rows: u16 = 0;
        let mut written: usize = 0;
        let keys = [
            GHOSTTY_RENDER_STATE_DATA_COLS,
            GHOSTTY_RENDER_STATE_DATA_ROWS,
        ];
        let mut values: [*mut c_void; 2] = [(&raw mut cols).cast(), (&raw mut rows).cast()];
        assert_eq!(
            ffi::ghostty_render_state_get_multi(
                state.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert_eq!(cols, 80);
        assert_eq!(rows, 24);
    }
}

fn render_get_multi_null_returns_invalid_value() {
    let mut cols: u16 = 0;
    let mut values: [*mut c_void; 1] = [(&raw mut cols).cast()];
    // SAFETY: Testing NULL state and keys rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_get_multi(
            ptr::null_mut(),
            1,
            ptr::null(),
            values.as_mut_ptr(),
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_get_multi_success() {
    let term = TermGuard::new(80, 24);
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));

        let mut dirty = true;
        let mut written: usize = 0;
        let keys = [GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY];
        let mut values: [*mut c_void; 1] = [(&raw mut dirty).cast()];
        assert_eq!(
            ffi::ghostty_render_state_row_get_multi(
                it.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
    }
}

fn render_row_get_multi_null_returns_invalid_value() {
    let mut dirty = false;
    let mut values: [*mut c_void; 1] = [(&raw mut dirty).cast()];
    // SAFETY: Testing NULL iterator and keys rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_row_get_multi(
            ptr::null_mut(),
            1,
            ptr::null(),
            values.as_mut_ptr(),
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_row_cells_get_multi_success() {
    let term = TermGuard::new(80, 24);
    vt_write(term.get(), b"A");

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let mut cells = RowCellsGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                cells.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_cells_next(cells.get()));

        let mut raw: GhosttyCell = 0;
        let mut written: usize = 0;
        let keys = [GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW];
        let mut values: [*mut c_void; 1] = [(&raw mut raw).cast()];
        assert_eq!(
            ffi::ghostty_render_state_row_cells_get_multi(
                cells.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
    }
}

fn render_row_cells_get_multi_null_returns_invalid_value() {
    let mut raw: GhosttyCell = 0;
    let mut values: [*mut c_void; 1] = [(&raw mut raw).cast()];
    // SAFETY: Testing NULL cells and keys rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_row_cells_get_multi(
            ptr::null_mut(),
            1,
            ptr::null(),
            values.as_mut_ptr(),
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn render_overscan_request_applies_on_the_next_update() {
    let rows: u16 = 10;
    let term = test_terminal_with_lines(10, rows, 50);
    scroll_viewport_delta(term.get(), -5);

    let state = RenderStateGuard::new();
    let req = GhosttyRenderStateOverscan { above: 3, below: 2 };
    let none = GhosttyRenderStateOverscan { above: 0, below: 0 };

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        // Changing the request after an update must not affect reading the rows of that update.
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const none).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut out = GhosttyRenderStateOverscan { above: 0, below: 0 };
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, none));
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, req));
    }

    let list = test_collect_rows(state.get());
    assert_eq!(list.len(), 3 + usize::from(rows) + 2);
    assert_eq!(list[0].viewport_y, -3);

    // SAFETY: Valid live handles.
    let rc = unsafe { ffi::ghostty_render_state_update(state.get(), term.get()) };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    let list = test_collect_rows(state.get());
    assert_eq!(list.len(), usize::from(rows));
    assert_eq!(list[0].viewport_y, 0);
}

fn render_overscan_option_roundtrip() {
    let state = RenderStateGuard::new();
    let req = GhosttyRenderStateOverscan { above: 4, below: 1 };
    let zero = GhosttyRenderStateOverscan { above: 0, below: 0 };

    // SAFETY: Valid live handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut out = GhosttyRenderStateOverscan {
            above: 99,
            below: 99,
        };
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, req));

        // Nothing is captured before an update.
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, zero));

        // NULL restores the default of no overscan.
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, zero));
    }
}

fn render_overscan_clamps_to_existing_rows() {
    let term = test_terminal_with_lines(10, 10, 50);
    let state = RenderStateGuard::new();
    let req = GhosttyRenderStateOverscan { above: 3, below: 2 };
    let mut out = GhosttyRenderStateOverscan { above: 0, below: 0 };

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // At the bottom there is nothing below the viewport.
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(
            out,
            GhosttyRenderStateOverscan { above: 3, below: 0 }
        ));

        // Scrolled up, both sides are available.
        scroll_viewport_delta(term.get(), -5);
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(
            out,
            GhosttyRenderStateOverscan { above: 3, below: 2 }
        ));

        // At the top there is nothing above the viewport.
        scroll_viewport_top(term.get());
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(
            out,
            GhosttyRenderStateOverscan { above: 0, below: 2 }
        ));

        // The request is reported unchanged.
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(overscan_eq(out, req));
    }
}

fn render_row_iterator_unchanged_without_overscan() {
    let rows: u16 = 10;
    let term = test_terminal_with_lines(10, rows, 50);
    scroll_viewport_delta(term.get(), -5);

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut count: usize = 0;
        let mut y: u16 = 0;
        while ffi::ghostty_render_state_row_iterator_next_dirty(it.get(), &mut y) {
            assert_eq!(usize::from(y), count);
            let mut vy: i32 = 0;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                    (&raw mut vy).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(vy, i32::from(y));
            count += 1;
        }
        assert_eq!(count, usize::from(rows));
    }
}

fn render_row_iterator_covers_overscan() {
    let rows: u16 = 10;
    let term = test_terminal_with_lines(10, rows, 50);
    scroll_viewport_delta(term.get(), -5);

    let plain = RenderStateGuard::new();
    let mut plain_it = RowIterGuard::new();
    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(plain.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                plain.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                plain_it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(plain_it.get()));
        let mut plain_raw: GhosttyRow = 0;
        let mut plain_id = GhosttyRenderStateRowId { bits: [0, 0] };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                plain_it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_RAW,
                (&raw mut plain_raw).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                plain_it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_ID,
                (&raw mut plain_id).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let req = GhosttyRenderStateOverscan { above: 3, below: 2 };
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut count: usize = 0;
        let mut found_top = false;
        while ffi::ghostty_render_state_row_iterator_next(it.get()) {
            let mut vy: i32 = 0;
            assert_eq!(
                ffi::ghostty_render_state_row_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                    (&raw mut vy).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(vy, (count as i32) - 3);

            if vy == 0 {
                found_top = true;
                let mut raw: GhosttyRow = 0;
                let mut id = GhosttyRenderStateRowId { bits: [0, 0] };
                assert_eq!(
                    ffi::ghostty_render_state_row_get(
                        it.get(),
                        GHOSTTY_RENDER_STATE_ROW_DATA_RAW,
                        (&raw mut raw).cast(),
                    ),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(
                    ffi::ghostty_render_state_row_get(
                        it.get(),
                        GHOSTTY_RENDER_STATE_ROW_DATA_ID,
                        (&raw mut id).cast(),
                    ),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(raw, plain_raw);
                assert_eq!(id.bits, plain_id.bits);
            }
            count += 1;
        }
        assert_eq!(count, 3 + usize::from(rows) + 2);
        assert!(found_top);
    }
}

fn render_row_iterator_overscan_at_the_bottom() {
    let rows: u16 = 10;
    let term = test_terminal_with_lines(10, rows, 50);
    let state = RenderStateGuard::new();
    let req = GhosttyRenderStateOverscan { above: 3, below: 2 };

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
    }

    let list = test_collect_rows(state.get());
    assert_eq!(list.len(), 3 + usize::from(rows));
    assert_eq!(list[0].viewport_y, -3);
    assert_eq!(list[list.len() - 1].viewport_y, i32::from(rows) - 1);
}

fn render_row_ids_stable_across_scroll() {
    let rows: u16 = 10;
    let term = test_terminal_with_lines(10, rows, 50);
    scroll_viewport_delta(term.get(), -5);

    let state = RenderStateGuard::new();
    let req = GhosttyRenderStateOverscan { above: 3, below: 2 };

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
    }
    let before = test_collect_rows(state.get());

    scroll_viewport_delta(term.get(), -1);
    // SAFETY: Valid live handles.
    let rc = unsafe { ffi::ghostty_render_state_update(state.get(), term.get()) };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    let after = test_collect_rows(state.get());
    assert_eq!(before.len(), after.len());

    for old in &before {
        if old.viewport_y == i32::from(rows) + 1 {
            continue;
        }
        let new_vy = after
            .iter()
            .find(|cur| cur.id.bits == old.id.bits)
            .map(|cur| cur.viewport_y)
            .expect("row id must remain present after scroll");
        assert_eq!(new_vy, old.viewport_y + 1);
    }
}

fn render_row_id_without_overscan() {
    let term = test_terminal_with_lines(10, 5, 20);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
    }
    let first = test_collect_rows(state.get());

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
    }
    let second = test_collect_rows(state.get());

    assert_eq!(first.len(), 5);
    assert_eq!(first.len(), second.len());
    for (a, b) in first.iter().zip(second.iter()) {
        assert_eq!(a.id.bits, b.id.bits);
        assert_ne!(a.id.bits, [0, 0]);
    }
}

fn render_overscan_invalid_values() {
    let state = RenderStateGuard::new();
    // SAFETY: Testing NULL output pointer rejection.
    let rc = unsafe {
        ffi::ghostty_render_state_get(
            state.get(),
            GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let term = test_terminal_with_lines(10, 5, 1);
    let mut it = RowIterGuard::new();

    // SAFETY: Valid live handles; testing `row_get` before first `next`.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut id = GhosttyRenderStateRowId { bits: [0, 0] };
        assert_eq!(
            ffi::ghostty_render_state_row_get(
                it.get(),
                GHOSTTY_RENDER_STATE_ROW_DATA_ID,
                (&raw mut id).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_overscan_get_multi_and_row_get_multi() {
    let term = test_terminal_with_lines(10, 5, 20);
    scroll_viewport_delta(term.get(), -5);

    let state = RenderStateGuard::new();
    let mut it = RowIterGuard::new();
    let req = GhosttyRenderStateOverscan { above: 1, below: 1 };

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut rows: u16 = 0;
        let mut overscan = GhosttyRenderStateOverscan { above: 0, below: 0 };
        let mut overscan_req = GhosttyRenderStateOverscan { above: 0, below: 0 };
        let mut written: usize = 0;
        let keys = [
            GHOSTTY_RENDER_STATE_DATA_ROWS,
            GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
            GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST,
        ];
        let mut values: [*mut c_void; 3] = [
            (&raw mut rows).cast(),
            (&raw mut overscan).cast(),
            (&raw mut overscan_req).cast(),
        ];
        assert_eq!(
            ffi::ghostty_render_state_get_multi(
                state.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert_eq!(rows, 5);
        assert!(overscan_eq(overscan, req));
        assert!(overscan_eq(overscan_req, req));

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_row_iterator_next(it.get()));

        let mut dirty = false;
        let mut vy: i32 = 0;
        let mut id = GhosttyRenderStateRowId { bits: [0, 0] };
        let row_keys = [
            GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY,
            GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
            GHOSTTY_RENDER_STATE_ROW_DATA_ID,
        ];
        let mut row_values: [*mut c_void; 3] = [
            (&raw mut dirty).cast(),
            (&raw mut vy).cast(),
            (&raw mut id).cast(),
        ];
        assert_eq!(
            ffi::ghostty_render_state_row_get_multi(
                it.get(),
                row_keys.len(),
                row_keys.as_ptr(),
                row_values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, row_keys.len());
        assert_eq!(vy, -1);
        assert_ne!(id.bits, [0, 0]);
    }
}

fn render_image_iterator_new_free() {
    let mut it: GhosttyRenderStateImageIterator = ptr::null_mut();
    // SAFETY: `it` is valid writable storage; freeing NULL and advancing NULL are documented no-ops.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_image_iterator_new(ptr::null(), &mut it),
            GHOSTTY_SUCCESS
        );
        assert!(!it.is_null());

        assert!(!ffi::ghostty_render_state_image_iterator_next(it));
        let mut image_id: u32 = 0;
        let rc = ffi::ghostty_render_state_image_get(
            it,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,
            (&raw mut image_id).cast(),
        );
        ffi::ghostty_render_state_image_iterator_free(it);
        assert_eq!(rc, GHOSTTY_INVALID_VALUE);

        ffi::ghostty_render_state_image_iterator_free(ptr::null_mut());
        assert!(!ffi::ghostty_render_state_image_iterator_next(
            ptr::null_mut()
        ));
    }
}

fn kitty_graphics_enabled() -> bool {
    let mut enabled = false;
    // SAFETY: `enabled` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(GHOSTTY_BUILD_INFO_KITTY_GRAPHICS, (&raw mut enabled).cast())
    };
    rc == GHOSTTY_SUCCESS && enabled
}

fn render_image_iterator_kitty_virtual_placement() {
    if !kitty_graphics_enabled() {
        return;
    }
    let term = TermGuard::new(10, 5);
    // SAFETY: `term` is live.
    let rc = unsafe { ffi::ghostty_terminal_resize(term.get(), 10, 5, 10, 10) };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    vt_write(
        term.get(),
        b"\x1b_Ga=T,t=d,f=24,i=1,p=1,s=1,v=2,U=1,c=2,r=1,q=2;////////\x1b\\",
    );
    vt_write(
        term.get(),
        "\x1b[2;4H\x1b[38;5;1;58;5;1m\u{10EEEE}\u{10EEEE}".as_bytes(),
    );

    let state = RenderStateGuard::new();
    let mut it = ImageIterGuard::new();

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_image_iterator_next(it.get()));

        let mut protocol = GHOSTTY_IMAGE_PROTOCOL_KITTY;
        let mut layer = GHOSTTY_IMAGE_LAYER_BELOW_BACKGROUND;
        let mut kind = GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_RELATIVE;
        let mut image_id: u32 = 0;
        let mut image_generation: u64 = 0;
        let mut placement_id: u32 = 0;
        let mut col: i32 = 0;
        let mut row_: i32 = 0;
        let mut cols: u32 = 0;
        let mut rows: u32 = 0;
        let mut source_height: u32 = 0;
        let mut z: i32 = 0;
        let mut written: usize = 0;
        let keys = [
            GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_KIND,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_Z,
        ];
        let mut values: [*mut c_void; 12] = [
            (&raw mut protocol).cast(),
            (&raw mut layer).cast(),
            (&raw mut kind).cast(),
            (&raw mut image_id).cast(),
            (&raw mut image_generation).cast(),
            (&raw mut placement_id).cast(),
            (&raw mut col).cast(),
            (&raw mut row_).cast(),
            (&raw mut cols).cast(),
            (&raw mut rows).cast(),
            (&raw mut source_height).cast(),
            (&raw mut z).cast(),
        ];
        assert_eq!(
            ffi::ghostty_render_state_image_get_multi(
                it.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert_eq!(protocol, GHOSTTY_IMAGE_PROTOCOL_KITTY);
        assert_eq!(layer, GHOSTTY_IMAGE_LAYER_BELOW_TEXT);
        assert_eq!(kind, GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_VIRTUAL);
        assert_eq!(image_id, 1);
        assert_eq!(placement_id, 1);
        assert_eq!(col, 3);
        assert_eq!(row_, 1);
        assert_eq!(cols, 2);
        assert_eq!(rows, 1);
        assert_eq!(source_height, 2);
        assert_eq!(z, -1);

        // Verify generation matches the image in terminal storage.
        let mut gfx: GhosttyKittyGraphics = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_terminal_get(
                term.get(),
                GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                (&raw mut gfx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let img = ffi::ghostty_kitty_graphics_image(gfx, 1);
        assert!(!img.is_null());
        let mut expected_gen: u64 = 0;
        assert_eq!(
            ffi::ghostty_kitty_graphics_image_get(
                img,
                GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_GENERATION,
                (&raw mut expected_gen).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(image_generation, expected_gen);

        let mut width: u32 = 0;
        let mut offset_x: u32 = 0;
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH,
                (&raw mut width).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X,
                (&raw mut offset_x).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(width, 5);
        assert_eq!(offset_x, 8);

        assert!(!ffi::ghostty_render_state_image_iterator_next(it.get()));
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,
                (&raw mut image_id).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn render_image_iterator_kitty_fixed_placement() {
    if !kitty_graphics_enabled() {
        return;
    }
    let term = test_kitty_image_terminal(10, 10);
    vt_write(
        term.get(),
        b"\x1b[2;3H\x1b_Ga=p,i=1,p=7,c=3,r=2,X=4,Y=3,z=-5,C=1,q=2\x1b\\",
    );

    let state = RenderStateGuard::new();
    let mut it = ImageIterGuard::new();

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_image_iterator_next(it.get()));

        let mut protocol = GHOSTTY_IMAGE_PROTOCOL_KITTY;
        let mut layer = GHOSTTY_IMAGE_LAYER_BELOW_BACKGROUND;
        let mut kind = GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_RELATIVE;
        let mut image_id: u32 = 0;
        let mut image_generation: u64 = 0;
        let mut placement_id: u32 = 0;
        let mut col: i32 = 0;
        let mut row_: i32 = 0;
        let mut cols: u32 = 0;
        let mut rows: u32 = 0;
        let mut offset_x: u32 = 0;
        let mut offset_y: u32 = 0;
        let mut width: u32 = 0;
        let mut height: u32 = 0;
        let mut source_x: u32 = 0;
        let mut source_y: u32 = 0;
        let mut source_width: u32 = 0;
        let mut source_height: u32 = 0;
        let mut z: i32 = 0;
        let mut written: usize = 0;
        let keys = [
            GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_KIND,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_Y,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_X,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_Y,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_WIDTH,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT,
            GHOSTTY_RENDER_STATE_IMAGE_DATA_Z,
        ];
        let mut values: [*mut c_void; 19] = [
            (&raw mut protocol).cast(),
            (&raw mut layer).cast(),
            (&raw mut kind).cast(),
            (&raw mut image_id).cast(),
            (&raw mut image_generation).cast(),
            (&raw mut placement_id).cast(),
            (&raw mut col).cast(),
            (&raw mut row_).cast(),
            (&raw mut cols).cast(),
            (&raw mut rows).cast(),
            (&raw mut offset_x).cast(),
            (&raw mut offset_y).cast(),
            (&raw mut width).cast(),
            (&raw mut height).cast(),
            (&raw mut source_x).cast(),
            (&raw mut source_y).cast(),
            (&raw mut source_width).cast(),
            (&raw mut source_height).cast(),
            (&raw mut z).cast(),
        ];
        assert_eq!(
            ffi::ghostty_render_state_image_get_multi(
                it.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());

        // Compare against Kitty graphics placement queries.
        let mut gfx: GhosttyKittyGraphics = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_terminal_get(
                term.get(),
                GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                (&raw mut gfx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let img = ffi::ghostty_kitty_graphics_image(gfx, 1);
        assert!(!img.is_null());
        let mut expected_gen: u64 = 0;
        assert_eq!(
            ffi::ghostty_kitty_graphics_image_get(
                img,
                GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_GENERATION,
                (&raw mut expected_gen).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut pit_raw: GhosttyKittyGraphicsPlacementIterator = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_kitty_graphics_placement_iterator_new(ptr::null(), &mut pit_raw),
            GHOSTTY_SUCCESS
        );
        let pit = KittyPlacementIterGuard(pit_raw);
        assert_eq!(
            ffi::ghostty_kitty_graphics_get(
                gfx,
                GHOSTTY_KITTY_GRAPHICS_DATA_PLACEMENT_ITERATOR,
                (&raw mut pit_raw).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_kitty_graphics_placement_next(pit.0));
        let mut dest_w: u32 = 0;
        let mut dest_h: u32 = 0;
        assert_eq!(
            ffi::ghostty_kitty_graphics_placement_pixel_size(
                pit.0,
                img,
                term.get(),
                &mut dest_w,
                &mut dest_h,
            ),
            GHOSTTY_SUCCESS
        );
        let mut src_x: u32 = 0;
        let mut src_y: u32 = 0;
        let mut src_w: u32 = 0;
        let mut src_h: u32 = 0;
        assert_eq!(
            ffi::ghostty_kitty_graphics_placement_source_rect(
                pit.0, img, &mut src_x, &mut src_y, &mut src_w, &mut src_h,
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(protocol, GHOSTTY_IMAGE_PROTOCOL_KITTY);
        assert_eq!(layer, GHOSTTY_IMAGE_LAYER_BELOW_TEXT);
        assert_eq!(kind, GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_FIXED);
        assert_eq!(image_id, 1);
        assert_eq!(image_generation, expected_gen);
        assert_eq!(placement_id, 7);
        assert_eq!(col, 2);
        assert_eq!(row_, 1);
        assert_eq!(cols, 3);
        assert_eq!(rows, 2);
        assert_eq!(offset_x, 4);
        assert_eq!(offset_y, 3);
        assert_eq!(width, dest_w);
        assert_eq!(height, dest_h);
        assert_eq!(source_x, src_x);
        assert_eq!(source_y, src_y);
        assert_eq!(source_width, src_w);
        assert_eq!(source_height, src_h);
        assert_eq!(z, -5);
        assert!(!ffi::ghostty_render_state_image_iterator_next(it.get()));

        // A placement the program gave no ID gets an internal one, reported as 0.
        vt_write(term.get(), b"\x1b[6;1H\x1b_Ga=p,i=1,C=1,q=2\x1b\\");
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut found_internal = false;
        let mut count = 0usize;
        while ffi::ghostty_render_state_image_iterator_next(it.get()) {
            assert_eq!(
                ffi::ghostty_render_state_image_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID,
                    (&raw mut placement_id).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_render_state_image_get(
                    it.get(),
                    GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
                    (&raw mut row_).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            if row_ == 5 {
                assert_eq!(placement_id, 0);
                found_internal = true;
            } else {
                assert_eq!(placement_id, 7);
            }
            count += 1;
        }
        assert_eq!(count, 2);
        assert!(found_internal);
    }
}

fn render_image_iterator_fixed_placement_above_the_viewport() {
    if !kitty_graphics_enabled() {
        return;
    }
    let term = test_kitty_image_terminal(10, 5);
    vt_write(
        term.get(),
        b"\x1b[1;2H\x1b_Ga=p,i=1,p=1,c=2,r=3,C=1,q=2\x1b\\",
    );
    vt_write(term.get(), b"\x1b[5;1H\n\n");

    let state = RenderStateGuard::new();
    let mut it = ImageIterGuard::new();
    let req = GhosttyRenderStateOverscan { above: 1, below: 0 };

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_set(
                state.get(),
                GHOSTTY_RENDER_STATE_OPT_OVERSCAN,
                (&raw const req).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );

        let mut out = GhosttyRenderStateOverscan { above: 0, below: 0 };
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_OVERSCAN,
                (&raw mut out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(out.above, 1);

        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR,
                it.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(ffi::ghostty_render_state_image_iterator_next(it.get()));

        let mut col: i32 = 0;
        let mut row_: i32 = 0;
        let mut cols: u32 = 0;
        let mut rows: u32 = 0;
        let mut width: u32 = 0;
        let mut height: u32 = 0;
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL,
                (&raw mut col).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
                (&raw mut row_).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS,
                (&raw mut cols).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS,
                (&raw mut rows).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH,
                (&raw mut width).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_image_get(
                it.get(),
                GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT,
                (&raw mut height).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(col, 1);
        assert_eq!(row_, -2);
        assert_eq!(cols, 2);
        assert_eq!(rows, 3);
        assert_eq!(width, 20);
        assert_eq!(height, 30);
        assert!(!ffi::ghostty_render_state_image_iterator_next(it.get()));
    }
}

fn render_image_placements_generation() {
    let term = test_kitty_image_terminal(10, 5);
    let state = RenderStateGuard::new();

    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        let mut generation: u64 = 0;
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
                (&raw mut generation).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        if !kitty_graphics_enabled() {
            assert_eq!(generation, 0);
            return;
        }

        let mut current: u64 = 0;

        // A quiet update leaves it alone.
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
                (&raw mut current).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(current, generation);

        // Adding a placement changes it.
        vt_write(
            term.get(),
            b"\x1b[1;1H\x1b_Ga=p,i=1,p=1,c=2,r=2,C=1,q=2\x1b\\",
        );
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
                (&raw mut current).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_ne!(current, generation);
        generation = current;

        // Dirtying a row without images leaves it alone.
        vt_write(term.get(), b"\x1b[4;1Hhello");
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
                (&raw mut current).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(current, generation);

        // Scrolling the screen moves the fixed placement, which changes it.
        vt_write(term.get(), b"\x1b[5;1H\n");
        assert_eq!(
            ffi::ghostty_render_state_update(state.get(), term.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                state.get(),
                GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
                (&raw mut current).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_ne!(current, generation);
    }
}

// ---------------------------------------------------------------------------
// search.zig (18 tests)
// ---------------------------------------------------------------------------

fn search_lifecycle_and_run_to_complete() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nBuzz\r\nFizz\r\nBang");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live and pointers match expected types.
    unsafe {
        let mut status = GHOSTTY_SEARCH_STATUS_COMPLETE;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_FEED_REQUIRED);

        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_COMPLETE);

        let mut total: usize = 0;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 2);

        let mut needle = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!needle.ptr.is_null());
        let slice = core::slice::from_raw_parts(needle.ptr, needle.len);
        assert_eq!(slice, b"Fizz");
    }
}

fn search_tick_reports_feed_required_before_first_feed() {
    let term = TermGuard::new(10, 4);
    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live; NULL status out is allowed.
    unsafe {
        let mut status = GHOSTTY_SEARCH_STATUS_COMPLETE;
        assert_eq!(
            ffi::ghostty_search_tick(search.get(), &mut status),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_FEED_REQUIRED);
        assert_eq!(
            ffi::ghostty_search_tick(search.get(), ptr::null_mut()),
            GHOSTTY_SUCCESS
        );
    }
}

fn search_feed_after_write_updates_results() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` and `term` are live.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        let mut total: usize = 0;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 1);

        vt_write(term.get(), b"\r\nFizz");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 2);
    }
}

fn search_alt_screen_flip_and_return_retains_results() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nFizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` and `term` are live.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        let mut total: usize = 0;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 2);

        vt_write(term.get(), b"\x1b[?1049h");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 0);

        vt_write(term.get(), b"Fizz");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 1);

        vt_write(term.get(), b"\x1b[?1049l");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 2);
    }
}

fn search_select_wraps_in_both_directions() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nBuzz\r\nFizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);

        let mut idx: usize = 999;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(idx, 0);

        let mut m = empty_selection();
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_MATCH,
                (&raw mut m).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!m.start.node.is_null());

        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(idx, 1);

        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(idx, 0);

        assert_eq!(
            ffi::ghostty_search_select_prev(search.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(idx, 1);
    }
}

fn search_select_with_no_matches_returns_no_value() {
    let term = TermGuard::new(10, 4);
    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live.
    unsafe {
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_search_select_prev(search.get()),
            GHOSTTY_NO_VALUE
        );
    }
}

fn search_former_select_option_keys_are_unsupported() {
    let term = TermGuard::new(10, 4);
    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: Testing removed option key values 2 and 3.
    unsafe {
        assert_eq!(
            ffi::ghostty_search_set(search.get(), GhosttySearchOption(2), ptr::null()),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_search_set(search.get(), GhosttySearchOption(3), ptr::null()),
            GHOSTTY_UNSUPPORTED
        );
    }
}

fn search_select_scroll_option() {
    let term = TermGuard::new(10, 4);
    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live.
    unsafe {
        let mut scroll = GHOSTTY_SEARCH_SCROLL_NONE;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECT_SCROLL,
                (&raw mut scroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(scroll, GHOSTTY_SEARCH_SCROLL_IF_NEEDED);

        let none = GHOSTTY_SEARCH_SCROLL_NONE;
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_SELECT_SCROLL,
                (&raw const none).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECT_SCROLL,
                (&raw mut scroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(scroll, GHOSTTY_SEARCH_SCROLL_NONE);

        // NULL resets to default.
        assert_eq!(
            ffi::ghostty_search_set(search.get(), GHOSTTY_SEARCH_OPT_SELECT_SCROLL, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECT_SCROLL,
                (&raw mut scroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(scroll, GHOSTTY_SEARCH_SCROLL_IF_NEEDED);

        // Invalid enum values are rejected.
        let bogus: c_int = 42;
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_SELECT_SCROLL,
                (&raw const bogus).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn search_selection_dropped_when_reset_prunes_results() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nBuzz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` and `term` are live.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );

        // Selection survives unrelated writes.
        vt_write(term.get(), b"\r\nBang");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        let mut m = empty_selection();
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_MATCH,
                (&raw mut m).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Full reset prunes every result, dropping the selection.
        vt_write(term.get(), b"\x1bc");
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        let mut total: usize = 999;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 0);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_MATCH,
                (&raw mut m).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn search_matches_buffer_semantics() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nBuzz\r\nFizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live and buffers are properly sized.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);

        // NULL ptr with cap 0 queries required capacity.
        let mut buf = GhosttySelectionBuffer {
            ptr: ptr::null_mut(),
            cap: 0,
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(buf.len, 2);

        // Too-small buffer reports required capacity.
        let mut one = [empty_selection(); 1];
        buf = GhosttySelectionBuffer {
            ptr: one.as_mut_ptr(),
            cap: one.len(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(buf.len, 2);

        // Large-enough buffer is filled newest to oldest.
        let mut storage = [empty_selection(); 4];
        buf = GhosttySelectionBuffer {
            ptr: storage.as_mut_ptr(),
            cap: storage.len(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(buf.len, 2);
        assert!(!storage[0].start.node.is_null());
        assert!(!storage[1].start.node.is_null());
        assert!(
            storage[0].start.y != storage[1].start.y
                || storage[0].start.node != storage[1].start.node
        );

        // Viewport matches use the same conventions and are cached across reads.
        buf = GhosttySelectionBuffer {
            ptr: ptr::null_mut(),
            cap: 0,
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(buf.len, 2);

        buf = GhosttySelectionBuffer {
            ptr: storage.as_mut_ptr(),
            cap: storage.len(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(buf.len, 2);

        buf = GhosttySelectionBuffer {
            ptr: storage.as_mut_ptr(),
            cap: storage.len(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(buf.len, 2);
    }
}

fn search_get_multi_returns_first_failing_index() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live and pointer arrays match key types.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);

        let keys = [
            GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
            GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
            GHOSTTY_SEARCH_DATA_STATUS,
        ];
        let mut total: usize = 0;
        let mut idx: usize = 0;
        let mut status = GHOSTTY_SEARCH_STATUS_RUNNING;
        let mut values: [*mut c_void; 3] = [
            (&raw mut total).cast(),
            (&raw mut idx).cast(),
            (&raw mut status).cast(),
        ];
        let mut written: usize = 999;

        assert_eq!(
            ffi::ghostty_search_get_multi(
                search.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(written, 1);
        assert_eq!(total, 1);

        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get_multi(
                search.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert_eq!(idx, 0);
    }
}

fn search_new_validates_options() {
    let term = TermGuard::new(10, 4);
    let mut search: GhosttySearch = ptr::null_mut();

    // SAFETY: Testing NULL out and NULL terminal rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_search_new(ptr::null(), ptr::null_mut(), term.get()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_search_new(ptr::null(), &mut search, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
    }
    assert!(search.is_null());
}

fn search_without_a_needle_is_idle() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz");

    let search = SearchGuard::new(term.get());

    // SAFETY: `search` is live.
    unsafe {
        let mut status = GHOSTTY_SEARCH_STATUS_RUNNING;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_COMPLETE);
        assert_eq!(ffi::ghostty_search_feed(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_tick(search.get(), &mut status),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_COMPLETE);

        let mut needle_out = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle_out).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        let mut total: usize = 999;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 0);
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_NO_VALUE
        );

        let mut buf = GhosttySelectionBuffer {
            ptr: ptr::null_mut(),
            cap: 0,
            len: 99,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(buf.len, 0);

        buf = GhosttySelectionBuffer {
            ptr: ptr::null_mut(),
            cap: 0,
            len: 99,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES,
                (&raw mut buf).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(buf.len, 0);

        assert_eq!(
            ffi::ghostty_search_set(search.get(), GHOSTTY_SEARCH_OPT_NEEDLE, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
}

fn search_needle_change_and_clear() {
    let term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nBuzz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: `search` is live.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );

        let mut total: usize = 0;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 1);

        // Setting the same needle (any ASCII case) keeps existing results and selection.
        let same = ghostty_str("fIZZ");
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_NEEDLE,
                (&raw const same).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let mut needle_out = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle_out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            core::slice::from_raw_parts(needle_out.ptr, needle_out.len),
            b"Fizz"
        );
        let mut idx: usize = 999;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(idx, 0);

        // Changing the needle restarts the search from scratch.
        let changed = ghostty_str("Buzz");
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_NEEDLE,
                (&raw const changed).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut status = GHOSTTY_SEARCH_STATUS_COMPLETE;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_FEED_REQUIRED);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_SELECTED_INDEX,
                (&raw mut idx).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 1);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle_out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            core::slice::from_raw_parts(needle_out.ptr, needle_out.len),
            b"Buzz"
        );

        // An empty needle clears the search, same as NULL.
        let empty = ghostty_str("");
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_NEEDLE,
                (&raw const empty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle_out).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_COMPLETE);
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                (&raw mut total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(total, 0);
    }
}

fn search_free_after_terminal_free() {
    let mut term = TermGuard::new(10, 4);
    vt_write(term.get(), b"Fizz\r\nFizz");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: Testing terminal-freed-before-search detachment semantics.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_SUCCESS);
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_SUCCESS
        );

        ffi::ghostty_terminal_free(term.take());
        assert_eq!(
            ffi::ghostty_search_feed(search.get()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(ffi::ghostty_search_run(search.get()), GHOSTTY_INVALID_VALUE);
        assert_eq!(
            ffi::ghostty_search_tick(search.get(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_search_select_next(search.get()),
            GHOSTTY_INVALID_VALUE
        );
        let buzz = ghostty_str("Buzz");
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_NEEDLE,
                (&raw const buzz).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );

        // Search-owned state still answers.
        let mut needle_out = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_NEEDLE,
                (&raw mut needle_out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            core::slice::from_raw_parts(needle_out.ptr, needle_out.len),
            b"Fizz"
        );
        let scroll = GHOSTTY_SEARCH_SCROLL_NONE;
        assert_eq!(
            ffi::ghostty_search_set(
                search.get(),
                GHOSTTY_SEARCH_OPT_SELECT_SCROLL,
                (&raw const scroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn search_tick_after_terminal_free_with_history() {
    let mut term = TermGuard::new(10, 3);
    vt_write(term.get(), b"Fizz\r\nFizz\r\nFizz\r\nFizz\r\n");

    let search = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: Testing tick after terminal free while history search is running.
    unsafe {
        assert_eq!(ffi::ghostty_search_feed(search.get()), GHOSTTY_SUCCESS);
        let mut status = GHOSTTY_SEARCH_STATUS_COMPLETE;
        assert_eq!(
            ffi::ghostty_search_get(
                search.get(),
                GHOSTTY_SEARCH_DATA_STATUS,
                (&raw mut status).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(status, GHOSTTY_SEARCH_STATUS_RUNNING);

        ffi::ghostty_terminal_free(term.take());
        assert_eq!(
            ffi::ghostty_search_tick(search.get(), &mut status),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn search_freed_before_terminal_detaches_from_the_registry() {
    let term = TermGuard::new(10, 4);
    let mut a = SearchGuard::with_needle(term.get(), "Fizz");
    let b = SearchGuard::with_needle(term.get(), "Fizz");

    // SAFETY: Both searches are live; freeing `a` first must leave `b` usable.
    unsafe {
        assert_eq!(ffi::ghostty_search_run(a.get()), GHOSTTY_SUCCESS);
        ffi::ghostty_search_free(a.take());
        assert_eq!(ffi::ghostty_search_run(b.get()), GHOSTTY_SUCCESS);
    }
}

fn search_free_null() {
    // SAFETY: Freeing NULL is a documented no-op.
    unsafe { ffi::ghostty_search_free(ptr::null_mut()) };
}

// ---------------------------------------------------------------------------
// selection_gesture.zig (19 tests)
// ---------------------------------------------------------------------------

fn selection_gesture_lifecycle_and_get() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());

    // SAFETY: Valid live handles.
    unsafe {
        let mut click_count: u8 = 255;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT,
                (&raw mut click_count).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(click_count, 0);

        let mut dragged = true;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
                (&raw mut dragged).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!dragged);

        let mut autoscroll = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_UP;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL,
                (&raw mut autoscroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(autoscroll, GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE);

        let mut behavior = GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_BEHAVIOR,
                (&raw mut behavior).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(behavior, GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL);

        let mut anchor = empty_ref();
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR,
                (&raw mut anchor).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn selection_gesture_get_multi() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        let keys = [
            GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT,
            GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
            GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL,
            GHOSTTY_SELECTION_GESTURE_DATA_BEHAVIOR,
        ];
        let mut click_count: u8 = 255;
        let mut dragged = true;
        let mut autoscroll = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_UP;
        let mut behavior = GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD;
        let mut values: [*mut c_void; 4] = [
            (&raw mut click_count).cast(),
            (&raw mut dragged).cast(),
            (&raw mut autoscroll).cast(),
            (&raw mut behavior).cast(),
        ];
        let mut written: usize = 0;

        assert_eq!(
            ffi::ghostty_selection_gesture_get_multi(
                gesture.get(),
                term.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, keys.len());
        assert_eq!(click_count, 0);
        assert!(!dragged);
        assert_eq!(autoscroll, GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE);
        assert_eq!(behavior, GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL);
    }
}

fn selection_gesture_get_multi_returns_first_failing_index() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());

    // SAFETY: Valid live handles and matching output arrays.
    unsafe {
        let keys = [
            GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT,
            GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR,
            GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
        ];
        let mut click_count: u8 = 255;
        let mut anchor = empty_ref();
        let mut dragged = true;
        let mut values: [*mut c_void; 3] = [
            (&raw mut click_count).cast(),
            (&raw mut anchor).cast(),
            (&raw mut dragged).cast(),
        ];
        let mut written: usize = 0;

        assert_eq!(
            ffi::ghostty_selection_gesture_get_multi(
                gesture.get(),
                term.get(),
                keys.len(),
                keys.as_ptr(),
                values.as_mut_ptr(),
                &mut written,
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(written, 1);
        assert_eq!(click_count, 0);
        assert!(dragged);
    }
}

fn selection_gesture_event_set_clear_and_free() {
    let event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let in_pos = GhosttySurfacePosition { x: 12.5, y: -3.25 };
    let repeat_distance: f64 = 4.0;

    // SAFETY: `event` is live and option value pointers match option types.
    unsafe {
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const in_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE,
                (&raw const repeat_distance).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn selection_gesture_event_copies_clears_and_frees_codepoints() {
    let term = TermGuard::new(5, 2);
    vt_write(term.get(), b"axb c");
    let gesture = GestureGuard::new(term.get());
    let event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);

    // SAFETY: `event`, `gesture`, and `term` are live.
    unsafe {
        let mut values = [u32::from(b' '), u32::from(b'\t')];
        let input = GhosttyCodepoints {
            ptr: values.as_ptr(),
            len: values.len(),
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS,
                (&raw const input).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Mutating the caller buffer after `set` must not change the copied boundary set.
        values[0] = u32::from(b'x');
        assert_eq!(values[0], u32::from(b'x'));

        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let behaviors = GhosttySelectionGestureBehaviors {
            single_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
            double_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
            triple_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS,
                (&raw const behaviors).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(gesture.get(), term.get(), event.get(), &mut sel),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sel.start.x, 0);
        assert_eq!(sel.end.x, 2);

        let invalid = GhosttyCodepoints {
            ptr: ptr::null(),
            len: 1,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS,
                (&raw const invalid).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );

        let empty = GhosttyCodepoints {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS,
                (&raw const empty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn selection_gesture_event_behaviors() {
    let event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let behaviors = GhosttySelectionGestureBehaviors {
        single_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL,
        double_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
        triple_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE,
    };
    // SAFETY: `event` is live and `behaviors` matches option type.
    let rc = unsafe {
        ffi::ghostty_selection_gesture_event_set(
            event.get(),
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS,
            (&raw const behaviors).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn selection_gesture_event_applies_press() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);

    vt_write(term.get(), b"abc");

    // SAFETY: Valid live handles.
    unsafe {
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let behaviors = GhosttySelectionGestureBehaviors {
            single_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
            double_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
            triple_click: GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS,
                (&raw const behaviors).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                &mut sel,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!sel.start.node.is_null());
        assert!(!sel.end.node.is_null());
        assert_eq!(sel.start.x, 0);
        assert_eq!(sel.end.x, 2);

        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn selection_gesture_event_press_requires_ref() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let mut sel = empty_selection();

    // SAFETY: Valid live handles; press without ref must return `INVALID_VALUE`.
    let rc = unsafe {
        ffi::ghostty_selection_gesture_event(gesture.get(), term.get(), press_event.get(), &mut sel)
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn selection_gesture_event_null_output_still_reports_no_selection() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);

    // SAFETY: Valid live handles.
    unsafe {
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn selection_gesture_event_applies_release() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let release_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE);

    // SAFETY: Valid live handles.
    unsafe {
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                release_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                release_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut dragged = true;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
                (&raw mut dragged).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!dragged);

        let pos = GhosttySurfacePosition { x: 0.0, y: 0.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                release_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const pos).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_gesture_release_without_ref_marks_dragged() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let release_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE);

    // SAFETY: Valid live handles.
    unsafe {
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                release_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut dragged = false;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
                (&raw mut dragged).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(dragged);
    }
}

fn selection_gesture_event_applies_drag() {
    let term = TermGuard::new(5, 2);
    vt_write(term.get(), b"abcde");

    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let drag_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG);

    // SAFETY: Valid live handles.
    unsafe {
        let mut press_ref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut press_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const press_ref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let press_pos = GhosttySurfacePosition { x: 10.0, y: 10.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const press_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut drag_ref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(3, 0), &mut drag_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const drag_ref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let drag_pos = GhosttySurfacePosition { x: 36.0, y: 10.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const drag_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let geometry = GhosttySelectionGestureGeometry {
            columns: 5,
            cell_width: 10,
            padding_left: 0,
            screen_height: 20,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY,
                (&raw const geometry).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                drag_event.get(),
                &mut sel,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!sel.start.node.is_null());
        assert!(!sel.end.node.is_null());
        assert_eq!(sel.start.x, 1);
        assert_eq!(sel.end.x, 3);

        let mut dragged = false;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
                (&raw mut dragged).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(dragged);
    }
}

fn selection_gesture_drag_requires_ref_and_geometry() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let drag_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG);

    // SAFETY: Valid live handles.
    unsafe {
        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                drag_event.get(),
                &mut sel,
            ),
            GHOSTTY_INVALID_VALUE
        );

        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                drag_event.get(),
                &mut sel,
            ),
            GHOSTTY_INVALID_VALUE
        );

        let invalid_geometry = GhosttySelectionGestureGeometry {
            columns: 5,
            cell_width: 0,
            padding_left: 0,
            screen_height: 20,
        };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY,
                (&raw const invalid_geometry).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_gesture_event_applies_autoscroll_tick() {
    let term = TermGuard::new(5, 2);
    vt_write(term.get(), b"abcde\r\nfghij");

    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let drag_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG);
    let tick_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK);

    let geometry = GhosttySelectionGestureGeometry {
        columns: 5,
        cell_width: 10,
        padding_left: 0,
        screen_height: 20,
    };

    // SAFETY: Valid live handles.
    unsafe {
        let mut press_ref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut press_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const press_ref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let press_pos = GhosttySurfacePosition { x: 10.0, y: 10.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const press_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut drag_ref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(3, 1), &mut drag_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const drag_ref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let drag_pos = GhosttySurfacePosition { x: 36.0, y: 20.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const drag_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                drag_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY,
                (&raw const geometry).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                drag_event.get(),
                &mut sel,
            ),
            GHOSTTY_SUCCESS
        );

        let mut autoscroll = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL,
                (&raw mut autoscroll).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(autoscroll, GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_DOWN);

        let viewport = GhosttyPointCoordinate { x: 3, y: 1 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                tick_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT,
                (&raw const viewport).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                tick_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const drag_pos).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                tick_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY,
                (&raw const geometry).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                tick_event.get(),
                &mut sel,
            ),
            GHOSTTY_SUCCESS
        );
    }
}

fn selection_gesture_autoscroll_tick_requires_viewport_and_geometry() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let tick_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK);

    // SAFETY: Valid live handles.
    unsafe {
        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                tick_event.get(),
                &mut sel,
            ),
            GHOSTTY_INVALID_VALUE
        );

        let viewport = GhosttyPointCoordinate { x: 1, y: 0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                tick_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT,
                (&raw const viewport).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                tick_event.get(),
                &mut sel,
            ),
            GHOSTTY_INVALID_VALUE
        );

        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(1, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                tick_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_gesture_event_applies_deep_press() {
    let term = TermGuard::new(5, 2);
    vt_write(term.get(), b"abcde");

    let gesture = GestureGuard::new(term.get());
    let press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
    let deep_press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DEEP_PRESS);

    // SAFETY: Valid live handles.
    unsafe {
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term.get(), active_pt(2, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
                (&raw const gref).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                press_event.get(),
                ptr::null_mut(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut sel = empty_selection();
        assert_eq!(
            ffi::ghostty_selection_gesture_event(
                gesture.get(),
                term.get(),
                deep_press_event.get(),
                &mut sel,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!sel.start.node.is_null());
        assert!(!sel.end.node.is_null());
        assert_eq!(sel.start.x, 0);
        assert_eq!(sel.end.x, 4);

        let mut dragged = false;
        assert_eq!(
            ffi::ghostty_selection_gesture_get(
                gesture.get(),
                term.get(),
                GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED,
                (&raw mut dragged).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(dragged);

        let pos = GhosttySurfacePosition { x: 0.0, y: 0.0 };
        assert_eq!(
            ffi::ghostty_selection_gesture_event_set(
                deep_press_event.get(),
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const pos).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_gesture_deep_press_without_active_anchor_returns_no_value() {
    let term = TermGuard::new(5, 2);
    let gesture = GestureGuard::new(term.get());
    let deep_press_event = GestureEventGuard::new(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DEEP_PRESS);
    let mut sel = empty_selection();

    // SAFETY: Valid live handles.
    let rc = unsafe {
        ffi::ghostty_selection_gesture_event(
            gesture.get(),
            term.get(),
            deep_press_event.get(),
            &mut sel,
        )
    };
    assert_eq!(rc, GHOSTTY_NO_VALUE);
}

fn selection_gesture_free_null() {
    // SAFETY: Freeing NULL gesture is a documented no-op.
    unsafe { ffi::ghostty_selection_gesture_free(ptr::null_mut(), ptr::null_mut()) };
}

fn selection_gesture_event_free_null() {
    // SAFETY: Freeing NULL event is a documented no-op.
    unsafe { ffi::ghostty_selection_gesture_event_free(ptr::null_mut()) };
}

// ---------------------------------------------------------------------------
// snapshot.zig (8 tests)
// ---------------------------------------------------------------------------

fn snapshot_decoder_option_and_empty_source() {
    let decoder = DecoderGuard::new_buf(&[]);

    // SAFETY: `decoder` is live and option/data pointers match expected types.
    unsafe {
        let mut limit: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES,
                (&raw mut limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(limit, DEFAULT_MAX_CONTINUATION_BYTES);

        limit = 1234;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                (&raw const limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        limit = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES,
                (&raw mut limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(limit, 1234);

        let mut retain = true;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION,
                (&raw mut retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!retain);
        retain = true;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
                (&raw const retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        retain = false;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION,
                (&raw mut retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(retain);

        let mut compress = true;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY,
                (&raw mut compress).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!compress);
        compress = true;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY,
                (&raw const compress).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        compress = false;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY,
                (&raw mut compress).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(compress);

        let mut default_storage_limit: u64 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw mut default_storage_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let storage_limit: u64 = 1;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw const storage_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // NULL restores each default.
        for option in [
            GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
            GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
            GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY,
            GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT,
        ] {
            assert_eq!(
                ffi::ghostty_snapshot_decoder_set(decoder.get(), option, ptr::null()),
                GHOSTTY_SUCCESS
            );
        }

        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES,
                (&raw mut limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(limit, DEFAULT_MAX_CONTINUATION_BYTES);
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION,
                (&raw mut retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!retain);
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY,
                (&raw mut compress).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!compress);
        let mut storage_limit_out: u64 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw mut storage_limit_out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(storage_limit_out, default_storage_limit);

        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GhosttySnapshotDecoderOption(9999),
                ptr::null(),
            ),
            GHOSTTY_UNSUPPORTED
        );

        let mut written: usize = 99;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get_multi(
                decoder.get(),
                1,
                ptr::null(),
                ptr::null_mut(),
                &mut written,
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(written, 0);

        let mut terminal: GhosttyTerminal = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_snapshot_decoder_decode(decoder.get(), &mut terminal),
            GHOSTTY_INVALID_VALUE
        );
        assert!(terminal.is_null());
    }
}

fn snapshot_full_round_trip_restores_continuation() {
    let source = TermGuard::new(20, 4);
    test_enable_continuation(source.get());
    vt_write(source.get(), b"hello\x1b[31");

    let encoded = snapshot_encode_alloc(source.get());
    let decoder = DecoderGuard::new_buf(encoded.as_slice());

    let mut restored_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `decoder` is live and `restored_raw` is valid writable storage.
    let rc = unsafe { ffi::ghostty_snapshot_decoder_decode(decoder.get(), &mut restored_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let restored = TermGuard::from_raw(restored_raw);

    assert_eq!(
        terminal_plain_text(source.get()),
        terminal_plain_text(restored.get())
    );

    // SAFETY: Valid live handles.
    unsafe {
        let mut restored_limit: usize = usize::MAX;
        assert_eq!(
            ffi::ghostty_terminal_get(
                restored.get(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&raw mut restored_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(restored_limit, 0);

        let mut restored_required: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_encode_buf(
                restored.get(),
                ptr::null_mut(),
                0,
                &mut restored_required,
            ),
            GHOSTTY_INVALID_VALUE
        );
        vt_write(restored.get(), b"m");
        assert_eq!(
            ffi::ghostty_snapshot_encode_buf(
                restored.get(),
                ptr::null_mut(),
                0,
                &mut restored_required,
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert!(restored_required > 0);

        let mut offset: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_SOURCE_OFFSET,
                (&raw mut offset).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(offset, encoded.as_slice().len());
        assert_eq!(
            ffi::ghostty_snapshot_decoder_next(decoder.get()),
            GHOSTTY_NO_VALUE
        );
    }

    let mut retained_decoder = DecoderGuard::new_buf(encoded.as_slice());
    let retained_limit: usize = 1024;
    let retain = true;
    // SAFETY: Valid live decoder handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                retained_decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                (&raw const retained_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                retained_decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
                (&raw const retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }

    let mut retained_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: Valid live decoder handle.
    let rc =
        unsafe { ffi::ghostty_snapshot_decoder_decode(retained_decoder.get(), &mut retained_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    retained_decoder.free_now();
    let retained = TermGuard::from_raw(retained_raw);

    // SAFETY: Valid live terminal handle.
    unsafe {
        let mut retained_terminal_limit: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                retained.get(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&raw mut retained_terminal_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(retained_terminal_limit, retained_limit);

        let mut continuation_buf = [0u8; 16];
        let mut continuation_len: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                retained.get(),
                continuation_buf.as_mut_ptr(),
                continuation_buf.len(),
                &mut continuation_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&continuation_buf[..continuation_len], b"\x1b[31");

        let disabled: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_set(
                retained.get(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&raw const disabled).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                retained.get(),
                continuation_buf.as_mut_ptr(),
                continuation_buf.len(),
                &mut continuation_len,
            ),
            GHOSTTY_INVALID_VALUE
        );
        vt_write(retained.get(), b"m");
        let mut retained_ground = false;
        assert_eq!(
            ffi::ghostty_terminal_get(
                retained.get(),
                GHOSTTY_TERMINAL_DATA_VT_GROUND,
                (&raw mut retained_ground).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(retained_ground);
    }

    let limited = DecoderGuard::new_buf(encoded.as_slice());
    let limit: usize = 3;
    // SAFETY: Valid live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                limited.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                (&raw const limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut rejected: GhosttyTerminal = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_snapshot_decoder_decode(limited.get(), &mut rejected),
            GHOSTTY_LIMIT_EXCEEDED
        );
        assert!(rejected.is_null());
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                limited.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                (&raw const limit).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        let mut failed_offset: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                limited.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_SOURCE_OFFSET,
                (&raw mut failed_offset).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let disabled: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_set(
                source.get(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&raw const disabled).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut required: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_encode_buf(source.get(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn snapshot_decoder_retains_every_supported_continuation_class() {
    let cases: [(&str, &[u8], &[u8]); 6] = [
        ("ground", b"", b"X"),
        ("CSI", b"\x1b[31", b"mX"),
        ("OSC", b"\x1b]2;title", b"\x07"),
        ("DCS", b"\x1bP$qm", b"\x1b\\"),
        ("APC", b"\x1b_Ga=q;payload", b"\x1b\\"),
        ("UTF-8", &[0xF0, 0x9F], &[0x98, 0x84]),
    ];
    let limit: usize = 4096;
    let disabled: usize = 0;
    let retain = true;

    for (_name, prefix, suffix) in cases {
        let source = TermGuard::new(20, 4);
        // SAFETY: `source` is live.
        unsafe {
            assert_eq!(
                ffi::ghostty_terminal_set(
                    source.get(),
                    GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                    (&raw const limit).cast(),
                ),
                GHOSTTY_SUCCESS
            );
        }
        vt_write(source.get(), prefix);

        let snapshot = snapshot_encode_alloc(source.get());
        let mut decoder = DecoderGuard::new_buf(snapshot.as_slice());

        // SAFETY: `decoder` is live.
        unsafe {
            assert_eq!(
                ffi::ghostty_snapshot_decoder_set(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                    (&raw const limit).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_snapshot_decoder_set(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
                    (&raw const retain).cast(),
                ),
                GHOSTTY_SUCCESS
            );
        }

        let mut restored_raw: GhosttyTerminal = ptr::null_mut();
        // SAFETY: `decoder` is live.
        let rc = unsafe { ffi::ghostty_snapshot_decoder_decode(decoder.get(), &mut restored_raw) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        let restored = TermGuard::from_raw(restored_raw);
        decoder.free_now();

        // SAFETY: `source` and `restored` are live.
        unsafe {
            let mut restored_limit: usize = 0;
            assert_eq!(
                ffi::ghostty_terminal_get(
                    restored.get(),
                    GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                    (&raw mut restored_limit).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(restored_limit, limit);

            let mut continuation = [0u8; 4096];
            let mut continuation_len: usize = 0;
            assert_eq!(
                ffi::ghostty_terminal_continuation_buf(
                    restored.get(),
                    continuation.as_mut_ptr(),
                    continuation.len(),
                    &mut continuation_len,
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(&continuation[..continuation_len], prefix);

            assert_eq!(
                ffi::ghostty_terminal_set(
                    restored.get(),
                    GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                    (&raw const disabled).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_terminal_continuation_buf(
                    restored.get(),
                    continuation.as_mut_ptr(),
                    continuation.len(),
                    &mut continuation_len,
                ),
                GHOSTTY_INVALID_VALUE
            );
            vt_write(source.get(), suffix);
            vt_write(restored.get(), suffix);

            let mut source_ground = false;
            let mut restored_ground = false;
            assert_eq!(
                ffi::ghostty_terminal_get(
                    source.get(),
                    GHOSTTY_TERMINAL_DATA_VT_GROUND,
                    (&raw mut source_ground).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_terminal_get(
                    restored.get(),
                    GHOSTTY_TERMINAL_DATA_VT_GROUND,
                    (&raw mut restored_ground).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(source_ground);
            assert!(restored_ground);
        }

        let source_final = snapshot_encode_alloc(source.get());
        let restored_final = snapshot_encode_alloc(restored.get());
        assert_eq!(source_final.as_slice(), restored_final.as_slice());
    }
}

fn snapshot_encoding_accepts_an_untracked_ground_terminal() {
    let source = TermGuard::new(10, 3);

    // SAFETY: `source` is live.
    unsafe {
        let mut limit: usize = usize::MAX;
        assert_eq!(
            ffi::ghostty_terminal_get(
                source.get(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&raw mut limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(limit, 0);

        vt_write(source.get(), b"ground");
        let mut required: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_encode_buf(source.get(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );
        assert!(required > 0);

        vt_write(source.get(), b"\x1b[31");
        assert_eq!(
            ffi::ghostty_snapshot_encode_buf(source.get(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn snapshot_callbacks_stop_at_finish_and_map_io_failures() {
    struct WriteContext<'a> {
        destination: &'a mut [u8],
        offset: usize,
    }
    unsafe extern "C" fn write_cb(userdata: *mut c_void, data: *const u8, len: usize) -> bool {
        // SAFETY: `userdata` points to a live `WriteContext` for the duration of `encode`.
        let ctx = unsafe { &mut *userdata.cast::<WriteContext<'_>>() };
        if len > ctx.destination.len() - ctx.offset {
            return false;
        }
        // SAFETY: `data` is readable for `len` bytes.
        let src = unsafe { core::slice::from_raw_parts(data, len) };
        ctx.destination[ctx.offset..ctx.offset + len].copy_from_slice(src);
        ctx.offset += len;
        true
    }

    unsafe extern "C" fn fail_alloc(
        _ctx: *mut c_void,
        _len: usize,
        _align: u8,
        _ret_addr: usize,
    ) -> *mut c_void {
        ptr::null_mut()
    }
    unsafe extern "C" fn fail_writer(_: *mut c_void, _: *const u8, _: usize) -> bool {
        false
    }

    struct ReadContext<'a> {
        source: &'a [u8],
        offset: usize,
    }
    unsafe extern "C" fn read_cb(
        userdata: *mut c_void,
        destination: *mut u8,
        capacity: usize,
        out_read: *mut u64,
    ) -> bool {
        // SAFETY: `userdata` points to a live `ReadContext` for the duration of `decode`.
        let ctx = unsafe { &mut *userdata.cast::<ReadContext<'_>>() };
        let remaining = &ctx.source[ctx.offset..];
        let len = remaining.len().min(capacity).min(3);
        // SAFETY: `destination` is writable for `len` bytes and `out_read` is valid.
        unsafe {
            ptr::copy_nonoverlapping(remaining.as_ptr(), destination, len);
            *out_read = len as u64;
        }
        ctx.offset += len;
        true
    }
    unsafe extern "C" fn fail_reader(_: *mut c_void, _: *mut u8, _: usize, _: *mut u64) -> bool {
        false
    }
    unsafe extern "C" fn eof_reader(
        _: *mut c_void,
        _: *mut u8,
        _: usize,
        out_read: *mut u64,
    ) -> bool {
        // SAFETY: `out_read` is valid writable storage provided by the decoder.
        unsafe { *out_read = 0 };
        true
    }
    unsafe extern "C" fn invalid_reader(
        _: *mut c_void,
        _: *mut u8,
        capacity: usize,
        out_read: *mut u64,
    ) -> bool {
        // SAFETY: `out_read` is valid writable storage provided by the decoder.
        unsafe { *out_read = (capacity + 1) as u64 };
        true
    }

    let source = TermGuard::new(10, 3);
    test_enable_continuation(source.get());
    vt_write(source.get(), b"callback");

    let mut required: usize = 0;
    // SAFETY: `source` is live.
    let rc = unsafe {
        ffi::ghostty_snapshot_encode_buf(source.get(), ptr::null_mut(), 0, &mut required)
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);

    let mut buffer_encoded = vec![0u8; required];
    let mut buffer_written: usize = 0;
    // SAFETY: `buffer_encoded` is writable for `required` bytes.
    let rc = unsafe {
        ffi::ghostty_snapshot_encode_buf(
            source.get(),
            buffer_encoded.as_mut_ptr(),
            buffer_encoded.len(),
            &mut buffer_written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(buffer_written, required);

    let mut short = [0xAAu8; 10];
    let mut short_required: usize = 0;
    // SAFETY: `short` is writable for 10 bytes.
    let rc = unsafe {
        ffi::ghostty_snapshot_encode_buf(
            source.get(),
            short.as_mut_ptr(),
            short.len(),
            &mut short_required,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert_eq!(short_required, required);
    assert_eq!(&short[..8], b"GHOSTSNP");

    let mut encoded = vec![0u8; required];
    {
        let mut write_context = WriteContext {
            destination: &mut encoded,
            offset: 0,
        };
        let writer = GhosttyWriter {
            write: Some(write_cb),
            userdata: (&raw mut write_context).cast(),
        };
        // SAFETY: `write_context` outlives the synchronous `encode` call.
        let rc = unsafe { ffi::ghostty_snapshot_encode(source.get(), writer) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_eq!(write_context.offset, required);
    }
    assert_eq!(buffer_encoded, encoded);

    let fail_vtable = GhosttyAllocatorVtable {
        alloc: Some(fail_alloc),
        resize: None,
        remap: None,
        free: None,
        reserved: [ptr::null_mut(); 4],
    };
    let fail_allocator = GhosttyAllocator {
        ctx: ptr::null_mut(),
        vtable: &fail_vtable,
    };
    let mut failed_ptr: *mut u8 = ptr::null_mut();
    let mut failed_len: usize = 99;
    // SAFETY: `fail_allocator` and its vtable outlive the call.
    let rc = unsafe {
        ffi::ghostty_snapshot_encode_alloc(
            source.get(),
            &fail_allocator,
            &mut failed_ptr,
            &mut failed_len,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_MEMORY);
    assert!(failed_ptr.is_null());
    assert_eq!(failed_len, 0);

    // SAFETY: `fail_writer` returns false without touching userdata.
    let rc = unsafe {
        ffi::ghostty_snapshot_encode(
            source.get(),
            GhosttyWriter {
                write: Some(fail_writer),
                userdata: ptr::null_mut(),
            },
        )
    };
    assert_eq!(rc, GHOSTTY_IO_ERROR);

    let mut combined = Vec::with_capacity(encoded.len() + 4);
    combined.extend_from_slice(&encoded);
    combined.extend_from_slice(b"tail");

    let mut read_context = ReadContext {
        source: &combined,
        offset: 0,
    };
    let decoder = DecoderGuard::new_reader(GhosttyReader {
        read: Some(read_cb),
        userdata: (&raw mut read_context).cast(),
    });
    let mut restored_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `read_context` remains live while `decoder` decodes.
    let rc = unsafe { ffi::ghostty_snapshot_decoder_decode(decoder.get(), &mut restored_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let _restored = TermGuard::from_raw(restored_raw);
    assert_eq!(read_context.offset, encoded.len());
    assert_eq!(&read_context.source[read_context.offset..], b"tail");

    let failed_decoder = DecoderGuard::new_reader(GhosttyReader {
        read: Some(fail_reader),
        userdata: ptr::null_mut(),
    });
    let mut failed_terminal: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `failed_decoder` is live.
    let rc =
        unsafe { ffi::ghostty_snapshot_decoder_decode(failed_decoder.get(), &mut failed_terminal) };
    assert_eq!(rc, GHOSTTY_IO_ERROR);

    let eof_decoder = DecoderGuard::new_reader(GhosttyReader {
        read: Some(eof_reader),
        userdata: ptr::null_mut(),
    });
    // SAFETY: `eof_decoder` is live.
    let rc =
        unsafe { ffi::ghostty_snapshot_decoder_decode(eof_decoder.get(), &mut failed_terminal) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);

    let invalid_decoder = DecoderGuard::new_reader(GhosttyReader {
        read: Some(invalid_reader),
        userdata: ptr::null_mut(),
    });
    // SAFETY: `invalid_decoder` is live.
    let rc = unsafe {
        ffi::ghostty_snapshot_decoder_decode(invalid_decoder.get(), &mut failed_terminal)
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn snapshot_decoder_compresses_history_when_requested() {
    let source = TermGuard::new(215, 2);
    let unlimited: usize = usize::MAX;
    // SAFETY: `source` is live.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            source.get(),
            GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
            (&raw const unlimited).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    for _ in 0..500 {
        vt_write(source.get(), b"x\r\n");
    }

    let mut source_total_rows: usize = 0;
    // SAFETY: `source` is live.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            source.get(),
            GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
            (&raw mut source_total_rows).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    let encoded = snapshot_encode_alloc(source.get());

    for compress in [false, true] {
        let decoder = DecoderGuard::new_buf(encoded.as_slice());
        // SAFETY: `decoder` is live.
        unsafe {
            assert_eq!(
                ffi::ghostty_snapshot_decoder_set(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY,
                    (&raw const compress).cast(),
                ),
                GHOSTTY_SUCCESS
            );
        }

        let mut restored_raw: GhosttyTerminal = ptr::null_mut();
        // SAFETY: `decoder` is live.
        let rc = unsafe { ffi::ghostty_snapshot_decoder_decode(decoder.get(), &mut restored_raw) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        let restored = TermGuard::from_raw(restored_raw);

        // SAFETY: `decoder` and `restored` are live.
        unsafe {
            // Options freeze once decoding starts, but remain readable.
            assert_eq!(
                ffi::ghostty_snapshot_decoder_set(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY,
                    (&raw const compress).cast(),
                ),
                GHOSTTY_INVALID_VALUE
            );
            let mut actual = !compress;
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY,
                    (&raw mut actual).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(actual, compress);

            let mut restored_total_rows: usize = 0;
            assert_eq!(
                ffi::ghostty_terminal_get(
                    restored.get(),
                    GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
                    (&raw mut restored_total_rows).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(restored_total_rows, source_total_rows);

            let mut usage = core::mem::zeroed::<GhosttyTerminalMemoryUsage>();
            usage.size = size_of::<GhosttyTerminalMemoryUsage>();
            assert_eq!(
                ffi::ghostty_terminal_get(
                    restored.get(),
                    GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                    (&raw mut usage).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(usage.primary_pages > 1);
            if usage.compression_supported {
                if compress {
                    assert!(usage.primary_compressed_pages > 0);
                } else {
                    assert_eq!(usage.primary_compressed_pages, 0);
                }
            }
        }
    }
}

fn snapshot_incremental_decoder_exposes_ready_and_page_progress() {
    let source = TermGuard::new(215, 2);
    test_enable_continuation(source.get());
    let unlimited: usize = usize::MAX;
    // SAFETY: `source` is live.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            source.get(),
            GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
            (&raw const unlimited).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    for _ in 0..500 {
        vt_write(source.get(), b"x\r\n");
    }
    let ready_continuation = b"\x1b]2;ready";
    vt_write(source.get(), ready_continuation);

    let encoded = snapshot_encode_alloc(source.get());
    let decoder = DecoderGuard::new_buf(encoded.as_slice());

    let retained_limit: usize = 1024;
    let retain = true;
    // SAFETY: `decoder` is live.
    unsafe {
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES,
                (&raw const retained_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
                (&raw const retain).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }

    let mut restored_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `decoder` is live.
    let rc = unsafe { ffi::ghostty_snapshot_decoder_ready(decoder.get(), &mut restored_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let restored = TermGuard::from_raw(restored_raw);

    // SAFETY: `decoder`, `source`, and `restored` are live.
    unsafe {
        let mut restored_limit: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                restored.get(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&raw mut restored_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(restored_limit, retained_limit);

        let mut ready_buf = [0u8; 32];
        let mut ready_len: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                restored.get(),
                ready_buf.as_mut_ptr(),
                ready_buf.len(),
                &mut ready_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&ready_buf[..ready_len], ready_continuation);

        let mut history_rows: u64 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_PRIMARY,
                (&raw mut history_rows).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(history_rows > 0);

        let mut page_count: usize = 0;
        loop {
            let result = ffi::ghostty_snapshot_decoder_next(decoder.get());
            if result == GHOSTTY_NO_VALUE {
                break;
            }
            assert_eq!(result, GHOSTTY_SUCCESS);
            page_count += 1;

            let mut screen = GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
            let mut rows: usize = 0;
            let mut remaining: u32 = 0;
            let keys = [
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_SCREEN,
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS,
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_REMAINING,
            ];
            let mut values: [*mut c_void; 3] = [
                (&raw mut screen).cast(),
                (&raw mut rows).cast(),
                (&raw mut remaining).cast(),
            ];
            let mut written: usize = 0;
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get_multi(
                    decoder.get(),
                    keys.len(),
                    keys.as_ptr(),
                    values.as_mut_ptr(),
                    &mut written,
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(written, keys.len());
            assert_eq!(screen, GHOSTTY_TERMINAL_SCREEN_PRIMARY);
            assert!(rows > 0);
        }
        assert!(page_count > 0);

        let mut rows: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS,
                (&raw mut rows).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_snapshot_decoder_next(decoder.get()),
            GHOSTTY_NO_VALUE
        );

        let mut source_total: usize = 0;
        let mut restored_total: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                source.get(),
                GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
                (&raw mut source_total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                restored.get(),
                GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
                (&raw mut restored_total).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(restored_total, source_total);
    }

    let dropped_decoder = DecoderGuard::new_buf(encoded.as_slice());
    let mut dropped_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `dropped_decoder` is live.
    let rc =
        unsafe { ffi::ghostty_snapshot_decoder_ready(dropped_decoder.get(), &mut dropped_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let dropped = TermGuard::from_raw(dropped_raw);

    // SAFETY: `dropped` and `dropped_decoder` are live.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(dropped.get(), 214, 2, 0, 0),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_snapshot_decoder_next(dropped_decoder.get()),
            GHOSTTY_SUCCESS
        );
        let mut dropped_rows: usize = 1;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                dropped_decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS,
                (&raw mut dropped_rows).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(dropped_rows, 0);
        while ffi::ghostty_snapshot_decoder_next(dropped_decoder.get()) == GHOSTTY_SUCCESS {}
        assert_eq!(
            ffi::ghostty_snapshot_decoder_next(dropped_decoder.get()),
            GHOSTTY_NO_VALUE
        );
    }
}

fn collect_placement_render_info(
    term: GhosttyTerminal,
) -> BTreeMap<(u32, u32), GhosttyKittyGraphicsPlacementRenderInfo> {
    let mut result = BTreeMap::new();
    // SAFETY: `term` is live and all output pointers match key types.
    unsafe {
        let mut graphics: GhosttyKittyGraphics = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_terminal_get(
                term,
                GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                (&raw mut graphics).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut iter_raw: GhosttyKittyGraphicsPlacementIterator = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_kitty_graphics_placement_iterator_new(ptr::null(), &mut iter_raw),
            GHOSTTY_SUCCESS
        );
        let iter = KittyPlacementIterGuard(iter_raw);
        assert_eq!(
            ffi::ghostty_kitty_graphics_get(
                graphics,
                GHOSTTY_KITTY_GRAPHICS_DATA_PLACEMENT_ITERATOR,
                (&raw mut iter_raw).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        while ffi::ghostty_kitty_graphics_placement_next(iter.0) {
            let mut image_id: u32 = 0;
            let mut placement_id: u32 = 0;
            assert_eq!(
                ffi::ghostty_kitty_graphics_placement_get(
                    iter.0,
                    GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_IMAGE_ID,
                    (&raw mut image_id).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_kitty_graphics_placement_get(
                    iter.0,
                    GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_PLACEMENT_ID,
                    (&raw mut placement_id).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            let img = ffi::ghostty_kitty_graphics_image(graphics, image_id);
            let mut info = core::mem::zeroed::<GhosttyKittyGraphicsPlacementRenderInfo>();
            info.size = size_of::<GhosttyKittyGraphicsPlacementRenderInfo>();
            assert_eq!(
                ffi::ghostty_kitty_graphics_placement_render_info(iter.0, img, term, &mut info),
                GHOSTTY_SUCCESS
            );
            result.insert((image_id, placement_id), info);
        }
    }
    result
}

fn assert_render_info_eq(
    a: &GhosttyKittyGraphicsPlacementRenderInfo,
    b: &GhosttyKittyGraphicsPlacementRenderInfo,
) {
    assert_eq!(a.size, b.size);
    assert_eq!(a.pixel_width, b.pixel_width);
    assert_eq!(a.pixel_height, b.pixel_height);
    assert_eq!(a.grid_cols, b.grid_cols);
    assert_eq!(a.grid_rows, b.grid_rows);
    assert_eq!(a.viewport_col, b.viewport_col);
    assert_eq!(a.viewport_row, b.viewport_row);
    assert_eq!(a.viewport_visible, b.viewport_visible);
    assert_eq!(a.source_x, b.source_x);
    assert_eq!(a.source_y, b.source_y);
    assert_eq!(a.source_width, b.source_width);
    assert_eq!(a.source_height, b.source_height);
}

fn snapshot_decoder_restores_kitty_graphics_images_and_reports_their_payloads() {
    if !kitty_graphics_enabled() {
        return;
    }
    let source = TermGuard::new(20, 5);
    // SAFETY: `source` is live.
    let rc = unsafe { ffi::ghostty_terminal_resize(source.get(), 20, 5, 10, 20) };
    assert_eq!(rc, GHOSTTY_SUCCESS);

    let commands = concat!(
        "\x1b_Ga=T,f=24,i=1,p=1,s=1,v=2,c=4,r=2,q=2;////////\x1b\\",
        "\x1b_Ga=T,f=32,i=2,p=3,s=2,v=1,x=1,w=1,X=3,Y=4,z=-1,q=2;AAAA/wAAAP8=\x1b\\"
    );
    vt_write(source.get(), commands.as_bytes());

    let encoded = snapshot_encode_alloc(source.get());
    let decoder = DecoderGuard::new_buf(encoded.as_slice());

    let limit: u64 = 1024 * 1024;
    // SAFETY: `decoder` is live.
    unsafe {
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw const limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut limit_out: u64 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw mut limit_out).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(limit_out, limit);

        let mut images: u32 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_PRIMARY,
                (&raw mut images).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }

    let mut restored_raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `decoder` is live.
    let rc = unsafe { ffi::ghostty_snapshot_decoder_ready(decoder.get(), &mut restored_raw) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let restored = TermGuard::from_raw(restored_raw);

    let mut pending_bytes: u64 = 0;
    // SAFETY: `decoder` and `restored` are live.
    unsafe {
        let mut images: u32 = 0;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_PRIMARY,
                (&raw mut images).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(images, 2);

        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_PRIMARY,
                (&raw mut pending_bytes).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(pending_bytes, 6 + 8);

        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_ALTERNATE,
                (&raw mut images).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut restored_limit: u64 = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                restored.get(),
                GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw mut restored_limit).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(restored_limit, limit);
    }

    let expected = collect_placement_render_info(source.get());
    let actual = collect_placement_render_info(restored.get());
    assert_eq!(expected.len(), 2);
    assert_eq!(actual.len(), expected.len());
    for (key, exp_info) in &expected {
        let act_info = actual.get(key).expect("restored placement key missing");
        assert_render_info_eq(exp_info, act_info);
    }

    // SAFETY: `decoder` and `restored` are live.
    unsafe {
        let mut kind = GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_PAGE;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_get(
                decoder.get(),
                GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND,
                (&raw mut kind).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let mut attached: u64 = 0;
        for _ in 0..2 {
            assert_eq!(
                ffi::ghostty_snapshot_decoder_next(decoder.get()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND,
                    (&raw mut kind).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(kind, GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_IMAGE);

            let mut screen = GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
            let mut image_id: u32 = 0;
            let mut frame: u32 = 0;
            let mut bytes: usize = 0;
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_SCREEN,
                    (&raw mut screen).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_ID,
                    (&raw mut image_id).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_FRAME,
                    (&raw mut frame).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_BYTES,
                    (&raw mut bytes).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(screen, GHOSTTY_TERMINAL_SCREEN_PRIMARY);
            assert!(image_id == 1 || image_id == 2);
            assert_eq!(frame, 1);
            attached += bytes as u64;

            let mut rows: usize = 0;
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS,
                    (&raw mut rows).cast(),
                ),
                GHOSTTY_NO_VALUE
            );
        }
        assert_eq!(attached, pending_bytes);

        loop {
            let result = ffi::ghostty_snapshot_decoder_next(decoder.get());
            if result == GHOSTTY_NO_VALUE {
                break;
            }
            assert_eq!(result, GHOSTTY_SUCCESS);
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND,
                    (&raw mut kind).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(kind, GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_PAGE);
            let mut image_id: u32 = 0;
            assert_eq!(
                ffi::ghostty_snapshot_decoder_get(
                    decoder.get(),
                    GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_ID,
                    (&raw mut image_id).cast(),
                ),
                GHOSTTY_NO_VALUE
            );
        }

        let mut graphics: GhosttyKittyGraphics = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_terminal_get(
                restored.get(),
                GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                (&raw mut graphics).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let img2 = ffi::ghostty_kitty_graphics_image(graphics, 2);
        assert!(!img2.is_null());
        let mut pixels = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_kitty_graphics_image_get(
                img2,
                GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_PIXELS,
                (&raw mut pixels).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!pixels.ptr.is_null());
        let pixel_slice = core::slice::from_raw_parts(pixels.ptr, pixels.len);
        assert_eq!(pixel_slice, &[0, 0, 0, 255, 0, 0, 0, 255]);
    }
}

// ---------------------------------------------------------------------------
// Case registry
// ---------------------------------------------------------------------------

pub fn cases() -> Vec<Case> {
    vec![
        // render.zig (63)
        Case {
            id: "c_abi::render::new_free",
            run: render_new_free,
        },
        Case {
            id: "c_abi::render::free_null",
            run: render_free_null,
        },
        Case {
            id: "c_abi::render::update_invalid_value",
            run: render_update_invalid_value,
        },
        Case {
            id: "c_abi::render::begin_end_update_invalid_value",
            run: render_begin_end_update_invalid_value,
        },
        Case {
            id: "c_abi::render::begin_end_update",
            run: render_begin_end_update,
        },
        Case {
            id: "c_abi::render::get_invalid_value",
            run: render_get_invalid_value,
        },
        Case {
            id: "c_abi::render::get_invalid_data",
            run: render_get_invalid_data,
        },
        Case {
            id: "c_abi::render::aggregate_get_invalid_value",
            run: render_aggregate_get_invalid_value,
        },
        Case {
            id: "c_abi::render::get_set_dirty_invalid_value",
            run: render_get_set_dirty_invalid_value,
        },
        Case {
            id: "c_abi::render::get_set_dirty",
            run: render_get_set_dirty,
        },
        Case {
            id: "c_abi::render::clean",
            run: render_clean,
        },
        Case {
            id: "c_abi::render::set_null_value",
            run: render_set_null_value,
        },
        Case {
            id: "c_abi::render::row_iterator_get_invalid_value",
            run: render_row_iterator_get_invalid_value,
        },
        Case {
            id: "c_abi::render::row_iterator_new_free",
            run: render_row_iterator_new_free,
        },
        Case {
            id: "c_abi::render::row_iterator_free_null",
            run: render_row_iterator_free_null,
        },
        Case {
            id: "c_abi::render::row_iterator_next_null",
            run: render_row_iterator_next_null,
        },
        Case {
            id: "c_abi::render::row_get_null",
            run: render_row_get_null,
        },
        Case {
            id: "c_abi::render::row_get_invalid_data",
            run: render_row_get_invalid_data,
        },
        Case {
            id: "c_abi::render::row_set_null",
            run: render_row_set_null,
        },
        Case {
            id: "c_abi::render::row_set_before_iteration",
            run: render_row_set_before_iteration,
        },
        Case {
            id: "c_abi::render::row_get_before_iteration",
            run: render_row_get_before_iteration,
        },
        Case {
            id: "c_abi::render::row_get_set_dirty",
            run: render_row_get_set_dirty,
        },
        Case {
            id: "c_abi::render::row_get_selection",
            run: render_row_get_selection,
        },
        Case {
            id: "c_abi::render::row_get_cells_raw",
            run: render_row_get_cells_raw,
        },
        Case {
            id: "c_abi::render::row_cells_get_selected",
            run: render_row_cells_get_selected,
        },
        Case {
            id: "c_abi::render::row_cells_get_has_styling",
            run: render_row_cells_get_has_styling,
        },
        Case {
            id: "c_abi::render::row_cells_get_graphemes_utf8",
            run: render_row_cells_get_graphemes_utf8,
        },
        Case {
            id: "c_abi::render::row_cells_get_graphemes_buf",
            run: render_row_cells_get_graphemes_buf,
        },
        Case {
            id: "c_abi::render::row_iterator_next",
            run: render_row_iterator_next,
        },
        Case {
            id: "c_abi::render::row_iterator_next_dirty",
            run: render_row_iterator_next_dirty,
        },
        Case {
            id: "c_abi::render::update",
            run: render_update,
        },
        Case {
            id: "c_abi::render::colors_data_get",
            run: render_colors_data_get,
        },
        Case {
            id: "c_abi::render::cursor_data_get_matches_scalar_getters",
            run: render_cursor_data_get_matches_scalar_getters,
        },
        Case {
            id: "c_abi::render::cursor_data_get_without_viewport",
            run: render_cursor_data_get_without_viewport,
        },
        Case {
            id: "c_abi::render::cursor_data_get_size_rule",
            run: render_cursor_data_get_size_rule,
        },
        Case {
            id: "c_abi::render::absent_cursor_values_return_no_value",
            run: render_absent_cursor_values_return_no_value,
        },
        Case {
            id: "c_abi::render::row_cells_bg_color_no_background",
            run: render_row_cells_bg_color_no_background,
        },
        Case {
            id: "c_abi::render::row_cells_bg_color_from_style",
            run: render_row_cells_bg_color_from_style,
        },
        Case {
            id: "c_abi::render::row_cells_bg_color_from_content_tag",
            run: render_row_cells_bg_color_from_content_tag,
        },
        Case {
            id: "c_abi::render::row_cells_fg_color_no_foreground",
            run: render_row_cells_fg_color_no_foreground,
        },
        Case {
            id: "c_abi::render::row_cells_fg_color_from_style",
            run: render_row_cells_fg_color_from_style,
        },
        Case {
            id: "c_abi::render::colors_data_get_size_rule",
            run: render_colors_data_get_size_rule,
        },
        Case {
            id: "c_abi::render::get_multi_success",
            run: render_get_multi_success,
        },
        Case {
            id: "c_abi::render::get_multi_null_returns_invalid_value",
            run: render_get_multi_null_returns_invalid_value,
        },
        Case {
            id: "c_abi::render::row_get_multi_success",
            run: render_row_get_multi_success,
        },
        Case {
            id: "c_abi::render::row_get_multi_null_returns_invalid_value",
            run: render_row_get_multi_null_returns_invalid_value,
        },
        Case {
            id: "c_abi::render::row_cells_get_multi_success",
            run: render_row_cells_get_multi_success,
        },
        Case {
            id: "c_abi::render::row_cells_get_multi_null_returns_invalid_value",
            run: render_row_cells_get_multi_null_returns_invalid_value,
        },
        Case {
            id: "c_abi::render::overscan_request_applies_on_the_next_update",
            run: render_overscan_request_applies_on_the_next_update,
        },
        Case {
            id: "c_abi::render::overscan_option_roundtrip",
            run: render_overscan_option_roundtrip,
        },
        Case {
            id: "c_abi::render::overscan_clamps_to_existing_rows",
            run: render_overscan_clamps_to_existing_rows,
        },
        Case {
            id: "c_abi::render::row_iterator_unchanged_without_overscan",
            run: render_row_iterator_unchanged_without_overscan,
        },
        Case {
            id: "c_abi::render::row_iterator_covers_overscan",
            run: render_row_iterator_covers_overscan,
        },
        Case {
            id: "c_abi::render::row_iterator_overscan_at_the_bottom",
            run: render_row_iterator_overscan_at_the_bottom,
        },
        Case {
            id: "c_abi::render::row_ids_stable_across_scroll",
            run: render_row_ids_stable_across_scroll,
        },
        Case {
            id: "c_abi::render::row_id_without_overscan",
            run: render_row_id_without_overscan,
        },
        Case {
            id: "c_abi::render::overscan_invalid_values",
            run: render_overscan_invalid_values,
        },
        Case {
            id: "c_abi::render::overscan_get_multi_and_row_get_multi",
            run: render_overscan_get_multi_and_row_get_multi,
        },
        Case {
            id: "c_abi::render::image_iterator_new_free",
            run: render_image_iterator_new_free,
        },
        Case {
            id: "c_abi::render::image_iterator_kitty_virtual_placement",
            run: render_image_iterator_kitty_virtual_placement,
        },
        Case {
            id: "c_abi::render::image_iterator_kitty_fixed_placement",
            run: render_image_iterator_kitty_fixed_placement,
        },
        Case {
            id: "c_abi::render::image_iterator_fixed_placement_above_the_viewport",
            run: render_image_iterator_fixed_placement_above_the_viewport,
        },
        Case {
            id: "c_abi::render::image_placements_generation",
            run: render_image_placements_generation,
        },
        // search.zig (18)
        Case {
            id: "c_abi::search::lifecycle_and_run_to_complete",
            run: search_lifecycle_and_run_to_complete,
        },
        Case {
            id: "c_abi::search::tick_reports_feed_required_before_first_feed",
            run: search_tick_reports_feed_required_before_first_feed,
        },
        Case {
            id: "c_abi::search::feed_after_write_updates_results",
            run: search_feed_after_write_updates_results,
        },
        Case {
            id: "c_abi::search::alt_screen_flip_and_return_retains_results",
            run: search_alt_screen_flip_and_return_retains_results,
        },
        Case {
            id: "c_abi::search::select_wraps_in_both_directions",
            run: search_select_wraps_in_both_directions,
        },
        Case {
            id: "c_abi::search::select_with_no_matches_returns_no_value",
            run: search_select_with_no_matches_returns_no_value,
        },
        Case {
            id: "c_abi::search::former_select_option_keys_are_unsupported",
            run: search_former_select_option_keys_are_unsupported,
        },
        Case {
            id: "c_abi::search::select_scroll_option",
            run: search_select_scroll_option,
        },
        Case {
            id: "c_abi::search::selection_dropped_when_reset_prunes_results",
            run: search_selection_dropped_when_reset_prunes_results,
        },
        Case {
            id: "c_abi::search::matches_buffer_semantics",
            run: search_matches_buffer_semantics,
        },
        Case {
            id: "c_abi::search::get_multi_returns_first_failing_index",
            run: search_get_multi_returns_first_failing_index,
        },
        Case {
            id: "c_abi::search::new_validates_options",
            run: search_new_validates_options,
        },
        Case {
            id: "c_abi::search::without_a_needle_is_idle",
            run: search_without_a_needle_is_idle,
        },
        Case {
            id: "c_abi::search::needle_change_and_clear",
            run: search_needle_change_and_clear,
        },
        Case {
            id: "c_abi::search::free_after_terminal_free",
            run: search_free_after_terminal_free,
        },
        Case {
            id: "c_abi::search::tick_after_terminal_free_with_history",
            run: search_tick_after_terminal_free_with_history,
        },
        Case {
            id: "c_abi::search::freed_before_terminal_detaches_from_the_registry",
            run: search_freed_before_terminal_detaches_from_the_registry,
        },
        Case {
            id: "c_abi::search::free_null",
            run: search_free_null,
        },
        // selection_gesture.zig (19)
        Case {
            id: "c_abi::selection_gesture::lifecycle_and_get",
            run: selection_gesture_lifecycle_and_get,
        },
        Case {
            id: "c_abi::selection_gesture::get_multi",
            run: selection_gesture_get_multi,
        },
        Case {
            id: "c_abi::selection_gesture::get_multi_returns_first_failing_index",
            run: selection_gesture_get_multi_returns_first_failing_index,
        },
        Case {
            id: "c_abi::selection_gesture::event_set_clear_and_free",
            run: selection_gesture_event_set_clear_and_free,
        },
        Case {
            id: "c_abi::selection_gesture::event_copies_clears_and_frees_codepoints",
            run: selection_gesture_event_copies_clears_and_frees_codepoints,
        },
        Case {
            id: "c_abi::selection_gesture::event_behaviors",
            run: selection_gesture_event_behaviors,
        },
        Case {
            id: "c_abi::selection_gesture::event_applies_press",
            run: selection_gesture_event_applies_press,
        },
        Case {
            id: "c_abi::selection_gesture::event_press_requires_ref",
            run: selection_gesture_event_press_requires_ref,
        },
        Case {
            id: "c_abi::selection_gesture::event_null_output_still_reports_no_selection",
            run: selection_gesture_event_null_output_still_reports_no_selection,
        },
        Case {
            id: "c_abi::selection_gesture::event_applies_release",
            run: selection_gesture_event_applies_release,
        },
        Case {
            id: "c_abi::selection_gesture::release_without_ref_marks_dragged",
            run: selection_gesture_release_without_ref_marks_dragged,
        },
        Case {
            id: "c_abi::selection_gesture::event_applies_drag",
            run: selection_gesture_event_applies_drag,
        },
        Case {
            id: "c_abi::selection_gesture::drag_requires_ref_and_geometry",
            run: selection_gesture_drag_requires_ref_and_geometry,
        },
        Case {
            id: "c_abi::selection_gesture::event_applies_autoscroll_tick",
            run: selection_gesture_event_applies_autoscroll_tick,
        },
        Case {
            id: "c_abi::selection_gesture::autoscroll_tick_requires_viewport_and_geometry",
            run: selection_gesture_autoscroll_tick_requires_viewport_and_geometry,
        },
        Case {
            id: "c_abi::selection_gesture::event_applies_deep_press",
            run: selection_gesture_event_applies_deep_press,
        },
        Case {
            id: "c_abi::selection_gesture::deep_press_without_active_anchor_returns_no_value",
            run: selection_gesture_deep_press_without_active_anchor_returns_no_value,
        },
        Case {
            id: "c_abi::selection_gesture::free_null",
            run: selection_gesture_free_null,
        },
        Case {
            id: "c_abi::selection_gesture::event_free_null",
            run: selection_gesture_event_free_null,
        },
        // snapshot.zig (8)
        Case {
            id: "c_abi::snapshot::decoder_option_and_empty_source",
            run: snapshot_decoder_option_and_empty_source,
        },
        Case {
            id: "c_abi::snapshot::full_round_trip_restores_continuation",
            run: snapshot_full_round_trip_restores_continuation,
        },
        Case {
            id: "c_abi::snapshot::decoder_retains_every_supported_continuation_class",
            run: snapshot_decoder_retains_every_supported_continuation_class,
        },
        Case {
            id: "c_abi::snapshot::encoding_accepts_an_untracked_ground_terminal",
            run: snapshot_encoding_accepts_an_untracked_ground_terminal,
        },
        Case {
            id: "c_abi::snapshot::callbacks_stop_at_finish_and_map_io_failures",
            run: snapshot_callbacks_stop_at_finish_and_map_io_failures,
        },
        Case {
            id: "c_abi::snapshot::decoder_compresses_history_when_requested",
            run: snapshot_decoder_compresses_history_when_requested,
        },
        Case {
            id: "c_abi::snapshot::incremental_decoder_exposes_ready_and_page_progress",
            run: snapshot_incremental_decoder_exposes_ready_and_page_progress,
        },
        Case {
            id: "c_abi::snapshot::decoder_restores_kitty_graphics_images_and_reports_their_payloads",
            run: snapshot_decoder_restores_kitty_graphics_images_and_reports_their_payloads,
        },
    ]
}
