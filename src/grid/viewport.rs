//! Viewport navigation, scrollbar geometry, screen/active cell lookups,
//! tracked pins, and selection state.
//!
//! Modelled on Ghostty `src/terminal/{PageList,Screen}.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::VecDeque;

use crate::selection::{ScreenPoint, Selection, TrackedSelection};

use super::Terminal;
use super::page::{HyperlinkEntry, PackedCell, PackedRow, Page, Style};
use super::reflow::{TrackedPin, TrackedPinEntry};
use super::types::{ScreenId, ScrollViewport, Scrollbar, ViewportState};

impl Terminal {
    /// Locate `(page_index, page_local_y)` for a screen-absolute row
    /// (`0` = oldest scrollback row, `total_rows - 1` = bottom active row).
    #[inline]
    pub(super) fn locate_screen_row(&self, screen_y: usize) -> Option<(usize, u16)> {
        if screen_y >= self.total_rows {
            return None;
        }
        // O(1) fast path: active rows usually live in the tail page.
        let mut rem_from_end = self.total_rows - 1 - screen_y;
        let last_idx = self.pages.len().checked_sub(1)?;
        let last_len = usize::from(self.pages[last_idx].rows_len());
        if rem_from_end < last_len {
            return Some((last_idx, (last_len - 1 - rem_from_end) as u16));
        }
        rem_from_end -= last_len;
        for idx in (0..last_idx).rev() {
            let plen = usize::from(self.pages[idx].rows_len());
            if rem_from_end < plen {
                let local_y = (plen - 1 - rem_from_end) as u16;
                return Some((idx, local_y));
            }
            rem_from_end -= plen;
        }
        None
    }

    /// Locate `(page_index, page_local_y)` for an active-area row `0..self.rows`.
    #[inline]
    pub(super) fn locate_active_row(&self, active_y: u16) -> (usize, u16) {
        let from_bottom = usize::from(self.rows - 1 - active_y);
        let last_idx = self.pages.len() - 1;
        let last_len = usize::from(self.pages[last_idx].rows_len());
        if from_bottom < last_len {
            return (last_idx, (last_len - 1 - from_bottom) as u16);
        }
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.locate_screen_row(screen_y)
            .expect("active row always exists")
    }

    #[inline]
    pub(super) fn row_at(&self, pidx: usize, ly: u16) -> PackedRow {
        self.pages[pidx].row_at(ly)
    }

    #[inline]
    pub(super) fn row_mut_at(&mut self, pidx: usize, ly: u16) -> &mut PackedRow {
        self.pages[pidx].row_mut_at(ly)
    }

    /// Resolve a screen-absolute coordinate to `(&Page, page_local_y)` for grid refs.
    #[inline]
    pub fn resolve_screen_page(&self, screen_y: usize) -> Option<(&Page, u16)> {
        let (pidx, ly) = self.locate_screen_row(screen_y)?;
        Some((self.pages[pidx].as_ref(), ly))
    }

    /// Resolve a screen-absolute coordinate to `(&mut Page, page_local_y)`.
    #[inline]
    pub(crate) fn resolve_screen_page_mut(&mut self, screen_y: usize) -> Option<(&mut Page, u16)> {
        let (pidx, ly) = self.locate_screen_row(screen_y)?;
        Some((self.pages[pidx].as_mut(), ly))
    }

    /// Resolve an active-area row `0..self.rows` to `(&Page, page_local_y)`.
    pub fn resolve_active_page(&self, active_y: u16) -> Option<(&Page, u16)> {
        if active_y >= self.rows {
            return None;
        }
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.resolve_screen_page(screen_y)
    }

    /// Return whether the viewport is pinned to the active area (`true` when not scrolled back).
    #[inline]
    pub fn viewport_active(&self) -> bool {
        !self.screen_allows_scrollback() || self.viewport == ViewportState::Active
    }

