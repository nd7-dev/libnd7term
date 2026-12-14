//! Terminal output formatters: plain text, VT escape sequences, and HTML.
//!
//! Translated from Ghostty's `src/terminal/formatter.zig` and
//! `src/terminal/style.zig` (`VTFormatter` / `HtmlFormatter`) at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::fmt::Write as _;

use crate::action::{Charset, CharsetSlot, Mode};
use crate::color::{Palette, Rgb};
use crate::grid::{
    CellWide, HyperlinkEntry, PackedCell, Page, Style, StyleColor, Terminal, style_flags,
};
use crate::modes::{ALL_MODES, ModeTag};
use crate::selection::{ScreenPoint, Selection};

/// Output format produced by [`format_terminal`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Plain = 0,
    Vt = 1,
    Html = 2,
}

impl Format {
    #[inline]
    pub const fn is_styled(self) -> bool {
        matches!(self, Self::Vt | Self::Html)
    }
}

/// Bitmask controlling extra terminal/screen state emitted by the formatter
/// (matches `GhosttyFormatterExtras` bit layout).
pub mod extras {
    pub const PALETTE: u32 = 1 << 0;
    pub const MODES: u32 = 1 << 1;
    pub const SCROLLING_REGION: u32 = 1 << 2;
    pub const TABSTOPS: u32 = 1 << 3;
    pub const PWD: u32 = 1 << 4;
    pub const KEYBOARD: u32 = 1 << 5;
    pub const CURSOR: u32 = 1 << 6;
    pub const STYLE: u32 = 1 << 7;
    pub const HYPERLINK: u32 = 1 << 8;
    pub const PROTECTION: u32 = 1 << 9;
    pub const KITTY_KEYBOARD: u32 = 1 << 10;
    pub const CHARSETS: u32 = 1 << 11;

    pub const NONE: u32 = 0;
    pub const DEFAULT: u32 = PALETTE | STYLE | HYPERLINK;
    pub const ALL: u32 = (1 << 12) - 1;
}

/// Options controlling [`format_terminal`].
#[derive(Debug, Clone, Copy)]
pub struct FormatterOptions<'a> {
    pub emit: Format,
    pub unwrap: bool,
    pub trim: bool,
    pub selection: Option<Selection>,
    pub extras: u32,
    pub foreground: Option<Rgb>,
    pub background: Option<Rgb>,
    pub palette: Option<&'a Palette>,
}

impl Default for FormatterOptions<'_> {
    fn default() -> Self {
        Self {
            emit: Format::Plain,
            unwrap: false,
            trim: true,
            selection: None,
            extras: extras::DEFAULT,
            foreground: None,
            background: None,
            palette: None,
        }
    }
}

