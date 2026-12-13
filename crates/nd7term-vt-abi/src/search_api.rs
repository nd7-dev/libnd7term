//! `GhosttySearch` C ABI implementation backed by `nd7term::search::TerminalSearch`.
//!
//! Translated from Ghostty's `src/terminal/c/search.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::ptr;

use nd7term::search::{SearchDirection, SearchScroll, SearchStatus, TerminalSearch};

use crate::selection_api::selection_to_c;
use crate::terminal_api::TerminalHandle;
use crate::types::*;

/// Internal handle backing `GhosttySearch`.
pub(crate) struct SearchHandle {
    pub(crate) terminal: GhosttyTerminal,
    search: TerminalSearch,
}

#[inline]
fn status_to_c(s: SearchStatus) -> GhosttySearchStatus {
    match s {
        SearchStatus::Running => GHOSTTY_SEARCH_STATUS_RUNNING,
        SearchStatus::FeedRequired => GHOSTTY_SEARCH_STATUS_FEED_REQUIRED,
        SearchStatus::Complete => GHOSTTY_SEARCH_STATUS_COMPLETE,
    }
}

#[inline]
fn scroll_to_c(s: SearchScroll) -> GhosttySearchScroll {
    match s {
        SearchScroll::IfNeeded => GHOSTTY_SEARCH_SCROLL_IF_NEEDED,
        SearchScroll::None => GHOSTTY_SEARCH_SCROLL_NONE,
    }
}

#[inline]
fn scroll_from_c(s: GhosttySearchScroll) -> Option<SearchScroll> {
    match s {
        GHOSTTY_SEARCH_SCROLL_IF_NEEDED => Some(SearchScroll::IfNeeded),
        GHOSTTY_SEARCH_SCROLL_NONE => Some(SearchScroll::None),
        _ => None,
    }
}

/// Create a new search instance bound to `terminal`.
///
/// # Safety
/// `out_search` must be writable when non-null; `terminal` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_new(
    _allocator: *const GhosttyAllocator,
    out_search: *mut GhosttySearch,
    terminal: GhosttyTerminal,
) -> GhosttyResult {
    if out_search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_search` is writable.
    unsafe { *out_search = ptr::null_mut() };
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let term_handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let raw = Box::into_raw(Box::new(SearchHandle {
        terminal,
        search: TerminalSearch::new(),
    }));
    term_handle.searches.push(raw);

    // SAFETY: Caller guarantees `out_search` is writable.
    unsafe { *out_search = raw.cast::<GhosttySearchImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a `GhosttySearch`, detaching from its terminal if still alive.
///
/// # Safety
/// `search` must be NULL or a live handle from `ghostty_search_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_free(search: GhosttySearch) {
    if search.is_null() {
        return;
    }
    let raw = search.cast::<SearchHandle>();
    // SAFETY: `search` was allocated by `Box::into_raw` in `ghostty_search_new`.
    let mut handle = unsafe { Box::from_raw(raw) };
    if !handle.terminal.is_null() {
        // SAFETY: `terminal` is still live because `ghostty_terminal_free` nulls this pointer.
        let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
        if let Some(pos) = term_handle.searches.iter().position(|&p| p == raw) {
            term_handle.searches.swap_remove(pos);
        }
        handle.search.deinit(Some(&mut term_handle.term));
    } else {
        handle.search.deinit(None);
    }
}

/// Advance incremental scrollback search by one tick.
///
/// # Safety
/// `search` must be a live handle; `out_status` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_tick(
    search: GhosttySearch,
    out_status: *mut GhosttySearchStatus,
) -> GhosttyResult {
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &mut *search.cast::<SearchHandle>() };
    if handle.terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `handle.terminal` is live while non-null.
    let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
    let st = handle.search.tick(&mut term_handle.term);
    if !out_status.is_null() {
        // SAFETY: Caller guarantees `out_status` is writable.
        unsafe { *out_status = status_to_c(st) };
    }
    GHOSTTY_SUCCESS
}

