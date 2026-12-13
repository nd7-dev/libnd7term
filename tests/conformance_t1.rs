//! T1 grid, storage, cursor, scroll region, edit, SGR, and Unicode conformance suite.
//!
//! Translated from Ghostty's:
//! - `src/terminal/style.zig` (6 tests)
//! - `src/terminal/page.zig` (8 tests)
//! - `src/unicode/grapheme.zig` (6 tests)
//! - `src/terminal/Terminal.zig` T1 slice (63 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::action::CursorStyle;
use nd7term::grid::{
    CellWide, Config, MAX_GRAPHEME_SUFFIX_LEN, MAX_HYPERLINK_URI_LEN, PackedCell, Page, Style,
    StyleColor, StyleSet, Terminal, style_flags,
};
use nd7term::unicode::{codepoint_width, grapheme_width};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t1_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(83);
    cases.extend(style_tests::cases());
    cases.extend(page_tests::cases());
    cases.extend(unicode_tests::cases());
    cases.extend(terminal_tests::cases());

    assert_eq!(cases.len(), 83, "expected 83 translated T1 test cases");
    ratchet::run_suite("t1::", &expected, &cases);
}

fn plain(t: &Terminal) -> String {
    String::from_utf8(t.format_plain(true, false)).expect("valid utf8")
}

fn row_wrap(t: &Terminal, active_y: u16) -> bool {
    let (p, ly) = t.resolve_active_page(active_y).expect("active row");
    p.row(ly).expect("row").wrap()
}

fn row_wrap_cont(t: &Terminal, active_y: u16) -> bool {
    let (p, ly) = t.resolve_active_page(active_y).expect("active row");
    p.row(ly).expect("row").wrap_continuation()
}

fn cell_graphemes(t: &Terminal, x: u16, active_y: u16) -> Option<Vec<u32>> {
    let (p, ly) = t.resolve_active_page(active_y)?;
    p.cell_graphemes(x, ly).map(|s| s.to_vec())
}

fn cell_hyperlink_uri(t: &Terminal, x: u16, active_y: u16) -> Option<Vec<u8>> {
    let (p, ly) = t.resolve_active_page(active_y)?;
    p.cell_hyperlink_uri(x, ly).map(|s| s.to_vec())
}

// =============================================================================
// Style & StyleSet tests (translated from Ghostty `src/terminal/style.zig`)
// =============================================================================
mod style_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t1::style::default_is_empty", default_is_empty),
            case(
                "t1::style::flags_and_underline_bits",
                flags_and_underline_bits,
            ),
            case(
                "t1::style::colors_distinguish_fields",
                colors_distinguish_fields,
            ),
            case(
                "t1::style::set_basic_intern_and_dedup",
                set_basic_intern_and_dedup,
            ),
            case(
                "t1::style::set_default_always_zero",
                set_default_always_zero,
            ),
            case(
                "t1::style::sgr_reset_bold_clears_bold_and_faint",
                sgr_reset_bold_clears_bold_and_faint,
            ),
        ]
    }

    fn default_is_empty() {
        let s = Style::default();
        assert!(s.is_default());
        assert_eq!(s.fg, StyleColor::None);
        assert_eq!(s.bg, StyleColor::None);
        assert_eq!(s.underline_color, StyleColor::None);
        assert_eq!(s.flags, 0);
        assert_eq!(s.underline(), 0);
    }

    fn flags_and_underline_bits() {
        let mut s = Style::default();
        s.flags |= style_flags::BOLD | style_flags::ITALIC | style_flags::OVERLINE;
        s.set_underline(3); // curly
        assert_eq!(s.underline(), 3);
        assert_ne!(s.flags & style_flags::BOLD, 0);
        assert_ne!(s.flags & style_flags::ITALIC, 0);
        assert_ne!(s.flags & style_flags::OVERLINE, 0);
        s.set_underline(0);
        assert_eq!(s.underline(), 0);
        assert_ne!(s.flags & style_flags::BOLD, 0);
    }

    fn colors_distinguish_fields() {
        let a = Style {
            fg: StyleColor::Palette(1),
            ..Style::default()
        };
        let b = Style {
            bg: StyleColor::Palette(1),
            ..Style::default()
        };
        let c = Style {
            underline_color: StyleColor::Palette(1),
            ..Style::default()
        };
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(a, c);
    }

    fn set_basic_intern_and_dedup() {
        let mut set = StyleSet::new();
        let s1 = Style {
            fg: StyleColor::Rgb(10, 20, 30),
            flags: style_flags::BOLD,
            ..Style::default()
        };
        let s2 = Style {
            bg: StyleColor::Palette(42),
            ..Style::default()
        };
        let id1 = set.intern(s1);
        let id2 = set.intern(s2);
        assert_ne!(id1, 0);
        assert_ne!(id2, 0);
        assert_ne!(id1, id2);
        assert_eq!(set.intern(s1), id1);
        assert_eq!(set.get(id1), s1);
        assert_eq!(set.get(id2), s2);
    }

    fn set_default_always_zero() {
        let mut set = StyleSet::new();
        assert_eq!(set.intern(Style::default()), 0);
        assert_eq!(set.get(0), Style::default());
    }

    fn sgr_reset_bold_clears_bold_and_faint() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b[1;2;3mA\x1b[22mB");
        let sa = t.active_cell_style(0, 0).unwrap();
        let sb = t.active_cell_style(1, 0).unwrap();
        assert_ne!(sa.flags & style_flags::BOLD, 0);
        assert_ne!(sa.flags & style_flags::FAINT, 0);
        assert_ne!(sa.flags & style_flags::ITALIC, 0);
        assert_eq!(sb.flags & style_flags::BOLD, 0);
        assert_eq!(sb.flags & style_flags::FAINT, 0);
        assert_ne!(sb.flags & style_flags::ITALIC, 0);
    }
}

