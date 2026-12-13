//! Binary terminal snapshot encoder and streaming incremental decoder.
//!
//! Modelled on Ghostty's `src/terminal/snapshot/*.zig` and
//! `src/terminal/c/snapshot.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::color::{DynamicPalette, DynamicRgb, PaletteMask, Rgb};
use crate::grid::{
    CellSnapshot, HyperlinkEntry, PackedCell, ReadySnapshot, RowSnapshot, SavedCursorSnapshot,
    ScreenId, ScreenReadySnapshot, ScrollingRegion, Style, StyleColor, Terminal, TerminalColors,
};
use crate::stream_continuation;

/// 8-byte snapshot magic header matching Ghostty's `GHOSTSNP`.
pub const SNAPSHOT_MAGIC: &[u8; 8] = b"GHOSTSNP";
const SNAPSHOT_VERSION: u32 = 1;
const READY_MARKER: &[u8; 4] = b"RDY\0";
const FINISH_MARKER: &[u8; 4] = b"END\0";
const TAG_PAGE: u8 = 1;
const TAG_FINISH: u8 = 0xFF;

/// Default maximum accepted continuation byte length (65 MiB, matches Ghostty).
pub const DEFAULT_MAX_CONTINUATION_BYTES: usize = 65 * 1024 * 1024;

/// Default Kitty image storage limit reported by decoder options (320 MiB, matches Ghostty).
pub const DEFAULT_KITTY_IMAGE_STORAGE_LIMIT: u64 = 320 * 1024 * 1024;

/// Hard caps protecting against malicious snapshot inputs (`AGENTS.md` §2).
const MAX_SNAPSHOT_COLS: u16 = 8192;
const MAX_SNAPSHOT_ROWS: u16 = 8192;
const MAX_STRING_BYTES: usize = 16 * 1024 * 1024;
const MAX_GRAPHEME_LEN: usize = 64;

/// Errors returned by snapshot encoding and decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    InvalidValue,
    LimitExceeded,
    IoError,
}

/// Abstract streaming reader with zero read-ahead (stops strictly at FINISH).
pub trait SnapshotReader {
    fn read_exact_bytes(&mut self, dst: &mut [u8]) -> Result<(), SnapshotError>;
    fn source_offset(&self) -> usize;
}

/// Slice-backed [`SnapshotReader`].
pub struct SliceReader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> SliceReader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }
}

impl SnapshotReader for SliceReader<'_> {
    fn read_exact_bytes(&mut self, dst: &mut [u8]) -> Result<(), SnapshotError> {
        let end = self
            .offset
            .checked_add(dst.len())
            .ok_or(SnapshotError::InvalidValue)?;
        if end > self.data.len() {
            return Err(SnapshotError::InvalidValue);
        }
        dst.copy_from_slice(&self.data[self.offset..end]);
        self.offset = end;
        Ok(())
    }

    fn source_offset(&self) -> usize {
        self.offset
    }
}

/// Metadata extracted at the end of READY and retained through FINISH.
#[derive(Debug, Clone, Copy, Default)]
pub struct SnapshotMetadata {
    pub history_rows_primary: u64,
    pub history_rows_alternate: Option<u64>,
    pub history_pages_primary: u32,
    pub history_pages_alternate: u32,
}

/// Progress reported by the most recent successful `next()` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageProgress {
    pub screen: ScreenId,
    pub rows: usize,
    pub remaining: u32,
}

