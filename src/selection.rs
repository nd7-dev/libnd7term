//! Terminal text selection and pointer selection-gesture state machine.
//!
//! Translated from Ghostty's `src/terminal/Selection.zig`,
//! `src/terminal/SelectionGesture.zig`, `src/terminal/selection_codepoints.zig`,
//! `src/terminal/Screen.zig` (selection helpers), and
//! `src/terminal/PageList.zig` (`highlightSemanticContent`) at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::grid::{CellWide, ScreenId, ScrollViewport, Terminal, TrackedPin};

/// Default boundary codepoints for word selection: ` \t'"│`|:;,()[]{}<>$`
pub const DEFAULT_WORD_BOUNDARIES: &[u32] = &[
    0,
    b' ' as u32,
    b'\t' as u32,
    b'\'' as u32,
    b'"' as u32,
    '\u{2502}' as u32, // │
    b'`' as u32,
    b'|' as u32,
    b':' as u32,
    b';' as u32,
    b',' as u32,
    b'(' as u32,
    b')' as u32,
    b'[' as u32,
    b']' as u32,
    b'{' as u32,
    b'}' as u32,
    b'<' as u32,
    b'>' as u32,
    b'$' as u32,
];

/// Default whitespace codepoints trimmed from line selections.
pub const DEFAULT_LINE_WHITESPACE: &[u32] = &[0, b' ' as u32, b'\t' as u32];

/// Semantic content values stored in `PackedCell::semantic_content()`.
const SEMANTIC_OUTPUT: u8 = 0;

/// Screen-absolute coordinate `(y, x)` within the active screen's page list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenPoint {
    pub y: usize,
    pub x: u16,
}

impl ScreenPoint {
    #[inline]
    pub const fn new(y: usize, x: u16) -> Self {
        Self { y, x }
    }

    /// Return true if `self` comes strictly before `other` in reading order.
    #[inline]
    pub const fn before(self, other: Self) -> bool {
        self.y < other.y || (self.y == other.y && self.x < other.x)
    }

    /// Return true if `self` comes strictly after `other` in reading order.
    #[inline]
    pub const fn after(self, other: Self) -> bool {
        self.y > other.y || (self.y == other.y && self.x > other.x)
    }
}

/// Untracked selection between two screen-absolute endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub start: ScreenPoint,
    pub end: ScreenPoint,
    pub rectangle: bool,
}

/// Tracked selection backed by two `TrackedPin`s on a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackedSelection {
    pub start: TrackedPin,
    pub end: TrackedPin,
    pub rectangle: bool,
}

/// Orientation of a selection's start and end endpoints.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionOrder {
    Forward = 0,
    Reverse = 1,
    MirroredForward = 2,
    MirroredReverse = 3,
}

/// Directional adjustments applied to a selection's `end` endpoint.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionAdjust {
    Up = 0,
    Down = 1,
    Left = 2,
    Right = 3,
    PageUp = 4,
    PageDown = 5,
    Home = 6,
    End = 7,
    BeginningOfLine = 8,
    EndOfLine = 9,
}

/// Options for [`select_line`].
#[derive(Debug, Clone, Copy)]
pub struct SelectLineOptions<'a> {
    pub pin: ScreenPoint,
    /// `None` keeps full row including leading/trailing whitespace (triple-click).
    /// `Some(&[])` trims nothing; `Some(ws)` trims matching codepoints.
    pub whitespace: Option<&'a [u32]>,
    pub semantic_prompt_boundary: bool,
}

impl Selection {
    #[inline]
    pub const fn new(start: ScreenPoint, end: ScreenPoint, rectangle: bool) -> Self {
        Self {
            start,
            end,
            rectangle,
        }
    }

    /// Compute the orientation of `self` (`start` relative to `end`).
    #[inline]
    pub fn order(&self) -> SelectionOrder {
        if self.rectangle {
            if self.start.y > self.end.y && self.start.x >= self.end.x {
                return SelectionOrder::Reverse;
            }
            if self.start.y >= self.end.y && self.start.x > self.end.x {
                return SelectionOrder::Reverse;
            }
            if self.start.y > self.end.y && self.start.x < self.end.x {
                return SelectionOrder::MirroredReverse;
            }
            if self.start.y < self.end.y && self.start.x > self.end.x {
                return SelectionOrder::MirroredForward;
            }
            return SelectionOrder::Forward;
        }
        if self.start.y < self.end.y {
            SelectionOrder::Forward
        } else if self.start.y > self.end.y {
            SelectionOrder::Reverse
        } else if self.start.x <= self.end.x {
            SelectionOrder::Forward
        } else {
            SelectionOrder::Reverse
        }
    }

    /// Top-left endpoint of the selection (clamped to `cols - 1`).
    #[inline]
    pub fn top_left(&self, cols: u16) -> ScreenPoint {
        let max_x = cols.saturating_sub(1);
        match self.order() {
            SelectionOrder::Forward => self.start,
            SelectionOrder::Reverse => self.end,
            SelectionOrder::MirroredForward => {
                ScreenPoint::new(self.start.y, self.end.x.min(max_x))
            }
            SelectionOrder::MirroredReverse => {
                ScreenPoint::new(self.end.y, self.start.x.min(max_x))
            }
        }
    }

