//! Keyboard event types and terminal key encoder (legacy, xterm modifyOtherKeys,
//! fixterms CSI u, Kitty keyboard protocol, and win32-input-mode).
//!
//! Translated from Ghostty's `src/input/{key,key_mods,function_keys,kitty,win32,key_encode}.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::Mode;
use crate::grid::Terminal;
pub use crate::key_table::{KEY_COUNT, Key};
use crate::mouse::mod_bits;

/// Kitty keyboard protocol flag bits (matches `GhosttyKittyKeyFlags` / `u5`).
pub mod kitty_key_bits {
    pub const DISAMBIGUATE: u8 = 1 << 0;
    pub const REPORT_EVENTS: u8 = 1 << 1;
    pub const REPORT_ALTERNATES: u8 = 1 << 2;
    pub const REPORT_ALL: u8 = 1 << 3;
    pub const REPORT_ASSOCIATED: u8 = 1 << 4;
    pub const MASK: u8 = 0x1F;
}

/// Mask of the 4 standard binding modifiers (Shift | Ctrl | Alt | Super).
const BINDING_MOD_MASK: u16 = mod_bits::SHIFT | mod_bits::CTRL | mod_bits::ALT | mod_bits::SUPER;

/// Key event action (matches `GhosttyKeyAction`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyAction {
    Release = 0,
    #[default]
    Press = 1,
    Repeat = 2,
}

impl KeyAction {
    pub const fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Release),
            1 => Some(Self::Press),
            2 => Some(Self::Repeat),
            _ => None,
        }
    }
}

/// How macOS Option key is treated as Alt (matches `GhosttyOptionAsAlt`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionAsAlt {
    #[default]
    False = 0,
    True = 1,
    Left = 2,
    Right = 3,
}

impl OptionAsAlt {
    pub const fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::False),
            1 => Some(Self::True),
            2 => Some(Self::Left),
            3 => Some(Self::Right),
            _ => None,
        }
    }
}

/// Optional Windows layout-aware key metadata (matches `GhosttyKeyEventWin32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyWin32 {
    pub virtual_key: u16,
    pub scan_code: u16,
    pub extended: bool,
    pub has_unicode_char: bool,
    pub unicode_char: u16,
}

/// Normalized key input event for terminal encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent<'a> {
    pub action: KeyAction,
    pub key: Key,
    pub mods: u16,
    pub consumed_mods: u16,
    pub composing: bool,
    pub utf8: &'a [u8],
    pub unshifted_codepoint: u32,
    pub win32: KeyWin32,
}

impl Default for KeyEvent<'static> {
    fn default() -> Self {
        Self {
            action: KeyAction::Press,
            key: Key::Unidentified,
            mods: 0,
            consumed_mods: 0,
            composing: false,
            utf8: b"",
            unshifted_codepoint: 0,
            win32: KeyWin32::default(),
        }
    }
}

impl KeyEvent<'_> {
    #[inline]
    pub fn effective_mods(&self) -> u16 {
        if self.utf8.is_empty() {
            self.mods
        } else {
            self.mods & !self.consumed_mods
        }
    }
}

/// Options controlling key encoding behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyEncoderOptions {
    pub cursor_key_application: bool,
    pub keypad_key_application: bool,
    pub backarrow_key_mode: bool,
    pub ignore_keypad_with_numlock: bool,
    pub alt_esc_prefix: bool,
    pub modify_other_keys_state_2: bool,
    pub kitty_flags: u8,
    pub macos_option_as_alt: OptionAsAlt,
    pub win32_input: bool,
}

impl KeyEncoderOptions {
    /// Populate encoder options from a [`Terminal`]'s live mode/protocol state.
    pub fn from_terminal(t: &Terminal) -> Self {
        Self {
            alt_esc_prefix: t.get_mode(Mode::AltEscPrefix),
            cursor_key_application: t.get_mode(Mode::CursorKeys),
            keypad_key_application: t.get_mode(Mode::KeypadKeys),
            backarrow_key_mode: t.get_mode(Mode::BackarrowKeyMode),
            ignore_keypad_with_numlock: t.get_mode(Mode::IgnoreKeypadWithNumlock),
            modify_other_keys_state_2: t.modify_other_keys_2(),
            kitty_flags: t.kitty_keyboard_flags() & kitty_key_bits::MASK,
            macos_option_as_alt: OptionAsAlt::False,
            win32_input: false,
        }
    }
}

impl Key {
    /// Base printable Unicode codepoint on a US layout (matches Ghostty `Key.codepoint`).
    pub const fn codepoint(self) -> Option<u32> {
        let v = self as i32;
        let a = Key::KeyA as i32;
        let z = Key::KeyZ as i32;
        if v >= a && v <= z {
            return Some((b'a' + (v - a) as u8) as u32);
        }
        let d0 = Key::Digit0 as i32;
        let d9 = Key::Digit9 as i32;
        if v >= d0 && v <= d9 {
            return Some((b'0' + (v - d0) as u8) as u32);
        }
        let n0 = Key::Numpad0 as i32;
        let n9 = Key::Numpad9 as i32;
        if v >= n0 && v <= n9 {
            return Some((b'0' + (v - n0) as u8) as u32);
        }
        match self {
            Self::Semicolon => Some(';' as u32),
            Self::Space => Some(' ' as u32),
            Self::Quote => Some('\'' as u32),
            Self::Comma => Some(',' as u32),
            Self::Backquote => Some('`' as u32),
            Self::Period => Some('.' as u32),
            Self::Slash => Some('/' as u32),
            Self::Minus => Some('-' as u32),
            Self::Equal => Some('=' as u32),
            Self::BracketLeft => Some('[' as u32),
            Self::BracketRight => Some(']' as u32),
            Self::Backslash => Some('\\' as u32),
            Self::Tab => Some('\t' as u32),
            Self::NumpadDecimal => Some('.' as u32),
            Self::NumpadDivide => Some('/' as u32),
            Self::NumpadMultiply => Some('*' as u32),
            Self::NumpadSubtract => Some('-' as u32),
            Self::NumpadAdd => Some('+' as u32),
            Self::NumpadEqual => Some('=' as u32),
            _ => None,
        }
    }
}

#[inline]
const fn is_control(cp: u32) -> bool {
    cp < 0x20 || cp == 0x7F
}

#[inline]
const fn is_control_utf8(bytes: &[u8]) -> bool {
    bytes.len() == 1 && is_control(bytes[0] as u32)
}