/// Encode `term` into a deterministic binary snapshot buffer.
pub fn encode_terminal(term: &Terminal) -> Result<Vec<u8>, SnapshotError> {
    let full = term.extract_snapshot().ok_or(SnapshotError::InvalidValue)?;
    let mut out = Vec::with_capacity(4096);

    // Header
    out.extend_from_slice(SNAPSHOT_MAGIC);
    write_u32(&mut out, SNAPSHOT_VERSION);

    // READY section
    let r = &full.ready;
    write_u16(&mut out, r.cols);
    write_u16(&mut out, r.rows);
    write_u32(&mut out, r.width_px);
    write_u32(&mut out, r.height_px);
    write_opt_u64(&mut out, r.scrollback_max_bytes);
    write_opt_u64(&mut out, r.scrollback_max_lines);
    write_bool(&mut out, r.resize_pull_scrollback);
    out.push(r.active_screen as u8);
    out.push(r.cursor_shape);
    out.push(r.default_cursor_shape);
    write_bool(&mut out, r.default_cursor_blink);
    write_bool(&mut out, r.cursor_shape_explicit);
    write_u16(&mut out, r.scrolling_region.top);
    write_u16(&mut out, r.scrolling_region.bottom);
    write_u16(&mut out, r.scrolling_region.left);
    write_u16(&mut out, r.scrolling_region.right);
    write_u32(&mut out, r.tabstops.len() as u32);
    for &col in &r.tabstops {
        write_u16(&mut out, col);
    }
    for &w in &r.modes_raw {
        write_u64(&mut out, w);
    }
    write_colors(&mut out, &r.colors);
    write_bytes(&mut out, r.title.as_bytes());
    write_bytes(&mut out, r.pwd.as_bytes());
    write_bool(&mut out, r.modify_other_keys_2);
    out.push(r.mouse_event);
    out.push(r.mouse_format);
    out.push(r.mouse_shape);
    write_bytes(&mut out, &r.continuation);

    write_screen_ready(&mut out, &r.primary);
    write_bool(&mut out, r.alternate.is_some());
    if let Some(alt) = &r.alternate {
        write_screen_ready(&mut out, alt);
    }
    out.extend_from_slice(READY_MARKER);

    // History pages (each self-framed with remaining count)
    let total_pages = full.history_pages.len();
    for (i, page) in full.history_pages.iter().enumerate() {
        let remaining = (total_pages - 1 - i) as u32;
        out.push(TAG_PAGE);
        out.push(page.screen as u8);
        write_u32(&mut out, remaining);
        write_u16(&mut out, page.cols);
        write_rows(&mut out, &page.rows);
    }

    // FINISH record
    out.push(TAG_FINISH);
    out.extend_from_slice(FINISH_MARKER);

    Ok(out)
}

/// Streaming incremental snapshot decoder.
pub struct SnapshotDecoder {
    pub max_continuation_bytes: usize,
    pub retain_continuation: bool,
    pub compress_history: bool,
    pub kitty_image_storage_limit: u64,
    ready_done: bool,
    finished: bool,
    expected_pages: u32,
    pages_decoded: u32,
}

impl Default for SnapshotDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotDecoder {
    pub const fn new() -> Self {
        Self {
            max_continuation_bytes: DEFAULT_MAX_CONTINUATION_BYTES,
            retain_continuation: false,
            compress_history: false,
            kitty_image_storage_limit: DEFAULT_KITTY_IMAGE_STORAGE_LIMIT,
            ready_done: false,
            finished: false,
            expected_pages: 0,
            pages_decoded: 0,
        }
    }

