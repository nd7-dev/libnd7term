//! Foundation C ABI conformance tests translated from Ghostty's
//! `src/terminal/c/{allocator,build_info,cell,row,style,types,unicode,main}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::{CStr, c_int, c_void};
use core::mem::size_of;
use core::ptr;

use nd7term_vt_abi::types::*;

use crate::ffi;
use crate::ratchet::Case;

/// Construct a packed 64-bit `GhosttyCell` for testing `ghostty_cell_get*`.
fn make_cell(cp: u32, wide: GhosttyCellWide) -> GhosttyCell {
    ((cp as u64) << 2) | (((wide.0 as u64) & 0x3) << 42)
}

/// Construct a packed 64-bit `GhosttyRow` for testing `ghostty_row_get*`.
fn make_row(wrap: bool, semantic_prompt: GhosttyRowSemanticPrompt, dirty: bool) -> GhosttyRow {
    let mut raw: u64 = 0;
    if wrap {
        raw |= 1u64 << 32;
    }
    raw |= ((semantic_prompt.0 as u64) & 0x3) << 37;
    if dirty {
        raw |= 1u64 << 40;
    }
    raw
}

// ---------------------------------------------------------------------------
// allocator.zig (6 tests)
// ---------------------------------------------------------------------------

fn alloc_returns_non_null() {
    // SAFETY: Passing NULL allocator uses default allocator; returned pointer is freed below.
    unsafe {
        let p = ffi::ghostty_alloc(ptr::null(), 16);
        assert!(!p.is_null());
        ffi::ghostty_free(ptr::null(), p, 16);
    }
}

fn alloc_with_null_allocator() {
    // SAFETY: Passing NULL allocator uses default allocator; returned pointer is freed below.
    unsafe {
        let p = ffi::ghostty_alloc(ptr::null(), 8);
        assert!(!p.is_null());
        ffi::ghostty_free(ptr::null(), p, 8);
    }
}

fn alloc_zero_length() {
    // SAFETY: Zero-length allocation returns NULL and is safe to pass to `ghostty_free`.
    unsafe {
        let p = ffi::ghostty_alloc(ptr::null(), 0);
        assert!(p.is_null());
        ffi::ghostty_free(ptr::null(), p, 0);
    }
}

fn free_null_pointer() {
    // SAFETY: Freeing NULL is a documented no-op.
    unsafe {
        ffi::ghostty_free(ptr::null(), ptr::null_mut(), 0);
    }
}

fn free_allocated_memory() {
    // SAFETY: Round-trip alloc/free with custom tracking allocator callbacks.
    unsafe extern "C" fn my_alloc(
        ctx: *mut c_void,
        len: usize,
        _align: u8,
        _ret_addr: usize,
    ) -> *mut c_void {
        // SAFETY: `ctx` points to a local `usize` counter.
        unsafe { *ctx.cast::<usize>() += len };
        // SAFETY: Standard libc/Rust Box allocation via Vec.
        let mut buf = vec![0u8; len].into_boxed_slice();
        let ptr = buf.as_mut_ptr();
        core::mem::forget(buf);
        ptr.cast()
    }
    unsafe extern "C" fn my_free(
        ctx: *mut c_void,
        memory: *mut c_void,
        memory_len: usize,
        _align: u8,
        _ret_addr: usize,
    ) {
        // SAFETY: `ctx` points to a local `usize` counter.
        unsafe { *ctx.cast::<usize>() -= memory_len };
        if !memory.is_null() && memory_len > 0 {
            // SAFETY: Matches `Vec::into_boxed_slice` in `my_alloc`.
            let _ = unsafe {
                Box::from_raw(core::ptr::slice_from_raw_parts_mut(
                    memory.cast::<u8>(),
                    memory_len,
                ))
            };
        }
    }

    let mut live_bytes: usize = 0;
    let vtable = GhosttyAllocatorVtable {
        alloc: Some(my_alloc),
        resize: None,
        remap: None,
        free: Some(my_free),
        reserved: [ptr::null_mut(); 4],
    };
    let alloc = GhosttyAllocator {
        ctx: (&mut live_bytes as *mut usize).cast(),
        vtable: &vtable,
    };
    // SAFETY: `alloc` and its vtable outlive both calls.
    unsafe {
        let p = ffi::ghostty_alloc(&alloc, 16);
        assert!(!p.is_null());
        assert_eq!(live_bytes, 16);
        ffi::ghostty_free(&alloc, p, 16);
        assert_eq!(live_bytes, 0);
    }
}

fn free_with_null_allocator() {
    // SAFETY: Allocate and free with NULL (default) allocator.
    unsafe {
        let p = ffi::ghostty_alloc(ptr::null(), 8);
        assert!(!p.is_null());
        ffi::ghostty_free(ptr::null(), p, 8);
    }
}

// ---------------------------------------------------------------------------
// build_info.zig (13 tests)
// ---------------------------------------------------------------------------

fn build_info_get_simd() {
    let mut value = true;
    // SAFETY: `value` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(GHOSTTY_BUILD_INFO_SIMD, (&mut value as *mut bool).cast())
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    // Pure safe Rust core reports SIMD = false (see docs/EXCEPTIONS.md).
    assert!(!value);
}

