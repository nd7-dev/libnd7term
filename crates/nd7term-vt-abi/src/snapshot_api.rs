//! `GhosttySnapshot` C ABI encoder and incremental decoder implementations
//! backed by `nd7term::snapshot`.
//!
//! Translated from Ghostty's `src/terminal/c/snapshot.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_void;
use core::ptr;

use nd7term::grid::ScreenId;
use nd7term::snapshot::{
    DEFAULT_KITTY_IMAGE_STORAGE_LIMIT, DEFAULT_MAX_CONTINUATION_BYTES, PageProgress,
    SnapshotDecoder, SnapshotError, SnapshotMetadata, SnapshotReader, encode_terminal,
};

use crate::core_api::ghostty_alloc;
use crate::terminal_api::{TerminalHandle, alloc_terminal_handle, ghostty_terminal_free};
use crate::types::*;

#[inline]
fn map_error(e: SnapshotError) -> GhosttyResult {
    match e {
        SnapshotError::InvalidValue => GHOSTTY_INVALID_VALUE,
        SnapshotError::LimitExceeded => GHOSTTY_LIMIT_EXCEEDED,
        SnapshotError::IoError => GHOSTTY_IO_ERROR,
    }
}

#[inline]
fn screen_to_c(s: ScreenId) -> GhosttyTerminalScreen {
    match s {
        ScreenId::Primary => GHOSTTY_TERMINAL_SCREEN_PRIMARY,
        ScreenId::Alternate => GHOSTTY_TERMINAL_SCREEN_ALTERNATE,
    }
}

// ---------------------------------------------------------------------------
// Snapshot encoder exports
// ---------------------------------------------------------------------------

/// Encode `terminal` into a caller-provided buffer (or query required length when `buf` is NULL).
/// Always writes up to `buf_len` bytes into `buf` when non-null (matching Ghostty).
///
/// # Safety
/// `terminal` must be live; `buf` must be writable for `buf_len` bytes when non-null;
/// `out_written` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode_buf(
    terminal: GhosttyTerminal,
    buf: *mut u8,
    buf_len: usize,
    out_written: *mut usize,
) -> GhosttyResult {
    if terminal.is_null() || out_written.is_null() || (buf.is_null() && buf_len > 0) {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is a live `TerminalHandle`.
    let handle = unsafe { &*terminal.cast::<TerminalHandle>() };
    let encoded = match encode_terminal(&handle.term) {
        Ok(b) => b,
        Err(e) => return map_error(e),
    };
    // SAFETY: Caller guarantees `out_written` is writable.
    unsafe { *out_written = encoded.len() };
    if buf.is_null() || buf_len < encoded.len() {
        if !buf.is_null() && buf_len > 0 {
            let n = buf_len.min(encoded.len());
            // SAFETY: `buf` has `buf_len >= n` writable bytes.
            unsafe { ptr::copy_nonoverlapping(encoded.as_ptr(), buf, n) };
        }
        return GHOSTTY_OUT_OF_SPACE;
    }
    if !encoded.is_empty() {
        // SAFETY: `buf` has `buf_len >= encoded.len()` writable bytes.
        unsafe { ptr::copy_nonoverlapping(encoded.as_ptr(), buf, encoded.len()) };
    }
    GHOSTTY_SUCCESS
}

/// Encode `terminal` into a newly allocated buffer (freed with `ghostty_free`).
///
/// # Safety
/// `terminal`, `out_ptr`, and `out_len` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode_alloc(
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
    let encoded = match encode_terminal(&handle.term) {
        Ok(b) => b,
        Err(e) => return map_error(e),
    };
    if encoded.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Forwarding `allocator` to `ghostty_alloc`.
    let dst = unsafe { ghostty_alloc(allocator, encoded.len()) };
    if dst.is_null() {
        return GHOSTTY_OUT_OF_MEMORY;
    }
    // SAFETY: `dst` points to `encoded.len()` freshly allocated writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(encoded.as_ptr(), dst, encoded.len());
        *out_ptr = dst;
        *out_len = encoded.len();
    }
    GHOSTTY_SUCCESS
}

