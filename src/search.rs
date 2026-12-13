//! Incremental case-insensitive terminal search across active viewport and scrollback.
//!
//! Translated from Ghostty's `src/terminal/search/*.zig` and `src/terminal/c/search.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::grid::{CellWide, ScreenId, ScrollViewport, Terminal, TrackedPin};
use crate::selection::{ScreenPoint, Selection};

/// Status of an incremental [`TerminalSearch`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchStatus {
    Running = 0,
    FeedRequired = 1,
    #[default]
    Complete = 2,
}

/// Viewport scrolling policy when selecting a search match.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchScroll {
    #[default]
    IfNeeded = 0,
    None = 1,
}

/// Direction to advance the selected search match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDirection {
    Next,
    Prev,
}

#[derive(Debug, Clone, Copy)]
struct TrackedMatch {
    start: TrackedPin,
    end: TrackedPin,
}

/// Per-screen incremental search results and cursor.
#[derive(Debug)]
struct ScreenSearch {
    generation: u64,
    /// Active-area matches, ordered newest to oldest.
    active_matches: Vec<TrackedMatch>,
    /// History (scrollback) matches, ordered newest to oldest.
    history_matches: Vec<TrackedMatch>,
    /// Next scrollback row index to scan (exclusive upper bound), `0` when complete.
    history_remaining: usize,
    /// Number of scrollback rows present when history scan started.
    history_sb_len: usize,
    /// Whether `feed` has been called at least once for this screen/generation.
    fed: bool,
    /// Selected match index into `active_matches ++ history_matches`, if any.
    selected: Option<usize>,
}

impl ScreenSearch {
    fn new(generation: u64) -> Self {
        Self {
            generation,
            active_matches: Vec::new(),
            history_matches: Vec::new(),
            history_remaining: 0,
            history_sb_len: 0,
            fed: false,
            selected: None,
        }
    }

    fn untrack_all(&mut self, term: &mut Terminal) {
        for m in self.active_matches.drain(..) {
            term.untrack_pin(m.start);
            term.untrack_pin(m.end);
        }
        for m in self.history_matches.drain(..) {
            term.untrack_pin(m.start);
            term.untrack_pin(m.end);
        }
        self.selected = None;
    }

    fn untrack_active(&mut self, term: &mut Terminal) {
        for m in self.active_matches.drain(..) {
            term.untrack_pin(m.start);
            term.untrack_pin(m.end);
        }
    }

    fn untrack_history(&mut self, term: &mut Terminal) {
        for m in self.history_matches.drain(..) {
            term.untrack_pin(m.start);
            term.untrack_pin(m.end);
        }
    }

    #[inline]
    fn total_matches(&self) -> usize {
        self.active_matches.len() + self.history_matches.len()
    }

    #[inline]
    fn match_at(&self, idx: usize) -> Option<TrackedMatch> {
        let active_len = self.active_matches.len();
        if idx < active_len {
            self.active_matches.get(idx).copied()
        } else {
            self.history_matches.get(idx - active_len).copied()
        }
    }

    #[inline]
    fn status(&self) -> SearchStatus {
        if !self.fed {
            SearchStatus::FeedRequired
        } else if self.history_remaining > 0 {
            SearchStatus::Running
        } else {
            SearchStatus::Complete
        }
    }
}

/// Incremental search engine bound to a [`Terminal`].
#[derive(Debug)]
pub struct TerminalSearch {
    needle: Option<Vec<u8>>,
    needle_lower: Vec<u8>,
    active_screen: ScreenId,
    fed_any: bool,
    primary: Option<ScreenSearch>,
    alternate: Option<ScreenSearch>,
    select_scroll: SearchScroll,
}

impl Default for TerminalSearch {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalSearch {
    pub fn new() -> Self {
        Self {
            needle: None,
            needle_lower: Vec::new(),
            active_screen: ScreenId::Primary,
            fed_any: false,
            primary: None,
            alternate: None,
            select_scroll: SearchScroll::IfNeeded,
        }
    }

