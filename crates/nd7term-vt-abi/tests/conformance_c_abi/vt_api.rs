//! Grid-ref, formatter, SGR, OSC, mode-report, and size-report C ABI conformance
//! tests translated from Ghostty's
//! `src/terminal/c/{grid_ref,grid_ref_tracked,formatter,sgr,osc,modes,size_report}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::{c_int, c_void};
use core::ptr;

use nd7term_vt_abi::types::*;

use crate::ffi;
use crate::ratchet::Case;

fn active_pt(x: u16, y: u32) -> GhosttyPoint {
    GhosttyPoint {
        tag: GHOSTTY_POINT_TAG_ACTIVE,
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

fn new_term(cols: u16, rows: u16) -> GhosttyTerminal {
    let mut term: GhosttyTerminal = ptr::null_mut();
    // SAFETY: `term` is valid writable handle storage.
    let rc = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut term, cols, rows) };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    term
}

// ---------------------------------------------------------------------------
// grid_ref.zig (11 tests)
// ---------------------------------------------------------------------------

fn grid_ref_cell_null_node() {
    let gref = empty_ref();
    let mut out: GhosttyCell = 0;
    // SAFETY: Testing NULL `node` rejection.
    let rc = unsafe { ffi::ghostty_grid_ref_cell(&gref, &mut out) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_row_null_node() {
    let gref = empty_ref();
    let mut out: GhosttyRow = 0;
    // SAFETY: Testing NULL `node` rejection.
    let rc = unsafe { ffi::ghostty_grid_ref_row(&gref, &mut out) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_cell_null_out() {
    let gref = empty_ref();
    // SAFETY: Testing NULL `out` with NULL `node`.
    let rc = unsafe { ffi::ghostty_grid_ref_cell(&gref, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_row_null_out() {
    let gref = empty_ref();
    // SAFETY: Testing NULL `out` with NULL `node`.
    let rc = unsafe { ffi::ghostty_grid_ref_row(&gref, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_graphemes_null_node() {
    let gref = empty_ref();
    let mut len: usize = 0;
    // SAFETY: Testing NULL `node` rejection.
    let rc = unsafe { ffi::ghostty_grid_ref_graphemes(&gref, ptr::null_mut(), 0, &mut len) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_graphemes_buffer() {
    let term = new_term(80, 24);
    let seq = "e\u{0301}".as_bytes();
    // SAFETY: Valid live terminal and slice.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, seq.as_ptr(), seq.len());
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, active_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        let mut written: usize = 0;
        let rc_size = ffi::ghostty_grid_ref_graphemes(&gref, ptr::null_mut(), 0, &mut written);
        let mut small = [0xAAAAu32; 1];
        let rc_small =
            ffi::ghostty_grid_ref_graphemes(&gref, small.as_mut_ptr(), small.len(), &mut written);
        let mut buf = [0u32; 4];
        let rc_ok =
            ffi::ghostty_grid_ref_graphemes(&gref, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_terminal_free(term);

        assert_eq!(rc_size, GHOSTTY_OUT_OF_SPACE);
        assert_eq!(rc_small, GHOSTTY_OUT_OF_SPACE);
        assert_eq!(small[0], 0xAAAA);
        assert_eq!(rc_ok, GHOSTTY_SUCCESS);
        assert_eq!(&buf[..written], &[u32::from(b'e'), 0x0301]);
    }
}

fn grid_ref_style_null_node() {
    let gref = empty_ref();
    // SAFETY: Zeroed `GhosttyStyle` is valid; testing NULL `node` rejection.
    unsafe {
        let mut out = core::mem::zeroed::<GhosttyStyle>();
        assert_eq!(
            ffi::ghostty_grid_ref_style(&gref, &mut out),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn grid_ref_style_null_out() {
    let gref = empty_ref();
    // SAFETY: Testing NULL `out` with NULL `node`.
    let rc = unsafe { ffi::ghostty_grid_ref_style(&gref, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_hyperlink_uri_null_node() {
    let gref = empty_ref();
    let mut len: usize = 0;
    // SAFETY: Testing NULL `node` rejection.
    let rc = unsafe { ffi::ghostty_grid_ref_hyperlink_uri(&gref, ptr::null_mut(), 0, &mut len) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn grid_ref_hyperlink_uri_no_hyperlink() {
    let term = new_term(80, 24);
    // SAFETY: Valid live terminal.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"hello".as_ptr(), 5);
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, active_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        let mut len: usize = 99;
        let rc = ffi::ghostty_grid_ref_hyperlink_uri(&gref, ptr::null_mut(), 0, &mut len);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert_eq!(len, 0);
    }
}

fn grid_ref_hyperlink_uri_with_hyperlink() {
    let term = new_term(80, 24);
    let seq = b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\";
    // SAFETY: Valid live terminal and slice.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, seq.as_ptr(), seq.len());
        let mut gref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, active_pt(0, 0), &mut gref),
            GHOSTTY_SUCCESS
        );
        let mut len: usize = 0;
        let rc1 = ffi::ghostty_grid_ref_hyperlink_uri(&gref, ptr::null_mut(), 0, &mut len);
        let mut small = [b'x'; 4];
        let rc2 =
            ffi::ghostty_grid_ref_hyperlink_uri(&gref, small.as_mut_ptr(), small.len(), &mut len);
        let mut buf = [0u8; 256];
        let rc3 = ffi::ghostty_grid_ref_hyperlink_uri(&gref, buf.as_mut_ptr(), buf.len(), &mut len);
        ffi::ghostty_terminal_free(term);

        assert_eq!(rc1, GHOSTTY_OUT_OF_SPACE);
        assert_eq!(rc2, GHOSTTY_OUT_OF_SPACE);
        assert_eq!(&small, b"xxxx");
        assert_eq!(rc3, GHOSTTY_SUCCESS);
        assert_eq!(&buf[..len], b"https://example.com");
    }
}

// ---------------------------------------------------------------------------
// grid_ref_tracked.zig (4 tests)
// ---------------------------------------------------------------------------

fn tracked_grid_ref_snapshots_after_scroll() {
    let term = new_term(5, 2);
    // SAFETY: Valid terminal and tracked ref lifecycle.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"A".as_ptr(), 1);
        let mut tref: GhosttyTrackedGridRef = ptr::null_mut();
        let rc = ffi::ghostty_terminal_grid_ref_track(term, active_pt(0, 0), &mut tref);
        assert_eq!(rc, GHOSTTY_SUCCESS);
        ffi::ghostty_terminal_vt_write(term, b"\r\nB\r\nC".as_ptr(), 6);
        assert!(ffi::ghostty_tracked_grid_ref_has_value(tref));
        let mut snap = empty_ref();
        assert_eq!(
            ffi::ghostty_tracked_grid_ref_snapshot(tref, &mut snap),
            GHOSTTY_SUCCESS
        );
        let mut buf = [0u32; 1];
        let mut len = 0usize;
        assert_eq!(
            ffi::ghostty_grid_ref_graphemes(&snap, buf.as_mut_ptr(), 1, &mut len),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_tracked_grid_ref_free(tref);
        ffi::ghostty_terminal_free(term);
        assert_eq!(len, 1);
        assert_eq!(buf[0], u32::from(b'A'));
    }
}

fn tracked_grid_ref_no_value_after_reset() {
    let term = new_term(5, 2);
    // SAFETY: Valid terminal and tracked ref lifecycle.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"A".as_ptr(), 1);
        let mut tref: GhosttyTrackedGridRef = ptr::null_mut();
        let rc = ffi::ghostty_terminal_grid_ref_track(term, active_pt(0, 0), &mut tref);
        if rc != GHOSTTY_SUCCESS {
            ffi::ghostty_terminal_free(term);
            panic!("grid_ref_track returned {rc:?}");
        }
        ffi::ghostty_terminal_reset(term);
        let has = ffi::ghostty_tracked_grid_ref_has_value(tref);
        let mut snap = empty_ref();
        let rc_snap = ffi::ghostty_tracked_grid_ref_snapshot(tref, &mut snap);
        ffi::ghostty_tracked_grid_ref_free(tref);
        ffi::ghostty_terminal_free(term);
        assert!(!has);
        assert_eq!(rc_snap, GHOSTTY_NO_VALUE);
    }
}

fn tracked_grid_ref_no_value_after_alt_reset() {
    let term = new_term(5, 2);
    // SAFETY: Valid terminal and tracked ref lifecycle.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"\x1b[?1049hA".as_ptr(), 9);
        let mut tref: GhosttyTrackedGridRef = ptr::null_mut();
        let rc = ffi::ghostty_terminal_grid_ref_track(term, active_pt(0, 0), &mut tref);
        if rc != GHOSTTY_SUCCESS {
            ffi::ghostty_terminal_free(term);
            panic!("grid_ref_track returned {rc:?}");
        }
        ffi::ghostty_terminal_vt_write(term, b"\x1bc".as_ptr(), 2);
        let has = ffi::ghostty_tracked_grid_ref_has_value(tref);
        ffi::ghostty_tracked_grid_ref_free(tref);
        ffi::ghostty_terminal_free(term);
        assert!(!has);
    }
}

fn tracked_grid_ref_no_value_after_terminal_free() {
    let term = new_term(5, 2);
    // SAFETY: Valid terminal and tracked ref lifecycle.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"A".as_ptr(), 1);
        let mut tref: GhosttyTrackedGridRef = ptr::null_mut();
        let rc = ffi::ghostty_terminal_grid_ref_track(term, active_pt(0, 0), &mut tref);
        if rc != GHOSTTY_SUCCESS {
            ffi::ghostty_terminal_free(term);
            panic!("grid_ref_track returned {rc:?}");
        }
        ffi::ghostty_terminal_free(term);
        let has = ffi::ghostty_tracked_grid_ref_has_value(tref);
        let mut snap = empty_ref();
        let rc_snap = ffi::ghostty_tracked_grid_ref_snapshot(tref, &mut snap);
        ffi::ghostty_tracked_grid_ref_free(tref);
        assert!(!has);
        assert_eq!(rc_snap, GHOSTTY_NO_VALUE);
    }
}

// ---------------------------------------------------------------------------
// formatter.zig (17 tests)
// ---------------------------------------------------------------------------

fn formatter_terminal_new_free() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Valid terminal and formatter handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert!(!f.is_null());
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
}

fn formatter_terminal_new_null_terminal() {
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Testing NULL terminal rejection.
    let rc = unsafe { ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    assert!(f.is_null());
}

fn formatter_free_null() {
    // SAFETY: Freeing NULL formatter is a documented no-op.
    unsafe { ffi::ghostty_formatter_free(ptr::null_mut()) };
}

fn formatter_format_alloc_empty_output() {
    unsafe extern "C" fn fail_alloc(
        _ctx: *mut c_void,
        _len: usize,
        _align: u8,
        _ret: usize,
    ) -> *mut c_void {
        ptr::null_mut()
    }
    let vtable = GhosttyAllocatorVtable {
        alloc: Some(fail_alloc),
        resize: None,
        remap: None,
        free: None,
        reserved: [ptr::null_mut(); 4],
    };
    let failing = GhosttyAllocator {
        ctx: ptr::null_mut(),
        vtable: &vtable,
    };

    let term = new_term(100, 40);
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Valid terminal and formatter handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let trim = false;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_TRIM,
                (&trim as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        for alloc in [ptr::null(), &failing as *const GhosttyAllocator] {
            let mut sentinel: u8 = 0;
            let mut ptr_out: *mut u8 = &mut sentinel;
            let mut len: usize = 123;
            assert_eq!(
                ffi::ghostty_formatter_format_alloc(f, alloc, &mut ptr_out, &mut len),
                GHOSTTY_SUCCESS
            );
            assert_eq!(len, 0);
            assert!(ptr_out.is_null());
        }
        ffi::ghostty_terminal_vt_write(term, b"hello".as_ptr(), 5);
        let mut ptr_out: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        assert_eq!(
            ffi::ghostty_formatter_format_alloc(f, ptr::null(), &mut ptr_out, &mut len),
            GHOSTTY_SUCCESS
        );
        let bytes = core::slice::from_raw_parts(ptr_out, len).to_vec();
        ffi::ghostty_free(ptr::null(), ptr_out, len);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(bytes, b"hello");
    }
}

fn formatter_format_plain() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut buf = [0u8; 1024];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and output buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello".as_ptr(), 5);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
    assert_eq!(&buf[..written], b"Hello");
}

fn formatter_format_streams_to_writer() {
    struct Ctx {
        out: Vec<u8>,
        calls: usize,
    }
    unsafe extern "C" fn write_cb(userdata: *mut c_void, data: *const u8, len: usize) -> bool {
        // SAFETY: `userdata` points to local `Ctx`; `data` is valid for `len` bytes.
        let ctx = unsafe { &mut *userdata.cast::<Ctx>() };
        // SAFETY: Formatter passes valid borrowed slice.
        let slice = unsafe { core::slice::from_raw_parts(data, len) };
        ctx.out.extend_from_slice(slice);
        ctx.calls += 1;
        true
    }
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut ctx = Ctx {
        out: Vec::new(),
        calls: 0,
    };
    // SAFETY: `ctx` outlives `ghostty_formatter_format`.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello\r\nWorld".as_ptr(), 12);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let writer = GhosttyWriter {
            write: Some(write_cb),
            userdata: (&mut ctx as *mut Ctx).cast(),
        };
        assert_eq!(ffi::ghostty_formatter_format(f, writer), GHOSTTY_SUCCESS);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
    assert!(ctx.calls > 0);
    assert_eq!(ctx.out, b"Hello\nWorld");
}

fn formatter_format_writer_errors() {
    unsafe extern "C" fn fail_write(_ud: *mut c_void, _data: *const u8, _len: usize) -> bool {
        false
    }
    let fail_w = GhosttyWriter {
        write: Some(fail_write),
        userdata: ptr::null_mut(),
    };
    let null_w = GhosttyWriter {
        write: None,
        userdata: ptr::null_mut(),
    };
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Testing NULL formatter, NULL callback, and failing callback.
    unsafe {
        assert_eq!(
            ffi::ghostty_formatter_format(ptr::null_mut(), fail_w),
            GHOSTTY_INVALID_VALUE
        );
        ffi::ghostty_terminal_vt_write(term, b"Hello".as_ptr(), 5);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format(f, null_w),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(ffi::ghostty_formatter_format(f, fail_w), GHOSTTY_IO_ERROR);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
}

fn formatter_reflects_terminal_changes() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut buf = [0u8; 1024];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and output buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello".as_ptr(), 5);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"Hello");
        ffi::ghostty_terminal_vt_write(term, b"\r\nWorld".as_ptr(), 7);
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
    assert_eq!(&buf[..written], b"Hello\nWorld");
}

fn formatter_null_returns_required_size() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut required = 0usize;
    let mut buf = [0u8; 1024];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello".as_ptr(), 5);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, ptr::null_mut(), 0, &mut required),
            GHOSTTY_OUT_OF_SPACE
        );
        assert_eq!(required, 5);
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
    assert_eq!(written, required);
}

fn formatter_buffer_too_small() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut buf = [0u8; 2];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and undersized buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello".as_ptr(), 5);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let rc = ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
        assert_eq!(written, 5);
    }
}

fn formatter_null_formatter() {
    let mut written = 0usize;
    // SAFETY: Testing NULL formatter rejection.
    let rc = unsafe {
        ffi::ghostty_formatter_format_buf(ptr::null_mut(), ptr::null_mut(), 0, &mut written)
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn formatter_format_vt() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut buf = vec![0u8; 65536];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Test".as_ptr(), 4);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let emit = GHOSTTY_FORMATTER_FORMAT_VT;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_EMIT,
                (&emit as *const GhosttyFormatterFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let rc = ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert!(written > 0);
        assert!(buf[..written].windows(4).any(|w| w == b"Test"));
    }
}

fn formatter_format_plain_with_selection() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Valid terminal, grid refs, selection, and formatter.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Hello World".as_ptr(), 11);
        let mut start_ref = empty_ref();
        let mut end_ref = empty_ref();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, active_pt(6, 0), &mut start_ref),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, active_pt(10, 0), &mut end_ref),
            GHOSTTY_SUCCESS
        );
        let sel = GhosttySelection {
            start: start_ref,
            end: end_ref,
            rectangle: false,
        };
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let rc_set = ffi::ghostty_formatter_set(
            f,
            GHOSTTY_FORMATTER_OPT_SELECTION,
            (&sel as *const GhosttySelection).cast(),
        );
        let mut buf = [0u8; 1024];
        let mut written = 0usize;
        let rc_fmt =
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc_set, GHOSTTY_SUCCESS);
        assert_eq!(rc_fmt, GHOSTTY_SUCCESS);
        assert_eq!(&buf[..written], b"World");
    }
}

fn formatter_format_html() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let mut buf = vec![0u8; 65536];
    let mut written = 0usize;
    // SAFETY: Valid terminal, formatter, and buffer.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"Html".as_ptr(), 4);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let emit = GHOSTTY_FORMATTER_FORMAT_HTML;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_EMIT,
                (&emit as *const GhosttyFormatterFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let rc = ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc, GHOSTTY_SUCCESS);
        assert!(written > 0);
        assert!(buf[..written].windows(4).any(|w| w == b"Html"));
    }
}

