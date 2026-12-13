//! Incremental viewport + overscan render-state snapshot.
//!
//! Translated from Ghostty's `src/terminal/render.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{CursorStyle, Mode};
use crate::color::{DEFAULT_PALETTE, Palette, Rgb};
use crate::grid::{CellWide, PackedCell, PackedRow, ScreenId, Style, StyleColor, Terminal};
use crate::selection::Selection;

/// Global dirty state of a [`RenderState`] snapshot.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderDirty {
    #[default]
    False = 0,
    Partial = 1,
    Full = 2,
}

/// Visual shape of the terminal cursor for rendering.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderCursorStyle {
    Bar = 0,
    #[default]
    Block = 1,
    Underline = 2,
    BlockHollow = 3,
}

/// Overscan row count above and below the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderOverscan {
    pub above: u16,
    pub below: u16,
}

/// Resolved terminal palette and default fg/bg/cursor colors (with DECSCNM applied).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderColors {
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Option<Rgb>,
    pub palette: Palette,
}

impl Default for RenderColors {
    fn default() -> Self {
        Self {
            background: Rgb::new(0, 0, 0),
            foreground: Rgb::new(0xFF, 0xFF, 0xFF),
            cursor: None,
            palette: DEFAULT_PALETTE,
        }
    }
}

/// Cursor coordinates inside the viewport (present only when cursor is visible in viewport).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderCursorViewport {
    pub x: u16,
    pub y: u16,
    pub wide_tail: bool,
}

/// Complete cursor snapshot captured by [`RenderState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderCursor {
    pub viewport: Option<RenderCursorViewport>,
    pub visual_style: RenderCursorStyle,
    pub visible: bool,
    pub blinking: bool,
    pub password_input: bool,
}

impl Default for RenderCursor {
    fn default() -> Self {
        Self {
            viewport: None,
            visual_style: RenderCursorStyle::Block,
            visible: true,
            blinking: false,
            password_input: false,
        }
    }
}

/// Captured data for a single viewport or overscan row.
#[derive(Debug, Clone)]
pub struct RenderRow {
    pub id: [u64; 2],
    pub raw: PackedRow,
    pub raws: Vec<PackedCell>,
    pub styles: Vec<Style>,
    pub graphemes: Vec<Vec<u32>>,
    pub selection: Option<(u16, u16)>,
    pub dirty: bool,
    has_graphemes: bool,
    raws_extent: usize,
    styled_extent: usize,
}

impl PartialEq for RenderRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.raw == other.raw
            && self.raws == other.raws
            && self.styles == other.styles
            && self.graphemes == other.graphemes
            && self.selection == other.selection
            && self.dirty == other.dirty
    }
}

impl Eq for RenderRow {}

impl RenderRow {
    /// Resolve the foreground RGB of cell `x`, if the cell has explicit foreground styling.
    pub fn cell_fg_rgb(&self, x: usize, palette: &Palette) -> Option<Rgb> {
        let cell = *self.raws.get(x)?;
        if cell.style_id() == 0 {
            return None;
        }
        match self.styles.get(x)?.fg {
            StyleColor::None => None,
            StyleColor::Palette(idx) => Some(palette[usize::from(idx)]),
            StyleColor::Rgb(r, g, b) => Some(Rgb::new(r, g, b)),
        }
    }

    /// Resolve the background RGB of cell `x`, from inline bg tag or cell style.
    pub fn cell_bg_rgb(&self, x: usize, palette: &Palette) -> Option<Rgb> {
        let cell = *self.raws.get(x)?;
        match cell.content_tag() {
            2 => Some(palette[usize::from(cell.bg_palette_index())]),
            3 => {
                let (r, g, b) = cell.bg_rgb_components();
                Some(Rgb::new(r, g, b))
            }
            _ => {
                if cell.style_id() == 0 {
                    return None;
                }
                match self.styles.get(x)?.bg {
                    StyleColor::None => None,
                    StyleColor::Palette(idx) => Some(palette[usize::from(idx)]),
                    StyleColor::Rgb(r, g, b) => Some(Rgb::new(r, g, b)),
                }
            }
        }
    }
}

