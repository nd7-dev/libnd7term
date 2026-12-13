//! Terminal C ABI conformance tests translated from Ghostty's
//! `src/terminal/c/terminal.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::{c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use std::cell::{Cell, RefCell};

use nd7term_vt_abi::types::*;

use crate::ffi;
use crate::ratchet::Case;

const DEFAULT_CONTINUATION_MAX_BYTES: usize = 0;
const KITTY_CLIPBOARD_MAX_WRITE_SIZE: usize = 64 * 1024 * 1024;
const MAX_TERMINFO_NAME_BYTES: usize = 128;

// ---------------------------------------------------------------------------
// RAII guards and common helpers
// ---------------------------------------------------------------------------

struct TermGuard(GhosttyTerminal);

impl TermGuard {
    fn new(cols: u16, rows: u16) -> Self {
        let mut term: GhosttyTerminal = ptr::null_mut();
        // SAFETY: `term` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut term, cols, rows) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert!(!term.is_null());
        Self(term)
    }

    fn raw(&self) -> GhosttyTerminal {
        self.0
    }

    fn vt_write(&self, data: &[u8]) {
        // SAFETY: `self.0` is a live terminal and `data` is a valid byte slice.
        unsafe { ffi::ghostty_terminal_vt_write(self.0, data.as_ptr(), data.len()) };
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ghostty_terminal_new` and is freed once.
            unsafe { ffi::ghostty_terminal_free(self.0) };
        }
    }
}

struct RenderStateGuard(GhosttyRenderState);

impl RenderStateGuard {
    fn new() -> Self {
        let mut rs: GhosttyRenderState = ptr::null_mut();
        // SAFETY: `rs` is valid writable handle storage.
        let rc = unsafe { ffi::ghostty_render_state_new(ptr::null(), &mut rs) };
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert!(!rs.is_null());
        Self(rs)
    }

    fn raw(&self) -> GhosttyRenderState {
        self.0
    }
}

impl Drop for RenderStateGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ghostty_render_state_new` and is freed once.
            unsafe { ffi::ghostty_render_state_free(self.0) };
        }
    }
}

fn active_pt(x: u16, y: u32) -> GhosttyPoint {
    GhosttyPoint {
        tag: GHOSTTY_POINT_TAG_ACTIVE,
        value: GhosttyPointValue {
            coordinate: GhosttyPointCoordinate { x, y },
        },
    }
}

fn viewport_pt(x: u16, y: u32) -> GhosttyPoint {
    GhosttyPoint {
        tag: GHOSTTY_POINT_TAG_VIEWPORT,
        value: GhosttyPointValue {
            coordinate: GhosttyPointCoordinate { x, y },
        },
    }
}

fn screen_pt(x: u16, y: u32) -> GhosttyPoint {
    GhosttyPoint {
        tag: GHOSTTY_POINT_TAG_SCREEN,
        value: GhosttyPointValue {
            coordinate: GhosttyPointCoordinate { x, y },
        },
    }
}

fn empty_ref() -> GhosttyGridRef {
    GhosttyGridRef {
        node: ptr::null_mut(),
        x: 0,
        y: 0,
    }
}

fn mode_tag(value: u16, ansi: bool) -> GhosttyMode {
    (value & 0x7FFF) | if ansi { 0x8000 } else { 0 }
}

fn get_mode(term: GhosttyTerminal, value: u16, ansi: bool) -> bool {
    let mut cfg = GhosttyTerminalModeConfig {
        mode: mode_tag(value, ansi),
        value: false,
    };
    // SAFETY: `term` is live and `cfg` is valid writable storage.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            term,
            GHOSTTY_TERMINAL_DATA_MODE,
            (&mut cfg as *mut GhosttyTerminalModeConfig).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    cfg.value
}

fn set_mode(term: GhosttyTerminal, value: u16, ansi: bool, enabled: bool) {
    let cfg = GhosttyTerminalModeConfig {
        mode: mode_tag(value, ansi),
        value: enabled,
    };
    // SAFETY: `term` is live and `cfg` is valid readable storage.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            term,
            GHOSTTY_TERMINAL_OPT_MODE,
            (&cfg as *const GhosttyTerminalModeConfig).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn get_vt_ground(term: GhosttyTerminal) -> bool {
    let mut at_ground = false;
    // SAFETY: `term` is live and `at_ground` is valid writable storage.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            term,
            GHOSTTY_TERMINAL_DATA_VT_GROUND,
            (&mut at_ground as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    at_ground
}

fn enable_continuation(term: GhosttyTerminal) {
    let limit: usize = 1024;
    // SAFETY: `term` is live and `limit` is valid readable `usize`.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            term,
            GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
            (&limit as *const usize).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn has_kitty_graphics() -> bool {
    let mut supported = false;
    // SAFETY: `supported` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_KITTY_GRAPHICS,
            (&mut supported as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    supported
}

fn scroll_top() -> GhosttyTerminalScrollViewport {
    GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP,
        value: GhosttyTerminalScrollViewportValue { delta: 0 },
    }
}

fn scroll_bottom() -> GhosttyTerminalScrollViewport {
    GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM,
        value: GhosttyTerminalScrollViewportValue { delta: 0 },
    }
}

fn scroll_delta(delta: isize) -> GhosttyTerminalScrollViewport {
    GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA,
        value: GhosttyTerminalScrollViewportValue { delta },
    }
}

fn scroll_row(row: usize) -> GhosttyTerminalScrollViewport {
    GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW,
        value: GhosttyTerminalScrollViewportValue { row },
    }
}

fn scroll_delta_prompt(delta_prompt: isize) -> GhosttyTerminalScrollViewport {
    GhosttyTerminalScrollViewport {
        tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA_PROMPT,
        value: GhosttyTerminalScrollViewportValue { delta_prompt },
    }
}

fn get_scrollbar(term: GhosttyTerminal) -> GhosttyTerminalScrollbar {
    let mut sb = GhosttyTerminalScrollbar {
        total: 0,
        offset: 0,
        len: 0,
    };
    // SAFETY: `term` is live and `sb` is valid writable storage.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            term,
            GHOSTTY_TERMINAL_DATA_SCROLLBAR,
            (&mut sb as *mut GhosttyTerminalScrollbar).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    sb
}

fn get_point_active(term: GhosttyTerminal, gref: &GhosttyGridRef) -> GhosttyPointCoordinate {
    let mut coord = GhosttyPointCoordinate { x: 0, y: 0 };
    // SAFETY: `term` is live and `gref`/`coord` are valid pointers.
    let rc = unsafe {
        ffi::ghostty_terminal_point_from_grid_ref(term, gref, GHOSTTY_POINT_TAG_ACTIVE, &mut coord)
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    coord
}

/// Read the viewport plain text matching Ghostty's `Terminal.plainString`:
/// trailing spaces trimmed per row and trailing empty lines stripped.
fn viewport_plain_string(term: GhosttyTerminal) -> String {
    let mut cols: u16 = 0;
    let mut rows: u16 = 0;
    // SAFETY: `term` is live and `cols`/`rows` are valid writable `u16`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                term,
                GHOSTTY_TERMINAL_DATA_COLS,
                (&mut cols as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                term,
                GHOSTTY_TERMINAL_DATA_ROWS,
                (&mut rows as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }

    let mut lines: Vec<String> = Vec::with_capacity(usize::from(rows));
    for y in 0..u32::from(rows) {
        let mut line = String::new();
        for x in 0..cols {
            let mut gref = empty_ref();
            // SAFETY: `term` is live and `(x, y)` is within viewport bounds.
            let rc = unsafe { ffi::ghostty_terminal_grid_ref(term, viewport_pt(x, y), &mut gref) };
            assert_eq!(rc, GHOSTTY_SUCCESS);

            let mut cell: GhosttyCell = 0;
            // SAFETY: `gref` was populated by `ghostty_terminal_grid_ref`.
            let rc_cell = unsafe { ffi::ghostty_grid_ref_cell(&gref, &mut cell) };
            assert_eq!(rc_cell, GHOSTTY_SUCCESS);

            let mut wide = GHOSTTY_CELL_WIDE_NARROW;
            // SAFETY: `wide` is valid writable storage.
            let rc_wide = unsafe {
                ffi::ghostty_cell_get(
                    cell,
                    GHOSTTY_CELL_DATA_WIDE,
                    (&mut wide as *mut GhosttyCellWide).cast(),
                )
            };
            assert_eq!(rc_wide, GHOSTTY_SUCCESS);
            if wide == GHOSTTY_CELL_WIDE_SPACER_TAIL || wide == GHOSTTY_CELL_WIDE_SPACER_HEAD {
                continue;
            }

            let mut buf = [0u32; 16];
            let mut written: usize = 0;
            // SAFETY: `gref` is valid and `buf` is writable.
            let rc = unsafe {
                ffi::ghostty_grid_ref_graphemes(&gref, buf.as_mut_ptr(), buf.len(), &mut written)
            };
            assert_eq!(rc, GHOSTTY_SUCCESS);
            if written == 0 {
                line.push(' ');
            } else {
                for &cp in &buf[..written] {
                    if let Some(ch) = char::from_u32(cp) {
                        line.push(ch);
                    }
                }
            }
        }
        let trimmed = line.trim_end_matches(' ').to_string();
        lines.push(trimmed);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

fn default_memory_usage() -> GhosttyTerminalMemoryUsage {
    GhosttyTerminalMemoryUsage {
        size: size_of::<GhosttyTerminalMemoryUsage>(),
        compression_supported: false,
        primary_pages: 0,
        primary_virtual_bytes: 0,
        primary_resident_bytes: 0,
        primary_compressed_pages: 0,
        primary_compressed_bytes: 0,
        primary_image_bytes: 0,
        alternate_pages: 0,
        alternate_virtual_bytes: 0,
        alternate_resident_bytes: 0,
        alternate_compressed_pages: 0,
        alternate_compressed_bytes: 0,
        alternate_image_bytes: 0,
    }
}

fn assert_memory_usage_eq(a: &GhosttyTerminalMemoryUsage, b: &GhosttyTerminalMemoryUsage) {
    assert_eq!(a.size, b.size);
    assert_eq!(a.compression_supported, b.compression_supported);
    assert_eq!(a.primary_pages, b.primary_pages);
    assert_eq!(a.primary_virtual_bytes, b.primary_virtual_bytes);
    assert_eq!(a.primary_resident_bytes, b.primary_resident_bytes);
    assert_eq!(a.primary_compressed_pages, b.primary_compressed_pages);
    assert_eq!(a.primary_compressed_bytes, b.primary_compressed_bytes);
    assert_eq!(a.primary_image_bytes, b.primary_image_bytes);
    assert_eq!(a.alternate_pages, b.alternate_pages);
    assert_eq!(a.alternate_virtual_bytes, b.alternate_virtual_bytes);
    assert_eq!(a.alternate_resident_bytes, b.alternate_resident_bytes);
    assert_eq!(a.alternate_compressed_pages, b.alternate_compressed_pages);
    assert_eq!(a.alternate_compressed_bytes, b.alternate_compressed_bytes);
    assert_eq!(a.alternate_image_bytes, b.alternate_image_bytes);
}

fn default_write_stop() -> GhosttyTerminalWriteStop {
    GhosttyTerminalWriteStop {
        size: size_of::<GhosttyTerminalWriteStop>(),
        consumed: 0,
        reached: 0,
        kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
        introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
        end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
        byte: 0,
    }
}

fn assert_write_stop_eq(actual: &GhosttyTerminalWriteStop, expected: &GhosttyTerminalWriteStop) {
    assert_eq!(actual.size, expected.size);
    assert_eq!(actual.consumed, expected.consumed);
    assert_eq!(actual.reached, expected.reached);
    assert_eq!(actual.kind, expected.kind);
    assert_eq!(actual.introducer, expected.introducer);
    assert_eq!(actual.end, expected.end);
    assert_eq!(actual.byte, expected.byte);
}

fn assert_rgb_eq(a: GhosttyColorRgb, b: GhosttyColorRgb) {
    assert_eq!((a.r, a.g, a.b), (b.r, b.g, b.b));
}

fn ghostty_str(s: &[u8]) -> GhosttyString {
    GhosttyString {
        ptr: s.as_ptr(),
        len: s.len(),
    }
}

fn bytes_to_hex_upper(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use core::fmt::Write;
        let _ = write!(&mut out, "{b:02X}");
    }
    out
}

unsafe extern "C" fn failing_alloc_fn(
    _ctx: *mut c_void,
    _len: usize,
    _align: u8,
    _ret: usize,
) -> *mut c_void {
    ptr::null_mut()
}

fn failing_allocator_vtable() -> GhosttyAllocatorVtable {
    GhosttyAllocatorVtable {
        alloc: Some(failing_alloc_fn),
        resize: None,
        remap: None,
        free: None,
        reserved: [ptr::null_mut(); 4],
    }
}

// ---------------------------------------------------------------------------
// Lifecycle, continuation, scrollback, viewport, memory, compression, reset,
// resize, and mode tests
// ---------------------------------------------------------------------------

fn new_free() {
    let mut t: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `t` is valid writable handle storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut t, 80, 24),
            GHOSTTY_SUCCESS
        );
        assert!(!t.is_null());
        ffi::ghostty_terminal_free(t);
    }
}

fn new_invalid_value() {
    let mut t: GhosttyTerminal = ptr::null_mut();
    // SAFETY: Testing zero cols and zero rows rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut t, 0, 24),
            GHOSTTY_INVALID_VALUE
        );
        assert!(t.is_null());

        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut t, 80, 0),
            GHOSTTY_INVALID_VALUE
        );
        assert!(t.is_null());
    }
}

fn continuation_option_and_data() {
    let t = TermGuard::new(80, 24);

    let mut value: usize = 999;
    // SAFETY: `t` is live and `value` is valid writable `usize`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, DEFAULT_CONTINUATION_MAX_BYTES);

        let custom: usize = 1234;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&custom as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, custom);

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, DEFAULT_CONTINUATION_MAX_BYTES);

        let disabled: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&disabled as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, 0);

        let mut written: usize = 99;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(written, 0);
    }
}

fn continuation_buffer_and_allocator_export_exact_suffix() {
    let t = TermGuard::new(80, 24);
    enable_continuation(t.raw());

    let vtable = failing_allocator_vtable();
    let failing = GhosttyAllocator {
        ctx: ptr::null_mut(),
        vtable: &vtable,
    };

    // SAFETY: `t` is live and all buffers/out-pointers are valid.
    unsafe {
        let mut required: usize = 99;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_SUCCESS
        );
        assert_eq!(required, 0);

        let mut ground_buf = [0u8; 4];
        required = 99;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                t.raw(),
                ground_buf.as_mut_ptr(),
                ground_buf.len(),
                &mut required,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(required, 0);

        t.vt_write(b"A\x1b[31");

        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(required, 4);

        let mut short = [0u8; 2];
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                t.raw(),
                short.as_mut_ptr(),
                short.len(),
                &mut required,
            ),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(required, 4);

        let mut buf = [0u8; 8];
        let mut written: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                t.raw(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"\x1b[31");

        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_alloc(
                t.raw(),
                ptr::null(),
                &mut out_ptr,
                &mut out_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!out_ptr.is_null());
        let allocated = core::slice::from_raw_parts(out_ptr, out_len).to_vec();
        ffi::ghostty_free(ptr::null(), out_ptr, out_len);
        assert_eq!(allocated, b"\x1b[31");

        t.vt_write(b"m");
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut required),
            GHOSTTY_SUCCESS
        );
        assert_eq!(required, 0);

        // Completing the sequence must return an empty, allocation-free result.
        assert_eq!(
            ffi::ghostty_terminal_continuation_alloc(t.raw(), &failing, &mut out_ptr, &mut out_len),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_free(&failing, out_ptr, out_len);
        assert!(out_ptr.is_null());
        assert_eq!(out_len, 0);
    }
}

fn continuation_export_tracks_split_utf8() {
    let t = TermGuard::new(80, 24);
    enable_continuation(t.raw());

    let prefix = [0xF0u8, 0x9F];
    t.vt_write(&prefix);

    let mut buf = [0u8; 4];
    let mut written: usize = 0;
    // SAFETY: `t` is live and `buf`/`written` are valid writable storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                t.raw(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], &prefix);

        let suffix = [0x98u8, 0x80];
        t.vt_write(&suffix);
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, 0);
    }
}

fn continuation_callback_writer_reports_success_and_failure() {
    struct Sink {
        bytes: [u8; 8],
        len: usize,
    }
    unsafe extern "C" fn write_cb(userdata: *mut c_void, data: *const u8, len: usize) -> bool {
        // SAFETY: `userdata` points to local `Sink` in caller stack frame.
        let sink = unsafe { &mut *userdata.cast::<Sink>() };
        if len > sink.bytes.len() - sink.len {
            return false;
        }
        // SAFETY: `data` is valid for `len` bytes during callback invocation.
        let slice = unsafe { core::slice::from_raw_parts(data, len) };
        sink.bytes[sink.len..sink.len + len].copy_from_slice(slice);
        sink.len += len;
        true
    }
    unsafe extern "C" fn fail_cb(_userdata: *mut c_void, _data: *const u8, _len: usize) -> bool {
        false
    }

    let t = TermGuard::new(80, 24);
    enable_continuation(t.raw());
    t.vt_write(b"\x1b[31");

    let mut sink = Sink {
        bytes: [0u8; 8],
        len: 0,
    };
    let ok_writer = GhosttyWriter {
        write: Some(write_cb),
        userdata: (&mut sink as *mut Sink).cast(),
    };
    let fail_writer = GhosttyWriter {
        write: Some(fail_cb),
        userdata: ptr::null_mut(),
    };
    let null_writer = GhosttyWriter {
        write: None,
        userdata: ptr::null_mut(),
    };

    // SAFETY: `sink` outlives `ghostty_terminal_continuation_write`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_continuation_write(t.raw(), ok_writer),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&sink.bytes[..sink.len], b"\x1b[31");

        assert_eq!(
            ffi::ghostty_terminal_continuation_write(t.raw(), fail_writer),
            GHOSTTY_IO_ERROR
        );
        assert_eq!(
            ffi::ghostty_terminal_continuation_write(t.raw(), null_writer),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_continuation_write(ptr::null_mut(), fail_writer),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn continuation_runtime_reconfiguration_recovers_safely() {
    let t = TermGuard::new(80, 24);

    let enough: usize = 8;
    let too_small: usize = 2;
    let disabled: usize = 0;
    let mut written: usize = 99;
    let mut buf = [0u8; 8];

    // SAFETY: `t` is live and all pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&enough as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(b"\x1b[123");

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&too_small as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut written),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(written, 0);

        // Raising the limit cannot reconstruct discarded bytes, but a new ESC is
        // a complete replay start and repairs tracking without first grounding.
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&enough as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(b"\x1b[");
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(
                t.raw(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"\x1b[");

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&disabled as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                (&enough as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut written),
            GHOSTTY_INVALID_VALUE
        );

        // Completing the sequence reaches ground and resets the broken marker.
        t.vt_write(b"m");
        assert_eq!(
            ffi::ghostty_terminal_continuation_buf(t.raw(), ptr::null_mut(), 0, &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(written, 0);
    }
}

fn continuation_internal_allocation_and_restoration() {
    // Tested via the public C ABI continuation_alloc + snapshot roundtrip.
    let source = TermGuard::new(80, 24);
    enable_continuation(source.raw());
    source.vt_write(b"\x1b[31");

    // SAFETY: All terminal, allocator, and snapshot decoder handles are valid.
    unsafe {
        let mut cont_ptr: *mut u8 = ptr::null_mut();
        let mut cont_len: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_alloc(
                source.raw(),
                ptr::null(),
                &mut cont_ptr,
                &mut cont_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!cont_ptr.is_null());
        let cont_bytes = core::slice::from_raw_parts(cont_ptr, cont_len).to_vec();
        ffi::ghostty_free(ptr::null(), cont_ptr, cont_len);
        assert_eq!(cont_bytes, b"\x1b[31");

        // Snapshot encode + decode with retain_continuation restores the exact suffix.
        let mut snap_ptr: *mut u8 = ptr::null_mut();
        let mut snap_len: usize = 0;
        assert_eq!(
            ffi::ghostty_snapshot_encode_alloc(
                source.raw(),
                ptr::null(),
                &mut snap_ptr,
                &mut snap_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!snap_ptr.is_null());

        let mut dec: GhosttySnapshotDecoder = ptr::null_mut();
        let rc_new =
            ffi::ghostty_snapshot_decoder_new_buf(ptr::null(), &mut dec, snap_ptr, snap_len);
        assert_eq!(rc_new, GHOSTTY_SUCCESS);

        let retain = true;
        assert_eq!(
            ffi::ghostty_snapshot_decoder_set(
                dec,
                GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION,
                (&retain as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut restored_raw: GhosttyTerminal = ptr::null_mut();
        let rc_dec = ffi::ghostty_snapshot_decoder_decode(dec, &mut restored_raw);
        ffi::ghostty_snapshot_decoder_free(dec);
        ffi::ghostty_free(ptr::null(), snap_ptr, snap_len);
        assert_eq!(rc_dec, GHOSTTY_SUCCESS);
        let restored = TermGuard(restored_raw);

        let mut re_ptr: *mut u8 = ptr::null_mut();
        let mut re_len: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_continuation_alloc(
                restored.raw(),
                ptr::null(),
                &mut re_ptr,
                &mut re_len,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!re_ptr.is_null());
        let reexported = core::slice::from_raw_parts(re_ptr, re_len).to_vec();
        ffi::ghostty_free(ptr::null(), re_ptr, re_len);
        assert_eq!(reexported, cont_bytes);
    }
}

fn set_null_restores_the_defaults_new_starts_with() {
    let t = TermGuard::new(80, 3);
    let kitty = has_kitty_graphics();

    // SAFETY: `t` is live and all value pointers refer to valid stack storage.
    unsafe {
        // Kitty options (unsupported when kitty_graphics is compiled out).
        let storage_custom: u64 = 1234;
        let mut storage_got: u64 = 0;
        if !kitty {
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_STORAGE_LIMIT,
                    (&mut storage_got as *mut u64).cast(),
                ),
                GHOSTTY_UNSUPPORTED
            );
            assert_eq!(
                ffi::ghostty_terminal_set(
                    t.raw(),
                    GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT,
                    (&storage_custom as *const u64).cast(),
                ),
                GHOSTTY_UNSUPPORTED
            );
            assert_eq!(
                ffi::ghostty_terminal_set(
                    t.raw(),
                    GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT,
                    ptr::null(),
                ),
                GHOSTTY_UNSUPPORTED
            );

            for (opt, data) in [
                (
                    GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_FILE,
                    GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_MEDIUM_FILE,
                ),
                (
                    GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_SHARED_MEM,
                    GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_MEDIUM_SHARED_MEM,
                ),
            ] {
                let val = true;
                let mut got = false;
                assert_eq!(
                    ffi::ghostty_terminal_get(t.raw(), data, (&mut got as *mut bool).cast()),
                    GHOSTTY_UNSUPPORTED
                );
                assert_eq!(
                    ffi::ghostty_terminal_set(t.raw(), opt, (&val as *const bool).cast()),
                    GHOSTTY_UNSUPPORTED
                );
                assert_eq!(
                    ffi::ghostty_terminal_set(t.raw(), opt, ptr::null()),
                    GHOSTTY_UNSUPPORTED
                );
            }
        }

        // usize options read back through get.
        for (opt, data, custom) in [
            (
                GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES,
                GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES,
                4096usize,
            ),
            (
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE_MAX_BYTES,
                GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES,
                1usize,
            ),
        ] {
            let mut default_val: usize = 0;
            assert_eq!(
                ffi::ghostty_terminal_get(t.raw(), data, (&mut default_val as *mut usize).cast()),
                GHOSTTY_SUCCESS
            );
            assert_ne!(default_val, custom);

            assert_eq!(
                ffi::ghostty_terminal_set(t.raw(), opt, (&custom as *const usize).cast()),
                GHOSTTY_SUCCESS
            );
            let mut got: usize = 0;
            assert_eq!(
                ffi::ghostty_terminal_get(t.raw(), data, (&mut got as *mut usize).cast()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(got, custom);

            assert_eq!(
                ffi::ghostty_terminal_set(t.raw(), opt, ptr::null()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                ffi::ghostty_terminal_get(t.raw(), data, (&mut got as *mut usize).cast()),
                GHOSTTY_SUCCESS
            );
            assert_eq!(got, default_val);
        }

        // Scrollback options restore defaults on NULL.
        let mut bytes_default: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut bytes_default as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let limit: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&limit as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                (&limit as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut bytes_after: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut bytes_after as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(bytes_after, bytes_default);
        let mut lines_after: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut lines_after as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        // Glyph protocol option restores default on NULL.
        let on = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL,
                (&on as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL, ptr::null()),
            GHOSTTY_SUCCESS
        );

        // The mode options have no default to restore.
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_MODE, ptr::null()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_MODE_DEFAULT, ptr::null()),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn set_scrollback_limits() {
    let t = TermGuard::new(80, 3);
    let mut got: usize = 0;

    // SAFETY: `t` is live and all pointers refer to valid stack storage.
    unsafe {
        let max_bytes: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&max_bytes as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut got as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(got, 0);

        // With 0-byte scrollback limit, writing lines must keep scrollback_rows == 0.
        t.vt_write(b"a\r\nb\r\nc\r\nd\r\ne");
        let mut sb_rows: usize = 99;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut sb_rows as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sb_rows, 0);

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut got as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(got, 10_000);

        let unlimited: usize = usize::MAX;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&unlimited as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut got as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let max_lines: usize = 12;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                (&max_lines as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut got as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(got, max_lines);

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut got as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn free_null() {
    // SAFETY: Freeing NULL is a documented no-op.
    unsafe { ffi::ghostty_terminal_free(ptr::null_mut()) };
}

fn scroll_viewport() {
    let t = TermGuard::new(5, 2);
    let mut viewport_active = false;

    // SAFETY: `t` is live and `viewport_active` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);

        // Write "hello" on the first line, then push into scrollback with 3 ESC D.
        t.vt_write(b"hello");
        t.vt_write(b"\x1bD\x1bD\x1bD");
        assert_eq!(viewport_plain_string(t.raw()), "");

        // Scroll to top: "hello" should be visible again.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_top()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!viewport_active);
        assert_eq!(viewport_plain_string(t.raw()), "hello");

        // Scroll to bottom: viewport should be empty again.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_bottom()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);
        assert_eq!(viewport_plain_string(t.raw()), "");

        // Scroll up by delta to bring "hello" back into view.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta(-3)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!viewport_active);
        assert_eq!(viewport_plain_string(t.raw()), "hello");
    }
}

fn scroll_viewport_row() {
    let t = TermGuard::new(5, 2);
    t.vt_write(b"1\r\n2\r\n3\r\n4");

    let mut viewport_active = false;
    // SAFETY: `t` is live and `viewport_active` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);

        // Row 0 is the top of the scrollback.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(0)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!viewport_active);
        assert_eq!(viewport_plain_string(t.raw()), "1\n2");

        // An absolute row within the scrollback becomes the first visible row.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(viewport_plain_string(t.raw()), "2\n3");
        let sb = get_scrollbar(t.raw());
        assert_eq!(sb.total, 4);
        assert_eq!(sb.offset, 1);
        assert_eq!(sb.len, 2);

        // A row past the end clamps to the active area.
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(9999)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);
        assert_eq!(viewport_plain_string(t.raw()), "3\n4");
        let sb = get_scrollbar(t.raw());
        assert_eq!(sb.offset, 2);
    }
}

fn scroll_viewport_row_alt_screen() {
    let t = TermGuard::new(5, 2);
    t.vt_write(b"\x1b[?1049h");

    let mut screen = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
    let mut viewport_active = false;
    // SAFETY: `t` is live and output pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN,
                (&mut screen as *mut GhosttyTerminalScreen).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(screen, GHOSTTY_TERMINAL_SCREEN_ALTERNATE);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(0)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(9999)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                (&mut viewport_active as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(viewport_active);

        let sb = get_scrollbar(t.raw());
        assert_eq!(sb.total, 2);
        assert_eq!(sb.offset, 0);
        assert_eq!(sb.len, 2);
    }
}

fn scroll_viewport_delta_prompt() {
    let t = TermGuard::new(80, 2);
    let transcript = concat!(
        "\x1b]133;P;k=i\x07p1\r\n",
        "\x1b]133;B\x07cmd1\r\n",
        "\x1b]133;C\x07out1\r\n",
        "\x1b]133;P;k=i\x07p2\r\n",
        "\x1b]133;B\x07cmd2\r\n",
        "\x1b]133;C\x07out2\r\n",
        "\x1b]133;P;k=i\x07p3\r\n",
        "\x1b]133;B\x07cmd3\r\n",
        "\x1b]133;C\x07out3\r\n",
        "\x1b]133;P;k=i\x07p4",
    );
    t.vt_write(transcript.as_bytes());

    // SAFETY: `t` is a live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(-1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 6);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(-1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 3);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 6);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(isize::MIN)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 0);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(isize::MAX)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 8);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(0)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 8);
    }
}

fn scroll_viewport_delta_prompt_continuation() {
    let t = TermGuard::new(80, 2);
    let transcript = concat!(
        "\x1b]133;P;k=i\x07p1\r\n",
        "\x1b]133;P;k=c\x07p1-continued\r\n",
        "\x1b]133;B\x07cmd1\r\n",
        "\x1b]133;C\x07out1\r\n",
        "\x1b]133;P;k=i\x07p2\r\n",
        "\x1b]133;B\x07cmd2\r\n",
        "\x1b]133;C\x07out2",
    );
    t.vt_write(transcript.as_bytes());

    // SAFETY: `t` is a live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(0)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(1)),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(get_scrollbar(t.raw()).offset, 4);
}

fn scroll_viewport_delta_prompt_final_continuation_snaps_to_active() {
    let t = TermGuard::new(80, 3);
    let transcript = concat!(
        "\x1b]133;P;k=i\x07prompt\r\n",
        "\x1b]133;P;k=c\x07continued\r\n",
        "continued\r\ncontinued\r\ncontinued\r\ncontinued\r\ncontinued",
    );
    t.vt_write(transcript.as_bytes());

    // SAFETY: `t` is a live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 1);

        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 4);
    }
}

fn scroll_viewport_delta_prompt_no_markers_and_alternate_screen() {
    let t = TermGuard::new(80, 2);
    t.vt_write(b"one\r\ntwo\r\nthree\r\nfour");

    // SAFETY: `t` is a live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_row(0)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(1)),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_scrollbar(t.raw()).offset, 0);

        t.vt_write(b"\x1b[?1049h");
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), scroll_delta_prompt(-1)),
            GHOSTTY_SUCCESS
        );
        let sb = get_scrollbar(t.raw());
        assert_eq!(sb.offset, 0);
        assert_eq!(sb.total, 2);
    }
}