#[inline]
const fn is_macos_target() -> bool {
    cfg!(target_os = "macos")
}

#[inline]
const fn is_darwin_target() -> bool {
    cfg!(any(target_os = "macos", target_os = "ios"))
}

/// Encode `event` according to `opts`, appending bytes to `out`.
pub fn encode_into(event: &KeyEvent<'_>, opts: &KeyEncoderOptions, out: &mut Vec<u8>) {
    if (opts.kitty_flags & kitty_key_bits::MASK) != 0 {
        encode_kitty(event, opts, out);
        return;
    }
    if opts.win32_input {
        encode_win32(event, opts, out);
        return;
    }
    encode_legacy(event, opts, out);
}

/// Encode `event` according to `opts` into a newly allocated byte vector.
pub fn encode(event: &KeyEvent<'_>, opts: &KeyEncoderOptions) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(event, opts, &mut out);
    out
}

// ===========================================================================
// Kitty keyboard protocol
// ===========================================================================

#[derive(Clone, Copy)]
struct KittyEntry {
    code: u32,
    final_byte: u8,
    modifier: bool,
}

const fn kitty_entry(k: Key) -> Option<KittyEntry> {
    let (code, final_byte, modifier) = match k {
        Key::Escape => (27, b'u', false),
        Key::Enter => (13, b'u', false),
        Key::Tab => (9, b'u', false),
        Key::Backspace => (127, b'u', false),
        Key::Insert => (2, b'~', false),
        Key::Delete => (3, b'~', false),
        Key::ArrowLeft => (1, b'D', false),
        Key::ArrowRight => (1, b'C', false),
        Key::ArrowUp => (1, b'A', false),
        Key::ArrowDown => (1, b'B', false),
        Key::PageUp => (5, b'~', false),
        Key::PageDown => (6, b'~', false),
        Key::Home => (1, b'H', false),
        Key::End => (1, b'F', false),
        Key::CapsLock => (57358, b'u', true),
        Key::ScrollLock => (57359, b'u', false),
        Key::NumLock => (57360, b'u', true),
        Key::PrintScreen => (57361, b'u', false),
        Key::Pause => (57362, b'u', false),
        Key::F1 => (1, b'P', false),
        Key::F2 => (1, b'Q', false),
        Key::F3 => (13, b'~', false),
        Key::F4 => (1, b'S', false),
        Key::F5 => (15, b'~', false),
        Key::F6 => (17, b'~', false),
        Key::F7 => (18, b'~', false),
        Key::F8 => (19, b'~', false),
        Key::F9 => (20, b'~', false),
        Key::F10 => (21, b'~', false),
        Key::F11 => (23, b'~', false),
        Key::F12 => (24, b'~', false),
        Key::F13 => (57376, b'u', false),
        Key::F14 => (57377, b'u', false),
        Key::F15 => (57378, b'u', false),
        Key::F16 => (57379, b'u', false),
        Key::F17 => (57380, b'u', false),
        Key::F18 => (57381, b'u', false),
        Key::F19 => (57382, b'u', false),
        Key::F20 => (57383, b'u', false),
        Key::F21 => (57384, b'u', false),
        Key::F22 => (57385, b'u', false),
        Key::F23 => (57386, b'u', false),
        Key::F24 => (57387, b'u', false),
        Key::F25 => (57388, b'u', false),
        Key::Numpad0 => (57399, b'u', false),
        Key::Numpad1 => (57400, b'u', false),
        Key::Numpad2 => (57401, b'u', false),
        Key::Numpad3 => (57402, b'u', false),
        Key::Numpad4 => (57403, b'u', false),
        Key::Numpad5 => (57404, b'u', false),
        Key::Numpad6 => (57405, b'u', false),
        Key::Numpad7 => (57406, b'u', false),
        Key::Numpad8 => (57407, b'u', false),
        Key::Numpad9 => (57408, b'u', false),
        Key::NumpadDecimal => (57409, b'u', false),
        Key::NumpadDivide => (57410, b'u', false),
        Key::NumpadMultiply => (57411, b'u', false),
        Key::NumpadSubtract => (57412, b'u', false),
        Key::NumpadAdd => (57413, b'u', false),
        Key::NumpadEnter => (57414, b'u', false),
        Key::NumpadEqual => (57415, b'u', false),
        Key::NumpadSeparator => (57416, b'u', false),
        Key::NumpadLeft => (57417, b'u', false),
        Key::NumpadRight => (57418, b'u', false),
        Key::NumpadUp => (57419, b'u', false),
        Key::NumpadDown => (57420, b'u', false),
        Key::NumpadPageUp => (57421, b'u', false),
        Key::NumpadPageDown => (57422, b'u', false),
        Key::NumpadHome => (57423, b'u', false),
        Key::NumpadEnd => (57424, b'u', false),
        Key::NumpadInsert => (57425, b'u', false),
        Key::NumpadDelete => (57426, b'u', false),
        Key::NumpadBegin => (57427, b'u', false),
        Key::ShiftLeft => (57441, b'u', true),
        Key::ShiftRight => (57447, b'u', true),
        Key::ControlLeft => (57442, b'u', true),
        Key::ControlRight => (57448, b'u', true),
        Key::MetaLeft => (57444, b'u', true),
        Key::MetaRight => (57450, b'u', true),
        Key::AltLeft => (57443, b'u', true),
        Key::AltRight => (57449, b'u', true),
        _ => return None,
    };
    Some(KittyEntry {
        code,
        final_byte,
        modifier,
    })
}

fn kitty_mods_bits(mods: u16) -> u8 {
    let mut out = 0u8;
    if (mods & mod_bits::SHIFT) != 0 {
        out |= 1 << 0;
    }
    if (mods & mod_bits::ALT) != 0 {
        out |= 1 << 1;
    }
    if (mods & mod_bits::CTRL) != 0 {
        out |= 1 << 2;
    }
    if (mods & mod_bits::SUPER) != 0 {
        out |= 1 << 3;
    }
    if (mods & mod_bits::CAPS_LOCK) != 0 {
        out |= 1 << 6;
    }
    if (mods & mod_bits::NUM_LOCK) != 0 {
        out |= 1 << 7;
    }
    out
}

