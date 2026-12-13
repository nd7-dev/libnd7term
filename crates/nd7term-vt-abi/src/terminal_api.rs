//! Terminal, grid-ref, and Unicode width C ABI implementations backed by `nd7term`.
//!
//! Translated from Ghostty's `src/terminal/c/{terminal,grid_ref,unicode}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use nd7term::action::{CursorStyle, Mode, ResizeWindow};
use nd7term::clipboard::{
    ClipboardLocation, ClipboardReadReply, ClipboardReadRequest, ClipboardWriteReply,
    ClipboardWriteRequest, OwnedClipboardContent,
};
use nd7term::color::{DEFAULT_PALETTE, Palette};
use nd7term::grid::{
    ColorScheme, Config, DEFAULT_CLIPBOARD_WRITE_MAX_BYTES, DEFAULT_MAX_SCROLLBACK_BYTES,
    DeviceAttributes, Effects, Page, ProgramStatusReport, ScreenId, ScrollViewport,
    SemanticPromptEvent, Style, StyleColor, Terminal, TrackedPin,
};
use nd7term::osc::{ProgressState, Terminator as OscTerminator};

use crate::color_api::{rgb_from_c, rgb_to_c};
use nd7term::modes::{ModeTag, default_configurable};
use nd7term::size_report::{self, Size as SizeReportSize, Style as SizeReportStyle};
use nd7term::stream::{BoundarySet, EndReason, Introducer, StringKind};

use crate::core_api::{ghostty_alloc, ghostty_free};
use crate::search_api::SearchHandle;
use crate::selection_api::{selection_from_c, selection_to_c};
use crate::types::*;

/// C ABI callback table stored on each `TerminalHandle`.
#[derive(Clone, Copy)]
pub(crate) struct CCallbacks {
    pub(crate) userdata: *mut c_void,
    pub(crate) write_pty: Option<GhosttyTerminalWritePtyFn>,
    bell: Option<GhosttyTerminalBellFn>,
    enquiry: Option<GhosttyTerminalEnquiryFn>,
    xtversion: Option<GhosttyTerminalXtversionFn>,
    device_attributes: Option<GhosttyTerminalDeviceAttributesFn>,
    color_scheme: Option<GhosttyTerminalColorSchemeFn>,
    size: Option<GhosttyTerminalSizeFn>,
    render_hold: Option<GhosttyTerminalRenderHoldFn>,
    resize_window: Option<GhosttyTerminalResizeWindowFn>,
    title_changed: Option<GhosttyTerminalTitleChangedFn>,
    pwd_changed: Option<GhosttyTerminalPwdChangedFn>,
    reset: Option<GhosttyTerminalResetFn>,
    desktop_notification: Option<GhosttyTerminalDesktopNotificationFn>,
    progress_report: Option<GhosttyTerminalProgressReportFn>,
    program_status: Option<GhosttyTerminalProgramStatusFn>,
    semantic_prompt: Option<GhosttyTerminalSemanticPromptFn>,
    unknown_sequence: Option<GhosttyTerminalUnknownSequenceFn>,
    clipboard_write: Option<GhosttyTerminalClipboardWriteFn>,
    pub(crate) clipboard_read: Option<GhosttyTerminalClipboardReadFn>,
}

impl Default for CCallbacks {
    fn default() -> Self {
        Self {
            userdata: ptr::null_mut(),
            write_pty: None,
            bell: None,
            enquiry: None,
            xtversion: None,
            device_attributes: None,
            color_scheme: None,
            size: None,
            render_hold: None,
            resize_window: None,
            title_changed: None,
            pwd_changed: None,
            reset: None,
            desktop_notification: None,
            progress_report: None,
            program_status: None,
            semantic_prompt: None,
            unknown_sequence: None,
            clipboard_write: None,
            clipboard_read: None,
        }
    }
}

impl CCallbacks {
    #[inline]
    fn has_any(&self) -> bool {
        self.write_pty.is_some()
            || self.bell.is_some()
            || self.enquiry.is_some()
            || self.xtversion.is_some()
            || self.device_attributes.is_some()
            || self.color_scheme.is_some()
            || self.size.is_some()
            || self.render_hold.is_some()
            || self.resize_window.is_some()
            || self.title_changed.is_some()
            || self.pwd_changed.is_some()
            || self.reset.is_some()
            || self.desktop_notification.is_some()
            || self.progress_report.is_some()
            || self.program_status.is_some()
            || self.semantic_prompt.is_some()
            || self.unknown_sequence.is_some()
            || self.clipboard_write.is_some()
            || self.clipboard_read.is_some()
    }
}

struct CAbiEffects<'a> {
    terminal: GhosttyTerminal,
    cbs: CCallbacks,
    allocator: Option<GhosttyAllocator>,
    vt_processing_error: &'a mut bool,
}

impl CAbiEffects<'_> {
    fn probe_allocator(&mut self, len: usize) {
        let Some(alloc) = self.allocator else {
            return;
        };
        let n = len.max(1);
        // SAFETY: Invoking caller-provided `GhosttyAllocator` for a temporary probe allocation.
        let p = unsafe { ghostty_alloc(&alloc, n) };
        if p.is_null() {
            *self.vt_processing_error = true;
        } else {
            // SAFETY: Freeing the exact allocation returned by `ghostty_alloc` above.
            unsafe { ghostty_free(&alloc, p, n) };
        }
    }
}

