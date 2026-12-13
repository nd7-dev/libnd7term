//! Mode transitions, VT query responses, OSC 52/1337/5522 clipboard protocol, and `ActionHandler` dispatch.
//!
//! Modelled on Ghostty's `src/terminal/{page,PageList,Screen,Terminal,sgr,style}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{
    Action, ActionHandler, CursorStyle, Margin, Mode, ModifyKeyFormat, ProtectedMode,
    SizeReportStyle as ActionSizeReportStyle,
};
use crate::clipboard::{
    Base64Padding, ClipboardContent, ClipboardLocation, ClipboardReadReply, ClipboardReadRequest,
    ClipboardWriteReply, ClipboardWriteRequest, KITTY_MAX_READ_MIMES, KITTY_TARGETS_MIME,
    KittyClipboardOp, KittyClipboardStatus, KittyGrantDir, KittyMetadata, KittyMetadataParse,
    KittyReadSuccess, KittyResponsePacket, KittyWriteError, KittyWriteState, OwnedClipboardContent,
    base64_decode_strict, base64_encode_into, encode_kitty_read_success, encode_kitty_response,
    is_text_mime,
};
use crate::modes::{ModeReportState, ModeTag};
use crate::osc::Terminator as OscTerminator;
use crate::size_report::{self, Style as SizeReportStyle};

use super::Terminal;
use super::effects::Effects;
use super::page::{HyperlinkEntry, MAX_HYPERLINK_URI_LEN};
use super::types::{MouseEventMode, MouseFormat, MouseShape, SwitchScreenMode};

impl Terminal {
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
    pub(super) fn cursor_report_pos(&self) -> (u16, u16) {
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
            Action::DeviceStatus(status) => self.handle_device_status(status, effects),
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
        encode_kitty_response(
            &mut buf,
            &KittyResponsePacket {
                op,
                status,
                primary: false,
                id,
                mime: None,
                pw: None,
                payload: b"",
                terminator,
            },
        );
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
                let Some(state) = self.kitty_clipboard_write.as_mut() else {
                    return;
                };
                if let Err(err) = state.data(&meta.mime, payload) {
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
                let Some(state) = self.kitty_clipboard_write.as_mut() else {
                    return;
                };
                if state.alias(&meta.mime, payload).is_err() {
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
                    &KittyReadSuccess {
                        primary: meta.loc == ClipboardLocation::Primary,
                        id: &meta.id,
                        pw: None,
                        list,
                        available: &available,
                        contents: &served,
                        terminator,
                    },
                );
                effects.write_pty(&out);
            }
        }
    }
}

pub(super) struct EffectDispatch<'a> {
    pub(super) term: &'a mut Terminal,
    pub(super) effects: &'a mut dyn Effects,
}

impl ActionHandler for EffectDispatch<'_> {
    #[inline(always)]
    fn handle_ascii_byte(&mut self, byte: u8) {
        self.term.print_ascii_byte(byte);
    }

    #[inline(always)]
    fn handle_ascii(&mut self, bytes: &[u8]) {
        self.term.print_ascii_run(bytes);
    }

    #[inline(always)]
    fn handle_ascii_lines(&mut self, bytes: &[u8], first_run: usize) -> usize {
        self.term.print_ascii_lines(bytes, first_run)
    }

    #[inline(always)]
    fn handle_execute(&mut self, byte: u8) {
        match byte {
            0x0D => self.term.carriage_return(),
            0x0A..=0x0C => self.term.linefeed(),
            _ => crate::action::dispatch_execute(byte, self),
        }
    }

    #[inline(always)]
    fn handle_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        self.term.print_utf8_bytes(bytes)
    }

    #[inline(always)]
    fn handle_sgr_semi(&mut self, params: &[u16]) {
        self.term.apply_sgr_semi(params);
    }

    #[inline(always)]
    fn handle_cup(&mut self, row: u16, col: u16) {
        self.term.set_cursor_pos(row, col);
    }

    #[inline]
    fn handle(&mut self, action: Action<'_>) {
        match action {
            Action::Print(ch) => self.term.print_char(ch),
            Action::PrintAscii(bytes) => self.term.print_ascii_run(bytes),
            Action::PrintUtf8(s) => self.term.print_utf8_run(s),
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
    #[inline(always)]
    fn handle_ascii_byte(&mut self, byte: u8) {
        self.print_ascii_byte(byte);
    }

    #[inline(always)]
    fn handle_ascii(&mut self, bytes: &[u8]) {
        self.print_ascii_run(bytes);
    }

    #[inline(always)]
    fn handle_ascii_lines(&mut self, bytes: &[u8], first_run: usize) -> usize {
        self.print_ascii_lines(bytes, first_run)
    }

    #[inline(always)]
    fn handle_execute(&mut self, byte: u8) {
        match byte {
            0x0D => self.carriage_return(),
            0x0A..=0x0C => self.linefeed(),
            _ => crate::action::dispatch_execute(byte, self),
        }
    }

    #[inline(always)]
    fn handle_utf8_bytes(&mut self, bytes: &[u8]) -> usize {
        self.print_utf8_bytes(bytes)
    }

    #[inline(always)]
    fn handle_sgr_semi(&mut self, params: &[u16]) {
        self.apply_sgr_semi(params);
    }

    #[inline(always)]
    fn handle_cup(&mut self, row: u16, col: u16) {
        self.set_cursor_pos(row, col);
    }

    #[inline]
    fn handle(&mut self, action: Action<'_>) {
        match action {
            Action::Print(ch) => self.print_char(ch),
            Action::PrintAscii(bytes) => self.print_ascii_run(bytes),
            Action::PrintUtf8(s) => self.print_utf8_run(s),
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
