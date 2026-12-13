//! T5 Input encoding conformance suite (focus, paste, mouse, and legacy/Kitty/modifyOtherKeys/win32 key).
//!
//! Translated from Ghostty's:
//! - `src/terminal/focus.zig` & `src/input/paste.zig` (8 tests)
//! - `src/input/mouse_encode.zig` (12 tests)
//! - `src/input/key_encode.zig` & `src/input/win32.zig` (24 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::focus::{self, FocusEvent};
use nd7term::grid::{Config, MouseEventMode, MouseFormat, Terminal};
use nd7term::key::{
    self, Key, KeyAction, KeyEncoderOptions, KeyEvent, KeyWin32, OptionAsAlt, kitty_key_bits,
};
use nd7term::mouse::{
    MouseAction, MouseButton, MouseEncoder, MouseEncoderSize, MouseEvent, MousePosition, mod_bits,
};
use nd7term::paste::{self, PasteOptions};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t5_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(44);
    cases.extend(focus_and_paste_tests::cases());
    cases.extend(mouse_encode_tests::cases());
    cases.extend(key_encode_tests::cases());

    assert_eq!(cases.len(), 44, "expected 44 translated T5 test cases");
    ratchet::run_suite("t5::", &expected, &cases);
}

mod focus_and_paste_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t5::focus::gained_and_lost", || {
                assert_eq!(focus::encode(FocusEvent::Gained), b"\x1b[I");
                assert_eq!(focus::encode(FocusEvent::Lost), b"\x1b[O");
            }),
            case("t5::paste::is_safe_conservative", || {
                assert!(paste::is_safe(b"hello world"));
                assert!(paste::is_safe(b"hello\tworld"));
                assert!(!paste::is_safe(b"hello\nworld"));
                assert!(!paste::is_safe(b"hello\rworld"));
                assert!(!paste::is_safe(b"he\x1b[201~llo"));
            }),
            case("t5::paste::is_safe_with_bracketed_vs_unbracketed", || {
                let br = PasteOptions { bracketed: true };
                let un = PasteOptions { bracketed: false };
                assert!(paste::is_safe_with(b"hello\nworld", br));
                assert!(paste::is_safe_with(b"hello\r\nworld", br));
                assert!(!paste::is_safe_with(b"he\x1b[201~llo", br));
                assert!(!paste::is_safe_with(b"hello\nworld", un));
                assert!(!paste::is_safe_with(b"hello\rworld", un));
            }),
            case("t5::paste::encode_bracketed_strips_unsafe_controls", || {
                let mut out = Vec::new();
                paste::encode_into(
                    b"hel\x1blo\x00world\x03\x7f\nline2",
                    PasteOptions { bracketed: true },
                    &mut out,
                );
                assert_eq!(out, b"\x1b[200~hel lo world  \nline2\x1b[201~");
            }),
            case("t5::paste::encode_unbracketed_converts_lf_to_cr", || {
                let mut out = Vec::new();
                paste::encode_into(b"a\nb\r\nc", PasteOptions { bracketed: false }, &mut out);
                assert_eq!(out, b"a\rb\r\rc");
            }),
            case("t5::paste::encode_in_place_empty", || {
                let mut buf = Vec::new();
                let segs = paste::encode_in_place(&mut buf, PasteOptions { bracketed: false });
                assert_eq!(segs[0].len() + segs[1].len() + segs[2].len(), 0);
            }),
            case("t5::paste::otp_from_random_alphabet_and_length", || {
                let entropy: Vec<u8> = (0u8..128).collect();
                let otp = paste::otp_from_random(&entropy).expect("valid otp");
                assert_eq!(otp.len(), paste::KITTY_OTP_LEN);
                for b in otp {
                    assert!(paste::KITTY_OTP_ALPHABET.contains(&b));
                }
            }),
            case(
                "t5::paste::record_kitty_paste_event_encodes_three_packets",
                || {
                    let mut t = Terminal::new(Config::new(80, 24));
                    let otp = *b"23456789abcdefghijkmn2";
                    let encoded =
                        t.record_kitty_paste_event(true, &otp, &[b"text/plain", b"image/png"]);
                    let count = encoded.windows(7).filter(|w| *w == b"\x1b]5522;").count();
                    assert_eq!(count, 3);
                    assert!(encoded.starts_with(b"\x1b]5522;type=read:status=OK:loc=primary:pw="));
                },
            ),
        ]
    }
}

