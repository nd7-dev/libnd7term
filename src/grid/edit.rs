//! Screen editing, cursor motion, wrapping, printing, scrolling, erasures, SGR, and plain formatting.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{Charset, Margin, Mode, ProtectedMode, SetAttributes};
use crate::charsets::{CharsetState, map_codepoint};
use crate::sgr::{Attribute as SgrAttribute, Rgb as SgrRgb};
use crate::unicode::{
    BreakState, GraphemeBreak, GraphemeWidthEffect, MARK_2BYTE_MASK, NARROW_2BYTE_MASK,
    codepoint_width, grapheme_break, grapheme_width_effect, properties as unicode_properties,
};

use super::Terminal;
use super::page::{
    CELL_SEMANTIC_OUTPUT, CellWide, HyperlinkEntry, PAGE_ROWS, PackedCell, PackedRow, Page,
    ROW_SEMANTIC_PROMPT_CONTINUATION, Style, StyleColor, StyleSet, style_flags,
};
use super::types::{EraseWrapPolicy, SavedCursor, ScreenId, ScrollingRegion, ViewportState};

impl Terminal {
    /// Blank cell for erasures (BCE: preserves cursor background color inline).
    #[inline(always)]
    pub(super) fn blank_cell(&self) -> PackedCell {
        match self.cursor_style.bg {
            StyleColor::None => PackedCell::EMPTY,
            StyleColor::Palette(idx) => PackedCell::bg_palette(idx),
            StyleColor::Rgb(r, g, b) => PackedCell::bg_rgb(r, g, b),
        }
    }

    #[cold]
    #[inline(never)]
    fn push_new_page_for_scroll(&mut self) {
        let cap = PAGE_ROWS.max(self.rows);
        let serial = self.alloc_page_serial();
        let page = match self.spare_page.take() {
            Some(mut spare) if spare.cols() == self.cols && spare.rows_cap() == cap => {
                spare.reset_for_reuse(serial);
                spare
            }
            _ => Page::with_serial(self.cols, cap, serial),
        };
        self.pages.push_back(page);
    }

    /// Append one blank row to the bottom of the terminal, scrolling the active area up by 1
    /// and pruning oldest scrollback pages if `max_scrollback_pages` is exceeded.
    #[inline]
    pub(super) fn scroll_up_one(&mut self) {
        if self.pages.back().is_none_or(|p| !p.has_capacity()) {
            self.push_new_page_for_scroll();
        }
        let blank = self.blank_cell();
        let tail = self.pages.back_mut().expect("tail page exists");
        let _ = tail.push_blank_row_with(blank);
        self.total_rows += 1;
        self.compression_activity = self.compression_activity.wrapping_add(1);

        let sb = self.total_rows.saturating_sub(usize::from(self.rows));
        if sb > self.cached_allowed_sb
            || (self.scrollback_max_bytes.is_none()
                && self.scrollback_max_lines.is_none()
                && self.pages.len() > self.max_scrollback_pages + 1)
        {
            self.prune_primary_scrollback();
        }

        // All active rows shifted visually.
        self.mark_all_active_dirty();
    }

    /// Clear the soft-wrap flag on a screen-absolute row `screen_y` (and clear any
    /// `SpacerHead` at its right edge to `Narrow`, matching Ghostty `rowClearWrap`).
    pub(super) fn row_clear_wrap_screen(&mut self, screen_y: usize) {
        let Some((pidx, ly)) = self.locate_screen_row(screen_y) else {
            return;
        };
        let row = self.row_mut_at(pidx, ly);
        if !row.wrap() {
            return;
        }
        row.set_wrap(false);
        row.set_dirty(true);
        let cols = usize::from(self.cols);
        let cells = self.pages[pidx].row_cells_mut(ly);
        if cols > 0 && cells[cols - 1].wide() == CellWide::SpacerHead {
            cells[cols - 1].set_wide(CellWide::Narrow);
        }
        let sb = self.scrollback_rows();
        if screen_y >= sb {
            self.mark_active_dirty((screen_y - sb) as u16);
        }
    }

    /// Clear the soft-wrap flag on `active_y` (and clear any `SpacerHead` at its right edge
    /// to `Narrow` without altering its style, matching Ghostty `rowClearWrap`).
    pub(super) fn row_clear_wrap(&mut self, active_y: u16) {
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.row_clear_wrap_screen(screen_y);
    }

    /// Clear `wrap_continuation` on `active_y` (matching Ghostty `rowClearWrapContinuation`).
    pub(super) fn row_clear_wrap_continuation(&mut self, active_y: u16) {
        let (pidx, ly) = self.locate_active_row(active_y);
        let row = self.row_mut_at(pidx, ly);
        if !row.wrap_continuation() {
            return;
        }
        row.set_wrap_continuation(false);
        row.set_dirty(true);
        self.mark_active_dirty(active_y);
    }

    /// Clear stale `SpacerHead` at the end of the previous row when overwriting a
    /// wrapped wide character at columns 0 or 1 (matching Ghostty `Terminal.writeCell`).
    pub(super) fn clear_prev_row_spacer_head(&mut self, active_y: u16) {
        if active_y == 0 {
            return;
        }
        let (pidx, ly) = self.locate_active_row(active_y - 1);
        let cols = usize::from(self.cols);
        let cells = self.pages[pidx].row_cells_mut(ly);
        if cols > 0 && cells[cols - 1].wide() == CellWide::SpacerHead {
            cells[cols - 1].set_wide(CellWide::Narrow);
            self.row_mut_at(pidx, ly).set_dirty(true);
            self.mark_active_dirty(active_y - 1);
        }
    }

    /// Copy a slice of cells `[left..=right]` (with style, grapheme, and hyperlink remapping)
    /// from active row `src_y` to active row `dst_y`.
    pub(super) fn copy_row_range(
        &mut self,
        src_y: u16,
        dst_y: u16,
        left: u16,
        right: u16,
        full_width: bool,
    ) {
        let (sp, sly) = self.locate_active_row(src_y);
        let (dp, dly) = self.locate_active_row(dst_y);
        let l = usize::from(left);
        let r_excl = usize::from(right) + 1;

        let src_row = self.row_at(sp, sly);
        let mut src_cells: Vec<PackedCell> = self.pages[sp].row_cells(sly)[l..r_excl].to_vec();
        let src_extras: Vec<(Option<Vec<u32>>, Option<HyperlinkEntry>)> =
            if src_row.grapheme() || src_row.hyperlink() {
                (left..=right)
                    .map(|x| {
                        let g = self.pages[sp].cell_graphemes(x, sly).map(|s| s.to_vec());
                        let h = self.pages[sp].cell_hyperlink(x, sly).cloned();
                        (g, h)
                    })
                    .collect()
            } else {
                Vec::new()
            };

        if sp != dp {
            let src_styles: Vec<Option<Style>> = src_cells
                .iter()
                .map(|c| {
                    let sid = c.style_id();
                    if sid != 0 {
                        Some(self.pages[sp].styles.get(sid))
                    } else {
                        None
                    }
                })
                .collect();
            let dst_page = &mut self.pages[dp];
            for (cell, st) in src_cells.iter_mut().zip(src_styles) {
                if let Some(style) = st {
                    let new_sid = dst_page.intern_style(style);
                    let cleared = cell.0 & !(0xFFFFu64 << 26);
                    cell.0 = cleared | ((new_sid as u64) << 26);
                }
            }
        }

        let dst_page = &mut self.pages[dp];
        dst_page.clear_row_extras(dly, left, right + 1);
        dst_page.row_cells_mut(dly)[l..r_excl].copy_from_slice(&src_cells);
        if !src_extras.is_empty() {
            for (offset, (g, h)) in src_extras.into_iter().enumerate() {
                let x = left + offset as u16;
                if let Some(suffix) = g {
                    dst_page.set_cell_graphemes(x, dly, &suffix);
                }
                if let Some(entry) = h {
                    let link_id = dst_page.intern_hyperlink(entry.id.as_deref(), &entry.uri);
                    dst_page.set_cell_hyperlink(x, dly, link_id);
                }
            }
        }
        if full_width {
            let drow = dst_page.row_mut_at(dly);
            let start = drow.cell_start() as u64;
            drow.0 = start | (src_row.0 & !0xFFFF_FFFF) | PackedRow::DIRTY_BIT;
        } else {
            dst_page.update_row_extra_flags(dly);
            let drow = dst_page.row_mut_at(dly);
            if src_row.styled() {
                drow.set_styled(true);
            }
            drow.set_dirty(true);
        }
        self.mark_active_dirty(dst_y);
    }

    /// Fill `[left..=right]` on active row `y` with `blank`, resetting row flags when `full_width`.
    pub(super) fn clear_row_region(
        &mut self,
        y: u16,
        left: u16,
        right: u16,
        blank: PackedCell,
        full_width: bool,
    ) {
        let (dp, dly) = self.locate_active_row(y);
        let l = usize::from(left);
        let r_excl = usize::from(right) + 1;
        let dst_page = &mut self.pages[dp];
        dst_page.clear_row_extras(dly, left, right + 1);
        dst_page.row_cells_mut(dly)[l..r_excl].fill(blank);
        if full_width {
            let drow = dst_page.row_mut_at(dly);
            drow.clear_flags_keep_cells();
            if blank != PackedCell::EMPTY {
                drow.set_styled(true);
            }
        } else {
            dst_page.update_row_extra_flags(dly);
            let drow = dst_page.row_mut_at(dly);
            if blank != PackedCell::EMPTY {
                drow.set_styled(true);
            }
            drow.set_dirty(true);
        }
        self.mark_active_dirty(y);
    }

    /// Scroll rows `0..=bottom` up by 1 into scrollback (Ghostty `Screen.cursorScrollAbove`),
    /// leaving rows `(bottom + 1)..rows` intact in place.
    #[inline(always)]
    pub(super) fn scroll_above_into_scrollback(&mut self, bottom: u16) {
        if bottom + 1 >= self.rows {
            self.scroll_up_one();
            return;
        }
        // Push row 0 into scrollback by appending a blank row at the end of active area,
        // then rotate active rows `bottom..rows` down by 1 so the blank row lands at `bottom`.
        self.scroll_up_one();
        for y in ((bottom + 1)..self.rows).rev() {
            self.copy_row_range(y - 1, y, 0, self.cols - 1, true);
        }
        let blank = self.blank_cell();
        self.clear_row_region(bottom, 0, self.cols - 1, blank, true);
    }

    /// Prepare active row `active_y` before a vertical shift/clear in `scrolling_region`
    /// (translated from Ghostty `Terminal.rowWillBeShifted`, `Terminal.zig:3619-3677`).
    pub(super) fn row_will_be_shifted(&mut self, active_y: u16) {
        let region = self.scrolling_region;
        let left_right = region.has_left_right(self.cols);
        let (pidx, ly) = self.locate_active_row(active_y);
        let page = &mut self.pages[pidx];

        if left_right && (region.right == self.cols - 1 || region.left < 2) {
            let last = usize::from(self.cols - 1);
            let cells = page.row_cells_mut(ly);
            if cells[last].wide() == CellWide::SpacerHead {
                cells[last].set_wide(CellWide::Narrow);
            }
        }

        let left_idx = usize::from(region.left);
        if left_idx > 0 && page.row_cells(ly)[left_idx].wide() == CellWide::SpacerTail {
            let wide_x = region.left - 1;
            if page.row_cells(ly)[left_idx - 1].has_grapheme() {
                page.set_cell_graphemes(wide_x, ly, &[]);
                page.update_row_extra_flags(ly);
            }
            let cells = page.row_cells_mut(ly);
            cells[left_idx - 1].clear_codepoint();
            cells[left_idx - 1].set_wide(CellWide::Narrow);
            cells[left_idx].set_wide(CellWide::Narrow);
        }

        let right_idx = usize::from(region.right);
        if right_idx + 1 < usize::from(self.cols)
            && page.row_cells(ly)[right_idx].wide() == CellWide::Wide
        {
            if page.row_cells(ly)[right_idx].has_grapheme() {
                page.set_cell_graphemes(region.right, ly, &[]);
                page.update_row_extra_flags(ly);
            }
            let cells = page.row_cells_mut(ly);
            cells[right_idx].clear_codepoint();
            cells[right_idx].set_wide(CellWide::Narrow);
            cells[right_idx + 1].set_wide(CellWide::Narrow);
        }
    }

    /// Insert `count` blank lines starting at `start_y` within `scrolling_region` (Ghostty `insertLines`).
    pub(super) fn insert_lines_at(&mut self, start_y: u16, count: usize) {
        if count == 0 {
            return;
        }
        let region = self.scrolling_region;
        if start_y < region.top || start_y > region.bottom {
            return;
        }
        let rem = usize::from(region.bottom - start_y) + 1;
        let adjusted = count.min(rem) as u16;
        let full_width = !region.has_left_right(self.cols);
        let blank = self.blank_cell();

        if usize::from(adjusted) < rem {
            for y in ((start_y + adjusted)..=region.bottom).rev() {
                self.row_will_be_shifted(y);
                self.row_will_be_shifted(y - adjusted);
                self.copy_row_range(y - adjusted, y, region.left, region.right, full_width);
            }
        }
        for y in start_y..(start_y + adjusted) {
            self.row_will_be_shifted(y);
            self.clear_row_region(y, region.left, region.right, blank, full_width);
        }

        if full_width {
            // Match Ghostty `Terminal.insertLines` wrap-boundary repair:
            let sb = self.scrollback_rows();
            let top_screen_y = sb + usize::from(start_y);
            if top_screen_y > 0 {
                self.row_clear_wrap_screen(top_screen_y - 1);
            }
            if usize::from(adjusted) < rem {
                self.row_clear_wrap_continuation(start_y + adjusted);
            }
            self.row_clear_wrap(region.bottom);
            if region.bottom + 1 < self.rows {
                self.row_clear_wrap_continuation(region.bottom + 1);
            }
        }
    }

    /// Delete `count` lines starting at `start_y` within `scrolling_region` (Ghostty `deleteLines`).
    pub(super) fn delete_lines_at(&mut self, start_y: u16, count: usize) {
        if count == 0 {
            return;
        }
        let region = self.scrolling_region;
        if start_y < region.top || start_y > region.bottom {
            return;
        }
        let rem = usize::from(region.bottom - start_y) + 1;
        let adjusted = count.min(rem) as u16;
        let full_width = !region.has_left_right(self.cols);
        let blank = self.blank_cell();

        if usize::from(adjusted) < rem {
            for y in start_y..=(region.bottom - adjusted) {
                self.row_will_be_shifted(y);
                self.row_will_be_shifted(y + adjusted);
                self.copy_row_range(y + adjusted, y, region.left, region.right, full_width);
            }
        }
        for y in (region.bottom + 1 - adjusted)..=region.bottom {
            self.row_will_be_shifted(y);
            self.clear_row_region(y, region.left, region.right, blank, full_width);
        }

        if full_width {
            // Match Ghostty `Terminal.deleteLines` wrap-boundary repair:
            let sb = self.scrollback_rows();
            let top_screen_y = sb + usize::from(start_y);
            if top_screen_y > 0 {
                self.row_clear_wrap_screen(top_screen_y - 1);
            }
            self.row_clear_wrap_continuation(start_y);
            if usize::from(adjusted) < rem {
                self.row_clear_wrap(region.bottom - adjusted);
            }
            if region.bottom + 1 < self.rows {
                self.row_clear_wrap_continuation(region.bottom + 1);
            }
        }
    }

    /// `IL` (`CSI Ps L`): insert lines at cursor row inside the scrolling region.
    pub(super) fn insert_lines(&mut self, count: usize) {
        if count == 0 || !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        self.insert_lines_at(self.cursor_y, count);
        self.cursor_x = self.scrolling_region.left;
        self.pending_wrap = false;
    }

