//! High-level VT action decoder layered on top of [`crate::stream::Stream`] and
//! [`crate::osc::OscParser`].
//!
//! Translated from Ghostty's `src/terminal/stream.zig` (along with supporting
//! definitions from `modes.zig`, `device_status.zig`, `xt_checksum.zig`,
//! `ansi.zig`, `csi.zig`, `device_attributes.zig`, `charsets.zig`, and
//! `kitty/key.zig`) at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::osc::{ColorRequest, OscCommand, OscParser, ProgressState, Terminator};
use crate::parser::{Csi, Dcs, Esc};
use crate::sgr::SgrParser;
use crate::stream::{BoundarySet, Handler, Stop, Stream};

/// Supported ANSI and DEC private terminal modes (matching Ghostty `modes.zig`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    // ANSI modes (no `?` intermediate)
    /// ANSI mode 2 (KAM).
    DisableKeyboard,
    /// ANSI mode 4 (IRM).
    Insert,
    /// ANSI mode 12 (SRM).
    SendReceiveMode,
    /// ANSI mode 20 (LNM).
    Linefeed,

    // DEC private modes (`?` intermediate)
    /// DEC mode 1 (DECCKM).
    CursorKeys,
    /// DEC mode 3 (DECCOLM).
    Column132,
    /// DEC mode 4 (DECSCLM).
    SlowScroll,
    /// DEC mode 5 (DECSCNM).
    ReverseColors,
    /// DEC mode 6 (DECOM).
    Origin,
    /// DEC mode 7 (DECAWM).
    Wraparound,
    /// DEC mode 8 (DECARM).
    Autorepeat,
    /// DEC mode 9.
    MouseEventX10,
    /// DEC mode 12.
    CursorBlinking,
    /// DEC mode 25 (DECTCEM).
    CursorVisible,
    /// DEC mode 40.
    EnableMode3,
    /// DEC mode 45.
    ReverseWrap,
    /// DEC mode 47.
    AltScreenLegacy,
    /// DEC mode 66 (DECNKM).
    KeypadKeys,
    /// DEC mode 67 (DECBKM).
    BackarrowKeyMode,
    /// DEC mode 69 (DECLRMM).
    EnableLeftAndRightMargin,
    /// DEC mode 1000.
    MouseEventNormal,
    /// DEC mode 1002.
    MouseEventButton,
    /// DEC mode 1003.
    MouseEventAny,
    /// DEC mode 1004.
    FocusEvent,
    /// DEC mode 1005.
    MouseFormatUtf8,
    /// DEC mode 1006.
    MouseFormatSgr,
    /// DEC mode 1007.
    MouseAlternateScroll,
    /// DEC mode 1015.
    MouseFormatUrxvt,
    /// DEC mode 1016.
    MouseFormatSgrPixels,
    /// DEC mode 1035.
    IgnoreKeypadWithNumlock,
    /// DEC mode 1036.
    AltEscPrefix,
    /// DEC mode 1039.
    AltSendsEscape,
    /// DEC mode 1045.
    ReverseWrapExtended,
    /// DEC mode 1047.
    AltScreen,
    /// DEC mode 1048.
    SaveCursor,
    /// DEC mode 1049.
    AltScreenSaveCursorClearEnter,
    /// DEC mode 2004.
    BracketedPaste,
    /// DEC mode 2026.
    SynchronizedOutput,
    /// DEC mode 2027.
    GraphemeCluster,
    /// DEC mode 2031.
    ReportColorScheme,
    /// DEC mode 2033.
    ReportVisibility,
    /// DEC mode 2048.
    InBandSizeReports,
    /// DEC mode 5522.
    KittyPasteEvents,
    /// DEC mode 9001.
    Win32Input,
}

impl Mode {
    /// Look up a supported mode from its numeric CSI parameter and namespace
    /// (`ansi = true` for `CSI Ps h/l`, `ansi = false` for `CSI ? Ps h/l`).
    pub const fn from_int(value: u16, ansi: bool) -> Option<Self> {
        // Match Ghostty `modes.zig::modeFromInt`: values > u15::MAX cannot be known modes.
        if value > 0x7FFF {
            return None;
        }
        if ansi {
            match value {
                2 => Some(Self::DisableKeyboard),
                4 => Some(Self::Insert),
                12 => Some(Self::SendReceiveMode),
                20 => Some(Self::Linefeed),
                _ => None,
            }
        } else {
            match value {
                1 => Some(Self::CursorKeys),
                3 => Some(Self::Column132),
                4 => Some(Self::SlowScroll),
                5 => Some(Self::ReverseColors),
                6 => Some(Self::Origin),
                7 => Some(Self::Wraparound),
                8 => Some(Self::Autorepeat),
                9 => Some(Self::MouseEventX10),
                12 => Some(Self::CursorBlinking),
                25 => Some(Self::CursorVisible),
                40 => Some(Self::EnableMode3),
                45 => Some(Self::ReverseWrap),
                47 => Some(Self::AltScreenLegacy),
                66 => Some(Self::KeypadKeys),
                67 => Some(Self::BackarrowKeyMode),
                69 => Some(Self::EnableLeftAndRightMargin),
                1000 => Some(Self::MouseEventNormal),
                1002 => Some(Self::MouseEventButton),
                1003 => Some(Self::MouseEventAny),
                1004 => Some(Self::FocusEvent),
                1005 => Some(Self::MouseFormatUtf8),
                1006 => Some(Self::MouseFormatSgr),
                1007 => Some(Self::MouseAlternateScroll),
                1015 => Some(Self::MouseFormatUrxvt),
                1016 => Some(Self::MouseFormatSgrPixels),
                1035 => Some(Self::IgnoreKeypadWithNumlock),
                1036 => Some(Self::AltEscPrefix),
                1039 => Some(Self::AltSendsEscape),
                1045 => Some(Self::ReverseWrapExtended),
                1047 => Some(Self::AltScreen),
                1048 => Some(Self::SaveCursor),
                1049 => Some(Self::AltScreenSaveCursorClearEnter),
                2004 => Some(Self::BracketedPaste),
                2026 => Some(Self::SynchronizedOutput),
                2027 => Some(Self::GraphemeCluster),
                2031 => Some(Self::ReportColorScheme),
                2033 => Some(Self::ReportVisibility),
                2048 => Some(Self::InBandSizeReports),
                5522 => Some(Self::KittyPasteEvents),
                9001 => Some(Self::Win32Input),
                _ => None,
            }
        }
    }

