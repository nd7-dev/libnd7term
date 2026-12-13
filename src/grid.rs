//! Page-based terminal grid, SGR style interning, and prototype terminal state.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! Uses safe Rust (`Box<Page>` + `Vec`/index storage) with Ghostty-exact 64-bit
//! `PackedCell` and `PackedRow` bit layouts so `nd7term-vt-abi` can expose
//! stable page pointers in `GhosttyGridRef.node`. See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, VecDeque};

use crate::action::{Action, ActionHandler, ActionStream, SetAttributes};
use crate::sgr::{Attribute as SgrAttribute, Rgb as SgrRgb};
use crate::stream::{BoundarySet, Stop};
use crate::unicode::{GraphemeBreak, codepoint_width, properties as unicode_properties};

/// Default rows allocated per standard page.
pub const PAGE_ROWS: u16 = 256;

/// Default maximum scrollback pages in the S1 prototype (byte cap lands in T3).
pub const DEFAULT_MAX_SCROLLBACK_PAGES: usize = 64;

/// Maximum suffix codepoints stored per cell in a grapheme cluster (matching Ghostty's cap).
pub const MAX_GRAPHEME_SUFFIX_LEN: usize = 64;

/// Maximum OSC 8 hyperlink URI length stored per page (matching Ghostty's cap).
pub const MAX_HYPERLINK_URI_LEN: usize = 2048;

/// Maximum distinct interned hyperlinks per page (prevents unbounded growth).
pub const MAX_PAGE_HYPERLINKS: usize = 65_535;

/// Style color representation matching `GhosttyStyleColor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StyleColor {
    #[default]
    None,
    Palette(u8),
    Rgb(u8, u8, u8),
}

/// Style attribute flags matching `GhosttyStyleFlags` exact bit layout.
pub mod style_flags {
    pub const BOLD: u16 = 1 << 0;
    pub const ITALIC: u16 = 1 << 1;
    pub const FAINT: u16 = 1 << 2;
    pub const BLINK: u16 = 1 << 3;
    pub const INVERSE: u16 = 1 << 4;
    pub const INVISIBLE: u16 = 1 << 5;
    pub const STRIKETHROUGH: u16 = 1 << 6;
    pub const OVERLINE: u16 = 1 << 7;
    pub const UNDERLINE_SHIFT: u16 = 8;
    pub const UNDERLINE_MASK: u16 = 0x7 << UNDERLINE_SHIFT;
}

/// Complete cell style matching `GhosttyStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub fg: StyleColor,
    pub bg: StyleColor,
    pub underline_color: StyleColor,
    pub flags: u16,
}

impl Style {
    #[inline]
    pub fn is_default(&self) -> bool {
        self.fg == StyleColor::None
            && self.bg == StyleColor::None
            && self.underline_color == StyleColor::None
            && (self.flags & 0x07FF) == 0
    }

    #[inline]
    pub fn set_underline(&mut self, style: u8) {
        self.flags = (self.flags & !style_flags::UNDERLINE_MASK)
            | ((u16::from(style & 0x7)) << style_flags::UNDERLINE_SHIFT);
    }

    #[inline]
    pub fn underline(&self) -> u8 {
        ((self.flags & style_flags::UNDERLINE_MASK) >> style_flags::UNDERLINE_SHIFT) as u8
    }
}

/// Cell width classification matching `GhosttyCellWide`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellWide {
    Narrow = 0,
    Wide = 1,
    SpacerTail = 2,
    SpacerHead = 3,
}

/// Packed 64-bit terminal cell matching `GhosttyCell`'s exact bit layout:
/// - bits 0..2: `content_tag` (0=codepoint, 1=grapheme, 2=bg_palette, 3=bg_rgb)
/// - bits 2..26: `content` (u21 codepoint, u8 palette, or 24-bit RGB)
/// - bits 26..42: `style_id` (u16, 0=default)
/// - bits 42..44: `wide` (0=narrow, 1=wide, 2=spacer_tail, 3=spacer_head)
/// - bit 44: `protected`
/// - bit 45: `hyperlink`
/// - bits 46..48: `semantic_content`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackedCell(pub u64);

impl PackedCell {
    pub const EMPTY: Self = Self(0);
    const PROTECTED_BIT: u64 = 1 << 44;
    const HYPERLINK_BIT: u64 = 1 << 45;
    const SEMANTIC_SHIFT: u32 = 46;
    const SEMANTIC_MASK: u64 = 0x3 << Self::SEMANTIC_SHIFT;

    #[inline]
    pub const fn codepoint(cp: u32, style_id: u16, wide: CellWide) -> Self {
        let bits = (((cp & 0x001F_FFFF) as u64) << 2)
            | ((style_id as u64) << 26)
            | (((wide as u8) as u64) << 42);
        Self(bits)
    }

    #[inline]
    pub const fn spacer_tail(style_id: u16) -> Self {
        Self(((style_id as u64) << 26) | (((CellWide::SpacerTail as u8) as u64) << 42))
    }

    #[inline]
    pub const fn spacer_head(style_id: u16) -> Self {
        Self(((style_id as u64) << 26) | (((CellWide::SpacerHead as u8) as u64) << 42))
    }

    #[inline]
    pub const fn bg_palette(idx: u8) -> Self {
        Self(2u64 | ((idx as u64) << 2))
    }