// =============================================================================
// Page & Cell tests (translated from Ghostty `src/terminal/page.zig`)
// =============================================================================
mod page_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t1::page::cell_is_zero_by_default", cell_is_zero_by_default),
            case(
                "t1::page::init_and_read_write_cells",
                init_and_read_write_cells,
            ),
            case("t1::page::append_grapheme_small", append_grapheme_small),
            case(
                "t1::page::append_grapheme_caps_at_max",
                append_grapheme_caps_at_max,
            ),
            case(
                "t1::page::clear_cell_extras_updates_row_flags",
                clear_cell_extras_updates_row_flags,
            ),
            case(
                "t1::page::hyperlink_intern_dedup_and_uri_cap",
                hyperlink_intern_dedup_and_uri_cap,
            ),
            case(
                "t1::page::cell_protection_flag_bit",
                cell_protection_flag_bit,
            ),
            case(
                "t1::page::move_cell_within_row_preserves_extras",
                move_cell_within_row_preserves_extras,
            ),
        ]
    }

    fn cell_is_zero_by_default() {
        let c = PackedCell::EMPTY;
        assert_eq!(c.raw(), 0);
        assert_eq!(c.cp(), 0);
        assert_eq!(c.style_id(), 0);
        assert_eq!(c.wide(), CellWide::Narrow);
        assert!(!c.has_grapheme());
        assert!(!c.is_protected());
        assert!(!c.has_hyperlink());
    }

    fn init_and_read_write_cells() {
        let mut p = Page::new(8, 4);
        let y = p.push_blank_row();
        assert_eq!(y, 0);
        assert_eq!(p.cols(), 8);
        assert_eq!(p.rows_len(), 1);
        p.row_cells_mut(y)[3] = PackedCell::codepoint('Z' as u32, 0, CellWide::Narrow);
        assert_eq!(p.cell(3, y).unwrap().cp(), 'Z' as u32);
        assert_eq!(p.cell(0, y).unwrap().cp(), 0);
        assert!(p.cell(8, y).is_none());
    }

    fn append_grapheme_small() {
        let mut p = Page::new(8, 4);
        let y = p.push_blank_row();
        p.row_cells_mut(y)[1] = PackedCell::codepoint('e' as u32, 0, CellWide::Narrow);
        assert!(p.append_grapheme(1, y, 0x0301));
        assert!(p.append_grapheme(1, y, 0x0308));
        assert!(p.cell(1, y).unwrap().has_grapheme());
        assert!(p.row(y).unwrap().grapheme());
        assert_eq!(p.cell_graphemes(1, y), Some(&[0x0301, 0x0308][..]));
    }

    fn append_grapheme_caps_at_max() {
        let mut p = Page::new(4, 2);
        let y = p.push_blank_row();
        p.row_cells_mut(y)[0] = PackedCell::codepoint('a' as u32, 0, CellWide::Narrow);
        for i in 0..(MAX_GRAPHEME_SUFFIX_LEN + 20) {
            let ok = p.append_grapheme(0, y, 0x0300 + (i as u32 % 16));
            assert_eq!(ok, i < MAX_GRAPHEME_SUFFIX_LEN);
        }
        assert_eq!(
            p.cell_graphemes(0, y).unwrap().len(),
            MAX_GRAPHEME_SUFFIX_LEN
        );
    }

    fn clear_cell_extras_updates_row_flags() {
        let mut p = Page::new(6, 2);
        let y = p.push_blank_row();
        p.row_cells_mut(y)[0] = PackedCell::codepoint('a' as u32, 0, CellWide::Narrow);
        assert!(p.append_grapheme(0, y, 0x0301));
        let id = p.intern_hyperlink(None, b"https://nd7.dev");
        p.set_cell_hyperlink(0, y, id);
        assert!(p.row(y).unwrap().grapheme());
        assert!(p.row(y).unwrap().hyperlink());

        p.clear_cell_extras(0, y);
        p.update_row_extra_flags(y);
        assert!(!p.cell(0, y).unwrap().has_grapheme());
        assert!(!p.cell(0, y).unwrap().has_hyperlink());
        assert!(!p.row(y).unwrap().grapheme());
        assert!(!p.row(y).unwrap().hyperlink());
    }

    fn hyperlink_intern_dedup_and_uri_cap() {
        let mut p = Page::new(6, 2);
        assert_eq!(p.intern_hyperlink(None, b""), 0);
        let over = vec![b'x'; MAX_HYPERLINK_URI_LEN + 1];
        assert_eq!(p.intern_hyperlink(None, &over), 0);
        let a = p.intern_hyperlink(Some(b"k1"), b"https://a.test");
        let b = p.intern_hyperlink(Some(b"k1"), b"https://a.test");
        let c = p.intern_hyperlink(Some(b"k2"), b"https://a.test");
        assert_ne!(a, 0);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    fn cell_protection_flag_bit() {
        let c = PackedCell::codepoint('X' as u32, 0, CellWide::Narrow).with_protected(true);
        assert!(c.is_protected());
        assert_eq!(c.cp(), 'X' as u32);
        let mut m = c;
        m.set_protected(false);
        assert!(!m.is_protected());
        assert_eq!(m.cp(), 'X' as u32);
    }

    fn move_cell_within_row_preserves_extras() {
        let mut p = Page::new(8, 2);
        let y = p.push_blank_row();
        p.row_cells_mut(y)[1] = PackedCell::codepoint('e' as u32, 0, CellWide::Narrow);
        assert!(p.append_grapheme(1, y, 0x0301));
        let id = p.intern_hyperlink(None, b"https://example.org");
        p.set_cell_hyperlink(1, y, id);

        p.move_cell_within_row(y, 1, 5);
        assert_eq!(p.cell(5, y).unwrap().cp(), 'e' as u32);
        assert_eq!(p.cell_graphemes(5, y), Some(&[0x0301][..]));
        assert_eq!(
            p.cell_hyperlink_uri(5, y),
            Some(&b"https://example.org"[..])
        );
        assert_eq!(p.cell_graphemes(1, y), None);
    }
}