fn get_memory_usage() {
    let t = TermGuard::new(80, 24);
    let mut fresh = default_memory_usage();

    // SAFETY: `t` is live and all `GhosttyTerminalMemoryUsage` structs are sized and writable.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut fresh as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(fresh.size, size_of::<GhosttyTerminalMemoryUsage>());
        assert!(fresh.primary_pages > 0);
        assert!(fresh.primary_virtual_bytes > 0);
        assert!(fresh.primary_resident_bytes <= fresh.primary_virtual_bytes);
        assert_eq!(fresh.primary_compressed_pages, 0);
        assert_eq!(fresh.primary_compressed_bytes, 0);
        assert_eq!(fresh.primary_image_bytes, 0);

        assert_eq!(fresh.alternate_pages, 0);
        assert_eq!(fresh.alternate_virtual_bytes, 0);
        assert_eq!(fresh.alternate_resident_bytes, 0);
        assert_eq!(fresh.alternate_compressed_pages, 0);
        assert_eq!(fresh.alternate_compressed_bytes, 0);
        assert_eq!(fresh.alternate_image_bytes, 0);

        // Write compressible history.
        let line = b"repeated and compressible terminal history\r\n";
        let repeat = 4_000usize;
        let mut input = Vec::with_capacity(line.len() * repeat);
        for _ in 0..repeat {
            input.extend_from_slice(line);
        }
        t.vt_write(&input);

        let mut history = default_memory_usage();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut history as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(history.primary_pages > fresh.primary_pages);
        assert!(history.primary_resident_bytes > fresh.primary_resident_bytes);

        let mut compression_result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED;
        assert_eq!(
            ffi::ghostty_terminal_compress(
                t.raw(),
                GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL,
                &mut compression_result,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            history.compression_supported,
            compression_result == GHOSTTY_TERMINAL_COMPRESSION_RESULT_COMPLETE
        );

        let mut compressed = default_memory_usage();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut compressed as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(compressed.primary_pages, history.primary_pages);
        assert_eq!(
            compressed.primary_virtual_bytes,
            history.primary_virtual_bytes
        );
        if compressed.compression_supported {
            assert!(compressed.primary_compressed_pages > 0);
            assert!(compressed.primary_compressed_bytes > 0);
            assert!(compressed.primary_resident_bytes < history.primary_resident_bytes);
        } else {
            assert_eq!(compressed.primary_compressed_pages, 0);
        }

        // The query never restores a compressed page.
        let mut again = default_memory_usage();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut again as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_memory_usage_eq(&compressed, &again);

        // Entering the alternate screen creates it.
        t.vt_write(b"\x1b[?1049h");
        let mut alternate = default_memory_usage();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut alternate as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(alternate.alternate_pages > 0);
        assert!(alternate.alternate_virtual_bytes > 0);
        assert!(alternate.alternate_resident_bytes > 0);
        assert!(alternate.alternate_resident_bytes <= alternate.alternate_virtual_bytes);
        assert_eq!(alternate.primary_pages, compressed.primary_pages);
    }
}

fn get_memory_usage_size_rule() {
    let t = TermGuard::new(80, 24);

    // SAFETY: Testing sized struct validation with smaller and larger buffers.
    unsafe {
        let mut small = default_memory_usage();
        small.size = size_of::<GhosttyTerminalMemoryUsage>() - 1;
        small.primary_pages = 1234;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut small as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(small.size, size_of::<GhosttyTerminalMemoryUsage>() - 1);
        assert_eq!(small.primary_pages, 1234);

        #[repr(C)]
        struct Larger {
            usage: GhosttyTerminalMemoryUsage,
            extra: u64,
        }
        let mut large = Larger {
            usage: default_memory_usage(),
            extra: 0xDEAD_BEEF,
        };
        large.usage.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut large as *mut Larger).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(large.usage.size, size_of::<Larger>());
        assert!(large.usage.primary_pages > 0);
        assert_eq!(large.extra, 0xDEAD_BEEF);
    }
}

fn scroll_viewport_invalid_arguments() {
    // SAFETY: Testing NULL terminal and unknown tag rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(ptr::null_mut(), scroll_top()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(ptr::null_mut(), scroll_row(1)),
            GHOSTTY_INVALID_VALUE
        );

        let t = TermGuard::new(5, 2);
        let behavior = GhosttyTerminalScrollViewport {
            tag: GhosttyTerminalScrollViewportTag(c_int::MAX - 1),
            value: GhosttyTerminalScrollViewportValue { delta: 0 },
        };
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(t.raw(), behavior),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_scroll_viewport(ptr::null_mut(), behavior),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn compression_invalid_arguments() {
    let mut activity: u64 = 0;
    let mut compression_result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED;

    // SAFETY: Testing NULL terminal, NULL out-pointers, and invalid mode rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_compression_activity(ptr::null_mut(), &mut activity),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_compress(
                ptr::null_mut(),
                GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL,
                &mut compression_result,
            ),
            GHOSTTY_INVALID_VALUE
        );

        let t = TermGuard::new(80, 24);
        assert_eq!(
            ffi::ghostty_terminal_compression_activity(t.raw(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_compress(
                t.raw(),
                GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL,
                ptr::null_mut(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_compress(
                t.raw(),
                GhosttyTerminalCompressionMode(-1),
                &mut compression_result,
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn compression_activity_and_incremental_scheduling() {
    let t = TermGuard::new(80, 24);
    let mut initial_activity: u64 = 0;

    // SAFETY: `t` is live and all out-pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_compression_activity(t.raw(), &mut initial_activity),
            GHOSTTY_SUCCESS
        );

        let line = b"repeated and compressible terminal history\r\n";
        let repeat = 4_000usize;
        let mut input = Vec::with_capacity(line.len() * repeat);
        for _ in 0..repeat {
            input.extend_from_slice(line);
        }
        t.vt_write(&input);

        let mut activity: u64 = 0;
        assert_eq!(
            ffi::ghostty_terminal_compression_activity(t.raw(), &mut activity),
            GHOSTTY_SUCCESS
        );
        assert_ne!(activity, initial_activity);

        let mut usage = default_memory_usage();
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MEMORY_USAGE,
                (&mut usage as *mut GhosttyTerminalMemoryUsage).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let mut compression_result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED;
        if usage.compression_supported {
            let mut completed = false;
            for _ in 0..1_000 {
                assert_eq!(
                    ffi::ghostty_terminal_compress(
                        t.raw(),
                        GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL,
                        &mut compression_result,
                    ),
                    GHOSTTY_SUCCESS
                );
                if compression_result == GHOSTTY_TERMINAL_COMPRESSION_RESULT_COMPLETE {
                    completed = true;
                    break;
                }
                assert_eq!(
                    compression_result,
                    GHOSTTY_TERMINAL_COMPRESSION_RESULT_PENDING
                );
            }
            assert!(completed);
        } else {
            assert_eq!(
                ffi::ghostty_terminal_compress(
                    t.raw(),
                    GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL,
                    &mut compression_result,
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(
                compression_result,
                GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED
            );
        }

        // Compression changes storage representation, not the activity token.
        let mut final_activity: u64 = 0;
        assert_eq!(
            ffi::ghostty_terminal_compression_activity(t.raw(), &mut final_activity),
            GHOSTTY_SUCCESS
        );
        assert_eq!(final_activity, activity);

        assert_eq!(
            ffi::ghostty_terminal_compress(
                t.raw(),
                GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL,
                &mut compression_result,
            ),
            GHOSTTY_SUCCESS
        );
        let expected = if usage.compression_supported {
            GHOSTTY_TERMINAL_COMPRESSION_RESULT_COMPLETE
        } else {
            GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED
        };
        assert_eq!(compression_result, expected);
    }
}

fn reset() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");
    // SAFETY: `t` is a live terminal handle.
    unsafe { ffi::ghostty_terminal_reset(t.raw()) };
    assert_eq!(viewport_plain_string(t.raw()), "");
}

fn reset_null() {
    // SAFETY: Resetting NULL is a documented no-op.
    unsafe { ffi::ghostty_terminal_reset(ptr::null_mut()) };
}

fn resize() {
    let t = TermGuard::new(80, 24);
    let mut cols: u16 = 0;
    let mut rows: u16 = 0;
    // SAFETY: `t` is live and `cols`/`rows` are valid writable `u16`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 40, 12, 9, 18),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLS,
                (&mut cols as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_ROWS,
                (&mut rows as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(cols, 40);
    assert_eq!(rows, 12);
}

fn resize_null() {
    // SAFETY: Testing NULL terminal rejection.
    let rc = unsafe { ffi::ghostty_terminal_resize(ptr::null_mut(), 80, 24, 9, 18) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn resize_invalid_value() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing zero cols and zero rows rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 0, 24, 9, 18),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 80, 0, 9, 18),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn resize_shrinks_both_axes_with_cursor_at_bottom() {
    let t = TermGuard::new(80, 24);
    // CSI 24;1H -> park the cursor on the bottom row (1-based).
    t.vt_write(b"\x1b[24;1H");

    let mut cols: u16 = 0;
    let mut rows: u16 = 0;
    // SAFETY: `t` is live and `cols`/`rows` are valid writable `u16`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 79, 23, 8, 16),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLS,
                (&mut cols as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_ROWS,
                (&mut rows as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(cols, 79);
    assert_eq!(rows, 23);
}

fn set_and_get_mode() {
    let t = TermGuard::new(80, 24);

    // DEC mode 25 (cursor_visible) defaults to true.
    assert!(get_mode(t.raw(), 25, false));
    set_mode(t.raw(), 25, false, false);
    assert!(!get_mode(t.raw(), 25, false));

    // ANSI mode 4 (insert) defaults to false.
    assert!(!get_mode(t.raw(), 4, true));
    set_mode(t.raw(), 4, true, true);
    assert!(get_mode(t.raw(), 4, true));
}

fn set_mode_default_updates_current_and_reset_value() {
    let t = TermGuard::new(80, 24);

    let mut cfg = GhosttyTerminalModeConfig {
        mode: mode_tag(2027, false),
        value: true,
    };
    // SAFETY: `t` is live and `cfg` is valid readable storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(get_mode(t.raw(), 2027, false));

        cfg.value = false;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!get_mode(t.raw(), 2027, false));

        // Setting the default also unconditionally replaces the current value.
        cfg.value = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(get_mode(t.raw(), 2027, false));

        // RIS restores the configured default (true).
        cfg.value = false;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(b"\x1bc");
        assert!(get_mode(t.raw(), 2027, false));

        // Setting default back to false updates current and reset value.
        cfg.value = false;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!get_mode(t.raw(), 2027, false));
        t.vt_write(b"\x1bc");
        assert!(!get_mode(t.raw(), 2027, false));
    }
}

fn set_mode_default_validates_configuration() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing NULL and unrecognized/non-defaultable mode rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_MODE_DEFAULT, ptr::null()),
            GHOSTTY_INVALID_VALUE
        );

        let mut cfg = GhosttyTerminalModeConfig {
            mode: mode_tag(9999, false),
            value: true,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        cfg.mode = mode_tag(1047, false);
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn set_and_get_mode_null() {
    let mut cfg = GhosttyTerminalModeConfig {
        mode: mode_tag(25, false),
        value: true,
    };
    // SAFETY: Testing NULL terminal rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                ptr::null_mut(),
                GHOSTTY_TERMINAL_OPT_MODE,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                ptr::null_mut(),
                GHOSTTY_TERMINAL_DATA_MODE,
                (&mut cfg as *mut GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn set_and_get_mode_validate_configuration() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing NULL config and unknown mode rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_MODE, ptr::null()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_get(t.raw(), GHOSTTY_TERMINAL_DATA_MODE, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );

        let mut cfg = GhosttyTerminalModeConfig {
            mode: mode_tag(9999, false),
            value: true,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_MODE,
                (&cfg as *const GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MODE,
                (&mut cfg as *mut GhosttyTerminalModeConfig).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn vt_write() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");
    assert_eq!(viewport_plain_string(t.raw()), "Hello");
}

// ---------------------------------------------------------------------------
// vt_write_until, vt_write split, terminal_get, cursor defaults, selection
// ---------------------------------------------------------------------------

fn vt_write_until_ground_stops_at_the_first_ground_byte() {
    let t = TermGuard::new(80, 24);
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;

    // Input remains untouched when the stream is already at ground.
    let mut stop = default_write_stop();
    let untouched = b"unprocessed";
    // SAFETY: `t` is live and pointers refer to valid slices/stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                untouched.as_ptr(),
                untouched.len(),
                ground,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 0);

        // Complete a split CSI and stop before inspecting the printable suffix.
        t.vt_write(b"\x1b[31");
        let input = b"mABC\x1b[";
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                ground,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 1);
        assert!(get_vt_ground(t.raw()));
        assert_eq!(viewport_plain_string(t.raw()), "");

        // The untouched suffix can be processed after work at the boundary.
        t.vt_write(&input[stop.consumed..]);
        assert_eq!(viewport_plain_string(t.raw()), "ABC");
        assert!(!get_vt_ground(t.raw()));

        // Exhausting input while unfinished is distinct from reaching ground on
        // the final byte, even though both consume the entire input.
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), b"123".as_ptr(), 3, ground, &mut stop),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(stop.consumed, 3);
        assert!(!get_vt_ground(t.raw()));

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), b"m".as_ptr(), 1, ground, &mut stop),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 1);
        assert!(get_vt_ground(t.raw()));
    }
}

fn vt_write_until_ground_handles_utf8_and_abort_boundaries() {
    let t = TermGuard::new(80, 24);
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;

    assert!(get_vt_ground(t.raw()));

    t.vt_write(&[0xF0]);
    assert!(!get_vt_ground(t.raw()));

    let utf8_suffix = [0x9Fu8, 0x98, 0x84];
    let mut stop = default_write_stop();
    // SAFETY: `t` is live and all input slices / `stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                utf8_suffix.as_ptr(),
                utf8_suffix.len(),
                ground,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, utf8_suffix.len());
        assert!(get_vt_ground(t.raw()));

        // A malformed continuation resets the decoder and reaches ground after
        // processing the retry byte.
        t.vt_write(&[0xE0, 0xA0]);
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), b"A".as_ptr(), 1, ground, &mut stop),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 1);
        assert!(get_vt_ground(t.raw()));

        t.vt_write(b"\x1b[123");
        let can = [0x18u8];
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), can.as_ptr(), 1, ground, &mut stop),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 1);
        assert!(get_vt_ground(t.raw()));
    }
}

fn vt_write_until_invokes_effects_only_for_consumed_input() {
    unsafe extern "C" fn bell_cb(_term: GhosttyTerminal, ud: *mut c_void) {
        // SAFETY: `ud` points to local `usize` counter on caller stack.
        unsafe { *ud.cast::<usize>() += 1 };
    }

    let t = TermGuard::new(80, 24);
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;
    let mut bell_count: usize = 0;

    // SAFETY: `bell_count` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut bell_count as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_BELL,
                (bell_cb as GhosttyTerminalBellFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        t.vt_write(b"\x1b[31");
        let input = b"m\x07";
        let mut stop = default_write_stop();
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                ground,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(stop.consumed, 1);
        assert_eq!(bell_count, 0);

        t.vt_write(&input[stop.consumed..]);
        assert_eq!(bell_count, 1);
    }
}

