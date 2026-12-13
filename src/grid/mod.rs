//! Page-based terminal grid, SGR style interning, reflow, and terminal state machine.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! Uses safe Rust (`Box<Page>` + `Vec`/index storage) with Ghostty-exact 64-bit
//! `PackedCell` and `PackedRow` bit layouts so `nd7term-vt-abi` can expose
//! stable page pointers in `GhosttyGridRef.node`. See `THIRD_PARTY_NOTICES`.

mod dispatch;
mod edit;
mod effects;
mod page;
mod queries;
mod reflow;
mod semantic;
mod snapshot_io;
mod types;
mod viewport;

pub use effects::{
    ColorScheme, DeviceAttributes, Effects, MAX_REPLY_BUFFER_BYTES, ProgramStatusKind,
    ProgramStatusReport, ProgramStatusState, ReplyCollector, SemanticPromptEvent,
    SemanticPromptKind, SemanticPromptPromptKind,
};
pub use page::{
    CELL_SEMANTIC_INPUT, CELL_SEMANTIC_OUTPUT, CELL_SEMANTIC_PROMPT, CellWide,
    DEFAULT_CLIPBOARD_WRITE_MAX_BYTES, DEFAULT_MAX_SCROLLBACK_BYTES, DEFAULT_MAX_SCROLLBACK_PAGES,
    HyperlinkEntry, MAX_GRAPHEME_SUFFIX_LEN, MAX_HYPERLINK_URI_LEN, MAX_PAGE_HYPERLINKS,
    MAX_TERMINFO_NAME_BYTES, PAGE_ROWS, PackedCell, PackedRow, Page, ROW_SEMANTIC_NONE,
    ROW_SEMANTIC_PROMPT, ROW_SEMANTIC_PROMPT_CONTINUATION, Style, StyleColor, StyleSet,
    style_flags,
};
pub use reflow::{InvalidResize, TrackedPin};
pub(crate) use snapshot_io::{
    CellSnapshot, ReadySnapshot, RowSnapshot, SavedCursorSnapshot, ScreenReadySnapshot,
};
pub use types::{
    Config, KittyKeyboardStack, MouseEventMode, MouseFormat, MouseShape, ScreenId,
    ScreenMemoryUsage, ScrollViewport, Scrollbar, ScrollingRegion, SwitchScreenMode,
    TerminalColors, TerminalMemoryUsage,
};

use std::collections::{HashMap, HashSet, VecDeque};

use crate::action::{ActionStream, CursorStyle, Mode, ProtectedMode, XtChecksumFlags};
use crate::charsets::CharsetState;
use crate::clipboard::{
    KittyGrantDir, KittyGrants, KittyReadSuccess, KittyWriteState, encode_kitty_read_success,
};
use crate::color::{Palette, Rgb};
use crate::modes::{ModeReport, ModeState, ModeTag};
use crate::osc::{ColorRequest, ColorTarget, Terminator as OscTerminator};
use crate::selection::TrackedSelection;
use crate::size_report::{self, Size as SizeReportSize, Style as SizeReportStyle};
use crate::stream::{BoundarySet, Stop};
use crate::tabstops::{DEFAULT_INTERVAL as TABSTOP_INTERVAL, Tabstops};

