//! `GhosttyFormatter` C ABI implementation backed by `nd7term`.
//!
//! Translated from Ghostty's `src/terminal/c/formatter.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::ptr;

use nd7term::formatter::{Format, FormatterOptions, format_terminal};
use nd7term::selection::Selection;

use crate::core_api::ghostty_alloc;
use crate::selection_api::{selection_from_c, selection_to_c};
use crate::terminal_api::TerminalHandle;
use crate::types::*;

struct FormatterHandle {
    terminal: *const TerminalHandle,
    emit: GhosttyFormatterFormat,
    unwrap: bool,
    trim: bool,
    selection: Option<Selection>,
    extras: GhosttyFormatterExtras,
}

impl FormatterHandle {
    fn render_bytes(&self) -> Result<Vec<u8>, GhosttyResult> {
        let emit = match self.emit {
            GHOSTTY_FORMATTER_FORMAT_PLAIN => Format::Plain,
            GHOSTTY_FORMATTER_FORMAT_VT => Format::Vt,
            GHOSTTY_FORMATTER_FORMAT_HTML => Format::Html,
            _ => return Err(GHOSTTY_INVALID_VALUE),
        };
        // SAFETY: `ghostty_formatter_terminal_new` requires the terminal to outlive the formatter.
        let handle = unsafe { &*self.terminal };
        let opts = FormatterOptions {
            emit,
            unwrap: self.unwrap,
            trim: self.trim,
            selection: self.selection,
            extras: self.extras,
            foreground: None,
            background: None,
            palette: None,
        };
        Ok(format_terminal(&handle.term, &opts))
    }
}

/// Create a formatter for a terminal's active screen.
///
/// # Safety
/// `formatter` must be writable and `terminal` must outlive the created formatter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_terminal_new(
    _allocator: *const GhosttyAllocator,
    formatter: *mut GhosttyFormatter,
    terminal: GhosttyTerminal,
) -> GhosttyResult {
    if formatter.is_null() || terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    let boxed = Box::new(FormatterHandle {
        terminal: terminal.cast::<TerminalHandle>(),
        emit: GHOSTTY_FORMATTER_FORMAT_PLAIN,
        unwrap: false,
        trim: true,
        selection: None,
        extras: GHOSTTY_FORMATTER_EXTRAS_DEFAULT,
    });
    let raw = Box::into_raw(boxed).cast::<GhosttyFormatterImpl>();
    // SAFETY: Caller guarantees `formatter` is writable.
    unsafe { *formatter = raw };
    GHOSTTY_SUCCESS
}