fn vt_write_until_result_contract() {
    let t = TermGuard::new(80, 24);
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;
    let apc_start = GHOSTTY_TERMINAL_BOUNDARY_APC_START.0 as u32;
    let apc_end = GHOSTTY_TERMINAL_BOUNDARY_APC_END.0 as u32;

    let base_end = offset_of!(GhosttyTerminalWriteStop, byte) + size_of::<u8>();
    let stale = GhosttyTerminalWriteStop {
        size: size_of::<GhosttyTerminalWriteStop>(),
        consumed: 99,
        reached: 99,
        kind: GHOSTTY_TERMINAL_STRING_KIND_OSC,
        introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_C1,
        end: GHOSTTY_TERMINAL_STRING_END_ABORTED,
        byte: 99,
    };

    // SAFETY: Testing invalid arguments, sized struct contract, and normal stops.
    unsafe {
        let mut stop = stale;
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                ptr::null_mut(),
                b"x".as_ptr(),
                1,
                ground,
                &mut stop,
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_write_stop_eq(&stop, &default_write_stop());

        stop = stale;
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), ptr::null(), 1, ground, &mut stop),
            GHOSTTY_INVALID_VALUE
        );
        assert_write_stop_eq(&stop, &default_write_stop());

        for bits in [0u32, 1 << 7, 1 << 31, ground | (1 << 7)] {
            stop = stale;
            assert_eq!(
                ffi::ghostty_terminal_vt_write_until(t.raw(), b"x".as_ptr(), 1, bits, &mut stop),
                GHOSTTY_INVALID_VALUE
            );
            assert_write_stop_eq(&stop, &default_write_stop());
        }

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"x".as_ptr(),
                1,
                ground,
                ptr::null_mut(),
            ),
            GHOSTTY_INVALID_VALUE
        );

        // A struct one byte short of the base layout is rejected and left untouched.
        stop = stale;
        stop.size = base_end - 1;
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), b"x".as_ptr(), 1, ground, &mut stop),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(stop.consumed, 99);

        // Exactly the base layout is enough.
        stop = stale;
        stop.size = base_end;
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"x".as_ptr(),
                1,
                ground | apc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        let mut exp_base = default_write_stop();
        exp_base.size = base_end;
        exp_base.reached = ground;
        assert_write_stop_eq(&stop, &exp_base);

        // A newer caller's tail is left untouched, on success and on no_value.
        #[repr(C)]
        struct Larger {
            stop: GhosttyTerminalWriteStop,
            extra: [u8; 8],
        }
        let mut large = Larger {
            stop: stale,
            extra: [0xAA; 8],
        };
        large.stop.size = size_of::<Larger>();
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"x".as_ptr(),
                1,
                ground | apc_end,
                &mut large.stop,
            ),
            GHOSTTY_SUCCESS
        );
        let mut exp_large = default_write_stop();
        exp_large.size = size_of::<Larger>();
        exp_large.reached = ground;
        assert_write_stop_eq(&large.stop, &exp_large);
        assert_eq!(large.extra, [0xAA; 8]);

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"x".as_ptr(),
                1,
                apc_end,
                &mut large.stop,
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(large.stop.consumed, 1);
        assert_eq!(large.extra, [0xAA; 8]);

        // Already at ground with ground requested consumes nothing.
        stop = stale;
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"x".as_ptr(),
                1,
                ground | apc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        let mut exp_ground = default_write_stop();
        exp_ground.reached = ground;
        assert_write_stop_eq(&stop, &exp_ground);

        // No boundary in the whole slice fills consumed and zeroes reached.
        stop = stale;
        let text = b"hello";
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                text.as_ptr(),
                text.len(),
                apc_start | apc_end,
                &mut stop,
            ),
            GHOSTTY_NO_VALUE
        );
        let mut exp_no_boundary = default_write_stop();
        exp_no_boundary.consumed = text.len();
        assert_write_stop_eq(&stop, &exp_no_boundary);

        // NULL with len 0 is an empty slice.
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), ptr::null(), 0, apc_start, &mut stop),
            GHOSTTY_NO_VALUE
        );
        assert_write_stop_eq(&stop, &default_write_stop());
    }
}

fn vt_write_until_kitty_apc_start_and_end() {
    let apc_start = GHOSTTY_TERMINAL_BOUNDARY_APC_START.0 as u32;
    let apc_end = GHOSTTY_TERMINAL_BOUNDARY_APC_END.0 as u32;
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;
    let input = b"\x1b_Gf=100,s=1,v=1;AAAA\x1b\\";
    let content = b"Gf=100,s=1,v=1;AAAA";

    for with_ground in [false, true] {
        let t = TermGuard::new(80, 24);
        let mut stop = default_write_stop();

        // SAFETY: `t` is live and all input slices / `stop` are valid.
        unsafe {
            // The start stop covers ESC and '_'.
            assert_eq!(
                ffi::ghostty_terminal_vt_write_until(
                    t.raw(),
                    input.as_ptr(),
                    input.len(),
                    apc_start | apc_end,
                    &mut stop,
                ),
                GHOSTTY_SUCCESS
            );
            assert_write_stop_eq(
                &stop,
                &GhosttyTerminalWriteStop {
                    size: size_of::<GhosttyTerminalWriteStop>(),
                    consumed: 2,
                    reached: apc_start,
                    kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                    introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                    end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                    byte: b'_',
                },
            );
            let mut off = stop.consumed;
            assert_eq!(input[off], b'G');

            // The end stop consumes the ESC of ESC \ but not the backslash.
            assert_eq!(
                ffi::ghostty_terminal_vt_write_until(
                    t.raw(),
                    input[off..].as_ptr(),
                    input.len() - off,
                    apc_start | apc_end,
                    &mut stop,
                ),
                GHOSTTY_SUCCESS
            );
            assert_write_stop_eq(
                &stop,
                &GhosttyTerminalWriteStop {
                    size: size_of::<GhosttyTerminalWriteStop>(),
                    consumed: content.len() + 1,
                    reached: apc_end,
                    kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                    introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                    end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                    byte: 0x1B,
                },
            );
            assert_eq!(&input[off..off + content.len()], content);
            off += stop.consumed;
            assert_eq!(off, input.len() - 1);

            // The backslash completes the escape, reaching ground only.
            if with_ground {
                assert_eq!(
                    ffi::ghostty_terminal_vt_write_until(
                        t.raw(),
                        b"\\".as_ptr(),
                        1,
                        ground | apc_start | apc_end,
                        &mut stop,
                    ),
                    GHOSTTY_SUCCESS
                );
                let mut exp = default_write_stop();
                exp.consumed = 1;
                exp.reached = ground;
                assert_write_stop_eq(&stop, &exp);
            } else {
                assert_eq!(
                    ffi::ghostty_terminal_vt_write_until(
                        t.raw(),
                        b"\\".as_ptr(),
                        1,
                        apc_start | apc_end,
                        &mut stop,
                    ),
                    GHOSTTY_NO_VALUE
                );
                let mut exp = default_write_stop();
                exp.consumed = 1;
                assert_write_stop_eq(&stop, &exp);
            }
            assert!(get_vt_ground(t.raw()));
        }
    }
}

fn vt_write_until_split_introducer() {
    let t = TermGuard::new(80, 24);
    let apc_start = GHOSTTY_TERMINAL_BOUNDARY_APC_START.0 as u32;
    let mut stop = default_write_stop();

    // SAFETY: `t` is live and all input slices / `stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"\x1b".as_ptr(),
                1,
                apc_start,
                &mut stop
            ),
            GHOSTTY_NO_VALUE
        );
        let mut exp1 = default_write_stop();
        exp1.consumed = 1;
        assert_write_stop_eq(&stop, &exp1);

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(t.raw(), b"_G".as_ptr(), 2, apc_start, &mut stop),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 1,
                reached: apc_start,
                kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                byte: b'_',
            },
        );
    }
}

fn vt_write_until_c1_introducer() {
    let t = TermGuard::new(80, 24);
    // At ground a raw C1 byte goes through the UTF-8 decoder, so the
    // introducer is only recognized from inside another sequence.
    t.vt_write(b"\x1b[1");

    let apc_start = GHOSTTY_TERMINAL_BOUNDARY_APC_START.0 as u32;
    let input = [0x9Fu8, b'G'];
    let mut stop = default_write_stop();
    // SAFETY: `t` is live and `input`/`stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                apc_start,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_write_stop_eq(
        &stop,
        &GhosttyTerminalWriteStop {
            size: size_of::<GhosttyTerminalWriteStop>(),
            consumed: 1,
            reached: apc_start,
            kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
            introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_C1,
            end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
            byte: 0x9F,
        },
    );
}

fn vt_write_until_string_end_that_reaches_ground() {
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;
    let apc_end = GHOSTTY_TERMINAL_BOUNDARY_APC_END.0 as u32;

    for (byte, end) in [
        (0x18u8, GHOSTTY_TERMINAL_STRING_END_CANCELLED),
        (0x9Cu8, GHOSTTY_TERMINAL_STRING_END_ST_C1),
    ] {
        let t = TermGuard::new(80, 24);
        t.vt_write(b"\x1b_Gab");
        let input = [byte, b'x'];
        let mut stop = default_write_stop();
        // SAFETY: `t` is live and `input`/`stop` are valid.
        unsafe {
            assert_eq!(
                ffi::ghostty_terminal_vt_write_until(
                    t.raw(),
                    input.as_ptr(),
                    input.len(),
                    ground | apc_end,
                    &mut stop,
                ),
                GHOSTTY_SUCCESS
            );
        }
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 1,
                reached: ground | apc_end,
                kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end,
                byte,
            },
        );
    }
}

fn vt_write_until_sos_and_pm_report_as_apc() {
    let apc_start = GHOSTTY_TERMINAL_BOUNDARY_APC_START.0 as u32;

    for final_byte in *b"X^" {
        let t = TermGuard::new(80, 24);
        let input = [0x1Bu8, final_byte, b'a'];
        let mut stop = default_write_stop();
        // SAFETY: `t` is live and `input`/`stop` are valid.
        unsafe {
            assert_eq!(
                ffi::ghostty_terminal_vt_write_until(
                    t.raw(),
                    input.as_ptr(),
                    input.len(),
                    apc_start,
                    &mut stop,
                ),
                GHOSTTY_SUCCESS
            );
        }
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 2,
                reached: apc_start,
                kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                byte: final_byte,
            },
        );
    }
}

fn vt_write_until_osc_start_and_bel_end() {
    let osc_start = GHOSTTY_TERMINAL_BOUNDARY_OSC_START.0 as u32;
    let osc_end = GHOSTTY_TERMINAL_BOUNDARY_OSC_END.0 as u32;
    let ground = GHOSTTY_TERMINAL_BOUNDARY_GROUND.0 as u32;

    let t = TermGuard::new(80, 24);
    let input = b"\x1b]2;title\x07x";
    let mut stop = default_write_stop();

    // SAFETY: `t` is live and `input`/`stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                osc_start | osc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 2,
                reached: osc_start,
                kind: GHOSTTY_TERMINAL_STRING_KIND_OSC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                byte: b']',
            },
        );
        let mut off = stop.consumed;

        // BEL ends the string and reaches ground on the same byte.
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input[off..].as_ptr(),
                input.len() - off,
                ground | osc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: b"2;title".len() + 1,
                reached: ground | osc_end,
                kind: GHOSTTY_TERMINAL_STRING_KIND_OSC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_BEL,
                byte: 0x07,
            },
        );
        off += stop.consumed;
        assert_eq!(off, input.len() - 1);
        assert!(get_vt_ground(t.raw()));
    }
}

fn vt_write_until_dcs_start_and_end() {
    let dcs_start = GHOSTTY_TERMINAL_BOUNDARY_DCS_START.0 as u32;
    let dcs_end = GHOSTTY_TERMINAL_BOUNDARY_DCS_END.0 as u32;

    let t = TermGuard::new(80, 24);
    let input = b"\x1bP1;2|data\x1b\\";
    let mut stop = default_write_stop();

    // SAFETY: `t` is live and `input`/`stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                dcs_start | dcs_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 2,
                reached: dcs_start,
                kind: GHOSTTY_TERMINAL_STRING_KIND_DCS,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                byte: b'P',
            },
        );
        let mut off = stop.consumed;
        assert_eq!(input[off], b'1');

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input[off..].as_ptr(),
                input.len() - off,
                dcs_start | dcs_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: b"1;2|data".len() + 1,
                reached: dcs_end,
                kind: GHOSTTY_TERMINAL_STRING_KIND_DCS,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_ST_ESC,
                byte: 0x1B,
            },
        );
        off += stop.consumed;
        assert_eq!(off, input.len() - 1);

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                b"\\".as_ptr(),
                1,
                dcs_start | dcs_end,
                &mut stop,
            ),
            GHOSTTY_NO_VALUE
        );
        assert!(get_vt_ground(t.raw()));
    }
}

fn vt_write_until_string_end_that_is_also_a_string_start() {
    let apc_end = GHOSTTY_TERMINAL_BOUNDARY_APC_END.0 as u32;
    let osc_start = GHOSTTY_TERMINAL_BOUNDARY_OSC_START.0 as u32;
    let osc_end = GHOSTTY_TERMINAL_BOUNDARY_OSC_END.0 as u32;

    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1b_a");
    let input = b"\x9d0;x\x07";
    let mut stop = default_write_stop();

    // SAFETY: `t` is live and `input`/`stop` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input.as_ptr(),
                input.len(),
                apc_end | osc_start | osc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 1,
                reached: apc_end | osc_start,
                kind: GHOSTTY_TERMINAL_STRING_KIND_APC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_C1,
                end: GHOSTTY_TERMINAL_STRING_END_ABORTED,
                byte: 0x9D,
            },
        );

        assert_eq!(
            ffi::ghostty_terminal_vt_write_until(
                t.raw(),
                input[1..].as_ptr(),
                input.len() - 1,
                apc_end | osc_start | osc_end,
                &mut stop,
            ),
            GHOSTTY_SUCCESS
        );
        assert_write_stop_eq(
            &stop,
            &GhosttyTerminalWriteStop {
                size: size_of::<GhosttyTerminalWriteStop>(),
                consumed: 4,
                reached: osc_end,
                kind: GHOSTTY_TERMINAL_STRING_KIND_OSC,
                introducer: GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC,
                end: GHOSTTY_TERMINAL_STRING_END_BEL,
                byte: 0x07,
            },
        );
    }
}

fn vt_write_split_escape_sequence() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello \x1b");
    t.vt_write(b"[1mBold\x1b[0m");
    assert_eq!(viewport_plain_string(t.raw()), "Hello Bold");
}

fn vt_write_split_combining_mark_after_base_at_right_edge() {
    let t = TermGuard::new(2, 2);
    t.vt_write("xå".as_bytes());
    t.vt_write(&[0xCC, 0xB2]);
    assert_eq!(viewport_plain_string(t.raw()), "xå\u{0332}");
}

