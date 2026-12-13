//! Focus, paste, key, and mouse input encoding C ABI implementations backed by `nd7term`.
//!
//! Translated from Ghostty's `src/terminal/c/{focus,paste,key_event,key_encode,mouse_event,mouse_encode}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::{c_char, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;

use nd7term::action::Mode;
use nd7term::clipboard::is_text_mime;
use nd7term::focus::{self, FocusEvent};
use nd7term::grid::{MouseEventMode, MouseFormat};
use nd7term::mouse::{
    MouseAction, MouseButton, MouseEncoder, MouseEncoderSize, MouseEvent, MousePosition,
};
use nd7term::paste::{self, KITTY_OTP_LEN, PasteOptions};

use crate::core_api::{fill_random_secure, ghostty_alloc, ghostty_free};
use crate::terminal_api::{TerminalHandle, sized_input_check};
use crate::types::*;

/// Encode a terminal focus event (`ESC [ I` / `ESC [ O`).
///
/// # Safety
/// `out_written` must be valid writable storage; when `buf` is non-null, it must be
/// writable for `buf_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_focus_encode(
    event: GhosttyFocusEvent,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let ev = match event {
        GHOSTTY_FOCUS_GAINED => FocusEvent::Gained,
        GHOSTTY_FOCUS_LOST => FocusEvent::Lost,
        _ => return GHOSTTY_INVALID_VALUE,
    };
    let encoded = focus::encode(ev);
    // SAFETY: Caller guarantees `out_written` is valid writable storage.
    unsafe { *out_written = encoded.len() };
    if buf.is_null() || buf_len < encoded.len() {
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: `buf` is non-null and `buf_len >= encoded.len()`.
    unsafe { ptr::copy_nonoverlapping(encoded.as_ptr(), buf, encoded.len()) };
    GHOSTTY_SUCCESS
}

/// Conservative paste safety check (returns `false` on `\r`, `\n`, or `\x1b[201~`).
///
/// # Safety
/// When `data` is non-null, it must be readable for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_paste_is_safe(data: *const c_char, len: usize) -> bool {
    if data.is_null() || len == 0 {
        return true;
    }
    // SAFETY: Caller guarantees `data` is readable for `len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(data.cast::<u8>(), len) };
    paste::is_safe(slice)
}

/// Encode paste bytes in place (stripping unsafe xterm control bytes and applying
/// bracketed framing or LF->CR conversion) into `buf`.
///
/// # Safety
/// `out_written` must be valid writable storage; `data` (if non-null) must be writable
/// for `data_len` bytes; `buf` (if non-null) must be writable for `buf_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_paste_encode(
    data: *mut c_char,
    data_len: usize,
    bracketed: bool,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let slice: &mut [u8] = if data.is_null() || data_len == 0 {
        &mut []
    } else {
        // SAFETY: Caller guarantees `data` is writable for `data_len` bytes.
        unsafe { core::slice::from_raw_parts_mut(data.cast::<u8>(), data_len) }
    };
    let segments = paste::encode_in_place(slice, PasteOptions { bracketed });
    let total = segments[0].len() + segments[1].len() + segments[2].len();
    // SAFETY: Caller guarantees `out_written` is valid writable storage.
    unsafe { *out_written = total };
    if total == 0 {
        return GHOSTTY_SUCCESS;
    }
    if buf.is_null() || buf_len < total {
        return GHOSTTY_OUT_OF_SPACE;
    }
    let mut offset = 0usize;
    for seg in segments {
        if !seg.is_empty() {
            // SAFETY: `buf` is non-null and `offset + seg.len() <= total <= buf_len`.
            unsafe { ptr::copy_nonoverlapping(seg.as_ptr(), buf.add(offset), seg.len()) };
            offset += seg.len();
        }
    }
    GHOSTTY_SUCCESS
}

struct PasteSink {
    buf: Vec<u8>,
    allocator: Option<GhosttyAllocator>,
    write_failed: bool,
}