// =============================================================================
// Unicode width & grapheme tests (translated from Ghostty `grapheme.zig`)
// =============================================================================
mod unicode_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t1::unicode::codepoint_width_ascii_and_controls",
                codepoint_width_ascii_and_controls,
            ),
            case(
                "t1::unicode::codepoint_width_cjk_and_emoji",
                codepoint_width_cjk_and_emoji,
            ),
            case(
                "t1::unicode::codepoint_width_combining_and_zwj",
                codepoint_width_combining_and_zwj,
            ),
            case(
                "t1::unicode::grapheme_width_variation_selectors",
                grapheme_width_variation_selectors,
            ),
            case(
                "t1::unicode::grapheme_width_zwj_and_skin_tone",
                grapheme_width_zwj_and_skin_tone,
            ),
            case(
                "t1::unicode::grapheme_width_regional_indicators",
                grapheme_width_regional_indicators,
            ),
        ]
    }

    fn codepoint_width_ascii_and_controls() {
        assert_eq!(codepoint_width(0x00), 0);
        assert_eq!(codepoint_width(0x1B), 0);
        assert_eq!(codepoint_width(0x20), 1);
        assert_eq!(codepoint_width(0x7E), 1);
        assert_eq!(codepoint_width(0x7F), 0);
    }

    fn codepoint_width_cjk_and_emoji() {
        assert_eq!(codepoint_width('中' as u32), 2);
        assert_eq!(codepoint_width('あ' as u32), 2);
        assert_eq!(codepoint_width('한' as u32), 2);
        assert_eq!(codepoint_width('🦀' as u32), 2);
        assert_eq!(codepoint_width('😀' as u32), 2);
    }

    fn codepoint_width_combining_and_zwj() {
        assert_eq!(codepoint_width(0x0301), 0);
        assert_eq!(codepoint_width(0x0308), 0);
        assert_eq!(codepoint_width(0x200D), 0);
        assert_eq!(codepoint_width(0xFE0F), 0);
        assert_eq!(codepoint_width(0xFE0E), 0);
    }

    fn grapheme_width_variation_selectors() {
        // U+2764 HEAVY BLACK HEART: text default (1), +VS16 (2), +VS15 (1).
        let base = grapheme_width(&[0x2764]);
        assert_eq!((base.len, base.width), (1, 1));
        let vs16 = grapheme_width(&[0x2764, 0xFE0F]);
        assert_eq!((vs16.len, vs16.width), (2, 2));
        let vs15 = grapheme_width(&[0x2764, 0xFE0E]);
        assert_eq!((vs15.len, vs15.width), (2, 1));
    }

    fn grapheme_width_zwj_and_skin_tone() {
        // Woman technologist ZWJ sequence -> 1 cluster of len 3, width 2.
        let zwj = grapheme_width(&[0x1F469, 0x200D, 0x1F4BB]);
        assert_eq!((zwj.len, zwj.width), (3, 2));
        // Waving hand + medium skin tone -> len 2, width 2.
        let skin = grapheme_width(&[0x1F44B, 0x1F3FD]);
        assert_eq!((skin.len, skin.width), (2, 2));
        // Keycap '#' + VS16 + U+20E3 -> len 3, width 2.
        let keycap = grapheme_width(&[0x23, 0xFE0F, 0x20E3]);
        assert_eq!((keycap.len, keycap.width), (3, 2));
    }

    fn grapheme_width_regional_indicators() {
        // US flag pair -> 1 cluster of len 2, width 2.
        let us = grapheme_width(&[0x1F1FA, 0x1F1F8]);
        assert_eq!((us.len, us.width), (2, 2));
        // Two flags in sequence segment into two 2-cp clusters, each width 2.
        let both = [0x1F1FA, 0x1F1F8, 0x1F1EF, 0x1F1F5];
        let first = grapheme_width(&both);
        assert_eq!((first.len, first.width), (2, 2));
        let second = grapheme_width(&both[first.len..]);
        assert_eq!((second.len, second.width), (2, 2));
    }
}