/// Stream a snapshot of `terminal` to a synchronous `GhosttyWriter`.
///
/// # Safety
/// `terminal` must be live; `writer.write` must be a valid callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_encode(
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
    let encoded = match encode_terminal(&handle.term) {
        Ok(b) => b,
        Err(e) => return map_error(e),
    };
    if encoded.is_empty() {
        return GHOSTTY_SUCCESS;
    }
    // SAFETY: Invoking caller-supplied writer callback with borrowed slice.
    let ok = unsafe { write_fn(writer.userdata, encoded.as_ptr(), encoded.len()) };
    if ok {
        GHOSTTY_SUCCESS
    } else {
        GHOSTTY_IO_ERROR
    }
}

// ---------------------------------------------------------------------------
// Snapshot decoder source & state machine
// ---------------------------------------------------------------------------

enum DecoderSource {
    Buffer {
        ptr: *const u8,
        len: usize,
        offset: usize,
    },
    Callback {
        reader: GhosttyReader,
        offset: usize,
    },
}

impl SnapshotReader for DecoderSource {
    fn read_exact_bytes(&mut self, dst: &mut [u8]) -> Result<(), SnapshotError> {
        match self {
            DecoderSource::Buffer { ptr, len, offset } => {
                let end = offset
                    .checked_add(dst.len())
                    .ok_or(SnapshotError::InvalidValue)?;
                if end > *len {
                    return Err(SnapshotError::InvalidValue);
                }
                if !dst.is_empty() {
                    if ptr.is_null() {
                        return Err(SnapshotError::InvalidValue);
                    }
                    // SAFETY: Caller guarantees the buffer stays valid for the decoder's lifetime.
                    let slice = unsafe { core::slice::from_raw_parts(ptr.add(*offset), dst.len()) };
                    dst.copy_from_slice(slice);
                }
                *offset = end;
                Ok(())
            }
            DecoderSource::Callback { reader, offset } => {
                let Some(read_fn) = reader.read else {
                    return Err(SnapshotError::InvalidValue);
                };
                let mut filled = 0usize;
                while filled < dst.len() {
                    let rem = dst.len() - filled;
                    let mut got: u64 = 0;
                    // SAFETY: Invoking caller-supplied reader callback with writable slice.
                    let ok = unsafe {
                        read_fn(reader.userdata, dst.as_mut_ptr().add(filled), rem, &mut got)
                    };
                    if !ok {
                        return Err(SnapshotError::IoError);
                    }
                    if got == 0 || (got as usize) > rem {
                        return Err(SnapshotError::InvalidValue);
                    }
                    filled += got as usize;
                    *offset += got as usize;
                }
                Ok(())
            }
        }
    }

    fn source_offset(&self) -> usize {
        match self {
            DecoderSource::Buffer { offset, .. } | DecoderSource::Callback { offset, .. } => {
                *offset
            }
        }
    }
}

enum DecoderState {
    Configuring,
    History {
        terminal: GhosttyTerminal,
        metadata: SnapshotMetadata,
        progress: Option<PageProgress>,
    },
    Finished(SnapshotMetadata),
    Failed(Option<SnapshotMetadata>),
}

struct SnapshotDecoderHandle {
    source: DecoderSource,
    decoder: SnapshotDecoder,
    state: DecoderState,
    allocator: Option<GhosttyAllocator>,
}

impl SnapshotDecoderHandle {
    fn new(source: DecoderSource, allocator: Option<GhosttyAllocator>) -> Self {
        Self {
            source,
            decoder: SnapshotDecoder::new(),
            state: DecoderState::Configuring,
            allocator,
        }
    }

    fn is_failed(&self) -> bool {
        matches!(self.state, DecoderState::Failed(_))
    }

    fn metadata(&self) -> Option<SnapshotMetadata> {
        match &self.state {
            DecoderState::Configuring => None,
            DecoderState::History { metadata, .. } => Some(*metadata),
            DecoderState::Finished(meta) => Some(*meta),
            DecoderState::Failed(meta) => *meta,
        }
    }

    fn progress(&self) -> Option<PageProgress> {
        match &self.state {
            DecoderState::History { progress, .. } => *progress,
            _ => None,
        }
    }
}

