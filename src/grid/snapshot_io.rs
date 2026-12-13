//! Terminal snapshot extraction and incremental history restoration hooks for `crate::snapshot`.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, VecDeque};

use crate::action::{CursorStyle, ProtectedMode};
use crate::charsets::CharsetState;
use crate::modes::ModeState;
use crate::tabstops::Tabstops;

use super::Terminal;
use super::page::{HyperlinkEntry, PAGE_ROWS, PackedCell, Page, Style};
use super::types::{
    Config, InactiveScreen, KittyKeyboardStack, MouseEventMode, MouseFormat, MouseShape,
    SavedCursor, ScreenId, ScrollingRegion, TerminalColors, ViewportState,
};

// ---------------------------------------------------------------------------
// Snapshot extraction & restoration hooks (used by `crate::snapshot`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(crate) struct CellSnapshot {
    pub cell: PackedCell,
    pub style: Style,
    pub graphemes: Vec<u32>,
    pub hyperlink: Option<HyperlinkEntry>,
}

#[derive(Debug, Clone)]
pub(crate) struct RowSnapshot {
    pub wrap: bool,
    pub wrap_continuation: bool,
    pub semantic_prompt: u8,
    pub cells: Vec<CellSnapshot>,
}

#[derive(Debug, Clone)]
pub(crate) struct SavedCursorSnapshot {
    pub x: u16,
    pub y: u16,
    pub style: Style,
    pub protected: bool,
    pub pending_wrap: bool,
    pub origin: bool,
    pub charset: [u8; 7],
}

