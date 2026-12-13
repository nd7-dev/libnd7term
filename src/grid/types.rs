//! Terminal configuration, screen metadata, mouse/viewport/scroll types, and `InactiveScreen`.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::collections::{HashMap, VecDeque};

use crate::action::ProtectedMode;
use crate::charsets::CharsetState;
use crate::color::{DynamicPalette, DynamicRgb};
use crate::selection::TrackedSelection;

use super::page::{
    CELL_SEMANTIC_OUTPUT, DEFAULT_MAX_SCROLLBACK_PAGES, HyperlinkEntry, PAGE_ROWS, Page, Style,
};
use super::reflow::TrackedPinEntry;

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
pub(super) struct SavedCursor {
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) style: Style,
    pub(super) protected: bool,
    pub(super) pending_wrap: bool,
    pub(super) origin: bool,
    pub(super) charset: CharsetState,
}

/// Wrap-flag update policy for [`Terminal::erase_row_range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EraseWrapPolicy {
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
pub(super) enum ViewportState {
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
pub(super) enum DcsState {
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
    pub(super) flags: [u8; 8],
    pub(super) idx: u8,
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
pub(super) struct InactiveScreen {
    pub(super) pages: VecDeque<Box<Page>>,
    pub(super) total_rows: usize,
    pub(super) viewport: ViewportState,
    pub(super) cursor_x: u16,
    pub(super) cursor_y: u16,
    pub(super) pending_wrap: bool,
    pub(super) cursor_style: Style,
    pub(super) cursor_protected: bool,
    pub(super) cursor_semantic_content: u8,
    pub(super) cursor_semantic_clear_eol: bool,
    pub(super) semantic_prompt_seen: bool,
    pub(super) protected_mode: ProtectedMode,
    pub(super) charset: CharsetState,
    pub(super) saved_cursor: Option<SavedCursor>,
    pub(super) active_hyperlink: Option<HyperlinkEntry>,
    pub(super) kitty_keyboard: KittyKeyboardStack,
    pub(super) tracked_pins: HashMap<u64, TrackedPinEntry>,
    pub(super) selection: Option<TrackedSelection>,
    pub(super) dirty_rows: Vec<u64>,
}

impl InactiveScreen {
    pub(super) fn new_blank(cols: u16, rows: u16, serial: u64) -> Box<Self> {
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
