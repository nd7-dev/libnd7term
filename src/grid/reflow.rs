//! Screen resize, row-by-row soft-wrap reflow (`ReflowCursor`), and tracked pin remapping.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, VecDeque};

use super::page::{
    CellWide, HyperlinkEntry, PAGE_ROWS, PackedCell, Page, ROW_SEMANTIC_NONE, ROW_SEMANTIC_PROMPT,
    ROW_SEMANTIC_PROMPT_CONTINUATION, Style, StyleColor,
};
use super::types::{SavedCursor, ScreenId};

/// Resize error returned by [`Terminal::resize`] when `cols == 0` or `rows == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidResize;

#[derive(Clone)]
struct ReflowCell {
    cell: PackedCell,
    style: Style,
    grapheme: Option<Vec<u32>>,
    hyperlink: Option<HyperlinkEntry>,
}

impl ReflowCell {
    const fn empty() -> Self {
        Self {
            cell: PackedCell::EMPTY,
            style: Style {
                fg: StyleColor::None,
                bg: StyleColor::None,
                underline_color: StyleColor::None,
                flags: 0,
            },
            grapheme: None,
            hyperlink: None,
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        // Matches Ghostty `page.Cell.isEmpty` (`page.zig:2764-2779`).
        self.cell.content_tag() <= 1
            && !self.cell.has_text()
            && self.cell.wide() == CellWide::Narrow
    }
}

struct ReflowRow {
    wrap: bool,
    wrap_continuation: bool,
    semantic_prompt: u8,
    cells: Vec<ReflowCell>,
}

impl ReflowRow {
    fn blank(cols: usize) -> Self {
        Self {
            wrap: false,
            wrap_continuation: false,
            semantic_prompt: 0,
            cells: vec![ReflowCell::empty(); cols],
        }
    }

    fn has_no_text(&self) -> bool {
        !self.cells.iter().any(|c| c.cell.has_text())
    }
}

/// Opaque handle identifying a tracked grid position on a specific screen generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackedPin {
    pub screen: ScreenId,
    pub generation: u64,
    pub id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TrackedPinEntry {
    /// Screen-absolute row index (`0..total_rows`), or `None` once evicted/garbage.
    pub(super) screen_y: Option<usize>,
    pub(super) x: u16,
}

/// Geometry and policy parameters for a screen resize operation.
#[derive(Debug, Clone, Copy)]
pub(super) struct ResizeSpec {
    pub(super) old_cols: u16,
    pub(super) old_rows: u16,
    pub(super) new_cols: u16,
    pub(super) new_rows: u16,
    pub(super) reflow: bool,
    pub(super) no_scrollback: bool,
    pub(super) pull_scrollback: bool,
}

/// Mutable screen state updated in place by [`resize_screen_pages`].
pub(super) struct ScreenResizeTarget<'a> {
    pub(super) pages: &'a mut VecDeque<Box<Page>>,
    pub(super) total_rows: &'a mut usize,
    pub(super) cursor_x: &'a mut u16,
    pub(super) cursor_y: &'a mut u16,
    pub(super) pending_wrap: &'a mut bool,
    pub(super) saved_cursor: &'a mut Option<SavedCursor>,
    pub(super) tracked_pins: &'a mut HashMap<u64, TrackedPinEntry>,
    pub(super) next_page_serial: &'a mut u64,
}

struct CursorTrack {
    abs_y: usize,
    x: usize,
    evicted: bool,
    old_active_y: usize,
}