fn encode_kitty(event: &KeyEvent<'_>, opts: &KeyEncoderOptions, out: &mut Vec<u8>) {
    let flags = opts.kitty_flags & kitty_key_bits::MASK;
    let report_events = (flags & kitty_key_bits::REPORT_EVENTS) != 0;
    let report_alternates = (flags & kitty_key_bits::REPORT_ALTERNATES) != 0;
    let report_all = (flags & kitty_key_bits::REPORT_ALL) != 0;
    let report_associated = (flags & kitty_key_bits::REPORT_ASSOCIATED) != 0;

    if event.action == KeyAction::Release {
        if !report_events {
            return;
        }
        if !report_all && matches!(event.key, Key::Enter | Key::Backspace | Key::Tab) {
            return;
        }
    }

    let all_mods = event.mods;
    let binding_mods = event.effective_mods() & BINDING_MOD_MASK;

    let entry_opt = kitty_entry(event.key).or(if event.unshifted_codepoint > 0 {
        Some(KittyEntry {
            code: event.unshifted_codepoint,
            final_byte: b'u',
            modifier: false,
        })
    } else {
        None
    });

    if event.composing {
        if !entry_opt.is_some_and(|e| e.modifier) {
            return;
        }
    } else {
        if !event.utf8.is_empty() && !is_control_utf8(event.utf8) {
            match event.key {
                Key::Backspace => return,
                Key::Enter => {
                    out.extend_from_slice(event.utf8);
                    return;
                }
                _ => {}
            }
        }

        if !report_all {
            if binding_mods == 0 {
                match event.key {
                    Key::Enter => {
                        out.push(b'\r');
                        return;
                    }
                    Key::Tab => {
                        out.push(b'\t');
                        return;
                    }
                    Key::Backspace => {
                        out.push(0x7F);
                        return;
                    }
                    _ => {}
                }
            }

            if !event.utf8.is_empty()
                && binding_mods == 0
                && event.action != KeyAction::Release
                && let Ok(s) = core::str::from_utf8(event.utf8)
                && !s.chars().any(|c| is_control(c as u32))
            {
                out.extend_from_slice(event.utf8);
                return;
            }
        }
    }

    let Some(entry) = entry_opt else {
        if event.action != KeyAction::Release && !event.utf8.is_empty() {
            out.extend_from_slice(event.utf8);
        }
        return;
    };

    if entry.modifier && !report_all {
        return;
    }

    let kmods = kitty_mods_bits(all_mods);
    let mods_seq = u16::from(kmods) + 1;
    let ev_code: u8 = if report_events {
        match event.action {
            KeyAction::Press => 1,
            KeyAction::Repeat => 2,
            KeyAction::Release => 3,
        }
    } else {
        0
    };

    let mut alt_shifted: Option<u32> = None;
    let mut alt_base: Option<u32> = None;
    if report_alternates
        && !is_control(entry.code)
        && let Ok(s) = core::str::from_utf8(event.utf8)
    {
        let mut chars = s.chars();
        if let Some(ch1) = chars.next() {
            let cp1 = ch1 as u32;
            if cp1 != entry.code && (kmods & 1) != 0 {
                alt_shifted = Some(cp1);
            }
            let has_cp2 = chars.next().is_some();
            if let Some(base) = event.key.codepoint()
                && base != entry.code
                && cp1 != base
                && !has_cp2
            {
                alt_base = Some(base);
            }
        } else if let Some(base) = event.key.codepoint()
            && base != entry.code
        {
            alt_base = Some(base);
        }
    }

    let assoc_text: &[u8] = if report_associated && ev_code != 3 {
        let alt_prevents_text = if is_macos_target() {
            match opts.macos_option_as_alt {
                OptionAsAlt::Left => (all_mods & mod_bits::SIDES_ALT) == 0,
                OptionAsAlt::Right => (all_mods & mod_bits::SIDES_ALT) != 0,
                OptionAsAlt::True => true,
                OptionAsAlt::False => false,
            }
        } else {
            true
        };
        let prevents = ((kmods & (1 << 1)) != 0 && alt_prevents_text)
            || (kmods & (1 << 2)) != 0
            || (kmods & (1 << 3)) != 0;
        if prevents { b"" } else { event.utf8 }
    } else {
        b""
    };

    if entry.final_byte == b'u' || entry.final_byte == b'~' {
        let mut s = format!("\x1b[{}", entry.code);
        if let Some(sh) = alt_shifted {
            s.push_str(&format!(":{sh}"));
        }
        if let Some(base) = alt_base {
            if alt_shifted.is_none() {
                s.push_str(&format!("::{base}"));
            } else {
                s.push_str(&format!(":{base}"));
            }
        }

        let mut emit_prior = false;
        if ev_code != 0 && ev_code != 1 {
            s.push_str(&format!(";{mods_seq}:{ev_code}"));
            emit_prior = true;
        } else if mods_seq > 1 {
            s.push_str(&format!(";{mods_seq}"));
            emit_prior = true;
        }

        if !assoc_text.is_empty()
            && let Ok(text_str) = core::str::from_utf8(assoc_text)
        {
            let mut count = 0usize;
            for ch in text_str.chars() {
                let cp = ch as u32;
                if is_control(cp) {
                    continue;
                }
                if count == 0 {
                    if !emit_prior {
                        s.push(';');
                    }
                    s.push(';');
                } else {
                    s.push(':');
                }
                s.push_str(&format!("{cp}"));
                count += 1;
            }
        }
        s.push(entry.final_byte as char);
        out.extend_from_slice(s.as_bytes());
    } else {
        let s = if ev_code != 0 {
            format!("\x1b[1;{mods_seq}:{ev_code}{}", entry.final_byte as char)
        } else if mods_seq > 1 {
            format!("\x1b[1;{mods_seq}{}", entry.final_byte as char)
        } else {
            format!("\x1b[{}", entry.final_byte as char)
        };
        out.extend_from_slice(s.as_bytes());
    }
}

// ===========================================================================
// Win32 input mode
// ===========================================================================

fn single_codepoint(utf8: &[u8]) -> Option<u32> {
    let s = core::str::from_utf8(utf8).ok()?;
    let mut it = s.chars();
    let ch = it.next()?;
    if it.next().is_some() {
        return None;
    }
    Some(ch as u32)
}

fn given_code(v: u16) -> Option<u8> {
    if v == 0 || v > 0xFF {
        None
    } else {
        Some(v as u8)
    }
}