mod mouse_encode_tests {
    use super::*;

    fn test_size() -> MouseEncoderSize {
        MouseEncoderSize {
            screen_width: 1000,
            screen_height: 1000,
            cell_width: 10,
            cell_height: 20,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        }
    }

    pub fn cases() -> Vec<Case> {
        vec![
            case("t5::mouse::none_mode_never_reports", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                let ev = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Left),
                    mods: 0,
                    pos: MousePosition { x: 15.0, y: 25.0 },
                };
                assert!(enc.encode(&ev).is_empty());
            }),
            case("t5::mouse::x10_format_and_mode", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::X10);
                enc.set_format(MouseFormat::X10);
                let press = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Left),
                    mods: mod_bits::SHIFT | mod_bits::CTRL, // ignored in X10 mode
                    pos: MousePosition { x: 0.0, y: 0.0 },
                };
                assert_eq!(enc.encode(&press), b"\x1b[M !!");
                // Release not reported in X10 mode.
                let release = MouseEvent {
                    action: MouseAction::Release,
                    ..press
                };
                assert!(enc.encode(&release).is_empty());
            }),
            case("t5::mouse::x10_drops_coords_beyond_222", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(MouseEncoderSize {
                    screen_width: 3000,
                    screen_height: 3000,
                    cell_width: 10,
                    cell_height: 10,
                    ..MouseEncoderSize::default()
                });
                enc.set_event_mode(MouseEventMode::Normal);
                enc.set_format(MouseFormat::X10);
                let ev = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Left),
                    mods: 0,
                    pos: MousePosition { x: 2230.0, y: 10.0 },
                };
                assert!(enc.encode(&ev).is_empty());
            }),
            case("t5::mouse::sgr_press_release_and_mods", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Normal);
                enc.set_format(MouseFormat::Sgr);
                let press = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Right),
                    mods: mod_bits::SHIFT | mod_bits::ALT | mod_bits::CTRL,
                    pos: MousePosition { x: 25.0, y: 45.0 },
                };
                // button 2 + shift(4) + alt(8) + ctrl(16) = 30; col=2+1=3, row=2+1=3
                assert_eq!(enc.encode(&press), b"\x1b[<30;3;3M");
                let release = MouseEvent {
                    action: MouseAction::Release,
                    ..press
                };
                assert_eq!(enc.encode(&release), b"\x1b[<30;3;3m");
            }),
            case("t5::mouse::urxvt_format", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Normal);
                enc.set_format(MouseFormat::Urxvt);
                let press = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Middle),
                    mods: 0,
                    pos: MousePosition { x: 10.0, y: 20.0 },
                };
                assert_eq!(enc.encode(&press), b"\x1b[33;2;2M");
                // Legacy release encodes as button 3 -> 35
                let release = MouseEvent {
                    action: MouseAction::Release,
                    ..press
                };
                assert_eq!(enc.encode(&release), b"\x1b[35;2;2M");
            }),
            case("t5::mouse::utf8_format_large_coordinates", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(MouseEncoderSize {
                    screen_width: 2000,
                    screen_height: 2000,
                    cell_width: 10,
                    cell_height: 10,
                    ..MouseEncoderSize::default()
                });
                enc.set_event_mode(MouseEventMode::Normal);
                enc.set_format(MouseFormat::Utf8);
                let ev = MouseEvent {
                    action: MouseAction::Press,
                    button: Some(MouseButton::Left),
                    mods: 0,
                    pos: MousePosition { x: 1500.0, y: 10.0 },
                };
                let out = enc.encode(&ev);
                assert!(out.starts_with(b"\x1b[M "));
                // x=150 -> codepoint 183 (U+00B7, 2 UTF-8 bytes)
                let s = core::str::from_utf8(&out[3..]).unwrap();
                let cps: Vec<u32> = s.chars().map(|c| c as u32).collect();
                assert_eq!(cps, vec![32, 183, 34]);
            }),
            case(
                "t5::mouse::sgr_pixels_uses_unclamped_terminal_pixels",
                || {
                    let mut enc = MouseEncoder::new();
                    enc.set_size(MouseEncoderSize {
                        screen_width: 800,
                        screen_height: 600,
                        cell_width: 10,
                        cell_height: 20,
                        padding_top: 5,
                        padding_left: 7,
                        padding_bottom: 0,
                        padding_right: 0,
                    });
                    enc.set_event_mode(MouseEventMode::Any);
                    enc.set_format(MouseFormat::SgrPixels);
                    let ev = MouseEvent {
                        action: MouseAction::Motion,
                        button: None,
                        mods: 0,
                        pos: MousePosition { x: 107.4, y: 55.6 },
                    };
                    // button 3 + motion(32) = 35; terminal px = (100, 51)
                    assert_eq!(enc.encode(&ev), b"\x1b[<35;100;51M");
                },
            ),
            case("t5::mouse::button_mode_requires_button_for_motion", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Button);
                enc.set_format(MouseFormat::Sgr);
                let no_btn = MouseEvent {
                    action: MouseAction::Motion,
                    button: None,
                    mods: 0,
                    pos: MousePosition { x: 10.0, y: 20.0 },
                };
                assert!(enc.encode(&no_btn).is_empty());
                let with_btn = MouseEvent {
                    button: Some(MouseButton::Left),
                    ..no_btn
                };
                assert_eq!(enc.encode(&with_btn), b"\x1b[<32;2;2M");
            }),
            case("t5::mouse::motion_dedupe_and_reset", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Any);
                enc.set_format(MouseFormat::Sgr);
                enc.set_track_last_cell(true);
                let ev = MouseEvent {
                    action: MouseAction::Motion,
                    button: None,
                    mods: 0,
                    pos: MousePosition { x: 11.0, y: 21.0 },
                };
                assert_eq!(enc.encode(&ev), b"\x1b[<35;2;2M");
                // Same cell suppressed.
                let same_cell = MouseEvent {
                    pos: MousePosition { x: 19.0, y: 39.0 },
                    ..ev
                };
                assert!(enc.encode(&same_cell).is_empty());
                // After reset, same cell is reported again.
                enc.reset();
                assert_eq!(enc.encode(&same_cell), b"\x1b[<35;2;2M");
            }),
            case("t5::mouse::out_of_viewport_behavior", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Button);
                enc.set_format(MouseFormat::Sgr);
                let outside = MouseEvent {
                    action: MouseAction::Motion,
                    button: Some(MouseButton::Left),
                    mods: 0,
                    pos: MousePosition { x: -10.0, y: 50.0 },
                };
                assert!(enc.encode(&outside).is_empty());
                enc.set_any_button_pressed(true);
                // Clamped to col 0 -> 1-based col 1.
                assert_eq!(enc.encode(&outside), b"\x1b[<32;1;3M");
            }),
            case("t5::mouse::scroll_wheel_buttons_four_through_nine", || {
                let mut enc = MouseEncoder::new();
                enc.set_size(test_size());
                enc.set_event_mode(MouseEventMode::Normal);
                enc.set_format(MouseFormat::Sgr);
                for (btn, code) in [
                    (MouseButton::Four, 64),
                    (MouseButton::Five, 65),
                    (MouseButton::Six, 66),
                    (MouseButton::Seven, 67),
                    (MouseButton::Eight, 128),
                    (MouseButton::Nine, 129),
                ] {
                    let ev = MouseEvent {
                        action: MouseAction::Press,
                        button: Some(btn),
                        mods: 0,
                        pos: MousePosition { x: 0.0, y: 0.0 },
                    };
                    assert_eq!(enc.encode(&ev), format!("\x1b[<{code};1;1M").as_bytes());
                }
            }),
            case("t5::mouse::set_from_terminal_syncs_mode_and_format", || {
                let mut t = Terminal::new(Config::new(80, 24));
                t.feed(b"\x1b[?1003;1006h");
                let mut enc = MouseEncoder::new();
                enc.set_from_terminal(&t);
                assert_eq!(enc.event_mode(), MouseEventMode::Any);
                assert_eq!(enc.format(), MouseFormat::Sgr);
            }),
        ]
    }
}