fn resize_rows_step(
    rows: &mut Vec<ReflowRow>,
    cur_cols: usize,
    cur_rows: usize,
    new_rows: usize,
    cursor: &mut CursorTrack,
    spec: ResizeSpec,
    tracked_pins: &mut HashMap<u64, TrackedPinEntry>,
) {
    if new_rows == cur_rows {
        return;
    }
    if new_rows < cur_rows {
        let max_trim = cur_rows - new_rows;
        let mut trimmed = 0usize;
        while trimmed < max_trim && rows.len() > 1 {
            let last_y = rows.len() - 1;
            if last_y == cursor.abs_y {
                break;
            }
            if tracked_pins.values().any(|p| p.screen_y == Some(last_y)) {
                break;
            }
            if !rows[last_y].has_no_text() {
                break;
            }
            rows.pop();
            trimmed += 1;
        }
        if spec.no_scrollback && rows.len() > new_rows {
            let excess = rows.len() - new_rows;
            rows.drain(0..excess);
            if cursor.abs_y < excess {
                cursor.abs_y = 0;
                cursor.evicted = true;
            } else {
                cursor.abs_y -= excess;
            }
            for entry in tracked_pins.values_mut() {
                if let Some(sy) = entry.screen_y {
                    entry.screen_y = if sy < excess { None } else { Some(sy - excess) };
                }
            }
        }
        while rows.len() < new_rows {
            rows.push(ReflowRow::blank(cur_cols));
        }
    } else {
        // Growing rows (`PageList.zig:3189-3230`): only pull scrollback when
        // `pull_scrollback` is enabled AND cursor is on the bottom active row.
        let pull =
            !spec.no_scrollback && spec.pull_scrollback && cursor.old_active_y >= cur_rows - 1;
        if !pull {
            for _ in 0..(new_rows - cur_rows) {
                rows.push(ReflowRow::blank(cur_cols));
            }
        } else {
            while rows.len() < new_rows {
                rows.push(ReflowRow::blank(cur_cols));
            }
        }
    }
}

