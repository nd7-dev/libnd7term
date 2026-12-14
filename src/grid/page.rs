//! Page-based grid storage: `PackedCell`, `PackedRow`, `StyleSet`, `HyperlinkEntry`, `Page`.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::HashMap;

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
pub(super) const MAX_DCS_BYTES: usize = 4096;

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
#[derive(Debug, Clone, Copy, Eq, Default)]
pub struct Style {
    pub fg: StyleColor,
    pub bg: StyleColor,
    pub underline_color: StyleColor,
    pub flags: u16,
}

impl PartialEq for Style {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        let (a0, b0) = self.packed_keys();
        let (a1, b1) = other.packed_keys();
        a0 == a1 && b0 == b1
    }
}

impl core::hash::Hash for Style {
    #[inline]
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        let (a, b) = self.packed_keys();
        a.hash(state);
        b.hash(state);
    }
}

impl Style {
    #[inline(always)]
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

    #[inline(always)]
    const fn color_key(c: StyleColor) -> u32 {
        match c {
            StyleColor::None => 0,
            StyleColor::Palette(i) => 0x0100_0000 | (i as u32),
            StyleColor::Rgb(r, g, b) => {
                0x0200_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
            }
        }
    }

    #[inline(always)]
    const fn packed_keys(self) -> (u64, u64) {
        let a = (Self::color_key(self.fg) as u64) | ((Self::color_key(self.bg) as u64) << 32);
        let b = (Self::color_key(self.underline_color) as u64) | ((self.flags as u64) << 32);
        (a, b)
    }

    #[inline(always)]
    const fn hash_keys(a: u64, b: u64) -> usize {
        let h = (a ^ b.wrapping_mul(0x9e37_79b9_7f4a_7c15)).wrapping_mul(0x517c_c1b7_2722_0a95);
        (h >> 40) as usize
    }