/// Create a snapshot decoder backed by a synchronous `GhosttyReader` callback.
///
/// # Safety
/// `decoder` must be writable when non-null; `reader.read` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_new(
    allocator: *const GhosttyAllocator,
    decoder: *mut GhosttySnapshotDecoder,
    reader: GhosttyReader,
) -> GhosttyResult {
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is writable.
    unsafe { *decoder = ptr::null_mut() };
    if reader.read.is_none() {
        return GHOSTTY_INVALID_VALUE;
    }
    let custom_alloc = if allocator.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `allocator` is readable when non-null.
        let a = unsafe { *allocator };
        if a.vtable.is_null() { None } else { Some(a) }
    };
    let raw = Box::into_raw(Box::new(SnapshotDecoderHandle::new(
        DecoderSource::Callback { reader, offset: 0 },
        custom_alloc,
    )));
    // SAFETY: Caller guarantees `decoder` is writable.
    unsafe { *decoder = raw.cast::<GhosttySnapshotDecoderImpl>() };
    GHOSTTY_SUCCESS
}

/// Create a snapshot decoder backed by a caller-owned byte buffer.
///
/// # Safety
/// `decoder` must be writable when non-null; `ptr` must remain readable for `len` bytes
/// while the decoder is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_new_buf(
    allocator: *const GhosttyAllocator,
    decoder: *mut GhosttySnapshotDecoder,
    ptr_: *const u8,
    len: usize,
) -> GhosttyResult {
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is writable.
    unsafe { *decoder = ptr::null_mut() };
    if ptr_.is_null() && len > 0 {
        return GHOSTTY_INVALID_VALUE;
    }
    let custom_alloc = if allocator.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `allocator` is readable when non-null.
        let a = unsafe { *allocator };
        if a.vtable.is_null() { None } else { Some(a) }
    };
    let raw = Box::into_raw(Box::new(SnapshotDecoderHandle::new(
        DecoderSource::Buffer {
            ptr: ptr_,
            len,
            offset: 0,
        },
        custom_alloc,
    )));
    // SAFETY: Caller guarantees `decoder` is writable.
    unsafe { *decoder = raw.cast::<GhosttySnapshotDecoderImpl>() };
    GHOSTTY_SUCCESS
}

/// Free a snapshot decoder (does not free any terminal already returned to caller).
///
/// # Safety
/// `decoder` must be NULL or a live handle from `ghostty_snapshot_decoder_new[_buf]`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_free(decoder: GhosttySnapshotDecoder) {
    if decoder.is_null() {
        return;
    }
    // SAFETY: `decoder` was allocated by `Box::into_raw`.
    let _ = unsafe { Box::from_raw(decoder.cast::<SnapshotDecoderHandle>()) };
}

