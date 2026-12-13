//! T2 DEC/ANSI modes, alternate screen, tabstops, charsets, reverse wrap,
//! Kitty keyboard stack, and query response conformance suite.
//!
//! Translated from Ghostty's:
//! - `src/terminal/modes.zig` (8 tests)
//! - `src/terminal/Tabstops.zig` (6 tests)
//! - `src/terminal/charsets.zig` + `Terminal.zig` charset slice (8 tests)
//! - `src/terminal/Terminal.zig` alt screen & reverse wrap slice (16 tests)
//! - `src/terminal/kitty/key.zig` (6 tests)
//! - `src/terminal/stream_terminal.zig` query responses slice (16 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::action::{ActiveCharsetBank, Charset, CharsetSlot, Mode};
use nd7term::charsets::{CharsetState, map_codepoint};
use nd7term::grid::{
    ColorScheme, Config, DeviceAttributes, KittyKeyboardStack, MouseEventMode, MouseFormat,
    ReplyCollector, ScreenId, StyleColor, Terminal,
};
use nd7term::modes::{ModeReport, ModeReportState, ModeState, ModeTag, default_configurable};
use nd7term::tabstops::{DEFAULT_INTERVAL, Tabstops};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t2_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(60);
    cases.extend(modes_tests::cases());
    cases.extend(tabstops_tests::cases());
    cases.extend(charsets_tests::cases());
    cases.extend(alt_screen_and_reverse_wrap_tests::cases());
    cases.extend(kitty_keyboard_tests::cases());
    cases.extend(query_tests::cases());

    assert_eq!(cases.len(), 60, "expected 60 translated T2 test cases");
    ratchet::run_suite("t2::", &expected, &cases);
}

fn plain(t: &Terminal) -> String {
    String::from_utf8(t.format_plain(true, false)).expect("valid utf8")
}

