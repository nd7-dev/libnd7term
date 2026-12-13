//! Incremental viewport + overscan render-state snapshot.
//!
//! Translated from Ghostty's `src/terminal/render.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{CursorStyle, Mode};
use crate::color::{DEFAULT_PALETTE, Palette, Rgb};
use crate::grid::{CellWide, PackedCell, PackedRow, ScreenId, Style, StyleColor, Terminal};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRow {
    pub id: [u64; 2],
    pub raw: PackedRow,
    pub raws: Vec<PackedCell>,
    pub styles: Vec<Style>,
    pub graphemes: Vec<Vec<u32>>,
    pub selection: Option<(u16, u16)>,
    pub dirty: bool,
}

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
    cols: u16,
    rows: u16,
    colors: RenderColors,
    cursor: RenderCursor,
    dirty: RenderDirty,
    screen: ScreenId,
    screen_generation: u64,
    viewport_top_id: Option<[u64; 2]>,
    overscan_request: RenderOverscan,
    overscan: RenderOverscan,
    row_data: Vec<RenderRow>,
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
            cols: 0,
            rows: 0,
            colors: RenderColors::default(),
            cursor: RenderCursor::default(),
            dirty: RenderDirty::False,
            screen: ScreenId::Primary,
            screen_generation: 0,
            viewport_top_id: None,
            overscan_request: RenderOverscan::default(),
            overscan: RenderOverscan::default(),
            row_data: Vec::new(),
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
        &mut self.row_data
    }

    #[inline]
    pub fn viewport_y_base(&self) -> i32 {
        -i32::from(self.overscan.above)
    }

    /// Clear global and per-row dirty flags after rendering a frame.
    pub fn clean(&mut self) {
        self.dirty = RenderDirty::False;
        for r in &mut self.row_data {
            r.dirty = false;
        }
    }

    /// Perform a full update from `term` (equivalent to `begin_update` + `end_update`).
    pub fn update(&mut self, term: &mut Terminal) {
        self.begin_update(term);
        self.end_update();
    }

    /// Phase 1: capture terminal viewport, overscan rows, colors, cursor, and selection.
    pub fn begin_update(&mut self, term: &mut Terminal) {
        let cols = term.cols();
        let rows = term.rows();
        let total = term.total_rows();
        let vp_off = term.viewport_row_offset();
        let sb = term.scrollback_rows();

        // Colors (with DECSCNM reverse-video applied).
        let mut fg = term
            .colors()
            .foreground
            .get()
            .unwrap_or(Rgb::new(0xFF, 0xFF, 0xFF));
        let mut bg = term.colors().background.get().unwrap_or(Rgb::new(0, 0, 0));
        if term.get_mode(Mode::ReverseColors) {
            core::mem::swap(&mut fg, &mut bg);
        }
        let new_colors = RenderColors {
            background: bg,
            foreground: fg,
            cursor: term.colors().cursor.get(),
            palette: term.colors().palette.current,
        };
        let colors_dirty = term.take_colors_dirty() || new_colors != self.colors;

        // Cursor snapshot.
        let cursor_sy = sb + usize::from(term.cursor_y());
        let cursor_vp = if cursor_sy >= vp_off && cursor_sy < vp_off + usize::from(rows) {
            let cx = term.cursor_x();
            let cy = (cursor_sy - vp_off) as u16;
            let wide_tail = term
                .screen_cell(cursor_sy, cx)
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

        let full_redraw = !self.initialized
            || self.cols != cols
            || self.rows != rows
            || self.screen != term.active_screen()
            || self.screen_generation != term.active_screen_generation()
            || self.overscan != new_overscan
            || self.viewport_top_id != new_vp_top_id
            || colors_dirty;

        let active_sel = term.selection();
        let _ = term.take_dirty();

        let mut new_rows = Vec::with_capacity(captured_len);
        let mut any_row_dirty = false;

        for i in 0..captured_len {
            let sy = start_sy + i;
            let id = term.row_id_at(sy).unwrap_or([1, (sy as u64) + 1]);
            let mut raw_row = term.screen_row(sy).unwrap_or_default();
            let term_row_dirty = raw_row.dirty();
            raw_row.set_dirty(false);
            let row_sel = active_sel.and_then(|s| s.row_bounds(cols, sy));

            let mut raws = Vec::with_capacity(usize::from(cols));
            let mut styles = Vec::with_capacity(usize::from(cols));
            let mut graphemes = Vec::with_capacity(usize::from(cols));

            for x in 0..cols {
                let cell = term.screen_cell(sy, x).unwrap_or(PackedCell::EMPTY);
                let style = if cell.style_id() != 0 {
                    term.screen_cell_style(sy, x).unwrap_or_default()
                } else {
                    Style::default()
                };
                let graph = if cell.has_grapheme() {
                    term.screen_cell_graphemes(sy, x)
                        .map(|s| s.to_vec())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                raws.push(cell);
                styles.push(style);
                graphemes.push(graph);
            }

            term.clear_screen_row_dirty(sy);

            let row_dirty = if full_redraw {
                true
            } else if let Some(prev) = self.row_data.get(i) {
                prev.dirty
                    || term_row_dirty
                    || prev.id != id
                    || prev.raw.raw() != raw_row.raw()
                    || prev.selection != row_sel
                    || prev.raws != raws
                    || prev.styles != styles
                    || prev.graphemes != graphemes
            } else {
                true
            };

            if row_dirty {
                any_row_dirty = true;
            }

            new_rows.push(RenderRow {
                id,
                raw: raw_row,
                raws,
                styles,
                graphemes,
                selection: row_sel,
                dirty: row_dirty,
            });
        }

        if full_redraw {
            self.dirty = RenderDirty::Full;
        } else if (any_row_dirty || cursor_changed) && self.dirty == RenderDirty::False {
            self.dirty = RenderDirty::Partial;
        }

        self.initialized = true;
        self.cols = cols;
        self.rows = rows;
        self.colors = new_colors;
        self.cursor = new_cursor;
        self.screen = term.active_screen();
        self.screen_generation = term.active_screen_generation();
        self.viewport_top_id = new_vp_top_id;
        self.overscan = new_overscan;
        self.row_data = new_rows;
    }

    /// Phase 2: finalize deferred render-state work without accessing the terminal.
    #[inline]
    pub fn end_update(&mut self) {}
}