    /// Raw numeric mode value without the ANSI flag bit.
    pub const fn number(self) -> u16 {
        match self {
            Self::DisableKeyboard => 2,
            Self::Insert => 4,
            Self::SendReceiveMode => 12,
            Self::Linefeed => 20,
            Self::CursorKeys => 1,
            Self::Column132 => 3,
            Self::SlowScroll => 4,
            Self::ReverseColors => 5,
            Self::Origin => 6,
            Self::Wraparound => 7,
            Self::Autorepeat => 8,
            Self::MouseEventX10 => 9,
            Self::CursorBlinking => 12,
            Self::CursorVisible => 25,
            Self::EnableMode3 => 40,
            Self::ReverseWrap => 45,
            Self::AltScreenLegacy => 47,
            Self::KeypadKeys => 66,
            Self::BackarrowKeyMode => 67,
            Self::EnableLeftAndRightMargin => 69,
            Self::MouseEventNormal => 1000,
            Self::MouseEventButton => 1002,
            Self::MouseEventAny => 1003,
            Self::FocusEvent => 1004,
            Self::MouseFormatUtf8 => 1005,
            Self::MouseFormatSgr => 1006,
            Self::MouseAlternateScroll => 1007,
            Self::MouseFormatUrxvt => 1015,
            Self::MouseFormatSgrPixels => 1016,
            Self::IgnoreKeypadWithNumlock => 1035,
            Self::AltEscPrefix => 1036,
            Self::AltSendsEscape => 1039,
            Self::ReverseWrapExtended => 1045,
            Self::AltScreen => 1047,
            Self::SaveCursor => 1048,
            Self::AltScreenSaveCursorClearEnter => 1049,
            Self::BracketedPaste => 2004,
            Self::SynchronizedOutput => 2026,
            Self::GraphemeCluster => 2027,
            Self::ReportColorScheme => 2031,
            Self::ReportVisibility => 2033,
            Self::InBandSizeReports => 2048,
            Self::KittyPasteEvents => 5522,
            Self::Win32Input => 9001,
        }
    }

    /// True if this is an ANSI mode (no `?` prefix); false for a DEC private mode.
    pub const fn is_ansi(self) -> bool {
        matches!(
            self,
            Self::DisableKeyboard | Self::Insert | Self::SendReceiveMode | Self::Linefeed
        )
    }

    /// Packed 16-bit mode tag matching Ghostty's `ModeTag` (`bit 15 = ansi`).
    pub const fn tag(self) -> u16 {
        self.number() | ((self.is_ansi() as u16) << 15)
    }
}

/// Unrecognized mode identifier received in DECRQM (`CSI [?] Ps $ p`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawMode {
    pub mode: u16,
    pub ansi: bool,
}

/// Scrolling margin pair for DECSTBM (`CSI t ; b r`) or DECSLRM (`CSI l ; r s`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Margin {
    pub top_left: u16,
    pub bottom_right: u16,
}

/// Cursor style selected by DECSCUSR (`CSI Ps SP q`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStyle {
    Default,
    BlinkingBlock,
    SteadyBlock,
    BlinkingUnderline,
    SteadyUnderline,
    BlinkingBar,
    SteadyBar,
}

/// Erase display modes for ED / DECSED (`CSI [?] Ps J`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EraseDisplay {
    Below,
    Above,
    Complete,
    Scrollback,
    ScrollComplete,
}

/// Erase line modes for EL / DECSEL (`CSI [?] Ps K`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EraseLine {
    Right,
    Left,
    Complete,
    RightUnlessPendingWrap,
}

/// Protection mode selected by DECSCA (`CSI Ps " q`) or SPA/EPA (`ESC V`/`ESC W`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedMode {
    Off,
    Iso,
    Dec,
}

/// Key modifier reporting format selected by XTMODKEYS (`CSI > Pp ; Pv m` / `CSI > n`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifyKeyFormat {
    Legacy,
    CursorKeys,
    FunctionKeys,
    OtherKeysNone,
    OtherKeysNumericExcept,
    OtherKeysNumeric,
}

/// Device attributes request kind (`CSI [>| =] c` or `ESC Z`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAttributesReq {
    Primary,
    Secondary,
    Tertiary,
}

/// Device status request kind (`CSI [?] Ps [; Pid] n`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatusRequest {
    OperatingStatus,
    CursorPosition,
    CursorPositionExtended,
    PrinterStatus,
    UdkStatus,
    KeyboardStatus,
    LocatorStatus,
    LocatorType,
    MacroSpace,
    MemoryChecksum,
    DataIntegrity,
    MultipleSessions,
    ColorScheme,
    Visibility,
}

impl DeviceStatusRequest {
    /// Look up a supported device status request from `(value, question)`.
    pub const fn from_int(value: u16, question: bool) -> Option<Self> {
        match (value, question) {
            (5, false) => Some(Self::OperatingStatus),
            (6, false) => Some(Self::CursorPosition),
            (6, true) => Some(Self::CursorPositionExtended),
            (15, true) => Some(Self::PrinterStatus),
            (25, true) => Some(Self::UdkStatus),
            (26, true) => Some(Self::KeyboardStatus),
            (55, true) => Some(Self::LocatorStatus),
            (56, true) => Some(Self::LocatorType),
            (62, true) => Some(Self::MacroSpace),
            (63, true) => Some(Self::MemoryChecksum),
            (75, true) => Some(Self::DataIntegrity),
            (85, true) => Some(Self::MultipleSessions),
            (996, true) => Some(Self::ColorScheme),
            (998, true) => Some(Self::Visibility),
            _ => None,
        }
    }
}

/// Device status report request payload (`DSR` / `DECCKSR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    pub request: DeviceStatusRequest,
    /// Echoed identifier for DECCKSR (`MemoryChecksum`); zero for all other requests.
    pub id: u16,
}

/// DECRQCRA rectangular checksum request (`CSI Pi ; Pg ; Pt ; Pl ; Pb ; Pr * y`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XtChecksumRequest {
    pub id: u16,
    pub top: u16,
    pub left: u16,
    pub bottom: u16,
    pub right: u16,
}

/// XTCHECKSUM extension flags (`CSI Ps # y`), matching Ghostty `xt_checksum.Flags` (5 bits).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XtChecksumFlags {
    pub positive: bool,
    pub no_attributes: bool,
    pub no_trim: bool,
    pub undrawn: bool,
    pub full: bool,
}