use dispatch::EffectDispatch;
use reflow::{ResizeSpec, ScreenResizeTarget, TrackedPinEntry, resize_screen_pages};
use types::{DcsState, InactiveScreen, SavedCursor, ViewportState};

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
    cached_allowed_sb: usize,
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
    spare_page: Option<Box<Page>>,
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
    /// Boxed so `feed` swaps an 8-byte pointer instead of copying the 4 KiB `Parser::osc_buf`.
    stream: Option<Box<ActionStream>>,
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
        let cached_allowed_sb =
            Self::compute_allowed_sb(cols, rows, Some(DEFAULT_MAX_SCROLLBACK_BYTES), None);
        Self {
            cols,
            rows,
            width_px: 0,
            height_px: 0,
            max_scrollback_pages: config.max_scrollback_pages,
            scrollback_max_bytes: Some(DEFAULT_MAX_SCROLLBACK_BYTES),
            scrollback_max_lines: None,
            cached_allowed_sb,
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
            spare_page: None,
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
            stream: Some(Box::new(ActionStream::new())),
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
        self.recompute_allowed_sb();
        self.prune_primary_scrollback();
    }

    /// Set the primary screen's maximum scrollback line count (`None` = unlimited).
    pub fn set_scrollback_max_lines(&mut self, max_lines: Option<usize>) {
        self.scrollback_max_lines = max_lines;
        self.recompute_allowed_sb();
        self.prune_primary_scrollback();
    }

    fn compute_allowed_sb(
        cols: u16,
        rows: u16,
        max_bytes: Option<usize>,
        max_lines: Option<usize>,
    ) -> usize {
        let row_bytes = usize::from(cols).saturating_mul(8).saturating_add(8).max(1);
        let page_rows_cap = usize::from(PAGE_ROWS.max(rows));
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
        allowed_sb
    }

    #[inline]
    fn recompute_allowed_sb(&mut self) {
        self.cached_allowed_sb = Self::compute_allowed_sb(
            self.cols,
            self.rows,
            self.scrollback_max_bytes,
            self.scrollback_max_lines,
        );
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
    #[cold]
    fn prune_primary_scrollback(&mut self) {
        let rows = usize::from(self.rows);
        let max_bytes = self.scrollback_max_bytes;
        let max_lines = self.scrollback_max_lines;
        let max_pages = self.max_scrollback_pages;
        let allowed_sb = self.cached_allowed_sb;
        let allows_sb = self.primary_allows_scrollback();
        let spare_page = &mut self.spare_page;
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
                    if let Some(evicted) = pages.pop_front() {
                        *spare_page = Some(evicted);
                    }
                    *total_rows -= flen;
                    total_dropped += flen;
                    to_drop -= flen;
                } else if !row_level_trim {
                    // For non-zero byte caps, prune whole front pages (O(1), matching
                    // Ghostty `PageList.Limits.enforce`) instead of memmoving rows on every newline.
                    if page_count > 2 && total_rows.saturating_sub(flen) >= rows {
                        if let Some(evicted) = pages.pop_front() {
                            *spare_page = Some(evicted);
                        }
                        *total_rows -= flen;
                        total_dropped += flen;
                    }
                    break;
                } else {
                    front.drop_front_rows(to_drop);
                    *total_rows -= to_drop;
                    total_dropped += to_drop;
                    let empty = front.rows_len() == 0;
                    if empty
                        && page_count > 1
                        && let Some(evicted) = pages.pop_front()
                    {
                        *spare_page = Some(evicted);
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
                if let Some(evicted) = pages.pop_front() {
                    *spare_page = Some(evicted);
                }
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
            &KittyReadSuccess {
                primary,
                id: b"",
                pw: Some(otp),
                list: true,
                available: &avail_owned,
                contents: &[],
                terminator: OscTerminator::St,
            },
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
        if let Some(stream) = self.stream.as_deref_mut() {
            stream.set_osc_unknown_max_bytes(max_bytes);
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
        let active_is_primary = self.active_screen == ScreenId::Primary;

        let make_spec = |is_primary: bool| ResizeSpec {
            old_cols,
            old_rows,
            new_cols,
            new_rows,
            reflow: is_primary && primary_reflow,
            no_scrollback: !is_primary || primary_no_sb,
            pull_scrollback: pull_sb,
        };

        // Resize active screen.
        resize_screen_pages(
            ScreenResizeTarget {
                pages: &mut self.pages,
                total_rows: &mut self.total_rows,
                cursor_x: &mut self.cursor_x,
                cursor_y: &mut self.cursor_y,
                pending_wrap: &mut self.pending_wrap,
                saved_cursor: &mut self.saved_cursor,
                tracked_pins: &mut self.tracked_pins,
                next_page_serial: &mut self.next_page_serial,
            },
            make_spec(active_is_primary),
        );

        // Resize inactive screen if allocated.
        if let Some(other) = self.inactive_screen.as_deref_mut() {
            resize_screen_pages(
                ScreenResizeTarget {
                    pages: &mut other.pages,
                    total_rows: &mut other.total_rows,
                    cursor_x: &mut other.cursor_x,
                    cursor_y: &mut other.cursor_y,
                    pending_wrap: &mut other.pending_wrap,
                    saved_cursor: &mut other.saved_cursor,
                    tracked_pins: &mut other.tracked_pins,
                    next_page_serial: &mut self.next_page_serial,
                },
                make_spec(!active_is_primary),
            );
            let dirty_words = usize::from(new_rows).div_ceil(64);
            other.dirty_rows = vec![0; dirty_words];
        }

        self.cols = new_cols;
        self.rows = new_rows;
        self.spare_page = None;
        self.recompute_allowed_sb();
        self.scrolling_region = ScrollingRegion::full(new_cols, new_rows);
        if new_cols != old_cols {
            self.tabstops = Tabstops::new(usize::from(new_cols), TABSTOP_INTERVAL);
        }
        let dirty_words = usize::from(new_rows).div_ceil(64);
        self.dirty_rows = vec![0; dirty_words];
        self.mark_all_active_dirty();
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
        self.stream.as_deref().is_none_or(ActionStream::is_ground)
    }

    /// Take and clear the active-row dirty bitset.
    pub fn take_dirty(&mut self) -> Vec<u64> {
        let out = self.dirty_rows.clone();
        self.dirty_rows.fill(0);
        out
    }

    /// Return whether any active row has been marked dirty since the last clear.
    #[inline]
    pub fn has_dirty_active(&self) -> bool {
        self.dirty_rows.iter().any(|&w| w != 0)
    }

    /// Clear the active-row dirty bitset in place without allocating.
    #[inline]
    pub fn clear_dirty_active(&mut self) {
        self.dirty_rows.fill(0);
    }

    /// Borrow the active-row dirty bitset words (bit `y % 64` of word `y / 64`).
    #[inline]
    pub fn dirty_active_words(&self) -> &[u64] {
        &self.dirty_rows
    }

    #[inline]
    fn mark_active_dirty(&mut self, y: u16) {
        let yi = usize::from(y);
        if yi < usize::from(self.rows) {
            self.dirty_rows[yi / 64] |= 1u64 << (yi % 64);
        }
    }

    #[inline(always)]
    pub(super) fn mark_all_active_dirty(&mut self) {
        let rows = usize::from(self.rows);
        if rows < 64 {
            self.dirty_rows[0] = (1u64 << rows) - 1;
            return;
        }
        let full_words = rows / 64;
        for w in &mut self.dirty_rows[..full_words] {
            *w = u64::MAX;
        }
        let rem = rows % 64;
        if rem > 0 {
            self.dirty_rows[full_words] = (1u64 << rem) - 1;
        }
    }

    #[inline]
    fn take_stream(&mut self) -> Box<ActionStream> {
        self.stream
            .take()
            .unwrap_or_else(|| Box::new(ActionStream::new()))
    }

    /// Feed raw VT bytes into the terminal.
    pub fn feed(&mut self, bytes: &[u8]) {
        // Temporarily swap out the boxed stream pointer (8 bytes, zero allocation).
        let mut stream = self.take_stream();
        stream.feed(bytes, self);
        self.stream = Some(stream);
    }

    /// Feed raw VT bytes into the terminal while routing queries and notifications to `effects`.
    pub fn feed_with_effects(&mut self, bytes: &[u8], effects: &mut dyn Effects) {
        let mut stream = self.take_stream();
        let mut dispatch = EffectDispatch {
            term: self,
            effects,
        };
        stream.feed(bytes, &mut dispatch);
        self.stream = Some(stream);
    }

    /// Feed raw VT bytes until one of the requested `boundaries` is reached.
    pub fn feed_until(&mut self, bytes: &[u8], boundaries: BoundarySet) -> Option<Stop> {
        let mut stream = self.take_stream();
        let stop = stream.feed_until(bytes, boundaries, self);
        self.stream = Some(stream);
        stop
    }

    /// Feed raw VT bytes with `effects` until one of the requested `boundaries` is reached.
    pub fn feed_until_with_effects(
        &mut self,
        bytes: &[u8],
        boundaries: BoundarySet,
        effects: &mut dyn Effects,
    ) -> Option<Stop> {
        let mut stream = self.take_stream();
        let mut dispatch = EffectDispatch {
            term: self,
            effects,
        };
        let stop = stream.feed_until(bytes, boundaries, &mut dispatch);
        self.stream = Some(stream);
        stop
    }

    /// Configure the terminal stream's continuation byte cap (`0` disables tracking).
    /// Setting a new cap starts fresh tracking from the next feed.
    pub fn set_continuation_max_bytes(&mut self, max_bytes: usize) {
        if let Some(stream) = self.stream.as_deref_mut() {
            stream.enable_continuation(max_bytes);
        }
    }

    /// Return the configured continuation byte cap (`0` when disabled).
    #[inline]
    pub fn continuation_max_bytes(&self) -> usize {
        self.stream
            .as_deref()
            .map_or(0, ActionStream::continuation_max_bytes)
    }

    /// Return normalized continuation bytes, or `None` if tracking is disabled or broken.
    pub fn continuation_bytes(&self) -> Option<Vec<u8>> {
        self.stream
            .as_deref()
            .and_then(ActionStream::continuation_bytes)
    }

    #[inline]
    pub(super) fn screen_generation(&self, screen: ScreenId) -> u64 {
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