    /// Bottom-right endpoint of the selection (clamped to `cols - 1`).
    #[inline]
    pub fn bottom_right(&self, cols: u16) -> ScreenPoint {
        let max_x = cols.saturating_sub(1);
        match self.order() {
            SelectionOrder::Forward => self.end,
            SelectionOrder::Reverse => self.start,
            SelectionOrder::MirroredForward => {
                ScreenPoint::new(self.end.y, self.start.x.min(max_x))
            }
            SelectionOrder::MirroredReverse => {
                ScreenPoint::new(self.start.y, self.end.x.min(max_x))
            }
        }
    }

    /// Return a new selection normalized to `desired` order.
    #[inline]
    pub fn ordered(&self, cols: u16, desired: SelectionOrder) -> Selection {
        if self.order() == desired {
            return *self;
        }
        let tl = self.top_left(cols);
        let br = self.bottom_right(cols);
        match desired {
            SelectionOrder::Reverse => Selection::new(br, tl, self.rectangle),
            SelectionOrder::Forward
            | SelectionOrder::MirroredForward
            | SelectionOrder::MirroredReverse => Selection::new(tl, br, self.rectangle),
        }
    }

    /// Return whether `pt` is inside `self`.
    #[inline]
    pub fn contains(&self, cols: u16, pt: ScreenPoint) -> bool {
        let tl = self.top_left(cols);
        let br = self.bottom_right(cols);

        if pt.y < tl.y || pt.y > br.y {
            return false;
        }

        if self.rectangle {
            return pt.x >= tl.x && pt.x <= br.x;
        }

        if tl.y == br.y {
            pt.x >= tl.x && pt.x <= br.x
        } else if pt.y == tl.y {
            pt.x >= tl.x
        } else if pt.y == br.y {
            pt.x <= br.x
        } else {
            true
        }
    }

    /// Return inclusive `(start_x, end_x)` column bounds selected on `screen_y`, if any.
    #[inline]
    pub fn row_bounds(&self, cols: u16, screen_y: usize) -> Option<(u16, u16)> {
        if cols == 0 {
            return None;
        }
        let tl = self.top_left(cols);
        let br = self.bottom_right(cols);
        if screen_y < tl.y || screen_y > br.y {
            return None;
        }
        if self.rectangle {
            return Some((tl.x, br.x));
        }
        let start_x = if screen_y == tl.y { tl.x } else { 0 };
        let end_x = if screen_y == br.y {
            br.x
        } else {
            cols.saturating_sub(1)
        };
        Some((start_x, end_x))
    }

    /// Mutate `self.end` according to `adjustment` (matching Ghostty `Selection.adjust`).
    pub fn adjust(&mut self, term: &Terminal, adjustment: SelectionAdjust) {
        let cols = term.cols();
        let total = term.total_rows();
        if cols == 0 || total == 0 {
            return;
        }
        let max_x = cols - 1;
        let max_y = total - 1;

        match adjustment {
            SelectionAdjust::Up => {
                if self.end.y > 0 {
                    self.end.y -= 1;
                } else {
                    self.adjust(term, SelectionAdjust::BeginningOfLine);
                }
            }
            SelectionAdjust::Down => {
                if let Some(next_y) = next_non_blank_down(term, self.end.y) {
                    self.end.y = next_y;
                } else {
                    self.adjust(term, SelectionAdjust::EndOfLine);
                }
            }
            SelectionAdjust::Left => {
                if let Some(prev) = left_wrap(self.end, cols) {
                    if let Some(cell) = term.screen_cell(prev.y, prev.x)
                        && cell.has_text()
                    {
                        self.end = prev;
                        return;
                    }
                    // Skip backwards across blank cells until we find text.
                    let mut cur = prev;
                    loop {
                        if let Some(cell) = term.screen_cell(cur.y, cur.x)
                            && cell.has_text()
                        {
                            self.end = cur;
                            return;
                        }
                        let Some(next) = left_wrap(cur, cols) else {
                            break;
                        };
                        cur = next;
                    }
                    // If nothing with text before us, step one cell left.
                    self.end = prev;
                }
            }
            SelectionAdjust::Right => {
                if let Some(next) = right_wrap(self.end, cols, total) {
                    if let Some(cell) = term.screen_cell(next.y, next.x)
                        && cell.has_text()
                    {
                        self.end = next;
                        return;
                    }
                    // Look ahead for the next non-empty cell on subsequent rows.
                    let mut cur = next;
                    while let Some(step) = right_wrap(cur, cols, total) {
                        if let Some(cell) = term.screen_cell(step.y, step.x)
                            && cell.has_text()
                        {
                            self.end = step;
                            return;
                        }
                        cur = step;
                    }
                }
            }
            SelectionAdjust::PageUp => {
                let page = usize::from(term.rows());
                if self.end.y >= page {
                    self.end.y -= page;
                } else {
                    self.adjust(term, SelectionAdjust::Home);
                }
            }
            SelectionAdjust::PageDown => {
                let page = usize::from(term.rows());
                let target = self.end.y.saturating_add(page);
                if target <= max_y && has_text_at_or_below(term, target) {
                    self.end.y = target;
                } else {
                    self.adjust(term, SelectionAdjust::End);
                }
            }
            SelectionAdjust::Home => {
                self.end = ScreenPoint::new(0, 0);
            }
            SelectionAdjust::End => {
                let mut y = max_y;
                while y > 0 && row_is_blank(term, y) {
                    y -= 1;
                }
                self.end = ScreenPoint::new(y, max_x);
            }
            SelectionAdjust::BeginningOfLine => {
                self.end.x = 0;
            }
            SelectionAdjust::EndOfLine => {
                self.end.x = max_x;
            }
        }
    }
}

