//! Selection and selection-gesture C ABI implementations backed by `nd7term::selection`.
//!
//! Translated from Ghostty's `src/terminal/c/{selection,selection_gesture}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::ptr;

use nd7term::grid::{Page, Terminal};
use nd7term::selection::{
    DEFAULT_GESTURE_BEHAVIORS, DEFAULT_LINE_WHITESPACE, DEFAULT_WORD_BOUNDARIES,
    GestureAutoscrollTick, GestureDeepPress, GestureDrag, GestureGeometry, GesturePress,
    GestureRelease, ScreenPoint, SelectLineOptions, Selection, SelectionAdjust, SelectionGesture,
    SelectionGestureAutoscroll, SelectionGestureBehavior, SelectionOrder, select_all, select_line,
    select_output, select_word, select_word_between,
};

use crate::terminal_api::{TerminalHandle, resolve_point_to_screen_y, sized_input_check};
use crate::types::*;

/// Resolve a `GhosttyGridRef` belonging to `term`'s active screen into a `ScreenPoint`.
pub(crate) fn grid_ref_to_screen_point(
    term: &Terminal,
    gref: &GhosttyGridRef,
) -> Option<ScreenPoint> {
    if gref.node.is_null() || gref.x >= term.cols() {
        return None;
    }
    let sy = term.screen_y_from_page_ptr(gref.node.cast::<Page>(), gref.y)?;
    Some(ScreenPoint::new(sy, gref.x))
}

/// Convert a `ScreenPoint` on `term`'s active screen into a `GhosttyGridRef`.
pub(crate) fn screen_point_to_grid_ref(term: &Terminal, pt: ScreenPoint) -> Option<GhosttyGridRef> {
    if pt.x >= term.cols() {
        return None;
    }
    let (page, local_y) = term.resolve_screen_page(pt.y)?;
    Some(GhosttyGridRef {
        node: (page as *const Page).cast::<c_void>().cast_mut(),
        x: pt.x,
        y: local_y,
    })
}

/// Convert a `GhosttySelection` belonging to `term`'s active screen into a `Selection`.
pub(crate) fn selection_from_c(term: &Terminal, sel: &GhosttySelection) -> Option<Selection> {
    let start = grid_ref_to_screen_point(term, &sel.start)?;
    let end = grid_ref_to_screen_point(term, &sel.end)?;
    Some(Selection::new(start, end, sel.rectangle))
}

/// Convert a `Selection` on `term`'s active screen into a `GhosttySelection`.
pub(crate) fn selection_to_c(term: &Terminal, sel: Selection) -> Option<GhosttySelection> {
    let start = screen_point_to_grid_ref(term, sel.start)?;
    let end = screen_point_to_grid_ref(term, sel.end)?;
    Some(GhosttySelection {
        start,
        end,
        rectangle: sel.rectangle,
    })
}

/// Borrow a C `uint32_t` codepoint slice matching Ghostty's `codepointSlice`:
/// - `NULL` + `len == 0` -> `Ok(None)` (use default set)
/// - non-null + `len == 0` -> `Ok(Some(&[]))` (explicitly empty set)
/// - `NULL` + `len > 0` -> `Err(())` (`GHOSTTY_INVALID_VALUE`)
///
/// # Safety
/// If `ptr` is non-null and `len > 0`, `ptr` must be valid for `len` readable `u32` elements.
unsafe fn codepoint_slice<'a>(ptr: *const u32, len: usize) -> Result<Option<&'a [u32]>, ()> {
    if len == 0 {
        if ptr.is_null() {
            return Ok(None);
        }
        return Ok(Some(&[]));
    }
    if ptr.is_null() {
        return Err(());
    }
    // SAFETY: Caller guarantees `ptr` is readable for `len` elements.
    Ok(Some(unsafe { core::slice::from_raw_parts(ptr, len) }))
}