    /// Release all tracked pins held on `term` (call with `None` if `term` was already freed).
    pub fn deinit(&mut self, term: Option<&mut Terminal>) {
        if let Some(t) = term {
            if let Some(ref mut ss) = self.primary {
                ss.untrack_all(t);
            }
            if let Some(ref mut ss) = self.alternate {
                ss.untrack_all(t);
            }
        }
        self.primary = None;
        self.alternate = None;
        self.needle = None;
        self.needle_lower.clear();
        self.fed_any = false;
    }

    #[inline]
    pub fn needle(&self) -> Option<&[u8]> {
        self.needle.as_deref()
    }

    #[inline]
    pub fn select_scroll(&self) -> SearchScroll {
        self.select_scroll
    }

    #[inline]
    pub fn set_select_scroll(&mut self, scroll: SearchScroll) {
        self.select_scroll = scroll;
    }

    /// Set or clear the search needle. Passing an empty slice clears the search.
    /// Setting an ASCII case-insensitively equal needle retains existing results & selection.
    pub fn set_needle(&mut self, term: &mut Terminal, needle: Option<&[u8]>) {
        let Some(bytes) = needle.filter(|b| !b.is_empty()) else {
            self.clear_needle(term);
            return;
        };
        if let Some(existing) = &self.needle
            && existing.eq_ignore_ascii_case(bytes)
        {
            return;
        }
        self.clear_needle(term);
        self.needle = Some(bytes.to_vec());
        self.needle_lower = bytes.iter().map(u8::to_ascii_lowercase).collect();
        self.fed_any = false;
    }

    /// Clear the active needle and release all tracked match pins.
    pub fn clear_needle(&mut self, term: &mut Terminal) {
        if let Some(ref mut ss) = self.primary {
            ss.untrack_all(term);
        }
        if let Some(ref mut ss) = self.alternate {
            ss.untrack_all(term);
        }
        self.primary = None;
        self.alternate = None;
        self.needle = None;
        self.needle_lower.clear();
        self.fed_any = false;
    }

    #[inline]
    fn active_screen_search(&self) -> Option<&ScreenSearch> {
        match self.active_screen {
            ScreenId::Primary => self.primary.as_ref(),
            ScreenId::Alternate => self.alternate.as_ref(),
        }
    }

    #[inline]
    fn active_screen_search_mut(&mut self) -> Option<&mut ScreenSearch> {
        match self.active_screen {
            ScreenId::Primary => self.primary.as_mut(),
            ScreenId::Alternate => self.alternate.as_mut(),
        }
    }

    /// Current incremental search status.
    pub fn status(&self) -> SearchStatus {
        if self.needle.is_none() {
            return SearchStatus::Complete;
        }
        if !self.fed_any {
            return SearchStatus::FeedRequired;
        }
        self.active_screen_search()
            .map_or(SearchStatus::FeedRequired, ScreenSearch::status)
    }