    #[inline]
    pub const fn bg_rgb(r: u8, g: u8, b: u8) -> Self {
        let rgb = (r as u64) | ((g as u64) << 8) | ((b as u64) << 16);
        Self(3u64 | (rgb << 2))
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    #[inline]
    pub const fn content_tag(self) -> u8 {
        (self.0 & 0x3) as u8
    }

    #[inline]
    pub const fn cp(self) -> u32 {
        if self.content_tag() <= 1 {
            ((self.0 >> 2) & 0x001F_FFFF) as u32
        } else {
            0
        }
    }

    #[inline]
    pub const fn style_id(self) -> u16 {
        ((self.0 >> 26) & 0xFFFF) as u16
    }

    #[inline]
    pub const fn wide(self) -> CellWide {
        match (self.0 >> 42) & 0x3 {
            1 => CellWide::Wide,
            2 => CellWide::SpacerTail,
            3 => CellWide::SpacerHead,
            _ => CellWide::Narrow,
        }
    }

    #[inline]
    pub fn set_wide(&mut self, wide: CellWide) {
        self.0 = (self.0 & !(0x3u64 << 42)) | (((wide as u8) as u64) << 42);
    }

    #[inline]
    pub const fn has_grapheme(self) -> bool {
        self.content_tag() == 1
    }

    #[inline]
    pub fn set_grapheme(&mut self, v: bool) {
        if self.content_tag() <= 1 {
            if v {
                self.0 |= 1;
            } else {
                self.0 &= !1;
            }
        }
    }

    #[inline]
    pub const fn is_protected(self) -> bool {
        (self.0 & Self::PROTECTED_BIT) != 0
    }

    #[inline]
    pub fn set_protected(&mut self, v: bool) {
        if v {
            self.0 |= Self::PROTECTED_BIT;
        } else {
            self.0 &= !Self::PROTECTED_BIT;
        }
    }

    #[inline]
    pub const fn with_protected(self, v: bool) -> Self {
        if v {
            Self(self.0 | Self::PROTECTED_BIT)
        } else {
            Self(self.0 & !Self::PROTECTED_BIT)
        }
    }

    #[inline]
    pub const fn has_hyperlink(self) -> bool {
        (self.0 & Self::HYPERLINK_BIT) != 0
    }

    #[inline]
    pub fn set_hyperlink(&mut self, v: bool) {
        if v {
            self.0 |= Self::HYPERLINK_BIT;
        } else {
            self.0 &= !Self::HYPERLINK_BIT;
        }
    }

    #[inline]
    pub const fn semantic_content(self) -> u8 {
        ((self.0 & Self::SEMANTIC_MASK) >> Self::SEMANTIC_SHIFT) as u8
    }

    #[inline]
    pub fn set_semantic_content(&mut self, v: u8) {
        self.0 = (self.0 & !Self::SEMANTIC_MASK) | (((v & 0x3) as u64) << Self::SEMANTIC_SHIFT);
    }

    #[inline]
    pub const fn has_text(self) -> bool {
        self.content_tag() <= 1 && self.cp() != 0
    }
}

/// Packed 64-bit row metadata matching `GhosttyRow`'s exact bit layout:
/// - bits 0..32: `cell_start` (index into `Page.cells`)
/// - bit 32: `wrap`
/// - bit 33: `wrap_continuation`
/// - bit 34: `grapheme`
/// - bit 35: `styled`
/// - bit 36: `hyperlink`
/// - bits 37..39: `semantic_prompt`
/// - bit 39: `kitty_virtual_placeholder`
/// - bit 40: `dirty`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackedRow(pub u64);

impl PackedRow {
    const WRAP_BIT: u64 = 1 << 32;
    const WRAP_CONT_BIT: u64 = 1 << 33;
    const GRAPHEME_BIT: u64 = 1 << 34;
    const STYLED_BIT: u64 = 1 << 35;
    const HYPERLINK_BIT: u64 = 1 << 36;
    const SEMANTIC_PROMPT_SHIFT: u32 = 37;
    const SEMANTIC_PROMPT_MASK: u64 = 0x3 << Self::SEMANTIC_PROMPT_SHIFT;
    const DIRTY_BIT: u64 = 1 << 40;

    #[inline]
    pub const fn new(cell_start: u32) -> Self {
        Self(cell_start as u64)
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    #[inline]
    pub const fn cell_start(self) -> usize {
        (self.0 & 0xFFFF_FFFF) as usize
    }

    #[inline]
    pub const fn wrap(self) -> bool {
        (self.0 & Self::WRAP_BIT) != 0
    }

    #[inline]
    pub fn set_wrap(&mut self, v: bool) {
        if v {
            self.0 |= Self::WRAP_BIT;
        } else {
            self.0 &= !Self::WRAP_BIT;
        }
    }

    #[inline]
    pub const fn wrap_continuation(self) -> bool {
        (self.0 & Self::WRAP_CONT_BIT) != 0
    }

    #[inline]
    pub fn set_wrap_continuation(&mut self, v: bool) {
        if v {
            self.0 |= Self::WRAP_CONT_BIT;
        } else {
            self.0 &= !Self::WRAP_CONT_BIT;
        }
    }

    #[inline]
    pub const fn grapheme(self) -> bool {
        (self.0 & Self::GRAPHEME_BIT) != 0
    }

    #[inline]
    pub fn set_grapheme(&mut self, v: bool) {
        if v {
            self.0 |= Self::GRAPHEME_BIT;
        } else {
            self.0 &= !Self::GRAPHEME_BIT;
        }
    }

    #[inline]
    pub const fn styled(self) -> bool {
        (self.0 & Self::STYLED_BIT) != 0
    }

    #[inline]
    pub fn set_styled(&mut self, v: bool) {
        if v {
            self.0 |= Self::STYLED_BIT;
        } else {
            self.0 &= !Self::STYLED_BIT;
        }
    }

    #[inline]
    pub const fn hyperlink(self) -> bool {
        (self.0 & Self::HYPERLINK_BIT) != 0
    }

    #[inline]
    pub fn set_hyperlink(&mut self, v: bool) {
        if v {
            self.0 |= Self::HYPERLINK_BIT;
        } else {
            self.0 &= !Self::HYPERLINK_BIT;
        }
    }

    #[inline]
    pub const fn semantic_prompt(self) -> u8 {
        ((self.0 & Self::SEMANTIC_PROMPT_MASK) >> Self::SEMANTIC_PROMPT_SHIFT) as u8
    }

    #[inline]
    pub fn set_semantic_prompt(&mut self, v: u8) {
        self.0 = (self.0 & !Self::SEMANTIC_PROMPT_MASK)
            | (((v & 0x3) as u64) << Self::SEMANTIC_PROMPT_SHIFT);
    }

    #[inline]
    pub fn set_dirty(&mut self, v: bool) {
        if v {
            self.0 |= Self::DIRTY_BIT;
        } else {
            self.0 &= !Self::DIRTY_BIT;
        }
    }

    #[inline]
    pub fn clear_flags_keep_cells(&mut self) {
        self.0 = (self.0 & 0xFFFF_FFFF) | Self::DIRTY_BIT;
    }
}

/// Per-page interned style table (`id 0` is always `Style::default()`).
#[derive(Debug, Clone)]
pub struct StyleSet {
    styles: Vec<Style>,
    index: HashMap<Style, u16>,
}

impl Default for StyleSet {
    fn default() -> Self {
        Self::new()
    }
}

impl StyleSet {
    pub fn new() -> Self {
        Self {
            styles: vec![Style::default()],
            index: HashMap::new(),
        }
    }

    #[inline]
    pub fn intern(&mut self, style: Style) -> u16 {
        if style.is_default() {
            return 0;
        }
        if let Some(&id) = self.index.get(&style) {
            return id;
        }
        if self.styles.len() >= usize::from(u16::MAX) {
            return 0;
        }
        let id = self.styles.len() as u16;
        self.styles.push(style);
        self.index.insert(style, id);
        id
    }

    #[inline]
    pub fn get(&self, id: u16) -> Style {
        self.styles
            .get(usize::from(id))
            .copied()
            .unwrap_or_default()
    }
}

/// Interned OSC 8 hyperlink entry stored inside a [`Page`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HyperlinkEntry {
    pub id: Option<Box<[u8]>>,
    pub uri: Box<[u8]>,
}

/// Self-contained heap-allocated page of terminal rows, cells, styles, graphemes,
/// and hyperlinks.
///
/// Stored as `Box<Page>` inside `Terminal` so its address stays stable across
/// `VecDeque` growth, allowing `nd7term-vt-abi` to expose a raw `*const Page`
/// in `GhosttyGridRef.node` (ADR-0005).
#[derive(Debug)]
pub struct Page {
    cols: u16,
    rows_cap: u16,
    rows: Vec<PackedRow>,
    cells: Vec<PackedCell>,
    styles: StyleSet,
    /// Per-cell suffix codepoints for grapheme clusters (`content_tag == 1`),
    /// keyed by flat cell index (`row.cell_start() + x`). Capped at `MAX_GRAPHEME_SUFFIX_LEN`.
    graphemes: HashMap<usize, Vec<u32>>,
    /// Per-page interned OSC 8 hyperlink table (`index 0` is reserved for "no hyperlink").
    hyperlinks: Vec<HyperlinkEntry>,
    hyperlink_index: HashMap<HyperlinkEntry, u32>,
    /// Per-cell hyperlink ID (`1..`), keyed by flat cell index.
    cell_hyperlinks: HashMap<usize, u32>,
}

impl Page {
    /// Allocate a new page with `cols` columns and `rows_cap` row slots.
    pub fn new(cols: u16, rows_cap: u16) -> Box<Self> {
        let total_cells = usize::from(cols) * usize::from(rows_cap);
        Box::new(Self {
            cols,
            rows_cap,
            rows: Vec::with_capacity(usize::from(rows_cap)),
            cells: vec![PackedCell::EMPTY; total_cells],
            styles: StyleSet::new(),
            graphemes: HashMap::new(),
            hyperlinks: vec![HyperlinkEntry {
                id: None,
                uri: Box::new([]),
            }],
            hyperlink_index: HashMap::new(),
            cell_hyperlinks: HashMap::new(),
        })
    }