    /// Decode through the READY marker, returning a live renderable terminal and READY metadata.
    pub fn decode_ready<R: SnapshotReader>(
        &mut self,
        reader: &mut R,
    ) -> Result<(Terminal, SnapshotMetadata), SnapshotError> {
        let mut magic = [0u8; 8];
        reader.read_exact_bytes(&mut magic)?;
        if &magic != SNAPSHOT_MAGIC {
            return Err(SnapshotError::InvalidValue);
        }
        let version = read_u32(reader)?;
        if version != SNAPSHOT_VERSION {
            return Err(SnapshotError::InvalidValue);
        }

        let cols = read_u16(reader)?;
        let rows = read_u16(reader)?;
        if cols == 0 || rows == 0 || cols > MAX_SNAPSHOT_COLS || rows > MAX_SNAPSHOT_ROWS {
            return Err(SnapshotError::InvalidValue);
        }
        let width_px = read_u32(reader)?;
        let height_px = read_u32(reader)?;
        let scrollback_max_bytes = read_opt_u64(reader)?;
        let scrollback_max_lines = read_opt_u64(reader)?;
        let resize_pull_scrollback = read_bool(reader)?;
        let active_screen = read_screen_id(reader)?;
        let cursor_shape = read_u8(reader)?;
        let default_cursor_shape = read_u8(reader)?;
        let default_cursor_blink = read_bool(reader)?;
        let cursor_shape_explicit = read_bool(reader)?;
        let scrolling_region = ScrollingRegion {
            top: read_u16(reader)?,
            bottom: read_u16(reader)?,
            left: read_u16(reader)?,
            right: read_u16(reader)?,
        };
        let tab_len = read_u32(reader)? as usize;
        if tab_len > usize::from(MAX_SNAPSHOT_COLS) {
            return Err(SnapshotError::InvalidValue);
        }
        let mut tabstops = Vec::with_capacity(tab_len);
        for _ in 0..tab_len {
            tabstops.push(read_u16(reader)?);
        }
        let modes_raw = [read_u64(reader)?, read_u64(reader)?, read_u64(reader)?];
        let colors = read_colors(reader)?;
        let title_bytes = read_bytes(reader, MAX_STRING_BYTES)?;
        let title = String::from_utf8(title_bytes).map_err(|_| SnapshotError::InvalidValue)?;
        let pwd_bytes = read_bytes(reader, MAX_STRING_BYTES)?;
        let pwd = String::from_utf8(pwd_bytes).map_err(|_| SnapshotError::InvalidValue)?;
        let modify_other_keys_2 = read_bool(reader)?;
        let mouse_event = read_u8(reader)?;
        let mouse_format = read_u8(reader)?;
        let mouse_shape = read_u8(reader)?;

        let cont_len = read_u32(reader)? as usize;
        if cont_len > self.max_continuation_bytes {
            return Err(SnapshotError::LimitExceeded);
        }
        let mut continuation = vec![0u8; cont_len];
        if cont_len > 0 {
            reader.read_exact_bytes(&mut continuation)?;
            stream_continuation::validate(&continuation)
                .map_err(|_| SnapshotError::InvalidValue)?;
        }

        let primary = read_screen_ready(reader, cols, rows)?;
        let has_alt = read_bool(reader)?;
        let alternate = if has_alt {
            Some(read_screen_ready(reader, cols, rows)?)
        } else {
            None
        };

        let mut marker = [0u8; 4];
        reader.read_exact_bytes(&mut marker)?;
        if &marker != READY_MARKER {
            return Err(SnapshotError::InvalidValue);
        }

        let meta = SnapshotMetadata {
            history_rows_primary: primary.history_rows_total,
            history_rows_alternate: alternate.as_ref().map(|a| a.history_rows_total),
            history_pages_primary: primary.history_pages_count,
            history_pages_alternate: alternate.as_ref().map_or(0, |a| a.history_pages_count),
        };
        self.expected_pages = meta
            .history_pages_primary
            .saturating_add(meta.history_pages_alternate);
        self.pages_decoded = 0;
        self.ready_done = true;

        let ready = ReadySnapshot {
            cols,
            rows,
            width_px,
            height_px,
            scrollback_max_bytes,
            scrollback_max_lines,
            resize_pull_scrollback,
            active_screen,
            cursor_shape,
            default_cursor_shape,
            default_cursor_blink,
            cursor_shape_explicit,
            scrolling_region,
            tabstops,
            modes_raw,
            colors,
            title,
            pwd,
            modify_other_keys_2,
            mouse_event,
            mouse_format,
            mouse_shape,
            continuation,
            primary,
            alternate,
        };
        let term = Terminal::from_ready_snapshot(
            ready,
            self.retain_continuation,
            self.max_continuation_bytes,
        );
        Ok((term, meta))
    }