impl Effects for CAbiEffects<'_> {
    fn write_pty(&mut self, bytes: &[u8]) {
        if let Some(cb) = self.cbs.write_pty {
            // SAFETY: Invoking caller-registered C callback with borrowed slice.
            unsafe {
                cb(
                    self.terminal,
                    self.cbs.userdata,
                    bytes.as_ptr(),
                    bytes.len(),
                )
            };
        }
    }

    fn has_write_pty(&self) -> bool {
        self.cbs.write_pty.is_some()
    }

    fn xtversion(&mut self) -> Option<String> {
        let cb = self.cbs.xtversion?;
        // SAFETY: Invoking caller-registered C callback; returned slice is valid until callback returns.
        let s = unsafe { cb(self.terminal, self.cbs.userdata) };
        if s.ptr.is_null() || s.len == 0 {
            return None;
        }
        // SAFETY: Callback contract guarantees `s.ptr` is readable for `s.len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
        Some(String::from_utf8_lossy(slice).into_owned())
    }

    fn device_attributes(&mut self) -> Option<DeviceAttributes> {
        let Some(cb) = self.cbs.device_attributes else {
            return Some(DeviceAttributes::default());
        };
        // SAFETY: `GhosttyDeviceAttributes` is a POD C struct; zero-init matches Ghostty.
        let mut raw: GhosttyDeviceAttributes = unsafe { core::mem::zeroed() };
        // SAFETY: Invoking caller-registered C callback with writable `raw`.
        let ok = unsafe { cb(self.terminal, self.cbs.userdata, &mut raw) };
        if !ok {
            return Some(DeviceAttributes::default());
        }
        let count = raw.primary.num_features.min(raw.primary.features.len());
        Some(DeviceAttributes {
            primary_conformance_level: raw.primary.conformance_level,
            primary_features: raw.primary.features[..count].to_vec(),
            secondary_device_type: raw.secondary.device_type,
            secondary_firmware_version: raw.secondary.firmware_version,
            secondary_rom_cartridge: raw.secondary.rom_cartridge,
            tertiary_unit_id: raw.tertiary.unit_id,
        })
    }

    fn enquiry(&mut self) -> Option<Vec<u8>> {
        let cb = self.cbs.enquiry?;
        // SAFETY: Invoking caller-registered C callback.
        let s = unsafe { cb(self.terminal, self.cbs.userdata) };
        if s.ptr.is_null() || s.len == 0 {
            return None;
        }
        // SAFETY: Callback contract guarantees `s.ptr` is readable for `s.len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
        Some(slice.to_vec())
    }

    fn color_scheme(&mut self) -> Option<ColorScheme> {
        let cb = self.cbs.color_scheme?;
        let mut out = GHOSTTY_COLOR_SCHEME_LIGHT;
        // SAFETY: Invoking caller-registered C callback with writable `out`.
        let ok = unsafe { cb(self.terminal, self.cbs.userdata, &mut out) };
        if !ok {
            return None;
        }
        match out {
            GHOSTTY_COLOR_SCHEME_DARK => Some(ColorScheme::Dark),
            GHOSTTY_COLOR_SCHEME_LIGHT => Some(ColorScheme::Light),
            _ => None,
        }
    }

    fn bell(&mut self) {
        if let Some(cb) = self.cbs.bell {
            // SAFETY: Invoking caller-registered C callback.
            unsafe { cb(self.terminal, self.cbs.userdata) };
        }
    }

    fn size(&mut self) -> Option<SizeReportSize> {
        let cb = self.cbs.size?;
        let mut raw = GhosttySizeReportSize {
            rows: 0,
            columns: 0,
            cell_width: 0,
            cell_height: 0,
        };
        // SAFETY: Invoking caller-registered C callback with writable `raw`.
        let ok = unsafe { cb(self.terminal, self.cbs.userdata, &mut raw) };
        if !ok {
            return None;
        }
        Some(SizeReportSize {
            rows: raw.rows,
            columns: raw.columns,
            cell_width: raw.cell_width,
            cell_height: raw.cell_height,
        })
    }

    fn render_hold(&mut self, held: bool) {
        if let Some(cb) = self.cbs.render_hold {
            // SAFETY: Invoking caller-registered C callback.
            unsafe { cb(self.terminal, self.cbs.userdata, held) };
        }
    }

    fn resize_window(&mut self, req: ResizeWindow) {
        if let Some(cb) = self.cbs.resize_window {
            let c_req = GhosttyTerminalResizeWindow {
                tag: GHOSTTY_TERMINAL_RESIZE_WINDOW_GRID,
                value: GhosttyTerminalResizeWindowValue {
                    grid: GhosttyTerminalResizeWindowGrid {
                        rows: req.rows,
                        columns: req.columns,
                    },
                },
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `c_req`.
            unsafe { cb(self.terminal, self.cbs.userdata, &c_req) };
        }
    }

    fn title_changed(&mut self, title: &str) {
        self.probe_allocator(title.len());
        if let Some(cb) = self.cbs.title_changed {
            // SAFETY: Invoking caller-registered C callback.
            unsafe { cb(self.terminal, self.cbs.userdata) };
        }
    }

    fn pwd_changed(&mut self, pwd: &str) {
        self.probe_allocator(pwd.len());
        if let Some(cb) = self.cbs.pwd_changed {
            // SAFETY: Invoking caller-registered C callback.
            unsafe { cb(self.terminal, self.cbs.userdata) };
        }
    }

    fn reset(&mut self) {
        if let Some(cb) = self.cbs.reset {
            // SAFETY: Invoking caller-registered C callback.
            unsafe { cb(self.terminal, self.cbs.userdata) };
        }
    }

    fn desktop_notification(&mut self, title: &[u8], body: &[u8]) {
        if let Some(cb) = self.cbs.desktop_notification {
            let notif = GhosttyTerminalDesktopNotification {
                title: slice_to_gstr(title),
                body: slice_to_gstr(body),
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `notif`.
            unsafe { cb(self.terminal, self.cbs.userdata, &notif) };
        }
    }

    fn progress_report(&mut self, state: ProgressState, progress: Option<u8>) {
        if let Some(cb) = self.cbs.progress_report {
            let report = GhosttyTerminalProgressReport {
                state: GhosttyTerminalProgressState(state as i32),
                progress: progress.map_or(-1, |p| p as i8),
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `report`.
            unsafe { cb(self.terminal, self.cbs.userdata, &report) };
        }
    }

    fn has_program_status(&self) -> bool {
        self.cbs.program_status.is_some()
    }

    fn program_status(&mut self, report: &ProgramStatusReport) {
        if let Some(cb) = self.cbs.program_status {
            let c_rep = GhosttyTerminalProgramStatus {
                state: GhosttyProgramStatusState(report.state as i32),
                kind: GhosttyProgramStatusKind(report.kind as i32),
                progress: report.progress,
                id: slice_to_gstr(&report.id),
                app: slice_to_gstr(&report.app),
                title: slice_to_gstr(&report.title),
                message: slice_to_gstr(&report.message),
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `c_rep`.
            unsafe { cb(self.terminal, self.cbs.userdata, &c_rep) };
        }
    }

    fn semantic_prompt(&mut self, event: &SemanticPromptEvent) {
        if let Some(cb) = self.cbs.semantic_prompt {
            let c_ev = GhosttyTerminalSemanticPrompt {
                kind: GhosttySemanticPromptKind(event.kind as i32),
                prompt_kind: GhosttySemanticPromptPromptKind(event.prompt_kind as i32),
                has_exit_code: event.exit_code.is_some(),
                exit_code: event.exit_code.unwrap_or(0),
                command: slice_to_gstr(&event.command),
                error: slice_to_gstr(&event.error),
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `c_ev`.
            unsafe { cb(self.terminal, self.cbs.userdata, &c_ev) };
        }
    }

    fn unknown_osc(&mut self, content: &[u8], truncated: bool, terminator: OscTerminator) {
        if let Some(cb) = self.cbs.unknown_sequence {
            let c_seq = GhosttyTerminalUnknownSequence {
                tag: GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC,
                value: GhosttyTerminalUnknownSequenceValue {
                    osc: GhosttyTerminalUnknownOscSequence {
                        content: slice_to_gstr(content),
                        truncated,
                        terminator: match terminator {
                            OscTerminator::Bel => GHOSTTY_OSC_TERMINATOR_BEL,
                            OscTerminator::St => GHOSTTY_OSC_TERMINATOR_ST,
                        },
                    },
                },
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `c_seq`.
            unsafe { cb(self.terminal, self.cbs.userdata, &c_seq) };
        }
    }

    fn unknown_apc(&mut self, content: &[u8], truncated: bool) {
        if let Some(cb) = self.cbs.unknown_sequence {
            let c_seq = GhosttyTerminalUnknownSequence {
                tag: GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_APC,
                value: GhosttyTerminalUnknownSequenceValue {
                    apc: GhosttyTerminalUnknownStringSequence {
                        content: slice_to_gstr(content),
                        truncated,
                    },
                },
            };
            // SAFETY: Invoking caller-registered C callback with borrowed `c_seq`.
            unsafe { cb(self.terminal, self.cbs.userdata, &c_seq) };
        }
    }

    fn has_clipboard_read(&self) -> bool {
        self.cbs.clipboard_read.is_some()
    }

    fn has_clipboard_write(&self) -> bool {
        self.cbs.clipboard_write.is_some()
    }

    fn clipboard_write(&mut self, req: &ClipboardWriteRequest<'_>) -> Option<ClipboardWriteReply> {
        let cb = self.cbs.clipboard_write?;
        let c_contents: Vec<GhosttyClipboardContent> = req
            .contents
            .iter()
            .map(|c| GhosttyClipboardContent {
                mime: slice_to_gstr(c.mime),
                data: slice_to_gstr(c.data),
            })
            .collect();
        let mut ctx = ClipboardWriteReplyCtx {
            replied: false,
            reply: None,
        };
        let c_req = GhosttyClipboardWrite {
            location: clipboard_location_to_c(req.location),
            contents: if c_contents.is_empty() {
                ptr::null()
            } else {
                c_contents.as_ptr()
            },
            contents_len: c_contents.len(),
            name: slice_to_gstr(req.name),
            granted: req.granted,
            can_remember: req.can_remember,
            ctx: (&mut ctx as *mut ClipboardWriteReplyCtx).cast(),
            reply: Some(clipboard_write_reply_trampoline),
        };
        // SAFETY: Invoking caller-registered C callback with stack-pinned `c_req` and `ctx`.
        unsafe { cb(self.terminal, self.cbs.userdata, &c_req) };
        ctx.reply
    }

    fn clipboard_read(&mut self, req: &ClipboardReadRequest<'_>) -> Option<ClipboardReadReply> {
        let cb = self.cbs.clipboard_read?;
        let c_mimes: Vec<GhosttyString> = req.mimes.iter().map(|m| slice_to_gstr(m)).collect();
        let mut ctx = ClipboardReadReplyCtx {
            replied: false,
            reply: None,
        };
        let c_req = GhosttyClipboardRead {
            location: clipboard_location_to_c(req.location),
            mimes: if c_mimes.is_empty() {
                ptr::null()
            } else {
                c_mimes.as_ptr()
            },
            mimes_len: c_mimes.len(),
            list: req.list,
            name: slice_to_gstr(req.name),
            granted: req.granted,
            can_remember: req.can_remember,
            ctx: (&mut ctx as *mut ClipboardReadReplyCtx).cast(),
            reply: Some(clipboard_read_reply_trampoline),
        };
        // SAFETY: Invoking caller-registered C callback with stack-pinned `c_req` and `ctx`.
        unsafe { cb(self.terminal, self.cbs.userdata, &c_req) };
        ctx.reply
    }
}

fn clipboard_location_to_c(loc: ClipboardLocation) -> GhosttyClipboardLocation {
    match loc {
        ClipboardLocation::Standard => GHOSTTY_CLIPBOARD_LOCATION_STANDARD,
        ClipboardLocation::Selection => GHOSTTY_CLIPBOARD_LOCATION_SELECTION,
        ClipboardLocation::Primary => GHOSTTY_CLIPBOARD_LOCATION_PRIMARY,
    }
}

struct ClipboardWriteReplyCtx {
    replied: bool,
    reply: Option<ClipboardWriteReply>,
}

struct ClipboardReadReplyCtx {
    replied: bool,
    reply: Option<ClipboardReadReply>,
}

/// Validate a sized input struct per Ghostty's `lib.sizedCheck(.input, ptr)`.
///
/// # Safety
/// `ptr` must be valid to read `size: usize` at offset 0 and, if `size > size_of::<T>()`,
/// readable up to `size` bytes.
pub(crate) unsafe fn sized_input_check<T>(ptr: *const T, base_end: usize) -> bool {
    if ptr.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `size` (first `usize` field) is readable.
    let size = unsafe { *ptr.cast::<usize>() };
    if size < base_end {
        return false;
    }
    if size > size_of::<T>() {
        // SAFETY: Caller guarantees `ptr` is readable for `size` bytes.
        let bytes = unsafe { core::slice::from_raw_parts(ptr.cast::<u8>(), size) };
        if bytes[size_of::<T>()..size].iter().any(|&b| b != 0) {
            return false;
        }
    }
    true
}

unsafe extern "C" fn clipboard_write_reply_trampoline(
    request: *const GhosttyClipboardWrite,
    reply: *const GhosttyClipboardWriteReply,
) {
    if request.is_null() {
        return;
    }
    // SAFETY: `request` is the stack-pinned `GhosttyClipboardWrite` created in `clipboard_write`.
    let ctx_ptr = unsafe { (*request).ctx } as *mut ClipboardWriteReplyCtx;
    if ctx_ptr.is_null() {
        return;
    }
    // SAFETY: `ctx_ptr` points to the live stack-pinned `ClipboardWriteReplyCtx`.
    let ctx = unsafe { &mut *ctx_ptr };
    if ctx.replied {
        return;
    }
    ctx.replied = true;

    let base_end = core::mem::offset_of!(GhosttyClipboardWriteReply, remember) + size_of::<bool>();
    // SAFETY: Caller passes a sized `GhosttyClipboardWriteReply` pointer.
    if !unsafe { sized_input_check(reply, base_end) } {
        ctx.reply = Some(ClipboardWriteReply::Unsupported);
        return;
    }
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let result = unsafe { ptr::read(ptr::addr_of!((*reply).result)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let remember = unsafe { ptr::read(ptr::addr_of!((*reply).remember)) };
    ctx.reply = Some(match result {
        GHOSTTY_CLIPBOARD_WRITE_RESULT_SUCCESS => ClipboardWriteReply::Success { remember },
        GHOSTTY_CLIPBOARD_WRITE_RESULT_DENIED => ClipboardWriteReply::Denied,
        GHOSTTY_CLIPBOARD_WRITE_RESULT_BUSY => ClipboardWriteReply::Busy,
        GHOSTTY_CLIPBOARD_WRITE_RESULT_INVALID_DATA => ClipboardWriteReply::InvalidData,
        GHOSTTY_CLIPBOARD_WRITE_RESULT_IO_ERROR => ClipboardWriteReply::IoError,
        _ => ClipboardWriteReply::Unsupported,
    });
}

unsafe extern "C" fn clipboard_read_reply_trampoline(
    request: *const GhosttyClipboardRead,
    reply: *const GhosttyClipboardReadReply,
) {
    if request.is_null() {
        return;
    }
    // SAFETY: `request` is the stack-pinned `GhosttyClipboardRead` created in `clipboard_read`.
    let ctx_ptr = unsafe { (*request).ctx } as *mut ClipboardReadReplyCtx;
    if ctx_ptr.is_null() {
        return;
    }
    // SAFETY: `ctx_ptr` points to the live stack-pinned `ClipboardReadReplyCtx`.
    let ctx = unsafe { &mut *ctx_ptr };
    if ctx.replied {
        return;
    }
    ctx.replied = true;

    let base_end = core::mem::offset_of!(GhosttyClipboardReadReply, remember) + size_of::<bool>();
    // SAFETY: Caller passes a sized `GhosttyClipboardReadReply` pointer.
    if !unsafe { sized_input_check(reply, base_end) } {
        ctx.reply = Some(ClipboardReadReply::Unsupported);
        return;
    }
    // SAFETY: `sized_input_check` verified `reply` covers all fields through `remember`.
    let result = unsafe { ptr::read(ptr::addr_of!((*reply).result)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let contents_ptr = unsafe { ptr::read(ptr::addr_of!((*reply).contents)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let contents_len = unsafe { ptr::read(ptr::addr_of!((*reply).contents_len)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let available_ptr = unsafe { ptr::read(ptr::addr_of!((*reply).available)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let available_len = unsafe { ptr::read(ptr::addr_of!((*reply).available_len)) };
    // SAFETY: `sized_input_check` verified `reply` covers through `remember`.
    let remember = unsafe { ptr::read(ptr::addr_of!((*reply).remember)) };

    ctx.reply = Some(match result {
        GHOSTTY_CLIPBOARD_READ_RESULT_DENIED => ClipboardReadReply::Denied,
        GHOSTTY_CLIPBOARD_READ_RESULT_BUSY => ClipboardReadReply::Busy,
        GHOSTTY_CLIPBOARD_READ_RESULT_IO_ERROR => ClipboardReadReply::IoError,
        GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS => {
            let mut contents = Vec::new();
            if !contents_ptr.is_null() && contents_len > 0 {
                // SAFETY: Caller guarantees `contents_ptr` is readable for `contents_len` items.
                let slice = unsafe { core::slice::from_raw_parts(contents_ptr, contents_len) };
                contents.reserve(slice.len());
                for item in slice {
                    let mime = if !item.mime.ptr.is_null() && item.mime.len > 0 {
                        // SAFETY: Caller guarantees `item.mime.ptr` is valid for `item.mime.len`.
                        unsafe { core::slice::from_raw_parts(item.mime.ptr, item.mime.len) }
                            .to_vec()
                    } else {
                        Vec::new()
                    };
                    let data = if !item.data.ptr.is_null() && item.data.len > 0 {
                        // SAFETY: Caller guarantees `item.data.ptr` is valid for `item.data.len`.
                        unsafe { core::slice::from_raw_parts(item.data.ptr, item.data.len) }
                            .to_vec()
                    } else {
                        Vec::new()
                    };
                    contents.push(OwnedClipboardContent { mime, data });
                }
            }
            let mut available = Vec::new();
            if !available_ptr.is_null() && available_len > 0 {
                // SAFETY: Caller guarantees `available_ptr` is readable for `available_len` items.
                let slice = unsafe { core::slice::from_raw_parts(available_ptr, available_len) };
                available.reserve(slice.len());
                for s in slice {
                    if !s.ptr.is_null() && s.len > 0 {
                        // SAFETY: Caller guarantees `s.ptr` is readable for `s.len` bytes.
                        available
                            .push(unsafe { core::slice::from_raw_parts(s.ptr, s.len) }.to_vec());
                    } else {
                        available.push(Vec::new());
                    }
                }
            }
            ClipboardReadReply::Success {
                contents,
                available,
                remember,
            }
        }
        _ => ClipboardReadReply::Unsupported,
    });
}

/// Internal handle backing `GhosttyTrackedGridRef`.
pub(crate) struct TrackedGridRefHandle {
    terminal: GhosttyTerminal,
    pin: TrackedPin,
}

#[inline]
fn slice_to_gstr(bytes: &[u8]) -> GhosttyString {
    GhosttyString {
        ptr: if bytes.is_empty() {
            ptr::null()
        } else {
            bytes.as_ptr()
        },
        len: bytes.len(),
    }
}

/// Internal handle backing `GhosttyTerminal`.
pub(crate) struct TerminalHandle {
    pub(crate) term: Terminal,
    pub(crate) cbs: CCallbacks,
    pub(crate) allocator: Option<GhosttyAllocator>,
    pub(crate) vt_processing_error: bool,
    pub(crate) tracked_refs: Vec<*mut TrackedGridRefHandle>,
    pub(crate) searches: Vec<*mut SearchHandle>,
}

pub(crate) fn style_to_c(s: Style) -> GhosttyStyle {
    GhosttyStyle {
        fg_color: style_color_to_c(s.fg),
        bg_color: style_color_to_c(s.bg),
        underline_color: style_color_to_c(s.underline_color),
        flags: s.flags,
        reserved: 0,
    }
}

fn style_color_to_c(c: StyleColor) -> GhosttyStyleColor {
    match c {
        StyleColor::None => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_NONE.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: 0, g: 0, b: 0 },
            },
        },
        StyleColor::Palette(idx) => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_PALETTE.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: idx, g: 0, b: 0 },
            },
        },
        StyleColor::Rgb(r, g, b) => GhosttyStyleColor {
            tag: GHOSTTY_STYLE_COLOR_RGB.0 as u8,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r, g, b },
            },
        },
    }
}

/// Allocate a `GhosttyTerminal` handle wrapping an existing `Terminal`.
pub(crate) fn alloc_terminal_handle(
    term: Terminal,
    allocator: Option<GhosttyAllocator>,
) -> GhosttyTerminal {
    let boxed = Box::new(TerminalHandle {
        term,
        cbs: CCallbacks::default(),
        allocator,
        vt_processing_error: false,
        tracked_refs: Vec::new(),
        searches: Vec::new(),
    });
    Box::into_raw(boxed).cast::<GhosttyTerminalImpl>()
}

/// Create a new terminal instance.
///
/// # Safety
/// `terminal` must be a valid writable pointer (or NULL, returning `GHOSTTY_INVALID_VALUE`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_new(
    allocator: *const GhosttyAllocator,
    terminal: *mut GhosttyTerminal,
    cols: u16,
    rows: u16,
) -> GhosttyResult {
    if terminal.is_null() || cols == 0 || rows == 0 {
        return GHOSTTY_INVALID_VALUE;
    }
    let custom_alloc = if allocator.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `allocator` is readable when non-null.
        let a = unsafe { *allocator };
        if a.vtable.is_null() { None } else { Some(a) }
    };
    let boxed = Box::new(TerminalHandle {
        term: Terminal::new(Config::new(cols, rows)),
        cbs: CCallbacks::default(),
        allocator: custom_alloc,
        vt_processing_error: false,
        tracked_refs: Vec::new(),
        searches: Vec::new(),
    });
    let raw = Box::into_raw(boxed).cast::<GhosttyTerminalImpl>();
    // SAFETY: Caller guarantees `terminal` is writable when non-null.
    unsafe { *terminal = raw };
    GHOSTTY_SUCCESS
}

/// Free a terminal instance created by `ghostty_terminal_new`.
///
/// # Safety
/// `terminal` must be NULL or a live handle returned by `ghostty_terminal_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_free(terminal: GhosttyTerminal) {
    if terminal.is_null() {
        return;
    }
    // SAFETY: `terminal` was allocated by `Box::into_raw` in `ghostty_terminal_new`.
    let mut handle = unsafe { Box::from_raw(terminal.cast::<TerminalHandle>()) };
    for tref in handle.tracked_refs.drain(..) {
        if !tref.is_null() {
            // SAFETY: Every pointer in `tracked_refs` is a live `TrackedGridRefHandle`
            // unregistered on `ghostty_tracked_grid_ref_free`.
            unsafe { (*tref).terminal = ptr::null_mut() };
        }
    }
    for s in handle.searches.drain(..) {
        if !s.is_null() {
            // SAFETY: Every pointer in `searches` is a live `SearchHandle`
            // unregistered on `ghostty_search_free`.
            unsafe { (*s).terminal = ptr::null_mut() };
        }
    }
}

/// Feed raw VT bytes into the terminal.
///
/// # Safety
/// `terminal` must be NULL or a valid `GhosttyTerminal`; `data` must be valid
/// for `len` readable bytes when non-null and `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write(
    terminal: GhosttyTerminal,
    data: *const u8,
    len: usize,
) {
    if terminal.is_null() || data.is_null() || len == 0 {
        return;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `data` is valid for `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    if handle.cbs.has_any() || handle.allocator.is_some() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle.term.feed_with_effects(bytes, &mut effects);
    } else {
        handle.term.feed(bytes);
    }
}

/// Resize the terminal grid and pixel geometry (matching `ghostty_terminal_resize`).
///
/// # Safety
/// `terminal` must be NULL or a live handle from `ghostty_terminal_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_resize(
    terminal: GhosttyTerminal,
    cols: u16,
    rows: u16,
    cell_width_px: u32,
    cell_height_px: u32,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let res = if handle.cbs.has_any() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle.term.resize_with_effects(
            cols,
            rows,
            Some((cell_width_px, cell_height_px)),
            &mut effects,
        )
    } else {
        handle
            .term
            .resize(cols, rows, Some((cell_width_px, cell_height_px)))
    };
    match res {
        Ok(()) => GHOSTTY_SUCCESS,
        Err(_) => GHOSTTY_INVALID_VALUE,
    }
}

/// Scroll the terminal's viewport (top, bottom, delta, absolute row, or delta prompt).
///
/// # Safety
/// `terminal` must be a live handle from `ghostty_terminal_new` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_scroll_viewport(
    terminal: GhosttyTerminal,
    behavior: GhosttyTerminalScrollViewport,
) -> GhosttyResult {
    let scroll = match behavior.tag {
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP => ScrollViewport::Top,
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM => ScrollViewport::Bottom,
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA => {
            // SAFETY: Tag is `DELTA`, so `value.delta` is active.
            ScrollViewport::Delta(unsafe { behavior.value.delta })
        }
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW => {
            // SAFETY: Tag is `ROW`, so `value.row` is active.
            ScrollViewport::Row(unsafe { behavior.value.row })
        }
        GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA_PROMPT => {
            // SAFETY: Tag is `DELTA_PROMPT`, so `value.delta_prompt` is active.
            ScrollViewport::DeltaPrompt(unsafe { behavior.value.delta_prompt })
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    handle.term.scroll_viewport(scroll);
    GHOSTTY_SUCCESS
}

/// Reset the terminal to its initial state (matching `RIS` / `ghostty_terminal_reset`).
///
/// # Safety
/// `terminal` must be a valid handle from `ghostty_terminal_new` or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_reset(terminal: GhosttyTerminal) {
    if terminal.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let was_sync = handle.term.get_mode(Mode::SynchronizedOutput);
    handle.term.full_reset();
    if was_sync && let Some(cb) = handle.cbs.render_hold {
        // SAFETY: Invoking caller-registered C callback.
        unsafe { cb(terminal, handle.cbs.userdata, false) };
    }
}

/// Read a single data field from a terminal.
///
/// # Safety
/// `terminal` must be a valid handle (or NULL); `out` must point to storage
/// matching the output type of `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get(
    terminal: GhosttyTerminal,
    data: GhosttyTerminalData,
    out: *mut c_void,
) -> GhosttyResult {
    // Check key validity before dereferencing handle (matching Ghostty's contract).
    if data.0 < 0 || data.0 > GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2.0 {
        return GHOSTTY_UNSUPPORTED;
    }
    if data == GHOSTTY_TERMINAL_DATA_INVALID || terminal.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;

    // SAFETY: Caller guarantees `out` points to valid storage for the queried key.
    unsafe {
        match data {
            GHOSTTY_TERMINAL_DATA_COLS => *out.cast::<u16>() = term.cols(),
            GHOSTTY_TERMINAL_DATA_ROWS => *out.cast::<u16>() = term.rows(),
            GHOSTTY_TERMINAL_DATA_CURSOR_X => *out.cast::<u16>() = term.cursor_x(),
            GHOSTTY_TERMINAL_DATA_CURSOR_Y => *out.cast::<u16>() = term.cursor_y(),
            GHOSTTY_TERMINAL_DATA_CURSOR_PENDING_WRAP => {
                *out.cast::<bool>() = term.pending_wrap();
            }
            GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN => {
                *out.cast::<GhosttyTerminalScreen>() = match term.active_screen() {
                    ScreenId::Primary => GHOSTTY_TERMINAL_SCREEN_PRIMARY,
                    ScreenId::Alternate => GHOSTTY_TERMINAL_SCREEN_ALTERNATE,
                };
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE => {
                *out.cast::<bool>() = term.cursor_visible();
            }
            GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS => {
                *out.cast::<u8>() = term.kitty_keyboard_flags();
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_SGR_STYLE => {
                *out.cast::<GhosttyStyle>() = style_to_c(term.cursor_sgr_style());
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING => {
                *out.cast::<bool>() = term.get_mode(Mode::MouseEventX10)
                    || term.get_mode(Mode::MouseEventNormal)
                    || term.get_mode(Mode::MouseEventButton)
                    || term.get_mode(Mode::MouseEventAny);
            }
            GHOSTTY_TERMINAL_DATA_TOTAL_ROWS => *out.cast::<usize>() = term.total_rows(),
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS => {
                *out.cast::<usize>() = term.scrollback_rows();
            }
            GHOSTTY_TERMINAL_DATA_SCROLLBAR => {
                let sb = term.scrollbar();
                *out.cast::<GhosttyTerminalScrollbar>() = GhosttyTerminalScrollbar {
                    total: sb.total as u64,
                    offset: sb.offset as u64,
                    len: sb.len as u64,
                };
            }
            GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE => {
                *out.cast::<bool>() = term.viewport_active();
            }
            GHOSTTY_TERMINAL_DATA_SELECTION => {
                let Some(sel) = term.selection() else {
                    return GHOSTTY_NO_VALUE;
                };
                let Some(c_sel) = selection_to_c(term, sel) else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttySelection>() = c_sel;
            }
            GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT => {
                *out.cast::<bool>() = term.cursor_is_at_prompt();
            }
            GHOSTTY_TERMINAL_DATA_WIDTH_PX => *out.cast::<u32>() = term.width_px(),
            GHOSTTY_TERMINAL_DATA_HEIGHT_PX => *out.cast::<u32>() = term.height_px(),
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES => {
                let Some(max) = term.scrollback_max_bytes() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<usize>() = max;
            }
            GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES => {
                let Some(max) = term.scrollback_max_lines() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<usize>() = max;
            }
            GHOSTTY_TERMINAL_DATA_VT_GROUND => *out.cast::<bool>() = term.is_vt_ground(),
            GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES => {
                *out.cast::<usize>() = term.continuation_max_bytes();
            }
            GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES => {
                *out.cast::<usize>() = term.clipboard_write_max_bytes();
            }
            GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR => {
                *out.cast::<bool>() = handle.vt_processing_error;
            }
            GHOSTTY_TERMINAL_DATA_MODE => {
                let cfg = out.cast::<GhosttyTerminalModeConfig>();
                let Some(mode) = ModeTag::from_packed((*cfg).mode).to_mode() else {
                    return GHOSTTY_INVALID_VALUE;
                };
                (*cfg).value = term.get_mode(mode);
            }
            GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2 => {
                *out.cast::<bool>() = term.modify_other_keys_2();
            }
            GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND => {
                let Some(c) = term.colors().foreground.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND => {
                let Some(c) = term.colors().background.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_CURSOR => {
                let Some(c) = term.colors().cursor.get() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_PALETTE => {
                let dst = out.cast::<GhosttyColorRgb>();
                for (i, c) in term.colors().palette.current.iter().enumerate() {
                    *dst.add(i) = rgb_to_c(*c);
                }
            }
            GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND_DEFAULT => {
                let Some(c) = term.colors().foreground.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND_DEFAULT => {
                let Some(c) = term.colors().background.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_CURSOR_DEFAULT => {
                let Some(c) = term.colors().cursor.default else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyColorRgb>() = rgb_to_c(c);
            }
            GHOSTTY_TERMINAL_DATA_COLOR_PALETTE_DEFAULT => {
                let dst = out.cast::<GhosttyColorRgb>();
                for (i, c) in term.colors().palette.original.iter().enumerate() {
                    *dst.add(i) = rgb_to_c(*c);
                }
            }
            GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS => return GHOSTTY_UNSUPPORTED,
            GHOSTTY_TERMINAL_DATA_TITLE => {
                let s = term.title();
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: if s.is_empty() {
                        ptr::null()
                    } else {
                        s.as_ptr()
                    },
                    len: s.len(),
                };
            }
            GHOSTTY_TERMINAL_DATA_PWD => {
                let s = term.pwd();
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: if s.is_empty() {
                        ptr::null()
                    } else {
                        s.as_ptr()
                    },
                    len: s.len(),
                };
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE => {
                *out.cast::<GhosttyMouseShape>() = GhosttyMouseShape(term.mouse_shape() as i32);
            }
            GHOSTTY_TERMINAL_DATA_MOUSE_SHIFT_CAPTURE => {
                let Some(v) = term.mouse_shift_capture() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<bool>() = v;
            }
            GHOSTTY_TERMINAL_DATA_MEMORY_USAGE => {
                let usage = out.cast::<GhosttyTerminalMemoryUsage>();
                let sz = (*usage).size;
                if sz < size_of::<GhosttyTerminalMemoryUsage>() {
                    return GHOSTTY_INVALID_VALUE;
                }
                let mem = term.memory_usage();
                let (alt_pages, alt_virt, alt_res) = match mem.alternate {
                    Some(a) => (a.pages, a.virtual_bytes, a.resident_bytes),
                    None => (0, 0, 0),
                };
                *usage = GhosttyTerminalMemoryUsage {
                    size: sz,
                    compression_supported: false,
                    primary_pages: mem.primary.pages,
                    primary_virtual_bytes: mem.primary.virtual_bytes,
                    primary_resident_bytes: mem.primary.resident_bytes,
                    primary_compressed_pages: 0,
                    primary_compressed_bytes: 0,
                    primary_image_bytes: 0,
                    alternate_pages: alt_pages,
                    alternate_virtual_bytes: alt_virt,
                    alternate_resident_bytes: alt_res,
                    alternate_compressed_pages: 0,
                    alternate_compressed_bytes: 0,
                    alternate_image_bytes: 0,
                };
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Read multiple data fields from a terminal.
///
/// # Safety
/// `keys` and `values` must hold at least `count` entries when `count > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_get_multi(
    terminal: GhosttyTerminal,
    count: usize,
    keys: *const GhosttyTerminalData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` hold at least `count` entries.
        let key = unsafe { *keys.add(i) };
        // SAFETY: Caller guarantees `values[i]` is valid for `key`.
        let val = unsafe { *values.add(i) };
        // SAFETY: Forwarding validated key and value pointer.
        let res = unsafe { ghostty_terminal_get(terminal, key, val) };
        if res != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable when non-null.
                unsafe { *out_written = i };
            }
            return res;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable when non-null.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

/// Return the compression activity token (constant 0 while compression is unsupported).
///
/// # Safety
/// `terminal` must be valid and `out_activity` writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compression_activity(
    terminal: GhosttyTerminal,
    out_activity: *mut u64,
) -> GhosttyResult {
    if terminal.is_null() || out_activity.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    // SAFETY: Caller guarantees `out_activity` is writable.
    unsafe { *out_activity = handle.term.compression_activity() };
    GHOSTTY_SUCCESS
}

/// Report scrollback compression as unsupported in v1 (documented valid ABI response).
///
/// # Safety
/// `terminal` must be valid and `out_result` writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_compress(
    terminal: GhosttyTerminal,
    mode: GhosttyTerminalCompressionMode,
    out_result: *mut GhosttyTerminalCompressionResult,
) -> GhosttyResult {
    if terminal.is_null() || out_result.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    if mode != GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL
        && mode != GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL
    {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_result` is writable.
    unsafe { *out_result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED };
    GHOSTTY_SUCCESS
}

/// Resolve a `GhosttyPoint` to a `GhosttyGridRef`.
///
/// # Safety
/// `terminal` must be a live handle; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref(
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
    out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;
    // SAFETY: All `GhosttyPointTag` variants store `coordinate` in `point.value`.
    let coord = unsafe { point.value.coordinate };
    if coord.x >= term.cols() {
        return GHOSTTY_INVALID_VALUE;
    }

    let resolved = match point.tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if coord.y >= u32::from(term.rows()) {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_active_page(coord.y as u16)
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if coord.y >= u32::from(term.rows()) {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_viewport_page(coord.y as u16)
        }
        GHOSTTY_POINT_TAG_SCREEN => term.resolve_screen_page(coord.y as usize),
        GHOSTTY_POINT_TAG_HISTORY => {
            if (coord.y as usize) >= term.scrollback_rows() {
                return GHOSTTY_INVALID_VALUE;
            }
            term.resolve_screen_page(coord.y as usize)
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };

    let Some((page, local_y)) = resolved else {
        return GHOSTTY_INVALID_VALUE;
    };

    if !out_ref.is_null() {
        // SAFETY: Caller guarantees `out_ref` is writable.
        unsafe {
            *out_ref = GhosttyGridRef {
                node: (page as *const Page).cast::<c_void>().cast_mut(),
                x: coord.x,
                y: local_y,
            };
        }
    }
    GHOSTTY_SUCCESS
}

/// Convert a `GhosttyGridRef` back to coordinates in the requested coordinate system.
///
/// # Safety
/// `terminal` and `ref_` must be valid; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_point_from_grid_ref(
    terminal: GhosttyTerminal,
    ref_: *const GhosttyGridRef,
    tag: GhosttyPointTag,
    out: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    if terminal.is_null() || ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is readable.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let term = &handle.term;

    let Some(screen_y) = term.screen_y_from_page_ptr(gref.node.cast::<Page>(), gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let scrollback = term.scrollback_rows();

    let y = match tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if screen_y < scrollback {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - scrollback) as u32
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            let vp_off = term.viewport_row_offset();
            if screen_y < vp_off {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - vp_off) as u32
        }
        GHOSTTY_POINT_TAG_SCREEN => screen_y as u32,
        GHOSTTY_POINT_TAG_HISTORY => {
            if screen_y >= scrollback {
                return GHOSTTY_NO_VALUE;
            }
            screen_y as u32
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };

    if !out.is_null() {
        // SAFETY: Caller guarantees `out` is writable.
        unsafe {
            *out = GhosttyPointCoordinate { x: gref.x, y };
        }
    }
    GHOSTTY_SUCCESS
}

pub(crate) fn resolve_point_to_screen_y(
    term: &Terminal,
    point: GhosttyPoint,
) -> Option<(usize, u16)> {
    // SAFETY: All `GhosttyPointTag` variants store `coordinate` in `point.value`.
    let coord = unsafe { point.value.coordinate };
    if coord.x >= term.cols() {
        return None;
    }
    let screen_y = match point.tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if coord.y >= u32::from(term.rows()) {
                return None;
            }
            term.scrollback_rows() + coord.y as usize
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if coord.y >= u32::from(term.rows()) {
                return None;
            }
            term.viewport_row_offset() + coord.y as usize
        }
        GHOSTTY_POINT_TAG_SCREEN => {
            let sy = coord.y as usize;
            if sy >= term.total_rows() {
                return None;
            }
            sy
        }
        GHOSTTY_POINT_TAG_HISTORY => {
            let sy = coord.y as usize;
            if sy >= term.scrollback_rows() {
                return None;
            }
            sy
        }
        _ => return None,
    };
    Some((screen_y, coord.x))
}

/// Create a tracked grid reference anchored to `point` on the active screen.
///
/// # Safety
/// `terminal` must be valid when non-null; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_grid_ref_track(
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
    out_ref: *mut GhosttyTrackedGridRef,
) -> GhosttyResult {
    if terminal.is_null() || out_ref.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_ref` is writable.
    unsafe { *out_ref = ptr::null_mut() };
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x)) = resolve_point_to_screen_y(&handle.term, point) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(pin) = handle.term.track_pin(screen_y, x) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let boxed = Box::new(TrackedGridRefHandle { terminal, pin });
    let raw = Box::into_raw(boxed);
    handle.tracked_refs.push(raw);
    // SAFETY: Caller guarantees `out_ref` is writable.
    unsafe { *out_ref = raw.cast::<GhosttyTrackedGridRefImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a tracked grid reference created by `ghostty_terminal_grid_ref_track`.
///
/// # Safety
/// `ref_` must be NULL or a live handle from `ghostty_terminal_grid_ref_track`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_free(ref_: GhosttyTrackedGridRef) {
    if ref_.is_null() {
        return;
    }
    let raw = ref_.cast::<TrackedGridRefHandle>();
    // SAFETY: `ref_` was allocated by `Box::into_raw` in `ghostty_terminal_grid_ref_track`.
    let handle_box = unsafe { Box::from_raw(raw) };
    if !handle_box.terminal.is_null() {
        // SAFETY: `terminal` is still live because `ghostty_terminal_free` nulls this pointer.
        let term_handle = unsafe { &mut *handle_box.terminal.cast::<TerminalHandle>() };
        if let Some(pos) = term_handle.tracked_refs.iter().position(|&p| p == raw) {
            term_handle.tracked_refs.swap_remove(pos);
        }
        term_handle.term.untrack_pin(handle_box.pin);
    }
}

/// Return whether `ref_` currently points to a live, non-evicted cell.
///
/// # Safety
/// `ref_` must be NULL or a live handle from `ghostty_terminal_grid_ref_track`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_has_value(ref_: GhosttyTrackedGridRef) -> bool {
    if ref_.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return false;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    term_handle.term.tracked_pin_has_value(tref.pin)
}

/// Resolve a tracked grid reference into a transient `GhosttyGridRef` snapshot.
///
/// # Safety
/// `ref_` must be valid when non-null; `out_ref` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_snapshot(
    ref_: GhosttyTrackedGridRef,
    out_ref: *mut GhosttyGridRef,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return GHOSTTY_NO_VALUE;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    let Some((page, local_y, x)) = term_handle.term.resolve_tracked_pin(tref.pin) else {
        return GHOSTTY_NO_VALUE;
    };
    if !out_ref.is_null() {
        // SAFETY: Caller guarantees `out_ref` is writable.
        unsafe {
            *out_ref = GhosttyGridRef {
                node: (page as *const Page).cast::<c_void>().cast_mut(),
                x,
                y: local_y,
            };
        }
    }
    GHOSTTY_SUCCESS
}

/// Convert a tracked grid reference to coordinates in the requested coordinate system.
///
/// # Safety
/// `ref_` must be valid when non-null; `out` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_point(
    ref_: GhosttyTrackedGridRef,
    tag: GhosttyPointTag,
    out: *mut GhosttyPointCoordinate,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    if tag != GHOSTTY_POINT_TAG_ACTIVE
        && tag != GHOSTTY_POINT_TAG_VIEWPORT
        && tag != GHOSTTY_POINT_TAG_SCREEN
        && tag != GHOSTTY_POINT_TAG_HISTORY
    {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &*ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal.is_null() {
        return GHOSTTY_NO_VALUE;
    }
    // SAFETY: `tref.terminal` is non-null only while the `TerminalHandle` is live.
    let term_handle = unsafe { &*tref.terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x, _total, scrollback, vp_off)) =
        term_handle.term.tracked_pin_location(tref.pin)
    else {
        return GHOSTTY_NO_VALUE;
    };
    let y = match tag {
        GHOSTTY_POINT_TAG_ACTIVE => {
            if screen_y < scrollback {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - scrollback) as u32
        }
        GHOSTTY_POINT_TAG_VIEWPORT => {
            if screen_y < vp_off {
                return GHOSTTY_NO_VALUE;
            }
            (screen_y - vp_off) as u32
        }
        GHOSTTY_POINT_TAG_SCREEN => screen_y as u32,
        GHOSTTY_POINT_TAG_HISTORY => {
            if screen_y >= scrollback {
                return GHOSTTY_NO_VALUE;
            }
            screen_y as u32
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if !out.is_null() {
        // SAFETY: Caller guarantees `out` is writable.
        unsafe {
            *out = GhosttyPointCoordinate { x, y };
        }
    }
    GHOSTTY_SUCCESS
}

/// Re-anchor an existing tracked grid reference to a new point on the same terminal.
///
/// # Safety
/// `ref_` and `terminal` must be valid live handles when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_tracked_grid_ref_set(
    ref_: GhosttyTrackedGridRef,
    terminal: GhosttyTerminal,
    point: GhosttyPoint,
) -> GhosttyResult {
    if ref_.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is a live `TrackedGridRefHandle`.
    let tref = unsafe { &mut *ref_.cast::<TrackedGridRefHandle>() };
    if tref.terminal != terminal {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `tref.terminal == terminal` and non-null, so `terminal` is live.
    let term_handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let Some((screen_y, x)) = resolve_point_to_screen_y(&term_handle.term, point) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let Some(new_pin) = term_handle.term.track_pin(screen_y, x) else {
        return GHOSTTY_INVALID_VALUE;
    };
    term_handle.term.untrack_pin(tref.pin);
    tref.pin = new_pin;
    GHOSTTY_SUCCESS
}

/// Read the packed cell at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_cell` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_cell(
    ref_: *const GhosttyGridRef,
    out_cell: *mut GhosttyCell,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>` until the next mutating terminal call.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(cell) = page.cell(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_cell.is_null() {
        // SAFETY: Caller guarantees `out_cell` is writable.
        unsafe { *out_cell = cell.raw() };
    }
    GHOSTTY_SUCCESS
}

/// Read the packed row at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_row` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_row(
    ref_: *const GhosttyGridRef,
    out_row: *mut GhosttyRow,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>` until the next mutating terminal call.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(row) = page.row(gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_row.is_null() {
        // SAFETY: Caller guarantees `out_row` is writable.
        unsafe { *out_row = row.raw() };
    }
    GHOSTTY_SUCCESS
}

/// Read the grapheme codepoints at a `GhosttyGridRef` (single codepoint in S1).
///
/// # Safety
/// `ref_` must be valid; `buf` must hold `buf_len` `u32` elements when non-null;
/// `out_written` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_graphemes(
    ref_: *const GhosttyGridRef,
    buf: *mut u32,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if ref_.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(cell) = page.cell(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let cp = cell.cp();
    if cp == 0 {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
        return GHOSTTY_SUCCESS;
    }
    let suffix = page.cell_graphemes(gref.x, gref.y).unwrap_or(&[]);
    let total = 1 + suffix.len();
    if buf.is_null() || buf_len < total {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = total };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `total` `u32` values
    // and `out_written` is writable.
    unsafe {
        *buf = cp;
        if !suffix.is_empty() {
            core::ptr::copy_nonoverlapping(suffix.as_ptr(), buf.add(1), suffix.len());
        }
        *out_written = total;
    }
    GHOSTTY_SUCCESS
}

/// Read the hyperlink URI at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid; `out_written` must be non-null and writable;
/// `buf` must have space for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_hyperlink_uri(
    ref_: *const GhosttyGridRef,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if ref_.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(uri) = page.cell_hyperlink_uri(gref.x, gref.y) else {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
        return GHOSTTY_SUCCESS;
    };
    if buf.is_null() || buf_len < uri.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = uri.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `uri.len()` bytes
    // and `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(uri.as_ptr(), buf, uri.len());
        *out_written = uri.len();
    }
    GHOSTTY_SUCCESS
}

/// Read the `GhosttyStyle` at a `GhosttyGridRef`.
///
/// # Safety
/// `ref_` must be valid and non-stale; `out_style` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_grid_ref_style(
    ref_: *const GhosttyGridRef,
    out_style: *mut GhosttyStyle,
) -> GhosttyResult {
    if ref_.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `ref_` is valid.
    let gref = unsafe { &*ref_ };
    if gref.node.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `gref.node` points to a live `Box<Page>`.
    let page = unsafe { &*gref.node.cast::<Page>() };
    let Some(style) = page.cell_style(gref.x, gref.y) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if !out_style.is_null() {
        // SAFETY: Caller guarantees `out_style` is writable.
        unsafe { *out_style = style_to_c(style) };
    }
    GHOSTTY_SUCCESS
}

/// Return the terminal display width of a Unicode codepoint (3-stage LUT, ADR-0006).
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_unicode_codepoint_width(cp: u32) -> u8 {
    nd7term::unicode::codepoint_width(cp)
}

/// Measure the first grapheme cluster in `cps[0..len]` and optionally write its display width.
///
/// # Safety
/// When `len > 0` and `cps` is non-null, `cps` must point to `len` readable `u32` elements.
/// When `width` is non-null, it must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_unicode_grapheme_width(
    cps: *const u32,
    len: usize,
    width: *mut u8,
) -> usize {
    if len == 0 || cps.is_null() {
        if !width.is_null() {
            // SAFETY: caller guarantees `width` is writable when non-null.
            unsafe { *width = 0 };
        }
        return 0;
    }
    // SAFETY: caller guarantees `cps` points to `len` readable `u32` values.
    let slice = unsafe { core::slice::from_raw_parts(cps, len) };
    let res = nd7term::unicode::grapheme_width(slice);
    if !width.is_null() {
        // SAFETY: caller guarantees `width` is writable when non-null.
        unsafe { *width = res.width };
    }
    res.len
}

/// Encode a DECRPM mode report (`CSI [?] Ps ; Pm $ y`) into `buf`.
///
/// # Safety
/// `out_written` must be writable when non-null; when `buf` is non-null, it must be writable
/// for at least `buf_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mode_report_encode(
    mode: GhosttyMode,
    state: GhosttyModeReportState,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(report_state) = nd7term::modes::ModeReportState::from_i32(state.0) else {
        return GHOSTTY_INVALID_VALUE;
    };
    let report = nd7term::modes::ModeReport {
        tag: nd7term::modes::ModeTag::from_packed(mode),
        state: report_state,
    };
    let (encoded, len) = report.encode_array();
    if buf.is_null() || buf_len < len {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = len };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` is writable for at least `len` bytes and
    // `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(encoded.as_ptr(), buf, len);
        *out_written = len;
    }
    GHOSTTY_SUCCESS
}

/// Encode a terminal size report (`mode_2048` or `CSI 14/16/18/19 t`) into `buf`.
///
/// # Safety
/// `size` must be readable when non-null; `out_written` must be writable when non-null;
/// `buf` must be writable for at least `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_size_report_encode(
    style: GhosttySizeReportStyle,
    size: *const GhosttySizeReportSize,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() || size.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(report_style) = SizeReportStyle::from_i32(style.0) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `size` is readable.
    let sz = unsafe { *size };
    let encoded = size_report::encode_string(
        report_style,
        SizeReportSize {
            rows: sz.rows,
            columns: sz.columns,
            cell_width: sz.cell_width,
            cell_height: sz.cell_height,
        },
    );
    let bytes = encoded.as_bytes();
    if buf.is_null() || buf_len < bytes.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = bytes.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: Caller guarantees `buf` has space for at least `bytes.len()` bytes
    // and `out_written` is writable.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *out_written = bytes.len();
    }
    GHOSTTY_SUCCESS
}

/// Set a terminal option (`NULL` value restores the option's default).
///
/// # Safety
/// `terminal` must be valid when non-null; `value` must point to the documented type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_set(
    terminal: GhosttyTerminal,
    option: GhosttyTerminalOption,
    value: *const c_void,
) -> GhosttyResult {
    if option.0 < 0 || option.0 > GHOSTTY_TERMINAL_OPT_RESIZE_WINDOW.0 {
        return GHOSTTY_UNSUPPORTED;
    }
    if option == GHOSTTY_TERMINAL_OPT_INVALID || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };

    match option {
        GHOSTTY_TERMINAL_OPT_USERDATA => {
            handle.cbs.userdata = value.cast_mut();
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_WRITE_PTY => {
            handle.cbs.write_pty = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalWritePtyFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalWritePtyFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_BELL => {
            handle.cbs.bell = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalBellFn` function pointer.
                let cb =
                    unsafe { core::mem::transmute::<*const c_void, GhosttyTerminalBellFn>(value) };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_ENQUIRY => {
            handle.cbs.enquiry = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalEnquiryFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalEnquiryFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_XTVERSION => {
            handle.cbs.xtversion = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalXtversionFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalXtversionFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES => {
            handle.cbs.device_attributes = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalDeviceAttributesFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalDeviceAttributesFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_COLOR_SCHEME => {
            handle.cbs.color_scheme = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalColorSchemeFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalColorSchemeFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_SIZE => {
            handle.cbs.size = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalSizeFn` function pointer.
                let cb =
                    unsafe { core::mem::transmute::<*const c_void, GhosttyTerminalSizeFn>(value) };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_RENDER_HOLD => {
            handle.cbs.render_hold = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalRenderHoldFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalRenderHoldFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_RESIZE_WINDOW => {
            handle.cbs.resize_window = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalResizeWindowFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalResizeWindowFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_TITLE_CHANGED => {
            handle.cbs.title_changed = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalTitleChangedFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalTitleChangedFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_PWD_CHANGED => {
            handle.cbs.pwd_changed = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalPwdChangedFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalPwdChangedFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_RESET => {
            handle.cbs.reset = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalResetFn` function pointer.
                let cb =
                    unsafe { core::mem::transmute::<*const c_void, GhosttyTerminalResetFn>(value) };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION => {
            handle.cbs.desktop_notification = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalDesktopNotificationFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalDesktopNotificationFn>(
                        value,
                    )
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_PROGRESS_REPORT => {
            handle.cbs.progress_report = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalProgressReportFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalProgressReportFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_PROGRAM_STATUS => {
            handle.cbs.program_status = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalProgramStatusFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalProgramStatusFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_SEMANTIC_PROMPT => {
            handle.cbs.semantic_prompt = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalSemanticPromptFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalSemanticPromptFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE => {
            handle.cbs.unknown_sequence = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalUnknownSequenceFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalUnknownSequenceFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_UNKNOWN_MAX_BYTES => {
            let max_bytes = if value.is_null() {
                0
            } else {
                // SAFETY: `UNKNOWN_MAX_BYTES` takes `*const usize`.
                unsafe { *value.cast::<usize>() }
            };
            handle.term.set_unknown_max_bytes(max_bytes);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_TITLE => {
            if value.is_null() {
                handle.term.set_title("");
            } else {
                // SAFETY: `TITLE` takes `*const GhosttyString`.
                let s = unsafe { *value.cast::<GhosttyString>() };
                if s.len == 0 {
                    handle.term.set_title("");
                } else if s.ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                } else {
                    // SAFETY: Caller guarantees `s.ptr` is readable for `s.len` bytes.
                    let slice = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
                    let text = String::from_utf8_lossy(slice);
                    handle.term.set_title(&text);
                }
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_PWD => {
            if value.is_null() {
                handle.term.set_pwd("");
            } else {
                // SAFETY: `PWD` takes `*const GhosttyString`.
                let s = unsafe { *value.cast::<GhosttyString>() };
                if s.len == 0 {
                    handle.term.set_pwd("");
                } else if s.ptr.is_null() {
                    return GHOSTTY_INVALID_VALUE;
                } else {
                    // SAFETY: Caller guarantees `s.ptr` is readable for `s.len` bytes.
                    let slice = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
                    let text = String::from_utf8_lossy(slice);
                    handle.term.set_pwd(&text);
                }
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_TITLE_REPORT => {
            let enabled = if value.is_null() {
                false
            } else {
                // SAFETY: `TITLE_REPORT` takes `*const bool`.
                unsafe { *value.cast::<bool>() }
            };
            handle.term.set_title_report_enabled(enabled);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_TERMINFO_NAME => {
            if value.is_null() {
                let _ = handle.term.set_terminfo_name(None);
                return GHOSTTY_SUCCESS;
            }
            // SAFETY: `TERMINFO_NAME` takes `*const GhosttyString`.
            let s = unsafe { *value.cast::<GhosttyString>() };
            if s.len == 0 {
                let _ = handle.term.set_terminfo_name(None);
                return GHOSTTY_SUCCESS;
            }
            if s.ptr.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: Caller guarantees `s.ptr` is readable for `s.len` bytes.
            let slice = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
            let Ok(name) = core::str::from_utf8(slice) else {
                return GHOSTTY_INVALID_VALUE;
            };
            if !handle.term.set_terminfo_name(Some(name)) {
                return GHOSTTY_INVALID_VALUE;
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_REPORT => {
            let enabled = if value.is_null() {
                false
            } else {
                // SAFETY: `XT_CHECKSUM_REPORT` takes `*const bool`.
                unsafe { *value.cast::<bool>() }
            };
            handle.term.set_xt_checksum_report(enabled);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_EXTENSION => {
            let bits = if value.is_null() {
                0u8
            } else {
                // SAFETY: `XT_CHECKSUM_EXTENSION` takes `*const u8`.
                unsafe { *value.cast::<u8>() }
            };
            if !handle.term.set_default_xt_checksum(bits) {
                return GHOSTTY_INVALID_VALUE;
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE => {
            handle.cbs.clipboard_write = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalClipboardWriteFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalClipboardWriteFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ => {
            handle.cbs.clipboard_read = if value.is_null() {
                None
            } else {
                // SAFETY: Caller passes a `GhosttyTerminalClipboardReadFn` function pointer.
                let cb = unsafe {
                    core::mem::transmute::<*const c_void, GhosttyTerminalClipboardReadFn>(value)
                };
                Some(cb)
            };
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE_MAX_BYTES => {
            let max_bytes = if value.is_null() {
                DEFAULT_CLIPBOARD_WRITE_MAX_BYTES
            } else {
                // SAFETY: `CLIPBOARD_WRITE_MAX_BYTES` takes `*const usize`.
                unsafe { *value.cast::<usize>() }
            };
            handle.term.set_clipboard_write_max_bytes(max_bytes);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL => {
            let enabled = if value.is_null() {
                false
            } else {
                // SAFETY: `GLYPH_PROTOCOL` takes `*const bool`.
                unsafe { *value.cast::<bool>() }
            };
            handle.term.set_glyph_protocol(enabled);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_SELECTION => {
            if value.is_null() {
                handle.term.clear_selection();
                return GHOSTTY_SUCCESS;
            }
            // SAFETY: `SELECTION` takes `*const GhosttySelection`.
            let c_sel = unsafe { &*value.cast::<GhosttySelection>() };
            let Some(sel) = selection_from_c(&handle.term, c_sel) else {
                return GHOSTTY_INVALID_VALUE;
            };
            if !handle.term.set_selection(sel) {
                return GHOSTTY_INVALID_VALUE;
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE => {
            let shape = if value.is_null() {
                CursorStyle::Default
            } else {
                // SAFETY: `DEFAULT_CURSOR_STYLE` takes `*const GhosttyCursorStyle`.
                match unsafe { *value.cast::<GhosttyCursorStyle>() } {
                    GHOSTTY_CURSOR_STYLE_BAR => CursorStyle::SteadyBar,
                    GHOSTTY_CURSOR_STYLE_BLOCK => CursorStyle::SteadyBlock,
                    GHOSTTY_CURSOR_STYLE_UNDERLINE => CursorStyle::SteadyUnderline,
                    GHOSTTY_CURSOR_STYLE_BLOCK_HOLLOW => CursorStyle::SteadyBlock,
                    _ => return GHOSTTY_INVALID_VALUE,
                }
            };
            handle.term.set_default_cursor_shape(shape);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_BLINK => {
            let blink = if value.is_null() {
                false
            } else {
                // SAFETY: `DEFAULT_CURSOR_BLINK` takes `*const bool`.
                unsafe { *value.cast::<bool>() }
            };
            handle.term.set_default_cursor_blink(blink);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_MODE => {
            if value.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: `MODE` takes `*const GhosttyTerminalModeConfig`.
            let cfg = unsafe { *value.cast::<GhosttyTerminalModeConfig>() };
            let Some(mode) = ModeTag::from_packed(cfg.mode).to_mode() else {
                return GHOSTTY_INVALID_VALUE;
            };
            handle.term.set_mode_bit(mode, cfg.value);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_MODE_DEFAULT => {
            if value.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: `MODE_DEFAULT` takes `*const GhosttyTerminalModeConfig`.
            let cfg = unsafe { *value.cast::<GhosttyTerminalModeConfig>() };
            let Some(mode) = ModeTag::from_packed(cfg.mode).to_mode() else {
                return GHOSTTY_INVALID_VALUE;
            };
            if !default_configurable(mode) {
                return GHOSTTY_INVALID_VALUE;
            }
            handle.term.set_mode_default(mode, cfg.value);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES => {
            let max_bytes = if value.is_null() {
                Some(DEFAULT_MAX_SCROLLBACK_BYTES)
            } else {
                // SAFETY: `SCROLLBACK_MAX_BYTES` takes `*const usize`.
                let v = unsafe { *value.cast::<usize>() };
                if v == usize::MAX { None } else { Some(v) }
            };
            handle.term.set_scrollback_max_bytes(max_bytes);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES => {
            let max_lines = if value.is_null() {
                None
            } else {
                // SAFETY: `SCROLLBACK_MAX_LINES` takes `*const usize`.
                let v = unsafe { *value.cast::<usize>() };
                if v == usize::MAX { None } else { Some(v) }
            };
            handle.term.set_scrollback_max_lines(max_lines);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_RESIZE_PULL_SCROLLBACK => {
            let pull = if value.is_null() {
                true
            } else {
                // SAFETY: `RESIZE_PULL_SCROLLBACK` takes `*const bool`.
                unsafe { *value.cast::<bool>() }
            };
            handle.term.set_resize_pull_scrollback(pull);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES => {
            let max_bytes = if value.is_null() {
                0
            } else {
                // SAFETY: `CONTINUATION_MAX_BYTES` takes `*const usize`.
                unsafe { *value.cast::<usize>() }
            };
            handle.term.set_continuation_max_bytes(max_bytes);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND => {
            let color = if value.is_null() {
                None
            } else {
                // SAFETY: `COLOR_FOREGROUND` takes `*const GhosttyColorRgb`.
                Some(rgb_from_c(unsafe { *value.cast::<GhosttyColorRgb>() }))
            };
            handle.term.set_default_foreground(color);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND => {
            let color = if value.is_null() {
                None
            } else {
                // SAFETY: `COLOR_BACKGROUND` takes `*const GhosttyColorRgb`.
                Some(rgb_from_c(unsafe { *value.cast::<GhosttyColorRgb>() }))
            };
            handle.term.set_default_background(color);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_COLOR_CURSOR => {
            let color = if value.is_null() {
                None
            } else {
                // SAFETY: `COLOR_CURSOR` takes `*const GhosttyColorRgb`.
                Some(rgb_from_c(unsafe { *value.cast::<GhosttyColorRgb>() }))
            };
            handle.term.set_default_cursor(color);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_TERMINAL_OPT_COLOR_PALETTE => {
            let pal = if value.is_null() {
                None
            } else {
                let mut p: Palette = DEFAULT_PALETTE;
                let src = value.cast::<GhosttyColorRgb>();
                for (i, dst) in p.iter_mut().enumerate() {
                    // SAFETY: `COLOR_PALETTE` takes a pointer to 256 `GhosttyColorRgb` entries.
                    *dst = rgb_from_c(unsafe { *src.add(i) });
                }
                Some(p)
            };
            handle.term.set_default_palette(pal);
            GHOSTTY_SUCCESS
        }
        _ => GHOSTTY_UNSUPPORTED,
    }
}

/// Feed VT bytes until one of the requested `boundaries` is reached.
///
/// # Safety
/// `out` must point to a `GhosttyTerminalWriteStop` with `size` initialized;
/// `data` must be readable for `len` bytes when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_vt_write_until(
    terminal: GhosttyTerminal,
    data: *const u8,
    len: usize,
    boundaries: u32,
    out: *mut GhosttyTerminalWriteStop,
) -> GhosttyResult {
    if out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end = core::mem::offset_of!(GhosttyTerminalWriteStop, byte) + size_of::<u8>();
    // SAFETY: Caller guarantees `out` points to storage with at least `size_of::<usize>()` bytes.
    let out_size = unsafe { (*out).size };
    if out_size < base_end {
        return GHOSTTY_INVALID_VALUE;
    }
    let write_len = out_size.min(size_of::<GhosttyTerminalWriteStop>());

    // Zero output fields while preserving caller's `size` field and any trailing bytes.
    let zeroed = GhosttyTerminalWriteStop {
        size: out_size,
        consumed: 0,
        reached: 0,
        kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
        introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
        end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
        byte: 0,
    };
    // SAFETY: `out` has at least `write_len` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(
            (&zeroed as *const GhosttyTerminalWriteStop).cast::<u8>(),
            out.cast::<u8>(),
            write_len,
        );
    }

    if terminal.is_null() || (data.is_null() && len > 0) {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(requested) = BoundarySet::from_bits(boundaries) else {
        return GHOSTTY_INVALID_VALUE;
    };
    if requested.is_empty() {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let input: &[u8] = if len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `data` is readable for `len` bytes.
        unsafe { core::slice::from_raw_parts(data, len) }
    };

    let stop_opt = if handle.cbs.has_any() || handle.allocator.is_some() {
        let mut effects = CAbiEffects {
            terminal,
            cbs: handle.cbs,
            allocator: handle.allocator,
            vt_processing_error: &mut handle.vt_processing_error,
        };
        handle
            .term
            .feed_until_with_effects(input, requested, &mut effects)
    } else {
        handle.term.feed_until(input, requested)
    };
    let Some(stop) = stop_opt else {
        let mut res = zeroed;
        res.consumed = len;
        // SAFETY: `out` has at least `write_len` writable bytes.
        unsafe {
            ptr::copy_nonoverlapping(
                (&res as *const GhosttyTerminalWriteStop).cast::<u8>(),
                out.cast::<u8>(),
                write_len,
            );
        }
        return GHOSTTY_NO_VALUE;
    };

    let mut res = zeroed;
    res.consumed = stop.consumed;
    res.reached = stop.reached.bits();
    if let Some(st) = stop.start {
        res.kind = match st.kind {
            StringKind::Apc => GHOSTTY_TERMINAL_STRING_KIND_APC,
            StringKind::Dcs => GHOSTTY_TERMINAL_STRING_KIND_DCS,
            StringKind::Osc => GHOSTTY_TERMINAL_STRING_KIND_OSC,
        };
        res.introducer = match st.introducer {
            Introducer::Esc => GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
            Introducer::C1 => GHOSTTY_TERMINAL_STRING_INTRODUCER_C1,
        };
        res.byte = st.byte;
    }
    // When a single byte both ends one string and starts another, the end's kind wins.
    if let Some(en) = stop.end {
        res.kind = match en.kind {
            StringKind::Apc => GHOSTTY_TERMINAL_STRING_KIND_APC,
            StringKind::Dcs => GHOSTTY_TERMINAL_STRING_KIND_DCS,
            StringKind::Osc => GHOSTTY_TERMINAL_STRING_KIND_OSC,
        };
        res.end = match en.reason {
            EndReason::StEsc => GHOSTTY_TERMINAL_STRING_END_ST_ESC,
            EndReason::StC1 => GHOSTTY_TERMINAL_STRING_END_ST_C1,
            EndReason::Cancelled => GHOSTTY_TERMINAL_STRING_END_CANCELLED,
            EndReason::Aborted => GHOSTTY_TERMINAL_STRING_END_ABORTED,
            EndReason::Bel => GHOSTTY_TERMINAL_STRING_END_BEL,
        };
        res.byte = en.byte;
    }

    // SAFETY: `out` has at least `write_len` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(
            (&res as *const GhosttyTerminalWriteStop).cast::<u8>(),
            out.cast::<u8>(),
            write_len,
        );
    }
    GHOSTTY_SUCCESS
}

/// Write the terminal's normalized replay-safe continuation to a `GhosttyWriter`.
///
/// # Safety
/// `terminal` must be valid when non-null; `writer.write` must be a valid callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_write(
    terminal: GhosttyTerminal,
    writer: GhosttyWriter,
) -> GhosttyResult {
    let Some(write_fn) = writer.write else {
        return GHOSTTY_INVALID_VALUE;
    };
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Invoking caller-supplied writer callback with borrowed slice.
    let ok = unsafe { write_fn(writer.userdata, bytes.as_ptr(), bytes.len()) };
    if ok {
        GHOSTTY_SUCCESS
    } else {
        GHOSTTY_IO_ERROR
    }
}

/// Write the terminal's normalized replay-safe continuation into a caller buffer
/// (or query required length when `buf` is NULL and `buf_len == 0`).
///
/// # Safety
/// `out_written` must be non-null and writable; `buf` must be writable for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_buf(
    terminal: GhosttyTerminal,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_written` is writable.
    unsafe { *out_written = 0 };
    if (buf.is_null() && buf_len != 0) || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: Caller guarantees `out_written` is writable.
    unsafe { *out_written = bytes.len() };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    if buf.is_null() || buf_len < bytes.len() {
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: `buf` has at least `bytes.len()` writable bytes and does not overlap `bytes`.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
    }
    GHOSTTY_SUCCESS
}

/// Allocate and return the terminal's normalized replay-safe continuation
/// (freed with `ghostty_free`).
///
/// # Safety
/// `out_ptr` and `out_len` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_continuation_alloc(
    terminal: GhosttyTerminal,
    allocator: *const GhosttyAllocator,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> GhosttyResult {
    if out_ptr.is_null() || out_len.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `out_ptr` and `out_len` are writable.
    unsafe {
        *out_ptr = ptr::null_mut();
        *out_len = 0;
    }
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let Some(bytes) = handle.term.continuation_bytes() else {
        return GHOSTTY_INVALID_VALUE;
    };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Forwarding allocator to `ghostty_alloc`.
    let dst = unsafe { ghostty_alloc(allocator, bytes.len()) };
    if dst.is_null() {
        return GHOSTTY_OUT_OF_MEMORY;
    }
    // SAFETY: `dst` points to `bytes.len()` freshly allocated writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        *out_ptr = dst;
        *out_len = bytes.len();
    }
    GHOSTTY_SUCCESS
}