    /// Feed current terminal state into the search engine: scans the active viewport
    /// synchronously and schedules scrollback history scanning for [`Self::tick`].
    pub fn feed(&mut self, term: &mut Terminal) {
        if self.needle.is_none() {
            return;
        }
        self.active_screen = term.active_screen();
        self.fed_any = true;
        let generation = term.active_screen_generation();
        let sb = term.scrollback_rows();
        let total = term.total_rows();

        // Ensure a ScreenSearch exists for the active screen and check generation.
        let slot = match self.active_screen {
            ScreenId::Primary => &mut self.primary,
            ScreenId::Alternate => &mut self.alternate,
        };
        if let Some(existing) = slot.as_mut()
            && existing.generation != generation
        {
            existing.untrack_all(term);
            *slot = None;
        }
        let ss = slot.get_or_insert_with(|| ScreenSearch::new(generation));

        // Capture previously selected match endpoints so unrelated writes keep selection.
        let prev_selected_pts = ss.selected.and_then(|idx| {
            let m = ss.match_at(idx)?;
            resolve_tracked_match(term, m)
        });

        // Re-scan active area synchronously, extending upward across any soft-wrapped
        // rows crossing the scrollback/active boundary so matches spanning that boundary
        // are found without duplicating history results.
        let mut active_start = sb;
        while active_start > 0 && term.screen_row(active_start - 1).is_some_and(|r| r.wrap()) {
            active_start -= 1;
        }

        ss.untrack_active(term);
        let active_found = scan_row_range(term, active_start, total, &self.needle_lower);
        ss.active_matches = track_matches(term, &active_found);

        // If scrollback boundary moved or wasn't scanned yet, schedule incremental history scan.
        if !ss.fed || ss.history_sb_len != active_start {
            ss.untrack_history(term);
            ss.history_remaining = active_start;
            ss.history_sb_len = active_start;
        } else {
            // Prune any evicted history matches.
            let mut kept = Vec::with_capacity(ss.history_matches.len());
            for m in ss.history_matches.drain(..) {
                if resolve_tracked_match(term, m).is_some() {
                    kept.push(m);
                } else {
                    term.untrack_pin(m.start);
                    term.untrack_pin(m.end);
                }
            }
            ss.history_matches = kept;
        }
        ss.fed = true;

        // Reconcile selection against updated match list.
        ss.selected = prev_selected_pts.and_then(|sel| find_match_index(term, ss, sel));
    }

    /// Advance incremental scrollback history scanning by one batch of rows.
    pub fn tick(&mut self, term: &mut Terminal) -> SearchStatus {
        if self.needle.is_none() {
            return SearchStatus::Complete;
        }
        if !self.fed_any {
            return SearchStatus::FeedRequired;
        }
        let generation = term.active_screen_generation();
        if self.active_screen != term.active_screen() {
            return SearchStatus::FeedRequired;
        }
        let Some(ss) = self.active_screen_search_mut() else {
            return SearchStatus::FeedRequired;
        };
        if !ss.fed || ss.generation != generation {
            return SearchStatus::FeedRequired;
        }
        if ss.history_remaining == 0 {
            return SearchStatus::Complete;
        }

        // Scan up to 64 scrollback rows per tick (newest to oldest, keeping logical lines intact).
        let end_y = ss.history_remaining.min(term.scrollback_rows());
        let mut start_y = end_y.saturating_sub(64);
        // Extend `start_y` upward if it falls in the middle of a soft-wrapped logical line.
        while start_y > 0 {
            if let Some(prev) = term.screen_row(start_y - 1)
                && prev.wrap()
            {
                start_y -= 1;
            } else {
                break;
            }
        }

        let needle_lower = self.needle_lower.clone();
        let found = scan_row_range(term, start_y, end_y, &needle_lower);
        let tracked = track_matches(term, &found);

        let Some(ss) = self.active_screen_search_mut() else {
            return SearchStatus::Complete;
        };
        ss.history_matches.extend(tracked);
        ss.history_remaining = start_y;
        ss.status()
    }

    /// Run `feed` followed by `tick` until complete.
    pub fn run(&mut self, term: &mut Terminal) {
        if self.needle.is_none() {
            return;
        }
        self.feed(term);
        loop {
            match self.status() {
                SearchStatus::Complete => return,
                SearchStatus::FeedRequired => self.feed(term),
                SearchStatus::Running => {
                    let _ = self.tick(term);
                }
            }
        }
    }

    /// Total match count on the currently active screen.
    pub fn total_matches(&self) -> usize {
        if self.needle.is_none() {
            return 0;
        }
        self.active_screen_search()
            .map_or(0, ScreenSearch::total_matches)
    }

    /// Index of the currently selected match (`0..total_matches`), if any.
    pub fn selected_index(&self) -> Option<usize> {
        self.needle.as_ref()?;
        self.active_screen_search()?.selected
    }

    /// Resolved [`Selection`] of the currently selected match, if any.
    pub fn selected_match(&self, term: &Terminal) -> Option<Selection> {
        let ss = self.active_screen_search()?;
        let idx = ss.selected?;
        let m = ss.match_at(idx)?;
        resolve_tracked_match(term, m)
    }