    /// Decode and apply the next history page record, or validate FINISH and return `Ok(None)`.
    pub fn decode_next<R: SnapshotReader>(
        &mut self,
        reader: &mut R,
        term: &mut Terminal,
    ) -> Result<Option<PageProgress>, SnapshotError> {
        if !self.ready_done {
            return Err(SnapshotError::InvalidValue);
        }
        if self.finished {
            return Ok(None);
        }

        let tag = read_u8(reader)?;
        match tag {
            TAG_PAGE => {
                let screen = read_screen_id(reader)?;
                let remaining = read_u32(reader)?;
                let page_cols = read_u16(reader)?;
                if page_cols == 0 || page_cols > MAX_SNAPSHOT_COLS {
                    return Err(SnapshotError::InvalidValue);
                }
                let rows = read_rows(reader, page_cols)?;
                self.pages_decoded = self.pages_decoded.saturating_add(1);
                let applied = term.prepend_snapshot_history_page(screen, page_cols, rows);
                Ok(Some(PageProgress {
                    screen,
                    rows: applied,
                    remaining,
                }))
            }
            TAG_FINISH => {
                let mut marker = [0u8; 4];
                reader.read_exact_bytes(&mut marker)?;
                if &marker != FINISH_MARKER {
                    return Err(SnapshotError::InvalidValue);
                }
                if self.pages_decoded != self.expected_pages {
                    return Err(SnapshotError::InvalidValue);
                }
                self.finished = true;
                Ok(None)
            }
            _ => Err(SnapshotError::InvalidValue),
        }
    }

    /// Decode an entire snapshot from a slice in one shot.
    pub fn decode_all(
        &mut self,
        data: &[u8],
    ) -> Result<(Terminal, SnapshotMetadata), SnapshotError> {
        let mut reader = SliceReader::new(data);
        let (mut term, meta) = self.decode_ready(&mut reader)?;
        while self.decode_next(&mut reader, &mut term)?.is_some() {}
        Ok((term, meta))
    }
}

// ---------------------------------------------------------------------------
// Wire encoding / decoding primitives
// ---------------------------------------------------------------------------

#[inline]
fn write_bool(out: &mut Vec<u8>, v: bool) {
    out.push(u8::from(v));
}

#[inline]
fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_opt_u64(out: &mut Vec<u8>, v: Option<u64>) {
    match v {
        None => out.push(0),
        Some(n) => {
            out.push(1);
            write_u64(out, n);
        }
    }
}

fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    write_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

fn write_opt_rgb(out: &mut Vec<u8>, c: Option<Rgb>) {
    match c {
        None => out.push(0),
        Some(rgb) => {
            out.push(1);
            out.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
        }
    }
}

fn write_dyn_rgb(out: &mut Vec<u8>, d: &DynamicRgb) {
    write_opt_rgb(out, d.override_val);
    write_opt_rgb(out, d.default);
}

fn write_colors(out: &mut Vec<u8>, colors: &TerminalColors) {
    write_dyn_rgb(out, &colors.foreground);
    write_dyn_rgb(out, &colors.background);
    write_dyn_rgb(out, &colors.cursor);
    for rgb in &colors.palette.current {
        out.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
    }
    for rgb in &colors.palette.original {
        out.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
    }
    for &bits in &colors.palette.mask.bits {
        write_u64(out, bits);
    }
}

fn write_style_color(out: &mut Vec<u8>, c: StyleColor) {
    match c {
        StyleColor::None => out.push(0),
        StyleColor::Palette(idx) => {
            out.push(1);
            out.push(idx);
        }
        StyleColor::Rgb(r, g, b) => {
            out.push(2);
            out.extend_from_slice(&[r, g, b]);
        }
    }
}

fn write_style(out: &mut Vec<u8>, s: &Style) {
    if s.is_default() {
        out.push(0);
        return;
    }
    out.push(1);
    write_style_color(out, s.fg);
    write_style_color(out, s.bg);
    write_style_color(out, s.underline_color);
    write_u16(out, s.flags);
}