/// Stateful incremental render snapshot for a [`Terminal`].
#[derive(Debug, Clone)]
pub struct RenderState {
    initialized: bool,
    last_term_addr: usize,
    cols: u16,
    rows: u16,
    reverse_colors: bool,
    colors: RenderColors,
    cursor: RenderCursor,
    dirty: RenderDirty,
    screen: ScreenId,
    screen_generation: u64,
    viewport_top_id: Option<[u64; 2]>,
    last_selection: Option<Selection>,
    overscan_request: RenderOverscan,
    overscan: RenderOverscan,
    row_data: Vec<RenderRow>,
    /// Tracks dirty rows for O(1) `clean()`: `-1` = none, `>= 0` = single row index, `-2` = many.
    dirty_single_row: i32,
}

impl Default for RenderState {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderState {
    pub fn new() -> Self {
        Self {
            initialized: false,
            last_term_addr: 0,
            cols: 0,
            rows: 0,
            reverse_colors: false,
            colors: RenderColors::default(),
            cursor: RenderCursor::default(),
            dirty: RenderDirty::False,
            screen: ScreenId::Primary,
            screen_generation: 0,
            viewport_top_id: None,
            last_selection: None,
            overscan_request: RenderOverscan::default(),
            overscan: RenderOverscan::default(),
            row_data: Vec::new(),
            dirty_single_row: -1,
        }
    }

    #[inline]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    #[inline]
    pub fn rows(&self) -> u16 {
        self.rows
    }

    #[inline]
    pub fn dirty(&self) -> RenderDirty {
        self.dirty
    }

    #[inline]
    pub fn set_dirty(&mut self, dirty: RenderDirty) {
        self.dirty = dirty;
    }

    #[inline]
    pub fn colors(&self) -> &RenderColors {
        &self.colors
    }

    #[inline]
    pub fn cursor(&self) -> RenderCursor {
        self.cursor
    }

    #[inline]
    pub fn overscan(&self) -> RenderOverscan {
        self.overscan
    }

    #[inline]
    pub fn overscan_request(&self) -> RenderOverscan {
        self.overscan_request
    }

    #[inline]
    pub fn set_overscan_request(&mut self, req: RenderOverscan) {
        self.overscan_request = req;
    }

    #[inline]
    pub fn row_data(&self) -> &[RenderRow] {
        &self.row_data
    }

    #[inline]
    pub fn row_data_mut(&mut self) -> &mut [RenderRow] {
        self.dirty_single_row = -2;
        for r in &mut self.row_data {
            r.raws_extent = r.raws.len();
            r.styled_extent = r.styles.len();
        }
        &mut self.row_data
    }

    #[inline]
    pub fn viewport_y_base(&self) -> i32 {
        -i32::from(self.overscan.above)
    }

    #[inline]
    fn record_dirty_row(&mut self, idx: usize) {
        let idx_i32 = idx as i32;
        if self.dirty_single_row == -1 || self.dirty_single_row == idx_i32 {
            self.dirty_single_row = idx_i32;
        } else {
            self.dirty_single_row = -2;
        }
    }

    /// Clear global and per-row dirty flags after rendering a frame.
    #[inline]
    pub fn clean(&mut self) {
        self.dirty = RenderDirty::False;
        match self.dirty_single_row {
            -1 => {}
            idx if idx >= 0 => {
                if let Some(r) = self.row_data.get_mut(idx as usize) {
                    r.dirty = false;
                }
                self.dirty_single_row = -1;
            }
            _ => {
                for r in &mut self.row_data {
                    r.dirty = false;
                }
                self.dirty_single_row = -1;
            }
        }
    }

    /// Perform a full update from `term` (equivalent to `begin_update` + `end_update`).
    pub fn update(&mut self, term: &mut Terminal) {
        self.begin_update(term);
        self.end_update();
    }