/// Set a formatter option (`NULL` value restores the option's default).
///
/// # Safety
/// `formatter` must be valid; `value` must point to the documented type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_set(
    formatter: GhosttyFormatter,
    option: GhosttyFormatterOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_FORMATTER_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_FORMATTER_OPT_EMIT
        | GHOSTTY_FORMATTER_OPT_UNWRAP
        | GHOSTTY_FORMATTER_OPT_TRIM
        | GHOSTTY_FORMATTER_OPT_SELECTION
        | GHOSTTY_FORMATTER_OPT_EXTRAS => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if formatter.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `formatter` is a live `FormatterHandle`.
    let f = unsafe { &mut *formatter.cast::<FormatterHandle>() };

    // SAFETY: Caller guarantees `value` points to the option's documented type when non-null.
    unsafe {
        match option {
            GHOSTTY_FORMATTER_OPT_EMIT => {
                if value.is_null() {
                    f.emit = GHOSTTY_FORMATTER_FORMAT_PLAIN;
                } else {
                    let v = *value.cast::<GhosttyFormatterFormat>();
                    if v != GHOSTTY_FORMATTER_FORMAT_PLAIN
                        && v != GHOSTTY_FORMATTER_FORMAT_VT
                        && v != GHOSTTY_FORMATTER_FORMAT_HTML
                    {
                        return GHOSTTY_INVALID_VALUE;
                    }
                    f.emit = v;
                }
            }
            GHOSTTY_FORMATTER_OPT_UNWRAP => {
                f.unwrap = if value.is_null() {
                    false
                } else {
                    *value.cast::<bool>()
                };
            }
            GHOSTTY_FORMATTER_OPT_TRIM => {
                f.trim = if value.is_null() {
                    true
                } else {
                    *value.cast::<bool>()
                };
            }
            GHOSTTY_FORMATTER_OPT_EXTRAS => {
                if value.is_null() {
                    f.extras = GHOSTTY_FORMATTER_EXTRAS_DEFAULT;
                } else {
                    let bits = *value.cast::<GhosttyFormatterExtras>();
                    if (bits & !GHOSTTY_FORMATTER_EXTRAS_ALL) != 0 {
                        return GHOSTTY_INVALID_VALUE;
                    }
                    f.extras = bits;
                }
            }
            GHOSTTY_FORMATTER_OPT_SELECTION => {
                if value.is_null() {
                    f.selection = None;
                } else {
                    let c_sel = &*value.cast::<GhosttySelection>();
                    let term_handle = &*f.terminal;
                    let Some(sel) = selection_from_c(&term_handle.term, c_sel) else {
                        return GHOSTTY_INVALID_VALUE;
                    };
                    f.selection = Some(sel);
                }
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Read a formatter option.
///
/// # Safety
/// `formatter` must be valid; `out` must point to storage matching `option`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_get(
    formatter: GhosttyFormatter,
    option: GhosttyFormatterOption,
    out: *mut c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_FORMATTER_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_FORMATTER_OPT_EMIT
        | GHOSTTY_FORMATTER_OPT_UNWRAP
        | GHOSTTY_FORMATTER_OPT_TRIM
        | GHOSTTY_FORMATTER_OPT_SELECTION
        | GHOSTTY_FORMATTER_OPT_EXTRAS => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if formatter.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `formatter` is a live `FormatterHandle`.
    let f = unsafe { &*formatter.cast::<FormatterHandle>() };

    // SAFETY: Caller guarantees `out` points to storage of the documented type.
    unsafe {
        match option {
            GHOSTTY_FORMATTER_OPT_EMIT => *out.cast::<GhosttyFormatterFormat>() = f.emit,
            GHOSTTY_FORMATTER_OPT_UNWRAP => *out.cast::<bool>() = f.unwrap,
            GHOSTTY_FORMATTER_OPT_TRIM => *out.cast::<bool>() = f.trim,
            GHOSTTY_FORMATTER_OPT_EXTRAS => *out.cast::<GhosttyFormatterExtras>() = f.extras,
            GHOSTTY_FORMATTER_OPT_SELECTION => {
                let Some(sel) = f.selection else {
                    return GHOSTTY_NO_VALUE;
                };
                let term_handle = &*f.terminal;
                let Some(c_sel) = selection_to_c(&term_handle.term, sel) else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttySelection>() = c_sel;
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Stream formatted output to a `GhosttyWriter`.
///
/// # Safety
/// `formatter` must be valid and `writer.write` must be a valid callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format(
    formatter: GhosttyFormatter,
    writer: GhosttyWriter,
) -> GhosttyResult {
    let Some(write_fn) = writer.write else {
        return GHOSTTY_INVALID_VALUE;
    };
    if formatter.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `formatter` is a live `FormatterHandle`.
    let f = unsafe { &*formatter.cast::<FormatterHandle>() };
    let bytes = match f.render_bytes() {
        Ok(b) => b,
        Err(e) => return e,
    };
    if bytes.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Calling caller-supplied writer callback with valid borrowed slice.
    let ok = unsafe { write_fn(writer.userdata, bytes.as_ptr(), bytes.len()) };
    if ok {
        GHOSTTY_SUCCESS
    } else {
        GHOSTTY_IO_ERROR
    }
}

/// Format into a caller-provided buffer (or query required size when `buf` is NULL).
///
/// # Safety
/// `formatter` must be valid; `buf` must have `buf_len` writable bytes when non-null;
/// `out_written` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format_buf(
    formatter: GhosttyFormatter,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if formatter.is_null() || out_written.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `formatter` is a live `FormatterHandle`.
    let f = unsafe { &*formatter.cast::<FormatterHandle>() };
    let bytes = match f.render_bytes() {
        Ok(b) => b,
        Err(e) => return e,
    };
    if bytes.is_empty() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
        return GHOSTTY_SUCCESS;
    }
    if buf.is_null() || buf_len < bytes.len() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = bytes.len() };
        return GHOSTTY_OUT_OF_SPACE;
    }
    // SAFETY: `buf` has at least `bytes.len()` writable bytes and does not overlap `bytes`.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *out_written = bytes.len();
    }
    GHOSTTY_SUCCESS
}

/// Format into a newly allocated buffer (freed with `ghostty_free`).
///
/// # Safety
/// `formatter` must be valid; `out_ptr` and `out_len` must be non-null and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_format_alloc(
    formatter: GhosttyFormatter,
    allocator: *const GhosttyAllocator,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> GhosttyResult {
    if formatter.is_null() || out_ptr.is_null() || out_len.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `formatter` is a live `FormatterHandle`.
    let f = unsafe { &*formatter.cast::<FormatterHandle>() };
    let bytes = match f.render_bytes() {
        Ok(b) => b,
        Err(e) => return e,
    };
    if bytes.is_empty() {
        // SAFETY: Caller guarantees `out_ptr` and `out_len` are writable.
        unsafe {
            *out_ptr = ptr::null_mut();
            *out_len = 0;
        }
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Forwarding `allocator` to `ghostty_alloc`.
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

/// Free a formatter instance.
///
/// # Safety
/// `formatter` must be NULL or a live handle returned by `ghostty_formatter_terminal_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_formatter_free(formatter: GhosttyFormatter) {
    if formatter.is_null() {
        return;
    }
    // SAFETY: `formatter` was allocated by `Box::into_raw` in `ghostty_formatter_terminal_new`.
    let _ = unsafe { Box::from_raw(formatter.cast::<FormatterHandle>()) };
}