unsafe extern "C" fn paste_sink_write(userdata: *mut c_void, data: *const u8, len: usize) -> bool {
    if userdata.is_null() {
        return false;
    }
    // SAFETY: `userdata` points to the stack-pinned `PasteSink` in `ghostty_terminal_paste`.
    let sink = unsafe { &mut *userdata.cast::<PasteSink>() };
    if sink.write_failed {
        return false;
    }
    if len == 0 {
        return true;
    }
    if data.is_null() {
        sink.write_failed = true;
        return false;
    }
    if let Some(alloc) = sink.allocator {
        // SAFETY: Probing caller-installed terminal allocator for OOM behavior.
        let p = unsafe { ghostty_alloc(&alloc, len) };
        if p.is_null() {
            sink.write_failed = true;
            return false;
        }
        // SAFETY: Freeing the probe allocation returned by `ghostty_alloc`.
        unsafe { ghostty_free(&alloc, p, len) };
    }
    // SAFETY: Caller guarantees `data` is readable for `len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(data, len) };
    sink.buf.extend_from_slice(slice);
    true
}

fn generate_kitty_otp() -> Option<[u8; KITTY_OTP_LEN]> {
    let mut raw = [0u8; KITTY_OTP_LEN * 4];
    for _ in 0..8 {
        if !fill_random_secure(&mut raw) {
            return None;
        }
        if let Some(otp) = paste::otp_from_random(&raw) {
            return Some(otp);
        }
    }
    None
}