#[inline]
fn left_wrap(pt: ScreenPoint, cols: u16) -> Option<ScreenPoint> {
    if cols == 0 {
        return None;
    }
    if pt.x > 0 {
        Some(ScreenPoint::new(pt.y, pt.x - 1))
    } else if pt.y > 0 {
        Some(ScreenPoint::new(pt.y - 1, cols - 1))
    } else {
        None
    }
}

#[inline]
fn right_wrap(pt: ScreenPoint, cols: u16, total_rows: usize) -> Option<ScreenPoint> {
    if cols == 0 || total_rows == 0 {
        return None;
    }
    if pt.x + 1 < cols {
        Some(ScreenPoint::new(pt.y, pt.x + 1))
    } else if pt.y + 1 < total_rows {
        Some(ScreenPoint::new(pt.y + 1, 0))
    } else {
        None
    }
}

#[inline]
fn left_clamp(pt: ScreenPoint) -> ScreenPoint {
    ScreenPoint::new(pt.y, pt.x.saturating_sub(1))
}

#[inline]
fn right_clamp(pt: ScreenPoint, cols: u16) -> ScreenPoint {
    ScreenPoint::new(pt.y, (pt.x + 1).min(cols.saturating_sub(1)))
}

#[inline]
fn row_is_blank(term: &Terminal, y: usize) -> bool {
    let cols = term.cols();
    for x in 0..cols {
        if let Some(c) = term.screen_cell(y, x)
            && c.has_text()
        {
            return false;
        }
    }
    true
}

fn has_text_at_or_below(term: &Terminal, start_y: usize) -> bool {
    for y in start_y..term.total_rows() {
        if !row_is_blank(term, y) {
            return true;
        }
    }
    false
}

fn next_non_blank_down(term: &Terminal, from_y: usize) -> Option<usize> {
    let next = from_y + 1;
    if next < term.total_rows() && has_text_at_or_below(term, next) {
        Some(next)
    } else {
        None
    }
}

/// Normalize wide-character spacer cells so word/content logic lands on the primary cell.
fn normalize_wide_cell(term: &Terminal, mut pt: ScreenPoint) -> ScreenPoint {
    let total = term.total_rows();
    if let Some(cell) = term.screen_cell(pt.y, pt.x) {
        match cell.wide() {
            CellWide::SpacerTail => {
                if pt.x > 0 {
                    pt.x -= 1;
                }
            }
            CellWide::SpacerHead => {
                if pt.y + 1 < total {
                    pt = ScreenPoint::new(pt.y + 1, 0);
                }
            }
            CellWide::Narrow | CellWide::Wide => {}
        }
    }
    pt
}

/// Step one cell left across soft-wrapped rows only (matching Ghostty `selectWord`).
fn step_left_wrapped(term: &Terminal, pt: ScreenPoint) -> Option<ScreenPoint> {
    let cols = term.cols();
    if pt.x > 0 {
        return Some(ScreenPoint::new(pt.y, pt.x - 1));
    }
    if pt.y == 0 {
        return None;
    }
    let prev_row = term.screen_row(pt.y - 1)?;
    if !prev_row.wrap() {
        return None;
    }
    let mut prev = ScreenPoint::new(pt.y - 1, cols.saturating_sub(1));
    if let Some(c) = term.screen_cell(prev.y, prev.x)
        && c.wide() == CellWide::SpacerHead
        && prev.x > 0
    {
        prev.x -= 1;
    }
    Some(prev)
}

/// Step one cell right across soft-wrapped rows only (matching Ghostty `selectWord`).
fn step_right_wrapped(term: &Terminal, pt: ScreenPoint) -> Option<ScreenPoint> {
    let cols = term.cols();
    let total = term.total_rows();
    let cur_cell = term.screen_cell(pt.y, pt.x)?;
    let advance = if cur_cell.wide() == CellWide::Wide {
        2
    } else {
        1
    };
    let next_x = pt.x.saturating_add(advance);
    if next_x < cols {
        let cand = ScreenPoint::new(pt.y, next_x);
        if let Some(c) = term.screen_cell(cand.y, cand.x)
            && c.wide() == CellWide::SpacerHead
        {
            let row = term.screen_row(pt.y)?;
            if row.wrap() && pt.y + 1 < total {
                return Some(ScreenPoint::new(pt.y + 1, 0));
            }
            return None;
        }
        return Some(cand);
    }
    let row = term.screen_row(pt.y)?;
    if row.wrap() && pt.y + 1 < total {
        Some(ScreenPoint::new(pt.y + 1, 0))
    } else {
        None
    }
}