// =============================================================================
// Terminal T1 tests (translated from Ghostty `src/terminal/Terminal.zig`)
// =============================================================================
mod terminal_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            // Print, wraparound, and scroll
            case("t1::terminal::input_no_controls", input_no_controls),
            case(
                "t1::terminal::input_basic_wraparound",
                input_basic_wraparound,
            ),
            case(
                "t1::terminal::input_wraparound_dirty",
                input_wraparound_dirty,
            ),
            case("t1::terminal::input_forces_scroll", input_forces_scroll),
            case(
                "t1::terminal::input_unique_style_per_cell",
                input_unique_style_per_cell,
            ),
            case("t1::terminal::soft_wrap_flags", soft_wrap_flags),
            case(
                "t1::terminal::disabled_wraparound_wide_one_space",
                disabled_wraparound_wide_one_space,
            ),
            case(
                "t1::terminal::disabled_wraparound_wide_no_space",
                disabled_wraparound_wide_no_space,
            ),
            // Wide chars and SpacerHead
            case("t1::terminal::print_wide_char", print_wide_char),
            case(
                "t1::terminal::wide_char_edge_creates_spacer_head",
                wide_char_edge_creates_spacer_head,
            ),
            case(
                "t1::terminal::wide_char_single_col_terminal",
                wide_char_single_col_terminal,
            ),
            case("t1::terminal::overwrite_wide_at_0_0", overwrite_wide_at_0_0),
            case(
                "t1::terminal::overwrite_wide_at_col0_clears_prev_spacer_head",
                overwrite_wide_at_col0_clears_prev_spacer_head,
            ),
            case(
                "t1::terminal::overwrite_wide_spacer_tail",
                overwrite_wide_spacer_tail,
            ),
            case(
                "t1::terminal::wide_char_right_margin_no_spacer_head",
                wide_char_right_margin_no_spacer_head,
            ),
            // Zero-width combining marks
            case("t1::terminal::zw_at_start_ignored", zw_at_start_ignored),
            case(
                "t1::terminal::zw_attaches_to_pending_wrap",
                zw_attaches_to_pending_wrap,
            ),
            case(
                "t1::terminal::zw_caps_at_64_codepoints",
                zw_caps_at_64_codepoints,
            ),
            case(
                "t1::terminal::zw_vs16_ignored_on_non_emoji",
                zw_vs16_ignored_on_non_emoji,
            ),
            case(
                "t1::terminal::overwrite_clears_grapheme_data",
                overwrite_clears_grapheme_data,
            ),
            // Hyperlinks
            case("t1::terminal::print_with_hyperlink", print_with_hyperlink),
            case(
                "t1::terminal::print_and_end_hyperlink",
                print_and_end_hyperlink,
            ),
            case(
                "t1::terminal::print_and_change_hyperlink",
                print_and_change_hyperlink,
            ),
            case("t1::terminal::overwrite_hyperlink", overwrite_hyperlink),
            case(
                "t1::terminal::wide_char_right_edge_hyperlink",
                wide_char_right_edge_hyperlink,
            ),
            // Cursor movement, LF, CR, Origin mode
            case("t1::terminal::linefeed_and_cr", linefeed_and_cr),
            case(
                "t1::terminal::linefeed_unsets_pending_wrap",
                linefeed_unsets_pending_wrap,
            ),
            case("t1::terminal::linefeed_mode_lnm", linefeed_mode_lnm),
            case(
                "t1::terminal::cr_origin_mode_moves_to_left_margin",
                cr_origin_mode_moves_to_left_margin,
            ),
            case(
                "t1::terminal::cr_left_of_left_margin_moves_to_zero",
                cr_left_of_left_margin_moves_to_zero,
            ),
            case(
                "t1::terminal::cursor_pos_resets_wrap",
                cursor_pos_resets_wrap,
            ),
            case(
                "t1::terminal::cursor_pos_off_screen_clamps",
                cursor_pos_off_screen_clamps,
            ),
            case(
                "t1::terminal::cursor_pos_relative_to_origin_with_lr",
                cursor_pos_relative_to_origin_with_lr,
            ),
            case(
                "t1::terminal::cursor_pos_saturates_origin_offsets",
                cursor_pos_saturates_origin_offsets,
            ),
            case(
                "t1::terminal::cursor_up_top_margin_behavior",
                cursor_up_top_margin_behavior,
            ),
            case(
                "t1::terminal::cursor_down_bottom_margin_behavior",
                cursor_down_bottom_margin_behavior,
            ),
            case(
                "t1::terminal::cursor_left_stops_at_left_margin",
                cursor_left_stops_at_left_margin,
            ),
            case(
                "t1::terminal::cursor_right_stops_at_right_margin",
                cursor_right_stops_at_right_margin,
            ),
            // Scroll regions (DECSTBM / DECSLRM)
            case(
                "t1::terminal::decstbm_simple_and_bounds",
                decstbm_simple_and_bounds,
            ),
            case(
                "t1::terminal::decstbm_top_equal_bottom_ignored",
                decstbm_top_equal_bottom_ignored,
            ),
            case(
                "t1::terminal::decslrm_requires_mode_69",
                decslrm_requires_mode_69,
            ),
            case(
                "t1::terminal::decslrm_left_and_right",
                decslrm_left_and_right,
            ),
            case(
                "t1::terminal::decslrm_left_equal_right_ignored",
                decslrm_left_equal_right_ignored,
            ),
            // IL / DL / SU / SD / IND / RI
            case(
                "t1::terminal::insert_lines_simple_and_bce",
                insert_lines_simple_and_bce,
            ),
            case(
                "t1::terminal::insert_lines_outside_region_noop",
                insert_lines_outside_region_noop,
            ),
            case(
                "t1::terminal::insert_lines_left_right_margin",
                insert_lines_left_right_margin,
            ),
            case(
                "t1::terminal::insert_lines_resets_wrap",
                insert_lines_resets_wrap,
            ),
            case(
                "t1::terminal::delete_lines_simple_and_bce",
                delete_lines_simple_and_bce,
            ),
            case(
                "t1::terminal::delete_lines_lr_splits_wide_and_spacer_head",
                delete_lines_lr_splits_wide_and_spacer_head,
            ),
            case(
                "t1::terminal::scroll_up_preserves_pending_wrap_and_scrollback",
                scroll_up_preserves_pending_wrap_and_scrollback,
            ),
            case(
                "t1::terminal::scroll_down_lr_and_preserves_pending_wrap",
                scroll_down_lr_and_preserves_pending_wrap,
            ),
            // ICH / DCH / IRM / ECH
            case(
                "t1::terminal::insert_blanks_shifts_graphemes_and_hyperlinks",
                insert_blanks_shifts_graphemes_and_hyperlinks,
            ),
            case(
                "t1::terminal::insert_blanks_wide_straddling_right_margin",
                insert_blanks_wide_straddling_right_margin,
            ),
            case(
                "t1::terminal::insert_mode_pushes_and_no_wrap",
                insert_mode_pushes_and_no_wrap,
            ),
            case(
                "t1::terminal::delete_chars_splits_wide_and_resets_wrap",
                delete_chars_splits_wide_and_resets_wrap,
            ),
            case(
                "t1::terminal::erase_chars_bce_splits_wide_and_protection",
                erase_chars_bce_splits_wide_and_protection,
            ),
            // DECIC / DECDC / DECBI / DECFI / REP
            case(
                "t1::terminal::insert_and_delete_columns_with_margins",
                insert_and_delete_columns_with_margins,
            ),
            case(
                "t1::terminal::back_index_and_forward_index_at_margins",
                back_index_and_forward_index_at_margins,
            ),
            case(
                "t1::terminal::repeat_previous_char_and_wraps",
                repeat_previous_char_and_wraps,
            ),
            // Save/restore, protection, DECALN, resets
            case(
                "t1::terminal::save_restore_cursor_and_scosc_vs_decslrm",
                save_restore_cursor_and_scosc_vs_decslrm,
            ),
            case(
                "t1::terminal::decsca_spa_epa_decsed_decsel",
                decsca_spa_epa_decsed_decsel,
            ),
            case(
                "t1::terminal::decaln_fills_e_resets_margins_preserves_colors",
                decaln_fills_e_resets_margins_preserves_colors,
            ),
            case(
                "t1::terminal::full_reset_and_soft_reset",
                full_reset_and_soft_reset,
            ),
        ]
    }

    fn input_no_controls() {
        let mut t = Terminal::new(Config::new(80, 24));
        t.feed(b"hello");
        assert_eq!(t.cursor_x(), 5);
        assert_eq!(t.cursor_y(), 0);
        assert_eq!(plain(&t), "hello");
    }

    fn input_basic_wraparound() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"hello");
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(t.cursor_y(), 0);
        assert!(t.pending_wrap());
        t.feed(b"w");
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(t.cursor_y(), 1);
        assert!(!t.pending_wrap());
        assert_eq!(plain(&t), "hello\nw");
    }

    fn input_wraparound_dirty() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.take_dirty();
        t.feed(b"hello");
        let d1 = t.take_dirty();
        assert_ne!(d1[0] & 1, 0);
        assert_eq!(d1[0] & 2, 0);
        t.feed(b"w");
        let d2 = t.take_dirty();
        assert_ne!(d2[0] & 1, 0);
        assert_ne!(d2[0] & 2, 0);
    }

    fn input_forces_scroll() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1234567890A");
        assert_eq!(t.scrollback_rows(), 1);
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(t.cursor_y(), 1);
        assert_eq!(plain(&t), "12345\n67890\nA");
    }

    fn input_unique_style_per_cell() {
        let mut t = Terminal::new(Config::new(10, 2));
        for i in 0u8..10 {
            let seq = format!("\x1b[38;5;{i}mA");
            t.feed(seq.as_bytes());
        }
        for i in 0u16..10 {
            let st = t.active_cell_style(i, 0).unwrap();
            assert_eq!(st.fg, StyleColor::Palette(i as u8));
        }
    }

    fn soft_wrap_flags() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"abcdef");
        assert!(row_wrap(&t, 0));
        assert!(row_wrap_cont(&t, 1));
        assert!(!row_wrap(&t, 1));
    }

    fn disabled_wraparound_wide_one_space() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"\x1b[?7l");
        t.feed(b"abcd");
        t.feed("中".as_bytes());
        // With DECAWM off and only 1 cell left, wide char is not printed.
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(t.cursor_y(), 0);
        assert_eq!(plain(&t), "abcd");
    }

    fn disabled_wraparound_wide_no_space() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"\x1b[?7l");
        t.feed(b"abcde");
        assert!(t.pending_wrap());
        t.feed("中".as_bytes());
        // Consumes pending_wrap, then still at col 4 with 1 cell left -> not printed.
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(t.cursor_y(), 0);
        assert!(!t.pending_wrap());
        assert_eq!(plain(&t), "abcde");
    }

    fn print_wide_char() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("😀".as_bytes());
        assert_eq!(t.cursor_x(), 2);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Wide);
        assert_eq!(t.active_cell(1, 0).unwrap().wide(), CellWide::SpacerTail);
    }

    fn wide_char_edge_creates_spacer_head() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1234");
        t.feed("😀".as_bytes());
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        assert!(row_wrap(&t, 0));
        assert!(row_wrap_cont(&t, 1));
        assert_eq!(t.active_cell(0, 1).unwrap().wide(), CellWide::Wide);
        assert_eq!(t.active_cell(1, 1).unwrap().wide(), CellWide::SpacerTail);
        assert_eq!(t.cursor_x(), 2);
        assert_eq!(t.cursor_y(), 1);
    }

    fn wide_char_single_col_terminal() {
        let mut t = Terminal::new(Config::new(1, 2));
        t.feed("😀".as_bytes());
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Narrow);
        assert!(t.pending_wrap());
    }

    fn overwrite_wide_at_0_0() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("😀".as_bytes());
        t.feed(b"\x1b[1;1Ha");
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 'a' as u32);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Narrow);
        assert_eq!(t.active_cell(1, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(1, 0).unwrap().wide(), CellWide::Narrow);
    }

    fn overwrite_wide_at_col0_clears_prev_spacer_head() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1234");
        t.feed("😀".as_bytes());
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        t.feed(b"\x1b[2;1Hx");
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::Narrow);
    }

    fn overwrite_wide_spacer_tail() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("😀".as_bytes());
        t.feed(b"\x1b[1;2Hx");
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Narrow);
        assert_eq!(t.active_cell(1, 0).unwrap().cp(), 'x' as u32);
    }

    fn wide_char_right_margin_no_spacer_head() {
        let mut t = Terminal::new(Config::new(8, 2));
        t.feed(b"\x1b[?69h\x1b[1;5s");
        t.feed(b"1234");
        t.feed("中".as_bytes());
        // Right margin is col 4 (not screen edge col 7): must write Narrow, NOT SpacerHead.
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::Narrow);
        assert!(!row_wrap(&t, 0));
        assert_eq!(t.active_cell(0, 1).unwrap().wide(), CellWide::Wide);
    }

    fn zw_at_start_ignored() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("\u{200D}".as_bytes());
        assert_eq!(t.cursor_x(), 0);
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(cell_graphemes(&t, 0, 0), None);
    }

    fn zw_attaches_to_pending_wrap() {
        let mut t = Terminal::new(Config::new(3, 2));
        t.feed(b"abe");
        assert!(t.pending_wrap());
        t.feed("\u{0301}".as_bytes());
        assert!(t.pending_wrap());
        assert_eq!(cell_graphemes(&t, 2, 0), Some(vec![0x0301]));
        assert_eq!(plain(&t), "abe\u{0301}");
    }

    fn zw_caps_at_64_codepoints() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"e");
        for _ in 0..80 {
            t.feed("\u{0301}".as_bytes());
        }
        assert_eq!(
            cell_graphemes(&t, 0, 0).unwrap().len(),
            MAX_GRAPHEME_SUFFIX_LEN
        );
    }

    fn zw_vs16_ignored_on_non_emoji() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("a\u{FE0F}".as_bytes());
        assert_eq!(cell_graphemes(&t, 0, 0), None);
        // Valid on Extended_Pictographic base (U+2764).
        t.feed("\u{2764}\u{FE0F}".as_bytes());
        assert_eq!(cell_graphemes(&t, 1, 0), Some(vec![0xFE0F]));
    }

    fn overwrite_clears_grapheme_data() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("e\u{0301}".as_bytes());
        assert_eq!(cell_graphemes(&t, 0, 0), Some(vec![0x0301]));
        t.feed(b"\x1b[1;1Hx");
        assert_eq!(cell_graphemes(&t, 0, 0), None);
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 'x' as u32);
    }

    fn print_with_hyperlink() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b]8;;https://example.com\x1b\\hi");
        assert_eq!(
            cell_hyperlink_uri(&t, 0, 0),
            Some(b"https://example.com".to_vec())
        );
        assert_eq!(
            cell_hyperlink_uri(&t, 1, 0),
            Some(b"https://example.com".to_vec())
        );
    }

    fn print_and_end_hyperlink() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b]8;;https://a.test\x1b\\a\x1b]8;;\x1b\\b");
        assert_eq!(
            cell_hyperlink_uri(&t, 0, 0),
            Some(b"https://a.test".to_vec())
        );
        assert_eq!(cell_hyperlink_uri(&t, 1, 0), None);
    }

    fn print_and_change_hyperlink() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b]8;;https://a.test\x1b\\a\x1b]8;;https://b.test\x1b\\b");
        assert_eq!(
            cell_hyperlink_uri(&t, 0, 0),
            Some(b"https://a.test".to_vec())
        );
        assert_eq!(
            cell_hyperlink_uri(&t, 1, 0),
            Some(b"https://b.test".to_vec())
        );
    }

    fn overwrite_hyperlink() {
        let mut t = Terminal::new(Config::new(10, 2));
        t.feed(b"\x1b]8;;https://a.test\x1b\\a\x1b]8;;\x1b\\\x1b[1;1Hb");
        assert_eq!(cell_hyperlink_uri(&t, 0, 0), None);
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 'b' as u32);
    }

    fn wide_char_right_edge_hyperlink() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1234\x1b]8;;https://w.test\x1b\\");
        t.feed("😀".as_bytes());
        assert_eq!(cell_hyperlink_uri(&t, 4, 0), None);
        assert_eq!(
            cell_hyperlink_uri(&t, 0, 1),
            Some(b"https://w.test".to_vec())
        );
        assert_eq!(
            cell_hyperlink_uri(&t, 1, 1),
            Some(b"https://w.test".to_vec())
        );
    }

    fn linefeed_and_cr() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"ab\nc\rd");
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(t.cursor_y(), 1);
        assert_eq!(plain(&t), "ab\nd c");
    }

    fn linefeed_unsets_pending_wrap() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"12345");
        assert!(t.pending_wrap());
        t.feed(b"\n");
        assert!(!t.pending_wrap());
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(t.cursor_y(), 1);
    }

    fn linefeed_mode_lnm() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[20hab\nc");
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(t.cursor_y(), 1);
        assert_eq!(plain(&t), "ab\nc");
    }

    fn cr_origin_mode_moves_to_left_margin() {
        let mut t = Terminal::new(Config::new(10, 5));
        t.feed(b"\x1b[?69h\x1b[3;8s\x1b[?6h");
        t.feed(b"abc\r");
        assert_eq!(t.cursor_x(), 2);
    }

    fn cr_left_of_left_margin_moves_to_zero() {
        let mut t = Terminal::new(Config::new(10, 5));
        t.feed(b"\x1b[?69h\x1b[4;8s\x1b[1;2H\r");
        assert_eq!(t.cursor_x(), 0);
        // Right of left margin moves to left margin.
        t.feed(b"\x1b[1;6H\r");
        assert_eq!(t.cursor_x(), 3);
    }

    fn cursor_pos_resets_wrap() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"12345");
        assert!(t.pending_wrap());
        t.feed(b"\x1b[1;1H");
        assert!(!t.pending_wrap());
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 0));
    }

    fn cursor_pos_off_screen_clamps() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[500;500H");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 4));
    }

    fn cursor_pos_relative_to_origin_with_lr() {
        let mut t = Terminal::new(Config::new(10, 10));
        t.feed(b"\x1b[2;6r\x1b[?69h\x1b[3;8s\x1b[?6h");
        assert_eq!((t.cursor_x(), t.cursor_y()), (2, 1));
        t.feed(b"\x1b[2;3H");
        assert_eq!((t.cursor_x(), t.cursor_y()), (4, 2));
        // Clamped to region bottom/right.
        t.feed(b"\x1b[99;99H");
        assert_eq!((t.cursor_x(), t.cursor_y()), (7, 5));
    }

    fn cursor_pos_saturates_origin_offsets() {
        let mut t = Terminal::new(Config::new(10, 10));
        t.feed(b"\x1b[3;8r\x1b[?69h\x1b[3;8s\x1b[?6h");
        t.feed(b"\x1b[65535;65535H");
        assert_eq!((t.cursor_x(), t.cursor_y()), (7, 7));
    }

    fn cursor_up_top_margin_behavior() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[3;5r");
        // Below top margin: stops at top margin (y=2).
        t.feed(b"\x1b[5;1H\x1b[10A");
        assert_eq!(t.cursor_y(), 2);
        // Above top margin: moves up to row 0.
        t.feed(b"\x1b[2;1H\x1b[10A");
        assert_eq!(t.cursor_y(), 0);
    }

    fn cursor_down_bottom_margin_behavior() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[1;3r");
        // Above bottom margin: stops at bottom margin (y=2).
        t.feed(b"\x1b[1;1H\x1b[10B");
        assert_eq!(t.cursor_y(), 2);
        // Below bottom margin: moves down to bottom of screen (y=4).
        t.feed(b"\x1b[4;1H\x1b[10B");
        assert_eq!(t.cursor_y(), 4);
    }

    fn cursor_left_stops_at_left_margin() {
        let mut t = Terminal::new(Config::new(8, 3));
        t.feed(b"\x1b[?69h\x1b[3;7s");
        t.feed(b"\x1b[1;6H\x1b[10D");
        assert_eq!(t.cursor_x(), 2);
        // Left of left margin moves to col 0.
        t.feed(b"\x1b[1;2H\x1b[10D");
        assert_eq!(t.cursor_x(), 0);
    }

    fn cursor_right_stops_at_right_margin() {
        let mut t = Terminal::new(Config::new(8, 3));
        t.feed(b"\x1b[?69h\x1b[2;5s");
        t.feed(b"\x1b[1;2H\x1b[10C");
        assert_eq!(t.cursor_x(), 4);
        // Right of right margin moves to last col (7).
        t.feed(b"\x1b[1;6H\x1b[10C");
        assert_eq!(t.cursor_x(), 7);
    }

    fn decstbm_simple_and_bounds() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[2;4r");
        let r = t.scrolling_region();
        assert_eq!((r.top, r.bottom), (1, 3));
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 0));
    }

    fn decstbm_top_equal_bottom_ignored() {
        let mut t = Terminal::new(Config::new(5, 5));
        t.feed(b"\x1b[3;3H\x1b[2;2r");
        let r = t.scrolling_region();
        assert_eq!((r.top, r.bottom), (0, 4));
        assert_eq!((t.cursor_x(), t.cursor_y()), (2, 2));
    }

    fn decslrm_requires_mode_69() {
        let mut t = Terminal::new(Config::new(10, 5));
        t.feed(b"\x1b[2;6s");
        let r = t.scrolling_region();
        assert_eq!((r.left, r.right), (0, 9));
    }

    fn decslrm_left_and_right() {
        let mut t = Terminal::new(Config::new(10, 5));
        t.feed(b"\x1b[?69h\x1b[2;6s");
        let r = t.scrolling_region();
        assert_eq!((r.left, r.right), (1, 5));
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 0));
    }

    fn decslrm_left_equal_right_ignored() {
        let mut t = Terminal::new(Config::new(10, 5));
        t.feed(b"\x1b[?69h\x1b[2;2H\x1b[3;3s");
        let r = t.scrolling_region();
        assert_eq!((r.left, r.right), (0, 9));
        assert_eq!((t.cursor_x(), t.cursor_y()), (1, 1));
    }

    fn insert_lines_simple_and_bce() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"AAA\r\nBBB\r\nCCC\r\nDDD");
        t.feed(b"\x1b[2;3H\x1b[41m\x1b[1L");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 1));
        assert_eq!(plain(&t), "AAA\n\nBBB\nCCC");
        assert_eq!(t.active_cell(0, 1).unwrap(), PackedCell::bg_palette(1));
    }

    fn insert_lines_outside_region_noop() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"AAA\r\nBBB\r\nCCC\r\nDDD");
        t.feed(b"\x1b[2;3r\x1b[1;1H\x1b[1L");
        assert_eq!(plain(&t), "AAA\nBBB\nCCC\nDDD");
    }

    fn insert_lines_left_right_margin() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"12345\r\nabcde\r\nABCDE\r\n!@#$%");
        t.feed(b"\x1b[?69h\x1b[2;4s\x1b[2;2H\x1b[1L");
        assert_eq!(plain(&t), "12345\na   e\nAbcdE\n!BCD%");
    }

    fn insert_lines_resets_wrap() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"12345abcdeABCDE");
        assert!(row_wrap(&t, 0));
        assert!(row_wrap_cont(&t, 1));
        t.feed(b"\x1b[2;1H\x1b[1L");
        assert!(!row_wrap(&t, 0));
        assert!(!row_wrap_cont(&t, 2));
    }

    fn delete_lines_simple_and_bce() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"AAA\r\nBBB\r\nCCC\r\nDDD");
        t.feed(b"\x1b[2;3H\x1b[42m\x1b[1M");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 1));
        assert_eq!(plain(&t), "AAA\nCCC\nDDD");
        assert_eq!(t.active_cell(0, 3).unwrap(), PackedCell::bg_palette(2));
    }

    fn delete_lines_lr_splits_wide_and_spacer_head() {
        let mut t = Terminal::new(Config::new(6, 3));
        t.feed("🦀abcd".as_bytes());
        t.feed(b"\x1b[?69h\x1b[2;5s\x1b[1;2H\x1b[1M");
        // Wide char at col 0..1 straddled left margin 1 -> cleared in place to narrow empty.
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(0, 0).unwrap().wide(), CellWide::Narrow);

        // SpacerHead at col 5 when left margin < 2 is converted to Narrow.
        let mut t2 = Terminal::new(Config::new(5, 3));
        t2.feed(b"1234");
        t2.feed("😀".as_bytes());
        assert_eq!(t2.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        t2.feed(b"\x1b[?69h\x1b[1;4s\x1b[1;1H\x1b[1M");
        assert_eq!(t2.active_cell(4, 0).unwrap().wide(), CellWide::Narrow);
    }

    fn scroll_up_preserves_pending_wrap_and_scrollback() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"11111\r\n22222");
        assert!(t.pending_wrap());
        t.feed(b"\x1b[1S");
        assert!(t.pending_wrap());
        assert_eq!(t.scrollback_rows(), 1);
        assert_eq!(plain(&t), "11111\n22222");
    }

    fn scroll_down_lr_and_preserves_pending_wrap() {
        let mut t = Terminal::new(Config::new(5, 3));
        t.feed(b"12345\r\nabcde\r\nABCDE");
        assert!(t.pending_wrap());
        t.feed(b"\x1b[?69h\x1b[2;4s");
        t.feed(b"\x1b[1;4Hx");
        assert!(t.pending_wrap());
        t.feed(b"\x1b[1T");
        assert!(t.pending_wrap());
        assert_eq!(
            plain(&t),
            "1   5\na23xE"
                .replace('E', "e")
                .split('\n')
                .collect::<Vec<_>>()
                .join("\n")
                + "\nAbcdE"
        );
    }

    fn insert_blanks_shifts_graphemes_and_hyperlinks() {
        let mut t = Terminal::new(Config::new(8, 2));
        t.feed(b"\x1b]8;;https://ich.test\x1b\\e\xcc\x81x\x1b]8;;\x1b\\");
        t.feed(b"\x1b[1;1H\x1b[2@");
        assert_eq!(t.active_cell(0, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(2, 0).unwrap().cp(), 'e' as u32);
        assert_eq!(cell_graphemes(&t, 2, 0), Some(vec![0x0301]));
        assert_eq!(
            cell_hyperlink_uri(&t, 2, 0),
            Some(b"https://ich.test".to_vec())
        );
    }

    fn insert_blanks_wide_straddling_right_margin() {
        let mut t = Terminal::new(Config::new(6, 2));
        t.feed("ab中cd".as_bytes());
        t.feed(b"\x1b[?69h\x1b[1;3s\x1b[1;1H\x1b[1@");
        // Wide char at cols 2..3 straddled right margin col 2 -> cleared cleanly.
        assert_eq!(t.active_cell(2, 0).unwrap().wide(), CellWide::Narrow);
        assert_eq!(t.active_cell(3, 0).unwrap().wide(), CellWide::Narrow);
        assert_eq!(t.active_cell(3, 0).unwrap().cp(), 0);
    }

    fn insert_mode_pushes_and_no_wrap() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"abcde\x1b[1;2H\x1b[4hXY");
        assert_eq!(plain(&t), "aXYbc");
        assert!(!row_wrap(&t, 0));
    }

    fn delete_chars_splits_wide_and_resets_wrap() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed("a中bcdef".as_bytes());
        assert!(row_wrap(&t, 0));
        t.feed(b"\x1b[1;3H\x1b[1P");
        assert!(!row_wrap(&t, 0));
        assert!(!row_wrap_cont(&t, 1));
        assert_eq!(t.active_cell(1, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(1, 0).unwrap().wide(), CellWide::Narrow);
    }

    fn erase_chars_bce_splits_wide_and_protection() {
        let mut t = Terminal::new(Config::new(6, 2));
        t.feed("a中bc".as_bytes());
        t.feed(b"\x1b[1;3H\x1b[44m\x1b[1X");
        // Erasing SpacerTail at col 2 also clears Wide half at col 1 with BCE.
        assert_eq!(t.active_cell(1, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(2, 0).unwrap().cp(), 0);
        assert_eq!(t.active_cell(2, 0).unwrap(), PackedCell::bg_palette(4));

        // ISO protection (SPA/EPA) protects cells against ECH, DEC protection (DECSCA) does not.
        let mut t2 = Terminal::new(Config::new(6, 2));
        t2.feed(b"\x1bVAB\x1bWCD\x1b[1;1H\x1b[4X");
        assert_eq!(plain(&t2), "AB");
    }

    fn insert_and_delete_columns_with_margins() {
        let mut t = Terminal::new(Config::new(6, 3));
        t.feed(b"123456\r\nabcdef\r\nABCDEF");
        t.feed(b"\x1b[?69h\x1b[2;5s\x1b[1;3H\x1b[1'}");
        assert_eq!(plain(&t), "12 346\nab cdf\nAB CDF");
        t.feed(b"\x1b[1'~");
        assert_eq!(plain(&t), "1234 6\nabcd f\nABCD F");
    }

    fn back_index_and_forward_index_at_margins() {
        let mut t = Terminal::new(Config::new(6, 2));
        t.feed(b"123456\r\nabcdef");
        t.feed(b"\x1b[?69h\x1b[2;5s\x1b[1;2H\x1b6");
        assert_eq!(t.cursor_x(), 1);
        assert_eq!(plain(&t), "1 2346\na bcdf");
        t.feed(b"\x1b[1;5H\x1b9");
        assert_eq!(t.cursor_x(), 4);
        assert_eq!(plain(&t), "1234 6\nabcd f");
    }

    fn repeat_previous_char_and_wraps() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"a\x1b[6b");
        assert_eq!(plain(&t), "aaaaa\naa");
        assert!(row_wrap(&t, 0));
    }

    fn save_restore_cursor_and_scosc_vs_decslrm() {
        let mut t = Terminal::new(Config::new(8, 4));
        t.feed(b"\x1b[2;4H\x1b[1;31m\x1b[1\"q\x1b7");
        t.feed(b"\x1b[4;7H\x1b[0m\x1b[2\"q\x1b8");
        assert_eq!((t.cursor_x(), t.cursor_y()), (3, 1));
        assert_eq!(t.cursor_sgr_style().fg, StyleColor::Palette(1));
        assert_ne!(t.cursor_sgr_style().flags & style_flags::BOLD, 0);
        // Protected pen restored: printed char is protected.
        t.feed(b"P");
        assert!(t.active_cell(3, 1).unwrap().is_protected());

        // SCOSC/SCORC work when DECLRMM (mode 69) is unset.
        t.feed(b"\x1b[1;2H\x1b[s\x1b[3;5H\x1b[u");
        assert_eq!((t.cursor_x(), t.cursor_y()), (1, 0));
    }

    fn decsca_spa_epa_decsed_decsel() {
        let mut t = Terminal::new(Config::new(6, 2));
        t.feed(b"\x1b[1\"qAB\x1b[0\"qCD\x1b[1;1H\x1b[?2K");
        assert_eq!(plain(&t), "AB");
        // Plain EL ignores DECSCA protection.
        t.feed(b"\x1b[2K");
        assert_eq!(plain(&t), "");

        // DECSED preserves wrap flag on protected full-row clears.
        let mut t2 = Terminal::new(Config::new(5, 3));
        t2.feed(b"aaaaabbbbbcc");
        t2.feed(b"\x1b[1;1H\x1b[?0J");
        assert!(row_wrap(&t2, 1));
    }

    fn decaln_fills_e_resets_margins_preserves_colors() {
        let mut t = Terminal::new(Config::new(4, 3));
        t.feed(b"\x1b[2;3r\x1b[?69h\x1b[2;3s\x1b[?6h\x1b[1;31;44m\x1b#8");
        assert_eq!(plain(&t), "EEEE\nEEEE\nEEEE");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 0));
        let r = t.scrolling_region();
        assert_eq!((r.top, r.bottom, r.left, r.right), (0, 2, 0, 3));
        // DECALN clears style flags (bold) while preserving fg/bg colors.
        let st = t.cursor_sgr_style();
        assert_eq!(st.flags, 0);
        assert_eq!(st.fg, StyleColor::Palette(1));
        assert_eq!(st.bg, StyleColor::Palette(4));
    }

    fn full_reset_and_soft_reset() {
        let mut t = Terminal::new(Config::new(6, 3));
        t.feed(b"\x1b[2;3r\x1b[1;31m\x1b[5 qhello\x1b[!p");
        // Soft reset clears style, cursor shape, scroll region, modes, keeps screen text & cursor.
        assert_eq!(t.cursor_sgr_style(), Style::default());
        assert_eq!(t.cursor_shape(), CursorStyle::Default);
        assert_eq!(t.scrolling_region().top, 0);
        assert_eq!(plain(&t), "hello");

        // Full reset (RIS) clears screen and resets cursor to (0,0).
        t.feed(b"\x1bc");
        assert_eq!(plain(&t), "");
        assert_eq!((t.cursor_x(), t.cursor_y()), (0, 0));
        assert_eq!(t.scrollback_rows(), 0);
    }
}
