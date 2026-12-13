//! Page-based terminal grid, SGR style interning, and prototype terminal state.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! Uses safe Rust (`Box<Page>` + `Vec`/index storage) with Ghostty-exact 64-bit
//! `PackedCell` and `PackedRow` bit layouts so `nd7term-vt-abi` can expose
//! stable page pointers in `GhosttyGridRef.node`. See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::action::{
    Action, ActionHandler, ActionStream, CursorStyle, DeviceAttributesReq, DeviceStatus,
    DeviceStatusRequest, Margin, Mode, ModifyKeyFormat, ProtectedMode, ResizeWindow, SetAttributes,
    SizeReportStyle as ActionSizeReportStyle, XtChecksumFlags, XtChecksumRequest,
};
use crate::charsets::{CharsetState, map_codepoint};
use crate::clipboard::{
    Base64Padding, ClipboardContent, ClipboardLocation, ClipboardReadReply, ClipboardReadRequest,
    ClipboardWriteReply, ClipboardWriteRequest, KITTY_MAX_READ_MIMES, KITTY_TARGETS_MIME,
    KittyClipboardOp, KittyClipboardStatus, KittyGrantDir, KittyGrants, KittyMetadata,
    KittyMetadataParse, KittyWriteError, KittyWriteState, OwnedClipboardContent,
    base64_decode_strict, base64_encode_into, encode_kitty_read_success, encode_kitty_response,
    is_text_mime,
};
use crate::color::{DynamicPalette, DynamicRgb, Palette, Rgb};
use crate::modes::{ModeReport, ModeReportState, ModeState, ModeTag};
use crate::osc::{
    ColorRequest, ColorTarget, ProgressState, Terminator as OscTerminator, base64_decode,
};
use crate::parser::Dcs;
use crate::selection::{ScreenPoint, Selection, TrackedSelection};
use crate::sgr::{Attribute as SgrAttribute, Rgb as SgrRgb};
use crate::size_report::{self, Size as SizeReportSize, Style as SizeReportStyle};
use crate::stream::{BoundarySet, Stop};
use crate::tabstops::{DEFAULT_INTERVAL as TABSTOP_INTERVAL, Tabstops};
use crate::unicode::{
    BreakState, GraphemeBreak, GraphemeWidthEffect, codepoint_width, grapheme_break,
    grapheme_width_effect, properties as unicode_properties,
};

/// Default rows allocated per standard page.
pub const PAGE_ROWS: u16 = 256;

/// Default maximum scrollback bytes (matching Ghostty `Terminal.Options.max_scrollback_bytes`).
pub const DEFAULT_MAX_SCROLLBACK_BYTES: usize = 10_000;

/// Default maximum scrollback pages cap when `scrollback_max_bytes` is unset.
pub const DEFAULT_MAX_SCROLLBACK_PAGES: usize = 64;

/// Maximum suffix codepoints stored per cell in a grapheme cluster (matching Ghostty's cap).
pub const MAX_GRAPHEME_SUFFIX_LEN: usize = 64;

/// Maximum OSC 8 hyperlink URI length stored per page (matching Ghostty's cap).
pub const MAX_HYPERLINK_URI_LEN: usize = 2048;

/// Maximum distinct interned hyperlinks per page (prevents unbounded growth).
pub const MAX_PAGE_HYPERLINKS: usize = 65_535;

/// Maximum terminfo name length accepted by `set_terminfo_name` (matches Ghostty).
pub const MAX_TERMINFO_NAME_BYTES: usize = 128;

/// Default maximum decoded Kitty clipboard write size (64 MiB, matches Ghostty).
pub const DEFAULT_CLIPBOARD_WRITE_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Maximum buffered DCS payload bytes (DECRQSS / XTGETTCAP).
const MAX_DCS_BYTES: usize = 4096;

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
#[repr(transparent)]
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
    pub const fn bg_palette_index(self) -> u8 {
        ((self.0 >> 2) & 0xFF) as u8
    }

    #[inline]
    pub const fn bg_rgb_components(self) -> (u8, u8, u8) {
        let rgb = (self.0 >> 2) & 0xFF_FFFF;
        (
            (rgb & 0xFF) as u8,
            ((rgb >> 8) & 0xFF) as u8,
            ((rgb >> 16) & 0xFF) as u8,
        )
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
    pub fn clear_codepoint(&mut self) {
        if self.content_tag() <= 1 {
            self.0 &= !(0x001F_FFFFu64 << 2);
        }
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
    pub const fn with_semantic_content(self, v: u8) -> Self {
        Self((self.0 & !Self::SEMANTIC_MASK) | (((v & 0x3) as u64) << Self::SEMANTIC_SHIFT))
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
#[repr(transparent)]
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
    pub const fn dirty(self) -> bool {
        (self.0 & Self::DIRTY_BIT) != 0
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
    serial: u64,
    cols: u16,
    rows_cap: u16,
    next_cell_row: u16,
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
        Self::with_serial(cols, rows_cap, 1)
    }

    /// Allocate a new page with an explicit monotonic `serial`.
    pub fn with_serial(cols: u16, rows_cap: u16, serial: u64) -> Box<Self> {
        let total_cells = usize::from(cols) * usize::from(rows_cap);
        Box::new(Self {
            serial: serial.max(1),
            cols,
            rows_cap,
            next_cell_row: 0,
            rows: Vec::with_capacity(usize::from(rows_cap)),
            cells: vec![PackedCell::EMPTY; total_cells],
            styles: StyleSet::new(),
            graphemes: HashMap::new(),
            hyperlinks: Vec::new(),
            hyperlink_index: HashMap::new(),
            cell_hyperlinks: HashMap::new(),
        })
    }

    #[inline]
    pub fn serial(&self) -> u64 {
        self.serial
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
        self.next_cell_row < self.rows_cap
    }

    /// Allocated virtual byte footprint of this page's cell, row, and style buffers.
    #[inline]
    pub fn virtual_bytes(&self) -> u64 {
        let cells = self.cells.capacity().saturating_mul(8);
        let rows = self.rows.capacity().saturating_mul(8);
        let styles = self
            .styles
            .styles
            .len()
            .saturating_mul(core::mem::size_of::<Style>());
        (cells + rows + styles) as u64
    }

    /// Estimated resident byte footprint of live rows in this page (`<= virtual_bytes()`).
    #[inline]
    pub fn resident_bytes(&self) -> u64 {
        let cells = self
            .rows
            .len()
            .saturating_mul(usize::from(self.cols))
            .saturating_mul(8);
        let rows = self.rows.len().saturating_mul(8);
        let styles = self
            .styles
            .styles
            .len()
            .saturating_mul(core::mem::size_of::<Style>());
        ((cells + rows + styles) as u64).min(self.virtual_bytes())
    }

    /// Push a blank row onto the page, returning its page-local row index.
    #[inline]
    pub fn push_blank_row(&mut self) -> u16 {
        let slot = self.next_cell_row;
        self.next_cell_row += 1;
        let start = usize::from(slot) * usize::from(self.cols);
        let y = self.rows.len() as u16;
        self.rows.push(PackedRow::new(start as u32));
        y
    }

    /// Drop `count` oldest rows from the front of this page, freeing their grapheme/hyperlink entries.
    pub fn drop_front_rows(&mut self, count: usize) {
        let n = count.min(self.rows.len());
        if n == 0 {
            return;
        }
        for y in 0..n {
            let row = self.rows[y];
            if row.grapheme() || row.hyperlink() {
                let start = row.cell_start();
                for col in 0..usize::from(self.cols) {
                    let idx = start + col;
                    if row.grapheme() {
                        self.graphemes.remove(&idx);
                    }
                    if row.hyperlink() {
                        self.cell_hyperlinks.remove(&idx);
                    }
                }
            }
        }
        self.rows.drain(0..n);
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
        if !self.cells[idx].has_grapheme() {
            self.graphemes.remove(&idx);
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
        if self.hyperlinks.len() >= MAX_PAGE_HYPERLINKS {
            return 0;
        }
        self.hyperlinks.push(key.clone());
        let link_id = self.hyperlinks.len() as u32;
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
        let slot = usize::try_from(link_id.checked_sub(1)?).ok()?;
        self.hyperlinks.get(slot)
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
            self.cells[idx].set_grapheme(false);
        }
        if cell.has_hyperlink() {
            self.cell_hyperlinks.remove(&idx);
            self.cells[idx].set_hyperlink(false);
        }
    }

    /// Clear side-table metadata for `start_x..end_x` in row `y` if the row has
    /// any grapheme or hyperlink flag set. Zero-cost on plain rows.
    #[inline]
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

/// 0-indexed inclusive scrolling region margins (`DECSTBM` + `DECSLRM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollingRegion {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}

impl ScrollingRegion {
    #[inline]
    pub const fn full(cols: u16, rows: u16) -> Self {
        Self {
            top: 0,
            bottom: rows.saturating_sub(1),
            left: 0,
            right: cols.saturating_sub(1),
        }
    }

    #[inline]
    pub const fn has_left_right(&self, cols: u16) -> bool {
        self.left > 0 || self.right < cols.saturating_sub(1)
    }

    #[inline]
    pub const fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// Saved cursor state for `DECSC` / `DECRC` (`ESC 7` / `ESC 8`) and `SCOSC` / `SCORC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SavedCursor {
    x: u16,
    y: u16,
    style: Style,
    protected: bool,
    pending_wrap: bool,
    origin: bool,
    charset: CharsetState,
}

/// Maximum buffered reply bytes retained by [`ReplyCollector`].
pub const MAX_REPLY_BUFFER_BYTES: usize = 64 * 1024;

/// Device attributes payload used to answer DA1 / DA2 / DA3 queries
/// (matching Ghostty `src/terminal/device_attributes.zig`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceAttributes {
    pub primary_conformance_level: u16,
    pub primary_features: Vec<u16>,
    pub secondary_device_type: u16,
    pub secondary_firmware_version: u16,
    pub secondary_rom_cartridge: u16,
    pub tertiary_unit_id: u32,
}

impl Default for DeviceAttributes {
    fn default() -> Self {
        Self {
            primary_conformance_level: 62, // VT220
            primary_features: vec![22],    // ANSI color
            secondary_device_type: 1,      // VT220
            secondary_firmware_version: 0,
            secondary_rom_cartridge: 0,
            tertiary_unit_id: 0,
        }
    }
}

impl DeviceAttributes {
    /// Encode a DA1 / DA2 / DA3 reply sequence into `out`.
    pub fn encode(&self, req: DeviceAttributesReq) -> Vec<u8> {
        use core::fmt::Write;
        let mut s = String::new();
        match req {
            DeviceAttributesReq::Primary => {
                let _ = write!(s, "\x1b[?{}", self.primary_conformance_level);
                for &f in &self.primary_features {
                    let _ = write!(s, ";{f}");
                }
                s.push('c');
            }
            DeviceAttributesReq::Secondary => {
                let _ = write!(
                    s,
                    "\x1b[>{};{};{}c",
                    self.secondary_device_type,
                    self.secondary_firmware_version,
                    self.secondary_rom_cartridge
                );
            }
            DeviceAttributesReq::Tertiary => {
                let _ = write!(s, "\x1bP!|{:08X}\x1b\\", self.tertiary_unit_id);
            }
        }
        s.into_bytes()
    }
}

/// Color scheme reported in response to `CSI ? 996 n` (matching `GhosttyColorScheme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

/// Program status state (OSC 7501, matches `GhosttyProgramStatusState`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramStatusState {
    Idle = 0,
    Working = 1,
    Done = 2,
    Blocked = 3,
    Error = 4,
    Clear = 5,
}

/// Program status kind (OSC 7501, matches `GhosttyProgramStatusKind`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProgramStatusKind {
    #[default]
    None = 0,
    Permission = 1,
    Question = 2,
    Auth = 3,
}

/// Parsed OSC 7501 program status report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStatusReport {
    pub state: ProgramStatusState,
    pub kind: ProgramStatusKind,
    pub progress: i8,
    pub id: Vec<u8>,
    pub app: Vec<u8>,
    pub title: Vec<u8>,
    pub message: Vec<u8>,
}

/// Semantic prompt callback event kind (OSC 133, matches `GhosttySemanticPromptKind`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticPromptKind {
    PromptStart = 1,
    InputStart = 2,
    OutputStart = 3,
    CommandEnd = 4,
}

/// Semantic prompt kind option (`k=i|r|c|s`, matches `GhosttySemanticPromptPromptKind`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SemanticPromptPromptKind {
    #[default]
    Primary = 0,
    Right = 1,
    Continuation = 2,
    Secondary = 3,
}

/// Parsed OSC 133 semantic prompt event surfaced to embedder callbacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPromptEvent {
    pub kind: SemanticPromptKind,
    pub prompt_kind: SemanticPromptPromptKind,
    pub exit_code: Option<i32>,
    pub command: Vec<u8>,
    pub error: Vec<u8>,
}

/// Embedder effect callbacks invoked synchronously during [`Terminal::feed_with_effects`].
pub trait Effects {
    /// Write PTY response bytes generated by terminal queries (DA, DSR, DECRQM, XTVERSION, etc.).
    fn write_pty(&mut self, _bytes: &[u8]) {}

    /// True if a PTY response sink is installed (used to skip formatting when absent).
    fn has_write_pty(&self) -> bool {
        false
    }

    /// Return the version string for `XTVERSION` (`CSI > q`). Returning `None` or an empty
    /// string reports Ghostty's default `"libghostty"`.
    fn xtversion(&mut self) -> Option<String> {
        None
    }

    /// Return device attributes for `DA1`/`DA2`/`DA3` (`CSI c`, `CSI > c`, `CSI = c`).
    /// Returning `None` silently ignores DA queries (matching Ghostty).
    fn device_attributes(&mut self) -> Option<DeviceAttributes> {
        None
    }

    /// Return answerback bytes for `ENQ` (`0x05`). Empty or `>= 256` bytes are ignored.
    fn enquiry(&mut self) -> Option<Vec<u8>> {
        None
    }

    /// Return current color scheme for `CSI ? 996 n`. `None` silently ignores the query.
    fn color_scheme(&mut self) -> Option<ColorScheme> {
        None
    }

    /// Notify embedder of `BEL` (`0x07`).
    fn bell(&mut self) {}

    /// Return current terminal cell/pixel size for mode 2048 and `CSI 14/16/18/19 t`.
    fn size(&mut self) -> Option<SizeReportSize> {
        None
    }

    /// Notify embedder when synchronized output (mode 2026) begins or ends.
    fn render_hold(&mut self, _held: bool) {}

    /// Notify embedder of XTWINOPS window resize request (`CSI 8 ; rows ; cols t`).
    fn resize_window(&mut self, _req: ResizeWindow) {}

    /// Terminal window title changed via OSC 0 / OSC 2.
    fn title_changed(&mut self, _title: &str) {}

    /// Terminal working directory changed via OSC 7.
    fn pwd_changed(&mut self, _pwd: &str) {}

    /// Full terminal reset (`RIS`, `ESC c`) occurred.
    fn reset(&mut self) {}

    /// Desktop notification via OSC 9 or OSC 777.
    fn desktop_notification(&mut self, _title: &[u8], _body: &[u8]) {}

    /// Progress report via OSC 9;4.
    fn progress_report(&mut self, _state: ProgressState, _progress: Option<u8>) {}

    /// Whether a program-status handler is installed (controls OSC 7501 `?` query replies).
    fn has_program_status(&self) -> bool {
        false
    }

    /// Program status report via OSC 7501.
    fn program_status(&mut self, _report: &ProgramStatusReport) {}

    /// Semantic prompt lifecycle event via OSC 133.
    fn semantic_prompt(&mut self, _event: &SemanticPromptEvent) {}

    /// Unknown OSC sequence captured when `unknown_max_bytes > 0`.
    fn unknown_osc(&mut self, _content: &[u8], _truncated: bool, _terminator: OscTerminator) {}

    /// Unknown APC sequence captured when `unknown_max_bytes > 0`.
    fn unknown_apc(&mut self, _content: &[u8], _truncated: bool) {}

    /// True if a clipboard-read effect is installed (controls DECRQM for DEC mode 5522).
    fn has_clipboard_read(&self) -> bool {
        false
    }

    /// True if a clipboard-write effect is installed (controls OSC 5522 up-front ENOSYS).
    fn has_clipboard_write(&self) -> bool {
        false
    }

    /// Synchronous clipboard write request (OSC 52, OSC 1337 Copy, Kitty OSC 5522).
    /// Returns `None` if the embedder did not call reply synchronously.
    fn clipboard_write(&mut self, _req: &ClipboardWriteRequest<'_>) -> Option<ClipboardWriteReply> {
        Some(ClipboardWriteReply::Unsupported)
    }

    /// Synchronous clipboard read request (OSC 52 `?`, Kitty OSC 5522 `type=read`).
    /// Returns `None` if the embedder did not call reply synchronously.
    fn clipboard_read(&mut self, _req: &ClipboardReadRequest<'_>) -> Option<ClipboardReadReply> {
        None
    }
}

/// Bounded in-memory [`Effects`] collector for pure-Rust embedders and tests.
#[derive(Debug, Default, Clone)]
pub struct ReplyCollector {
    pub bytes: Vec<u8>,
    pub bells: usize,
    pub xtversion: Option<String>,
    pub device_attributes: Option<DeviceAttributes>,
    pub enquiry: Option<Vec<u8>>,
    pub color_scheme: Option<ColorScheme>,
    pub size: Option<SizeReportSize>,
    pub render_holds: Vec<bool>,
    pub resize_windows: Vec<ResizeWindow>,
}

impl Effects for ReplyCollector {
    fn write_pty(&mut self, bytes: &[u8]) {
        let avail = MAX_REPLY_BUFFER_BYTES.saturating_sub(self.bytes.len());
        let n = bytes.len().min(avail);
        self.bytes.extend_from_slice(&bytes[..n]);
    }

    fn has_write_pty(&self) -> bool {
        true
    }

    fn xtversion(&mut self) -> Option<String> {
        self.xtversion.clone()
    }

    fn device_attributes(&mut self) -> Option<DeviceAttributes> {
        self.device_attributes.clone()
    }

    fn enquiry(&mut self) -> Option<Vec<u8>> {
        self.enquiry.clone()
    }

    fn color_scheme(&mut self) -> Option<ColorScheme> {
        self.color_scheme
    }

    fn bell(&mut self) {
        self.bells += 1;
    }

    fn size(&mut self) -> Option<SizeReportSize> {
        self.size
    }

    fn render_hold(&mut self, held: bool) {
        self.render_holds.push(held);
    }

    fn resize_window(&mut self, req: ResizeWindow) {
        self.resize_windows.push(req);
    }
}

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
struct TrackedPinEntry {
    /// Screen-absolute row index (`0..total_rows`), or `None` once evicted/garbage.
    screen_y: Option<usize>,
    x: u16,
}