/// Return the effective codepoint for selection classification (`0` for non-text/empty).
#[inline]
fn cell_codepoint(term: &Terminal, pt: ScreenPoint) -> Option<u32> {
    let cell = term.screen_cell(pt.y, pt.x)?;
    if !cell.has_text() {
        return None;
    }
    Some(cell.cp())
}

/// Select the word containing `pin` using `boundary_codepoints`
/// (matching Ghostty `Screen.selectWord`).
pub fn select_word(
    term: &Terminal,
    pin: ScreenPoint,
    boundary_codepoints: &[u32],
) -> Option<Selection> {
    if pin.y >= term.total_rows() || pin.x >= term.cols() {
        return None;
    }
    let anchor = normalize_wide_cell(term, pin);
    let anchor_cp = cell_codepoint(term, anchor)?;
    let anchor_is_boundary = boundary_codepoints.contains(&anchor_cp);

    // Expand left while cells belong to the same class (both boundary or both non-boundary).
    let mut start = anchor;
    while let Some(mut prev) = step_left_wrapped(term, start) {
        if let Some(c) = term.screen_cell(prev.y, prev.x)
            && c.wide() == CellWide::SpacerTail
            && prev.x > 0
        {
            prev.x -= 1;
        }
        let Some(cp) = cell_codepoint(term, prev) else {
            break;
        };
        if boundary_codepoints.contains(&cp) != anchor_is_boundary {
            break;
        }
        start = prev;
    }

    // Expand right while cells belong to the same class.
    let mut end = anchor;
    while let Some(next) = step_right_wrapped(term, end) {
        let Some(cp) = cell_codepoint(term, next) else {
            break;
        };
        if boundary_codepoints.contains(&cp) != anchor_is_boundary {
            break;
        }
        end = next;
    }

    // Include trailing SpacerTail if `end` is a wide character.
    if let Some(c) = term.screen_cell(end.y, end.x)
        && c.wide() == CellWide::Wide
        && end.x + 1 < term.cols()
    {
        end.x += 1;
    }

    Some(Selection::new(start, end, false))
}

/// Select the word at `start`, or if `start` is empty, walk toward `end` until
/// a cell with text is found and select that word (matching Ghostty `Screen.selectWordBetween`).
pub fn select_word_between(
    term: &Terminal,
    start: ScreenPoint,
    end: ScreenPoint,
    boundary_codepoints: &[u32],
) -> Option<Selection> {
    let cols = term.cols();
    let total = term.total_rows();
    if start.y >= total || start.x >= cols || end.y >= total || end.x >= cols {
        return None;
    }
    let forward = start.before(end);
    let mut cur = start;
    loop {
        if let Some(sel) = select_word(term, cur, boundary_codepoints) {
            return Some(sel);
        }
        if cur == end {
            return None;
        }
        cur = if forward {
            right_wrap(cur, cols, total)?
        } else {
            left_wrap(cur, cols)?
        };
    }
}

/// Select the logical (soft-wrapped) line containing `opts.pin`
/// (matching Ghostty `Screen.selectLine`).
pub fn select_line(term: &Terminal, opts: SelectLineOptions<'_>) -> Option<Selection> {
    let cols = term.cols();
    let total = term.total_rows();
    if cols == 0 || total == 0 || opts.pin.y >= total || opts.pin.x >= cols {
        return None;
    }

    // Find start of logical wrapped line.
    let mut start_y = opts.pin.y;
    while start_y > 0 {
        let prev_row = term.screen_row(start_y - 1)?;
        if !prev_row.wrap() {
            break;
        }
        start_y -= 1;
    }

    // Find end of logical wrapped line.
    let mut end_y = opts.pin.y;
    while end_y + 1 < total {
        let row = term.screen_row(end_y)?;
        if !row.wrap() {
            break;
        }
        end_y += 1;
    }

    let mut start = ScreenPoint::new(start_y, 0);
    let mut end = ScreenPoint::new(end_y, cols - 1);

    // Restrict to the contiguous run matching the anchor cell's semantic_content if requested.
    if opts.semantic_prompt_boundary {
        let anchor_sem = term
            .screen_cell(opts.pin.y, opts.pin.x)
            .map_or(0, |c| c.semantic_content());

        // Walk backward from pin while semantic_content matches.
        let mut s = opts.pin;
        while s != start {
            let Some(prev) = left_wrap(s, cols) else {
                break;
            };
            if prev.y < start_y {
                break;
            }
            let sem = term
                .screen_cell(prev.y, prev.x)
                .map_or(0, |c| c.semantic_content());
            if sem != anchor_sem {
                break;
            }
            s = prev;
        }
        start = s;

        // Walk forward from pin while semantic_content matches.
        let mut e = opts.pin;
        while e != end {
            let Some(next) = right_wrap(e, cols, total) else {
                break;
            };
            if next.y > end_y {
                break;
            }
            let sem = term
                .screen_cell(next.y, next.x)
                .map_or(0, |c| c.semantic_content());
            if sem != anchor_sem {
                break;
            }
            e = next;
        }
        end = e;
    }

    // Optionally trim leading/trailing whitespace (codepoints in `ws` plus empty cells).
    if let Some(ws) = opts.whitespace {
        let is_ws = |pt: ScreenPoint| -> bool {
            match term.screen_cell(pt.y, pt.x) {
                None => true,
                Some(c) => !c.has_text() || ws.contains(&c.cp()),
            }
        };

        while is_ws(start) {
            if start == end {
                return None;
            }
            start = right_wrap(start, cols, total)?;
        }
        while is_ws(end) {
            if end == start {
                return None;
            }
            end = left_wrap(end, cols)?;
        }
    }

    Some(Selection::new(start, end, false))
}