fn get_cols_and_rows() {
    let t = TermGuard::new(80, 24);
    let mut cols: u16 = 0;
    let mut rows: u16 = 0;
    // SAFETY: `t` is live and `cols`/`rows` are valid writable `u16`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLS,
                (&mut cols as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_ROWS,
                (&mut rows as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(cols, 80);
    assert_eq!(rows, 24);
}

fn get_cursor_position() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut x: u16 = 0;
    let mut y: u16 = 0;
    // SAFETY: `t` is live and `x`/`y` are valid writable `u16`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_X,
                (&mut x as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_Y,
                (&mut y as *mut u16).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(x, 5);
    assert_eq!(y, 0);
}

fn get_vt_processing_error() {
    struct ToggleAlloc {
        fail: Cell<bool>,
    }
    unsafe extern "C" fn toggle_alloc(
        ctx: *mut c_void,
        len: usize,
        _align: u8,
        _ret: usize,
    ) -> *mut c_void {
        // SAFETY: `ctx` points to local `ToggleAlloc` on caller stack.
        let state = unsafe { &*ctx.cast::<ToggleAlloc>() };
        if state.fail.get() {
            return ptr::null_mut();
        }
        let mut buf = vec![0u8; len].into_boxed_slice();
        let ptr = buf.as_mut_ptr();
        core::mem::forget(buf);
        ptr.cast()
    }
    unsafe extern "C" fn toggle_free(
        _ctx: *mut c_void,
        memory: *mut c_void,
        memory_len: usize,
        _align: u8,
        _ret: usize,
    ) {
        if !memory.is_null() && memory_len > 0 {
            // SAFETY: Matches `Vec::into_boxed_slice` in `toggle_alloc`.
            let _ = unsafe {
                Box::from_raw(ptr::slice_from_raw_parts_mut(
                    memory.cast::<u8>(),
                    memory_len,
                ))
            };
        }
    }

    let state = ToggleAlloc {
        fail: Cell::new(false),
    };
    let vtable = GhosttyAllocatorVtable {
        alloc: Some(toggle_alloc),
        resize: None,
        remap: None,
        free: Some(toggle_free),
        reserved: [ptr::null_mut(); 4],
    };
    let alloc = GhosttyAllocator {
        ctx: (&state as *const ToggleAlloc).cast_mut().cast(),
        vtable: &vtable,
    };

    let mut raw: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `alloc` and `state` outlive the `TermGuard` created below.
    let rc = unsafe { ffi::ghostty_terminal_new(&alloc, &mut raw, 80, 24) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let t = TermGuard(raw);

    let mut processing_error = true;
    // SAFETY: `t` is live and `processing_error` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR,
                (&mut processing_error as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!processing_error);

        // Force an allocation failure during a terminal-owned VT update.
        state.fail.set(true);
        t.vt_write(b"\x1B]2;unavailable\x1B\\");
        state.fail.set(false);

        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR,
                (&mut processing_error as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(processing_error);

        ffi::ghostty_terminal_reset(t.raw());
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR,
                (&mut processing_error as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(processing_error);
    }
    // Drop `t` before `alloc` and `state` go out of scope.
    drop(t);
}

fn get_null() {
    let mut cols: u16 = 0;
    // SAFETY: Testing NULL terminal rejection.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            ptr::null_mut(),
            GHOSTTY_TERMINAL_DATA_COLS,
            (&mut cols as *mut u16).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn get_cursor_visible() {
    let t = TermGuard::new(80, 24);
    let mut visible = false;
    // SAFETY: `t` is live and `visible` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE,
                (&mut visible as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(visible);

        // DEC mode 25 controls cursor visibility.
        set_mode(t.raw(), 25, false, false);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE,
                (&mut visible as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!visible);
    }
}

fn get_cursor_at_prompt() {
    let t = TermGuard::new(80, 24);
    let mut at_prompt = true;
    // SAFETY: `t` is live and `at_prompt` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT,
                (&mut at_prompt as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!at_prompt);

        t.vt_write(b"\x1b]133;A\x07");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT,
                (&mut at_prompt as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(at_prompt);

        t.vt_write(b"\x1b[?1049h");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT,
                (&mut at_prompt as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!at_prompt);
    }
}

fn get_active_screen() {
    let t = TermGuard::new(80, 24);
    let mut screen = GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
    // SAFETY: `t` is live and `screen` is valid writable storage.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            t.raw(),
            GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN,
            (&mut screen as *mut GhosttyTerminalScreen).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(screen, GHOSTTY_TERMINAL_SCREEN_PRIMARY);
}

fn get_kitty_keyboard_flags() {
    let t = TermGuard::new(80, 24);
    let mut flags: u8 = 0xFF;
    // SAFETY: `t` is live and `flags` is valid writable `u8`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS,
                (&mut flags as *mut u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(flags, 0);

        // Push kitty flags via VT sequence: CSI > 3 u
        t.vt_write(b"\x1b[>3u");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS,
                (&mut flags as *mut u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(flags, 3);
    }
}

fn get_modify_other_keys_state_2() {
    let t = TermGuard::new(80, 24);
    let mut on = true;
    // SAFETY: `t` is live and `on` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2,
                (&mut on as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!on);

        let on_seq = b"\x1b[>4;2m";
        let offs: [&[u8]; 8] = [
            b"\x1b[>4;1m",
            b"\x1b[>4;0m",
            b"\x1b[>4m",
            b"\x1b[>m",
            b"\x1b[>1m",
            b"\x1b[>4n",
            b"\x1b[!p",
            b"\x1bc",
        ];
        for off in offs {
            t.vt_write(on_seq);
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2,
                    (&mut on as *mut bool).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(on);

            t.vt_write(off);
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2,
                    (&mut on as *mut bool).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(!on);
        }

        // Sequences the parser refuses leave the state alone.
        t.vt_write(on_seq);
        for ignored in [b"\x1b[>3m".as_slice(), b"\x1b[>4;2;1m".as_slice()] {
            t.vt_write(ignored);
        }
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2,
                (&mut on as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(on);

        ffi::ghostty_terminal_reset(t.raw());
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2,
                (&mut on as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!on);
    }
}

fn get_mouse_tracking() {
    let t = TermGuard::new(80, 24);
    let mut tracking = true;
    // SAFETY: `t` is live and `tracking` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING,
                (&mut tracking as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!tracking);

        for mode in [9u16, 1000, 1002, 1003] {
            set_mode(t.raw(), mode, false, true);
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING,
                    (&mut tracking as *mut bool).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert!(tracking);
            set_mode(t.raw(), mode, false, false);
        }

        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING,
                (&mut tracking as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!tracking);
    }
}

fn get_total_rows() {
    let t = TermGuard::new(80, 24);
    let mut total: usize = 0;
    // SAFETY: `t` is live and `total` is valid writable `usize`.
    let rc = unsafe {
        ffi::ghostty_terminal_get(
            t.raw(),
            GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
            (&mut total as *mut usize).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(total >= 24);
}

fn get_scrollback_rows() {
    let t = TermGuard::new(80, 3);
    let mut scrollback: usize = 99;
    // SAFETY: `t` is live and `scrollback` is valid writable `usize`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut scrollback as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(scrollback, 0);

        // Write enough lines to push content into scrollback (34 bytes matches Ghostty test).
        t.vt_write(b"line1\r\nline2\r\nline3\r\nline4\r\nline5\r");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut scrollback as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(scrollback, 2);
    }
}

fn get_configured_scrollback_limits() {
    let t = TermGuard::new(80, 3);
    let mut value: usize = 0;

    // SAFETY: `t` is live and all value pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, 10_000);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let max_bytes: usize = 0;
        let max_lines: usize = 12;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&max_bytes as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                (&max_lines as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, max_bytes);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, max_lines);

        // Configured limits belong to the primary screen and remain readable on alt screen.
        t.vt_write(b"\x1b[?1049h");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, max_bytes);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, max_lines);

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(value, 10_000);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let unlimited: usize = usize::MAX;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&unlimited as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES,
                (&mut value as *mut usize).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn get_invalid() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing invalid data key rejection.
    let rc = unsafe {
        ffi::ghostty_terminal_get(t.raw(), GHOSTTY_TERMINAL_DATA_INVALID, ptr::null_mut())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn set_default_cursor_style_and_blink() {
    let t = TermGuard::new(80, 24);
    let rs = RenderStateGuard::new();

    let query_cursor =
        |term: GhosttyTerminal, state: GhosttyRenderState| -> (GhosttyCursorStyle, bool) {
            let mut style = GHOSTTY_CURSOR_STYLE_BLOCK;
            let mut blink = false;
            // SAFETY: `term` and `state` are live handles.
            unsafe {
                assert_eq!(
                    ffi::ghostty_render_state_update(state, term),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(
                    ffi::ghostty_render_state_get(
                        state,
                        GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE,
                        (&mut style as *mut GhosttyCursorStyle).cast(),
                    ),
                    GHOSTTY_SUCCESS
                );
                assert_eq!(
                    ffi::ghostty_render_state_get(
                        state,
                        GHOSTTY_RENDER_STATE_DATA_CURSOR_BLINKING,
                        (&mut blink as *mut bool).cast(),
                    ),
                    GHOSTTY_SUCCESS
                );
            }
            (style, blink)
        };

    // SAFETY: `t` is live and pointers refer to valid stack storage.
    unsafe {
        let mut default_style = GHOSTTY_CURSOR_STYLE_BAR;
        let default_blink = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE,
                (&default_style as *const GhosttyCursorStyle).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_BLINK,
                (&default_blink as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Setting defaults applies them immediately while the cursor is still default.
        assert_eq!(
            query_cursor(t.raw(), rs.raw()),
            (GHOSTTY_CURSOR_STYLE_BAR, true)
        );

        // An explicit DECSCUSR style overrides the configured defaults.
        t.vt_write(b"\x1b[2 q");
        assert_eq!(
            query_cursor(t.raw(), rs.raw()),
            (GHOSTTY_CURSOR_STYLE_BLOCK, false)
        );

        // Changing defaults does not override an explicit cursor style.
        default_style = GHOSTTY_CURSOR_STYLE_UNDERLINE;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE,
                (&default_style as *const GhosttyCursorStyle).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            query_cursor(t.raw(), rs.raw()),
            (GHOSTTY_CURSOR_STYLE_BLOCK, false)
        );

        // DECSCUSR reset restores the configured default style and blink.
        t.vt_write(b"\x1b[0 q");
        assert_eq!(
            query_cursor(t.raw(), rs.raw()),
            (GHOSTTY_CURSOR_STYLE_UNDERLINE, true)
        );

        // RIS also restores cursor defaults from Terminal-owned state.
        t.vt_write(b"\x1b[2 q");
        ffi::ghostty_terminal_reset(t.raw());
        assert_eq!(
            query_cursor(t.raw(), rs.raw()),
            (GHOSTTY_CURSOR_STYLE_UNDERLINE, true)
        );
    }
}

fn set_resize_pull_scrollback() {
    // Default (true): growing rows pulls lines from scrollback into the active screen.
    let t1 = TermGuard::new(80, 3);
    t1.vt_write(b"1\r\n2\r\n3\r\n4\r\n5");
    let mut sb: usize = 0;
    // SAFETY: `t1` is live and `sb` is valid writable `usize`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t1.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut sb as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sb, 2);
        assert_eq!(
            ffi::ghostty_terminal_resize(t1.raw(), 80, 5, 9, 18),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t1.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut sb as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sb, 0);
    }

    // Disabled (false): growing rows leaves scrollback lines in scrollback.
    let t2 = TermGuard::new(80, 3);
    let disabled = false;
    // SAFETY: `t2` is live and pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t2.raw(),
                GHOSTTY_TERMINAL_OPT_RESIZE_PULL_SCROLLBACK,
                (&disabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t2.vt_write(b"1\r\n2\r\n3\r\n4\r\n5");
        assert_eq!(
            ffi::ghostty_terminal_resize(t2.raw(), 80, 5, 9, 18),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t2.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut sb as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sb, 2);

        // NULL restores the default (true); move cursor back to the bottom row so
        // growing rows pulls scrollback (matching Ghostty `PageList.zig:3192`).
        assert_eq!(
            ffi::ghostty_terminal_set(
                t2.raw(),
                GHOSTTY_TERMINAL_OPT_RESIZE_PULL_SCROLLBACK,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        t2.vt_write(b"\r\n6\r\n7");
        assert_eq!(
            ffi::ghostty_terminal_resize(t2.raw(), 80, 7, 9, 18),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t2.raw(),
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                (&mut sb as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(sb, 0);
    }
}

fn set_and_get_selection() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut start_ref = empty_ref();
    let mut end_ref = empty_ref();
    let mut out = GhosttySelection {
        start: empty_ref(),
        end: empty_ref(),
        rectangle: false,
    };

    // SAFETY: `t` is live and all ref/selection structs are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(4, 0), &mut end_ref),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SELECTION,
                (&mut out as *mut GhosttySelection).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: true,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SELECTION,
                (&sel as *const GhosttySelection).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SELECTION,
                (&mut out as *mut GhosttySelection).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        let mut eq = false;
        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &out, &mut eq),
            GHOSTTY_SUCCESS
        );
        assert!(eq);
        assert!(out.rectangle);

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_SELECTION, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_SELECTION,
                (&mut out as *mut GhosttySelection).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn selection_derivation_helpers() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"  Hello  \r\nWorld");

    let mut out = GhosttySelection {
        start: empty_ref(),
        end: empty_ref(),
        rectangle: false,
    };
    let mut word_ref = empty_ref();
    let mut empty_cell_ref = empty_ref();
    let mut line_ref = empty_ref();
    let mut between_start_ref = empty_ref();
    let mut between_end_ref = empty_ref();

    // SAFETY: `t` is live and all ref/option/selection structs are properly sized.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(3, 0), &mut word_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(20, 0), &mut empty_cell_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 0), &mut line_ref),
            GHOSTTY_SUCCESS
        );

        let mut word_opts = GhosttyTerminalSelectWordOptions {
            size: size_of::<GhosttyTerminalSelectWordOptions>(),
            r#ref: word_ref,
            boundary_codepoints: ptr::null(),
            boundary_codepoints_len: 0,
        };
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &word_opts, &mut out),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_point_active(t.raw(), &out.start).x, 2);
        assert_eq!(get_point_active(t.raw(), &out.end).x, 6);

        word_opts.r#ref = empty_cell_ref;
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &word_opts, &mut out),
            GHOSTTY_NO_VALUE
        );

        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(20, 1), &mut between_start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 1), &mut between_end_ref),
            GHOSTTY_SUCCESS
        );

        let word_between_opts = GhosttyTerminalSelectWordBetweenOptions {
            size: size_of::<GhosttyTerminalSelectWordBetweenOptions>(),
            start: between_start_ref,
            end: between_end_ref,
            boundary_codepoints: ptr::null(),
            boundary_codepoints_len: 0,
        };
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &word_between_opts, &mut out),
            GHOSTTY_SUCCESS
        );
        let s = get_point_active(t.raw(), &out.start);
        let e = get_point_active(t.raw(), &out.end);
        assert_eq!((s.x, s.y), (0, 1));
        assert_eq!((e.x, e.y), (4, 1));

        let mut line_opts = GhosttyTerminalSelectLineOptions {
            size: size_of::<GhosttyTerminalSelectLineOptions>(),
            r#ref: line_ref,
            whitespace: ptr::null(),
            whitespace_len: 0,
            semantic_prompt_boundary: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_select_line(t.raw(), &line_opts, &mut out),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_point_active(t.raw(), &out.start).x, 2);
        assert_eq!(get_point_active(t.raw(), &out.end).x, 6);

        assert_eq!(
            ffi::ghostty_terminal_select_all(t.raw(), &mut out),
            GHOSTTY_SUCCESS
        );
        let s = get_point_active(t.raw(), &out.start);
        let e = get_point_active(t.raw(), &out.end);
        assert_eq!((s.x, s.y), (2, 0));
        assert_eq!((e.x, e.y), (4, 1));

        assert_eq!(
            ffi::ghostty_terminal_select_output(t.raw(), &line_ref, &mut out),
            GHOSTTY_NO_VALUE
        );

        // The size rule for the three option structs.
        let line_base = offset_of!(GhosttyTerminalSelectLineOptions, semantic_prompt_boundary)
            + size_of::<bool>();
        line_opts.size = line_base - 1;
        assert_eq!(
            ffi::ghostty_terminal_select_line(t.raw(), &line_opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );
        line_opts.size = line_base;
        assert_eq!(
            ffi::ghostty_terminal_select_line(t.raw(), &line_opts, &mut out),
            GHOSTTY_SUCCESS
        );

        #[repr(C)]
        struct LargerLine {
            opts: GhosttyTerminalSelectLineOptions,
            extra: [u8; 8],
        }
        let mut large_line: LargerLine = core::mem::zeroed();
        large_line.opts.size = size_of::<LargerLine>();
        large_line.opts.r#ref = line_ref;
        assert_eq!(
            ffi::ghostty_terminal_select_line(t.raw(), &large_line.opts, &mut out),
            GHOSTTY_SUCCESS
        );
        large_line.extra[7] = 1;
        assert_eq!(
            ffi::ghostty_terminal_select_line(t.raw(), &large_line.opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );

        #[repr(C)]
        struct LargerWord {
            opts: GhosttyTerminalSelectWordOptions,
            extra: [u8; 8],
        }
        let word_base = offset_of!(GhosttyTerminalSelectWordOptions, boundary_codepoints_len)
            + size_of::<usize>();
        let mut large_word: LargerWord = core::mem::zeroed();
        large_word.opts.size = word_base - 1;
        large_word.opts.r#ref = word_ref;
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &large_word.opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );
        large_word.opts.size = size_of::<GhosttyTerminalSelectWordOptions>();
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &large_word.opts, &mut out),
            GHOSTTY_SUCCESS
        );
        large_word.opts.size = size_of::<LargerWord>();
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &large_word.opts, &mut out),
            GHOSTTY_SUCCESS
        );
        large_word.extra[0] = 1;
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &large_word.opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );

        #[repr(C)]
        struct LargerBetween {
            opts: GhosttyTerminalSelectWordBetweenOptions,
            extra: [u8; 8],
        }
        let between_base = offset_of!(
            GhosttyTerminalSelectWordBetweenOptions,
            boundary_codepoints_len
        ) + size_of::<usize>();
        let mut large_between: LargerBetween = core::mem::zeroed();
        large_between.opts = word_between_opts;
        large_between.opts.size = between_base - 1;
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &large_between.opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );
        large_between.opts.size = size_of::<GhosttyTerminalSelectWordBetweenOptions>();
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &large_between.opts, &mut out),
            GHOSTTY_SUCCESS
        );
        large_between.opts.size = size_of::<LargerBetween>();
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &large_between.opts, &mut out),
            GHOSTTY_SUCCESS
        );
        large_between.extra[0] = 1;
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &large_between.opts, &mut out),
            GHOSTTY_INVALID_VALUE
        );

        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), ptr::null(), &mut out),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_select_word(t.raw(), &word_opts, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), ptr::null(), &mut out),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_select_word_between(t.raw(), &word_between_opts, ptr::null_mut(),),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_adjust_mutates_snapshot_end() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut start_ref = empty_ref();
    let mut end_ref = empty_ref();
    // SAFETY: `t` is live and all refs/selections are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(1, 0), &mut end_ref),
            GHOSTTY_SUCCESS
        );

        let mut sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_selection_adjust(
                t.raw(),
                &mut sel,
                GHOSTTY_SELECTION_ADJUST_RIGHT
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_point_active(t.raw(), &sel.start).x, 0);
        assert_eq!(get_point_active(t.raw(), &sel.end).x, 2);

        assert_eq!(
            ffi::ghostty_terminal_selection_adjust(
                t.raw(),
                &mut sel,
                GHOSTTY_SELECTION_ADJUST_LEFT
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_point_active(t.raw(), &sel.start).x, 0);
        assert_eq!(get_point_active(t.raw(), &sel.end).x, 1);

        sel = GhosttySelection {
            start: end_ref,
            end: start_ref,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_selection_adjust(
                t.raw(),
                &mut sel,
                GHOSTTY_SELECTION_ADJUST_RIGHT
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(get_point_active(t.raw(), &sel.start).x, 1);
        assert_eq!(get_point_active(t.raw(), &sel.end).x, 1);
    }
}

fn selection_order_and_selection_ordered() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello\r\nWorld");

    let mut start_ref = empty_ref();
    let mut end_ref = empty_ref();
    // SAFETY: `t` is live and all refs/selections are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(3, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(1, 1), &mut end_ref),
            GHOSTTY_SUCCESS
        );

        let sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: true,
        };

        let mut order = GHOSTTY_SELECTION_ORDER_FORWARD;
        assert_eq!(
            ffi::ghostty_terminal_selection_order(t.raw(), &sel, &mut order),
            GHOSTTY_SUCCESS
        );
        assert_eq!(order, GHOSTTY_SELECTION_ORDER_MIRRORED_FORWARD);

        let mut out = GhosttySelection {
            start: empty_ref(),
            end: empty_ref(),
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_selection_ordered(
                t.raw(),
                &sel,
                GHOSTTY_SELECTION_ORDER_FORWARD,
                &mut out,
            ),
            GHOSTTY_SUCCESS
        );
        let s = get_point_active(t.raw(), &out.start);
        let e = get_point_active(t.raw(), &out.end);
        assert_eq!((s.x, s.y), (1, 0));
        assert_eq!((e.x, e.y), (3, 1));
        assert!(out.rectangle);

        assert_eq!(
            ffi::ghostty_terminal_selection_ordered(
                t.raw(),
                &sel,
                GHOSTTY_SELECTION_ORDER_REVERSE,
                &mut out,
            ),
            GHOSTTY_SUCCESS
        );
        let s = get_point_active(t.raw(), &out.start);
        let e = get_point_active(t.raw(), &out.end);
        assert_eq!((s.x, s.y), (3, 1));
        assert_eq!((e.x, e.y), (1, 0));
        assert!(out.rectangle);
    }
}

fn selection_contains() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello\r\nWorld");

    let mut start_ref = empty_ref();
    let mut end_ref = empty_ref();
    let mut contains = false;
    // SAFETY: `t` is live and all refs/selections are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(3, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(1, 1), &mut end_ref),
            GHOSTTY_SUCCESS
        );

        let linear = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_terminal_selection_contains(
                t.raw(),
                &linear,
                active_pt(4, 0),
                &mut contains
            ),
            GHOSTTY_SUCCESS
        );
        assert!(contains);

        assert_eq!(
            ffi::ghostty_terminal_selection_contains(
                t.raw(),
                &linear,
                active_pt(2, 0),
                &mut contains
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!contains);

        let rectangle = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: true,
        };
        assert_eq!(
            ffi::ghostty_terminal_selection_contains(
                t.raw(),
                &rectangle,
                active_pt(2, 0),
                &mut contains,
            ),
            GHOSTTY_SUCCESS
        );
        assert!(contains);
    }
}

fn selection_equal() {
    let t = TermGuard::new(80, 24);
    let other_t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");
    other_t.vt_write(b"Hello");

    let mut start_ref = empty_ref();
    let mut end_ref = empty_ref();
    let mut other_end_ref = empty_ref();
    let mut cross_terminal_ref = empty_ref();

    // SAFETY: Both terminals are live and all refs/selections are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(1, 0), &mut end_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(2, 0), &mut other_end_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(other_t.raw(), active_pt(1, 0), &mut cross_terminal_ref),
            GHOSTTY_SUCCESS
        );

        let sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: false,
        };
        let equal_sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: false,
        };
        let different_endpoint = GhosttySelection {
            start: start_ref,
            end: other_end_ref,
            rectangle: false,
        };
        let different_rectangle = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: true,
        };
        let cross_terminal = GhosttySelection {
            start: start_ref,
            end: cross_terminal_ref,
            rectangle: false,
        };

        let mut equal = false;
        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &equal_sel, &mut equal),
            GHOSTTY_SUCCESS
        );
        assert!(equal);

        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &different_endpoint, &mut equal),
            GHOSTTY_SUCCESS
        );
        assert!(!equal);

        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &different_rectangle, &mut equal),
            GHOSTTY_SUCCESS
        );
        assert!(!equal);

        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &cross_terminal, &mut equal),
            GHOSTTY_SUCCESS
        );
        assert!(!equal);

        assert_eq!(
            ffi::ghostty_terminal_selection_equal(t.raw(), &sel, &equal_sel, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn selection_order_invalid_values() {
    let t = TermGuard::new(80, 24);
    let mut order = GHOSTTY_SELECTION_ORDER_FORWARD;
    // SAFETY: Testing NULL terminal and NULL selection rejection.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_selection_order(ptr::null_mut(), ptr::null(), &mut order),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_selection_order(t.raw(), ptr::null(), &mut order),
            GHOSTTY_INVALID_VALUE
        );
    }
}

// ---------------------------------------------------------------------------
// grid_ref, point_from_grid_ref, and callback options
// ---------------------------------------------------------------------------

fn grid_ref() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut out_ref = empty_ref();
    let mut out_cell: GhosttyCell = 0;
    let mut cp: u32 = 0;
    // SAFETY: `t` is live and all out-pointers refer to valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(0, 0), &mut out_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_grid_ref_cell(&out_ref, &mut out_cell),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_cell_get(
                out_cell,
                GHOSTTY_CELL_DATA_CODEPOINT,
                (&mut cp as *mut u32).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(cp, u32::from(b'H'));
}

fn grid_ref_null_terminal() {
    let mut out_ref = empty_ref();
    // SAFETY: Testing NULL terminal rejection.
    let rc =
        unsafe { ffi::ghostty_terminal_grid_ref(ptr::null_mut(), active_pt(0, 0), &mut out_ref) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn point_from_grid_ref_roundtrip_active() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut gref = empty_ref();
    let mut coord = GhosttyPointCoordinate { x: 0, y: 0 };
    // SAFETY: `t` is live and `gref`/`coord` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(2, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_point_from_grid_ref(
                t.raw(),
                &gref,
                GHOSTTY_POINT_TAG_ACTIVE,
                &mut coord,
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(coord.x, 2);
    assert_eq!(coord.y, 0);
}

fn point_from_grid_ref_roundtrip_viewport() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"Hello");

    let mut gref = empty_ref();
    let mut coord = GhosttyPointCoordinate { x: 99, y: 99 };
    // SAFETY: `t` is live and `gref`/`coord` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), viewport_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_point_from_grid_ref(
                t.raw(),
                &gref,
                GHOSTTY_POINT_TAG_VIEWPORT,
                &mut coord,
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(coord.x, 0);
    assert_eq!(coord.y, 0);
}