impl XtChecksumFlags {
    /// Construct from the low 5 bits of `bits`.
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            positive: (bits & (1 << 0)) != 0,
            no_attributes: (bits & (1 << 1)) != 0,
            no_trim: (bits & (1 << 2)) != 0,
            undrawn: (bits & (1 << 3)) != 0,
            full: (bits & (1 << 4)) != 0,
        }
    }

    /// Return the packed 5-bit mask.
    pub const fn bits(self) -> u8 {
        (self.positive as u8)
            | ((self.no_attributes as u8) << 1)
            | ((self.no_trim as u8) << 2)
            | ((self.undrawn as u8) << 3)
            | ((self.full as u8) << 4)
    }
}

/// XTWINOPS report style (`CSI 14|16|18|19|21 t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeReportStyle {
    Csi14T,
    Csi16T,
    Csi18T,
    Csi19T,
    Csi21T,
}

/// XTWINOPS text-area resize request (`CSI 8 ; rows ; cols t`).
/// Zero indicates an omitted or zero parameter (keep current dimension).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResizeWindow {
    pub rows: u16,
    pub columns: u16,
}

/// Kitty keyboard protocol 5-bit flags (`CSI > flags u` / `CSI = flags ; mode u`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KittyKeyboardFlags {
    pub disambiguate: bool,
    pub report_events: bool,
    pub report_alternates: bool,
    pub report_all: bool,
    pub report_associated: bool,
}

impl KittyKeyboardFlags {
    /// Construct from a 5-bit mask (`0..=31`).
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            disambiguate: (bits & (1 << 0)) != 0,
            report_events: (bits & (1 << 1)) != 0,
            report_alternates: (bits & (1 << 2)) != 0,
            report_all: (bits & (1 << 3)) != 0,
            report_associated: (bits & (1 << 4)) != 0,
        }
    }

    /// Return the packed 5-bit mask.
    pub const fn bits(self) -> u8 {
        (self.disambiguate as u8)
            | ((self.report_events as u8) << 1)
            | ((self.report_alternates as u8) << 2)
            | ((self.report_all as u8) << 3)
            | ((self.report_associated as u8) << 4)
    }
}

/// Active status display target for DECSASD (`CSI Ps $ }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusDisplay {
    Main,
    StatusLine,
}

/// Character set designator slot (`G0..G3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharsetSlot {
    G0,
    G1,
    G2,
    G3,
}

/// Active character set bank (`GL` or `GR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveCharsetBank {
    Gl,
    Gr,
}

/// Designated character set (`ESC (|)|*|+ B|A|0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Ascii,
    British,
    DecSpecial,
}

/// Raw SGR sequence parameters (`CSI ... m`), iterable via [`SetAttributes::parser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetAttributes<'a> {
    pub params: &'a [u16],
    pub params_sep: u32,
}

impl<'a> SetAttributes<'a> {
    /// Construct a streaming [`SgrParser`] over this SGR sequence's parameters.
    #[inline]
    pub const fn parser(self) -> SgrParser<'a> {
        SgrParser::new(self.params, self.params_sep)
    }
}