/// Paste into a terminal according to its active modes (Kitty mode 5522 paste events,
/// DEC mode 2004 bracketed paste, or plain unbracketed paste).
///
/// # Safety
/// `terminal` must be a valid `GhosttyTerminal`, `req` a valid sized `GhosttyPaste` pointer,
/// and `out_pasted` either NULL or valid writable `bool` storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_terminal_paste(
    terminal: GhosttyTerminal,
    req: *const GhosttyPaste,
    out_pasted: *mut bool,
) -> GhosttyResult {
    if terminal.is_null() || req.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let base_end = offset_of!(GhosttyPaste, allow_unsafe) + size_of::<bool>();
    // SAFETY: Caller passes a sized `GhosttyPaste` pointer.
    if !unsafe { sized_input_check(req, base_end) } {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let location = unsafe { ptr::read(ptr::addr_of!((*req).location)) };
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let source = unsafe { ptr::read(ptr::addr_of!((*req).source)) };
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let mimes_ptr = unsafe { ptr::read(ptr::addr_of!((*req).mimes)) };
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let mimes_len = unsafe { ptr::read(ptr::addr_of!((*req).mimes_len)) };
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let reader = unsafe { ptr::read(ptr::addr_of!((*req).reader)) };
    // SAFETY: `sized_input_check` verified all fields through `allow_unsafe` are readable.
    let allow_unsafe = unsafe { ptr::read(ptr::addr_of!((*req).allow_unsafe)) };

    let is_clipboard = match source {
        GHOSTTY_PASTE_SOURCE_CLIPBOARD => true,
        GHOSTTY_PASTE_SOURCE_TEXT => false,
        _ => return GHOSTTY_INVALID_VALUE,
    };

    // SAFETY: `terminal` is a non-null `TerminalHandle` pointer.
    let handle = unsafe { &mut *terminal.cast::<TerminalHandle>() };
    let Some(write_pty) = handle.cbs.write_pty else {
        return GHOSTTY_INVALID_VALUE;
    };

    let c_mimes: &[GhosttyString] = if !mimes_ptr.is_null() && mimes_len > 0 {
        // SAFETY: Caller guarantees `mimes_ptr` is readable for `mimes_len` entries.
        unsafe { core::slice::from_raw_parts(mimes_ptr, mimes_len) }
    } else {
        &[]
    };

    if !c_mimes.is_empty() && reader.read.is_none() {
        return GHOSTTY_INVALID_VALUE;
    }

    let mut mimes: Vec<&[u8]> = Vec::with_capacity(c_mimes.len());
    for m in c_mimes {
        let s = if !m.ptr.is_null() && m.len > 0 {
            // SAFETY: Caller guarantees `m.ptr` is readable for `m.len` bytes.
            unsafe { core::slice::from_raw_parts(m.ptr, m.len) }
        } else {
            &[]
        };
        mimes.push(s);
    }

    // Mode 5522 Kitty paste event when source is clipboard and clipboard_read is installed.
    if is_clipboard
        && handle.term.get_mode(Mode::KittyPasteEvents)
        && handle.cbs.clipboard_read.is_some()
    {
        let Some(otp) = generate_kitty_otp() else {
            return GHOSTTY_IO_ERROR;
        };
        let primary = location != GHOSTTY_CLIPBOARD_LOCATION_STANDARD;
        let encoded = handle.term.record_kitty_paste_event(primary, &otp, &mimes);
        // SAFETY: Invoking registered `write_pty` callback with valid encoded buffer.
        unsafe {
            write_pty(
                terminal,
                handle.cbs.userdata,
                encoded.as_ptr(),
                encoded.len(),
            )
        };
        if !out_pasted.is_null() {
            // SAFETY: Caller guarantees `out_pasted` is valid writable storage.
            unsafe { *out_pasted = true };
        }
        return GHOSTTY_SUCCESS;
    }

    // Otherwise find the first text MIME representation and read it on demand.
    let Some(text_mime) = mimes.iter().copied().find(|m| is_text_mime(m)) else {
        if !out_pasted.is_null() {
            // SAFETY: Caller guarantees `out_pasted` is valid writable storage.
            unsafe { *out_pasted = false };
        }
        return GHOSTTY_SUCCESS;
    };

    let Some(read_fn) = reader.read else {
        return GHOSTTY_INVALID_VALUE;
    };
    let mut sink = PasteSink {
        buf: Vec::new(),
        allocator: handle.allocator,
        write_failed: false,
    };
    let c_mime = GhosttyString {
        ptr: if text_mime.is_empty() {
            ptr::null()
        } else {
            text_mime.as_ptr()
        },
        len: text_mime.len(),
    };
    let c_writer = GhosttyWriter {
        write: Some(paste_sink_write),
        userdata: (&mut sink as *mut PasteSink).cast(),
    };
    // SAFETY: Invoking caller-supplied `GhosttyMimeReader` callback with stack-pinned `sink`.
    let read_ok = unsafe { read_fn(reader.userdata, c_mime, c_writer) };
    if sink.write_failed {
        return GHOSTTY_OUT_OF_MEMORY;
    }
    if !read_ok {
        return GHOSTTY_IO_ERROR;
    }
    if sink.buf.is_empty() {
        if !out_pasted.is_null() {
            // SAFETY: Caller guarantees `out_pasted` is valid writable storage.
            unsafe { *out_pasted = false };
        }
        return GHOSTTY_SUCCESS;
    }

    let opts = PasteOptions {
        bracketed: handle.term.get_mode(Mode::BracketedPaste),
    };
    if !allow_unsafe && !paste::is_safe_with(&sink.buf, opts) {
        return GHOSTTY_REJECTED;
    }

    let mut out = Vec::new();
    paste::encode_into(&sink.buf, opts, &mut out);
    // SAFETY: Invoking registered `write_pty` callback with valid encoded paste bytes.
    unsafe { write_pty(terminal, handle.cbs.userdata, out.as_ptr(), out.len()) };
    if !out_pasted.is_null() {
        // SAFETY: Caller guarantees `out_pasted` is valid writable storage.
        unsafe { *out_pasted = true };
    }
    GHOSTTY_SUCCESS
}

// ===========================================================================
// Mouse event & mouse encoder C ABI
// ===========================================================================

struct MouseEventHandle {
    event: MouseEvent,
}

struct MouseEncoderHandle {
    encoder: MouseEncoder,
}

fn mouse_action_from_c(action: GhosttyMouseAction) -> Option<MouseAction> {
    match action {
        GHOSTTY_MOUSE_ACTION_PRESS => Some(MouseAction::Press),
        GHOSTTY_MOUSE_ACTION_RELEASE => Some(MouseAction::Release),
        GHOSTTY_MOUSE_ACTION_MOTION => Some(MouseAction::Motion),
        _ => None,
    }
}

fn mouse_action_to_c(action: MouseAction) -> GhosttyMouseAction {
    match action {
        MouseAction::Press => GHOSTTY_MOUSE_ACTION_PRESS,
        MouseAction::Release => GHOSTTY_MOUSE_ACTION_RELEASE,
        MouseAction::Motion => GHOSTTY_MOUSE_ACTION_MOTION,
    }
}

fn mouse_button_from_c(btn: GhosttyMouseButton) -> Option<MouseButton> {
    match btn {
        GHOSTTY_MOUSE_BUTTON_UNKNOWN => Some(MouseButton::Unknown),
        GHOSTTY_MOUSE_BUTTON_LEFT => Some(MouseButton::Left),
        GHOSTTY_MOUSE_BUTTON_RIGHT => Some(MouseButton::Right),
        GHOSTTY_MOUSE_BUTTON_MIDDLE => Some(MouseButton::Middle),
        GHOSTTY_MOUSE_BUTTON_FOUR => Some(MouseButton::Four),
        GHOSTTY_MOUSE_BUTTON_FIVE => Some(MouseButton::Five),
        GHOSTTY_MOUSE_BUTTON_SIX => Some(MouseButton::Six),
        GHOSTTY_MOUSE_BUTTON_SEVEN => Some(MouseButton::Seven),
        GHOSTTY_MOUSE_BUTTON_EIGHT => Some(MouseButton::Eight),
        GHOSTTY_MOUSE_BUTTON_NINE => Some(MouseButton::Nine),
        GHOSTTY_MOUSE_BUTTON_TEN => Some(MouseButton::Ten),
        GHOSTTY_MOUSE_BUTTON_ELEVEN => Some(MouseButton::Eleven),
        _ => None,
    }
}

fn mouse_button_to_c(btn: MouseButton) -> GhosttyMouseButton {
    match btn {
        MouseButton::Unknown => GHOSTTY_MOUSE_BUTTON_UNKNOWN,
        MouseButton::Left => GHOSTTY_MOUSE_BUTTON_LEFT,
        MouseButton::Right => GHOSTTY_MOUSE_BUTTON_RIGHT,
        MouseButton::Middle => GHOSTTY_MOUSE_BUTTON_MIDDLE,
        MouseButton::Four => GHOSTTY_MOUSE_BUTTON_FOUR,
        MouseButton::Five => GHOSTTY_MOUSE_BUTTON_FIVE,
        MouseButton::Six => GHOSTTY_MOUSE_BUTTON_SIX,
        MouseButton::Seven => GHOSTTY_MOUSE_BUTTON_SEVEN,
        MouseButton::Eight => GHOSTTY_MOUSE_BUTTON_EIGHT,
        MouseButton::Nine => GHOSTTY_MOUSE_BUTTON_NINE,
        MouseButton::Ten => GHOSTTY_MOUSE_BUTTON_TEN,
        MouseButton::Eleven => GHOSTTY_MOUSE_BUTTON_ELEVEN,
    }
}

fn mouse_tracking_from_c(mode: GhosttyMouseTrackingMode) -> Option<MouseEventMode> {
    match mode {
        GHOSTTY_MOUSE_TRACKING_NONE => Some(MouseEventMode::None),
        GHOSTTY_MOUSE_TRACKING_X10 => Some(MouseEventMode::X10),
        GHOSTTY_MOUSE_TRACKING_NORMAL => Some(MouseEventMode::Normal),
        GHOSTTY_MOUSE_TRACKING_BUTTON => Some(MouseEventMode::Button),
        GHOSTTY_MOUSE_TRACKING_ANY => Some(MouseEventMode::Any),
        _ => None,
    }
}

fn mouse_format_from_c(fmt: GhosttyMouseFormat) -> Option<MouseFormat> {
    match fmt {
        GHOSTTY_MOUSE_FORMAT_X10 => Some(MouseFormat::X10),
        GHOSTTY_MOUSE_FORMAT_UTF8 => Some(MouseFormat::Utf8),
        GHOSTTY_MOUSE_FORMAT_SGR => Some(MouseFormat::Sgr),
        GHOSTTY_MOUSE_FORMAT_URXVT => Some(MouseFormat::Urxvt),
        GHOSTTY_MOUSE_FORMAT_SGR_PIXELS => Some(MouseFormat::SgrPixels),
        _ => None,
    }
}

/// Allocate a new mouse event handle.
///
/// # Safety
/// `event` must be a valid writable pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_new(
    _allocator: *const GhosttyAllocator,
    event: *mut GhosttyMouseEvent,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let handle = Box::new(MouseEventHandle {
        event: MouseEvent::default(),
    });
    // SAFETY: Caller guarantees `event` is valid writable storage.
    unsafe { *event = Box::into_raw(handle).cast() };
    GHOSTTY_SUCCESS
}

