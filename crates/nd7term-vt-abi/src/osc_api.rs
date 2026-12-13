//! `GhosttyOscParser` C ABI implementation backed by `nd7term::osc`.
//!
//! Translated from Ghostty's `src/terminal/c/osc.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::ptr;

use nd7term::osc::{OscCommand, OscParser, Terminator};

use crate::types::*;

struct OscHandle {
    parser: OscParser,
}

fn command_type_of(cmd: &OscCommand) -> GhosttyOscCommandType {
    match cmd {
        OscCommand::ChangeWindowTitle(_) => GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_TITLE,
        OscCommand::ChangeWindowIcon(_) => GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_ICON,
        OscCommand::ColorOperation { .. } => GHOSTTY_OSC_COMMAND_COLOR_OPERATION,
        OscCommand::SemanticPrompt(_) => GHOSTTY_OSC_COMMAND_SEMANTIC_PROMPT,
        OscCommand::ClipboardContents { .. } => GHOSTTY_OSC_COMMAND_CLIPBOARD_CONTENTS,
        OscCommand::KittyClipboard { .. } => GHOSTTY_OSC_COMMAND_KITTY_CLIPBOARD_PROTOCOL,
        OscCommand::ReportPwd(_) => GHOSTTY_OSC_COMMAND_REPORT_PWD,
        OscCommand::MouseShape(_) => GHOSTTY_OSC_COMMAND_MOUSE_SHAPE,
        OscCommand::ShowDesktopNotification { .. } => GHOSTTY_OSC_COMMAND_SHOW_DESKTOP_NOTIFICATION,
        OscCommand::ProgressReport { .. } => GHOSTTY_OSC_COMMAND_CONEMU_PROGRESS_REPORT,
        OscCommand::HyperlinkStart { .. } => GHOSTTY_OSC_COMMAND_HYPERLINK_START,
        OscCommand::HyperlinkEnd => GHOSTTY_OSC_COMMAND_HYPERLINK_END,
        OscCommand::ProgramStatus { .. } => GHOSTTY_OSC_COMMAND_PROGRAM_STATUS,
        OscCommand::Unknown { .. } => GHOSTTY_OSC_COMMAND_UNKNOWN,
    }
}

/// Allocate a new standalone OSC parser.
///
/// # Safety
/// `parser` must be non-null and writable (or NULL, returning `GHOSTTY_INVALID_VALUE`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_new(
    _allocator: *const GhosttyAllocator,
    parser: *mut GhosttyOscParser,
) -> GhosttyResult {
    if parser.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let handle = Box::new(OscHandle {
        parser: OscParser::new(),
    });
    let raw = Box::into_raw(handle).cast::<GhosttyOscParserImpl>();
    // SAFETY: Caller guarantees `parser` is writable when non-null.
    unsafe { *parser = raw };
    GHOSTTY_SUCCESS
}

/// Free an OSC parser created by `ghostty_osc_new`.
///
/// # Safety
/// `parser` must be NULL or a live handle returned by `ghostty_osc_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_free(parser: GhosttyOscParser) {
    if parser.is_null() {
        return;
    }
    // SAFETY: `parser` was allocated via `Box::into_raw` in `ghostty_osc_new`.
    let _ = unsafe { Box::from_raw(parser.cast::<OscHandle>()) };
}

/// Reset an OSC parser to accept a new sequence.
///
/// # Safety
/// `parser` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_reset(parser: GhosttyOscParser) {
    if parser.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `parser` is a live `OscHandle`.
    let handle = unsafe { &mut *parser.cast::<OscHandle>() };
    handle.parser.reset();
}

/// Feed a single byte into an OSC parser.
///
/// # Safety
/// `parser` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_next(parser: GhosttyOscParser, byte: u8) {
    if parser.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `parser` is a live `OscHandle`.
    let handle = unsafe { &mut *parser.cast::<OscHandle>() };
    handle.parser.next(byte);
}

/// Finalize the current OSC sequence and return a borrowed `GhosttyOscCommand`
/// (valid until the next `reset`, `next`, `end`, or `free` call on `parser`).
///
/// # Safety
/// `parser` must be NULL or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_end(
    parser: GhosttyOscParser,
    terminator: u8,
) -> GhosttyOscCommand {
    if parser.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `parser` is a live `OscHandle`.
    let handle = unsafe { &mut *parser.cast::<OscHandle>() };
    match handle.parser.end(terminator) {
        Some(cmd) => (cmd as *const OscCommand)
            .cast::<GhosttyOscCommandImpl>()
            .cast_mut(),
        None => ptr::null_mut(),
    }
}