/// Format the active screen of `term` according to `opts`.
pub fn format_terminal(term: &Terminal, opts: &FormatterOptions<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    let ex = opts.extras;

    // 1. Pre-content extras: palette (VT / HTML), modes (VT), tabstops (VT).
    if (ex & extras::PALETTE) != 0 {
        match opts.emit {
            Format::Plain => {}
            Format::Vt => {
                let mut tmp = String::new();
                for (i, rgb) in term.colors().palette.current.iter().enumerate() {
                    tmp.clear();
                    let _ = write!(
                        tmp,
                        "\x1b]4;{i};rgb:{:02x}/{:02x}/{:02x}\x1b\\",
                        rgb.r, rgb.g, rgb.b
                    );
                    out.extend_from_slice(tmp.as_bytes());
                }
            }
            Format::Html => {
                out.extend_from_slice(b"<style>:root{");
                let mut tmp = String::new();
                for (i, rgb) in term.colors().palette.current.iter().enumerate() {
                    tmp.clear();
                    let _ = write!(
                        tmp,
                        "--vt-palette-{i}: #{:02x}{:02x}{:02x};",
                        rgb.r, rgb.g, rgb.b
                    );
                    out.extend_from_slice(tmp.as_bytes());
                }
                out.extend_from_slice(b"}</style>");
            }
        }
    }

    if opts.emit == Format::Vt && (ex & extras::MODES) != 0 {
        let modes = term.modes_state();
        let mut tmp = String::new();
        for &mode in ALL_MODES {
            let cur = modes.get(mode);
            let def = modes.get_default(mode);
            if cur != def {
                let tag = ModeTag::from_mode(mode);
                let prefix = if tag.ansi { "" } else { "?" };
                let suffix = if cur { 'h' } else { 'l' };
                tmp.clear();
                let _ = write!(tmp, "\x1b[{prefix}{}{suffix}", tag.value);
                out.extend_from_slice(tmp.as_bytes());
            }
        }
    }

    if opts.emit == Format::Vt && (ex & extras::TABSTOPS) != 0 {
        out.extend_from_slice(b"\x1b[3g");
        let mut tmp = String::new();
        for col in 0..usize::from(term.cols()) {
            if term.tabstop_at(col) {
                tmp.clear();
                let _ = write!(tmp, "\x1b[{}G\x1bH", col + 1);
                out.extend_from_slice(tmp.as_bytes());
            }
        }
        out.extend_from_slice(b"\x1b[H");
    }

    // 2. Screen content (all rows or bounded by `opts.selection`).
    format_screen_content(term, opts, &mut out);

    // 3. Post-content terminal extras (VT only).
    if opts.emit == Format::Vt {
        let mut tmp = String::new();
        if (ex & extras::SCROLLING_REGION) != 0 {
            let r = term.scrolling_region();
            if r.top != 0 || r.bottom != term.rows().saturating_sub(1) {
                tmp.clear();
                let _ = write!(tmp, "\x1b[{};{}r", r.top + 1, r.bottom + 1);
                out.extend_from_slice(tmp.as_bytes());
            }
            if r.left != 0 || r.right != term.cols().saturating_sub(1) {
                tmp.clear();
                let _ = write!(tmp, "\x1b[{};{}s", r.left + 1, r.right + 1);
                out.extend_from_slice(tmp.as_bytes());
            }
        }

        if (ex & extras::KEYBOARD) != 0 && term.modify_other_keys_2() {
            out.extend_from_slice(b"\x1b[>4;2m");
        }

        if (ex & extras::PWD) != 0 {
            let pwd = term.pwd();
            if !pwd.is_empty() {
                out.extend_from_slice(b"\x1b]7;");
                out.extend_from_slice(pwd.as_bytes());
                out.extend_from_slice(b"\x1b\\");
            }
        }

        // 4. Post-content screen extras (cursor first, then style, hyperlink, protection, kitty, charsets).
        if (ex & extras::CURSOR) != 0 {
            let origin_x = if (ex & extras::MODES) != 0
                && (ex & extras::SCROLLING_REGION) != 0
                && term.get_mode(Mode::Origin)
            {
                term.scrolling_region().left
            } else {
                0
            };
            let origin_y = if (ex & extras::MODES) != 0
                && (ex & extras::SCROLLING_REGION) != 0
                && term.get_mode(Mode::Origin)
            {
                term.scrolling_region().top
            } else {
                0
            };
            let wrap_col = if (ex & extras::MODES) != 0
                && (ex & extras::SCROLLING_REGION) != 0
                && term.cursor_x() <= term.scrolling_region().right
            {
                term.scrolling_region().right
            } else {
                term.cols().saturating_sub(1)
            };

            let cx = term.cursor_x();
            let cy = term.cursor_y();
            if !term.pending_wrap() || cx != wrap_col {
                tmp.clear();
                let _ = write!(
                    tmp,
                    "\x1b[{};{}H",
                    cy.saturating_sub(origin_y) + 1,
                    cx.saturating_sub(origin_x) + 1
                );
                out.extend_from_slice(tmp.as_bytes());
            } else {
                let cell = term.active_cell(cx, cy).unwrap_or(PackedCell::EMPTY);
                let start_x = if cell.wide() == CellWide::SpacerTail {
                    cx.saturating_sub(1)
                } else {
                    cx
                };
                tmp.clear();
                let _ = write!(
                    tmp,
                    "\x1b[{};{}H",
                    cy.saturating_sub(origin_y) + 1,
                    start_x.saturating_sub(origin_x) + 1
                );
                out.extend_from_slice(tmp.as_bytes());
                if cell.wide() != CellWide::SpacerTail && !cell.has_text() {
                    out.extend_from_slice(b" \x1b7\x1b[X\x1b8");
                } else {
                    let sy = term.scrollback_rows() + usize::from(cy);
                    let cell_sel =
                        Selection::new(ScreenPoint::new(sy, cx), ScreenPoint::new(sy, cx), false);
                    let mut single_opts = *opts;
                    single_opts.selection = Some(cell_sel);
                    format_screen_content(term, &single_opts, &mut out);
                }
            }
        }

        if (ex & extras::STYLE) != 0 {
            let st = term.cursor_style_full();
            format_style_vt(&st, opts.palette, &mut out);
        }

        if (ex & extras::HYPERLINK) != 0
            && let Some(link) = term.active_hyperlink()
        {
            format_hyperlink_open_vt(link, &mut out);
        }

        if (ex & extras::PROTECTION) != 0 && term.cursor_protected() {
            out.extend_from_slice(b"\x1b[1\"q");
        }

        if (ex & extras::KITTY_KEYBOARD) != 0 {
            let flags = term.kitty_keyboard_flags();
            if flags != 0 {
                tmp.clear();
                let _ = write!(tmp, "\x1b[={flags};1u");
                out.extend_from_slice(tmp.as_bytes());
            }
        }

        if (ex & extras::CHARSETS) != 0 {
            let cs = term.charset_state();
            for (slot, inter) in [
                (CharsetSlot::G0, b'('),
                (CharsetSlot::G1, b')'),
                (CharsetSlot::G2, b'*'),
                (CharsetSlot::G3, b'+'),
            ] {
                let final_byte = match cs.get(slot) {
                    Charset::Utf8 => continue,
                    Charset::Ascii => b'B',
                    Charset::British => b'A',
                    Charset::DecSpecial => b'0',
                };
                out.push(0x1B);
                out.push(inter);
                out.push(final_byte);
            }
            match cs.gl() {
                CharsetSlot::G0 => {}
                CharsetSlot::G1 => out.push(0x0E),
                CharsetSlot::G2 => out.extend_from_slice(b"\x1bn"),
                CharsetSlot::G3 => out.extend_from_slice(b"\x1bo"),
            }
            match cs.gr() {
                CharsetSlot::G0 | CharsetSlot::G2 => {}
                CharsetSlot::G1 => out.extend_from_slice(b"\x1b~"),
                CharsetSlot::G3 => out.extend_from_slice(b"\x1b|"),
            }
        }
    }

    out
}