    /// `DL` (`CSI Ps M`): delete lines at cursor row inside the scrolling region.
    pub(super) fn delete_lines(&mut self, count: usize) {
        if count == 0 || !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        self.delete_lines_at(self.cursor_y, count);
        self.cursor_x = self.scrolling_region.left;
        self.pending_wrap = false;
    }

    /// `SU` (`CSI Ps S`): scroll the active scrolling region up by `count` lines.
    /// Preserves cursor position and `pending_wrap` (matching Ghostty `Terminal.scrollUp`).
    pub(super) fn scroll_up(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        let region = self.scrolling_region;
        if self.active_screen == ScreenId::Primary
            && self.primary_allows_scrollback()
            && region.top == 0
            && !region.has_left_right(self.cols)
        {
            let adjusted = count.min(usize::from(region.bottom) + 1);
            for _ in 0..adjusted {
                self.scroll_above_into_scrollback(region.bottom);
            }
            return;
        }
        self.delete_lines_at(region.top, count);
    }

    /// `SD` (`CSI Ps T`): scroll the active scrolling region down by `count` lines.
    /// Preserves cursor position and `pending_wrap` (matching Ghostty `Terminal.scrollDown`).
    pub(super) fn scroll_down(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.insert_lines_at(self.scrolling_region.top, count);
    }

    /// Reset soft-wrap on the cursor row, `wrap_continuation` on the next row,
    /// and any trailing `SpacerHead` on the cursor row (Ghostty `Screen.cursorResetWrap`).
    pub(super) fn cursor_reset_wrap(&mut self) {
        self.pending_wrap = false;
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let row = self.row_mut_at(pidx, ly);
        if !row.wrap() {
            return;
        }
        row.set_wrap(false);
        row.set_dirty(true);
        if self.cursor_y + 1 < self.rows {
            self.row_clear_wrap_continuation(self.cursor_y + 1);
        }
        let blank = self.blank_cell();
        let last_col = self.cols - 1;
        if self.pages[pidx]
            .cell(last_col, ly)
            .is_some_and(|c| c.wide() == CellWide::SpacerHead)
        {
            self.pages[pidx].clear_cell_extras(last_col, ly);
            self.pages[pidx].row_cells_mut(ly)[usize::from(last_col)] = blank;
            if blank != PackedCell::EMPTY {
                self.row_mut_at(pidx, ly).set_styled(true);
            }
        }
        self.mark_active_dirty(self.cursor_y);
    }