fn us_layout_chars(k: Key) -> Option<[u8; 2]> {
    let v = k as i32;
    let a = Key::KeyA as i32;
    let z = Key::KeyZ as i32;
    if v >= a && v <= z {
        let off = (v - a) as u8;
        return Some([b'a' + off, b'A' + off]);
    }
    Some(match k {
        Key::Digit0 => *b"0)",
        Key::Digit1 => *b"1!",
        Key::Digit2 => *b"2@",
        Key::Digit3 => *b"3#",
        Key::Digit4 => *b"4$",
        Key::Digit5 => *b"5%",
        Key::Digit6 => *b"6^",
        Key::Digit7 => *b"7&",
        Key::Digit8 => *b"8*",
        Key::Digit9 => *b"9(",
        Key::Backquote => *b"`~",
        Key::Minus => *b"-_",
        Key::Equal => *b"=+",
        Key::BracketLeft => *b"[{",
        Key::BracketRight => *b"]}",
        Key::Backslash | Key::IntlBackslash => *b"\\|",
        Key::Semicolon => *b";:",
        Key::Quote => *b"'\"",
        Key::Comma => *b",<",
        Key::Period => *b".>",
        Key::Slash => *b"/?",
        Key::Space => *b"  ",
        _ => return None,
    })
}

fn is_text_key(k: Key) -> bool {
    if us_layout_chars(k).is_some() {
        return true;
    }
    matches!(
        k,
        Key::Numpad0
            | Key::Numpad1
            | Key::Numpad2
            | Key::Numpad3
            | Key::Numpad4
            | Key::Numpad5
            | Key::Numpad6
            | Key::Numpad7
            | Key::Numpad8
            | Key::Numpad9
            | Key::NumpadDecimal
            | Key::NumpadDivide
            | Key::NumpadMultiply
            | Key::NumpadSubtract
            | Key::NumpadAdd
            | Key::NumpadComma
            | Key::NumpadSeparator
            | Key::NumpadEqual
    )
}

fn is_win32_key_text(event: &KeyEvent<'_>) -> bool {
    let Some(cp) = single_codepoint(event.utf8) else {
        return false;
    };
    if is_control(cp) {
        return true;
    }
    if let Some(vk) = given_code(event.win32.virtual_key) {
        return vk != 0xE5;
    }
    is_text_key(event.key)
}

fn num_lock_on_char(k: Key) -> Option<u32> {
    let v = k as i32;
    let n0 = Key::Numpad0 as i32;
    let n9 = Key::Numpad9 as i32;
    if v >= n0 && v <= n9 {
        return Some(u32::from(b'0') + (v - n0) as u32);
    }
    if k == Key::NumpadDecimal {
        Some('.' as u32)
    } else {
        None
    }
}

fn num_lock_off_vk(k: Key) -> Option<u8> {
    Some(match k {
        Key::Numpad0 => 0x2D,
        Key::Numpad1 => 0x23,
        Key::Numpad2 => 0x28,
        Key::Numpad3 => 0x22,
        Key::Numpad4 => 0x25,
        Key::Numpad5 => 0x0C,
        Key::Numpad6 => 0x27,
        Key::Numpad7 => 0x24,
        Key::Numpad8 => 0x26,
        Key::Numpad9 => 0x21,
        Key::NumpadDecimal => 0x2E,
        _ => return None,
    })
}

fn us_virtual_key(k: Key) -> u8 {
    let v = k as i32;
    if v >= Key::KeyA as i32 && v <= Key::KeyZ as i32 {
        return b'A' + (v - Key::KeyA as i32) as u8;
    }
    if v >= Key::Digit0 as i32 && v <= Key::Digit9 as i32 {
        return b'0' + (v - Key::Digit0 as i32) as u8;
    }
    if v >= Key::Numpad0 as i32 && v <= Key::Numpad9 as i32 {
        return 0x60 + (v - Key::Numpad0 as i32) as u8;
    }
    if v >= Key::F1 as i32 && v <= Key::F24 as i32 {
        return 0x70 + (v - Key::F1 as i32) as u8;
    }
    match k {
        Key::Backspace => 0x08,
        Key::Tab => 0x09,
        Key::Enter | Key::NumpadEnter => 0x0D,
        Key::ShiftLeft | Key::ShiftRight => 0x10,
        Key::ControlLeft | Key::ControlRight => 0x11,
        Key::AltLeft | Key::AltRight => 0x12,
        Key::Pause => 0x13,
        Key::CapsLock => 0x14,
        Key::KanaMode => 0x15,
        Key::Convert => 0x1C,
        Key::NonConvert => 0x1D,
        Key::Escape => 0x1B,
        Key::Space => 0x20,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::End => 0x23,
        Key::Home => 0x24,
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::PrintScreen => 0x2C,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Help => 0x2F,
        Key::MetaLeft => 0x5B,
        Key::MetaRight => 0x5C,
        Key::ContextMenu => 0x5D,
        Key::Sleep => 0x5F,
        Key::NumpadMultiply => 0x6A,
        Key::NumpadAdd => 0x6B,
        Key::NumpadSeparator => 0x6C,
        Key::NumpadSubtract => 0x6D,
        Key::NumpadDecimal => 0x6E,
        Key::NumpadDivide => 0x6F,
        Key::NumLock => 0x90,
        Key::ScrollLock => 0x91,
        Key::NumpadEqual => 0x0C,
        Key::BrowserBack => 0xA6,
        Key::BrowserForward => 0xA7,
        Key::BrowserRefresh => 0xA8,
        Key::BrowserStop => 0xA9,
        Key::BrowserSearch => 0xAA,
        Key::BrowserFavorites => 0xAB,
        Key::BrowserHome => 0xAC,
        Key::AudioVolumeMute => 0xAD,
        Key::AudioVolumeDown => 0xAE,
        Key::AudioVolumeUp => 0xAF,
        Key::MediaTrackNext => 0xB0,
        Key::MediaTrackPrevious => 0xB1,
        Key::MediaStop => 0xB2,
        Key::MediaPlayPause => 0xB3,
        Key::LaunchMail => 0xB4,
        Key::MediaSelect => 0xB5,
        Key::LaunchApp1 => 0xB6,
        Key::LaunchApp2 => 0xB7,
        Key::Semicolon => 0xBA,
        Key::Equal => 0xBB,
        Key::Comma => 0xBC,
        Key::Minus => 0xBD,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backquote => 0xC0,
        Key::IntlRo => 0xC1,
        Key::NumpadComma => 0xC2,
        Key::BracketLeft => 0xDB,
        Key::Backslash | Key::IntlYen => 0xDC,
        Key::BracketRight => 0xDD,
        Key::Quote => 0xDE,
        Key::IntlBackslash => 0xE2,
        _ => 0,
    }
}