fn adjust_from_c(adj: GhosttySelectionAdjust) -> Option<SelectionAdjust> {
    match adj {
        GHOSTTY_SELECTION_ADJUST_LEFT => Some(SelectionAdjust::Left),
        GHOSTTY_SELECTION_ADJUST_RIGHT => Some(SelectionAdjust::Right),
        GHOSTTY_SELECTION_ADJUST_UP => Some(SelectionAdjust::Up),
        GHOSTTY_SELECTION_ADJUST_DOWN => Some(SelectionAdjust::Down),
        GHOSTTY_SELECTION_ADJUST_HOME => Some(SelectionAdjust::Home),
        GHOSTTY_SELECTION_ADJUST_END => Some(SelectionAdjust::End),
        GHOSTTY_SELECTION_ADJUST_PAGE_UP => Some(SelectionAdjust::PageUp),
        GHOSTTY_SELECTION_ADJUST_PAGE_DOWN => Some(SelectionAdjust::PageDown),
        GHOSTTY_SELECTION_ADJUST_BEGINNING_OF_LINE => Some(SelectionAdjust::BeginningOfLine),
        GHOSTTY_SELECTION_ADJUST_END_OF_LINE => Some(SelectionAdjust::EndOfLine),
        _ => None,
    }
}

fn order_from_c(ord: GhosttySelectionOrder) -> Option<SelectionOrder> {
    match ord {
        GHOSTTY_SELECTION_ORDER_FORWARD => Some(SelectionOrder::Forward),
        GHOSTTY_SELECTION_ORDER_REVERSE => Some(SelectionOrder::Reverse),
        GHOSTTY_SELECTION_ORDER_MIRRORED_FORWARD => Some(SelectionOrder::MirroredForward),
        GHOSTTY_SELECTION_ORDER_MIRRORED_REVERSE => Some(SelectionOrder::MirroredReverse),
        _ => None,
    }
}

fn order_to_c(ord: SelectionOrder) -> GhosttySelectionOrder {
    match ord {
        SelectionOrder::Forward => GHOSTTY_SELECTION_ORDER_FORWARD,
        SelectionOrder::Reverse => GHOSTTY_SELECTION_ORDER_REVERSE,
        SelectionOrder::MirroredForward => GHOSTTY_SELECTION_ORDER_MIRRORED_FORWARD,
        SelectionOrder::MirroredReverse => GHOSTTY_SELECTION_ORDER_MIRRORED_REVERSE,
    }
}

fn behavior_from_c(b: GhosttySelectionGestureBehavior) -> Option<SelectionGestureBehavior> {
    match b {
        GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL => Some(SelectionGestureBehavior::Cell),
        GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD => Some(SelectionGestureBehavior::Word),
        GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE => Some(SelectionGestureBehavior::Line),
        GHOSTTY_SELECTION_GESTURE_BEHAVIOR_OUTPUT => Some(SelectionGestureBehavior::Output),
        _ => None,
    }
}

fn behavior_to_c(b: SelectionGestureBehavior) -> GhosttySelectionGestureBehavior {
    match b {
        SelectionGestureBehavior::Cell => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL,
        SelectionGestureBehavior::Word => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
        SelectionGestureBehavior::Line => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE,
        SelectionGestureBehavior::Output => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_OUTPUT,
    }
}

fn autoscroll_to_c(a: SelectionGestureAutoscroll) -> GhosttySelectionGestureAutoscroll {
    match a {
        SelectionGestureAutoscroll::None => GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE,
        SelectionGestureAutoscroll::Up => GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_UP,
        SelectionGestureAutoscroll::Down => GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_DOWN,
    }
}

// ---------------------------------------------------------------------------
// Terminal selection helpers
// ---------------------------------------------------------------------------