/// Feed current terminal state into the search engine.
///
/// # Safety
/// `search` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_feed(search: GhosttySearch) -> GhosttyResult {
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &mut *search.cast::<SearchHandle>() };
    if handle.terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `handle.terminal` is live while non-null.
    let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
    handle.search.feed(&mut term_handle.term);
    GHOSTTY_SUCCESS
}

/// Run the search synchronously to completion.
///
/// # Safety
/// `search` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_run(search: GhosttySearch) -> GhosttyResult {
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &mut *search.cast::<SearchHandle>() };
    if handle.terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `handle.terminal` is live while non-null.
    let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
    handle.search.run(&mut term_handle.term);
    GHOSTTY_SUCCESS
}

/// Set a search option (`needle` or `select_scroll`).
///
/// # Safety
/// `search` must be a live handle; `value` must match `option`'s type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_set(
    search: GhosttySearch,
    option: GhosttySearchOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_SEARCH_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SEARCH_OPT_NEEDLE | GHOSTTY_SEARCH_OPT_SELECT_SCROLL => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &mut *search.cast::<SearchHandle>() };

    match option {
        GHOSTTY_SEARCH_OPT_NEEDLE => {
            if handle.terminal.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: `handle.terminal` is live while non-null.
            let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
            if value.is_null() {
                handle.search.clear_needle(&mut term_handle.term);
                return GHOSTTY_SUCCESS;
            }
            // SAFETY: Caller passes `*const GhosttyString` for `OPT_NEEDLE`.
            let s = unsafe { *value.cast::<GhosttyString>() };
            if s.len == 0 {
                handle.search.clear_needle(&mut term_handle.term);
                return GHOSTTY_SUCCESS;
            }
            if s.ptr.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: Caller guarantees `s.ptr` is readable for `s.len` bytes.
            let bytes = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
            handle.search.set_needle(&mut term_handle.term, Some(bytes));
        }
        GHOSTTY_SEARCH_OPT_SELECT_SCROLL => {
            if value.is_null() {
                handle.search.set_select_scroll(SearchScroll::IfNeeded);
                return GHOSTTY_SUCCESS;
            }
            // SAFETY: Caller passes `*const GhosttySearchScroll` for `OPT_SELECT_SCROLL`.
            let raw = unsafe { *value.cast::<GhosttySearchScroll>() };
            let Some(scroll) = scroll_from_c(raw) else {
                return GHOSTTY_INVALID_VALUE;
            };
            handle.search.set_select_scroll(scroll);
        }
        _ => unreachable!(),
    }
    GHOSTTY_SUCCESS
}

/// Select the next match (newest first, wrapping around).
///
/// # Safety
/// `search` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_select_next(search: GhosttySearch) -> GhosttyResult {
    // SAFETY: Forwarding to shared helper.
    unsafe { select_match(search, SearchDirection::Next) }
}

/// Select the previous match (oldest first when unselected, wrapping around).
///
/// # Safety
/// `search` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_select_prev(search: GhosttySearch) -> GhosttyResult {
    // SAFETY: Forwarding to shared helper.
    unsafe { select_match(search, SearchDirection::Prev) }
}

unsafe fn select_match(search: GhosttySearch, dir: SearchDirection) -> GhosttyResult {
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &mut *search.cast::<SearchHandle>() };
    if handle.terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `handle.terminal` is live while non-null.
    let term_handle = unsafe { &mut *handle.terminal.cast::<TerminalHandle>() };
    if handle.search.select(&mut term_handle.term, dir) {
        GHOSTTY_SUCCESS
    } else {
        GHOSTTY_NO_VALUE
    }
}