// =============================================================================
// DEC/ANSI Modes tests (translated from Ghostty `src/terminal/modes.zig`)
// =============================================================================
mod modes_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::modes::mode_from_int_ansi_vs_dec",
                mode_from_int_ansi_vs_dec,
            ),
            case(
                "t2::modes::mode_from_int_rejects_high_bit",
                mode_from_int_rejects_high_bit,
            ),
            case(
                "t2::modes::mode_tag_packed_round_trip",
                mode_tag_packed_round_trip,
            ),
            case(
                "t2::modes::default_values_match_ghostty",
                default_values_match_ghostty,
            ),
            case(
                "t2::modes::default_configurable_exclusions",
                default_configurable_exclusions,
            ),
            case(
                "t2::modes::save_restore_and_reset_defaults",
                save_restore_and_reset_defaults,
            ),
            case(
                "t2::modes::decrpm_permanently_reset_modes",
                decrpm_permanently_reset_modes,
            ),
            case(
                "t2::modes::xtsave_xtrestore_via_csi",
                xtsave_xtrestore_via_csi,
            ),
        ]
    }

    fn mode_from_int_ansi_vs_dec() {
        assert_eq!(Mode::from_int(4, true), Some(Mode::Insert));
        assert_eq!(Mode::from_int(4, false), Some(Mode::SlowScroll));
        assert_eq!(Mode::from_int(9, true), None);
        assert_eq!(Mode::from_int(9, false), Some(Mode::MouseEventX10));
        assert_eq!(Mode::from_int(14, true), None);
        assert_eq!(Mode::from_int(25, false), Some(Mode::CursorVisible));
    }

    fn mode_from_int_rejects_high_bit() {
        assert_eq!(Mode::from_int(4 | 0x8000, false), None);
        assert_eq!(Mode::from_int(u16::MAX, true), None);
    }

    fn mode_tag_packed_round_trip() {
        let dec = ModeTag::from_mode(Mode::CursorKeys);
        assert_eq!(dec.to_packed(), 1);
        assert_eq!(ModeTag::from_packed(1).to_mode(), Some(Mode::CursorKeys));

        let ansi = ModeTag::from_mode(Mode::Insert);
        assert_eq!(ansi.to_packed(), 4 | 0x8000);
        assert_eq!(
            ModeTag::from_packed(4 | 0x8000).to_mode(),
            Some(Mode::Insert)
        );
    }

    fn default_values_match_ghostty() {
        let st = ModeState::new();
        assert!(st.get(Mode::SendReceiveMode));
        assert!(st.get(Mode::Wraparound));
        assert!(st.get(Mode::CursorVisible));
        assert!(st.get(Mode::MouseAlternateScroll));
        assert!(st.get(Mode::IgnoreKeypadWithNumlock));
        assert!(st.get(Mode::AltEscPrefix));
        assert!(!st.get(Mode::Insert));
        assert!(!st.get(Mode::Origin));
        assert!(!st.get(Mode::BracketedPaste));
        assert!(!st.get(Mode::GraphemeCluster));
    }

    fn default_configurable_exclusions() {
        assert!(default_configurable(Mode::Wraparound));
        assert!(default_configurable(Mode::CursorVisible));
        assert!(default_configurable(Mode::BracketedPaste));
        assert!(default_configurable(Mode::Insert));
        // Transitional / side-effect modes are excluded.
        assert!(!default_configurable(Mode::Origin));
        assert!(!default_configurable(Mode::AltScreen));
        assert!(!default_configurable(Mode::AltScreenSaveCursorClearEnter));
        assert!(!default_configurable(Mode::EnableLeftAndRightMargin));
        assert!(!default_configurable(Mode::SynchronizedOutput));
        assert!(!default_configurable(Mode::MouseEventNormal));
        assert!(!default_configurable(Mode::MouseFormatSgr));
    }

    fn save_restore_and_reset_defaults() {
        let mut st = ModeState::new();
        st.set(Mode::BracketedPaste, true);
        st.save(Mode::BracketedPaste);
        st.set(Mode::BracketedPaste, false);
        assert!(st.restore(Mode::BracketedPaste));
        assert!(st.get(Mode::BracketedPaste));

        st.set_default(Mode::Wraparound, false);
        assert!(!st.get(Mode::Wraparound));
        st.set(Mode::Wraparound, true);
        st.reset();
        assert!(!st.get(Mode::Wraparound));
        assert!(!st.get(Mode::BracketedPaste));
    }

    fn decrpm_permanently_reset_modes() {
        let st = ModeState::new();
        // DEC 117 (DECECM)
        let r = st.get_report(ModeTag {
            value: 117,
            ansi: false,
        });
        assert_eq!(r.state, ModeReportState::PermanentlyReset);

        // Unimplemented ANSI modes 1, 5, 7, 10, 11, 13..=19
        for v in [1u16, 5, 7, 10, 11, 13, 14, 15, 16, 17, 18, 19] {
            let r = st.get_report(ModeTag {
                value: v,
                ansi: true,
            });
            assert_eq!(r.state, ModeReportState::PermanentlyReset);
        }

        // Unknown mode
        let unk = st.get_report(ModeTag {
            value: 9999,
            ansi: false,
        });
        assert_eq!(unk.state, ModeReportState::NotRecognized);
        let mut buf = [0u8; ModeReport::MAX_SIZE];
        let n = unk.encode(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"\x1b[?9999;0$y");
    }

    fn xtsave_xtrestore_via_csi() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[?25l\x1b[?7l\x1b[?25s\x1b[?7s");
        t.feed(b"\x1b[?25h\x1b[?7h");
        assert!(t.cursor_visible());
        assert!(t.get_mode(Mode::Wraparound));
        t.feed(b"\x1b[?25r\x1b[?7r");
        assert!(!t.cursor_visible());
        assert!(!t.get_mode(Mode::Wraparound));
    }
}

// =============================================================================
// Tabstops tests (translated from Ghostty `src/terminal/Tabstops.zig` + `Terminal.zig`)
// =============================================================================
mod tabstops_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::tabstops::basic_set_unset_and_interval",
                basic_set_unset_and_interval,
            ),
            case(
                "t2::tabstops::dynamic_resize_preserves_stops",
                dynamic_resize_preserves_stops,
            ),
            case(
                "t2::tabstops::hts_and_tbc_current_and_all",
                hts_and_tbc_current_and_all,
            ),
            case(
                "t2::tabstops::ht_respects_right_margin",
                ht_respects_right_margin,
            ),
            case(
                "t2::tabstops::cbt_respects_origin_left_margin",
                cbt_respects_origin_left_margin,
            ),
            case(
                "t2::tabstops::ris_resets_tabs_decstr_preserves_tabs",
                ris_resets_tabs_decstr_preserves_tabs,
            ),
        ]
    }

    fn basic_set_unset_and_interval() {
        let mut t = Tabstops::new(80, DEFAULT_INTERVAL);
        assert!(!t.get(0));
        assert!(t.get(8));
        assert!(t.get(16));
        assert!(!t.get(79));
        t.set(3);
        assert!(t.get(3));
        t.unset(3);
        assert!(!t.get(3));
        t.unset(3); // no-op
        assert!(!t.get(3));
        t.reset(4);
        assert!(t.get(4));
        assert!(!t.get(5));
        assert!(t.get(8));
    }

    fn dynamic_resize_preserves_stops() {
        let mut t = Tabstops::new(80, 0);
        let cap = t.capacity();
        t.resize(cap + 5);
        assert_eq!(t.capacity(), cap + 8);
        t.set(cap + 4);
        assert!(t.get(cap + 4));
        assert!(!t.get(cap + 3));
        t.resize(cap + 9);
        assert!(t.get(cap + 4));
        assert!(!t.get(cap + 8));
    }

    fn hts_and_tbc_current_and_all() {
        let mut t = Terminal::new(Config::new(20, 2));
        // Clear all stops, then set at col 3 and col 11.
        t.feed(b"\x1b[3g\x1b[1;4H\x1bH\x1b[1;12H\x1bH");
        t.feed(b"\x1b[1;1H\t");
        assert_eq!(t.cursor_x(), 3);
        t.feed(b"\t");
        assert_eq!(t.cursor_x(), 11);
        // Clear stop at col 11.
        t.feed(b"\x1b[0g\x1b[1;1H\x1b[2I");
        assert_eq!(t.cursor_x(), 19);
    }

    fn ht_respects_right_margin() {
        let mut t = Terminal::new(Config::new(20, 2));
        t.feed(b"\x1b[?69h\x1b[1;6s\x1b[1;1H\t");
        assert_eq!(t.cursor_x(), 5);
    }

    fn cbt_respects_origin_left_margin() {
        let mut t = Terminal::new(Config::new(20, 2));
        t.feed(b"\x1b[?69h\x1b[4;18s\x1b[?6h");
        t.feed(b"\x1b[1;10H\x1b[5Z");
        assert_eq!(t.cursor_x(), 3);
    }

    fn ris_resets_tabs_decstr_preserves_tabs() {
        let mut t = Terminal::new(Config::new(20, 2));
        t.feed(b"\x1b[3g\x1b[1;5H\x1bH\x1b[!p\x1b[1;1H\t");
        assert_eq!(t.cursor_x(), 4);
        // RIS restores 8-column stops.
        t.feed(b"\x1bc\t");
        assert_eq!(t.cursor_x(), 8);
    }
}