/// Select all non-whitespace content across the active screen (scrollback + active),
/// matching Ghostty `Screen.selectAll`.
pub fn select_all(term: &Terminal) -> Option<Selection> {
    let cols = term.cols();
    let total = term.total_rows();
    if cols == 0 || total == 0 {
        return None;
    }

    let is_ws = |pt: ScreenPoint| -> bool {
        match term.screen_cell(pt.y, pt.x) {
            None => true,
            Some(c) => !c.has_text() || DEFAULT_LINE_WHITESPACE.contains(&c.cp()),
        }
    };

    let mut start = ScreenPoint::new(0, 0);
    let mut end = ScreenPoint::new(total - 1, cols - 1);

    while is_ws(start) {
        if start == end {
            return None;
        }
        start = right_wrap(start, cols, total)?;
    }
    while is_ws(end) {
        if end == start {
            return None;
        }
        end = left_wrap(end, cols)?;
    }

    Some(Selection::new(start, end, false))
}

/// Select the semantic command-output block containing `pin`
/// (matching Ghostty `Screen.selectOutput` + `PageList.highlightSemanticContent`).
pub fn select_output(term: &Terminal, pin: ScreenPoint) -> Option<Selection> {
    let cols = term.cols();
    let total = term.total_rows();
    if cols == 0 || total == 0 || pin.y >= total || pin.x >= cols {
        return None;
    }

    // Must click on an output cell, and semantic prompts must be in use on the screen.
    if !term.semantic_prompt_seen() {
        return None;
    }
    let cell = term.screen_cell(pin.y, pin.x)?;
    if cell.semantic_content() != SEMANTIC_OUTPUT {
        return None;
    }

    // Walk backward to find the start of this output block (bounded by any non-output cell
    // or a row marked with a semantic prompt).
    let mut start = pin;
    while let Some(prev) = left_wrap(start, cols) {
        let Some(c) = term.screen_cell(prev.y, prev.x) else {
            break;
        };
        if c.semantic_content() != SEMANTIC_OUTPUT {
            break;
        }
        start = prev;
    }

    // Walk forward to find the end of this output block.
    let mut end = pin;
    while let Some(next) = right_wrap(end, cols, total) {
        let Some(c) = term.screen_cell(next.y, next.x) else {
            break;
        };
        if c.semantic_content() != SEMANTIC_OUTPUT {
            break;
        }
        end = next;
    }

    // Skip leading empty cells (default semantic_content is Output, matching Ghostty
    // `PageList.highlightSemanticContent(..., .output)`).
    while start != end {
        if let Some(c) = term.screen_cell(start.y, start.x)
            && c.has_text()
        {
            break;
        }
        start = right_wrap(start, cols, total)?;
    }

    // Trim trailing blank rows/cells from the output block.
    while end != start {
        if let Some(c) = term.screen_cell(end.y, end.x)
            && c.has_text()
        {
            break;
        }
        end = left_wrap(end, cols)?;
    }
    if let Some(c) = term.screen_cell(end.y, end.x)
        && !c.has_text()
        && start == end
    {
        return None;
    }

    Some(Selection::new(start, end, false))
}

// ---------------------------------------------------------------------------
// SelectionGesture
// ---------------------------------------------------------------------------

/// Selection granularity driven by click count or drag behavior.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionGestureBehavior {
    #[default]
    Cell = 0,
    Word = 1,
    Line = 2,
    Output = 3,
}

/// Autoscroll direction requested while dragging near top/bottom surface edges.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionGestureAutoscroll {
    #[default]
    None = 0,
    Up = 1,
    Down = 2,
}

/// Default click behaviors: single = cell, double = word, triple = line.
pub const DEFAULT_GESTURE_BEHAVIORS: [SelectionGestureBehavior; 3] = [
    SelectionGestureBehavior::Cell,
    SelectionGestureBehavior::Word,
    SelectionGestureBehavior::Line,
];

const AUTOSCROLL_BUFFER: f64 = 1.0;

/// Surface pixel geometry for drag thresholds and autoscroll bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GestureGeometry {
    pub columns: u32,
    pub cell_width: u32,
    pub padding_left: u32,
    pub screen_height: u32,
}

/// Input parameters for [`SelectionGesture::press`].
#[derive(Debug, Clone, Copy)]
pub struct GesturePress<'a> {
    /// Monotonic timestamp in nanoseconds, if available.
    pub time_ns: Option<i128>,
    pub pin: ScreenPoint,
    pub xpos: f64,
    pub ypos: f64,
    pub max_distance: f64,
    pub repeat_interval_ns: u64,
    pub word_boundary_codepoints: &'a [u32],
    pub behaviors: [SelectionGestureBehavior; 3],
}