#[allow(clippy::too_many_arguments)]
fn resize_rows_step(
    rows: &mut Vec<ReflowRow>,
    cur_cols: usize,
    cur_rows: usize,
    new_rows: usize,
    cur_abs_y: &mut usize,
    cur_evicted: &mut bool,
    pull_check_cursor_y: usize,
    no_scrollback: bool,
    pull_scrollback: bool,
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
            if last_y == *cur_abs_y {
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
        if no_scrollback && rows.len() > new_rows {
            let excess = rows.len() - new_rows;
            rows.drain(0..excess);
            if *cur_abs_y < excess {
                *cur_abs_y = 0;
                *cur_evicted = true;
            } else {
                *cur_abs_y -= excess;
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
        let pull = !no_scrollback && pull_scrollback && pull_check_cursor_y >= cur_rows - 1;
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

#[allow(clippy::too_many_arguments)]
fn resize_cols_step(
    raw_rows: Vec<ReflowRow>,
    old_c: usize,
    new_c: usize,
    cur_r: usize,
    cur_abs_y: &mut usize,
    cur_x: &mut usize,
    reflow: bool,
    no_scrollback: bool,
    pull_scrollback: bool,
    tracked_pins: &mut HashMap<u64, TrackedPinEntry>,
) -> Vec<ReflowRow> {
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

#[allow(clippy::too_many_arguments)]
fn resize_screen_pages(
    pages: &mut VecDeque<Box<Page>>,
    total_rows: &mut usize,
    old_cols: u16,
    old_rows: u16,
    cursor_x: &mut u16,
    cursor_y: &mut u16,
    pending_wrap: &mut bool,
    tracked_pins: &mut HashMap<u64, TrackedPinEntry>,
    next_page_serial: &mut u64,
    new_cols: u16,
    new_rows: u16,
    reflow: bool,
    no_scrollback: bool,
    pull_scrollback: bool,
) {
    let old_c = usize::from(old_cols);
    let old_r = usize::from(old_rows);
    let new_c = usize::from(new_cols);
    let new_r = usize::from(new_rows);
    let old_sb = (*total_rows).saturating_sub(old_r);
    let old_cursor_y_active = usize::from(*cursor_y);
    let mut cur_abs_y = old_sb + old_cursor_y_active;
    let mut cur_x = usize::from(*cursor_x);
    let pw = *pending_wrap;
    let mut cur_evicted = false;

    // Extract all existing rows from pages.
    let mut rows: Vec<ReflowRow> = Vec::with_capacity(*total_rows);
    for page in pages.iter() {
        for ly in 0..page.rows_len() {
            let row = page.row(ly).expect("row");
            let mut cells = Vec::with_capacity(old_c);
            for x in 0..old_cols {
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
    if !reflow || new_c == old_c {
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            old_r,
            &mut cur_abs_y,
            &mut cur_x,
            false,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
        resize_rows_step(
            &mut rows,
            new_c,
            old_r,
            new_r,
            &mut cur_abs_y,
            &mut cur_evicted,
            old_cursor_y_active,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
    } else if new_c > old_c {
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            old_r,
            &mut cur_abs_y,
            &mut cur_x,
            true,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
        resize_rows_step(
            &mut rows,
            new_c,
            old_r,
            new_r,
            &mut cur_abs_y,
            &mut cur_evicted,
            old_cursor_y_active,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
    } else {
        resize_rows_step(
            &mut rows,
            old_c,
            old_r,
            new_r,
            &mut cur_abs_y,
            &mut cur_evicted,
            old_cursor_y_active,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
        rows = resize_cols_step(
            rows,
            old_c,
            new_c,
            new_r,
            &mut cur_abs_y,
            &mut cur_x,
            true,
            no_scrollback,
            pull_scrollback,
            tracked_pins,
        );
    }

    let out_rows = rows;
    let new_cur_abs_y = cur_abs_y;
    let new_cur_x = cur_x;
    let new_pw = pw;

    let final_total = out_rows.len();
    for entry in tracked_pins.values_mut() {
        entry.x = entry.x.min(new_cols - 1);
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
    let (mut active_cur_x, active_cur_y) = if cur_evicted || new_cur_abs_y < new_sb {
        (0usize, 0usize)
    } else {
        (
            new_cur_x.min(new_c - 1),
            (new_cur_abs_y - new_sb).min(new_r - 1),
        )
    };
    let mut final_pw = new_pw;
    if final_pw && active_cur_x != new_c - 1 {
        final_pw = false;
        active_cur_x = (active_cur_x + 1).min(new_c - 1);
    }
    let active_cur_x = active_cur_x as u16;
    let active_cur_y = active_cur_y as u16;

    // Pack `out_rows` into fresh `Box<Page>` chunks.
    let page_cap = PAGE_ROWS.max(new_rows);
    let mut new_pages: VecDeque<Box<Page>> = VecDeque::new();
    for r in out_rows {
        if new_pages.back().is_none_or(|p| !p.has_capacity()) {
            let s = *next_page_serial;
            *next_page_serial = next_page_serial.wrapping_add(1).max(1);
            new_pages.push_back(Page::with_serial(new_cols, page_cap, s));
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

    *pages = new_pages;
    *total_rows = pages.iter().map(|p| usize::from(p.rows_len())).sum();
    *cursor_x = active_cur_x;
    *cursor_y = active_cur_y;
    *pending_wrap = final_pw;
}

/// Cell semantic content markers matching `GhosttyCellSemanticContent`.
pub const CELL_SEMANTIC_OUTPUT: u8 = 0;
pub const CELL_SEMANTIC_INPUT: u8 = 1;
pub const CELL_SEMANTIC_PROMPT: u8 = 2;

/// Row semantic prompt markers matching `GhosttyRowSemanticPrompt`.
pub const ROW_SEMANTIC_NONE: u8 = 0;
pub const ROW_SEMANTIC_PROMPT: u8 = 1;
pub const ROW_SEMANTIC_PROMPT_CONTINUATION: u8 = 2;

/// Wrap-flag update policy for [`Terminal::erase_row_range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EraseWrapPolicy {
    /// Leave both `wrap` and `wrap_continuation` untouched (e.g. `EL 1`, `ECH`, protected `ED`).
    Keep,
    /// Clear `row.wrap` and `next_row.wrap_continuation` (`Terminal.cursorResetWrap`, used by `EL 0`/`EL 2`).
    ResetCursorWrap,
    /// Clear `row.wrap` and `row.wrap_continuation` without touching `next_row` (`Screen.clearRows`, used by `ED`).
    ResetRowMetadata,
}

/// Viewport scroll request (matches `GhosttyTerminalScrollViewport` / Ghostty `Terminal.ScrollViewport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollViewport {
    Top,
    Bottom,
    Delta(isize),
    Row(usize),
    DeltaPrompt(isize),
}

/// Scrollbar geometry (matches `GhosttyTerminalScrollbar` / Ghostty `PageList.Scrollbar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scrollbar {
    pub total: usize,
    pub offset: usize,
    pub len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ViewportState {
    #[default]
    Active,
    Top,
    /// Screen-absolute row offset `< scrollback_rows`.
    Row(usize),
}

/// W3C / xterm mouse pointer shape (matching `GhosttyMouseShape` & Ghostty `mouse.Shape`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseShape {
    Default = 0,
    ContextMenu = 1,
    Help = 2,
    Pointer = 3,
    Progress = 4,
    Wait = 5,
    Cell = 6,
    Crosshair = 7,
    #[default]
    Text = 8,
    VerticalText = 9,
    Alias = 10,
    Copy = 11,
    Move = 12,
    NoDrop = 13,
    NotAllowed = 14,
    Grab = 15,
    Grabbing = 16,
    AllScroll = 17,
    ColResize = 18,
    RowResize = 19,
    NResize = 20,
    EResize = 21,
    SResize = 22,
    WResize = 23,
    NeResize = 24,
    NwResize = 25,
    SeResize = 26,
    SwResize = 27,
    EwResize = 28,
    NsResize = 29,
    NeswResize = 30,
    NwseResize = 31,
    ZoomIn = 32,
    ZoomOut = 33,
}

impl MouseShape {
    /// Parse an OSC 22 mouse cursor shape name (matching Ghostty `mouse.Shape.fromString`).
    pub fn from_bytes(v: &[u8]) -> Option<Self> {
        match v {
            b"default" | b"left_ptr" => Some(Self::Default),
            b"context-menu" => Some(Self::ContextMenu),
            b"help" | b"question_arrow" => Some(Self::Help),
            b"pointer" | b"hand" => Some(Self::Pointer),
            b"progress" | b"left_ptr_watch" => Some(Self::Progress),
            b"wait" | b"watch" => Some(Self::Wait),
            b"cell" => Some(Self::Cell),
            b"crosshair" | b"cross" => Some(Self::Crosshair),
            b"text" | b"xterm" => Some(Self::Text),
            b"vertical-text" => Some(Self::VerticalText),
            b"alias" | b"dnd-link" => Some(Self::Alias),
            b"copy" | b"dnd-copy" => Some(Self::Copy),
            b"move" | b"dnd-move" => Some(Self::Move),
            b"no-drop" | b"dnd-no-drop" => Some(Self::NoDrop),
            b"not-allowed" | b"crossed_circle" => Some(Self::NotAllowed),
            b"grab" | b"hand1" => Some(Self::Grab),
            b"grabbing" => Some(Self::Grabbing),
            b"all-scroll" | b"fleur" => Some(Self::AllScroll),
            b"col-resize" => Some(Self::ColResize),
            b"row-resize" => Some(Self::RowResize),
            b"n-resize" | b"top_side" => Some(Self::NResize),
            b"e-resize" | b"right_side" => Some(Self::EResize),
            b"s-resize" | b"bottom_side" => Some(Self::SResize),
            b"w-resize" | b"left_side" => Some(Self::WResize),
            b"ne-resize" | b"top_right_corner" => Some(Self::NeResize),
            b"nw-resize" | b"top_left_corner" => Some(Self::NwResize),
            b"se-resize" | b"bottom_right_corner" => Some(Self::SeResize),
            b"sw-resize" | b"bottom_left_corner" => Some(Self::SwResize),
            b"ew-resize" => Some(Self::EwResize),
            b"ns-resize" => Some(Self::NsResize),
            b"nesw-resize" => Some(Self::NeswResize),
            b"nwse-resize" => Some(Self::NwseResize),
            b"zoom-in" => Some(Self::ZoomIn),
            b"zoom-out" => Some(Self::ZoomOut),
            _ => None,
        }
    }

    /// Convert a raw discriminant back into a [`MouseShape`], defaulting to [`Self::Text`].
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Default,
            1 => Self::ContextMenu,
            2 => Self::Help,
            3 => Self::Pointer,
            4 => Self::Progress,
            5 => Self::Wait,
            6 => Self::Cell,
            7 => Self::Crosshair,
            8 => Self::Text,
            9 => Self::VerticalText,
            10 => Self::Alias,
            11 => Self::Copy,
            12 => Self::Move,
            13 => Self::NoDrop,
            14 => Self::NotAllowed,
            15 => Self::Grab,
            16 => Self::Grabbing,
            17 => Self::AllScroll,
            18 => Self::ColResize,
            19 => Self::RowResize,
            20 => Self::NResize,
            21 => Self::EResize,
            22 => Self::SResize,
            23 => Self::WResize,
            24 => Self::NeResize,
            25 => Self::NwResize,
            26 => Self::SeResize,
            27 => Self::SwResize,
            28 => Self::EwResize,
            29 => Self::NsResize,
            30 => Self::NeswResize,
            31 => Self::NwseResize,
            32 => Self::ZoomIn,
            33 => Self::ZoomOut,
            _ => Self::Text,
        }
    }
}

/// Memory usage statistics for a single screen buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScreenMemoryUsage {
    pub pages: u64,
    pub virtual_bytes: u64,
    pub resident_bytes: u64,
}

/// Memory usage statistics across primary and optional alternate screen buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalMemoryUsage {
    pub primary: ScreenMemoryUsage,
    pub alternate: Option<ScreenMemoryUsage>,
}

/// Bounded DCS accumulation state for `DECRQSS` and `XTGETTCAP`.
#[derive(Debug, Clone, Default)]
enum DcsState {
    #[default]
    Inactive,
    Ignore,
    Decrqss(Vec<u8>),
    Xtgettcap(Vec<u8>),
}

/// Dynamic terminal colors (fg, bg, cursor, and 256-entry palette with defaults & OSC overrides).
#[derive(Debug, Clone, Default)]
pub struct TerminalColors {
    pub foreground: DynamicRgb,
    pub background: DynamicRgb,
    pub cursor: DynamicRgb,
    pub palette: DynamicPalette,
}

/// Active terminal screen buffer (matching `GhosttyTerminalScreen`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenId {
    Primary = 0,
    Alternate = 1,
}

/// Alternate-screen switching mode (`?47`, `?1047`, `?1049`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchScreenMode {
    Legacy47,
    Alt1047,
    AltSaveCursorClearEnter1049,
}

/// Active mouse reporting mode (mutually exclusive modes 9 / 1000 / 1002 / 1003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseEventMode {
    #[default]
    None,
    X10,
    Normal,
    Button,
    Any,
}

/// Active mouse wire format (mutually exclusive modes 1005 / 1006 / 1015 / 1016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseFormat {
    #[default]
    X10,
    Utf8,
    Sgr,
    Urxvt,
    SgrPixels,
}

/// Fixed 8-entry circular Kitty keyboard protocol flag stack per screen
/// (translated from Ghostty `src/terminal/kitty/key.zig::FlagStack`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KittyKeyboardStack {
    flags: [u8; 8],
    idx: u8,
}

impl Default for KittyKeyboardStack {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl KittyKeyboardStack {
    #[inline]
    pub const fn new() -> Self {
        Self {
            flags: [0; 8],
            idx: 0,
        }
    }

    #[inline]
    pub const fn current(&self) -> u8 {
        self.flags[(self.idx & 7) as usize]
    }

    #[inline]
    pub fn set(&mut self, bits: u8) {
        self.flags[(self.idx & 7) as usize] = bits & 0x1F;
    }

    #[inline]
    pub fn set_or(&mut self, bits: u8) {
        self.flags[(self.idx & 7) as usize] |= bits & 0x1F;
    }

    #[inline]
    pub fn set_not(&mut self, bits: u8) {
        self.flags[(self.idx & 7) as usize] &= !(bits & 0x1F);
    }

    #[inline]
    pub fn push(&mut self, bits: u8) {
        self.idx = self.idx.wrapping_add(1) & 7;
        self.flags[self.idx as usize] = bits & 0x1F;
    }

    #[inline]
    pub fn pop(&mut self, n: usize) {
        if n >= self.flags.len() {
            self.idx = 0;
            self.flags = [0; 8];
            return;
        }
        for _ in 0..n {
            self.flags[(self.idx & 7) as usize] = 0;
            self.idx = self.idx.wrapping_sub(1) & 7;
        }
    }
}

/// Inactive screen state swapped with `Terminal`'s active fields on screen switch.
struct InactiveScreen {
    pages: VecDeque<Box<Page>>,
    total_rows: usize,
    viewport: ViewportState,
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
    saved_cursor: Option<SavedCursor>,
    active_hyperlink: Option<HyperlinkEntry>,
    kitty_keyboard: KittyKeyboardStack,
    tracked_pins: HashMap<u64, TrackedPinEntry>,
    selection: Option<TrackedSelection>,
    dirty_rows: Vec<u64>,
}

impl InactiveScreen {
    fn new_blank(cols: u16, rows: u16, serial: u64) -> Box<Self> {
        let page_cap = PAGE_ROWS.max(rows);
        let mut page = Page::with_serial(cols, page_cap, serial);
        for _ in 0..rows {
            page.push_blank_row();
        }
        let mut pages = VecDeque::new();
        pages.push_back(page);
        let dirty_words = usize::from(rows).div_ceil(64);
        Box::new(Self {
            pages,
            total_rows: usize::from(rows),
            viewport: ViewportState::Active,
            cursor_x: 0,
            cursor_y: 0,
            pending_wrap: false,
            cursor_style: Style::default(),
            cursor_protected: false,
            cursor_semantic_content: CELL_SEMANTIC_OUTPUT,
            cursor_semantic_clear_eol: false,
            semantic_prompt_seen: false,
            protected_mode: ProtectedMode::Off,
            charset: CharsetState::new(),
            saved_cursor: None,
            active_hyperlink: None,
            kitty_keyboard: KittyKeyboardStack::new(),
            tracked_pins: HashMap::new(),
            selection: None,
            dirty_rows: vec![0; dirty_words],
        })
    }
}

/// Headless VT terminal with primary/alternate screens, page-based scrollback, SGR,
/// graphemes, hyperlinks, scroll regions, modes, tabstops, charsets, and plain formatting.
pub struct Terminal {
    cols: u16,
    rows: u16,
    width_px: u32,
    height_px: u32,
    max_scrollback_pages: usize,
    scrollback_max_bytes: Option<usize>,
    scrollback_max_lines: Option<usize>,
    resize_pull_scrollback: bool,
    active_screen: ScreenId,
    primary_generation: u64,
    alternate_generation: u64,
    next_page_serial: u64,
    compression_activity: u64,
    next_pin_id: u64,
    tracked_pins: HashMap<u64, TrackedPinEntry>,
    selection: Option<TrackedSelection>,
    inactive_screen: Option<Box<InactiveScreen>>,
    pages: VecDeque<Box<Page>>,
    total_rows: usize,
    viewport: ViewportState,
    cursor_x: u16,
    cursor_y: u16,
    pending_wrap: bool,
    cursor_style: Style,
    cursor_shape: CursorStyle,
    default_cursor_shape: CursorStyle,
    default_cursor_blink: bool,
    cursor_shape_explicit: bool,
    cursor_protected: bool,
    cursor_semantic_content: u8,
    cursor_semantic_clear_eol: bool,
    semantic_prompt_seen: bool,
    protected_mode: ProtectedMode,
    charset: CharsetState,
    saved_cursor: Option<SavedCursor>,
    scrolling_region: ScrollingRegion,
    tabstops: Tabstops,
    modes: ModeState,
    kitty_keyboard: KittyKeyboardStack,
    mouse_event: MouseEventMode,
    mouse_format: MouseFormat,
    mouse_shape: MouseShape,
    mouse_shift_capture: Option<bool>,
    title: String,
    pwd: String,
    title_report_enabled: bool,
    terminfo_name: Option<String>,
    xt_checksum_report: bool,
    xt_checksum_default: XtChecksumFlags,
    xt_checksum_flags: XtChecksumFlags,
    clipboard_write_max_bytes: usize,
    kitty_clipboard_write: Option<KittyWriteState>,
    kitty_clipboard_grants: KittyGrants,
    glyph_protocol: bool,
    glyph_glossary: HashSet<u32>,
    unknown_max_bytes: usize,
    apc_active: bool,
    apc_buf: Vec<u8>,
    apc_truncated: bool,
    dcs_state: DcsState,
    modify_other_keys_2: bool,
    previous_char: Option<char>,
    active_hyperlink: Option<HyperlinkEntry>,
    colors: TerminalColors,
    colors_dirty: bool,
    dirty_rows: Vec<u64>,
    stream: ActionStream,
}

impl Terminal {
    /// Create a new terminal with dimensions `cols × rows` (both clamped >= 1).
    pub fn new(config: Config) -> Self {
        let cols = config.cols.max(1);
        let rows = config.rows.max(1);
        let page_cap = PAGE_ROWS.max(rows);
        let mut page = Page::with_serial(cols, page_cap, 1);
        for _ in 0..rows {
            page.push_blank_row();
        }
        let mut pages = VecDeque::new();
        pages.push_back(page);
        let dirty_words = usize::from(rows).div_ceil(64);
        Self {
            cols,
            rows,
            width_px: 0,
            height_px: 0,
            max_scrollback_pages: config.max_scrollback_pages,
            scrollback_max_bytes: Some(DEFAULT_MAX_SCROLLBACK_BYTES),
            scrollback_max_lines: None,
            resize_pull_scrollback: true,
            active_screen: ScreenId::Primary,
            primary_generation: 0,
            alternate_generation: 0,
            next_page_serial: 2,
            compression_activity: 0,
            next_pin_id: 1,
            tracked_pins: HashMap::new(),
            selection: None,
            inactive_screen: None,
            pages,
            total_rows: usize::from(rows),
            viewport: ViewportState::Active,
            cursor_x: 0,
            cursor_y: 0,
            pending_wrap: false,
            cursor_style: Style::default(),
            cursor_shape: CursorStyle::Default,
            default_cursor_shape: CursorStyle::Default,
            default_cursor_blink: false,
            cursor_shape_explicit: false,
            cursor_protected: false,
            cursor_semantic_content: CELL_SEMANTIC_OUTPUT,
            cursor_semantic_clear_eol: false,
            semantic_prompt_seen: false,
            protected_mode: ProtectedMode::Off,
            charset: CharsetState::new(),
            saved_cursor: None,
            scrolling_region: ScrollingRegion::full(cols, rows),
            tabstops: Tabstops::new(usize::from(cols), TABSTOP_INTERVAL),
            modes: ModeState::new(),
            kitty_keyboard: KittyKeyboardStack::new(),
            mouse_event: MouseEventMode::None,
            mouse_format: MouseFormat::X10,
            mouse_shape: MouseShape::Text,
            mouse_shift_capture: None,
            title: String::new(),
            pwd: String::new(),
            title_report_enabled: false,
            terminfo_name: None,
            xt_checksum_report: false,
            xt_checksum_default: XtChecksumFlags::default(),
            xt_checksum_flags: XtChecksumFlags::default(),
            clipboard_write_max_bytes: DEFAULT_CLIPBOARD_WRITE_MAX_BYTES,
            kitty_clipboard_write: None,
            kitty_clipboard_grants: KittyGrants::default(),
            glyph_protocol: false,
            glyph_glossary: HashSet::new(),
            unknown_max_bytes: 0,
            apc_active: false,
            apc_buf: Vec::new(),
            apc_truncated: false,
            dcs_state: DcsState::Inactive,
            modify_other_keys_2: false,
            previous_char: None,
            active_hyperlink: None,
            colors: TerminalColors::default(),
            colors_dirty: false,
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
    pub fn width_px(&self) -> u32 {
        self.width_px
    }

    #[inline]
    pub fn height_px(&self) -> u32 {
        self.height_px
    }

    #[inline]
    pub fn scrollback_max_bytes(&self) -> Option<usize> {
        self.scrollback_max_bytes
    }

    #[inline]
    pub fn scrollback_max_lines(&self) -> Option<usize> {
        self.scrollback_max_lines
    }

    #[inline]
    pub fn resize_pull_scrollback(&self) -> bool {
        self.resize_pull_scrollback
    }

    #[inline]
    pub fn set_resize_pull_scrollback(&mut self, pull: bool) {
        self.resize_pull_scrollback = pull;
    }

    /// Set the primary screen's maximum scrollback bytes (`None` = unlimited).
    pub fn set_scrollback_max_bytes(&mut self, max_bytes: Option<usize>) {
        self.scrollback_max_bytes = max_bytes;
        self.prune_primary_scrollback();
    }

    /// Set the primary screen's maximum scrollback line count (`None` = unlimited).
    pub fn set_scrollback_max_lines(&mut self, max_lines: Option<usize>) {
        self.scrollback_max_lines = max_lines;
        self.prune_primary_scrollback();
    }

    #[inline]
    fn primary_allows_scrollback(&self) -> bool {
        self.scrollback_max_bytes != Some(0) && self.scrollback_max_lines != Some(0)
    }

    #[inline]
    fn screen_allows_scrollback(&self) -> bool {
        self.active_screen == ScreenId::Primary && self.primary_allows_scrollback()
    }

    /// Prune oldest scrollback rows on the primary screen to respect configured byte/line/page caps.
    fn prune_primary_scrollback(&mut self) {
        let cols = usize::from(self.cols);
        let rows = usize::from(self.rows);
        let max_bytes = self.scrollback_max_bytes;
        let max_lines = self.scrollback_max_lines;
        let max_pages = self.max_scrollback_pages;
        let allows_sb = self.primary_allows_scrollback();
        let (pages, total_rows, viewport, tracked_pins) = if self.active_screen == ScreenId::Primary
        {
            (
                &mut self.pages,
                &mut self.total_rows,
                &mut self.viewport,
                &mut self.tracked_pins,
            )
        } else if let Some(other) = self.inactive_screen.as_deref_mut() {
            (
                &mut other.pages,
                &mut other.total_rows,
                &mut other.viewport,
                &mut other.tracked_pins,
            )
        } else {
            return;
        };

        let row_bytes = cols.saturating_mul(8).saturating_add(8).max(1);
        let page_rows_cap = usize::from(PAGE_ROWS.max(self.rows));
        let min_two_page_bytes = page_rows_cap.saturating_mul(row_bytes).saturating_mul(2);
        let mut allowed_sb = usize::MAX;
        if let Some(b) = max_bytes {
            if b == 0 {
                allowed_sb = 0;
            } else {
                // Match Ghostty `PageList.Limits.minMaxSize`: any non-zero byte limit allows at
                // least two pages (active + 1 scrollback page) so history spans multiple pages.
                let effective_b = if max_lines.is_none() {
                    b.max(min_two_page_bytes)
                } else {
                    b
                };
                allowed_sb = allowed_sb.min(effective_b / row_bytes);
            }
        }
        if let Some(l) = max_lines {
            allowed_sb = allowed_sb.min(l);
        }

        let mut total_dropped = 0usize;
        let current_sb = total_rows.saturating_sub(rows);
        let row_level_trim = max_lines.is_some() || max_bytes == Some(0);
        if current_sb > allowed_sb {
            let mut to_drop = current_sb - allowed_sb;
            while to_drop > 0 {
                let page_count = pages.len();
                let Some(front) = pages.front_mut() else {
                    break;
                };
                let flen = usize::from(front.rows_len());
                if flen <= to_drop && page_count > 1 {
                    pages.pop_front();
                    *total_rows -= flen;
                    total_dropped += flen;
                    to_drop -= flen;
                } else if !row_level_trim {
                    // For non-zero byte caps, prune whole front pages (O(1), matching
                    // Ghostty `PageList.Limits.enforce`) instead of memmoving rows on every newline.
                    if page_count > 2 && total_rows.saturating_sub(flen) >= rows {
                        pages.pop_front();
                        *total_rows -= flen;
                        total_dropped += flen;
                    }
                    break;
                } else {
                    front.drop_front_rows(to_drop);
                    *total_rows -= to_drop;
                    total_dropped += to_drop;
                    let empty = front.rows_len() == 0;
                    if empty && page_count > 1 {
                        pages.pop_front();
                    }
                    break;
                }
            }
        }

        // Also enforce legacy page cap when byte limit is unlimited.
        if max_bytes.is_none() && max_lines.is_none() {
            while pages.len() > max_pages + 1 {
                let front_rows = usize::from(pages.front().map_or(0, |p| p.rows_len()));
                if total_rows.saturating_sub(front_rows) < rows {
                    break;
                }
                pages.pop_front();
                *total_rows -= front_rows;
                total_dropped += front_rows;
            }
        }

        if !allows_sb {
            *viewport = ViewportState::Active;
        }
        if total_dropped > 0 {
            for entry in tracked_pins.values_mut() {
                if let Some(sy) = entry.screen_y {
                    if sy < total_dropped {
                        entry.screen_y = None;
                    } else {
                        entry.screen_y = Some(sy - total_dropped);
                    }
                }
            }
            if allows_sb {
                let new_sb = total_rows.saturating_sub(rows);
                if let ViewportState::Row(r) = *viewport {
                    if new_sb == 0 {
                        *viewport = ViewportState::Active;
                    } else if r <= total_dropped {
                        *viewport = ViewportState::Top;
                    } else {
                        let shifted = r - total_dropped;
                        if shifted >= new_sb {
                            *viewport = ViewportState::Active;
                        } else {
                            *viewport = ViewportState::Row(shifted);
                        }
                    }
                }
            }
        }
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
        self.modes.get(Mode::CursorVisible)
    }

    #[inline]
    pub fn active_screen(&self) -> ScreenId {
        self.active_screen
    }

    #[inline]
    pub fn get_mode(&self, mode: Mode) -> bool {
        self.modes.get(mode)
    }

    #[inline]
    pub fn get_mode_default(&self, mode: Mode) -> bool {
        self.modes.get_default(mode)
    }

    #[inline]
    pub fn set_mode_default(&mut self, mode: Mode, value: bool) {
        self.modes.set_default(mode, value);
    }

    #[inline]
    pub fn set_mode_bit(&mut self, mode: Mode, value: bool) {
        self.modes.set(mode, value);
    }

    #[inline]
    pub fn mode_report(&self, tag: ModeTag) -> ModeReport {
        self.modes.get_report(tag)
    }

    #[inline]
    pub fn kitty_keyboard_flags(&self) -> u8 {
        self.kitty_keyboard.current()
    }

    #[inline]
    pub fn mouse_event_mode(&self) -> MouseEventMode {
        self.mouse_event
    }

    #[inline]
    pub fn mouse_format(&self) -> MouseFormat {
        self.mouse_format
    }

    #[inline]
    pub fn modify_other_keys_2(&self) -> bool {
        self.modify_other_keys_2
    }

    #[inline]
    pub fn cursor_sgr_style(&self) -> Style {
        self.cursor_style
    }

    #[inline]
    pub fn cursor_shape(&self) -> CursorStyle {
        self.cursor_shape
    }

    #[inline]
    pub fn default_cursor_shape(&self) -> CursorStyle {
        self.default_cursor_shape
    }

    #[inline]
    pub fn default_cursor_blink(&self) -> bool {
        self.default_cursor_blink
    }

    pub fn set_default_cursor_shape(&mut self, shape: CursorStyle) {
        self.default_cursor_shape = shape;
        if !self.cursor_shape_explicit {
            self.cursor_shape = shape;
        }
    }

    pub fn set_default_cursor_blink(&mut self, blink: bool) {
        self.default_cursor_blink = blink;
        let prev_cur = self.modes.get(Mode::CursorBlinking);
        self.modes.set_default(Mode::CursorBlinking, blink);
        if self.cursor_shape_explicit {
            self.modes.set(Mode::CursorBlinking, prev_cur);
        }
    }

    #[inline]
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn set_title(&mut self, title: &str) {
        self.title.clear();
        self.title.push_str(title);
    }

    #[inline]
    pub fn pwd(&self) -> &str {
        &self.pwd
    }

    pub fn set_pwd(&mut self, pwd: &str) {
        self.pwd.clear();
        self.pwd.push_str(pwd);
    }

    #[inline]
    pub fn title_report_enabled(&self) -> bool {
        self.title_report_enabled
    }

    #[inline]
    pub fn set_title_report_enabled(&mut self, enabled: bool) {
        self.title_report_enabled = enabled;
    }

    #[inline]
    pub fn terminfo_name(&self) -> Option<&str> {
        self.terminfo_name.as_deref()
    }

    /// Set or clear the terminfo name reported by `XTGETTCAP "TN"` (returns `false` if `> 128` bytes).
    pub fn set_terminfo_name(&mut self, name: Option<&str>) -> bool {
        match name {
            None => {
                self.terminfo_name = None;
                true
            }
            Some(s) => {
                if s.len() > MAX_TERMINFO_NAME_BYTES {
                    return false;
                }
                if s.is_empty() {
                    self.terminfo_name = None;
                } else {
                    self.terminfo_name = Some(s.to_owned());
                }
                true
            }
        }
    }

    #[inline]
    pub fn xt_checksum_report(&self) -> bool {
        self.xt_checksum_report
    }

    #[inline]
    pub fn set_xt_checksum_report(&mut self, enabled: bool) {
        self.xt_checksum_report = enabled;
    }

    /// Set the default 5-bit `XTCHECKSUM` calculation flags (also applied immediately and
    /// restored on full resets). Returns `false` for values `>= 32`.
    pub fn set_default_xt_checksum(&mut self, bits: u8) -> bool {
        if bits >= 32 {
            return false;
        }
        let flags = XtChecksumFlags::from_bits(bits);
        self.xt_checksum_default = flags;
        self.xt_checksum_flags = flags;
        true
    }

    #[inline]
    pub fn clipboard_write_max_bytes(&self) -> usize {
        self.clipboard_write_max_bytes
    }

    #[inline]
    pub fn set_clipboard_write_max_bytes(&mut self, max_bytes: usize) {
        self.clipboard_write_max_bytes = max_bytes;
    }

    /// Record a one-time Kitty OSC 5522 read grant for `otp` and encode the
    /// unsolicited paste event packet sequence (`OK`, targets `DATA`, `DONE`).
    pub fn record_kitty_paste_event(
        &mut self,
        primary: bool,
        otp: &[u8],
        available: &[&[u8]],
    ) -> Vec<u8> {
        self.kitty_clipboard_grants
            .grant(otp, KittyGrantDir::Read, true);
        let cap = available.len().min(crate::paste::KITTY_MAX_LISTING_MIMES);
        let avail_owned: Vec<Vec<u8>> = available[..cap].iter().map(|m| m.to_vec()).collect();
        let mut out = Vec::new();
        encode_kitty_read_success(
            &mut out,
            primary,
            b"",
            Some(otp),
            true,
            &avail_owned,
            &[],
            OscTerminator::St,
        );
        out
    }

    #[inline]
    pub fn glyph_protocol(&self) -> bool {
        self.glyph_protocol
    }

    #[inline]
    pub fn set_glyph_protocol(&mut self, enabled: bool) {
        self.glyph_protocol = enabled;
        if !enabled {
            self.glyph_glossary.clear();
        }
    }

    #[inline]
    pub fn unknown_max_bytes(&self) -> usize {
        self.unknown_max_bytes
    }

    /// Configure unknown OSC/APC capture byte cap (`0` disables capture).
    pub fn set_unknown_max_bytes(&mut self, max_bytes: usize) {
        self.unknown_max_bytes = max_bytes;
        self.stream.set_osc_unknown_max_bytes(max_bytes);
    }

    /// Format current SGR attributes for `DECRQSS m` (translated from Ghostty `Terminal.printAttributes`).
    pub fn format_sgr_attributes(&self) -> String {
        let mut out = String::from("0");
        let pen = self.cursor_style;
        let f = pen.flags;
        if (f & style_flags::BOLD) != 0 {
            out.push_str(";1");
        }
        if (f & style_flags::FAINT) != 0 {
            out.push_str(";2");
        }
        if (f & style_flags::ITALIC) != 0 {
            out.push_str(";3");
        }
        let ul = pen.underline();
        if ul != 0 {
            if ul == 1 {
                out.push_str(";4");
            } else {
                out.push_str(&format!(";4:{ul}"));
            }
        }
        if (f & style_flags::OVERLINE) != 0 {
            out.push_str(";53");
        }
        if (f & style_flags::BLINK) != 0 {
            out.push_str(";5");
        }
        if (f & style_flags::INVERSE) != 0 {
            out.push_str(";7");
        }
        if (f & style_flags::INVISIBLE) != 0 {
            out.push_str(";8");
        }
        if (f & style_flags::STRIKETHROUGH) != 0 {
            out.push_str(";9");
        }
        match pen.fg {
            StyleColor::None => {}
            StyleColor::Palette(idx) => {
                if idx >= 16 {
                    out.push_str(&format!(";38:5:{idx}"));
                } else if idx >= 8 {
                    out.push_str(&format!(";9{}", idx - 8));
                } else {
                    out.push_str(&format!(";3{idx}"));
                }
            }
            StyleColor::Rgb(r, g, b) => out.push_str(&format!(";38:2::{r}:{g}:{b}")),
        }
        match pen.bg {
            StyleColor::None => {}
            StyleColor::Palette(idx) => {
                if idx >= 16 {
                    out.push_str(&format!(";48:5:{idx}"));
                } else if idx >= 8 {
                    out.push_str(&format!(";10{}", idx - 8));
                } else {
                    out.push_str(&format!(";4{idx}"));
                }
            }
            StyleColor::Rgb(r, g, b) => out.push_str(&format!(";48:2::{r}:{g}:{b}")),
        }
        out
    }

    fn encode_decrqss(&self, body: &[u8]) -> String {
        let payload: Option<String> = match body {
            b"m" => Some(format!("{}m", self.format_sgr_attributes())),
            b" q" => {
                let blink = self.modes.get(Mode::CursorBlinking);
                let code: u8 = match self.cursor_shape {
                    CursorStyle::Default
                    | CursorStyle::BlinkingBlock
                    | CursorStyle::SteadyBlock => {
                        if blink {
                            1
                        } else {
                            2
                        }
                    }
                    CursorStyle::BlinkingUnderline | CursorStyle::SteadyUnderline => {
                        if blink {
                            3
                        } else {
                            4
                        }
                    }
                    CursorStyle::BlinkingBar | CursorStyle::SteadyBar => {
                        if blink {
                            5
                        } else {
                            6
                        }
                    }
                };
                Some(format!("{code} q"))
            }
            b"r" => Some(format!(
                "{};{}r",
                self.scrolling_region.top + 1,
                self.scrolling_region.bottom + 1
            )),
            b"s" => {
                if self.modes.get(Mode::EnableLeftAndRightMargin) {
                    Some(format!(
                        "{};{}s",
                        self.scrolling_region.left + 1,
                        self.scrolling_region.right + 1
                    ))
                } else {
                    None
                }
            }
            b">4m" => {
                let pv = if self.modify_other_keys_2 { 2 } else { 1 };
                Some(format!(">4;{pv}m"))
            }
            _ => None,
        };
        match payload {
            Some(p) => format!("\x1bP1$r{p}\x1b\\"),
            None => "\x1bP0$r\x1b\\".to_owned(),
        }
    }

    fn encode_hex_upper(bytes: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = String::with_capacity(bytes.len() * 2);
        for &b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0xF) as usize] as char);
        }
        out
    }

    fn lookup_xtgettcap(&self, upper_hex_key: &str) -> Option<String> {
        if upper_hex_key == "544E" {
            let name = self.terminfo_name.as_deref()?;
            if name.is_empty() || name.len() > MAX_TERMINFO_NAME_BYTES {
                return None;
            }
            return Some(format!(
                "\x1bP1+r544E={}\x1b\\",
                Self::encode_hex_upper(name.as_bytes())
            ));
        }
        // Static capabilities matching Ghostty `terminfo/ghostty.zig`.
        let val: Option<&[u8]> = match upper_hex_key {
            "436F" | "636F6C6F7273" => Some(b"256"), // Co, colors
            "524742" => Some(b"8"),                  // RGB
            "5463" | "5375" => Some(b""),            // Tc, Su (boolean capabilities)
            "536D756C78" => Some(b"\\E[4:%p1%dm"),   // Smulx
            "536574756C63" => {
                Some(b"\\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%d%;m")
            }
            "53796E63" => Some(b"\\E[?2026%?%p1%{1}%-%tl%eh%;"), // Sync
            _ => None,
        };
        let v = val?;
        if v.is_empty() {
            Some(format!("\x1bP1+r{upper_hex_key}\x1b\\"))
        } else {
            Some(format!(
                "\x1bP1+r{upper_hex_key}={}\x1b\\",
                Self::encode_hex_upper(v)
            ))
        }
    }

    /// Compute the 16-bit DECRQCRA rectangular checksum (translated from Ghostty `xt_checksum.zig`).
    pub fn compute_xt_checksum(&self, req: XtChecksumRequest) -> u16 {
        let rows = self.rows;
        let cols = self.cols;
        if rows == 0 || cols == 0 {
            return 0;
        }
        let origin = self.modes.get(Mode::Origin);
        let top_margin = if origin { self.scrolling_region.top } else { 0 };
        let left_margin = if origin {
            self.scrolling_region.left
        } else {
            0
        };
        let limit = |v: u16, def: u16, margin: u16, max: u16| -> u16 {
            let n = if v == 0 { def } else { v };
            n.saturating_add(margin).clamp(1, max)
        };
        let top = limit(req.top, 1, top_margin, rows);
        let left = limit(req.left, 1, left_margin, cols);
        let bottom = limit(req.bottom, rows, top_margin, rows);
        let right = limit(req.right, cols, left_margin, cols);
        if top > bottom || left > right {
            return 0;
        }

        let flags = self.xt_checksum_flags;
        let mut sum: u16 = 0;
        let mut first = true;
        for ay in (top - 1)..=(bottom - 1) {
            let (pidx, ly) = self.locate_active_row(ay);
            let page = &self.pages[pidx];
            for ax in (left - 1)..=(right - 1) {
                let Some(cell) = page.cell(ax, ly) else {
                    continue;
                };
                let mut ch: u16 = if cell.wide() == CellWide::SpacerTail {
                    if flags.full {
                        continue;
                    }
                    0x1B
                } else if !cell.has_text() {
                    if flags.no_trim || flags.undrawn {
                        u16::from(b' ')
                    } else {
                        continue;
                    }
                } else {
                    let cp = cell.cp();
                    if flags.full {
                        cp as u16
                    } else {
                        match cp {
                            0x7F | 0xFF => 0,
                            0x20..=0x7E | 0x80..=0x9F | 0xA1..=0xFE => (cp & 0x7F) as u16,
                            _ => 0x1B,
                        }
                    }
                };

                let style = page.cell_style(ax, ly).unwrap_or_default();
                if !flags.no_attributes {
                    let mut attr: u16 = 0;
                    if cell.is_protected() {
                        attr += 0x04;
                    }
                    if (style.flags & style_flags::INVISIBLE) != 0 {
                        attr += 0x08;
                    }
                    if style.underline() != 0 {
                        attr += 0x10;
                    }
                    if (style.flags & style_flags::INVERSE) != 0 {
                        attr += 0x20;
                    }
                    if (style.flags & style_flags::BLINK) != 0 {
                        attr += 0x40;
                    }
                    if (style.flags & style_flags::BOLD) != 0 {
                        attr += 0x80;
                    }
                    ch = ch.wrapping_add(attr);
                }

                let extended = (style.flags
                    & (style_flags::FAINT | style_flags::ITALIC | style_flags::STRIKETHROUGH))
                    != 0
                    || style.underline() == 2;
                if flags.no_trim {
                    sum = sum.wrapping_add(ch);
                    if !flags.full
                        && cell.has_grapheme()
                        && let Some(cps) = page.cell_graphemes(ax, ly)
                    {
                        for &cp in cps {
                            sum = sum.wrapping_add(cp as u16);
                        }
                    }
                } else if first || ch != u16::from(b' ') || extended {
                    sum = sum.wrapping_add(ch);
                }
                first = flags.no_trim;
            }
            if !flags.no_trim {
                first = false;
            }
        }
        if flags.positive {
            sum
        } else {
            0u16.wrapping_sub(sum)
        }
    }

    fn dcs_hook(&mut self, dcs: Dcs<'_>) {
        self.dcs_state = match (dcs.intermediates, dcs.final_byte) {
            (b"$", b'q') => DcsState::Decrqss(Vec::new()),
            (b"+", b'q') => DcsState::Xtgettcap(Vec::new()),
            _ => DcsState::Ignore,
        };
    }

    fn dcs_put(&mut self, byte: u8) {
        match &mut self.dcs_state {
            DcsState::Decrqss(buf) | DcsState::Xtgettcap(buf) => {
                if buf.len() < MAX_DCS_BYTES {
                    buf.push(byte);
                }
            }
            DcsState::Inactive | DcsState::Ignore => {}
        }
    }

    fn dcs_unhook(&mut self, effects: Option<&mut dyn Effects>) {
        let state = core::mem::take(&mut self.dcs_state);
        let Some(eff) = effects else {
            return;
        };
        if !eff.has_write_pty() {
            return;
        }
        match state {
            DcsState::Decrqss(body) => {
                let reply = self.encode_decrqss(&body);
                eff.write_pty(reply.as_bytes());
            }
            DcsState::Xtgettcap(mut body) => {
                for b in &mut body {
                    *b = b.to_ascii_uppercase();
                }
                for key_bytes in body.split(|&b| b == b';') {
                    if key_bytes.is_empty() {
                        continue;
                    }
                    if let Ok(key) = core::str::from_utf8(key_bytes)
                        && let Some(reply) = self.lookup_xtgettcap(key)
                    {
                        eff.write_pty(reply.as_bytes());
                    }
                }
            }
            DcsState::Inactive | DcsState::Ignore => {}
        }
    }

    #[inline]
    pub fn mouse_shape(&self) -> MouseShape {
        self.mouse_shape
    }

    #[inline]
    pub fn mouse_shift_capture(&self) -> Option<bool> {
        self.mouse_shift_capture
    }

    fn pages_memory_usage(pages: &VecDeque<Box<Page>>) -> ScreenMemoryUsage {
        let mut virtual_bytes = 0u64;
        let mut resident_bytes = 0u64;
        for p in pages {
            virtual_bytes = virtual_bytes.saturating_add(p.virtual_bytes());
            resident_bytes = resident_bytes.saturating_add(p.resident_bytes());
        }
        ScreenMemoryUsage {
            pages: pages.len() as u64,
            virtual_bytes,
            resident_bytes,
        }
    }

    /// Gather per-screen memory usage (primary and optional alternate screen).
    pub fn memory_usage(&self) -> TerminalMemoryUsage {
        match self.active_screen {
            ScreenId::Primary => TerminalMemoryUsage {
                primary: Self::pages_memory_usage(&self.pages),
                alternate: self
                    .inactive_screen
                    .as_deref()
                    .map(|other| Self::pages_memory_usage(&other.pages)),
            },
            ScreenId::Alternate => TerminalMemoryUsage {
                primary: self
                    .inactive_screen
                    .as_deref()
                    .map_or_else(ScreenMemoryUsage::default, |other| {
                        Self::pages_memory_usage(&other.pages)
                    }),
                alternate: Some(Self::pages_memory_usage(&self.pages)),
            },
        }
    }

    #[inline]
    pub fn scrolling_region(&self) -> ScrollingRegion {
        self.scrolling_region
    }

    /// Borrow the terminal's dynamic colors (fg, bg, cursor, palette).
    #[inline]
    pub fn colors(&self) -> &TerminalColors {
        &self.colors
    }

    #[inline]
    pub fn modes_state(&self) -> &ModeState {
        &self.modes
    }

    #[inline]
    pub fn tabstop_at(&self, col: usize) -> bool {
        self.tabstops.get(col)
    }

    #[inline]
    pub fn cursor_style_full(&self) -> Style {
        self.cursor_style
    }

    #[inline]
    pub fn active_hyperlink(&self) -> Option<&HyperlinkEntry> {
        self.active_hyperlink.as_ref()
    }

    #[inline]
    pub fn cursor_protected(&self) -> bool {
        self.cursor_protected
    }

    #[inline]
    pub fn charset_state(&self) -> &CharsetState {
        &self.charset
    }

    /// Set or clear the configured default foreground color (marks colors dirty).
    pub fn set_default_foreground(&mut self, color: Option<Rgb>) {
        self.colors.foreground.default = color;
        self.colors_dirty = true;
    }

    /// Set or clear the configured default background color (marks colors dirty).
    pub fn set_default_background(&mut self, color: Option<Rgb>) {
        self.colors.background.default = color;
        self.colors_dirty = true;
    }

    /// Set or clear the configured default cursor color (marks colors dirty).
    pub fn set_default_cursor(&mut self, color: Option<Rgb>) {
        self.colors.cursor.default = color;
        self.colors_dirty = true;
    }

    /// Set or reset the configured default 256-color palette (marks colors dirty).
    pub fn set_default_palette(&mut self, palette: Option<Palette>) {
        match palette {
            Some(p) => self.colors.palette.change_default(p),
            None => self.colors.palette.reset_default(),
        }
        self.colors_dirty = true;
    }

    /// Take and clear the `colors_dirty` flag (consumed by render state updates).
    #[inline]
    pub fn take_colors_dirty(&mut self) -> bool {
        core::mem::take(&mut self.colors_dirty)
    }

    /// Inspect whether terminal colors have changed since the last render sync.
    #[inline]
    pub fn colors_dirty(&self) -> bool {
        self.colors_dirty
    }

    fn color_for_xterm(&self, target: ColorTarget) -> Option<Rgb> {
        match target {
            ColorTarget::Palette(i) => Some(self.colors.palette.current[usize::from(i)]),
            ColorTarget::Dynamic(10) => self.colors.foreground.get(),
            ColorTarget::Dynamic(11) => self.colors.background.get(),
            ColorTarget::Dynamic(12) => self.colors.cursor.get(),
            _ => None,
        }
    }

    fn apply_color_operation(
        &mut self,
        requests: &[ColorRequest],
        terminator: OscTerminator,
        effects: Option<&mut dyn Effects>,
    ) {
        let mut response: Vec<u8> = Vec::new();
        let can_reply = effects.as_ref().is_some_and(|e| e.has_write_pty());
        for &req in requests {
            match req {
                ColorRequest::Set(target, rgb) => match target {
                    ColorTarget::Palette(i) => {
                        self.colors.palette.set(i, rgb);
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(10) => {
                        self.colors.foreground.set(rgb);
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(11) => {
                        self.colors.background.set(rgb);
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(12) => {
                        self.colors.cursor.set(rgb);
                        self.colors_dirty = true;
                    }
                    _ => {}
                },
                ColorRequest::Reset(target) => match target {
                    ColorTarget::Palette(i) => {
                        self.colors.palette.reset(i);
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(10) => {
                        self.colors.foreground.reset();
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(11) => {
                        self.colors.background.reset();
                        self.colors_dirty = true;
                    }
                    ColorTarget::Dynamic(12) => {
                        self.colors.cursor.reset();
                        self.colors_dirty = true;
                    }
                    _ => {}
                },
                ColorRequest::ResetPalette => {
                    if self.colors.palette.mask.count() > 0 {
                        self.colors.palette.reset_all();
                        self.colors_dirty = true;
                    }
                }
                ColorRequest::ResetSpecial => {}
                ColorRequest::Query(target) => {
                    if !can_reply {
                        continue;
                    }
                    let Some(c) = self.color_for_xterm(target) else {
                        continue;
                    };
                    let encoded = c.encode_rgb16();
                    match target {
                        ColorTarget::Palette(i) => {
                            response.extend_from_slice(format!("\x1b]4;{i};{encoded}").as_bytes());
                            response.extend_from_slice(terminator.as_bytes());
                        }
                        ColorTarget::Dynamic(d @ 10..=12) => {
                            response.extend_from_slice(format!("\x1b]{d};{encoded}").as_bytes());
                            response.extend_from_slice(terminator.as_bytes());
                        }
                        _ => {}
                    }
                }
            }
        }
        if !response.is_empty()
            && let Some(eff) = effects
        {
            eff.write_pty(&response);
        }
    }

    /// Switch active screen (`Primary` <-> `Alternate`), returning `true` if the screen changed
    /// (translated from Ghostty `Terminal.switchScreen`, `Terminal.zig:5773-5840`).
    pub fn switch_screen(&mut self, target: ScreenId) -> bool {
        if self.active_screen == target {
            return false;
        }
        // Always end hyperlink state on the outgoing screen.
        self.active_hyperlink = None;
        let outgoing_charset = self.charset;

        let next_serial = self.alloc_page_serial();
        let mut other = self
            .inactive_screen
            .take()
            .unwrap_or_else(|| InactiveScreen::new_blank(self.cols, self.rows, next_serial));

        core::mem::swap(&mut self.pages, &mut other.pages);
        core::mem::swap(&mut self.total_rows, &mut other.total_rows);
        core::mem::swap(&mut self.viewport, &mut other.viewport);
        core::mem::swap(&mut self.cursor_x, &mut other.cursor_x);
        core::mem::swap(&mut self.cursor_y, &mut other.cursor_y);
        core::mem::swap(&mut self.pending_wrap, &mut other.pending_wrap);
        core::mem::swap(&mut self.cursor_style, &mut other.cursor_style);
        core::mem::swap(&mut self.cursor_protected, &mut other.cursor_protected);
        core::mem::swap(
            &mut self.cursor_semantic_content,
            &mut other.cursor_semantic_content,
        );
        core::mem::swap(
            &mut self.cursor_semantic_clear_eol,
            &mut other.cursor_semantic_clear_eol,
        );
        core::mem::swap(
            &mut self.semantic_prompt_seen,
            &mut other.semantic_prompt_seen,
        );
        core::mem::swap(&mut self.protected_mode, &mut other.protected_mode);
        core::mem::swap(&mut self.charset, &mut other.charset);
        core::mem::swap(&mut self.saved_cursor, &mut other.saved_cursor);
        core::mem::swap(&mut self.active_hyperlink, &mut other.active_hyperlink);
        core::mem::swap(&mut self.kitty_keyboard, &mut other.kitty_keyboard);
        core::mem::swap(&mut self.tracked_pins, &mut other.tracked_pins);
        core::mem::swap(&mut self.selection, &mut other.selection);
        core::mem::swap(&mut self.dirty_rows, &mut other.dirty_rows);

        self.inactive_screen = Some(other);
        self.active_screen = target;
        // Carry charset state onto the incoming screen (Ghostty Terminal.zig:5814).
        self.charset = outgoing_charset;
        self.active_hyperlink = None;
        for y in 0..self.rows {
            self.mark_active_dirty(y);
        }
        true
    }

    /// Switch screen using legacy/xterm mode semantics (`?47`, `?1047`, `?1049`)
    /// (translated from Ghostty `Terminal.switchScreenMode`, `Terminal.zig:5851-5920`).
    pub fn switch_screen_mode(&mut self, mode: SwitchScreenMode, enabled: bool) {
        match mode {
            SwitchScreenMode::Legacy47 => {}
            SwitchScreenMode::Alt1047 => {
                if !enabled && self.active_screen == ScreenId::Alternate {
                    self.erase_display(2, false);
                }
            }
            SwitchScreenMode::AltSaveCursorClearEnter1049 => {
                if enabled {
                    self.save_cursor();
                }
            }
        }

        let old_cursor = (
            self.cursor_x,
            self.cursor_y,
            self.pending_wrap,
            self.cursor_style,
            self.cursor_protected,
        );
        let to = if enabled {
            ScreenId::Alternate
        } else {
            ScreenId::Primary
        };
        let changed = self.switch_screen(to);

        match mode {
            SwitchScreenMode::Legacy47 | SwitchScreenMode::Alt1047 => {
                if changed {
                    self.cursor_x = old_cursor.0.min(self.cols - 1);
                    self.cursor_y = old_cursor.1.min(self.rows - 1);
                    self.pending_wrap = old_cursor.2;
                    self.cursor_style = old_cursor.3;
                    self.cursor_protected = old_cursor.4;
                    self.active_hyperlink = None;
                }
            }
            SwitchScreenMode::AltSaveCursorClearEnter1049 => {
                if enabled {
                    self.erase_display(2, false);
                    if changed {
                        self.cursor_x = old_cursor.0.min(self.cols - 1);
                        self.cursor_y = old_cursor.1.min(self.rows - 1);
                        self.pending_wrap = old_cursor.2;
                        self.cursor_style = old_cursor.3;
                        self.cursor_protected = old_cursor.4;
                        self.active_hyperlink = None;
                    }
                } else {
                    self.restore_cursor();
                }
            }
        }
    }

    /// Resize the terminal grid to `new_cols × new_rows` and optionally update pixel geometry
    /// from `(cell_width_px, cell_height_px)` (translated from Ghostty `Terminal.resize`).
    pub fn resize(
        &mut self,
        new_cols: u16,
        new_rows: u16,
        cell_size_px: Option<(u32, u32)>,
    ) -> Result<(), InvalidResize> {
        if new_cols == 0 || new_rows == 0 {
            return Err(InvalidResize);
        }
        if let Some((cw, ch)) = cell_size_px {
            self.width_px = u32::from(new_cols).saturating_mul(cw);
            self.height_px = u32::from(new_rows).saturating_mul(ch);
        }
        self.modes.set(Mode::SynchronizedOutput, false);
        if self.cols == new_cols && self.rows == new_rows {
            return Ok(());
        }

        let old_cols = self.cols;
        let old_rows = self.rows;
        let primary_reflow = self.modes.get(Mode::Wraparound);
        let primary_no_sb = !self.primary_allows_scrollback();
        let pull_sb = self.resize_pull_scrollback;

        // Resize active screen (tracking `saved_cursor` as a temporary pin across resize,
        // matching Ghostty `Screen.zig:2150-2158`).
        const SAVED_CURSOR_PIN_ID: u64 = u64::MAX;
        let active_is_primary = self.active_screen == ScreenId::Primary;
        let old_active_sb = self.total_rows.saturating_sub(usize::from(old_rows));
        if let Some(saved) = self.saved_cursor.as_ref() {
            self.tracked_pins.insert(
                SAVED_CURSOR_PIN_ID,
                TrackedPinEntry {
                    screen_y: Some(old_active_sb + usize::from(saved.y)),
                    x: saved.x,
                },
            );
        }
        resize_screen_pages(
            &mut self.pages,
            &mut self.total_rows,
            old_cols,
            old_rows,
            &mut self.cursor_x,
            &mut self.cursor_y,
            &mut self.pending_wrap,
            &mut self.tracked_pins,
            &mut self.next_page_serial,
            new_cols,
            new_rows,
            if active_is_primary {
                primary_reflow
            } else {
                false
            },
            if active_is_primary {
                primary_no_sb
            } else {
                true
            },
            pull_sb,
        );
        if let Some(entry) = self.tracked_pins.remove(&SAVED_CURSOR_PIN_ID)
            && let Some(saved) = self.saved_cursor.as_mut()
        {
            let new_sb = self.total_rows.saturating_sub(usize::from(new_rows));
            if let Some(sy) = entry.screen_y
                && sy >= new_sb
            {
                saved.x = entry.x.min(new_cols - 1);
                saved.y = (sy - new_sb).min(usize::from(new_rows - 1)) as u16;
            } else {
                saved.x = 0;
                saved.y = 0;
            }
        }

        // Resize inactive screen if allocated.
        if let Some(other) = self.inactive_screen.as_deref_mut() {
            let other_is_primary = !active_is_primary;
            let old_other_sb = other.total_rows.saturating_sub(usize::from(old_rows));
            if let Some(saved) = other.saved_cursor.as_ref() {
                other.tracked_pins.insert(
                    SAVED_CURSOR_PIN_ID,
                    TrackedPinEntry {
                        screen_y: Some(old_other_sb + usize::from(saved.y)),
                        x: saved.x,
                    },
                );
            }
            resize_screen_pages(
                &mut other.pages,
                &mut other.total_rows,
                old_cols,
                old_rows,
                &mut other.cursor_x,
                &mut other.cursor_y,
                &mut other.pending_wrap,
                &mut other.tracked_pins,
                &mut self.next_page_serial,
                new_cols,
                new_rows,
                if other_is_primary {
                    primary_reflow
                } else {
                    false
                },
                if other_is_primary {
                    primary_no_sb
                } else {
                    true
                },
                pull_sb,
            );
            if let Some(entry) = other.tracked_pins.remove(&SAVED_CURSOR_PIN_ID)
                && let Some(saved) = other.saved_cursor.as_mut()
            {
                let new_sb = other.total_rows.saturating_sub(usize::from(new_rows));
                if let Some(sy) = entry.screen_y
                    && sy >= new_sb
                {
                    saved.x = entry.x.min(new_cols - 1);
                    saved.y = (sy - new_sb).min(usize::from(new_rows - 1)) as u16;
                } else {
                    saved.x = 0;
                    saved.y = 0;
                }
            }
            let dirty_words = usize::from(new_rows).div_ceil(64);
            other.dirty_rows = vec![0; dirty_words];
        }

        self.cols = new_cols;
        self.rows = new_rows;
        self.scrolling_region = ScrollingRegion::full(new_cols, new_rows);
        if new_cols != old_cols {
            self.tabstops = Tabstops::new(usize::from(new_cols), TABSTOP_INTERVAL);
        }
        let dirty_words = usize::from(new_rows).div_ceil(64);
        self.dirty_rows = vec![0; dirty_words];
        for y in 0..new_rows {
            self.mark_active_dirty(y);
        }
        // Clamp viewport state against new scrollback geometry.
        let new_sb = self.scrollback_rows();
        if !self.screen_allows_scrollback() || new_sb == 0 {
            self.viewport = ViewportState::Active;
        } else if let ViewportState::Row(r) = self.viewport
            && r >= new_sb
        {
            self.viewport = ViewportState::Active;
        }
        let primary_allows_sb = self.primary_allows_scrollback();
        if let Some(other) = self.inactive_screen.as_deref_mut() {
            let other_sb = other.total_rows.saturating_sub(usize::from(new_rows));
            if active_is_primary || !primary_allows_sb || other_sb == 0 {
                other.viewport = ViewportState::Active;
            } else if let ViewportState::Row(r) = other.viewport
                && r >= other_sb
            {
                other.viewport = ViewportState::Active;
            }
        }
        self.prune_primary_scrollback();
        Ok(())
    }

    /// Resize the terminal and invoke `effects` (`render_hold(false)` if synchronized output
    /// was active, and a mode-2048 in-band size report if enabled and `cell_size_px` is given).
    pub fn resize_with_effects(
        &mut self,
        new_cols: u16,
        new_rows: u16,
        cell_size_px: Option<(u32, u32)>,
        effects: &mut dyn Effects,
    ) -> Result<(), InvalidResize> {
        let was_sync = self.modes.get(Mode::SynchronizedOutput);
        self.resize(new_cols, new_rows, cell_size_px)?;
        if was_sync {
            effects.render_hold(false);
        }
        if let Some((cw, ch)) = cell_size_px
            && self.modes.get(Mode::InBandSizeReports)
            && effects.has_write_pty()
        {
            let reply = size_report::encode_string(
                SizeReportStyle::Mode2048,
                SizeReportSize {
                    rows: new_rows,
                    columns: new_cols,
                    cell_width: cw,
                    cell_height: ch,
                },
            );
            effects.write_pty(reply.as_bytes());
        }
        Ok(())
    }

    /// Perform a full terminal reset (`RIS`, `ESC c`, and `ghostty_terminal_reset`).
    pub fn full_reset(&mut self) {
        self.primary_generation = self.primary_generation.wrapping_add(1);
        self.alternate_generation = self.alternate_generation.wrapping_add(1);
        self.tracked_pins.clear();
        self.selection = None;
        self.active_screen = ScreenId::Primary;
        self.inactive_screen = None;
        let page_cap = PAGE_ROWS.max(self.rows);
        let serial = self.alloc_page_serial();
        let mut page = Page::with_serial(self.cols, page_cap, serial);
        for _ in 0..self.rows {
            page.push_blank_row();
        }
        self.pages.clear();
        self.pages.push_back(page);
        self.total_rows = usize::from(self.rows);
        self.viewport = ViewportState::Active;
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.pending_wrap = false;
        self.cursor_style = Style::default();
        self.cursor_shape = self.default_cursor_shape;
        self.cursor_shape_explicit = false;
        self.cursor_protected = false;
        self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
        self.cursor_semantic_clear_eol = false;
        self.semantic_prompt_seen = false;
        self.protected_mode = ProtectedMode::Off;
        self.charset = CharsetState::new();
        self.saved_cursor = None;
        self.scrolling_region = ScrollingRegion::full(self.cols, self.rows);
        self.tabstops.reset(TABSTOP_INTERVAL);
        self.modes.reset();
        self.kitty_keyboard = KittyKeyboardStack::new();
        self.mouse_event = MouseEventMode::None;
        self.mouse_format = MouseFormat::X10;
        self.mouse_shape = MouseShape::Text;
        self.mouse_shift_capture = None;
        self.xt_checksum_flags = self.xt_checksum_default;
        self.kitty_clipboard_write = None;
        self.kitty_clipboard_grants.clear();
        self.dcs_state = DcsState::Inactive;
        self.apc_active = false;
        self.apc_buf.clear();
        self.apc_truncated = false;
        self.modify_other_keys_2 = false;
        self.previous_char = None;
        self.active_hyperlink = None;
        self.colors.foreground.reset();
        self.colors.background.reset();
        self.colors.cursor.reset();
        self.colors.palette.reset_all();
        self.colors_dirty = true;
        for y in 0..self.rows {
            self.mark_active_dirty(y);
        }
    }

    /// Perform a soft terminal reset (`DECSTR`, `CSI ! p`)
    /// (translated from Ghostty `Terminal.softReset`, `Terminal.zig:6011-6056`).
    pub fn soft_reset(&mut self) {
        const RESET_MODES: [Mode; 10] = [
            Mode::CursorVisible,
            Mode::Insert,
            Mode::Origin,
            Mode::Wraparound,
            Mode::ReverseWrap,
            Mode::ReverseWrapExtended,
            Mode::DisableKeyboard,
            Mode::CursorKeys,
            Mode::KeypadKeys,
            Mode::EnableLeftAndRightMargin,
        ];
        for mode in RESET_MODES {
            self.modes.set(mode, self.modes.get_default(mode));
        }
        self.scrolling_region = ScrollingRegion::full(self.cols, self.rows);
        self.cursor_style = Style::default();
        self.cursor_shape = self.default_cursor_shape;
        self.cursor_shape_explicit = false;
        self.cursor_protected = false;
        self.protected_mode = ProtectedMode::Off;
        self.charset = CharsetState::new();
        self.saved_cursor = None;
        self.modify_other_keys_2 = false;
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

    /// Feed raw VT bytes into the terminal while routing queries and notifications to `effects`.
    pub fn feed_with_effects(&mut self, bytes: &[u8], effects: &mut dyn Effects) {
        let mut stream = core::mem::take(&mut self.stream);
        let mut dispatch = EffectDispatch {
            term: self,
            effects,
        };
        stream.feed(bytes, &mut dispatch);
        self.stream = stream;
    }

    /// Feed raw VT bytes until one of the requested `boundaries` is reached.
    pub fn feed_until(&mut self, bytes: &[u8], boundaries: BoundarySet) -> Option<Stop> {
        let mut stream = core::mem::take(&mut self.stream);
        let stop = stream.feed_until(bytes, boundaries, self);
        self.stream = stream;
        stop
    }

    /// Feed raw VT bytes with `effects` until one of the requested `boundaries` is reached.
    pub fn feed_until_with_effects(
        &mut self,
        bytes: &[u8],
        boundaries: BoundarySet,
        effects: &mut dyn Effects,
    ) -> Option<Stop> {
        let mut stream = core::mem::take(&mut self.stream);
        let mut dispatch = EffectDispatch {
            term: self,
            effects,
        };
        let stop = stream.feed_until(bytes, boundaries, &mut dispatch);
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

    #[inline]
    fn row_semantic_prompt_at_screen(&self, screen_y: usize) -> u8 {
        let Some((pidx, ly)) = self.locate_screen_row(screen_y) else {
            return ROW_SEMANTIC_NONE;
        };
        self.pages[pidx]
            .row(ly)
            .map_or(ROW_SEMANTIC_NONE, PackedRow::semantic_prompt)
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

    fn scroll_viewport_prompt(&mut self, delta: isize) {
        if delta == 0 {
            return;
        }
        let sb = self.scrollback_rows();
        let total = self.total_rows;
        let tl = self.viewport_row_offset();
        let mut rem = delta.unsigned_abs();
        let mut found: Option<usize> = None;

        if delta < 0 {
            let mut cur_opt = tl.checked_sub(1);
            while rem > 0 {
                let Some(mut y) = cur_opt else { break };
                let mut hit: Option<usize> = None;
                loop {
                    match self.row_semantic_prompt_at_screen(y) {
                        ROW_SEMANTIC_NONE => {}
                        ROW_SEMANTIC_PROMPT => {
                            cur_opt = y.checked_sub(1);
                            hit = Some(y);
                            break;
                        }
                        _ => {
                            // Prompt continuation: walk up to find prompt start or non-prompt.
                            let mut end = y;
                            let mut resolved = None;
                            while let Some(prior) = end.checked_sub(1) {
                                match self.row_semantic_prompt_at_screen(prior) {
                                    ROW_SEMANTIC_NONE => {
                                        cur_opt = Some(prior);
                                        resolved = Some(end);
                                        break;
                                    }
                                    ROW_SEMANTIC_PROMPT => {
                                        cur_opt = prior.checked_sub(1);
                                        resolved = Some(prior);
                                        break;
                                    }
                                    _ => {
                                        end = prior;
                                    }
                                }
                            }
                            if let Some(r) = resolved {
                                hit = Some(r);
                            } else {
                                cur_opt = None;
                                hit = Some(y);
                            }
                            break;
                        }
                    }
                    let Some(prev) = y.checked_sub(1) else {
                        cur_opt = None;
                        break;
                    };
                    y = prev;
                }
                let Some(p) = hit else { break };
                found = Some(p);
                rem -= 1;
            }
        } else {
            if tl + 1 >= total {
                return;
            }
            let mut adjusted = tl + 1;
            if self.row_semantic_prompt_at_screen(tl) != ROW_SEMANTIC_NONE {
                while self.row_semantic_prompt_at_screen(adjusted)
                    == ROW_SEMANTIC_PROMPT_CONTINUATION
                {
                    if adjusted + 1 < total {
                        adjusted += 1;
                    } else {
                        break;
                    }
                }
            }
            let mut cur_opt = Some(adjusted);
            while rem > 0 {
                let Some(mut y) = cur_opt else { break };
                let mut hit: Option<usize> = None;
                while y < total {
                    match self.row_semantic_prompt_at_screen(y) {
                        ROW_SEMANTIC_NONE => {
                            y += 1;
                        }
                        _ => {
                            let mut next = y + 1;
                            while next < total
                                && self.row_semantic_prompt_at_screen(next)
                                    == ROW_SEMANTIC_PROMPT_CONTINUATION
                            {
                                next += 1;
                            }
                            cur_opt = if next < total { Some(next) } else { None };
                            hit = Some(y);
                            break;
                        }
                    }
                }
                if hit.is_none() {
                    break;
                }
                found = hit;
                rem -= 1;
            }
        }

        if let Some(p) = found {
            if p >= sb {
                self.viewport = ViewportState::Active;
            } else {
                self.viewport = ViewportState::Row(p);
            }
        }
    }

    /// Return whether the cursor is currently at a shell prompt (OSC 133),
    /// matching Ghostty `Terminal.cursorIsAtPrompt`.
    pub fn cursor_is_at_prompt(&self) -> bool {
        if self.active_screen == ScreenId::Alternate {
            return false;
        }
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        if self.pages[pidx]
            .row(ly)
            .is_some_and(|r| r.semantic_prompt() != ROW_SEMANTIC_NONE)
        {
            return true;
        }
        self.cursor_semantic_content != CELL_SEMANTIC_OUTPUT
    }

    fn semantic_prompt_fresh_line(&mut self) {
        let left_margin = if self.cursor_x < self.scrolling_region.left {
            0
        } else {
            self.scrolling_region.left
        };
        if self.cursor_x == left_margin {
            return;
        }
        self.carriage_return();
        self.index();
    }

    fn cursor_set_semantic_prompt(&mut self, kind: u8) {
        self.semantic_prompt_seen = true;
        self.cursor_semantic_content = CELL_SEMANTIC_PROMPT;
        self.cursor_semantic_clear_eol = false;
        let row_marker = match kind {
            b'c' | b's' => ROW_SEMANTIC_PROMPT_CONTINUATION,
            _ => ROW_SEMANTIC_PROMPT,
        };
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        self.pages[pidx]
            .row_mut(ly)
            .expect("row")
            .set_semantic_prompt(row_marker);
    }

    fn parse_semantic_prompt_kind(opts: &[u8]) -> u8 {
        for part in opts.split(|&b| b == b';') {
            if let Some(val) = part.strip_prefix(b"k=")
                && val.len() == 1
                && matches!(val[0], b'i' | b'r' | b'c' | b's')
            {
                return val[0];
            }
        }
        b'i'
    }

    fn parse_semantic_prompt_event(payload: &[u8]) -> Option<SemanticPromptEvent> {
        if payload.is_empty() || (payload.len() > 1 && payload[1] != b';') {
            return None;
        }
        let opts = if payload.len() > 2 {
            &payload[2..]
        } else {
            b""
        };
        let to_prompt_kind = |k: u8| match k {
            b'r' => SemanticPromptPromptKind::Right,
            b'c' => SemanticPromptPromptKind::Continuation,
            b's' => SemanticPromptPromptKind::Secondary,
            _ => SemanticPromptPromptKind::Primary,
        };
        match payload[0] {
            b'L' => None,
            b'A' | b'N' | b'P' => Some(SemanticPromptEvent {
                kind: SemanticPromptKind::PromptStart,
                prompt_kind: to_prompt_kind(Self::parse_semantic_prompt_kind(opts)),
                exit_code: None,
                command: Vec::new(),
                error: Vec::new(),
            }),
            b'B' | b'I' => Some(SemanticPromptEvent {
                kind: SemanticPromptKind::InputStart,
                prompt_kind: SemanticPromptPromptKind::Primary,
                exit_code: None,
                command: Vec::new(),
                error: Vec::new(),
            }),
            b'C' => {
                let mut command = Vec::new();
                for part in opts.split(|&b| b == b';') {
                    if let Some(val) = part.strip_prefix(b"cmdline_url=") {
                        command = Self::url_percent_decode(val);
                        break;
                    }
                    if let Some(val) = part.strip_prefix(b"cmdline=") {
                        command = Self::printf_q_decode(val);
                        break;
                    }
                }
                Some(SemanticPromptEvent {
                    kind: SemanticPromptKind::OutputStart,
                    prompt_kind: SemanticPromptPromptKind::Primary,
                    exit_code: None,
                    command,
                    error: Vec::new(),
                })
            }
            b'D' => {
                let mut parts = opts.split(|&b| b == b';');
                let exit_code = parts
                    .next()
                    .and_then(|first| core::str::from_utf8(first).ok())
                    .and_then(|s| s.parse::<i32>().ok());
                let mut error = Vec::new();
                for part in opts.split(|&b| b == b';') {
                    if let Some(val) = part.strip_prefix(b"err=") {
                        error = val.to_vec();
                        break;
                    }
                }
                Some(SemanticPromptEvent {
                    kind: SemanticPromptKind::CommandEnd,
                    prompt_kind: SemanticPromptPromptKind::Primary,
                    exit_code,
                    command: Vec::new(),
                    error,
                })
            }
            _ => None,
        }
    }

    fn url_percent_decode(input: &[u8]) -> Vec<u8> {
        let hex = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            }
        };
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            if input[i] == b'%'
                && i + 2 < input.len()
                && let (Some(hi), Some(lo)) = (hex(input[i + 1]), hex(input[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
            out.push(input[i]);
            i += 1;
        }
        out
    }

    fn printf_q_decode(input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            if input[i] == b'\\' && i + 1 < input.len() {
                i += 1;
                out.push(input[i]);
            } else {
                out.push(input[i]);
            }
            i += 1;
        }
        out
    }

    fn parse_program_status_report(payload: &[u8]) -> Option<ProgramStatusReport> {
        let mut state: Option<ProgramStatusState> = None;
        let mut kind = ProgramStatusKind::None;
        let mut progress: i8 = -1;
        let mut id = Vec::new();
        let mut app = Vec::new();
        let mut title = Vec::new();
        let mut message = Vec::new();

        for part in payload.split(|&b| b == b':') {
            let Some(eq) = part.iter().position(|&b| b == b'=') else {
                continue;
            };
            let key = &part[..eq];
            let val = &part[eq + 1..];
            match key {
                b"state" => {
                    state = match val {
                        b"idle" => Some(ProgramStatusState::Idle),
                        b"working" => Some(ProgramStatusState::Working),
                        b"done" => Some(ProgramStatusState::Done),
                        b"blocked" => Some(ProgramStatusState::Blocked),
                        b"error" => Some(ProgramStatusState::Error),
                        b"clear" => Some(ProgramStatusState::Clear),
                        _ => return None,
                    };
                }
                b"kind" => {
                    kind = match val {
                        b"permission" => ProgramStatusKind::Permission,
                        b"question" => ProgramStatusKind::Question,
                        b"auth" => ProgramStatusKind::Auth,
                        b"" => ProgramStatusKind::None,
                        _ => continue,
                    };
                }
                b"progress" => {
                    if let Ok(s) = core::str::from_utf8(val)
                        && let Ok(v) = s.parse::<u8>()
                    {
                        progress = v.min(100) as i8;
                    }
                }
                b"id" => id = val.to_vec(),
                b"app" => app = val.to_vec(),
                b"title" => {
                    if let Some(dec) = base64_decode(val) {
                        title = dec;
                    }
                }
                b"msg" => {
                    if let Some(dec) = base64_decode(val) {
                        message = dec;
                    }
                }
                _ => {}
            }
        }
        Some(ProgramStatusReport {
            state: state?,
            kind,
            progress,
            id,
            app,
            title,
            message,
        })
    }

    fn handle_program_status(
        &self,
        payload: &[u8],
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        if payload == b"?" {
            if effects.has_program_status() && effects.has_write_pty() {
                let mut reply =
                    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth"
                        .to_vec();
                reply.extend_from_slice(terminator.as_bytes());
                effects.write_pty(&reply);
            }
            return;
        }
        if !effects.has_program_status() {
            return;
        }
        if let Some(report) = Self::parse_program_status_report(payload) {
            effects.program_status(&report);
        }
    }

    fn apc_start(&mut self) {
        self.apc_active = true;
        self.apc_buf.clear();
        self.apc_truncated = false;
    }

    fn apc_put(&mut self, byte: u8) {
        if !self.apc_active {
            return;
        }
        let cap = self
            .unknown_max_bytes
            .max(if self.glyph_protocol { 4096 } else { 0 });
        if cap == 0 {
            return;
        }
        if self.apc_buf.len() < cap {
            self.apc_buf.push(byte);
        } else {
            self.apc_truncated = true;
        }
    }

    fn apc_cancel(&mut self) {
        self.apc_active = false;
        self.apc_buf.clear();
        self.apc_truncated = false;
    }

    fn apc_end(&mut self, effects: Option<&mut dyn Effects>) {
        if !self.apc_active {
            return;
        }
        self.apc_active = false;
        let buf = core::mem::take(&mut self.apc_buf);
        let truncated = core::mem::take(&mut self.apc_truncated);

        // Glyph protocol (`25a1;...`) when explicitly enabled.
        if self.glyph_protocol
            && let Some(rest) = buf.strip_prefix(b"25a1;")
        {
            if let Some(after_r) = rest.strip_prefix(b"r;") {
                let mut parts = after_r.split(|&b| b == b';');
                if let Some(cp_kv) = parts.next()
                    && let Some(hex) = cp_kv.strip_prefix(b"cp=")
                    && let Ok(hex_str) = core::str::from_utf8(hex)
                    && let Ok(cp) = u32::from_str_radix(hex_str, 16)
                {
                    self.glyph_glossary.insert(cp);
                    if let Some(eff) = effects
                        && eff.has_write_pty()
                    {
                        let reply = format!("\x1b_25a1;r;cp={hex_str};status=0\x1b\\");
                        eff.write_pty(reply.as_bytes());
                    }
                }
            } else if let Some(after_q) = rest.strip_prefix(b"q;")
                && let Some(hex) = after_q.strip_prefix(b"cp=")
                && let Ok(hex_str) = core::str::from_utf8(hex)
                && let Ok(cp) = u32::from_str_radix(hex_str, 16)
                && let Some(eff) = effects
                && eff.has_write_pty()
            {
                let status = if self.glyph_glossary.contains(&cp) {
                    "glossary"
                } else {
                    ""
                };
                let reply = format!("\x1b_25a1;q;cp={hex_str};status={status}\x1b\\");
                eff.write_pty(reply.as_bytes());
            }
            return;
        }

        if self.unknown_max_bytes > 0
            && let Some(eff) = effects
        {
            let trunc = truncated || buf.len() > self.unknown_max_bytes;
            let slice = &buf[..buf.len().min(self.unknown_max_bytes)];
            eff.unknown_apc(slice, trunc);
        }
    }

    /// Apply an OSC 133 semantic prompt command payload (translated from Ghostty
    /// `Terminal.semanticPrompt`, `Terminal.zig:2788-2914`).
    fn semantic_prompt(&mut self, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        if payload.len() > 1 && payload[1] != b';' {
            return;
        }
        let opts = if payload.len() > 2 {
            &payload[2..]
        } else {
            b""
        };
        match payload[0] {
            b'L' => self.semantic_prompt_fresh_line(),
            b'A' | b'N' => {
                self.semantic_prompt_fresh_line();
                if self.cursor_x == 0 {
                    let (pidx, ly) = self.locate_active_row(self.cursor_y);
                    let is_cont = self.pages[pidx]
                        .row(ly)
                        .is_some_and(PackedRow::wrap_continuation);
                    if is_cont {
                        self.row_clear_wrap_continuation(self.cursor_y);
                        let cur_screen = self.scrollback_rows() + usize::from(self.cursor_y);
                        if let Some(prev) = cur_screen.checked_sub(1) {
                            self.row_clear_wrap_screen(prev);
                        }
                    }
                }
                let kind = Self::parse_semantic_prompt_kind(opts);
                self.cursor_set_semantic_prompt(kind);
            }
            b'P' => {
                let kind = Self::parse_semantic_prompt_kind(opts);
                self.cursor_set_semantic_prompt(kind);
            }
            b'B' => {
                self.semantic_prompt_seen = true;
                self.cursor_semantic_content = CELL_SEMANTIC_INPUT;
                self.cursor_semantic_clear_eol = false;
            }
            b'I' => {
                self.semantic_prompt_seen = true;
                self.cursor_semantic_content = CELL_SEMANTIC_INPUT;
                self.cursor_semantic_clear_eol = true;
            }
            b'C' => {
                self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
                self.cursor_semantic_clear_eol = false;
                if self.cursor_x == 0 {
                    let (pidx, ly) = self.locate_active_row(self.cursor_y);
                    let row = self.pages[pidx].row_mut(ly).expect("row");
                    if row.semantic_prompt() != ROW_SEMANTIC_NONE {
                        row.set_semantic_prompt(ROW_SEMANTIC_NONE);
                    }
                }
            }
            b'D' => {
                self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
                self.cursor_semantic_clear_eol = false;
            }
            _ => {}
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

    #[inline]
    fn screen_generation(&self, screen: ScreenId) -> u64 {
        match screen {
            ScreenId::Primary => self.primary_generation,
            ScreenId::Alternate => self.alternate_generation,
        }
    }

    /// Generation counter for the currently active screen.
    #[inline]
    pub fn active_screen_generation(&self) -> u64 {
        self.screen_generation(self.active_screen)
    }

    /// Whether a semantic prompt sequence (OSC 133) has been observed on the active screen.
    #[inline]
    pub fn semantic_prompt_seen(&self) -> bool {
        self.semantic_prompt_seen
    }

    /// Monotonic token updated whenever scrollback history changes.
    #[inline]
    pub fn compression_activity(&self) -> u64 {
        self.compression_activity
    }

    #[inline]
    fn alloc_page_serial(&mut self) -> u64 {
        let s = self.next_page_serial;
        self.next_page_serial = self.next_page_serial.wrapping_add(1).max(1);
        s
    }

    /// Stable opaque row identity `[page_serial, slot + 1]` for `screen_y`
    /// (invariant across viewport scrolling and front-row pruning, never `[0, 0]`).
    #[inline]
    pub fn row_id_at(&self, screen_y: usize) -> Option<[u64; 2]> {
        let (page, ly) = self.resolve_screen_page(screen_y)?;
        let row = page.row(ly)?;
        let cols = usize::from(page.cols()).max(1);
        let slot = (row.cell_start() / cols) as u64;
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
            let serial = self.alloc_page_serial();
            self.pages
                .push_back(Page::with_serial(self.cols, cap, serial));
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
        self.compression_activity = self.compression_activity.wrapping_add(1);

        self.prune_primary_scrollback();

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

    /// Copy a slice of cells `[left..=right]` (with style, grapheme, and hyperlink remapping)
    /// from active row `src_y` to active row `dst_y`.
    fn copy_row_range(&mut self, src_y: u16, dst_y: u16, left: u16, right: u16, full_width: bool) {
        let (sp, sly) = self.locate_active_row(src_y);
        let (dp, dly) = self.locate_active_row(dst_y);
        let l = usize::from(left);
        let r_excl = usize::from(right) + 1;

        let src_row = self.pages[sp].row(sly).expect("src row");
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
            let drow = dst_page.row_mut(dly).expect("dst row");
            let start = drow.cell_start() as u64;
            drow.0 = start | (src_row.0 & !0xFFFF_FFFF) | PackedRow::DIRTY_BIT;
        } else {
            dst_page.update_row_extra_flags(dly);
            let drow = dst_page.row_mut(dly).expect("dst row");
            if src_row.styled() {
                drow.set_styled(true);
            }
            drow.set_dirty(true);
        }
        self.mark_active_dirty(dst_y);
    }

    /// Fill `[left..=right]` on active row `y` with `blank`, resetting row flags when `full_width`.
    fn clear_row_region(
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
            let drow = dst_page.row_mut(dly).expect("dst row");
            drow.clear_flags_keep_cells();
            if blank != PackedCell::EMPTY {
                drow.set_styled(true);
            }
        } else {
            dst_page.update_row_extra_flags(dly);
            let drow = dst_page.row_mut(dly).expect("dst row");
            if blank != PackedCell::EMPTY {
                drow.set_styled(true);
            }
            drow.set_dirty(true);
        }
        self.mark_active_dirty(y);
    }

    /// Scroll rows `0..=bottom` up by 1 into scrollback (Ghostty `Screen.cursorScrollAbove`),
    /// leaving rows `(bottom + 1)..rows` intact in place.
    fn scroll_above_into_scrollback(&mut self, bottom: u16) {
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
    fn row_will_be_shifted(&mut self, active_y: u16) {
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
    fn insert_lines_at(&mut self, start_y: u16, count: usize) {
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
    fn delete_lines_at(&mut self, start_y: u16, count: usize) {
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
    fn insert_lines(&mut self, count: usize) {
        if count == 0 || !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        self.insert_lines_at(self.cursor_y, count);
        self.cursor_x = self.scrolling_region.left;
        self.pending_wrap = false;
    }

    /// `DL` (`CSI Ps M`): delete lines at cursor row inside the scrolling region.
    fn delete_lines(&mut self, count: usize) {
        if count == 0 || !self.scrolling_region.contains(self.cursor_x, self.cursor_y) {
            return;
        }
        self.delete_lines_at(self.cursor_y, count);
        self.cursor_x = self.scrolling_region.left;
        self.pending_wrap = false;
    }

    /// `SU` (`CSI Ps S`): scroll the active scrolling region up by `count` lines.
    /// Preserves cursor position and `pending_wrap` (matching Ghostty `Terminal.scrollUp`).
    fn scroll_up(&mut self, count: usize) {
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
    fn scroll_down(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.insert_lines_at(self.scrolling_region.top, count);
    }

    /// Reset soft-wrap on the cursor row, `wrap_continuation` on the next row,
    /// and any trailing `SpacerHead` on the cursor row (Ghostty `Screen.cursorResetWrap`).
    fn cursor_reset_wrap(&mut self) {
        self.pending_wrap = false;
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        let row = self.pages[pidx].row_mut(ly).expect("row");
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
                self.pages[pidx].row_mut(ly).expect("row").set_styled(true);
            }
        }
        self.mark_active_dirty(self.cursor_y);
    }

    /// Split any wide character or trailing `SpacerHead` straddling column boundary `x`
    /// on `active_y` (Ghostty `Screen.splitCellBoundary`).
    fn split_cell_boundary(&mut self, active_y: u16, x: u16) {
        let blank = self.blank_cell();
        let (pidx, ly) = self.locate_active_row(active_y);
        if x == self.cols {
            let row = self.pages[pidx].row(ly).expect("row");
            if !row.wrap() {
                return;
            }
            let last = usize::from(self.cols - 1);
            if self.pages[pidx].row_cells(ly)[last].wide() == CellWide::SpacerHead {
                self.pages[pidx].clear_cell_extras(self.cols - 1, ly);
                self.pages[pidx].row_cells_mut(ly)[last] = blank;
                if blank != PackedCell::EMPTY {
                    self.pages[pidx].row_mut(ly).expect("row").set_styled(true);
                }
            }
            return;
        }

        if x <= 1 && self.pages[pidx].row(ly).expect("row").wrap_continuation() {
            let first_wide = self.pages[pidx].row_cells(ly)[0].wide() == CellWide::Wide;
            if first_wide && active_y > 0 {
                let (pp, ply) = self.locate_active_row(active_y - 1);
                let last = usize::from(self.cols - 1);
                if self.pages[pp].row_cells(ply)[last].wide() == CellWide::SpacerHead {
                    self.pages[pp].clear_cell_extras(self.cols - 1, ply);
                    self.pages[pp].row_cells_mut(ply)[last] = blank;
                    let prow = self.pages[pp].row_mut(ply).expect("prev row");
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
                self.pages[pidx].row_mut(ly).expect("row").set_styled(true);
            }
        }
    }

    /// `ICH` (`CSI Ps @`): insert `count` blank characters at cursor within horizontal margins.
    fn insert_blanks(&mut self, count: usize) {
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
        let row = self.pages[pidx].row_mut(ly).expect("row");
        if blank != PackedCell::EMPTY {
            row.set_styled(true);
        }
        row.set_dirty(true);
        self.mark_active_dirty(self.cursor_y);
    }

    /// `DCH` (`CSI Ps P`): delete `count` characters at cursor within horizontal margins.
    fn delete_chars(&mut self, count_req: usize) {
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
            self.pages[pidx].row_mut(ly).expect("row").set_styled(true);
        }
        self.cursor_reset_wrap();
        self.pages[pidx].row_mut(ly).expect("row").set_dirty(true);
        self.mark_active_dirty(self.cursor_y);
    }

    /// `DECIC` (`CSI Ps ' }`): insert columns across all rows in the scrolling region.
    fn insert_columns(&mut self, count: usize) {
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
    fn delete_columns(&mut self, count: usize) {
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
    fn back_index(&mut self) {
        self.pending_wrap = false;
        if self.cursor_x == self.scrolling_region.left {
            self.insert_columns(1);
            return;
        }
        self.cursor_x = self.cursor_x.saturating_sub(1);
    }

    /// `DECFI` (`ESC 9`): forward index.
    fn forward_index(&mut self) {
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
    fn erase_chars(&mut self, count_req: usize) {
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
    fn print_repeat(&mut self, count_req: usize) {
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
    fn decaln(&mut self) {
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
            let row = self.pages[pidx].row_mut(ly).expect("row");
            row.clear_flags_keep_cells();
            if style_id != 0 {
                row.set_styled(true);
            }
            self.mark_active_dirty(y);
        }
    }

    /// `DECSC` / `SCOSC`: save cursor position and attributes.
    fn save_cursor(&mut self) {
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
    fn restore_cursor(&mut self) {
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
    fn set_top_and_bottom_margin(&mut self, margin: Margin) {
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
    fn set_left_and_right_margin(&mut self, margin: Margin) {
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
    fn set_cursor_pos(&mut self, row_req: u16, col_req: u16) {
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
    fn scroll_region_up_one_in_place(&mut self, top: u16, bottom: u16) {
        let blank = self.blank_cell();
        for y in top..bottom {
            self.copy_row_range(y + 1, y, 0, self.cols - 1, true);
        }
        self.clear_row_region(bottom, 0, self.cols - 1, blank, true);
    }

    /// `IND`: move cursor down one line within the scrolling region, scrolling if at bottom margin.
    fn index(&mut self) {
        self.pending_wrap = false;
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
                self.pages[pidx]
                    .row_mut(ly)
                    .expect("row")
                    .set_semantic_prompt(ROW_SEMANTIC_PROMPT_CONTINUATION);
            }
        }
    }

    /// `LF`: index, plus CR if `LNM` (mode 20) is set.
    #[inline]
    fn linefeed(&mut self) {
        self.index();
        if self.modes.get(Mode::Linefeed) {
            self.carriage_return();
        }
    }

    /// `CR`: move cursor to left margin (or column 0 if left of left margin outside origin mode).
    #[inline]
    fn carriage_return(&mut self) {
        self.pending_wrap = false;
        if self.modes.get(Mode::Origin) || self.cursor_x >= self.scrolling_region.left {
            self.cursor_x = self.scrolling_region.left;
        } else {
            self.cursor_x = 0;
        }
    }

    /// `CUU`: move cursor up within top margin.
    fn cursor_up(&mut self, count_req: u16) {
        self.pending_wrap = false;
        let max = if self.cursor_y >= self.scrolling_region.top {
            self.cursor_y - self.scrolling_region.top
        } else {
            self.cursor_y
        };
        self.cursor_y -= count_req.max(1).min(max);
    }

    /// `CUD`: move cursor down within bottom margin.
    fn cursor_down(&mut self, count_req: u16) {
        self.pending_wrap = false;
        let max = if self.cursor_y <= self.scrolling_region.bottom {
            self.scrolling_region.bottom - self.cursor_y
        } else {
            self.rows - 1 - self.cursor_y
        };
        self.cursor_y += count_req.max(1).min(max);
    }

    /// `CUF`: move cursor right within right margin.
    fn cursor_right(&mut self, count_req: u16) {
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
    fn cursor_left(&mut self, count_req: u16) {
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
                if !self.pages[pp].row(ply).expect("prev row").wrap() {
                    break;
                }
            }

            self.cursor_x = right_margin;
            self.cursor_y -= 1;
            count -= 1;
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

    /// Perform soft-wrap from the current row onto the next line (Ghostty `Terminal.printWrap`).
    fn perform_wrap(&mut self) {
        let mark_wrap = self.cursor_x == self.cols - 1;
        if mark_wrap {
            let (pidx, ly) = self.locate_active_row(self.cursor_y);
            self.pages[pidx].row_mut(ly).expect("row").set_wrap(true);
            self.mark_active_dirty(self.cursor_y);
        }
        self.index();
        self.cursor_x = self.scrolling_region.left;
        if mark_wrap {
            let (npidx, nly) = self.locate_active_row(self.cursor_y);
            self.pages[npidx]
                .row_mut(nly)
                .expect("next row")
                .set_wrap_continuation(true);
        }
        self.pending_wrap = false;
    }

    fn print_char(&mut self, ch: char) {
        let charset = self.charset.take_active();
        let cp = ch as u32;

        // Mode 2027 grapheme clustering (Ghostty Terminal.print).
        if cp > 0xFF && self.modes.get(Mode::GraphemeCluster) && self.cursor_x > 0 {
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
            if self.cursor_x >= left {
                let (pidx, ly) = self.locate_active_row(self.cursor_y);
                let mut target_x = self.cursor_x - left;
                let mut effective_left = left;
                if let Some(c) = self.pages[pidx].cell(target_x, ly)
                    && c.wide() == CellWide::SpacerTail
                    && target_x > 0
                {
                    target_x -= 1;
                    effective_left += 1;
                }
                if let Some(prev) = self.pages[pidx].cell(target_x, ly)
                    && prev.has_text()
                {
                    let mut prev_cp = prev.cp();
                    let mut state = BreakState::DEFAULT;
                    if prev.has_grapheme()
                        && let Some(cps) = self.pages[pidx].cell_graphemes(target_x, ly)
                    {
                        for &cp2 in cps {
                            let _ = grapheme_break(
                                unicode_properties(prev_cp).grapheme_break(),
                                unicode_properties(cp2).grapheme_break(),
                                &mut state,
                            );
                            prev_cp = cp2;
                        }
                    }
                    let brk = grapheme_break(
                        unicode_properties(prev_cp).grapheme_break(),
                        unicode_properties(cp).grapheme_break(),
                        &mut state,
                    );
                    if !brk {
                        match grapheme_width_effect(prev_cp, cp) {
                            GraphemeWidthEffect::Ignore => return,
                            GraphemeWidthEffect::Wide => {
                                if prev.wide() != CellWide::Wide && target_x + 1 < right_limit {
                                    let mut updated = prev;
                                    updated.set_wide(CellWide::Wide);
                                    self.pages[pidx].clear_cell_extras(target_x + 1, ly);
                                    let cells = self.pages[pidx].row_cells_mut(ly);
                                    cells[usize::from(target_x)] = updated;
                                    cells[usize::from(target_x + 1)] =
                                        PackedCell::spacer_tail(prev.style_id());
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
                            self.pages[pidx].row_mut(ly).expect("row").set_dirty(true);
                            self.mark_active_dirty(self.cursor_y);
                        }
                        return;
                    }
                }
            }
        }

        let width = codepoint_width(cp);
        if width == 0 {
            // Attach zero-width combining marks to the preceding cell (Ghostty Terminal.print).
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
                self.pages[pidx].row_mut(ly).expect("row").set_dirty(true);
                self.mark_active_dirty(self.cursor_y);
            }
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
                // Degenerate 1-column region: write narrow cell (Ghostty Terminal.print).
                let (pidx, ly) = self.locate_active_row(self.cursor_y);
                let style_id = self.pages[pidx].intern_style(self.cursor_style);
                let x = usize::from(self.cursor_x);
                self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
                let cells = self.pages[pidx].row_cells_mut(ly);
                let clear_prev = Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank);
                cells[x] = PackedCell::codepoint(0, style_id, CellWide::Narrow)
                    .with_protected(self.cursor_protected)
                    .with_semantic_content(self.cursor_semantic_content);
                let row = self.pages[pidx].row_mut(ly).expect("row");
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
                return;
            }

            if self.cursor_x == right_limit - 1 {
                if !self.modes.get(Mode::Wraparound) {
                    return;
                }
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
                let row = self.pages[pidx].row_mut(ly).expect("row");
                if style_id != 0 || blank != PackedCell::EMPTY {
                    row.set_styled(true);
                }
                row.set_dirty(true);
                if clear_prev {
                    self.clear_prev_row_spacer_head(self.cursor_y);
                }
                self.perform_wrap();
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
        if width == 2 {
            self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            self.pages[pidx].clear_cell_extras(self.cursor_x + 1, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_prev_0 = Self::fixup_wide_overwrite(cells, x, CellWide::Wide, blank);
            let clear_prev_1 =
                Self::fixup_wide_overwrite(cells, x + 1, CellWide::SpacerTail, blank);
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
            let row = self.pages[pidx].row_mut(ly).expect("row");
            if style_id != 0 || blank != PackedCell::EMPTY {
                row.set_styled(true);
            }
            row.set_dirty(true);
            if clear_prev_0 || clear_prev_1 {
                self.clear_prev_row_spacer_head(self.cursor_y);
            }
            self.mark_active_dirty(self.cursor_y);
            if self.cursor_x + 2 >= right_limit {
                self.cursor_x = right_limit - 1;
                self.pending_wrap = true;
            } else {
                self.cursor_x += 2;
            }
        } else {
            self.pages[pidx].clear_cell_extras(self.cursor_x, ly);
            let cells = self.pages[pidx].row_cells_mut(ly);
            let clear_prev = Self::fixup_wide_overwrite(cells, x, CellWide::Narrow, blank);
            cells[x] = PackedCell::codepoint(mapped_cp, style_id, CellWide::Narrow)
                .with_protected(self.cursor_protected)
                .with_semantic_content(self.cursor_semantic_content);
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
            if self.cursor_x + 1 >= right_limit {
                self.pending_wrap = true;
            } else {
                self.cursor_x += 1;
            }
        }
    }

    fn erase_row_range(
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
        let row = self.pages[pidx].row_mut(ly).expect("row");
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

    fn erase_display(&mut self, mode: u16, protected_req: bool) {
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
                        let row = p.row(ly).expect("row");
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
                    let drow = fresh.row_mut(ly).expect("row");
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

    fn erase_line(&mut self, mode: u16, protected_req: bool) {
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
    fn print_ascii_run(&mut self, bytes: &[u8]) {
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
            let style_id = self.pages[pidx].intern_style(self.cursor_style);
            let link_id = match &self.active_hyperlink {
                Some(h) => self.pages[pidx].intern_hyperlink(h.id.as_deref(), &h.uri),
                None => 0,
            };
            let style_bits = ((style_id as u64) << 26) | prot_bits;
            let start_x = usize::from(self.cursor_x);
            let avail = cols - start_x;
            let run = avail.min(bytes.len() - offset);
            let end_x = start_x + run;

            let row_flags = self.pages[pidx].row(ly).expect("row");
            if row_flags.grapheme() || row_flags.hyperlink() {
                let clear_start = if start_x > 0
                    && self.pages[pidx].row_cells(ly)[start_x].wide() == CellWide::SpacerTail
                {
                    start_x - 1
                } else {
                    start_x
                };
                let clear_end = if end_x < cols
                    && self.pages[pidx].row_cells(ly)[end_x - 1].wide() == CellWide::Wide
                    && self.pages[pidx].row_cells(ly)[end_x].wide() == CellWide::SpacerTail
                {
                    end_x + 1
                } else {
                    end_x
                };
                self.pages[pidx].clear_row_extras(ly, clear_start as u16, clear_end as u16);
            }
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

    /// Set or reset `mode` with all Ghostty mode-transition side effects
    /// (translated from Ghostty `stream_terminal.zig::setMode`).
    pub fn set_mode(&mut self, mode: Mode, enabled: bool) {
        self.modes.set(mode, enabled);
        match mode {
            Mode::Origin => self.set_cursor_pos(1, 1),
            Mode::EnableLeftAndRightMargin => {
                if !enabled {
                    self.scrolling_region.left = 0;
                    self.scrolling_region.right = self.cols - 1;
                }
            }
            Mode::AltScreenLegacy => self.switch_screen_mode(SwitchScreenMode::Legacy47, enabled),
            Mode::AltScreen => self.switch_screen_mode(SwitchScreenMode::Alt1047, enabled),
            Mode::AltScreenSaveCursorClearEnter => {
                self.switch_screen_mode(SwitchScreenMode::AltSaveCursorClearEnter1049, enabled);
            }
            Mode::SaveCursor => {
                if enabled {
                    self.save_cursor();
                } else {
                    self.restore_cursor();
                }
            }
            Mode::MouseEventX10 => {
                self.mouse_event = if enabled {
                    MouseEventMode::X10
                } else {
                    MouseEventMode::None
                };
            }
            Mode::MouseEventNormal => {
                self.mouse_event = if enabled {
                    MouseEventMode::Normal
                } else {
                    MouseEventMode::None
                };
            }
            Mode::MouseEventButton => {
                self.mouse_event = if enabled {
                    MouseEventMode::Button
                } else {
                    MouseEventMode::None
                };
            }
            Mode::MouseEventAny => {
                self.mouse_event = if enabled {
                    MouseEventMode::Any
                } else {
                    MouseEventMode::None
                };
            }
            Mode::MouseFormatUtf8 => {
                self.mouse_format = if enabled {
                    MouseFormat::Utf8
                } else {
                    MouseFormat::X10
                };
            }
            Mode::MouseFormatSgr => {
                self.mouse_format = if enabled {
                    MouseFormat::Sgr
                } else {
                    MouseFormat::X10
                };
            }
            Mode::MouseFormatUrxvt => {
                self.mouse_format = if enabled {
                    MouseFormat::Urxvt
                } else {
                    MouseFormat::X10
                };
            }
            Mode::MouseFormatSgrPixels => {
                self.mouse_format = if enabled {
                    MouseFormat::SgrPixels
                } else {
                    MouseFormat::X10
                };
            }
            _ => {}
        }
    }

    /// Save `mode` for later `XTRESTORE` (`CSI ? Ps s`).
    #[inline]
    pub fn save_mode(&mut self, mode: Mode) {
        self.modes.save(mode);
    }

    /// Restore `mode` saved by `XTSAVE` (`CSI ? Ps r`) and re-apply side effects.
    #[inline]
    pub fn restore_mode(&mut self, mode: Mode) {
        let v = self.modes.restore(mode);
        self.set_mode(mode, v);
    }
    /// Cursor position reported by CPR / DECXCPR (1-based `(row, col)` honoring origin mode).
    fn cursor_report_pos(&self) -> (u16, u16) {
        if self.modes.get(Mode::Origin) {
            (
                self.cursor_y.saturating_sub(self.scrolling_region.top) + 1,
                self.cursor_x.saturating_sub(self.scrolling_region.left) + 1,
            )
        } else {
            (self.cursor_y + 1, self.cursor_x + 1)
        }
    }

    fn set_mode_with_effects(&mut self, mode: Mode, enabled: bool, effects: &mut dyn Effects) {
        if mode == Mode::SynchronizedOutput {
            if self.modes.get(mode) == enabled {
                return;
            }
            self.modes.set(mode, enabled);
            effects.render_hold(enabled);
            return;
        }
        self.set_mode(mode, enabled);
        if mode == Mode::InBandSizeReports
            && enabled
            && let Some(sz) = effects.size()
        {
            let reply = size_report::encode_string(SizeReportStyle::Mode2048, sz);
            effects.write_pty(reply.as_bytes());
        }
    }

    fn handle_query_action(&mut self, action: Action<'_>, effects: &mut dyn Effects) {
        match action {
            Action::Bell => effects.bell(),
            Action::SetMode(m) => self.set_mode_with_effects(m, true, effects),
            Action::ResetMode(m) => self.set_mode_with_effects(m, false, effects),
            Action::RestoreMode(m) => {
                let prev = self.modes.get(m);
                let v = self.modes.restore(m);
                if m == Mode::SynchronizedOutput {
                    self.modes.set(m, prev);
                }
                self.set_mode_with_effects(m, v, effects);
            }
            Action::FullReset => {
                let was_sync = self.modes.get(Mode::SynchronizedOutput);
                self.full_reset();
                if was_sync {
                    effects.render_hold(false);
                }
                effects.reset();
            }
            Action::WindowTitle(title) => {
                self.set_title(title);
                effects.title_changed(title);
            }
            Action::ReportPwd(bytes) => {
                if let Ok(s) = core::str::from_utf8(bytes) {
                    self.set_pwd(s);
                    effects.pwd_changed(s);
                }
            }
            Action::ResizeWindow(req) => effects.resize_window(req),
            Action::SizeReport(style) => {
                if style == ActionSizeReportStyle::Csi21T {
                    if self.title_report_enabled && effects.has_write_pty() {
                        let reply = format!("\x1b]l{}\x1b\\", self.title);
                        effects.write_pty(reply.as_bytes());
                    }
                    return;
                }
                let report_style = match style {
                    ActionSizeReportStyle::Csi14T => SizeReportStyle::Csi14T,
                    ActionSizeReportStyle::Csi16T => SizeReportStyle::Csi16T,
                    ActionSizeReportStyle::Csi18T => SizeReportStyle::Csi18T,
                    ActionSizeReportStyle::Csi19T => SizeReportStyle::Csi19T,
                    ActionSizeReportStyle::Csi21T => unreachable!(),
                };
                if let Some(sz) = effects.size() {
                    let reply = size_report::encode_string(report_style, sz);
                    effects.write_pty(reply.as_bytes());
                }
            }
            Action::Enquiry => {
                if let Some(resp) = effects.enquiry()
                    && !resp.is_empty()
                    && resp.len() < 256
                {
                    effects.write_pty(&resp);
                }
            }
            Action::RequestMode(mode) => {
                let mut report = self.modes.get_report(ModeTag::from_mode(mode));
                if mode == Mode::KittyPasteEvents && !effects.has_clipboard_read() {
                    report.state = ModeReportState::NotRecognized;
                }
                let (buf, len) = report.encode_array();
                effects.write_pty(&buf[..len]);
            }
            Action::RequestModeUnknown(raw) => {
                let report = self.modes.get_report(ModeTag {
                    value: raw.mode,
                    ansi: raw.ansi,
                });
                let (buf, len) = report.encode_array();
                effects.write_pty(&buf[..len]);
            }
            Action::DeviceAttributes(req) => {
                if let Some(attrs) = effects.device_attributes() {
                    let reply = attrs.encode(req);
                    effects.write_pty(&reply);
                }
            }
            Action::DeviceStatus(DeviceStatus { request, id }) => match request {
                DeviceStatusRequest::OperatingStatus => effects.write_pty(b"\x1b[0n"),
                DeviceStatusRequest::CursorPosition => {
                    let (row, col) = self.cursor_report_pos();
                    let reply = format!("\x1b[{row};{col}R");
                    effects.write_pty(reply.as_bytes());
                }
                DeviceStatusRequest::CursorPositionExtended => {
                    let (row, col) = self.cursor_report_pos();
                    let reply = format!("\x1b[?{row};{col};1R");
                    effects.write_pty(reply.as_bytes());
                }
                DeviceStatusRequest::PrinterStatus => effects.write_pty(b"\x1b[?13n"),
                DeviceStatusRequest::UdkStatus => effects.write_pty(b"\x1b[?21n"),
                DeviceStatusRequest::LocatorStatus => effects.write_pty(b"\x1b[?50n"),
                DeviceStatusRequest::LocatorType => effects.write_pty(b"\x1b[?57;0n"),
                DeviceStatusRequest::MacroSpace => effects.write_pty(b"\x1b[0*{"),
                DeviceStatusRequest::DataIntegrity => effects.write_pty(b"\x1b[?70n"),
                DeviceStatusRequest::MultipleSessions => effects.write_pty(b"\x1b[?83n"),
                DeviceStatusRequest::KeyboardStatus => {
                    let level = effects
                        .device_attributes()
                        .map_or(62, |a| a.primary_conformance_level);
                    let reply: &[u8] = if level >= 64 {
                        b"\x1b[?27;0;0;0n"
                    } else if level >= 63 {
                        b"\x1b[?27;0;0n"
                    } else {
                        b"\x1b[?27;0n"
                    };
                    effects.write_pty(reply);
                }
                DeviceStatusRequest::MemoryChecksum => {
                    let reply = format!("\x1bP{id}!~0000\x1b\\");
                    effects.write_pty(reply.as_bytes());
                }
                DeviceStatusRequest::ColorScheme => {
                    if let Some(scheme) = effects.color_scheme() {
                        let reply: &[u8] = match scheme {
                            ColorScheme::Dark => b"\x1b[?997;1n",
                            ColorScheme::Light => b"\x1b[?997;2n",
                        };
                        effects.write_pty(reply);
                    }
                }
                DeviceStatusRequest::Visibility => {}
            },
            Action::XtVersion => {
                let ver = effects.xtversion().unwrap_or_default();
                let name = if ver.is_empty() {
                    "libghostty"
                } else {
                    ver.as_str()
                };
                if name.len() <= 270 {
                    let reply = format!("\x1bP>|{name}\x1b\\");
                    effects.write_pty(reply.as_bytes());
                }
            }
            Action::KittyKeyboardQuery => {
                let flags = self.kitty_keyboard.current();
                let reply = format!("\x1b[?{flags}u");
                effects.write_pty(reply.as_bytes());
            }
            Action::ModifyKeyQuery => {
                if effects.has_write_pty() {
                    let reply: &[u8] = if self.modify_other_keys_2 {
                        b"\x1b[>4;2m"
                    } else {
                        b"\x1b[>4;0m"
                    };
                    effects.write_pty(reply);
                }
            }
            Action::ColorOperation {
                requests,
                terminator,
            } => self.apply_color_operation(requests, terminator, Some(effects)),
            Action::DcsHook(dcs) => self.dcs_hook(dcs),
            Action::DcsPut(b) => self.dcs_put(b),
            Action::DcsUnhook => self.dcs_unhook(Some(effects)),
            Action::RequestXtChecksum(req) => {
                if self.xt_checksum_report && effects.has_write_pty() {
                    let sum = self.compute_xt_checksum(req);
                    let reply = format!("\x1bP{}!~{:04X}\x1b\\", req.id, sum);
                    effects.write_pty(reply.as_bytes());
                }
            }
            Action::XtChecksumExtension(flags) => {
                if self.xt_checksum_report {
                    self.xt_checksum_flags = flags;
                }
            }
            Action::ShowDesktopNotification { title, body } => {
                effects.desktop_notification(title, body);
            }
            Action::ProgressReport { state, progress } => {
                effects.progress_report(state, progress);
            }
            Action::ProgramStatus {
                payload,
                terminator,
            } => self.handle_program_status(payload, terminator, effects),
            Action::SemanticPrompt(payload) => {
                self.semantic_prompt(payload);
                if let Some(ev) = Self::parse_semantic_prompt_event(payload) {
                    effects.semantic_prompt(&ev);
                }
            }
            Action::OscUnknown {
                content,
                truncated,
                terminator,
            } => {
                if self.unknown_max_bytes > 0 {
                    effects.unknown_osc(content, truncated, terminator);
                }
            }
            Action::ApcStart => self.apc_start(),
            Action::ApcPut(b) => self.apc_put(b),
            Action::ApcCancel => self.apc_cancel(),
            Action::ApcEnd => self.apc_end(Some(effects)),
            Action::ClipboardContents {
                kind,
                data,
                terminator,
            } => self.handle_clipboard_contents(kind, data, terminator, effects),
            Action::KittyClipboard {
                metadata,
                payload,
                terminator,
            } => self.handle_kitty_clipboard(metadata, payload, terminator, effects),
            other => self.handle(other),
        }
    }

    fn handle_clipboard_contents(
        &mut self,
        kind: u8,
        data: &[u8],
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        let location = ClipboardLocation::from_osc52_kind(kind);
        if data == b"?" {
            if !effects.has_clipboard_read() {
                return;
            }
            let mimes: [&[u8]; 1] = [b"text/plain"];
            let req = ClipboardReadRequest {
                location,
                mimes: &mimes,
                list: false,
                name: b"",
                granted: false,
                can_remember: false,
            };
            let reply = effects.clipboard_read(&req);
            if !effects.has_write_pty() {
                return;
            }
            let payload_bytes: &[u8] = match &reply {
                Some(ClipboardReadReply::Success { contents, .. }) => contents
                    .iter()
                    .find(|c| is_text_mime(&c.mime))
                    .map_or(b"".as_slice(), |c| c.data.as_slice()),
                _ => b"",
            };
            let mut resp = Vec::with_capacity(16 + payload_bytes.len().div_ceil(3) * 4);
            resp.extend_from_slice(b"\x1b]52;");
            resp.push(location.osc52_kind());
            resp.push(b';');
            base64_encode_into(payload_bytes, &mut resp);
            resp.extend_from_slice(terminator.as_bytes());
            effects.write_pty(&resp);
            return;
        }

        if !effects.has_clipboard_write() {
            return;
        }

        if data.is_empty() {
            let req = ClipboardWriteRequest {
                location,
                contents: &[],
                name: b"",
                granted: false,
                can_remember: false,
            };
            let _ = effects.clipboard_write(&req);
            return;
        }

        let mut decoded = Vec::new();
        if base64_decode_strict(data, Base64Padding::Optional, &mut decoded).is_err() {
            return;
        }
        let items = [ClipboardContent {
            mime: b"text/plain",
            data: &decoded,
        }];
        let req = ClipboardWriteRequest {
            location,
            contents: &items,
            name: b"",
            granted: false,
            can_remember: false,
        };
        let _ = effects.clipboard_write(&req);
    }

    fn kitty_clipboard_respond(
        effects: &mut dyn Effects,
        op: KittyClipboardOp,
        status: KittyClipboardStatus,
        id: &[u8],
        terminator: OscTerminator,
    ) {
        if !effects.has_write_pty() {
            return;
        }
        let mut buf = Vec::with_capacity(64 + id.len());
        encode_kitty_response(&mut buf, op, status, false, id, None, None, b"", terminator);
        effects.write_pty(&buf);
    }

    fn kitty_clipboard_finish_write(
        &mut self,
        status: KittyClipboardStatus,
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        if let Some(state) = self.kitty_clipboard_write.take() {
            Self::kitty_clipboard_respond(
                effects,
                KittyClipboardOp::Write,
                status,
                &state.id,
                terminator,
            );
        }
    }

    fn handle_kitty_clipboard(
        &mut self,
        metadata: &[u8],
        payload: Option<&[u8]>,
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        let meta = match KittyMetadata::parse(metadata) {
            KittyMetadataParse::Drop => return,
            KittyMetadataParse::InvalidValue(op) => {
                if matches!(op, KittyClipboardOp::Wdata | KittyClipboardOp::Walias) {
                    self.kitty_clipboard_finish_write(
                        KittyClipboardStatus::Einval,
                        terminator,
                        effects,
                    );
                }
                return;
            }
            KittyMetadataParse::Ok(m) => m,
        };
        let payload = payload.unwrap_or(b"");

        match meta.op {
            KittyClipboardOp::Read => {
                self.handle_kitty_clipboard_read(&meta, payload, terminator, effects);
            }
            KittyClipboardOp::Write => {
                self.kitty_clipboard_write = None;
                if !effects.has_clipboard_write() {
                    Self::kitty_clipboard_respond(
                        effects,
                        KittyClipboardOp::Write,
                        KittyClipboardStatus::Enosys,
                        &meta.id,
                        terminator,
                    );
                    return;
                }
                self.kitty_clipboard_write =
                    Some(KittyWriteState::new(&meta, self.clipboard_write_max_bytes));
            }
            KittyClipboardOp::Wdata => {
                if self.kitty_clipboard_write.is_none() {
                    return;
                }
                if meta.mime.is_empty() {
                    self.handle_kitty_clipboard_commit(terminator, effects);
                    return;
                }
                let res = self
                    .kitty_clipboard_write
                    .as_mut()
                    .unwrap()
                    .data(&meta.mime, payload);
                if let Err(err) = res {
                    let status = match err {
                        KittyWriteError::TooLarge => KittyClipboardStatus::Efbig,
                        KittyWriteError::Invalid => KittyClipboardStatus::Einval,
                    };
                    self.kitty_clipboard_finish_write(status, terminator, effects);
                }
            }
            KittyClipboardOp::Walias => {
                if self.kitty_clipboard_write.is_none() {
                    return;
                }
                if meta.mime.is_empty() {
                    self.kitty_clipboard_finish_write(
                        KittyClipboardStatus::Einval,
                        terminator,
                        effects,
                    );
                    return;
                }
                let res = self
                    .kitty_clipboard_write
                    .as_mut()
                    .unwrap()
                    .alias(&meta.mime, payload);
                if res.is_err() {
                    self.kitty_clipboard_finish_write(
                        KittyClipboardStatus::Einval,
                        terminator,
                        effects,
                    );
                }
            }
        }
    }

    fn handle_kitty_clipboard_commit(
        &mut self,
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        let Some(mut state) = self.kitty_clipboard_write.take() else {
            return;
        };
        let committed = match state.commit() {
            Ok(c) => c,
            Err(_) => {
                Self::kitty_clipboard_respond(
                    effects,
                    KittyClipboardOp::Write,
                    KittyClipboardStatus::Einval,
                    &state.id,
                    terminator,
                );
                return;
            }
        };

        if !effects.has_clipboard_write() {
            Self::kitty_clipboard_respond(
                effects,
                KittyClipboardOp::Write,
                KittyClipboardStatus::Enosys,
                &state.id,
                terminator,
            );
            return;
        }

        let pw: &[u8] = if state.name.is_empty() {
            b""
        } else {
            &state.pw
        };
        let granted = self
            .kitty_clipboard_grants
            .use_grant(pw, KittyGrantDir::Write);
        let borrowed: Vec<ClipboardContent<'_>> = committed
            .iter()
            .map(|c| ClipboardContent {
                mime: &c.mime,
                data: &c.data,
            })
            .collect();
        let req = ClipboardWriteRequest {
            location: state.loc,
            contents: &borrowed,
            name: &state.name,
            granted,
            can_remember: !pw.is_empty(),
        };
        let reply = effects.clipboard_write(&req);
        let status = match reply {
            None => KittyClipboardStatus::Eperm,
            Some(ClipboardWriteReply::Denied) => KittyClipboardStatus::Eperm,
            Some(ClipboardWriteReply::Unsupported) => KittyClipboardStatus::Enosys,
            Some(ClipboardWriteReply::Busy) => KittyClipboardStatus::Ebusy,
            Some(ClipboardWriteReply::InvalidData) => KittyClipboardStatus::Einval,
            Some(ClipboardWriteReply::IoError) => KittyClipboardStatus::Eio,
            Some(ClipboardWriteReply::Success { remember }) => {
                if remember && !pw.is_empty() {
                    self.kitty_clipboard_grants
                        .grant(pw, KittyGrantDir::Write, false);
                }
                KittyClipboardStatus::Done
            }
        };
        Self::kitty_clipboard_respond(
            effects,
            KittyClipboardOp::Write,
            status,
            &state.id,
            terminator,
        );
    }

    fn handle_kitty_clipboard_read(
        &mut self,
        meta: &KittyMetadata,
        payload: &[u8],
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        let mut decoded = Vec::new();
        if base64_decode_strict(payload, Base64Padding::Required, &mut decoded).is_err() {
            return;
        }
        let Ok(text) = core::str::from_utf8(&decoded) else {
            return;
        };

        if !effects.has_clipboard_read() {
            Self::kitty_clipboard_respond(
                effects,
                KittyClipboardOp::Read,
                KittyClipboardStatus::Eperm,
                &meta.id,
                terminator,
            );
            return;
        }

        let mut list = false;
        let mut mimes: Vec<&[u8]> = Vec::new();
        for tok in text.split_ascii_whitespace() {
            if tok.as_bytes() == KITTY_TARGETS_MIME {
                list = true;
            } else if mimes.len() < KITTY_MAX_READ_MIMES {
                mimes.push(tok.as_bytes());
            }
        }

        let pw: &[u8] = if meta.name.is_empty() { b"" } else { &meta.pw };
        let granted = !mimes.is_empty()
            && self
                .kitty_clipboard_grants
                .use_grant(pw, KittyGrantDir::Read);

        let req = ClipboardReadRequest {
            location: meta.loc,
            mimes: &mimes,
            list,
            name: &meta.name,
            granted,
            can_remember: !pw.is_empty(),
        };
        let reply = effects.clipboard_read(&req);
        match reply {
            None | Some(ClipboardReadReply::Denied) => {
                Self::kitty_clipboard_respond(
                    effects,
                    KittyClipboardOp::Read,
                    KittyClipboardStatus::Eperm,
                    &meta.id,
                    terminator,
                );
            }
            Some(ClipboardReadReply::Unsupported) => {
                Self::kitty_clipboard_respond(
                    effects,
                    KittyClipboardOp::Read,
                    KittyClipboardStatus::Enosys,
                    &meta.id,
                    terminator,
                );
            }
            Some(ClipboardReadReply::Busy) => {
                Self::kitty_clipboard_respond(
                    effects,
                    KittyClipboardOp::Read,
                    KittyClipboardStatus::Ebusy,
                    &meta.id,
                    terminator,
                );
            }
            Some(ClipboardReadReply::IoError) => {
                Self::kitty_clipboard_respond(
                    effects,
                    KittyClipboardOp::Read,
                    KittyClipboardStatus::Eio,
                    &meta.id,
                    terminator,
                );
            }
            Some(ClipboardReadReply::Success {
                contents,
                available,
                remember,
            }) => {
                if remember && !pw.is_empty() {
                    self.kitty_clipboard_grants
                        .grant(pw, KittyGrantDir::Read, false);
                }
                if !effects.has_write_pty() {
                    return;
                }
                let mut served: Vec<&OwnedClipboardContent> = Vec::new();
                for req_mime in &mimes {
                    if let Some(found) = contents.iter().find(|c| c.mime.as_slice() == *req_mime) {
                        served.push(found);
                    }
                }
                let mut out = Vec::new();
                encode_kitty_read_success(
                    &mut out,
                    meta.loc == ClipboardLocation::Primary,
                    &meta.id,
                    None,
                    list,
                    &available,
                    &served,
                    terminator,
                );
                effects.write_pty(&out);
            }
        }
    }
}

struct EffectDispatch<'a> {
    term: &'a mut Terminal,
    effects: &'a mut dyn Effects,
}

impl ActionHandler for EffectDispatch<'_> {
    #[inline]
    fn handle(&mut self, action: Action<'_>) {
        match action {
            Action::Print(ch) => self.term.print_char(ch),
            Action::PrintAscii(bytes) => self.term.print_ascii_run(bytes),
            Action::Bell
            | Action::Enquiry
            | Action::SetMode(_)
            | Action::ResetMode(_)
            | Action::RestoreMode(_)
            | Action::FullReset
            | Action::WindowTitle(_)
            | Action::ReportPwd(_)
            | Action::SizeReport(_)
            | Action::ResizeWindow(_)
            | Action::RequestMode(_)
            | Action::RequestModeUnknown(_)
            | Action::DeviceAttributes(_)
            | Action::DeviceStatus(_)
            | Action::XtVersion
            | Action::KittyKeyboardQuery
            | Action::ModifyKeyQuery
            | Action::ColorOperation { .. }
            | Action::DcsHook(_)
            | Action::DcsPut(_)
            | Action::DcsUnhook
            | Action::RequestXtChecksum(_)
            | Action::XtChecksumExtension(_)
            | Action::ShowDesktopNotification { .. }
            | Action::ProgressReport { .. }
            | Action::ProgramStatus { .. }
            | Action::SemanticPrompt(_)
            | Action::OscUnknown { .. }
            | Action::ApcStart
            | Action::ApcPut(_)
            | Action::ApcCancel
            | Action::ApcEnd
            | Action::ClipboardContents { .. }
            | Action::KittyClipboard { .. } => self.term.handle_query_action(action, self.effects),
            other => self.term.handle(other),
        }
    }
}

impl ActionHandler for Terminal {
    #[inline]
    fn handle(&mut self, action: Action<'_>) {
        match action {
            Action::Print(ch) => self.print_char(ch),
            Action::PrintAscii(bytes) => self.print_ascii_run(bytes),
            Action::PrintRepeat(n) => self.print_repeat(n),
            Action::Backspace => self.cursor_left(1),
            Action::HorizontalTab(n) => {
                let right = self.scrolling_region.right;
                for _ in 0..n {
                    while self.cursor_x < right {
                        self.cursor_x += 1;
                        if self.tabstops.get(usize::from(self.cursor_x)) {
                            break;
                        }
                    }
                }
            }
            Action::HorizontalTabBack(n) => {
                let left = if self.modes.get(Mode::Origin) {
                    self.scrolling_region.left
                } else {
                    0
                };
                for _ in 0..n {
                    while self.cursor_x > left {
                        self.cursor_x -= 1;
                        if self.tabstops.get(usize::from(self.cursor_x)) {
                            break;
                        }
                    }
                }
            }
            Action::TabSet => self.tabstops.set(usize::from(self.cursor_x)),
            Action::TabClearCurrent => self.tabstops.unset(usize::from(self.cursor_x)),
            Action::TabClearAll => self.tabstops.reset(0),
            Action::ConfigureCharset { slot, charset } => self.charset.configure(slot, charset),
            Action::InvokeCharset {
                bank,
                charset,
                locking,
            } => self.charset.invoke(bank, charset, locking),
            Action::Linefeed => self.linefeed(),
            Action::Index => self.index(),
            Action::CarriageReturn => self.carriage_return(),
            Action::NextLine => {
                self.index();
                self.carriage_return();
            }
            Action::ReverseIndex => {
                let r = self.scrolling_region;
                if self.cursor_y != r.top || self.cursor_x < r.left || self.cursor_x > r.right {
                    self.cursor_up(1);
                } else {
                    self.scroll_down(1);
                }
            }
            Action::CursorUp(n) => self.cursor_up(n),
            Action::CursorDown(n) => self.cursor_down(n),
            Action::CursorRight(n) => self.cursor_right(n),
            Action::CursorLeft(n) => self.cursor_left(n),
            Action::CursorCol(col) => {
                self.pending_wrap = false;
                let c = col.max(1);
                if self.modes.get(Mode::Origin) {
                    self.cursor_x = c
                        .saturating_sub(1)
                        .saturating_add(self.scrolling_region.left)
                        .min(self.scrolling_region.right);
                } else {
                    self.cursor_x = c.saturating_sub(1).min(self.cols - 1);
                }
            }
            Action::CursorRow(row) => {
                self.pending_wrap = false;
                let r = row.max(1);
                if self.modes.get(Mode::Origin) {
                    self.cursor_y = r
                        .saturating_sub(1)
                        .saturating_add(self.scrolling_region.top)
                        .min(self.scrolling_region.bottom);
                } else {
                    self.cursor_y = r.saturating_sub(1).min(self.rows - 1);
                }
            }
            Action::CursorColRelative(n) => self.cursor_right(n),
            Action::CursorRowRelative(n) => self.cursor_down(n),
            Action::CursorPos { row, col } => self.set_cursor_pos(row, col),
            Action::CursorStyle(style) => {
                self.cursor_shape = style;
                match style {
                    CursorStyle::Default => {
                        self.cursor_shape = self.default_cursor_shape;
                        self.cursor_shape_explicit = false;
                        self.modes
                            .set(Mode::CursorBlinking, self.default_cursor_blink);
                    }
                    CursorStyle::BlinkingBlock
                    | CursorStyle::BlinkingUnderline
                    | CursorStyle::BlinkingBar => {
                        self.cursor_shape_explicit = true;
                        self.modes.set(Mode::CursorBlinking, true);
                    }
                    CursorStyle::SteadyBlock
                    | CursorStyle::SteadyUnderline
                    | CursorStyle::SteadyBar => {
                        self.cursor_shape_explicit = true;
                        self.modes.set(Mode::CursorBlinking, false);
                    }
                }
            }
            Action::EraseDisplayBelow { protected } => self.erase_display(0, protected),
            Action::EraseDisplayAbove { protected } => self.erase_display(1, protected),
            Action::EraseDisplayComplete { protected } => self.erase_display(2, protected),
            Action::EraseDisplayScrollback { protected } => self.erase_display(3, protected),
            Action::EraseLineRight { protected } => self.erase_line(0, protected),
            Action::EraseLineLeft { protected } => self.erase_line(1, protected),
            Action::EraseLineComplete { protected } => self.erase_line(2, protected),
            Action::EraseLineRightUnlessPendingWrap { protected } => {
                if !self.pending_wrap {
                    self.erase_line(0, protected);
                }
            }
            Action::EraseChars(n) => self.erase_chars(n),
            Action::InsertBlanks(n) => self.insert_blanks(n),
            Action::DeleteChars(n) => self.delete_chars(n),
            Action::InsertLines(n) => self.insert_lines(n),
            Action::DeleteLines(n) => self.delete_lines(n),
            Action::InsertColumns(n) => self.insert_columns(n),
            Action::DeleteColumns(n) => self.delete_columns(n),
            Action::BackIndex => self.back_index(),
            Action::ForwardIndex => self.forward_index(),
            Action::ScrollUp(n) => self.scroll_up(n),
            Action::ScrollDown(n) => self.scroll_down(n),
            Action::TopAndBottomMargin(m) => self.set_top_and_bottom_margin(m),
            Action::LeftAndRightMargin(m) => self.set_left_and_right_margin(m),
            Action::LeftAndRightMarginAmbiguous => {
                if self.modes.get(Mode::EnableLeftAndRightMargin) {
                    self.set_left_and_right_margin(Margin {
                        top_left: 0,
                        bottom_right: 0,
                    });
                } else {
                    self.save_cursor();
                }
            }
            Action::SaveCursor => self.save_cursor(),
            Action::RestoreCursor => self.restore_cursor(),
            Action::ProtectedModeOff => {
                self.cursor_protected = false;
            }
            Action::ProtectedModeIso => {
                self.cursor_protected = true;
                self.protected_mode = ProtectedMode::Iso;
            }
            Action::ProtectedModeDec => {
                self.cursor_protected = true;
                self.protected_mode = ProtectedMode::Dec;
            }
            Action::Decaln => self.decaln(),
            Action::FullReset => self.full_reset(),
            Action::SoftReset => self.soft_reset(),
            Action::SetMode(m) => self.set_mode(m, true),
            Action::ResetMode(m) => self.set_mode(m, false),
            Action::SaveMode(m) => self.save_mode(m),
            Action::RestoreMode(m) => self.restore_mode(m),
            Action::KittyKeyboardPush(flags) => self.kitty_keyboard.push(flags.bits()),
            Action::KittyKeyboardPop(n) => self.kitty_keyboard.pop(usize::from(n)),
            Action::KittyKeyboardSet(flags) => self.kitty_keyboard.set(flags.bits()),
            Action::KittyKeyboardSetOr(flags) => self.kitty_keyboard.set_or(flags.bits()),
            Action::KittyKeyboardSetNot(flags) => self.kitty_keyboard.set_not(flags.bits()),
            Action::ModifyKeyFormat(fmt) => {
                self.modify_other_keys_2 = fmt == ModifyKeyFormat::OtherKeysNumeric;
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
            Action::WindowTitle(title) => self.set_title(title),
            Action::ReportPwd(bytes) => {
                if let Ok(s) = core::str::from_utf8(bytes) {
                    self.set_pwd(s);
                }
            }
            Action::MouseShape(name) => {
                if let Some(shape) = MouseShape::from_bytes(name) {
                    self.mouse_shape = shape;
                }
            }
            Action::MouseShapeReset => {
                self.mouse_shape = MouseShape::Text;
            }
            Action::MouseShiftCapture(v) => {
                self.mouse_shift_capture = Some(v);
            }
            Action::SemanticPrompt(payload) => self.semantic_prompt(payload),
            Action::ColorOperation {
                requests,
                terminator,
            } => self.apply_color_operation(requests, terminator, None),
            Action::DcsHook(dcs) => self.dcs_hook(dcs),
            Action::DcsPut(b) => self.dcs_put(b),
            Action::DcsUnhook => self.dcs_unhook(None),
            Action::ApcStart => self.apc_start(),
            Action::ApcPut(b) => self.apc_put(b),
            Action::ApcCancel => self.apc_cancel(),
            Action::ApcEnd => self.apc_end(None),
            Action::XtChecksumExtension(flags) if self.xt_checksum_report => {
                self.xt_checksum_flags = flags;
            }
            _ => {}
        }
    }
}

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

    #[test]
    fn t1_fuzzer_regressions() {
        // 1. SU / DL with count >= remaining lines in a top>0 region must not underflow.
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[2;3r\x1b[10S\x1b[2;1H\x1b[10M\x1b[10L");

        // 2. index() on a top>0 full-width scroll region preserves wrap on top-1 and bottom-1.
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"aaaaabbbbbccccc");
        t.feed(b"\x1b[2;4r\x1b[4;1HdddddX");
        let (p0, ly0) = t.resolve_active_page(0).unwrap();
        assert!(p0.row(ly0).unwrap().wrap());
        let (p2, ly2) = t.resolve_active_page(2).unwrap();
        assert!(p2.row(ly2).unwrap().wrap());

        // 3. ED 3 (erase scrollback) preserves graphemes and hyperlinks on active rows.
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"scroll1\r\nscroll2\r\n");
        t.feed(b"\x1b]8;;https://ex.io\x1b\\e\xcc\x81\x1b]8;;\x1b\\");
        t.feed(b"\x1b[3J");
        let (p, ly) = t.resolve_active_page(1).unwrap();
        assert_eq!(p.cell_graphemes(0, ly), Some(&[0x0301][..]));
        assert_eq!(p.cell_hyperlink_uri(0, ly), Some(&b"https://ex.io"[..]));

        // 4. Vertical shift with left/right margins splits wide chars straddling the margin.
        let mut t = Terminal::new(Config::new(6, 3));
        t.feed("🦀abcd".as_bytes());
        t.feed(b"\x1b[?69h\x1b[2;5s\x1b[1T");
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Narrow);

        // 5. DECSED preserves row wrap flag on protected full-row clears below cursor.
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"aaaaabbbbbcc");
        t.feed(b"\x1b[1;1H\x1b[?0J");
        let (p1, ly1) = t.resolve_active_page(1).unwrap();
        assert!(p1.row(ly1).unwrap().wrap());

        // 6. Plain formatter with trim=true treats space cells as blank even with combining marks.
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"a \xcc\x88b");
        assert_eq!(
            String::from_utf8(t.format_plain(true, false)).unwrap(),
            "a b"
        );
    }
}