/// Configure an OSC parser option (`NULL` value restores the option's default).
///
/// # Safety
/// `parser` must be valid for known options; `value` must point to the documented type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_set(
    parser: GhosttyOscParser,
    option: GhosttyOscOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_OSC_OPT_INVALID => GHOSTTY_INVALID_VALUE,
        GHOSTTY_OSC_OPT_UNKNOWN_MAX_BYTES => {
            if parser.is_null() {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: Caller guarantees `parser` is a live `OscHandle`.
            let handle = unsafe { &mut *parser.cast::<OscHandle>() };
            let max_bytes = if value.is_null() {
                0
            } else {
                // SAFETY: `GHOSTTY_OSC_OPT_UNKNOWN_MAX_BYTES` takes `*const usize`.
                unsafe { *value.cast::<usize>() }
            };
            handle.parser.set_unknown_max_bytes(max_bytes);
            GHOSTTY_SUCCESS
        }
        _ => GHOSTTY_UNSUPPORTED,
    }
}

/// Return the command kind of a `GhosttyOscCommand` (or `GHOSTTY_OSC_COMMAND_INVALID` if NULL).
///
/// # Safety
/// `command` must be NULL or a valid borrowed command from `ghostty_osc_end`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_command_type(
    command: GhosttyOscCommand,
) -> GhosttyOscCommandType {
    if command.is_null() {
        return GHOSTTY_OSC_COMMAND_INVALID;
    }
    // SAFETY: `command` points to `OscHandle.parser.last_command` while borrowed.
    let cmd = unsafe { &*command.cast::<OscCommand>() };
    command_type_of(cmd)
}

/// Extract a typed data field from a `GhosttyOscCommand`.
///
/// # Safety
/// `command` must be valid when non-null; `out` must point to storage matching `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_osc_command_data(
    command: GhosttyOscCommand,
    data: GhosttyOscCommandData,
    out: *mut c_void,
) -> GhosttyResult {
    // Check key validity before checking pointers (matching Ghostty's `c/osc.zig`).
    match data {
        GHOSTTY_OSC_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR
        | GHOSTTY_OSC_DATA_UNKNOWN_CONTENT
        | GHOSTTY_OSC_DATA_UNKNOWN_TRUNCATED
        | GHOSTTY_OSC_DATA_UNKNOWN_TERMINATOR => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if command.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `command` points to a valid borrowed `OscCommand`.
    let cmd = unsafe { &*command.cast::<OscCommand>() };

    // SAFETY: Caller guarantees `out` points to valid writable storage for `data`.
    unsafe {
        match data {
            GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR => match cmd {
                OscCommand::ChangeWindowTitle(bytes) => {
                    *out.cast::<GhosttyString>() = GhosttyString {
                        ptr: bytes.as_ptr(),
                        len: bytes.len(),
                    };
                }
                _ => return GHOSTTY_NO_VALUE,
            },
            GHOSTTY_OSC_DATA_UNKNOWN_CONTENT => match cmd {
                OscCommand::Unknown { content, .. } => {
                    *out.cast::<GhosttyString>() = GhosttyString {
                        ptr: content.as_ptr(),
                        len: content.len(),
                    };
                }
                _ => return GHOSTTY_NO_VALUE,
            },
            GHOSTTY_OSC_DATA_UNKNOWN_TRUNCATED => match cmd {
                OscCommand::Unknown { truncated, .. } => {
                    *out.cast::<bool>() = *truncated;
                }
                _ => return GHOSTTY_NO_VALUE,
            },
            GHOSTTY_OSC_DATA_UNKNOWN_TERMINATOR => match cmd {
                OscCommand::Unknown { terminator, .. } => {
                    *out.cast::<GhosttyOscTerminator>() = match terminator {
                        Terminator::St => GHOSTTY_OSC_TERMINATOR_ST,
                        Terminator::Bel => GHOSTTY_OSC_TERMINATOR_BEL,
                    };
                }
                _ => return GHOSTTY_NO_VALUE,
            },
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}