    /// Phase 1: capture terminal viewport, overscan rows, colors, cursor, and selection.
    pub fn begin_update(&mut self, term: &mut Terminal) {
        let term_addr = (term as *const Terminal) as usize;
        let cols = term.cols();
        let rows = term.rows();
        let total = term.total_rows();
        let vp_off = term.viewport_row_offset();
        let sb = term.scrollback_rows();

        // Colors (with DECSCNM reverse-video applied). Avoid copying/comparing the
        // 768-byte palette when terminal colors and DECSCNM have not changed.
        let reverse_colors = term.get_mode(Mode::ReverseColors);
        let raw_colors_dirty = !self.initialized
            || term.take_colors_dirty()
            || self.reverse_colors != reverse_colors
            || self.last_term_addr != term_addr;
        let colors_dirty = if raw_colors_dirty {
            let mut fg = term
                .colors()
                .foreground
                .get()
                .unwrap_or(Rgb::new(0xFF, 0xFF, 0xFF));
            let mut bg = term.colors().background.get().unwrap_or(Rgb::new(0, 0, 0));
            if reverse_colors {
                core::mem::swap(&mut fg, &mut bg);
            }
            let new_colors = RenderColors {
                background: bg,
                foreground: fg,
                cursor: term.colors().cursor.get(),
                palette: term.colors().palette.current,
            };
            let changed = !self.initialized || new_colors != self.colors || raw_colors_dirty;
            self.colors = new_colors;
            self.reverse_colors = reverse_colors;
            changed
        } else {
            false
        };

        // Cursor snapshot.
        let cursor_sy = sb + usize::from(term.cursor_y());
        let cursor_vp = if cursor_sy >= vp_off && cursor_sy < vp_off + usize::from(rows) {
            let cx = term.cursor_x();
            let cy = (cursor_sy - vp_off) as u16;
            let wide_tail = term
                .active_cell(cx, term.cursor_y())
                .is_some_and(|c| c.wide() == CellWide::SpacerTail);
            Some(RenderCursorViewport {
                x: cx,
                y: cy,
                wide_tail,
            })
        } else {
            None
        };
        let visual_style = match term.cursor_shape() {
            CursorStyle::BlinkingBar | CursorStyle::SteadyBar => RenderCursorStyle::Bar,
            CursorStyle::BlinkingUnderline | CursorStyle::SteadyUnderline => {
                RenderCursorStyle::Underline
            }
            CursorStyle::Default | CursorStyle::BlinkingBlock | CursorStyle::SteadyBlock => {
                RenderCursorStyle::Block
            }
        };
        let new_cursor = RenderCursor {
            viewport: cursor_vp,
            visual_style,
            visible: term.get_mode(Mode::CursorVisible),
            blinking: term.get_mode(Mode::CursorBlinking),
            password_input: false,
        };
        let cursor_changed = new_cursor != self.cursor;

        // Clamp overscan to available rows above and below the viewport.
        let actual_above = usize::from(self.overscan_request.above).min(vp_off) as u16;
        let avail_below = total.saturating_sub(vp_off + usize::from(rows));
        let actual_below = usize::from(self.overscan_request.below).min(avail_below) as u16;
        let new_overscan = RenderOverscan {
            above: actual_above,
            below: actual_below,
        };

        let start_sy = vp_off - usize::from(actual_above);
        let captured_len =
            usize::from(actual_above) + usize::from(rows) + usize::from(actual_below);
        let new_vp_top_id = term.row_id_at(vp_off);
        let active_screen = term.active_screen();
        let active_gen = term.active_screen_generation();
        let active_sel = term.selection();

        let full_redraw = !self.initialized
            || self.last_term_addr != term_addr
            || self.cols != cols
            || self.rows != rows
            || self.screen != active_screen
            || self.screen_generation != active_gen
            || self.overscan != new_overscan
            || self.viewport_top_id != new_vp_top_id
            || colors_dirty;

        // O(1) clean-frame fast path: nothing in the terminal changed since the previous capture.
        if !full_redraw
            && !term.has_dirty_active()
            && self.last_selection == active_sel
            && self.row_data.len() == captured_len
        {
            if cursor_changed {
                self.cursor = new_cursor;
                if self.dirty == RenderDirty::False {
                    self.dirty = RenderDirty::Partial;
                }
            }
            return;
        }

        let cols_usize = usize::from(cols);

        if self.row_data.len() > captured_len {
            self.row_data.truncate(captured_len);
        }
        while self.row_data.len() < captured_len {
            self.row_data.push(RenderRow {
                id: [0, 0],
                raw: PackedRow::default(),
                raws: Vec::new(),
                styles: Vec::new(),
                graphemes: Vec::new(),
                selection: None,
                dirty: true,
                has_graphemes: false,
                raws_extent: 0,
                styled_extent: 0,
            });
        }

        let mut any_row_dirty = false;

        // Fast incremental path: active viewport with no overscan and unchanged selection.
        // Only visit rows whose bit is set in `term.dirty_active_words()`.
        if !full_redraw
            && actual_above == 0
            && actual_below == 0
            && vp_off == sb
            && self.last_selection == active_sel
        {
            let words_len = term.dirty_active_words().len();
            if words_len == 1 {
                let mut w = term.dirty_active_words()[0];
                term.clear_dirty_active();
                while w != 0 {
                    let i = w.trailing_zeros() as usize;
                    w &= w - 1;
                    if i >= captured_len {
                        break;
                    }
                    let sy = start_sy + i;
                    let row_sel = active_sel.and_then(|s| s.row_bounds(cols, sy));
                    let dst = &mut self.row_data[i];
                    if Self::capture_row_into(term, sy, cols_usize, row_sel, dst, true) {
                        any_row_dirty = true;
                        self.record_dirty_row(i);
                    }
                }
                if (any_row_dirty || cursor_changed) && self.dirty == RenderDirty::False {
                    self.dirty = RenderDirty::Partial;
                }
                self.cursor = new_cursor;
                return;
            }
            let mut dirty_indices = [0u16; 64];
            let mut dirty_count = 0usize;
            let mut overflow = false;
            for widx in 0..words_len {
                let mut w = term.dirty_active_words()[widx];
                while w != 0 {
                    let tz = w.trailing_zeros() as usize;
                    w &= w - 1;
                    let y = widx * 64 + tz;
                    if y < captured_len {
                        if dirty_count < dirty_indices.len() {
                            dirty_indices[dirty_count] = y as u16;
                            dirty_count += 1;
                        } else {
                            overflow = true;
                            break;
                        }
                    }
                }
                if overflow {
                    break;
                }
            }

            if !overflow {
                term.clear_dirty_active();
                for &yi in &dirty_indices[..dirty_count] {
                    let i = usize::from(yi);
                    let sy = start_sy + i;
                    let row_sel = active_sel.and_then(|s| s.row_bounds(cols, sy));
                    let dst = &mut self.row_data[i];
                    if Self::capture_row_into(term, sy, cols_usize, row_sel, dst, true) {
                        any_row_dirty = true;
                        self.record_dirty_row(i);
                    }
                }
                if (any_row_dirty || cursor_changed) && self.dirty == RenderDirty::False {
                    self.dirty = RenderDirty::Partial;
                }
                self.cursor = new_cursor;
                return;
            }
        }

        term.clear_dirty_active();

        for i in 0..captured_len {
            let sy = start_sy + i;
            let row_sel = active_sel.and_then(|s| s.row_bounds(cols, sy));
            let dst = &mut self.row_data[i];
            if Self::capture_row_into(term, sy, cols_usize, row_sel, dst, full_redraw) {
                any_row_dirty = true;
                self.record_dirty_row(i);
            }
        }

        if full_redraw {
            self.dirty = RenderDirty::Full;
        } else if (any_row_dirty || cursor_changed) && self.dirty == RenderDirty::False {
            self.dirty = RenderDirty::Partial;
        }

        self.initialized = true;
        self.last_term_addr = term_addr;
        self.cols = cols;
        self.rows = rows;
        self.cursor = new_cursor;
        self.screen = active_screen;
        self.screen_generation = active_gen;
        self.viewport_top_id = new_vp_top_id;
        self.last_selection = active_sel;
        self.overscan = new_overscan;
    }