fn format_screen_content(term: &Terminal, opts: &FormatterOptions<'_>, out: &mut Vec<u8>) {
    let cols = term.cols();
    let total = term.total_rows();
    if cols == 0 || total == 0 {
        return;
    }

    let (tl, br, rectangle) = match opts.selection {
        Some(sel) => (sel.top_left(cols), sel.bottom_right(cols), sel.rectangle),
        None => (
            ScreenPoint::new(0, 0),
            ScreenPoint::new(total - 1, cols - 1),
            false,
        ),
    };

    if tl.y >= total || tl.x >= cols || tl.y > br.y {
        return;
    }
    let start_y = tl.y;
    let end_y = br.y.min(total - 1);
    let start_x = tl.x;
    let end_x = br.x.min(cols - 1);
    if start_y == end_y && start_x > end_x {
        return;
    }

    // Format header (HTML outer div / VT OSC 10/11).
    match opts.emit {
        Format::Plain => {}
        Format::Html => {
            out.extend_from_slice(b"<div style=\"font-family: monospace; white-space: pre;");
            let mut tmp = String::new();
            if let Some(bg) = opts.background {
                let _ = write!(
                    tmp,
                    "background-color: #{:02x}{:02x}{:02x};",
                    bg.r, bg.g, bg.b
                );
                out.extend_from_slice(tmp.as_bytes());
                tmp.clear();
            }
            if let Some(fg) = opts.foreground {
                let _ = write!(tmp, "color: #{:02x}{:02x}{:02x};", fg.r, fg.g, fg.b);
                out.extend_from_slice(tmp.as_bytes());
            }
            out.extend_from_slice(b"\">");
        }
        Format::Vt => {
            let mut tmp = String::new();
            if let Some(fg) = opts.foreground {
                let _ = write!(
                    tmp,
                    "\x1b]10;rgb:{:02x}/{:02x}/{:02x}\x1b\\",
                    fg.r, fg.g, fg.b
                );
                out.extend_from_slice(tmp.as_bytes());
                tmp.clear();
            }
            if let Some(bg) = opts.background {
                let _ = write!(
                    tmp,
                    "\x1b]11;rgb:{:02x}/{:02x}/{:02x}\x1b\\",
                    bg.r, bg.g, bg.b
                );
                out.extend_from_slice(tmp.as_bytes());
            }
        }
    }

    let mut blank_rows: usize = 0;
    let mut blank_cells: usize = 0;
    let mut cur_style = Style::default();
    let mut cur_hyperlink: Option<HyperlinkEntry> = None;
    let is_styled = opts.emit.is_styled();
    out.reserve((end_y - start_y + 1).saturating_mul(usize::from(cols) / 2 + 8));

    for y in start_y..=end_y {
        let Some((page, ly)) = term.resolve_screen_page(y) else {
            continue;
        };
        let Some(row) = page.row(ly) else {
            continue;
        };
        let row_cells = page.row_cells(ly);

        let row_end_x = if rectangle || y == end_y {
            end_x + 1
        } else {
            cols
        };
        let row_start_x = if start_x > 0 && (rectangle || y == start_y) {
            match row_cells.get(usize::from(start_x)).map(|c| c.wide()) {
                Some(CellWide::SpacerTail) => start_x - 1,
                Some(CellWide::SpacerHead) => continue,
                _ => start_x,
            }
        } else {
            0
        };

        let dirty_cols = page.row_dirty_cols(ly);
        let eff_end_x = row_end_x.min(dirty_cols);
        if eff_end_x <= row_start_x {
            blank_rows += 1;
            continue;
        }
        let slice = &row_cells[usize::from(row_start_x)..usize::from(eff_end_x)];
        let trailing_empty = usize::from(row_end_x - eff_end_x);

        // Check whether this row slice has any text (or background in VT).
        let mut has_any_text = false;
        let mut has_any_bg = false;
        for &c in slice {
            if c.has_text() {
                has_any_text = true;
                break;
            }
            if opts.emit == Format::Vt && c.content_tag() >= 2 {
                has_any_bg = true;
            }
        }
        if !has_any_text && !(opts.emit == Format::Vt && has_any_bg) {
            blank_rows += 1;
            continue;
        }

        if blank_rows > 0 {
            if !cur_style.is_default() {
                format_style_close(opts.emit, out);
                cur_style = Style::default();
            }
            if cur_hyperlink.is_some() {
                format_hyperlink_close(opts.emit, out);
                cur_hyperlink = None;
            }
            let nl: &[u8] = match opts.emit {
                Format::Plain | Format::Html => b"\n",
                Format::Vt => b"\r\n",
            };
            for _ in 0..blank_rows {
                out.extend_from_slice(nl);
            }
            blank_rows = 0;
        }

        if !row.wrap() || !opts.unwrap {
            blank_rows += 1;
        }
        if !row.wrap_continuation() || !opts.unwrap {
            blank_cells = 0;
        }

        let row_has_hyperlink = row.hyperlink();
        let row_has_grapheme = row.grapheme();
        let mut last_sid = 0u16;
        let mut last_resolved_style = Style::default();

        for (cell_i, &cell) in slice.iter().enumerate() {
            if cell.0 == 0 {
                blank_cells += 1;
                continue;
            }
            let x = row_start_x + cell_i as u16;

            match cell.wide() {
                CellWide::Narrow | CellWide::Wide => {}
                CellWide::SpacerHead | CellWide::SpacerTail => continue,
            }

            let cell_style = if is_styled {
                let tag = cell.content_tag();
                if tag <= 1 {
                    let sid = cell.style_id();
                    if sid != last_sid {
                        last_sid = sid;
                        last_resolved_style = if sid != 0 {
                            page.style(sid)
                        } else {
                            Style::default()
                        };
                    }
                    last_resolved_style
                } else {
                    resolve_cell_style(page, cell)
                }
            } else {
                Style::default()
            };
            let is_blank = if is_styled {
                !cell.has_text() && cell.wide() == CellWide::Narrow && cell_style.is_default()
            } else {
                !cell.has_text() || (cell.cp() == b' ' as u32 && opts.trim)
            };

            if is_blank {
                blank_cells += 1;
                continue;
            }

            // Flush accumulated blanks before emitting this non-blank cell.
            if opts.emit == Format::Vt && blank_cells > 0 {
                if blank_cells <= cell_i {
                    out.extend_from_slice(b"\x1b[");
                    push_usize_dec(out, blank_cells);
                    out.push(b'C');
                    blank_cells = 0;
                } else if !cur_style.is_default() {
                    format_style_close(opts.emit, out);
                    cur_style = Style::default();
                }
            }
            if blank_cells > 0 {
                if opts.emit == Format::Vt && cur_hyperlink.is_some() {
                    format_hyperlink_close(opts.emit, out);
                    cur_hyperlink = None;
                }
                out.resize(out.len() + blank_cells, b' ');
                blank_cells = 0;
            }

            // Style transitions.
            if is_styled && cell_style != cur_style {
                if !cur_style.is_default() {
                    match opts.emit {
                        Format::Html => format_style_close(opts.emit, out),
                        Format::Vt => {
                            if cell_style.is_default() {
                                format_style_close(opts.emit, out);
                            }
                        }
                        Format::Plain => {}
                    }
                }
                cur_style = cell_style;
                if !cur_style.is_default() {
                    format_style_open(opts.emit, &cur_style, opts.palette, out);
                }
            }

            // Hyperlink transitions.
            if is_styled && (row_has_hyperlink || cur_hyperlink.is_some()) {
                let cell_link = if row_has_hyperlink && cell.has_hyperlink() {
                    page.cell_hyperlink(x, ly)
                } else {
                    None
                };
                let same = match (&cur_hyperlink, cell_link) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                };
                if !same {
                    if cur_hyperlink.is_some() {
                        format_hyperlink_close(opts.emit, out);
                    }
                    if let Some(link) = cell_link {
                        format_hyperlink_open(opts.emit, link, out);
                        cur_hyperlink = Some(link.clone());
                    } else {
                        cur_hyperlink = None;
                    }
                }
            }

            // Emit cell character(s).
            if !cell.has_text() {
                out.push(b' ');
            } else {
                encode_codepoint(opts.emit, cell.cp(), out);
                if row_has_grapheme
                    && cell.has_grapheme()
                    && let Some(suffix) = page.cell_graphemes(x, ly)
                {
                    for &cp in suffix {
                        encode_codepoint(opts.emit, cp, out);
                    }
                }
            }
        }
        blank_cells += trailing_empty;
    }

    // Emit trailing newlines for VT when trim == false.
    if opts.emit == Format::Vt && !opts.trim && blank_rows > 1 {
        if !cur_style.is_default() {
            format_style_close(opts.emit, out);
            cur_style = Style::default();
        }
        if cur_hyperlink.is_some() {
            format_hyperlink_close(opts.emit, out);
            cur_hyperlink = None;
        }
        for _ in 0..(blank_rows - 1) {
            out.extend_from_slice(b"\r\n");
        }
    }

    // Close any open hyperlink/style/HTML container.
    if cur_hyperlink.is_some() {
        format_hyperlink_close(opts.emit, out);
    }
    if !cur_style.is_default() {
        format_style_close(opts.emit, out);
    }
    if opts.emit == Format::Html {
        out.extend_from_slice(b"</div>");
    }
}