/// Configure a decoder option prior to decoding (`NULL` restores the default).
///
/// # Safety
/// `decoder` must be live; `value` must match `option`'s type when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_set(
    decoder: GhosttySnapshotDecoder,
    option: GhosttySnapshotDecoderOption,
    value: *const c_void,
) -> GhosttyResult {
    match option {
        GHOSTTY_SNAPSHOT_DECODER_OPT_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES
        | GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION
        | GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY
        | GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is a live `SnapshotDecoderHandle`.
    let handle = unsafe { &mut *decoder.cast::<SnapshotDecoderHandle>() };
    if !matches!(handle.state, DecoderState::Configuring) {
        return GHOSTTY_INVALID_VALUE;
    }

    // SAFETY: Caller passes payload matching `option` when `value` is non-null.
    unsafe {
        match option {
            GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES => {
                handle.decoder.max_continuation_bytes = if value.is_null() {
                    DEFAULT_MAX_CONTINUATION_BYTES
                } else {
                    *value.cast::<usize>()
                };
            }
            GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION => {
                handle.decoder.retain_continuation = if value.is_null() {
                    false
                } else {
                    *value.cast::<bool>()
                };
            }
            GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY => {
                handle.decoder.compress_history = if value.is_null() {
                    false
                } else {
                    *value.cast::<bool>()
                };
            }
            GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT => {
                handle.decoder.kitty_image_storage_limit = if value.is_null() {
                    DEFAULT_KITTY_IMAGE_STORAGE_LIMIT
                } else {
                    *value.cast::<u64>()
                };
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Query a single data field on `decoder`.
///
/// # Safety
/// `decoder` and `out` must be valid when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_get(
    decoder: GhosttySnapshotDecoder,
    data: GhosttySnapshotDecoderData,
    out: *mut c_void,
) -> GhosttyResult {
    match data {
        GHOSTTY_SNAPSHOT_DECODER_DATA_INVALID => return GHOSTTY_INVALID_VALUE,
        GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES
        | GHOSTTY_SNAPSHOT_DECODER_DATA_SOURCE_OFFSET
        | GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_PRIMARY
        | GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_ALTERNATE
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_SCREEN
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_REMAINING
        | GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION
        | GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY
        | GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_ID
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_FRAME
        | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_BYTES
        | GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_PRIMARY
        | GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_ALTERNATE
        | GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_PRIMARY
        | GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_ALTERNATE => {}
        _ => return GHOSTTY_UNSUPPORTED,
    }
    if decoder.is_null() || out.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is a live `SnapshotDecoderHandle`.
    let handle = unsafe { &*decoder.cast::<SnapshotDecoderHandle>() };

    // SAFETY: Caller guarantees `out` points to writable storage matching `data`.
    unsafe {
        match data {
            GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES => {
                if handle.is_failed() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<usize>() = handle.decoder.max_continuation_bytes;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_SOURCE_OFFSET => {
                if handle.is_failed() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<usize>() = handle.source.source_offset();
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION => {
                if handle.is_failed() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<bool>() = handle.decoder.retain_continuation;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY => {
                if handle.is_failed() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<bool>() = handle.decoder.compress_history;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT => {
                if handle.is_failed() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<u64>() = handle.decoder.kitty_image_storage_limit;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_PRIMARY => {
                let Some(meta) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u64>() = meta.history_rows_primary;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_ALTERNATE => {
                let Some(meta) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                let Some(rows) = meta.history_rows_alternate else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u64>() = rows;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_PRIMARY => {
                let Some(_) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u32>() = 0;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_ALTERNATE => {
                let Some(meta) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                if meta.history_rows_alternate.is_none() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<u32>() = 0;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_PRIMARY => {
                let Some(_) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u64>() = 0;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_ALTERNATE => {
                let Some(meta) = handle.metadata() else {
                    return GHOSTTY_NO_VALUE;
                };
                if meta.history_rows_alternate.is_none() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<u64>() = 0;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND => {
                if handle.progress().is_none() {
                    return GHOSTTY_NO_VALUE;
                }
                *out.cast::<GhosttySnapshotDecoderProgressKind>() =
                    GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_PAGE;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_SCREEN => {
                let Some(p) = handle.progress() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<GhosttyTerminalScreen>() = screen_to_c(p.screen);
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS => {
                let Some(p) = handle.progress() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<usize>() = p.rows;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_REMAINING => {
                let Some(p) = handle.progress() else {
                    return GHOSTTY_NO_VALUE;
                };
                *out.cast::<u32>() = p.remaining;
            }
            GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_ID
            | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_FRAME
            | GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_BYTES => {
                return GHOSTTY_NO_VALUE;
            }
            _ => unreachable!(),
        }
    }
    GHOSTTY_SUCCESS
}

/// Query multiple data fields on `decoder`, stopping at the first error.
///
/// # Safety
/// `keys` and `values` must cover `count` entries; `out_written` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_get_multi(
    decoder: GhosttySnapshotDecoder,
    count: usize,
    keys: *const GhosttySnapshotDecoderData,
    values: *mut *mut c_void,
    out_written: *mut usize,
) -> GhosttyResult {
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = 0 };
    }
    if keys.is_null() || values.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    for i in 0..count {
        // SAFETY: Caller guarantees `keys` and `values` cover `count` entries.
        let (k, v) = unsafe { (*keys.add(i), *values.add(i)) };
        // SAFETY: Forwarding caller-supplied pointers to `ghostty_snapshot_decoder_get`.
        let rc = unsafe { ghostty_snapshot_decoder_get(decoder, k, v) };
        if rc != GHOSTTY_SUCCESS {
            if !out_written.is_null() {
                // SAFETY: Caller guarantees `out_written` is writable.
                unsafe { *out_written = i };
            }
            return rc;
        }
    }
    if !out_written.is_null() {
        // SAFETY: Caller guarantees `out_written` is writable.
        unsafe { *out_written = count };
    }
    GHOSTTY_SUCCESS
}

/// Decode through READY and return a live renderable terminal for incremental history loading.
///
/// # Safety
/// `decoder` must be live; `terminal` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_ready(
    decoder: GhosttySnapshotDecoder,
    terminal: *mut GhosttyTerminal,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is writable.
    unsafe { *terminal = ptr::null_mut() };
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is a live `SnapshotDecoderHandle`.
    let handle = unsafe { &mut *decoder.cast::<SnapshotDecoderHandle>() };
    if !matches!(handle.state, DecoderState::Configuring) {
        return GHOSTTY_INVALID_VALUE;
    }

    let (term, metadata) = match handle.decoder.decode_ready(&mut handle.source) {
        Ok(res) => res,
        Err(e) => {
            handle.state = DecoderState::Failed(None);
            return map_error(e);
        }
    };
    let raw_term = alloc_terminal_handle(term, handle.allocator);
    handle.state = DecoderState::History {
        terminal: raw_term,
        metadata,
        progress: None,
    };
    // SAFETY: Caller guarantees `terminal` is writable.
    unsafe { *terminal = raw_term };
    GHOSTTY_SUCCESS
}

/// Decode and apply the next history page record, or return `GHOSTTY_NO_VALUE` at FINISH.
///
/// # Safety
/// `decoder` must be a live handle whose terminal returned by `ready` is still live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_next(
    decoder: GhosttySnapshotDecoder,
) -> GhosttyResult {
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is a live `SnapshotDecoderHandle`.
    let handle = unsafe { &mut *decoder.cast::<SnapshotDecoderHandle>() };
    let (raw_term, metadata) = match &mut handle.state {
        DecoderState::Finished(_) => return GHOSTTY_NO_VALUE,
        DecoderState::History {
            terminal,
            metadata,
            progress,
        } => {
            *progress = None;
            (*terminal, *metadata)
        }
        _ => return GHOSTTY_INVALID_VALUE,
    };
    if raw_term.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller contract guarantees the terminal returned by `ready` outlives `next`.
    let term_handle = unsafe { &mut *raw_term.cast::<TerminalHandle>() };

    match handle
        .decoder
        .decode_next(&mut handle.source, &mut term_handle.term)
    {
        Ok(Some(p)) => {
            if let DecoderState::History { progress, .. } = &mut handle.state {
                *progress = Some(p);
            }
            GHOSTTY_SUCCESS
        }
        Ok(None) => {
            handle.state = DecoderState::Finished(metadata);
            GHOSTTY_NO_VALUE
        }
        Err(e) => {
            handle.state = DecoderState::Failed(Some(metadata));
            map_error(e)
        }
    }
}

/// Decode and validate an entire snapshot transactionally, returning a complete terminal.
///
/// # Safety
/// `decoder` must be live; `terminal` must be writable when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghostty_snapshot_decoder_decode(
    decoder: GhosttySnapshotDecoder,
    terminal: *mut GhosttyTerminal,
) -> GhosttyResult {
    if terminal.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `terminal` is writable.
    unsafe { *terminal = ptr::null_mut() };
    if decoder.is_null() {
        return GHOSTTY_INVALID_VALUE;
    }
    // SAFETY: Caller guarantees `decoder` is a live `SnapshotDecoderHandle`.
    let handle = unsafe { &mut *decoder.cast::<SnapshotDecoderHandle>() };
    if !matches!(handle.state, DecoderState::Configuring) {
        return GHOSTTY_INVALID_VALUE;
    }

    let (term, metadata) = match handle.decoder.decode_ready(&mut handle.source) {
        Ok(res) => res,
        Err(e) => {
            handle.state = DecoderState::Failed(None);
            return map_error(e);
        }
    };
    let raw_term = alloc_terminal_handle(term, handle.allocator);
    // SAFETY: `raw_term` was freshly allocated above.
    let term_handle = unsafe { &mut *raw_term.cast::<TerminalHandle>() };

    loop {
        match handle
            .decoder
            .decode_next(&mut handle.source, &mut term_handle.term)
        {
            Ok(Some(_)) => {}
            Ok(None) => {
                handle.state = DecoderState::Finished(metadata);
                // SAFETY: Caller guarantees `terminal` is writable.
                unsafe { *terminal = raw_term };
                return GHOSTTY_SUCCESS;
            }
            Err(e) => {
                // SAFETY: Freeing the uncommitted terminal on transactional decode failure.
                unsafe { ghostty_terminal_free(raw_term) };
                handle.state = DecoderState::Failed(Some(metadata));
                return map_error(e);
            }
        }
    }
}