/// Derive a word selection containing `options.ref`.
///
/// # Safety
/// `terminal`, `options`, and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_word(
    terminal: GhosttyTerminal,
    options: *const GhosttyTerminalSelectWordOptions,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if terminal.is_null() || options.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end =
        offset_of!(GhosttyTerminalSelectWordOptions, boundary_codepoints_len) + size_of::<usize>();
    // SAFETY: Caller passes a sized `GhosttyTerminalSelectWordOptions` struct.
    if !unsafe { sized_input_check(options, base_end) } {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `sized_input_check` verified fields up through `boundary_codepoints_len`.
    let (gref, cp_ptr, cp_len) = unsafe {
        (
            ptr::read(ptr::addr_of!((*options).r#ref)),
            ptr::read(ptr::addr_of!((*options).boundary_codepoints)),
            ptr::read(ptr::addr_of!((*options).boundary_codepoints_len)),
        )
    };
    // SAFETY: Caller guarantees `cp_ptr` is readable for `cp_len` when non-null.
    let Ok(bounds) = (unsafe { codepoint_slice(cp_ptr, cp_len) }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(pin) = grid_ref_to_screen_point(&handle.term, &gref) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(sel) = select_word(&handle.term, pin, bounds.unwrap_or(DEFAULT_WORD_BOUNDARIES))
    else {
        return GHOSTTY_NO_VALUE;
    };
    let Some(c_sel) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Derive a word selection starting at `options.start` and walking toward `options.end`.
///
/// # Safety
/// `terminal`, `options`, and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_word_between(
    terminal: GhosttyTerminal,
    options: *const GhosttyTerminalSelectWordBetweenOptions,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if terminal.is_null() || options.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end = offset_of!(
        GhosttyTerminalSelectWordBetweenOptions,
        boundary_codepoints_len
    ) + size_of::<usize>();
    // SAFETY: Caller passes a sized `GhosttyTerminalSelectWordBetweenOptions` struct.
    if !unsafe { sized_input_check(options, base_end) } {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `sized_input_check` verified fields up through `boundary_codepoints_len`.
    let (start_ref, end_ref, cp_ptr, cp_len) = unsafe {
        (
            ptr::read(ptr::addr_of!((*options).start)),
            ptr::read(ptr::addr_of!((*options).end)),
            ptr::read(ptr::addr_of!((*options).boundary_codepoints)),
            ptr::read(ptr::addr_of!((*options).boundary_codepoints_len)),
        )
    };
    // SAFETY: Caller guarantees `cp_ptr` is readable for `cp_len` when non-null.
    let Ok(bounds) = (unsafe { codepoint_slice(cp_ptr, cp_len) }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(start) = grid_ref_to_screen_point(&handle.term, &start_ref) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(end) = grid_ref_to_screen_point(&handle.term, &end_ref) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(sel) = select_word_between(
        &handle.term,
        start,
        end,
        bounds.unwrap_or(DEFAULT_WORD_BOUNDARIES),
    ) else {
        return GHOSTTY_NO_VALUE;
    };
    let Some(c_sel) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Derive a line selection spanning the logical line containing `options.ref`.
///
/// # Safety
/// `terminal`, `options`, and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_line(
    terminal: GhosttyTerminal,
    options: *const GhosttyTerminalSelectLineOptions,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if terminal.is_null() || options.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end =
        offset_of!(GhosttyTerminalSelectLineOptions, semantic_prompt_boundary) + size_of::<bool>();
    // SAFETY: Caller passes a sized `GhosttyTerminalSelectLineOptions` struct.
    if !unsafe { sized_input_check(options, base_end) } {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `sized_input_check` verified fields up through `semantic_prompt_boundary`.
    let (gref, ws_ptr, ws_len, semantic_prompt_boundary) = unsafe {
        (
            ptr::read(ptr::addr_of!((*options).r#ref)),
            ptr::read(ptr::addr_of!((*options).whitespace)),
            ptr::read(ptr::addr_of!((*options).whitespace_len)),
            ptr::read(ptr::addr_of!((*options).semantic_prompt_boundary)),
        )
    };
    // SAFETY: Caller guarantees `ws_ptr` is readable for `ws_len` when non-null.
    let Ok(ws) = (unsafe { codepoint_slice(ws_ptr, ws_len) }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(pin) = grid_ref_to_screen_point(&handle.term, &gref) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(sel) = select_line(
        &handle.term,
        SelectLineOptions {
            pin,
            whitespace: Some(ws.unwrap_or(DEFAULT_LINE_WHITESPACE)),
            semantic_prompt_boundary,
        },
    ) else {
        return GHOSTTY_NO_VALUE;
    };
    let Some(c_sel) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Derive a selection covering all non-whitespace content on the active screen.
///
/// # Safety
/// `terminal` and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_all(
    terminal: GhosttyTerminal,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if terminal.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(sel) = select_all(&handle.term) else {
        return GHOSTTY_NO_VALUE;
    };
    let Some(c_sel) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Derive a selection covering the semantic command output block containing `ref_`.
///
/// # Safety
/// `terminal`, `ref_`, and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_select_output(
    terminal: GhosttyTerminal,
    ref_: *const GhosttyGridRef,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if terminal.is_null() || ref_.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `ref_` is readable.
    let gref = unsafe { &*ref_ };
    let Some(pin) = grid_ref_to_screen_point(&handle.term, gref) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(sel) = select_output(&handle.term, pin) else {
        return GHOSTTY_NO_VALUE;
    };
    let Some(c_sel) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Mutate a selection snapshot's `end` endpoint according to `adjustment`.
///
/// # Safety
/// `terminal` and `selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_adjust(
    terminal: GhosttyTerminal,
    selection: *mut GhosttySelection,
    adjustment: GhosttySelectionAdjust,
) -> GhosttyResult {
    let Some(adj) = adjust_from_c(adjustment) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if terminal.is_null() || selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `selection` is readable and writable.
    let c_sel = unsafe { &mut *selection };
    let Some(mut sel) = selection_from_c(&handle.term, c_sel) else {
        return GHOSTTY_INVALID_VALUE;
    };
    sel.adjust(&handle.term, adj);
    let Some(updated) = selection_to_c(&handle.term, sel) else {
        return GHOSTTY_INVALID_VALUE;
    };
    *c_sel = updated;
    GHOSTTY_SUCCESS
}

/// Compute the orientation (`GhosttySelectionOrder`) of `selection`.
///
/// # Safety
/// `terminal`, `selection`, and `out_order` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_order(
    terminal: GhosttyTerminal,
    selection: *const GhosttySelection,
    out_order: *mut GhosttySelectionOrder,
) -> GhosttyResult {
    if terminal.is_null() || selection.is_null() || out_order.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `selection` is readable.
    let Some(sel) = selection_from_c(&handle.term, unsafe { &*selection }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out_order` is writable.
    unsafe { *out_order = order_to_c(sel.order()) };
    GHOSTTY_SUCCESS
}

/// Return a copy of `selection` normalized to `desired` orientation.
///
/// # Safety
/// `terminal`, `selection`, and `out_selection` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_ordered(
    terminal: GhosttyTerminal,
    selection: *const GhosttySelection,
    desired: GhosttySelectionOrder,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    let Some(desired_ord) = order_from_c(desired) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if terminal.is_null() || selection.is_null() || out_selection.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `selection` is readable.
    let Some(sel) = selection_from_c(&handle.term, unsafe { &*selection }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let ordered = sel.ordered(handle.term.cols(), desired_ord);
    let Some(c_sel) = selection_to_c(&handle.term, ordered) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out_selection` is writable.
    unsafe { *out_selection = c_sel };
    GHOSTTY_SUCCESS
}

/// Test whether `point` lies inside `selection`.
///
/// # Safety
/// `terminal`, `selection`, and `out_contains` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_contains(
    terminal: GhosttyTerminal,
    selection: *const GhosttySelection,
    point: GhosttyPoint,
    out_contains: *mut bool,
) -> GhosttyResult {
    if terminal.is_null() || selection.is_null() || out_contains.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `selection` is readable.
    let Some(sel) = selection_from_c(&handle.term, unsafe { &*selection }) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some((sy, x)) = resolve_point_to_screen_y(&handle.term, point) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let contains = sel.contains(handle.term.cols(), ScreenPoint::new(sy, x));
    // SAFETY: Caller guarantees `out_contains` is writable.
    unsafe { *out_contains = contains };
    GHOSTTY_SUCCESS
}

/// Compare two `GhosttySelection` snapshots for exact endpoint and rectangle equality.
///
/// # Safety
/// `terminal`, `a`, `b`, and `out_equal` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_selection_equal(
    terminal: GhosttyTerminal,
    a: *const GhosttySelection,
    b: *const GhosttySelection,
    out_equal: *mut bool,
) -> GhosttyResult {
    if terminal.is_null() || a.is_null() || b.is_null() || out_equal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `a` and `b` are readable.
    let (sa, sb) = unsafe { (&*a, &*b) };
    if sa.start.node.is_null()
        || sa.end.node.is_null()
        || sb.start.node.is_null()
        || sb.end.node.is_null()
    {
        return GHOSTTY_INVALID_VALUE;
    }
    let eq = sa.start.node == sb.start.node
        && sa.start.x == sb.start.x
        && sa.start.y == sb.start.y
        && sa.end.node == sb.end.node
        && sa.end.x == sb.end.x
        && sa.end.y == sb.end.y
        && sa.rectangle == sb.rectangle;
    // SAFETY: Caller guarantees `out_equal` is writable.
    unsafe { *out_equal = eq };
    GHOSTTY_SUCCESS
}

// ---------------------------------------------------------------------------
// SelectionGesture C ABI
// ---------------------------------------------------------------------------

struct SelectionGestureHandle {
    gesture: SelectionGesture,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GestureEventKind {
    Press,
    Release,
    Drag,
    AutoscrollTick,
    DeepPress,
}

struct SelectionGestureEventHandle {
    kind: GestureEventKind,
    grid_ref: Option<GhosttyGridRef>,
    xpos: f64,
    ypos: f64,
    repeat_distance: f64,
    time_ns: Option<i128>,
    repeat_interval_ns: u64,
    word_boundaries: Option<Vec<u32>>,
    behaviors: [SelectionGestureBehavior; 3],
    rectangle: bool,
    geometry: Option<GestureGeometry>,
    viewport: Option<GhosttyPointCoordinate>,
}

impl SelectionGestureEventHandle {
    fn new(kind: GestureEventKind) -> Self {
        Self {
            kind,
            grid_ref: None,
            xpos: 0.0,
            ypos: 0.0,
            repeat_distance: 0.0,
            time_ns: None,
            repeat_interval_ns: 0,
            word_boundaries: None,
            behaviors: DEFAULT_GESTURE_BEHAVIORS,
            rectangle: false,
            geometry: None,
            viewport: None,
        }
    }

    fn word_boundary_slice(&self) -> &[u32] {
        self.word_boundaries
            .as_deref()
            .unwrap_or(DEFAULT_WORD_BOUNDARIES)
    }
}

/// Allocate a new `GhosttySelectionGesture`.
///
/// # Safety
/// `out_gesture` must be valid writable storage when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_new(
    _allocator: *const GhosttyAllocator,
    out_gesture: *mut GhosttySelectionGesture,
) -> GhosttyResult {
    if out_gesture.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let raw = Box::into_raw(Box::new(SelectionGestureHandle {
        gesture: SelectionGesture::new(),
    }));
    // SAFETY: Caller guarantees `out_gesture` is writable.
    unsafe { *out_gesture = raw.cast::<GhosttySelectionGestureImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttySelectionGesture`, untracking its anchor on `terminal` if non-null.
///
/// # Safety
/// `gesture` must be NULL or a live handle from `ghostty_selection_gesture_new`;
/// `terminal` must be NULL or a live `GhosttyTerminal`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_free(
    gesture: GhosttySelectionGesture,
    terminal: GhosttyTerminal,
) {
    if gesture.is_null() {
        return;
    }
    // SAFETY: `gesture` was allocated by `Box::into_raw` in `ghostty_selection_gesture_new`.
    let mut handle = unsafe { Box::from_raw(gesture.cast::<SelectionGestureHandle>()) };
    if !terminal.is_null() {
        // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
        let term_handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
        handle.gesture.untrack_anchor(&mut term_handle.term);
    }
}

/// Cancel and reset a `GhosttySelectionGesture`.
///
/// # Safety
/// `gesture` and `terminal` must be NULL or live handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_reset(
    gesture: GhosttySelectionGesture,
    terminal: GhosttyTerminal,
) {
    if gesture.is_null() || terminal.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `gesture` and `terminal` are live handles.
    let g = unsafe { &mut *gesture.cast::<SelectionGestureHandle>() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let t = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    g.gesture.reset(&mut t.term);
}

/// Allocate a new `GhosttySelectionGestureEvent` of the given `type_`.
///
/// # Safety
/// `out_event` must be valid writable storage when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_new(
    _allocator: *const GhosttyAllocator,
    out_event: *mut GhosttySelectionGestureEvent,
    type_: GhosttySelectionGestureEventType,
) -> GhosttyResult {
    if out_event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let kind = match type_ {
        GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS => GestureEventKind::Press,
        GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE => GestureEventKind::Release,
        GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG => GestureEventKind::Drag,
        GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK => GestureEventKind::AutoscrollTick,
        GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DEEP_PRESS => GestureEventKind::DeepPress,
        _ => return GHOSTTY_INVALID_VALUE,
    };
    let raw = Box::into_raw(Box::new(SelectionGestureEventHandle::new(kind)));
    // SAFETY: Caller guarantees `out_event` is writable.
    unsafe { *out_event = raw.cast::<GhosttySelectionGestureEventImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttySelectionGestureEvent`.
///
/// # Safety
/// `event` must be NULL or a live handle from `ghostty_selection_gesture_event_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_free(event: GhosttySelectionGestureEvent) {
    if event.is_null() {
        return;
    }
    // SAFETY: `event` was allocated by `Box::into_raw` in `ghostty_selection_gesture_event_new`.
    let _ = unsafe { Box::from_raw(event.cast::<SelectionGestureEventHandle>()) };
}

/// Set or reset an option on a `GhosttySelectionGestureEvent`.
///
/// # Safety
/// `event` must be a live handle; `value` must be NULL or point to the expected option payload.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event_set(
    event: GhosttySelectionGestureEvent,
    option: GhosttySelectionGestureEventOption,
    value: *const c_void,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // Validate known option enum before checking per-event applicability.
    match option {
        GHOSTTY_SELECTION_GESTURE_EVENT_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY
        | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }

    // SAFETY: Caller guarantees `event` is a live `SelectionGestureEventHandle`.
    let ev = unsafe { &mut *event.cast::<SelectionGestureEventHandle>() };

    // Verify option applies to this event kind (matching Ghostty `c/selection_gesture.zig`).
    let allowed = match ev.kind {
        GestureEventKind::Press => matches!(
            option,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS
        ),
        GestureEventKind::Release => option == GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF,
        GestureEventKind::Drag => matches!(
            option,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY
        ),
        GestureEventKind::AutoscrollTick => matches!(
            option,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE
                | GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY
        ),
        GestureEventKind::DeepPress => {
            option == GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS
        }
    };
    if !allowed {
        return GHOSTTY_INVALID_VALUE;
    }

    if value.is_null() {
        match option {
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF => ev.grid_ref = None,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION => {
                ev.xpos = 0.0;
                ev.ypos = 0.0;
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE => ev.repeat_distance = 0.0,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS => ev.time_ns = None,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS => ev.repeat_interval_ns = 0,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS => {
                ev.word_boundaries = None;
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS => {
                ev.behaviors = DEFAULT_GESTURE_BEHAVIORS;
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE => ev.rectangle = false,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY => ev.geometry = None,
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT => ev.viewport = None,
            _ => unreachable!(),
        }
        return GHOSTTY_SUCCESS;
    }

    // SAFETY: `value` is non-null and matches the documented payload type for `option`.
    unsafe {
        match option {
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF => {
                let gref = *value.cast::<GhosttyGridRef>();
                if gref.node.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                }
                ev.grid_ref = Some(gref);
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION => {
                let pos = *value.cast::<GhosttySurfacePosition>();
                ev.xpos = pos.x;
                ev.ypos = pos.y;
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE => {
                ev.repeat_distance = *value.cast::<f64>();
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS => {
                let ns = *value.cast::<u64>();
                ev.time_ns = Some(i128::from(ns));
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS => {
                ev.repeat_interval_ns = *value.cast::<u64>();
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS => {
                let cps = *value.cast::<GhosttyCodepoints>();
                if cps.len == 0 {
                    if cps.ptr.is_null() {
                        ev.word_boundaries = None;
                    } else {
                        ev.word_boundaries = Some(Vec::new());
                    }
                    return GHOSTTY_SUCCESS;
                }
                if cps.ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                }
                let slice = core::slice::from_raw_parts(cps.ptr, cps.len);
                if slice.iter().any(|&cp| cp > 0x10_FFFF) {
                    return GHOSTTY_INVALID_VALUE;
                }
                ev.word_boundaries = Some(slice.to_vec());
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS => {
                let raw = *value.cast::<GhosttySelectionGestureBehaviors>();
                let Some(b0) = behavior_from_c(raw.single_click) else {
                    return GHOSTTY_INVALID_VALUE;
                };
                let Some(b1) = behavior_from_c(raw.double_click) else {
                    return GHOSTTY_INVALID_VALUE;
                };
                let Some(b2) = behavior_from_c(raw.triple_click) else {
                    return GHOSTTY_INVALID_VALUE;
                };
                ev.behaviors = [b0, b1, b2];
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE => {
                ev.rectangle = *value.cast::<bool>();
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY => {
                let raw = *value.cast::<GhosttySelectionGestureGeometry>();
                if raw.columns == 0 || raw.cell_width == 0 || raw.screen_height == 0 {
                    return GHOSTTY_INVALID_VALUE;
                }
                ev.geometry = Some(GestureGeometry {
                    columns: raw.columns,
                    cell_width: raw.cell_width,
                    padding_left: raw.padding_left,
                    screen_height: raw.screen_height,
                });
            }
            GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT => {
                ev.viewport = Some(*value.cast::<GhosttyPointCoordinate>());
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Apply `event` to `gesture` against `terminal`, optionally writing the resulting selection.
///
/// # Safety
/// `gesture`, `terminal`, and `event` must be live handles; `out_selection` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_event(
    gesture: GhosttySelectionGesture,
    terminal: GhosttyTerminal,
    event: GhosttySelectionGestureEvent,
    out_selection: *mut GhosttySelection,
) -> GhosttyResult {
    if gesture.is_null() || terminal.is_null() || event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `gesture`, `terminal`, and `event` are live handles.
    let g = unsafe { &mut *gesture.cast::<SelectionGestureHandle>() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let t = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `event` is a live `SelectionGestureEventHandle`.
    let ev = unsafe { &*event.cast::<SelectionGestureEventHandle>() };

    let sel = match ev.kind {
        GestureEventKind::Press => {
            let Some(ref gref) = ev.grid_ref else {
                return GHOSTTY_INVALID_VALUE;
            };
            let Some(pin) = grid_ref_to_screen_point(&t.term, gref) else {
                return GHOSTTY_INVALID_VALUE;
            };
            g.gesture.press(
                &mut t.term,
                GesturePress {
                    time_ns: ev.time_ns,
                    pin,
                    xpos: ev.xpos,
                    ypos: ev.ypos,
                    max_distance: ev.repeat_distance,
                    repeat_interval_ns: ev.repeat_interval_ns,
                    word_boundary_codepoints: ev.word_boundary_slice(),
                    behaviors: ev.behaviors,
                },
            )
        }
        GestureEventKind::Release => {
            let pin = match ev.grid_ref {
                Some(ref gref) => match grid_ref_to_screen_point(&t.term, gref) {
                    Some(p) => Some(p),
                    None => return GHOSTTY_INVALID_VALUE,
                },
                None => None,
            };
            g.gesture.release(&t.term, GestureRelease { pin });
            return GHOSTTY_NO_VALUE;
        }
        GestureEventKind::Drag => {
            let Some(ref gref) = ev.grid_ref else {
                return GHOSTTY_INVALID_VALUE;
            };
            let Some(geometry) = ev.geometry else {
                return GHOSTTY_INVALID_VALUE;
            };
            let Some(pin) = grid_ref_to_screen_point(&t.term, gref) else {
                return GHOSTTY_INVALID_VALUE;
            };
            g.gesture.drag(
                &t.term,
                GestureDrag {
                    pin,
                    xpos: ev.xpos,
                    ypos: ev.ypos,
                    rectangle: ev.rectangle,
                    word_boundary_codepoints: ev.word_boundary_slice(),
                    geometry,
                },
            )
        }
        GestureEventKind::AutoscrollTick => {
            let Some(vp) = ev.viewport else {
                return GHOSTTY_INVALID_VALUE;
            };
            let Some(geometry) = ev.geometry else {
                return GHOSTTY_INVALID_VALUE;
            };
            g.gesture.autoscroll_tick(
                &mut t.term,
                GestureAutoscrollTick {
                    viewport_x: vp.x,
                    viewport_y: vp.y,
                    xpos: ev.xpos,
                    ypos: ev.ypos,
                    rectangle: ev.rectangle,
                    word_boundary_codepoints: ev.word_boundary_slice(),
                    geometry,
                },
            )
        }
        GestureEventKind::DeepPress => g.gesture.deep_press(
            &mut t.term,
            GestureDeepPress {
                word_boundary_codepoints: ev.word_boundary_slice(),
            },
        ),
    };

    let Some(sel) = sel else {
        return GHOSTTY_NO_VALUE;
    };
    if !out_selection.is_null() {
        let Some(c_sel) = selection_to_c(&t.term, sel) else {
            return GHOSTTY_NO_VALUE;
        };
        // SAFETY: Caller guarantees `out_selection` is writable.
        unsafe { *out_selection = c_sel };
    }
    GHOSTTY_SUCCESS
}

/// Query a single data field on `gesture`.
///
/// # Safety
/// `gesture`, `terminal`, and `value` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_get(
    gesture: GhosttySelectionGesture,
    terminal: GhosttyTerminal,
    data: GhosttySelectionGestureData,
    value: *mut c_void,
) -> GhosttyResult {
    if value.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    match data {
        GHOSTTY_SELECTION_GESTURE_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT
        | GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED
        | GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL
        | GHOSTTY_SELECTION_GESTURE_DATA_BEHAVIOR
        | GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if gesture.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `gesture` and `terminal` are live handles.
    let g = unsafe { &*gesture.cast::<SelectionGestureHandle>() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let t = unsafe { &*terminal.cast::<TerminalHandle>() };

    // SAFETY: Caller guarantees `value` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT => {
                *value.cast::<u8>() = g.gesture.click_count();
            }
            GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED => {
                *value.cast::<bool>() = g.gesture.dragged();
            }
            GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL => {
                *value.cast::<GhosttySelectionGestureAutoscroll>() =
                    autoscroll_to_c(g.gesture.autoscroll());
            }
            GHOSTTY_SELECTION_GESTURE_DATA_BEHAVIOR => {
                *value.cast::<GhosttySelectionGestureBehavior>() =
                    behavior_to_c(g.gesture.behavior());
            }
            GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR => {
                let Some(pt) = g.gesture.validated_anchor(&t.term) else {
                    return GHOSTTY_NO_VALUE;
                };
                let Some(gref) = screen_point_to_grid_ref(&t.term, pt) else {
                    return GHOSTTY_NO_VALUE;
                };
                *value.cast::<GhosttyGridRef>() = gref;
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on `gesture`, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must be readable for `count` items; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_selection_gesture_get_multi(
    gesture: GhosttySelectionGesture,
    terminal: GhosttyTerminal,
    count: usize,
    keys: *const GhosttySelectionGestureData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Delegating to `ghostty_selection_gesture_get` with caller-supplied pointers.
        let rc = unsafe { ghostty_selection_gesture_get(gesture, terminal, k, v) };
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