    /// Collect all resolved matches on the active screen (newest to oldest).
    pub fn matches(&self, term: &Terminal) -> Vec<Selection> {
        if self.needle.is_none() {
            return Vec::new();
        }
        let Some(ss) = self.active_screen_search() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(ss.total_matches());
        for i in 0..ss.total_matches() {
            if let Some(m) = ss.match_at(i)
                && let Some(sel) = resolve_tracked_match(term, m)
            {
                out.push(sel);
            }
        }
        out
    }

    /// Collect resolved matches intersecting the current viewport (top-to-bottom, left-to-right,
    /// matching Ghostty `TerminalSearch.viewportMatches`).
    pub fn viewport_matches(&self, term: &Terminal) -> Vec<Selection> {
        let vp_start = term.viewport_row_offset();
        let vp_end = vp_start + usize::from(term.rows());
        let mut out: Vec<Selection> = self
            .matches(term)
            .into_iter()
            .filter(|sel| {
                let min_y = sel.start.y.min(sel.end.y);
                let max_y = sel.start.y.max(sel.end.y);
                max_y >= vp_start && min_y < vp_end
            })
            .collect();
        out.sort_by_key(|sel| (sel.start.y, sel.start.x));
        out
    }

    /// Advance the selected match in `direction`, wrapping around at both ends.
    /// Returns `false` if there are no matches.
    pub fn select(&mut self, term: &mut Terminal, direction: SearchDirection) -> bool {
        if self.needle.is_none() {
            return false;
        }
        let scroll_policy = self.select_scroll;
        let Some(ss) = self.active_screen_search_mut() else {
            return false;
        };
        let total = ss.total_matches();
        if total == 0 {
            ss.selected = None;
            return false;
        }
        let next_idx = match (ss.selected, direction) {
            (None, SearchDirection::Next) => 0,
            (None, SearchDirection::Prev) => total - 1,
            (Some(cur), SearchDirection::Next) => (cur + 1) % total,
            (Some(cur), SearchDirection::Prev) => {
                if cur == 0 {
                    total - 1
                } else {
                    cur - 1
                }
            }
        };
        ss.selected = Some(next_idx);

        if scroll_policy == SearchScroll::IfNeeded
            && let Some(m) = ss.match_at(next_idx)
            && let Some(sel) = resolve_tracked_match(term, m)
        {
            let vp_start = term.viewport_row_offset();
            let vp_end = vp_start + usize::from(term.rows());
            if sel.start.y < vp_start || sel.start.y >= vp_end {
                let target = sel.start.y.saturating_sub(usize::from(term.rows()) / 2);
                term.scroll_viewport(ScrollViewport::Row(target));
            }
        }
        true
    }
}

fn resolve_tracked_match(term: &Terminal, m: TrackedMatch) -> Option<Selection> {
    let (sy, sx, _, _, _) = term.tracked_pin_location(m.start)?;
    let (ey, ex, _, _, _) = term.tracked_pin_location(m.end)?;
    Some(Selection::new(
        ScreenPoint::new(sy, sx),
        ScreenPoint::new(ey, ex),
        false,
    ))
}

fn track_matches(term: &mut Terminal, matches: &[Selection]) -> Vec<TrackedMatch> {
    let mut out = Vec::with_capacity(matches.len());
    for sel in matches {
        let Some(start) = term.track_pin(sel.start.y, sel.start.x) else {
            continue;
        };
        let Some(end) = term.track_pin(sel.end.y, sel.end.x) else {
            term.untrack_pin(start);
            continue;
        };
        out.push(TrackedMatch { start, end });
    }
    out
}

fn find_match_index(term: &Terminal, ss: &ScreenSearch, target: Selection) -> Option<usize> {
    for i in 0..ss.total_matches() {
        if let Some(m) = ss.match_at(i)
            && resolve_tracked_match(term, m) == Some(target)
        {
            return Some(i);
        }
    }
    None
}

/// Scan screen rows `[start_y, end_y)` for ASCII case-insensitive occurrences of
/// `needle_lower`, returning matches ordered newest-to-oldest (bottom-to-top, right-to-left).
fn scan_row_range(
    term: &Terminal,
    start_y: usize,
    end_y: usize,
    needle_lower: &[u8],
) -> Vec<Selection> {
    if needle_lower.is_empty() || start_y >= end_y || term.cols() == 0 {
        return Vec::new();
    }
    let cols = term.cols();
    let cols_usize = usize::from(cols);
    let mut results = Vec::new();
    let mut text = Vec::with_capacity(cols_usize);
    let mut points: Vec<ScreenPoint> = Vec::with_capacity(cols_usize);
    let mut pending_spaces: Vec<ScreenPoint> = Vec::with_capacity(cols_usize);
    let first_needle = needle_lower[0];
    let nlen = needle_lower.len();

    // Group rows in `[start_y, end_y)` into logical soft-wrapped lines.
    let mut y = start_y;
    while y < end_y {
        let line_start = y;
        while y + 1 < end_y && term.screen_row(y).is_some_and(|r| r.wrap()) {
            y += 1;
        }
        let line_end = y;
        y += 1;

        text.clear();
        points.clear();

        for row_y in line_start..=line_end {
            let Some((page, ly)) = term.resolve_screen_page(row_y) else {
                continue;
            };
            let row = page.row(ly).unwrap_or_default();
            let row_has_graphemes = row.grapheme();
            let cells = page.row_cells(ly);
            let limit = usize::from(page.row_dirty_cols(ly)).min(cells.len());
            pending_spaces.clear();

            for (x_idx, &cell) in cells[..limit].iter().enumerate() {
                match cell.wide() {
                    CellWide::SpacerHead | CellWide::SpacerTail => continue,
                    CellWide::Narrow | CellWide::Wide => {}
                }
                let x = x_idx as u16;
                if !cell.has_text() {
                    pending_spaces.push(ScreenPoint::new(row_y, x));
                    continue;
                }
                if !pending_spaces.is_empty() {
                    text.resize(text.len() + pending_spaces.len(), b' ');
                    points.extend_from_slice(&pending_spaces);
                    pending_spaces.clear();
                }
                let pt = ScreenPoint::new(row_y, x);
                let cp = cell.cp();
                if cp < 0x80 {
                    text.push((cp as u8).to_ascii_lowercase());
                    points.push(pt);
                } else if let Some(ch) = char::from_u32(cp) {
                    let mut utf8 = [0u8; 4];
                    for &b in ch.encode_utf8(&mut utf8).as_bytes() {
                        text.push(b.to_ascii_lowercase());
                        points.push(pt);
                    }
                }
                if row_has_graphemes
                    && cell.has_grapheme()
                    && let Some(extra) = page.cell_graphemes(x, ly)
                {
                    let mut utf8 = [0u8; 4];
                    for &gcp in extra {
                        if let Some(ch) = char::from_u32(gcp) {
                            for &b in ch.encode_utf8(&mut utf8).as_bytes() {
                                text.push(b.to_ascii_lowercase());
                                points.push(pt);
                            }
                        }
                    }
                }
            }
        }

        if text.len() < nlen {
            continue;
        }

        // Find all non-overlapping matches in this logical line.
        let mut i = 0;
        let last_start = text.len() - nlen;
        while i <= last_start {
            if text[i] == first_needle && &text[i..i + nlen] == needle_lower {
                let start_pt = points[i];
                let mut end_pt = points[i + nlen - 1];
                if let Some(c) = term.screen_cell(end_pt.y, end_pt.x)
                    && c.wide() == CellWide::Wide
                    && end_pt.x + 1 < cols
                {
                    end_pt.x += 1;
                }
                results.push(Selection::new(start_pt, end_pt, false));
                i += nlen;
            } else {
                i += 1;
            }
        }
    }

    // Reverse so matches are newest-to-oldest (bottom-to-top, right-to-left).
    results.reverse();
    results
}