fn char_virtual_key(k: Key, unshifted: u32) -> Option<u8> {
    match unshifted {
        0x2B => Some(0xBB), // '+'
        0x2C => Some(0xBC), // ','
        0x2D => Some(0xBD), // '-'
        0x2E => {
            if k == Key::Slash {
                None
            } else {
                Some(0xBE)
            }
        }
        0xDF => Some(0xDB), // 'ß'
        0xE5 => Some(0xDD), // 'å'
        0xF1 => Some(0xC0), // 'ñ'
        _ => None,
    }
}

fn win32_virtual_key(k: Key, unshifted: u32) -> u8 {
    if us_layout_chars(k).is_some() {
        if unshifted < 0x80 {
            let c = unshifted as u8;
            if c.is_ascii_lowercase() {
                return c.to_ascii_uppercase();
            }
            if c.is_ascii_digit() {
                return c;
            }
        }
        let is_digit = (k as i32) >= (Key::Digit0 as i32) && (k as i32) <= (Key::Digit9 as i32);
        if !is_digit && let Some(vk) = char_virtual_key(k, unshifted) {
            return vk;
        }
    }
    us_virtual_key(k)
}

fn win32_ctrl_char(vk: u8, us_vk: u8, unshifted: u32, shift: bool) -> u32 {
    if vk.is_ascii_uppercase() {
        return u32::from(vk - 0x40);
    }
    match us_vk {
        0xDB => return if shift { 0 } else { 0x1B },
        0xDC | 0xE2 => return if shift { 0 } else { 0x1C },
        0xDD => return if shift { 0 } else { 0x1D },
        _ => {}
    }
    match vk {
        0x03 => 0x03,
        b'6' => {
            if shift {
                0x1E
            } else {
                0
            }
        }
        0xBD => {
            if shift && (unshifted == b'-' as u32 || unshifted == 0) {
                0x1F
            } else {
                0
            }
        }
        0x20 => {
            if shift {
                0
            } else {
                0x20
            }
        }
        0x0D => {
            if shift {
                0
            } else {
                0x0A
            }
        }
        0x08 => {
            if shift {
                0
            } else {
                0x7F
            }
        }
        0x1B => {
            if shift {
                0
            } else {
                0x1B
            }
        }
        _ => 0,
    }
}

fn win32_text_key_char(event: &KeyEvent<'_>, physical: Key) -> u32 {
    let Some(us) = us_layout_chars(physical) else {
        return 0;
    };
    let letter = us[0].is_ascii_lowercase();
    let shift = (event.mods & mod_bits::SHIFT) != 0;
    let caps = (event.mods & mod_bits::CAPS_LOCK) != 0;
    let shifted = shift != (caps && letter);

    let unshifted = event.unshifted_codepoint;
    if unshifted != 0 && unshifted != u32::from(us[0]) {
        if !(0x20..=0xFFFF).contains(&unshifted) {
            return 0;
        }
        if unshifted < 0x80 {
            let c = unshifted as u8;
            if c.is_ascii_lowercase() && shift != caps {
                return u32::from(c.to_ascii_uppercase());
            }
        }
        return unshifted;
    }
    u32::from(if shifted { us[1] } else { us[0] })
}

fn win32_option_is_alt_gr(right: bool, option_as_alt: OptionAsAlt) -> bool {
    if !is_darwin_target() {
        return false;
    }
    match option_as_alt {
        OptionAsAlt::False => true,
        OptionAsAlt::True => false,
        OptionAsAlt::Left => right,
        OptionAsAlt::Right => !right,
    }
}