/// Input parameters for [`SelectionGesture::drag`].
#[derive(Debug, Clone, Copy)]
pub struct GestureDrag<'a> {
    pub pin: ScreenPoint,
    pub xpos: f64,
    pub ypos: f64,
    pub rectangle: bool,
    pub word_boundary_codepoints: &'a [u32],
    pub geometry: GestureGeometry,
}

/// Input parameters for [`SelectionGesture::autoscroll_tick`].
#[derive(Debug, Clone, Copy)]
pub struct GestureAutoscrollTick<'a> {
    pub viewport_x: u16,
    pub viewport_y: u32,
    pub xpos: f64,
    pub ypos: f64,
    pub rectangle: bool,
    pub word_boundary_codepoints: &'a [u32],
    pub geometry: GestureGeometry,
}

/// Input parameters for [`SelectionGesture::release`].
#[derive(Debug, Clone, Copy)]
pub struct GestureRelease {
    pub pin: Option<ScreenPoint>,
}

/// Input parameters for [`SelectionGesture::deep_press`].
#[derive(Debug, Clone, Copy)]
pub struct GestureDeepPress<'a> {
    pub word_boundary_codepoints: &'a [u32],
}

/// Pointer-driven selection gesture state machine (matching Ghostty `SelectionGesture`).
#[derive(Debug, Clone)]
pub struct SelectionGesture {
    anchor: Option<TrackedPin>,
    click_count: u8,
    click_time_ns: Option<i128>,
    behavior: SelectionGestureBehavior,
    anchor_screen: ScreenId,
    anchor_generation: u64,
    click_xpos: f64,
    click_ypos: f64,
    dragged: bool,
    autoscroll: SelectionGestureAutoscroll,
}

impl Default for SelectionGesture {
    fn default() -> Self {
        Self::new()
    }
}

impl SelectionGesture {
    pub const fn new() -> Self {
        Self {
            anchor: None,
            click_count: 0,
            click_time_ns: None,
            behavior: SelectionGestureBehavior::Cell,
            anchor_screen: ScreenId::Primary,
            anchor_generation: 0,
            click_xpos: 0.0,
            click_ypos: 0.0,
            dragged: false,
            autoscroll: SelectionGestureAutoscroll::None,
        }
    }

    #[inline]
    pub const fn click_count(&self) -> u8 {
        self.click_count
    }

    #[inline]
    pub const fn dragged(&self) -> bool {
        self.dragged
    }

    #[inline]
    pub const fn autoscroll(&self) -> SelectionGestureAutoscroll {
        self.autoscroll
    }

    #[inline]
    pub const fn behavior(&self) -> SelectionGestureBehavior {
        self.behavior
    }

    /// Return the anchor pin's current screen point if it still belongs to the
    /// active screen and same screen generation.
    pub fn validated_anchor(&self, term: &Terminal) -> Option<ScreenPoint> {
        let pin = self.anchor?;
        if pin.screen != term.active_screen() {
            return None;
        }
        if pin.generation != term.active_screen_generation() {
            return None;
        }
        let (sy, x, _, _, _) = term.tracked_pin_location(pin)?;
        Some(ScreenPoint::new(sy, x))
    }

    /// Untrack the anchor pin if it is still registered on `term`.
    pub fn untrack_anchor(&mut self, term: &mut Terminal) {
        if let Some(pin) = self.anchor.take() {
            term.untrack_pin(pin);
        }
    }

    /// Cancel any active gesture state and untrack the anchor pin.
    pub fn reset(&mut self, term: &mut Terminal) {
        self.click_count = 0;
        self.click_time_ns = None;
        self.behavior = SelectionGestureBehavior::Cell;
        self.dragged = false;
        self.autoscroll = SelectionGestureAutoscroll::None;
        self.untrack_anchor(term);
    }

    /// Handle a primary pointer press and return any resulting selection.
    pub fn press(&mut self, term: &mut Terminal, p: GesturePress<'_>) -> Option<Selection> {
        if self.click_count > 0 && self.try_press_repeat(term, &p) {
            return self.press_selection(term, &p);
        }

        // Initial click (or repeat reset).
        self.untrack_anchor(term);
        let tracked = term.track_pin(p.pin.y, p.pin.x)?;
        self.anchor = Some(tracked);
        self.anchor_screen = tracked.screen;
        self.anchor_generation = tracked.generation;
        self.click_count = 1;
        self.behavior = p.behaviors[0];
        self.click_xpos = p.xpos;
        self.click_ypos = p.ypos;
        self.click_time_ns = p.time_ns;
        self.dragged = false;
        self.autoscroll = SelectionGestureAutoscroll::None;

        self.press_selection(term, &p)
    }

