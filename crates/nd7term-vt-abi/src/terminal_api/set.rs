//! Terminal option setter (`ghostty_terminal_set`) C ABI.
//!
//! Translated from Ghostty's `src/terminal/c/terminal.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;

use nd7term::action::CursorStyle;
use nd7term::color::{DEFAULT_PALETTE, Palette};
use nd7term::grid::{DEFAULT_CLIPBOARD_WRITE_MAX_BYTES, DEFAULT_MAX_SCROLLBACK_BYTES};
use nd7term::modes::{ModeTag, default_configurable};

use crate::color_api::rgb_from_c;
use crate::selection_api::selection_from_c;
use crate::types::*;

use super::TerminalHandle;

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