    #[inline]
    fn capture_row_into(
        term: &mut Terminal,
        sy: usize,
        cols_usize: usize,
        row_sel: Option<(u16, u16)>,
        dst: &mut RenderRow,
        force: bool,
    ) -> bool {
        let (id, mut raw_row) = if let Some((page, ly)) = term.resolve_screen_page_mut(sy) {
            let prow = page.row(ly).unwrap_or_default();
            let slot = page.row_slot(ly) as u64;
            let rid = [page.serial(), slot + 1];
            let dirty_bit = prow.dirty();
            let mut clean_prow = prow;
            clean_prow.set_dirty(false);
            if !force
                && !dirty_bit
                && dst.id == rid
                && dst.raw.raw() == clean_prow.raw()
                && dst.selection == row_sel
                && dst.raws.len() == cols_usize
            {
                return dst.dirty;
            }
            if dirty_bit && let Some(rm) = page.row_mut(ly) {
                rm.set_dirty(false);
            }

            let src_cells = page.row_cells(ly);
            let limit = usize::from(page.row_dirty_cols(ly)).min(src_cells.len());
            if dst.raws.len() == src_cells.len() {
                if limit > 0 {
                    dst.raws[..limit].copy_from_slice(&src_cells[..limit]);
                }
                if dst.raws_extent > limit {
                    dst.raws[limit..dst.raws_extent].fill(PackedCell::EMPTY);
                }
                dst.raws_extent = limit;
            } else {
                dst.raws.clear();
                dst.raws.extend_from_slice(src_cells);
                dst.raws_extent = limit;
            }

            if clean_prow.styled() {
                if dst.styles.len() != cols_usize {
                    dst.styles.clear();
                    dst.styles.resize(cols_usize, Style::default());
                    dst.styled_extent = 0;
                }
                let prev_styled = dst.styled_extent.min(cols_usize);
                let mut new_styled = 0usize;
                let mut last_sid = 0u16;
                let mut last_style = Style::default();
                for (x, (dst_s, &cell)) in dst.styles[..limit]
                    .iter_mut()
                    .zip(src_cells[..limit].iter())
                    .enumerate()
                {
                    let sid = cell.style_id();
                    if sid != 0 {
                        if sid != last_sid {
                            last_sid = sid;
                            last_style = page.style(sid);
                        }
                        *dst_s = last_style;
                        new_styled = x + 1;
                    } else if x < prev_styled {
                        *dst_s = Style::default();
                    }
                }
                if prev_styled > limit {
                    dst.styles[limit..prev_styled].fill(Style::default());
                }
                dst.styled_extent = new_styled;
            } else if dst.styles.len() != cols_usize {
                dst.styles.clear();
                dst.styles.resize(cols_usize, Style::default());
                dst.styled_extent = 0;
            } else if dst.styled_extent > 0 {
                let end = dst.styled_extent.min(cols_usize);
                dst.styles[..end].fill(Style::default());
                dst.styled_extent = 0;
            }

            if dst.graphemes.len() != cols_usize {
                dst.graphemes.resize_with(cols_usize, Vec::new);
            }
            if clean_prow.grapheme() {
                let mut any_g = false;
                for (x, (&cell, gbuf)) in src_cells.iter().zip(dst.graphemes.iter_mut()).enumerate()
                {
                    gbuf.clear();
                    if cell.has_grapheme()
                        && let Some(suffix) = page.cell_graphemes(x as u16, ly)
                    {
                        gbuf.extend_from_slice(suffix);
                        any_g = true;
                    }
                }
                dst.has_graphemes = any_g;
            } else if dst.has_graphemes {
                for gbuf in &mut dst.graphemes {
                    if !gbuf.is_empty() {
                        gbuf.clear();
                    }
                }
                dst.has_graphemes = false;
            }

            (rid, clean_prow)
        } else {
            let rid = [1, (sy as u64) + 1];
            dst.raws.clear();
            dst.raws.resize(cols_usize, PackedCell::EMPTY);
            dst.raws_extent = 0;
            if dst.styles.len() != cols_usize {
                dst.styles.clear();
                dst.styles.resize(cols_usize, Style::default());
            } else if dst.styled_extent > 0 {
                let end = dst.styled_extent.min(cols_usize);
                dst.styles[..end].fill(Style::default());
            }
            dst.styled_extent = 0;
            dst.graphemes.resize_with(cols_usize, Vec::new);
            if dst.has_graphemes {
                for gbuf in &mut dst.graphemes {
                    if !gbuf.is_empty() {
                        gbuf.clear();
                    }
                }
                dst.has_graphemes = false;
            }
            (rid, PackedRow::default())
        };

        raw_row.set_dirty(false);
        dst.id = id;
        dst.raw = raw_row;
        dst.selection = row_sel;
        dst.dirty = true;
        true
    }

    /// Phase 2: finalize deferred render-state work without accessing the terminal.
    #[inline]
    pub fn end_update(&mut self) {}
}
