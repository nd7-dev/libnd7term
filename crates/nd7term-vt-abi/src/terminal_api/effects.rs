//! C ABI callback bridge (`CCallbacks`, `CAbiEffects`) and clipboard marshalling.
//!
//! Translated from Ghostty's `src/terminal/c/terminal.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use nd7term::action::ResizeWindow;
use nd7term::clipboard::{
    ClipboardLocation, ClipboardReadReply, ClipboardReadRequest, ClipboardWriteReply,
    ClipboardWriteRequest, OwnedClipboardContent,
};
use nd7term::grid::{
    ColorScheme, DeviceAttributes, Effects, ProgramStatusReport, SemanticPromptEvent,
};
use nd7term::osc::{ProgressState, Terminator as OscTerminator};
use nd7term::size_report::Size as SizeReportSize;

use crate::core_api::{ghostty_alloc, ghostty_free};
use crate::types::*;

use super::slice_to_gstr;

/// C ABI callback table stored on each `TerminalHandle`.
#[derive(Clone, Copy)]
pub(crate) struct CCallbacks {
    pub(crate) userdata: *mut c_void,
    pub(crate) write_pty: Option<GhosttyTerminalWritePtyFn>,
    pub(super) bell: Option<GhosttyTerminalBellFn>,
    pub(super) enquiry: Option<GhosttyTerminalEnquiryFn>,
    pub(super) xtversion: Option<GhosttyTerminalXtversionFn>,
    pub(super) device_attributes: Option<GhosttyTerminalDeviceAttributesFn>,
    pub(super) color_scheme: Option<GhosttyTerminalColorSchemeFn>,
    pub(super) size: Option<GhosttyTerminalSizeFn>,
    pub(super) render_hold: Option<GhosttyTerminalRenderHoldFn>,
    pub(super) resize_window: Option<GhosttyTerminalResizeWindowFn>,
    pub(super) title_changed: Option<GhosttyTerminalTitleChangedFn>,
    pub(super) pwd_changed: Option<GhosttyTerminalPwdChangedFn>,
    pub(super) reset: Option<GhosttyTerminalResetFn>,
    pub(super) desktop_notification: Option<GhosttyTerminalDesktopNotificationFn>,
    pub(super) progress_report: Option<GhosttyTerminalProgressReportFn>,
    pub(super) program_status: Option<GhosttyTerminalProgramStatusFn>,
    pub(super) semantic_prompt: Option<GhosttyTerminalSemanticPromptFn>,
    pub(super) unknown_sequence: Option<GhosttyTerminalUnknownSequenceFn>,
    pub(super) clipboard_write: Option<GhosttyTerminalClipboardWriteFn>,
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
    pub(super) fn has_any(&self) -> bool {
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

pub(super) struct CAbiEffects<'a> {
    pub(super) terminal: GhosttyTerminal,
    pub(super) cbs: CCallbacks,
    pub(super) allocator: Option<GhosttyAllocator>,
    pub(super) vt_processing_error: &'a mut bool,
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