    fn try_press_repeat(&mut self, term: &mut Terminal, p: &GesturePress<'_>) -> bool {
        let reset_on_fail = |s: &mut Self, t: &mut Terminal| {
            s.click_count = 0;
            s.behavior = SelectionGestureBehavior::Cell;
            s.untrack_anchor(t);
        };

        let (Some(time), Some(prev_time)) = (p.time_ns, self.click_time_ns) else {
            reset_on_fail(self, term);
            return false;
        };
        let delta = time.saturating_sub(prev_time);
        if delta < 0 || (delta as u128) > u128::from(p.repeat_interval_ns) {
            reset_on_fail(self, term);
            return false;
        }

        let dx = p.xpos - self.click_xpos;
        let dy = p.ypos - self.click_ypos;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > p.max_distance {
            reset_on_fail(self, term);
            return false;
        }

        if self.anchor_screen != term.active_screen()
            || self.anchor_generation != term.active_screen_generation()
            || self.validated_anchor(term).is_none()
        {
            reset_on_fail(self, term);
            return false;
        }

        self.click_time_ns = Some(time);
        self.dragged = false;
        self.autoscroll = SelectionGestureAutoscroll::None;
        self.click_count = (self.click_count + 1).min(3);
        self.behavior = p.behaviors[usize::from(self.click_count - 1)];
        true
    }

    fn press_selection(&self, term: &Terminal, p: &GesturePress<'_>) -> Option<Selection> {
        match self.behavior {
            SelectionGestureBehavior::Cell => None,
            SelectionGestureBehavior::Word => select_word(term, p.pin, p.word_boundary_codepoints),
            SelectionGestureBehavior::Line => select_line(
                term,
                SelectLineOptions {
                    pin: p.pin,
                    whitespace: None,
                    semantic_prompt_boundary: false,
                },
            ),
            SelectionGestureBehavior::Output => select_output(term, p.pin),
        }
    }

    /// Handle a pointer drag and return any resulting selection.
    pub fn drag(&mut self, term: &Terminal, d: GestureDrag<'_>) -> Option<Selection> {
        if self.click_count == 0 {
            return None;
        }
        let click_pin = self.validated_anchor(term)?;
        if d.pin != click_pin {
            self.dragged = true;
        }

        let max_y = f64::from(d.geometry.screen_height);
        self.autoscroll = if d.ypos <= AUTOSCROLL_BUFFER {
            SelectionGestureAutoscroll::Up
        } else if d.ypos > max_y - AUTOSCROLL_BUFFER {
            SelectionGestureAutoscroll::Down
        } else {
            SelectionGestureAutoscroll::None
        };

        let sel = match self.behavior {
            SelectionGestureBehavior::Cell => drag_selection_cell(
                term,
                click_pin,
                d.pin,
                pixel_from_float(self.click_xpos),
                pixel_from_float(d.xpos),
                d.rectangle,
                d.geometry,
            ),
            SelectionGestureBehavior::Word => {
                drag_selection_word(term, click_pin, d.pin, d.word_boundary_codepoints)
            }
            SelectionGestureBehavior::Line => drag_selection_line(term, click_pin, d.pin),
            SelectionGestureBehavior::Output => drag_selection_output(term, click_pin, d.pin),
        };

        if self.behavior == SelectionGestureBehavior::Cell && sel.is_some() {
            self.dragged = true;
        }
        sel
    }

    /// Advance viewport autoscroll by one row and continue dragging.
    pub fn autoscroll_tick(
        &mut self,
        term: &mut Terminal,
        tick: GestureAutoscrollTick<'_>,
    ) -> Option<Selection> {
        if self.click_count == 0 {
            return None;
        }
        let delta: isize = match self.autoscroll {
            SelectionGestureAutoscroll::None => return None,
            SelectionGestureAutoscroll::Up => -1,
            SelectionGestureAutoscroll::Down => 1,
        };

        if self.validated_anchor(term).is_none() {
            self.reset(term);
            return None;
        }

        term.scroll_viewport(ScrollViewport::Delta(delta));

        if tick.viewport_x >= term.cols() || tick.viewport_y >= u32::from(term.rows()) {
            return None;
        }
        let screen_y = term.viewport_row_offset() + tick.viewport_y as usize;
        if screen_y >= term.total_rows() {
            return None;
        }
        let pin = ScreenPoint::new(screen_y, tick.viewport_x);
        self.drag(
            term,
            GestureDrag {
                pin,
                xpos: tick.xpos,
                ypos: tick.ypos,
                rectangle: tick.rectangle,
                word_boundary_codepoints: tick.word_boundary_codepoints,
                geometry: tick.geometry,
            },
        )
    }

    /// Handle a pressure deep press on the active anchor.
    pub fn deep_press(
        &mut self,
        term: &mut Terminal,
        p: GestureDeepPress<'_>,
    ) -> Option<Selection> {
        let click_pin = self.validated_anchor(term)?;
        let sel = select_word(term, click_pin, p.word_boundary_codepoints);

        self.click_count = 0;
        self.click_time_ns = None;
        self.behavior = SelectionGestureBehavior::Cell;
        self.dragged = true;
        self.autoscroll = SelectionGestureAutoscroll::None;
        self.untrack_anchor(term);

        sel
    }