/// Free a mouse event handle (NULL is a no-op).
///
/// # Safety
/// `event` must be NULL or a handle returned by `ghostty_mouse_event_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_free(event: GhosttyMouseEvent) {
    if event.is_null() {
        return;
    }
    // SAFETY: `event` was allocated with `Box::into_raw` in `ghostty_mouse_event_new`.
    unsafe { drop(Box::from_raw(event.cast::<MouseEventHandle>())) };
}

/// Set the action on a mouse event.
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_action(
    event: GhosttyMouseEvent,
    action: GhosttyMouseAction,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(act) = mouse_action_from_c(action) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: `event` is non-null and valid.
    unsafe { (*event.cast::<MouseEventHandle>()).event.action = act };
    GHOSTTY_SUCCESS
}

/// Get the action from a mouse event (returns `PRESS` if NULL).
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_action(
    event: GhosttyMouseEvent,
) -> GhosttyMouseAction {
    if event.is_null() {
        return GHOSTTY_MOUSE_ACTION_PRESS;
    }
    // SAFETY: `event` is non-null and valid.
    mouse_action_to_c(unsafe { (*event.cast::<MouseEventHandle>()).event.action })
}

/// Set the button on a mouse event.
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_button(
    event: GhosttyMouseEvent,
    button: GhosttyMouseButton,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let Some(btn) = mouse_button_from_c(button) else {
        return GHOSTTY_INVALID_VALUE;
    };
    // SAFETY: `event` is non-null and valid.
    unsafe { (*event.cast::<MouseEventHandle>()).event.button = Some(btn) };
    GHOSTTY_SUCCESS
}

