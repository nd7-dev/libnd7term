//! Core non-terminal `libghostty-vt` 1.1.0 C ABI functions.
//!
//! Translated from Ghostty's `src/terminal/c/{allocator,build_info,cell,row,style,sys,types}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::alloc::{Layout, alloc, dealloc};
use std::ffi::{c_char, c_void};
use std::io::Write;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::manifest::manifest_cstr;
use crate::types::*;

const VERSION_STR: &[u8] = b"1.1.0\0";

/// Allocate a byte buffer using `allocator` (or the default allocator if NULL).
///
/// # Safety
/// If `allocator` is non-null, it must point to a valid `GhosttyAllocator`
/// with a non-null `vtable` whose `alloc` function pointer is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_alloc(allocator: *const GhosttyAllocator, len: usize) -> *mut u8 {
    if len == 0 {
        return ptr::null_mut();
    }
    if !allocator.is_null() {
        // SAFETY: Caller guarantees `allocator` is valid when non-null.
        let alloc_ref = unsafe { &*allocator };
        if alloc_ref.vtable.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: Caller guarantees `vtable` is valid when non-null.
        let vtable = unsafe { &*alloc_ref.vtable };
        let Some(alloc_fn) = vtable.alloc else {
            return ptr::null_mut();
        };
        // SAFETY: Calling the user-supplied allocator vtable function with
        // alignment log2 = 0 (1-byte alignment).
        return unsafe { alloc_fn(alloc_ref.ctx, len, 0, 0).cast::<u8>() };
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return ptr::null_mut();
    };
    // SAFETY: `len > 0` and alignment is 1, so `layout` has non-zero size.
    unsafe { alloc(layout) }
}

/// Free a byte buffer previously allocated by `ghostty_alloc` or a `*_alloc` API.
///
/// # Safety
/// `ptr` must be NULL or have been allocated with `allocator` and exact `len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_free(
    allocator: *const GhosttyAllocator,
    ptr_val: *mut u8,
    len: usize,
) {
    if ptr_val.is_null() || len == 0 {
        return;
    }
    if !allocator.is_null() {
        // SAFETY: Caller guarantees `allocator` is valid when non-null.
        let alloc_ref = unsafe { &*allocator };
        if alloc_ref.vtable.is_null() {
            return;
        }
        // SAFETY: Caller guarantees `vtable` is valid when non-null.
        let vtable = unsafe { &*alloc_ref.vtable };
        if let Some(free_fn) = vtable.free {
            // SAFETY: Calling the user-supplied free function with matching len/alignment.
            unsafe { free_fn(alloc_ref.ctx, ptr_val.cast::<c_void>(), len, 0, 0) };
        }
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: Caller guarantees `ptr_val` came from `ghostty_alloc(NULL, len)`.
        unsafe { dealloc(ptr_val, layout) };
    }
}

/// Zero-initialize a sized struct and set its leading `size` field.
///
/// # Safety
/// If `ptr_val` is non-null, it must point to at least `size` writable bytes
/// aligned for `usize` when `size >= size_of::<usize>()`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sized_init(ptr_val: *mut c_void, size: usize) {
    if ptr_val.is_null() || size < core::mem::size_of::<usize>() {
        return;
    }
    // SAFETY: Caller guarantees `ptr_val` is valid for `size` writable bytes.
    unsafe {
        ptr::write_bytes(ptr_val.cast::<u8>(), 0, size);
        ptr_val.cast::<usize>().write_unaligned(size);
    }
}

/// Return the NUL-terminated JSON ABI type manifest for this target.
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_type_json() -> *const c_char {
    manifest_cstr()
}

/// Return the library version as a NUL-terminated C string.
#[unsafe(no_mangle)]
pub extern "C" fn ghostty_version() -> *const c_char {
    VERSION_STR.as_ptr().cast::<c_char>()
}