#[derive(Debug, Clone)]
pub(crate) struct ScreenReadySnapshot {
    pub cursor_x: u16,
    pub cursor_y: u16,
    pub pending_wrap: bool,
    pub cursor_style: Style,
    pub cursor_protected: bool,
    pub cursor_semantic_content: u8,
    pub cursor_semantic_clear_eol: bool,
    pub semantic_prompt_seen: bool,
    pub protected_mode: u8,
    pub charset: [u8; 7],
    pub saved_cursor: Option<SavedCursorSnapshot>,
    pub active_hyperlink: Option<HyperlinkEntry>,
    pub kitty_keyboard_flags: [u8; 8],
    pub kitty_keyboard_idx: u8,
    pub active_rows: Vec<RowSnapshot>,
    pub history_rows_total: u64,
    pub history_pages_count: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct HistoryPageSnapshot {
    pub screen: ScreenId,
    pub cols: u16,
    pub rows: Vec<RowSnapshot>,
}

#[derive(Debug, Clone)]
pub(crate) struct ReadySnapshot {
    pub cols: u16,
    pub rows: u16,
    pub width_px: u32,
    pub height_px: u32,
    pub scrollback_max_bytes: Option<u64>,
    pub scrollback_max_lines: Option<u64>,
    pub resize_pull_scrollback: bool,
    pub active_screen: ScreenId,
    pub cursor_shape: u8,
    pub default_cursor_shape: u8,
    pub default_cursor_blink: bool,
    pub cursor_shape_explicit: bool,
    pub scrolling_region: ScrollingRegion,
    pub tabstops: Vec<u16>,
    pub modes_raw: [u64; 3],
    pub colors: TerminalColors,
    pub title: String,
    pub pwd: String,
    pub modify_other_keys_2: bool,
    pub mouse_event: u8,
    pub mouse_format: u8,
    pub mouse_shape: u8,
    pub continuation: Vec<u8>,
    pub primary: ScreenReadySnapshot,
    pub alternate: Option<ScreenReadySnapshot>,
}

#[derive(Debug, Clone)]
pub(crate) struct FullSnapshot {
    pub ready: ReadySnapshot,
    pub history_pages: Vec<HistoryPageSnapshot>,
}

fn cursor_style_to_u8(s: CursorStyle) -> u8 {
    match s {
        CursorStyle::Default => 0,
        CursorStyle::BlinkingBlock => 1,
        CursorStyle::SteadyBlock => 2,
        CursorStyle::BlinkingUnderline => 3,
        CursorStyle::SteadyUnderline => 4,
        CursorStyle::BlinkingBar => 5,
        CursorStyle::SteadyBar => 6,
    }
}

fn cursor_style_from_u8(v: u8) -> CursorStyle {
    match v {
        1 => CursorStyle::BlinkingBlock,
        2 => CursorStyle::SteadyBlock,
        3 => CursorStyle::BlinkingUnderline,
        4 => CursorStyle::SteadyUnderline,
        5 => CursorStyle::BlinkingBar,
        6 => CursorStyle::SteadyBar,
        _ => CursorStyle::Default,
    }
}

fn protected_mode_to_u8(m: ProtectedMode) -> u8 {
    match m {
        ProtectedMode::Off => 0,
        ProtectedMode::Iso => 1,
        ProtectedMode::Dec => 2,
    }
}

fn protected_mode_from_u8(v: u8) -> ProtectedMode {
    match v {
        1 => ProtectedMode::Iso,
        2 => ProtectedMode::Dec,
        _ => ProtectedMode::Off,
    }
}

fn mouse_event_to_u8(m: MouseEventMode) -> u8 {
    match m {
        MouseEventMode::None => 0,
        MouseEventMode::X10 => 1,
        MouseEventMode::Normal => 2,
        MouseEventMode::Button => 3,
        MouseEventMode::Any => 4,
    }
}

fn mouse_event_from_u8(v: u8) -> MouseEventMode {
    match v {
        1 => MouseEventMode::X10,
        2 => MouseEventMode::Normal,
        3 => MouseEventMode::Button,
        4 => MouseEventMode::Any,
        _ => MouseEventMode::None,
    }
}

fn mouse_format_to_u8(m: MouseFormat) -> u8 {
    match m {
        MouseFormat::X10 => 0,
        MouseFormat::Utf8 => 1,
        MouseFormat::Sgr => 2,
        MouseFormat::Urxvt => 3,
        MouseFormat::SgrPixels => 4,
    }
}

fn mouse_format_from_u8(v: u8) -> MouseFormat {
    match v {
        1 => MouseFormat::Utf8,
        2 => MouseFormat::Sgr,
        3 => MouseFormat::Urxvt,
        4 => MouseFormat::SgrPixels,
        _ => MouseFormat::X10,
    }
}

fn extract_rows_from_pages(pages: &VecDeque<Box<Page>>, cols: u16) -> Vec<RowSnapshot> {
    let mut out = Vec::new();
    for page in pages {
        for ly in 0..page.rows_len() {
            let row = page.row(ly).expect("row");
            let mut cells = Vec::with_capacity(usize::from(cols));
            for x in 0..cols {
                let c = page.cell(x, ly).unwrap_or(PackedCell::EMPTY);
                let sid = c.style_id();
                let style = if sid != 0 {
                    page.style(sid)
                } else {
                    Style::default()
                };
                // Canonicalize cell raw bits by zeroing page-local style_id (re-interned on decode).
                let canon_cell = PackedCell(c.0 & !(0xFFFFu64 << 26));
                let graphemes = if c.has_grapheme() {
                    page.cell_graphemes(x, ly)
                        .map(|s| s.to_vec())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let hyperlink = if c.has_hyperlink() {
                    page.cell_hyperlink(x, ly).cloned()
                } else {
                    None
                };
                cells.push(CellSnapshot {
                    cell: canon_cell,
                    style,
                    graphemes,
                    hyperlink,
                });
            }
            out.push(RowSnapshot {
                wrap: row.wrap(),
                wrap_continuation: row.wrap_continuation(),
                semantic_prompt: row.semantic_prompt(),
                cells,
            });
        }
    }
    out
}

fn populate_page_from_rows(page: &mut Page, rows: Vec<RowSnapshot>) {
    for r in rows {
        let ly = page.push_blank_row();
        let mut any_styled = false;
        let mut any_grapheme = false;
        let mut any_hyperlink = false;
        for (x, item) in r.cells.into_iter().enumerate() {
            let xu = x as u16;
            let mut cell = item.cell;
            if !item.style.is_default() {
                let sid = page.intern_style(item.style);
                cell.0 = (cell.0 & !(0xFFFFu64 << 26)) | ((sid as u64) << 26);
                any_styled = true;
            } else {
                cell.0 &= !(0xFFFFu64 << 26);
            }
            if cell.content_tag() >= 2 {
                any_styled = true;
            }
            cell.set_grapheme(!item.graphemes.is_empty());
            cell.set_hyperlink(item.hyperlink.is_some());
            if xu < page.cols() {
                page.row_cells_mut(ly)[x] = cell;
                if !item.graphemes.is_empty() {
                    let row_start = page.row(ly).expect("row").cell_start();
                    page.graphemes.insert(row_start + x, item.graphemes);
                    any_grapheme = true;
                }
                if let Some(link) = item.hyperlink {
                    let lid = page.intern_hyperlink(link.id.as_deref(), &link.uri);
                    if lid != 0 {
                        page.set_cell_hyperlink(xu, ly, lid);
                        any_hyperlink = true;
                    } else {
                        page.row_cells_mut(ly)[x].set_hyperlink(false);
                    }
                }
            }
        }
        let prow = page.row_mut(ly).expect("row");
        prow.set_wrap(r.wrap);
        prow.set_wrap_continuation(r.wrap_continuation);
        prow.set_semantic_prompt(r.semantic_prompt);
        prow.set_styled(any_styled);
        prow.set_grapheme(any_grapheme);
        prow.set_hyperlink(any_hyperlink);
    }
}

impl Terminal {
    /// Extract a complete deterministic snapshot of this terminal.
    /// Returns `None` if the terminal is mid-sequence without valid continuation tracking.
    pub(crate) fn extract_snapshot(&self) -> Option<FullSnapshot> {
        let continuation = if self.is_vt_ground() {
            Vec::new()
        } else {
            self.continuation_bytes()?
        };

        let cols = self.cols;
        let active_row_count = usize::from(self.rows);

        let build_screen = |screen: ScreenId,
                            pages: &VecDeque<Box<Page>>,
                            cursor_x: u16,
                            cursor_y: u16,
                            pending_wrap: bool,
                            cursor_style: Style,
                            cursor_protected: bool,
                            cursor_semantic_content: u8,
                            cursor_semantic_clear_eol: bool,
                            semantic_prompt_seen: bool,
                            protected_mode: ProtectedMode,
                            charset: CharsetState,
                            saved_cursor: Option<&SavedCursor>,
                            active_hyperlink: Option<&HyperlinkEntry>,
                            kitty_keyboard: KittyKeyboardStack|
         -> (ScreenReadySnapshot, Vec<HistoryPageSnapshot>) {
            let mut all_rows = extract_rows_from_pages(pages, cols);
            let split = all_rows.len().saturating_sub(active_row_count);
            let active_rows = all_rows.split_off(split);
            let history_rows = all_rows;
            let history_rows_total = history_rows.len() as u64;

            // Chunk history rows into pages, ordered newest-to-oldest for incremental prepending.
            let chunk_size = usize::from(PAGE_ROWS).max(1);
            let mut history_pages = Vec::new();
            let mut end = history_rows.len();
            let mut remaining_rows = history_rows;
            while end > 0 {
                let start = end.saturating_sub(chunk_size);
                let chunk = remaining_rows.split_off(start);
                history_pages.push(HistoryPageSnapshot {
                    screen,
                    cols,
                    rows: chunk,
                });
                end = start;
            }

            let ready = ScreenReadySnapshot {
                cursor_x,
                cursor_y,
                pending_wrap,
                cursor_style,
                cursor_protected,
                cursor_semantic_content,
                cursor_semantic_clear_eol,
                semantic_prompt_seen,
                protected_mode: protected_mode_to_u8(protected_mode),
                charset: charset.to_raw(),
                saved_cursor: saved_cursor.map(|s| SavedCursorSnapshot {
                    x: s.x,
                    y: s.y,
                    style: s.style,
                    protected: s.protected,
                    pending_wrap: s.pending_wrap,
                    origin: s.origin,
                    charset: s.charset.to_raw(),
                }),
                active_hyperlink: active_hyperlink.cloned(),
                kitty_keyboard_flags: kitty_keyboard.flags,
                kitty_keyboard_idx: kitty_keyboard.idx,
                active_rows,
                history_rows_total,
                history_pages_count: history_pages.len() as u32,
            };
            (ready, history_pages)
        };

        let active_tuple = build_screen(
            self.active_screen,
            &self.pages,
            self.cursor_x,
            self.cursor_y,
            self.pending_wrap,
            self.cursor_style,
            self.cursor_protected,
            self.cursor_semantic_content,
            self.cursor_semantic_clear_eol,
            self.semantic_prompt_seen,
            self.protected_mode,
            self.charset,
            self.saved_cursor.as_ref(),
            self.active_hyperlink.as_ref(),
            self.kitty_keyboard,
        );

        let inactive_tuple = self.inactive_screen.as_deref().map(|other| {
            let other_id = match self.active_screen {
                ScreenId::Primary => ScreenId::Alternate,
                ScreenId::Alternate => ScreenId::Primary,
            };
            build_screen(
                other_id,
                &other.pages,
                other.cursor_x,
                other.cursor_y,
                other.pending_wrap,
                other.cursor_style,
                other.cursor_protected,
                other.cursor_semantic_content,
                other.cursor_semantic_clear_eol,
                other.semantic_prompt_seen,
                other.protected_mode,
                other.charset,
                other.saved_cursor.as_ref(),
                other.active_hyperlink.as_ref(),
                other.kitty_keyboard,
            )
        });

        let (primary, alternate, mut history_pages) = match self.active_screen {
            ScreenId::Primary => {
                let (p_ready, mut p_hist) = active_tuple;
                let alt = match inactive_tuple {
                    Some((a_ready, a_hist)) => {
                        p_hist.extend(a_hist);
                        Some(a_ready)
                    }
                    None => None,
                };
                (p_ready, alt, p_hist)
            }
            ScreenId::Alternate => {
                let (a_ready, a_hist) = active_tuple;
                let (p_ready, mut p_hist) = inactive_tuple?;
                p_hist.extend(a_hist);
                (p_ready, Some(a_ready), p_hist)
            }
        };

        // Ensure deterministic history page ordering: primary newest-to-oldest, then alternate.
        let _ = &mut history_pages;

        let mut tabstops = Vec::new();
        for col in 0..usize::from(self.cols) {
            if self.tabstops.get(col) {
                tabstops.push(col as u16);
            }
        }

        Some(FullSnapshot {
            ready: ReadySnapshot {
                cols: self.cols,
                rows: self.rows,
                width_px: self.width_px,
                height_px: self.height_px,
                scrollback_max_bytes: self.scrollback_max_bytes.map(|v| v as u64),
                scrollback_max_lines: self.scrollback_max_lines.map(|v| v as u64),
                resize_pull_scrollback: self.resize_pull_scrollback,
                active_screen: self.active_screen,
                cursor_shape: cursor_style_to_u8(self.cursor_shape),
                default_cursor_shape: cursor_style_to_u8(self.default_cursor_shape),
                default_cursor_blink: self.default_cursor_blink,
                cursor_shape_explicit: self.cursor_shape_explicit,
                scrolling_region: self.scrolling_region,
                tabstops,
                modes_raw: self.modes.to_raw(),
                colors: self.colors.clone(),
                title: self.title.clone(),
                pwd: self.pwd.clone(),
                modify_other_keys_2: self.modify_other_keys_2,
                mouse_event: mouse_event_to_u8(self.mouse_event),
                mouse_format: mouse_format_to_u8(self.mouse_format),
                mouse_shape: self.mouse_shape as u8,
                continuation,
                primary,
                alternate,
            },
            history_pages,
        })
    }

    /// Construct a live renderable terminal from the READY prefix of a snapshot.
    pub(crate) fn from_ready_snapshot(
        ready: ReadySnapshot,
        retain_continuation: bool,
        max_continuation_bytes: usize,
    ) -> Self {
        let cols = ready.cols.max(1);
        let rows = ready.rows.max(1);
        let mut term = Terminal::new(Config::new(cols, rows));
        term.width_px = ready.width_px;
        term.height_px = ready.height_px;
        term.scrollback_max_bytes = ready.scrollback_max_bytes.map(|v| v as usize);
        term.scrollback_max_lines = ready.scrollback_max_lines.map(|v| v as usize);
        term.resize_pull_scrollback = ready.resize_pull_scrollback;
        term.active_screen = ready.active_screen;
        term.cursor_shape = cursor_style_from_u8(ready.cursor_shape);
        term.default_cursor_shape = cursor_style_from_u8(ready.default_cursor_shape);
        term.default_cursor_blink = ready.default_cursor_blink;
        term.cursor_shape_explicit = ready.cursor_shape_explicit;
        term.scrolling_region = ready.scrolling_region;
        term.tabstops = Tabstops::new(usize::from(cols), 0);
        for col in ready.tabstops {
            term.tabstops.set(usize::from(col));
        }
        term.modes = ModeState::from_raw(ready.modes_raw);
        term.colors = ready.colors;
        term.title = ready.title;
        term.pwd = ready.pwd;
        term.modify_other_keys_2 = ready.modify_other_keys_2;
        term.mouse_event = mouse_event_from_u8(ready.mouse_event);
        term.mouse_format = mouse_format_from_u8(ready.mouse_format);
        term.mouse_shape = MouseShape::from_u8(ready.mouse_shape);

        let build_pages =
            |term: &mut Terminal, active_rows: Vec<RowSnapshot>| -> (VecDeque<Box<Page>>, usize) {
                let cap = PAGE_ROWS.max(rows).max(active_rows.len() as u16);
                let serial = term.alloc_page_serial();
                let mut page = Page::with_serial(cols, cap, serial);
                let n = active_rows.len();
                populate_page_from_rows(&mut page, active_rows);
                let mut pages = VecDeque::new();
                pages.push_back(page);
                (pages, n)
            };

        let apply_active = |term: &mut Terminal, s: ScreenReadySnapshot| {
            let (pages, total_rows) = build_pages(term, s.active_rows);
            term.pages = pages;
            term.total_rows = total_rows;
            term.cursor_x = s.cursor_x.min(cols - 1);
            term.cursor_y = s.cursor_y.min(rows - 1);
            term.pending_wrap = s.pending_wrap;
            term.cursor_style = s.cursor_style;
            term.cursor_protected = s.cursor_protected;
            term.cursor_semantic_content = s.cursor_semantic_content;
            term.cursor_semantic_clear_eol = s.cursor_semantic_clear_eol;
            term.semantic_prompt_seen = s.semantic_prompt_seen;
            term.protected_mode = protected_mode_from_u8(s.protected_mode);
            term.charset = CharsetState::from_raw(s.charset);
            term.saved_cursor = s.saved_cursor.map(|sc| SavedCursor {
                x: sc.x,
                y: sc.y,
                style: sc.style,
                protected: sc.protected,
                pending_wrap: sc.pending_wrap,
                origin: sc.origin,
                charset: CharsetState::from_raw(sc.charset),
            });
            term.active_hyperlink = s.active_hyperlink;
            term.kitty_keyboard = KittyKeyboardStack {
                flags: s.kitty_keyboard_flags,
                idx: s.kitty_keyboard_idx,
            };
        };

        let make_inactive = |term: &mut Terminal, s: ScreenReadySnapshot| -> Box<InactiveScreen> {
            let (pages, total_rows) = build_pages(term, s.active_rows);
            let dirty_words = usize::from(rows).div_ceil(64);
            Box::new(InactiveScreen {
                pages,
                total_rows,
                viewport: ViewportState::Active,
                cursor_x: s.cursor_x.min(cols - 1),
                cursor_y: s.cursor_y.min(rows - 1),
                pending_wrap: s.pending_wrap,
                cursor_style: s.cursor_style,
                cursor_protected: s.cursor_protected,
                cursor_semantic_content: s.cursor_semantic_content,
                cursor_semantic_clear_eol: s.cursor_semantic_clear_eol,
                semantic_prompt_seen: s.semantic_prompt_seen,
                protected_mode: protected_mode_from_u8(s.protected_mode),
                charset: CharsetState::from_raw(s.charset),
                saved_cursor: s.saved_cursor.map(|sc| SavedCursor {
                    x: sc.x,
                    y: sc.y,
                    style: sc.style,
                    protected: sc.protected,
                    pending_wrap: sc.pending_wrap,
                    origin: sc.origin,
                    charset: CharsetState::from_raw(sc.charset),
                }),
                active_hyperlink: s.active_hyperlink,
                kitty_keyboard: KittyKeyboardStack {
                    flags: s.kitty_keyboard_flags,
                    idx: s.kitty_keyboard_idx,
                },
                tracked_pins: HashMap::new(),
                selection: None,
                dirty_rows: vec![0; dirty_words],
            })
        };

        match ready.active_screen {
            ScreenId::Primary => {
                apply_active(&mut term, ready.primary);
                term.inactive_screen = ready.alternate.map(|a| make_inactive(&mut term, a));
            }
            ScreenId::Alternate => {
                if let Some(alt) = ready.alternate {
                    apply_active(&mut term, alt);
                    term.inactive_screen = Some(make_inactive(&mut term, ready.primary));
                } else {
                    apply_active(&mut term, ready.primary);
                    term.active_screen = ScreenId::Primary;
                }
            }
        }

        // Configure continuation retention and replay the validated continuation suffix.
        if retain_continuation && max_continuation_bytes > 0 {
            term.set_continuation_max_bytes(max_continuation_bytes);
        }
        if !ready.continuation.is_empty() {
            term.feed(&ready.continuation);
        }

        term
    }

    /// Prepend a decoded history page to `screen`. If the terminal has since been
    /// resized to a different column count, drops the page cleanly and returns `0`.
    pub(crate) fn prepend_snapshot_history_page(
        &mut self,
        screen: ScreenId,
        cols: u16,
        rows: Vec<RowSnapshot>,
    ) -> usize {
        if self.cols != cols || rows.is_empty() {
            return 0;
        }
        let count = rows.len();
        let cap = PAGE_ROWS.max(count as u16);
        let serial = self.alloc_page_serial();
        let mut page = Page::with_serial(cols, cap, serial);
        populate_page_from_rows(&mut page, rows);

        if screen == self.active_screen {
            self.pages.push_front(page);
            self.total_rows += count;
            if let ViewportState::Row(ref mut r) = self.viewport {
                *r += count;
            }
            for entry in self.tracked_pins.values_mut() {
                if let Some(ref mut sy) = entry.screen_y {
                    *sy += count;
                }
            }
        } else if let Some(other) = self.inactive_screen.as_deref_mut() {
            other.pages.push_front(page);
            other.total_rows += count;
            if let ViewportState::Row(ref mut r) = other.viewport {
                *r += count;
            }
            for entry in other.tracked_pins.values_mut() {
                if let Some(ref mut sy) = entry.screen_y {
                    *sy += count;
                }
            }
        } else {
            return 0;
        }
        count
    }
}