    #[inline]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    #[inline]
    pub fn rows_len(&self) -> u16 {
        self.rows.len() as u16
    }

    #[inline]
    pub fn has_capacity(&self) -> bool {
        self.rows.len() < usize::from(self.rows_cap)
    }

    /// Push a blank row onto the page, returning its page-local row index.
    #[inline]
    pub fn push_blank_row(&mut self) -> u16 {
        let idx = self.rows.len() as u16;
        let start = usize::from(idx) * usize::from(self.cols);
        self.rows.push(PackedRow::new(start as u32));
        idx
    }

    #[inline]
    pub fn row(&self, y: u16) -> Option<PackedRow> {
        self.rows.get(usize::from(y)).copied()
    }

    #[inline]
    pub fn row_mut(&mut self, y: u16) -> Option<&mut PackedRow> {
        self.rows.get_mut(usize::from(y))
    }

    #[inline]
    pub fn cell(&self, x: u16, y: u16) -> Option<PackedCell> {
        if x >= self.cols {
            return None;
        }
        let row = self.rows.get(usize::from(y))?;
        let idx = row.cell_start() + usize::from(x);
        self.cells.get(idx).copied()
    }

    #[inline]
    pub fn row_cells(&self, y: u16) -> &[PackedCell] {
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        &self.cells[start..start + usize::from(self.cols)]
    }

    #[inline]
    pub fn row_cells_mut(&mut self, y: u16) -> &mut [PackedCell] {
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        &mut self.cells[start..start + usize::from(self.cols)]
    }

    /// Return the style-table `Style` of the cell at `(x, y)` (matching Ghostty's
    /// `grid_ref_style`, which looks up `cell.style_id` without expanding inline BCE colors).
    pub fn cell_style(&self, x: u16, y: u16) -> Option<Style> {
        let cell = self.cell(x, y)?;
        Some(self.styles.get(cell.style_id()))
    }

    #[inline]
    pub fn intern_style(&mut self, style: Style) -> u16 {
        self.styles.intern(style)
    }

    #[inline]
    pub fn style(&self, id: u16) -> Style {
        self.styles.get(id)
    }

    #[inline]
    fn flat_index(&self, x: u16, y: u16) -> Option<usize> {
        if x >= self.cols {
            return None;
        }
        let row = self.rows.get(usize::from(y))?;
        Some(row.cell_start() + usize::from(x))
    }

    /// Return the suffix codepoints of a grapheme cell at `(x, y)`, if any.
    #[inline]
    pub fn cell_graphemes(&self, x: u16, y: u16) -> Option<&[u32]> {
        let idx = self.flat_index(x, y)?;
        let cell = *self.cells.get(idx)?;
        if !cell.has_grapheme() {
            return None;
        }
        self.graphemes.get(&idx).map(Vec::as_slice)
    }

    /// Append a trailing codepoint to the grapheme cluster at `(x, y)` (capped at
    /// [`MAX_GRAPHEME_SUFFIX_LEN`]). Returns `true` if appended.
    pub fn append_grapheme(&mut self, x: u16, y: u16, cp: u32) -> bool {
        let Some(idx) = self.flat_index(x, y) else {
            return false;
        };
        if self.cells[idx].content_tag() > 1 || self.cells[idx].cp() == 0 {
            return false;
        }
        let entry = self.graphemes.entry(idx).or_default();
        if entry.len() >= MAX_GRAPHEME_SUFFIX_LEN {
            return false;
        }
        entry.push(cp);
        self.cells[idx].set_grapheme(true);
        self.rows[usize::from(y)].set_grapheme(true);
        true
    }

    /// Replace the grapheme suffix list at `(x, y)` (used when moving/cloning cells).
    pub fn set_cell_graphemes(&mut self, x: u16, y: u16, suffix: &[u32]) {
        let Some(idx) = self.flat_index(x, y) else {
            return;
        };
        if suffix.is_empty() {
            self.graphemes.remove(&idx);
            self.cells[idx].set_grapheme(false);
        } else {
            let capped = &suffix[..suffix.len().min(MAX_GRAPHEME_SUFFIX_LEN)];
            self.graphemes.insert(idx, capped.to_vec());
            self.cells[idx].set_grapheme(true);
            self.rows[usize::from(y)].set_grapheme(true);
        }
    }

    /// Intern an OSC 8 hyperlink `(id, uri)` in this page, returning its non-zero ID
    /// (or `0` if `uri` is empty/too long or the page hyperlink table is full).
    pub fn intern_hyperlink(&mut self, id: Option<&[u8]>, uri: &[u8]) -> u32 {
        if uri.is_empty() || uri.len() > MAX_HYPERLINK_URI_LEN {
            return 0;
        }
        let key = HyperlinkEntry {
            id: id.filter(|b| !b.is_empty()).map(|b| b.into()),
            uri: uri.into(),
        };
        if let Some(&existing) = self.hyperlink_index.get(&key) {
            return existing;
        }
        if self.hyperlinks.len() > MAX_PAGE_HYPERLINKS {
            return 0;
        }
        let link_id = self.hyperlinks.len() as u32;
        self.hyperlinks.push(key.clone());
        self.hyperlink_index.insert(key, link_id);
        link_id
    }

    /// Associate a cell at `(x, y)` with an interned hyperlink ID (or clear if `0`).
    pub fn set_cell_hyperlink(&mut self, x: u16, y: u16, link_id: u32) {
        let Some(idx) = self.flat_index(x, y) else {
            return;
        };
        if link_id == 0 {
            self.cell_hyperlinks.remove(&idx);
            self.cells[idx].set_hyperlink(false);
        } else {
            self.cell_hyperlinks.insert(idx, link_id);
            self.cells[idx].set_hyperlink(true);
            self.rows[usize::from(y)].set_hyperlink(true);
        }
    }

    /// Read the hyperlink entry (if any) attached to `(x, y)`.
    #[inline]
    pub fn cell_hyperlink(&self, x: u16, y: u16) -> Option<&HyperlinkEntry> {
        let idx = self.flat_index(x, y)?;
        let cell = *self.cells.get(idx)?;
        if !cell.has_hyperlink() {
            return None;
        }
        let &link_id = self.cell_hyperlinks.get(&idx)?;
        self.hyperlinks.get(link_id as usize)
    }