#[inline]
fn resolve_cell_style(page: &Page, cell: PackedCell) -> Style {
    match cell.content_tag() {
        0 | 1 => {
            let sid = cell.style_id();
            if sid == 0 {
                Style::default()
            } else {
                page.style(sid)
            }
        }
        2 => Style {
            bg: StyleColor::Palette(cell.bg_palette_index()),
            ..Style::default()
        },
        3 => {
            let (r, g, b) = cell.bg_rgb_components();
            Style {
                bg: StyleColor::Rgb(r, g, b),
                ..Style::default()
            }
        }
        _ => Style::default(),
    }
}

#[inline]
fn push_u8_dec(out: &mut Vec<u8>, n: u8) {
    if n >= 100 {
        out.push(b'0' + n / 100);
        out.push(b'0' + (n / 10) % 10);
        out.push(b'0' + n % 10);
    } else if n >= 10 {
        out.push(b'0' + n / 10);
        out.push(b'0' + n % 10);
    } else {
        out.push(b'0' + n);
    }
}

#[inline]
fn push_usize_dec(out: &mut Vec<u8>, mut n: usize) {
    let mut buf = [0u8; 20];
    let mut len = 0usize;
    loop {
        buf[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &b in buf[..len].iter().rev() {
        out.push(b);
    }
}

#[inline]
fn encode_codepoint(emit: Format, cp: u32, out: &mut Vec<u8>) {
    match emit {
        Format::Plain | Format::Vt => {
            if cp < 0x80 {
                out.push(cp as u8);
            } else {
                let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        }
        Format::Html => match cp {
            0x3C => out.extend_from_slice(b"&lt;"),
            0x3E => out.extend_from_slice(b"&gt;"),
            0x26 => out.extend_from_slice(b"&amp;"),
            0x22 => out.extend_from_slice(b"&quot;"),
            0x27 => out.extend_from_slice(b"&#39;"),
            0..=0x7F => out.push(cp as u8),
            _ => {
                let mut tmp = String::new();
                let _ = write!(tmp, "&#{cp};");
                out.extend_from_slice(tmp.as_bytes());
            }
        },
    }
}

fn format_style_open(emit: Format, style: &Style, palette: Option<&Palette>, out: &mut Vec<u8>) {
    match emit {
        Format::Plain => {}
        Format::Vt => format_style_vt(style, palette, out),
        Format::Html => {
            out.extend_from_slice(b"<div style=\"display: inline;");
            format_style_html(style, palette, out);
            out.extend_from_slice(b"\">");
        }
    }
}

fn format_style_close(emit: Format, out: &mut Vec<u8>) {
    match emit {
        Format::Plain => {}
        Format::Vt => out.extend_from_slice(b"\x1b[0m"),
        Format::Html => out.extend_from_slice(b"</div>"),
    }
}

fn format_style_vt(style: &Style, palette: Option<&Palette>, out: &mut Vec<u8>) {
    out.extend_from_slice(b"\x1b[0m");
    let f = style.flags;
    if (f & style_flags::BOLD) != 0 {
        out.extend_from_slice(b"\x1b[1m");
    }
    if (f & style_flags::FAINT) != 0 {
        out.extend_from_slice(b"\x1b[2m");
    }
    if (f & style_flags::ITALIC) != 0 {
        out.extend_from_slice(b"\x1b[3m");
    }
    if (f & style_flags::BLINK) != 0 {
        out.extend_from_slice(b"\x1b[5m");
    }
    if (f & style_flags::INVERSE) != 0 {
        out.extend_from_slice(b"\x1b[7m");
    }
    if (f & style_flags::INVISIBLE) != 0 {
        out.extend_from_slice(b"\x1b[8m");
    }
    if (f & style_flags::STRIKETHROUGH) != 0 {
        out.extend_from_slice(b"\x1b[9m");
    }
    if (f & style_flags::OVERLINE) != 0 {
        out.extend_from_slice(b"\x1b[53m");
    }
    match style.underline() {
        0 => {}
        1 => out.extend_from_slice(b"\x1b[4m"),
        2 => out.extend_from_slice(b"\x1b[4:2m"),
        3 => out.extend_from_slice(b"\x1b[4:3m"),
        4 => out.extend_from_slice(b"\x1b[4:4m"),
        5 => out.extend_from_slice(b"\x1b[4:5m"),
        _ => {}
    }
    append_vt_color(38, style.fg, palette, out);
    append_vt_color(48, style.bg, palette, out);
    append_vt_color(58, style.underline_color, palette, out);
}

#[inline]
fn append_vt_color(prefix: u8, color: StyleColor, palette: Option<&Palette>, out: &mut Vec<u8>) {
    match color {
        StyleColor::None => {}
        StyleColor::Palette(idx) => {
            out.extend_from_slice(b"\x1b[");
            push_u8_dec(out, prefix);
            if let Some(p) = palette {
                let rgb = p[usize::from(idx)];
                out.extend_from_slice(b";2;");
                push_u8_dec(out, rgb.r);
                out.push(b';');
                push_u8_dec(out, rgb.g);
                out.push(b';');
                push_u8_dec(out, rgb.b);
            } else {
                out.extend_from_slice(b";5;");
                push_u8_dec(out, idx);
            }
            out.push(b'm');
        }
        StyleColor::Rgb(r, g, b) => {
            out.extend_from_slice(b"\x1b[");
            push_u8_dec(out, prefix);
            out.extend_from_slice(b";2;");
            push_u8_dec(out, r);
            out.push(b';');
            push_u8_dec(out, g);
            out.push(b';');
            push_u8_dec(out, b);
            out.push(b'm');
        }
    }
}

fn format_style_html(style: &Style, palette: Option<&Palette>, out: &mut Vec<u8>) {
    append_html_color("color", style.fg, palette, out);
    append_html_color("background-color", style.bg, palette, out);
    append_html_color("text-decoration-color", style.underline_color, palette, out);

    let f = style.flags;
    let ul = style.underline();
    let has_line = ul != 0
        || (f & style_flags::STRIKETHROUGH) != 0
        || (f & style_flags::OVERLINE) != 0
        || (f & style_flags::BLINK) != 0;
    if has_line {
        out.extend_from_slice(b"text-decoration-line:");
        if ul != 0 {
            out.extend_from_slice(b" underline");
        }
        if (f & style_flags::STRIKETHROUGH) != 0 {
            out.extend_from_slice(b" line-through");
        }
        if (f & style_flags::OVERLINE) != 0 {
            out.extend_from_slice(b" overline");
        }
        if (f & style_flags::BLINK) != 0 {
            out.extend_from_slice(b" blink");
        }
        out.push(b';');
    }
    match ul {
        1 => out.extend_from_slice(b"text-decoration-style: solid;"),
        2 => out.extend_from_slice(b"text-decoration-style: double;"),
        3 => out.extend_from_slice(b"text-decoration-style: wavy;"),
        4 => out.extend_from_slice(b"text-decoration-style: dotted;"),
        5 => out.extend_from_slice(b"text-decoration-style: dashed;"),
        _ => {}
    }
    if (f & style_flags::BOLD) != 0 {
        out.extend_from_slice(b"font-weight: bold;");
    }
    if (f & style_flags::ITALIC) != 0 {
        out.extend_from_slice(b"font-style: italic;");
    }
    if (f & style_flags::FAINT) != 0 {
        out.extend_from_slice(b"opacity: 0.5;");
    }
    if (f & style_flags::INVISIBLE) != 0 {
        out.extend_from_slice(b"visibility: hidden;");
    }
    if (f & style_flags::INVERSE) != 0 {
        out.extend_from_slice(b"filter: invert(100%);");
    }
}

fn append_html_color(prop: &str, color: StyleColor, palette: Option<&Palette>, out: &mut Vec<u8>) {
    let mut tmp = String::new();
    match color {
        StyleColor::None => return,
        StyleColor::Palette(idx) => {
            if let Some(p) = palette {
                let rgb = p[usize::from(idx)];
                let _ = write!(tmp, "{prop}: rgb({}, {}, {});", rgb.r, rgb.g, rgb.b);
            } else {
                let _ = write!(tmp, "{prop}: var(--vt-palette-{idx});");
            }
        }
        StyleColor::Rgb(r, g, b) => {
            let _ = write!(tmp, "{prop}: rgb({r}, {g}, {b});");
        }
    }
    out.extend_from_slice(tmp.as_bytes());
}

fn format_hyperlink_open_vt(link: &HyperlinkEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(b"\x1b]8;");
    if let Some(id) = &link.id {
        out.extend_from_slice(b"id=");
        out.extend_from_slice(id);
    }
    out.push(b';');
    out.extend_from_slice(&link.uri);
    out.extend_from_slice(b"\x1b\\");
}

fn format_hyperlink_open(emit: Format, link: &HyperlinkEntry, out: &mut Vec<u8>) {
    match emit {
        Format::Plain => {}
        Format::Vt => format_hyperlink_open_vt(link, out),
        Format::Html => {
            if !html_href_allowed(&link.uri) {
                out.extend_from_slice(b"<a href=\"#\">");
                return;
            }
            out.extend_from_slice(b"<a href=\"");
            for &b in &link.uri {
                match b {
                    b'"' => out.extend_from_slice(b"&quot;"),
                    b'&' => out.extend_from_slice(b"&amp;"),
                    b'<' => out.extend_from_slice(b"&lt;"),
                    b'>' => out.extend_from_slice(b"&gt;"),
                    _ => out.push(b),
                }
            }
            out.extend_from_slice(b"\">");
        }
    }
}

fn format_hyperlink_close(emit: Format, out: &mut Vec<u8>) {
    match emit {
        Format::Plain => {}
        Format::Vt => out.extend_from_slice(b"\x1b]8;;\x1b\\"),
        Format::Html => out.extend_from_slice(b"</a>"),
    }
}

/// Allow safe URI schemes in HTML `href` attributes (matching Ghostty `htmlHrefAllowed`).
fn html_href_allowed(uri: &[u8]) -> bool {
    if uri.is_empty() {
        return false;
    }
    if uri[0] == b'/' || uri[0] == b'#' {
        return true;
    }
    let Some(colon) = uri.iter().position(|&b| b == b':') else {
        return true;
    };
    let scheme = &uri[..colon];
    scheme.eq_ignore_ascii_case(b"http")
        || scheme.eq_ignore_ascii_case(b"https")
        || scheme.eq_ignore_ascii_case(b"mailto")
        || scheme.eq_ignore_ascii_case(b"file")
        || scheme.eq_ignore_ascii_case(b"ftp")
        || scheme.eq_ignore_ascii_case(b"tel")
}