fn point_from_grid_ref_history_ref_to_active_returns_no_value() {
    let t = TermGuard::new(80, 4);
    for _ in 0..10 {
        t.vt_write(b"line\n");
    }

    let mut gref = empty_ref();
    let mut coord = GhosttyPointCoordinate { x: 99, y: 99 };
    // SAFETY: `t` is live and `gref`/`coord` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(t.raw(), screen_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_point_from_grid_ref(
                t.raw(),
                &gref,
                GHOSTTY_POINT_TAG_SCREEN,
                &mut coord,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(coord.y, 0);

        assert_eq!(
            ffi::ghostty_terminal_point_from_grid_ref(
                t.raw(),
                &gref,
                GHOSTTY_POINT_TAG_ACTIVE,
                &mut coord,
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn point_from_grid_ref_null_terminal() {
    let gref = empty_ref();
    // SAFETY: Testing NULL terminal and NULL out rejection.
    let rc = unsafe {
        ffi::ghostty_terminal_point_from_grid_ref(
            ptr::null_mut(),
            &gref,
            GHOSTTY_POINT_TAG_ACTIVE,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn point_from_grid_ref_null_node() {
    let t = TermGuard::new(80, 24);
    let gref = empty_ref();
    // SAFETY: Testing NULL node and NULL out rejection.
    let rc = unsafe {
        ffi::ghostty_terminal_point_from_grid_ref(
            t.raw(),
            &gref,
            GHOSTTY_POINT_TAG_ACTIVE,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn set_write_pty_callback_decrqm() {
    thread_local! {
        static STATE: RefCell<(Option<Vec<u8>>, usize, usize)> = const { RefCell::new((None, 0, 0)) };
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.0 = Some(slice.to_vec());
            st.1 = ud as usize;
            st.2 += 1;
        });
    }
    STATE.with(|s| *s.borrow_mut() = (None, 0, 0));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 42;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // DECRQM for wraparound mode (mode 7, set by default).
    t.vt_write(b"\x1B[?7$p");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.0.as_deref(), Some(b"\x1B[?7;1$y".as_slice()));
        assert_eq!(st.1, sentinel_addr);
        assert_eq!(st.2, 1);
    });

    t.vt_write(b"\x1B[4h\x1B[4$p");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.2, 2);
        assert_eq!(st.0.as_deref(), Some(b"\x1B[4;1$y".as_slice()));
        assert_eq!(st.1, sentinel_addr);
    });
}

fn write_pty_receives_decrqss_response() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>` and `ptr` is valid for `len`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[1m\x1BP$qm\x1B\\");
    assert_eq!(last_data.as_deref(), Some(b"\x1BP1$r0;1m\x1B\\".as_slice()));
}

fn write_pty_receives_osc_color_query_response() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B]10;rgb:01/02/03\x1B\\");
    assert!(last_data.is_none());

    t.vt_write(b"\x1B]10;?\x1B\\");
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1B]10;rgb:0101/0202/0303\x1B\\".as_slice())
    );
}

fn set_write_pty_without_callback_ignores_queries() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1B[?7$p");
    t.vt_write(b"\x1B[4$p");
}

fn set_write_pty_null_clears_callback() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        _ptr: *const u8,
        _len: usize,
    ) {
        // SAFETY: `ud` points to local `bool`.
        unsafe { *ud.cast::<bool>() = true };
    }

    let t = TermGuard::new(80, 24);
    let mut called = false;
    // SAFETY: `called` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut called as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_WRITE_PTY, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[?7$p");
    assert!(!called);
}

fn set_bell_callback() {
    thread_local! {
        static STATE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    unsafe extern "C" fn bell_cb(_term: GhosttyTerminal, ud: *mut c_void) {
        STATE.with(|s| {
            let (count, _) = s.get();
            s.set((count + 1, ud as usize));
        });
    }
    STATE.with(|s| s.set((0, 0)));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 99;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_BELL,
                (bell_cb as GhosttyTerminalBellFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x07");
    assert_eq!(STATE.with(Cell::get), (1, sentinel_addr));

    t.vt_write(b"\x07\x07");
    assert_eq!(STATE.with(Cell::get), (3, sentinel_addr));
}

fn bell_without_callback_is_silent() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x07");
}

fn set_enquiry_callback() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }
    unsafe extern "C" fn enquiry_cb(_term: GhosttyTerminal, _ud: *mut c_void) -> GhosttyString {
        ghostty_str(b"OK")
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_ENQUIRY,
                (enquiry_cb as GhosttyTerminalEnquiryFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x05");
    assert_eq!(last_data.as_deref(), Some(b"OK".as_slice()));
}

fn enquiry_without_callback_is_silent() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x05");
}

fn set_xtversion_callback() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }
    unsafe extern "C" fn xtversion_cb(_term: GhosttyTerminal, _ud: *mut c_void) -> GhosttyString {
        ghostty_str(b"myterm 1.0")
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XTVERSION,
                (xtversion_cb as GhosttyTerminalXtversionFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[>q");
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1BP>|myterm 1.0\x1B\\".as_slice())
    );
}

fn xtversion_without_callback_reports_default() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[>q");
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1BP>|libghostty\x1B\\".as_slice())
    );
}

fn set_terminfo_name_option() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // While no name is set the TN query goes unanswered; Co is served from static map.
    let tn_hex = bytes_to_hex_upper(b"TN");
    let query = format!("\x1BP+q{tn_hex}\x1B\\");
    t.vt_write(query.as_bytes());
    assert!(last_data.is_none());

    let co_hex = bytes_to_hex_upper(b"Co");
    let co_query = format!("\x1BP+q{co_hex}\x1B\\");
    t.vt_write(co_query.as_bytes());
    let expected_co = format!("\x1BP1+r{co_hex}={}\x1B\\", bytes_to_hex_upper(b"256"));
    assert_eq!(last_data.as_deref(), Some(expected_co.as_bytes()));
    last_data = None;

    // The name is copied, so mutating the caller's buffer afterwards has no effect.
    let mut name = *b"xterm-256color";
    let value = ghostty_str(&name);
    // SAFETY: `value` is valid for the duration of `ghostty_terminal_set`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_TERMINFO_NAME,
                (&value as *const GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    name.fill(b'z');

    t.vt_write(query.as_bytes());
    let expected_tn = format!(
        "\x1BP1+r{tn_hex}={}\x1B\\",
        bytes_to_hex_upper(b"xterm-256color")
    );
    assert_eq!(last_data.as_deref(), Some(expected_tn.as_bytes()));

    // Clearing with NULL leaves the query unanswered again.
    last_data = None;
    // SAFETY: Clearing option with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_TERMINFO_NAME, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(query.as_bytes());
    assert!(last_data.is_none());

    // Names beyond the maximum are rejected rather than truncated.
    let long = [b'a'; MAX_TERMINFO_NAME_BYTES + 1];
    let long_value = ghostty_str(&long);
    // SAFETY: `long_value` is a valid `GhosttyString` pointer.
    let rc = unsafe {
        ffi::ghostty_terminal_set(
            t.raw(),
            GHOSTTY_TERMINAL_OPT_TERMINFO_NAME,
            (&long_value as *const GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn set_title_changed_callback() {
    thread_local! {
        static STATE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    unsafe extern "C" fn title_changed(_term: GhosttyTerminal, ud: *mut c_void) {
        STATE.with(|s| {
            let (count, _) = s.get();
            s.set((count + 1, ud as usize));
        });
    }
    STATE.with(|s| s.set((0, 0)));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 77;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_TITLE_CHANGED,
                (title_changed as GhosttyTerminalTitleChangedFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B]2;Hello\x1B\\");
    assert_eq!(STATE.with(Cell::get), (1, sentinel_addr));

    t.vt_write(b"\x1B]2;World\x1B\\");
    assert_eq!(STATE.with(Cell::get), (2, sentinel_addr));
}

fn set_render_hold_callback() {
    thread_local! {
        static STATE: RefCell<(Vec<bool>, usize)> = const { RefCell::new((Vec::new(), 0)) };
    }
    unsafe extern "C" fn hold_cb(_term: GhosttyTerminal, ud: *mut c_void, held: bool) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.0.push(held);
            st.1 = ud as usize;
        });
    }
    STATE.with(|s| *s.borrow_mut() = (Vec::new(), 0));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 0;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_RENDER_HOLD,
                (hold_cb as GhosttyTerminalRenderHoldFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // A set during a hold and a reset without a hold are ignored.
    let frame = b"\x1b[?2026h\x1b[?2026hA\x1b[?2026l\x1b[?2026l";
    t.vt_write(frame);
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.0, vec![true, false]);
        assert_eq!(st.1, sentinel_addr);
    });

    // Resize and reset turn the mode off and end the hold.
    let begin = b"\x1b[?2026h";
    STATE.with(|s| s.borrow_mut().0.clear());
    t.vt_write(begin);
    // SAFETY: `t` is a live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 80, 24, 9, 18),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(begin);
    // SAFETY: `t` is a live terminal handle.
    unsafe {
        ffi::ghostty_terminal_reset(t.raw());
        ffi::ghostty_terminal_reset(t.raw());
    }
    STATE.with(|s| assert_eq!(s.borrow().0, vec![true, false, true, false]));

    // Changing the mode ourselves (e.g. for a timeout) isn't reported.
    STATE.with(|s| s.borrow_mut().0.clear());
    t.vt_write(begin);
    set_mode(t.raw(), 2026, false, false);
    assert!(!get_mode(t.raw(), 2026, false));
    STATE.with(|s| assert_eq!(s.borrow().0, vec![true]));

    // Clearing the callback silences it.
    STATE.with(|s| s.borrow_mut().0.clear());
    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_RENDER_HOLD, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(frame);
    STATE.with(|s| assert!(s.borrow().0.is_empty()));
}

fn title_changed_without_callback_is_silent() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1B]2;Hello\x1B\\");
}

// Note: `kitty_image_medium_temp_file empty output` is skipped because
// `kitty_graphics` is compiled out per `docs/EXCEPTIONS.md`.

fn set_desktop_notification_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_ud: usize,
        title: Vec<u8>,
        body: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        notification: *const GhosttyTerminalDesktopNotification,
    ) {
        // SAFETY: Callback passes a valid non-null notification descriptor.
        let n = unsafe { &*notification };
        let title = if n.title.len > 0 {
            // SAFETY: Title slice is valid for `n.title.len` bytes during callback.
            unsafe { core::slice::from_raw_parts(n.title.ptr, n.title.len) }
        } else {
            &[]
        };
        let body = if n.body.len > 0 {
            // SAFETY: Body slice is valid for `n.body.len` bytes during callback.
            unsafe { core::slice::from_raw_parts(n.body.ptr, n.body.len) }
        } else {
            &[]
        };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_ud = ud as usize;
            st.title = title.to_vec();
            st.body = body.to_vec();
        });
    }
    STATE.with(|s| *s.borrow_mut() = State::default());

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 99;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION,
                (cb as GhosttyTerminalDesktopNotificationFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B]777;notify;Codex;");
    STATE.with(|s| assert_eq!(s.borrow().count, 0));
    t.vt_write(b"Needs attention\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.title, b"Codex");
        assert_eq!(st.body, b"Needs attention");
    });

    t.vt_write(b"\x1B]9;Build complete\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 2);
        assert_eq!(st.title, b"");
        assert_eq!(st.body, b"Build complete");
    });

    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1B]9;Build complete\x07");
    STATE.with(|s| assert_eq!(s.borrow().count, 2));
}

fn set_resize_window_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_ud: usize,
        last_tag: GhosttyTerminalResizeWindowTag,
        rows: u16,
        cols: u16,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        req: *const GhosttyTerminalResizeWindow,
    ) {
        // SAFETY: Callback passes a valid non-null resize request.
        let r = unsafe { &*req };
        // SAFETY: `tag == GRID` implies the `grid` union field is active.
        let grid = unsafe { r.value.grid };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_ud = ud as usize;
            st.last_tag = r.tag;
            st.rows = grid.rows;
            st.cols = grid.columns;
        });
    }
    STATE.with(|s| *s.borrow_mut() = State::default());

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 44;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_RESIZE_WINDOW,
                (cb as GhosttyTerminalResizeWindowFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[8;30;100t");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.last_tag, GHOSTTY_TERMINAL_RESIZE_WINDOW_GRID);
        assert_eq!(st.rows, 30);
        assert_eq!(st.cols, 100);
    });

    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_RESIZE_WINDOW, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1B[8;30;100t");
    STATE.with(|s| assert_eq!(s.borrow().count, 1));
}

fn set_progress_report_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_ud: usize,
        state: GhosttyTerminalProgressState,
        progress: i8,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        report: *const GhosttyTerminalProgressReport,
    ) {
        // SAFETY: Callback passes a valid non-null progress report.
        let r = unsafe { &*report };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_ud = ud as usize;
            st.state = r.state;
            st.progress = r.progress;
        });
    }
    STATE.with(|s| {
        *s.borrow_mut() = State {
            count: 0,
            last_ud: 0,
            state: GHOSTTY_TERMINAL_PROGRESS_STATE_REMOVE,
            progress: -1,
        }
    });

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 100;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_PROGRESS_REPORT,
                (cb as GhosttyTerminalProgressReportFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    let cases: [(&[u8], GhosttyTerminalProgressState, i8); 5] = [
        (
            b"\x1B]9;4;0;\x1B\\",
            GHOSTTY_TERMINAL_PROGRESS_STATE_REMOVE,
            -1,
        ),
        (
            b"\x1B]9;4;1;42\x07",
            GHOSTTY_TERMINAL_PROGRESS_STATE_SET,
            42,
        ),
        (
            b"\x1B]9;4;2;7\x1B\\",
            GHOSTTY_TERMINAL_PROGRESS_STATE_ERROR,
            7,
        ),
        (
            b"\x1B]9;4;3\x1B\\",
            GHOSTTY_TERMINAL_PROGRESS_STATE_INDETERMINATE,
            -1,
        ),
        (
            b"\x1B]9;4;4;75\x1B\\",
            GHOSTTY_TERMINAL_PROGRESS_STATE_PAUSE,
            75,
        ),
    ];

    for (idx, (seq, exp_state, exp_progress)) in cases.iter().enumerate() {
        let expected_count = idx + 1;
        let midpoint = seq.len() / 2;
        t.vt_write(&seq[..midpoint]);
        STATE.with(|s| assert_eq!(s.borrow().count, expected_count - 1));
        t.vt_write(&seq[midpoint..]);
        STATE.with(|s| {
            let st = s.borrow();
            assert_eq!(st.count, expected_count);
            assert_eq!(st.last_ud, sentinel_addr);
            assert_eq!(st.state, *exp_state);
            assert_eq!(st.progress, *exp_progress);
        });
    }

    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_PROGRESS_REPORT, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1B]9;4;1;90\x1B\\");
    STATE.with(|s| assert_eq!(s.borrow().count, cases.len()));
}

fn set_program_status_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_ud: usize,
        state: GhosttyProgramStatusState,
        kind: GhosttyProgramStatusKind,
        progress: i8,
        id: Vec<u8>,
        app: Vec<u8>,
        title: Vec<u8>,
        message: Vec<u8>,
        written: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe fn copy_str(s: GhosttyString) -> Vec<u8> {
        if s.len == 0 || s.ptr.is_null() {
            Vec::new()
        } else {
            // SAFETY: Caller guarantees `s.ptr` is valid for `s.len` bytes.
            unsafe { core::slice::from_raw_parts(s.ptr, s.len) }.to_vec()
        }
    }
    unsafe extern "C" fn status_cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        report: *const GhosttyTerminalProgramStatus,
    ) {
        // SAFETY: Callback passes a valid non-null program status report.
        let r = unsafe { &*report };
        // SAFETY: String fields are valid for the duration of the callback.
        let (id, app, title, message) = unsafe {
            (
                copy_str(r.id),
                copy_str(r.app),
                copy_str(r.title),
                copy_str(r.message),
            )
        };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_ud = ud as usize;
            st.state = r.state;
            st.kind = r.kind;
            st.progress = r.progress;
            st.id = id;
            st.app = app;
            st.title = title;
            st.message = message;
        });
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        STATE.with(|s| s.borrow_mut().written.extend_from_slice(slice));
    }
    STATE.with(|s| *s.borrow_mut() = State::default());

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 100;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // Without the callback, the support query is not answered.
    let query = b"\x1B]7501;?\x1B\\";
    t.vt_write(query);
    STATE.with(|s| assert!(s.borrow().written.is_empty()));

    // SAFETY: Installing program_status callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_PROGRAM_STATUS,
                (status_cb as GhosttyTerminalProgramStatusFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // With the callback, query is answered with states and kinds.
    t.vt_write(query);
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(
            st.written,
            b"\x1B]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1B\\"
        );
        assert_eq!(st.count, 0);
    });

    let report = concat!(
        "\x1B]7501;state=blocked:kind=permission:progress=40:id=a/b",
        ":app=terraform:title=UGxhbg==:msg=QXBwbHk/\x07",
    );
    t.vt_write(report.as_bytes());
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.state, GHOSTTY_PROGRAM_STATUS_STATE_BLOCKED);
        assert_eq!(st.kind, GHOSTTY_PROGRAM_STATUS_KIND_PERMISSION);
        assert_eq!(st.progress, 40);
        assert_eq!(st.id, b"a/b");
        assert_eq!(st.app, b"terraform");
        assert_eq!(st.title, b"Plan");
        assert_eq!(st.message, b"Apply?");
    });

    let minimal = b"\x1B]7501;state=done\x1B\\";
    t.vt_write(minimal);
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 2);
        assert_eq!(st.state, GHOSTTY_PROGRAM_STATUS_STATE_DONE);
        assert_eq!(st.kind, GHOSTTY_PROGRAM_STATUS_KIND_NONE);
        assert_eq!(st.progress, -1);
        assert!(st.id.is_empty());
        assert!(st.app.is_empty());
        assert!(st.title.is_empty());
        assert!(st.message.is_empty());
    });

    // Unsetting the callback ignores reports and the query again.
    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_PROGRAM_STATUS, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    STATE.with(|s| s.borrow_mut().written.clear());
    t.vt_write(query);
    t.vt_write(minimal);
    STATE.with(|s| {
        let st = s.borrow();
        assert!(st.written.is_empty());
        assert_eq!(st.count, 2);
    });
}

fn set_semantic_prompt_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_ud: usize,
        kind: GhosttySemanticPromptKind,
        prompt_kind: GhosttySemanticPromptPromptKind,
        has_exit_code: bool,
        exit_code: i32,
        command: Vec<u8>,
        error: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        event: *const GhosttyTerminalSemanticPrompt,
    ) {
        // SAFETY: Callback passes a valid non-null semantic prompt event.
        let ev = unsafe { &*event };
        let cmd = if ev.command.len > 0 && !ev.command.ptr.is_null() {
            // SAFETY: `command` slice is valid for `ev.command.len` bytes.
            unsafe { core::slice::from_raw_parts(ev.command.ptr, ev.command.len) }.to_vec()
        } else {
            Vec::new()
        };
        let err = if ev.error.len > 0 && !ev.error.ptr.is_null() {
            // SAFETY: `error` slice is valid for `ev.error.len` bytes.
            unsafe { core::slice::from_raw_parts(ev.error.ptr, ev.error.len) }.to_vec()
        } else {
            Vec::new()
        };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_ud = ud as usize;
            st.kind = ev.kind;
            st.prompt_kind = ev.prompt_kind;
            st.has_exit_code = ev.has_exit_code;
            st.exit_code = ev.exit_code;
            st.command = cmd;
            st.error = err;
        });
    }
    STATE.with(|s| *s.borrow_mut() = State::default());

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 100;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SEMANTIC_PROMPT,
                (cb as GhosttyTerminalSemanticPromptFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    let prompt = b"\x1B]133;P;k=r\x07";
    t.vt_write(prompt);
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.kind, GHOSTTY_SEMANTIC_PROMPT_PROMPT_START);
        assert_eq!(st.prompt_kind, GHOSTTY_SEMANTIC_PROMPT_PROMPT_RIGHT);
        assert!(!st.has_exit_code);
    });

    t.vt_write(b"\x1B]133;B\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 2);
        assert_eq!(st.kind, GHOSTTY_SEMANTIC_PROMPT_INPUT_START);
        assert_eq!(st.prompt_kind, GHOSTTY_SEMANTIC_PROMPT_PROMPT_PRIMARY);
    });

    t.vt_write(b"\x1B]133;C;cmdline_url=ls%20-la\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 3);
        assert_eq!(st.kind, GHOSTTY_SEMANTIC_PROMPT_OUTPUT_START);
        assert_eq!(st.command, b"ls -la");
    });

    t.vt_write(b"\x1B]133;D;-1;err=boom\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 4);
        assert_eq!(st.kind, GHOSTTY_SEMANTIC_PROMPT_COMMAND_END);
        assert!(st.has_exit_code);
        assert_eq!(st.exit_code, -1);
        assert_eq!(st.error, b"boom");
        assert!(st.command.is_empty());
    });

    t.vt_write(b"\x1B]133;D\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 5);
        assert!(!st.has_exit_code);
        assert_eq!(st.exit_code, 0);
        assert!(st.error.is_empty());
    });

    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_SEMANTIC_PROMPT, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(prompt);
    STATE.with(|s| assert_eq!(s.borrow().count, 5));
}

fn set_reset_callback() {
    thread_local! {
        static STATE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    unsafe extern "C" fn reset_cb(_term: GhosttyTerminal, ud: *mut c_void) {
        STATE.with(|s| {
            let (count, _) = s.get();
            s.set((count + 1, ud as usize));
        });
    }
    STATE.with(|s| s.set((0, 0)));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 100;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_RESET,
                (reset_cb as GhosttyTerminalResetFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // Soft reset (DECSTR) doesn't report a reset.
    t.vt_write(b"\x1B[!p");
    assert_eq!(STATE.with(Cell::get).0, 0);

    // Full reset (RIS) invokes the callback.
    t.vt_write(b"\x1Bc");
    assert_eq!(STATE.with(Cell::get), (1, sentinel_addr));

    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_RESET, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1Bc");
    assert_eq!(STATE.with(Cell::get).0, 1);
}

fn set_unknown_sequence_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_term: usize,
        last_ud: usize,
        last_tag: GhosttyTerminalUnknownSequenceTag,
        last_truncated: bool,
        last_terminator: GhosttyOscTerminator,
        content: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn cb(
        term: GhosttyTerminal,
        ud: *mut c_void,
        sequence: *const GhosttyTerminalUnknownSequence,
    ) {
        // SAFETY: Callback passes a valid non-null unknown sequence descriptor.
        let seq = unsafe { &*sequence };
        let (truncated, terminator, gstr) = if seq.tag == GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_APC {
            // SAFETY: Tag is APC so `apc` union field is active.
            let v = unsafe { seq.value.apc };
            (v.truncated, GHOSTTY_OSC_TERMINATOR_ST, v.content)
        } else {
            // SAFETY: Tag is OSC so `osc` union field is active.
            let v = unsafe { seq.value.osc };
            (v.truncated, v.terminator, v.content)
        };
        let content = if gstr.len > 0 && !gstr.ptr.is_null() {
            // SAFETY: Content slice is valid for `gstr.len` bytes.
            unsafe { core::slice::from_raw_parts(gstr.ptr, gstr.len) }.to_vec()
        } else {
            Vec::new()
        };
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_term = term as usize;
            st.last_ud = ud as usize;
            st.last_tag = seq.tag;
            st.last_truncated = truncated;
            if seq.tag == GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC {
                st.last_terminator = terminator;
            }
            st.content = content;
        });
    }
    STATE.with(|s| *s.borrow_mut() = State::default());

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 101;
    let sentinel_addr = (&sentinel as *const u8) as usize;
    let max_bytes: usize = 8;

    // SAFETY: `sentinel` and `max_bytes` are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_UNKNOWN_MAX_BYTES,
                (&max_bytes as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }

    // A byte limit without a callback performs no external effect.
    let before_callback = b"\x1B_abc;xy\x1B\\";
    t.vt_write(before_callback);
    STATE.with(|s| assert_eq!(s.borrow().count, 0));

    // SAFETY: Installing unknown_sequence callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE,
                (cb as GhosttyTerminalUnknownSequenceFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // Split a complete APC across writes.
    t.vt_write(b"\x1B_abc;");
    STATE.with(|s| assert_eq!(s.borrow().count, 0));
    t.vt_write(b"xy\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_term, t.raw() as usize);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.last_tag, GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_APC);
        assert!(!st.last_truncated);
        assert_eq!(st.content, b"abc;xy");
    });

    // Content beyond the generic limit is omitted and marked truncated.
    t.vt_write(b"\x1B_abcdefghijkl\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 2);
        assert!(st.last_truncated);
        assert_eq!(st.content, b"abcdefgh");
    });

    // CAN aborts the APC and must not invoke the callback.
    t.vt_write(b"\x1B_abcdef\x18");
    STATE.with(|s| assert_eq!(s.borrow().count, 2));

    // Unknown OSCs share the callback and the byte limit.
    let osc_st = b"\x1B]7400;x\x1B\\";
    t.vt_write(osc_st);
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 3);
        assert_eq!(st.last_tag, GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC);
        assert!(!st.last_truncated);
        assert_eq!(st.last_terminator, GHOSTTY_OSC_TERMINATOR_ST);
        assert_eq!(st.content, b"7400;x");
    });

    t.vt_write(b"\x1B]7400;abcdef\x07");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 4);
        assert_eq!(st.last_tag, GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC);
        assert!(st.last_truncated);
        assert_eq!(st.last_terminator, GHOSTTY_OSC_TERMINATOR_BEL);
        assert_eq!(st.content, b"7400;abc");
    });

    // Aborted unknown OSCs and supported OSCs are not reported.
    t.vt_write(b"\x1B]7400;x\x18\x1B]2;title\x07");
    STATE.with(|s| assert_eq!(s.borrow().count, 4));

    // Clearing the callback restores the null fast path immediately.
    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(before_callback);
    t.vt_write(osc_st);
    STATE.with(|s| assert_eq!(s.borrow().count, 4));

    // A NULL limit disables capture even after reinstalling the callback.
    // SAFETY: Reinstalling callback and clearing max_bytes.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE,
                (cb as GhosttyTerminalUnknownSequenceFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_UNKNOWN_MAX_BYTES, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(before_callback);
    t.vt_write(osc_st);
    STATE.with(|s| assert_eq!(s.borrow().count, 4));
}

fn set_pwd_changed_callback() {
    thread_local! {
        static STATE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    unsafe extern "C" fn pwd_changed(_term: GhosttyTerminal, ud: *mut c_void) {
        STATE.with(|s| {
            let (count, _) = s.get();
            s.set((count + 1, ud as usize));
        });
    }
    STATE.with(|s| s.set((0, 0)));

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 88;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_PWD_CHANGED,
                (pwd_changed as GhosttyTerminalPwdChangedFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    let get_pwd = |term: GhosttyTerminal| -> Vec<u8> {
        let mut pwd = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        // SAFETY: `term` is live and `pwd` is valid writable storage.
        unsafe {
            assert_eq!(
                ffi::ghostty_terminal_get(
                    term,
                    GHOSTTY_TERMINAL_DATA_PWD,
                    (&mut pwd as *mut GhosttyString).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            if pwd.len == 0 {
                Vec::new()
            } else {
                core::slice::from_raw_parts(pwd.ptr, pwd.len).to_vec()
            }
        }
    };

    t.vt_write(b"\x1B]7;file:///tmp\x1B\\");
    assert_eq!(STATE.with(Cell::get), (1, sentinel_addr));
    assert_eq!(get_pwd(t.raw()), b"file:///tmp");

    t.vt_write(b"\x1B]7;file:///home/user\x1B\\");
    assert_eq!(STATE.with(Cell::get), (2, sentinel_addr));
    assert_eq!(get_pwd(t.raw()), b"file:///home/user");
}

fn set_clipboard_write_callback() {
    #[derive(Default)]
    struct State {
        count: usize,
        last_term: usize,
        last_ud: usize,
        last_location: GhosttyClipboardLocation,
        last_contents_null: bool,
        last_contents_len: usize,
        last_items: Vec<(Vec<u8>, Vec<u8>)>,
        last_name: Vec<u8>,
        last_granted: bool,
        last_can_remember: bool,
        next_result: GhosttyClipboardWriteResult,
        pty_responses: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        STATE.with(|s| s.borrow_mut().pty_responses.extend_from_slice(slice));
    }
    unsafe extern "C" fn cb(
        term: GhosttyTerminal,
        ud: *mut c_void,
        request: *const GhosttyClipboardWrite,
    ) {
        // SAFETY: Callback passes a valid non-null clipboard write request.
        let req = unsafe { &*request };
        let mut items = Vec::new();
        if !req.contents.is_null() && req.contents_len > 0 {
            // SAFETY: `req.contents` is valid for `req.contents_len` elements.
            let slice = unsafe { core::slice::from_raw_parts(req.contents, req.contents_len) };
            for c in slice {
                let mime = if c.mime.len > 0 && !c.mime.ptr.is_null() {
                    // SAFETY: `mime` slice is valid for `c.mime.len` bytes.
                    unsafe { core::slice::from_raw_parts(c.mime.ptr, c.mime.len) }.to_vec()
                } else {
                    Vec::new()
                };
                let data = if c.data.len > 0 && !c.data.ptr.is_null() {
                    // SAFETY: `data` slice is valid for `c.data.len` bytes.
                    unsafe { core::slice::from_raw_parts(c.data.ptr, c.data.len) }.to_vec()
                } else {
                    Vec::new()
                };
                items.push((mime, data));
            }
        }
        let name = if req.name.len > 0 && !req.name.ptr.is_null() {
            // SAFETY: `name` slice is valid for `req.name.len` bytes.
            unsafe { core::slice::from_raw_parts(req.name.ptr, req.name.len) }.to_vec()
        } else {
            Vec::new()
        };

        let next_result = STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.count += 1;
            st.last_term = term as usize;
            st.last_ud = ud as usize;
            st.last_location = req.location;
            st.last_contents_null = req.contents.is_null();
            st.last_contents_len = req.contents_len;
            st.last_items = items;
            st.last_name = name;
            st.last_granted = req.granted;
            st.last_can_remember = req.can_remember;
            st.next_result
        });

        if let Some(reply_fn) = req.reply {
            // SAFETY: Zeroed `GhosttyClipboardWriteReply` has zero padding bytes.
            let mut reply: GhosttyClipboardWriteReply = unsafe { core::mem::zeroed() };
            reply.size = size_of::<GhosttyClipboardWriteReply>();
            reply.result = next_result;
            reply.remember = false;
            // SAFETY: `request` and `reply` are valid for the reply callback.
            unsafe { reply_fn(request, &reply) };
        }
    }
    STATE.with(|s| {
        *s.borrow_mut() = State {
            next_result: GHOSTTY_CLIPBOARD_WRITE_RESULT_DENIED,
            ..State::default()
        }
    });

    let t = TermGuard::new(80, 24);
    let sentinel: u8 = 88;
    let sentinel_addr = (&sentinel as *const u8) as usize;

    // SAFETY: `sentinel` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&sentinel as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE,
                (cb as GhosttyTerminalClipboardWriteFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // Split OSC 52 write whose decoded payload contains an embedded NUL.
    t.vt_write(b"\x1B]52;c;aGVs");
    t.vt_write(b"bG8Ad29ybGQ=\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_term, t.raw() as usize);
        assert_eq!(st.last_ud, sentinel_addr);
        assert_eq!(st.last_location, GHOSTTY_CLIPBOARD_LOCATION_STANDARD);
        assert!(!st.last_contents_null);
        assert_eq!(st.last_contents_len, 1);
        assert_eq!(st.last_items[0].0, b"text/plain");
        assert_eq!(st.last_items[0].1, b"hello\0world");
        assert!(st.last_name.is_empty());
        assert!(!st.last_granted);
        assert!(!st.last_can_remember);
    });

    // OSC 52 destinations are normalized.
    for (selector, expected) in [
        (b's', GHOSTTY_CLIPBOARD_LOCATION_SELECTION),
        (b'p', GHOSTTY_CLIPBOARD_LOCATION_PRIMARY),
        (b'q', GHOSTTY_CLIPBOARD_LOCATION_STANDARD),
    ] {
        let seq = [
            0x1B, b']', b'5', b'2', b';', selector, b';', b'e', b'A', b'=', b'=', 0x1B, b'\\',
        ];
        t.vt_write(&seq);
        STATE.with(|s| assert_eq!(s.borrow().last_location, expected));
    }
    STATE.with(|s| assert_eq!(s.borrow().count, 4));

    // Empty content list is a clear and retains a null descriptor pointer.
    t.vt_write(b"\x1B]52;s;\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 5);
        assert_eq!(st.last_location, GHOSTTY_CLIPBOARD_LOCATION_SELECTION);
        assert!(st.last_contents_null);
        assert_eq!(st.last_contents_len, 0);
    });

    // Read requests and malformed base64 must never reach the callback.
    t.vt_write(b"\x1B]52;c;?\x1B\\");
    t.vt_write(b"\x1B]52;c;%%%\x1B\\");
    STATE.with(|s| assert_eq!(s.borrow().count, 5));

    // iTerm2 Copy reaches the same normalized callback.
    t.vt_write(b"\x1B]1337;Copy=:aVRlcm0=\x1B\\");
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 6);
        assert_eq!(st.last_location, GHOSTTY_CLIPBOARD_LOCATION_STANDARD);
        assert_eq!(st.last_items[0].0, b"text/plain");
        assert_eq!(st.last_items[0].1, b"iTerm");
    });

    // Multi-representation write and BUSY reply propagation via OSC 5522.
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.next_result = GHOSTTY_CLIPBOARD_WRITE_RESULT_BUSY;
        st.pty_responses.clear();
    });
    for seq in [
        b"\x1B]5522;type=write:loc=primary:id=m1:pw=c2VjcmV0:name=YXBw\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;cGxhaW4=\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=YXBwbGljYXRpb24vb2N0ZXQtc3RyZWFt;YQBi\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9odG1s;PGI+cGxhaW48L2I+\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9ydGY=;e1xydGYxIHBsYWlufQ==\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=aW1hZ2UvcG5n;iVBORw==\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata\x1B\\".as_slice(),
    ] {
        t.vt_write(seq);
    }
    STATE.with(|s| {
        let st = s.borrow();
        assert_eq!(st.count, 7);
        assert_eq!(st.last_location, GHOSTTY_CLIPBOARD_LOCATION_PRIMARY);
        assert_eq!(st.last_name, b"app");
        assert!(st.last_can_remember);
        assert_eq!(st.last_contents_len, 5);
        assert_eq!(st.last_items[1].0, b"application/octet-stream");
        assert_eq!(st.last_items[1].1, b"a\0b");
        assert_eq!(st.last_items[4].0, b"image/png");
        assert_eq!(st.last_items[4].1, b"\x89PNG");
        assert_eq!(
            st.pty_responses,
            b"\x1B]5522;type=write:status=EBUSY:id=m1\x1B\\"
        );
    });

    // Removing the callback takes effect immediately.
    // SAFETY: Clearing callback with NULL.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1B]52;c;eA==\x1B\\");
    STATE.with(|s| assert_eq!(s.borrow().count, 7));
}

fn clipboard_write_without_callback_is_unsupported_and_silent() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Vec<u8>`.
        let out = unsafe { &mut *ud.cast::<Vec<u8>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        out.extend_from_slice(slice);
    }

    let t = TermGuard::new(80, 24);
    // OSC 52 without a callback should not crash.
    t.vt_write(b"\x1B]52;c;aGVsbG8=\x1B\\");

    // Kitty clipboard write without a clipboard_write callback fails up front with ENOSYS.
    let mut responses: Vec<u8> = Vec::new();
    // SAFETY: `responses` outlives writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut responses as *mut Vec<u8>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }
    t.vt_write(b"\x1B]5522;type=write:id=c1\x1B\\");
    assert_eq!(responses, b"\x1B]5522;type=write:status=ENOSYS:id=c1\x1B\\");
}