fn encode_win32(event: &KeyEvent<'_>, opts: &KeyEncoderOptions, out: &mut Vec<u8>) {
    if event.composing {
        return;
    }
    if event.action != KeyAction::Release && !event.utf8.is_empty() && !is_win32_key_text(event) {
        out.extend_from_slice(event.utf8);
        return;
    }

    let mods = event.mods;
    let down = event.action != KeyAction::Release;
    let given_vk = given_code(event.win32.virtual_key);
    let given_sc = given_code(event.win32.scan_code);

    let (physical, nav_key) = match event.key {
        Key::NumpadInsert => (Key::Numpad0, true),
        Key::NumpadEnd => (Key::Numpad1, true),
        Key::NumpadDown => (Key::Numpad2, true),
        Key::NumpadPageDown => (Key::Numpad3, true),
        Key::NumpadLeft => (Key::Numpad4, true),
        Key::NumpadBegin => (Key::Numpad5, true),
        Key::NumpadRight => (Key::Numpad6, true),
        Key::NumpadHome => (Key::Numpad7, true),
        Key::NumpadUp => (Key::Numpad8, true),
        Key::NumpadPageUp => (Key::Numpad9, true),
        Key::NumpadDelete => (Key::NumpadDecimal, true),
        other => (other, false),
    };

    let nav_vk = num_lock_off_vk(physical);
    let typed_char = nav_vk.is_some() && !nav_key && {
        num_lock_on_char(physical).is_some_and(|want| {
            let typed = [
                event.unshifted_codepoint,
                single_codepoint(event.utf8).unwrap_or(0),
            ];
            typed
                .into_iter()
                .any(|cp| cp == want || (want == '.' as u32 && cp == ',' as u32))
        })
    };
    let num_lock = (mods & mod_bits::NUM_LOCK) != 0 || typed_char;

    let mut right_alt = false;
    let mut left_alt = false;
    let mut right_ctrl = (mods & mod_bits::CTRL) != 0 && (mods & mod_bits::SIDES_CTRL) != 0;
    let mut left_ctrl = (mods & mod_bits::CTRL) != 0 && (mods & mod_bits::SIDES_CTRL) == 0;
    let mut shift = (mods & mod_bits::SHIFT) != 0;
    let caps_lock = (mods & mod_bits::CAPS_LOCK) != 0;

    match physical {
        Key::ShiftLeft | Key::ShiftRight => shift = down,
        Key::ControlLeft | Key::ControlRight => {
            left_ctrl = down && physical == Key::ControlLeft;
            right_ctrl = down && physical == Key::ControlRight;
        }
        _ => {}
    }

    let (alt_down, alt_right) = match physical {
        Key::AltLeft => (down, false),
        Key::AltRight => (down, true),
        _ => (
            (mods & mod_bits::ALT) != 0,
            (mods & mod_bits::SIDES_ALT) != 0,
        ),
    };
    if alt_down {
        if win32_option_is_alt_gr(alt_right, opts.macos_option_as_alt) {
            right_alt = true;
            left_ctrl = true;
        } else if alt_right {
            right_alt = true;
        } else {
            left_alt = true;
        }
    }

    let is_nav = if let Some(vk) = given_vk {
        nav_vk == Some(vk)
    } else {
        nav_vk.is_some() && !typed_char && (nav_key || !num_lock || (mods & mod_bits::SHIFT) != 0)
    };
    if is_nav && num_lock && (mods & mod_bits::SHIFT) != 0 && !nav_key {
        shift = false;
    }

    let ctrl_break = if let Some(vk) = given_vk {
        vk == 0x03
    } else {
        physical == Key::Pause && (mods & mod_bits::CTRL) != 0
    };

    let vk = if let Some(v) = given_vk {
        v
    } else if ctrl_break {
        0x03
    } else if is_nav {
        nav_vk.unwrap()
    } else {
        win32_virtual_key(physical, event.unshifted_codepoint)
    };

    if vk == 0 {
        if event.action != KeyAction::Release {
            out.extend_from_slice(event.utf8);
        }
        return;
    }

    let scan: u32 = if let Some(sc) = given_sc {
        (if event.win32.extended { 0xE000 } else { 0 }) | u32::from(sc)
    } else if ctrl_break {
        0xE046
    } else {
        physical.win32_scan_code()
    };
    let enhanced = (scan >> 8) == 0xE0;
    let sc = (scan & 0xFF) as u8;

    let mut state: u16 = 0;
    if right_alt {
        state |= 1 << 0;
    }
    if left_alt {
        state |= 1 << 1;
    }
    if right_ctrl {
        state |= 1 << 2;
    }
    if left_ctrl {
        state |= 1 << 3;
    }
    if shift {
        state |= 1 << 4;
    }
    if num_lock {
        state |= 1 << 5;
    }
    if caps_lock {
        state |= 1 << 7;
    }
    if enhanced {
        state |= 1 << 8;
    }

    let ch: u32 = if event.win32.has_unicode_char {
        let u = event.win32.unicode_char;
        if (0xD800..=0xDFFF).contains(&u)
            && event.action != KeyAction::Release
            && let Some(cp) = single_codepoint(event.utf8)
            && cp > 0xFFFF
        {
            cp
        } else {
            u32::from(u)
        }
    } else if (event.action == KeyAction::Release && (mods & mod_bits::ALT) != 0) || is_nav {
        0
    } else if (event.effective_mods() & mod_bits::CTRL) == 0
        && is_win32_key_text(event)
        && let Some(cp) = single_codepoint(event.utf8)
        && cp >= 0x20
        && cp != 0x7F
    {
        cp
    } else if (mods & mod_bits::CTRL) != 0 && (mods & mod_bits::ALT) != 0 {
        0
    } else if (mods & mod_bits::CTRL) != 0 {
        win32_ctrl_char(
            vk,
            us_virtual_key(physical),
            event.unshifted_codepoint,
            (mods & mod_bits::SHIFT) != 0,
        )
    } else {
        match physical {
            Key::Enter | Key::NumpadEnter => '\r' as u32,
            Key::Tab => '\t' as u32,
            Key::Backspace => 0x08,
            Key::Escape => 0x1B,
            Key::NumpadMultiply => '*' as u32,
            Key::NumpadAdd => '+' as u32,
            Key::NumpadSubtract => '-' as u32,
            Key::NumpadDivide => '/' as u32,
            _ => num_lock_on_char(physical).unwrap_or_else(|| win32_text_key_char(event, physical)),
        }
    };

    let kd = u8::from(down);
    if ch <= 0xFFFF {
        let s = format!("\x1b[{vk};{sc};{ch};{kd};{state};1_");
        out.extend_from_slice(s.as_bytes());
    } else if down {
        let v = ch - 0x10000;
        let hi = 0xD800 + (v >> 10);
        let lo = 0xDC00 + (v & 0x3FF);
        let s = format!("\x1b[{vk};{sc};{hi};1;{state};1_\x1b[{vk};{sc};{lo};1;{state};1_");
        out.extend_from_slice(s.as_bytes());
    } else {
        let s = format!("\x1b[{vk};{sc};0;0;{state};1_");
        out.extend_from_slice(s.as_bytes());
    }
}

// ===========================================================================
// Legacy + modifyOtherKeys + fixterms CSI u
// ===========================================================================

/// Compute xterm modifier parameter `2..=16` for non-zero binding mods
/// (order: Shift=1, Alt=2, Ctrl=4, Super=8 -> param = bits + 1).
fn xterm_mod_code(binding_mods: u16) -> Option<u8> {
    let mut bits = 0u8;
    if (binding_mods & mod_bits::SHIFT) != 0 {
        bits |= 1;
    }
    if (binding_mods & mod_bits::ALT) != 0 {
        bits |= 2;
    }
    if (binding_mods & mod_bits::CTRL) != 0 {
        bits |= 4;
    }
    if (binding_mods & mod_bits::SUPER) != 0 {
        bits |= 8;
    }
    if bits == 0 { None } else { Some(bits + 1) }
}

