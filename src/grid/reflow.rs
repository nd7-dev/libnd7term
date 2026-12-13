//! Screen resize, row-by-row soft-wrap reflow (`ReflowCursor`), and tracked pin remapping.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, VecDeque};

use super::page::{
    CellWide, HyperlinkEntry, PAGE_ROWS, PackedCell, Page, ROW_SEMANTIC_NONE, ROW_SEMANTIC_PROMPT,
    ROW_SEMANTIC_PROMPT_CONTINUATION,
};
use super::types::{SavedCursor, ScreenId};

/// Resize error returned by [`crate::Terminal::resize`] when `cols == 0` or `rows == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidResize;

/// Compact 16-byte `Copy` cell used during reflow.
///
/// Styles remain on the source `Page` (addressed via `src_page` + `cell.style_id()`),
/// and sparse graphemes/hyperlinks live in a side vector (`extra_idx` is 1-based).
#[derive(Clone, Copy)]
struct ReflowCell {
    cell: PackedCell,
    src_page: u32,
    extra_idx: u32,
}

impl ReflowCell {
    const EMPTY: Self = Self {
        cell: PackedCell::EMPTY,
        src_page: u32::MAX,
        extra_idx: 0,
    };

    #[inline]
    const fn spacer_head() -> Self {
        Self {
            cell: PackedCell::spacer_head(0),
            src_page: u32::MAX,
            extra_idx: 0,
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

struct ReflowExtra {
    grapheme: Option<Vec<u32>>,
    hyperlink: Option<HyperlinkEntry>,
}

#[derive(Clone, Copy, Default)]
struct ReflowRowMeta {
    wrap: bool,
    wrap_continuation: bool,
    semantic_prompt: u8,
}

/// Contiguous slab of rows for allocation-light reflow.
struct RowBuf {
    cols: usize,
    meta: Vec<ReflowRowMeta>,
    cells: Vec<ReflowCell>,
}

impl RowBuf {
    fn with_capacity(cols: usize, rows_cap: usize) -> Self {
        Self {
            cols,
            meta: Vec::with_capacity(rows_cap),
            cells: Vec::with_capacity(rows_cap.saturating_mul(cols)),
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.meta.len()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.meta.is_empty()
    }

    #[inline]
    fn row_cells(&self, y: usize) -> &[ReflowCell] {
        let start = y * self.cols;
        &self.cells[start..start + self.cols]
    }

    #[inline]
    fn row_cells_mut(&mut self, y: usize) -> &mut [ReflowCell] {
        let start = y * self.cols;
        &mut self.cells[start..start + self.cols]
    }

    #[inline]
    fn push_blank(&mut self) {
        self.meta.push(ReflowRowMeta::default());
        self.cells
            .resize(self.cells.len() + self.cols, ReflowCell::EMPTY);
    }

    #[inline]
    fn push_blank_many(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.meta
            .resize(self.meta.len() + n, ReflowRowMeta::default());
        self.cells
            .resize(self.cells.len() + n * self.cols, ReflowCell::EMPTY);
    }

    #[inline]
    fn pop(&mut self) {
        if self.meta.pop().is_some() {
            let new_len = self.cells.len() - self.cols;
            self.cells.truncate(new_len);
        }
    }

    #[inline]
    fn drain_front(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.meta.drain(0..n);
        self.cells.drain(0..n * self.cols);
    }

    #[inline]
    fn row_has_no_text(&self, y: usize) -> bool {
        !self.row_cells(y).iter().any(|c| c.cell.has_text())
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
    rows: &mut RowBuf,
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
            if !tracked_pins.is_empty() && tracked_pins.values().any(|p| p.screen_y == Some(last_y))
            {
                break;
            }
            if !rows.row_has_no_text(last_y) {
                break;
            }
            rows.pop();
            trimmed += 1;
        }
        if spec.no_scrollback && rows.len() > new_rows {
            let excess = rows.len() - new_rows;
            rows.drain_front(excess);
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
        if rows.len() < new_rows {
            rows.push_blank_many(new_rows - rows.len());
        }
    } else {
        // Growing rows (`PageList.zig:3189-3230`): only pull scrollback when
        // `pull_scrollback` is enabled AND cursor is on the bottom active row.
        let pull =
            !spec.no_scrollback && spec.pull_scrollback && cursor.old_active_y >= cur_rows - 1;
        if !pull {
            rows.push_blank_many(new_rows - cur_rows);
        } else if rows.len() < new_rows {
            rows.push_blank_many(new_rows - rows.len());
        }
    }
}

fn resize_cols_step(
    raw_rows: RowBuf,
    old_c: usize,
    new_c: usize,
    cur_r: usize,
    cursor: &mut CursorTrack,
    spec: ResizeSpec,
    tracked_pins: &mut HashMap<u64, TrackedPinEntry>,
) -> RowBuf {
    let reflow = spec.reflow;
    let no_scrollback = spec.no_scrollback;
    let pull_scrollback = spec.pull_scrollback;
    let cur_abs_y = &mut cursor.abs_y;
    let cur_x = &mut cursor.x;
    if new_c == old_c {
        return raw_rows;
    }

    if !reflow {
        let n = raw_rows.len();
        let mut out = RowBuf::with_capacity(new_c, n);
        let copy_c = old_c.min(new_c);
        for y in 0..n {
            let mut m = raw_rows.meta[y];
            if new_c < old_c {
                m.wrap = false;
            }
            out.meta.push(m);
            let src = raw_rows.row_cells(y);
            let dst_start = out.cells.len();
            out.cells.extend_from_slice(&src[..copy_c]);
            if new_c > old_c {
                out.cells.resize(dst_start + new_c, ReflowCell::EMPTY);
            } else if new_c < old_c && copy_c > 0 {
                let last = &mut out.cells[dst_start + copy_c - 1];
                if last.cell.wide() == CellWide::Wide || last.cell.wide() == CellWide::SpacerHead {
                    *last = ReflowCell::EMPTY;
                }
            }
        }
        *cur_x = (*cur_x).min(new_c - 1);
        return out;
    }

    // Snapshot preserved-cursor and active-top metrics before reflow (`PageList.zig:1429-1485`).
    let old_active_top = raw_rows.len().saturating_sub(cur_r);
    let old_cur_in_active = *cur_abs_y >= old_active_top;
    let old_cur_active_y = cur_abs_y.saturating_sub(old_active_top);
    let remaining_rows = cur_r.saturating_sub(old_cur_active_y + 1);
    let wrapped_before = if old_cur_in_active && !raw_rows.is_empty() {
        let end = (*cur_abs_y).min(raw_rows.len() - 1);
        raw_rows.meta[old_active_top..=end]
            .iter()
            .filter(|r| r.wrap_continuation)
            .count()
    } else {
        0
    };

    // Row-by-row ReflowCursor matching Ghostty `PageList.zig:1752-2435`.
    let est_rows = if new_c < old_c {
        raw_rows
            .len()
            .saturating_mul(old_c.div_ceil(new_c))
            .min(raw_rows.len().saturating_mul(4))
            .max(1)
    } else {
        raw_rows.len().max(1)
    };
    let mut out_rows = RowBuf::with_capacity(new_c, est_rows);
    out_rows.push_blank();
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
    let has_any_pins = !pin_remaps.is_empty();

    for src_y in 0..raw_rows.len() {
        let src_meta = raw_rows.meta[src_y];
        let src_cells = raw_rows.row_cells(src_y);
        let mut cols_len = old_c;
        if !src_meta.wrap {
            while cols_len > 0 && src_cells[cols_len - 1].is_empty() {
                cols_len -= 1;
            }
            if cols_len == 0 && src_meta.semantic_prompt != 0 {
                cols_len = 1.min(old_c);
            }
        }

        let effective_dst_x = if new_rows > 0 || dst_pw { 0 } else { dst_x };
        let mut row_has_pins = false;
        if has_any_pins {
            for (pi, &mut (_, sy, ref mut px)) in pin_remaps.iter_mut().enumerate() {
                if pin_moved[pi] || sy != Some(src_y) {
                    continue;
                }
                row_has_pins = true;
                let px_usize = usize::from(*px);
                if px_usize >= cols_len {
                    *px = px_usize.min(new_c - 1 - effective_dst_x) as u16;
                }
                cols_len = cols_len.max(usize::from(*px) + 1).min(old_c);
            }
        }

        let track_active_top = !pull_scrollback && src_y == old_active_top;
        if track_active_top {
            cols_len = cols_len.max(1).min(old_c);
        }

        let cur_on_row = src_y == orig_cur_y;
        if cur_on_row {
            cols_len = cols_len.max(orig_cur_x + 1).min(old_c);
        }

        if cols_len == 0 {
            if !src_meta.wrap_continuation {
                new_rows += 1;
            }
            continue;
        }

        if new_rows > 0 {
            out_rows.push_blank_many(new_rows);
            dst_x = 0;
            dst_pw = false;
            new_rows = 0;
        }

        let last_y = out_rows.len() - 1;
        let cur_dst_meta = &mut out_rows.meta[last_y];
        if !src_meta.wrap_continuation
            || (!dst_pw && (dst_x == 0 || cur_dst_meta.semantic_prompt == ROW_SEMANTIC_NONE))
        {
            cur_dst_meta.semantic_prompt = src_meta.semantic_prompt;
        }

        const WIDE_MASK: u64 = 0x3 << 42;
        let mut sx = 0usize;
        while sx < cols_len {
            if dst_pw {
                let prev_y = out_rows.len() - 1;
                out_rows.meta[prev_y].wrap = true;
                out_rows.push_blank();
                let next_y = out_rows.len() - 1;
                let next_meta = &mut out_rows.meta[next_y];
                next_meta.wrap_continuation = true;
                next_meta.semantic_prompt = if src_meta.semantic_prompt == ROW_SEMANTIC_PROMPT {
                    ROW_SEMANTIC_PROMPT_CONTINUATION
                } else {
                    src_meta.semantic_prompt
                };
                dst_x = 0;
                dst_pw = false;
            }

            let dst_y = out_rows.len() - 1;
            if !cur_on_row && !row_has_pins && !track_active_top {
                let avail = (cols_len - sx).min(new_c - dst_x);
                let src_slice = &src_cells[sx..sx + avail];
                let mut n = 0usize;
                while n < avail && (src_slice[n].cell.0 & WIDE_MASK) == 0 {
                    n += 1;
                }
                if n > 0 {
                    out_rows.row_cells_mut(dst_y)[dst_x..dst_x + n]
                        .copy_from_slice(&src_slice[..n]);
                    sx += n;
                    dst_x += n;
                    if dst_x == new_c {
                        dst_x -= 1;
                        dst_pw = true;
                    }
                    continue;
                }
            }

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

            let item = src_cells[sx];
            let dst_row = out_rows.row_cells_mut(dst_y);
            match item.cell.content_tag() {
                0 | 1 => match item.cell.wide() {
                    CellWide::SpacerHead => {
                        sx += 1;
                    }
                    CellWide::Wide => {
                        if new_c > 1 {
                            if dst_x == new_c - 1 {
                                dst_row[dst_x] = ReflowCell::spacer_head();
                                dst_pw = true;
                                continue;
                            }
                            dst_row[dst_x] = item;
                            if dst_x + 1 == new_c {
                                dst_pw = true;
                            } else {
                                dst_x += 1;
                            }
                            sx += 1;
                        } else {
                            dst_row[dst_x] = ReflowCell::EMPTY;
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
                            dst_row[dst_x] = item;
                            if dst_x + 1 == new_c {
                                dst_pw = true;
                            } else {
                                dst_x += 1;
                            }
                        }
                        sx += 1;
                    }
                    CellWide::Narrow => {
                        dst_row[dst_x] = item;
                        if dst_x + 1 == new_c {
                            dst_pw = true;
                        } else {
                            dst_x += 1;
                        }
                        sx += 1;
                    }
                },
                _ => {
                    dst_row[dst_x] = item;
                    if dst_x + 1 == new_c {
                        dst_pw = true;
                    } else {
                        dst_x += 1;
                    }
                    sx += 1;
                }
            }
        }

        if !src_meta.wrap {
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
    if out_rows.len() < cur_r {
        out_rows.push_blank_many(cur_r - out_rows.len());
    }

    if no_scrollback {
        if out_rows.len() > cur_r {
            let excess = out_rows.len() - cur_r;
            out_rows.drain_front(excess);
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
            out_rows.push_blank_many(at_y - new_sb);
        }
    } else if old_cur_in_active {
        // Preserved-cursor padding (`PageList.zig:1645-1679`).
        let new_sb = out_rows.len().saturating_sub(cur_r);
        if new_cur_abs_y >= new_sb {
            let new_cur_active_y = new_cur_abs_y - new_sb;
            let wrapped_after = out_rows.meta[new_sb..=new_cur_abs_y]
                .iter()
                .filter(|r| r.wrap_continuation)
                .count();
            let current = cur_r.saturating_sub(new_cur_active_y + 1);
            let req_rows = remaining_rows
                .saturating_sub(wrapped_after.saturating_sub(wrapped_before))
                .saturating_sub(current);
            out_rows.push_blank_many(req_rows);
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

    // Extract all existing rows from pages into a single flat slab of 16-byte `Copy` cells.
    let mut rows = RowBuf::with_capacity(old_c, *target.total_rows);
    let mut extras: Vec<ReflowExtra> = Vec::new();
    for (pidx, page) in target.pages.iter().enumerate() {
        let src_page = pidx as u32;
        for ly in 0..page.rows_len() {
            let row = page.row_at(ly);
            let src_cells = page.row_cells(ly);
            let row_has_extras = row.grapheme() || row.hyperlink();
            rows.meta.push(ReflowRowMeta {
                wrap: row.wrap(),
                wrap_continuation: row.wrap_continuation(),
                semantic_prompt: row.semantic_prompt(),
            });
            if !row_has_extras {
                rows.cells.extend(src_cells.iter().map(|&cell| ReflowCell {
                    cell,
                    src_page,
                    extra_idx: 0,
                }));
            } else {
                for (x, &c) in src_cells.iter().enumerate() {
                    let extra_idx = if c.has_grapheme() || c.has_hyperlink() {
                        let xu = x as u16;
                        let grapheme = if c.has_grapheme() {
                            page.cell_graphemes(xu, ly).map(|s| s.to_vec())
                        } else {
                            None
                        };
                        let hyperlink = if c.has_hyperlink() {
                            page.cell_hyperlink(xu, ly).cloned()
                        } else {
                            None
                        };
                        if grapheme.is_some() || hyperlink.is_some() {
                            extras.push(ReflowExtra {
                                grapheme,
                                hyperlink,
                            });
                            extras.len() as u32
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    rows.cells.push(ReflowCell {
                        cell: c,
                        src_page,
                        extra_idx,
                    });
                }
            }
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
            old_r,
            new_r,
            &mut cursor,
            spec,
            target.tracked_pins,
        );
    } else {
        resize_rows_step(
            &mut rows,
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

    // Pack `out_rows` into fresh `Box<Page>` chunks while old `target.pages` still holds styles.
    let page_cap = PAGE_ROWS.max(spec.new_rows);
    let mut new_pages: VecDeque<Box<Page>> =
        VecDeque::with_capacity(final_total.div_ceil(usize::from(page_cap)).max(1));
    let mut remap_src_page = u32::MAX;
    let mut style_remap: Vec<u16> = Vec::new();
    const STYLE_MASK: u64 = 0xFFFFu64 << 26;
    const CLEAR_EXTRAS_MASK: u64 = !((1u64 << 45) | 0x3u64);

    for ry in 0..final_total {
        if new_pages.back().is_none_or(|p| !p.has_capacity()) {
            let s = *target.next_page_serial;
            *target.next_page_serial = target.next_page_serial.wrapping_add(1).max(1);
            new_pages.push_back(Page::with_serial(spec.new_cols, page_cap, s));
            remap_src_page = u32::MAX;
        }
        let page = new_pages.back_mut().expect("tail page");
        let ly = page.push_blank_row();
        let src_row = out_rows.row_cells(ry);
        let mut any_styled = false;
        let mut has_row_extras = false;

        let mut end = src_row.len();
        while end > 0 && src_row[end - 1].cell.0 == 0 {
            end -= 1;
        }

        if end > 0 {
            let (dst_cells, dst_styles, slot_dirty) = page.row_cells_styles_dirty_mut(ly);
            *slot_dirty = end as u16;
            for (dst, &item) in dst_cells[..end].iter_mut().zip(src_row[..end].iter()) {
                let mut cell = item.cell;
                if cell.0 == 0 {
                    continue;
                }
                let tag = cell.content_tag();
                if tag <= 1 {
                    let old_sid = cell.style_id();
                    if old_sid != 0 && item.src_page != u32::MAX {
                        if item.src_page != remap_src_page {
                            remap_src_page = item.src_page;
                            let n_styles = target.pages[item.src_page as usize].styles.len();
                            style_remap.clear();
                            style_remap.resize(n_styles, u16::MAX);
                            if !style_remap.is_empty() {
                                style_remap[0] = 0;
                            }
                        }
                        let mut new_sid = style_remap
                            .get(usize::from(old_sid))
                            .copied()
                            .unwrap_or(u16::MAX);
                        if new_sid == u16::MAX {
                            let st = target.pages[item.src_page as usize].style(old_sid);
                            new_sid = dst_styles.intern(st);
                            if let Some(slot) = style_remap.get_mut(usize::from(old_sid)) {
                                *slot = new_sid;
                            }
                        }
                        cell.0 = (cell.0 & !STYLE_MASK) | ((new_sid as u64) << 26);
                        if new_sid != 0 {
                            any_styled = true;
                        }
                    } else {
                        cell.0 &= !STYLE_MASK;
                    }
                    // Clear grapheme (tag 1 -> 0) and hyperlink bit; re-set below if extra_idx != 0.
                    cell.0 &= CLEAR_EXTRAS_MASK;
                } else {
                    cell.0 &= !STYLE_MASK;
                    cell.set_hyperlink(false);
                    any_styled = true;
                }
                *dst = cell;
                if item.extra_idx != 0 {
                    has_row_extras = true;
                }
            }
        }

        if has_row_extras {
            for (x, &item) in src_row.iter().enumerate() {
                if item.extra_idx == 0 {
                    continue;
                }
                let xu = x as u16;
                let ex = &extras[(item.extra_idx - 1) as usize];
                if let Some(ref g) = ex.grapheme {
                    page.set_cell_graphemes(xu, ly, g);
                }
                if let Some(ref h) = ex.hyperlink {
                    let lid = page.intern_hyperlink(h.id.as_deref(), &h.uri);
                    page.set_cell_hyperlink(xu, ly, lid);
                }
            }
        }

        let rmeta = out_rows.meta[ry];
        let prow = page.row_mut_at(ly);
        prow.set_wrap(rmeta.wrap);
        prow.set_wrap_continuation(rmeta.wrap_continuation);
        prow.set_semantic_prompt(rmeta.semantic_prompt);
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