fn kitty_clipboard_write_via_c_effects() {
    #[repr(C)]
    struct PaddedWriteReply {
        reply: GhosttyClipboardWriteReply,
        tail: [u8; 8],
    }

    struct WriteState {
        responses: Vec<u8>,
        write_count: usize,
        last_location: GhosttyClipboardLocation,
        last_contents_len: usize,
        last_items: Vec<(Vec<u8>, Vec<u8>)>,
        last_granted: bool,
        last_can_remember: bool,
        next_remember: bool,
        reply_size: usize,
        reply_tail: u8,
    }
    struct ReadState {
        count: usize,
        last_mimes_len: usize,
        last_mime_is_text: bool,
        last_list: bool,
        last_name_len: usize,
        last_granted: bool,
        last_can_remember: bool,
    }
    thread_local! {
        static W: RefCell<WriteState> = const {
            RefCell::new(WriteState {
                responses: Vec::new(),
                write_count: 0,
                last_location: GHOSTTY_CLIPBOARD_LOCATION_STANDARD,
                last_contents_len: 0,
                last_items: Vec::new(),
                last_granted: true,
                last_can_remember: true,
                next_remember: false,
                reply_size: size_of::<GhosttyClipboardWriteReply>(),
                reply_tail: 0,
            })
        };
        static R: RefCell<ReadState> = const { RefCell::new(ReadState {
            count: 0,
            last_mimes_len: 0,
            last_mime_is_text: false,
            last_list: true,
            last_name_len: 0,
            last_granted: true,
            last_can_remember: true,
        }) };
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        W.with(|w| w.borrow_mut().responses.extend_from_slice(slice));
    }
    unsafe extern "C" fn clipboard_write(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        request: *const GhosttyClipboardWrite,
    ) {
        // SAFETY: Callback passes a valid non-null clipboard write request.
        let req = unsafe { &*request };
        let mut items = Vec::new();
        if !req.contents.is_null() && req.contents_len > 0 {
            // SAFETY: `req.contents` is valid for `req.contents_len` elements.
            let slice = unsafe { core::slice::from_raw_parts(req.contents, req.contents_len) };
            for c in slice {
                let mime = if c.mime.len > 0 && !c.mime.ptr.is_null() {
                    // SAFETY: `mime` slice is valid for `c.mime.len` bytes.
                    unsafe { core::slice::from_raw_parts(c.mime.ptr, c.mime.len) }.to_vec()
                } else {
                    Vec::new()
                };
                let data = if c.data.len > 0 && !c.data.ptr.is_null() {
                    // SAFETY: `data` slice is valid for `c.data.len` bytes.
                    unsafe { core::slice::from_raw_parts(c.data.ptr, c.data.len) }.to_vec()
                } else {
                    Vec::new()
                };
                items.push((mime, data));
            }
        }
        let (reply_size, next_remember, reply_tail) = W.with(|w| {
            let mut st = w.borrow_mut();
            st.write_count += 1;
            st.last_location = req.location;
            st.last_contents_len = req.contents_len;
            st.last_items = items;
            st.last_granted = req.granted;
            st.last_can_remember = req.can_remember;
            (st.reply_size, st.next_remember, st.reply_tail)
        });

        if let Some(reply_fn) = req.reply {
            // SAFETY: Zeroed `PaddedWriteReply` ensures all padding bytes are 0.
            let mut padded: PaddedWriteReply = unsafe { core::mem::zeroed() };
            padded.reply.size = reply_size;
            padded.reply.result = GHOSTTY_CLIPBOARD_WRITE_RESULT_SUCCESS;
            padded.reply.remember = next_remember;
            padded.tail[7] = reply_tail;
            // SAFETY: `request` and `&padded.reply` are valid for the reply callback.
            unsafe { reply_fn(request, &padded.reply) };
        }
    }
    unsafe extern "C" fn clipboard_read(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        request: *const GhosttyClipboardRead,
    ) {
        // SAFETY: Callback passes a valid non-null clipboard read request.
        let req = unsafe { &*request };
        let mime_is_text = if req.mimes_len > 0 && !req.mimes.is_null() {
            // SAFETY: `req.mimes` has at least `req.mimes_len` entries.
            let m0 = unsafe { &*req.mimes };
            // SAFETY: `m0.ptr` is valid for `m0.len` bytes.
            !m0.ptr.is_null()
                && unsafe { core::slice::from_raw_parts(m0.ptr, m0.len) } == b"text/plain"
        } else {
            false
        };
        R.with(|r| {
            let mut st = r.borrow_mut();
            st.count += 1;
            st.last_mimes_len = req.mimes_len;
            st.last_mime_is_text = mime_is_text;
            st.last_list = req.list;
            st.last_name_len = req.name.len;
            st.last_granted = req.granted;
            st.last_can_remember = req.can_remember;
        });

        if let Some(reply_fn) = req.reply {
            let contents = [GhosttyClipboardContent {
                mime: ghostty_str(b"text/plain"),
                data: ghostty_str(b"hello"),
            }];
            // SAFETY: Zeroed `GhosttyClipboardReadReply` ensures padding bytes are 0.
            let mut reply: GhosttyClipboardReadReply = unsafe { core::mem::zeroed() };
            reply.size = size_of::<GhosttyClipboardReadReply>();
            reply.result = GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS;
            reply.contents = contents.as_ptr();
            reply.contents_len = contents.len();
            reply.available = ptr::null();
            reply.available_len = 0;
            reply.remember = false;
            // SAFETY: `request` and `reply` are valid for the reply callback.
            unsafe { reply_fn(request, &reply) };
        }
    }

    W.with(|w| {
        let mut st = w.borrow_mut();
        st.responses.clear();
        st.write_count = 0;
        st.last_items.clear();
        st.last_granted = true;
        st.last_can_remember = true;
        st.next_remember = false;
        st.reply_size = size_of::<GhosttyClipboardWriteReply>();
        st.reply_tail = 0;
    });
    R.with(|r| {
        *r.borrow_mut() = ReadState {
            count: 0,
            last_mimes_len: 0,
            last_mime_is_text: false,
            last_list: true,
            last_name_len: 0,
            last_granted: true,
            last_can_remember: true,
        };
    });

    let t = TermGuard::new(80, 24);
    // SAFETY: `t` is live and callback function pointers are valid.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE,
                (clipboard_write as GhosttyTerminalClipboardWriteFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    // Full OSC 5522 write transaction: begin, chunked data for two representations, commit.
    for seq in [
        b"\x1B]5522;type=write:id=c1\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;R2hvc3Q=\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;dHk=\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata:mime=dGV4dC9odG1s;PGI+aGk8L2I+\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata\x1B\\".as_slice(),
    ] {
        t.vt_write(seq);
    }
    W.with(|w| {
        let st = w.borrow();
        assert_eq!(st.write_count, 1);
        assert_eq!(st.last_location, GHOSTTY_CLIPBOARD_LOCATION_STANDARD);
        assert_eq!(st.last_contents_len, 2);
        assert_eq!(st.last_items[0].0, b"text/plain");
        assert_eq!(st.last_items[0].1, b"Ghostty");
        assert_eq!(st.last_items[1].0, b"text/html");
        assert_eq!(st.last_items[1].1, b"<b>hi</b>");
        assert_eq!(
            st.responses,
            b"\x1B]5522;type=write:status=DONE:id=c1\x1B\\"
        );
        assert!(!st.last_granted);
        assert!(!st.last_can_remember);
    });

    // Password grants round-trip through the C reply.
    W.with(|w| {
        let mut st = w.borrow_mut();
        st.responses.clear();
        st.next_remember = true;
    });
    for seq in [
        b"\x1B]5522;type=write:id=g1:pw=c2VjcmV0:name=YXBw\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata\x1B\\".as_slice(),
        b"\x1B]5522;type=write:id=g2:pw=c2VjcmV0:name=YXBw\x1B\\".as_slice(),
        b"\x1B]5522;type=wdata\x1B\\".as_slice(),
    ] {
        t.vt_write(seq);
    }
    W.with(|w| {
        let mut st = w.borrow_mut();
        assert_eq!(st.write_count, 3);
        assert!(st.last_granted);
        assert!(st.last_can_remember);
        assert_eq!(
            st.responses,
            b"\x1B]5522;type=write:status=DONE:id=g1\x1B\\\x1B]5522;type=write:status=DONE:id=g2\x1B\\"
        );
        st.next_remember = false;
    });

    // Reply size rule.
    let reply_base = offset_of!(GhosttyClipboardWriteReply, remember) + size_of::<bool>();
    let reply_cases = [
        (reply_base - 1, 0u8, "ENOSYS"),
        (reply_base, 0, "DONE"),
        (size_of::<GhosttyClipboardWriteReply>() + 8, 0, "DONE"),
        (size_of::<GhosttyClipboardWriteReply>() + 8, 1, "ENOSYS"),
    ];
    for (sz, tail, status) in reply_cases {
        W.with(|w| {
            let mut st = w.borrow_mut();
            st.reply_size = sz;
            st.reply_tail = tail;
            st.responses.clear();
        });
        t.vt_write(b"\x1B]5522;type=write:id=s1\x1B\\");
        t.vt_write(b"\x1B]5522;type=wdata\x1B\\");
        let expected = format!("\x1B]5522;type=write:status={status}:id=s1\x1B\\");
        W.with(|w| assert_eq!(w.borrow().responses, expected.as_bytes()));
    }
    W.with(|w| {
        let mut st = w.borrow_mut();
        st.reply_size = size_of::<GhosttyClipboardWriteReply>();
        st.reply_tail = 0;
        st.responses.clear();
    });

    // Without a read callback reads are denied.
    t.vt_write(b"\x1B]5522;type=read:id=r1;dGV4dC9wbGFpbg==\x1B\\");
    W.with(|w| {
        let st = w.borrow();
        assert_eq!(st.write_count, 7);
        assert_eq!(
            st.responses,
            b"\x1B]5522;type=read:status=EPERM:id=r1\x1B\\"
        );
    });

    // With a read callback the request is served through it.
    // SAFETY: Installing clipboard_read callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ,
                (clipboard_read as GhosttyTerminalClipboardReadFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }
    W.with(|w| w.borrow_mut().responses.clear());
    t.vt_write(b"\x1B]5522;type=read:id=r2:name=YXBw;dGV4dC9wbGFpbg==\x1B\\");
    R.with(|r| {
        let st = r.borrow();
        assert_eq!(st.count, 1);
        assert_eq!(st.last_mimes_len, 1);
        assert!(st.last_mime_is_text);
        assert!(!st.last_list);
        assert_eq!(st.last_name_len, 3);
        assert!(!st.last_granted);
        assert!(!st.last_can_remember);
    });
    W.with(|w| {
        assert_eq!(
            w.borrow().responses,
            concat!(
                "\x1B]5522;type=read:status=OK:id=r2\x1B\\",
                "\x1B]5522;type=read:status=DATA:id=r2:mime=dGV4dC9wbGFpbg==;aGVsbG8=\x1B\\",
                "\x1B]5522;type=read:status=DONE:id=r2\x1B\\",
            )
            .as_bytes()
        );
    });

    // Without a clipboard_write callback the transaction fails up front.
    // SAFETY: Clearing clipboard_write callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE, ptr::null()),
            GHOSTTY_SUCCESS
        );
    }
    W.with(|w| w.borrow_mut().responses.clear());
    t.vt_write(b"\x1B]5522;type=write:id=c2\x1B\\");
    W.with(|w| {
        assert_eq!(
            w.borrow().responses,
            b"\x1B]5522;type=write:status=ENOSYS:id=c2\x1B\\"
        );
    });
}

fn set_clipboard_write_max_bytes() {
    #[derive(Default)]
    struct State {
        responses: Vec<u8>,
        write_count: usize,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        st.responses.extend_from_slice(slice);
    }
    unsafe extern "C" fn clipboard_write(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        request: *const GhosttyClipboardWrite,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        st.write_count += 1;
        // SAFETY: Callback passes a valid non-null request.
        let req = unsafe { &*request };
        if let Some(reply_fn) = req.reply {
            // SAFETY: Zeroed `GhosttyClipboardWriteReply` ensures padding bytes are 0.
            let mut reply: GhosttyClipboardWriteReply = unsafe { core::mem::zeroed() };
            reply.size = size_of::<GhosttyClipboardWriteReply>();
            reply.result = GHOSTTY_CLIPBOARD_WRITE_RESULT_SUCCESS;
            reply.remember = false;
            // SAFETY: `request` and `reply` are valid for the reply callback.
            unsafe { reply_fn(request, &reply) };
        }
    }

    let t = TermGuard::new(80, 24);
    let mut state = State::default();

    // SAFETY: `state` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE,
                (clipboard_write as GhosttyTerminalClipboardWriteFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        let mut max: usize = 0;
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES,
                (&mut max as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(max, KITTY_CLIPBOARD_MAX_WRITE_SIZE);

        let limit: usize = 4;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE_MAX_BYTES,
                (&limit as *const usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES,
                (&mut max as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(max, limit);

        for seq in [
            b"\x1B]5522;type=write:id=c1\x1B\\".as_slice(),
            b"\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;SGVsbA==\x1B\\".as_slice(),
            b"\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;bw==\x1B\\".as_slice(),
            b"\x1B]5522;type=wdata\x1B\\".as_slice(),
        ] {
            t.vt_write(seq);
        }
        assert_eq!(state.write_count, 0);
        assert_eq!(
            state.responses,
            b"\x1B]5522;type=write:status=EFBIG:id=c1\x1B\\"
        );

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE_MAX_BYTES,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES,
                (&mut max as *mut usize).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(max, KITTY_CLIPBOARD_MAX_WRITE_SIZE);
    }
}

fn set_clipboard_read_callback() {
    #[repr(C)]
    struct PaddedReadReply {
        reply: GhosttyClipboardReadReply,
        tail: [u8; 8],
    }

    struct State {
        last_data: Option<Vec<u8>>,
        count: usize,
        last_location: GhosttyClipboardLocation,
        last_mimes_len: usize,
        last_mime_is_text: bool,
        last_list: bool,
        last_name_len: usize,
        last_granted: bool,
        last_can_remember: bool,
        result: GhosttyClipboardReadResult,
        reply_size: usize,
        reply_tail: u8,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        st.last_data = Some(slice.to_vec());
    }
    unsafe extern "C" fn clipboard_read(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        request: *const GhosttyClipboardRead,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback passes a valid non-null clipboard read request.
        let req = unsafe { &*request };
        st.count += 1;
        st.last_location = req.location;
        st.last_mimes_len = req.mimes_len;
        st.last_mime_is_text = if req.mimes_len > 0 && !req.mimes.is_null() {
            // SAFETY: `req.mimes` has at least `req.mimes_len` entries.
            let m0 = unsafe { &*req.mimes };
            // SAFETY: `m0.ptr` is valid for `m0.len` bytes.
            !m0.ptr.is_null()
                && unsafe { core::slice::from_raw_parts(m0.ptr, m0.len) } == b"text/plain"
        } else {
            false
        };
        st.last_list = req.list;
        st.last_name_len = req.name.len;
        st.last_granted = req.granted;
        st.last_can_remember = req.can_remember;

        if let Some(reply_fn) = req.reply {
            let contents = [GhosttyClipboardContent {
                mime: ghostty_str(b"text/plain"),
                data: ghostty_str(b"hello"),
            }];
            // SAFETY: Zeroed `PaddedReadReply` ensures padding bytes are 0.
            let mut padded: PaddedReadReply = unsafe { core::mem::zeroed() };
            padded.reply.size = st.reply_size;
            padded.reply.result = st.result;
            padded.reply.contents = contents.as_ptr();
            padded.reply.contents_len = contents.len();
            padded.reply.available = ptr::null();
            padded.reply.available_len = 0;
            padded.reply.remember = false;
            padded.tail[7] = st.reply_tail;
            // SAFETY: `request` and `&padded.reply` are valid for the reply callback.
            unsafe { reply_fn(request, &padded.reply) };
        }
    }

    let t = TermGuard::new(80, 24);
    let mut state = State {
        last_data: None,
        count: 0,
        last_location: GHOSTTY_CLIPBOARD_LOCATION_STANDARD,
        last_mimes_len: 0,
        last_mime_is_text: false,
        last_list: true,
        last_name_len: 1,
        last_granted: true,
        last_can_remember: true,
        result: GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS,
        reply_size: size_of::<GhosttyClipboardReadReply>(),
        reply_tail: 0,
    };

    // SAFETY: `state` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        // Without a callback reads are silent.
        let read_st = b"\x1B]52;c;?\x1B\\";
        t.vt_write(read_st);
        assert!(state.last_data.is_none());

        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ,
                (clipboard_read as GhosttyTerminalClipboardReadFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        t.vt_write(b"\x1B]52;p;?\x07");
        assert_eq!(state.count, 1);
        assert_eq!(state.last_location, GHOSTTY_CLIPBOARD_LOCATION_PRIMARY);
        assert_eq!(state.last_mimes_len, 1);
        assert!(state.last_mime_is_text);
        assert!(!state.last_list);
        assert_eq!(state.last_name_len, 0);
        assert!(!state.last_granted);
        assert!(!state.last_can_remember);
        assert_eq!(
            state.last_data.as_deref(),
            Some(b"\x1B]52;p;aGVsbG8=\x07".as_slice())
        );

        // Denied replies with an empty clipboard.
        state.result = GHOSTTY_CLIPBOARD_READ_RESULT_DENIED;
        t.vt_write(read_st);
        assert_eq!(state.count, 2);
        assert_eq!(
            state.last_data.as_deref(),
            Some(b"\x1B]52;c;\x1B\\".as_slice())
        );

        // Reply size check.
        state.result = GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS;
        let reply_base = offset_of!(GhosttyClipboardReadReply, remember) + size_of::<bool>();
        let reply_cases = [
            (reply_base - 1, 0u8, false),
            (reply_base, 0, true),
            (size_of::<GhosttyClipboardReadReply>() + 8, 0, true),
            (size_of::<GhosttyClipboardReadReply>() + 8, 1, false),
        ];
        for (sz, tail, ok) in reply_cases {
            state.reply_size = sz;
            state.reply_tail = tail;
            t.vt_write(read_st);
            let expected: &[u8] = if ok {
                b"\x1B]52;c;aGVsbG8=\x1B\\"
            } else {
                b"\x1B]52;c;\x1B\\"
            };
            assert_eq!(state.last_data.as_deref(), Some(expected));
        }

        // Clearing the callback silences subsequent reads.
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ, ptr::null()),
            GHOSTTY_SUCCESS
        );
        state.last_data = None;
        t.vt_write(read_st);
        assert!(state.last_data.is_none());
    }
}

fn pwd_changed_without_callback_is_silent() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1B]7;file:///tmp\x1B\\");

    let mut pwd = GhosttyString {
        ptr: ptr::null(),
        len: 0,
    };
    // SAFETY: `t` is live and `pwd` is valid writable storage.
    let bytes = unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_PWD,
                (&mut pwd as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert!(pwd.len > 0);
        core::slice::from_raw_parts(pwd.ptr, pwd.len).to_vec()
    };
    assert_eq!(bytes, b"file:///tmp");
}

