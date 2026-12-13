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