    /// Split any wide character or trailing `SpacerHead` straddling column boundary `x`
    /// on `active_y` (Ghostty `Screen.splitCellBoundary`).
    pub(super) fn split_cell_boundary(&mut self, active_y: u16, x: u16) {
        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(active_y);
        if x == self.cols {
            let row = self.row_at(pidx, ly);
            if !row.wrap() {
                return;
            }
            let last = usize::from(self.cols - 1);
            if self.pages[pidx].row_cells(ly)[last].wide() == CellWide::SpacerHead {
                self.pages[pidx].clear_cell_extras(self.cols - 1, ly);
                self.pages[pidx].row_cells_mut(ly)[last] = blank;
                if blank != PackedCell::EMPTY {
                    self.row_mut_at(pidx, ly).set_styled(true);
                }
            }
            return;
        }

        if x <= 1 && self.row_at(pidx, ly).wrap_continuation() {
            let first_wide = self.pages[pidx].row_cells(ly)[0].wide() == CellWide::Wide;
            if first_wide && active_y > 0 {
                let (pp, ply) = self.locate_active_row(active_y - 1);
                let last = usize::from(self.cols - 1);
                if self.pages[pp].row_cells(ply)[last].wide() == CellWide::SpacerHead {
                    self.pages[pp].clear_cell_extras(self.cols - 1, ply);
                    self.pages[pp].row_cells_mut(ply)[last] = blank;
                    let prow = self.row_mut_at(pp, ply);
                    if blank != PackedCell::EMPTY {
                        prow.set_styled(true);
                    }
                    prow.set_dirty(true);
                    self.mark_active_dirty(active_y - 1);
                }
            }
        }

        if x == 0 {
            return;
        }

        let xi = usize::from(x);
        if self.pages[pidx].row_cells(ly)[xi - 1].wide() == CellWide::Wide {
            self.pages[pidx].clear_cell_extras(x - 1, ly);
            self.pages[pidx].clear_cell_extras(x, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            cells[xi - 1] = blank;
            cells[xi] = blank;
            if blank != PackedCell::EMPTY {
                self.row_mut_at(pidx, ly).set_styled(true);
            }
        }
    }

    /// `ICH` (`CSI Ps @`): insert `count` blank characters at cursor within horizontal margins.
    pub(super) fn insert_blanks(&mut self, count: usize) {
        self.pending_wrap = false;
        if count == 0 {
            return;
        }
        let region = self.scrolling_region;
        if self.cursor_x < region.left || self.cursor_x > region.right {
            return;
        }
        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let cx = self.cursor_x;

        // If cursor is on a SpacerTail, clear both halves first.
        if self.pages[pidx].row_cells(ly)[usize::from(cx)].wide() == CellWide::SpacerTail && cx > 0
        {
            self.pages[pidx].clear_cell_extras(cx - 1, ly);
            self.pages[pidx].clear_cell_extras(cx, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            cells[usize::from(cx - 1)] = blank;
            cells[usize::from(cx)] = blank;
        }

        let rem = usize::from(region.right - cx) + 1;
        // If the cell at the right margin is Wide, its SpacerTail sits outside the region.
        let right_idx = usize::from(region.right);
        if right_idx + 1 < usize::from(self.cols)
            && self.pages[pidx].row_cells(ly)[right_idx].wide() == CellWide::Wide
        {
            self.pages[pidx].clear_cell_extras(region.right, ly);
            self.pages[pidx].clear_cell_extras(region.right + 1, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            cells[right_idx] = blank;
            cells[right_idx + 1] = blank;
        }

        let adjusted = count.min(rem);
        let scroll_amount = rem - adjusted;
        if scroll_amount > 0 {
            let last_shifted = cx + (scroll_amount as u16) - 1;
            if usize::from(last_shifted) + 1 < usize::from(self.cols)
                && self.pages[pidx].row_cells(ly)[usize::from(last_shifted)].wide()
                    == CellWide::Wide
            {
                self.pages[pidx].clear_cell_extras(last_shifted, ly);
                self.pages[pidx].clear_cell_extras(last_shifted + 1, ly);
                let cells = self.pages[pidx].row_cells_mut(ly);
                cells[usize::from(last_shifted)] = blank;
                cells[usize::from(last_shifted + 1)] = blank;
            }
            for i in (0..scroll_amount).rev() {
                let src_x = cx + i as u16;
                let dst_x = src_x + adjusted as u16;
                self.pages[pidx].move_cell_within_row(ly, src_x, dst_x);
            }
        }

        self.pages[pidx].clear_row_extras(ly, cx, cx + adjusted as u16);
        self.pages[pidx].row_cells_mut(ly)[usize::from(cx)..usize::from(cx) + adjusted].fill(blank);
        self.pages[pidx].update_row_extra_flags(ly);
        let row = self.row_mut_at(pidx, ly);
        if blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        self.mark_active_dirty(self.cursor_y);
    }

    /// `DCH` (`CSI Ps P`): delete `count` characters at cursor within horizontal margins.
    pub(super) fn delete_chars(&mut self, count_req: usize) {
        if count_req == 0 {
            return;
        }
        let region = self.scrolling_region;
        if self.cursor_x < region.left || self.cursor_x > region.right {
            return;
        }
        let cx = self.cursor_x;
        let rem = usize::from(region.right - cx) + 1;
        let count = count_req.min(rem);

        self.split_cell_boundary(self.cursor_y, cx);
        self.split_cell_boundary(self.cursor_y, cx + count as u16);
        self.split_cell_boundary(self.cursor_y, region.right + 1);

        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let scroll_amount = rem - count;
        for i in 0..scroll_amount {
            let src_x = cx + (count + i) as u16;
            let dst_x = cx + i as u16;
            self.pages[pidx].move_cell_within_row(ly, src_x, dst_x);
        }
        let clear_start = cx + scroll_amount as u16;
        let clear_end = region.right + 1;
        self.pages[pidx].clear_row_extras(ly, clear_start, clear_end);
        self.pages[pidx].row_cells_mut(ly)[usize::from(clear_start)..usize::from(clear_end)]
            .fill(blank);
        self.pages[pidx].update_row_extra_flags(ly);
        if blank != PackedCell::EMPTY {
            self.row_mut_at(pidx, ly).set_styled(true);
        }
        self.cursor_reset_wrap();
        self.row_mut_at(pidx, ly).set_dirty(true);
        self.mark_active_dirty(self.cursor_y);
    }

    /// `DECIC` (`CSI Ps ' }`): insert columns across all rows in the scrolling region.
    pub(super) fn insert_columns(&mut self, count: usize) {
        if !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        let old_x = self.cursor_x;
        let old_y = self.cursor_y;
        for y in self.scrolling_region.top..=self.scrolling_region.bottom {
            self.cursor_x = old_x;
            self.cursor_y = y;
            self.insert_blanks(count);
        }
        self.cursor_x = old_x;
        self.cursor_y = old_y;
    }

    /// `DECDC` (`CSI Ps ' ~`): delete columns across all rows in the scrolling region.
    pub(super) fn delete_columns(&mut self, count: usize) {
        if !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        let old_x = self.cursor_x;
        let old_y = self.cursor_y;
        for y in self.scrolling_region.top..=self.scrolling_region.bottom {
            self.cursor_x = old_x;
            self.cursor_y = y;
            self.delete_chars(count);
        }
        self.cursor_x = old_x;
        self.cursor_y = old_y;
    }

    /// `DECBI` (`ESC 6`): back index.
    pub(super) fn back_index(&mut self) {
        self.pending_wrap = false;
        if self.cursor_x == self.scrolling_region.left {
            self.insert_columns(1);
            return;
        }
        self.cursor_x = self.cursor_x.saturating_sub(1);
    }

    /// `DECFI` (`ESC 9`): forward index.
    pub(super) fn forward_index(&mut self) {
        self.pending_wrap = false;
        if self.cursor_x == self.scrolling_region.right {
            let old_x = self.cursor_x;
            self.cursor_x = self.scrolling_region.left;
            self.delete_columns(1);
            self.cursor_x = old_x;
            return;
        }
        if self.cursor_x + 1 < self.cols {
            self.cursor_x += 1;
        }
    }

    /// `ECH` (`CSI Ps X`): erase `count` characters starting at cursor without moving cursor.
    pub(super) fn erase_chars(&mut self, count_req: usize) {
        let remaining = usize::from(self.cols - self.cursor_x);
        let mut count = count_req.max(1).min(remaining);
        if count != remaining {
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let last_x = usize::from(self.cursor_x) + count - 1;
            if self.pages[pidx].row_cells(ly)[last_x].wide() == CellWide::Wide {
                count += 1;
            }
        }
        let cx = self.cursor_x;
        self.split_cell_boundary(self.cursor_y, cx);
        self.split_cell_boundary(self.cursor_y, cx + count as u16);
        self.cursor_reset_wrap();
        let respect_protected = self.protected_mode == ProtectedMode::Iso;
        self.erase_row_range(
            self.cursor_y,
            cx,
            cx + count as u16,
            EraseWrapPolicy::Keep,
            respect_protected,
        );
    }

    /// `REP` (`CSI Ps b`): repeat the previously printed character.
    pub(super) fn print_repeat(&mut self, count_req: usize) {
        let Some(ch) = self.previous_char else {
            return;
        };
        // Bound repetition count to avoid DoS via huge CSI parameter values while
        // still matching any realistic terminal screen fill.
        let count = count_req.clamp(1, 65_535);
        if ch.is_ascii() && (0x20..=0x7E).contains(&(ch as u32)) && !self.modes.get(Mode::Insert) {
            let buf = [ch as u8; 256];
            let mut rem = count;
            while rem > 0 {
                let n = rem.min(buf.len());
                self.print_ascii_run(&buf[..n]);
                rem -= n;
            }
        } else {
            for _ in 0..count {
                self.print_char(ch);
            }
        }
    }

    /// `DECALN` (`ESC # 8`): screen alignment pattern (fills active area with `'E'`).
    pub(super) fn decaln(&mut self) {
        // Keep only fg/bg colors, reset attribute flags and underline color (Ghostty Terminal.decaln).
        self.cursor_style = Style {
            fg: self.cursor_style.fg,
            bg: self.cursor_style.bg,
            underline_color: StyleColor::None,
            flags: 0,
        };
        self.scrolling_region = ScrollingRegion::full(self.cols, self.rows);
        self.modes.set(Mode::Origin, false);
        self.set_cursor_pos(1, 1);

        for y in 0..self.rows {
            let (pidx, ly) = self.locate_active_row(y);
            let style_id = self.pages[pidx].intern_style(self.cursor_style);
            let e_cell = PackedCell::codepoint(b'E' as u32, style_id, CellWide::Narrow);
            self.pages[pidx].clear_row_extras(ly, 0, self.cols);
            self.pages[pidx].row_cells_mut(ly).fill(e_cell);
            let row = self.row_mut_at(pidx, ly);
            row.clear_flags_keep_cells();
            if style_id != 0 {
                row.set_styled(true);
            }
            self.mark_active_dirty(y);
        }
    }

    /// `DECSC` / `SCOSC`: save cursor position and attributes.
    pub(super) fn save_cursor(&mut self) {
        self.saved_cursor = Some(SavedCursor {
            x: self.cursor_x,
            y: self.cursor_y,
            style: self.cursor_style,
            protected: self.cursor_protected,
            pending_wrap: self.pending_wrap,
            origin: self.modes.get(Mode::Origin),
            charset: self.charset,
        });
    }

    /// `DECRC` / `SCORC`: restore cursor position and attributes (or defaults if never saved).
    pub(super) fn restore_cursor(&mut self) {
        let saved = self.saved_cursor.unwrap_or(SavedCursor {
            x: 0,
            y: 0,
            style: Style::default(),
            protected: false,
            pending_wrap: false,
            origin: false,
            charset: CharsetState::new(),
        });
        self.cursor_style = saved.style;
        self.modes.set(Mode::Origin, saved.origin);
        self.pending_wrap = saved.pending_wrap;
        self.cursor_protected = saved.protected;
        self.charset = saved.charset;
        self.cursor_x = saved.x.min(self.cols - 1);
        self.cursor_y = saved.y.min(self.rows - 1);
    }

    /// `DECSTBM` (`CSI Pt ; Pb r`): set top and bottom scrolling margins (1-indexed).
    pub(super) fn set_top_and_bottom_margin(&mut self, margin: Margin) {
        let top = margin.top_left.max(1);
        let bottom = if margin.bottom_right == 0 {
            self.rows
        } else {
            margin.bottom_right.min(self.rows)
        };
        if top >= bottom {
            return;
        }
        self.scrolling_region.top = top - 1;
        self.scrolling_region.bottom = bottom - 1;
        self.set_cursor_pos(1, 1);
    }

    /// `DECSLRM` (`CSI Pl ; Pr s`): set left and right scrolling margins (1-indexed).
    pub(super) fn set_left_and_right_margin(&mut self, margin: Margin) {
        if !self.modes.get(Mode::EnableLeftAndRightMargin) {
            return;
        }
        let left = margin.top_left.max(1);
        let right = if margin.bottom_right == 0 {
            self.cols
        } else {
            margin.bottom_right.min(self.cols)
        };
        if left >= right {
            return;
        }
        self.scrolling_region.left = left - 1;
        self.scrolling_region.right = right - 1;
        self.set_cursor_pos(1, 1);
    }

    /// `CUP` / `HVP`: set cursor position (1-indexed, respecting origin mode).
    #[inline]
    pub(super) fn set_cursor_pos(&mut self, row_req: u16, col_req: u16) {
        self.pending_wrap = false;
        let row = row_req.max(1);
        let col = col_req.max(1);
        if self.modes.get(Mode::Origin) {
            let y = row
                .saturating_sub(1)
                .saturating_add(self.scrolling_region.top)
                .min(self.scrolling_region.bottom);
            let x = col
                .saturating_sub(1)
                .saturating_add(self.scrolling_region.left)
                .min(self.scrolling_region.right);
            self.cursor_y = y;
            self.cursor_x = x;
        } else {
            self.cursor_y = row.saturating_sub(1).min(self.rows - 1);
            self.cursor_x = col.saturating_sub(1).min(self.cols - 1);
        }
    }

    /// In-place single-row scroll up of a full-width region `[top..=bottom]` (used by
    /// `index()` when `top > 0`, matching Ghostty `Screen.cursorScrollRegionUp`).
    pub(super) fn scroll_region_up_one_in_place(&mut self, top: u16, bottom: u16) {
        let blank = self.blank_cell();
        for y in top..bottom {
            self.copy_row_range(y + 1, y, 0, self.cols - 1, true);
        }
        self.clear_row_region(bottom, 0, self.cols - 1, blank, true);
    }

    /// `IND`: move cursor down one line within the scrolling region, scrolling if at bottom margin.
    #[inline(always)]
    pub(super) fn index(&mut self) {
        self.pending_wrap = false;
        let region = self.scrolling_region;
        if self.cursor_y == region.bottom
            && region.top == 0
            && region.bottom + 1 == self.rows
            && region.left == 0
            && region.right + 1 == self.cols
            && self.active_screen == ScreenId::Primary
            && self.cached_allowed_sb > 0
            && self.cursor_semantic_content == CELL_SEMANTIC_OUTPUT
        {
            self.scroll_up_one();
            return;
        }
        self.index_slow();
    }

    fn index_slow(&mut self) {
        let region = self.scrolling_region;
        if self.cursor_y < region.top || self.cursor_y > region.bottom {
            if self.cursor_y + 1 < self.rows {
                self.cursor_y += 1;
            }
        } else if self.cursor_y == region.bottom
            && self.cursor_x >= region.left
            && self.cursor_x <= region.right
        {
            if region.top == 0
                && !region.has_left_right(self.cols)
                && ((self.active_screen == ScreenId::Primary && self.primary_allows_scrollback())
                    || region.bottom == 0)
            {
                if self.active_screen == ScreenId::Primary && self.primary_allows_scrollback() {
                    self.scroll_above_into_scrollback(region.bottom);
                } else {
                    let blank = self.blank_cell();
                    self.clear_row_region(0, 0, self.cols - 1, blank, true);
                }
            } else if region.has_left_right(self.cols) {
                self.delete_lines_at(region.top, 1);
            } else {
                self.scroll_region_up_one_in_place(region.top, region.bottom);
            }
        } else if self.cursor_y < region.bottom {
            self.cursor_y += 1;
        }

        if self.cursor_semantic_content != CELL_SEMANTIC_OUTPUT {
            if self.cursor_semantic_clear_eol {
                self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
                self.cursor_semantic_clear_eol = false;
            } else {
                let (pidx, ly) = self.locate_active_row(self.cursor_y);
                self.row_mut_at(pidx, ly)
                    .set_semantic_prompt(ROW_SEMANTIC_PROMPT_CONTINUATION);
            }
        }
    }

    /// `LF`: index, plus CR if `LNM` (mode 20) is set.
    #[inline(always)]
    pub(super) fn linefeed(&mut self) {
        self.index();
        if self.modes.get(Mode::Linefeed) {
            self.carriage_return();
        }
    }

    /// `CR`: move cursor to left margin (or column 0 if left of left margin outside origin mode).
    #[inline(always)]
    pub(super) fn carriage_return(&mut self) {
        self.pending_wrap = false;
        if self.modes.get(Mode::Origin) || self.cursor_x >= self.scrolling_region.left {
            self.cursor_x = self.scrolling_region.left;
        } else {
            self.cursor_x = 0;
        }
    }

    /// `CUU`: move cursor up within top margin.
    pub(super) fn cursor_up(&mut self, count_req: u16) {
        self.pending_wrap = false;
        let max = if self.cursor_y >= self.scrolling_region.top {
            self.cursor_y - self.scrolling_region.top
        } else {
            self.cursor_y
        };
        self.cursor_y -= count_req.max(1).min(max);
    }

    /// `CUD`: move cursor down within bottom margin.
    pub(super) fn cursor_down(&mut self, count_req: u16) {
        self.pending_wrap = false;
        let max = if self.cursor_y <= self.scrolling_region.bottom {
            self.scrolling_region.bottom - self.cursor_y
        } else {
            self.rows - 1 - self.cursor_y
        };
        self.cursor_y += count_req.max(1).min(max);
    }

    /// `CUF`: move cursor right within right margin.
    pub(super) fn cursor_right(&mut self, count_req: u16) {
        self.pending_wrap = false;
        let max = if self.cursor_x <= self.scrolling_region.right {
            self.scrolling_region.right - self.cursor_x
        } else {
            self.cols - 1 - self.cursor_x
        };
        self.cursor_x += count_req.max(1).min(max);
    }

    /// `CUB` / `BS`: move cursor left within left margin, handling reverse-wrap modes 45 & 1045
    /// (translated from Ghostty `Terminal.cursorLeft`, `Terminal.zig:2596-2700`).
    pub(super) fn cursor_left(&mut self, count_req: u16) {
        #[derive(PartialEq, Eq)]
        enum WrapMode {
            None,
            Reverse,
            ReverseExtended,
        }
        let wrap_mode = if !self.modes.get(Mode::Wraparound) {
            WrapMode::None
        } else if self.modes.get(Mode::ReverseWrapExtended) {
            WrapMode::ReverseExtended
        } else if self.modes.get(Mode::ReverseWrap) {
            WrapMode::Reverse
        } else {
            WrapMode::None
        };

        let mut count = usize::from(count_req.max(1));
        if wrap_mode == WrapMode::None {
            let left_margin = if self.cursor_x < self.scrolling_region.left {
                0
            } else {
                self.scrolling_region.left
            };
            let max = usize::from(self.cursor_x - left_margin);
            self.cursor_x -= count.min(max) as u16;
            self.pending_wrap = false;
            return;
        }

        if self.pending_wrap {
            count -= 1;
            self.pending_wrap = false;
            if count == 0 {
                return;
            }
        }

        let top = self.scrolling_region.top;
        let bottom = self.scrolling_region.bottom;
        let right_margin = self.scrolling_region.right;
        let left_margin = if self.cursor_x < self.scrolling_region.left {
            0
        } else {
            self.scrolling_region.left
        };

        if self.cursor_x == left_margin && wrap_mode == WrapMode::Reverse && self.cursor_y <= top {
            self.cursor_x = left_margin;
            self.cursor_y = top;
            return;
        }

        loop {
            let max = usize::from(self.cursor_x - left_margin);
            let amount = max.min(count);
            count -= amount;
            self.cursor_x -= amount as u16;

            if count == 0 {
                break;
            }

            if self.cursor_y == top {
                if wrap_mode != WrapMode::ReverseExtended {
                    break;
                }
                self.cursor_x = right_margin;
                self.cursor_y = bottom;
                count -= 1;
                continue;
            }

            if self.cursor_y == 0 {
                break;
            }

            if wrap_mode != WrapMode::ReverseExtended {
                let (pp, ply) = self.locate_active_row(self.cursor_y - 1);
                if !self.row_at(pp, ply).wrap() {
                    break;
                }
            }

            self.cursor_x = right_margin;
            self.cursor_y -= 1;
            count -= 1;
        }
    }

    /// Non-zero when the cell owns side-table state that `Page::clear_cell_extras` must drop
    /// before it is overwritten: a grapheme suffix (`content_tag == 1`, i.e. bit 0 set with
    /// bit 1 clear) or a hyperlink. The bulk writer in `print_utf8_bytes` cannot reach the
    /// side tables, so it hands such a cell to `print_char` instead. Callers OR the two
    /// halves of a wide pair and test once.
    #[inline(always)]
    const fn cell_extras_bits(cell: PackedCell) -> u64 {
        let raw = cell.raw();
        (raw & !(raw >> 1) & 1) | (raw & PackedCell::HYPERLINK_BIT)
    }

    /// Clear any half of a split wide character at `x` in `cells` with `blank` (BCE),
    /// returning `true` if a `Wide` or `SpacerTail` cell near the left edge (`x <= 1`)
    /// was overwritten with a different width and the previous row's trailing `SpacerHead`
    /// should be cleared.
    #[inline]
    fn fixup_wide_overwrite(
        cells: &mut [PackedCell],
        x: usize,
        new_wide: CellWide,
        blank: PackedCell,
    ) -> bool {
        let old_wide = cells[x].wide();
        if old_wide == new_wide {
            return false;
        }
        match old_wide {
            CellWide::Wide => {
                if x + 1 < cells.len() && cells[x + 1].wide() == CellWide::SpacerTail {
                    cells[x + 1] = blank;
                }
                x <= 1
            }
            CellWide::SpacerTail => {
                if x > 0 && cells[x - 1].wide() == CellWide::Wide {
                    cells[x - 1] = blank;
                }
                x <= 1
            }
            CellWide::Narrow | CellWide::SpacerHead => false,
        }
    }

    /// Perform soft-wrap from the current row onto the next line (Ghostty `Terminal.printWrap`).
    pub(super) fn perform_wrap(&mut self) {
        let mark_wrap = self.cursor_x == self.cols - 1;
        if mark_wrap {
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            self.row_mut_at(pidx, ly).set_wrap(true);
            self.mark_active_dirty(self.cursor_y);
        }
        self.index();
        self.cursor_x = self.scrolling_region.left;
        if mark_wrap {
            let (npidx, nly) = self.locate_active_row(self.cursor_y);
            self.row_mut_at(npidx, nly).set_wrap_continuation(true);
        }
        self.pending_wrap = false;
    }

    /// Try to attach `cp` onto the preceding cell under Mode 2027 grapheme clustering.
    /// Returns `true` if `cp` was consumed as part of the preceding grapheme cluster.
    #[inline]
    fn try_cluster_grapheme(&mut self, cp: u32) -> bool {
        let cp_gb = Self::fast_width_and_gb(cp).1;
        self.try_cluster_grapheme_with_gb(cp, cp_gb)
    }

    /// Try to attach `cp` (with pre-classified `cp_gb`) onto the preceding cell under
    /// Mode 2027 grapheme clustering.
    fn try_cluster_grapheme_with_gb(&mut self, cp: u32, cp_gb: GraphemeBreak) -> bool {
        let right_limit = if self.cursor_x <= self.scrolling_region.right {
            self.scrolling_region.right + 1
        } else {
            self.cols
        };
        let left: u16 = if self.modes.get(Mode::Wraparound) {
            u16::from(!self.pending_wrap)
        } else if self.cursor_x != right_limit.saturating_sub(1) {
            1
        } else {
            let cur = self.active_cell(self.cursor_x, self.cursor_y);
            u16::from(cur.is_none_or(|c| c.cp() == 0))
        };
        if self.cursor_x < left {
            return false;
        }
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let mut target_x = self.cursor_x - left;
        let mut effective_left = left;
        let row_cells = self.pages[pidx].row_cells(ly);
        let Some(&initial) = row_cells.get(usize::from(target_x)) else {
            return false;
        };
        let prev = if initial.wide() == CellWide::SpacerTail && target_x > 0 {
            target_x -= 1;
            effective_left += 1;
            row_cells[usize::from(target_x)]
        } else {
            initial
        };
        if !prev.has_text() {
            return false;
        }

        let mut prev_cp = prev.cp();
        // Fast break: no codepoint < U+0600 is Prepend or ZWJ, so a plain cell with
        // prev_cp < 0x600 always breaks before Other or ExtendedPictographic.
        if !prev.has_grapheme()
            && prev_cp < 0x600
            && matches!(
                cp_gb,
                GraphemeBreak::Other | GraphemeBreak::ExtendedPictographic
            )
        {
            return false;
        }

        let mut prev_gb = Self::fast_width_and_gb(prev_cp).1;
        let mut state = BreakState::DEFAULT;
        if prev.has_grapheme() {
            if let Some(cps) = self.pages[pidx].cell_graphemes(target_x, ly) {
                for &cp2 in cps {
                    let gb2 = unicode_properties(cp2).grapheme_break();
                    let _ = grapheme_break(prev_gb, gb2, &mut state);
                    prev_cp = cp2;
                    prev_gb = gb2;
                }
            }
        } else if Self::fast_always_breaks(prev_gb, cp_gb) {
            return false;
        }
        let brk = grapheme_break(prev_gb, cp_gb, &mut state);
        if brk {
            return false;
        }

        match grapheme_width_effect(prev_cp, cp) {
            GraphemeWidthEffect::Ignore => return true,
            GraphemeWidthEffect::Wide => {
                if prev.wide() != CellWide::Wide && target_x + 1 < right_limit {
                    let mut updated = prev;
                    updated.set_wide(CellWide::Wide);
                    self.pages[pidx].clear_cell_extras(target_x + 1, ly);
                    let cells = self.pages[pidx].row_cells_mut(ly);
                    cells[usize::from(target_x)] = updated;
                    cells[usize::from(target_x + 1)] = PackedCell::spacer_tail(prev.style_id());
                    if effective_left == 1 && self.cursor_x + 1 < right_limit {
                        self.cursor_x += 1;
                    } else if effective_left == 1 {
                        self.pending_wrap = true;
                    }
                }
            }
            GraphemeWidthEffect::Narrow => {
                if prev.wide() == CellWide::Wide && target_x + 1 < self.cols {
                    let mut updated = prev;
                    updated.set_wide(CellWide::Narrow);
                    self.pages[pidx].clear_cell_extras(target_x + 1, ly);
                    let cells = self.pages[pidx].row_cells_mut(ly);
                    cells[usize::from(target_x)] = updated;
                    cells[usize::from(target_x + 1)] = PackedCell::EMPTY;
                    if effective_left == 2 && self.cursor_x > 0 {
                        self.cursor_x -= 1;
                        self.pending_wrap = false;
                    }
                }
            }
            GraphemeWidthEffect::NoChange => {}
        }
        if self.pages[pidx].append_grapheme(target_x, ly, cp) {
            self.row_mut_at(pidx, ly).set_dirty(true);
            self.mark_active_dirty(self.cursor_y);
        }
        true
    }

    /// Attach a zero-width combining codepoint onto the preceding cell (Ghostty `Terminal.print`).
    fn attach_zero_width(&mut self, cp: u32) {
        let left: u16 = if self.modes.get(Mode::Wraparound) && self.pending_wrap {
            0
        } else {
            1
        };
        if self.cursor_x < left {
            return;
        }
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let mut target_x = self.cursor_x - left;
        if let Some(cell) = self.pages[pidx].cell(target_x, ly)
            && cell.wide() == CellWide::SpacerTail
        {
            if target_x == 0 {
                return;
            }
            target_x -= 1;
        }
        let Some(prev) = self.pages[pidx].cell(target_x, ly) else {
            return;
        };
        if !prev.has_text() {
            return;
        }
        if cp == 0xFE0F || cp == 0xFE0E {
            let prev_gb = unicode_properties(prev.cp()).grapheme_break();
            if prev_gb != GraphemeBreak::ExtendedPictographic {
                return;
            }
        }
        if self.pages[pidx].append_grapheme(target_x, ly, cp) {
            self.row_mut_at(pidx, ly).set_dirty(true);
            self.mark_active_dirty(self.cursor_y);
        }
    }

    /// Write a narrow blank cell when a wide character lands in a 1-column region.
    fn write_degenerate_wide_blank(&mut self, right_limit: u16, blank: PackedCell) {
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let style_id = self.pages[pidx].intern_style(self.cursor_style);
        let x = usize::from(self.cursor_x);
        self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
        let cells = self.pages[pidx].row_cells_mut(ly);
        let clear_prev = Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank);
        cells[x] = PackedCell::codepoint(0, style_id, CellWide::Narrow)
            .with_protected(self.cursor_protected)
            .with_semantic_content(self.cursor_semantic_content);
        let row = self.row_mut_at(pidx, ly);
        if style_id != 0 || blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        if clear_prev {
            self.clear_prev_row_spacer_head(self.cursor_y);
        }
        self.mark_active_dirty(self.cursor_y);
        if self.cursor_x + 1 >= right_limit {
            self.pending_wrap = true;
        } else {
            self.cursor_x += 1;
        }
    }

    /// Place a trailing `SpacerHead` (or blank inside a margin) before wrapping a wide glyph.
    fn place_wide_wrap_spacer(&mut self, right_limit: u16, blank: PackedCell) {
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let style_id = self.pages[pidx].intern_style(self.cursor_style);
        let x = usize::from(self.cursor_x);
        self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
        let wide_tag = if right_limit == self.cols {
            CellWide::SpacerHead
        } else {
            CellWide::Narrow
        };
        let cells = self.pages[pidx].row_cells_mut(ly);
        let clear_prev = Self::fixup_wide_overwrite(cells, x, wide_tag, blank);
        cells[x] = if wide_tag == CellWide::SpacerHead {
            PackedCell::spacer_head(style_id).with_protected(self.cursor_protected)
        } else {
            PackedCell::codepoint(0, style_id, CellWide::Narrow)
                .with_protected(self.cursor_protected)
        };
        let row = self.row_mut_at(pidx, ly);
        if style_id != 0 || blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        if clear_prev {
            self.clear_prev_row_spacer_head(self.cursor_y);
        }
        self.perform_wrap();
    }

    pub(super) fn print_char(&mut self, ch: char) {
        let charset = self.charset.take_active();
        let cp = ch as u32;

        if cp > 0xFF
            && self.modes.get(Mode::GraphemeCluster)
            && self.cursor_x > 0
            && self.try_cluster_grapheme(cp)
        {
            return;
        }

        self.print_char_mapped(ch, charset);
    }

    /// Print `ch` with its charset already taken and the Mode 2027 cluster probe already
    /// settled, so a codepoint handed over by `print_utf8_bytes` does not run
    /// `try_cluster_grapheme` a second time.
    fn print_char_mapped(&mut self, ch: char, charset: Charset) {
        let cp = ch as u32;
        let width = codepoint_width(cp);
        if width == 0 {
            self.attach_zero_width(cp);
            return;
        }

        self.previous_char = Some(ch);

        let mut right_limit = if self.cursor_x <= self.scrolling_region.right {
            self.scrolling_region.right + 1
        } else {
            self.cols
        };

        if self.pending_wrap {
            if self.modes.get(Mode::Wraparound) {
                self.perform_wrap();
                right_limit = self.scrolling_region.right + 1;
            } else {
                self.pending_wrap = false;
            }
        }

        if self.modes.get(Mode::Insert) && self.cursor_x + u16::from(width) < self.cols {
            self.insert_blanks(usize::from(width));
        }

        let blank = self.blank_cell();

        if width == 2 {
            let region_width = right_limit.saturating_sub(self.scrolling_region.left);
            if region_width <= 1 {
                self.write_degenerate_wide_blank(right_limit, blank);
                return;
            }

            if self.cursor_x == right_limit - 1 {
                if !self.modes.get(Mode::Wraparound) {
                    return;
                }
                self.place_wide_wrap_spacer(right_limit, blank);
                right_limit = self.scrolling_region.right + 1;
            }
        }

        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let style_id = self.pages[pidx].intern_style(self.cursor_style);
        let link_id = match &self.active_hyperlink {
            Some(h) => self.pages[pidx].intern_hyperlink(h.id.as_deref(), &h.uri),
            None => 0,
        };
        let mapped_cp = map_codepoint(cp, charset);
        let x = usize::from(self.cursor_x);
        let rf = self.row_at(pidx, ly);
        let row_has_extras = rf.grapheme() || rf.hyperlink();
        let clear_prev = if width == 2 {
            if row_has_extras {
                self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
                self.pages[pidx].clear_cell_extras(self.cursor_x + 1, ly);
            }
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_0 = Self::fixup_wide_overwrite(cells, x, CellWide::Wide, blank);
            let clear_1 = Self::fixup_wide_overwrite(cells, x + 1, CellWide::SpacerTail, blank);
            cells[x] = PackedCell::codepoint(mapped_cp, style_id, CellWide::Wide)
                .with_protected(self.cursor_protected)
                .with_semantic_content(self.cursor_semantic_content);
            cells[x + 1] = PackedCell::spacer_tail(style_id)
                .with_protected(self.cursor_protected)
                .with_semantic_content(self.cursor_semantic_content);
            if link_id != 0 {
                self.pages[pidx].set_cell_hyperlink(self.cursor_x, ly, link_id);
                self.pages[pidx].set_cell_hyperlink(self.cursor_x + 1, ly, link_id);
            }
            clear_0 || clear_1
        } else {
            if row_has_extras {
                self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            }
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear = Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank);
            cells[x] = PackedCell::codepoint(mapped_cp, style_id, CellWide::Narrow)
                .with_protected(self.cursor_protected)
                .with_semantic_content(self.cursor_semantic_content);
            if link_id != 0 {
                self.pages[pidx].set_cell_hyperlink(self.cursor_x, ly, link_id);
            }
            clear
        };

        let row = self.row_mut_at(pidx, ly);
        if style_id != 0 || blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        if clear_prev {
            self.clear_prev_row_spacer_head(self.cursor_y);
        }
        self.mark_active_dirty(self.cursor_y);

        let adv = u16::from(width);
        if self.cursor_x + adv >= right_limit {
            if width == 2 {
                self.cursor_x = right_limit - 1;
            }
            self.pending_wrap = true;
        } else {
            self.cursor_x += adv;
        }
    }

    pub(super) fn erase_row_range(
        &mut self,
        active_y: u16,
        start_x: u16,
        end_x_excl: u16,
        wrap_policy: EraseWrapPolicy,
        respect_protected: bool,
    ) {
        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(active_y);
        let s = usize::from(start_x.min(self.cols));
        let e = usize::from(end_x_excl.min(self.cols));
        if s >= e {
            return;
        }
        if respect_protected {
            for col in s..e {
                let cell = self.pages[pidx].row_cells(ly)[col];
                if cell.is_protected() {
                    continue;
                }
                self.pages[pidx].clear_cell_extras(col as u16, ly);
                let cells = self.pages[pidx].row_cells_mut(ly);
                match cell.wide() {
                    CellWide::Wide => {
                        if col + 1 < cells.len() && cells[col + 1].wide() == CellWide::SpacerTail {
                            cells[col + 1] = blank;
                        }
                    }
                    CellWide::SpacerTail => {
                        if col > 0 && cells[col - 1].wide() == CellWide::Wide {
                            cells[col - 1] = blank;
                        }
                    }
                    CellWide::Narrow | CellWide::SpacerHead => {}
                }
                cells[col] = blank;
            }
            self.pages[pidx].update_row_extra_flags(ly);
        } else {
            self.pages[pidx].clear_row_extras(ly, s as u16, e as u16);
            let cells = self.pages[pidx].row_cells_mut(ly);
            if s > 0
                && cells[s].wide() == CellWide::SpacerTail
                && cells[s - 1].wide() == CellWide::Wide
            {
                cells[s - 1] = blank;
            }
            if e < cells.len()
                && cells[e - 1].wide() == CellWide::Wide
                && cells[e].wide() == CellWide::SpacerTail
            {
                cells[e] = blank;
            }
            cells[s..e].fill(blank);
            self.pages[pidx].update_row_extra_flags(ly);
        }
        let row = self.row_mut_at(pidx, ly);
        if blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        match wrap_policy {
            EraseWrapPolicy::Keep => {}
            EraseWrapPolicy::ResetCursorWrap => row.set_wrap(false),
            EraseWrapPolicy::ResetRowMetadata => {
                row.set_wrap(false);
                row.set_wrap_continuation(false);
            }
        }
        row.set_dirty(true);
        if wrap_policy == EraseWrapPolicy::ResetCursorWrap && active_y + 1 < self.rows {
            self.row_clear_wrap_continuation(active_y + 1);
        }
        self.mark_active_dirty(active_y);
    }

    pub(super) fn erase_display(&mut self, mode: u16, protected_req: bool) {
        let respect_protected = protected_req || self.protected_mode == ProtectedMode::Iso;
        let full_row_policy = if respect_protected {
            EraseWrapPolicy::Keep
        } else {
            EraseWrapPolicy::ResetRowMetadata
        };
        match mode {
            0 => {
                // Cursor to end of display (`Terminal.eraseDisplay(.below)`):
                // `eraseLine(.right)` + `clearRows(cursor_y + 1 .. rows)`.
                self.pending_wrap = false;
                self.erase_row_range(
                    self.cursor_y,
                    self.cursor_x,
                    self.cols,
                    EraseWrapPolicy::ResetCursorWrap,
                    respect_protected,
                );
                for y in (self.cursor_y + 1)..self.rows {
                    self.erase_row_range(y, 0, self.cols, full_row_policy, respect_protected);
                }
            }
            1 => {
                // Start of display to cursor inclusive (`Terminal.eraseDisplay(.above)`):
                // `eraseLine(.left)` + `clearRows(0 .. cursor_y)`.
                self.pending_wrap = false;
                for y in 0..self.cursor_y {
                    self.erase_row_range(y, 0, self.cols, full_row_policy, respect_protected);
                }
                self.erase_row_range(
                    self.cursor_y,
                    0,
                    self.cursor_x + 1,
                    EraseWrapPolicy::Keep,
                    respect_protected,
                );
            }
            2 => {
                // Entire active display (`Terminal.eraseDisplay(.complete)` -> `clearRows`).
                self.pending_wrap = false;
                for y in 0..self.rows {
                    self.erase_row_range(y, 0, self.cols, full_row_policy, respect_protected);
                }
            }
            3 => {
                // Erase scrollback history (keep active rows, graphemes, and hyperlinks;
                // Ghostty preserves pending_wrap).
                struct ActiveRowSnapshot {
                    row: PackedRow,
                    cells: Vec<PackedCell>,
                    styles: StyleSet,
                    graphemes: Vec<(u16, Vec<u32>)>,
                    hyperlinks: Vec<(u16, HyperlinkEntry)>,
                }
                let active_rows: Vec<ActiveRowSnapshot> = (0..self.rows)
                    .map(|y| {
                        let (pidx, ly) = self.locate_active_row(y);
                        let p = &self.pages[pidx];
                        let row = p.row_at(ly);
                        let mut graphemes = Vec::new();
                        let mut hyperlinks = Vec::new();
                        if row.grapheme() || row.hyperlink() {
                            for x in 0..self.cols {
                                if let Some(g) = p.cell_graphemes(x, ly) {
                                    graphemes.push((x, g.to_vec()));
                                }
                                if let Some(h) = p.cell_hyperlink(x, ly) {
                                    hyperlinks.push((x, h.clone()));
                                }
                            }
                        }
                        ActiveRowSnapshot {
                            row,
                            cells: p.row_cells(ly).to_vec(),
                            styles: p.styles.clone(),
                            graphemes,
                            hyperlinks,
                        }
                    })
                    .collect();
                let cap = PAGE_ROWS.max(self.rows);
                let serial = self.alloc_page_serial();
                let mut fresh = Page::with_serial(self.cols, cap, serial);
                for ActiveRowSnapshot {
                    row: old_row,
                    cells: old_cells,
                    styles: old_styles,
                    graphemes,
                    hyperlinks,
                } in active_rows
                {
                    let ly = fresh.push_blank_row();
                    let remapped: Vec<PackedCell> = old_cells
                        .iter()
                        .map(|&src_c| {
                            let sid = src_c.style_id();
                            if sid != 0 {
                                let new_sid = fresh.intern_style(old_styles.get(sid));
                                let cleared = src_c.0 & !(0xFFFFu64 << 26);
                                PackedCell(cleared | ((new_sid as u64) << 26))
                            } else {
                                src_c
                            }
                        })
                        .collect();
                    fresh.row_cells_mut(ly).copy_from_slice(&remapped);
                    for (x, suffix) in graphemes {
                        fresh.set_cell_graphemes(x, ly, &suffix);
                    }
                    for (x, entry) in hyperlinks {
                        let link_id = fresh.intern_hyperlink(entry.id.as_deref(), &entry.uri);
                        fresh.set_cell_hyperlink(x, ly, link_id);
                    }
                    let drow = fresh.row_mut_at(ly);
                    let start = drow.cell_start() as u64;
                    drow.0 = start | (old_row.0 & !0xFFFF_FFFF) | PackedRow::DIRTY_BIT;
                }
                let old_sb = self.scrollback_rows();
                self.pages.clear();
                self.pages.push_back(fresh);
                self.total_rows = usize::from(self.rows);
                self.viewport = ViewportState::Active;
                for entry in self.tracked_pins.values_mut() {
                    if let Some(sy) = entry.screen_y {
                        if sy < old_sb {
                            entry.screen_y = None;
                        } else {
                            entry.screen_y = Some(sy - old_sb);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn erase_line(&mut self, mode: u16, protected_req: bool) {
        let respect_protected = protected_req || self.protected_mode == ProtectedMode::Iso;
        match mode {
            0 => {
                self.pending_wrap = false;
                self.erase_row_range(
                    self.cursor_y,
                    self.cursor_x,
                    self.cols,
                    EraseWrapPolicy::ResetCursorWrap,
                    respect_protected,
                );
            }
            1 => {
                self.pending_wrap = false;
                self.erase_row_range(
                    self.cursor_y,
                    0,
                    self.cursor_x + 1,
                    EraseWrapPolicy::Keep,
                    respect_protected,
                );
            }
            2 => {
                self.pending_wrap = false;
                self.erase_row_range(
                    self.cursor_y,
                    0,
                    self.cols,
                    EraseWrapPolicy::ResetCursorWrap,
                    respect_protected,
                );
            }
            _ => {}
        }
    }

    #[inline]
    pub(super) fn apply_sgr_semi(&mut self, params: &[u16]) {
        if params.is_empty() {
            self.cursor_style = Style::default();
            return;
        }
        let mut idx = 0usize;
        let len = params.len();
        while idx < len {
            let p = params[idx];
            match p {
                0 => self.cursor_style = Style::default(),
                1 => self.cursor_style.flags |= style_flags::BOLD,
                2 => self.cursor_style.flags |= style_flags::FAINT,
                3 => self.cursor_style.flags |= style_flags::ITALIC,
                4 => self.cursor_style.set_underline(1),
                5 | 6 => self.cursor_style.flags |= style_flags::BLINK,
                7 => self.cursor_style.flags |= style_flags::INVERSE,
                8 => self.cursor_style.flags |= style_flags::INVISIBLE,
                9 => self.cursor_style.flags |= style_flags::STRIKETHROUGH,
                21 => self.cursor_style.set_underline(2),
                22 => {
                    self.cursor_style.flags &= !(style_flags::BOLD | style_flags::FAINT);
                }
                23 => self.cursor_style.flags &= !style_flags::ITALIC,
                24 => self.cursor_style.set_underline(0),
                25 => self.cursor_style.flags &= !style_flags::BLINK,
                27 => self.cursor_style.flags &= !style_flags::INVERSE,
                28 => self.cursor_style.flags &= !style_flags::INVISIBLE,
                29 => self.cursor_style.flags &= !style_flags::STRIKETHROUGH,
                30..=37 => self.cursor_style.fg = StyleColor::Palette((p - 30) as u8),
                38 => {
                    if idx + 2 < len && params[idx + 1] == 5 {
                        self.cursor_style.fg = StyleColor::Palette(params[idx + 2] as u8);
                        idx += 3;
                        continue;
                    } else if idx + 4 < len && params[idx + 1] == 2 {
                        self.cursor_style.fg = StyleColor::Rgb(
                            params[idx + 2] as u8,
                            params[idx + 3] as u8,
                            params[idx + 4] as u8,
                        );
                        idx += 5;
                        continue;
                    }
                }
                39 => self.cursor_style.fg = StyleColor::None,
                40..=47 => self.cursor_style.bg = StyleColor::Palette((p - 40) as u8),
                48 => {
                    if idx + 2 < len && params[idx + 1] == 5 {
                        self.cursor_style.bg = StyleColor::Palette(params[idx + 2] as u8);
                        idx += 3;
                        continue;
                    } else if idx + 4 < len && params[idx + 1] == 2 {
                        self.cursor_style.bg = StyleColor::Rgb(
                            params[idx + 2] as u8,
                            params[idx + 3] as u8,
                            params[idx + 4] as u8,
                        );
                        idx += 5;
                        continue;
                    }
                }
                49 => self.cursor_style.bg = StyleColor::None,
                53 => self.cursor_style.flags |= style_flags::OVERLINE,
                55 => self.cursor_style.flags &= !style_flags::OVERLINE,
                58 => {
                    if idx + 2 < len && params[idx + 1] == 5 {
                        self.cursor_style.underline_color =
                            StyleColor::Palette(params[idx + 2] as u8);
                        idx += 3;
                        continue;
                    } else if idx + 4 < len && params[idx + 1] == 2 {
                        self.cursor_style.underline_color = StyleColor::Rgb(
                            params[idx + 2] as u8,
                            params[idx + 3] as u8,
                            params[idx + 4] as u8,
                        );
                        idx += 5;
                        continue;
                    }
                }
                59 => self.cursor_style.underline_color = StyleColor::None,
                90..=97 => self.cursor_style.fg = StyleColor::Palette((p - 82) as u8),
                100..=107 => self.cursor_style.bg = StyleColor::Palette((p - 92) as u8),
                _ => {}
            }
            idx += 1;
        }
    }

    pub(super) fn apply_sgr_attributes(&mut self, sgr: SetAttributes<'_>) {
        if sgr.params_sep == 0 {
            self.apply_sgr_semi(sgr.params);
            return;
        }
        self.apply_sgr_parser(sgr);
    }

    fn apply_sgr_parser(&mut self, sgr: SetAttributes<'_>) {
        let mut parser = sgr.parser();
        while let Some(attr) = parser.next_attr() {
            match attr {
                SgrAttribute::Unset => self.cursor_style = Style::default(),
                SgrAttribute::Bold => self.cursor_style.flags |= style_flags::BOLD,
                SgrAttribute::ResetBold => {
                    self.cursor_style.flags &= !(style_flags::BOLD | style_flags::FAINT);
                }
                SgrAttribute::Italic => self.cursor_style.flags |= style_flags::ITALIC,
                SgrAttribute::ResetItalic => self.cursor_style.flags &= !style_flags::ITALIC,
                SgrAttribute::Faint => self.cursor_style.flags |= style_flags::FAINT,
                SgrAttribute::Underline(u) => self.cursor_style.set_underline(u as u8),
                SgrAttribute::UnderlineColor(SgrRgb { r, g, b }) => {
                    self.cursor_style.underline_color = StyleColor::Rgb(r, g, b);
                }
                SgrAttribute::UnderlineColor256(idx) => {
                    self.cursor_style.underline_color = StyleColor::Palette(idx);
                }
                SgrAttribute::ResetUnderlineColor => {
                    self.cursor_style.underline_color = StyleColor::None;
                }
                SgrAttribute::Overline => self.cursor_style.flags |= style_flags::OVERLINE,
                SgrAttribute::ResetOverline => self.cursor_style.flags &= !style_flags::OVERLINE,
                SgrAttribute::Blink => self.cursor_style.flags |= style_flags::BLINK,
                SgrAttribute::ResetBlink => self.cursor_style.flags &= !style_flags::BLINK,
                SgrAttribute::Inverse => self.cursor_style.flags |= style_flags::INVERSE,
                SgrAttribute::ResetInverse => self.cursor_style.flags &= !style_flags::INVERSE,
                SgrAttribute::Invisible => self.cursor_style.flags |= style_flags::INVISIBLE,
                SgrAttribute::ResetInvisible => self.cursor_style.flags &= !style_flags::INVISIBLE,
                SgrAttribute::Strikethrough => {
                    self.cursor_style.flags |= style_flags::STRIKETHROUGH;
                }
                SgrAttribute::ResetStrikethrough => {
                    self.cursor_style.flags &= !style_flags::STRIKETHROUGH;
                }
                SgrAttribute::DirectColorFg(SgrRgb { r, g, b }) => {
                    self.cursor_style.fg = StyleColor::Rgb(r, g, b);
                }
                SgrAttribute::DirectColorBg(SgrRgb { r, g, b }) => {
                    self.cursor_style.bg = StyleColor::Rgb(r, g, b);
                }
                SgrAttribute::Fg8(idx) => self.cursor_style.fg = StyleColor::Palette(idx),
                SgrAttribute::Bg8(idx) => self.cursor_style.bg = StyleColor::Palette(idx),
                SgrAttribute::BrightFg8(idx) => self.cursor_style.fg = StyleColor::Palette(idx),
                SgrAttribute::BrightBg8(idx) => self.cursor_style.bg = StyleColor::Palette(idx),
                SgrAttribute::Fg256(idx) => self.cursor_style.fg = StyleColor::Palette(idx),
                SgrAttribute::Bg256(idx) => self.cursor_style.bg = StyleColor::Palette(idx),
                SgrAttribute::ResetFg => self.cursor_style.fg = StyleColor::None,
                SgrAttribute::ResetBg => self.cursor_style.bg = StyleColor::None,
                SgrAttribute::Unknown { .. } => {}
            }
        }
    }

    /// Format screen contents (including scrollback) as plain UTF-8 text,
    /// matching Ghostty's `formatter.zig` plain output rules.
    pub fn format_plain(&self, trim: bool, unwrap: bool) -> Vec<u8> {
        // Collect all rows in order.
        let mut lines: Vec<(String, bool, bool)> = Vec::with_capacity(self.total_rows);
        for page in &self.pages {
            for ly in 0..page.rows_len() {
                let row = page.row_at(ly);
                let cells = page.row_cells(ly);
                let mut s = String::new();
                let mut has_text = false;
                let mut last_non_empty = 0usize;

                for (col_idx, &cell) in cells.iter().enumerate() {
                    match cell.wide() {
                        CellWide::SpacerTail | CellWide::SpacerHead => continue,
                        CellWide::Narrow | CellWide::Wide => {}
                    }
                    let cp = cell.cp();
                    if cp != 0 {
                        has_text = true;
                    }
                    if cp == 0 || (trim && cp == 0x20) {
                        s.push(' ');
                    } else {
                        let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
                        s.push(ch);
                        if cell.has_grapheme()
                            && let Some(suffix) = page.cell_graphemes(col_idx as u16, ly)
                        {
                            for &gcp in suffix {
                                s.push(char::from_u32(gcp).unwrap_or('\u{FFFD}'));
                            }
                        }
                        last_non_empty = s.len();
                    }
                }

                if trim {
                    if has_text {
                        let trimmed_len = s[..last_non_empty].trim_end_matches(' ').len();
                        s.truncate(trimmed_len);
                    } else {
                        s.clear();
                    }
                } else if !has_text {
                    s.clear();
                } else {
                    s.truncate(last_non_empty);
                }

                lines.push((s, row.wrap(), has_text));
            }
        }

        // Trailing blank lines are always trimmed in plain output (matching Ghostty).
        while let Some((s, _, has_text)) = lines.last() {
            if !*has_text && s.is_empty() {
                lines.pop();
            } else {
                break;
            }
        }

        let mut out = Vec::new();
        for (idx, (line, wrap, _)) in lines.iter().enumerate() {
            out.extend_from_slice(line.as_bytes());
            if idx + 1 < lines.len() && !(unwrap && *wrap) {
                out.push(b'\n');
            }
        }
        out
    }
    #[inline]
    fn finish_written_row(
        &mut self,
        pidx: usize,
        ly: u16,
        style_id: u16,
        blank: PackedCell,
        clear_prev_row: bool,
    ) {
        let row = self.row_mut_at(pidx, ly);
        if style_id != 0 || blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        if clear_prev_row {
            self.clear_prev_row_spacer_head(self.cursor_y);
        }
        self.mark_active_dirty(self.cursor_y);
    }

    /// Decode the next valid non-control UTF-8 codepoint at `bytes[pos..]`, returning
    /// `Some((cp, next_pos))` or `None` on C0 (`< 0x20`), DEL (`0x7F`), invalid UTF-8,
    /// or truncated sequence at end of buffer.
    #[inline(always)]
    fn decode_next_utf8(bytes: &[u8], pos: usize) -> Option<(u32, usize)> {
        let rest = bytes.get(pos..)?;
        let b0 = *rest.first()?;
        if b0 < 0x80 {
            if b0 < 0x20 || b0 == 0x7F {
                return None;
            }
            return Some((u32::from(b0), pos + 1));
        }
        if b0 < 0xF0 {
            if b0 >= 0xE0 {
                let &[_, b1, b2, ..] = rest else {
                    return None;
                };
                if (((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80)) != 0 {
                    return None;
                }
                if (b0 == 0xE0 && b1 < 0xA0) || (b0 == 0xED && b1 >= 0xA0) {
                    return None;
                }
                let cp = ((u32::from(b0 & 0x0F)) << 12)
                    | ((u32::from(b1 & 0x3F)) << 6)
                    | u32::from(b2 & 0x3F);
                return Some((cp, pos + 3));
            }
            if b0 < 0xC2 {
                return None;
            }
            let &[_, b1, ..] = rest else {
                return None;
            };
            if (b1 & 0xC0) != 0x80 {
                return None;
            }
            let cp = ((u32::from(b0 & 0x1F)) << 6) | u32::from(b1 & 0x3F);
            return Some((cp, pos + 2));
        }
        if b0 > 0xF4 {
            return None;
        }
        let &[_, b1, b2, b3, ..] = rest else {
            return None;
        };
        if (((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80) | ((b3 & 0xC0) ^ 0x80)) != 0 {
            return None;
        }
        if (b0 == 0xF0 && b1 < 0x90) || (b0 == 0xF4 && b1 >= 0x90) {
            return None;
        }
        let cp = ((u32::from(b0 & 0x07)) << 18)
            | ((u32::from(b1 & 0x3F)) << 12)
            | ((u32::from(b2 & 0x3F)) << 6)
            | u32::from(b3 & 0x3F);
        Some((cp, pos + 4))
    }

    /// Classify `(width, grapheme_break)` with fast range checks for uniform ASCII,
    /// 2-byte narrow scripts, and CJK/Hiragana/Katakana blocks (verified 100% uniform
    /// against `unicode_table.rs`).
    #[inline(always)]
    fn fast_width_and_gb(cp: u32) -> (u8, GraphemeBreak) {
        if cp < 0x80
            || (cp < 0x800 && ((NARROW_2BYTE_MASK[(cp >> 6) as usize] >> (cp & 63)) & 1) != 0)
        {
            (1, GraphemeBreak::Other)
        } else if cp <= 0x9FFF
            && ((0x3400..=0x9FFF).contains(&cp)
                || (0x309B..=0x30FF).contains(&cp)
                || (0x3041..=0x3096).contains(&cp)
                || (0x3000..=0x3029).contains(&cp))
        {
            (2, GraphemeBreak::Other)
        } else {
            let props = unicode_properties(cp);
            (props.width(), props.grapheme_break())
        }
    }

    /// Fast O(1) proof that `grapheme_break(prev_gb, next_gb, DEFAULT)` is guaranteed `true`
    /// without touching `GRAPHEME_BREAK_TABLE`.
    #[inline(always)]
    const fn fast_always_breaks(prev_gb: GraphemeBreak, next_gb: GraphemeBreak) -> bool {
        matches!(
            (prev_gb, next_gb),
            (
                _,
                GraphemeBreak::Other | GraphemeBreak::ExtendedPictographic
            ) if !matches!(prev_gb, GraphemeBreak::Prepend | GraphemeBreak::Zwj)
        )
    }

    /// Single-pass UTF-8 run fast path: validates, decodes, classifies width/grapheme-break,
    /// and writes cells in one pass without pre-scanning `bytes` via `from_utf8`.
    pub(super) fn print_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        if bytes.is_empty() {
            return 0;
        }
        if self.modes.get(Mode::Insert)
            || !self.modes.get(Mode::Wraparound)
            || self.scrolling_region.has_left_right(self.cols)
            || !self.charset.is_ascii_identity()
            || self.cols <= 1
            || self.active_hyperlink.is_some()
        {
            let mut pos = 0usize;
            while let Some((cp, next_pos)) = Self::decode_next_utf8(bytes, pos) {
                pos = next_pos;
                if !(0x80..=0x9F).contains(&cp)
                    && let Some(ch) = char::from_u32(cp)
                {
                    self.print_char(ch);
                }
            }
            return pos;
        }

        const WIDE_MASK: u64 = 0x3 << 42;
        let cols = self.cols;
        let blank = self.blank_cell();
        let grapheme_cluster = self.modes.get(Mode::GraphemeCluster);
        let prot_bits = if self.cursor_protected {
            PackedCell::PROTECTED_BIT
        } else {
            0
        } | ((u64::from(self.cursor_semantic_content & 0x3))
            << PackedCell::SEMANTIC_SHIFT);

        let mut pos = 0usize;
        let mut pending_cp: Option<u32> = None;
        let mut prev_known = false;
        let mut prev_has_grapheme = false;
        let mut prev_gb = GraphemeBreak::Other;

        loop {
            let first_cp = if let Some(cp) = pending_cp.take() {
                cp
            } else {
                let Some((cp, next_pos)) = Self::decode_next_utf8(bytes, pos) else {
                    break;
                };
                pos = next_pos;
                cp
            };
            if (0x80..=0x9F).contains(&first_cp) {
                continue;
            }

            let (first_w, first_gb) = Self::fast_width_and_gb(first_cp);

            if first_cp > 0xFF && grapheme_cluster && self.cursor_x > 0 {
                let might_cluster = !prev_known
                    || (!Self::fast_always_breaks(prev_gb, first_gb) && {
                        prev_has_grapheme || {
                            let mut st = BreakState::DEFAULT;
                            !grapheme_break(prev_gb, first_gb, &mut st)
                        }
                    });
                if might_cluster && self.try_cluster_grapheme_with_gb(first_cp, first_gb) {
                    prev_known = false;
                    continue;
                }
            }

            if first_w == 0 {
                self.attach_zero_width(first_cp);
                prev_known = false;
                continue;
            }

            if self.pending_wrap {
                self.perform_wrap();
            }
            if first_w == 2 && self.cursor_x == cols - 1 {
                self.place_wide_wrap_spacer(cols, blank);
            }

            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let style_id = if self.cursor_style.is_default() {
                0
            } else {
                self.pages[pidx].intern_style(self.cursor_style)
            };
            let narrow_bits = ((style_id as u64) << 26) | prot_bits;
            let wide_bits = narrow_bits | (((CellWide::Wide as u8) as u64) << 42);
            let spacer_tail = PackedCell::spacer_tail(style_id)
                .with_protected(self.cursor_protected)
                .with_semantic_content(self.cursor_semantic_content);
            // First column at or after the cursor holding a cell with side-table extras.
            // The run may fill every column before it, and must stop there so `print_char`
            // can drop the extras. Cells from the row's dirty bound on are empty, and the
            // row flags are a "may have" superset, so most rows are never scanned.
            let rf = self.row_at(pidx, ly);
            let x0 = usize::from(self.cursor_x);
            let row_limit = if rf.grapheme() || rf.hyperlink() {
                let page = &self.pages[pidx];
                let row_cells = page.row_cells(ly);
                let scan_end = usize::from(page.row_dirty_cols(ly)).min(row_cells.len());
                if x0 < scan_end {
                    row_cells[x0..scan_end]
                        .iter()
                        .position(|&c| Self::cell_extras_bits(c) != 0)
                        .map_or(row_cells.len(), |i| x0 + i)
                } else {
                    row_cells.len()
                }
            } else {
                usize::from(cols)
            };
            if x0 + usize::from(first_w) > row_limit {
                if let Some(ch) = char::from_u32(first_cp) {
                    let charset = self.charset.take_active();
                    self.print_char_mapped(ch, charset);
                }
                prev_known = false;
                continue;
            }

            let (row_start, cells, slot_dirty, graphemes) = self.pages[pidx].row_write_ctx_mut(ly);
            let prev_dirty = usize::from(*slot_dirty);
            let mut dirty_end = prev_dirty;
            let cols_len = cells.len();
            let mut x = x0;
            let mut pwrap = false;
            let mut clear_prev_row = false;
            let mut row_has_grapheme = false;

            let mut cur_cp = first_cp;
            let mut cur_w = first_w;
            let mut cur_gb = first_gb;

            loop {
                let mut prev_narrow_other = false;
                if cur_w == 2 {
                    if let Some(pair) = cells.get_mut(x..x + 2) {
                        if x < prev_dirty && ((pair[0].0 | pair[1].0) & WIDE_MASK) != 0 {
                            let cp0 = Self::fixup_wide_overwrite(cells, x, CellWide::Wide, blank);
                            let cp1 = Self::fixup_wide_overwrite(
                                cells,
                                x + 1,
                                CellWide::SpacerTail,
                                blank,
                            );
                            if cp0 || cp1 {
                                clear_prev_row = true;
                            }
                            dirty_end = cols_len;
                            cells[x] = PackedCell(((cur_cp as u64) << 2) | wide_bits);
                            cells[x + 1] = spacer_tail;
                        } else {
                            pair[0] = PackedCell(((cur_cp as u64) << 2) | wide_bits);
                            pair[1] = spacer_tail;
                        }
                    }
                    prev_known = true;
                    prev_has_grapheme = false;
                    prev_gb = cur_gb;
                    x += 2;
                    if x > dirty_end {
                        dirty_end = x;
                    }
                    if x >= row_limit {
                        if x >= cols_len {
                            x = cols_len - 1;
                            pwrap = true;
                        }
                        break;
                    }
                } else {
                    if x < prev_dirty && (cells[x].0 & WIDE_MASK) != 0 {
                        if Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank) {
                            clear_prev_row = true;
                        }
                        dirty_end = cols_len;
                    }
                    cells[x] = PackedCell(((cur_cp as u64) << 2) | narrow_bits);
                    prev_known = true;
                    prev_has_grapheme = false;
                    prev_gb = cur_gb;
                    prev_narrow_other = cur_gb == GraphemeBreak::Other;
                    x += 1;
                    if x > dirty_end {
                        dirty_end = x;
                    }
                    if x >= row_limit {
                        if x >= cols_len {
                            x = cols_len - 1;
                            pwrap = true;
                        }
                        break;
                    }
                }

                // Tight bounds-check-free 3-byte uniform wide-character loop for
                // CJK/Hiragana/Katakana/Punctuation (`0xE3..=0xE9` -> U+3000..=U+3029,
                // U+3041..=U+3096, U+309B..=U+30FF, U+3400..=U+9FFF; 100% uniform
                // width=2, GraphemeBreak=Other; breaks after any non-Prepend previous char).
                if prev_gb != GraphemeBreak::Prepend
                    && pos + 3 <= bytes.len()
                    && bytes[pos].wrapping_sub(0xE3) <= 6
                {
                    let max_chars = ((cols_len - x) / 2).min((bytes.len() - pos) / 3);
                    if max_chars > 0 {
                        if x >= prev_dirty {
                            let src = &bytes[pos..pos + max_chars * 3];
                            let dst = &mut cells[x..x + max_chars * 2];
                            let mut consumed = 0usize;
                            for (chunk, pair) in src.chunks_exact(3).zip(dst.chunks_exact_mut(2)) {
                                let b0 = chunk[0];
                                let b1 = chunk[1];
                                let b2 = chunk[2];
                                let bad_lead = b0.wrapping_sub(0xE3) > 6;
                                let bad_cont = (((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80)) != 0;
                                if bad_lead | bad_cont {
                                    break;
                                }
                                let cp = ((u32::from(b0 & 0x0F)) << 12)
                                    | ((u32::from(b1 & 0x3F)) << 6)
                                    | u32::from(b2 & 0x3F);
                                let ok = (cp >= 0x3400)
                                    | ((cp <= 0x30FF)
                                        & (cp.wrapping_sub(0x302A) > (0x3040 - 0x302A))
                                        & (cp.wrapping_sub(0x3097) > (0x309A - 0x3097)));
                                if !ok {
                                    break;
                                }
                                cur_cp = cp;
                                pair[0] = PackedCell(((cp as u64) << 2) | wide_bits);
                                pair[1] = spacer_tail;
                                consumed += 1;
                            }
                            if consumed > 0 {
                                pos += consumed * 3;
                                x += consumed * 2;
                                prev_gb = GraphemeBreak::Other;
                                if x > dirty_end {
                                    dirty_end = x;
                                }
                                if x >= cols_len {
                                    x = cols_len - 1;
                                    pwrap = true;
                                    break;
                                }
                            }
                        } else {
                            let max_chars =
                                ((row_limit.saturating_sub(x)) / 2).min((bytes.len() - pos) / 3);
                            let src = &bytes[pos..pos + max_chars * 3];
                            let mut consumed = 0usize;
                            for chunk in src.chunks_exact(3) {
                                let b0 = chunk[0];
                                let b1 = chunk[1];
                                let b2 = chunk[2];
                                let bad_lead = b0.wrapping_sub(0xE3) > 6;
                                let bad_cont = (((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80)) != 0;
                                if bad_lead | bad_cont {
                                    break;
                                }
                                let cp = ((u32::from(b0 & 0x0F)) << 12)
                                    | ((u32::from(b1 & 0x3F)) << 6)
                                    | u32::from(b2 & 0x3F);
                                let ok = (cp >= 0x3400)
                                    | ((cp <= 0x30FF)
                                        & (cp.wrapping_sub(0x302A) > (0x3040 - 0x302A))
                                        & (cp.wrapping_sub(0x3097) > (0x309A - 0x3097)));
                                if !ok {
                                    break;
                                }
                                cur_cp = cp;
                                let pair = &mut cells[x..x + 2];
                                if ((pair[0].0 | pair[1].0) & WIDE_MASK) != 0 {
                                    let cp0 =
                                        Self::fixup_wide_overwrite(cells, x, CellWide::Wide, blank);
                                    let cp1 = Self::fixup_wide_overwrite(
                                        cells,
                                        x + 1,
                                        CellWide::SpacerTail,
                                        blank,
                                    );
                                    if cp0 || cp1 {
                                        clear_prev_row = true;
                                    }
                                    dirty_end = cols_len;
                                    cells[x] = PackedCell(((cp as u64) << 2) | wide_bits);
                                    cells[x + 1] = spacer_tail;
                                } else {
                                    pair[0] = PackedCell(((cp as u64) << 2) | wide_bits);
                                    pair[1] = spacer_tail;
                                }
                                x += 2;
                                consumed += 1;
                            }
                            if consumed > 0 {
                                pos += consumed * 3;
                                prev_gb = GraphemeBreak::Other;
                                if x > dirty_end {
                                    dirty_end = x;
                                }
                                if x >= row_limit {
                                    if x >= cols_len {
                                        x = cols_len - 1;
                                        pwrap = true;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                } else if prev_gb != GraphemeBreak::Prepend && pos < bytes.len() {
                    // Tight bulk loop for uniform narrow 2-byte UTF-8 (`0xC2..=0xDF`, covering
                    // Arabic, Hebrew, Latin, Greek, Cyrillic, etc.), 2-byte zero-width combining
                    // marks (`MARK_2BYTE_MASK`: harakat, niqqud, Latin accents), and printable
                    // ASCII (`0x20..=0x7E`).
                    let b0 = bytes[pos];
                    if b0.wrapping_sub(0xC2) <= (0xDF - 0xC2) || (0x20..0x7F).contains(&b0) {
                        let blen = bytes.len();
                        if x >= prev_dirty {
                            while x < cols_len && pos < blen {
                                // Pure narrow inner loop: zero grapheme state touched on plain runs.
                                let dst = &mut cells[x..cols_len];
                                let mut written = 0usize;
                                while written < dst.len() && pos < blen {
                                    let lead = bytes[pos];
                                    if lead.wrapping_sub(0xC2) <= (0xDF - 0xC2) {
                                        if pos + 1 >= blen {
                                            break;
                                        }
                                        let b1 = bytes[pos + 1];
                                        if (b1 & 0xC0) != 0x80 {
                                            break;
                                        }
                                        let hi = usize::from(lead & 0x1F);
                                        let lo = u32::from(b1 & 0x3F);
                                        if ((NARROW_2BYTE_MASK[hi] >> lo) & 1) == 0 {
                                            break;
                                        }
                                        let cp = ((hi as u32) << 6) | lo;
                                        cur_cp = cp;
                                        dst[written] = PackedCell(((cp as u64) << 2) | narrow_bits);
                                        pos += 2;
                                        written += 1;
                                    } else if (0x20..0x7F).contains(&lead) {
                                        let cp = u32::from(lead);
                                        cur_cp = cp;
                                        dst[written] = PackedCell(((cp as u64) << 2) | narrow_bits);
                                        pos += 1;
                                        written += 1;
                                    } else {
                                        break;
                                    }
                                }
                                if written > 0 {
                                    x += written;
                                    prev_has_grapheme = false;
                                    prev_gb = GraphemeBreak::Other;
                                    prev_narrow_other = true;
                                    if x >= cols_len {
                                        break;
                                    }
                                }
                                if !prev_narrow_other || pos + 1 >= blen {
                                    break;
                                }
                                let lead = bytes[pos];
                                if lead.wrapping_sub(0xC2) > (0xDF - 0xC2) {
                                    break;
                                }
                                let b1 = bytes[pos + 1];
                                if (b1 & 0xC0) != 0x80 {
                                    break;
                                }
                                let hi = usize::from(lead & 0x1F);
                                let lo = u32::from(b1 & 0x3F);
                                if ((MARK_2BYTE_MASK[hi] >> lo) & 1) == 0 {
                                    break;
                                }
                                let cp = ((hi as u32) << 6) | lo;
                                let target_x = x - 1;
                                let Some(appended) = graphemes.try_append_inline(
                                    row_start + target_x,
                                    prev_has_grapheme,
                                    cp,
                                ) else {
                                    break;
                                };
                                if appended {
                                    cells[target_x].0 |= 1;
                                    row_has_grapheme = true;
                                    prev_has_grapheme = true;
                                    prev_gb = GraphemeBreak::IndicConjunctBreakExtend;
                                }
                                pos += 2;
                            }
                            if x > dirty_end {
                                dirty_end = x;
                            }
                            if x >= cols_len {
                                x = cols_len - 1;
                                pwrap = true;
                                break;
                            }
                        } else {
                            while x < row_limit && pos < blen {
                                let lead = bytes[pos];
                                if lead.wrapping_sub(0xC2) <= (0xDF - 0xC2) {
                                    if pos + 1 >= blen {
                                        break;
                                    }
                                    let b1 = bytes[pos + 1];
                                    if (b1 & 0xC0) != 0x80 {
                                        break;
                                    }
                                    let hi = usize::from(lead & 0x1F);
                                    let lo = u32::from(b1 & 0x3F);
                                    if ((NARROW_2BYTE_MASK[hi] >> lo) & 1) != 0 {
                                        let cp = ((hi as u32) << 6) | lo;
                                        if x < prev_dirty && (cells[x].0 & WIDE_MASK) != 0 {
                                            if Self::fixup_wide_overwrite(
                                                cells,
                                                x,
                                                CellWide::Narrow,
                                                blank,
                                            ) {
                                                clear_prev_row = true;
                                            }
                                            dirty_end = cols_len;
                                        }
                                        cur_cp = cp;
                                        cells[x] = PackedCell(((cp as u64) << 2) | narrow_bits);
                                        pos += 2;
                                        x += 1;
                                        prev_has_grapheme = false;
                                        prev_gb = GraphemeBreak::Other;
                                        prev_narrow_other = true;
                                    } else if prev_narrow_other
                                        && ((MARK_2BYTE_MASK[hi] >> lo) & 1) != 0
                                    {
                                        let cp = ((hi as u32) << 6) | lo;
                                        let target_x = x - 1;
                                        let Some(appended) = graphemes.try_append_inline(
                                            row_start + target_x,
                                            prev_has_grapheme,
                                            cp,
                                        ) else {
                                            break;
                                        };
                                        if appended {
                                            cells[target_x].set_grapheme(true);
                                            row_has_grapheme = true;
                                            prev_has_grapheme = true;
                                            prev_gb = GraphemeBreak::IndicConjunctBreakExtend;
                                        }
                                        pos += 2;
                                    } else {
                                        break;
                                    }
                                } else if (0x20..0x7F).contains(&lead) {
                                    let cp = u32::from(lead);
                                    if x < prev_dirty && (cells[x].0 & WIDE_MASK) != 0 {
                                        if Self::fixup_wide_overwrite(
                                            cells,
                                            x,
                                            CellWide::Narrow,
                                            blank,
                                        ) {
                                            clear_prev_row = true;
                                        }
                                        dirty_end = cols_len;
                                    }
                                    cur_cp = cp;
                                    cells[x] = PackedCell(((cp as u64) << 2) | narrow_bits);
                                    pos += 1;
                                    x += 1;
                                    prev_has_grapheme = false;
                                    prev_gb = GraphemeBreak::Other;
                                    prev_narrow_other = true;
                                } else {
                                    break;
                                }
                            }
                            if x > dirty_end {
                                dirty_end = x;
                            }
                            if x >= row_limit {
                                if x >= cols_len {
                                    x = cols_len - 1;
                                    pwrap = true;
                                }
                                break;
                            }
                        }
                    }
                }

                // Decode next non-C1 codepoint directly from `bytes[pos..]`.
                let next_cp = loop {
                    let Some((ncp, next_pos)) = Self::decode_next_utf8(bytes, pos) else {
                        break None;
                    };
                    pos = next_pos;
                    if !(0x80..=0x9F).contains(&ncp) {
                        break Some(ncp);
                    }
                };
                let Some(ncp) = next_cp else {
                    break;
                };
                let (nw, ngb) = Self::fast_width_and_gb(ncp);

                if nw == 0
                    || (nw == 2 && x + 2 > row_limit)
                    || (ncp > 0xFF
                        && grapheme_cluster
                        && !Self::fast_always_breaks(prev_gb, ngb)
                        && {
                            let mut st = BreakState::DEFAULT;
                            !grapheme_break(prev_gb, ngb, &mut st)
                        })
                {
                    pending_cp = Some(ncp);
                    break;
                }

                cur_cp = ncp;
                cur_w = nw;
                cur_gb = ngb;
            }

            *slot_dirty = dirty_end.min(cols_len) as u16;
            self.cursor_x = x as u16;
            self.pending_wrap = pwrap;
            self.previous_char = char::from_u32(cur_cp);
            if row_has_grapheme {
                self.row_mut_at(pidx, ly).set_grapheme(true);
            }
            self.finish_written_row(pidx, ly, style_id, blank, clear_prev_row);
        }

        if self.cursor_style.is_default()
            && self.cursor_y + 1 == self.rows
            && self.scrolling_region.top == 0
            && self.scrolling_region.bottom + 1 == self.rows
            && self.scrolling_region.left == 0
            && self.scrolling_region.right + 1 == self.cols
            && self.active_screen == ScreenId::Primary
            && self.cached_allowed_sb > 0
            && !self.cursor_protected
            && self.cursor_semantic_content == CELL_SEMANTIC_OUTPUT
            && !self.modes.get(Mode::Linefeed)
            && !self.modes.get(Mode::Origin)
        {
            let sep = Self::match_utf8_tail_sep(bytes, pos);
            if sep > 0 {
                if sep == 2 && bytes[pos + 2] >= 0xE0 {
                    pos += self.print_utf8_lines_tail(&bytes[pos..], grapheme_cluster);
                } else {
                    pos += self.print_2byte_lines_tail(&bytes[pos..], grapheme_cluster);
                }
            }
        }

        pos
    }

    /// Helper for `\x1b[0m\r\n` and `\x1b[m\r\n` separators in `print_2byte_lines_tail`.
    #[inline]
    fn match_utf8_tail_sgr_sep(bytes: &[u8], pos: usize) -> usize {
        if bytes.get(pos) != Some(&0x1B) || bytes.get(pos + 1) != Some(&b'[') {
            return 0;
        }
        let sep = if pos + 6 < bytes.len()
            && bytes[pos + 2] == b'0'
            && bytes[pos + 3] == b'm'
            && bytes[pos + 4] == b'\r'
            && bytes[pos + 5] == b'\n'
        {
            6
        } else if pos + 5 < bytes.len()
            && bytes[pos + 2] == b'm'
            && bytes[pos + 3] == b'\r'
            && bytes[pos + 4] == b'\n'
        {
            5
        } else {
            return 0;
        };
        let next = bytes[pos + sep];
        if next >= 0x20 && next != 0x7F { sep } else { 0 }
    }

    /// Match a line separator (`\r\n`, `\x1b[0m\r\n`, or `\x1b[m\r\n`) followed by a
    /// printable ASCII or UTF-8 lead byte, returning the separator byte length or `0`.
    /// Safe inside `print_2byte_lines_tail` because `cursor_style` is already default.
    #[inline(always)]
    fn match_utf8_tail_sep(bytes: &[u8], pos: usize) -> usize {
        if pos + 2 < bytes.len() && bytes[pos] == b'\r' && bytes[pos + 1] == b'\n' {
            let next = bytes[pos + 2];
            if next >= 0x20 && next != 0x7F {
                return 2;
            }
            return 0;
        }
        Self::match_utf8_tail_sgr_sep(bytes, pos)
    }

    /// Batch consecutive `\r\n`-separated 3/4-byte UTF-8 lines (CJK, Kana, Emoji) directly
    /// into the tail page without touching grapheme state.
    #[inline(never)]
    fn print_utf8_lines_tail(&mut self, bytes: &[u8], grapheme_cluster: bool) -> usize {
        let cols = usize::from(self.cols);
        let wide_bits = ((CellWide::Wide as u8) as u64) << 42;
        let spacer_tail = PackedCell::spacer_tail(0);
        let mut pos = 0usize;

        while pos + 2 < bytes.len()
            && bytes[pos] == b'\r'
            && bytes[pos + 1] == b'\n'
            && bytes[pos + 2] >= 0x80
        {
            if self.pages.back().is_none_or(|p| !p.has_capacity()) {
                self.push_new_page_for_scroll();
            }
            let page_budget = self.pages.back().map_or(0, |p| p.remaining_capacity());
            let sb_budget =
                if self.scrollback_max_bytes.is_some() || self.scrollback_max_lines.is_some() {
                    let cap_total = self
                        .cached_allowed_sb
                        .saturating_add(usize::from(self.rows));
                    cap_total.saturating_sub(self.total_rows)
                } else if self.pages.len() > self.max_scrollback_pages + 1 {
                    0
                } else {
                    page_budget
                };
            let batch_limit = page_budget.min(sb_budget);
            if batch_limit == 0 {
                pos += 2;
                self.cursor_x = 0;
                self.pending_wrap = false;
                self.scroll_up_one();
                break;
            }

            let tail = self.pages.back_mut().expect("tail page exists");
            let mut rows_pushed = 0usize;
            let mut last_cp = 0u32;
            let mut new_cx = 0u16;
            let mut new_pw = false;
            let mut stop_outer = false;

            while rows_pushed < batch_limit
                && pos + 2 < bytes.len()
                && bytes[pos] == b'\r'
                && bytes[pos + 1] == b'\n'
                && bytes[pos + 2] >= 0x80
            {
                let (cells, slot_dirty) = tail.push_row_for_overwrite();
                let prev_dirty = usize::from(*slot_dirty);
                let mut x = 0usize;
                let mut prev_gb = GraphemeBreak::Other;
                let mut line_pos = pos + 2;
                let mut line_last_cp = 0u32;
                let mut hit_special = false;

                loop {
                    if prev_gb != GraphemeBreak::Prepend
                        && line_pos + 3 <= bytes.len()
                        && bytes[line_pos].wrapping_sub(0xE3) <= 6
                    {
                        let max_chars = ((cols - x) / 2).min((bytes.len() - line_pos) / 3);
                        if max_chars > 0 {
                            let src = &bytes[line_pos..line_pos + max_chars * 3];
                            let dst = &mut cells[x..x + max_chars * 2];
                            let mut consumed = 0usize;
                            for (chunk, pair) in src.chunks_exact(3).zip(dst.chunks_exact_mut(2)) {
                                let b0 = chunk[0];
                                let b1 = chunk[1];
                                let b2 = chunk[2];
                                let bad_lead = b0.wrapping_sub(0xE3) > 6;
                                let bad_cont = (((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80)) != 0;
                                if bad_lead | bad_cont {
                                    break;
                                }
                                let cp = ((u32::from(b0 & 0x0F)) << 12)
                                    | ((u32::from(b1 & 0x3F)) << 6)
                                    | u32::from(b2 & 0x3F);
                                let ok = (cp >= 0x3400)
                                    | ((cp <= 0x30FF)
                                        & (cp.wrapping_sub(0x302A) > (0x3040 - 0x302A))
                                        & (cp.wrapping_sub(0x3097) > (0x309A - 0x3097)));
                                if !ok {
                                    break;
                                }
                                line_last_cp = cp;
                                pair[0] = PackedCell(((cp as u64) << 2) | wide_bits);
                                pair[1] = spacer_tail;
                                consumed += 1;
                            }
                            if consumed > 0 {
                                line_pos += consumed * 3;
                                x += consumed * 2;
                                prev_gb = GraphemeBreak::Other;
                                if x >= cols {
                                    break;
                                }
                            }
                        }
                    }

                    let Some((ncp, next_pos)) = Self::decode_next_utf8(bytes, line_pos) else {
                        break;
                    };
                    if (0x80..=0x9F).contains(&ncp) {
                        line_pos = next_pos;
                        continue;
                    }
                    let (nw, ngb) = Self::fast_width_and_gb(ncp);
                    if nw == 0
                        || x + usize::from(nw) > cols
                        || (ncp > 0xFF
                            && grapheme_cluster
                            && x > 0
                            && !Self::fast_always_breaks(prev_gb, ngb)
                            && {
                                let mut st = BreakState::DEFAULT;
                                !grapheme_break(prev_gb, ngb, &mut st)
                            })
                    {
                        hit_special = true;
                        break;
                    }
                    line_pos = next_pos;
                    line_last_cp = ncp;
                    if nw == 2 {
                        cells[x] = PackedCell(((ncp as u64) << 2) | wide_bits);
                        cells[x + 1] = spacer_tail;
                        x += 2;
                    } else {
                        cells[x] = PackedCell((ncp as u64) << 2);
                        x += 1;
                    }
                    prev_gb = ngb;
                    if x >= cols {
                        break;
                    }
                }

                if prev_dirty > x {
                    cells[x..prev_dirty].fill(PackedCell::EMPTY);
                }
                *slot_dirty = x as u16;
                rows_pushed += 1;
                pos = line_pos;
                if line_last_cp != 0 {
                    last_cp = line_last_cp;
                }
                if x >= cols {
                    new_cx = (cols - 1) as u16;
                    new_pw = true;
                    stop_outer = true;
                    break;
                } else {
                    new_cx = x as u16;
                    new_pw = false;
                }
                if hit_special {
                    stop_outer = true;
                    break;
                }
            }

            if rows_pushed > 0 {
                self.total_rows += rows_pushed;
                self.compression_activity =
                    self.compression_activity.wrapping_add(rows_pushed as u64);
                self.cursor_x = new_cx;
                self.pending_wrap = new_pw;
                if last_cp != 0 {
                    self.previous_char = char::from_u32(last_cp);
                }
                self.mark_all_active_dirty();
            }
            if stop_outer {
                break;
            }
        }

        pos
    }

    /// Batch consecutive `\r\n`- or `\x1b[0m\r\n`-separated 2-byte UTF-8 and ASCII lines
    /// (Arabic, Arabic with harakat, Hebrew, Latin, Greek, Cyrillic) directly into the tail page.
    #[inline(never)]
    fn print_2byte_lines_tail(&mut self, bytes: &[u8], grapheme_cluster: bool) -> usize {
        let cols = usize::from(self.cols);
        let wide_bits = ((CellWide::Wide as u8) as u64) << 42;
        let spacer_tail = PackedCell::spacer_tail(0);
        let mut pos = 0usize;

        while Self::match_utf8_tail_sep(bytes, pos) > 0 {
            if self.pages.back().is_none_or(|p| !p.has_capacity()) {
                self.push_new_page_for_scroll();
            }
            let page_budget = self.pages.back().map_or(0, |p| p.remaining_capacity());
            let sb_budget =
                if self.scrollback_max_bytes.is_some() || self.scrollback_max_lines.is_some() {
                    let cap_total = self
                        .cached_allowed_sb
                        .saturating_add(usize::from(self.rows));
                    cap_total.saturating_sub(self.total_rows)
                } else if self.pages.len() > self.max_scrollback_pages + 1 {
                    0
                } else {
                    page_budget
                };
            let batch_limit = page_budget.min(sb_budget);
            if batch_limit == 0 {
                pos += Self::match_utf8_tail_sep(bytes, pos);
                self.cursor_x = 0;
                self.pending_wrap = false;
                self.scroll_up_one();
                break;
            }

            let tail = self.pages.back_mut().expect("tail page exists");
            let mut rows_pushed = 0usize;
            let mut last_cp = 0u32;
            let mut new_cx = 0u16;
            let mut new_pw = false;
            let mut stop_outer = false;

            while rows_pushed < batch_limit {
                let sep = Self::match_utf8_tail_sep(bytes, pos);
                if sep == 0 {
                    break;
                }
                let (row_start, cells, slot_dirty, graphemes, row_ref) =
                    tail.push_row_for_overwrite_with_graphemes();
                let prev_dirty = usize::from(*slot_dirty);
                let mut x = 0usize;
                let mut prev_gb = GraphemeBreak::Other;
                let mut prev_has_grapheme = false;
                let mut prev_narrow_other = false;
                let mut row_has_grapheme = false;
                let mut line_pos = pos + sep;
                let mut line_last_cp = 0u32;
                let mut hit_special = false;

                loop {
                    if prev_gb != GraphemeBreak::Prepend && line_pos < bytes.len() {
                        let b0 = bytes[line_pos];
                        if b0.wrapping_sub(0xC2) <= (0xDF - 0xC2) || (0x20..0x7F).contains(&b0) {
                            let blen = bytes.len();
                            let safe_end = blen.saturating_sub(1);
                            let mut last_cell_raw = if x > 0 { cells[x - 1].0 } else { 0 };
                            if !graphemes.has_slots() {
                                // Plain 2-byte + ASCII fast loop (no grapheme slab allocated yet).
                                let dst = &mut cells[x..cols];
                                let mut written = 0usize;
                                while written < dst.len() && line_pos < safe_end {
                                    let lead = bytes[line_pos];
                                    if lead.wrapping_sub(0xC2) <= (0xDF - 0xC2) {
                                        let b1 = bytes[line_pos + 1];
                                        if (b1 & 0xC0) != 0x80 {
                                            break;
                                        }
                                        let hi = usize::from(lead & 0x1F);
                                        let lo = u32::from(b1 & 0x3F);
                                        if ((NARROW_2BYTE_MASK[hi] >> lo) & 1) == 0 {
                                            break;
                                        }
                                        let cp = ((hi as u32) << 6) | lo;
                                        line_last_cp = cp;
                                        last_cell_raw = (cp as u64) << 2;
                                        dst[written] = PackedCell(last_cell_raw);
                                        line_pos += 2;
                                        written += 1;
                                    } else if (0x20..0x7F).contains(&lead) {
                                        let cp = u32::from(lead);
                                        line_last_cp = cp;
                                        last_cell_raw = (cp as u64) << 2;
                                        dst[written] = PackedCell(last_cell_raw);
                                        line_pos += 1;
                                        written += 1;
                                    } else {
                                        break;
                                    }
                                }
                                if written > 0 {
                                    x += written;
                                    prev_has_grapheme = false;
                                    prev_gb = GraphemeBreak::Other;
                                    prev_narrow_other = true;
                                    if x >= cols {
                                        break;
                                    }
                                }
                                // If we stopped on a 2-byte mark, initialize slots and fall
                                // through to the grapheme-enabled loop below.
                                if prev_narrow_other
                                    && line_pos < safe_end
                                    && bytes[line_pos].wrapping_sub(0xC2) <= (0xDF - 0xC2)
                                    && (bytes[line_pos + 1] & 0xC0) == 0x80
                                    && ((MARK_2BYTE_MASK[usize::from(bytes[line_pos] & 0x1F)]
                                        >> u32::from(bytes[line_pos + 1] & 0x3F))
                                        & 1)
                                        != 0
                                {
                                    let _ = graphemes.row_append_parts(row_start, cols);
                                }
                            }
                            if graphemes.has_slots() {
                                let (slots_row, data, limit) =
                                    graphemes.row_append_parts(row_start, cols);
                                let row_cols = cells.len().min(slots_row.len());
                                let mut marks_added = 0usize;
                                while x < row_cols && line_pos < safe_end {
                                    let lead = bytes[line_pos];
                                    if lead.wrapping_sub(0xC2) <= (0xDF - 0xC2) {
                                        let b1 = bytes[line_pos + 1];
                                        if (b1 & 0xC0) != 0x80 {
                                            break;
                                        }
                                        let hi = usize::from(lead & 0x1F);
                                        let lo = u32::from(b1 & 0x3F);
                                        if ((NARROW_2BYTE_MASK[hi] >> lo) & 1) != 0 {
                                            let cp = ((hi as u32) << 6) | lo;
                                            line_last_cp = cp;
                                            let base_raw = (cp as u64) << 2;
                                            line_pos += 2;
                                            if line_pos < safe_end {
                                                let m0 = bytes[line_pos];
                                                let m1 = bytes[line_pos + 1];
                                                if (m0 == 0xD9)
                                                    & (m1.wrapping_sub(0x8B) <= (0x9F - 0x8B))
                                                {
                                                    slots_row[x] = 0x05C0 + u32::from(m1);
                                                    cells[x] = PackedCell(base_raw | 1);
                                                    last_cell_raw = base_raw;
                                                    row_has_grapheme = true;
                                                    prev_has_grapheme = true;
                                                    prev_gb =
                                                        GraphemeBreak::IndicConjunctBreakExtend;
                                                    prev_narrow_other = true;
                                                    line_pos += 2;
                                                    x += 1;
                                                    continue;
                                                }
                                            }
                                            last_cell_raw = base_raw;
                                            cells[x] = PackedCell(base_raw);
                                            x += 1;
                                            prev_has_grapheme = false;
                                            prev_gb = GraphemeBreak::Other;
                                            prev_narrow_other = true;
                                        } else if prev_narrow_other
                                            && ((MARK_2BYTE_MASK[hi] >> lo) & 1) != 0
                                        {
                                            let cp = ((hi as u32) << 6) | lo;
                                            let target_x = x - 1;
                                            if !prev_has_grapheme {
                                                // Inline single-codepoint suffix: zero slab touch.
                                                slots_row[target_x] = cp;
                                                cells[target_x] = PackedCell(last_cell_raw | 1);
                                                row_has_grapheme = true;
                                                prev_has_grapheme = true;
                                                prev_gb = GraphemeBreak::IndicConjunctBreakExtend;
                                            } else {
                                                let h = slots_row[target_x];
                                                let off = data.len();
                                                if (h & super::page::GraphemePool::SLAB_BIT) == 0 {
                                                    if off >= limit {
                                                        break;
                                                    }
                                                    data.push(h);
                                                    data.push(cp);
                                                    slots_row[target_x] =
                                                        super::page::GraphemePool::pack_slab(
                                                            off, 2,
                                                        );
                                                    marks_added += 2;
                                                    prev_gb =
                                                        GraphemeBreak::IndicConjunctBreakExtend;
                                                } else {
                                                    let (slot_off, len) =
                                                        super::page::GraphemePool::unpack_slab(h);
                                                    if len < super::page::MAX_GRAPHEME_SUFFIX_LEN {
                                                        if slot_off + len != off {
                                                            break;
                                                        }
                                                        data.push(cp);
                                                        slots_row[target_x] = h + 1;
                                                        marks_added += 1;
                                                        prev_gb =
                                                            GraphemeBreak::IndicConjunctBreakExtend;
                                                    }
                                                }
                                            }
                                            line_pos += 2;
                                        } else {
                                            break;
                                        }
                                    } else if (0x20..0x7F).contains(&lead) {
                                        let cp = u32::from(lead);
                                        line_last_cp = cp;
                                        last_cell_raw = (cp as u64) << 2;
                                        cells[x] = PackedCell(last_cell_raw);
                                        line_pos += 1;
                                        x += 1;
                                        prev_has_grapheme = false;
                                        prev_gb = GraphemeBreak::Other;
                                        prev_narrow_other = true;
                                    } else {
                                        break;
                                    }
                                }
                                if marks_added > 0 {
                                    graphemes.add_live(marks_added);
                                }
                                if x >= cols {
                                    break;
                                }
                            }
                        }
                    }

                    let Some((ncp, next_pos)) = Self::decode_next_utf8(bytes, line_pos) else {
                        break;
                    };
                    if (0x80..=0x9F).contains(&ncp) {
                        line_pos = next_pos;
                        continue;
                    }
                    let (nw, ngb) = Self::fast_width_and_gb(ncp);
                    if nw == 0
                        || x + usize::from(nw) > cols
                        || (ncp > 0xFF
                            && grapheme_cluster
                            && x > 0
                            && !Self::fast_always_breaks(prev_gb, ngb)
                            && (prev_has_grapheme || {
                                let mut st = BreakState::DEFAULT;
                                !grapheme_break(prev_gb, ngb, &mut st)
                            }))
                    {
                        hit_special = true;
                        break;
                    }
                    line_pos = next_pos;
                    line_last_cp = ncp;
                    if nw == 2 {
                        cells[x] = PackedCell(((ncp as u64) << 2) | wide_bits);
                        cells[x + 1] = spacer_tail;
                        x += 2;
                        prev_narrow_other = false;
                    } else {
                        cells[x] = PackedCell((ncp as u64) << 2);
                        x += 1;
                        prev_narrow_other = ngb == GraphemeBreak::Other;
                    }
                    prev_has_grapheme = false;
                    prev_gb = ngb;
                    if x >= cols {
                        break;
                    }
                }

                if row_has_grapheme {
                    row_ref.set_grapheme(true);
                }
                if prev_dirty > x {
                    cells[x..prev_dirty].fill(PackedCell::EMPTY);
                }
                *slot_dirty = x as u16;
                rows_pushed += 1;
                pos = line_pos;
                if line_last_cp != 0 {
                    last_cp = line_last_cp;
                }
                if x >= cols {
                    new_cx = (cols - 1) as u16;
                    new_pw = true;
                    stop_outer = true;
                    break;
                } else {
                    new_cx = x as u16;
                    new_pw = false;
                }
                if hit_special {
                    stop_outer = true;
                    break;
                }
            }

            if rows_pushed > 0 {
                self.total_rows += rows_pushed;
                self.compression_activity =
                    self.compression_activity.wrapping_add(rows_pushed as u64);
                self.cursor_x = new_cx;
                self.pending_wrap = new_pw;
                if last_cp != 0 {
                    self.previous_char = char::from_u32(last_cp);
                }
                self.mark_all_active_dirty();
            }
            if stop_outer {
                break;
            }
        }

        pos
    }

    /// Bulk UTF-8 run fast path for validated `&str` slices (delegates to `print_utf8_bytes`).
    pub(super) fn print_utf8_run(&mut self, s: &str) {
        let _ = self.print_utf8_bytes(s.as_bytes());
    }

    /// Fast multi-line ASCII path: prints `bytes[..first_run]` and batches consecutive
    /// printable ASCII lines separated by `\r\n` directly into the tail page, zeroing only
    /// `run..prev_dirty`.
    pub(super) fn print_ascii_lines(&mut self, bytes: &[u8], first_run: usize) -> usize {
        let run = first_run;
        if self.cursor_y + 1 != self.rows
            || self.scrolling_region.top != 0
            || self.scrolling_region.bottom + 1 != self.rows
            || self.scrolling_region.left != 0
            || self.scrolling_region.right + 1 != self.cols
            || self.active_screen != ScreenId::Primary
            || self.cached_allowed_sb == 0
            || !self.cursor_style.is_default()
            || self.cursor_protected
            || self.cursor_semantic_content != CELL_SEMANTIC_OUTPUT
            || self.active_hyperlink.is_some()
            || self.modes.get(Mode::Insert)
            || !self.modes.get(Mode::Wraparound)
            || self.modes.get(Mode::Linefeed)
            || self.modes.get(Mode::Origin)
            || !self.charset.is_ascii_identity()
        {
            self.print_ascii_run(&bytes[..run]);
            return run;
        }

        self.print_ascii_run(&bytes[..run]);
        let mut pos = run;
        let cols = usize::from(self.cols);

        while pos + 1 < bytes.len() && bytes[pos] == b'\r' && bytes[pos + 1] == b'\n' {
            if self.pages.back().is_none_or(|p| !p.has_capacity()) {
                self.push_new_page_for_scroll();
            }
            let page_budget = self.pages.back().map_or(0, |p| p.remaining_capacity());
            let sb_budget =
                if self.scrollback_max_bytes.is_some() || self.scrollback_max_lines.is_some() {
                    let cap_total = self
                        .cached_allowed_sb
                        .saturating_add(usize::from(self.rows));
                    cap_total.saturating_sub(self.total_rows)
                } else if self.pages.len() > self.max_scrollback_pages + 1 {
                    0
                } else {
                    page_budget
                };
            let batch_limit = page_budget.min(sb_budget);
            if batch_limit == 0 {
                pos += 2;
                self.cursor_x = 0;
                self.pending_wrap = false;
                self.scroll_up_one();
                let next_run = crate::stream::count_printable_ascii(&bytes[pos..]);
                if next_run > 0 {
                    self.print_ascii_run(&bytes[pos..pos + next_run]);
                    pos += next_run;
                }
                continue;
            }

            let tail = self.pages.back_mut().expect("tail page exists");
            let mut rows_pushed = 0usize;
            let mut last_char: Option<u8> = None;
            let mut new_cx = 0u16;
            let mut new_pw = false;

            while rows_pushed < batch_limit
                && pos + 1 < bytes.len()
                && bytes[pos] == b'\r'
                && bytes[pos + 1] == b'\n'
            {
                let line_start = pos + 2;
                let next_run = crate::stream::count_printable_ascii(&bytes[line_start..]);
                if next_run > cols {
                    break;
                }
                tail.push_ascii_row_fast(&bytes[line_start..line_start + next_run]);
                rows_pushed += 1;
                pos = line_start + next_run;
                if next_run > 0 {
                    last_char = Some(bytes[pos - 1]);
                }
                if next_run == cols {
                    new_cx = (cols - 1) as u16;
                    new_pw = true;
                } else {
                    new_cx = next_run as u16;
                    new_pw = false;
                }
            }

            if rows_pushed > 0 {
                self.total_rows += rows_pushed;
                self.compression_activity =
                    self.compression_activity.wrapping_add(rows_pushed as u64);
                self.cursor_x = new_cx;
                self.pending_wrap = new_pw;
                if let Some(ch) = last_char {
                    self.previous_char = Some(ch as char);
                }
                self.mark_all_active_dirty();
            } else {
                pos += 2;
                self.cursor_x = 0;
                self.pending_wrap = false;
                self.scroll_up_one();
                let next_run = crate::stream::count_printable_ascii(&bytes[pos..]);
                if next_run > 0 {
                    self.print_ascii_run(&bytes[pos..pos + next_run]);
                    pos += next_run;
                }
            }
        }

        pos
    }

    /// Ultra-fast single printable ASCII byte path (e.g. per-character SGR streams).
    #[inline]
    pub(super) fn print_ascii_byte(&mut self, b: u8) {
        let x = usize::from(self.cursor_x);
        if !self.pending_wrap
            && x + 1 < usize::from(self.cols)
            && !self.modes.get(Mode::Insert)
            && self.modes.get(Mode::Wraparound)
            && !self.scrolling_region.has_left_right(self.cols)
            && self.charset.is_ascii_identity()
            && self.active_hyperlink.is_none()
        {
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let cursor_style = self.cursor_style;
            let prot_bits = if self.cursor_protected {
                PackedCell::PROTECTED_BIT
            } else {
                0
            } | ((u64::from(self.cursor_semantic_content & 0x3))
                << PackedCell::SEMANTIC_SHIFT);
            let page = &mut self.pages[pidx];
            let row_flags = page.row_at(ly);
            if !row_flags.grapheme() && !row_flags.hyperlink() {
                let style_id = page.intern_style(cursor_style);
                let (cells, slot_dirty) = page.row_cells_mut_with_dirty(ly);
                if x >= usize::from(*slot_dirty) {
                    *slot_dirty = (x + 1) as u16;
                    let style_bits = ((style_id as u64) << 26) | prot_bits;
                    cells[x] = PackedCell(((b as u64) << 2) | style_bits);
                    let row = page.row_mut_at(ly);
                    if style_id != 0 || !cursor_style.is_default() {
                        row.set_styled(true);
                    }
                    row.set_dirty(true);
                    self.mark_active_dirty(self.cursor_y);
                    self.cursor_x = (x + 1) as u16;
                    self.previous_char = Some(b as char);
                    return;
                }
            }
        }
        self.print_ascii_run(&[b]);
    }

    pub(super) fn print_ascii_run(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // Slow fallback when insert mode, non-wraparound, left/right margins, or charset mapping is active.
        if self.modes.get(Mode::Insert)
            || !self.modes.get(Mode::Wraparound)
            || self.scrolling_region.has_left_right(self.cols)
            || !self.charset.is_ascii_identity()
        {
            for &b in bytes {
                self.print_char(b as char);
            }
            return;
        }

        self.previous_char = Some(bytes[bytes.len() - 1] as char);

        let mut offset = 0;
        let cols = usize::from(self.cols);
        let blank = self.blank_cell();
        let prot_bits = if self.cursor_protected {
            PackedCell::PROTECTED_BIT
        } else {
            0
        } | ((u64::from(self.cursor_semantic_content & 0x3))
            << PackedCell::SEMANTIC_SHIFT);

        while offset < bytes.len() {
            if self.pending_wrap {
                self.perform_wrap();
            }

            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let cursor_style = self.cursor_style;
            let start_x = usize::from(self.cursor_x);
            let avail = cols - start_x;
            let run = avail.min(bytes.len() - offset);
            let end_x = start_x + run;

            let page = &mut self.pages[pidx];
            let style_id = if cursor_style.is_default() {
                0
            } else {
                page.intern_style(cursor_style)
            };
            let link_id = match &self.active_hyperlink {
                Some(h) => page.intern_hyperlink(h.id.as_deref(), &h.uri),
                None => 0,
            };
            let style_bits = ((style_id as u64) << 26) | prot_bits;

            let row_flags = page.row_at(ly);
            if (row_flags.grapheme() || row_flags.hyperlink())
                && start_x < usize::from(page.row_dirty_cols(ly))
            {
                let clear_start =
                    if start_x > 0 && page.row_cells(ly)[start_x].wide() == CellWide::SpacerTail {
                        start_x - 1
                    } else {
                        start_x
                    };
                let clear_end = if end_x < cols
                    && page.row_cells(ly)[end_x - 1].wide() == CellWide::Wide
                    && page.row_cells(ly)[end_x].wide() == CellWide::SpacerTail
                {
                    end_x + 1
                } else {
                    end_x
                };
                page.clear_row_extras(ly, clear_start as u16, clear_end as u16);
            }
            let (cells, slot_dirty) = page.row_cells_mut_with_dirty(ly);
            let prev_dirty = usize::from(*slot_dirty);
            let mut clear_prev = false;
            let mut new_dirty = prev_dirty.max(end_x);
            if start_x < prev_dirty {
                if start_x <= 1 {
                    let first_w = cells[start_x].wide();
                    if first_w == CellWide::Wide || first_w == CellWide::SpacerTail {
                        clear_prev = true;
                    }
                }
                // Fix up wide characters at run boundaries with BCE blank cells.
                if start_x > 0 && cells[start_x].wide() == CellWide::SpacerTail {
                    cells[start_x - 1] = blank;
                }
                if end_x < cols
                    && cells[end_x - 1].wide() == CellWide::Wide
                    && cells[end_x].wide() == CellWide::SpacerTail
                {
                    cells[end_x] = blank;
                    new_dirty = new_dirty.max(end_x + 1);
                }
            }
            *slot_dirty = new_dirty as u16;

            let dst = &mut cells[start_x..end_x];
            let src = &bytes[offset..offset + run];
            for (cell, &b) in dst.iter_mut().zip(src.iter()) {
                *cell = PackedCell(((b as u64) << 2) | style_bits);
            }

            if link_id != 0 {
                for x in start_x..end_x {
                    page.set_cell_hyperlink(x as u16, ly, link_id);
                }
            }

            let row = page.row_mut_at(ly);
            if style_id != 0 || blank != PackedCell::EMPTY {
                row.set_styled(true);
            }
            row.set_dirty(true);
            if clear_prev {
                self.clear_prev_row_spacer_head(self.cursor_y);
            }
            self.mark_active_dirty(self.cursor_y);

            offset += run;
            if end_x >= cols {
                self.cursor_x = self.cols - 1;
                self.pending_wrap = true;
            } else {
                self.cursor_x = end_x as u16;
            }
        }
    }
}