/// Clear the button on a mouse event.
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_clear_button(
    event: GhosttyMouseEvent,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `event` is non-null and valid.
    unsafe { (*event.cast::<MouseEventHandle>()).event.button = None };
    GHOSTTY_SUCCESS
}

/// Get the button from a mouse event (`GHOSTTY_NO_VALUE` if unset, leaving `out_button` untouched).
///
/// # Safety
/// `event` must be NULL or valid; `out_button` must be valid writable storage when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_button(
    event: GhosttyMouseEvent,
    out_button: *mut GhosttyMouseButton,
) -> GhosttyResult {
    if event.is_null() || out_button.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `event` is non-null and valid.
    let Some(btn) = (unsafe { (*event.cast::<MouseEventHandle>()).event.button }) else {
        return GHOSTTY_NO_VALUE;
    };
    // SAFETY: `out_button` is non-null and valid writable storage.
    unsafe { *out_button = mouse_button_to_c(btn) };
    GHOSTTY_SUCCESS
}

/// Set keyboard modifiers on a mouse event.
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_mods(
    event: GhosttyMouseEvent,
    mods: GhosttyMods,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `event` is non-null and valid.
    unsafe { (*event.cast::<MouseEventHandle>()).event.mods = mods };
    GHOSTTY_SUCCESS
}

/// Get keyboard modifiers from a mouse event (returns `0` if NULL).
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_mods(event: GhosttyMouseEvent) -> GhosttyMods {
    if event.is_null() {
        return 0;
    }
    // SAFETY: `event` is non-null and valid.
    unsafe { (*event.cast::<MouseEventHandle>()).event.mods }
}

/// Set surface-space position on a mouse event.
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_set_position(
    event: GhosttyMouseEvent,
    position: GhosttyMousePosition,
) -> GhosttyResult {
    if event.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `event` is non-null and valid.
    unsafe {
        (*event.cast::<MouseEventHandle>()).event.pos = MousePosition {
            x: position.x,
            y: position.y,
        };
    }
    GHOSTTY_SUCCESS
}