    /// Screen-absolute row offset of the top of the current viewport.
    #[inline]
    pub fn viewport_row_offset(&self) -> usize {
        if !self.screen_allows_scrollback() {
            return 0;
        }
        match self.viewport {
            ViewportState::Active => self.scrollback_rows(),
            ViewportState::Top => 0,
            ViewportState::Row(r) => r.min(self.scrollback_rows()),
        }
    }

    /// Resolve a viewport row `0..self.rows` to `(&Page, page_local_y)`.
    pub fn resolve_viewport_page(&self, viewport_y: u16) -> Option<(&Page, u16)> {
        if viewport_y >= self.rows {
            return None;
        }
        let screen_y = self.viewport_row_offset() + usize::from(viewport_y);
        self.resolve_screen_page(screen_y)
    }

    /// Return current scrollbar geometry (matching Ghostty `PageList.scrollbar`).
    #[inline]
    pub fn scrollbar(&self) -> Scrollbar {
        let len = usize::from(self.rows);
        if !self.screen_allows_scrollback() {
            return Scrollbar {
                total: len,
                offset: 0,
                len,
            };
        }
        Scrollbar {
            total: self.total_rows,
            offset: self.viewport_row_offset(),
            len,
        }
    }

    /// Scroll the viewport (translated from Ghostty `PageList.scroll` & `scrollPrompt`).
    pub fn scroll_viewport(&mut self, behavior: ScrollViewport) {
        if !self.screen_allows_scrollback() {
            self.viewport = ViewportState::Active;
            return;
        }
        let sb = self.scrollback_rows();
        match behavior {
            ScrollViewport::Bottom => {
                self.viewport = ViewportState::Active;
            }
            ScrollViewport::Top => {
                self.viewport = ViewportState::Top;
            }
            ScrollViewport::Row(n) => {
                if n == 0 {
                    self.viewport = ViewportState::Top;
                } else if n >= sb {
                    self.viewport = ViewportState::Active;
                } else {
                    self.viewport = ViewportState::Row(n);
                }
            }
            ScrollViewport::Delta(delta) => {
                if delta == 0 {
                    return;
                }
                let cur = self.viewport_row_offset();
                if delta < 0 {
                    let mag = delta.unsigned_abs();
                    if mag >= cur {
                        self.viewport = if sb == 0 {
                            ViewportState::Active
                        } else {
                            ViewportState::Top
                        };
                    } else {
                        let target = cur - mag;
                        if target >= sb {
                            self.viewport = ViewportState::Active;
                        } else if target == 0 {
                            self.viewport = ViewportState::Top;
                        } else {
                            self.viewport = ViewportState::Row(target);
                        }
                    }
                } else {
                    let mag = delta as usize;
                    let target = cur.saturating_add(mag);
                    if target >= sb {
                        self.viewport = ViewportState::Active;
                    } else {
                        self.viewport = ViewportState::Row(target);
                    }
                }
            }
            ScrollViewport::DeltaPrompt(delta) => {
                self.scroll_viewport_prompt(delta);
            }
        }
    }

    /// Convert a `Page` address and `page_local_y` back into a screen-absolute row index.
    pub fn screen_y_from_page_ptr(&self, page_ptr: *const Page, local_y: u16) -> Option<usize> {
        let mut base = 0usize;
        for page in &self.pages {
            if std::ptr::eq(page.as_ref(), page_ptr) {
                if local_y < page.rows_len() {
                    return Some(base + usize::from(local_y));
                }
                return None;
            }
            base += usize::from(page.rows_len());
        }
        None
    }

