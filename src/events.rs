//! Typed embedder events and bounded [`EventCollector`] sink.
//!
//! `libnd7term` never performs OS I/O or acts on policy-bearing escape sequences
//! (`AGENTS.md` §2). Embedders can either implement [`Effects`] directly for
//! zero-copy synchronous handling or use [`EventCollector`] / [`crate::Terminal::feed_events`]
//! to collect typed [`Event`] values from a VT byte slice.

use crate::action::ResizeWindow;
use crate::clipboard::{
    ClipboardLocation, ClipboardReadReply, ClipboardReadRequest, ClipboardWriteReply,
    ClipboardWriteRequest, OwnedClipboardContent,
};
use crate::grid::{
    ColorScheme, DeviceAttributes, Effects, MAX_REPLY_BUFFER_BYTES, ProgramStatusReport,
    SemanticPromptEvent,
};
use crate::osc::{ProgressState, Terminator as OscTerminator};
use crate::size_report::Size as SizeReportSize;

/// Hard cap on the number of events buffered by a single [`EventCollector`] before
/// additional non-PTY events are dropped (bounded memory, `AGENTS.md` §2).
pub const MAX_COLLECTED_EVENTS: usize = 4096;

/// A typed terminal event or policy request surfaced during VT processing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes to write back to the PTY in reply to a terminal query (DA, DSR, DECRQM, etc.).
    WritePty(Vec<u8>),
    /// Audible/visual bell (`BEL`, `0x07`).
    Bell,
    /// Window title changed via OSC 0 / OSC 2.
    TitleChanged(String),
    /// Working directory changed via OSC 7.
    PwdChanged(String),
    /// Full terminal reset (`RIS`, `ESC c`).
    Reset,
    /// Synchronized output (DEC mode 2026) hold state changed.
    RenderHold(bool),
    /// Window resize request (`CSI 8 ; rows ; cols t`).
    ResizeWindow(ResizeWindow),
    /// Desktop notification via OSC 9 or OSC 777.
    DesktopNotification { title: Vec<u8>, body: Vec<u8> },
    /// Progress report via OSC 9;4.
    ProgressReport {
        state: ProgressState,
        progress: Option<u8>,
    },
    /// Program status report via OSC 7501.
    ProgramStatus(ProgramStatusReport),
    /// Semantic prompt lifecycle mark via OSC 133.
    SemanticPrompt(SemanticPromptEvent),
    /// Clipboard write request (OSC 52, iTerm2 OSC 1337 Copy, Kitty OSC 5522).
    ClipboardWrite {
        location: ClipboardLocation,
        contents: Vec<OwnedClipboardContent>,
        name: Vec<u8>,
        granted: bool,
    },
    /// Clipboard read request (OSC 52 `?`, Kitty OSC 5522 `type=read`).
    /// Note: never answered automatically by the library (safe default).
    ClipboardRead {
        location: ClipboardLocation,
        mimes: Vec<Vec<u8>>,
        list: bool,
        name: Vec<u8>,
        granted: bool,
    },
    /// Unknown OSC payload captured when `unknown_max_bytes > 0`.
    UnknownOsc {
        content: Vec<u8>,
        truncated: bool,
        terminator: OscTerminator,
    },
    /// Unknown APC payload captured when `unknown_max_bytes > 0`.
    UnknownApc { content: Vec<u8>, truncated: bool },
}

/// Bounded [`Effects`] implementation that records typed [`Event`] values while
/// optionally answering static device/query metadata (DA, XTVERSION, size, color scheme).
///
/// Safe defaults (`AGENTS.md` §2):
/// - Clipboard reads are surfaced as [`Event::ClipboardRead`] and never answered automatically.
/// - Clipboard writes are surfaced as [`Event::ClipboardWrite`] and reply `Denied` unless
///   the embedder implements [`Effects`] directly with its own policy.
#[derive(Debug, Default, Clone)]
pub struct EventCollector {
    pub events: Vec<Event>,
    pub xtversion: Option<String>,
    pub device_attributes: Option<DeviceAttributes>,
    pub enquiry: Option<Vec<u8>>,
    pub color_scheme: Option<ColorScheme>,
    pub size: Option<SizeReportSize>,
    pub max_events: usize,
    pty_bytes_collected: usize,
}