/// Get surface-space position from a mouse event (returns `(0, 0)` if NULL).
///
/// # Safety
/// `event` must be NULL or a valid `GhosttyMouseEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_event_get_position(
    event: GhosttyMouseEvent,
) -> GhosttyMousePosition {
    if event.is_null() {
        return GhosttyMousePosition { x: 0.0, y: 0.0 };
    }
    // SAFETY: `event` is non-null and valid.
    let p = unsafe { (*event.cast::<MouseEventHandle>()).event.pos };
    GhosttyMousePosition { x: p.x, y: p.y }
}

/// Allocate a new mouse encoder handle.
///
/// # Safety
/// `encoder` must be valid writable storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_new(
    _allocator: *const GhosttyAllocator,
    encoder: *mut GhosttyMouseEncoder,
) -> GhosttyResult {
    if encoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let handle = Box::new(MouseEncoderHandle {
        encoder: MouseEncoder::new(),
    });
    // SAFETY: Caller guarantees `encoder` is valid writable storage.
    unsafe { *encoder = Box::into_raw(handle).cast() };
    GHOSTTY_SUCCESS
}

/// Free a mouse encoder handle (NULL is a no-op).
///
/// # Safety
/// `encoder` must be NULL or a handle returned by `ghostty_mouse_encoder_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_free(encoder: GhosttyMouseEncoder) {
    if encoder.is_null() {
        return;
    }
    // SAFETY: `encoder` was allocated with `Box::into_raw` in `ghostty_mouse_encoder_new`.
    unsafe { drop(Box::from_raw(encoder.cast::<MouseEncoderHandle>())) };
}