/// High-level VT action emitted by [`ActionStream`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action<'a> {
    Print(char),
    PrintAscii(&'a [u8]),
    PrintUtf8(&'a str),
    PrintRepeat(usize),
    Bell,
    Backspace,
    HorizontalTab(u16),
    HorizontalTabBack(u16),
    Linefeed,
    CarriageReturn,
    Enquiry,
    InvokeCharset {
        bank: ActiveCharsetBank,
        charset: CharsetSlot,
        locking: bool,
    },
    CursorUp(u16),
    CursorDown(u16),
    CursorLeft(u16),
    CursorRight(u16),
    CursorCol(u16),
    CursorRow(u16),
    CursorColRelative(u16),
    CursorRowRelative(u16),
    CursorPos {
        row: u16,
        col: u16,
    },
    CursorStyle(CursorStyle),
    EraseDisplayBelow {
        protected: bool,
    },
    EraseDisplayAbove {
        protected: bool,
    },
    EraseDisplayComplete {
        protected: bool,
    },
    EraseDisplayScrollback {
        protected: bool,
    },
    EraseDisplayScrollComplete {
        protected: bool,
    },
    EraseLineRight {
        protected: bool,
    },
    EraseLineLeft {
        protected: bool,
    },
    EraseLineComplete {
        protected: bool,
    },
    EraseLineRightUnlessPendingWrap {
        protected: bool,
    },
    DeleteChars(usize),
    EraseChars(usize),
    InsertLines(usize),
    InsertBlanks(usize),
    DeleteLines(usize),
    ScrollUp(usize),
    ScrollDown(usize),
    TabClearCurrent,
    TabClearAll,
    TabSet,
    TabReset,
    Index,
    NextLine,
    ReverseIndex,
    FullReset,
    SoftReset,
    BackIndex,
    ForwardIndex,
    InsertColumns(usize),
    DeleteColumns(usize),
    SetMode(Mode),
    ResetMode(Mode),
    SaveMode(Mode),
    RestoreMode(Mode),
    RequestMode(Mode),
    RequestModeUnknown(RawMode),
    TopAndBottomMargin(Margin),
    LeftAndRightMargin(Margin),
    LeftAndRightMarginAmbiguous,
    SaveCursor,
    RestoreCursor,
    ModifyKeyFormat(ModifyKeyFormat),
    ModifyKeyQuery,
    MouseShiftCapture(bool),
    ProtectedModeOff,
    ProtectedModeIso,
    ProtectedModeDec,
    SizeReport(SizeReportStyle),
    ResizeWindow(ResizeWindow),
    TitlePush(u16),
    TitlePop(u16),
    XtVersion,
    DeviceAttributes(DeviceAttributesReq),
    DeviceStatus(DeviceStatus),
    KittyKeyboardQuery,
    KittyKeyboardPush(KittyKeyboardFlags),
    KittyKeyboardPop(u16),
    KittyKeyboardSet(KittyKeyboardFlags),
    KittyKeyboardSetOr(KittyKeyboardFlags),
    KittyKeyboardSetNot(KittyKeyboardFlags),
    DcsHook(Dcs<'a>),
    DcsPut(u8),
    DcsUnhook,
    ApcStart,
    ApcPut(u8),
    ApcEnd,
    ApcCancel,
    ActiveStatusDisplay(StatusDisplay),
    Decaln,
    ConfigureCharset {
        slot: CharsetSlot,
        charset: Charset,
    },
    SetAttributes(SetAttributes<'a>),
    RequestXtChecksum(XtChecksumRequest),
    XtChecksumExtension(XtChecksumFlags),
    WindowTitle(&'a str),
    ReportPwd(&'a [u8]),
    ShowDesktopNotification {
        title: &'a [u8],
        body: &'a [u8],
    },
    StartHyperlink {
        id: Option<&'a [u8]>,
        uri: &'a [u8],
    },
    EndHyperlink,
    ClipboardContents {
        kind: u8,
        data: &'a [u8],
        terminator: Terminator,
    },
    KittyClipboard {
        metadata: &'a [u8],
        payload: Option<&'a [u8]>,
        terminator: Terminator,
    },
    MouseShape(&'a [u8]),
    MouseShapeReset,
    ColorOperation {
        requests: &'a [ColorRequest],
        terminator: Terminator,
    },
    SemanticPrompt(&'a [u8]),
    ProgressReport {
        state: ProgressState,
        progress: Option<u8>,
    },
    ProgramStatus {
        payload: &'a [u8],
        terminator: Terminator,
    },
    OscUnknown {
        content: &'a [u8],
        truncated: bool,
        terminator: Terminator,
    },
}

/// Consumer of decoded VT [`Action`]s emitted by [`ActionStream`].
pub trait ActionHandler {
    /// Handle one decoded VT action. Borrowed slices are valid for the duration of the call.
    fn handle(&mut self, action: Action<'_>);

    /// Handle a single printable ASCII byte (`0x20..=0x7E`).
    #[inline]
    fn handle_ascii_byte(&mut self, byte: u8) {
        self.handle_ascii(&[byte]);
    }

    /// Handle a contiguous run of printable ASCII bytes (`0x20..=0x7E`).
    #[inline]
    fn handle_ascii(&mut self, bytes: &[u8]) {
        self.handle(Action::PrintAscii(bytes));
    }

    /// Consume a leading printable ASCII run of length `first_run` followed by `\r\n`
    /// (optionally batching subsequent `\r\n`-delimited ASCII lines), returning total bytes
    /// consumed (`0` falls back to `handle_ascii`).
    #[inline]
    fn handle_ascii_lines(&mut self, _bytes: &[u8], _first_run: usize) -> usize {
        0
    }

    /// Handle a C0/C1 execute control byte (`0x00..=0x1F` or 8-bit C1).
    #[inline]
    fn handle_execute(&mut self, byte: u8)
    where
        Self: Sized,
    {
        dispatch_execute(byte, self);
    }

    /// Handle a semicolon-only SGR sequence (`CSI Ps ; ... m`, `params_sep == 0`).
    #[inline]
    fn handle_sgr_semi(&mut self, params: &[u16]) {
        self.handle(Action::SetAttributes(SetAttributes {
            params,
            params_sep: 0,
        }));
    }

    /// Handle a two-parameter CUP sequence (`CSI row ; col H`, raw 1-based params where `0` means `1`).
    #[inline]
    fn handle_cup(&mut self, row: u16, col: u16) {
        self.handle(Action::CursorPos {
            row: row.max(1),
            col: col.max(1),
        });
    }

    /// Consume a leading run of valid non-control UTF-8 bytes in a single pass,
    /// returning bytes consumed (`0` falls back to byte-by-byte decoding).
    #[inline]
    fn handle_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        let mut run = 0usize;
        while run < bytes.len() && bytes[run] >= 0x20 && bytes[run] != 0x7F {
            run += 1;
        }
        let slice = &bytes[..run];
        match core::str::from_utf8(slice) {
            Ok(s) => {
                self.handle(Action::PrintUtf8(s));
                run
            }
            Err(err) => {
                let valid = err.valid_up_to();
                if valid > 0
                    && let Ok(s) = core::str::from_utf8(&slice[..valid])
                {
                    self.handle(Action::PrintUtf8(s));
                }
                valid
            }
        }
    }
}

/// High-level VT stream combining UTF-8 decoding, VT parsing, bounded OSC parsing,
/// and Ghostty-compatible CSI/ESC/C0/OSC action decoding.
#[derive(Default)]
pub struct ActionStream {
    stream: Stream,
    osc: OscParser,
}

impl ActionStream {
    /// Create a new stream in the ground state.
    pub fn new() -> Self {
        Self {
            stream: Stream::new(),
            osc: OscParser::new(),
        }
    }

    /// Configure the maximum number of raw bytes captured for unknown OSC sequences
    /// (`0` disables unknown OSC capture, matching Ghostty's default).
    pub fn set_osc_unknown_max_bytes(&mut self, max_bytes: usize) {
        self.osc.set_unknown_max_bytes(max_bytes);
    }

    /// Returns true if neither a VT sequence nor a multi-byte UTF-8 character is in flight.
    #[inline]
    pub fn is_ground(&self) -> bool {
        self.stream.is_ground()
    }

    /// Reset parser, UTF-8 decoder, and OSC parser back to ground.
    pub fn reset(&mut self) {
        self.stream.reset();
        self.osc.reset();
    }

    /// Feed a byte slice through the bulk path, dispatching decoded [`Action`]s to `handler`.
    pub fn feed(&mut self, input: &[u8], handler: &mut impl ActionHandler) {
        let mut adapter = ActionAdapter {
            osc: &mut self.osc,
            handler,
        };
        self.stream.feed(input, &mut adapter);
    }

    /// Feed a single byte through the scalar per-byte path, dispatching decoded [`Action`]s to `handler`.
    pub fn feed_byte(&mut self, byte: u8, handler: &mut impl ActionHandler) {
        let mut adapter = ActionAdapter {
            osc: &mut self.osc,
            handler,
        };
        self.stream.feed_byte(byte, &mut adapter);
    }

    /// Feed bytes until one of the requested `boundaries` is reached.
    pub fn feed_until(
        &mut self,
        input: &[u8],
        boundaries: BoundarySet,
        handler: &mut impl ActionHandler,
    ) -> Option<Stop> {
        let mut adapter = ActionAdapter {
            osc: &mut self.osc,
            handler,
        };
        self.stream.feed_until(input, boundaries, &mut adapter)
    }

    /// Enable or reconfigure continuation tracking (`0` disables tracking).
    pub fn enable_continuation(&mut self, max_bytes: usize) {
        self.stream.enable_continuation(max_bytes);
    }

    /// Return the configured continuation byte cap (`0` when disabled).
    #[inline]
    pub fn continuation_max_bytes(&self) -> usize {
        self.stream.continuation_max_bytes()
    }

    /// Return normalized continuation bytes, or `None` if disabled or broken.
    pub fn continuation_bytes(&self) -> Option<Vec<u8>> {
        self.stream.continuation_bytes()
    }
}

struct ActionAdapter<'a, H: ActionHandler> {
    osc: &'a mut OscParser,
    handler: &'a mut H,
}

impl<H: ActionHandler> Handler for ActionAdapter<'_, H> {
    #[inline]
    fn print(&mut self, ch: char) {
        self.handler.handle(Action::Print(ch));
    }

    #[inline(always)]
    fn print_ascii_byte(&mut self, byte: u8) {
        self.handler.handle_ascii_byte(byte);
    }

    #[inline(always)]
    fn print_ascii(&mut self, bytes: &[u8]) {
        self.handler.handle_ascii(bytes);
    }

    #[inline(always)]
    fn print_ascii_lines(&mut self, bytes: &[u8], first_run: usize) -> usize {
        self.handler.handle_ascii_lines(bytes, first_run)
    }

    #[inline]
    fn print_utf8(&mut self, s: &str) {
        self.handler.handle(Action::PrintUtf8(s));
    }

    #[inline(always)]
    fn print_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        self.handler.handle_utf8_bytes(bytes)
    }

    #[inline(always)]
    fn execute(&mut self, byte: u8) {
        self.handler.handle_execute(byte);
    }

    #[inline]
    fn csi_dispatch(&mut self, csi: Csi<'_>) {
        dispatch_csi(csi, self.handler);
    }

    #[inline(always)]
    fn csi_sgr_semi(&mut self, params: &[u16]) {
        self.handler.handle_sgr_semi(params);
    }

    #[inline(always)]
    fn csi_cup(&mut self, row: u16, col: u16) {
        self.handler.handle_cup(row, col);
    }

    #[inline]
    fn esc_dispatch(&mut self, esc: Esc<'_>) {
        dispatch_esc(esc, self.handler);
    }

    #[inline]
    fn osc_start(&mut self) {
        self.osc.reset();
    }

    #[inline]
    fn osc_put(&mut self, byte: u8) {
        self.osc.next(byte);
    }

    #[inline]
    fn osc_put_slice(&mut self, bytes: &[u8]) {
        self.osc.next_slice(bytes);
    }

    #[inline]
    fn osc_end(&mut self, terminator: u8) {
        if let Some(cmd) = self.osc.end(terminator) {
            dispatch_osc(cmd, self.handler);
        }
    }

    #[inline]
    fn dcs_hook(&mut self, dcs: Dcs<'_>) {
        self.handler.handle(Action::DcsHook(dcs));
    }

    #[inline]
    fn dcs_put(&mut self, byte: u8) {
        self.handler.handle(Action::DcsPut(byte));
    }

    #[inline]
    fn dcs_unhook(&mut self) {
        self.handler.handle(Action::DcsUnhook);
    }

    #[inline]
    fn apc_start(&mut self) {
        self.handler.handle(Action::ApcStart);
    }

    #[inline]
    fn apc_put(&mut self, byte: u8) {
        self.handler.handle(Action::ApcPut(byte));
    }

    #[inline]
    fn apc_end(&mut self) {
        self.handler.handle(Action::ApcEnd);
    }

    fn apc_cancel(&mut self) {
        self.handler.handle(Action::ApcCancel);
    }
}

#[inline]
fn single_param_or_one(params: &[u16]) -> Option<u16> {
    match params {
        [] => Some(1),
        [v] => Some(*v),
        _ => None,
    }
}

#[inline]
fn single_param_clamped_min_one(params: &[u16]) -> Option<usize> {
    match params {
        [] => Some(1),
        [v] => Some(usize::from((*v).max(1))),
        _ => None,
    }
}

#[inline(always)]
pub(crate) fn dispatch_execute(byte: u8, handler: &mut impl ActionHandler) {
    if byte > 0x7F {
        dispatch_esc(
            Esc {
                intermediates: &[],
                final_byte: byte - 0x40,
            },
            handler,
        );
        return;
    }

    match byte {
        // NUL, SOH, STX ignored (matching Ghostty).
        0x00..=0x02 => {}
        // ENQ
        0x05 => handler.handle(Action::Enquiry),
        // BEL
        0x07 => handler.handle(Action::Bell),
        // BS
        0x08 => handler.handle(Action::Backspace),
        // HT
        0x09 => handler.handle(Action::HorizontalTab(1)),
        // LF, VT, FF
        0x0A..=0x0C => handler.handle(Action::Linefeed),
        // CR
        0x0D => handler.handle(Action::CarriageReturn),
        // SO
        0x0E => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G1,
            locking: false,
        }),
        // SI
        0x0F => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G0,
            locking: false,
        }),
        _ => {}
    }
}