fn build_info_get_kitty_graphics() {
    let mut value = true;
    // SAFETY: `value` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_KITTY_GRAPHICS,
            (&mut value as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(!value);
}

fn build_info_get_feature_keys() {
    let keys = [
        GHOSTTY_BUILD_INFO_FEATURE_SNAPSHOT,
        GHOSTTY_BUILD_INFO_FEATURE_FORMATTER,
        GHOSTTY_BUILD_INFO_FEATURE_SELECTION,
        GHOSTTY_BUILD_INFO_FEATURE_SEARCH,
        GHOSTTY_BUILD_INFO_FEATURE_RENDER_STATE,
        GHOSTTY_BUILD_INFO_FEATURE_INPUT_ENCODE,
        GHOSTTY_BUILD_INFO_FEATURE_COLOR,
        GHOSTTY_BUILD_INFO_FEATURE_GRID_INTROSPECTION,
        GHOSTTY_BUILD_INFO_FEATURE_GLYPH_PROTOCOL,
        GHOSTTY_BUILD_INFO_KITTY_GRAPHICS,
    ];
    for key in keys {
        let mut value = false;
        // SAFETY: `value` is valid writable `bool` storage.
        let rc = unsafe { ffi::ghostty_build_info(key, (&mut value as *mut bool).cast()) };
        assert_eq!(rc, GHOSTTY_SUCCESS, "build_info key {}", key.0);
    }
}

fn build_info_get_tmux_control_mode() {
    let mut value = true;
    // SAFETY: `value` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_TMUX_CONTROL_MODE,
            (&mut value as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(!value);
}

fn build_info_get_optimize() {
    let mut value = GhosttyOptimizeMode(-1);
    // SAFETY: `value` is valid writable `GhosttyOptimizeMode` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_OPTIMIZE,
            (&mut value as *mut GhosttyOptimizeMode).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    let expected = if cfg!(debug_assertions) {
        GHOSTTY_OPTIMIZE_DEBUG
    } else {
        GHOSTTY_OPTIMIZE_RELEASE_FAST
    };
    assert_eq!(value, expected);
}

fn build_info_get_version_string() {
    let mut value = GhosttyString {
        ptr: ptr::null(),
        len: 0,
    };
    // SAFETY: `value` is valid writable `GhosttyString` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_STRING,
            (&mut value as *mut GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(value.len > 0);
    assert!(!value.ptr.is_null());
}

fn build_info_get_version_major() {
    let mut value: usize = 999;
    // SAFETY: `value` is valid writable `usize` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_MAJOR,
            (&mut value as *mut usize).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(value, 1);
}

fn build_info_get_version_minor() {
    let mut value: usize = 999;
    // SAFETY: `value` is valid writable `usize` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_MINOR,
            (&mut value as *mut usize).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(value, 1);
}

fn build_info_get_version_patch() {
    let mut value: usize = 999;
    // SAFETY: `value` is valid writable `usize` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_PATCH,
            (&mut value as *mut usize).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(value, 0);
}

fn build_info_get_version_pre() {
    let mut value = GhosttyString {
        ptr: ptr::null(),
        len: 99,
    };
    // SAFETY: `value` is valid writable `GhosttyString` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_PRE,
            (&mut value as *mut GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn build_info_get_version_build() {
    let mut value = GhosttyString {
        ptr: ptr::null(),
        len: 99,
    };
    // SAFETY: `value` is valid writable `GhosttyString` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_BUILD,
            (&mut value as *mut GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
}

fn build_info_version() {
    // SAFETY: `ghostty_version` returns a static NUL-terminated UTF-8 string.
    let cstr = unsafe { CStr::from_ptr(ffi::ghostty_version()) };
    let ver = cstr.to_str().expect("valid utf-8 version");
    assert_eq!(ver, "1.1.0");

    let mut s = GhosttyString {
        ptr: ptr::null(),
        len: 0,
    };
    // SAFETY: `s` is valid writable `GhosttyString` storage.
    let rc = unsafe {
        ffi::ghostty_build_info(
            GHOSTTY_BUILD_INFO_VERSION_STRING,
            (&mut s as *mut GhosttyString).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    // SAFETY: `s.ptr` is valid for `s.len` bytes per ABI contract.
    let bytes = unsafe { core::slice::from_raw_parts(s.ptr, s.len) };
    assert_eq!(bytes, ver.as_bytes());
}

fn build_info_get_invalid() {
    // SAFETY: Testing invalid key with NULL output pointer.
    let rc = unsafe { ffi::ghostty_build_info(GHOSTTY_BUILD_INFO_INVALID, ptr::null_mut()) };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

// ---------------------------------------------------------------------------
// cell.zig (8 tests)
// ---------------------------------------------------------------------------

fn cell_get_codepoint() {
    let cell = make_cell(u32::from(b'A'), GHOSTTY_CELL_WIDE_NARROW);
    let mut cp: u32 = 0;
    // SAFETY: `cp` is valid writable `u32` storage.
    let rc = unsafe {
        ffi::ghostty_cell_get(
            cell,
            GHOSTTY_CELL_DATA_CODEPOINT,
            (&mut cp as *mut u32).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(cp, u32::from(b'A'));
}

fn cell_get_has_text() {
    let cell = make_cell(u32::from(b'A'), GHOSTTY_CELL_WIDE_NARROW);
    let mut has = false;
    // SAFETY: `has` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_cell_get(
            cell,
            GHOSTTY_CELL_DATA_HAS_TEXT,
            (&mut has as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(has);
}

fn cell_get_empty_cell() {
    let cell = make_cell(0, GHOSTTY_CELL_WIDE_NARROW);
    let mut has = true;
    // SAFETY: `has` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_cell_get(
            cell,
            GHOSTTY_CELL_DATA_HAS_TEXT,
            (&mut has as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(!has);
}

fn cell_get_wide() {
    let cell = make_cell(u32::from(b'A'), GHOSTTY_CELL_WIDE_WIDE);
    let mut w = GHOSTTY_CELL_WIDE_NARROW;
    // SAFETY: `w` is valid writable `GhosttyCellWide` storage.
    let rc = unsafe {
        ffi::ghostty_cell_get(
            cell,
            GHOSTTY_CELL_DATA_WIDE,
            (&mut w as *mut GhosttyCellWide).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(w, GHOSTTY_CELL_WIDE_WIDE);
}

fn cell_get_multi_success() {
    let cell = make_cell(u32::from(b'B'), GHOSTTY_CELL_WIDE_NARROW);
    let mut cp: u32 = 0;
    let mut has_text = false;
    let mut written: usize = 0;
    let keys = [GHOSTTY_CELL_DATA_CODEPOINT, GHOSTTY_CELL_DATA_HAS_TEXT];
    let mut values: [*mut c_void; 2] = [
        (&mut cp as *mut u32).cast(),
        (&mut has_text as *mut bool).cast(),
    ];
    // SAFETY: `keys` and `values` have matching length 2 and valid targets.
    let rc = unsafe {
        ffi::ghostty_cell_get_multi(
            cell,
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(written, 2);
    assert_eq!(cp, u32::from(b'B'));
    assert!(has_text);
}

fn cell_get_multi_error_sets_out_written() {
    let cell = make_cell(u32::from(b'C'), GHOSTTY_CELL_WIDE_NARROW);
    let mut cp: u32 = 0;
    let mut written: usize = 99;
    let keys = [GHOSTTY_CELL_DATA_CODEPOINT, GHOSTTY_CELL_DATA_INVALID];
    let mut values: [*mut c_void; 2] = [(&mut cp as *mut u32).cast(), (&mut cp as *mut u32).cast()];
    // SAFETY: `keys` and `values` have matching length 2.
    let rc = unsafe {
        ffi::ghostty_cell_get_multi(
            cell,
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    assert_eq!(written, 1);
    assert_eq!(cp, u32::from(b'C'));
}

fn cell_get_multi_null_keys() {
    let cell = make_cell(u32::from(b'A'), GHOSTTY_CELL_WIDE_NARROW);
    let mut cp: u32 = 0;
    let mut values: [*mut c_void; 1] = [(&mut cp as *mut u32).cast()];
    // SAFETY: Testing NULL `keys` error handling.
    let rc = unsafe {
        ffi::ghostty_cell_get_multi(cell, 1, ptr::null(), values.as_mut_ptr(), ptr::null_mut())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

fn cell_get_multi_null_values() {
    let cell = make_cell(u32::from(b'A'), GHOSTTY_CELL_WIDE_NARROW);
    let keys = [GHOSTTY_CELL_DATA_CODEPOINT];
    // SAFETY: Testing NULL `values` error handling.
    let rc = unsafe {
        ffi::ghostty_cell_get_multi(cell, 1, keys.as_ptr(), ptr::null_mut(), ptr::null_mut())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

// ---------------------------------------------------------------------------
// row.zig (6 tests)
// ---------------------------------------------------------------------------

fn row_get_wrap() {
    let row = make_row(true, GHOSTTY_ROW_SEMANTIC_NONE, false);
    let mut wrap = false;
    // SAFETY: `wrap` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_row_get(row, GHOSTTY_ROW_DATA_WRAP, (&mut wrap as *mut bool).cast())
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(wrap);
}

fn row_get_semantic_prompt() {
    let row = make_row(false, GHOSTTY_ROW_SEMANTIC_PROMPT, false);
    let mut sp = GHOSTTY_ROW_SEMANTIC_NONE;
    // SAFETY: `sp` is valid writable `GhosttyRowSemanticPrompt` storage.
    let rc = unsafe {
        ffi::ghostty_row_get(
            row,
            GHOSTTY_ROW_DATA_SEMANTIC_PROMPT,
            (&mut sp as *mut GhosttyRowSemanticPrompt).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(sp, GHOSTTY_ROW_SEMANTIC_PROMPT);
}

fn row_get_dirty() {
    let row = make_row(false, GHOSTTY_ROW_SEMANTIC_NONE, true);
    let mut dirty = false;
    // SAFETY: `dirty` is valid writable `bool` storage.
    let rc = unsafe {
        ffi::ghostty_row_get(
            row,
            GHOSTTY_ROW_DATA_DIRTY,
            (&mut dirty as *mut bool).cast(),
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert!(dirty);
}

fn row_get_multi_success() {
    let row = make_row(true, GHOSTTY_ROW_SEMANTIC_NONE, true);
    let mut wrap = false;
    let mut dirty = false;
    let mut written: usize = 0;
    let keys = [GHOSTTY_ROW_DATA_WRAP, GHOSTTY_ROW_DATA_DIRTY];
    let mut values: [*mut c_void; 2] = [
        (&mut wrap as *mut bool).cast(),
        (&mut dirty as *mut bool).cast(),
    ];
    // SAFETY: `keys` and `values` have length 2 with valid storage.
    let rc = unsafe {
        ffi::ghostty_row_get_multi(
            row,
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_SUCCESS);
    assert_eq!(written, 2);
    assert!(wrap);
    assert!(dirty);
}

fn row_get_multi_error_sets_out_written() {
    let row = make_row(true, GHOSTTY_ROW_SEMANTIC_NONE, false);
    let mut wrap = false;
    let mut written: usize = 99;
    let keys = [GHOSTTY_ROW_DATA_WRAP, GHOSTTY_ROW_DATA_INVALID];
    let mut values: [*mut c_void; 2] = [
        (&mut wrap as *mut bool).cast(),
        (&mut wrap as *mut bool).cast(),
    ];
    // SAFETY: `keys` and `values` have length 2.
    let rc = unsafe {
        ffi::ghostty_row_get_multi(
            row,
            keys.len(),
            keys.as_ptr(),
            values.as_mut_ptr(),
            &mut written,
        )
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
    assert_eq!(written, 1);
    assert!(wrap);
}

fn row_get_multi_null_keys() {
    let row = make_row(false, GHOSTTY_ROW_SEMANTIC_NONE, false);
    let mut wrap = false;
    let mut values: [*mut c_void; 1] = [(&mut wrap as *mut bool).cast()];
    // SAFETY: Testing NULL `keys` error handling.
    let rc = unsafe {
        ffi::ghostty_row_get_multi(row, 1, ptr::null(), values.as_mut_ptr(), ptr::null_mut())
    };
    assert_eq!(rc, GHOSTTY_INVALID_VALUE);
}

// ---------------------------------------------------------------------------
// style.zig (3 tests)
// ---------------------------------------------------------------------------

fn style_default_style() {
    let mut s = GhosttyStyle {
        fg_color: GhosttyStyleColor {
            tag: 9,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: 1, g: 2, b: 3 },
            },
        },
        bg_color: GhosttyStyleColor {
            tag: 9,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: 4, g: 5, b: 6 },
            },
        },
        underline_color: GhosttyStyleColor {
            tag: 9,
            value: GhosttyStyleColorValue {
                rgb: GhosttyColorRgb { r: 7, g: 8, b: 9 },
            },
        },
        flags: 0xFFFF,
        reserved: 0xFFFF,
    };
    // SAFETY: `s` is valid writable `GhosttyStyle` storage.
    unsafe {
        ffi::ghostty_style_default(&mut s);
        assert!(ffi::ghostty_style_is_default(&s));
        let bytes: [u8; 16] = core::mem::transmute(s);
        assert_eq!(bytes, [0u8; 16]);
    }
}

fn style_frozen_byte_layout() {
    assert_eq!(size_of::<GhosttyStyle>(), 16);
    let mut term: GhosttyTerminal = ptr::null_mut();
    // SAFETY: Creating and freeing a valid 10x2 terminal.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut term, 10, 2),
            GHOSTTY_SUCCESS
        );
        // Write bold+italic+faint+blink+inverse+invisible+strike+overline+dashed underline,
        // fg RGB(0xAA,0xBB,0xCC), bg palette 200, ul RGB(0xFF,0xFF,0xFF).
        let seq = b"\x1b[1;2;3;4:5;5;7;8;9;53;38;2;170;187;204;48;5;200;58;2;255;255;255mX";
        ffi::ghostty_terminal_vt_write(term, seq.as_ptr(), seq.len());
        let pt = GhosttyPoint {
            tag: GHOSTTY_POINT_TAG_ACTIVE,
            value: GhosttyPointValue {
                coordinate: GhosttyPointCoordinate { x: 0, y: 0 },
            },
        };
        let mut gref = GhosttyGridRef {
            node: ptr::null_mut(),
            x: 0,
            y: 0,
        };
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, pt, &mut gref),
            GHOSTTY_SUCCESS
        );
        let mut st = core::mem::zeroed::<GhosttyStyle>();
        assert_eq!(ffi::ghostty_grid_ref_style(&gref, &mut st), GHOSTTY_SUCCESS);
        let bytes: [u8; 16] = core::mem::transmute(st);
        assert_eq!(
            bytes,
            [
                2, 0xAA, 0xBB, 0xCC, 1, 200, 0, 0, 2, 0xFF, 0xFF, 0xFF, 0xFF, 5, 0, 0
            ]
        );
        assert!(!ffi::ghostty_style_is_default(&st));
        ffi::ghostty_terminal_free(term);
    }
}

fn style_is_default_ignores_reserved_bits() {
    // SAFETY: Zeroed `GhosttyStyle` is valid; setting reserved and padding bits keeps it default.
    unsafe {
        let mut s = core::mem::zeroed::<GhosttyStyle>();
        ffi::ghostty_style_default(&mut s);
        s.reserved = 0xFFFF;
        s.flags = 0x1F << 11;
        assert!(ffi::ghostty_style_is_default(&s));
        s.flags |= 1 << 7; // overline
        assert!(!ffi::ghostty_style_is_default(&s));
    }
}

// ---------------------------------------------------------------------------
// types.zig (11 tests)
// ---------------------------------------------------------------------------

fn types_sized_init() {
    #[repr(C)]
    #[derive(Debug, PartialEq, Eq)]
    struct Sized {
        size: usize,
        a: u32,
        b: bool,
    }
    let mut val = Sized {
        size: 1,
        a: 7,
        b: true,
    };
    // SAFETY: `val` is writable for `size_of::<Sized>()` bytes.
    unsafe {
        ffi::ghostty_sized_init((&mut val as *mut Sized).cast(), size_of::<Sized>());
    }
    assert_eq!(
        val,
        Sized {
            size: size_of::<Sized>(),
            a: 0,
            b: false
        }
    );

    let mut tiny = [0xAAu8; size_of::<usize>()];
    // SAFETY: `tiny` has `size_of::<usize>()` bytes; passing smaller size leaves it untouched.
    unsafe {
        ffi::ghostty_sized_init(tiny.as_mut_ptr().cast(), tiny.len() - 1);
        ffi::ghostty_sized_init(ptr::null_mut(), 16);
    }
    assert_eq!(tiny, [0xAAu8; size_of::<usize>()]);
}

fn manifest_str() -> &'static str {
    // SAFETY: `ghostty_type_json` returns a static NUL-terminated UTF-8 JSON string.
    unsafe { CStr::from_ptr(ffi::ghostty_type_json()) }
        .to_str()
        .expect("manifest utf-8")
}

fn types_manifest_parses_and_is_versioned() {
    let json = manifest_str();
    assert!(json.starts_with('{') && json.ends_with('}'));
    assert!(json.contains("\"schema\":1"));
    assert!(json.contains("\"library_version\":\"1.1.0\""));
}

fn types_manifest_enums_arrays_unions() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyResult\":{\"kind\":\"enum\""));
    assert!(json.contains("\"GhosttyPointValue\":{\"kind\":\"union\""));
    assert!(json.contains("\"type\":\"array\""));
}

fn types_manifest_frozen_style_layout() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyStyle\":{\"kind\":\"struct\",\"size\":16,\"align\":2"));
    assert!(json.contains("\"GhosttyStyleColor\":{\"kind\":\"struct\",\"size\":4,\"align\":1"));
}

fn types_manifest_render_state_overscan() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyRenderStateColors\""));
    assert!(json.contains("\"GhosttyRenderStateDirty\""));
}

fn types_manifest_packed_cell_layout() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyCell\":{\"kind\":\"packed\",\"size\":8"));
    assert!(json.contains("\"GhosttyRow\":{\"kind\":\"alias\",\"size\":8"));
}

fn types_manifest_packed_cell_real_values() {
    let json = manifest_str();
    assert!(json.contains("\"content_tag\""));
    assert!(json.contains("\"style_id\""));
    assert!(json.contains("\"wide\""));
}

fn types_manifest_public_enum_names() {
    let json = manifest_str();
    assert!(json.contains("\"prefix\":\"GHOSTTY_\""));
    assert!(json.contains("\"SUCCESS\":0"));
    assert!(json.contains("\"UNSUPPORTED\":-8"));
    assert!(json.contains("\"GhosttyTerminalData\""));
}

fn types_manifest_named_references_resolve() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyAllocatorVtable\""));
    assert!(json.contains("\"GhosttyGridRef\""));
    assert!(json.contains("\"GhosttyTerminalMemoryUsage\""));
}

fn types_manifest_key_value_types() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyBuildInfo\""));
    assert!(json.contains("\"GhosttyFormatterOption\""));
    assert!(json.contains("\"GhosttyCellData\""));
}

fn types_manifest_callback_signatures() {
    let json = manifest_str();
    assert!(json.contains("\"GhosttyAllocatorAllocFn\":{\"kind\":\"callback\""));
    assert!(json.contains("\"GhosttyAllocatorFreeFn\":{\"kind\":\"callback\""));
}

// ---------------------------------------------------------------------------
// unicode.zig (8 tests)
// ---------------------------------------------------------------------------

fn unicode_codepoint_width_narrow() {
    // SAFETY: Pure FFI function taking scalar `u32`.
    let w = unsafe { ffi::ghostty_unicode_codepoint_width(u32::from(b'a')) };
    assert_eq!(w, 1);
}

fn unicode_codepoint_width_wide() {
    // SAFETY: Pure FFI function taking scalar `u32`.
    let w = unsafe { ffi::ghostty_unicode_codepoint_width(0x4E00) };
    assert_eq!(w, 2);
}

fn unicode_codepoint_width_zero() {
    // SAFETY: Pure FFI function taking scalar `u32`.
    let w = unsafe { ffi::ghostty_unicode_codepoint_width(0x0301) };
    assert_eq!(w, 0);
}

fn unicode_codepoint_width_out_of_range() {
    // SAFETY: Pure FFI function taking scalar `u32`.
    unsafe {
        assert_eq!(ffi::ghostty_unicode_codepoint_width(0x110000), 1);
        assert_eq!(ffi::ghostty_unicode_codepoint_width(u32::MAX), 1);
    }
}

fn unicode_grapheme_width_empty() {
    let mut width: u8 = 42;
    // SAFETY: NULL codepoint pointer with length 0 is documented valid.
    let len = unsafe { ffi::ghostty_unicode_grapheme_width(ptr::null(), 0, &mut width) };
    assert_eq!(len, 0);
    assert_eq!(width, 0);
}

fn unicode_grapheme_width_null_width() {
    let cps: [u32; 2] = [0x2764, 0xFE0F];
    // SAFETY: `cps` is valid for 2 codepoints; NULL `width` is documented valid.
    let len =
        unsafe { ffi::ghostty_unicode_grapheme_width(cps.as_ptr(), cps.len(), ptr::null_mut()) };
    assert_eq!(len, 2);
}

fn unicode_grapheme_width_out_of_range() {
    let mut width: u8 = 0;
    let invalid_first: [u32; 2] = [0x110000, 0x0301];
    // SAFETY: `invalid_first` is valid for 2 elements.
    let len1 = unsafe {
        ffi::ghostty_unicode_grapheme_width(invalid_first.as_ptr(), invalid_first.len(), &mut width)
    };
    assert_eq!(len1, 1);
    assert_eq!(width, 1);

    let invalid_second: [u32; 2] = [u32::from(b'a'), 0x110000];
    // SAFETY: `invalid_second` is valid for 2 elements.
    let len2 = unsafe {
        ffi::ghostty_unicode_grapheme_width(
            invalid_second.as_ptr(),
            invalid_second.len(),
            &mut width,
        )
    };
    assert_eq!(len2, 1);
    assert_eq!(width, 1);
}

fn unicode_grapheme_width_emoji_sequence() {
    let mut width: u8 = 0;
    let cps: [u32; 5] = [0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467];
    // SAFETY: `cps` is valid for 5 elements.
    let len = unsafe { ffi::ghostty_unicode_grapheme_width(cps.as_ptr(), cps.len(), &mut width) };
    assert_eq!(len, cps.len());
    assert_eq!(width, 2);
}

// ---------------------------------------------------------------------------
// main.zig (6 cross-family contract tests) + explicit non-goal check
// ---------------------------------------------------------------------------

fn main_unknown_keys_return_unsupported() {
    let unknown: c_int = c_int::MAX - 1;
    let mut out = [0u64; 32];
    let out_ptr: *mut c_void = out.as_mut_ptr().cast();
    let mut values: [*mut c_void; 1] = [out_ptr];
    let mut written: usize = 99;

    // SAFETY: Calling getters/setters with an unknown enum key checks key validation first.
    unsafe {
        assert_eq!(
            ffi::ghostty_build_info(GhosttyBuildInfo(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_cell_get(0, GhosttyCellData(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        let k_cell = [GhosttyCellData(unknown)];
        assert_eq!(
            ffi::ghostty_cell_get_multi(0, 1, k_cell.as_ptr(), values.as_mut_ptr(), &mut written),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(written, 0);

        assert_eq!(
            ffi::ghostty_row_get(0, GhosttyRowData(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        let k_row = [GhosttyRowData(unknown)];
        written = 99;
        assert_eq!(
            ffi::ghostty_row_get_multi(0, 1, k_row.as_ptr(), values.as_mut_ptr(), &mut written),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(written, 0);

        assert_eq!(
            ffi::ghostty_formatter_set(ptr::null_mut(), GhosttyFormatterOption(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_formatter_get(ptr::null_mut(), GhosttyFormatterOption(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_terminal_get(ptr::null_mut(), GhosttyTerminalData(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        let k_term = [GhosttyTerminalData(unknown)];
        written = 99;
        assert_eq!(
            ffi::ghostty_terminal_get_multi(
                ptr::null_mut(),
                1,
                k_term.as_ptr(),
                values.as_mut_ptr(),
                &mut written
            ),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(written, 0);
        assert_eq!(
            ffi::ghostty_terminal_set(ptr::null_mut(), GhosttyTerminalOption(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_osc_set(ptr::null_mut(), GhosttyOscOption(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                ptr::null_mut(),
                GhosttyKeyEncoderOption(unknown),
                out_ptr
            ),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_mouse_encoder_set(
                ptr::null_mut(),
                GhosttyMouseEncoderOption(unknown),
                out_ptr
            ),
            GHOSTTY_UNSUPPORTED
        );
        assert_eq!(
            ffi::ghostty_sys_set(GhosttySysOption(unknown), out_ptr),
            GHOSTTY_UNSUPPORTED
        );
    }
}

fn main_invalid_keys_return_invalid_value() {
    let mut out = [0u64; 32];
    let out_ptr: *mut c_void = out.as_mut_ptr().cast();
    let mut term: GhosttyTerminal = ptr::null_mut();
    // SAFETY: Creating a valid live terminal handle and passing INVALID option/data keys.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut term, 10, 3),
            GHOSTTY_SUCCESS
        );
        let rc_set = ffi::ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_INVALID, out_ptr);
        let rc_sys = ffi::ghostty_sys_set(GHOSTTY_SYS_OPT_INVALID, out_ptr);
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc_set, GHOSTTY_INVALID_VALUE);
        assert_eq!(rc_sys, GHOSTTY_INVALID_VALUE);
    }
}

fn main_out_of_range_enum_values_return_invalid_value() {
    let bad: c_int = c_int::MAX - 1;
    let mut term: GhosttyTerminal = ptr::null_mut();
    let mut buf = [0u8; 64];
    let mut written: usize = 0;
    // SAFETY: Valid buffers and live terminal handle.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut term, 10, 3),
            GHOSTTY_SUCCESS
        );
        let mut gref = core::mem::zeroed::<GhosttyGridRef>();
        let pt = core::mem::zeroed::<GhosttyPoint>();
        assert_eq!(
            ffi::ghostty_terminal_grid_ref(term, pt, &mut gref),
            GHOSTTY_SUCCESS
        );
        let mut coord = GhosttyPointCoordinate { x: 0, y: 0 };
        let rc_pt = ffi::ghostty_terminal_point_from_grid_ref(
            term,
            &gref,
            GhosttyPointTag(bad),
            &mut coord,
        );
        ffi::ghostty_terminal_free(term);
        assert_eq!(rc_pt, GHOSTTY_INVALID_VALUE);

        let sz = GhosttySizeReportSize {
            rows: 1,
            columns: 1,
            cell_width: 1,
            cell_height: 1,
        };
        assert_eq!(
            ffi::ghostty_size_report_encode(
                GhosttySizeReportStyle(bad),
                &sz,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_color_scheme_report_encode(
                GhosttyColorScheme(bad),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_focus_encode(
                GhosttyFocusEvent(bad),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written
            ),
            GHOSTTY_INVALID_VALUE
        );
    }
}

fn main_null_output_pointers_return_invalid_value() {
    let mut term: GhosttyTerminal = ptr::null_mut();
    let mut buf = [0u8; 64];
    let mut len: usize = 0;
    let mut ptr_out: *mut u8 = ptr::null_mut();
    // SAFETY: Explicitly testing documented NULL pointer rejection across families.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut term, 10, 3),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_build_info(GHOSTTY_BUILD_INFO_SIMD, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), ptr::null_mut(), 10, 3),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_cell_get(0, GHOSTTY_CELL_DATA_CODEPOINT, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_row_get(0, GHOSTTY_ROW_DATA_WRAP, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_grid_ref_cell(ptr::null(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_grid_ref_row(ptr::null(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_grid_ref_style(ptr::null(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_grid_ref_graphemes(ptr::null(), ptr::null_mut(), 0, &mut len),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_grid_ref_hyperlink_uri(ptr::null(), ptr::null_mut(), 0, &mut len),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_terminal_point_from_grid_ref(
                term,
                ptr::null(),
                GHOSTTY_POINT_TAG_ACTIVE,
                ptr::null_mut()
            ),
            GHOSTTY_INVALID_VALUE
        );

        ffi::ghostty_style_default(ptr::null_mut());
        assert!(!ffi::ghostty_style_is_default(ptr::null()));
        ffi::ghostty_terminal_vt_write(term, ptr::null(), 4);

        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), ptr::null_mut(), term),
            GHOSTTY_INVALID_VALUE
        );
        let mut f: GhosttyFormatter = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_formatter_terminal_new(ptr::null(), &mut f, term),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_formatter_format_alloc(f, ptr::null(), ptr::null_mut(), &mut len),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_format_alloc(f, ptr::null(), &mut ptr_out, ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_formatter_format_buf(f, buf.as_mut_ptr(), buf.len(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        ffi::ghostty_formatter_free(f);

        assert_eq!(
            ffi::ghostty_osc_new(ptr::null(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        assert_eq!(
            ffi::ghostty_sgr_new(ptr::null(), ptr::null_mut()),
            GHOSTTY_INVALID_VALUE
        );
        ffi::ghostty_terminal_free(term);
    }
}

fn main_compiled_out_kitty_graphics_returns_unsupported() {
    let mut term: GhosttyTerminal = ptr::null_mut();
    // SAFETY: Verifies v1 non-goal kitty_graphics feature returns GHOSTTY_UNSUPPORTED.
    unsafe {
        assert_eq!(
            ffi::ghostty_terminal_new(ptr::null(), &mut term, 10, 3),
            GHOSTTY_SUCCESS
        );
        let mut it: GhosttyKittyGraphicsPlacementIterator = ptr::without_provenance_mut(0x1000);
        assert_eq!(
            ffi::ghostty_kitty_graphics_placement_iterator_new(ptr::null(), &mut it),
            GHOSTTY_UNSUPPORTED
        );
        let mut graphics: GhosttyKittyGraphics = ptr::null_mut();
        assert_eq!(
            ffi::ghostty_terminal_get(
                term,
                GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                (&mut graphics as *mut GhosttyKittyGraphics).cast()
            ),
            GHOSTTY_UNSUPPORTED
        );
        ffi::ghostty_terminal_free(term);
    }
}

fn main_null_value_resets_encoder_options() {
    let mut enc: GhosttyKeyEncoder = ptr::null_mut();
    // SAFETY: Verifies encoder creation and NULL reset contract.
    unsafe {
        assert_eq!(
            ffi::ghostty_key_encoder_new(ptr::null(), &mut enc),
            GHOSTTY_SUCCESS
        );
        let yes = true;
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc,
                GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION,
                (&yes as *const bool).cast()
            ),
            GHOSTTY_SUCCESS
        );
        assert_eq!(
            ffi::ghostty_key_encoder_set(
                enc,
                GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION,
                ptr::null()
            ),
            GHOSTTY_SUCCESS
        );
        ffi::ghostty_key_encoder_free(enc);
    }
}

pub fn cases() -> Vec<Case> {
    vec![
        // allocator.zig (6)
        Case {
            id: "c_abi::allocator::alloc_returns_non_null",
            run: alloc_returns_non_null,
        },
        Case {
            id: "c_abi::allocator::alloc_with_null_allocator",
            run: alloc_with_null_allocator,
        },
        Case {
            id: "c_abi::allocator::alloc_zero_length",
            run: alloc_zero_length,
        },
        Case {
            id: "c_abi::allocator::free_null_pointer",
            run: free_null_pointer,
        },
        Case {
            id: "c_abi::allocator::free_allocated_memory",
            run: free_allocated_memory,
        },
        Case {
            id: "c_abi::allocator::free_with_null_allocator",
            run: free_with_null_allocator,
        },
        // build_info.zig (13)
        Case {
            id: "c_abi::build_info::get_simd",
            run: build_info_get_simd,
        },
        Case {
            id: "c_abi::build_info::get_kitty_graphics",
            run: build_info_get_kitty_graphics,
        },
        Case {
            id: "c_abi::build_info::get_feature_keys",
            run: build_info_get_feature_keys,
        },
        Case {
            id: "c_abi::build_info::get_tmux_control_mode",
            run: build_info_get_tmux_control_mode,
        },
        Case {
            id: "c_abi::build_info::get_optimize",
            run: build_info_get_optimize,
        },
        Case {
            id: "c_abi::build_info::get_version_string",
            run: build_info_get_version_string,
        },
        Case {
            id: "c_abi::build_info::get_version_major",
            run: build_info_get_version_major,
        },
        Case {
            id: "c_abi::build_info::get_version_minor",
            run: build_info_get_version_minor,
        },
        Case {
            id: "c_abi::build_info::get_version_patch",
            run: build_info_get_version_patch,
        },
        Case {
            id: "c_abi::build_info::get_version_pre",
            run: build_info_get_version_pre,
        },
        Case {
            id: "c_abi::build_info::get_version_build",
            run: build_info_get_version_build,
        },
        Case {
            id: "c_abi::build_info::version",
            run: build_info_version,
        },
        Case {
            id: "c_abi::build_info::get_invalid",
            run: build_info_get_invalid,
        },
        // cell.zig (8)
        Case {
            id: "c_abi::cell::get_codepoint",
            run: cell_get_codepoint,
        },
        Case {
            id: "c_abi::cell::get_has_text",
            run: cell_get_has_text,
        },
        Case {
            id: "c_abi::cell::get_empty_cell",
            run: cell_get_empty_cell,
        },
        Case {
            id: "c_abi::cell::get_wide",
            run: cell_get_wide,
        },
        Case {
            id: "c_abi::cell::get_multi_success",
            run: cell_get_multi_success,
        },
        Case {
            id: "c_abi::cell::get_multi_error_sets_out_written",
            run: cell_get_multi_error_sets_out_written,
        },
        Case {
            id: "c_abi::cell::get_multi_null_keys",
            run: cell_get_multi_null_keys,
        },
        Case {
            id: "c_abi::cell::get_multi_null_values",
            run: cell_get_multi_null_values,
        },
        // row.zig (6)
        Case {
            id: "c_abi::row::get_wrap",
            run: row_get_wrap,
        },
        Case {
            id: "c_abi::row::get_semantic_prompt",
            run: row_get_semantic_prompt,
        },
        Case {
            id: "c_abi::row::get_dirty",
            run: row_get_dirty,
        },
        Case {
            id: "c_abi::row::get_multi_success",
            run: row_get_multi_success,
        },
        Case {
            id: "c_abi::row::get_multi_error_sets_out_written",
            run: row_get_multi_error_sets_out_written,
        },
        Case {
            id: "c_abi::row::get_multi_null_keys",
            run: row_get_multi_null_keys,
        },
        // style.zig (3)
        Case {
            id: "c_abi::style::default_style",
            run: style_default_style,
        },
        Case {
            id: "c_abi::style::frozen_byte_layout",
            run: style_frozen_byte_layout,
        },
        Case {
            id: "c_abi::style::is_default_ignores_reserved_bits",
            run: style_is_default_ignores_reserved_bits,
        },
        // types.zig (11)
        Case {
            id: "c_abi::types::sized_init",
            run: types_sized_init,
        },
        Case {
            id: "c_abi::types::manifest_parses_and_is_versioned",
            run: types_manifest_parses_and_is_versioned,
        },
        Case {
            id: "c_abi::types::manifest_enums_arrays_unions",
            run: types_manifest_enums_arrays_unions,
        },
        Case {
            id: "c_abi::types::manifest_frozen_style_layout",
            run: types_manifest_frozen_style_layout,
        },
        Case {
            id: "c_abi::types::manifest_render_state_overscan",
            run: types_manifest_render_state_overscan,
        },
        Case {
            id: "c_abi::types::manifest_packed_cell_layout",
            run: types_manifest_packed_cell_layout,
        },
        Case {
            id: "c_abi::types::manifest_packed_cell_real_values",
            run: types_manifest_packed_cell_real_values,
        },
        Case {
            id: "c_abi::types::manifest_public_enum_names",
            run: types_manifest_public_enum_names,
        },
        Case {
            id: "c_abi::types::manifest_named_references_resolve",
            run: types_manifest_named_references_resolve,
        },
        Case {
            id: "c_abi::types::manifest_key_value_types",
            run: types_manifest_key_value_types,
        },
        Case {
            id: "c_abi::types::manifest_callback_signatures",
            run: types_manifest_callback_signatures,
        },
        // unicode.zig (8)
        Case {
            id: "c_abi::unicode::codepoint_width_narrow",
            run: unicode_codepoint_width_narrow,
        },
        Case {
            id: "c_abi::unicode::codepoint_width_wide",
            run: unicode_codepoint_width_wide,
        },
        Case {
            id: "c_abi::unicode::codepoint_width_zero",
            run: unicode_codepoint_width_zero,
        },
        Case {
            id: "c_abi::unicode::codepoint_width_out_of_range",
            run: unicode_codepoint_width_out_of_range,
        },
        Case {
            id: "c_abi::unicode::grapheme_width_empty",
            run: unicode_grapheme_width_empty,
        },
        Case {
            id: "c_abi::unicode::grapheme_width_null_width",
            run: unicode_grapheme_width_null_width,
        },
        Case {
            id: "c_abi::unicode::grapheme_width_out_of_range",
            run: unicode_grapheme_width_out_of_range,
        },
        Case {
            id: "c_abi::unicode::grapheme_width_emoji_sequence",
            run: unicode_grapheme_width_emoji_sequence,
        },
        // main.zig (6)
        Case {
            id: "c_abi::main::unknown_keys_return_unsupported",
            run: main_unknown_keys_return_unsupported,
        },
        Case {
            id: "c_abi::main::invalid_keys_return_invalid_value",
            run: main_invalid_keys_return_invalid_value,
        },
        Case {
            id: "c_abi::main::out_of_range_enum_values_return_invalid_value",
            run: main_out_of_range_enum_values_return_invalid_value,
        },
        Case {
            id: "c_abi::main::null_output_pointers_return_invalid_value",
            run: main_null_output_pointers_return_invalid_value,
        },
        Case {
            id: "c_abi::main::compiled_out_kitty_graphics_returns_unsupported",
            run: main_compiled_out_kitty_graphics_returns_unsupported,
        },
        Case {
            id: "c_abi::main::null_value_resets_encoder_options",
            run: main_null_value_resets_encoder_options,
        },
    ]
}