impl EventCollector {
    /// Create a new collector with default bounds (`MAX_COLLECTED_EVENTS`).
    pub fn new() -> Self {
        Self {
            max_events: MAX_COLLECTED_EVENTS,
            ..Self::default()
        }
    }

    /// Take all collected events, resetting the internal buffer.
    pub fn take_events(&mut self) -> Vec<Event> {
        self.pty_bytes_collected = 0;
        core::mem::take(&mut self.events)
    }

    #[inline]
    fn push_event(&mut self, event: Event) {
        let cap = if self.max_events == 0 {
            MAX_COLLECTED_EVENTS
        } else {
            self.max_events
        };
        if self.events.len() < cap {
            self.events.push(event);
        }
    }
}

impl Effects for EventCollector {
    fn write_pty(&mut self, bytes: &[u8]) {
        let avail = MAX_REPLY_BUFFER_BYTES.saturating_sub(self.pty_bytes_collected);
        let n = bytes.len().min(avail);
        if n == 0 {
            return;
        }
        self.pty_bytes_collected += n;
        if let Some(Event::WritePty(prev)) = self.events.last_mut() {
            prev.extend_from_slice(&bytes[..n]);
        } else {
            self.push_event(Event::WritePty(bytes[..n].to_vec()));
        }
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
        self.push_event(Event::Bell);
    }

    fn size(&mut self) -> Option<SizeReportSize> {
        self.size
    }

    fn render_hold(&mut self, held: bool) {
        self.push_event(Event::RenderHold(held));
    }

    fn resize_window(&mut self, req: ResizeWindow) {
        self.push_event(Event::ResizeWindow(req));
    }

    fn title_changed(&mut self, title: &str) {
        self.push_event(Event::TitleChanged(title.to_owned()));
    }

    fn pwd_changed(&mut self, pwd: &str) {
        self.push_event(Event::PwdChanged(pwd.to_owned()));
    }

    fn reset(&mut self) {
        self.push_event(Event::Reset);
    }

    fn desktop_notification(&mut self, title: &[u8], body: &[u8]) {
        self.push_event(Event::DesktopNotification {
            title: title.to_vec(),
            body: body.to_vec(),
        });
    }

    fn progress_report(&mut self, state: ProgressState, progress: Option<u8>) {
        self.push_event(Event::ProgressReport { state, progress });
    }

    fn has_program_status(&self) -> bool {
        true
    }

    fn program_status(&mut self, report: &ProgramStatusReport) {
        self.push_event(Event::ProgramStatus(report.clone()));
    }

    fn semantic_prompt(&mut self, event: &SemanticPromptEvent) {
        self.push_event(Event::SemanticPrompt(event.clone()));
    }

    fn unknown_osc(&mut self, content: &[u8], truncated: bool, terminator: OscTerminator) {
        self.push_event(Event::UnknownOsc {
            content: content.to_vec(),
            truncated,
            terminator,
        });
    }

    fn unknown_apc(&mut self, content: &[u8], truncated: bool) {
        self.push_event(Event::UnknownApc {
            content: content.to_vec(),
            truncated,
        });
    }

    fn has_clipboard_read(&self) -> bool {
        false
    }

    fn has_clipboard_write(&self) -> bool {
        false
    }

    fn clipboard_write(&mut self, req: &ClipboardWriteRequest<'_>) -> Option<ClipboardWriteReply> {
        self.push_event(Event::ClipboardWrite {
            location: req.location,
            contents: req
                .contents
                .iter()
                .map(|c| OwnedClipboardContent {
                    mime: c.mime.to_vec(),
                    data: c.data.to_vec(),
                })
                .collect(),
            name: req.name.to_vec(),
            granted: req.granted,
        });
        Some(ClipboardWriteReply::Unsupported)
    }

    fn clipboard_read(&mut self, req: &ClipboardReadRequest<'_>) -> Option<ClipboardReadReply> {
        self.push_event(Event::ClipboardRead {
            location: req.location,
            mimes: req.mimes.iter().map(|m| m.to_vec()).collect(),
            list: req.list,
            name: req.name.to_vec(),
            granted: req.granted,
        });
        None
    }
}