fn dispatch_csi(input: Csi<'_>, handler: &mut impl ActionHandler) {
    let inter = input.intermediates;
    let params = input.params;

    match input.final_byte {
        // CUU - Cursor Up
        b'A' | b'k' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorUp(v));
            }
        }

        // CUD - Cursor Down
        b'B' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorDown(v));
            }
        }

        // CUF - Cursor Right
        b'C' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorRight(v));
            }
        }

        // CUB - Cursor Left
        b'D' | b'j' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorLeft(v));
            }
        }

        // CNL - Cursor Next Line
        b'E' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorDown(v));
                handler.handle(Action::CarriageReturn);
            }
        }

        // CPL - Cursor Previous Line
        b'F' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorUp(v));
                handler.handle(Action::CarriageReturn);
            }
        }

        // HPA - Cursor Horizontal Position Absolute
        b'G' | b'`' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorCol(v));
            }
        }

        // CUP / HVP - Cursor Position
        b'H' | b'f' => {
            if inter.is_empty() {
                let pos = match params {
                    [] => Some((1, 1)),
                    [row] => Some((*row, 1)),
                    [row, col] => Some((*row, *col)),
                    _ => None,
                };
                if let Some((row, col)) = pos {
                    handler.handle(Action::CursorPos { row, col });
                }
            }
        }

        // CHT - Cursor Horizontal Tabulation
        b'I' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::HorizontalTab(v));
            }
        }

        // ED / DECSED - Erase Display
        b'J' => {
            let protected = match inter {
                [] => false,
                [b'?'] => true,
                _ => return,
            };
            let action = match params {
                [] | [0] => Action::EraseDisplayBelow { protected },
                [1] => Action::EraseDisplayAbove { protected },
                [2] => Action::EraseDisplayComplete { protected },
                [3] => Action::EraseDisplayScrollback { protected },
                [22] => Action::EraseDisplayScrollComplete { protected },
                _ => return,
            };
            handler.handle(action);
        }

        // EL / DECSEL - Erase Line
        b'K' => {
            let protected = match inter {
                [] => false,
                [b'?'] => true,
                _ => return,
            };
            let action = match params {
                [] | [0] => Action::EraseLineRight { protected },
                [1] => Action::EraseLineLeft { protected },
                [2] => Action::EraseLineComplete { protected },
                _ => return,
            };
            handler.handle(action);
        }

        // IL - Insert Lines
        b'L' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::InsertLines(usize::from(v)));
            }
        }

        // DL - Delete Lines
        b'M' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::DeleteLines(usize::from(v)));
            }
        }

        // DCH - Delete Character
        b'P' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::DeleteChars(usize::from(v)));
            }
        }

        // SU - Scroll Up
        b'S' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::ScrollUp(usize::from(v)));
            }
        }

        // SD - Scroll Down
        b'T' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::ScrollDown(usize::from(v)));
            }
        }

        // CTC / DECST8C - Cursor Tabulation Control
        b'W' => match inter {
            [] => match params {
                [] | [0] => handler.handle(Action::TabSet),
                [2] => handler.handle(Action::TabClearCurrent),
                [5] => handler.handle(Action::TabClearAll),
                _ => {}
            },
            [b'?'] if params == [5] => handler.handle(Action::TabReset),
            _ => {}
        },

        // ECH - Erase Characters
        b'X' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::EraseChars(usize::from(v)));
            }
        }

        // CBT - Cursor Horizontal Tabulation Back
        b'Z' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::HorizontalTabBack(v));
            }
        }

        // HPR - Cursor Horizontal Position Relative
        b'a' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorColRelative(v));
            }
        }

        // REP - Repeat Previous Character
        b'b' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::PrintRepeat(usize::from(v)));
            }
        }

        // DA1 / DA2 / DA3 - Device Attributes
        b'c' => {
            let req = match inter {
                [] => DeviceAttributesReq::Primary,
                [b'>'] => DeviceAttributesReq::Secondary,
                [b'='] => DeviceAttributesReq::Tertiary,
                _ => return,
            };
            handler.handle(Action::DeviceAttributes(req));
        }

        // VPA - Cursor Vertical Position Absolute
        b'd' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorRow(v));
            }
        }

        // VPR - Cursor Vertical Position Relative
        b'e' => {
            if inter.is_empty()
                && let Some(v) = single_param_or_one(params)
            {
                handler.handle(Action::CursorRowRelative(v));
            }
        }

        // TBC - Tab Clear
        b'g' => {
            if inter.is_empty() {
                match params {
                    [] | [0] => handler.handle(Action::TabClearCurrent),
                    [3] => handler.handle(Action::TabClearAll),
                    _ => {}
                }
            }
        }

        // SM / DECSET - Set Mode
        b'h' => {
            let ansi = match inter {
                [] => true,
                [b'?'] => false,
                _ => return,
            };
            for &mode_int in params {
                if let Some(mode) = Mode::from_int(mode_int, ansi) {
                    handler.handle(Action::SetMode(mode));
                }
            }
        }

        // RM / DECRST - Reset Mode
        b'l' => {
            let ansi = match inter {
                [] => true,
                [b'?'] => false,
                _ => return,
            };
            for &mode_int in params {
                if let Some(mode) = Mode::from_int(mode_int, ansi) {
                    handler.handle(Action::ResetMode(mode));
                }
            }
        }

        // SGR / XTMODKEYS / XTQMODKEYS
        b'm' => match inter {
            [] => handler.handle(Action::SetAttributes(SetAttributes {
                params,
                params_sep: input.params_sep,
            })),
            [b'>'] => {
                if params.is_empty() {
                    handler.handle(Action::ModifyKeyFormat(ModifyKeyFormat::Legacy));
                    return;
                }
                if params.len() > 2 {
                    return;
                }
                let mut format = match params[0] {
                    0 => ModifyKeyFormat::Legacy,
                    1 => ModifyKeyFormat::CursorKeys,
                    2 => ModifyKeyFormat::FunctionKeys,
                    4 => ModifyKeyFormat::OtherKeysNone,
                    _ => return,
                };
                if params.len() == 2 && format == ModifyKeyFormat::OtherKeysNone && params[1] == 2 {
                    format = ModifyKeyFormat::OtherKeysNumeric;
                }
                handler.handle(Action::ModifyKeyFormat(format));
            }
            [b'?'] if params == [4] => handler.handle(Action::ModifyKeyQuery),
            _ => {}
        },

        // DSR / DECCKSR / XTMODKEYS disable
        b'n' => match inter {
            [] | [b'?'] => {
                if params.is_empty() || params.len() > 2 {
                    return;
                }
                let question = !inter.is_empty();
                let Some(req) = DeviceStatusRequest::from_int(params[0], question) else {
                    return;
                };
                if params.len() == 2 && req != DeviceStatusRequest::MemoryChecksum {
                    return;
                }
                let id = if params.len() == 2 { params[1] } else { 0 };
                handler.handle(Action::DeviceStatus(DeviceStatus { request: req, id }));
            }
            [b'>'] => {
                handler.handle(Action::ModifyKeyFormat(
                    ModifyKeyFormat::OtherKeysNumericExcept,
                ));
            }
            _ => {}
        },

        // DECSTR / DECRQM
        b'p' => match inter {
            [b'!'] => {
                if params.is_empty() {
                    handler.handle(Action::SoftReset);
                }
            }
            [b'$'] => dispatch_decrqm(params, true, handler),
            [b'?', b'$'] => dispatch_decrqm(params, false, handler),
            _ => {}
        },

        // DECSCUSR / DECSCA / XTVERSION
        b'q' => match inter {
            [b' '] => {
                let style = match params {
                    [] | [0] => CursorStyle::Default,
                    [1] => CursorStyle::BlinkingBlock,
                    [2] => CursorStyle::SteadyBlock,
                    [3] => CursorStyle::BlinkingUnderline,
                    [4] => CursorStyle::SteadyUnderline,
                    [5] => CursorStyle::BlinkingBar,
                    [6] => CursorStyle::SteadyBar,
                    _ => return,
                };
                handler.handle(Action::CursorStyle(style));
            }
            [b'"'] => match params {
                [] | [0] | [2] => handler.handle(Action::ProtectedModeOff),
                [1] => handler.handle(Action::ProtectedModeDec),
                _ => {}
            },
            [b'>'] => handler.handle(Action::XtVersion),
            _ => {}
        },

        // DECSTBM / XTRESTORE
        b'r' => match inter {
            [] => {
                let margin = match params {
                    [] => Margin {
                        top_left: 0,
                        bottom_right: 0,
                    },
                    [top] => Margin {
                        top_left: *top,
                        bottom_right: 0,
                    },
                    [top, bottom] => Margin {
                        top_left: *top,
                        bottom_right: *bottom,
                    },
                    _ => return,
                };
                handler.handle(Action::TopAndBottomMargin(margin));
            }
            [b'?'] => {
                for &mode_int in params {
                    if let Some(mode) = Mode::from_int(mode_int, false) {
                        handler.handle(Action::RestoreMode(mode));
                    }
                }
            }
            _ => {}
        },

        // DECSLRM / SCOSC / XTSAVE / XTSHIFTESCAPE
        b's' => match inter {
            [] => match params {
                [] => handler.handle(Action::LeftAndRightMarginAmbiguous),
                [left] => handler.handle(Action::LeftAndRightMargin(Margin {
                    top_left: *left,
                    bottom_right: 0,
                })),
                [left, right] => handler.handle(Action::LeftAndRightMargin(Margin {
                    top_left: *left,
                    bottom_right: *right,
                })),
                _ => {}
            },
            [b'?'] => {
                for &mode_int in params {
                    if let Some(mode) = Mode::from_int(mode_int, false) {
                        handler.handle(Action::SaveMode(mode));
                    }
                }
            }
            [b'>'] => match params {
                [] | [0] => handler.handle(Action::MouseShiftCapture(false)),
                [1] => handler.handle(Action::MouseShiftCapture(true)),
                _ => {}
            },
            _ => {}
        },

        // XTWINOPS
        b't' => {
            if !inter.is_empty() || params.is_empty() {
                return;
            }
            match params[0] {
                8 if params.len() <= 3 => {
                    let rows = params.get(1).copied().unwrap_or(0);
                    let columns = params.get(2).copied().unwrap_or(0);
                    handler.handle(Action::ResizeWindow(ResizeWindow { rows, columns }));
                }
                14 if params.len() == 1 => {
                    handler.handle(Action::SizeReport(SizeReportStyle::Csi14T));
                }
                16 if params.len() == 1 => {
                    handler.handle(Action::SizeReport(SizeReportStyle::Csi16T));
                }
                18 if params.len() == 1 => {
                    handler.handle(Action::SizeReport(SizeReportStyle::Csi18T));
                }
                19 if params.len() == 1 => {
                    handler.handle(Action::SizeReport(SizeReportStyle::Csi19T));
                }
                21 if params.len() == 1 => {
                    handler.handle(Action::SizeReport(SizeReportStyle::Csi21T));
                }
                22 | 23
                    if (params.len() == 2 || params.len() == 3)
                        && (params[1] == 0 || params[1] == 2) =>
                {
                    let index = params.get(2).copied().unwrap_or(0);
                    if params[0] == 22 {
                        handler.handle(Action::TitlePush(index));
                    } else {
                        handler.handle(Action::TitlePop(index));
                    }
                }
                _ => {}
            }
        }

        // SCORC / Kitty keyboard protocol
        b'u' => match inter {
            [] => handler.handle(Action::RestoreCursor),
            [b'?'] => handler.handle(Action::KittyKeyboardQuery),
            [b'>'] => {
                let bits = if params.len() == 1 {
                    if params[0] <= 31 {
                        params[0] as u8
                    } else {
                        return;
                    }
                } else {
                    0
                };
                handler.handle(Action::KittyKeyboardPush(KittyKeyboardFlags::from_bits(
                    bits,
                )));
            }
            [b'<'] => {
                let n = if params.len() == 1 { params[0] } else { 1 };
                handler.handle(Action::KittyKeyboardPop(n));
            }
            [b'='] => {
                let bits = if !params.is_empty() {
                    if params[0] <= 31 {
                        params[0] as u8
                    } else {
                        return;
                    }
                } else {
                    0
                };
                let mode = if params.len() >= 2 { params[1] } else { 1 };
                let flags = KittyKeyboardFlags::from_bits(bits);
                match mode {
                    1 => handler.handle(Action::KittyKeyboardSet(flags)),
                    2 => handler.handle(Action::KittyKeyboardSetOr(flags)),
                    3 => handler.handle(Action::KittyKeyboardSetNot(flags)),
                    _ => {}
                }
            }
            _ => {}
        },

        // ICH - Insert Blanks (explicit 0 clamps to 1)
        b'@' => {
            if inter.is_empty()
                && let Some(n) = single_param_clamped_min_one(params)
            {
                handler.handle(Action::InsertBlanks(n));
            }
        }

        // DECRQCRA / XTCHECKSUM
        b'y' => match inter {
            [b'*'] => {
                if params.len() > 6 {
                    return;
                }
                let mut p = [0u16; 6];
                p[..params.len()].copy_from_slice(params);
                handler.handle(Action::RequestXtChecksum(XtChecksumRequest {
                    id: p[0],
                    top: p[2],
                    left: p[3],
                    bottom: p[4],
                    right: p[5],
                }));
            }
            [b'#'] => {
                if params.len() > 1 {
                    return;
                }
                let bits = params.first().copied().unwrap_or(0);
                handler.handle(Action::XtChecksumExtension(XtChecksumFlags::from_bits(
                    (bits & 0x1F) as u8,
                )));
            }
            _ => {}
        },

        // DECSASD / DECIC
        b'}' => match inter {
            [b'\''] => {
                if let Some(n) = single_param_clamped_min_one(params) {
                    handler.handle(Action::InsertColumns(n));
                }
            }
            [b'$'] => match params {
                [0] => handler.handle(Action::ActiveStatusDisplay(StatusDisplay::Main)),
                [1] => handler.handle(Action::ActiveStatusDisplay(StatusDisplay::StatusLine)),
                _ => {}
            },
            _ => {}
        },

        // DECDC - Delete Columns
        b'~' => {
            if inter == b"'"
                && let Some(n) = single_param_clamped_min_one(params)
            {
                handler.handle(Action::DeleteColumns(n));
            }
        }

        _ => {}
    }
}