    #[inline(always)]
    const fn fast_hash(self) -> usize {
        let (a, b) = self.packed_keys();
        Self::hash_keys(a, b)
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
    pub(super) const PROTECTED_BIT: u64 = 1 << 44;
    pub(super) const HYPERLINK_BIT: u64 = 1 << 45;
    pub(super) const SEMANTIC_SHIFT: u32 = 46;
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
    pub(super) const DIRTY_BIT: u64 = 1 << 40;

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
///
/// Uses a low-load-factor (`<= 25%`) power-of-two open-addressed index so
/// repeated style lookups resolve read-only on probe 0 without SipHash overhead.
#[derive(Debug, Clone)]
pub struct StyleSet {
    styles: Vec<Style>,
    /// Power-of-two open-addressed table storing `0` for empty or `style_id` (`1..`).
    buckets: Vec<u16>,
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
            buckets: Vec::new(),
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_buckets(&mut self) {
        let new_cap = (self.buckets.len() * 2).max(64);
        let mask = new_cap - 1;
        let mut next = vec![0u16; new_cap];
        for (id_usize, &st) in self.styles.iter().enumerate().skip(1) {
            let mut slot = st.fast_hash() & mask;
            while next[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            next[slot] = id_usize as u16;
        }
        self.buckets = next;
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        self.styles.len()
    }

    #[inline(always)]
    pub fn intern(&mut self, style: Style) -> u16 {
        let (a, b) = style.packed_keys();
        if a == 0 && (b & 0x0000_07FF_FFFF_FFFF) == 0 {
            return 0;
        }
        let hash = Style::hash_keys(a, b);
        let blen = self.buckets.len();
        if blen > 0 {
            let id = self.buckets[hash & (blen - 1)];
            if id != 0 && self.styles[usize::from(id)].packed_keys() == (a, b) {
                return id;
            }
        }
        self.intern_slow(style, hash)
    }

    #[cold]
    #[inline(never)]
    fn intern_slow(&mut self, style: Style, hash: usize) -> u16 {
        if self.buckets.is_empty() {
            self.grow_buckets();
        }
        let blen = self.buckets.len();
        let mask = blen - 1;
        let mut slot = hash & mask;
        loop {
            let id = self.buckets[slot];
            if id == 0 {
                break;
            }
            if self.styles[usize::from(id)] == style {
                return id;
            }
            slot = (slot + 1) & mask;
        }
        if self.styles.len() >= usize::from(u16::MAX) {
            return 0;
        }
        let id = self.styles.len() as u16;
        self.styles.push(style);
        if self.styles.len() * 4 >= blen {
            self.grow_buckets();
        } else {
            self.buckets[slot] = id;
        }
        id
    }

    #[inline]
    pub fn get(&self, id: u16) -> Style {
        self.styles
            .get(usize::from(id))
            .copied()
            .unwrap_or_default()
    }

    /// Clear all interned styles back to `[Style::default()]`, retaining allocated capacity.
    #[inline]
    pub(super) fn clear(&mut self) {
        self.styles.truncate(1);
        if !self.buckets.is_empty() {
            self.buckets.fill(0);
        }
    }
}

/// Interned OSC 8 hyperlink entry stored inside a [`Page`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HyperlinkEntry {
    pub id: Option<Box<[u8]>>,
    pub uri: Box<[u8]>,
}

/// Per-page flat grapheme suffix store.
///
/// Plain pages allocate no memory (`slots` and `data` stay empty). Once a page receives its
/// first grapheme suffix, `slots` is allocated parallel to `Page.cells`. Each slot holds:
/// - `0`: empty
/// - bit 31 clear (`0x0000_0001..=0x7FFF_FFFF`): inline single-codepoint suffix (`&[cp]`
///   returned directly via `core::slice::from_ref`, never touching `data`)
/// - bit 31 set: slab handle `SLAB_BIT | (offset << 7) | len` (`len` in `1..=64`) indexing
///   into the contiguous `data` slab.
///
/// Because `PackedCell::has_grapheme()` is the source of truth, recycling a page via
/// `Page::reset_for_reuse` only clears `data` (O(1), zero deallocations, no `slots` memset).
#[derive(Debug, Default)]
pub(super) struct GraphemePool {
    total_cells: usize,
    slots: Vec<u32>,
    data: Vec<u32>,
    live_u32s: usize,
    compact_limit: usize,
}

impl GraphemePool {
    pub(super) const SLAB_BIT: u32 = 1 << 31;
    const LEN_BITS: u32 = 7;
    const LEN_MASK: u32 = (1 << Self::LEN_BITS) - 1;
    const MAX_OFFSET: usize = (1 << (31 - Self::LEN_BITS)) - 1;

    #[inline]
    pub(super) fn with_total_cells(total_cells: usize) -> Self {
        Self {
            total_cells,
            slots: Vec::new(),
            data: Vec::new(),
            live_u32s: 0,
            compact_limit: total_cells.saturating_mul(2).max(4096),
        }
    }

    #[inline(always)]
    const fn is_inline_cp(cp: u32) -> bool {
        cp != 0 && (cp & Self::SLAB_BIT) == 0
    }

    #[inline(always)]
    pub(super) const fn pack_slab(offset: usize, len: usize) -> u32 {
        Self::SLAB_BIT | ((offset as u32) << Self::LEN_BITS) | (len as u32)
    }

    #[inline(always)]
    pub(super) const fn unpack_slab(handle: u32) -> (usize, usize) {
        (
            ((handle & !Self::SLAB_BIT) >> Self::LEN_BITS) as usize,
            (handle & Self::LEN_MASK) as usize,
        )
    }

    #[inline(always)]
    pub(super) fn has_slots(&self) -> bool {
        !self.slots.is_empty()
    }

    #[inline(always)]
    pub(super) fn row_append_parts(
        &mut self,
        row_start: usize,
        cols: usize,
    ) -> (&mut [u32], &mut Vec<u32>, usize) {
        if self.slots.is_empty() {
            self.init_slots(self.total_cells);
        }
        let limit = self.compact_limit.min(Self::MAX_OFFSET);
        (
            &mut self.slots[row_start..row_start + cols],
            &mut self.data,
            limit,
        )
    }

    #[inline(always)]
    pub(super) fn add_live(&mut self, added: usize) {
        self.live_u32s += added;
    }

    #[inline(always)]
    pub(super) fn clear_for_reuse(&mut self) {
        self.data.clear();
        self.live_u32s = 0;
        self.compact_limit = self.slots.len().saturating_mul(2).max(4096);
    }

    #[cold]
    #[inline(never)]
    fn init_slots(&mut self, total_cells: usize) {
        self.slots.resize(total_cells, 0);
        self.compact_limit = total_cells.saturating_mul(2).max(4096);
    }

    #[cold]
    #[inline(never)]
    fn compact(&mut self, rows: &[PackedRow], cells: &[PackedCell], cols: usize) {
        let mut new_data = Vec::with_capacity(self.live_u32s.max(64));
        for &row in rows {
            if !row.grapheme() {
                continue;
            }
            let start = row.cell_start();
            for col in 0..cols {
                let idx = start + col;
                if cells[idx].has_grapheme() {
                    let h = self.slots[idx];
                    if (h & Self::SLAB_BIT) != 0 {
                        let (off, len) = Self::unpack_slab(h);
                        let end = off.saturating_add(len);
                        if end <= self.data.len() {
                            let new_off = new_data.len();
                            if new_off <= Self::MAX_OFFSET {
                                new_data.extend_from_slice(&self.data[off..end]);
                                self.slots[idx] = Self::pack_slab(new_off, len);
                            }
                        }
                    }
                }
            }
        }
        self.live_u32s = new_data.len();
        self.data = new_data;
        self.compact_limit = self
            .live_u32s
            .saturating_mul(2)
            .max(self.slots.len().saturating_mul(2))
            .max(4096);
    }

    #[inline]
    fn maybe_compact(
        &mut self,
        need: usize,
        rows: &[PackedRow],
        cells: &[PackedCell],
        cols: usize,
    ) {
        if self.data.len() >= 4096
            && (self.data.len() > self.live_u32s.saturating_mul(4)
                || self.data.len() >= self.compact_limit
                || self.data.len().saturating_add(need) > Self::MAX_OFFSET)
        {
            self.compact(rows, cells, cols);
        }
    }

    #[inline(always)]
    pub(super) fn get(&self, idx: usize) -> Option<&[u32]> {
        let slot = self.slots.get(idx)?;
        let h = *slot;
        if h == 0 {
            return None;
        }
        if (h & Self::SLAB_BIT) == 0 {
            return Some(core::slice::from_ref(slot));
        }
        let (off, len) = Self::unpack_slab(h);
        self.data.get(off..off + len)
    }

    #[inline(always)]
    pub(super) fn remove(&mut self, idx: usize) {
        if let Some(slot) = self.slots.get_mut(idx) {
            let h = *slot;
            if h != 0 {
                *slot = 0;
                if (h & Self::SLAB_BIT) != 0 {
                    self.live_u32s = self.live_u32s.saturating_sub((h & Self::LEN_MASK) as usize);
                    if self.data.len() >= 4096 && self.data.len() > self.live_u32s.saturating_mul(4)
                    {
                        self.compact_limit = self.data.len();
                    }
                }
            }
        }
    }

    #[inline]
    pub(super) fn move_slot(&mut self, src_idx: usize, dst_idx: usize) {
        if src_idx < self.slots.len() && dst_idx < self.slots.len() {
            let h = self.slots[src_idx];
            self.slots[src_idx] = 0;
            self.slots[dst_idx] = h;
        }
    }

    #[inline]
    pub(super) fn append(
        &mut self,
        idx: usize,
        had_grapheme: bool,
        cp: u32,
        rows: &[PackedRow],
        cells: &[PackedCell],
        cols: usize,
    ) -> bool {
        if self.slots.is_empty() {
            self.init_slots(cells.len());
        }
        if !had_grapheme {
            if Self::is_inline_cp(cp) {
                self.slots[idx] = cp;
                return true;
            }
            self.maybe_compact(1, rows, cells, cols);
            let off = self.data.len();
            if off > Self::MAX_OFFSET {
                return false;
            }
            self.data.push(cp);
            self.slots[idx] = Self::pack_slab(off, 1);
            self.live_u32s += 1;
            return true;
        }

        let h = self.slots[idx];
        if h == 0 {
            if Self::is_inline_cp(cp) {
                self.slots[idx] = cp;
                return true;
            }
            self.maybe_compact(1, rows, cells, cols);
            let off = self.data.len();
            if off > Self::MAX_OFFSET {
                return false;
            }
            self.data.push(cp);
            self.slots[idx] = Self::pack_slab(off, 1);
            self.live_u32s += 1;
            return true;
        }
        if (h & Self::SLAB_BIT) == 0 {
            self.maybe_compact(2, rows, cells, cols);
            let off = self.data.len();
            if off > Self::MAX_OFFSET {
                return false;
            }
            self.data.push(h);
            self.data.push(cp);
            self.slots[idx] = Self::pack_slab(off, 2);
            self.live_u32s += 2;
            return true;
        }
        let (off, len) = Self::unpack_slab(h);
        if len >= MAX_GRAPHEME_SUFFIX_LEN {
            return false;
        }
        if off + len == self.data.len() {
            self.data.push(cp);
            self.slots[idx] = h + 1;
            self.live_u32s += 1;
            return true;
        }
        self.append_non_tail(idx, cp, rows, cells, cols)
    }

    #[cold]
    #[inline(never)]
    fn append_non_tail(
        &mut self,
        idx: usize,
        cp: u32,
        rows: &[PackedRow],
        cells: &[PackedCell],
        cols: usize,
    ) -> bool {
        let (_, old_len) = Self::unpack_slab(self.slots[idx]);
        self.maybe_compact(old_len + 1, rows, cells, cols);
        let (off, len) = Self::unpack_slab(self.slots[idx]);
        let new_off = self.data.len();
        if new_off > Self::MAX_OFFSET {
            return false;
        }
        self.data.extend_from_within(off..off + len);
        self.data.push(cp);
        self.slots[idx] = Self::pack_slab(new_off, len + 1);
        self.live_u32s += 1;
        true
    }

    /// Fast inline append for bulk row writers holding split borrows of `Page`.
    /// Returns `Some(true)` if appended, `Some(false)` if capped at `MAX_GRAPHEME_SUFFIX_LEN`,
    /// or `None` if compaction or non-tail reallocation is required.
    #[inline]
    pub(super) fn try_append_inline(
        &mut self,
        idx: usize,
        had_grapheme: bool,
        cp: u32,
    ) -> Option<bool> {
        if self.slots.is_empty() {
            self.init_slots(self.total_cells);
        }
        if !had_grapheme {
            if Self::is_inline_cp(cp) {
                self.slots[idx] = cp;
                return Some(true);
            }
            let off = self.data.len();
            if off >= self.compact_limit || off >= Self::MAX_OFFSET {
                return None;
            }
            self.data.push(cp);
            self.slots[idx] = Self::pack_slab(off, 1);
            self.live_u32s += 1;
            return Some(true);
        }

        let h = self.slots[idx];
        if h == 0 {
            return None;
        }
        let off = self.data.len();
        if (h & Self::SLAB_BIT) == 0 {
            if off >= self.compact_limit || off >= Self::MAX_OFFSET {
                return None;
            }
            self.data.push(h);
            self.data.push(cp);
            self.slots[idx] = Self::pack_slab(off, 2);
            self.live_u32s += 2;
            return Some(true);
        }
        let (slot_off, len) = Self::unpack_slab(h);
        if len >= MAX_GRAPHEME_SUFFIX_LEN {
            return Some(false);
        }
        if slot_off + len == off {
            self.data.push(cp);
            self.slots[idx] = h + 1;
            self.live_u32s += 1;
            return Some(true);
        }
        None
    }

    pub(super) fn set(
        &mut self,
        idx: usize,
        had_grapheme: bool,
        suffix: &[u32],
        rows: &[PackedRow],
        cells: &[PackedCell],
        cols: usize,
    ) {
        if had_grapheme {
            self.remove(idx);
        }
        if suffix.is_empty() {
            return;
        }
        if self.slots.is_empty() {
            self.init_slots(cells.len());
        }
        let capped = &suffix[..suffix.len().min(MAX_GRAPHEME_SUFFIX_LEN)];
        if capped.len() == 1 && Self::is_inline_cp(capped[0]) {
            self.slots[idx] = capped[0];
            return;
        }
        self.maybe_compact(capped.len(), rows, cells, cols);
        let off = self.data.len();
        if off > Self::MAX_OFFSET {
            return;
        }
        self.data.extend_from_slice(capped);
        self.slots[idx] = Self::pack_slab(off, capped.len());
        self.live_u32s += capped.len();
    }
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
    dropped_front: u16,
    /// Per-slot upper bound on written columns: for every slot `s`, all cells at
    /// `x >= slot_dirty_cols[s]` are guaranteed to be `PackedCell::EMPTY`.
    slot_dirty_cols: Vec<u16>,
    rows: Vec<PackedRow>,
    cells: Vec<PackedCell>,
    pub(super) styles: StyleSet,
    /// Per-cell suffix codepoints for grapheme clusters (`content_tag == 1`),
    /// indexed directly by flat cell index (`row.cell_start() + x`). Capped at
    /// `MAX_GRAPHEME_SUFFIX_LEN`.
    pub(super) graphemes: GraphemePool,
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
            dropped_front: 0,
            slot_dirty_cols: vec![0; usize::from(rows_cap)],
            rows: Vec::with_capacity(usize::from(rows_cap)),
            cells: vec![PackedCell::EMPTY; total_cells],
            styles: StyleSet::new(),
            graphemes: GraphemePool::with_total_cells(total_cells),
            hyperlinks: Vec::new(),
            hyperlink_index: HashMap::new(),
            cell_hyperlinks: HashMap::new(),
        })
    }

    #[inline]
    pub(super) fn rows_cap(&self) -> u16 {
        self.rows_cap
    }

    /// Recycle an evicted page in place under a fresh `serial`, retaining its backing cell buffer
    /// and lazily clearing rows only as they are pushed.
    pub(super) fn reset_for_reuse(&mut self, serial: u64) {
        self.serial = serial.max(1);
        self.next_cell_row = 0;
        self.dropped_front = 0;
        self.rows.clear();
        self.styles.clear();
        self.graphemes.clear_for_reuse();
        if !self.hyperlinks.is_empty() {
            self.hyperlinks.clear();
            self.hyperlink_index.clear();
        }
        if !self.cell_hyperlinks.is_empty() {
            self.cell_hyperlinks.clear();
        }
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

    #[inline]
    pub(super) fn remaining_capacity(&self) -> usize {
        usize::from(self.rows_cap.saturating_sub(self.next_cell_row))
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
        let slot = usize::from(self.next_cell_row);
        self.next_cell_row += 1;
        let start = slot * usize::from(self.cols);
        let dirty = usize::from(self.slot_dirty_cols[slot]);
        if dirty > 0 {
            self.cells[start..start + dirty].fill(PackedCell::EMPTY);
            self.slot_dirty_cols[slot] = 0;
        }
        let y = self.rows.len() as u16;
        self.rows.push(PackedRow::new(start as u32));
        y
    }

    /// Push a blank row initialized with `blank` (clearing only previously written columns
    /// when `blank == PackedCell::EMPTY`) and marked dirty.
    #[inline]
    pub(super) fn push_blank_row_with(&mut self, blank: PackedCell) -> u16 {
        let slot = usize::from(self.next_cell_row);
        self.next_cell_row += 1;
        let start = slot * usize::from(self.cols);
        let styled = blank != PackedCell::EMPTY;
        if styled {
            let end = start + usize::from(self.cols);
            self.cells[start..end].fill(blank);
            self.slot_dirty_cols[slot] = self.cols;
        } else {
            let dirty = usize::from(self.slot_dirty_cols[slot]);
            if dirty > 0 {
                self.cells[start..start + dirty].fill(PackedCell::EMPTY);
                self.slot_dirty_cols[slot] = 0;
            }
        }
        let mut row = PackedRow::new(start as u32);
        if styled {
            row.set_styled(true);
        }
        row.set_dirty(true);
        let y = self.rows.len() as u16;
        self.rows.push(row);
        y
    }

    /// Push a new dirty row slot without pre-zeroing `0..prev_dirty`, returning the row's
    /// cell slice and `slot_dirty_cols` entry. Callers must zero `written..prev_dirty`
    /// and update `*slot_dirty = written` before returning.
    #[inline]
    pub(super) fn push_row_for_overwrite(&mut self) -> (&mut [PackedCell], &mut u16) {
        let slot = usize::from(self.next_cell_row);
        self.next_cell_row += 1;
        let start = slot * usize::from(self.cols);
        let mut row = PackedRow::new(start as u32);
        row.set_dirty(true);
        self.rows.push(row);
        (
            &mut self.cells[start..start + usize::from(self.cols)],
            &mut self.slot_dirty_cols[slot],
        )
    }

    /// Push a new dirty row slot without pre-zeroing `0..prev_dirty`, returning the row's
    /// flat start index, cell slice, `slot_dirty_cols` entry, grapheme pool, and row header.
    #[inline]
    pub(super) fn push_row_for_overwrite_with_graphemes(
        &mut self,
    ) -> (
        usize,
        &mut [PackedCell],
        &mut u16,
        &mut GraphemePool,
        &mut PackedRow,
    ) {
        let slot = usize::from(self.next_cell_row);
        self.next_cell_row += 1;
        let start = slot * usize::from(self.cols);
        let mut row = PackedRow::new(start as u32);
        row.set_dirty(true);
        self.rows.push(row);
        let row_ref = self.rows.last_mut().expect("row just pushed");
        (
            start,
            &mut self.cells[start..start + usize::from(self.cols)],
            &mut self.slot_dirty_cols[slot],
            &mut self.graphemes,
            row_ref,
        )
    }

    /// Push a new row populated directly from printable ASCII `src` (`src.len() <= self.cols`,
    /// default style, unprotected, output semantic), zeroing only `src.len()..prev_dirty`.
    #[inline]
    pub(super) fn push_ascii_row_fast(&mut self, src: &[u8]) {
        let slot = usize::from(self.next_cell_row);
        self.next_cell_row += 1;
        let start = slot * usize::from(self.cols);
        let run = src.len();
        let dst = &mut self.cells[start..start + run];
        for (cell, &b) in dst.iter_mut().zip(src.iter()) {
            *cell = PackedCell((b as u64) << 2);
        }
        let prev_dirty = usize::from(self.slot_dirty_cols[slot]);
        if prev_dirty > run {
            self.cells[start + run..start + prev_dirty].fill(PackedCell::EMPTY);
        }
        self.slot_dirty_cols[slot] = run as u16;
        let mut row = PackedRow::new(start as u32);
        row.set_dirty(true);
        self.rows.push(row);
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
                    if row.grapheme() && self.cells[idx].has_grapheme() {
                        self.graphemes.remove(idx);
                    }
                    if row.hyperlink() && self.cells[idx].has_hyperlink() {
                        self.cell_hyperlinks.remove(&idx);
                    }
                }
            }
        }
        self.rows.drain(0..n);
        self.dropped_front += n as u16;
    }

    #[inline]
    pub fn row(&self, y: u16) -> Option<PackedRow> {
        self.rows.get(usize::from(y)).copied()
    }

    #[inline]
    pub fn row_mut(&mut self, y: u16) -> Option<&mut PackedRow> {
        self.rows.get_mut(usize::from(y))
    }

    #[inline(always)]
    pub(super) fn row_at(&self, y: u16) -> PackedRow {
        self.rows[usize::from(y)]
    }

    #[inline(always)]
    pub(super) fn row_mut_at(&mut self, y: u16) -> &mut PackedRow {
        &mut self.rows[usize::from(y)]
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

    #[inline(always)]
    pub(crate) fn row_slot(&self, y: u16) -> usize {
        usize::from(self.dropped_front) + usize::from(y)
    }

    /// Upper bound on written columns for row `y`: all cells at `x >= row_dirty_cols(y)`
    /// are guaranteed to be `PackedCell::EMPTY`.
    #[inline]
    pub(crate) fn row_dirty_cols(&self, y: u16) -> u16 {
        self.slot_dirty_cols[self.row_slot(y)]
    }

    #[inline]
    pub fn row_cells_mut(&mut self, y: u16) -> &mut [PackedCell] {
        let slot = self.row_slot(y);
        self.slot_dirty_cols[slot] = self.cols;
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        &mut self.cells[start..start + usize::from(self.cols)]
    }

    /// Mutable access to row `y`'s cells together with its `slot_dirty_cols` upper bound,
    /// allowing bulk writers to skip wide-char overwrite checks beyond `prev_dirty` and record
    /// the exact dirty column extent.
    #[inline(always)]
    pub(super) fn row_cells_mut_with_dirty(&mut self, y: u16) -> (&mut [PackedCell], &mut u16) {
        let slot = self.row_slot(y);
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        (
            &mut self.cells[start..start + usize::from(self.cols)],
            &mut self.slot_dirty_cols[slot],
        )
    }

    /// Split mutable borrow for bulk UTF-8 row writers that attach combining marks inline.
    #[inline(always)]
    pub(super) fn row_write_ctx_mut(
        &mut self,
        y: u16,
    ) -> (usize, &mut [PackedCell], &mut u16, &mut GraphemePool) {
        let slot = self.row_slot(y);
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        (
            start,
            &mut self.cells[start..start + usize::from(self.cols)],
            &mut self.slot_dirty_cols[slot],
            &mut self.graphemes,
        )
    }

    #[inline]
    pub(super) fn row_cells_styles_dirty_mut(
        &mut self,
        y: u16,
    ) -> (&mut [PackedCell], &mut StyleSet, &mut u16) {
        let slot = self.row_slot(y);
        let row = self.rows[usize::from(y)];
        let start = row.cell_start();
        (
            &mut self.cells[start..start + usize::from(self.cols)],
            &mut self.styles,
            &mut self.slot_dirty_cols[slot],
        )
    }

    /// Return the style-table `Style` of the cell at `(x, y)` (matching Ghostty's
    /// `grid_ref_style`, which looks up `cell.style_id` without expanding inline BCE colors).
    pub fn cell_style(&self, x: u16, y: u16) -> Option<Style> {
        let cell = self.cell(x, y)?;
        Some(self.styles.get(cell.style_id()))
    }

    #[inline(always)]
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
        self.graphemes.get(idx)
    }

    /// Append a trailing codepoint to the grapheme cluster at `(x, y)` (capped at
    /// [`MAX_GRAPHEME_SUFFIX_LEN`]). Returns `true` if appended.
    #[inline]
    pub fn append_grapheme(&mut self, x: u16, y: u16, cp: u32) -> bool {
        let Some(idx) = self.flat_index(x, y) else {
            return false;
        };
        let cell = self.cells[idx];
        if cell.content_tag() > 1 || cell.cp() == 0 {
            return false;
        }
        let had_grapheme = cell.has_grapheme();
        if !self.graphemes.append(
            idx,
            had_grapheme,
            cp,
            &self.rows,
            &self.cells,
            usize::from(self.cols),
        ) {
            return false;
        }
        self.cells[idx].set_grapheme(true);
        self.rows[usize::from(y)].set_grapheme(true);
        let slot = self.row_slot(y);
        let end = (x + 1).min(self.cols);
        if end > self.slot_dirty_cols[slot] {
            self.slot_dirty_cols[slot] = end;
        }
        true
    }

    /// Replace the grapheme suffix list at `(x, y)` (used when moving/cloning cells).
    pub fn set_cell_graphemes(&mut self, x: u16, y: u16, suffix: &[u32]) {
        let Some(idx) = self.flat_index(x, y) else {
            return;
        };
        let had_grapheme = self.cells[idx].has_grapheme();
        if suffix.is_empty() {
            if had_grapheme {
                self.graphemes.remove(idx);
                self.cells[idx].set_grapheme(false);
            }
        } else {
            self.graphemes.set(
                idx,
                had_grapheme,
                suffix,
                &self.rows,
                &self.cells,
                usize::from(self.cols),
            );
            self.cells[idx].set_grapheme(true);
            self.rows[usize::from(y)].set_grapheme(true);
            let slot = self.row_slot(y);
            let end = (x + 1).min(self.cols);
            if end > self.slot_dirty_cols[slot] {
                self.slot_dirty_cols[slot] = end;
            }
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
            let slot = self.row_slot(y);
            let end = (x + 1).min(self.cols);
            if end > self.slot_dirty_cols[slot] {
                self.slot_dirty_cols[slot] = end;
            }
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
            self.graphemes.remove(idx);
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
                self.graphemes.remove(idx);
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
            self.graphemes.remove(dst_idx);
        }
        if dst_old.has_hyperlink() {
            self.cell_hyperlinks.remove(&dst_idx);
        }
        let cell = self.cells[src_idx];
        self.cells[dst_idx] = cell;
        let slot = self.row_slot(y);
        let dst_end = (dst_x + 1).min(self.cols);
        if dst_end > self.slot_dirty_cols[slot] {
            self.slot_dirty_cols[slot] = dst_end;
        }
        if cell.has_grapheme() {
            self.graphemes.move_slot(src_idx, dst_idx);
        }
        if cell.has_hyperlink()
            && let Some(h) = self.cell_hyperlinks.remove(&src_idx)
        {
            self.cell_hyperlinks.insert(dst_idx, h);
        }
    }
}

/// Cell semantic content markers matching `GhosttyCellSemanticContent`.
pub const CELL_SEMANTIC_OUTPUT: u8 = 0;
pub const CELL_SEMANTIC_INPUT: u8 = 1;
pub const CELL_SEMANTIC_PROMPT: u8 = 2;

/// Row semantic prompt markers matching `GhosttyRowSemanticPrompt`.
pub const ROW_SEMANTIC_NONE: u8 = 0;
pub const ROW_SEMANTIC_PROMPT: u8 = 1;
pub const ROW_SEMANTIC_PROMPT_CONTINUATION: u8 = 2;