fn pc_style_function_key(
    k: Key,
    mods: u16,
    cursor_app: bool,
    keypad_app_req: bool,
    ignore_kp_numlock: bool,
    modify_other_keys: bool,
    backarrow: bool,
) -> Option<String> {
    let bmods = mods & BINDING_MOD_MASK;
    let mod_code = xterm_mod_code(bmods);
    let kp_app = !ignore_kp_numlock && keypad_app_req;

    // Cursor & arrow/home/end keys
    let cursor_pair = match k {
        Key::ArrowUp | Key::NumpadUp => Some(('A', "\x1b[A", "\x1bOA")),
        Key::ArrowDown | Key::NumpadDown => Some(('B', "\x1b[B", "\x1bOB")),
        Key::ArrowRight | Key::NumpadRight => Some(('C', "\x1b[C", "\x1bOC")),
        Key::ArrowLeft | Key::NumpadLeft => Some(('D', "\x1b[D", "\x1bOD")),
        Key::NumpadBegin => Some(('E', "\x1b[E", "\x1bOE")),
        Key::Home | Key::NumpadHome => Some(('H', "\x1b[H", "\x1bOH")),
        Key::End | Key::NumpadEnd => Some(('F', "\x1b[F", "\x1bOF")),
        _ => None,
    };
    if let Some((ch, norm, app)) = cursor_pair {
        return Some(if let Some(code) = mod_code {
            format!("\x1b[1;{code}{ch}")
        } else if cursor_app {
            app.to_string()
        } else {
            norm.to_string()
        });
    }

    // Tilde keys (Insert, Delete, PageUp, PageDown, Help, ContextMenu, F5..F25)
    let tilde_num = match k {
        Key::Insert | Key::NumpadInsert => Some(2u8),
        Key::Delete | Key::NumpadDelete => Some(3),
        Key::PageUp | Key::NumpadPageUp => Some(5),
        Key::PageDown | Key::NumpadPageDown => Some(6),
        Key::F5 => Some(15),
        Key::F6 => Some(17),
        Key::F7 => Some(18),
        Key::F8 => Some(19),
        Key::F9 => Some(20),
        Key::F10 => Some(21),
        Key::F11 => Some(23),
        Key::F12 => Some(24),
        Key::F13 => Some(25),
        Key::F14 => Some(26),
        Key::Help | Key::F15 => Some(28),
        Key::ContextMenu | Key::F16 => Some(29),
        Key::F17 => Some(31),
        Key::F18 => Some(32),
        Key::F19 => Some(33),
        Key::F20 => Some(34),
        Key::F21 => Some(42),
        Key::F22 => Some(43),
        Key::F23 => Some(44),
        Key::F24 => Some(45),
        Key::F25 => Some(46),
        _ => None,
    };
    if let Some(n) = tilde_num {
        return Some(if let Some(code) = mod_code {
            format!("\x1b[{n};{code}~")
        } else {
            format!("\x1b[{n}~")
        });
    }

    // F1-F4
    match k {
        Key::F1 => {
            return Some(if let Some(code) = mod_code {
                format!("\x1b[1;{code}P")
            } else {
                "\x1bOP".to_string()
            });
        }
        Key::F2 => {
            return Some(if let Some(code) = mod_code {
                format!("\x1b[1;{code}Q")
            } else {
                "\x1bOQ".to_string()
            });
        }
        Key::F3 => {
            return Some(if let Some(code) = mod_code {
                format!("\x1b[13;{code}~")
            } else {
                "\x1bOR".to_string()
            });
        }
        Key::F4 => {
            return Some(if let Some(code) = mod_code {
                format!("\x1b[1;{code}S")
            } else {
                "\x1bOS".to_string()
            });
        }
        _ => {}
    }

    // Keypad keys
    let kp = match k {
        Key::Numpad0 => Some(('p', "0")),
        Key::Numpad1 => Some(('q', "1")),
        Key::Numpad2 => Some(('r', "2")),
        Key::Numpad3 => Some(('s', "3")),
        Key::Numpad4 => Some(('t', "4")),
        Key::Numpad5 => Some(('u', "5")),
        Key::Numpad6 => Some(('v', "6")),
        Key::Numpad7 => Some(('w', "7")),
        Key::Numpad8 => Some(('x', "8")),
        Key::Numpad9 => Some(('y', "9")),
        Key::NumpadDecimal => Some(('n', ".")),
        Key::NumpadDivide => Some(('o', "/")),
        Key::NumpadMultiply => Some(('j', "*")),
        Key::NumpadSubtract => Some(('m', "-")),
        Key::NumpadAdd => Some(('k', "+")),
        Key::NumpadEnter => Some(('M', "\r")),
        _ => None,
    };
    if let Some((suffix, normal)) = kp {
        return Some(if kp_app {
            if let Some(code) = mod_code {
                format!("\x1bO{code}{suffix}")
            } else {
                format!("\x1bO{suffix}")
            }
        } else {
            normal.to_string()
        });
    }

    // Backspace, Tab, Enter, Escape
    match k {
        Key::Backspace => {
            if bmods == 0 {
                return Some(if backarrow { "\x08" } else { "\x7f" }.to_string());
            }
            if bmods == mod_bits::CTRL {
                return Some(if backarrow { "\x7f" } else { "\x08" }.to_string());
            }
            let code = mod_code.unwrap();
            if modify_other_keys {
                return Some(format!("\x1b[27;{code};127~"));
            }
            let has_alt = (bmods & mod_bits::ALT) != 0;
            let has_ctrl = (bmods & mod_bits::CTRL) != 0;
            return Some(
                match (has_alt, has_ctrl) {
                    (false, false) => "\x7f",
                    (true, false) => "\x1b\x7f",
                    (false, true) => "\x08",
                    (true, true) => "\x1b\x08",
                }
                .to_string(),
            );
        }
        Key::Tab => {
            if bmods == 0 {
                return Some("\t".to_string());
            }
            if !modify_other_keys {
                if bmods == mod_bits::SHIFT {
                    return Some("\x1b[Z".to_string());
                }
                if bmods == mod_bits::ALT {
                    return Some("\x1b\t".to_string());
                }
            }
            let code = mod_code.unwrap();
            return Some(format!("\x1b[27;{code};9~"));
        }
        Key::Enter => {
            if bmods == 0 {
                return Some("\r".to_string());
            }
            if !modify_other_keys && bmods == mod_bits::ALT {
                return Some("\x1b\r".to_string());
            }
            let code = mod_code.unwrap();
            return Some(format!("\x1b[27;{code};13~"));
        }
        Key::Escape => {
            if bmods == 0 {
                return Some("\x1b".to_string());
            }
            if !modify_other_keys && bmods == mod_bits::ALT {
                return Some("\x1b\x1b".to_string());
            }
            let code = mod_code.unwrap();
            return Some(format!("\x1b[27;{code};27~"));
        }
        _ => {}
    }

    None
}

