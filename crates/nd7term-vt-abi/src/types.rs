//! C ABI types for `libghostty-vt` 1.1.0.
//!
//! Translated from Ghostty's `include/ghostty/vt/*.h` and
//! `src/terminal/c/abi/aarch64-macos.json` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

#![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

use core::ffi::c_void;

// ---- Type aliases ----
pub type GhosttyColorPaletteIndex = u8;
pub type GhosttyFormatterExtras = u32;
pub type GhosttyKittyKeyFlags = u8;
pub type GhosttyMode = u16;
pub type GhosttyMods = u16;
pub type GhosttyRow = u64;
pub type GhosttyStyleId = u16;

// ---- Packed integer types ----
pub type GhosttyCell = u64;
pub type GhosttyStyleFlags = u16;

// ---- Opaque handles ----
#[repr(C)]
pub struct GhosttyFormatterImpl {
    _private: [u8; 0],
}
pub type GhosttyFormatter = *mut GhosttyFormatterImpl;
#[repr(C)]
pub struct GhosttyKeyEncoderImpl {
    _private: [u8; 0],
}
pub type GhosttyKeyEncoder = *mut GhosttyKeyEncoderImpl;
#[repr(C)]
pub struct GhosttyKeyEventImpl {
    _private: [u8; 0],
}
pub type GhosttyKeyEvent = *mut GhosttyKeyEventImpl;
#[repr(C)]
pub struct GhosttyKittyGraphicsImpl {
    _private: [u8; 0],
}
pub type GhosttyKittyGraphics = *mut GhosttyKittyGraphicsImpl;
#[repr(C)]
pub struct GhosttyKittyGraphicsImageImpl {
    _private: [u8; 0],
}
pub type GhosttyKittyGraphicsImage = *const GhosttyKittyGraphicsImageImpl;
#[repr(C)]
pub struct GhosttyKittyGraphicsPlacementIteratorImpl {
    _private: [u8; 0],
}
pub type GhosttyKittyGraphicsPlacementIterator = *mut GhosttyKittyGraphicsPlacementIteratorImpl;
#[repr(C)]
pub struct GhosttyMouseEncoderImpl {
    _private: [u8; 0],
}
pub type GhosttyMouseEncoder = *mut GhosttyMouseEncoderImpl;
#[repr(C)]
pub struct GhosttyMouseEventImpl {
    _private: [u8; 0],
}
pub type GhosttyMouseEvent = *mut GhosttyMouseEventImpl;
#[repr(C)]
pub struct GhosttyOscCommandImpl {
    _private: [u8; 0],
}
pub type GhosttyOscCommand = *mut GhosttyOscCommandImpl;
#[repr(C)]
pub struct GhosttyOscParserImpl {
    _private: [u8; 0],
}
pub type GhosttyOscParser = *mut GhosttyOscParserImpl;
#[repr(C)]
pub struct GhosttyRenderStateImpl {
    _private: [u8; 0],
}
pub type GhosttyRenderState = *mut GhosttyRenderStateImpl;
#[repr(C)]
pub struct GhosttyRenderStateImageIteratorImpl {
    _private: [u8; 0],
}
pub type GhosttyRenderStateImageIterator = *mut GhosttyRenderStateImageIteratorImpl;
#[repr(C)]
pub struct GhosttyRenderStateRowCellsImpl {
    _private: [u8; 0],
}
pub type GhosttyRenderStateRowCells = *mut GhosttyRenderStateRowCellsImpl;
#[repr(C)]
pub struct GhosttyRenderStateRowIteratorImpl {
    _private: [u8; 0],
}
pub type GhosttyRenderStateRowIterator = *mut GhosttyRenderStateRowIteratorImpl;
#[repr(C)]
pub struct GhosttySearchImpl {
    _private: [u8; 0],
}
pub type GhosttySearch = *mut GhosttySearchImpl;
#[repr(C)]
pub struct GhosttySelectionGestureImpl {
    _private: [u8; 0],
}
pub type GhosttySelectionGesture = *mut GhosttySelectionGestureImpl;
#[repr(C)]
pub struct GhosttySelectionGestureEventImpl {
    _private: [u8; 0],
}
pub type GhosttySelectionGestureEvent = *mut GhosttySelectionGestureEventImpl;
#[repr(C)]
pub struct GhosttySgrParserImpl {
    _private: [u8; 0],
}
pub type GhosttySgrParser = *mut GhosttySgrParserImpl;
#[repr(C)]
pub struct GhosttySnapshotDecoderImpl {
    _private: [u8; 0],
}
pub type GhosttySnapshotDecoder = *mut GhosttySnapshotDecoderImpl;
#[repr(C)]
pub struct GhosttyTerminalImpl {
    _private: [u8; 0],
}
pub type GhosttyTerminal = *mut GhosttyTerminalImpl;
#[repr(C)]
pub struct GhosttyTrackedGridRefImpl {
    _private: [u8; 0],
}
pub type GhosttyTrackedGridRef = *mut GhosttyTrackedGridRefImpl;