/// Set an option on a mouse encoder (NULL `value` resets that option to its default).
///
/// # Safety
/// `encoder` must be valid when non-null; `value` must point to the documented type for `option`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_set(
    encoder: GhosttyMouseEncoder,
    option: GhosttyMouseEncoderOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_MOUSE_ENCODER_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_MOUSE_ENCODER_OPT_EVENT
        | GHOSTTY_MOUSE_ENCODER_OPT_FORMAT
        | GHOSTTY_MOUSE_ENCODER_OPT_SIZE
        | GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED
        | GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if encoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `encoder` is non-null and valid.
    let enc = unsafe { &mut (*encoder.cast::<MouseEncoderHandle>()).encoder };

    if value.is_null() {
        match option {
            GHOSTTY_MOUSE_ENCODER_OPT_EVENT => enc.set_event_mode(MouseEventMode::None),
            GHOSTTY_MOUSE_ENCODER_OPT_FORMAT => enc.set_format(MouseFormat::X10),
            GHOSTTY_MOUSE_ENCODER_OPT_SIZE => {
                enc.set_size(MouseEncoderSize::default());
            }
            GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED => enc.set_any_button_pressed(false),
            GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL => enc.set_track_last_cell(false),
            _ => unreachable!(),
        }
        return GHOSTTY_SUCCESS;
    }

    match option {
        GHOSTTY_MOUSE_ENCODER_OPT_EVENT => {
            // SAFETY: Caller guarantees `value` points to `GhosttyMouseTrackingMode`.
            let raw = unsafe { *value.cast::<GhosttyMouseTrackingMode>() };
            let Some(mode) = mouse_tracking_from_c(raw) else {
                return GHOSTTY_INVALID_VALUE;
            };
            enc.set_event_mode(mode);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_MOUSE_ENCODER_OPT_FORMAT => {
            // SAFETY: Caller guarantees `value` points to `GhosttyMouseFormat`.
            let raw = unsafe { *value.cast::<GhosttyMouseFormat>() };
            let Some(fmt) = mouse_format_from_c(raw) else {
                return GHOSTTY_INVALID_VALUE;
            };
            enc.set_format(fmt);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_MOUSE_ENCODER_OPT_SIZE => {
            let sz_ptr = value.cast::<GhosttyMouseEncoderSize>();
            let base_end = offset_of!(GhosttyMouseEncoderSize, padding_left) + size_of::<u32>();
            // SAFETY: Caller passes a sized `GhosttyMouseEncoderSize` pointer.
            if !unsafe { sized_input_check(sz_ptr, base_end) } {
                return GHOSTTY_INVALID_VALUE;
            }
            // SAFETY: `sized_input_check` verified all fields through `padding_left` are readable.
            let sz = unsafe {
                MouseEncoderSize {
                    screen_width: ptr::read(ptr::addr_of!((*sz_ptr).screen_width)),
                    screen_height: ptr::read(ptr::addr_of!((*sz_ptr).screen_height)),
                    cell_width: ptr::read(ptr::addr_of!((*sz_ptr).cell_width)),
                    cell_height: ptr::read(ptr::addr_of!((*sz_ptr).cell_height)),
                    padding_top: ptr::read(ptr::addr_of!((*sz_ptr).padding_top)),
                    padding_bottom: ptr::read(ptr::addr_of!((*sz_ptr).padding_bottom)),
                    padding_right: ptr::read(ptr::addr_of!((*sz_ptr).padding_right)),
                    padding_left: ptr::read(ptr::addr_of!((*sz_ptr).padding_left)),
                }
            };
            if !enc.set_size(sz) {
                return GHOSTTY_INVALID_VALUE;
            }
            GHOSTTY_SUCCESS
        }
        GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED => {
            // SAFETY: Caller guarantees `value` points to `bool`.
            enc.set_any_button_pressed(unsafe { *value.cast::<bool>() });
            GHOSTTY_SUCCESS
        }
        GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL => {
            // SAFETY: Caller guarantees `value` points to `bool`.
            enc.set_track_last_cell(unsafe { *value.cast::<bool>() });
            GHOSTTY_SUCCESS
        }
        _ => unreachable!(),
    }
}

/// Synchronize mouse tracking mode and format from a terminal.
///
/// # Safety
/// `encoder` and `terminal` must be valid handles when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_set_from_terminal(
    encoder: GhosttyMouseEncoder,
    terminal: GhosttyTerminal,
) -> GhosttyResult {
    if encoder.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Both `encoder` and `terminal` are non-null and valid.
    let enc = unsafe { &mut (*encoder.cast::<MouseEncoderHandle>()).encoder };
    // SAFETY: `terminal` is non-null and valid.
    let term = unsafe { &(*terminal.cast::<TerminalHandle>()).term };
    enc.set_from_terminal(term);
    GHOSTTY_SUCCESS
}

/// Reset motion deduplication state on a mouse encoder.
///
/// # Safety
/// `encoder` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_reset(
    encoder: GhosttyMouseEncoder,
) -> GhosttyResult {
    if encoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `encoder` is non-null and valid.
    unsafe { (*encoder.cast::<MouseEncoderHandle>()).encoder.reset() };
    GHOSTTY_SUCCESS
}

/// Encode a mouse event into `buf` using `encoder`.
///
/// # Safety
/// `encoder`, `event`, and `out_written` must be valid; `buf` must be writable for `buf_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_mouse_encoder_encode(
    encoder: GhosttyMouseEncoder,
    event: GhosttyMouseEvent,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if encoder.is_null() || event.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: `encoder` is non-null and valid.
    let enc = unsafe { &mut (*encoder.cast::<MouseEncoderHandle>()).encoder };
    // SAFETY: `event` is non-null and valid.
    let ev = unsafe { (*event.cast::<MouseEventHandle>()).event };

    let prev_last_cell = enc.last_cell_snapshot();
    let encoded = enc.encode(&ev);
    // SAFETY: Caller guarantees `out_written` is valid writable storage.
    unsafe { *out_written = encoded.len() };
    if encoded.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    if buf.is_null() || buf_len < encoded.len() {
        enc.restore_last_cell(prev_last_cell);
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: `buf` is non-null and `buf_len >= encoded.len()`.
    unsafe { ptr::copy_nonoverlapping(encoded.as_ptr(), buf, encoded.len()) };
    GHOSTTY_SUCCESS
}