fn write_hyperlink(out: &mut Vec<u8>, link: Option<&HyperlinkEntry>) {
    match link {
        None => out.push(0),
        Some(l) => {
            out.push(1);
            match &l.id {
                None => out.push(0),
                Some(id) => {
                    out.push(1);
                    write_bytes(out, id);
                }
            }
            write_bytes(out, &l.uri);
        }
    }
}

fn write_rows(out: &mut Vec<u8>, rows: &[RowSnapshot]) {
    write_u32(out, rows.len() as u32);
    for row in rows {
        let mut flags = (row.semantic_prompt & 0x3) << 2;
        if row.wrap {
            flags |= 1;
        }
        if row.wrap_continuation {
            flags |= 2;
        }
        out.push(flags);
        write_u16(out, row.cells.len() as u16);
        for c in &row.cells {
            write_u64(out, c.cell.raw());
            write_style(out, &c.style);
            out.push(c.graphemes.len().min(MAX_GRAPHEME_LEN) as u8);
            for &cp in c.graphemes.iter().take(MAX_GRAPHEME_LEN) {
                write_u32(out, cp);
            }
            write_hyperlink(out, c.hyperlink.as_ref());
        }
    }
}

fn write_screen_ready(out: &mut Vec<u8>, s: &ScreenReadySnapshot) {
    write_u16(out, s.cursor_x);
    write_u16(out, s.cursor_y);
    write_bool(out, s.pending_wrap);
    write_style(out, &s.cursor_style);
    write_bool(out, s.cursor_protected);
    out.push(s.cursor_semantic_content);
    write_bool(out, s.cursor_semantic_clear_eol);
    write_bool(out, s.semantic_prompt_seen);
    out.push(s.protected_mode);
    out.extend_from_slice(&s.charset);
    match &s.saved_cursor {
        None => out.push(0),
        Some(sc) => {
            out.push(1);
            write_u16(out, sc.x);
            write_u16(out, sc.y);
            write_style(out, &sc.style);
            write_bool(out, sc.protected);
            write_bool(out, sc.pending_wrap);
            write_bool(out, sc.origin);
            out.extend_from_slice(&sc.charset);
        }
    }
    write_hyperlink(out, s.active_hyperlink.as_ref());
    out.extend_from_slice(&s.kitty_keyboard_flags);
    out.push(s.kitty_keyboard_idx);
    write_u64(out, s.history_rows_total);
    write_u32(out, s.history_pages_count);
    write_rows(out, &s.active_rows);
}

#[inline]
fn read_u8<R: SnapshotReader>(r: &mut R) -> Result<u8, SnapshotError> {
    let mut b = [0u8; 1];
    r.read_exact_bytes(&mut b)?;
    Ok(b[0])
}

#[inline]
fn read_bool<R: SnapshotReader>(r: &mut R) -> Result<bool, SnapshotError> {
    match read_u8(r)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(SnapshotError::InvalidValue),
    }
}