/// Query a single data field on `search`.
///
/// # Safety
/// `search` and `value` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_get(
    search: GhosttySearch,
    data: GhosttySearchData,
    value: *mut c_void,
) -> GhosttyResult {
    if value.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    match data {
        GHOSTTY_SEARCH_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SEARCH_DATA_STATUS
        | GHOSTTY_SEARCH_DATA_NEEDLE
        | GHOSTTY_SEARCH_DATA_TOTAL_MATCHES
        | GHOSTTY_SEARCH_DATA_SELECTED_INDEX
        | GHOSTTY_SEARCH_DATA_SELECTED_MATCH
        | GHOSTTY_SEARCH_DATA_MATCHES
        | GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES
        | GHOSTTY_SEARCH_DATA_SELECT_SCROLL => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if search.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `search` is a live `SearchHandle`.
    let handle = unsafe { &*search.cast::<SearchHandle>() };

    // SAFETY: Caller guarantees `value` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_SEARCH_DATA_STATUS => {
                *value.cast::<GhosttySearchStatus>() = status_to_c(handle.search.status());
            }
            GHOSTTY_SEARCH_DATA_NEEDLE => {
                let Some(bytes) = handle.search.needle() else {
                    return GHOSTTY_NO_VALUE;
                };
                *value.cast::<GhosttyString>() = GhosttyString {
                    ptr: bytes.as_ptr(),
                    len: bytes.len(),
                };
            }
            GHOSTTY_SEARCH_DATA_TOTAL_MATCHES => {
                *value.cast::<usize>() = handle.search.total_matches();
            }
            GHOSTTY_SEARCH_DATA_SELECTED_INDEX => {
                let Some(idx) = handle.search.selected_index() else {
                    return GHOSTTY_NO_VALUE;
                };
                *value.cast::<usize>() = idx;
            }
            GHOSTTY_SEARCH_DATA_SELECTED_MATCH => {
                if handle.terminal.is_null() {
                    return GHOSTTY_NO_VALUE;
                }
                let term_handle = &*handle.terminal.cast::<TerminalHandle>();
                let Some(sel) = handle.search.selected_match(&term_handle.term) else {
                    return GHOSTTY_NO_VALUE;
                };
                let Some(c_sel) = selection_to_c(&term_handle.term, sel) else {
                    return GHOSTTY_NO_VALUE;
                };
                *value.cast::<GhosttySelection>() = c_sel;
            }
            GHOSTTY_SEARCH_DATA_MATCHES => {
                let buf = &mut *value.cast::<GhosttySelectionBuffer>();
                if handle.terminal.is_null() || handle.search.needle().is_none() {
                    buf.len = 0;
                    return GHOSTTY_SUCCESS;
                }
                let term_handle = &*handle.terminal.cast::<TerminalHandle>();
                let matches = handle.search.matches(&term_handle.term);
                return write_selection_buffer(&term_handle.term, &matches, buf);
            }
            GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES => {
                let buf = &mut *value.cast::<GhosttySelectionBuffer>();
                if handle.terminal.is_null() || handle.search.needle().is_none() {
                    buf.len = 0;
                    return GHOSTTY_SUCCESS;
                }
                let term_handle = &*handle.terminal.cast::<TerminalHandle>();
                let matches = handle.search.viewport_matches(&term_handle.term);
                return write_selection_buffer(&term_handle.term, &matches, buf);
            }
            GHOSTTY_SEARCH_DATA_SELECT_SCROLL => {
                *value.cast::<GhosttySearchScroll>() = scroll_to_c(handle.search.select_scroll());
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

unsafe fn write_selection_buffer(
    term: &nd7term::grid::Terminal,
    matches: &[nd7term::selection::Selection],
    buf: &mut GhosttySelectionBuffer,
) -> GhosttyResult {
    let total = matches.len();
    if buf.cap < total {
        buf.len = total;
        return GHOSTTY_OUT_OF_SPACE;
    }
    if total > 0 {
        if buf.ptr.is_null() {
            return GHOSTTY_INVALID_VALUE;
        }
        for (i, &sel) in matches.iter().enumerate() {
            let Some(c_sel) = selection_to_c(term, sel) else {
                return GHOSTTY_INVALID_VALUE;
            };
            // SAFETY: Caller guarantees `buf.ptr` has capacity for `buf.cap >= total` entries.
            unsafe { *buf.ptr.add(i) = c_sel };
        }
    }
    buf.len = total;
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on `search`, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_search_get_multi(
    search: GhosttySearch,
    count: usize,
    keys: *const GhosttySearchData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_search_get`.
        let rc = unsafe { ghostty_search_get(search, k, v) };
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