fn dispatch_decrqm(params: &[u16], ansi: bool, handler: &mut impl ActionHandler) {
    if params.len() != 1 {
        return;
    }
    let raw = params[0];
    if let Some(mode) = Mode::from_int(raw, ansi) {
        handler.handle(Action::RequestMode(mode));
    } else {
        handler.handle(Action::RequestModeUnknown(RawMode { mode: raw, ansi }));
    }
}

fn dispatch_configure_charset(
    intermediates: &[u8],
    charset: Charset,
    handler: &mut impl ActionHandler,
) {
    let slot = match intermediates {
        [b'('] => CharsetSlot::G0,
        [b')'] => CharsetSlot::G1,
        [b'*'] => CharsetSlot::G2,
        [b'+'] => CharsetSlot::G3,
        _ => return,
    };
    handler.handle(Action::ConfigureCharset { slot, charset });
}

fn dispatch_esc(esc: Esc<'_>, handler: &mut impl ActionHandler) {
    let inter = esc.intermediates;

    match esc.final_byte {
        b'B' => dispatch_configure_charset(inter, Charset::Ascii, handler),
        b'A' => dispatch_configure_charset(inter, Charset::British, handler),
        b'0' => dispatch_configure_charset(inter, Charset::DecSpecial, handler),

        // DECSC - Save Cursor
        b'7' if inter.is_empty() => handler.handle(Action::SaveCursor),

        // DECRC / DECALN
        b'8' => match inter {
            [] => handler.handle(Action::RestoreCursor),
            [b'#'] => handler.handle(Action::Decaln),
            _ => {}
        },

        // DECBI - Back Index
        b'6' if inter.is_empty() => handler.handle(Action::BackIndex),

        // DECFI - Forward Index
        b'9' if inter.is_empty() => handler.handle(Action::ForwardIndex),

        // IND - Index
        b'D' if inter.is_empty() => handler.handle(Action::Index),

        // NEL - Next Line
        b'E' if inter.is_empty() => handler.handle(Action::NextLine),

        // HTS - Horizontal Tab Set
        b'H' if inter.is_empty() => handler.handle(Action::TabSet),

        // RI - Reverse Index
        b'M' if inter.is_empty() => handler.handle(Action::ReverseIndex),

        // SS2 - Single Shift 2
        b'N' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G2,
            locking: true,
        }),

        // SS3 - Single Shift 3
        b'O' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G3,
            locking: true,
        }),

        // SPA - Start of Guarded Area
        b'V' if inter.is_empty() => handler.handle(Action::ProtectedModeIso),

        // EPA - End of Guarded Area
        b'W' if inter.is_empty() => handler.handle(Action::ProtectedModeOff),

        // DECID
        b'Z' if inter.is_empty() => {
            handler.handle(Action::DeviceAttributes(DeviceAttributesReq::Primary));
        }

        // RIS - Full Reset
        b'c' if inter.is_empty() => handler.handle(Action::FullReset),

        // LS2
        b'n' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G2,
            locking: false,
        }),

        // LS3
        b'o' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gl,
            charset: CharsetSlot::G3,
            locking: false,
        }),

        // LS1R
        b'~' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gr,
            charset: CharsetSlot::G1,
            locking: false,
        }),

        // LS2R
        b'}' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gr,
            charset: CharsetSlot::G2,
            locking: false,
        }),

        // LS3R
        b'|' if inter.is_empty() => handler.handle(Action::InvokeCharset {
            bank: ActiveCharsetBank::Gr,
            charset: CharsetSlot::G3,
            locking: false,
        }),

        // DECKPAM - Application Keypad
        b'=' if inter.is_empty() => handler.handle(Action::SetMode(Mode::KeypadKeys)),

        // DECKPNM - Normal Keypad
        b'>' if inter.is_empty() => handler.handle(Action::ResetMode(Mode::KeypadKeys)),

        // ST (String Terminator) - no-op
        b'\\' => {}

        _ => {}
    }
}