fn ctrl_seq(logical_key: Key, utf8: &[u8], unshifted_codepoint: u32, mods: u16) -> Option<u8> {
    if (mods & mod_bits::CTRL) == 0 {
        return None;
    }
    let mut unset = mods & BINDING_MOD_MASK & !mod_bits::ALT;

    let mut ch: u8 = if utf8.len() == 1 {
        utf8[0]
    } else if let Some(cp) = logical_key.codepoint()
        && let Ok(byte) = u8::try_from(cp)
    {
        if unset != mod_bits::CTRL {
            return None;
        }
        byte
    } else {
        return None;
    };

    if (unset & mod_bits::SHIFT) != 0 && !ch.is_ascii_uppercase() && ch != b'@' {
        unset &= !mod_bits::SHIFT;
    }
    if ch.is_ascii_uppercase()
        && unshifted_codepoint > 0
        && let Ok(byte) = u8::try_from(unshifted_codepoint)
    {
        ch = byte;
    }

    if unset != mod_bits::CTRL {
        return None;
    }

    Some(match ch {
        b' ' | b'2' | b'@' => 0,
        b'/' | b'7' | b'_' => 31,
        b'0' => 48,
        b'1' => 49,
        b'3' => 27,
        b'4' | b'\\' => 28,
        b'5' | b']' => 29,
        b'6' | b'^' | b'~' => 30,
        b'8' | b'?' => 127,
        b'9' => 57,
        b'a' => 1,
        b'b' => 2,
        b'c' => 3,
        b'd' => 4,
        b'e' => 5,
        b'f' => 6,
        b'g' => 7,
        b'h' => 8,
        b'j' => 10,
        b'k' => 11,
        b'l' => 12,
        b'n' => 14,
        b'o' => 15,
        b'p' => 16,
        b'q' => 17,
        b'r' => 18,
        b's' => 19,
        b't' => 20,
        b'u' => 21,
        b'v' => 22,
        b'w' => 23,
        b'x' => 24,
        b'y' => 25,
        b'z' => 26,
        _ => return None,
    })
}

fn legacy_alt_prefix(
    event: &KeyEvent<'_>,
    binding_mods: u16,
    all_mods: u16,
    opts: &KeyEncoderOptions,
    out: &mut Vec<u8>,
) -> bool {
    if (binding_mods & mod_bits::ALT) == 0 || !opts.alt_esc_prefix {
        return false;
    }
    if is_macos_target() {
        match opts.macos_option_as_alt {
            OptionAsAlt::False => return false,
            OptionAsAlt::Left => {
                if (all_mods & mod_bits::SIDES_ALT) != 0 {
                    return false;
                }
            }
            OptionAsAlt::Right => {
                if (all_mods & mod_bits::SIDES_ALT) == 0 {
                    return false;
                }
            }
            OptionAsAlt::True => {}
        }
    }

    if event.utf8.len() == 1 {
        out.push(0x1B);
        out.push(event.utf8[0]);
        return true;
    }

    let mut unshifted_buf = [0u8; 4];
    if is_macos_target() && event.unshifted_codepoint > 0 {
        let Some(ch) = char::from_u32(event.unshifted_codepoint) else {
            return false;
        };
        let enc = ch.encode_utf8(&mut unshifted_buf);
        out.push(0x1B);
        out.extend_from_slice(enc.as_bytes());
        return true;
    }

    if !event.utf8.is_empty() {
        out.push(0x1B);
        out.extend_from_slice(event.utf8);
        return true;
    }

    if event.unshifted_codepoint > 0 {
        let Some(ch) = char::from_u32(event.unshifted_codepoint) else {
            return false;
        };
        let enc = ch.encode_utf8(&mut unshifted_buf);
        out.push(0x1B);
        out.extend_from_slice(enc.as_bytes());
        return true;
    }

    false
}

fn encode_legacy(event: &KeyEvent<'_>, opts: &KeyEncoderOptions, out: &mut Vec<u8>) {
    if !matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
        return;
    }
    if event.composing {
        return;
    }

    let all_mods = event.mods;
    let binding_mods = event.effective_mods() & BINDING_MOD_MASK;

    if let Some(seq) = pc_style_function_key(
        event.key,
        all_mods,
        opts.cursor_key_application,
        opts.keypad_key_application,
        opts.ignore_keypad_with_numlock,
        opts.modify_other_keys_state_2,
        opts.backarrow_key_mode,
    ) {
        let mut emit_pc = true;
        if !event.utf8.is_empty() && !is_control_utf8(event.utf8) {
            match event.key {
                Key::Backspace => return,
                Key::Enter | Key::Escape => emit_pc = false,
                _ => {}
            }
        }
        if emit_pc {
            out.extend_from_slice(seq.as_bytes());
            return;
        }
    }

    if opts.modify_other_keys_state_2
        && let Some(cp) = single_codepoint(event.utf8)
    {
        let mut mods = all_mods & BINDING_MOD_MASK;
        if is_darwin_target() {
            let keep_alt = match opts.macos_option_as_alt {
                OptionAsAlt::False => false,
                OptionAsAlt::True => true,
                OptionAsAlt::Left => (all_mods & mod_bits::SIDES_ALT) == 0,
                OptionAsAlt::Right => (all_mods & mod_bits::SIDES_ALT) != 0,
            };
            if !keep_alt {
                mods &= !mod_bits::ALT;
            }
        }
        let should_modify = (0x40..=0x7F).contains(&cp)
            || (mods & !mod_bits::SHIFT) != 0
            || (mods == mod_bits::SHIFT && cp == ' ' as u32);
        if should_modify && let Some(code) = xterm_mod_code(mods) {
            let s = format!("\x1b[27;{code};{cp}~");
            out.extend_from_slice(s.as_bytes());
            return;
        }
    }

    if let Some(c0) = ctrl_seq(event.key, event.utf8, event.unshifted_codepoint, all_mods) {
        if (binding_mods & mod_bits::ALT) != 0 {
            out.push(0x1B);
        }
        out.push(c0);
        return;
    }

    if event.utf8.is_empty() {
        let _ = legacy_alt_prefix(event, binding_mods, all_mods, opts, out);
        return;
    }

    if (all_mods & mod_bits::CTRL) != 0
        && let Some(mut cp) = single_codepoint(event.utf8)
    {
        let mut shift = (all_mods & mod_bits::SHIFT) != 0;
        let alt = (all_mods & mod_bits::ALT) != 0;
        let ctrl = (all_mods & mod_bits::CTRL) != 0;
        if (b'A' as u32..=b'Z' as u32).contains(&cp) && shift {
            cp = u32::from((cp as u8).to_ascii_lowercase());
        }
        if event.unshifted_codepoint != cp {
            shift = false;
        }
        let bits = u8::from(shift) | (u8::from(alt) << 1) | (u8::from(ctrl) << 2);
        let s = format!("\x1b[{cp};{}u", bits + 1);
        out.extend_from_slice(s.as_bytes());
        return;
    }

    if legacy_alt_prefix(event, binding_mods, all_mods, opts, out) {
        return;
    }

    if is_macos_target() && (all_mods & mod_bits::SUPER) != 0 {
        return;
    }

    out.extend_from_slice(event.utf8);
}