fn set_size_callback() {
    #[derive(Default)]
    struct State {
        last_data: Option<Vec<u8>>,
        arrived: Option<(u16, u16, u32, u32)>,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        st.last_data = Some(slice.to_vec());
    }
    unsafe extern "C" fn size_cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        out_size: *mut GhosttySizeReportSize,
    ) -> bool {
        // SAFETY: `ud` points to local `State` and `out_size` is valid.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: `out_size` is valid readable/writable storage provided by terminal.
        let sz = unsafe { &mut *out_size };
        st.arrived = Some((sz.rows, sz.columns, sz.cell_width, sz.cell_height));
        sz.rows = 24;
        sz.columns = 80;
        sz.cell_width = 8;
        sz.cell_height = 16;
        true
    }

    let t = TermGuard::new(80, 24);
    let mut state = State::default();

    // SAFETY: `state` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SIZE,
                (size_cb as GhosttyTerminalSizeFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[18t");
    assert_eq!(
        state.last_data.as_deref(),
        Some(b"\x1b[8;24;80t".as_slice())
    );
    assert_eq!(state.arrived, Some((0, 0, 0, 0)));
}

fn size_without_callback_is_silent() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1B[18t");
}

fn mode_2048_enable_and_disable_use_c_callbacks() {
    #[derive(Default)]
    struct State {
        data: Vec<u8>,
        calls: usize,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        st.data = slice.to_vec();
        st.calls += 1;
    }
    unsafe extern "C" fn size_cb(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        out_size: *mut GhosttySizeReportSize,
    ) -> bool {
        // SAFETY: `out_size` is valid writable storage provided by terminal.
        let sz = unsafe { &mut *out_size };
        *sz = GhosttySizeReportSize {
            rows: 24,
            columns: 80,
            cell_width: 8,
            cell_height: 16,
        };
        true
    }

    let t = TermGuard::new(80, 24);
    let mut state = State::default();

    // SAFETY: `state` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_SIZE,
                (size_cb as GhosttyTerminalSizeFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[?2048h");
    t.vt_write(b"\x1B[?2048h");
    assert_eq!(state.calls, 2);
    assert_eq!(state.data, b"\x1B[48;24;80;384;640t");

    t.vt_write(b"\x1B[?2048l");
    assert_eq!(state.calls, 2);
    assert!(!get_mode(t.raw(), 2048, false));
}

fn mode_2048_enable_tolerates_missing_c_callbacks() {
    #[derive(Default)]
    struct State {
        writes: usize,
        sizes: usize,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        _ptr: *const u8,
        _len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        unsafe { (*ud.cast::<State>()).writes += 1 };
    }
    unsafe extern "C" fn size_cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        out_size: *mut GhosttySizeReportSize,
    ) -> bool {
        // SAFETY: `ud` points to local `State`.
        unsafe { (*ud.cast::<State>()).sizes += 1 };
        // SAFETY: `out_size` is valid writable storage provided by terminal.
        unsafe {
            *out_size = GhosttySizeReportSize {
                rows: 24,
                columns: 80,
                cell_width: 8,
                cell_height: 16,
            };
        }
        true
    }

    let t = TermGuard::new(80, 24);
    let mut state = State::default();

    // SAFETY: `state` outlives all writes to `t` and `no_write`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[?2048h");
    assert_eq!(state.writes, 0);
    assert!(get_mode(t.raw(), 2048, false));

    let no_write = TermGuard::new(80, 24);
    // SAFETY: `state` outlives all writes to `no_write`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                no_write.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                no_write.raw(),
                GHOSTTY_TERMINAL_OPT_SIZE,
                (size_cb as GhosttyTerminalSizeFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }
    no_write.vt_write(b"\x1B[?2048h");
    assert_eq!(state.sizes, 1);
    assert!(get_mode(no_write.raw(), 2048, false));
}

// ---------------------------------------------------------------------------
// Device attributes, title/pwd, checksum, resize pixel/2048, colors,
// glyph protocol, get_multi, mouse_shape, mouse_shift_capture
// ---------------------------------------------------------------------------

fn set_device_attributes_callback_primary() {
    #[derive(Default)]
    struct State {
        last_data: Option<Vec<u8>>,
        arrived_zeroed: bool,
    }
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `State`.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        st.last_data = Some(slice.to_vec());
    }
    unsafe extern "C" fn da_cb(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        out: *mut GhosttyDeviceAttributes,
    ) -> bool {
        // SAFETY: `ud` points to local `State` and `out` is valid.
        let st = unsafe { &mut *ud.cast::<State>() };
        // SAFETY: `out` is valid readable/writable storage provided by terminal.
        let da = unsafe { &mut *out };
        st.arrived_zeroed = da.primary.conformance_level == 0
            && da.primary.num_features == 0
            && da.primary.features.iter().all(|&f| f == 0)
            && da.secondary.device_type == 0
            && da.secondary.firmware_version == 0
            && da.secondary.rom_cartridge == 0
            && da.tertiary.unit_id == 0;

        let mut features = [0u16; 64];
        features[0] = 22;
        features[1] = 52;
        *da = GhosttyDeviceAttributes {
            primary: GhosttyDeviceAttributesPrimary {
                conformance_level: 64,
                features,
                num_features: 2,
            },
            secondary: GhosttyDeviceAttributesSecondary {
                device_type: 1,
                firmware_version: 10,
                rom_cartridge: 0,
            },
            tertiary: GhosttyDeviceAttributesTertiary { unit_id: 0 },
        };
        true
    }

    let t = TermGuard::new(80, 24);
    let mut state = State::default();

    // SAFETY: `state` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut state as *mut State).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES,
                (da_cb as GhosttyTerminalDeviceAttributesFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[c");
    assert_eq!(
        state.last_data.as_deref(),
        Some(b"\x1b[?64;22;52c".as_slice())
    );
    assert!(state.arrived_zeroed);
}

fn set_device_attributes_callback_secondary() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }
    unsafe extern "C" fn da_cb(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        out: *mut GhosttyDeviceAttributes,
    ) -> bool {
        let mut features = [0u16; 64];
        features[0] = 22;
        // SAFETY: `out` is valid writable storage provided by terminal.
        unsafe {
            *out = GhosttyDeviceAttributes {
                primary: GhosttyDeviceAttributesPrimary {
                    conformance_level: 62,
                    features,
                    num_features: 1,
                },
                secondary: GhosttyDeviceAttributesSecondary {
                    device_type: 1,
                    firmware_version: 10,
                    rom_cartridge: 0,
                },
                tertiary: GhosttyDeviceAttributesTertiary { unit_id: 0 },
            };
        }
        true
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES,
                (da_cb as GhosttyTerminalDeviceAttributesFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[>c");
    assert_eq!(last_data.as_deref(), Some(b"\x1b[>1;10;0c".as_slice()));
}

fn set_device_attributes_callback_tertiary() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }
    unsafe extern "C" fn da_cb(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        out: *mut GhosttyDeviceAttributes,
    ) -> bool {
        // SAFETY: `out` is valid writable storage provided by terminal.
        unsafe {
            *out = GhosttyDeviceAttributes {
                primary: GhosttyDeviceAttributesPrimary {
                    conformance_level: 62,
                    features: [0u16; 64],
                    num_features: 0,
                },
                secondary: GhosttyDeviceAttributesSecondary {
                    device_type: 1,
                    firmware_version: 0,
                    rom_cartridge: 0,
                },
                tertiary: GhosttyDeviceAttributesTertiary {
                    unit_id: 0xAABB_CCDD,
                },
            };
        }
        true
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES,
                (da_cb as GhosttyTerminalDeviceAttributesFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[=c");
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1bP!|AABBCCDD\x1b\\".as_slice())
    );
}

fn device_attributes_without_callback_uses_default() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[c");
    assert_eq!(last_data.as_deref(), Some(b"\x1b[?62;22c".as_slice()));

    t.vt_write(b"\x1B[>c");
    assert_eq!(last_data.as_deref(), Some(b"\x1b[>1;0;0c".as_slice()));

    t.vt_write(b"\x1B[=c");
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1bP!|00000000\x1b\\".as_slice())
    );
}

fn device_attributes_callback_returns_false_uses_default() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }
    unsafe extern "C" fn da_cb(
        _term: GhosttyTerminal,
        _ud: *mut c_void,
        _out: *mut GhosttyDeviceAttributes,
    ) -> bool {
        false
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES,
                (da_cb as GhosttyTerminalDeviceAttributesFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
    }

    t.vt_write(b"\x1B[c");
    assert_eq!(last_data.as_deref(), Some(b"\x1b[?62;22c".as_slice()));
}

fn set_and_get_title() {
    let t = TermGuard::new(80, 24);
    let mut title = GhosttyString {
        ptr: ptr::null(),
        len: 99,
    };

    // SAFETY: `t` is live and all string structs refer to valid slices.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_TITLE,
                (&mut title as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(title.len, 0);

        let hello = ghostty_str(b"Hello");
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_TITLE,
                (&hello as *const GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_TITLE,
                (&mut title as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(core::slice::from_raw_parts(title.ptr, title.len), b"Hello");

        let world = ghostty_str(b"World");
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_TITLE,
                (&world as *const GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_TITLE,
                (&mut title as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(core::slice::from_raw_parts(title.ptr, title.len), b"World");

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_TITLE, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_TITLE,
                (&mut title as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(title.len, 0);
    }
}

fn set_and_get_pwd() {
    let t = TermGuard::new(80, 24);
    let mut pwd = GhosttyString {
        ptr: ptr::null(),
        len: 99,
    };

    // SAFETY: `t` is live and all string structs refer to valid slices.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_PWD,
                (&mut pwd as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(pwd.len, 0);

        let home = ghostty_str(b"/home/user");
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_PWD,
                (&home as *const GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_PWD,
                (&mut pwd as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(core::slice::from_raw_parts(pwd.ptr, pwd.len), b"/home/user");

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_PWD, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_PWD,
                (&mut pwd as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(pwd.len, 0);
    }
}

fn get_title_set_via_vt_write() {
    let t = TermGuard::new(80, 24);
    t.vt_write(b"\x1B]2;VT Title\x1B\\");

    let mut title = GhosttyString {
        ptr: ptr::null(),
        len: 0,
    };
    // SAFETY: `t` is live and `title` is valid writable storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_TITLE,
                (&mut title as *mut GhosttyString).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            core::slice::from_raw_parts(title.ptr, title.len),
            b"VT Title"
        );
    }
}

fn title_report_requires_explicit_opt_in() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        t.vt_write(b"\x1B]2;echo vulnerable\x1B\\");
        t.vt_write(b"\x1B[21t");
        assert!(last_data.is_none());

        let enabled = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_TITLE_REPORT,
                (&enabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(b"\x1B[21t");
        assert_eq!(
            last_data.as_deref(),
            Some(b"\x1b]lecho vulnerable\x1b\\".as_slice())
        );

        last_data = None;
        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_TITLE_REPORT, ptr::null()),
            GHOSTTY_SUCCESS
        );
        t.vt_write(b"\x1B[21t");
        assert!(last_data.is_none());
    }
}

fn checksum_report_requires_explicit_opt_in() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        t.vt_write(b"hello");
        let query = b"\x1B[1;1;1;1;1;5*y";
        t.vt_write(query);
        assert!(last_data.is_none());

        let enabled = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_REPORT,
                (&enabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(query);
        assert_eq!(last_data.as_deref(), Some(b"\x1bP1!~FDEC\x1b\\".as_slice()));

        last_data = None;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_REPORT,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(query);
        assert!(last_data.is_none());
    }
}

fn checksum_extension_survives_resets() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        let enabled = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_REPORT,
                (&enabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let positive: u8 = 1;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_EXTENSION,
                (&positive as *const u8).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        let text = b"hello";
        let query = b"\x1B[1;1;1;1;1;5*y";
        t.vt_write(text);
        t.vt_write(query);
        assert_eq!(last_data.as_deref(), Some(b"\x1bP1!~0214\x1b\\".as_slice()));

        // A reset restores the configured calculation, not the DEC one.
        t.vt_write(b"\x1B[0#y");
        t.vt_write(b"\x1Bc");
        t.vt_write(text);
        t.vt_write(query);
        assert_eq!(last_data.as_deref(), Some(b"\x1bP1!~0214\x1b\\".as_slice()));

        // NULL restores the DEC calculation.
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_EXTENSION,
                ptr::null(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(query);
        assert_eq!(last_data.as_deref(), Some(b"\x1bP1!~FDEC\x1b\\".as_slice()));

        let invalid: u8 = 32;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_EXTENSION,
                (&invalid as *const u8).cast(),
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn resize_updates_pixel_dimensions() {
    let t = TermGuard::new(80, 24);
    let mut width_px: u32 = 0;
    let mut height_px: u32 = 0;

    // SAFETY: `t` is live and `width_px`/`height_px` are valid writable `u32`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 80, 24, 9, 18),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_WIDTH_PX,
                (&mut width_px as *mut u32).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_HEIGHT_PX,
                (&mut height_px as *mut u32).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(width_px, 80 * 9);
    assert_eq!(height_px, 24 * 18);
}

fn resize_pixel_overflow_saturates() {
    let t = TermGuard::new(80, 24);
    let mut width_px: u32 = 0;
    let mut height_px: u32 = 0;

    // SAFETY: `t` is live and `width_px`/`height_px` are valid writable `u32`s.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 100, 40, u32::MAX, u32::MAX),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_WIDTH_PX,
                (&mut width_px as *mut u32).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_HEIGHT_PX,
                (&mut height_px as *mut u32).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(width_px, u32::MAX);
    assert_eq!(height_px, u32::MAX);
}

fn resize_disables_synchronized_output() {
    let t = TermGuard::new(80, 24);
    set_mode(t.raw(), 2026, false, true);

    // SAFETY: `t` is live.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 80, 24, 9, 18),
            GHOSTTY_SUCCESS
        );
    }
    assert!(!get_mode(t.raw(), 2026, false));
}

fn resize_sends_in_band_size_report() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes/resizes on `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        set_mode(t.raw(), 2048, false, true);

        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 100, 40, 9, 18),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(
        last_data.as_deref(),
        Some(b"\x1B[48;40;100;720;900t".as_slice())
    );
}

fn resize_no_size_report_without_mode_2048() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        _ptr: *const u8,
        _len: usize,
    ) {
        // SAFETY: `ud` points to local `bool`.
        unsafe { *ud.cast::<bool>() = true };
    }

    let t = TermGuard::new(80, 24);
    let mut called = false;

    // SAFETY: `called` outlives resize on `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut called as *mut bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_resize(t.raw(), 100, 40, 9, 18),
            GHOSTTY_SUCCESS
        );
    }
    assert!(!called);
}

fn resize_in_band_report_without_write_pty_callback() {
    let t = TermGuard::new(80, 24);
    set_mode(t.raw(), 2048, false, true);
    // SAFETY: `t` is live.
    let rc = unsafe { ffi::ghostty_terminal_resize(t.raw(), 100, 40, 9, 18) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn resize_null_terminal() {
    // SAFETY: Testing NULL terminal rejection.
    let rc = unsafe { ffi::ghostty_terminal_resize(ptr::null_mut(), 100, 40, 9, 18) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn resize_zero_cols() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing zero cols rejection.
    let rc = unsafe { ffi::ghostty_terminal_resize(t.raw(), 0, 40, 9, 18) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn resize_zero_rows() {
    let t = TermGuard::new(80, 24);
    // SAFETY: Testing zero rows rejection.
    let rc = unsafe { ffi::ghostty_terminal_resize(t.raw(), 100, 0, 9, 18) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_out_of_bounds() {
    let t = TermGuard::new(80, 24);
    let mut out_ref = empty_ref();
    // SAFETY: Testing out-of-bounds point rejection.
    let rc = unsafe { ffi::ghostty_terminal_grid_ref(t.raw(), active_pt(100, 0), &mut out_ref) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn set_and_get_color_foreground() {
    let t = TermGuard::new(80, 24);
    let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    // SAFETY: `t` is live and `rgb`/`fg` are valid stack structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let fg = GhosttyColorRgb {
            r: 0xAA,
            g: 0xBB,
            b: 0xCC,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND,
                (&fg as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, fg);

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn set_and_get_color_background() {
    let t = TermGuard::new(80, 24);
    let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    // SAFETY: `t` is live and `rgb`/`bg` are valid stack structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let bg = GhosttyColorRgb {
            r: 0x11,
            g: 0x22,
            b: 0x33,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND,
                (&bg as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, bg);

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn set_and_get_color_cursor() {
    let t = TermGuard::new(80, 24);
    let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    // SAFETY: `t` is live and `rgb`/`cur` are valid stack structs.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        let cur = GhosttyColorRgb {
            r: 0xFF,
            g: 0x00,
            b: 0x88,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_CURSOR,
                (&cur as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, cur);

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_COLOR_CURSOR, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn set_and_get_color_palette() {
    let t = TermGuard::new(80, 24);
    let mut default_pal = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];
    let mut palette = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];

    // SAFETY: `t` is live and all 256-entry palette arrays are valid.
    unsafe {
        ffi::ghostty_color_palette_default(default_pal.as_mut_ptr());
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_PALETTE,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(palette[0], default_pal[0]);

        let mut custom = default_pal;
        custom[0] = GhosttyColorRgb {
            r: 0x12,
            g: 0x34,
            b: 0x56,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_PALETTE,
                custom.as_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_PALETTE,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(palette[0], custom[0]);

        assert_eq!(
            ffi::ghostty_terminal_set(t.raw(), GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, ptr::null()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_PALETTE,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(palette[0], default_pal[0]);
    }
}

fn get_color_default_vs_effective_with_override() {
    let t = TermGuard::new(80, 24);
    let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    let fg = GhosttyColorRgb {
        r: 0xAA,
        g: 0xBB,
        b: 0xCC,
    };
    let bg = GhosttyColorRgb {
        r: 0x11,
        g: 0x22,
        b: 0x33,
    };
    let cur = GhosttyColorRgb {
        r: 0xFF,
        g: 0x00,
        b: 0x88,
    };
    let black = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    // SAFETY: `t` is live and all RGB structs are valid stack storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND,
                (&fg as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND,
                (&bg as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_CURSOR,
                (&cur as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // Apply OSC 10/11/12 dynamic overrides.
        t.vt_write(b"\x1B]10;rgb:00/00/00\x1B\\");
        t.vt_write(b"\x1B]11;rgb:00/00/00\x1B\\");
        t.vt_write(b"\x1B]12;rgb:00/00/00\x1B\\");

        // Effective returns override.
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, black);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, black);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, black);

        // Default returns original configured values.
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, fg);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, bg);
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(rgb, cur);
    }
}

fn get_color_default_returns_no_value_when_unset() {
    let t = TermGuard::new(80, 24);
    let mut rgb = GhosttyColorRgb { r: 0, g: 0, b: 0 };

    // SAFETY: `t` is live and `rgb` is valid writable storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_CURSOR_DEFAULT,
                (&mut rgb as *mut GhosttyColorRgb).cast(),
            ),
            GHOSTTY_NO_VALUE
        );
    }
}

fn get_color_palette_default_vs_current() {
    let t = TermGuard::new(80, 24);
    let mut custom = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];
    let mut palette = [GhosttyColorRgb { r: 0, g: 0, b: 0 }; 256];

    // SAFETY: `t` is live and palette arrays have 256 entries.
    unsafe {
        ffi::ghostty_color_palette_default(custom.as_mut_ptr());
        custom[0] = GhosttyColorRgb {
            r: 0x12,
            g: 0x34,
            b: 0x56,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_PALETTE,
                custom.as_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );

        // OSC 4 override on index 0.
        t.vt_write(b"\x1B]4;0;rgb:ff/ff/ff\x1B\\");

        // Current palette returns the override.
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_PALETTE,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(
            palette[0],
            GhosttyColorRgb {
                r: 0xFF,
                g: 0xFF,
                b: 0xFF,
            },
        );

        // Default palette returns the original.
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_COLOR_PALETTE_DEFAULT,
                palette.as_mut_ptr().cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_rgb_eq(palette[0], custom[0]);
    }
}

fn set_color_sets_dirty_flag() {
    let t = TermGuard::new(80, 24);
    let rs = RenderStateGuard::new();
    let mut dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;

    // SAFETY: `t` and `rs` are live handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_render_state_update(rs.raw(), t.raw()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(ffi::ghostty_render_state_clean(rs.raw()), GHOSTTY_SUCCESS);

        let fg = GhosttyColorRgb {
            r: 0xFF,
            g: 0xFF,
            b: 0xFF,
        };
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND,
                (&fg as *const GhosttyColorRgb).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_update(rs.raw(), t.raw()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_render_state_get(
                rs.raw(),
                GHOSTTY_RENDER_STATE_DATA_DIRTY,
                (&mut dirty as *mut GhosttyRenderStateDirty).cast(),
            ),
            GHOSTTY_SUCCESS
        );
    }
    assert_eq!(dirty, GHOSTTY_RENDER_STATE_DIRTY_FULL);
}

fn set_glyph_protocol_disables_apc_handling_and_clears_glossary() {
    unsafe extern "C" fn write_pty(
        _term: GhosttyTerminal,
        ud: *mut c_void,
        ptr: *const u8,
        len: usize,
    ) {
        // SAFETY: `ud` points to local `Option<Vec<u8>>`.
        let out = unsafe { &mut *ud.cast::<Option<Vec<u8>>>() };
        // SAFETY: Callback receives a valid borrowed slice of `len` bytes.
        let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
        *out = Some(slice.to_vec());
    }

    let t = TermGuard::new(80, 24);
    let mut last_data: Option<Vec<u8>> = None;

    // SAFETY: `last_data` outlives all writes to `t`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_USERDATA,
                (&mut last_data as *mut Option<Vec<u8>>).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                (write_pty as GhosttyTerminalWritePtyFn) as *const c_void,
            ),
            GHOSTTY_SUCCESS
        );

        let register = b"\x1B_25a1;r;cp=e0a0;AAAAAAAAAAAAAA==\x1B\\";
        let query = b"\x1B_25a1;q;cp=e0a0\x1B\\";

        // Off by default, so registration is ignored.
        t.vt_write(register);
        assert!(last_data.is_none());

        // Enable glyph protocol -> registration succeeds and glossary contains E0A0.
        let enabled = true;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL,
                (&enabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(register);
        assert_eq!(
            last_data.as_deref(),
            Some(b"\x1b_25a1;r;cp=e0a0;status=0\x1b\\".as_slice())
        );
        t.vt_write(query);
        assert_eq!(
            last_data.as_deref(),
            Some(b"\x1b_25a1;q;cp=e0a0;status=glossary\x1b\\".as_slice())
        );

        // Disable glyph protocol -> APC handling disabled and glossary cleared.
        let disabled = false;
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL,
                (&disabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        last_data = None;
        t.vt_write(register);
        assert!(last_data.is_none());

        // Re-enabling confirms the previous glossary entry was cleared.
        assert_eq!(
            ffi::ghostty_terminal_set(
                t.raw(),
                GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL,
                (&enabled as *const bool).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        t.vt_write(query);
        assert_eq!(
            last_data.as_deref(),
            Some(b"\x1b_25a1;q;cp=e0a0;status=\x1b\\".as_slice())
        );
    }
}

fn get_multi_success() {
    let t = TermGuard::new(80, 24);
    let mut cols: u16 = 0;
    let mut rows: u16 = 0;
    let mut written: usize = 0;

    let keys = [GHOSTTY_TERMINAL_DATA_COLS, GHOSTTY_TERMINAL_DATA_ROWS];
    let mut values: [*mut c_void; 2] = [
        (&mut cols as *mut u16).cast(),
        (&mut rows as *mut u16).cast(),
    ];

    // SAFETY: `t` is live and `keys`/`values` arrays match length 2.
    let rc = unsafe {
        ffi::ghostty_terminal_get_multi(
            t.raw(),
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(written, keys.len());
    assert_eq!(cols, 80);
    assert_eq!(rows, 24);
}

fn get_multi_error_sets_out_written() {
    let t = TermGuard::new(80, 24);
    let mut cols: u16 = 0;
    let mut written: usize = 99;

    let keys = [GHOSTTY_TERMINAL_DATA_COLS, GHOSTTY_TERMINAL_DATA_INVALID];
    let mut values: [*mut c_void; 2] = [
        (&mut cols as *mut u16).cast(),
        (&mut cols as *mut u16).cast(),
    ];

    // SAFETY: `t` is live and `keys`/`values` arrays match length 2.
    let rc = unsafe {
        ffi::ghostty_terminal_get_multi(
            t.raw(),
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    assert_eq!(written, 1);
    assert_eq!(cols, 80);
}

fn get_multi_null_keys_returns_invalid_value() {
    let mut cols: u16 = 0;
    let mut values: [*mut c_void; 1] = [(&mut cols as *mut u16).cast()];
    // SAFETY: Testing NULL terminal and NULL keys rejection.
    let rc = unsafe {
        ffi::ghostty_terminal_get_multi(
            ptr::null_mut(),
            1,
            ptr::null(),
            values.as_mut_ptr(),
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn get_mouse_shape() {
    let t = TermGuard::new(80, 24);
    let mut shape = GHOSTTY_MOUSE_SHAPE_DEFAULT;

    // SAFETY: `t` is live and `shape` is valid writable storage.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE,
                (&mut shape as *mut GhosttyMouseShape).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(shape, GHOSTTY_MOUSE_SHAPE_TEXT);

        let cases: [(&[u8], GhosttyMouseShape); 7] = [
            (b"\x1b]22;pointer\x07", GHOSTTY_MOUSE_SHAPE_POINTER),
            (b"\x1b]22;crosshair\x1b\\", GHOSTTY_MOUSE_SHAPE_CROSSHAIR),
            // Invalid names leave the last accepted shape unchanged.
            (
                b"\x1b]22;not-a-pointer-shape\x07",
                GHOSTTY_MOUSE_SHAPE_CROSSHAIR,
            ),
            // Hyperlinks don't override the application's requested shape.
            (
                b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\",
                GHOSTTY_MOUSE_SHAPE_CROSSHAIR,
            ),
            (b"\x1b]22;\x1b\\", GHOSTTY_MOUSE_SHAPE_TEXT),
            (b"\x1b]22;default\x07", GHOSTTY_MOUSE_SHAPE_DEFAULT),
            (b"\x1b]22;text\x07", GHOSTTY_MOUSE_SHAPE_TEXT),
        ];
        for (seq, expected) in cases {
            t.vt_write(seq);
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE,
                    (&mut shape as *mut GhosttyMouseShape).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(shape, expected);
        }

        // An incomplete OSC must not update the shape before its terminator.
        t.vt_write(b"\x1b]22;wait");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE,
                (&mut shape as *mut GhosttyMouseShape).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(shape, GHOSTTY_MOUSE_SHAPE_TEXT);

        t.vt_write(b"\x07");
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE,
                (&mut shape as *mut GhosttyMouseShape).cast(),
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(shape, GHOSTTY_MOUSE_SHAPE_WAIT);
    }
}

fn get_mouse_shift_capture() {
    let t = TermGuard::new(80, 24);
    let mut capture = false;

    // SAFETY: `t` is live and `capture` is valid writable `bool`.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_get(
                t.raw(),
                GHOSTTY_TERMINAL_DATA_MOUSE_SHIFT_CAPTURE,
                (&mut capture as *mut bool).cast(),
            ),
            GHOSTTY_NO_VALUE
        );

        for (seq, expected) in [
            (b"\x1b[>1s".as_slice(), true),
            (b"\x1b[>0s".as_slice(), false),
        ] {
            t.vt_write(seq);
            assert_eq!(
                ffi::ghostty_terminal_get(
                    t.raw(),
                    GHOSTTY_TERMINAL_DATA_MOUSE_SHIFT_CAPTURE,
                    (&mut capture as *mut bool).cast(),
                ),
                GHOSTTY_SUCCESS
            );
            assert_eq!(capture, expected);
        }
    }
}

// ---------------------------------------------------------------------------
// Exported case list (147 translated; 1 kitty_graphics-only test skipped)
// ---------------------------------------------------------------------------

pub fn cases() -> Vec<Case> {
    vec![
        Case {
            id: "c_abi::terminal::new_free",
            run: new_free,
        },
        Case {
            id: "c_abi::terminal::new_invalid_value",
            run: new_invalid_value,
        },
        Case {
            id: "c_abi::terminal::continuation_option_and_data",
            run: continuation_option_and_data,
        },
        Case {
            id: "c_abi::terminal::continuation_buffer_and_allocator_export_exact_suffix",
            run: continuation_buffer_and_allocator_export_exact_suffix,
        },
        Case {
            id: "c_abi::terminal::continuation_export_tracks_split_utf8",
            run: continuation_export_tracks_split_utf8,
        },
        Case {
            id: "c_abi::terminal::continuation_callback_writer_reports_success_and_failure",
            run: continuation_callback_writer_reports_success_and_failure,
        },
        Case {
            id: "c_abi::terminal::continuation_runtime_reconfiguration_recovers_safely",
            run: continuation_runtime_reconfiguration_recovers_safely,
        },
        Case {
            id: "c_abi::terminal::continuation_internal_allocation_and_restoration",
            run: continuation_internal_allocation_and_restoration,
        },
        Case {
            id: "c_abi::terminal::set_null_restores_the_defaults_new_starts_with",
            run: set_null_restores_the_defaults_new_starts_with,
        },
        Case {
            id: "c_abi::terminal::set_scrollback_limits",
            run: set_scrollback_limits,
        },
        Case {
            id: "c_abi::terminal::free_null",
            run: free_null,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport",
            run: scroll_viewport,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_row",
            run: scroll_viewport_row,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_row_alt_screen",
            run: scroll_viewport_row_alt_screen,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_delta_prompt",
            run: scroll_viewport_delta_prompt,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_delta_prompt_continuation",
            run: scroll_viewport_delta_prompt_continuation,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_delta_prompt_final_continuation_snaps_to_active",
            run: scroll_viewport_delta_prompt_final_continuation_snaps_to_active,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_delta_prompt_no_markers_and_alternate_screen",
            run: scroll_viewport_delta_prompt_no_markers_and_alternate_screen,
        },
        Case {
            id: "c_abi::terminal::get_memory_usage",
            run: get_memory_usage,
        },
        Case {
            id: "c_abi::terminal::get_memory_usage_size_rule",
            run: get_memory_usage_size_rule,
        },
        Case {
            id: "c_abi::terminal::scroll_viewport_invalid_arguments",
            run: scroll_viewport_invalid_arguments,
        },
        Case {
            id: "c_abi::terminal::compression_invalid_arguments",
            run: compression_invalid_arguments,
        },
        Case {
            id: "c_abi::terminal::compression_activity_and_incremental_scheduling",
            run: compression_activity_and_incremental_scheduling,
        },
        Case {
            id: "c_abi::terminal::reset",
            run: reset,
        },
        Case {
            id: "c_abi::terminal::reset_null",
            run: reset_null,
        },
        Case {
            id: "c_abi::terminal::resize",
            run: resize,
        },
        Case {
            id: "c_abi::terminal::resize_null",
            run: resize_null,
        },
        Case {
            id: "c_abi::terminal::resize_invalid_value",
            run: resize_invalid_value,
        },
        Case {
            id: "c_abi::terminal::resize_shrinks_both_axes_with_cursor_at_bottom",
            run: resize_shrinks_both_axes_with_cursor_at_bottom,
        },
        Case {
            id: "c_abi::terminal::set_and_get_mode",
            run: set_and_get_mode,
        },
        Case {
            id: "c_abi::terminal::set_mode_default_updates_current_and_reset_value",
            run: set_mode_default_updates_current_and_reset_value,
        },
        Case {
            id: "c_abi::terminal::set_mode_default_validates_configuration",
            run: set_mode_default_validates_configuration,
        },
        Case {
            id: "c_abi::terminal::set_and_get_mode_null",
            run: set_and_get_mode_null,
        },
        Case {
            id: "c_abi::terminal::set_and_get_mode_validate_configuration",
            run: set_and_get_mode_validate_configuration,
        },
        Case {
            id: "c_abi::terminal::vt_write",
            run: vt_write,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_ground_stops_at_the_first_ground_byte",
            run: vt_write_until_ground_stops_at_the_first_ground_byte,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_ground_handles_utf8_and_abort_boundaries",
            run: vt_write_until_ground_handles_utf8_and_abort_boundaries,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_invokes_effects_only_for_consumed_input",
            run: vt_write_until_invokes_effects_only_for_consumed_input,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_result_contract",
            run: vt_write_until_result_contract,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_kitty_apc_start_and_end",
            run: vt_write_until_kitty_apc_start_and_end,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_split_introducer",
            run: vt_write_until_split_introducer,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_c1_introducer",
            run: vt_write_until_c1_introducer,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_string_end_that_reaches_ground",
            run: vt_write_until_string_end_that_reaches_ground,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_sos_and_pm_report_as_apc",
            run: vt_write_until_sos_and_pm_report_as_apc,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_osc_start_and_bel_end",
            run: vt_write_until_osc_start_and_bel_end,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_dcs_start_and_end",
            run: vt_write_until_dcs_start_and_end,
        },
        Case {
            id: "c_abi::terminal::vt_write_until_string_end_that_is_also_a_string_start",
            run: vt_write_until_string_end_that_is_also_a_string_start,
        },
        Case {
            id: "c_abi::terminal::vt_write_split_escape_sequence",
            run: vt_write_split_escape_sequence,
        },
        Case {
            id: "c_abi::terminal::vt_write_split_combining_mark_after_base_at_right_edge",
            run: vt_write_split_combining_mark_after_base_at_right_edge,
        },
        Case {
            id: "c_abi::terminal::get_cols_and_rows",
            run: get_cols_and_rows,
        },
        Case {
            id: "c_abi::terminal::get_cursor_position",
            run: get_cursor_position,
        },
        Case {
            id: "c_abi::terminal::get_vt_processing_error",
            run: get_vt_processing_error,
        },
        Case {
            id: "c_abi::terminal::get_null",
            run: get_null,
        },
        Case {
            id: "c_abi::terminal::get_cursor_visible",
            run: get_cursor_visible,
        },
        Case {
            id: "c_abi::terminal::get_cursor_at_prompt",
            run: get_cursor_at_prompt,
        },
        Case {
            id: "c_abi::terminal::get_active_screen",
            run: get_active_screen,
        },
        Case {
            id: "c_abi::terminal::get_kitty_keyboard_flags",
            run: get_kitty_keyboard_flags,
        },
        Case {
            id: "c_abi::terminal::get_modify_other_keys_state_2",
            run: get_modify_other_keys_state_2,
        },
        Case {
            id: "c_abi::terminal::get_mouse_tracking",
            run: get_mouse_tracking,
        },
        Case {
            id: "c_abi::terminal::get_total_rows",
            run: get_total_rows,
        },
        Case {
            id: "c_abi::terminal::get_scrollback_rows",
            run: get_scrollback_rows,
        },
        Case {
            id: "c_abi::terminal::get_configured_scrollback_limits",
            run: get_configured_scrollback_limits,
        },
        Case {
            id: "c_abi::terminal::get_invalid",
            run: get_invalid,
        },
        Case {
            id: "c_abi::terminal::set_default_cursor_style_and_blink",
            run: set_default_cursor_style_and_blink,
        },
        Case {
            id: "c_abi::terminal::set_resize_pull_scrollback",
            run: set_resize_pull_scrollback,
        },
        Case {
            id: "c_abi::terminal::set_and_get_selection",
            run: set_and_get_selection,
        },
        Case {
            id: "c_abi::terminal::selection_derivation_helpers",
            run: selection_derivation_helpers,
        },
        Case {
            id: "c_abi::terminal::selection_adjust_mutates_snapshot_end",
            run: selection_adjust_mutates_snapshot_end,
        },
        Case {
            id: "c_abi::terminal::selection_order_and_selection_ordered",
            run: selection_order_and_selection_ordered,
        },
        Case {
            id: "c_abi::terminal::selection_contains",
            run: selection_contains,
        },
        Case {
            id: "c_abi::terminal::selection_equal",
            run: selection_equal,
        },
        Case {
            id: "c_abi::terminal::selection_order_invalid_values",
            run: selection_order_invalid_values,
        },
        Case {
            id: "c_abi::terminal::grid_ref",
            run: grid_ref,
        },
        Case {
            id: "c_abi::terminal::grid_ref_null_terminal",
            run: grid_ref_null_terminal,
        },
        Case {
            id: "c_abi::terminal::point_from_grid_ref_roundtrip_active",
            run: point_from_grid_ref_roundtrip_active,
        },
        Case {
            id: "c_abi::terminal::point_from_grid_ref_roundtrip_viewport",
            run: point_from_grid_ref_roundtrip_viewport,
        },
        Case {
            id: "c_abi::terminal::point_from_grid_ref_history_ref_to_active_returns_no_value",
            run: point_from_grid_ref_history_ref_to_active_returns_no_value,
        },
        Case {
            id: "c_abi::terminal::point_from_grid_ref_null_terminal",
            run: point_from_grid_ref_null_terminal,
        },
        Case {
            id: "c_abi::terminal::point_from_grid_ref_null_node",
            run: point_from_grid_ref_null_node,
        },
        Case {
            id: "c_abi::terminal::set_write_pty_callback_decrqm",
            run: set_write_pty_callback_decrqm,
        },
        Case {
            id: "c_abi::terminal::write_pty_receives_decrqss_response",
            run: write_pty_receives_decrqss_response,
        },
        Case {
            id: "c_abi::terminal::write_pty_receives_osc_color_query_response",
            run: write_pty_receives_osc_color_query_response,
        },
        Case {
            id: "c_abi::terminal::set_write_pty_without_callback_ignores_queries",
            run: set_write_pty_without_callback_ignores_queries,
        },
        Case {
            id: "c_abi::terminal::set_write_pty_null_clears_callback",
            run: set_write_pty_null_clears_callback,
        },
        Case {
            id: "c_abi::terminal::set_bell_callback",
            run: set_bell_callback,
        },
        Case {
            id: "c_abi::terminal::bell_without_callback_is_silent",
            run: bell_without_callback_is_silent,
        },
        Case {
            id: "c_abi::terminal::set_enquiry_callback",
            run: set_enquiry_callback,
        },
        Case {
            id: "c_abi::terminal::enquiry_without_callback_is_silent",
            run: enquiry_without_callback_is_silent,
        },
        Case {
            id: "c_abi::terminal::set_xtversion_callback",
            run: set_xtversion_callback,
        },
        Case {
            id: "c_abi::terminal::xtversion_without_callback_reports_default",
            run: xtversion_without_callback_reports_default,
        },
        Case {
            id: "c_abi::terminal::set_terminfo_name_option",
            run: set_terminfo_name_option,
        },
        Case {
            id: "c_abi::terminal::set_title_changed_callback",
            run: set_title_changed_callback,
        },
        Case {
            id: "c_abi::terminal::set_render_hold_callback",
            run: set_render_hold_callback,
        },
        Case {
            id: "c_abi::terminal::title_changed_without_callback_is_silent",
            run: title_changed_without_callback_is_silent,
        },
        Case {
            id: "c_abi::terminal::set_desktop_notification_callback",
            run: set_desktop_notification_callback,
        },
        Case {
            id: "c_abi::terminal::set_resize_window_callback",
            run: set_resize_window_callback,
        },
        Case {
            id: "c_abi::terminal::set_progress_report_callback",
            run: set_progress_report_callback,
        },
        Case {
            id: "c_abi::terminal::set_program_status_callback",
            run: set_program_status_callback,
        },
        Case {
            id: "c_abi::terminal::set_semantic_prompt_callback",
            run: set_semantic_prompt_callback,
        },
        Case {
            id: "c_abi::terminal::set_reset_callback",
            run: set_reset_callback,
        },
        Case {
            id: "c_abi::terminal::set_unknown_sequence_callback",
            run: set_unknown_sequence_callback,
        },
        Case {
            id: "c_abi::terminal::set_pwd_changed_callback",
            run: set_pwd_changed_callback,
        },
        Case {
            id: "c_abi::terminal::set_clipboard_write_callback",
            run: set_clipboard_write_callback,
        },
        Case {
            id: "c_abi::terminal::clipboard_write_without_callback_is_unsupported_and_silent",
            run: clipboard_write_without_callback_is_unsupported_and_silent,
        },
        Case {
            id: "c_abi::terminal::kitty_clipboard_write_via_c_effects",
            run: kitty_clipboard_write_via_c_effects,
        },
        Case {
            id: "c_abi::terminal::set_clipboard_write_max_bytes",
            run: set_clipboard_write_max_bytes,
        },
        Case {
            id: "c_abi::terminal::set_clipboard_read_callback",
            run: set_clipboard_read_callback,
        },
        Case {
            id: "c_abi::terminal::pwd_changed_without_callback_is_silent",
            run: pwd_changed_without_callback_is_silent,
        },
        Case {
            id: "c_abi::terminal::set_size_callback",
            run: set_size_callback,
        },
        Case {
            id: "c_abi::terminal::size_without_callback_is_silent",
            run: size_without_callback_is_silent,
        },
        Case {
            id: "c_abi::terminal::mode_2048_enable_and_disable_use_c_callbacks",
            run: mode_2048_enable_and_disable_use_c_callbacks,
        },
        Case {
            id: "c_abi::terminal::mode_2048_enable_tolerates_missing_c_callbacks",
            run: mode_2048_enable_tolerates_missing_c_callbacks,
        },
        Case {
            id: "c_abi::terminal::set_device_attributes_callback_primary",
            run: set_device_attributes_callback_primary,
        },
        Case {
            id: "c_abi::terminal::set_device_attributes_callback_secondary",
            run: set_device_attributes_callback_secondary,
        },
        Case {
            id: "c_abi::terminal::set_device_attributes_callback_tertiary",
            run: set_device_attributes_callback_tertiary,
        },
        Case {
            id: "c_abi::terminal::device_attributes_without_callback_uses_default",
            run: device_attributes_without_callback_uses_default,
        },
        Case {
            id: "c_abi::terminal::device_attributes_callback_returns_false_uses_default",
            run: device_attributes_callback_returns_false_uses_default,
        },
        Case {
            id: "c_abi::terminal::set_and_get_title",
            run: set_and_get_title,
        },
        Case {
            id: "c_abi::terminal::set_and_get_pwd",
            run: set_and_get_pwd,
        },
        Case {
            id: "c_abi::terminal::get_title_set_via_vt_write",
            run: get_title_set_via_vt_write,
        },
        Case {
            id: "c_abi::terminal::title_report_requires_explicit_opt_in",
            run: title_report_requires_explicit_opt_in,
        },
        Case {
            id: "c_abi::terminal::checksum_report_requires_explicit_opt_in",
            run: checksum_report_requires_explicit_opt_in,
        },
        Case {
            id: "c_abi::terminal::checksum_extension_survives_resets",
            run: checksum_extension_survives_resets,
        },
        Case {
            id: "c_abi::terminal::resize_updates_pixel_dimensions",
            run: resize_updates_pixel_dimensions,
        },
        Case {
            id: "c_abi::terminal::resize_pixel_overflow_saturates",
            run: resize_pixel_overflow_saturates,
        },
        Case {
            id: "c_abi::terminal::resize_disables_synchronized_output",
            run: resize_disables_synchronized_output,
        },
        Case {
            id: "c_abi::terminal::resize_sends_in_band_size_report",
            run: resize_sends_in_band_size_report,
        },
        Case {
            id: "c_abi::terminal::resize_no_size_report_without_mode_2048",
            run: resize_no_size_report_without_mode_2048,
        },
        Case {
            id: "c_abi::terminal::resize_in_band_report_without_write_pty_callback",
            run: resize_in_band_report_without_write_pty_callback,
        },
        Case {
            id: "c_abi::terminal::resize_null_terminal",
            run: resize_null_terminal,
        },
        Case {
            id: "c_abi::terminal::resize_zero_cols",
            run: resize_zero_cols,
        },
        Case {
            id: "c_abi::terminal::resize_zero_rows",
            run: resize_zero_rows,
        },
        Case {
            id: "c_abi::terminal::grid_ref_out_of_bounds",
            run: grid_ref_out_of_bounds,
        },
        Case {
            id: "c_abi::terminal::set_and_get_color_foreground",
            run: set_and_get_color_foreground,
        },
        Case {
            id: "c_abi::terminal::set_and_get_color_background",
            run: set_and_get_color_background,
        },
        Case {
            id: "c_abi::terminal::set_and_get_color_cursor",
            run: set_and_get_color_cursor,
        },
        Case {
            id: "c_abi::terminal::set_and_get_color_palette",
            run: set_and_get_color_palette,
        },
        Case {
            id: "c_abi::terminal::get_color_default_vs_effective_with_override",
            run: get_color_default_vs_effective_with_override,
        },
        Case {
            id: "c_abi::terminal::get_color_default_returns_no_value_when_unset",
            run: get_color_default_returns_no_value_when_unset,
        },
        Case {
            id: "c_abi::terminal::get_color_palette_default_vs_current",
            run: get_color_palette_default_vs_current,
        },
        Case {
            id: "c_abi::terminal::set_color_sets_dirty_flag",
            run: set_color_sets_dirty_flag,
        },
        Case {
            id: "c_abi::terminal::set_glyph_protocol_disables_apc_handling_and_clears_glossary",
            run: set_glyph_protocol_disables_apc_handling_and_clears_glossary,
        },
        Case {
            id: "c_abi::terminal::get_multi_success",
            run: get_multi_success,
        },
        Case {
            id: "c_abi::terminal::get_multi_error_sets_out_written",
            run: get_multi_error_sets_out_written,
        },
        Case {
            id: "c_abi::terminal::get_multi_null_keys_returns_invalid_value",
            run: get_multi_null_keys_returns_invalid_value,
        },
        Case {
            id: "c_abi::terminal::get_mouse_shape",
            run: get_mouse_shape,
        },
        Case {
            id: "c_abi::terminal::get_mouse_shift_capture",
            run: get_mouse_shift_capture,
        },
    ]
}