fn dispatch_osc(cmd: &OscCommand, handler: &mut impl ActionHandler) {
    match cmd {
        OscCommand::ChangeWindowTitle(bytes) => {
            if let Ok(title) = core::str::from_utf8(bytes) {
                handler.handle(Action::WindowTitle(title));
            }
        }
        OscCommand::ChangeWindowIcon(_) => {
            // OSC 1 (change window icon) is ignored in Ghostty's stream dispatch.
        }
        OscCommand::ColorOperation {
            requests,
            terminator,
        } => {
            handler.handle(Action::ColorOperation {
                requests,
                terminator: *terminator,
            });
        }
        OscCommand::ReportPwd(url) => {
            handler.handle(Action::ReportPwd(url));
        }
        OscCommand::HyperlinkStart { id, uri } => {
            handler.handle(Action::StartHyperlink {
                id: id.as_deref(),
                uri,
            });
        }
        OscCommand::HyperlinkEnd => {
            handler.handle(Action::EndHyperlink);
        }
        OscCommand::MouseShape(shape) => {
            if shape.is_empty() {
                handler.handle(Action::MouseShapeReset);
            } else {
                handler.handle(Action::MouseShape(shape));
            }
        }
        OscCommand::ClipboardContents {
            kind,
            data,
            terminator,
        } => {
            handler.handle(Action::ClipboardContents {
                kind: *kind,
                data,
                terminator: *terminator,
            });
        }
        OscCommand::KittyClipboard {
            metadata,
            payload,
            terminator,
        } => {
            handler.handle(Action::KittyClipboard {
                metadata,
                payload: payload.as_deref(),
                terminator: *terminator,
            });
        }
        OscCommand::SemanticPrompt(payload) => {
            handler.handle(Action::SemanticPrompt(payload));
        }
        OscCommand::ShowDesktopNotification { title, body } => {
            handler.handle(Action::ShowDesktopNotification { title, body });
        }
        OscCommand::ProgressReport { state, progress } => {
            handler.handle(Action::ProgressReport {
                state: *state,
                progress: *progress,
            });
        }
        OscCommand::ProgramStatus {
            payload,
            terminator,
        } => {
            handler.handle(Action::ProgramStatus {
                payload,
                terminator: *terminator,
            });
        }
        OscCommand::Unknown {
            content,
            truncated,
            terminator,
        } => {
            handler.handle(Action::OscUnknown {
                content,
                truncated: *truncated,
                terminator: *terminator,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_from_int_round_trips_and_rejects_high_bit() {
        assert_eq!(Mode::from_int(4, true), Some(Mode::Insert));
        assert_eq!(Mode::from_int(4, false), Some(Mode::SlowScroll));
        assert_eq!(Mode::from_int(6, true), None);
        assert_eq!(Mode::from_int(6, false), Some(Mode::Origin));
        assert_eq!(Mode::from_int(4 | 0x8000, false), None);
        assert_eq!(Mode::from_int(u16::MAX, true), None);
    }

    #[test]
    fn xt_checksum_flags_truncates_to_5_bits() {
        assert_eq!(
            XtChecksumFlags::from_bits(5),
            XtChecksumFlags {
                positive: true,
                no_trim: true,
                ..Default::default()
            }
        );
        assert_eq!(
            XtChecksumFlags::from_bits(48 & 0x1F),
            XtChecksumFlags {
                full: true,
                ..Default::default()
            }
        );
    }
}