    /// Stable opaque row identity `[page_serial, slot + 1]` for `screen_y`
    /// (invariant across viewport scrolling and front-row pruning, never `[0, 0]`).
    #[inline]
    pub fn row_id_at(&self, screen_y: usize) -> Option<[u64; 2]> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        if ly >= page.rows_len() {
            return None;
        }
        let slot = page.row_slot(ly) as u64;
        Some([page.serial(), slot + 1])
    }

    /// Clear the per-row dirty bit on `screen_y` after it has been consumed by a render state.
    pub fn clear_screen_row_dirty(&mut self, screen_y: usize) {
        if screen_y >= self.total_rows {
            return;
        }
        let mut rem_from_end = self.total_rows - 1 - screen_y;
        for page in self.pages.iter_mut().rev() {
            let plen = usize::from(page.rows_len());
            if rem_from_end < plen {
                let ly = (plen - 1 - rem_from_end) as u16;
                if let Some(row) = page.row_mut(ly) {
                    row.set_dirty(false);
                }
                return;
            }
            rem_from_end -= plen;
        }
    }

    /// Read a row by screen-absolute index `0..total_rows`.
    #[inline]
    pub fn screen_row(&self, screen_y: usize) -> Option<PackedRow> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        page.row(ly)
    }

    /// Read a cell by screen-absolute row `0..total_rows` and column `0..cols`.
    #[inline]
    pub fn screen_cell(&self, screen_y: usize, x: u16) -> Option<PackedCell> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        page.cell(x, ly)
    }

    /// Read the grapheme suffix codepoints of a cell at `(screen_y, x)`.
    #[inline]
    pub fn screen_cell_graphemes(&self, screen_y: usize, x: u16) -> Option<&[u32]> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        page.cell_graphemes(x, ly)
    }

    /// Read the resolved style of a cell at `(screen_y, x)`.
    #[inline]
    pub fn screen_cell_style(&self, screen_y: usize, x: u16) -> Option<Style> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        page.cell_style(x, ly)
    }

    /// Read the hyperlink entry of a cell at `(screen_y, x)`.
    #[inline]
    pub fn screen_cell_hyperlink(&self, screen_y: usize, x: u16) -> Option<&HyperlinkEntry> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        page.cell_hyperlink(x, ly)
    }

    /// Return the currently active tracked selection as screen-absolute endpoints, if any.
    pub fn selection(&self) -> Option<Selection> {
        let sel = self.selection?;
        let (sy, sx, _, _, _) = self.tracked_pin_location(sel.start)?;
        let (ey, ex, _, _, _) = self.tracked_pin_location(sel.end)?;
        Some(Selection::new(
            ScreenPoint::new(sy, sx),
            ScreenPoint::new(ey, ex),
            sel.rectangle,
        ))
    }

    /// Clear any active selection on the active screen.
    pub fn clear_selection(&mut self) {
        if let Some(old) = self.selection.take() {
            self.untrack_pin(old.start);
            self.untrack_pin(old.end);
        }
    }

    /// Set the active selection on the active screen (replacing any existing selection).
    /// Returns `false` if either endpoint is out of bounds.
    pub fn set_selection(&mut self, sel: Selection) -> bool {
        if sel.start.y >= self.total_rows
            || sel.start.x >= self.cols
            || sel.end.y >= self.total_rows
            || sel.end.x >= self.cols
        {
            return false;
        }
        self.clear_selection();
        let Some(start) = self.track_pin(sel.start.y, sel.start.x) else {
            return false;
        };
        let Some(end) = self.track_pin(sel.end.y, sel.end.x) else {
            self.untrack_pin(start);
            return false;
        };
        self.selection = Some(TrackedSelection {
            start,
            end,
            rectangle: sel.rectangle,
        });
        true
    }

    fn locate_row_in_pages(
        pages: &VecDeque<Box<Page>>,
        total_rows: usize,
        screen_y: usize,
    ) -> Option<(&Page, u16)> {
        if screen_y >= total_rows {
            return None;
        }
        let mut rem_from_end = total_rows - 1 - screen_y;
        for page in pages.iter().rev() {
            let plen = usize::from(page.rows_len());
            if rem_from_end < plen {
                let local_y = (plen - 1 - rem_from_end) as u16;
                return Some((page.as_ref(), local_y));
            }
            rem_from_end -= plen;
        }
        None
    }

    /// Track a screen-absolute position `(screen_y, x)` on the currently active screen.
    pub fn track_pin(&mut self, screen_y: usize, x: u16) -> Option<TrackedPin> {
        if screen_y >= self.total_rows || x >= self.cols {
            return None;
        }
        let id = self.next_pin_id;
        self.next_pin_id = self.next_pin_id.wrapping_add(1).max(1);
        self.tracked_pins.insert(
            id,
            TrackedPinEntry {
                screen_y: Some(screen_y),
                x,
            },
        );
        Some(TrackedPin {
            screen: self.active_screen,
            generation: self.screen_generation(self.active_screen),
            id,
        })
    }

    /// Stop tracking a previously registered pin.
    pub fn untrack_pin(&mut self, pin: TrackedPin) {
        if self.screen_generation(pin.screen) != pin.generation {
            return;
        }
        if pin.screen == self.active_screen {
            self.tracked_pins.remove(&pin.id);
        } else if let Some(other) = self.inactive_screen.as_deref_mut() {
            other.tracked_pins.remove(&pin.id);
        }
    }

    /// Return whether `pin` still refers to a live, non-garbage cell on its owning screen.
    pub fn tracked_pin_has_value(&self, pin: TrackedPin) -> bool {
        self.tracked_pin_location(pin).is_some()
    }

    /// Return `(screen_y, x, total_rows, scrollback_rows, viewport_offset)` for a live tracked pin.
    pub fn tracked_pin_location(
        &self,
        pin: TrackedPin,
    ) -> Option<(usize, u16, usize, usize, usize)> {
        if self.screen_generation(pin.screen) != pin.generation {
            return None;
        }
        let rows = usize::from(self.rows);
        if pin.screen == self.active_screen {
            let entry = self.tracked_pins.get(&pin.id)?;
            let sy = entry.screen_y?;
            if sy >= self.total_rows {
                return None;
            }
            Some((
                sy,
                entry.x,
                self.total_rows,
                self.scrollback_rows(),
                self.viewport_row_offset(),
            ))
        } else {
            let other = self.inactive_screen.as_deref()?;
            let entry = other.tracked_pins.get(&pin.id)?;
            let sy = entry.screen_y?;
            if sy >= other.total_rows {
                return None;
            }
            let sb = other.total_rows.saturating_sub(rows);
            let allows_sb = pin.screen == ScreenId::Primary && self.primary_allows_scrollback();
            let vp_off = if !allows_sb {
                0
            } else {
                match other.viewport {
                    ViewportState::Active => sb,
                    ViewportState::Top => 0,
                    ViewportState::Row(r) => r.min(sb),
                }
            };
            Some((sy, entry.x, other.total_rows, sb, vp_off))
        }
    }

    /// Resolve a live tracked pin into `(&Page, page_local_y, x)` for snapshotting.
    pub fn resolve_tracked_pin(&self, pin: TrackedPin) -> Option<(&Page, u16, u16)> {
        if self.screen_generation(pin.screen) != pin.generation {
            return None;
        }
        if pin.screen == self.active_screen {
            let entry = self.tracked_pins.get(&pin.id)?;
            let sy = entry.screen_y?;
            let (page, ly) = Self::locate_row_in_pages(&self.pages, self.total_rows, sy)?;
            Some((page, ly, entry.x))
        } else {
            let other = self.inactive_screen.as_deref()?;
            let entry = other.tracked_pins.get(&pin.id)?;
            let sy = entry.screen_y?;
            let (page, ly) = Self::locate_row_in_pages(&other.pages, other.total_rows, sy)?;
            Some((page, ly, entry.x))
        }
    }

    /// Read a cell in active-area coordinates `(x, y)`.
    pub fn active_cell(&self, x: u16, y: u16) -> Option<PackedCell> {
        let (page, ly) = self.resolve_active_page(y)?;
        page.cell(x, ly)
    }

    /// Read the full style of a cell in active-area coordinates `(x, y)`.
    pub fn active_cell_style(&self, x: u16, y: u16) -> Option<Style> {
        let (page, ly) = self.resolve_active_page(y)?;
        page.cell_style(x, ly)
    }
}