    /// Read the raw hyperlink URI bytes attached to `(x, y)`, if any.
    #[inline]
    pub fn cell_hyperlink_uri(&self, x: u16, y: u16) -> Option<&[u8]> {
        self.cell_hyperlink(x, y).map(|e| e.uri.as_ref())
    }

    /// Clear side-table metadata (grapheme suffix and hyperlink) for a single cell
    /// if its bit flags indicate any is present. Zero-cost on plain cells.
    #[inline]
    pub fn clear_cell_extras(&mut self, x: u16, y: u16) {
        let Some(idx) = self.flat_index(x, y) else {
            return;
        };
        let cell = self.cells[idx];
        if cell.has_grapheme() {
            self.graphemes.remove(&idx);
        }
        if cell.has_hyperlink() {
            self.cell_hyperlinks.remove(&idx);
        }
    }

    /// Clear side-table metadata for `start_x..end_x` in row `y` if the row has
    /// any grapheme or hyperlink flag set. Zero-cost on plain rows.
    pub fn clear_row_extras(&mut self, y: u16, start_x: u16, end_x: u16) {
        let Some(&row) = self.rows.get(usize::from(y)) else {
            return;
        };
        if !row.grapheme() && !row.hyperlink() {
            return;
        }
        let start = row.cell_start();
        let s = usize::from(start_x.min(self.cols));
        let e = usize::from(end_x.min(self.cols));
        for col in s..e {
            let idx = start + col;
            if row.grapheme() && self.cells[idx].has_grapheme() {
                self.graphemes.remove(&idx);
            }
            if row.hyperlink() && self.cells[idx].has_hyperlink() {
                self.cell_hyperlinks.remove(&idx);
            }
        }
    }

    /// Recompute `row.grapheme` and `row.hyperlink` flags from the row's cells.
    pub fn update_row_extra_flags(&mut self, y: u16) {
        let Some(&row) = self.rows.get(usize::from(y)) else {
            return;
        };
        if !row.grapheme() && !row.hyperlink() {
            return;
        }
        let start = row.cell_start();
        let cells = &self.cells[start..start + usize::from(self.cols)];
        let any_g = cells.iter().any(|c| c.has_grapheme());
        let any_h = cells.iter().any(|c| c.has_hyperlink());
        self.rows[usize::from(y)].set_grapheme(any_g);
        self.rows[usize::from(y)].set_hyperlink(any_h);
    }

    /// Move a cell (including its grapheme suffix and hyperlink) from `(src_x, y)` to `(dst_x, y)`
    /// within the same row, clearing any previous extras at `(dst_x, y)`.
    pub fn move_cell_within_row(&mut self, y: u16, src_x: u16, dst_x: u16) {
        if src_x == dst_x {
            return;
        }
        let Some(src_idx) = self.flat_index(src_x, y) else {
            return;
        };
        let Some(dst_idx) = self.flat_index(dst_x, y) else {
            return;
        };
        let dst_old = self.cells[dst_idx];
        if dst_old.has_grapheme() {
            self.graphemes.remove(&dst_idx);
        }
        if dst_old.has_hyperlink() {
            self.cell_hyperlinks.remove(&dst_idx);
        }
        let cell = self.cells[src_idx];
        self.cells[dst_idx] = cell;
        if cell.has_grapheme()
            && let Some(g) = self.graphemes.remove(&src_idx)
        {
            self.graphemes.insert(dst_idx, g);
        }
        if cell.has_hyperlink()
            && let Some(h) = self.cell_hyperlinks.remove(&src_idx)
        {
            self.cell_hyperlinks.insert(dst_idx, h);
        }
    }
}

/// Configuration for creating a `Terminal`.
#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub cols: u16,
    pub rows: u16,
    pub max_scrollback_pages: usize,
}

impl Config {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            max_scrollback_pages: DEFAULT_MAX_SCROLLBACK_PAGES,
        }
    }
}

/// Headless VT terminal with page-based scrollback, SGR, graphemes, hyperlinks,
/// and plain formatting.
pub struct Terminal {
    cols: u16,
    rows: u16,
    max_scrollback_pages: usize,
    pages: VecDeque<Box<Page>>,
    total_rows: usize,
    cursor_x: u16,
    cursor_y: u16,
    pending_wrap: bool,
    cursor_visible: bool,
    cursor_style: Style,
    active_hyperlink: Option<HyperlinkEntry>,
    dirty_rows: Vec<u64>,
    stream: ActionStream,
}