/// Query a compile-time build configuration value.
///
/// # Safety
/// `out` must point to properly aligned storage of the type documented for `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_build_info(
    data: GhosttyBuildInfo,
    out: *mut c_void,
) -> GhosttyResult {
    match data {
        GHOSTTY_BUILD_INFO_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_BUILD_INFO_SIMD
        | GHOSTTY_BUILD_INFO_KITTY_GRAPHICS
        | GHOSTTY_BUILD_INFO_TMUX_CONTROL_MODE
        | GHOSTTY_BUILD_INFO_OPTIMIZE
        | GHOSTTY_BUILD_INFO_VERSION_STRING
        | GHOSTTY_BUILD_INFO_VERSION_MAJOR
        | GHOSTTY_BUILD_INFO_VERSION_MINOR
        | GHOSTTY_BUILD_INFO_VERSION_PATCH
        | GHOSTTY_BUILD_INFO_VERSION_PRE
        | GHOSTTY_BUILD_INFO_VERSION_BUILD
        | GHOSTTY_BUILD_INFO_FEATURE_SNAPSHOT
        | GHOSTTY_BUILD_INFO_FEATURE_FORMATTER
        | GHOSTTY_BUILD_INFO_FEATURE_SELECTION
        | GHOSTTY_BUILD_INFO_FEATURE_SEARCH
        | GHOSTTY_BUILD_INFO_FEATURE_RENDER_STATE
        | GHOSTTY_BUILD_INFO_FEATURE_INPUT_ENCODE
        | GHOSTTY_BUILD_INFO_FEATURE_COLOR
        | GHOSTTY_BUILD_INFO_FEATURE_GRID_INTROSPECTION
        | GHOSTTY_BUILD_INFO_FEATURE_GLYPH_PROTOCOL => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller guarantees `out` points to valid storage for the queried key.
    unsafe {
        match data {
            GHOSTTY_BUILD_INFO_SIMD
            | GHOSTTY_BUILD_INFO_KITTY_GRAPHICS
            | GHOSTTY_BUILD_INFO_TMUX_CONTROL_MODE
            | GHOSTTY_BUILD_INFO_FEATURE_SNAPSHOT
            | GHOSTTY_BUILD_INFO_FEATURE_SEARCH => {
                *out.cast::<bool>() = false;
            }
            GHOSTTY_BUILD_INFO_FEATURE_INPUT_ENCODE
            | GHOSTTY_BUILD_INFO_FEATURE_COLOR
            | GHOSTTY_BUILD_INFO_FEATURE_GLYPH_PROTOCOL
            | GHOSTTY_BUILD_INFO_FEATURE_SELECTION
            | GHOSTTY_BUILD_INFO_FEATURE_RENDER_STATE => {
                *out.cast::<bool>() = true;
            }
            GHOSTTY_BUILD_INFO_FEATURE_FORMATTER
            | GHOSTTY_BUILD_INFO_FEATURE_GRID_INTROSPECTION => {
                *out.cast::<bool>() = true;
            }
            GHOSTTY_BUILD_INFO_OPTIMIZE => {
                let mode = if cfg!(debug_assertions) {
                    GHOSTTY_OPTIMIZE_DEBUG
                } else {
                    GHOSTTY_OPTIMIZE_RELEASE_FAST
                };
                *out.cast::<GhosttyOptimizeMode>() = mode;
            }
            GHOSTTY_BUILD_INFO_VERSION_STRING => {
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: VERSION_STR.as_ptr(),
                    len: VERSION_STR.len() - 1,
                };
            }
            GHOSTTY_BUILD_INFO_VERSION_MAJOR => *out.cast::<usize>() = 1,
            GHOSTTY_BUILD_INFO_VERSION_MINOR => *out.cast::<usize>() = 1,
            GHOSTTY_BUILD_INFO_VERSION_PATCH => *out.cast::<usize>() = 0,
            GHOSTTY_BUILD_INFO_VERSION_PRE | GHOSTTY_BUILD_INFO_VERSION_BUILD => {
                *out.cast::<GhosttyString>() = GhosttyString {
                    ptr: b"".as_ptr(),
                    len: 0,
                };
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Initialize a `GhosttyStyle` to the default (all zeroes).
///
/// # Safety
/// If `style` is non-null, it must point to writable `GhosttyStyle` storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_style_default(style: *mut GhosttyStyle) {
    if style.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `style` is valid for writing a `GhosttyStyle`.
    unsafe {
        ptr::write_bytes(style, 0, 1);
    }
}

/// Return true if `style` has default colors and no flags set (ignoring `reserved`).
///
/// # Safety
/// If `style` is non-null, it must point to a valid `GhosttyStyle`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_style_is_default(style: *const GhosttyStyle) -> bool {
    if style.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `style` is valid for reading.
    let s = unsafe { &*style };
    s.fg_color.tag == GHOSTTY_STYLE_COLOR_NONE.0 as u8
        && s.bg_color.tag == GHOSTTY_STYLE_COLOR_NONE.0 as u8
        && s.underline_color.tag == GHOSTTY_STYLE_COLOR_NONE.0 as u8
        && (s.flags & 0x07FF) == 0
}

/// Extract a field from a packed 64-bit `GhosttyCell`.
///
/// # Safety
/// `out` must point to properly aligned storage of the type documented for `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_cell_get(
    cell: GhosttyCell,
    data: GhosttyCellData,
    out: *mut c_void,
) -> GhosttyResult {
    match data {
        GHOSTTY_CELL_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_CELL_DATA_CODEPOINT
        | GHOSTTY_CELL_DATA_CONTENT_TAG
        | GHOSTTY_CELL_DATA_WIDE
        | GHOSTTY_CELL_DATA_HAS_TEXT
        | GHOSTTY_CELL_DATA_HAS_STYLING
        | GHOSTTY_CELL_DATA_STYLE_ID
        | GHOSTTY_CELL_DATA_HAS_HYPERLINK
        | GHOSTTY_CELL_DATA_PROTECTED
        | GHOSTTY_CELL_DATA_SEMANTIC_CONTENT
        | GHOSTTY_CELL_DATA_COLOR_PALETTE
        | GHOSTTY_CELL_DATA_COLOR_RGB => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }

    let content_tag = (cell & 0x3) as i32;
    let content = ((cell >> 2) & 0x00FF_FFFF) as u32;
    let style_id = ((cell >> 26) & 0xFFFF) as u16;
    let wide = ((cell >> 42) & 0x3) as i32;
    let protected = ((cell >> 44) & 0x1) != 0;
    let hyperlink = ((cell >> 45) & 0x1) != 0;
    let semantic = ((cell >> 46) & 0x3) as i32;

    // SAFETY: Caller guarantees `out` points to valid storage for the queried key.
    unsafe {
        match data {
            GHOSTTY_CELL_DATA_CODEPOINT => {
                let cp = if content_tag <= 1 {
                    content & 0x001F_FFFF
                } else {
                    0
                };
                *out.cast::<u32>() = cp;
            }
            GHOSTTY_CELL_DATA_CONTENT_TAG => {
                *out.cast::<GhosttyCellContentTag>() = GhosttyCellContentTag(content_tag);
            }
            GHOSTTY_CELL_DATA_WIDE => {
                *out.cast::<GhosttyCellWide>() = GhosttyCellWide(wide);
            }
            GHOSTTY_CELL_DATA_HAS_TEXT => {
                let has_text = content_tag <= 1 && (content & 0x001F_FFFF) != 0;
                *out.cast::<bool>() = has_text;
            }
            GHOSTTY_CELL_DATA_HAS_STYLING => {
                let has_styling = style_id != 0 || content_tag >= 2;
                *out.cast::<bool>() = has_styling;
            }
            GHOSTTY_CELL_DATA_STYLE_ID => {
                *out.cast::<GhosttyStyleId>() = style_id;
            }
            GHOSTTY_CELL_DATA_HAS_HYPERLINK => {
                *out.cast::<bool>() = hyperlink;
            }
            GHOSTTY_CELL_DATA_PROTECTED => {
                *out.cast::<bool>() = protected;
            }
            GHOSTTY_CELL_DATA_SEMANTIC_CONTENT => {
                *out.cast::<GhosttyCellSemanticContent>() = GhosttyCellSemanticContent(semantic);
            }
            GHOSTTY_CELL_DATA_COLOR_PALETTE => {
                if content_tag != GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE.0 {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<GhosttyColorPaletteIndex>() = (content & 0xFF) as u8;
            }
            GHOSTTY_CELL_DATA_COLOR_RGB => {
                if content_tag != GHOSTTY_CELL_CONTENT_BG_COLOR_RGB.0 {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<GhosttyColorRgb>() = GhosttyColorRgb {
                    r: (content & 0xFF) as u8,
                    g: ((content >> 8) & 0xFF) as u8,
                    b: ((content >> 16) & 0xFF) as u8,
                };
            }
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Extract multiple fields from a `GhosttyCell`.
///
/// # Safety
/// `keys` and `values` must be valid arrays of length `count` when `count > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_cell_get_multi(
    cell: GhosttyCell,
    count: usize,
    keys: *const GhosttyCellData,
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
        let res = unsafe { ghostty_cell_get(cell, key, val) };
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

/// Extract a field from a packed 64-bit `GhosttyRow`.
///
/// # Safety
/// `out` must point to properly aligned storage of the type documented for `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_row_get(
    row: GhosttyRow,
    data: GhosttyRowData,
    out: *mut c_void,
) -> GhosttyResult {
    match data {
        GHOSTTY_ROW_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_ROW_DATA_WRAP
        | GHOSTTY_ROW_DATA_WRAP_CONTINUATION
        | GHOSTTY_ROW_DATA_GRAPHEME
        | GHOSTTY_ROW_DATA_STYLED
        | GHOSTTY_ROW_DATA_HYPERLINK
        | GHOSTTY_ROW_DATA_SEMANTIC_PROMPT
        | GHOSTTY_ROW_DATA_KITTY_VIRTUAL_PLACEHOLDER
        | GHOSTTY_ROW_DATA_DIRTY => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller guarantees `out` points to valid storage for the queried key.
    unsafe {
        match data {
            GHOSTTY_ROW_DATA_WRAP => *out.cast::<bool>() = ((row >> 32) & 1) != 0,
            GHOSTTY_ROW_DATA_WRAP_CONTINUATION => *out.cast::<bool>() = ((row >> 33) & 1) != 0,
            GHOSTTY_ROW_DATA_GRAPHEME => *out.cast::<bool>() = ((row >> 34) & 1) != 0,
            GHOSTTY_ROW_DATA_STYLED => *out.cast::<bool>() = ((row >> 35) & 1) != 0,
            GHOSTTY_ROW_DATA_HYPERLINK => *out.cast::<bool>() = ((row >> 36) & 1) != 0,
            GHOSTTY_ROW_DATA_SEMANTIC_PROMPT => {
                *out.cast::<GhosttyRowSemanticPrompt>() =
                    GhosttyRowSemanticPrompt(((row >> 37) & 3) as i32);
            }
            GHOSTTY_ROW_DATA_KITTY_VIRTUAL_PLACEHOLDER => {
                *out.cast::<bool>() = ((row >> 39) & 1) != 0;
            }
            GHOSTTY_ROW_DATA_DIRTY => *out.cast::<bool>() = ((row >> 40) & 1) != 0,
            _ => return GHOSTTY_UNSUPPORTED,
        }
    }
    GHOSTTY_SUCCESS
}

/// Extract multiple fields from a `GhosttyRow`.
///
/// # Safety
/// `keys` and `values` must be valid arrays of length `count` when `count > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_row_get_multi(
    row: GhosttyRow,
    count: usize,
    keys: *const GhosttyRowData,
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
        let res = unsafe { ghostty_row_get(row, key, val) };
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

static SYS_USERDATA: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SYS_RANDOM_SECURE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Fill `buf` with cryptographically secure random bytes via the registered
/// `GHOSTTY_SYS_OPT_RANDOM_SECURE` callback or `/dev/urandom`.
pub(crate) fn fill_random_secure(buf: &mut [u8]) -> bool {
    let cb_ptr = SYS_RANDOM_SECURE.load(Ordering::Acquire);
    if !cb_ptr.is_null() {
        let ud = SYS_USERDATA.load(Ordering::Acquire);
        // SAFETY: `cb_ptr` was installed via `ghostty_sys_set(RANDOM_SECURE, ...)`.
        let cb: GhosttySysRandomSecureFn =
            unsafe { core::mem::transmute::<*mut c_void, GhosttySysRandomSecureFn>(cb_ptr) };
        // SAFETY: `buf` is valid for `buf.len()` writable bytes.
        return unsafe { cb(ud, buf.as_mut_ptr(), buf.len()) };
    }
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open("/dev/urandom") else {
        return false;
    };
    f.read_exact(buf).is_ok()
}

/// Configure a process-global system callback.
///
/// # Safety
/// Caller must invoke at startup before concurrent library use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sys_set(
    option: GhosttySysOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_SYS_OPT_INVALID => GHOSTTY_INVALID_VALUE,
        GHOSTTY_SYS_OPT_USERDATA => {
            SYS_USERDATA.store(value.cast_mut(), Ordering::Release);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_SYS_OPT_RANDOM_SECURE => {
            SYS_RANDOM_SECURE.store(value.cast_mut(), Ordering::Release);
            GHOSTTY_SUCCESS
        }
        GHOSTTY_SYS_OPT_DECODE_PNG | GHOSTTY_SYS_OPT_LOG => GHOSTTY_SUCCESS,
        _ => GHOSTTY_UNSUPPORTED,
    }
}

/// Built-in stderr log callback matching `libghostty-vt`'s format.
///
/// # Safety
/// `scope` must be valid for `scope_len` bytes and `message` for `message_len` bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_sys_log_stderr(
    _userdata: *mut c_void,
    level: GhosttySysLogLevel,
    scope: *const u8,
    scope_len: usize,
    message: *const u8,
    message_len: usize,
) {
    let lvl = match level {
        GHOSTTY_SYS_LOG_LEVEL_ERROR => "error",
        GHOSTTY_SYS_LOG_LEVEL_WARNING => "warn",
        GHOSTTY_SYS_LOG_LEVEL_INFO => "info",
        GHOSTTY_SYS_LOG_LEVEL_DEBUG => "debug",
        _ => "unknown",
    };
    let scope_bytes = if scope.is_null() || scope_len == 0 {
        &[][..]
    } else {
        // SAFETY: Caller guarantees `scope` is valid for `scope_len` bytes.
        unsafe { core::slice::from_raw_parts(scope, scope_len) }
    };
    let msg_bytes = if message.is_null() || message_len == 0 {
        &[][..]
    } else {
        // SAFETY: Caller guarantees `message` is valid for `message_len` bytes.
        unsafe { core::slice::from_raw_parts(message, message_len) }
    };
    let mut err = std::io::stderr().lock();
    let _ = if scope_bytes.is_empty() {
        writeln!(err, "[{lvl}]: {}", String::from_utf8_lossy(msg_bytes))
    } else {
        writeln!(
            err,
            "[{lvl}]({}): {}",
            String::from_utf8_lossy(scope_bytes),
            String::from_utf8_lossy(msg_bytes),
        )
    };
}