// =============================================================================
// Charsets tests (translated from Ghostty `charsets.zig` + `Terminal.zig`)
// =============================================================================
mod charsets_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::charsets::british_and_dec_special_tables",
                british_and_dec_special_tables,
            ),
            case(
                "t2::charsets::g0_dec_special_box_drawing",
                g0_dec_special_box_drawing,
            ),
            case(
                "t2::charsets::g1_shift_out_and_shift_in",
                g1_shift_out_and_shift_in,
            ),
            case(
                "t2::charsets::g2_g3_locking_shifts_ls2_ls3",
                g2_g3_locking_shifts_ls2_ls3,
            ),
            case(
                "t2::charsets::ss2_and_ss3_single_shift",
                ss2_and_ss3_single_shift,
            ),
            case(
                "t2::charsets::single_shift_consumed_by_combining_mark",
                single_shift_consumed_by_combining_mark,
            ),
            case(
                "t2::charsets::wide_codepoint_unmapped_in_charset",
                wide_codepoint_unmapped_in_charset,
            ),
            case(
                "t2::charsets::decsc_decrc_saves_and_restores_charset",
                decsc_decrc_saves_and_restores_charset,
            ),
        ]
    }

    fn british_and_dec_special_tables() {
        assert_eq!(map_codepoint(b'#' as u32, Charset::British), 0x00A3);
        assert_eq!(map_codepoint(b'a' as u32, Charset::DecSpecial), 0x2592);
        assert_eq!(map_codepoint(b'q' as u32, Charset::DecSpecial), 0x2500);
        assert_eq!(map_codepoint(b'x' as u32, Charset::DecSpecial), 0x2502);
        let st = CharsetState::new();
        assert!(st.is_ascii_identity());
        assert_eq!(st.gl(), CharsetSlot::G0);
        assert_eq!(st.gr(), CharsetSlot::G1);
        let mut st2 = st;
        st2.invoke(ActiveCharsetBank::Gl, CharsetSlot::G2, true);
        assert_eq!(st2.single_shift(), Some(CharsetSlot::G2));
    }

    fn g0_dec_special_box_drawing() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b(0lqk\x1b(Bq");
        assert_eq!(plain(&t), "┌─┐q");
    }

    fn g1_shift_out_and_shift_in() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b)A\x0e#\x0f#");
        assert_eq!(plain(&t), "£#");
    }

    fn g2_g3_locking_shifts_ls2_ls3() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b*0\x1b+A\x1bnq\x1bo#\x0fq#");
        assert_eq!(plain(&t), "─£q#");
    }

    fn ss2_and_ss3_single_shift() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b*0\x1b+A\x1bNqq\x1bO##");
        assert_eq!(plain(&t), "─q£#");
    }

    fn single_shift_consumed_by_combining_mark() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b*0e\x1bN\xcc\x81q");
        // Single shift was consumed by U+0301, so trailing 'q' stays ASCII 'q'.
        assert_eq!(plain(&t), "e\u{0301}q");
    }

    fn wide_codepoint_unmapped_in_charset() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed("\x1b(0q中q".as_bytes());
        assert_eq!(plain(&t), "─中─");
    }

    fn decsc_decrc_saves_and_restores_charset() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b(0\x1b[1;2H\x1b7\x1b[1;1H\x1b(Bq\x1b8q");
        assert_eq!(plain(&t), "q─");
    }
}

// =============================================================================
// Alternate screen, reverse wrap, mouse modes, soft/full reset tests
// =============================================================================
mod alt_screen_and_reverse_wrap_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::alt_screen::mode_47_preserves_alt_and_copies_cursor",
                mode_47_preserves_alt_and_copies_cursor,
            ),
            case(
                "t2::alt_screen::mode_1047_clears_alt_on_exit",
                mode_1047_clears_alt_on_exit,
            ),
            case(
                "t2::alt_screen::mode_1049_saves_clears_and_restores",
                mode_1049_saves_clears_and_restores,
            ),
            case(
                "t2::alt_screen::no_scrollback_created_on_alt",
                no_scrollback_created_on_alt,
            ),
            case(
                "t2::alt_screen::charset_carries_across_switch",
                charset_carries_across_switch,
            ),
            case(
                "t2::alt_screen::independent_saved_cursors_per_screen",
                independent_saved_cursors_per_screen,
            ),
            case(
                "t2::alt_screen::ris_returns_to_primary_and_drops_alt",
                ris_returns_to_primary_and_drops_alt,
            ),
            case(
                "t2::alt_screen::hyperlink_cleared_on_screen_switch",
                hyperlink_cleared_on_screen_switch,
            ),
            case(
                "t2::reverse_wrap::mode_45_wraps_across_soft_wrap",
                mode_45_wraps_across_soft_wrap,
            ),
            case(
                "t2::reverse_wrap::mode_45_stops_on_hard_newline",
                mode_45_stops_on_hard_newline,
            ),
            case(
                "t2::reverse_wrap::mode_45_pending_wrap_decrements_count",
                mode_45_pending_wrap_decrements_count,
            ),
            case(
                "t2::reverse_wrap::mode_45_requires_wraparound_enabled",
                mode_45_requires_wraparound_enabled,
            ),
            case(
                "t2::reverse_wrap::mode_1045_wraps_hard_lines_and_bottom",
                mode_1045_wraps_hard_lines_and_bottom,
            ),
            case(
                "t2::reverse_wrap::mode_1045_priority_over_mode_45",
                mode_1045_priority_over_mode_45,
            ),
            case(
                "t2::modes::mouse_event_and_format_modes",
                mouse_event_and_format_modes,
            ),
            case(
                "t2::modes::decstr_resets_only_soft_reset_modes",
                decstr_resets_only_soft_reset_modes,
            ),
        ]
    }

    fn mode_47_preserves_alt_and_copies_cursor() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"MAIN\x1b[2;4H\x1b[?47h");
        assert_eq!(t.active_screen(), ScreenId::Alternate);
        assert_eq!((t.cursor_x(), t.cursor_y()), (3, 1));
        t.feed(b"ALT\x1b[?47l");
        assert_eq!(t.active_screen(), ScreenId::Primary);
        assert_eq!(plain(&t), "MAIN");
        assert_eq!((t.cursor_x(), t.cursor_y()), (6, 1));
        // Re-entering with 47 keeps prior alt screen contents.
        t.feed(b"\x1b[?47h");
        assert_eq!(plain(&t), "\n   ALT");
    }

    fn mode_1047_clears_alt_on_exit() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"MAIN\x1b[?1047hALT\x1b[?1047l");
        assert_eq!(t.active_screen(), ScreenId::Primary);
        assert_eq!(plain(&t), "MAIN");
        t.feed(b"\x1b[?1047h");
        assert_eq!(plain(&t), "");
    }

    fn mode_1049_saves_clears_and_restores() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[32mMAIN\x1b[3;5H\x1b[?1049h");
        assert_eq!(t.active_screen(), ScreenId::Alternate);
        assert_eq!(plain(&t), "");
        t.feed(b"\x1b[0mALT\x1b[1;1H");
        t.feed(b"\x1b[?1049l");
        assert_eq!(t.active_screen(), ScreenId::Primary);
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 2));
        assert_eq!(t.cursor_sgr_style().fg, StyleColor::Palette(2));
        assert_eq!(plain(&t), "MAIN");
    }

    fn no_scrollback_created_on_alt() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"\x1b[?1049h1\r\n2\r\n3\r\n4\x1b[2S");
        assert_eq!(t.scrollback_rows(), 0);
        assert_eq!(t.total_rows(), 2);
    }

    fn charset_carries_across_switch() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b(0\x1b[?47hq");
        assert_eq!(plain(&t), "─");
    }

    fn independent_saved_cursors_per_screen() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[2;3H\x1b7\x1b[?47h\x1b[4;7H\x1b7\x1b[1;1H\x1b8");
        assert_eq!((t.cursor_x(), t.cursor_y()), (6, 3));
        t.feed(b"\x1b[?47l\x1b8");
        assert_eq!((t.cursor_x(), t.cursor_y()), (2, 1));
    }

    fn ris_returns_to_primary_and_drops_alt() {
        let mut t = Terminal::new(Config::new(10, 3));
        t.feed(b"MAIN\x1b[?47hALT\x1bc");
        assert_eq!(t.active_screen(), ScreenId::Primary);
        assert_eq!(plain(&t), "");
        t.feed(b"\x1b[?47h");
        assert_eq!(plain(&t), "");
    }

    fn hyperlink_cleared_on_screen_switch() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b]8;;https://ex.io\x1b\\a\x1b[?47hb");
        let (p, ly) = t.resolve_active_page(0).unwrap();
        assert_eq!(p.cell_hyperlink_uri(1, ly), None);
    }

    fn mode_45_wraps_across_soft_wrap() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?45habcdef\x1b[2D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 0));
    }

    fn mode_45_stops_on_hard_newline() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?45habc\r\nd\x1b[5D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 1));
    }

    fn mode_45_pending_wrap_decrements_count() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?45habcde");
        assert!(t.pending_wrap());
        t.feed(b"\x08");
        assert!(!t.pending_wrap());
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 0));
    }

    fn mode_45_requires_wraparound_enabled() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?45habcdef\x1b[?7l\x1b[2D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 1));
    }

    fn mode_1045_wraps_hard_lines_and_bottom() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?1045h\x1b[1;1H\x1b[1D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 2));
        t.feed(b"\x1b[2;1H\x1b[1D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 0));
    }

    fn mode_1045_priority_over_mode_45() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"\x1b[?45h\x1b[?1045h\x1b[1;1H\x1b[1D");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 2));
    }

    fn mouse_event_and_format_modes() {
        let mut t = Terminal::new(Config::new(10, 4));
        assert_eq!(t.mouse_event_mode(), MouseEventMode::None);
        assert_eq!(t.mouse_format(), MouseFormat::X10);
        t.feed(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(t.mouse_event_mode(), MouseEventMode::Button);
        assert_eq!(t.mouse_format(), MouseFormat::Sgr);
        t.feed(b"\x1b[?1003h\x1b[?1016h");
        assert_eq!(t.mouse_event_mode(), MouseEventMode::Any);
        assert_eq!(t.mouse_format(), MouseFormat::SgrPixels);
        t.feed(b"\x1b[?1003l\x1b[?1016l");
        assert_eq!(t.mouse_event_mode(), MouseEventMode::None);
        assert_eq!(t.mouse_format(), MouseFormat::X10);
    }

    fn decstr_resets_only_soft_reset_modes() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[?25l\x1b[?2004h\x1b[!p");
        // CursorVisible is in DECSTR reset set; BracketedPaste is NOT.
        assert!(t.cursor_visible());
        assert!(t.get_mode(Mode::BracketedPaste));
    }
}

// =============================================================================
// Kitty keyboard stack tests (translated from Ghostty `kitty/key.zig`)
// =============================================================================
mod kitty_keyboard_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::kitty_keyboard::push_pop_and_wraparound",
                push_pop_and_wraparound,
            ),
            case(
                "t2::kitty_keyboard::pop_large_resets_stack",
                pop_large_resets_stack,
            ),
            case(
                "t2::kitty_keyboard::set_or_not_operations",
                set_or_not_operations,
            ),
            case("t2::kitty_keyboard::masks_to_5_bits", masks_to_5_bits),
            case(
                "t2::kitty_keyboard::independent_per_screen",
                independent_per_screen,
            ),
            case(
                "t2::kitty_keyboard::csi_sequences_and_query",
                csi_sequences_and_query,
            ),
        ]
    }

    fn push_pop_and_wraparound() {
        let mut s = KittyKeyboardStack::new();
        assert_eq!(s.current(), 0);
        for i in 1u8..=10 {
            s.push(i);
            assert_eq!(s.current(), i);
        }
        s.pop(1);
        assert_eq!(s.current(), 9);
        s.pop(7);
        assert_eq!(s.current(), 0);
    }

    fn pop_large_resets_stack() {
        let mut s = KittyKeyboardStack::new();
        s.push(3);
        s.push(7);
        s.pop(1000);
        assert_eq!(s.current(), 0);
    }

    fn set_or_not_operations() {
        let mut s = KittyKeyboardStack::new();
        s.set(0b00101);
        assert_eq!(s.current(), 0b00101);
        s.set_or(0b01010);
        assert_eq!(s.current(), 0b01111);
        s.set_not(0b00011);
        assert_eq!(s.current(), 0b01100);
    }

    fn masks_to_5_bits() {
        let mut s = KittyKeyboardStack::new();
        s.push(0xFF);
        assert_eq!(s.current(), 0x1F);
    }

    fn independent_per_screen() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[>3u\x1b[?1049h");
        assert_eq!(t.kitty_keyboard_flags(), 0);
        t.feed(b"\x1b[>5u");
        assert_eq!(t.kitty_keyboard_flags(), 5);
        t.feed(b"\x1b[?1049l");
        assert_eq!(t.kitty_keyboard_flags(), 3);
    }

    fn csi_sequences_and_query() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(
            b"\x1b[>1u\x1b[=4;2u\x1b[?u\x1b[=1;3u\x1b[?u\x1b[<1u\x1b[?u",
            &mut col,
        );
        assert_eq!(col.bytes, b"\x1b[?5u\x1b[?4u\x1b[?0u");
    }
}