#[inline]
fn read_u16<R: SnapshotReader>(r: &mut R) -> Result<u16, SnapshotError> {
    let mut b = [0u8; 2];
    r.read_exact_bytes(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

#[inline]
fn read_u32<R: SnapshotReader>(r: &mut R) -> Result<u32, SnapshotError> {
    let mut b = [0u8; 4];
    r.read_exact_bytes(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

#[inline]
fn read_u64<R: SnapshotReader>(r: &mut R) -> Result<u64, SnapshotError> {
    let mut b = [0u8; 8];
    r.read_exact_bytes(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_opt_u64<R: SnapshotReader>(r: &mut R) -> Result<Option<u64>, SnapshotError> {
    if read_bool(r)? {
        Ok(Some(read_u64(r)?))
    } else {
        Ok(None)
    }
}

fn read_screen_id<R: SnapshotReader>(r: &mut R) -> Result<ScreenId, SnapshotError> {
    match read_u8(r)? {
        0 => Ok(ScreenId::Primary),
        1 => Ok(ScreenId::Alternate),
        _ => Err(SnapshotError::InvalidValue),
    }
}

fn read_bytes<R: SnapshotReader>(r: &mut R, max_len: usize) -> Result<Vec<u8>, SnapshotError> {
    let len = read_u32(r)? as usize;
    if len > max_len {
        return Err(SnapshotError::LimitExceeded);
    }
    let mut buf = vec![0u8; len];
    if len > 0 {
        r.read_exact_bytes(&mut buf)?;
    }
    Ok(buf)
}

fn read_opt_rgb<R: SnapshotReader>(r: &mut R) -> Result<Option<Rgb>, SnapshotError> {
    if read_bool(r)? {
        let mut b = [0u8; 3];
        r.read_exact_bytes(&mut b)?;
        Ok(Some(Rgb::new(b[0], b[1], b[2])))
    } else {
        Ok(None)
    }
}

fn read_dyn_rgb<R: SnapshotReader>(r: &mut R) -> Result<DynamicRgb, SnapshotError> {
    Ok(DynamicRgb {
        override_val: read_opt_rgb(r)?,
        default: read_opt_rgb(r)?,
    })
}

fn read_colors<R: SnapshotReader>(r: &mut R) -> Result<TerminalColors, SnapshotError> {
    let foreground = read_dyn_rgb(r)?;
    let background = read_dyn_rgb(r)?;
    let cursor = read_dyn_rgb(r)?;
    let mut cur_pal = [Rgb::new(0, 0, 0); 256];
    let mut cur_raw = [0u8; 768];
    r.read_exact_bytes(&mut cur_raw)?;
    for i in 0..256 {
        cur_pal[i] = Rgb::new(cur_raw[i * 3], cur_raw[i * 3 + 1], cur_raw[i * 3 + 2]);
    }
    let mut orig_pal = [Rgb::new(0, 0, 0); 256];
    let mut orig_raw = [0u8; 768];
    r.read_exact_bytes(&mut orig_raw)?;
    for i in 0..256 {
        orig_pal[i] = Rgb::new(orig_raw[i * 3], orig_raw[i * 3 + 1], orig_raw[i * 3 + 2]);
    }
    let mask = PaletteMask {
        bits: [read_u64(r)?, read_u64(r)?, read_u64(r)?, read_u64(r)?],
    };
    Ok(TerminalColors {
        foreground,
        background,
        cursor,
        palette: DynamicPalette {
            current: cur_pal,
            original: orig_pal,
            mask,
        },
    })
}

fn read_style_color<R: SnapshotReader>(r: &mut R) -> Result<StyleColor, SnapshotError> {
    match read_u8(r)? {
        0 => Ok(StyleColor::None),
        1 => Ok(StyleColor::Palette(read_u8(r)?)),
        2 => {
            let mut b = [0u8; 3];
            r.read_exact_bytes(&mut b)?;
            Ok(StyleColor::Rgb(b[0], b[1], b[2]))
        }
        _ => Err(SnapshotError::InvalidValue),
    }
}

fn read_style<R: SnapshotReader>(r: &mut R) -> Result<Style, SnapshotError> {
    if !read_bool(r)? {
        return Ok(Style::default());
    }
    Ok(Style {
        fg: read_style_color(r)?,
        bg: read_style_color(r)?,
        underline_color: read_style_color(r)?,
        flags: read_u16(r)?,
    })
}

fn read_hyperlink<R: SnapshotReader>(r: &mut R) -> Result<Option<HyperlinkEntry>, SnapshotError> {
    if !read_bool(r)? {
        return Ok(None);
    }
    let id = if read_bool(r)? {
        Some(read_bytes(r, 4096)?.into_boxed_slice())
    } else {
        None
    };
    let uri = read_bytes(r, 4096)?.into_boxed_slice();
    Ok(Some(HyperlinkEntry { id, uri }))
}

fn read_rows<R: SnapshotReader>(
    r: &mut R,
    expected_cols: u16,
) -> Result<Vec<RowSnapshot>, SnapshotError> {
    let row_count = read_u32(r)? as usize;
    if row_count > usize::from(MAX_SNAPSHOT_ROWS) {
        return Err(SnapshotError::InvalidValue);
    }
    let mut rows = Vec::with_capacity(row_count);
    for _ in 0..row_count {
        let flags = read_u8(r)?;
        let cell_count = read_u16(r)?;
        if cell_count != expected_cols {
            return Err(SnapshotError::InvalidValue);
        }
        let mut cells = Vec::with_capacity(usize::from(cell_count));
        for _ in 0..cell_count {
            let cell = PackedCell(read_u64(r)?);
            let style = read_style(r)?;
            let glen = usize::from(read_u8(r)?);
            if glen > MAX_GRAPHEME_LEN {
                return Err(SnapshotError::InvalidValue);
            }
            let mut graphemes = Vec::with_capacity(glen);
            for _ in 0..glen {
                graphemes.push(read_u32(r)?);
            }
            let hyperlink = read_hyperlink(r)?;
            cells.push(CellSnapshot {
                cell,
                style,
                graphemes,
                hyperlink,
            });
        }
        rows.push(RowSnapshot {
            wrap: (flags & 1) != 0,
            wrap_continuation: (flags & 2) != 0,
            semantic_prompt: (flags >> 2) & 0x3,
            cells,
        });
    }
    Ok(rows)
}

fn read_screen_ready<R: SnapshotReader>(
    r: &mut R,
    cols: u16,
    rows: u16,
) -> Result<ScreenReadySnapshot, SnapshotError> {
    let cursor_x = read_u16(r)?;
    let cursor_y = read_u16(r)?;
    let pending_wrap = read_bool(r)?;
    let cursor_style = read_style(r)?;
    let cursor_protected = read_bool(r)?;
    let cursor_semantic_content = read_u8(r)?;
    let cursor_semantic_clear_eol = read_bool(r)?;
    let semantic_prompt_seen = read_bool(r)?;
    let protected_mode = read_u8(r)?;
    let mut charset = [0u8; 7];
    r.read_exact_bytes(&mut charset)?;
    let saved_cursor = if read_bool(r)? {
        let x = read_u16(r)?;
        let y = read_u16(r)?;
        let style = read_style(r)?;
        let protected = read_bool(r)?;
        let pending_wrap = read_bool(r)?;
        let origin = read_bool(r)?;
        let mut sc_charset = [0u8; 7];
        r.read_exact_bytes(&mut sc_charset)?;
        Some(SavedCursorSnapshot {
            x,
            y,
            style,
            protected,
            pending_wrap,
            origin,
            charset: sc_charset,
        })
    } else {
        None
    };
    let active_hyperlink = read_hyperlink(r)?;
    let mut kitty_keyboard_flags = [0u8; 8];
    r.read_exact_bytes(&mut kitty_keyboard_flags)?;
    let kitty_keyboard_idx = read_u8(r)?;
    let history_rows_total = read_u64(r)?;
    let history_pages_count = read_u32(r)?;
    let active_rows = read_rows(r, cols)?;
    if active_rows.len() != usize::from(rows) {
        return Err(SnapshotError::InvalidValue);
    }

    Ok(ScreenReadySnapshot {
        cursor_x,
        cursor_y,
        pending_wrap,
        cursor_style,
        cursor_protected,
        cursor_semantic_content,
        cursor_semantic_clear_eol,
        semantic_prompt_seen,
        protected_mode,
        charset,
        saved_cursor,
        active_hyperlink,
        kitty_keyboard_flags,
        kitty_keyboard_idx,
        active_rows,
        history_rows_total,
        history_pages_count,
    })
}