    /// Handle a primary pointer release (keeps click count/time for multi-click).
    pub fn release(&mut self, term: &Terminal, r: GestureRelease) {
        if self.click_count == 0 {
            return;
        }
        if let Some(release_pin) = r.pin {
            if let Some(click_pin) = self.validated_anchor(term) {
                if release_pin != click_pin {
                    self.dragged = true;
                }
            } else {
                self.dragged = true;
            }
        } else {
            self.dragged = true;
        }
        self.autoscroll = SelectionGestureAutoscroll::None;
    }
}

#[inline]
fn pixel_from_float(value: f64) -> u32 {
    if value.is_nan() || value <= 0.0 {
        return 0;
    }
    let max = f64::from(u32::MAX);
    if value >= max {
        return u32::MAX;
    }
    value as u32
}

fn drag_selection_cell(
    term: &Terminal,
    click_pin: ScreenPoint,
    drag_pin: ScreenPoint,
    click_x: u32,
    drag_x: u32,
    rectangle: bool,
    geometry: GestureGeometry,
) -> Option<Selection> {
    if geometry.columns == 0 || geometry.cell_width == 0 {
        return None;
    }

    let threshold_point = (f64::from(geometry.cell_width) * 0.6).round() as u32;
    let pixel_span = geometry.columns.saturating_mul(geometry.cell_width);
    let max_x = pixel_span.saturating_sub(1);

    let drag_x_frac = drag_x.saturating_sub(geometry.padding_left).min(max_x) % geometry.cell_width;
    let click_x_frac =
        click_x.saturating_sub(geometry.padding_left).min(max_x) % geometry.cell_width;

    let same_pin = drag_pin == click_pin;

    let end_before_start = if same_pin {
        drag_x_frac < click_x_frac
    } else if rectangle {
        match drag_pin.x.cmp(&click_pin.x) {
            core::cmp::Ordering::Equal => drag_x_frac < click_x_frac,
            core::cmp::Ordering::Less => true,
            core::cmp::Ordering::Greater => false,
        }
    } else {
        drag_pin.before(click_pin)
    };

    let include_click_cell = if end_before_start {
        click_x_frac >= threshold_point
    } else {
        click_x_frac < threshold_point
    };

    let include_drag_cell = if end_before_start {
        drag_x_frac < threshold_point
    } else {
        drag_x_frac >= threshold_point
    };

    let cols = term.cols();
    let total = term.total_rows();

    let start_pin = if include_click_cell {
        click_pin
    } else if end_before_start {
        if rectangle {
            left_clamp(click_pin)
        } else {
            left_wrap(click_pin, cols).unwrap_or(click_pin)
        }
    } else if rectangle {
        right_clamp(click_pin, cols)
    } else {
        right_wrap(click_pin, cols, total).unwrap_or(click_pin)
    };

    let end_pin = if include_drag_cell {
        drag_pin
    } else if end_before_start {
        if rectangle {
            right_clamp(drag_pin, cols)
        } else {
            right_wrap(drag_pin, cols, total).unwrap_or(drag_pin)
        }
    } else if rectangle {
        left_clamp(drag_pin)
    } else {
        left_wrap(drag_pin, cols).unwrap_or(drag_pin)
    };

    if (!include_click_cell && same_pin)
        || (!include_click_cell && rectangle && click_pin.x == drag_pin.x)
        || (!include_click_cell && end_pin == click_pin)
        || (!include_click_cell && rectangle && end_pin.x == click_pin.x)
        || (!include_drag_cell && start_pin == drag_pin)
        || (!include_drag_cell && rectangle && start_pin.x == drag_pin.x)
    {
        return None;
    }

    Some(Selection::new(start_pin, end_pin, rectangle))
}

fn drag_selection_word(
    term: &Terminal,
    click_pin: ScreenPoint,
    drag_pin: ScreenPoint,
    boundary_codepoints: &[u32],
) -> Option<Selection> {
    let word_start = select_word_between(term, click_pin, drag_pin, boundary_codepoints)?;
    let word_current = select_word_between(term, drag_pin, click_pin, boundary_codepoints)?;
    if drag_pin.before(click_pin) {
        Some(Selection::new(word_current.start, word_start.end, false))
    } else {
        Some(Selection::new(word_start.start, word_current.end, false))
    }
}

fn drag_selection_line(
    term: &Terminal,
    click_pin: ScreenPoint,
    drag_pin: ScreenPoint,
) -> Option<Selection> {
    let line = select_line(
        term,
        SelectLineOptions {
            pin: drag_pin,
            whitespace: None,
            semantic_prompt_boundary: false,
        },
    )?;
    let mut sel = select_line(
        term,
        SelectLineOptions {
            pin: click_pin,
            whitespace: None,
            semantic_prompt_boundary: false,
        },
    )?;
    if drag_pin.before(click_pin) {
        sel.start = line.start;
    } else {
        sel.end = line.end;
    }
    Some(sel)
}

fn drag_selection_output(
    term: &Terminal,
    click_pin: ScreenPoint,
    drag_pin: ScreenPoint,
) -> Option<Selection> {
    let mut sel = select_output(term, click_pin)?;
    let Some(current) = select_output(term, drag_pin) else {
        return Some(sel);
    };
    if drag_pin.before(click_pin) {
        sel.start = current.start;
    } else {
        sel.end = current.end;
    }
    Some(sel)
}