// ---- Enums (4-byte signed c_int, FFI-safe newtypes) ----
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyBuildInfo(pub i32);
pub const GHOSTTY_BUILD_INFO_INVALID: GhosttyBuildInfo = GhosttyBuildInfo(0);
pub const GHOSTTY_BUILD_INFO_SIMD: GhosttyBuildInfo = GhosttyBuildInfo(1);
pub const GHOSTTY_BUILD_INFO_KITTY_GRAPHICS: GhosttyBuildInfo = GhosttyBuildInfo(2);
pub const GHOSTTY_BUILD_INFO_TMUX_CONTROL_MODE: GhosttyBuildInfo = GhosttyBuildInfo(3);
pub const GHOSTTY_BUILD_INFO_OPTIMIZE: GhosttyBuildInfo = GhosttyBuildInfo(4);
pub const GHOSTTY_BUILD_INFO_VERSION_STRING: GhosttyBuildInfo = GhosttyBuildInfo(5);
pub const GHOSTTY_BUILD_INFO_VERSION_MAJOR: GhosttyBuildInfo = GhosttyBuildInfo(6);
pub const GHOSTTY_BUILD_INFO_VERSION_MINOR: GhosttyBuildInfo = GhosttyBuildInfo(7);
pub const GHOSTTY_BUILD_INFO_VERSION_PATCH: GhosttyBuildInfo = GhosttyBuildInfo(8);
pub const GHOSTTY_BUILD_INFO_VERSION_PRE: GhosttyBuildInfo = GhosttyBuildInfo(9);
pub const GHOSTTY_BUILD_INFO_VERSION_BUILD: GhosttyBuildInfo = GhosttyBuildInfo(10);
pub const GHOSTTY_BUILD_INFO_FEATURE_SNAPSHOT: GhosttyBuildInfo = GhosttyBuildInfo(11);
pub const GHOSTTY_BUILD_INFO_FEATURE_FORMATTER: GhosttyBuildInfo = GhosttyBuildInfo(12);
pub const GHOSTTY_BUILD_INFO_FEATURE_SELECTION: GhosttyBuildInfo = GhosttyBuildInfo(13);
pub const GHOSTTY_BUILD_INFO_FEATURE_SEARCH: GhosttyBuildInfo = GhosttyBuildInfo(14);
pub const GHOSTTY_BUILD_INFO_FEATURE_RENDER_STATE: GhosttyBuildInfo = GhosttyBuildInfo(15);
pub const GHOSTTY_BUILD_INFO_FEATURE_INPUT_ENCODE: GhosttyBuildInfo = GhosttyBuildInfo(16);
pub const GHOSTTY_BUILD_INFO_FEATURE_COLOR: GhosttyBuildInfo = GhosttyBuildInfo(17);
pub const GHOSTTY_BUILD_INFO_FEATURE_GRID_INTROSPECTION: GhosttyBuildInfo = GhosttyBuildInfo(18);
pub const GHOSTTY_BUILD_INFO_FEATURE_GLYPH_PROTOCOL: GhosttyBuildInfo = GhosttyBuildInfo(19);
pub const GHOSTTY_BUILD_INFO_MAX_VALUE: GhosttyBuildInfo = GhosttyBuildInfo(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyCellContentTag(pub i32);
pub const GHOSTTY_CELL_CONTENT_CODEPOINT: GhosttyCellContentTag = GhosttyCellContentTag(0);
pub const GHOSTTY_CELL_CONTENT_CODEPOINT_GRAPHEME: GhosttyCellContentTag = GhosttyCellContentTag(1);
pub const GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE: GhosttyCellContentTag = GhosttyCellContentTag(2);
pub const GHOSTTY_CELL_CONTENT_BG_COLOR_RGB: GhosttyCellContentTag = GhosttyCellContentTag(3);
pub const GHOSTTY_CELL_CONTENT_TAG_MAX_VALUE: GhosttyCellContentTag =
    GhosttyCellContentTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyCellData(pub i32);
pub const GHOSTTY_CELL_DATA_INVALID: GhosttyCellData = GhosttyCellData(0);
pub const GHOSTTY_CELL_DATA_CODEPOINT: GhosttyCellData = GhosttyCellData(1);
pub const GHOSTTY_CELL_DATA_CONTENT_TAG: GhosttyCellData = GhosttyCellData(2);
pub const GHOSTTY_CELL_DATA_WIDE: GhosttyCellData = GhosttyCellData(3);
pub const GHOSTTY_CELL_DATA_HAS_TEXT: GhosttyCellData = GhosttyCellData(4);
pub const GHOSTTY_CELL_DATA_HAS_STYLING: GhosttyCellData = GhosttyCellData(5);
pub const GHOSTTY_CELL_DATA_STYLE_ID: GhosttyCellData = GhosttyCellData(6);
pub const GHOSTTY_CELL_DATA_HAS_HYPERLINK: GhosttyCellData = GhosttyCellData(7);
pub const GHOSTTY_CELL_DATA_PROTECTED: GhosttyCellData = GhosttyCellData(8);
pub const GHOSTTY_CELL_DATA_SEMANTIC_CONTENT: GhosttyCellData = GhosttyCellData(9);
pub const GHOSTTY_CELL_DATA_COLOR_PALETTE: GhosttyCellData = GhosttyCellData(10);
pub const GHOSTTY_CELL_DATA_COLOR_RGB: GhosttyCellData = GhosttyCellData(11);
pub const GHOSTTY_CELL_DATA_MAX_VALUE: GhosttyCellData = GhosttyCellData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyCellSemanticContent(pub i32);
pub const GHOSTTY_CELL_SEMANTIC_OUTPUT: GhosttyCellSemanticContent = GhosttyCellSemanticContent(0);
pub const GHOSTTY_CELL_SEMANTIC_INPUT: GhosttyCellSemanticContent = GhosttyCellSemanticContent(1);
pub const GHOSTTY_CELL_SEMANTIC_PROMPT: GhosttyCellSemanticContent = GhosttyCellSemanticContent(2);
pub const GHOSTTY_CELL_SEMANTIC_MAX_VALUE: GhosttyCellSemanticContent =
    GhosttyCellSemanticContent(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyCellWide(pub i32);
pub const GHOSTTY_CELL_WIDE_NARROW: GhosttyCellWide = GhosttyCellWide(0);
pub const GHOSTTY_CELL_WIDE_WIDE: GhosttyCellWide = GhosttyCellWide(1);
pub const GHOSTTY_CELL_WIDE_SPACER_TAIL: GhosttyCellWide = GhosttyCellWide(2);
pub const GHOSTTY_CELL_WIDE_SPACER_HEAD: GhosttyCellWide = GhosttyCellWide(3);
pub const GHOSTTY_CELL_WIDE_MAX_VALUE: GhosttyCellWide = GhosttyCellWide(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyClipboardLocation(pub i32);
pub const GHOSTTY_CLIPBOARD_LOCATION_STANDARD: GhosttyClipboardLocation =
    GhosttyClipboardLocation(0);
pub const GHOSTTY_CLIPBOARD_LOCATION_SELECTION: GhosttyClipboardLocation =
    GhosttyClipboardLocation(1);
pub const GHOSTTY_CLIPBOARD_LOCATION_PRIMARY: GhosttyClipboardLocation =
    GhosttyClipboardLocation(2);
pub const GHOSTTY_CLIPBOARD_LOCATION_MAX_VALUE: GhosttyClipboardLocation =
    GhosttyClipboardLocation(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyClipboardReadResult(pub i32);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_SUCCESS: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(0);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_DENIED: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(1);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_UNSUPPORTED: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(2);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_BUSY: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(3);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_IO_ERROR: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(4);
pub const GHOSTTY_CLIPBOARD_READ_RESULT_MAX_VALUE: GhosttyClipboardReadResult =
    GhosttyClipboardReadResult(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyClipboardWriteResult(pub i32);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_SUCCESS: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(0);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_DENIED: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(1);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_UNSUPPORTED: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(2);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_BUSY: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(3);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_INVALID_DATA: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(4);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_IO_ERROR: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(5);
pub const GHOSTTY_CLIPBOARD_WRITE_RESULT_MAX_VALUE: GhosttyClipboardWriteResult =
    GhosttyClipboardWriteResult(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyColorScheme(pub i32);
pub const GHOSTTY_COLOR_SCHEME_LIGHT: GhosttyColorScheme = GhosttyColorScheme(0);
pub const GHOSTTY_COLOR_SCHEME_DARK: GhosttyColorScheme = GhosttyColorScheme(1);
pub const GHOSTTY_COLOR_SCHEME_MAX_VALUE: GhosttyColorScheme = GhosttyColorScheme(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyCursorStyle(pub i32);
pub const GHOSTTY_CURSOR_STYLE_BAR: GhosttyCursorStyle = GhosttyCursorStyle(0);
pub const GHOSTTY_CURSOR_STYLE_BLOCK: GhosttyCursorStyle = GhosttyCursorStyle(1);
pub const GHOSTTY_CURSOR_STYLE_UNDERLINE: GhosttyCursorStyle = GhosttyCursorStyle(2);
pub const GHOSTTY_CURSOR_STYLE_BLOCK_HOLLOW: GhosttyCursorStyle = GhosttyCursorStyle(3);
pub const GHOSTTY_CURSOR_STYLE_MAX_VALUE: GhosttyCursorStyle = GhosttyCursorStyle(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyFocusEvent(pub i32);
pub const GHOSTTY_FOCUS_GAINED: GhosttyFocusEvent = GhosttyFocusEvent(0);
pub const GHOSTTY_FOCUS_LOST: GhosttyFocusEvent = GhosttyFocusEvent(1);
pub const GHOSTTY_FOCUS_MAX_VALUE: GhosttyFocusEvent = GhosttyFocusEvent(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyFormatterFormat(pub i32);
pub const GHOSTTY_FORMATTER_FORMAT_PLAIN: GhosttyFormatterFormat = GhosttyFormatterFormat(0);
pub const GHOSTTY_FORMATTER_FORMAT_VT: GhosttyFormatterFormat = GhosttyFormatterFormat(1);
pub const GHOSTTY_FORMATTER_FORMAT_HTML: GhosttyFormatterFormat = GhosttyFormatterFormat(2);
pub const GHOSTTY_FORMATTER_FORMAT_MAX_VALUE: GhosttyFormatterFormat =
    GhosttyFormatterFormat(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyFormatterOption(pub i32);
pub const GHOSTTY_FORMATTER_OPT_INVALID: GhosttyFormatterOption = GhosttyFormatterOption(0);
pub const GHOSTTY_FORMATTER_OPT_EMIT: GhosttyFormatterOption = GhosttyFormatterOption(1);
pub const GHOSTTY_FORMATTER_OPT_UNWRAP: GhosttyFormatterOption = GhosttyFormatterOption(2);
pub const GHOSTTY_FORMATTER_OPT_TRIM: GhosttyFormatterOption = GhosttyFormatterOption(3);
pub const GHOSTTY_FORMATTER_OPT_SELECTION: GhosttyFormatterOption = GhosttyFormatterOption(4);
pub const GHOSTTY_FORMATTER_OPT_EXTRAS: GhosttyFormatterOption = GhosttyFormatterOption(5);
pub const GHOSTTY_FORMATTER_OPT_MAX_VALUE: GhosttyFormatterOption =
    GhosttyFormatterOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyImageLayer(pub i32);
pub const GHOSTTY_IMAGE_LAYER_BELOW_BACKGROUND: GhosttyImageLayer = GhosttyImageLayer(0);
pub const GHOSTTY_IMAGE_LAYER_BELOW_TEXT: GhosttyImageLayer = GhosttyImageLayer(1);
pub const GHOSTTY_IMAGE_LAYER_ABOVE_TEXT: GhosttyImageLayer = GhosttyImageLayer(2);
pub const GHOSTTY_IMAGE_LAYER_MAX_VALUE: GhosttyImageLayer = GhosttyImageLayer(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyImageProtocol(pub i32);
pub const GHOSTTY_IMAGE_PROTOCOL_KITTY: GhosttyImageProtocol = GhosttyImageProtocol(0);
pub const GHOSTTY_IMAGE_PROTOCOL_MAX_VALUE: GhosttyImageProtocol = GhosttyImageProtocol(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKey(pub i32);
pub const GHOSTTY_KEY_UNIDENTIFIED: GhosttyKey = GhosttyKey(0);
pub const GHOSTTY_KEY_BACKQUOTE: GhosttyKey = GhosttyKey(1);
pub const GHOSTTY_KEY_BACKSLASH: GhosttyKey = GhosttyKey(2);
pub const GHOSTTY_KEY_BRACKET_LEFT: GhosttyKey = GhosttyKey(3);
pub const GHOSTTY_KEY_BRACKET_RIGHT: GhosttyKey = GhosttyKey(4);
pub const GHOSTTY_KEY_COMMA: GhosttyKey = GhosttyKey(5);
pub const GHOSTTY_KEY_DIGIT_0: GhosttyKey = GhosttyKey(6);
pub const GHOSTTY_KEY_DIGIT_1: GhosttyKey = GhosttyKey(7);
pub const GHOSTTY_KEY_DIGIT_2: GhosttyKey = GhosttyKey(8);
pub const GHOSTTY_KEY_DIGIT_3: GhosttyKey = GhosttyKey(9);
pub const GHOSTTY_KEY_DIGIT_4: GhosttyKey = GhosttyKey(10);
pub const GHOSTTY_KEY_DIGIT_5: GhosttyKey = GhosttyKey(11);
pub const GHOSTTY_KEY_DIGIT_6: GhosttyKey = GhosttyKey(12);
pub const GHOSTTY_KEY_DIGIT_7: GhosttyKey = GhosttyKey(13);
pub const GHOSTTY_KEY_DIGIT_8: GhosttyKey = GhosttyKey(14);
pub const GHOSTTY_KEY_DIGIT_9: GhosttyKey = GhosttyKey(15);
pub const GHOSTTY_KEY_EQUAL: GhosttyKey = GhosttyKey(16);
pub const GHOSTTY_KEY_INTL_BACKSLASH: GhosttyKey = GhosttyKey(17);
pub const GHOSTTY_KEY_INTL_RO: GhosttyKey = GhosttyKey(18);
pub const GHOSTTY_KEY_INTL_YEN: GhosttyKey = GhosttyKey(19);
pub const GHOSTTY_KEY_A: GhosttyKey = GhosttyKey(20);
pub const GHOSTTY_KEY_B: GhosttyKey = GhosttyKey(21);
pub const GHOSTTY_KEY_C: GhosttyKey = GhosttyKey(22);
pub const GHOSTTY_KEY_D: GhosttyKey = GhosttyKey(23);
pub const GHOSTTY_KEY_E: GhosttyKey = GhosttyKey(24);
pub const GHOSTTY_KEY_F: GhosttyKey = GhosttyKey(25);
pub const GHOSTTY_KEY_G: GhosttyKey = GhosttyKey(26);
pub const GHOSTTY_KEY_H: GhosttyKey = GhosttyKey(27);
pub const GHOSTTY_KEY_I: GhosttyKey = GhosttyKey(28);
pub const GHOSTTY_KEY_J: GhosttyKey = GhosttyKey(29);
pub const GHOSTTY_KEY_K: GhosttyKey = GhosttyKey(30);
pub const GHOSTTY_KEY_L: GhosttyKey = GhosttyKey(31);
pub const GHOSTTY_KEY_M: GhosttyKey = GhosttyKey(32);
pub const GHOSTTY_KEY_N: GhosttyKey = GhosttyKey(33);
pub const GHOSTTY_KEY_O: GhosttyKey = GhosttyKey(34);
pub const GHOSTTY_KEY_P: GhosttyKey = GhosttyKey(35);
pub const GHOSTTY_KEY_Q: GhosttyKey = GhosttyKey(36);
pub const GHOSTTY_KEY_R: GhosttyKey = GhosttyKey(37);
pub const GHOSTTY_KEY_S: GhosttyKey = GhosttyKey(38);
pub const GHOSTTY_KEY_T: GhosttyKey = GhosttyKey(39);
pub const GHOSTTY_KEY_U: GhosttyKey = GhosttyKey(40);
pub const GHOSTTY_KEY_V: GhosttyKey = GhosttyKey(41);
pub const GHOSTTY_KEY_W: GhosttyKey = GhosttyKey(42);
pub const GHOSTTY_KEY_X: GhosttyKey = GhosttyKey(43);
pub const GHOSTTY_KEY_Y: GhosttyKey = GhosttyKey(44);
pub const GHOSTTY_KEY_Z: GhosttyKey = GhosttyKey(45);
pub const GHOSTTY_KEY_MINUS: GhosttyKey = GhosttyKey(46);
pub const GHOSTTY_KEY_PERIOD: GhosttyKey = GhosttyKey(47);
pub const GHOSTTY_KEY_QUOTE: GhosttyKey = GhosttyKey(48);
pub const GHOSTTY_KEY_SEMICOLON: GhosttyKey = GhosttyKey(49);
pub const GHOSTTY_KEY_SLASH: GhosttyKey = GhosttyKey(50);
pub const GHOSTTY_KEY_ALT_LEFT: GhosttyKey = GhosttyKey(51);
pub const GHOSTTY_KEY_ALT_RIGHT: GhosttyKey = GhosttyKey(52);
pub const GHOSTTY_KEY_BACKSPACE: GhosttyKey = GhosttyKey(53);
pub const GHOSTTY_KEY_CAPS_LOCK: GhosttyKey = GhosttyKey(54);
pub const GHOSTTY_KEY_CONTEXT_MENU: GhosttyKey = GhosttyKey(55);
pub const GHOSTTY_KEY_CONTROL_LEFT: GhosttyKey = GhosttyKey(56);
pub const GHOSTTY_KEY_CONTROL_RIGHT: GhosttyKey = GhosttyKey(57);
pub const GHOSTTY_KEY_ENTER: GhosttyKey = GhosttyKey(58);
pub const GHOSTTY_KEY_META_LEFT: GhosttyKey = GhosttyKey(59);
pub const GHOSTTY_KEY_META_RIGHT: GhosttyKey = GhosttyKey(60);
pub const GHOSTTY_KEY_SHIFT_LEFT: GhosttyKey = GhosttyKey(61);
pub const GHOSTTY_KEY_SHIFT_RIGHT: GhosttyKey = GhosttyKey(62);
pub const GHOSTTY_KEY_SPACE: GhosttyKey = GhosttyKey(63);
pub const GHOSTTY_KEY_TAB: GhosttyKey = GhosttyKey(64);
pub const GHOSTTY_KEY_CONVERT: GhosttyKey = GhosttyKey(65);
pub const GHOSTTY_KEY_KANA_MODE: GhosttyKey = GhosttyKey(66);
pub const GHOSTTY_KEY_NON_CONVERT: GhosttyKey = GhosttyKey(67);
pub const GHOSTTY_KEY_DELETE: GhosttyKey = GhosttyKey(68);
pub const GHOSTTY_KEY_END: GhosttyKey = GhosttyKey(69);
pub const GHOSTTY_KEY_HELP: GhosttyKey = GhosttyKey(70);
pub const GHOSTTY_KEY_HOME: GhosttyKey = GhosttyKey(71);
pub const GHOSTTY_KEY_INSERT: GhosttyKey = GhosttyKey(72);
pub const GHOSTTY_KEY_PAGE_DOWN: GhosttyKey = GhosttyKey(73);
pub const GHOSTTY_KEY_PAGE_UP: GhosttyKey = GhosttyKey(74);
pub const GHOSTTY_KEY_ARROW_DOWN: GhosttyKey = GhosttyKey(75);
pub const GHOSTTY_KEY_ARROW_LEFT: GhosttyKey = GhosttyKey(76);
pub const GHOSTTY_KEY_ARROW_RIGHT: GhosttyKey = GhosttyKey(77);
pub const GHOSTTY_KEY_ARROW_UP: GhosttyKey = GhosttyKey(78);
pub const GHOSTTY_KEY_NUM_LOCK: GhosttyKey = GhosttyKey(79);
pub const GHOSTTY_KEY_NUMPAD_0: GhosttyKey = GhosttyKey(80);
pub const GHOSTTY_KEY_NUMPAD_1: GhosttyKey = GhosttyKey(81);
pub const GHOSTTY_KEY_NUMPAD_2: GhosttyKey = GhosttyKey(82);
pub const GHOSTTY_KEY_NUMPAD_3: GhosttyKey = GhosttyKey(83);
pub const GHOSTTY_KEY_NUMPAD_4: GhosttyKey = GhosttyKey(84);
pub const GHOSTTY_KEY_NUMPAD_5: GhosttyKey = GhosttyKey(85);
pub const GHOSTTY_KEY_NUMPAD_6: GhosttyKey = GhosttyKey(86);
pub const GHOSTTY_KEY_NUMPAD_7: GhosttyKey = GhosttyKey(87);
pub const GHOSTTY_KEY_NUMPAD_8: GhosttyKey = GhosttyKey(88);
pub const GHOSTTY_KEY_NUMPAD_9: GhosttyKey = GhosttyKey(89);
pub const GHOSTTY_KEY_NUMPAD_ADD: GhosttyKey = GhosttyKey(90);
pub const GHOSTTY_KEY_NUMPAD_BACKSPACE: GhosttyKey = GhosttyKey(91);
pub const GHOSTTY_KEY_NUMPAD_CLEAR: GhosttyKey = GhosttyKey(92);
pub const GHOSTTY_KEY_NUMPAD_CLEAR_ENTRY: GhosttyKey = GhosttyKey(93);
pub const GHOSTTY_KEY_NUMPAD_COMMA: GhosttyKey = GhosttyKey(94);
pub const GHOSTTY_KEY_NUMPAD_DECIMAL: GhosttyKey = GhosttyKey(95);
pub const GHOSTTY_KEY_NUMPAD_DIVIDE: GhosttyKey = GhosttyKey(96);
pub const GHOSTTY_KEY_NUMPAD_ENTER: GhosttyKey = GhosttyKey(97);
pub const GHOSTTY_KEY_NUMPAD_EQUAL: GhosttyKey = GhosttyKey(98);
pub const GHOSTTY_KEY_NUMPAD_MEMORY_ADD: GhosttyKey = GhosttyKey(99);
pub const GHOSTTY_KEY_NUMPAD_MEMORY_CLEAR: GhosttyKey = GhosttyKey(100);
pub const GHOSTTY_KEY_NUMPAD_MEMORY_RECALL: GhosttyKey = GhosttyKey(101);
pub const GHOSTTY_KEY_NUMPAD_MEMORY_STORE: GhosttyKey = GhosttyKey(102);
pub const GHOSTTY_KEY_NUMPAD_MEMORY_SUBTRACT: GhosttyKey = GhosttyKey(103);
pub const GHOSTTY_KEY_NUMPAD_MULTIPLY: GhosttyKey = GhosttyKey(104);
pub const GHOSTTY_KEY_NUMPAD_PAREN_LEFT: GhosttyKey = GhosttyKey(105);
pub const GHOSTTY_KEY_NUMPAD_PAREN_RIGHT: GhosttyKey = GhosttyKey(106);
pub const GHOSTTY_KEY_NUMPAD_SUBTRACT: GhosttyKey = GhosttyKey(107);
pub const GHOSTTY_KEY_NUMPAD_SEPARATOR: GhosttyKey = GhosttyKey(108);
pub const GHOSTTY_KEY_NUMPAD_UP: GhosttyKey = GhosttyKey(109);
pub const GHOSTTY_KEY_NUMPAD_DOWN: GhosttyKey = GhosttyKey(110);
pub const GHOSTTY_KEY_NUMPAD_RIGHT: GhosttyKey = GhosttyKey(111);
pub const GHOSTTY_KEY_NUMPAD_LEFT: GhosttyKey = GhosttyKey(112);
pub const GHOSTTY_KEY_NUMPAD_BEGIN: GhosttyKey = GhosttyKey(113);
pub const GHOSTTY_KEY_NUMPAD_HOME: GhosttyKey = GhosttyKey(114);
pub const GHOSTTY_KEY_NUMPAD_END: GhosttyKey = GhosttyKey(115);
pub const GHOSTTY_KEY_NUMPAD_INSERT: GhosttyKey = GhosttyKey(116);
pub const GHOSTTY_KEY_NUMPAD_DELETE: GhosttyKey = GhosttyKey(117);
pub const GHOSTTY_KEY_NUMPAD_PAGE_UP: GhosttyKey = GhosttyKey(118);
pub const GHOSTTY_KEY_NUMPAD_PAGE_DOWN: GhosttyKey = GhosttyKey(119);
pub const GHOSTTY_KEY_ESCAPE: GhosttyKey = GhosttyKey(120);
pub const GHOSTTY_KEY_F1: GhosttyKey = GhosttyKey(121);
pub const GHOSTTY_KEY_F2: GhosttyKey = GhosttyKey(122);
pub const GHOSTTY_KEY_F3: GhosttyKey = GhosttyKey(123);
pub const GHOSTTY_KEY_F4: GhosttyKey = GhosttyKey(124);
pub const GHOSTTY_KEY_F5: GhosttyKey = GhosttyKey(125);
pub const GHOSTTY_KEY_F6: GhosttyKey = GhosttyKey(126);
pub const GHOSTTY_KEY_F7: GhosttyKey = GhosttyKey(127);
pub const GHOSTTY_KEY_F8: GhosttyKey = GhosttyKey(128);
pub const GHOSTTY_KEY_F9: GhosttyKey = GhosttyKey(129);
pub const GHOSTTY_KEY_F10: GhosttyKey = GhosttyKey(130);
pub const GHOSTTY_KEY_F11: GhosttyKey = GhosttyKey(131);
pub const GHOSTTY_KEY_F12: GhosttyKey = GhosttyKey(132);
pub const GHOSTTY_KEY_F13: GhosttyKey = GhosttyKey(133);
pub const GHOSTTY_KEY_F14: GhosttyKey = GhosttyKey(134);
pub const GHOSTTY_KEY_F15: GhosttyKey = GhosttyKey(135);
pub const GHOSTTY_KEY_F16: GhosttyKey = GhosttyKey(136);
pub const GHOSTTY_KEY_F17: GhosttyKey = GhosttyKey(137);
pub const GHOSTTY_KEY_F18: GhosttyKey = GhosttyKey(138);
pub const GHOSTTY_KEY_F19: GhosttyKey = GhosttyKey(139);
pub const GHOSTTY_KEY_F20: GhosttyKey = GhosttyKey(140);
pub const GHOSTTY_KEY_F21: GhosttyKey = GhosttyKey(141);
pub const GHOSTTY_KEY_F22: GhosttyKey = GhosttyKey(142);
pub const GHOSTTY_KEY_F23: GhosttyKey = GhosttyKey(143);
pub const GHOSTTY_KEY_F24: GhosttyKey = GhosttyKey(144);
pub const GHOSTTY_KEY_F25: GhosttyKey = GhosttyKey(145);
pub const GHOSTTY_KEY_FN: GhosttyKey = GhosttyKey(146);
pub const GHOSTTY_KEY_FN_LOCK: GhosttyKey = GhosttyKey(147);
pub const GHOSTTY_KEY_PRINT_SCREEN: GhosttyKey = GhosttyKey(148);
pub const GHOSTTY_KEY_SCROLL_LOCK: GhosttyKey = GhosttyKey(149);
pub const GHOSTTY_KEY_PAUSE: GhosttyKey = GhosttyKey(150);
pub const GHOSTTY_KEY_BROWSER_BACK: GhosttyKey = GhosttyKey(151);
pub const GHOSTTY_KEY_BROWSER_FAVORITES: GhosttyKey = GhosttyKey(152);
pub const GHOSTTY_KEY_BROWSER_FORWARD: GhosttyKey = GhosttyKey(153);
pub const GHOSTTY_KEY_BROWSER_HOME: GhosttyKey = GhosttyKey(154);
pub const GHOSTTY_KEY_BROWSER_REFRESH: GhosttyKey = GhosttyKey(155);
pub const GHOSTTY_KEY_BROWSER_SEARCH: GhosttyKey = GhosttyKey(156);
pub const GHOSTTY_KEY_BROWSER_STOP: GhosttyKey = GhosttyKey(157);
pub const GHOSTTY_KEY_EJECT: GhosttyKey = GhosttyKey(158);
pub const GHOSTTY_KEY_LAUNCH_APP_1: GhosttyKey = GhosttyKey(159);
pub const GHOSTTY_KEY_LAUNCH_APP_2: GhosttyKey = GhosttyKey(160);
pub const GHOSTTY_KEY_LAUNCH_MAIL: GhosttyKey = GhosttyKey(161);
pub const GHOSTTY_KEY_MEDIA_PLAY_PAUSE: GhosttyKey = GhosttyKey(162);
pub const GHOSTTY_KEY_MEDIA_SELECT: GhosttyKey = GhosttyKey(163);
pub const GHOSTTY_KEY_MEDIA_STOP: GhosttyKey = GhosttyKey(164);
pub const GHOSTTY_KEY_MEDIA_TRACK_NEXT: GhosttyKey = GhosttyKey(165);
pub const GHOSTTY_KEY_MEDIA_TRACK_PREVIOUS: GhosttyKey = GhosttyKey(166);
pub const GHOSTTY_KEY_POWER: GhosttyKey = GhosttyKey(167);
pub const GHOSTTY_KEY_SLEEP: GhosttyKey = GhosttyKey(168);
pub const GHOSTTY_KEY_AUDIO_VOLUME_DOWN: GhosttyKey = GhosttyKey(169);
pub const GHOSTTY_KEY_AUDIO_VOLUME_MUTE: GhosttyKey = GhosttyKey(170);
pub const GHOSTTY_KEY_AUDIO_VOLUME_UP: GhosttyKey = GhosttyKey(171);
pub const GHOSTTY_KEY_WAKE_UP: GhosttyKey = GhosttyKey(172);
pub const GHOSTTY_KEY_COPY: GhosttyKey = GhosttyKey(173);
pub const GHOSTTY_KEY_CUT: GhosttyKey = GhosttyKey(174);
pub const GHOSTTY_KEY_PASTE: GhosttyKey = GhosttyKey(175);
pub const GHOSTTY_KEY_MAX_VALUE: GhosttyKey = GhosttyKey(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKeyAction(pub i32);
pub const GHOSTTY_KEY_ACTION_RELEASE: GhosttyKeyAction = GhosttyKeyAction(0);
pub const GHOSTTY_KEY_ACTION_PRESS: GhosttyKeyAction = GhosttyKeyAction(1);
pub const GHOSTTY_KEY_ACTION_REPEAT: GhosttyKeyAction = GhosttyKeyAction(2);
pub const GHOSTTY_KEY_ACTION_MAX_VALUE: GhosttyKeyAction = GhosttyKeyAction(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKeyEncoderOption(pub i32);
pub const GHOSTTY_KEY_ENCODER_OPT_INVALID: GhosttyKeyEncoderOption = GhosttyKeyEncoderOption(0);
pub const GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(1);
pub const GHOSTTY_KEY_ENCODER_OPT_KEYPAD_KEY_APPLICATION: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(2);
pub const GHOSTTY_KEY_ENCODER_OPT_IGNORE_KEYPAD_WITH_NUMLOCK: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(3);
pub const GHOSTTY_KEY_ENCODER_OPT_ALT_ESC_PREFIX: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(4);
pub const GHOSTTY_KEY_ENCODER_OPT_MODIFY_OTHER_KEYS_STATE_2: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(5);
pub const GHOSTTY_KEY_ENCODER_OPT_KITTY_FLAGS: GhosttyKeyEncoderOption = GhosttyKeyEncoderOption(6);
pub const GHOSTTY_KEY_ENCODER_OPT_MACOS_OPTION_AS_ALT: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(7);
pub const GHOSTTY_KEY_ENCODER_OPT_BACKARROW_KEY_MODE: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(8);
pub const GHOSTTY_KEY_ENCODER_OPT_WIN32_INPUT: GhosttyKeyEncoderOption = GhosttyKeyEncoderOption(9);
pub const GHOSTTY_KEY_ENCODER_OPT_MAX_VALUE: GhosttyKeyEncoderOption =
    GhosttyKeyEncoderOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyGraphicsData(pub i32);
pub const GHOSTTY_KITTY_GRAPHICS_DATA_INVALID: GhosttyKittyGraphicsData =
    GhosttyKittyGraphicsData(0);
pub const GHOSTTY_KITTY_GRAPHICS_DATA_PLACEMENT_ITERATOR: GhosttyKittyGraphicsData =
    GhosttyKittyGraphicsData(1);
pub const GHOSTTY_KITTY_GRAPHICS_DATA_GENERATION: GhosttyKittyGraphicsData =
    GhosttyKittyGraphicsData(2);
pub const GHOSTTY_KITTY_GRAPHICS_DATA_MAX_VALUE: GhosttyKittyGraphicsData =
    GhosttyKittyGraphicsData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyGraphicsImageData(pub i32);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_INVALID: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(0);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_ID: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(1);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_NUMBER: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(2);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_WIDTH: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(3);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_HEIGHT: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(4);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_FORMAT: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(5);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_COMPRESSION: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(6);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_PIXELS: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(7);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_EXPECTED_LEN: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(8);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_GENERATION: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(9);
pub const GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_MAX_VALUE: GhosttyKittyGraphicsImageData =
    GhosttyKittyGraphicsImageData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyGraphicsPlacementData(pub i32);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_INVALID: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(0);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_IMAGE_ID: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(1);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_PLACEMENT_ID: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(2);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_IS_VIRTUAL: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(3);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_X_OFFSET: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(4);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_Y_OFFSET: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(5);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_SOURCE_X: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(6);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_SOURCE_Y: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(7);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_SOURCE_WIDTH: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(8);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_SOURCE_HEIGHT: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(9);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_COLUMNS: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(10);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_ROWS: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(11);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_Z: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(12);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_DATA_MAX_VALUE: GhosttyKittyGraphicsPlacementData =
    GhosttyKittyGraphicsPlacementData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyGraphicsPlacementIteratorOption(pub i32);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_ITERATOR_OPT_INVALID:
    GhosttyKittyGraphicsPlacementIteratorOption = GhosttyKittyGraphicsPlacementIteratorOption(0);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_ITERATOR_OPT_LAYER:
    GhosttyKittyGraphicsPlacementIteratorOption = GhosttyKittyGraphicsPlacementIteratorOption(1);
pub const GHOSTTY_KITTY_GRAPHICS_PLACEMENT_ITERATOR_OPT_MAX_VALUE:
    GhosttyKittyGraphicsPlacementIteratorOption =
    GhosttyKittyGraphicsPlacementIteratorOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyImageCompression(pub i32);
pub const GHOSTTY_KITTY_IMAGE_COMPRESSION_NONE: GhosttyKittyImageCompression =
    GhosttyKittyImageCompression(0);
pub const GHOSTTY_KITTY_IMAGE_COMPRESSION_ZLIB_DEFLATE: GhosttyKittyImageCompression =
    GhosttyKittyImageCompression(1);
pub const GHOSTTY_KITTY_IMAGE_COMPRESSION_MAX_VALUE: GhosttyKittyImageCompression =
    GhosttyKittyImageCompression(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyKittyImageFormat(pub i32);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_RGB: GhosttyKittyImageFormat = GhosttyKittyImageFormat(0);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_RGBA: GhosttyKittyImageFormat = GhosttyKittyImageFormat(1);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_PNG: GhosttyKittyImageFormat = GhosttyKittyImageFormat(2);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_GRAY_ALPHA: GhosttyKittyImageFormat =
    GhosttyKittyImageFormat(3);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_GRAY: GhosttyKittyImageFormat = GhosttyKittyImageFormat(4);
pub const GHOSTTY_KITTY_IMAGE_FORMAT_MAX_VALUE: GhosttyKittyImageFormat =
    GhosttyKittyImageFormat(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyModeReportState(pub i32);
pub const GHOSTTY_MODE_REPORT_NOT_RECOGNIZED: GhosttyModeReportState = GhosttyModeReportState(0);
pub const GHOSTTY_MODE_REPORT_SET: GhosttyModeReportState = GhosttyModeReportState(1);
pub const GHOSTTY_MODE_REPORT_RESET: GhosttyModeReportState = GhosttyModeReportState(2);
pub const GHOSTTY_MODE_REPORT_PERMANENTLY_SET: GhosttyModeReportState = GhosttyModeReportState(3);
pub const GHOSTTY_MODE_REPORT_PERMANENTLY_RESET: GhosttyModeReportState = GhosttyModeReportState(4);
pub const GHOSTTY_MODE_REPORT_MAX_VALUE: GhosttyModeReportState =
    GhosttyModeReportState(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseAction(pub i32);
pub const GHOSTTY_MOUSE_ACTION_PRESS: GhosttyMouseAction = GhosttyMouseAction(0);
pub const GHOSTTY_MOUSE_ACTION_RELEASE: GhosttyMouseAction = GhosttyMouseAction(1);
pub const GHOSTTY_MOUSE_ACTION_MOTION: GhosttyMouseAction = GhosttyMouseAction(2);
pub const GHOSTTY_MOUSE_ACTION_MAX_VALUE: GhosttyMouseAction = GhosttyMouseAction(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseButton(pub i32);
pub const GHOSTTY_MOUSE_BUTTON_UNKNOWN: GhosttyMouseButton = GhosttyMouseButton(0);
pub const GHOSTTY_MOUSE_BUTTON_LEFT: GhosttyMouseButton = GhosttyMouseButton(1);
pub const GHOSTTY_MOUSE_BUTTON_RIGHT: GhosttyMouseButton = GhosttyMouseButton(2);
pub const GHOSTTY_MOUSE_BUTTON_MIDDLE: GhosttyMouseButton = GhosttyMouseButton(3);
pub const GHOSTTY_MOUSE_BUTTON_FOUR: GhosttyMouseButton = GhosttyMouseButton(4);
pub const GHOSTTY_MOUSE_BUTTON_FIVE: GhosttyMouseButton = GhosttyMouseButton(5);
pub const GHOSTTY_MOUSE_BUTTON_SIX: GhosttyMouseButton = GhosttyMouseButton(6);
pub const GHOSTTY_MOUSE_BUTTON_SEVEN: GhosttyMouseButton = GhosttyMouseButton(7);
pub const GHOSTTY_MOUSE_BUTTON_EIGHT: GhosttyMouseButton = GhosttyMouseButton(8);
pub const GHOSTTY_MOUSE_BUTTON_NINE: GhosttyMouseButton = GhosttyMouseButton(9);
pub const GHOSTTY_MOUSE_BUTTON_TEN: GhosttyMouseButton = GhosttyMouseButton(10);
pub const GHOSTTY_MOUSE_BUTTON_ELEVEN: GhosttyMouseButton = GhosttyMouseButton(11);
pub const GHOSTTY_MOUSE_BUTTON_MAX_VALUE: GhosttyMouseButton = GhosttyMouseButton(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseEncoderOption(pub i32);
pub const GHOSTTY_MOUSE_ENCODER_OPT_INVALID: GhosttyMouseEncoderOption =
    GhosttyMouseEncoderOption(0);
pub const GHOSTTY_MOUSE_ENCODER_OPT_EVENT: GhosttyMouseEncoderOption = GhosttyMouseEncoderOption(1);
pub const GHOSTTY_MOUSE_ENCODER_OPT_FORMAT: GhosttyMouseEncoderOption =
    GhosttyMouseEncoderOption(2);
pub const GHOSTTY_MOUSE_ENCODER_OPT_SIZE: GhosttyMouseEncoderOption = GhosttyMouseEncoderOption(3);
pub const GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED: GhosttyMouseEncoderOption =
    GhosttyMouseEncoderOption(4);
pub const GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL: GhosttyMouseEncoderOption =
    GhosttyMouseEncoderOption(5);
pub const GHOSTTY_MOUSE_ENCODER_OPT_MAX_VALUE: GhosttyMouseEncoderOption =
    GhosttyMouseEncoderOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseFormat(pub i32);
pub const GHOSTTY_MOUSE_FORMAT_X10: GhosttyMouseFormat = GhosttyMouseFormat(0);
pub const GHOSTTY_MOUSE_FORMAT_UTF8: GhosttyMouseFormat = GhosttyMouseFormat(1);
pub const GHOSTTY_MOUSE_FORMAT_SGR: GhosttyMouseFormat = GhosttyMouseFormat(2);
pub const GHOSTTY_MOUSE_FORMAT_URXVT: GhosttyMouseFormat = GhosttyMouseFormat(3);
pub const GHOSTTY_MOUSE_FORMAT_SGR_PIXELS: GhosttyMouseFormat = GhosttyMouseFormat(4);
pub const GHOSTTY_MOUSE_FORMAT_MAX_VALUE: GhosttyMouseFormat = GhosttyMouseFormat(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseShape(pub i32);
pub const GHOSTTY_MOUSE_SHAPE_DEFAULT: GhosttyMouseShape = GhosttyMouseShape(0);
pub const GHOSTTY_MOUSE_SHAPE_CONTEXT_MENU: GhosttyMouseShape = GhosttyMouseShape(1);
pub const GHOSTTY_MOUSE_SHAPE_HELP: GhosttyMouseShape = GhosttyMouseShape(2);
pub const GHOSTTY_MOUSE_SHAPE_POINTER: GhosttyMouseShape = GhosttyMouseShape(3);
pub const GHOSTTY_MOUSE_SHAPE_PROGRESS: GhosttyMouseShape = GhosttyMouseShape(4);
pub const GHOSTTY_MOUSE_SHAPE_WAIT: GhosttyMouseShape = GhosttyMouseShape(5);
pub const GHOSTTY_MOUSE_SHAPE_CELL: GhosttyMouseShape = GhosttyMouseShape(6);
pub const GHOSTTY_MOUSE_SHAPE_CROSSHAIR: GhosttyMouseShape = GhosttyMouseShape(7);
pub const GHOSTTY_MOUSE_SHAPE_TEXT: GhosttyMouseShape = GhosttyMouseShape(8);
pub const GHOSTTY_MOUSE_SHAPE_VERTICAL_TEXT: GhosttyMouseShape = GhosttyMouseShape(9);
pub const GHOSTTY_MOUSE_SHAPE_ALIAS: GhosttyMouseShape = GhosttyMouseShape(10);
pub const GHOSTTY_MOUSE_SHAPE_COPY: GhosttyMouseShape = GhosttyMouseShape(11);
pub const GHOSTTY_MOUSE_SHAPE_MOVE: GhosttyMouseShape = GhosttyMouseShape(12);
pub const GHOSTTY_MOUSE_SHAPE_NO_DROP: GhosttyMouseShape = GhosttyMouseShape(13);
pub const GHOSTTY_MOUSE_SHAPE_NOT_ALLOWED: GhosttyMouseShape = GhosttyMouseShape(14);
pub const GHOSTTY_MOUSE_SHAPE_GRAB: GhosttyMouseShape = GhosttyMouseShape(15);
pub const GHOSTTY_MOUSE_SHAPE_GRABBING: GhosttyMouseShape = GhosttyMouseShape(16);
pub const GHOSTTY_MOUSE_SHAPE_ALL_SCROLL: GhosttyMouseShape = GhosttyMouseShape(17);
pub const GHOSTTY_MOUSE_SHAPE_COL_RESIZE: GhosttyMouseShape = GhosttyMouseShape(18);
pub const GHOSTTY_MOUSE_SHAPE_ROW_RESIZE: GhosttyMouseShape = GhosttyMouseShape(19);
pub const GHOSTTY_MOUSE_SHAPE_N_RESIZE: GhosttyMouseShape = GhosttyMouseShape(20);
pub const GHOSTTY_MOUSE_SHAPE_E_RESIZE: GhosttyMouseShape = GhosttyMouseShape(21);
pub const GHOSTTY_MOUSE_SHAPE_S_RESIZE: GhosttyMouseShape = GhosttyMouseShape(22);
pub const GHOSTTY_MOUSE_SHAPE_W_RESIZE: GhosttyMouseShape = GhosttyMouseShape(23);
pub const GHOSTTY_MOUSE_SHAPE_NE_RESIZE: GhosttyMouseShape = GhosttyMouseShape(24);
pub const GHOSTTY_MOUSE_SHAPE_NW_RESIZE: GhosttyMouseShape = GhosttyMouseShape(25);
pub const GHOSTTY_MOUSE_SHAPE_SE_RESIZE: GhosttyMouseShape = GhosttyMouseShape(26);
pub const GHOSTTY_MOUSE_SHAPE_SW_RESIZE: GhosttyMouseShape = GhosttyMouseShape(27);
pub const GHOSTTY_MOUSE_SHAPE_EW_RESIZE: GhosttyMouseShape = GhosttyMouseShape(28);
pub const GHOSTTY_MOUSE_SHAPE_NS_RESIZE: GhosttyMouseShape = GhosttyMouseShape(29);
pub const GHOSTTY_MOUSE_SHAPE_NESW_RESIZE: GhosttyMouseShape = GhosttyMouseShape(30);
pub const GHOSTTY_MOUSE_SHAPE_NWSE_RESIZE: GhosttyMouseShape = GhosttyMouseShape(31);
pub const GHOSTTY_MOUSE_SHAPE_ZOOM_IN: GhosttyMouseShape = GhosttyMouseShape(32);
pub const GHOSTTY_MOUSE_SHAPE_ZOOM_OUT: GhosttyMouseShape = GhosttyMouseShape(33);
pub const GHOSTTY_MOUSE_SHAPE_MAX_VALUE: GhosttyMouseShape = GhosttyMouseShape(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyMouseTrackingMode(pub i32);
pub const GHOSTTY_MOUSE_TRACKING_NONE: GhosttyMouseTrackingMode = GhosttyMouseTrackingMode(0);
pub const GHOSTTY_MOUSE_TRACKING_X10: GhosttyMouseTrackingMode = GhosttyMouseTrackingMode(1);
pub const GHOSTTY_MOUSE_TRACKING_NORMAL: GhosttyMouseTrackingMode = GhosttyMouseTrackingMode(2);
pub const GHOSTTY_MOUSE_TRACKING_BUTTON: GhosttyMouseTrackingMode = GhosttyMouseTrackingMode(3);
pub const GHOSTTY_MOUSE_TRACKING_ANY: GhosttyMouseTrackingMode = GhosttyMouseTrackingMode(4);
pub const GHOSTTY_MOUSE_TRACKING_MAX_VALUE: GhosttyMouseTrackingMode =
    GhosttyMouseTrackingMode(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOptimizeMode(pub i32);
pub const GHOSTTY_OPTIMIZE_DEBUG: GhosttyOptimizeMode = GhosttyOptimizeMode(0);
pub const GHOSTTY_OPTIMIZE_RELEASE_SAFE: GhosttyOptimizeMode = GhosttyOptimizeMode(1);
pub const GHOSTTY_OPTIMIZE_RELEASE_SMALL: GhosttyOptimizeMode = GhosttyOptimizeMode(2);
pub const GHOSTTY_OPTIMIZE_RELEASE_FAST: GhosttyOptimizeMode = GhosttyOptimizeMode(3);
pub const GHOSTTY_OPTIMIZE_MODE_MAX_VALUE: GhosttyOptimizeMode = GhosttyOptimizeMode(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOptionAsAlt(pub i32);
pub const GHOSTTY_OPTION_AS_ALT_FALSE: GhosttyOptionAsAlt = GhosttyOptionAsAlt(0);
pub const GHOSTTY_OPTION_AS_ALT_TRUE: GhosttyOptionAsAlt = GhosttyOptionAsAlt(1);
pub const GHOSTTY_OPTION_AS_ALT_LEFT: GhosttyOptionAsAlt = GhosttyOptionAsAlt(2);
pub const GHOSTTY_OPTION_AS_ALT_RIGHT: GhosttyOptionAsAlt = GhosttyOptionAsAlt(3);
pub const GHOSTTY_OPTION_AS_ALT_MAX_VALUE: GhosttyOptionAsAlt = GhosttyOptionAsAlt(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOscCommandData(pub i32);
pub const GHOSTTY_OSC_DATA_INVALID: GhosttyOscCommandData = GhosttyOscCommandData(0);
pub const GHOSTTY_OSC_DATA_CHANGE_WINDOW_TITLE_STR: GhosttyOscCommandData =
    GhosttyOscCommandData(1);
pub const GHOSTTY_OSC_DATA_UNKNOWN_CONTENT: GhosttyOscCommandData = GhosttyOscCommandData(2);
pub const GHOSTTY_OSC_DATA_UNKNOWN_TRUNCATED: GhosttyOscCommandData = GhosttyOscCommandData(3);
pub const GHOSTTY_OSC_DATA_UNKNOWN_TERMINATOR: GhosttyOscCommandData = GhosttyOscCommandData(4);
pub const GHOSTTY_OSC_DATA_MAX_VALUE: GhosttyOscCommandData = GhosttyOscCommandData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOscCommandType(pub i32);
pub const GHOSTTY_OSC_COMMAND_INVALID: GhosttyOscCommandType = GhosttyOscCommandType(0);
pub const GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_TITLE: GhosttyOscCommandType = GhosttyOscCommandType(1);
pub const GHOSTTY_OSC_COMMAND_CHANGE_WINDOW_ICON: GhosttyOscCommandType = GhosttyOscCommandType(2);
pub const GHOSTTY_OSC_COMMAND_SEMANTIC_PROMPT: GhosttyOscCommandType = GhosttyOscCommandType(3);
pub const GHOSTTY_OSC_COMMAND_CLIPBOARD_CONTENTS: GhosttyOscCommandType = GhosttyOscCommandType(4);
pub const GHOSTTY_OSC_COMMAND_REPORT_PWD: GhosttyOscCommandType = GhosttyOscCommandType(5);
pub const GHOSTTY_OSC_COMMAND_MOUSE_SHAPE: GhosttyOscCommandType = GhosttyOscCommandType(6);
pub const GHOSTTY_OSC_COMMAND_COLOR_OPERATION: GhosttyOscCommandType = GhosttyOscCommandType(7);
pub const GHOSTTY_OSC_COMMAND_KITTY_COLOR_PROTOCOL: GhosttyOscCommandType =
    GhosttyOscCommandType(8);
pub const GHOSTTY_OSC_COMMAND_SHOW_DESKTOP_NOTIFICATION: GhosttyOscCommandType =
    GhosttyOscCommandType(9);
pub const GHOSTTY_OSC_COMMAND_HYPERLINK_START: GhosttyOscCommandType = GhosttyOscCommandType(10);
pub const GHOSTTY_OSC_COMMAND_HYPERLINK_END: GhosttyOscCommandType = GhosttyOscCommandType(11);
pub const GHOSTTY_OSC_COMMAND_CONEMU_SLEEP: GhosttyOscCommandType = GhosttyOscCommandType(12);
pub const GHOSTTY_OSC_COMMAND_CONEMU_SHOW_MESSAGE_BOX: GhosttyOscCommandType =
    GhosttyOscCommandType(13);
pub const GHOSTTY_OSC_COMMAND_CONEMU_CHANGE_TAB_TITLE: GhosttyOscCommandType =
    GhosttyOscCommandType(14);
pub const GHOSTTY_OSC_COMMAND_CONEMU_PROGRESS_REPORT: GhosttyOscCommandType =
    GhosttyOscCommandType(15);
pub const GHOSTTY_OSC_COMMAND_CONEMU_WAIT_INPUT: GhosttyOscCommandType = GhosttyOscCommandType(16);
pub const GHOSTTY_OSC_COMMAND_CONEMU_GUIMACRO: GhosttyOscCommandType = GhosttyOscCommandType(17);
pub const GHOSTTY_OSC_COMMAND_CONEMU_RUN_PROCESS: GhosttyOscCommandType = GhosttyOscCommandType(18);
pub const GHOSTTY_OSC_COMMAND_CONEMU_OUTPUT_ENVIRONMENT_VARIABLE: GhosttyOscCommandType =
    GhosttyOscCommandType(19);
pub const GHOSTTY_OSC_COMMAND_CONEMU_XTERM_EMULATION: GhosttyOscCommandType =
    GhosttyOscCommandType(20);
pub const GHOSTTY_OSC_COMMAND_CONEMU_COMMENT: GhosttyOscCommandType = GhosttyOscCommandType(21);
pub const GHOSTTY_OSC_COMMAND_KITTY_TEXT_SIZING: GhosttyOscCommandType = GhosttyOscCommandType(22);
pub const GHOSTTY_OSC_COMMAND_KITTY_CLIPBOARD_PROTOCOL: GhosttyOscCommandType =
    GhosttyOscCommandType(23);
pub const GHOSTTY_OSC_COMMAND_KITTY_DND_PROTOCOL: GhosttyOscCommandType = GhosttyOscCommandType(24);
pub const GHOSTTY_OSC_COMMAND_HIERARCHICAL_CONTEXT: GhosttyOscCommandType =
    GhosttyOscCommandType(25);
pub const GHOSTTY_OSC_COMMAND_KITTY_DESKTOP_NOTIFICATION: GhosttyOscCommandType =
    GhosttyOscCommandType(26);
pub const GHOSTTY_OSC_COMMAND_UNKNOWN: GhosttyOscCommandType = GhosttyOscCommandType(27);
pub const GHOSTTY_OSC_COMMAND_PROGRAM_STATUS: GhosttyOscCommandType = GhosttyOscCommandType(28);
pub const GHOSTTY_OSC_COMMAND_TYPE_MAX_VALUE: GhosttyOscCommandType =
    GhosttyOscCommandType(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOscOption(pub i32);
pub const GHOSTTY_OSC_OPT_INVALID: GhosttyOscOption = GhosttyOscOption(0);
pub const GHOSTTY_OSC_OPT_UNKNOWN_MAX_BYTES: GhosttyOscOption = GhosttyOscOption(1);
pub const GHOSTTY_OSC_OPT_MAX_VALUE: GhosttyOscOption = GhosttyOscOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyOscTerminator(pub i32);
pub const GHOSTTY_OSC_TERMINATOR_ST: GhosttyOscTerminator = GhosttyOscTerminator(0);
pub const GHOSTTY_OSC_TERMINATOR_BEL: GhosttyOscTerminator = GhosttyOscTerminator(1);
pub const GHOSTTY_OSC_TERMINATOR_MAX_VALUE: GhosttyOscTerminator = GhosttyOscTerminator(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyPasteSource(pub i32);
pub const GHOSTTY_PASTE_SOURCE_CLIPBOARD: GhosttyPasteSource = GhosttyPasteSource(0);
pub const GHOSTTY_PASTE_SOURCE_TEXT: GhosttyPasteSource = GhosttyPasteSource(1);
pub const GHOSTTY_PASTE_SOURCE_MAX_VALUE: GhosttyPasteSource = GhosttyPasteSource(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyPointTag(pub i32);
pub const GHOSTTY_POINT_TAG_ACTIVE: GhosttyPointTag = GhosttyPointTag(0);
pub const GHOSTTY_POINT_TAG_VIEWPORT: GhosttyPointTag = GhosttyPointTag(1);
pub const GHOSTTY_POINT_TAG_SCREEN: GhosttyPointTag = GhosttyPointTag(2);
pub const GHOSTTY_POINT_TAG_HISTORY: GhosttyPointTag = GhosttyPointTag(3);
pub const GHOSTTY_POINT_TAG_MAX_VALUE: GhosttyPointTag = GhosttyPointTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyProgramStatusKind(pub i32);
pub const GHOSTTY_PROGRAM_STATUS_KIND_NONE: GhosttyProgramStatusKind = GhosttyProgramStatusKind(0);
pub const GHOSTTY_PROGRAM_STATUS_KIND_PERMISSION: GhosttyProgramStatusKind =
    GhosttyProgramStatusKind(1);
pub const GHOSTTY_PROGRAM_STATUS_KIND_QUESTION: GhosttyProgramStatusKind =
    GhosttyProgramStatusKind(2);
pub const GHOSTTY_PROGRAM_STATUS_KIND_AUTH: GhosttyProgramStatusKind = GhosttyProgramStatusKind(3);
pub const GHOSTTY_PROGRAM_STATUS_KIND_MAX_VALUE: GhosttyProgramStatusKind =
    GhosttyProgramStatusKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyProgramStatusState(pub i32);
pub const GHOSTTY_PROGRAM_STATUS_STATE_IDLE: GhosttyProgramStatusState =
    GhosttyProgramStatusState(0);
pub const GHOSTTY_PROGRAM_STATUS_STATE_WORKING: GhosttyProgramStatusState =
    GhosttyProgramStatusState(1);
pub const GHOSTTY_PROGRAM_STATUS_STATE_DONE: GhosttyProgramStatusState =
    GhosttyProgramStatusState(2);
pub const GHOSTTY_PROGRAM_STATUS_STATE_BLOCKED: GhosttyProgramStatusState =
    GhosttyProgramStatusState(3);
pub const GHOSTTY_PROGRAM_STATUS_STATE_ERROR: GhosttyProgramStatusState =
    GhosttyProgramStatusState(4);
pub const GHOSTTY_PROGRAM_STATUS_STATE_CLEAR: GhosttyProgramStatusState =
    GhosttyProgramStatusState(5);
pub const GHOSTTY_PROGRAM_STATUS_STATE_MAX_VALUE: GhosttyProgramStatusState =
    GhosttyProgramStatusState(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateData(pub i32);
pub const GHOSTTY_RENDER_STATE_DATA_INVALID: GhosttyRenderStateData = GhosttyRenderStateData(0);
pub const GHOSTTY_RENDER_STATE_DATA_COLS: GhosttyRenderStateData = GhosttyRenderStateData(1);
pub const GHOSTTY_RENDER_STATE_DATA_ROWS: GhosttyRenderStateData = GhosttyRenderStateData(2);
pub const GHOSTTY_RENDER_STATE_DATA_DIRTY: GhosttyRenderStateData = GhosttyRenderStateData(3);
pub const GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR: GhosttyRenderStateData =
    GhosttyRenderStateData(4);
pub const GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND: GhosttyRenderStateData =
    GhosttyRenderStateData(5);
pub const GHOSTTY_RENDER_STATE_DATA_COLOR_FOREGROUND: GhosttyRenderStateData =
    GhosttyRenderStateData(6);
pub const GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR: GhosttyRenderStateData =
    GhosttyRenderStateData(7);
pub const GHOSTTY_RENDER_STATE_DATA_COLOR_CURSOR_HAS_VALUE: GhosttyRenderStateData =
    GhosttyRenderStateData(8);
pub const GHOSTTY_RENDER_STATE_DATA_COLOR_PALETTE: GhosttyRenderStateData =
    GhosttyRenderStateData(9);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE: GhosttyRenderStateData =
    GhosttyRenderStateData(10);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VISIBLE: GhosttyRenderStateData =
    GhosttyRenderStateData(11);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_BLINKING: GhosttyRenderStateData =
    GhosttyRenderStateData(12);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_PASSWORD_INPUT: GhosttyRenderStateData =
    GhosttyRenderStateData(13);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_HAS_VALUE: GhosttyRenderStateData =
    GhosttyRenderStateData(14);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_X: GhosttyRenderStateData =
    GhosttyRenderStateData(15);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_Y: GhosttyRenderStateData =
    GhosttyRenderStateData(16);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR_VIEWPORT_WIDE_TAIL: GhosttyRenderStateData =
    GhosttyRenderStateData(17);
pub const GHOSTTY_RENDER_STATE_DATA_CURSOR: GhosttyRenderStateData = GhosttyRenderStateData(18);
pub const GHOSTTY_RENDER_STATE_DATA_COLORS: GhosttyRenderStateData = GhosttyRenderStateData(19);
pub const GHOSTTY_RENDER_STATE_DATA_OVERSCAN: GhosttyRenderStateData = GhosttyRenderStateData(20);
pub const GHOSTTY_RENDER_STATE_DATA_OVERSCAN_REQUEST: GhosttyRenderStateData =
    GhosttyRenderStateData(21);
pub const GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR: GhosttyRenderStateData =
    GhosttyRenderStateData(22);
pub const GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION: GhosttyRenderStateData =
    GhosttyRenderStateData(23);
pub const GHOSTTY_RENDER_STATE_DATA_MAX_VALUE: GhosttyRenderStateData =
    GhosttyRenderStateData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateDirty(pub i32);
pub const GHOSTTY_RENDER_STATE_DIRTY_FALSE: GhosttyRenderStateDirty = GhosttyRenderStateDirty(0);
pub const GHOSTTY_RENDER_STATE_DIRTY_PARTIAL: GhosttyRenderStateDirty = GhosttyRenderStateDirty(1);
pub const GHOSTTY_RENDER_STATE_DIRTY_FULL: GhosttyRenderStateDirty = GhosttyRenderStateDirty(2);
pub const GHOSTTY_RENDER_STATE_DIRTY_MAX_VALUE: GhosttyRenderStateDirty =
    GhosttyRenderStateDirty(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateImageData(pub i32);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_INVALID: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(0);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(1);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(2);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(3);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(4);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_Z: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(5);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(6);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(7);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(8);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(9);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(10);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_Y: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(11);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(12);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(13);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_X: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(14);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_Y: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(15);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_WIDTH: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(16);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(17);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(18);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_KIND: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(19);
pub const GHOSTTY_RENDER_STATE_IMAGE_DATA_MAX_VALUE: GhosttyRenderStateImageData =
    GhosttyRenderStateImageData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateKittyPlacementKind(pub i32);
pub const GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_VIRTUAL: GhosttyRenderStateKittyPlacementKind =
    GhosttyRenderStateKittyPlacementKind(0);
pub const GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_RELATIVE: GhosttyRenderStateKittyPlacementKind =
    GhosttyRenderStateKittyPlacementKind(1);
pub const GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_FIXED: GhosttyRenderStateKittyPlacementKind =
    GhosttyRenderStateKittyPlacementKind(2);
pub const GHOSTTY_RENDER_STATE_KITTY_PLACEMENT_KIND_MAX_VALUE:
    GhosttyRenderStateKittyPlacementKind = GhosttyRenderStateKittyPlacementKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateOption(pub i32);
pub const GHOSTTY_RENDER_STATE_OPT_INVALID: GhosttyRenderStateOption = GhosttyRenderStateOption(0);
pub const GHOSTTY_RENDER_STATE_OPT_DIRTY: GhosttyRenderStateOption = GhosttyRenderStateOption(1);
pub const GHOSTTY_RENDER_STATE_OPT_OVERSCAN: GhosttyRenderStateOption = GhosttyRenderStateOption(2);
pub const GHOSTTY_RENDER_STATE_OPT_MAX_VALUE: GhosttyRenderStateOption =
    GhosttyRenderStateOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateRowCellsData(pub i32);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_INVALID: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(0);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(1);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(2);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(3);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(4);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(5);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(6);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(7);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_HAS_STYLING: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(8);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(9);
pub const GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_MAX_VALUE: GhosttyRenderStateRowCellsData =
    GhosttyRenderStateRowCellsData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateRowData(pub i32);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_INVALID: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(0);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_DIRTY: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(1);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_RAW: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(2);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_CELLS: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(3);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_SELECTION: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(4);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(5);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(6);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_ID: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(7);
pub const GHOSTTY_RENDER_STATE_ROW_DATA_MAX_VALUE: GhosttyRenderStateRowData =
    GhosttyRenderStateRowData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRenderStateRowOption(pub i32);
pub const GHOSTTY_RENDER_STATE_ROW_OPT_INVALID: GhosttyRenderStateRowOption =
    GhosttyRenderStateRowOption(0);
pub const GHOSTTY_RENDER_STATE_ROW_OPT_DIRTY: GhosttyRenderStateRowOption =
    GhosttyRenderStateRowOption(1);
pub const GHOSTTY_RENDER_STATE_ROW_OPT_MAX_VALUE: GhosttyRenderStateRowOption =
    GhosttyRenderStateRowOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyResult(pub i32);
pub const GHOSTTY_SUCCESS: GhosttyResult = GhosttyResult(0);
pub const GHOSTTY_OUT_OF_MEMORY: GhosttyResult = GhosttyResult(-1);
pub const GHOSTTY_INVALID_VALUE: GhosttyResult = GhosttyResult(-2);
pub const GHOSTTY_OUT_OF_SPACE: GhosttyResult = GhosttyResult(-3);
pub const GHOSTTY_NO_VALUE: GhosttyResult = GhosttyResult(-4);
pub const GHOSTTY_IO_ERROR: GhosttyResult = GhosttyResult(-5);
pub const GHOSTTY_LIMIT_EXCEEDED: GhosttyResult = GhosttyResult(-6);
pub const GHOSTTY_REJECTED: GhosttyResult = GhosttyResult(-7);
pub const GHOSTTY_UNSUPPORTED: GhosttyResult = GhosttyResult(-8);
pub const GHOSTTY_RESULT_MAX_VALUE: GhosttyResult = GhosttyResult(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRowData(pub i32);
pub const GHOSTTY_ROW_DATA_INVALID: GhosttyRowData = GhosttyRowData(0);
pub const GHOSTTY_ROW_DATA_WRAP: GhosttyRowData = GhosttyRowData(1);
pub const GHOSTTY_ROW_DATA_WRAP_CONTINUATION: GhosttyRowData = GhosttyRowData(2);
pub const GHOSTTY_ROW_DATA_GRAPHEME: GhosttyRowData = GhosttyRowData(3);
pub const GHOSTTY_ROW_DATA_STYLED: GhosttyRowData = GhosttyRowData(4);
pub const GHOSTTY_ROW_DATA_HYPERLINK: GhosttyRowData = GhosttyRowData(5);
pub const GHOSTTY_ROW_DATA_SEMANTIC_PROMPT: GhosttyRowData = GhosttyRowData(6);
pub const GHOSTTY_ROW_DATA_KITTY_VIRTUAL_PLACEHOLDER: GhosttyRowData = GhosttyRowData(7);
pub const GHOSTTY_ROW_DATA_DIRTY: GhosttyRowData = GhosttyRowData(8);
pub const GHOSTTY_ROW_DATA_MAX_VALUE: GhosttyRowData = GhosttyRowData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyRowSemanticPrompt(pub i32);
pub const GHOSTTY_ROW_SEMANTIC_NONE: GhosttyRowSemanticPrompt = GhosttyRowSemanticPrompt(0);
pub const GHOSTTY_ROW_SEMANTIC_PROMPT: GhosttyRowSemanticPrompt = GhosttyRowSemanticPrompt(1);
pub const GHOSTTY_ROW_SEMANTIC_PROMPT_CONTINUATION: GhosttyRowSemanticPrompt =
    GhosttyRowSemanticPrompt(2);
pub const GHOSTTY_ROW_SEMANTIC_MAX_VALUE: GhosttyRowSemanticPrompt =
    GhosttyRowSemanticPrompt(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySearchData(pub i32);
pub const GHOSTTY_SEARCH_DATA_INVALID: GhosttySearchData = GhosttySearchData(0);
pub const GHOSTTY_SEARCH_DATA_STATUS: GhosttySearchData = GhosttySearchData(1);
pub const GHOSTTY_SEARCH_DATA_NEEDLE: GhosttySearchData = GhosttySearchData(2);
pub const GHOSTTY_SEARCH_DATA_TOTAL_MATCHES: GhosttySearchData = GhosttySearchData(3);
pub const GHOSTTY_SEARCH_DATA_SELECTED_INDEX: GhosttySearchData = GhosttySearchData(4);
pub const GHOSTTY_SEARCH_DATA_SELECTED_MATCH: GhosttySearchData = GhosttySearchData(5);
pub const GHOSTTY_SEARCH_DATA_MATCHES: GhosttySearchData = GhosttySearchData(6);
pub const GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES: GhosttySearchData = GhosttySearchData(7);
pub const GHOSTTY_SEARCH_DATA_SELECT_SCROLL: GhosttySearchData = GhosttySearchData(8);
pub const GHOSTTY_SEARCH_DATA_MAX_VALUE: GhosttySearchData = GhosttySearchData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySearchOption(pub i32);
pub const GHOSTTY_SEARCH_OPT_INVALID: GhosttySearchOption = GhosttySearchOption(0);
pub const GHOSTTY_SEARCH_OPT_NEEDLE: GhosttySearchOption = GhosttySearchOption(1);
pub const GHOSTTY_SEARCH_OPT_SELECT_SCROLL: GhosttySearchOption = GhosttySearchOption(4);
pub const GHOSTTY_SEARCH_OPT_MAX_VALUE: GhosttySearchOption = GhosttySearchOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySearchScroll(pub i32);
pub const GHOSTTY_SEARCH_SCROLL_IF_NEEDED: GhosttySearchScroll = GhosttySearchScroll(0);
pub const GHOSTTY_SEARCH_SCROLL_NONE: GhosttySearchScroll = GhosttySearchScroll(1);
pub const GHOSTTY_SEARCH_SCROLL_MAX_VALUE: GhosttySearchScroll = GhosttySearchScroll(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySearchStatus(pub i32);
pub const GHOSTTY_SEARCH_STATUS_RUNNING: GhosttySearchStatus = GhosttySearchStatus(0);
pub const GHOSTTY_SEARCH_STATUS_FEED_REQUIRED: GhosttySearchStatus = GhosttySearchStatus(1);
pub const GHOSTTY_SEARCH_STATUS_COMPLETE: GhosttySearchStatus = GhosttySearchStatus(2);
pub const GHOSTTY_SEARCH_STATUS_MAX_VALUE: GhosttySearchStatus = GhosttySearchStatus(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionAdjust(pub i32);
pub const GHOSTTY_SELECTION_ADJUST_LEFT: GhosttySelectionAdjust = GhosttySelectionAdjust(0);
pub const GHOSTTY_SELECTION_ADJUST_RIGHT: GhosttySelectionAdjust = GhosttySelectionAdjust(1);
pub const GHOSTTY_SELECTION_ADJUST_UP: GhosttySelectionAdjust = GhosttySelectionAdjust(2);
pub const GHOSTTY_SELECTION_ADJUST_DOWN: GhosttySelectionAdjust = GhosttySelectionAdjust(3);
pub const GHOSTTY_SELECTION_ADJUST_HOME: GhosttySelectionAdjust = GhosttySelectionAdjust(4);
pub const GHOSTTY_SELECTION_ADJUST_END: GhosttySelectionAdjust = GhosttySelectionAdjust(5);
pub const GHOSTTY_SELECTION_ADJUST_PAGE_UP: GhosttySelectionAdjust = GhosttySelectionAdjust(6);
pub const GHOSTTY_SELECTION_ADJUST_PAGE_DOWN: GhosttySelectionAdjust = GhosttySelectionAdjust(7);
pub const GHOSTTY_SELECTION_ADJUST_BEGINNING_OF_LINE: GhosttySelectionAdjust =
    GhosttySelectionAdjust(8);
pub const GHOSTTY_SELECTION_ADJUST_END_OF_LINE: GhosttySelectionAdjust = GhosttySelectionAdjust(9);
pub const GHOSTTY_SELECTION_ADJUST_MAX_VALUE: GhosttySelectionAdjust =
    GhosttySelectionAdjust(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionGestureAutoscroll(pub i32);
pub const GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE: GhosttySelectionGestureAutoscroll =
    GhosttySelectionGestureAutoscroll(0);
pub const GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_UP: GhosttySelectionGestureAutoscroll =
    GhosttySelectionGestureAutoscroll(1);
pub const GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_DOWN: GhosttySelectionGestureAutoscroll =
    GhosttySelectionGestureAutoscroll(2);
pub const GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_MAX_VALUE: GhosttySelectionGestureAutoscroll =
    GhosttySelectionGestureAutoscroll(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionGestureBehavior(pub i32);
pub const GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL: GhosttySelectionGestureBehavior =
    GhosttySelectionGestureBehavior(0);
pub const GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD: GhosttySelectionGestureBehavior =
    GhosttySelectionGestureBehavior(1);
pub const GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE: GhosttySelectionGestureBehavior =
    GhosttySelectionGestureBehavior(2);
pub const GHOSTTY_SELECTION_GESTURE_BEHAVIOR_OUTPUT: GhosttySelectionGestureBehavior =
    GhosttySelectionGestureBehavior(3);
pub const GHOSTTY_SELECTION_GESTURE_BEHAVIOR_MAX_VALUE: GhosttySelectionGestureBehavior =
    GhosttySelectionGestureBehavior(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionGestureData(pub i32);
pub const GHOSTTY_SELECTION_GESTURE_DATA_INVALID: GhosttySelectionGestureData =
    GhosttySelectionGestureData(0);
pub const GHOSTTY_SELECTION_GESTURE_DATA_CLICK_COUNT: GhosttySelectionGestureData =
    GhosttySelectionGestureData(1);
pub const GHOSTTY_SELECTION_GESTURE_DATA_DRAGGED: GhosttySelectionGestureData =
    GhosttySelectionGestureData(2);
pub const GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL: GhosttySelectionGestureData =
    GhosttySelectionGestureData(3);
pub const GHOSTTY_SELECTION_GESTURE_DATA_BEHAVIOR: GhosttySelectionGestureData =
    GhosttySelectionGestureData(4);
pub const GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR: GhosttySelectionGestureData =
    GhosttySelectionGestureData(5);
pub const GHOSTTY_SELECTION_GESTURE_DATA_MAX_VALUE: GhosttySelectionGestureData =
    GhosttySelectionGestureData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionGestureEventOption(pub i32);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_INVALID: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(0);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(1);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(2);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(3);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(4);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS:
    GhosttySelectionGestureEventOption = GhosttySelectionGestureEventOption(5);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_WORD_BOUNDARY_CODEPOINTS:
    GhosttySelectionGestureEventOption = GhosttySelectionGestureEventOption(6);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(7);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(8);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(9);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(10);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_OPT_MAX_VALUE: GhosttySelectionGestureEventOption =
    GhosttySelectionGestureEventOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionGestureEventType(pub i32);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(0);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(1);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(2);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(3);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DEEP_PRESS: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(4);
pub const GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_MAX_VALUE: GhosttySelectionGestureEventType =
    GhosttySelectionGestureEventType(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySelectionOrder(pub i32);
pub const GHOSTTY_SELECTION_ORDER_FORWARD: GhosttySelectionOrder = GhosttySelectionOrder(0);
pub const GHOSTTY_SELECTION_ORDER_REVERSE: GhosttySelectionOrder = GhosttySelectionOrder(1);
pub const GHOSTTY_SELECTION_ORDER_MIRRORED_FORWARD: GhosttySelectionOrder =
    GhosttySelectionOrder(2);
pub const GHOSTTY_SELECTION_ORDER_MIRRORED_REVERSE: GhosttySelectionOrder =
    GhosttySelectionOrder(3);
pub const GHOSTTY_SELECTION_ORDER_MAX_VALUE: GhosttySelectionOrder =
    GhosttySelectionOrder(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySemanticPromptKind(pub i32);
pub const GHOSTTY_SEMANTIC_PROMPT_INVALID: GhosttySemanticPromptKind = GhosttySemanticPromptKind(0);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_START: GhosttySemanticPromptKind =
    GhosttySemanticPromptKind(1);
pub const GHOSTTY_SEMANTIC_PROMPT_INPUT_START: GhosttySemanticPromptKind =
    GhosttySemanticPromptKind(2);
pub const GHOSTTY_SEMANTIC_PROMPT_OUTPUT_START: GhosttySemanticPromptKind =
    GhosttySemanticPromptKind(3);
pub const GHOSTTY_SEMANTIC_PROMPT_COMMAND_END: GhosttySemanticPromptKind =
    GhosttySemanticPromptKind(4);
pub const GHOSTTY_SEMANTIC_PROMPT_MAX_VALUE: GhosttySemanticPromptKind =
    GhosttySemanticPromptKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySemanticPromptPromptKind(pub i32);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_PRIMARY: GhosttySemanticPromptPromptKind =
    GhosttySemanticPromptPromptKind(0);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_RIGHT: GhosttySemanticPromptPromptKind =
    GhosttySemanticPromptPromptKind(1);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_CONTINUATION: GhosttySemanticPromptPromptKind =
    GhosttySemanticPromptPromptKind(2);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_SECONDARY: GhosttySemanticPromptPromptKind =
    GhosttySemanticPromptPromptKind(3);
pub const GHOSTTY_SEMANTIC_PROMPT_PROMPT_MAX_VALUE: GhosttySemanticPromptPromptKind =
    GhosttySemanticPromptPromptKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySgrAttributeTag(pub i32);
pub const GHOSTTY_SGR_ATTR_UNSET: GhosttySgrAttributeTag = GhosttySgrAttributeTag(0);
pub const GHOSTTY_SGR_ATTR_UNKNOWN: GhosttySgrAttributeTag = GhosttySgrAttributeTag(1);
pub const GHOSTTY_SGR_ATTR_BOLD: GhosttySgrAttributeTag = GhosttySgrAttributeTag(2);
pub const GHOSTTY_SGR_ATTR_RESET_BOLD: GhosttySgrAttributeTag = GhosttySgrAttributeTag(3);
pub const GHOSTTY_SGR_ATTR_ITALIC: GhosttySgrAttributeTag = GhosttySgrAttributeTag(4);
pub const GHOSTTY_SGR_ATTR_RESET_ITALIC: GhosttySgrAttributeTag = GhosttySgrAttributeTag(5);
pub const GHOSTTY_SGR_ATTR_FAINT: GhosttySgrAttributeTag = GhosttySgrAttributeTag(6);
pub const GHOSTTY_SGR_ATTR_UNDERLINE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(7);
pub const GHOSTTY_SGR_ATTR_UNDERLINE_COLOR: GhosttySgrAttributeTag = GhosttySgrAttributeTag(8);
pub const GHOSTTY_SGR_ATTR_UNDERLINE_COLOR_256: GhosttySgrAttributeTag = GhosttySgrAttributeTag(9);
pub const GHOSTTY_SGR_ATTR_RESET_UNDERLINE_COLOR: GhosttySgrAttributeTag =
    GhosttySgrAttributeTag(10);
pub const GHOSTTY_SGR_ATTR_OVERLINE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(11);
pub const GHOSTTY_SGR_ATTR_RESET_OVERLINE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(12);
pub const GHOSTTY_SGR_ATTR_BLINK: GhosttySgrAttributeTag = GhosttySgrAttributeTag(13);
pub const GHOSTTY_SGR_ATTR_RESET_BLINK: GhosttySgrAttributeTag = GhosttySgrAttributeTag(14);
pub const GHOSTTY_SGR_ATTR_INVERSE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(15);
pub const GHOSTTY_SGR_ATTR_RESET_INVERSE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(16);
pub const GHOSTTY_SGR_ATTR_INVISIBLE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(17);
pub const GHOSTTY_SGR_ATTR_RESET_INVISIBLE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(18);
pub const GHOSTTY_SGR_ATTR_STRIKETHROUGH: GhosttySgrAttributeTag = GhosttySgrAttributeTag(19);
pub const GHOSTTY_SGR_ATTR_RESET_STRIKETHROUGH: GhosttySgrAttributeTag = GhosttySgrAttributeTag(20);
pub const GHOSTTY_SGR_ATTR_DIRECT_COLOR_FG: GhosttySgrAttributeTag = GhosttySgrAttributeTag(21);
pub const GHOSTTY_SGR_ATTR_DIRECT_COLOR_BG: GhosttySgrAttributeTag = GhosttySgrAttributeTag(22);
pub const GHOSTTY_SGR_ATTR_BG_8: GhosttySgrAttributeTag = GhosttySgrAttributeTag(23);
pub const GHOSTTY_SGR_ATTR_FG_8: GhosttySgrAttributeTag = GhosttySgrAttributeTag(24);
pub const GHOSTTY_SGR_ATTR_RESET_FG: GhosttySgrAttributeTag = GhosttySgrAttributeTag(25);
pub const GHOSTTY_SGR_ATTR_RESET_BG: GhosttySgrAttributeTag = GhosttySgrAttributeTag(26);
pub const GHOSTTY_SGR_ATTR_BRIGHT_BG_8: GhosttySgrAttributeTag = GhosttySgrAttributeTag(27);
pub const GHOSTTY_SGR_ATTR_BRIGHT_FG_8: GhosttySgrAttributeTag = GhosttySgrAttributeTag(28);
pub const GHOSTTY_SGR_ATTR_BG_256: GhosttySgrAttributeTag = GhosttySgrAttributeTag(29);
pub const GHOSTTY_SGR_ATTR_FG_256: GhosttySgrAttributeTag = GhosttySgrAttributeTag(30);
pub const GHOSTTY_SGR_ATTR_MAX_VALUE: GhosttySgrAttributeTag = GhosttySgrAttributeTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySgrUnderline(pub i32);
pub const GHOSTTY_SGR_UNDERLINE_NONE: GhosttySgrUnderline = GhosttySgrUnderline(0);
pub const GHOSTTY_SGR_UNDERLINE_SINGLE: GhosttySgrUnderline = GhosttySgrUnderline(1);
pub const GHOSTTY_SGR_UNDERLINE_DOUBLE: GhosttySgrUnderline = GhosttySgrUnderline(2);
pub const GHOSTTY_SGR_UNDERLINE_CURLY: GhosttySgrUnderline = GhosttySgrUnderline(3);
pub const GHOSTTY_SGR_UNDERLINE_DOTTED: GhosttySgrUnderline = GhosttySgrUnderline(4);
pub const GHOSTTY_SGR_UNDERLINE_DASHED: GhosttySgrUnderline = GhosttySgrUnderline(5);
pub const GHOSTTY_SGR_UNDERLINE_MAX_VALUE: GhosttySgrUnderline = GhosttySgrUnderline(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySizeReportStyle(pub i32);
pub const GHOSTTY_SIZE_REPORT_MODE_2048: GhosttySizeReportStyle = GhosttySizeReportStyle(0);
pub const GHOSTTY_SIZE_REPORT_CSI_14_T: GhosttySizeReportStyle = GhosttySizeReportStyle(1);
pub const GHOSTTY_SIZE_REPORT_CSI_16_T: GhosttySizeReportStyle = GhosttySizeReportStyle(2);
pub const GHOSTTY_SIZE_REPORT_CSI_18_T: GhosttySizeReportStyle = GhosttySizeReportStyle(3);
pub const GHOSTTY_SIZE_REPORT_CSI_19_T: GhosttySizeReportStyle = GhosttySizeReportStyle(4);
pub const GHOSTTY_SIZE_REPORT_STYLE_MAX_VALUE: GhosttySizeReportStyle =
    GhosttySizeReportStyle(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySnapshotDecoderData(pub i32);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_INVALID: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(0);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_CONTINUATION_BYTES: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(1);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_SOURCE_OFFSET: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(2);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_PRIMARY: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(3);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_HISTORY_ROWS_ALTERNATE: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(4);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_SCREEN: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(5);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_ROWS: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(6);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_REMAINING: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(7);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_RETAIN_CONTINUATION: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(8);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_COMPRESS_HISTORY: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(9);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGE_STORAGE_LIMIT: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(10);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_KIND: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(11);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_ID: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(12);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_FRAME: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(13);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_PROGRESS_IMAGE_BYTES: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(14);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_PRIMARY: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(15);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_IMAGES_ALTERNATE: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(16);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_PRIMARY: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(17);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_KITTY_PENDING_BYTES_ALTERNATE: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(18);
pub const GHOSTTY_SNAPSHOT_DECODER_DATA_MAX_VALUE: GhosttySnapshotDecoderData =
    GhosttySnapshotDecoderData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySnapshotDecoderOption(pub i32);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_INVALID: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(0);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_CONTINUATION_BYTES: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(1);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_RETAIN_CONTINUATION: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(2);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_COMPRESS_HISTORY: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(3);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_KITTY_IMAGE_STORAGE_LIMIT: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(4);
pub const GHOSTTY_SNAPSHOT_DECODER_OPT_MAX_VALUE: GhosttySnapshotDecoderOption =
    GhosttySnapshotDecoderOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySnapshotDecoderProgressKind(pub i32);
pub const GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_PAGE: GhosttySnapshotDecoderProgressKind =
    GhosttySnapshotDecoderProgressKind(0);
pub const GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_IMAGE: GhosttySnapshotDecoderProgressKind =
    GhosttySnapshotDecoderProgressKind(1);
pub const GHOSTTY_SNAPSHOT_DECODER_PROGRESS_KIND_MAX_VALUE: GhosttySnapshotDecoderProgressKind =
    GhosttySnapshotDecoderProgressKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyStyleColorTag(pub i32);
pub const GHOSTTY_STYLE_COLOR_NONE: GhosttyStyleColorTag = GhosttyStyleColorTag(0);
pub const GHOSTTY_STYLE_COLOR_PALETTE: GhosttyStyleColorTag = GhosttyStyleColorTag(1);
pub const GHOSTTY_STYLE_COLOR_RGB: GhosttyStyleColorTag = GhosttyStyleColorTag(2);
pub const GHOSTTY_STYLE_COLOR_TAG_MAX_VALUE: GhosttyStyleColorTag =
    GhosttyStyleColorTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySysLogLevel(pub i32);
pub const GHOSTTY_SYS_LOG_LEVEL_ERROR: GhosttySysLogLevel = GhosttySysLogLevel(0);
pub const GHOSTTY_SYS_LOG_LEVEL_WARNING: GhosttySysLogLevel = GhosttySysLogLevel(1);
pub const GHOSTTY_SYS_LOG_LEVEL_INFO: GhosttySysLogLevel = GhosttySysLogLevel(2);
pub const GHOSTTY_SYS_LOG_LEVEL_DEBUG: GhosttySysLogLevel = GhosttySysLogLevel(3);
pub const GHOSTTY_SYS_LOG_LEVEL_MAX_VALUE: GhosttySysLogLevel = GhosttySysLogLevel(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttySysOption(pub i32);
pub const GHOSTTY_SYS_OPT_INVALID: GhosttySysOption = GhosttySysOption(0);
pub const GHOSTTY_SYS_OPT_USERDATA: GhosttySysOption = GhosttySysOption(1);
pub const GHOSTTY_SYS_OPT_DECODE_PNG: GhosttySysOption = GhosttySysOption(2);
pub const GHOSTTY_SYS_OPT_LOG: GhosttySysOption = GhosttySysOption(3);
pub const GHOSTTY_SYS_OPT_RANDOM_SECURE: GhosttySysOption = GhosttySysOption(4);
pub const GHOSTTY_SYS_OPT_MAX_VALUE: GhosttySysOption = GhosttySysOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalBoundary(pub i32);
pub const GHOSTTY_TERMINAL_BOUNDARY_GROUND: GhosttyTerminalBoundary = GhosttyTerminalBoundary(1);
pub const GHOSTTY_TERMINAL_BOUNDARY_APC_START: GhosttyTerminalBoundary = GhosttyTerminalBoundary(2);
pub const GHOSTTY_TERMINAL_BOUNDARY_APC_END: GhosttyTerminalBoundary = GhosttyTerminalBoundary(4);
pub const GHOSTTY_TERMINAL_BOUNDARY_DCS_START: GhosttyTerminalBoundary = GhosttyTerminalBoundary(8);
pub const GHOSTTY_TERMINAL_BOUNDARY_DCS_END: GhosttyTerminalBoundary = GhosttyTerminalBoundary(16);
pub const GHOSTTY_TERMINAL_BOUNDARY_OSC_START: GhosttyTerminalBoundary =
    GhosttyTerminalBoundary(32);
pub const GHOSTTY_TERMINAL_BOUNDARY_OSC_END: GhosttyTerminalBoundary = GhosttyTerminalBoundary(64);
pub const GHOSTTY_TERMINAL_BOUNDARY_MAX_VALUE: GhosttyTerminalBoundary =
    GhosttyTerminalBoundary(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalCompressionMode(pub i32);
pub const GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL: GhosttyTerminalCompressionMode =
    GhosttyTerminalCompressionMode(0);
pub const GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL: GhosttyTerminalCompressionMode =
    GhosttyTerminalCompressionMode(1);
pub const GHOSTTY_TERMINAL_COMPRESSION_MODE_MAX_VALUE: GhosttyTerminalCompressionMode =
    GhosttyTerminalCompressionMode(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalCompressionResult(pub i32);
pub const GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED: GhosttyTerminalCompressionResult =
    GhosttyTerminalCompressionResult(0);
pub const GHOSTTY_TERMINAL_COMPRESSION_RESULT_PENDING: GhosttyTerminalCompressionResult =
    GhosttyTerminalCompressionResult(1);
pub const GHOSTTY_TERMINAL_COMPRESSION_RESULT_COMPLETE: GhosttyTerminalCompressionResult =
    GhosttyTerminalCompressionResult(2);
pub const GHOSTTY_TERMINAL_COMPRESSION_RESULT_MAX_VALUE: GhosttyTerminalCompressionResult =
    GhosttyTerminalCompressionResult(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalData(pub i32);
pub const GHOSTTY_TERMINAL_DATA_INVALID: GhosttyTerminalData = GhosttyTerminalData(0);
pub const GHOSTTY_TERMINAL_DATA_COLS: GhosttyTerminalData = GhosttyTerminalData(1);
pub const GHOSTTY_TERMINAL_DATA_ROWS: GhosttyTerminalData = GhosttyTerminalData(2);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_X: GhosttyTerminalData = GhosttyTerminalData(3);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_Y: GhosttyTerminalData = GhosttyTerminalData(4);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_PENDING_WRAP: GhosttyTerminalData = GhosttyTerminalData(5);
pub const GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN: GhosttyTerminalData = GhosttyTerminalData(6);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE: GhosttyTerminalData = GhosttyTerminalData(7);
pub const GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS: GhosttyTerminalData = GhosttyTerminalData(8);
pub const GHOSTTY_TERMINAL_DATA_SCROLLBAR: GhosttyTerminalData = GhosttyTerminalData(9);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_SGR_STYLE: GhosttyTerminalData = GhosttyTerminalData(10);
pub const GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING: GhosttyTerminalData = GhosttyTerminalData(11);
pub const GHOSTTY_TERMINAL_DATA_TITLE: GhosttyTerminalData = GhosttyTerminalData(12);
pub const GHOSTTY_TERMINAL_DATA_PWD: GhosttyTerminalData = GhosttyTerminalData(13);
pub const GHOSTTY_TERMINAL_DATA_TOTAL_ROWS: GhosttyTerminalData = GhosttyTerminalData(14);
pub const GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS: GhosttyTerminalData = GhosttyTerminalData(15);
pub const GHOSTTY_TERMINAL_DATA_WIDTH_PX: GhosttyTerminalData = GhosttyTerminalData(16);
pub const GHOSTTY_TERMINAL_DATA_HEIGHT_PX: GhosttyTerminalData = GhosttyTerminalData(17);
pub const GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND: GhosttyTerminalData = GhosttyTerminalData(18);
pub const GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND: GhosttyTerminalData = GhosttyTerminalData(19);
pub const GHOSTTY_TERMINAL_DATA_COLOR_CURSOR: GhosttyTerminalData = GhosttyTerminalData(20);
pub const GHOSTTY_TERMINAL_DATA_COLOR_PALETTE: GhosttyTerminalData = GhosttyTerminalData(21);
pub const GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND_DEFAULT: GhosttyTerminalData =
    GhosttyTerminalData(22);
pub const GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND_DEFAULT: GhosttyTerminalData =
    GhosttyTerminalData(23);
pub const GHOSTTY_TERMINAL_DATA_COLOR_CURSOR_DEFAULT: GhosttyTerminalData = GhosttyTerminalData(24);
pub const GHOSTTY_TERMINAL_DATA_COLOR_PALETTE_DEFAULT: GhosttyTerminalData =
    GhosttyTerminalData(25);
pub const GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_STORAGE_LIMIT: GhosttyTerminalData =
    GhosttyTerminalData(26);
pub const GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_MEDIUM_FILE: GhosttyTerminalData =
    GhosttyTerminalData(27);
pub const GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_MEDIUM_TEMP_FILE: GhosttyTerminalData =
    GhosttyTerminalData(28);
pub const GHOSTTY_TERMINAL_DATA_KITTY_IMAGE_MEDIUM_SHARED_MEM: GhosttyTerminalData =
    GhosttyTerminalData(29);
pub const GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS: GhosttyTerminalData = GhosttyTerminalData(30);
pub const GHOSTTY_TERMINAL_DATA_SELECTION: GhosttyTerminalData = GhosttyTerminalData(31);
pub const GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE: GhosttyTerminalData = GhosttyTerminalData(32);
pub const GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR: GhosttyTerminalData = GhosttyTerminalData(33);
pub const GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES: GhosttyTerminalData = GhosttyTerminalData(34);
pub const GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES: GhosttyTerminalData = GhosttyTerminalData(35);
pub const GHOSTTY_TERMINAL_DATA_CONTINUATION_MAX_BYTES: GhosttyTerminalData =
    GhosttyTerminalData(36);
pub const GHOSTTY_TERMINAL_DATA_MODE: GhosttyTerminalData = GhosttyTerminalData(37);
pub const GHOSTTY_TERMINAL_DATA_VT_GROUND: GhosttyTerminalData = GhosttyTerminalData(38);
pub const GHOSTTY_TERMINAL_DATA_CURSOR_AT_PROMPT: GhosttyTerminalData = GhosttyTerminalData(39);
pub const GHOSTTY_TERMINAL_DATA_CLIPBOARD_WRITE_MAX_BYTES: GhosttyTerminalData =
    GhosttyTerminalData(40);
pub const GHOSTTY_TERMINAL_DATA_MOUSE_SHAPE: GhosttyTerminalData = GhosttyTerminalData(41);
pub const GHOSTTY_TERMINAL_DATA_MEMORY_USAGE: GhosttyTerminalData = GhosttyTerminalData(42);
pub const GHOSTTY_TERMINAL_DATA_MOUSE_SHIFT_CAPTURE: GhosttyTerminalData = GhosttyTerminalData(43);
pub const GHOSTTY_TERMINAL_DATA_MODIFY_OTHER_KEYS_STATE_2: GhosttyTerminalData =
    GhosttyTerminalData(44);
pub const GHOSTTY_TERMINAL_DATA_MAX_VALUE: GhosttyTerminalData = GhosttyTerminalData(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalOption(pub i32);
pub const GHOSTTY_TERMINAL_OPT_INVALID: GhosttyTerminalOption = GhosttyTerminalOption(0);
pub const GHOSTTY_TERMINAL_OPT_USERDATA: GhosttyTerminalOption = GhosttyTerminalOption(1);
pub const GHOSTTY_TERMINAL_OPT_WRITE_PTY: GhosttyTerminalOption = GhosttyTerminalOption(2);
pub const GHOSTTY_TERMINAL_OPT_BELL: GhosttyTerminalOption = GhosttyTerminalOption(3);
pub const GHOSTTY_TERMINAL_OPT_ENQUIRY: GhosttyTerminalOption = GhosttyTerminalOption(4);
pub const GHOSTTY_TERMINAL_OPT_XTVERSION: GhosttyTerminalOption = GhosttyTerminalOption(5);
pub const GHOSTTY_TERMINAL_OPT_TITLE_CHANGED: GhosttyTerminalOption = GhosttyTerminalOption(6);
pub const GHOSTTY_TERMINAL_OPT_SIZE: GhosttyTerminalOption = GhosttyTerminalOption(7);
pub const GHOSTTY_TERMINAL_OPT_COLOR_SCHEME: GhosttyTerminalOption = GhosttyTerminalOption(8);
pub const GHOSTTY_TERMINAL_OPT_DEVICE_ATTRIBUTES: GhosttyTerminalOption = GhosttyTerminalOption(9);
pub const GHOSTTY_TERMINAL_OPT_TITLE: GhosttyTerminalOption = GhosttyTerminalOption(10);
pub const GHOSTTY_TERMINAL_OPT_PWD: GhosttyTerminalOption = GhosttyTerminalOption(11);
pub const GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND: GhosttyTerminalOption = GhosttyTerminalOption(12);
pub const GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND: GhosttyTerminalOption = GhosttyTerminalOption(13);
pub const GHOSTTY_TERMINAL_OPT_COLOR_CURSOR: GhosttyTerminalOption = GhosttyTerminalOption(14);
pub const GHOSTTY_TERMINAL_OPT_COLOR_PALETTE: GhosttyTerminalOption = GhosttyTerminalOption(15);
pub const GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT: GhosttyTerminalOption =
    GhosttyTerminalOption(16);
pub const GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_FILE: GhosttyTerminalOption =
    GhosttyTerminalOption(17);
pub const GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_TEMP_FILE: GhosttyTerminalOption =
    GhosttyTerminalOption(18);
pub const GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_SHARED_MEM: GhosttyTerminalOption =
    GhosttyTerminalOption(19);
pub const GHOSTTY_TERMINAL_OPT_APC_MAX_BYTES: GhosttyTerminalOption = GhosttyTerminalOption(20);
pub const GHOSTTY_TERMINAL_OPT_APC_MAX_BYTES_KITTY: GhosttyTerminalOption =
    GhosttyTerminalOption(21);
pub const GHOSTTY_TERMINAL_OPT_SELECTION: GhosttyTerminalOption = GhosttyTerminalOption(22);
pub const GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE: GhosttyTerminalOption =
    GhosttyTerminalOption(23);
pub const GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_BLINK: GhosttyTerminalOption =
    GhosttyTerminalOption(24);
pub const GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL: GhosttyTerminalOption = GhosttyTerminalOption(25);
pub const GHOSTTY_TERMINAL_OPT_PWD_CHANGED: GhosttyTerminalOption = GhosttyTerminalOption(26);
pub const GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE: GhosttyTerminalOption = GhosttyTerminalOption(27);
pub const GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES: GhosttyTerminalOption =
    GhosttyTerminalOption(28);
pub const GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES: GhosttyTerminalOption =
    GhosttyTerminalOption(29);
pub const GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION: GhosttyTerminalOption =
    GhosttyTerminalOption(30);
pub const GHOSTTY_TERMINAL_OPT_PROGRESS_REPORT: GhosttyTerminalOption = GhosttyTerminalOption(31);
pub const GHOSTTY_TERMINAL_OPT_CONTINUATION_MAX_BYTES: GhosttyTerminalOption =
    GhosttyTerminalOption(32);
pub const GHOSTTY_TERMINAL_OPT_TITLE_REPORT: GhosttyTerminalOption = GhosttyTerminalOption(33);
pub const GHOSTTY_TERMINAL_OPT_MODE_DEFAULT: GhosttyTerminalOption = GhosttyTerminalOption(34);
pub const GHOSTTY_TERMINAL_OPT_MODE: GhosttyTerminalOption = GhosttyTerminalOption(35);
pub const GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE: GhosttyTerminalOption = GhosttyTerminalOption(36);
pub const GHOSTTY_TERMINAL_OPT_UNKNOWN_MAX_BYTES: GhosttyTerminalOption = GhosttyTerminalOption(37);
pub const GHOSTTY_TERMINAL_OPT_TERMINFO_NAME: GhosttyTerminalOption = GhosttyTerminalOption(38);
pub const GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ: GhosttyTerminalOption = GhosttyTerminalOption(39);
pub const GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE_MAX_BYTES: GhosttyTerminalOption =
    GhosttyTerminalOption(40);
pub const GHOSTTY_TERMINAL_OPT_RESIZE_PULL_SCROLLBACK: GhosttyTerminalOption =
    GhosttyTerminalOption(41);
pub const GHOSTTY_TERMINAL_OPT_RENDER_HOLD: GhosttyTerminalOption = GhosttyTerminalOption(42);
pub const GHOSTTY_TERMINAL_OPT_SEMANTIC_PROMPT: GhosttyTerminalOption = GhosttyTerminalOption(43);
pub const GHOSTTY_TERMINAL_OPT_RESET: GhosttyTerminalOption = GhosttyTerminalOption(44);
pub const GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_REPORT: GhosttyTerminalOption =
    GhosttyTerminalOption(45);
pub const GHOSTTY_TERMINAL_OPT_XT_CHECKSUM_EXTENSION: GhosttyTerminalOption =
    GhosttyTerminalOption(46);
pub const GHOSTTY_TERMINAL_OPT_PROGRAM_STATUS: GhosttyTerminalOption = GhosttyTerminalOption(47);
pub const GHOSTTY_TERMINAL_OPT_RESIZE_WINDOW: GhosttyTerminalOption = GhosttyTerminalOption(48);
pub const GHOSTTY_TERMINAL_OPT_MAX_VALUE: GhosttyTerminalOption = GhosttyTerminalOption(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalProgressState(pub i32);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_REMOVE: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(0);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_SET: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(1);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_ERROR: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(2);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_INDETERMINATE: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(3);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_PAUSE: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(4);
pub const GHOSTTY_TERMINAL_PROGRESS_STATE_MAX_VALUE: GhosttyTerminalProgressState =
    GhosttyTerminalProgressState(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalResizeWindowTag(pub i32);
pub const GHOSTTY_TERMINAL_RESIZE_WINDOW_GRID: GhosttyTerminalResizeWindowTag =
    GhosttyTerminalResizeWindowTag(0);
pub const GHOSTTY_TERMINAL_RESIZE_WINDOW_MAX_VALUE: GhosttyTerminalResizeWindowTag =
    GhosttyTerminalResizeWindowTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalScreen(pub i32);
pub const GHOSTTY_TERMINAL_SCREEN_PRIMARY: GhosttyTerminalScreen = GhosttyTerminalScreen(0);
pub const GHOSTTY_TERMINAL_SCREEN_ALTERNATE: GhosttyTerminalScreen = GhosttyTerminalScreen(1);
pub const GHOSTTY_TERMINAL_SCREEN_MAX_VALUE: GhosttyTerminalScreen =
    GhosttyTerminalScreen(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalScrollViewportTag(pub i32);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(0);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(1);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(2);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(3);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA_PROMPT: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(4);
pub const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_MAX_VALUE: GhosttyTerminalScrollViewportTag =
    GhosttyTerminalScrollViewportTag(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalStringEnd(pub i32);
pub const GHOSTTY_TERMINAL_STRING_END_ST_ESC: GhosttyTerminalStringEnd =
    GhosttyTerminalStringEnd(0);
pub const GHOSTTY_TERMINAL_STRING_END_ST_C1: GhosttyTerminalStringEnd = GhosttyTerminalStringEnd(1);
pub const GHOSTTY_TERMINAL_STRING_END_CANCELLED: GhosttyTerminalStringEnd =
    GhosttyTerminalStringEnd(2);
pub const GHOSTTY_TERMINAL_STRING_END_ABORTED: GhosttyTerminalStringEnd =
    GhosttyTerminalStringEnd(3);
pub const GHOSTTY_TERMINAL_STRING_END_BEL: GhosttyTerminalStringEnd = GhosttyTerminalStringEnd(4);
pub const GHOSTTY_TERMINAL_STRING_END_MAX_VALUE: GhosttyTerminalStringEnd =
    GhosttyTerminalStringEnd(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalStringIntroducer(pub i32);
pub const GHOSTTY_TERMINAL_STRING_INTRODUCER_ESC: GhosttyTerminalStringIntroducer =
    GhosttyTerminalStringIntroducer(0);
pub const GHOSTTY_TERMINAL_STRING_INTRODUCER_C1: GhosttyTerminalStringIntroducer =
    GhosttyTerminalStringIntroducer(1);
pub const GHOSTTY_TERMINAL_STRING_INTRODUCER_MAX_VALUE: GhosttyTerminalStringIntroducer =
    GhosttyTerminalStringIntroducer(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalStringKind(pub i32);
pub const GHOSTTY_TERMINAL_STRING_KIND_APC: GhosttyTerminalStringKind =
    GhosttyTerminalStringKind(0);
pub const GHOSTTY_TERMINAL_STRING_KIND_DCS: GhosttyTerminalStringKind =
    GhosttyTerminalStringKind(1);
pub const GHOSTTY_TERMINAL_STRING_KIND_OSC: GhosttyTerminalStringKind =
    GhosttyTerminalStringKind(2);
pub const GHOSTTY_TERMINAL_STRING_KIND_MAX_VALUE: GhosttyTerminalStringKind =
    GhosttyTerminalStringKind(2147483647);

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GhosttyTerminalUnknownSequenceTag(pub i32);
pub const GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_APC: GhosttyTerminalUnknownSequenceTag =
    GhosttyTerminalUnknownSequenceTag(0);
pub const GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC: GhosttyTerminalUnknownSequenceTag =
    GhosttyTerminalUnknownSequenceTag(1);
pub const GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_MAX_VALUE: GhosttyTerminalUnknownSequenceTag =
    GhosttyTerminalUnknownSequenceTag(2147483647);

// ---- Callback function pointers ----
pub type GhosttyAllocatorAllocFn =
    unsafe extern "C" fn(*mut c_void, usize, u8, usize) -> *mut c_void;
pub type GhosttyAllocatorFreeFn = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize);
pub type GhosttyAllocatorRemapFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize, usize) -> *mut c_void;
pub type GhosttyAllocatorResizeFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize, usize) -> bool;
pub type GhosttyClipboardReadReplyFn =
    unsafe extern "C" fn(*const GhosttyClipboardRead, *const GhosttyClipboardReadReply);
pub type GhosttyClipboardWriteReplyFn =
    unsafe extern "C" fn(*const GhosttyClipboardWrite, *const GhosttyClipboardWriteReply);
pub type GhosttyMimeReaderFn =
    unsafe extern "C" fn(*mut c_void, GhosttyString, GhosttyWriter) -> bool;
pub type GhosttyReaderFn = unsafe extern "C" fn(*mut c_void, *mut u8, usize, *mut u64) -> bool;
pub type GhosttySysDecodePngFn = unsafe extern "C" fn(
    *mut c_void,
    *const GhosttyAllocator,
    *const u8,
    usize,
    *mut GhosttySysImage,
) -> bool;
pub type GhosttySysLogFn =
    unsafe extern "C" fn(*mut c_void, GhosttySysLogLevel, *const u8, usize, *const u8, usize);
pub type GhosttySysRandomSecureFn = unsafe extern "C" fn(*mut c_void, *mut u8, usize) -> bool;
pub type GhosttyTerminalBellFn = unsafe extern "C" fn(GhosttyTerminal, *mut c_void);
pub type GhosttyTerminalClipboardReadFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyClipboardRead);
pub type GhosttyTerminalClipboardWriteFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyClipboardWrite);
pub type GhosttyTerminalColorSchemeFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *mut GhosttyColorScheme) -> bool;
pub type GhosttyTerminalDesktopNotificationFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalDesktopNotification);
pub type GhosttyTerminalDeviceAttributesFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *mut GhosttyDeviceAttributes) -> bool;
pub type GhosttyTerminalEnquiryFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void) -> GhosttyString;
pub type GhosttyTerminalProgramStatusFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalProgramStatus);
pub type GhosttyTerminalProgressReportFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalProgressReport);
pub type GhosttyTerminalPwdChangedFn = unsafe extern "C" fn(GhosttyTerminal, *mut c_void);
pub type GhosttyTerminalRenderHoldFn = unsafe extern "C" fn(GhosttyTerminal, *mut c_void, bool);
pub type GhosttyTerminalResetFn = unsafe extern "C" fn(GhosttyTerminal, *mut c_void);
pub type GhosttyTerminalResizeWindowFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalResizeWindow);
pub type GhosttyTerminalSemanticPromptFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalSemanticPrompt);
pub type GhosttyTerminalSizeFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *mut GhosttySizeReportSize) -> bool;
pub type GhosttyTerminalTitleChangedFn = unsafe extern "C" fn(GhosttyTerminal, *mut c_void);
pub type GhosttyTerminalUnknownSequenceFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const GhosttyTerminalUnknownSequence);
pub type GhosttyTerminalWritePtyFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void, *const u8, usize);
pub type GhosttyTerminalXtversionFn =
    unsafe extern "C" fn(GhosttyTerminal, *mut c_void) -> GhosttyString;
pub type GhosttyWriterFn = unsafe extern "C" fn(*mut c_void, *const u8, usize) -> bool;

// ---- Unions ----
#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyPointValue {
    pub coordinate: GhosttyPointCoordinate,
    pub _padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttySgrAttributeValue {
    pub unknown: GhosttySgrUnknown,
    pub underline: GhosttySgrUnderline,
    pub underline_color: GhosttyColorRgb,
    pub underline_color_256: GhosttyColorPaletteIndex,
    pub direct_color_fg: GhosttyColorRgb,
    pub direct_color_bg: GhosttyColorRgb,
    pub bg_8: GhosttyColorPaletteIndex,
    pub fg_8: GhosttyColorPaletteIndex,
    pub bright_bg_8: GhosttyColorPaletteIndex,
    pub bright_fg_8: GhosttyColorPaletteIndex,
    pub bg_256: GhosttyColorPaletteIndex,
    pub fg_256: GhosttyColorPaletteIndex,
    pub _padding: [u64; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyStyleColorValue {
    pub palette: GhosttyColorPaletteIndex,
    pub rgb: GhosttyColorRgb,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyTerminalResizeWindowValue {
    pub grid: GhosttyTerminalResizeWindowGrid,
    pub _padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyTerminalScrollViewportValue {
    pub delta: isize,
    pub row: usize,
    pub delta_prompt: isize,
    pub _padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyTerminalUnknownSequenceValue {
    pub apc: GhosttyTerminalUnknownStringSequence,
    pub osc: GhosttyTerminalUnknownOscSequence,
    pub _padding: [u64; 16],
}

// ---- Structs ----
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyAllocator {
    pub ctx: *mut c_void,
    pub vtable: *const GhosttyAllocatorVtable,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyAllocatorVtable {
    pub alloc: Option<GhosttyAllocatorAllocFn>,
    pub resize: Option<GhosttyAllocatorResizeFn>,
    pub remap: Option<GhosttyAllocatorRemapFn>,
    pub free: Option<GhosttyAllocatorFreeFn>,
    pub reserved: [*mut c_void; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyBuffer {
    pub ptr: *mut u8,
    pub cap: usize,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyCellsView {
    pub ptr: *const GhosttyCell,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyClipboardContent {
    pub mime: GhosttyString,
    pub data: GhosttyString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyClipboardRead {
    pub location: GhosttyClipboardLocation,
    pub mimes: *const GhosttyString,
    pub mimes_len: usize,
    pub list: bool,
    pub name: GhosttyString,
    pub granted: bool,
    pub can_remember: bool,
    pub ctx: *const c_void,
    pub reply: Option<GhosttyClipboardReadReplyFn>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyClipboardReadReply {
    pub size: usize,
    pub result: GhosttyClipboardReadResult,
    pub contents: *const GhosttyClipboardContent,
    pub contents_len: usize,
    pub available: *const GhosttyString,
    pub available_len: usize,
    pub remember: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyClipboardWrite {
    pub location: GhosttyClipboardLocation,
    pub contents: *const GhosttyClipboardContent,
    pub contents_len: usize,
    pub name: GhosttyString,
    pub granted: bool,
    pub can_remember: bool,
    pub ctx: *const c_void,
    pub reply: Option<GhosttyClipboardWriteReplyFn>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyClipboardWriteReply {
    pub size: usize,
    pub result: GhosttyClipboardWriteResult,
    pub remember: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyCodepointBuffer {
    pub ptr: *mut u32,
    pub cap: usize,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyCodepoints {
    pub ptr: *const u32,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyColorPaletteMask {
    pub bits: [u64; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyColorRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyColorX11Entry {
    pub name: *const u8,
    pub color: GhosttyColorRgb,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyDeviceAttributes {
    pub primary: GhosttyDeviceAttributesPrimary,
    pub secondary: GhosttyDeviceAttributesSecondary,
    pub tertiary: GhosttyDeviceAttributesTertiary,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyDeviceAttributesPrimary {
    pub conformance_level: u16,
    pub features: [u16; 64],
    pub num_features: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyDeviceAttributesSecondary {
    pub device_type: u16,
    pub firmware_version: u16,
    pub rom_cartridge: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyDeviceAttributesTertiary {
    pub unit_id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyGridRef {
    pub node: *mut c_void,
    pub x: u16,
    pub y: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyKeyEventWin32 {
    pub virtual_key: u16,
    pub scan_code: u16,
    pub extended: bool,
    pub has_unicode_char: bool,
    pub unicode_char: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyKittyGraphicsPlacementRenderInfo {
    pub size: usize,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub grid_cols: u32,
    pub grid_rows: u32,
    pub viewport_col: i32,
    pub viewport_row: i32,
    pub viewport_visible: bool,
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyMimeReader {
    pub read: Option<GhosttyMimeReaderFn>,
    pub userdata: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyMouseEncoderSize {
    pub size: usize,
    pub screen_width: u32,
    pub screen_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub padding_top: u32,
    pub padding_bottom: u32,
    pub padding_right: u32,
    pub padding_left: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyMousePosition {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyPaste {
    pub size: usize,
    pub location: GhosttyClipboardLocation,
    pub source: GhosttyPasteSource,
    pub mimes: *const GhosttyString,
    pub mimes_len: usize,
    pub reader: GhosttyMimeReader,
    pub allow_unsafe: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyPoint {
    pub tag: GhosttyPointTag,
    pub value: GhosttyPointValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyPointCoordinate {
    pub x: u16,
    pub y: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyReader {
    pub read: Option<GhosttyReaderFn>,
    pub userdata: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyRenderStateColors {
    pub size: usize,
    pub background: GhosttyColorRgb,
    pub foreground: GhosttyColorRgb,
    pub cursor: GhosttyColorRgb,
    pub cursor_has_value: bool,
    pub palette: [GhosttyColorRgb; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyRenderStateCursor {
    pub size: usize,
    pub viewport_has_value: bool,
    pub viewport_x: u16,
    pub viewport_y: u16,
    pub wide_tail: bool,
    pub visible: bool,
    pub blinking: bool,
    pub password_input: bool,
    pub visual_style: GhosttyCursorStyle,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyRenderStateOverscan {
    pub above: u16,
    pub below: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyRenderStateRowId {
    pub bits: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyRenderStateRowSelection {
    pub size: usize,
    pub start_x: u16,
    pub end_x: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySelection {
    pub start: GhosttyGridRef,
    pub end: GhosttyGridRef,
    pub rectangle: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySelectionBuffer {
    pub ptr: *mut GhosttySelection,
    pub cap: usize,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySelectionGestureBehaviors {
    pub single_click: GhosttySelectionGestureBehavior,
    pub double_click: GhosttySelectionGestureBehavior,
    pub triple_click: GhosttySelectionGestureBehavior,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySelectionGestureGeometry {
    pub columns: u32,
    pub cell_width: u32,
    pub padding_left: u32,
    pub screen_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySgrAttribute {
    pub tag: GhosttySgrAttributeTag,
    pub value: GhosttySgrAttributeValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySgrUnknown {
    pub full_ptr: *const u16,
    pub full_len: usize,
    pub partial_ptr: *const u16,
    pub partial_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySizeReportSize {
    pub rows: u16,
    pub columns: u16,
    pub cell_width: u32,
    pub cell_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyString {
    pub ptr: *const u8,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyStyle {
    pub fg_color: GhosttyStyleColor,
    pub bg_color: GhosttyStyleColor,
    pub underline_color: GhosttyStyleColor,
    pub flags: GhosttyStyleFlags,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyStyleColor {
    pub tag: u8,
    pub value: GhosttyStyleColorValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySurfacePosition {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttySysImage {
    pub width: u32,
    pub height: u32,
    pub data: *mut u8,
    pub data_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalDesktopNotification {
    pub title: GhosttyString,
    pub body: GhosttyString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalMemoryUsage {
    pub size: usize,
    pub compression_supported: bool,
    pub primary_pages: u64,
    pub primary_virtual_bytes: u64,
    pub primary_resident_bytes: u64,
    pub primary_compressed_pages: u64,
    pub primary_compressed_bytes: u64,
    pub primary_image_bytes: u64,
    pub alternate_pages: u64,
    pub alternate_virtual_bytes: u64,
    pub alternate_resident_bytes: u64,
    pub alternate_compressed_pages: u64,
    pub alternate_compressed_bytes: u64,
    pub alternate_image_bytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalModeConfig {
    pub mode: GhosttyMode,
    pub value: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalProgramStatus {
    pub state: GhosttyProgramStatusState,
    pub kind: GhosttyProgramStatusKind,
    pub progress: i8,
    pub id: GhosttyString,
    pub app: GhosttyString,
    pub title: GhosttyString,
    pub message: GhosttyString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalProgressReport {
    pub state: GhosttyTerminalProgressState,
    pub progress: i8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalResizeWindow {
    pub tag: GhosttyTerminalResizeWindowTag,
    pub value: GhosttyTerminalResizeWindowValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalResizeWindowGrid {
    pub rows: u16,
    pub columns: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalScrollViewport {
    pub tag: GhosttyTerminalScrollViewportTag,
    pub value: GhosttyTerminalScrollViewportValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalSelectLineOptions {
    pub size: usize,
    pub r#ref: GhosttyGridRef,
    pub whitespace: *const u32,
    pub whitespace_len: usize,
    pub semantic_prompt_boundary: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalSelectWordBetweenOptions {
    pub size: usize,
    pub start: GhosttyGridRef,
    pub end: GhosttyGridRef,
    pub boundary_codepoints: *const u32,
    pub boundary_codepoints_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalSelectWordOptions {
    pub size: usize,
    pub r#ref: GhosttyGridRef,
    pub boundary_codepoints: *const u32,
    pub boundary_codepoints_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalSemanticPrompt {
    pub kind: GhosttySemanticPromptKind,
    pub prompt_kind: GhosttySemanticPromptPromptKind,
    pub has_exit_code: bool,
    pub exit_code: i32,
    pub command: GhosttyString,
    pub error: GhosttyString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalUnknownOscSequence {
    pub truncated: bool,
    pub content: GhosttyString,
    pub terminator: GhosttyOscTerminator,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalUnknownSequence {
    pub tag: GhosttyTerminalUnknownSequenceTag,
    pub value: GhosttyTerminalUnknownSequenceValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalUnknownStringSequence {
    pub truncated: bool,
    pub content: GhosttyString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalWriteStop {
    pub size: usize,
    pub consumed: usize,
    pub reached: u32,
    pub kind: GhosttyTerminalStringKind,
    pub introducer: GhosttyTerminalStringIntroducer,
    pub end: GhosttyTerminalStringEnd,
    pub byte: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyWriter {
    pub write: Option<GhosttyWriterFn>,
    pub userdata: *mut c_void,
}

// ---- Bitmask constants ----
pub const GHOSTTY_FORMATTER_EXTRA_PALETTE: u32 = 1 << 0;
pub const GHOSTTY_FORMATTER_EXTRA_MODES: u32 = 1 << 1;
pub const GHOSTTY_FORMATTER_EXTRA_SCROLLING_REGION: u32 = 1 << 2;
pub const GHOSTTY_FORMATTER_EXTRA_TABSTOPS: u32 = 1 << 3;
pub const GHOSTTY_FORMATTER_EXTRA_PWD: u32 = 1 << 4;
pub const GHOSTTY_FORMATTER_EXTRA_KEYBOARD: u32 = 1 << 5;
pub const GHOSTTY_FORMATTER_EXTRA_CURSOR: u32 = 1 << 6;
pub const GHOSTTY_FORMATTER_EXTRA_STYLE: u32 = 1 << 7;
pub const GHOSTTY_FORMATTER_EXTRA_HYPERLINK: u32 = 1 << 8;
pub const GHOSTTY_FORMATTER_EXTRA_PROTECTION: u32 = 1 << 9;
pub const GHOSTTY_FORMATTER_EXTRA_KITTY_KEYBOARD: u32 = 1 << 10;
pub const GHOSTTY_FORMATTER_EXTRA_CHARSETS: u32 = 1 << 11;
pub const GHOSTTY_FORMATTER_EXTRAS_NONE: u32 = 0;
pub const GHOSTTY_FORMATTER_EXTRAS_ALL: u32 = 0xFFF;
pub const GHOSTTY_FORMATTER_EXTRAS_DEFAULT: u32 = GHOSTTY_FORMATTER_EXTRA_PALETTE
    | GHOSTTY_FORMATTER_EXTRA_STYLE
    | GHOSTTY_FORMATTER_EXTRA_HYPERLINK;

pub const GHOSTTY_STYLE_FLAG_BOLD: u16 = 1 << 0;
pub const GHOSTTY_STYLE_FLAG_ITALIC: u16 = 1 << 1;
pub const GHOSTTY_STYLE_FLAG_FAINT: u16 = 1 << 2;
pub const GHOSTTY_STYLE_FLAG_BLINK: u16 = 1 << 3;
pub const GHOSTTY_STYLE_FLAG_INVERSE: u16 = 1 << 4;
pub const GHOSTTY_STYLE_FLAG_INVISIBLE: u16 = 1 << 5;
pub const GHOSTTY_STYLE_FLAG_STRIKETHROUGH: u16 = 1 << 6;
pub const GHOSTTY_STYLE_FLAG_OVERLINE: u16 = 1 << 7;
pub const GHOSTTY_STYLE_UNDERLINE_SHIFT: u16 = 8;
pub const GHOSTTY_STYLE_UNDERLINE_MASK: u16 = 0x7 << GHOSTTY_STYLE_UNDERLINE_SHIFT;