// =============================================================================
// Query response tests (translated from Ghostty `stream_terminal.zig`)
// =============================================================================
mod query_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t2::queries::da1_default_and_custom",
                da1_default_and_custom,
            ),
            case("t2::queries::da2_and_da3", da2_and_da3),
            case(
                "t2::queries::da_none_silently_ignored",
                da_none_silently_ignored,
            ),
            case("t2::queries::dsr_operating_status", dsr_operating_status),
            case(
                "t2::queries::dsr_cursor_position_normal_and_origin",
                dsr_cursor_position_normal_and_origin,
            ),
            case(
                "t2::queries::dsr_extended_cursor_position",
                dsr_extended_cursor_position,
            ),
            case(
                "t2::queries::dsr_fixed_hardware_reports",
                dsr_fixed_hardware_reports,
            ),
            case(
                "t2::queries::dsr_keyboard_status_by_conformance",
                dsr_keyboard_status_by_conformance,
            ),
            case(
                "t2::queries::dsr_color_scheme_dark_and_light",
                dsr_color_scheme_dark_and_light,
            ),
            case(
                "t2::queries::decrqm_dec_and_ansi_modes",
                decrqm_dec_and_ansi_modes,
            ),
            case(
                "t2::queries::decrqm_permanently_reset_and_unknown",
                decrqm_permanently_reset_and_unknown,
            ),
            case(
                "t2::queries::decrqm_mode_5522_requires_clipboard_read",
                decrqm_mode_5522_requires_clipboard_read,
            ),
            case(
                "t2::queries::xtversion_default_and_custom",
                xtversion_default_and_custom,
            ),
            case(
                "t2::queries::modify_other_keys_query",
                modify_other_keys_query,
            ),
            case(
                "t2::queries::enquiry_and_bell_effects",
                enquiry_and_bell_effects,
            ),
            case(
                "t2::queries::csi_21_t_title_reporting_off_by_default",
                csi_21_t_title_reporting_off_by_default,
            ),
        ]
    }

    fn da1_default_and_custom() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector {
            device_attributes: Some(DeviceAttributes::default()),
            ..Default::default()
        };
        t.feed_with_effects(b"\x1b[c", &mut col);
        assert_eq!(col.bytes, b"\x1b[?62;22c");

        col.bytes.clear();
        col.device_attributes = Some(DeviceAttributes {
            primary_conformance_level: 64,
            primary_features: vec![1, 6, 22, 52],
            ..Default::default()
        });
        t.feed_with_effects(b"\x1b[0c", &mut col);
        assert_eq!(col.bytes, b"\x1b[?64;1;6;22;52c");
    }

    fn da2_and_da3() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector {
            device_attributes: Some(DeviceAttributes {
                secondary_device_type: 1,
                secondary_firmware_version: 10,
                secondary_rom_cartridge: 0,
                tertiary_unit_id: 0x00AB_CDEF,
                ..Default::default()
            }),
            ..Default::default()
        };
        t.feed_with_effects(b"\x1b[>c\x1b[=c", &mut col);
        assert_eq!(col.bytes, b"\x1b[>1;10;0c\x1bP!|00ABCDEF\x1b\\");
    }

    fn da_none_silently_ignored() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[c\x1b[>c\x1b[=c", &mut col);
        assert!(col.bytes.is_empty());
    }

    fn dsr_operating_status() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[5n", &mut col);
        assert_eq!(col.bytes, b"\x1b[0n");
    }

    fn dsr_cursor_position_normal_and_origin() {
        let mut t = Terminal::new(Config::new(10, 6));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[3;4H\x1b[6n", &mut col);
        assert_eq!(col.bytes, b"\x1b[3;4R");

        col.bytes.clear();
        t.feed_with_effects(
            b"\x1b[2;5r\x1b[?69h\x1b[3;8s\x1b[?6h\x1b[2;3H\x1b[6n",
            &mut col,
        );
        assert_eq!(col.bytes, b"\x1b[2;3R");
    }

    fn dsr_extended_cursor_position() {
        let mut t = Terminal::new(Config::new(10, 6));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[4;7H\x1b[?6n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?4;7;1R");
    }

    fn dsr_fixed_hardware_reports() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(
            b"\x1b[?15n\x1b[?25n\x1b[?55n\x1b[?56n\x1b[?62n\x1b[?75n\x1b[?85n",
            &mut col,
        );
        assert_eq!(
            col.bytes,
            b"\x1b[?13n\x1b[?21n\x1b[?50n\x1b[?57;0n\x1b[0*{\x1b[?70n\x1b[?83n"
        );
    }

    fn dsr_keyboard_status_by_conformance() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?26n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?27;0n");

        col.bytes.clear();
        col.device_attributes = Some(DeviceAttributes {
            primary_conformance_level: 63,
            ..Default::default()
        });
        t.feed_with_effects(b"\x1b[?26n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?27;0;0n");

        col.bytes.clear();
        col.device_attributes = Some(DeviceAttributes {
            primary_conformance_level: 64,
            ..Default::default()
        });
        t.feed_with_effects(b"\x1b[?26n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?27;0;0;0n");
    }

    fn dsr_color_scheme_dark_and_light() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?996n", &mut col);
        assert!(col.bytes.is_empty());

        col.color_scheme = Some(ColorScheme::Dark);
        t.feed_with_effects(b"\x1b[?996n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?997;1n");

        col.bytes.clear();
        col.color_scheme = Some(ColorScheme::Light);
        t.feed_with_effects(b"\x1b[?996n", &mut col);
        assert_eq!(col.bytes, b"\x1b[?997;2n");
    }

    fn decrqm_dec_and_ansi_modes() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?7$p\x1b[4h\x1b[4$p\x1b[4l\x1b[4$p", &mut col);
        assert_eq!(col.bytes, b"\x1b[?7;1$y\x1b[4;1$y\x1b[4;2$y");
    }

    fn decrqm_permanently_reset_and_unknown() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?117$p\x1b[14$p\x1b[?9999$p", &mut col);
        assert_eq!(col.bytes, b"\x1b[?117;4$y\x1b[14;4$y\x1b[?9999;0$y");
    }

    fn decrqm_mode_5522_requires_clipboard_read() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?5522$p", &mut col);
        assert_eq!(col.bytes, b"\x1b[?5522;0$y");
    }

    fn xtversion_default_and_custom() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[>q", &mut col);
        assert_eq!(col.bytes, b"\x1bP>|libghostty\x1b\\");

        col.bytes.clear();
        col.xtversion = Some("nd7term 0.1.0".to_string());
        t.feed_with_effects(b"\x1b[>0q", &mut col);
        assert_eq!(col.bytes, b"\x1bP>|nd7term 0.1.0\x1b\\");
    }

    fn modify_other_keys_query() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?4m\x1b[>4;2m\x1b[?4m\x1b[>4;0m\x1b[?4m", &mut col);
        assert_eq!(col.bytes, b"\x1b[>4;0m\x1b[>4;2m\x1b[>4;0m");
    }

    fn enquiry_and_bell_effects() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector {
            enquiry: Some(b"nd7-ans".to_vec()),
            ..Default::default()
        };
        t.feed_with_effects(b"\x07\x05\x07", &mut col);
        assert_eq!(col.bells, 2);
        assert_eq!(col.bytes, b"nd7-ans");
    }

    fn csi_21_t_title_reporting_off_by_default() {
        // Security invariant (AGENTS.md §2): CSI 21 t window title reporting is off by default.
        let mut t = Terminal::new(Config::new(10, 4));
        let mut col = ReplyCollector::default();
        t.feed_with_effects(b"\x1b]2;secret\x07\x1b[21t", &mut col);
        assert!(col.bytes.is_empty());
    }
}