impl Terminal {
    /// Create a new terminal with dimensions `cols × rows` (both clamped >= 1).
    pub fn new(config: Config) -> Self {
        let cols = config.cols.max(1);
        let rows = config.rows.max(1);
        let page_cap = PAGE_ROWS.max(rows);
        let mut page = Page::new(cols, page_cap);
        for _ in 0..rows {
            page.push_blank_row();
        }
        let mut pages = VecDeque::new();
        pages.push_back(page);
        let dirty_words = usize::from(rows).div_ceil(64);
        Self {
            cols,
            rows,
            max_scrollback_pages: config.max_scrollback_pages,
            pages,
            total_rows: usize::from(rows),
            cursor_x: 0,
            cursor_y: 0,
            pending_wrap: false,
            cursor_visible: true,
            cursor_style: Style::default(),
            active_hyperlink: None,
            dirty_rows: vec![0; dirty_words],
            stream: ActionStream::new(),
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
    pub fn total_rows(&self) -> usize {
        self.total_rows
    }

    #[inline]
    pub fn scrollback_rows(&self) -> usize {
        self.total_rows.saturating_sub(usize::from(self.rows))
    }

    #[inline]
    pub fn cursor_x(&self) -> u16 {
        self.cursor_x
    }

    #[inline]
    pub fn cursor_y(&self) -> u16 {
        self.cursor_y
    }

    #[inline]
    pub fn pending_wrap(&self) -> bool {
        self.pending_wrap
    }

    #[inline]
    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    #[inline]
    pub fn cursor_sgr_style(&self) -> Style {
        self.cursor_style
    }

    #[inline]
    pub fn is_vt_ground(&self) -> bool {
        self.stream.is_ground()
    }

    /// Take and clear the active-row dirty bitset.
    pub fn take_dirty(&mut self) -> Vec<u64> {
        let out = self.dirty_rows.clone();
        self.dirty_rows.fill(0);
        out
    }

    #[inline]
    fn mark_active_dirty(&mut self, y: u16) {
        let yi = usize::from(y);
        if yi < usize::from(self.rows) {
            self.dirty_rows[yi / 64] |= 1u64 << (yi % 64);
        }
    }

    /// Feed raw VT bytes into the terminal.
    pub fn feed(&mut self, bytes: &[u8]) {
        // Temporarily swap out `self.stream` to satisfy the borrow checker with zero allocation.
        let mut stream = core::mem::take(&mut self.stream);
        stream.feed(bytes, self);
        self.stream = stream;
    }

    /// Feed raw VT bytes until one of the requested `boundaries` is reached.
    pub fn feed_until(&mut self, bytes: &[u8], boundaries: BoundarySet) -> Option<Stop> {
        let mut stream = core::mem::take(&mut self.stream);
        let stop = stream.feed_until(bytes, boundaries, self);
        self.stream = stream;
        stop
    }

    /// Configure the terminal stream's continuation byte cap (`0` disables tracking).
    /// Setting a new cap starts fresh tracking from the next feed.
    pub fn set_continuation_max_bytes(&mut self, max_bytes: usize) {
        self.stream.enable_continuation(max_bytes);
    }

    /// Return the configured continuation byte cap (`0` when disabled).
    #[inline]
    pub fn continuation_max_bytes(&self) -> usize {
        self.stream.continuation_max_bytes()
    }

    /// Return normalized continuation bytes, or `None` if tracking is disabled or broken.
    pub fn continuation_bytes(&self) -> Option<Vec<u8>> {
        self.stream.continuation_bytes()
    }

    /// Locate `(page_index, page_local_y)` for a screen-absolute row `screen_y`
    /// (`0` = oldest scrollback row, `total_rows - 1` = bottom active row).
    fn locate_screen_row(&self, screen_y: usize) -> Option<(usize, u16)> {
        if screen_y >= self.total_rows {
            return None;
        }
        // Fast path: scan from the back because active rows are near the tail.
        let mut rem_from_end = self.total_rows - 1 - screen_y;
        for (idx, page) in self.pages.iter().enumerate().rev() {
            let plen = usize::from(page.rows_len());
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
    fn locate_active_row(&self, active_y: u16) -> (usize, u16) {
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.locate_screen_row(screen_y)
            .expect("active row always exists")
    }

    /// Resolve a screen-absolute coordinate to `(&Page, page_local_y)` for grid refs.
    pub fn resolve_screen_page(&self, screen_y: usize) -> Option<(&Page, u16)> {
        let (pidx, ly) = self.locate_screen_row(screen_y)?;
        Some((self.pages[pidx].as_ref(), ly))
    }

    /// Resolve an active-area row `0..self.rows` to `(&Page, page_local_y)`.
    pub fn resolve_active_page(&self, active_y: u16) -> Option<(&Page, u16)> {
        if active_y >= self.rows {
            return None;
        }
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.resolve_screen_page(screen_y)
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

    /// Blank cell for erasures (BCE: preserves cursor background color inline).
    #[inline]
    fn blank_cell(&self) -> PackedCell {
        match self.cursor_style.bg {
            StyleColor::None => PackedCell::EMPTY,
            StyleColor::Palette(idx) => PackedCell::bg_palette(idx),
            StyleColor::Rgb(r, g, b) => PackedCell::bg_rgb(r, g, b),
        }
    }

    /// Append one blank row to the bottom of the terminal, scrolling the active area up by 1
    /// and pruning oldest scrollback pages if `max_scrollback_pages` is exceeded.
    fn scroll_up_one(&mut self) {
        let needs_new_page = self.pages.back().is_none_or(|p| !p.has_capacity());
        if needs_new_page {
            let cap = PAGE_ROWS.max(self.rows);
            self.pages.push_back(Page::new(self.cols, cap));
        }
        let blank = self.blank_cell();
        let tail = self.pages.back_mut().expect("tail page exists");
        let ly = tail.push_blank_row();
        if blank != PackedCell::EMPTY {
            tail.row_cells_mut(ly).fill(blank);
            tail.row_mut(ly).expect("row exists").set_styled(true);
        }
        tail.row_mut(ly).expect("row exists").set_dirty(true);
        self.total_rows += 1;

        // Prune oldest scrollback pages beyond page cap (always keep active rows intact).
        while self.pages.len() > self.max_scrollback_pages + 1 {
            let front_rows = usize::from(self.pages.front().map_or(0, |p| p.rows_len()));
            if self.total_rows.saturating_sub(front_rows) < usize::from(self.rows) {
                break;
            }
            self.pages.pop_front();
            self.total_rows -= front_rows;
        }

        // All active rows shifted visually.
        for y in 0..self.rows {
            self.mark_active_dirty(y);
        }
    }

    /// Clear the soft-wrap flag on a screen-absolute row `screen_y` (and clear any
    /// `SpacerHead` at its right edge to `Narrow`, matching Ghostty `rowClearWrap`).
    fn row_clear_wrap_screen(&mut self, screen_y: usize) {
        let Some((pidx, ly)) = self.locate_screen_row(screen_y) else {
            return;
        };
        let row = self.pages[pidx].row_mut(ly).expect("row");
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
    fn row_clear_wrap(&mut self, active_y: u16) {
        let screen_y = self.scrollback_rows() + usize::from(active_y);
        self.row_clear_wrap_screen(screen_y);
    }

    /// Clear `wrap_continuation` on `active_y` (matching Ghostty `rowClearWrapContinuation`).
    fn row_clear_wrap_continuation(&mut self, active_y: u16) {
        let (pidx, ly) = self.locate_active_row(active_y);
        let row = self.pages[pidx].row_mut(ly).expect("row");
        if !row.wrap_continuation() {
            return;
        }
        row.set_wrap_continuation(false);
        row.set_dirty(true);
        self.mark_active_dirty(active_y);
    }

    /// Clear stale `SpacerHead` at the end of the previous row when overwriting a
    /// wrapped wide character at columns 0 or 1 (matching Ghostty `Terminal.writeCell`).
    fn clear_prev_row_spacer_head(&mut self, active_y: u16) {
        if active_y == 0 {
            return;
        }
        let (pidx, ly) = self.locate_active_row(active_y - 1);
        let cols = usize::from(self.cols);
        let cells = self.pages[pidx].row_cells_mut(ly);
        if cols > 0 && cells[cols - 1].wide() == CellWide::SpacerHead {
            cells[cols - 1].set_wide(CellWide::Narrow);
            self.pages[pidx].row_mut(ly).expect("row").set_dirty(true);
            self.mark_active_dirty(active_y - 1);
        }
    }

    /// Scroll the active area down by `n` rows (inserting blank lines at the top of active area).
    fn scroll_down(&mut self, n: u16) {
        let count = n.min(self.rows);
        if count == 0 {
            return;
        }
        let blank = self.blank_cell();
        // Shift rows downward within active area.
        for y in (count..self.rows).rev() {
            let src_y = y - count;
            let (sp, sly) = self.locate_active_row(src_y);
            let (dp, dly) = self.locate_active_row(y);
            let src_row = self.pages[sp].row(sly).expect("src row");
            let mut src_cells: Vec<PackedCell> = self.pages[sp].row_cells(sly).to_vec();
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
            dst_page.row_cells_mut(dly).copy_from_slice(&src_cells);
            let drow = dst_page.row_mut(dly).expect("dst row");
            let start = drow.cell_start() as u64;
            drow.0 = start | (src_row.0 & !0xFFFF_FFFF) | PackedRow::DIRTY_BIT;
            self.mark_active_dirty(y);
        }
        // Clear top `count` rows.
        for y in 0..count {
            let (dp, dly) = self.locate_active_row(y);
            let dst_page = &mut self.pages[dp];
            dst_page.row_cells_mut(dly).fill(blank);
            let drow = dst_page.row_mut(dly).expect("dst row");
            drow.clear_flags_keep_cells();
            if blank != PackedCell::EMPTY {
                drow.set_styled(true);
            }
            self.mark_active_dirty(y);
        }
        // Match Ghostty `Terminal.insertLines` wrap-boundary repair:
        // - The row above active row 0 (last scrollback row, if any) now precedes a blank row.
        let sb = self.scrollback_rows();
        if sb > 0 {
            self.row_clear_wrap_screen(sb - 1);
        }
        // - The first moved row now follows a blank row.
        if count < self.rows {
            self.row_clear_wrap_continuation(count);
        }
        // - The rows that followed the new bottom row were pushed out of the region.
        self.row_clear_wrap(self.rows - 1);
    }

    /// Move cursor down one line, scrolling if at the bottom row.
    #[inline]
    fn linefeed(&mut self) {
        self.pending_wrap = false;
        if self.cursor_y + 1 < self.rows {
            self.cursor_y += 1;
        } else {
            self.scroll_up_one();
        }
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

    /// Perform soft-wrap from the current row onto the next line.
    fn perform_wrap(&mut self) {
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        self.pages[pidx].row_mut(ly).expect("row").set_wrap(true);
        self.mark_active_dirty(self.cursor_y);

        if self.cursor_y + 1 < self.rows {
            self.cursor_y += 1;
        } else {
            self.scroll_up_one();
        }
        let (npidx, nly) = self.locate_active_row(self.cursor_y);
        self.pages[npidx]
            .row_mut(nly)
            .expect("next row")
            .set_wrap_continuation(true);
        self.cursor_x = 0;
        self.pending_wrap = false;
    }

    fn print_char(&mut self, ch: char) {
        let cp = ch as u32;
        let width = codepoint_width(cp);
        if width == 0 {
            // Attach zero-width combining marks to the preceding cell (Ghostty Terminal.print).
            let left: u16 = if self.pending_wrap { 0 } else { 1 };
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
                self.pages[pidx].row_mut(ly).expect("row").set_dirty(true);
                self.mark_active_dirty(self.cursor_y);
            }
            return;
        }
        if width == 2 && self.cols < 2 {
            // 1-column terminal cannot fit a 2-cell glyph; ignore.
            return;
        }

        if self.pending_wrap {
            self.perform_wrap();
        }

        let blank = self.blank_cell();

        if width == 2 && self.cursor_x + 1 >= self.cols {
            // Wide char at right margin: place SpacerHead at last column and wrap.
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let style_id = self.pages[pidx].intern_style(self.cursor_style);
            let x = usize::from(self.cursor_x);
            self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_prev = Self::fixup_wide_overwrite(cells, x, CellWide::SpacerHead, blank);
            cells[x] = PackedCell::spacer_head(style_id);
            let row = self.pages[pidx].row_mut(ly).expect("row");
            if style_id != 0 || blank != PackedCell::EMPTY {
                row.set_styled(true);
            }
            row.set_dirty(true);
            if clear_prev {
                self.clear_prev_row_spacer_head(self.cursor_y);
            }
            self.perform_wrap();
        }

        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let style_id = self.pages[pidx].intern_style(self.cursor_style);
        let link_id = match &self.active_hyperlink {
            Some(h) => self.pages[pidx].intern_hyperlink(h.id.as_deref(), &h.uri),
            None => 0,
        };
        let x = usize::from(self.cursor_x);
        if width == 2 {
            self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            self.pages[pidx].clear_cell_extras(self.cursor_x + 1, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_prev_0 = Self::fixup_wide_overwrite(cells, x, CellWide::Wide, blank);
            let clear_prev_1 =
                Self::fixup_wide_overwrite(cells, x + 1, CellWide::SpacerTail, blank);
            cells[x] = PackedCell::codepoint(cp, style_id, CellWide::Wide);
            cells[x + 1] = PackedCell::spacer_tail(style_id);
            if link_id != 0 {
                self.pages[pidx].set_cell_hyperlink(self.cursor_x, ly, link_id);
                self.pages[pidx].set_cell_hyperlink(self.cursor_x + 1, ly, link_id);
            }
            let row = self.pages[pidx].row_mut(ly).expect("row");
            if style_id != 0 || blank != PackedCell::EMPTY {
                row.set_styled(true);
            }
            row.set_dirty(true);
            if clear_prev_0 || clear_prev_1 {
                self.clear_prev_row_spacer_head(self.cursor_y);
            }
            self.mark_active_dirty(self.cursor_y);
            if self.cursor_x + 2 >= self.cols {
                self.cursor_x = self.cols - 1;
                self.pending_wrap = true;
            } else {
                self.cursor_x += 2;
            }
        } else {
            self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_prev = Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank);
            cells[x] = PackedCell::codepoint(cp, style_id, CellWide::Narrow);
            if link_id != 0 {
                self.pages[pidx].set_cell_hyperlink(self.cursor_x, ly, link_id);
            }
            let row = self.pages[pidx].row_mut(ly).expect("row");
            if style_id != 0 || blank != PackedCell::EMPTY {
                row.set_styled(true);
            }
            row.set_dirty(true);
            if clear_prev {
                self.clear_prev_row_spacer_head(self.cursor_y);
            }
            self.mark_active_dirty(self.cursor_y);
            if self.cursor_x + 1 >= self.cols {
                self.pending_wrap = true;
            } else {
                self.cursor_x += 1;
            }
        }
    }

    fn erase_row_range(&mut self, active_y: u16, start_x: u16, end_x_excl: u16, reset_wrap: bool) {
        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(active_y);
        let s = usize::from(start_x.min(self.cols));
        let e = usize::from(end_x_excl.min(self.cols));
        if s >= e {
            return;
        }
        self.pages[pidx].clear_row_extras(ly, s as u16, e as u16);
        let cells = self.pages[pidx].row_cells_mut(ly);
        if s > 0 && cells[s].wide() == CellWide::SpacerTail && cells[s - 1].wide() == CellWide::Wide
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
        let row = self.pages[pidx].row_mut(ly).expect("row");
        if blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        if reset_wrap {
            row.set_wrap(false);
        }
        if s == 0 && e == usize::from(self.cols) && reset_wrap {
            row.set_wrap_continuation(false);
        }
        row.set_dirty(true);
        if reset_wrap && active_y + 1 < self.rows {
            self.row_clear_wrap_continuation(active_y + 1);
        }
        self.mark_active_dirty(active_y);
    }

    fn erase_display(&mut self, mode: u16) {
        match mode {
            0 => {
                // Cursor to end of display.
                self.pending_wrap = false;
                self.erase_row_range(self.cursor_y, self.cursor_x, self.cols, true);
                for y in (self.cursor_y + 1)..self.rows {
                    self.erase_row_range(y, 0, self.cols, true);
                }
            }
            1 => {
                // Start of display to cursor inclusive.
                self.pending_wrap = false;
                for y in 0..self.cursor_y {
                    self.erase_row_range(y, 0, self.cols, true);
                }
                self.erase_row_range(self.cursor_y, 0, self.cursor_x + 1, false);
            }
            2 => {
                // Entire active display.
                self.pending_wrap = false;
                for y in 0..self.rows {
                    self.erase_row_range(y, 0, self.cols, true);
                }
            }
            3 => {
                // Erase scrollback history (keep active rows; Ghostty preserves pending_wrap).
                let active_cells: Vec<(PackedRow, Vec<PackedCell>, StyleSet)> = (0..self.rows)
                    .map(|y| {
                        let (pidx, ly) = self.locate_active_row(y);
                        let p = &self.pages[pidx];
                        (
                            p.row(ly).expect("row"),
                            p.row_cells(ly).to_vec(),
                            p.styles.clone(),
                        )
                    })
                    .collect();
                let cap = PAGE_ROWS.max(self.rows);
                let mut fresh = Page::new(self.cols, cap);
                for (old_row, old_cells, old_styles) in active_cells {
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
                    let drow = fresh.row_mut(ly).expect("row");
                    let start = drow.cell_start() as u64;
                    drow.0 = start | (old_row.0 & !0xFFFF_FFFF) | PackedRow::DIRTY_BIT;
                }
                self.pages.clear();
                self.pages.push_back(fresh);
                self.total_rows = usize::from(self.rows);
            }
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: u16) {
        match mode {
            0 => {
                self.pending_wrap = false;
                self.erase_row_range(self.cursor_y, self.cursor_x, self.cols, true);
            }
            1 => {
                self.pending_wrap = false;
                self.erase_row_range(self.cursor_y, 0, self.cursor_x + 1, false);
            }
            2 => {
                self.pending_wrap = false;
                self.erase_row_range(self.cursor_y, 0, self.cols, true);
            }
            _ => {}
        }
    }

    fn apply_sgr_attributes(&mut self, sgr: SetAttributes<'_>) {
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
                let row = page.row(ly).expect("row");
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
                    if cp == 0 {
                        s.push(' ');
                    } else {
                        has_text = true;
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
    fn print_ascii_run(&mut self, bytes: &[u8]) {
        let mut offset = 0;
        let cols = usize::from(self.cols);

        while offset < bytes.len() {
            if self.pending_wrap {
                self.perform_wrap();
            }

            let blank = self.blank_cell();
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            let style_id = self.pages[pidx].intern_style(self.cursor_style);
            let link_id = match &self.active_hyperlink {
                Some(h) => self.pages[pidx].intern_hyperlink(h.id.as_deref(), &h.uri),
                None => 0,
            };
            let style_bits = (style_id as u64) << 26;
            let start_x = usize::from(self.cursor_x);
            let avail = cols - start_x;
            let run = avail.min(bytes.len() - offset);
            let end_x = start_x + run;

            self.pages[pidx].clear_row_extras(ly, start_x as u16, end_x as u16);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let mut clear_prev = false;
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
            }

            let dst = &mut cells[start_x..end_x];
            let src = &bytes[offset..offset + run];
            for (cell, &b) in dst.iter_mut().zip(src.iter()) {
                *cell = PackedCell(((b as u64) << 2) | style_bits);
            }

            if link_id != 0 {
                for x in start_x..end_x {
                    self.pages[pidx].set_cell_hyperlink(x as u16, ly, link_id);
                }
            }

            let row = self.pages[pidx].row_mut(ly).expect("row");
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

impl ActionHandler for Terminal {
    #[inline]
    fn handle(&mut self, action: Action<'_>) {
        match action {
            Action::Print(ch) => self.print_char(ch),
            Action::PrintAscii(bytes) => self.print_ascii_run(bytes),
            Action::Backspace => {
                self.pending_wrap = false;
                self.cursor_x = self.cursor_x.saturating_sub(1);
            }
            Action::HorizontalTab(n) => {
                for _ in 0..n {
                    let next_tab = ((self.cursor_x / 8) + 1).saturating_mul(8);
                    self.cursor_x = next_tab.min(self.cols - 1);
                }
            }
            Action::Linefeed | Action::Index => self.linefeed(),
            Action::CarriageReturn => {
                self.pending_wrap = false;
                self.cursor_x = 0;
            }
            Action::NextLine => {
                self.cursor_x = 0;
                self.linefeed();
            }
            Action::ReverseIndex => {
                if self.cursor_y > 0 {
                    self.pending_wrap = false;
                    self.cursor_y -= 1;
                } else {
                    self.scroll_down(1);
                }
            }
            Action::CursorUp(n) => {
                self.pending_wrap = false;
                self.cursor_y = self.cursor_y.saturating_sub(n.max(1));
            }
            Action::CursorDown(n) => {
                self.pending_wrap = false;
                self.cursor_y = self.cursor_y.saturating_add(n.max(1)).min(self.rows - 1);
            }
            Action::CursorRight(n) => {
                self.pending_wrap = false;
                self.cursor_x = self.cursor_x.saturating_add(n.max(1)).min(self.cols - 1);
            }
            Action::CursorLeft(n) => {
                self.pending_wrap = false;
                self.cursor_x = self.cursor_x.saturating_sub(n.max(1));
            }
            Action::CursorCol(col) => {
                self.pending_wrap = false;
                self.cursor_x = col.max(1).saturating_sub(1).min(self.cols - 1);
            }
            Action::CursorRow(row) => {
                self.pending_wrap = false;
                self.cursor_y = row.max(1).saturating_sub(1).min(self.rows - 1);
            }
            Action::CursorColRelative(n) => {
                self.pending_wrap = false;
                self.cursor_x = self.cursor_x.saturating_add(n.max(1)).min(self.cols - 1);
            }
            Action::CursorRowRelative(n) => {
                self.pending_wrap = false;
                self.cursor_y = self.cursor_y.saturating_add(n.max(1)).min(self.rows - 1);
            }
            Action::CursorPos { row, col } => {
                self.pending_wrap = false;
                self.cursor_y = row.max(1).saturating_sub(1).min(self.rows - 1);
                self.cursor_x = col.max(1).saturating_sub(1).min(self.cols - 1);
            }
            Action::EraseDisplayBelow { .. } => self.erase_display(0),
            Action::EraseDisplayAbove { .. } => self.erase_display(1),
            Action::EraseDisplayComplete { .. } => self.erase_display(2),
            Action::EraseDisplayScrollback { .. } => self.erase_display(3),
            Action::EraseLineRight { .. } => self.erase_line(0),
            Action::EraseLineLeft { .. } => self.erase_line(1),
            Action::EraseLineComplete { .. } => self.erase_line(2),
            Action::EraseChars(n) => {
                self.pending_wrap = false;
                let count = n.clamp(1, usize::from(self.cols)) as u16;
                let end = self.cursor_x.saturating_add(count).min(self.cols);
                self.erase_row_range(self.cursor_y, self.cursor_x, end, false);
            }
            Action::ScrollUp(n) => {
                for _ in 0..n.max(1) {
                    self.scroll_up_one();
                }
            }
            Action::ScrollDown(n) => {
                let count = n.clamp(1, usize::from(self.rows)) as u16;
                self.scroll_down(count);
            }
            Action::SetAttributes(sgr) => self.apply_sgr_attributes(sgr),
            Action::StartHyperlink { id, uri } => {
                if uri.is_empty() || uri.len() > MAX_HYPERLINK_URI_LEN {
                    self.active_hyperlink = None;
                } else {
                    self.active_hyperlink = Some(HyperlinkEntry {
                        id: id.filter(|b| !b.is_empty()).map(|b| b.into()),
                        uri: uri.into(),
                    });
                }
            }
            Action::EndHyperlink => {
                self.active_hyperlink = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_world_with_sgr_formats_plain() {
        let mut t = Terminal::new(Config::new(80, 24));
        t.feed(b"Hello, \x1b[1;32mworld\x1b[0m!\r\n");
        assert_eq!(
            String::from_utf8(t.format_plain(true, false)).unwrap(),
            "Hello, world!"
        );
        assert_eq!(t.cursor_x(), 0);
        assert_eq!(t.cursor_y(), 1);
        let style = t.active_cell_style(7, 0).unwrap();
        assert_eq!(style.fg, StyleColor::Palette(2));
        assert_ne!(style.flags & style_flags::BOLD, 0);
        let plain_style = t.active_cell_style(0, 0).unwrap();
        assert!(plain_style.is_default());
    }

    #[test]
    fn pending_wrap_and_autowrap() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"abcde");
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(t.cursor_y(), 0);
        assert!(t.pending_wrap());
        t.feed(b"f");
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(t.cursor_y(), 1);
        assert!(!t.pending_wrap());
        assert_eq!(
            String::from_utf8(t.format_plain(true, false)).unwrap(),
            "abcde\nf"
        );
        assert_eq!(
            String::from_utf8(t.format_plain(true, true)).unwrap(),
            "abcdef"
        );
    }

    #[test]
    fn wide_char_wraps_at_right_margin() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed("abcd中".as_bytes());
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        assert_eq!(t.active_cell(0, 1).unwrap().wide(), CellWide::Wide);
        assert_eq!(t.active_cell(1, 1).unwrap().wide(), CellWide::SpacerTail);
        assert_eq!(t.cursor_x(), 2);
        assert_eq!(t.cursor_y(), 1);
        assert_eq!(
            String::from_utf8(t.format_plain(true, true)).unwrap(),
            "abcd中"
        );
    }

    #[test]
    fn cursor_movement_and_erase() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"0123456789\r\nabcdefghij\x1b[1;5H\x1b[K");
        assert_eq!(
            String::from_utf8(t.format_plain(true, false)).unwrap(),
            "0123\nabcdefghij"
        );
        t.feed(b"\x1b[2;3H\x1b[1K");
        assert_eq!(
            String::from_utf8(t.format_plain(true, false)).unwrap(),
            "0123\n   defghij"
        );
    }

    #[test]
    fn sgr_256_and_truecolor_semicolon_and_colon() {
        let mut t = Terminal::new(Config::new(20, 4));
        t.feed(b"\x1b[38;5;196;48;2;10;20;30mA\x1b[4:3;58:2::1:2:3mB");
        let a = t.active_cell_style(0, 0).unwrap();
        assert_eq!(a.fg, StyleColor::Palette(196));
        assert_eq!(a.bg, StyleColor::Rgb(10, 20, 30));
        let b = t.active_cell_style(1, 0).unwrap();
        assert_eq!(b.underline(), 3);
        assert_eq!(b.underline_color, StyleColor::Rgb(1, 2, 3));
    }

    #[test]
    fn scrollback_is_capped_by_page_count() {
        let mut t = Terminal::new(Config {
            cols: 10,
            rows: 4,
            max_scrollback_pages: 2,
        });
        for i in 0..1500 {
            t.feed(format!("line {i}\r\n").as_bytes());
        }
        assert!(t.pages.len() <= 3);
        assert!(t.scrollback_rows() > 0);
    }

    #[test]
    fn wide_overwrite_preserves_bce_and_clears_prev_spacer_head() {
        let mut t = Terminal::new(Config::new(5, 3));
        // Place a wrapped wide char: SpacerHead at (4,0), Wide at (0,1), SpacerTail at (1,1).
        t.feed("\x1b[48;2;200;100;50mabcd日".as_bytes());
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        // Backspace onto SpacerTail at (1,1) and overwrite with 'U' (ASCII fast path).
        t.feed(b"\x08U");
        // Companion head at (0,1) must be BCE blank with inline RGB bg (200, 100, 50).
        let cleared = t.active_cell(0, 1).unwrap();
        assert_eq!(cleared, PackedCell::bg_rgb(200, 100, 50));
        // Stale SpacerHead at (4,0) must have been cleared to Narrow, preserving style.
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::Narrow);
    }

    #[test]
    fn ht_and_top_ri_preserve_pending_wrap() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"abcde");
        assert!(t.pending_wrap());
        t.feed(b"\t");
        assert!(t.pending_wrap());
        t.feed(b"\x1bM");
        assert!(t.pending_wrap());
        t.feed(b"\x1b[3J");
        assert!(t.pending_wrap());
        // RI when y > 0 moves cursor up and clears pending_wrap.
        t.feed(b"\x1b[2;5Ha");
        assert!(t.pending_wrap());
        t.feed(b"\x1bM");
        assert!(!t.pending_wrap());
    }

    #[test]
    fn scroll_down_clears_bottom_row_wrap() {
        let mut t = Terminal::new(Config::new(5, 3));
        // Fill rows 0, 1, 2 with soft wraps.
        t.feed(b"aaaaabbbbbccccc");
        // Move to row 0 and RI (scroll_down(1)): row 1 shifts to row 2 (bottom)
        // and loses its continuation row, so row 2 must have wrap=false.
        t.feed(b"\x1b[1;1H\x1bM");
        let (p, ly) = t.resolve_active_page(2).unwrap();
        assert!(!p.row(ly).unwrap().wrap());
    }

    #[test]
    fn page_graphemes_hyperlinks_and_protection_respect_bounds() {
        let mut p = Page::new(10, 4);
        let y = p.push_blank_row();
        p.row_cells_mut(y)[0] =
            PackedCell::codepoint(b'e' as u32, 0, CellWide::Narrow).with_protected(true);
        assert!(p.cell(0, y).unwrap().is_protected());
        assert!(p.append_grapheme(0, y, 0x0301));
        assert!(p.cell(0, y).unwrap().has_grapheme());
        assert!(p.row(y).unwrap().grapheme());
        assert_eq!(p.cell_graphemes(0, y), Some(&[0x0301][..]));

        // Cap grapheme suffix length at MAX_GRAPHEME_SUFFIX_LEN.
        for _ in 0..100 {
            let _ = p.append_grapheme(0, y, 0x0302);
        }
        assert_eq!(
            p.cell_graphemes(0, y).unwrap().len(),
            MAX_GRAPHEME_SUFFIX_LEN
        );

        let link_id = p.intern_hyperlink(Some(b"id1"), b"https://example.com");
        assert_ne!(link_id, 0);
        assert_eq!(
            p.intern_hyperlink(Some(b"id1"), b"https://example.com"),
            link_id
        );
        p.set_cell_hyperlink(0, y, link_id);
        assert!(p.cell(0, y).unwrap().has_hyperlink());
        assert!(p.row(y).unwrap().hyperlink());
        assert_eq!(
            p.cell_hyperlink_uri(0, y),
            Some(&b"https://example.com"[..])
        );

        // Moving within a row migrates both grapheme and hyperlink metadata.
        p.move_cell_within_row(y, 0, 3);
        assert_eq!(
            p.cell_graphemes(3, y).unwrap().len(),
            MAX_GRAPHEME_SUFFIX_LEN
        );
        assert_eq!(
            p.cell_hyperlink_uri(3, y),
            Some(&b"https://example.com"[..])
        );
    }
}