mod key_encode_tests {
    use super::*;

    fn ev(k: Key) -> KeyEvent<'static> {
        KeyEvent {
            key: k,
            ..KeyEvent::default()
        }
    }

    pub fn cases() -> Vec<Case> {
        vec![
            case("t5::key::legacy_arrows_normal_and_application", || {
                let mut opts = KeyEncoderOptions::default();
                assert_eq!(key::encode(&ev(Key::ArrowUp), &opts), b"\x1b[A");
                assert_eq!(key::encode(&ev(Key::ArrowDown), &opts), b"\x1b[B");
                assert_eq!(key::encode(&ev(Key::ArrowRight), &opts), b"\x1b[C");
                assert_eq!(key::encode(&ev(Key::ArrowLeft), &opts), b"\x1b[D");
                opts.cursor_key_application = true;
                assert_eq!(key::encode(&ev(Key::ArrowUp), &opts), b"\x1bOA");
                assert_eq!(key::encode(&ev(Key::Home), &opts), b"\x1bOH");
                // Modified arrow always uses CSI 1;<mod>A regardless of app cursor mode.
                let mut ctrl_up = ev(Key::ArrowUp);
                ctrl_up.mods = mod_bits::CTRL;
                assert_eq!(key::encode(&ctrl_up, &opts), b"\x1b[1;5A");
            }),
            case("t5::key::legacy_function_keys_f1_to_f12", || {
                let opts = KeyEncoderOptions::default();
                assert_eq!(key::encode(&ev(Key::F1), &opts), b"\x1bOP");
                assert_eq!(key::encode(&ev(Key::F3), &opts), b"\x1bOR");
                assert_eq!(key::encode(&ev(Key::F5), &opts), b"\x1b[15~");
                assert_eq!(key::encode(&ev(Key::F12), &opts), b"\x1b[24~");
                let mut shift_f3 = ev(Key::F3);
                shift_f3.mods = mod_bits::SHIFT;
                assert_eq!(key::encode(&shift_f3, &opts), b"\x1b[13;2~");
            }),
            case("t5::key::legacy_backspace_and_decbkm", || {
                let mut opts = KeyEncoderOptions::default();
                assert_eq!(key::encode(&ev(Key::Backspace), &opts), b"\x7f");
                let mut ctrl_bs = ev(Key::Backspace);
                ctrl_bs.mods = mod_bits::CTRL;
                assert_eq!(key::encode(&ctrl_bs, &opts), b"\x08");
                opts.backarrow_key_mode = true;
                assert_eq!(key::encode(&ev(Key::Backspace), &opts), b"\x08");
                assert_eq!(key::encode(&ctrl_bs, &opts), b"\x7f");
            }),
            case("t5::key::legacy_tab_enter_escape_modified", || {
                let opts = KeyEncoderOptions::default();
                assert_eq!(key::encode(&ev(Key::Tab), &opts), b"\t");
                let mut shift_tab = ev(Key::Tab);
                shift_tab.mods = mod_bits::SHIFT;
                assert_eq!(key::encode(&shift_tab, &opts), b"\x1b[Z");
                let mut shift_enter = ev(Key::Enter);
                shift_enter.mods = mod_bits::SHIFT;
                assert_eq!(key::encode(&shift_enter, &opts), b"\x1b[27;2;13~");
                let mut alt_enter = ev(Key::Enter);
                alt_enter.mods = mod_bits::ALT;
                assert_eq!(key::encode(&alt_enter, &opts), b"\x1b\r");
            }),
            case("t5::key::legacy_keypad_normal_and_application", || {
                let mut opts = KeyEncoderOptions::default();
                assert_eq!(key::encode(&ev(Key::Numpad0), &opts), b"0");
                assert_eq!(key::encode(&ev(Key::NumpadEnter), &opts), b"\r");
                opts.keypad_key_application = true;
                assert_eq!(key::encode(&ev(Key::Numpad0), &opts), b"\x1bOp");
                assert_eq!(key::encode(&ev(Key::NumpadEnter), &opts), b"\x1bOM");
                opts.ignore_keypad_with_numlock = true;
                assert_eq!(key::encode(&ev(Key::Numpad0), &opts), b"0");
            }),
            case("t5::key::legacy_ctrl_c0_and_fixterms_csi_u", || {
                let opts = KeyEncoderOptions::default();
                let ctrl_c = KeyEvent {
                    key: Key::KeyC,
                    mods: mod_bits::CTRL,
                    utf8: b"c",
                    unshifted_codepoint: 'c' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&ctrl_c, &opts), b"\x03");
                // Ctrl+i uses fixterms CSI u (not 0x09)
                let ctrl_i = KeyEvent {
                    key: Key::KeyI,
                    mods: mod_bits::CTRL,
                    utf8: b"i",
                    unshifted_codepoint: 'i' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&ctrl_i, &opts), b"\x1b[105;5u");
                // Ctrl+Shift+A uses lowercase 'a' CSI u with mod 6
                let ctrl_shift_a = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::CTRL | mod_bits::SHIFT,
                    utf8: b"A",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&ctrl_shift_a, &opts), b"\x1b[97;6u");
            }),
            case("t5::key::legacy_modify_other_keys_state_2", || {
                let opts = KeyEncoderOptions {
                    modify_other_keys_state_2: true,
                    ..KeyEncoderOptions::default()
                };
                let ctrl_a = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::CTRL,
                    utf8: b"a",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&ctrl_a, &opts), b"\x1b[27;5;97~");
                let shift_space = KeyEvent {
                    key: Key::Space,
                    mods: mod_bits::SHIFT,
                    utf8: b" ",
                    unshifted_codepoint: ' ' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&shift_space, &opts), b"\x1b[27;2;32~");
            }),
            case("t5::key::legacy_alt_esc_prefix", || {
                let opts = KeyEncoderOptions {
                    alt_esc_prefix: true,
                    macos_option_as_alt: OptionAsAlt::True,
                    ..KeyEncoderOptions::default()
                };
                let alt_a = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::ALT,
                    utf8: b"a",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&alt_a, &opts), b"\x1ba");
            }),
            case("t5::key::legacy_release_and_composing_emit_nothing", || {
                let opts = KeyEncoderOptions::default();
                let mut rel = KeyEvent {
                    action: KeyAction::Release,
                    key: Key::KeyA,
                    utf8: b"a",
                    ..KeyEvent::default()
                };
                assert!(key::encode(&rel, &opts).is_empty());
                rel.action = KeyAction::Press;
                rel.composing = true;
                assert!(key::encode(&rel, &opts).is_empty());
            }),
            case("t5::key::kitty_disambiguate_plain_vs_modified", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::DISAMBIGUATE,
                    ..KeyEncoderOptions::default()
                };
                // Plain Enter/Tab/Backspace stay legacy without report_all.
                assert_eq!(key::encode(&ev(Key::Enter), &opts), b"\r");
                assert_eq!(key::encode(&ev(Key::Tab), &opts), b"\t");
                assert_eq!(key::encode(&ev(Key::Backspace), &opts), b"\x7f");
                // Escape becomes CSI 27 u.
                assert_eq!(key::encode(&ev(Key::Escape), &opts), b"\x1b[27u");
                // Plain 'a' emits raw text.
                let plain_a = KeyEvent {
                    key: Key::KeyA,
                    utf8: b"a",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&plain_a, &opts), b"a");
                // Ctrl+a emits CSI 97;5u.
                let ctrl_a = KeyEvent {
                    mods: mod_bits::CTRL,
                    ..plain_a
                };
                assert_eq!(key::encode(&ctrl_a, &opts), b"\x1b[97;5u");
            }),
            case("t5::key::kitty_report_events_press_repeat_release", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::DISAMBIGUATE | kitty_key_bits::REPORT_EVENTS,
                    ..KeyEncoderOptions::default()
                };
                let mut e = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::CTRL,
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&e, &opts), b"\x1b[97;5u");
                e.action = KeyAction::Repeat;
                assert_eq!(key::encode(&e, &opts), b"\x1b[97;5:2u");
                e.action = KeyAction::Release;
                assert_eq!(key::encode(&e, &opts), b"\x1b[97;5:3u");
                // Enter release suppressed without report_all.
                let mut enter_rel = ev(Key::Enter);
                enter_rel.action = KeyAction::Release;
                assert!(key::encode(&enter_rel, &opts).is_empty());
            }),
            case(
                "t5::key::kitty_report_all_includes_modifiers_and_enter",
                || {
                    let opts = KeyEncoderOptions {
                        kitty_flags: kitty_key_bits::REPORT_ALL | kitty_key_bits::REPORT_EVENTS,
                        ..KeyEncoderOptions::default()
                    };
                    assert_eq!(key::encode(&ev(Key::Enter), &opts), b"\x1b[13u");
                    let mut ctrl_l = ev(Key::ControlLeft);
                    ctrl_l.action = KeyAction::Release;
                    ctrl_l.mods = mod_bits::CTRL;
                    assert_eq!(key::encode(&ctrl_l, &opts), b"\x1b[57442;5:3u");
                },
            ),
            case("t5::key::kitty_report_alternates_shifted_and_base", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::REPORT_ALL | kitty_key_bits::REPORT_ALTERNATES,
                    ..KeyEncoderOptions::default()
                };
                // Shifted 'A' on US layout: key='a'(97), shifted='A'(65), mod=2
                let shift_a = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::SHIFT,
                    utf8: b"A",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&shift_a, &opts), b"\x1b[97:65;2u");
                // Non-US layout (Cyrillic 'ф' = U+0444 on physical KeyA): reports base layout 97
                let cyr = KeyEvent {
                    key: Key::KeyA,
                    utf8: "ф".as_bytes(),
                    unshifted_codepoint: 'ф' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&cyr, &opts), b"\x1b[1092::97u");
            }),
            case("t5::key::kitty_report_associated_text", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::REPORT_ALL | kitty_key_bits::REPORT_ASSOCIATED,
                    ..KeyEncoderOptions::default()
                };
                let shift_a = KeyEvent {
                    key: Key::KeyA,
                    mods: mod_bits::SHIFT,
                    utf8: b"A",
                    unshifted_codepoint: 'a' as u32,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&shift_a, &opts), b"\x1b[97;2;65u");
                // Ctrl prevents associated text.
                let ctrl_a = KeyEvent {
                    mods: mod_bits::CTRL,
                    ..shift_a
                };
                assert_eq!(key::encode(&ctrl_a, &opts), b"\x1b[97;5u");
            }),
            case("t5::key::kitty_special_arrow_with_events", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::DISAMBIGUATE | kitty_key_bits::REPORT_EVENTS,
                    ..KeyEncoderOptions::default()
                };
                let mut up = ev(Key::ArrowUp);
                assert_eq!(key::encode(&up, &opts), b"\x1b[1;1:1A");
                up.action = KeyAction::Release;
                assert_eq!(key::encode(&up, &opts), b"\x1b[1;1:3A");
            }),
            case("t5::key::kitty_overrides_win32_input", || {
                let opts = KeyEncoderOptions {
                    kitty_flags: kitty_key_bits::DISAMBIGUATE,
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                assert_eq!(key::encode(&ev(Key::Escape), &opts), b"\x1b[27u");
            }),
            case("t5::key::win32_ctrl_enter_press_and_release", || {
                let opts = KeyEncoderOptions {
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                let mut e = KeyEvent {
                    key: Key::Enter,
                    mods: mod_bits::CTRL,
                    ..KeyEvent::default()
                };
                assert_eq!(key::encode(&e, &opts), b"\x1b[13;28;10;1;8;1_");
                e.action = KeyAction::Release;
                assert_eq!(key::encode(&e, &opts), b"\x1b[13;28;10;0;8;1_");
            }),
            case("t5::key::win32_arrow_enhanced_flag", || {
                let opts = KeyEncoderOptions {
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                // ArrowUp: VK=0x26(38), SC=0x48(72) with E0 enhanced bit (256)
                assert_eq!(
                    key::encode(&ev(Key::ArrowUp), &opts),
                    b"\x1b[38;72;0;1;256;1_"
                );
            }),
            case("t5::key::win32_ctrl_pause_is_vk_cancel_break", || {
                let opts = KeyEncoderOptions {
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                let e = KeyEvent {
                    key: Key::Pause,
                    mods: mod_bits::CTRL,
                    ..KeyEvent::default()
                };
                // VK_CANCEL=3, SC=0x46(70), char=3, enhanced(256)+left_ctrl(8)=264
                assert_eq!(key::encode(&e, &opts), b"\x1b[3;70;3;1;264;1_");
            }),
            case("t5::key::win32_non_bmp_splits_into_surrogate_pair", || {
                let opts = KeyEncoderOptions {
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                let e = KeyEvent {
                    key: Key::KeyA,
                    utf8: "😀".as_bytes(), // U+1F600 -> 0xD83D (55357), 0xDE00 (56832)
                    ..KeyEvent::default()
                };
                assert_eq!(
                    key::encode(&e, &opts),
                    b"\x1b[65;30;55357;1;0;1_\x1b[65;30;56832;1;0;1_"
                );
            }),
            case(
                "t5::key::win32_explicit_win32_fields_override_tables",
                || {
                    let opts = KeyEncoderOptions {
                        win32_input: true,
                        ..KeyEncoderOptions::default()
                    };
                    let e = KeyEvent {
                        key: Key::Unidentified,
                        win32: KeyWin32 {
                            virtual_key: 0x41,
                            scan_code: 0x1E,
                            extended: false,
                            has_unicode_char: true,
                            unicode_char: b'a' as u16,
                        },
                        ..KeyEvent::default()
                    };
                    assert_eq!(key::encode(&e, &opts), b"\x1b[65;30;97;1;0;1_");
                },
            ),
            case("t5::key::win32_numpad_nav_when_numlock_off", || {
                let opts = KeyEncoderOptions {
                    win32_input: true,
                    ..KeyEncoderOptions::default()
                };
                // Numpad8 without NumLock -> VK_UP (38), SC=0x48(72), char=0, not enhanced
                assert_eq!(
                    key::encode(&ev(Key::Numpad8), &opts),
                    b"\x1b[38;72;0;1;0;1_"
                );
                // With NumLock on -> VK_NUMPAD8 (104), char='8'(56), num_lock bit(32)
                let mut nl = ev(Key::Numpad8);
                nl.mods = mod_bits::NUM_LOCK;
                assert_eq!(key::encode(&nl, &opts), b"\x1b[104;72;56;1;32;1_");
            }),
            case("t5::key::from_terminal_syncs_all_modes", || {
                let mut t = Terminal::new(Config::new(80, 24));
                t.feed(b"\x1b[?1h\x1b=\x1b[?67h\x1b[>4;2m\x1b[>3u");
                let opts = KeyEncoderOptions::from_terminal(&t);
                assert!(opts.cursor_key_application);
                assert!(opts.keypad_key_application);
                assert!(opts.backarrow_key_mode);
                assert!(opts.modify_other_keys_state_2);
                assert_eq!(opts.kitty_flags, 3);
                assert!(!opts.win32_input);
            }),
            case("t5::key::key_from_i32_bounds", || {
                assert_eq!(Key::from_i32(0), Some(Key::Unidentified));
                assert_eq!(Key::from_i32(175), Some(Key::Paste));
                assert_eq!(Key::from_i32(-1), None);
                assert_eq!(Key::from_i32(176), None);
            }),
        ]
    }
}