fn resize_cols_step(
    raw_rows: Vec<ReflowRow>,
    old_c: usize,
    new_c: usize,
    cur_r: usize,
    cursor: &mut CursorTrack,
    spec: ResizeSpec,
    tracked_pins: &mut HashMap<u64, TrackedPinEntry>,
) -> Vec<ReflowRow> {
    let reflow = spec.reflow;
    let no_scrollback = spec.no_scrollback;
    let pull_scrollback = spec.pull_scrollback;
    let cur_abs_y = &mut cursor.abs_y;
    let cur_x = &mut cursor.x;
    if new_c == old_c {
        return raw_rows;
    }

    if !reflow {
        let mut out_rows = Vec::with_capacity(raw_rows.len());
        for mut row in raw_rows {
            if new_c < old_c {
                row.cells.truncate(new_c);
                row.wrap = false;
                if let Some(last) = row.cells.last_mut()
                    && (last.cell.wide() == CellWide::Wide
                        || last.cell.wide() == CellWide::SpacerHead)
                {
                    *last = ReflowCell::empty();
                }
            } else {
                row.cells.resize(new_c, ReflowCell::empty());
            }
            out_rows.push(row);
        }
        *cur_x = (*cur_x).min(new_c - 1);
        return out_rows;
    }

    // Snapshot preserved-cursor and active-top metrics before reflow (`PageList.zig:1429-1485`).
    let old_active_top = raw_rows.len().saturating_sub(cur_r);
    let old_cur_in_active = *cur_abs_y >= old_active_top;
    let old_cur_active_y = cur_abs_y.saturating_sub(old_active_top);
    let remaining_rows = cur_r.saturating_sub(old_cur_active_y + 1);
    let wrapped_before = if old_cur_in_active && !raw_rows.is_empty() {
        let end = (*cur_abs_y).min(raw_rows.len() - 1);
        raw_rows[old_active_top..=end]
            .iter()
            .filter(|r| r.wrap_continuation)
            .count()
    } else {
        0
    };

    // Row-by-row ReflowCursor matching Ghostty `PageList.zig:1752-2435`.
    let mut out_rows: Vec<ReflowRow> = Vec::with_capacity(raw_rows.len().max(1));
    out_rows.push(ReflowRow::blank(new_c));
    let mut dst_x: usize = 0;
    let mut dst_pw: bool = false;
    let mut new_rows: usize = 0;

    let orig_cur_y = *cur_abs_y;
    let orig_cur_x = (*cur_x).min(old_c.saturating_sub(1));
    let mut new_cur_abs_y = orig_cur_y;
    let mut new_cur_x = orig_cur_x;
    let mut cur_moved = false;
    let mut active_top_dst_y: Option<usize> = None;

    // Track pin destinations in a snapshot so moving pins doesn't re-match later rows.
    let mut pin_remaps: Vec<(u64, Option<usize>, u16)> = tracked_pins
        .iter()
        .map(|(&id, e)| (id, e.screen_y, e.x))
        .collect();
    let mut pin_moved: Vec<bool> = vec![false; pin_remaps.len()];

    for (src_y, src_row) in raw_rows.iter().enumerate() {
        let mut cols_len = src_row.cells.len();
        if !src_row.wrap {
            while cols_len > 0 && src_row.cells[cols_len - 1].is_empty() {
                cols_len -= 1;
            }
            if cols_len == 0 && src_row.semantic_prompt != 0 {
                cols_len = 1.min(src_row.cells.len());
            }
        }

        let effective_dst_x = if new_rows > 0 || dst_pw { 0 } else { dst_x };
        let mut row_has_pins = false;
        for (pi, &mut (_, sy, ref mut px)) in pin_remaps.iter_mut().enumerate() {
            if pin_moved[pi] || sy != Some(src_y) {
                continue;
            }
            row_has_pins = true;
            let px_usize = usize::from(*px);
            if px_usize >= cols_len {
                *px = px_usize.min(new_c - 1 - effective_dst_x) as u16;
            }
            cols_len = cols_len.max(usize::from(*px) + 1).min(src_row.cells.len());
        }

        let track_active_top = !pull_scrollback && src_y == old_active_top;
        if track_active_top {
            cols_len = cols_len.max(1).min(src_row.cells.len());
        }

        let cur_on_row = src_y == orig_cur_y;
        if cur_on_row {
            cols_len = cols_len.max(orig_cur_x + 1).min(src_row.cells.len());
        }

        if cols_len == 0 {
            if !src_row.wrap_continuation {
                new_rows += 1;
            }
            continue;
        }

        while new_rows > 0 {
            out_rows.push(ReflowRow::blank(new_c));
            dst_x = 0;
            dst_pw = false;
            new_rows -= 1;
        }

        let cur_dst = out_rows.last_mut().expect("dst row");
        if !src_row.wrap_continuation
            || (!dst_pw && (dst_x == 0 || cur_dst.semantic_prompt == ROW_SEMANTIC_NONE))
        {
            cur_dst.semantic_prompt = src_row.semantic_prompt;
        }

        let mut sx = 0usize;
        while sx < cols_len {
            if dst_pw {
                out_rows.last_mut().expect("dst row").wrap = true;
                let mut next_row = ReflowRow::blank(new_c);
                next_row.wrap_continuation = true;
                next_row.semantic_prompt = if src_row.semantic_prompt == ROW_SEMANTIC_PROMPT {
                    ROW_SEMANTIC_PROMPT_CONTINUATION
                } else {
                    src_row.semantic_prompt
                };
                out_rows.push(next_row);
                dst_x = 0;
                dst_pw = false;
            }

            let dst_y = out_rows.len() - 1;
            if track_active_top && sx == 0 && active_top_dst_y.is_none() {
                active_top_dst_y = Some(dst_y);
            }
            if !cur_moved && cur_on_row && sx == orig_cur_x {
                new_cur_abs_y = dst_y;
                new_cur_x = dst_x;
                cur_moved = true;
            }
            if row_has_pins {
                for (pi, &mut (_, ref mut sy, ref mut px)) in pin_remaps.iter_mut().enumerate() {
                    if !pin_moved[pi] && *sy == Some(src_y) && usize::from(*px) == sx {
                        *sy = Some(dst_y);
                        *px = dst_x as u16;
                        pin_moved[pi] = true;
                    }
                }
            }

            let item = &src_row.cells[sx];
            match item.cell.content_tag() {
                0 | 1 => match item.cell.wide() {
                    CellWide::SpacerHead => {
                        sx += 1;
                    }
                    CellWide::Wide => {
                        if new_c > 1 {
                            if dst_x == new_c - 1 {
                                out_rows[dst_y].cells[dst_x] = ReflowCell {
                                    cell: PackedCell::spacer_head(0),
                                    style: Style::default(),
                                    grapheme: None,
                                    hyperlink: None,
                                };
                                dst_pw = true;
                                continue;
                            }
                            out_rows[dst_y].cells[dst_x] = item.clone();
                            if dst_x + 1 == new_c {
                                dst_pw = true;
                            } else {
                                dst_x += 1;
                            }
                            sx += 1;
                        } else {
                            out_rows[dst_y].cells[dst_x] = ReflowCell::empty();
                            dst_pw = true;
                            if cur_on_row && sx + 1 == orig_cur_x {
                                new_cur_abs_y = dst_y;
                                new_cur_x = dst_x;
                            }
                            if row_has_pins {
                                for (pi, &mut (_, ref mut sy, ref mut px)) in
                                    pin_remaps.iter_mut().enumerate()
                                {
                                    if !pin_moved[pi]
                                        && *sy == Some(src_y)
                                        && usize::from(*px) == sx + 1
                                    {
                                        *sy = Some(dst_y);
                                        *px = dst_x as u16;
                                        pin_moved[pi] = true;
                                    }
                                }
                            }
                            sx += 2;
                        }
                    }
                    CellWide::SpacerTail => {
                        if new_c > 1 {
                            out_rows[dst_y].cells[dst_x] = item.clone();
                            if dst_x + 1 == new_c {
                                dst_pw = true;
                            } else {
                                dst_x += 1;
                            }
                        }
                        sx += 1;
                    }
                    CellWide::Narrow => {
                        out_rows[dst_y].cells[dst_x] = item.clone();
                        if dst_x + 1 == new_c {
                            dst_pw = true;
                        } else {
                            dst_x += 1;
                        }
                        sx += 1;
                    }
                },
                _ => {
                    out_rows[dst_y].cells[dst_x] = item.clone();
                    if dst_x + 1 == new_c {
                        dst_pw = true;
                    } else {
                        dst_x += 1;
                    }
                    sx += 1;
                }
            }
        }

        if !src_row.wrap {
            new_rows += 1;
        }
    }

    for (id, sy, px) in pin_remaps {
        if let Some(entry) = tracked_pins.get_mut(&id) {
            entry.screen_y = sy;
            entry.x = px;
        }
    }

    // Ensure at least `cur_r` rows exist after unwrapping (`PageList.zig:1612-1619`).
    while out_rows.len() < cur_r {
        out_rows.push(ReflowRow::blank(new_c));
    }

    if no_scrollback {
        if out_rows.len() > cur_r {
            let excess = out_rows.len() - cur_r;
            out_rows.drain(0..excess);
            new_cur_abs_y = new_cur_abs_y.saturating_sub(excess);
            for entry in tracked_pins.values_mut() {
                if let Some(sy) = entry.screen_y {
                    entry.screen_y = if sy < excess { None } else { Some(sy - excess) };
                }
            }
        }
    } else if !pull_scrollback {
        // Pad bottom so `active_top` stays at top of active area (`PageList.zig:1637-1642`).
        let new_sb = out_rows.len().saturating_sub(cur_r);
        if let Some(at_y) = active_top_dst_y
            && at_y >= new_sb
        {
            for _ in 0..(at_y - new_sb) {
                out_rows.push(ReflowRow::blank(new_c));
            }
        }
    } else if old_cur_in_active {
        // Preserved-cursor padding (`PageList.zig:1645-1679`).
        let new_sb = out_rows.len().saturating_sub(cur_r);
        if new_cur_abs_y >= new_sb {
            let new_cur_active_y = new_cur_abs_y - new_sb;
            let wrapped_after = out_rows[new_sb..=new_cur_abs_y]
                .iter()
                .filter(|r| r.wrap_continuation)
                .count();
            let current = cur_r.saturating_sub(new_cur_active_y + 1);
            let req_rows = remaining_rows
                .saturating_sub(wrapped_after.saturating_sub(wrapped_before))
                .saturating_sub(current);
            for _ in 0..req_rows {
                out_rows.push(ReflowRow::blank(new_c));
            }
        }
    }

    *cur_abs_y = new_cur_abs_y;
    *cur_x = new_cur_x;
    out_rows
}