fn formatter_set_and_get_each_option() {
    let term = new_term(10, 5);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let input = b"0123456789abc\r\nhi   \x1b[1m";
    let mut buf = vec![0u8; 65536];
    let mut written = 0usize;
    // SAFETY: Valid terminal and formatter handles.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, input.as_ptr(), input.len());
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"0123456789\nabc\nhi");

        // Unwrap
        let yes = true;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_UNWRAP,
                (&yes as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written),
            GHOSTTY_SUCCESS
        );
        assert_eq!(&buf[..written], b"0123456789abc\nhi");

        // VT emit check (requires T6 VT formatter)
        let vt = GHOSTTY_FORMATTER_FORMAT_VT;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_EMIT,
                (&vt as *const GhosttyFormatterFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let rc_vt = ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), &mut written);
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc_vt, GHOSTTY_SUCCESS);
    }
}

fn formatter_set_null_resets_to_defaults() {
    let term = new_term(10, 5);
    let mut f: GhosttyFormatter = ptr::null_mut();
    // SAFETY: Valid terminal and formatter handles.
    unsafe {
        ffi::ghostty_terminal_vt_write(term, b"0123456789abc\r\nhi   ".as_ptr(), 20);
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        let html = GHOSTTY_FORMATTER_FORMAT_HTML;
        let yes = true;
        let no = false;
        let none: GhosttyFormatterExtras = 0;
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_EMIT,
                (&html as *const GhosttyFormatterFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_UNWRAP,
                (&yes as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_TRIM, (&no as *const bool).cast()),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_EXTRAS,
                (&none as *const GhosttyFormatterExtras).cast()
            ),
            GHOSTTY_SUCCESS
        );
        for opt in [
            GHOSTTY_FORMATTER_OPT_EMIT,
            GHOSTTY_FORMATTER_OPT_UNWRAP,
            GHOSTTY_FORMATTER_OPT_TRIM,
            GHOSTTY_FORMATTER_OPT_SELECTION,
            GHOSTTY_FORMATTER_OPT_EXTRAS,
        ] {
            assert_eq!(
                ffi::ghostty_formatter_set(f, opt, ptr::null()),
                GHOSTTY_SUCCESS
            );
        }
        let mut emit = GHOSTTY_FORMATTER_FORMAT_VT;
        assert_eq!(
            ffi::ghostty_formatter_get(
                f,
                GHOSTTY_FORMATTER_OPT_EMIT,
                (&mut emit as *mut GhosttyFormatterFormat).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let mut unwrap = true;
        assert_eq!(
            ffi::ghostty_formatter_get(
                f,
                GHOSTTY_FORMATTER_OPT_UNWRAP,
                (&mut unwrap as *mut bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let mut trim = false;
        assert_eq!(
            ffi::ghostty_formatter_get(
                f,
                GHOSTTY_FORMATTER_OPT_TRIM,
                (&mut trim as *mut bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let mut extras: GhosttyFormatterExtras = 0;
        assert_eq!(
            ffi::ghostty_formatter_get(
                f,
                GHOSTTY_FORMATTER_OPT_EXTRAS,
                (&mut extras as *mut GhosttyFormatterExtras).cast()
            ),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
        assert_eq!(emit, GHOSTTY_FORMATTER_FORMAT_PLAIN);
        assert!(!unwrap);
        assert!(trim);
        assert_eq!(extras, GHOSTTY_FORMATTER_EXTRAS_DEFAULT);
    }
}

fn formatter_rejects_unknown_and_invalid_options() {
    let term = new_term(80, 24);
    let mut f: GhosttyFormatter = ptr::null_mut();
    let yes = true;
    let mut out = false;
    let unknown = GhosttyFormatterOption(99);
    // SAFETY: Valid terminal and formatter handles.
    unsafe {
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_set(
                f,
                GHOSTTY_FORMATTER_OPT_INVALID,
                (&yes as *const bool).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_get(
                f,
                GHOSTTY_FORMATTER_OPT_INVALID,
                (&mut out as *mut bool).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_set(
                ptr::null_mut(),
                GHOSTTY_FORMATTER_OPT_TRIM,
                (&yes as *const bool).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_get(
                ptr::null_mut(),
                GHOSTTY_FORMATTER_OPT_TRIM,
                (&mut out as *mut bool).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_get(f, GHOSTTY_FORMATTER_OPT_TRIM, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_set(f, unknown, (&yes as *const bool).cast()),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_formatter_get(f, unknown, (&mut out as *mut bool).cast()),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_formatter_set(ptr::null_mut(), unknown, (&yes as *const bool).cast()),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_formatter_get(ptr::null_mut(), unknown, ptr::null_mut()),
            GHOSTTY_UNSUPPORTED
        );
        ffi::ghostty_formatter_free(f);
        ffi::ghostty_terminal_free(term);
    }
}

// ---------------------------------------------------------------------------
// sgr.zig (3 tests)
// ---------------------------------------------------------------------------

fn sgr_attribute_tag() {
    // SAFETY: NULL attribute returns UNSET; valid parser parses bold (1).
    unsafe {
        assert_eq!(
            ffi::ghostty_sgr_attribute_tag(ptr::null()),
            GHOSTTY_SGR_ATTR_UNSET
        );
        let mut p: GhosttySgrParser = ptr::null_mut();
        assert_eq!(ffi::ghostty_sgr_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        let params: [u16; 1] = [1];
        assert_eq!(
            ffi::ghostty_sgr_set_params(p, params.as_ptr(), ptr::null(), 1),
            GHOSTTY_SUCCESS
        );
        let mut attr = core::mem::zeroed::<GhosttySgrAttribute>();
        let ok = ffi::ghostty_sgr_next(p, &mut attr);
        let tag = ffi::ghostty_sgr_attribute_tag(&attr);
        ffi::ghostty_sgr_free(p);
        assert!(ok);
        assert_eq!(tag, GHOSTTY_SGR_ATTR_BOLD);
    }
}

fn sgr_alloc() {
    let mut p: GhosttySgrParser = ptr::null_mut();
    // SAFETY: Allocate and free SGR parser.
    unsafe {
        assert_eq!(ffi::ghostty_sgr_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        ffi::ghostty_sgr_free(p);
    }
}

fn sgr_simple_params_no_seps() {
    let mut p: GhosttySgrParser = ptr::null_mut();
    // SAFETY: Valid SGR parser lifecycle.
    unsafe {
        assert_eq!(ffi::ghostty_sgr_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        let params: [u16; 1] = [1];
        assert_eq!(
            ffi::ghostty_sgr_set_params(p, params.as_ptr(), ptr::null(), 1),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_sgr_set_params(p, params.as_ptr(), ptr::null(), 1),
            GHOSTTY_SUCCESS
        );
        let mut attr = core::mem::zeroed::<GhosttySgrAttribute>();
        let first = ffi::ghostty_sgr_next(p, &mut attr);
        let second = ffi::ghostty_sgr_next(p, &mut attr);
        ffi::ghostty_sgr_free(p);
        assert!(first);
        assert_eq!(attr.tag, GHOSTTY_SGR_ATTR_BOLD);
        assert!(!second);
    }
}

// ---------------------------------------------------------------------------
// osc.zig (6 tests)
// ---------------------------------------------------------------------------

fn osc_alloc() {
    let mut p: GhosttyOscParser = ptr::null_mut();
    // SAFETY: Allocate and free OSC parser.
    unsafe {
        assert_eq!(ffi::ghostty_osc_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        ffi::ghostty_osc_free(p);
    }
}

fn osc_command_type_null() {
    // SAFETY: NULL command returns INVALID.
    let ty = unsafe { ffi::ghostty_osc_command_type(ptr::null_mut()) };
    assert_eq!(ty, GHOSTTY_OSC_COMMAND_INVALID);
}

fn osc_command_data_null() {
    let mut title = GhosttyString {
        ptr: ptr::null(),
        len: 0,
    };
    // SAFETY: Testing NULL command rejection.
    let rc = unsafe {
        ffi::ghostty_osc_command_data(
            ptr::null_mut(),
            GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR,
            (&mut title as *mut GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn osc_command_data_result_codes() {
    let mut p: GhosttyOscParser = ptr::null_mut();
    // SAFETY: Valid OSC parser lifecycle.
    unsafe {
        assert_eq!(ffi::ghostty_osc_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        for &b in b"0;a" {
            ffi::ghostty_osc_next(p, b);
        }
        let cmd = ffi::ghostty_osc_end(p, 0x07);
        assert_eq!(
            ffi::ghostty_osc_command_type(cmd),
            GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_TITLE
        );
        let mut title = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        let mut truncated = false;
        let mut term_kind = GHOSTTY_OSC_TERMINATOR_ST;
        let unknown_key = GhosttyOscCommandData(9999);

        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR,
                ptr::null_mut()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_INVALID,
                (&mut title as *mut GhosttyString).cast()
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                unknown_key,
                (&mut title as *mut GhosttyString).cast()
            ),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(cmd, unknown_key, ptr::null_mut()),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_CONTENT,
                (&mut title as *mut GhosttyString).cast()
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_TRUNCATED,
                (&mut truncated as *mut bool).cast()
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_TERMINATOR,
                (&mut term_kind as *mut GhosttyOscTerminator).cast()
            ),
            GHOSTTY_NO_VALUE
        );
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR,
                (&mut title as *mut GhosttyString).cast()
            ),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_osc_free(p);
    }
}

fn osc_change_window_title() {
    let mut p: GhosttyOscParser = ptr::null_mut();
    // SAFETY: Valid OSC parser lifecycle.
    unsafe {
        assert_eq!(ffi::ghostty_osc_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        for &b in b"0;a" {
            ffi::ghostty_osc_next(p, b);
        }
        let cmd = ffi::ghostty_osc_end(p, 0);
        assert_eq!(
            ffi::ghostty_osc_command_type(cmd),
            GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_TITLE
        );
        let mut title = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR,
                (&mut title as *mut GhosttyString).cast()
            ),
            GHOSTTY_SUCCESS
        );
        let s = core::slice::from_raw_parts(title.ptr, title.len).to_vec();
        ffi::ghostty_osc_free(p);
        assert_eq!(s, b"a");
    }
}

fn osc_unknown_capture() {
    let mut p: GhosttyOscParser = ptr::null_mut();
    // SAFETY: Valid OSC parser lifecycle.
    unsafe {
        assert_eq!(ffi::ghostty_osc_new(ptr::null(), &mut p), GHOSTTY_SUCCESS);
        let max_bytes: usize = 8;
        assert_eq!(
            ffi::ghostty_osc_set(
                p,
                GHOSTTY_OSC_OPT_UNKNOWN_MAX_BYTES,
                (&max_bytes as *const usize).cast()
            ),
            GHOSTTY_SUCCESS
        );
        for &b in b"7400;x" {
            ffi::ghostty_osc_next(p, b);
        }
        let cmd = ffi::ghostty_osc_end(p, 0x07);
        assert_eq!(
            ffi::ghostty_osc_command_type(cmd),
            GHOSTTY_OSC_COMMAND_UNKNOWN
        );

        let mut content = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_CONTENT,
                (&mut content as *mut GhosttyString).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            core::slice::from_raw_parts(content.ptr, content.len),
            b"7400;x"
        );

        let mut truncated = true;
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_TRUNCATED,
                (&mut truncated as *mut bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert!(!truncated);

        let mut term_kind = GHOSTTY_OSC_TERMINATOR_ST;
        assert_eq!(
            ffi::ghostty_osc_command_data(
                cmd,
                GHOSTTY_OSC_DATA_UNKNOWN_TERMINATOR,
                (&mut term_kind as *mut GhosttyOscTerminator).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(term_kind, GHOSTTY_OSC_TERMINATOR_BEL);

        // Disable capture with NULL.
        assert_eq!(
            ffi::ghostty_osc_set(p, GHOSTTY_OSC_OPT_UNKNOWN_MAX_BYTES, ptr::null()),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_osc_reset(p);
        for &b in b"7400;x" {
            ffi::ghostty_osc_next(p, b);
        }
        assert_eq!(
            ffi::ghostty_osc_command_type(ffi::ghostty_osc_end(p, 0x07)),
            GHOSTTY_OSC_COMMAND_INVALID
        );
        ffi::ghostty_osc_free(p);
    }
}

// ---------------------------------------------------------------------------
// modes.zig (7 tests)
// ---------------------------------------------------------------------------

fn mode_tag(value: u16, ansi: bool) -> GhosttyMode {
    (value & 0x7FFF) | if ansi { 0x8000 } else { 0 }
}

fn modes_encode_dec_set() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(1, false),
            GHOSTTY_MODE_REPORT_SET,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[?1;1$y");
}

fn modes_encode_dec_reset() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(1, false),
            GHOSTTY_MODE_REPORT_RESET,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[?1;2$y");
}

fn modes_encode_ansi() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(4, true),
            GHOSTTY_MODE_REPORT_SET,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[4;1$y");
}

fn modes_encode_not_recognized() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: `buf` and `written` are valid writable buffers.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(9999, false),
            GHOSTTY_MODE_REPORT_NOT_RECOGNIZED,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[?9999;0$y");
}

fn modes_encode_insufficient_buffer() {
    let mut buf = [0u8; 1];
    let mut written = 0usize;
    // SAFETY: Undersized buffer reports `OUT_OF_SPACE` and required length.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(1, false),
            GHOSTTY_MODE_REPORT_SET,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert!(written > 1);
}

fn modes_encode_invalid_state() {
    let mut buf = [0u8; 32];
    let mut written = 0usize;
    // SAFETY: Out-of-range state returns `INVALID_VALUE`.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(1, false),
            GhosttyModeReportState(99 as c_int),
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn modes_encode_null_buffer() {
    let mut written = 0usize;
    // SAFETY: NULL buffer queries required length.
    let rc = unsafe {
        ffi::ghostty_mode_report_encode(
            mode_tag(1, false),
            GHOSTTY_MODE_REPORT_SET,
            ptr::null_mut(),
            0,
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert!(written > 0);
}

// ---------------------------------------------------------------------------
// size_report.zig (5 tests)
// ---------------------------------------------------------------------------

fn sample_size() -> GhosttySizeReportSize {
    GhosttySizeReportSize {
        rows: 24,
        columns: 80,
        cell_width: 9,
        cell_height: 18,
    }
}

fn size_report_mode_2048() {
    let sz = sample_size();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: Valid size struct and buffer.
    let rc = unsafe {
        ffi::ghostty_size_report_encode(
            GHOSTTY_SIZE_REPORT_MODE_2048,
            &sz,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[48;24;80;432;720t");
}

fn size_report_csi_14_t() {
    let sz = sample_size();
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: Valid size struct and buffer.
    let rc = unsafe {
        ffi::ghostty_size_report_encode(
            GHOSTTY_SIZE_REPORT_CSI_14_T,
            &sz,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(&buf[..written], b"\x1b[4;432;720t");
}

fn size_report_insufficient_buffer() {
    let sz = sample_size();
    let mut buf = [0u8; 1];
    let mut written = 0usize;
    // SAFETY: Undersized buffer queries required size.
    let rc = unsafe {
        ffi::ghostty_size_report_encode(
            GHOSTTY_SIZE_REPORT_CSI_18_T,
            &sz,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert!(written > 1);
}

fn size_report_null_buffer() {
    let sz = sample_size();
    let mut written = 0usize;
    // SAFETY: NULL buffer queries required size.
    let rc = unsafe {
        ffi::ghostty_size_report_encode(
            GHOSTTY_SIZE_REPORT_CSI_18_T,
            &sz,
            ptr::null_mut(),
            0,
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_OUT_OF_SPACE);
    assert!(written > 0);
}

fn size_report_null_size() {
    let mut buf = [0u8; 64];
    let mut written = 0usize;
    // SAFETY: NULL size pointer returns `INVALID_VALUE`.
    let rc = unsafe {
        ffi::ghostty_size_report_encode(
            GHOSTTY_SIZE_REPORT_CSI_18_T,
            ptr::null(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

pub fn cases() -> Vec<Case> {
    vec![
        // grid_ref.zig (11)
        Case {
            id: "c_abi::grid_ref::cell_null_node",
            run: grid_ref_cell_null_node,
        },
        Case {
            id: "c_abi::grid_ref::row_null_node",
            run: grid_ref_row_null_node,
        },
        Case {
            id: "c_abi::grid_ref::cell_null_out",
            run: grid_ref_cell_null_out,
        },
        Case {
            id: "c_abi::grid_ref::row_null_out",
            run: grid_ref_row_null_out,
        },
        Case {
            id: "c_abi::grid_ref::graphemes_null_node",
            run: grid_ref_graphemes_null_node,
        },
        Case {
            id: "c_abi::grid_ref::graphemes_buffer",
            run: grid_ref_graphemes_buffer,
        },
        Case {
            id: "c_abi::grid_ref::style_null_node",
            run: grid_ref_style_null_node,
        },
        Case {
            id: "c_abi::grid_ref::style_null_out",
            run: grid_ref_style_null_out,
        },
        Case {
            id: "c_abi::grid_ref::hyperlink_uri_null_node",
            run: grid_ref_hyperlink_uri_null_node,
        },
        Case {
            id: "c_abi::grid_ref::hyperlink_uri_no_hyperlink",
            run: grid_ref_hyperlink_uri_no_hyperlink,
        },
        Case {
            id: "c_abi::grid_ref::hyperlink_uri_with_hyperlink",
            run: grid_ref_hyperlink_uri_with_hyperlink,
        },
        // grid_ref_tracked.zig (4)
        Case {
            id: "c_abi::grid_ref_tracked::snapshots_after_scroll",
            run: tracked_grid_ref_snapshots_after_scroll,
        },
        Case {
            id: "c_abi::grid_ref_tracked::no_value_after_reset",
            run: tracked_grid_ref_no_value_after_reset,
        },
        Case {
            id: "c_abi::grid_ref_tracked::no_value_after_alt_reset",
            run: tracked_grid_ref_no_value_after_alt_reset,
        },
        Case {
            id: "c_abi::grid_ref_tracked::no_value_after_terminal_free",
            run: tracked_grid_ref_no_value_after_terminal_free,
        },
        // formatter.zig (17)
        Case {
            id: "c_abi::formatter::terminal_new_free",
            run: formatter_terminal_new_free,
        },
        Case {
            id: "c_abi::formatter::terminal_new_null_terminal",
            run: formatter_terminal_new_null_terminal,
        },
        Case {
            id: "c_abi::formatter::free_null",
            run: formatter_free_null,
        },
        Case {
            id: "c_abi::formatter::format_alloc_empty_output",
            run: formatter_format_alloc_empty_output,
        },
        Case {
            id: "c_abi::formatter::format_plain",
            run: formatter_format_plain,
        },
        Case {
            id: "c_abi::formatter::format_streams_to_writer",
            run: formatter_format_streams_to_writer,
        },
        Case {
            id: "c_abi::formatter::format_writer_errors",
            run: formatter_format_writer_errors,
        },
        Case {
            id: "c_abi::formatter::reflects_terminal_changes",
            run: formatter_reflects_terminal_changes,
        },
        Case {
            id: "c_abi::formatter::null_returns_required_size",
            run: formatter_null_returns_required_size,
        },
        Case {
            id: "c_abi::formatter::buffer_too_small",
            run: formatter_buffer_too_small,
        },
        Case {
            id: "c_abi::formatter::null_formatter",
            run: formatter_null_formatter,
        },
        Case {
            id: "c_abi::formatter::format_vt",
            run: formatter_format_vt,
        },
        Case {
            id: "c_abi::formatter::format_plain_with_selection",
            run: formatter_format_plain_with_selection,
        },
        Case {
            id: "c_abi::formatter::format_html",
            run: formatter_format_html,
        },
        Case {
            id: "c_abi::formatter::set_and_get_each_option",
            run: formatter_set_and_get_each_option,
        },
        Case {
            id: "c_abi::formatter::set_null_resets_to_defaults",
            run: formatter_set_null_resets_to_defaults,
        },
        Case {
            id: "c_abi::formatter::rejects_unknown_and_invalid_options",
            run: formatter_rejects_unknown_and_invalid_options,
        },
        // sgr.zig (3)
        Case {
            id: "c_abi::sgr::attribute_tag",
            run: sgr_attribute_tag,
        },
        Case {
            id: "c_abi::sgr::alloc",
            run: sgr_alloc,
        },
        Case {
            id: "c_abi::sgr::simple_params_no_seps",
            run: sgr_simple_params_no_seps,
        },
        // osc.zig (6)
        Case {
            id: "c_abi::osc::alloc",
            run: osc_alloc,
        },
        Case {
            id: "c_abi::osc::command_type_null",
            run: osc_command_type_null,
        },
        Case {
            id: "c_abi::osc::command_data_null",
            run: osc_command_data_null,
        },
        Case {
            id: "c_abi::osc::command_data_result_codes",
            run: osc_command_data_result_codes,
        },
        Case {
            id: "c_abi::osc::change_window_title",
            run: osc_change_window_title,
        },
        Case {
            id: "c_abi::osc::unknown_capture",
            run: osc_unknown_capture,
        },
        // modes.zig (7)
        Case {
            id: "c_abi::modes::encode_dec_set",
            run: modes_encode_dec_set,
        },
        Case {
            id: "c_abi::modes::encode_dec_reset",
            run: modes_encode_dec_reset,
        },
        Case {
            id: "c_abi::modes::encode_ansi",
            run: modes_encode_ansi,
        },
        Case {
            id: "c_abi::modes::encode_not_recognized",
            run: modes_encode_not_recognized,
        },
        Case {
            id: "c_abi::modes::encode_insufficient_buffer",
            run: modes_encode_insufficient_buffer,
        },
        Case {
            id: "c_abi::modes::encode_invalid_state",
            run: modes_encode_invalid_state,
        },
        Case {
            id: "c_abi::modes::encode_null_buffer",
            run: modes_encode_null_buffer,
        },
        // size_report.zig (5)
        Case {
            id: "c_abi::size_report::mode_2048",
            run: size_report_mode_2048,
        },
        Case {
            id: "c_abi::size_report::csi_14_t",
            run: size_report_csi_14_t,
        },
        Case {
            id: "c_abi::size_report::insufficient_buffer",
            run: size_report_insufficient_buffer,
        },
        Case {
            id: "c_abi::size_report::null_buffer",
            run: size_report_null_buffer,
        },
        Case {
            id: "c_abi::size_report::null_size",
            run: size_report_null_size,
        },
    ]
}