pub(super) fn resize_screen_pages(target: ScreenResizeTarget<'_>, spec: ResizeSpec) {
    // Track `saved_cursor` as a temporary pin across resize (Ghostty `Screen.zig:2150-2158`).
    const SAVED_CURSOR_PIN_ID: u64 = u64::MAX;

    let old_c = usize::from(spec.old_cols);
    let old_r = usize::from(spec.old_rows);
    let new_c = usize::from(spec.new_cols);
    let new_r = usize::from(spec.new_rows);
    let old_sb = (*target.total_rows).saturating_sub(old_r);
    let old_cursor_y_active = usize::from(*target.cursor_y);
    let mut cursor = CursorTrack {
        abs_y: old_sb + old_cursor_y_active,
        x: usize::from(*target.cursor_x),
        evicted: false,
        old_active_y: old_cursor_y_active,
    };
    let pw = *target.pending_wrap;

    if let Some(saved) = target.saved_cursor.as_ref() {
        target.tracked_pins.insert(
            SAVED_CURSOR_PIN_ID,
            TrackedPinEntry {
                screen_y: Some(old_sb + usize::from(saved.y)),
                x: saved.x,
            },
        );
    }

    // Extract all existing rows from pages.
    let mut rows: Vec<ReflowRow> = Vec::with_capacity(*target.total_rows);
    for page in target.pages.iter() {
        for ly in 0..page.rows_len() {
            let row = page.row(ly).expect("row");
            let mut cells = Vec::with_capacity(old_c);
            for x in 0..spec.old_cols {
                let c = page.cell(x, ly).unwrap_or(PackedCell::EMPTY);
                let sid = c.style_id();
                let style = if sid != 0 {
                    page.style(sid)
                } else {
                    Style::default()
                };
                let grapheme = if c.has_grapheme() {
                    page.cell_graphemes(x, ly).map(|s| s.to_vec())
                } else {
                    None
                };
                let hyperlink = if c.has_hyperlink() {
                    page.cell_hyperlink(x, ly).cloned()
                } else {
                    None
                };
                cells.push(ReflowCell {
                    cell: c,
                    style,
                    grapheme,
                    hyperlink,
                });
            }
            rows.push(ReflowRow {
                wrap: row.wrap(),
                wrap_continuation: row.wrap_continuation(),
                semantic_prompt: row.semantic_prompt(),
                cells,
            });
        }
    }

    // Match Ghostty `PageList.resize` ordering (`PageList.zig:1366-1398`).
    if !spec.reflow || new_c == old_c {
        let non_reflow = ResizeSpec {
            reflow: false,
            ..spec
        };
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            old_r,
            &mut cursor,
            non_reflow,
            target.tracked_pins,
        );
        resize_rows_step(
            &mut rows,
            new_c,
            old_r,
            new_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
    } else if new_c > old_c {
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            old_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
        resize_rows_step(
            &mut rows,
            new_c,
            old_r,
            new_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
    } else {
        resize_rows_step(
            &mut rows,
            old_c,
            old_r,
            new_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            new_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
    }

    let out_rows = rows;
    let final_total = out_rows.len();
    for entry in target.tracked_pins.values_mut() {
        entry.x = entry.x.min(spec.new_cols - 1);
        if let Some(sy) = entry.screen_y
            && sy >= final_total
        {
            entry.screen_y = Some(final_total - 1);
        }
    }

    let new_sb = out_rows.len().saturating_sub(new_r);
    // Match Ghostty `Screen.cursorReload()` + `Screen.zig:2275-2278`:
    // if resize pushed the cursor row above the active area, snap cursor to (0, 0),
    // and then advance right by 1 if pending_wrap is still set away from the right edge.
    let (mut active_cur_x, active_cur_y) = if cursor.evicted || cursor.abs_y < new_sb {
        (0usize, 0usize)
    } else {
        (
            cursor.x.min(new_c - 1),
            (cursor.abs_y - new_sb).min(new_r - 1),
        )
    };
    let mut final_pw = pw;
    if final_pw && active_cur_x != new_c - 1 {
        final_pw = false;
        active_cur_x = (active_cur_x + 1).min(new_c - 1);
    }
    let active_cur_x = active_cur_x as u16;
    let active_cur_y = active_cur_y as u16;

    // Pack `out_rows` into fresh `Box<Page>` chunks.
    let page_cap = PAGE_ROWS.max(spec.new_rows);
    let mut new_pages: VecDeque<Box<Page>> = VecDeque::new();
    for r in out_rows {
        if new_pages.back().is_none_or(|p| !p.has_capacity()) {
            let s = *target.next_page_serial;
            *target.next_page_serial = target.next_page_serial.wrapping_add(1).max(1);
            new_pages.push_back(Page::with_serial(spec.new_cols, page_cap, s));
        }
        let page = new_pages.back_mut().expect("tail page");
        let ly = page.push_blank_row();
        let mut any_styled = false;
        for (x, item) in r.cells.into_iter().enumerate() {
            let xu = x as u16;
            let mut cell = item.cell;
            if !item.style.is_default() {
                let sid = page.intern_style(item.style);
                let cleared = cell.0 & !(0xFFFFu64 << 26);
                cell.0 = cleared | ((sid as u64) << 26);
                any_styled = true;
            } else {
                cell.0 &= !(0xFFFFu64 << 26);
                if cell.content_tag() >= 2 {
                    any_styled = true;
                }
            }
            cell.set_grapheme(false);
            cell.set_hyperlink(false);
            page.row_cells_mut(ly)[x] = cell;
            if let Some(g) = item.grapheme {
                page.set_cell_graphemes(xu, ly, &g);
            }
            if let Some(h) = item.hyperlink {
                let lid = page.intern_hyperlink(h.id.as_deref(), &h.uri);
                page.set_cell_hyperlink(xu, ly, lid);
            }
        }
        let prow = page.row_mut(ly).expect("row");
        prow.set_wrap(r.wrap);
        prow.set_wrap_continuation(r.wrap_continuation);
        prow.set_semantic_prompt(r.semantic_prompt);
        if any_styled {
            prow.set_styled(true);
        }
        prow.set_dirty(true);
    }

    *target.pages = new_pages;
    *target.total_rows = target.pages.iter().map(|p| usize::from(p.rows_len())).sum();
    *target.cursor_x = active_cur_x;
    *target.cursor_y = active_cur_y;
    *target.pending_wrap = final_pw;

    if let Some(entry) = target.tracked_pins.remove(&SAVED_CURSOR_PIN_ID)
        && let Some(saved) = target.saved_cursor.as_mut()
    {
        let new_sb = (*target.total_rows).saturating_sub(new_r);
        if let Some(sy) = entry.screen_y
            && sy >= new_sb
        {
            saved.x = entry.x.min(spec.new_cols - 1);
            saved.y = (sy - new_sb).min(usize::from(spec.new_rows - 1)) as u16;
        } else {
            saved.x = 0;
            saved.y = 0;
        }
    }
}
