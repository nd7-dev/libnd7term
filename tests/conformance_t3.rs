//! T3 Resize, soft-wrap reflow, scrollback limits, viewport scrolling, scrollbar,
//! tracked pins, size reports, and synchronized output conformance suite.
//!
//! Translated from Ghostty's:
//! - `src/terminal/size_report.zig` (6 tests)
//! - `src/terminal/PageList.zig` resize/reflow/scroll/scrollbar slices (16 tests)
//! - `src/terminal/Terminal.zig` resize/scrollback/viewport/prompt/mode-2026/2048 slices (18 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::action::{Mode, ResizeWindow};
use nd7term::grid::{
    CellWide, Config, InvalidResize, ReplyCollector, ScreenId, ScrollViewport, Scrollbar,
    StyleColor, Terminal,
};
use nd7term::size_report::{self, Size as SizeReportSize, Style as SizeReportStyle};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t3_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(42);
    cases.extend(size_report_tests::cases());
    cases.extend(resize_reflow_tests::cases());
    cases.extend(viewport_and_scrollback_tests::cases());
    cases.extend(tracked_pin_and_effects_tests::cases());

    assert_eq!(cases.len(), 42, "expected 42 translated T3 test cases");
    ratchet::run_suite("t3::", &expected, &cases);
}

fn plain(t: &Terminal) -> String {
    String::from_utf8(t.format_plain(true, false)).expect("valid utf8")
}

fn active_plain(t: &Terminal) -> String {
    let mut lines: Vec<String> = Vec::with_capacity(usize::from(t.rows()));
    for y in 0..t.rows() {
        let mut s = String::new();
        for x in 0..t.cols() {
            let Some(c) = t.active_cell(x, y) else {
                continue;
            };
            if c.wide() == CellWide::SpacerHead || c.wide() == CellWide::SpacerTail {
                continue;
            }
            let cp = c.cp();
            if cp == 0 {
                s.push(' ');
            } else if let Some(ch) = char::from_u32(cp) {
                s.push(ch);
            }
        }
        lines.push(s.trim_end_matches(' ').to_string());
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

// =============================================================================
// Size report encoding tests (translated from Ghostty `src/terminal/size_report.zig`)
// =============================================================================
mod size_report_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t3::size_report::mode_2048_basic", mode_2048_basic),
            case("t3::size_report::csi_14_t_pixels", csi_14_t_pixels),
            case(
                "t3::size_report::csi_16_t_cell_pixels",
                csi_16_t_cell_pixels,
            ),
            case("t3::size_report::csi_18_t_text_area", csi_18_t_text_area),
            case(
                "t3::size_report::csi_19_t_screen_size",
                csi_19_t_screen_size,
            ),
            case(
                "t3::size_report::max_values_no_overflow",
                max_values_no_overflow,
            ),
        ]
    }

    fn sample() -> SizeReportSize {
        SizeReportSize {
            rows: 24,
            columns: 80,
            cell_width: 10,
            cell_height: 20,
        }
    }

    fn mode_2048_basic() {
        assert_eq!(
            size_report::encode_string(SizeReportStyle::Mode2048, sample()),
            "\x1b[48;24;80;480;800t"
        );
    }

    fn csi_14_t_pixels() {
        assert_eq!(
            size_report::encode_string(SizeReportStyle::Csi14T, sample()),
            "\x1b[4;480;800t"
        );
    }

    fn csi_16_t_cell_pixels() {
        assert_eq!(
            size_report::encode_string(SizeReportStyle::Csi16T, sample()),
            "\x1b[6;20;10t"
        );
    }

    fn csi_18_t_text_area() {
        assert_eq!(
            size_report::encode_string(SizeReportStyle::Csi18T, sample()),
            "\x1b[8;24;80t"
        );
    }

    fn csi_19_t_screen_size() {
        assert_eq!(
            size_report::encode_string(SizeReportStyle::Csi19T, sample()),
            "\x1b[9;24;80t"
        );
    }

    fn max_values_no_overflow() {
        let max_sz = SizeReportSize {
            rows: u16::MAX,
            columns: u16::MAX,
            cell_width: u32::MAX,
            cell_height: u32::MAX,
        };
        let encoded = size_report::encode_string(SizeReportStyle::Mode2048, max_sz);
        assert!(encoded.starts_with("\x1b[48;65535;65535;"));
        assert!(encoded.ends_with('t'));
    }
}

// =============================================================================
// Resize & soft-wrap reflow tests (translated from Ghostty `PageList.zig` / `Terminal.zig`)
// =============================================================================
mod resize_reflow_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t3::resize::rejects_zero_dimensions",
                rejects_zero_dimensions,
            ),
            case(
                "t3::resize::same_size_updates_pixels_only",
                same_size_updates_pixels_only,
            ),
            case(
                "t3::resize::shrink_cols_wraps_and_tracks_pending_wrap",
                shrink_cols_wraps_and_tracks_pending_wrap,
            ),
            case(
                "t3::resize::grow_cols_unwraps_soft_wrapped_lines",
                grow_cols_unwraps_soft_wrapped_lines,
            ),
            case(
                "t3::resize::hard_newlines_do_not_merge_on_grow",
                hard_newlines_do_not_merge_on_grow,
            ),
            case(
                "t3::resize::shrink_then_grow_roundtrip",
                shrink_then_grow_roundtrip,
            ),
            case(
                "t3::resize::wide_char_inserts_spacer_head_on_narrow_wrap",
                wide_char_inserts_spacer_head_on_narrow_wrap,
            ),
            case(
                "t3::resize::wide_char_unwraps_cleanly_on_grow",
                wide_char_unwraps_cleanly_on_grow,
            ),
            case(
                "t3::resize::preserves_sgr_styles_and_hyperlinks",
                preserves_sgr_styles_and_hyperlinks,
            ),
            case(
                "t3::resize::preserves_grapheme_clusters",
                preserves_grapheme_clusters,
            ),
            case(
                "t3::resize::shrink_rows_pushes_top_to_scrollback",
                shrink_rows_pushes_top_to_scrollback,
            ),
            case(
                "t3::resize::grow_rows_pulls_scrollback_by_default",
                grow_rows_pulls_scrollback_by_default,
            ),
            case(
                "t3::resize::grow_rows_respects_pull_scrollback_false",
                grow_rows_respects_pull_scrollback_false,
            ),
            case(
                "t3::resize::alt_screen_truncates_without_reflow",
                alt_screen_truncates_without_reflow,
            ),
            case(
                "t3::resize::resets_scroll_region_and_rebuilds_tabstops",
                resets_scroll_region_and_rebuilds_tabstops,
            ),
            case("t3::resize::clamps_saved_cursor", clamps_saved_cursor),
        ]
    }

    fn rejects_zero_dimensions() {
        let mut t = Terminal::new(Config::new(10, 4));
        assert_eq!(t.resize(0, 4, None), Err(InvalidResize));
        assert_eq!(t.resize(10, 0, None), Err(InvalidResize));
        assert_eq!((t.cols(), t.rows()), (10, 4));
    }

    fn same_size_updates_pixels_only() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"hello");
        assert_eq!(t.resize(10, 4, Some((9, 18))), Ok(()));
        assert_eq!(t.width_px(), 90);
        assert_eq!(t.height_px(), 72);
        assert_eq!(plain(&t), "hello");
    }

    fn shrink_cols_wraps_and_tracks_pending_wrap() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"abcdefghij1234567890");
        assert_eq!((t.cursor_x(), t.cursor_y(), t.pending_wrap()), (9, 1, true));
        t.resize(5, 4, None).unwrap();
        assert_eq!(plain(&t), "abcde\nfghij\n12345\n67890");
        assert_eq!((t.cursor_x(), t.cursor_y(), t.pending_wrap()), (4, 3, true));
    }

    fn grow_cols_unwraps_soft_wrapped_lines() {
        let mut t = Terminal::new(Config::new(5, 6));
        t.feed(b"abcdefghij1234567890");
        t.resize(10, 6, None).unwrap();
        assert_eq!(plain(&t), "abcdefghij\n1234567890");
        assert_eq!((t.cursor_x(), t.cursor_y(), t.pending_wrap()), (9, 1, true));
    }

    fn hard_newlines_do_not_merge_on_grow() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed(b"ab\r\ncd\r\nef");
        t.resize(10, 4, None).unwrap();
        assert_eq!(plain(&t), "ab\ncd\nef");
        assert_eq!((t.cursor_x(), t.cursor_y()), (2, 2));
    }

    fn shrink_then_grow_roundtrip() {
        let mut t = Terminal::new(Config::new(12, 4));
        t.feed(b"hello world foo bar baz");
        t.resize(6, 4, None).unwrap();
        t.resize(12, 4, None).unwrap();
        assert_eq!(plain(&t), "hello world\nfoo bar baz");
        assert_eq!(
            (t.cursor_x(), t.cursor_y(), t.pending_wrap()),
            (11, 1, false)
        );
    }

    fn wide_char_inserts_spacer_head_on_narrow_wrap() {
        let mut t = Terminal::new(Config::new(8, 4));
        t.feed("a中b文c".as_bytes());
        t.resize(5, 4, None).unwrap();
        // Row 0: 'a'(0), '中'(1,2), 'b'(3), SpacerHead(4); Row 1: '文'(0,1), 'c'(2)
        assert_eq!(t.active_cell(4, 0).unwrap().wide(), CellWide::SpacerHead);
        assert_eq!(t.active_cell(0, 1).unwrap().wide(), CellWide::Wide);
        assert_eq!(t.active_cell(1, 1).unwrap().wide(), CellWide::SpacerTail);
        assert_eq!(plain(&t), "a中b\n文c");
    }

    fn wide_char_unwraps_cleanly_on_grow() {
        let mut t = Terminal::new(Config::new(5, 4));
        t.feed("a中b文c字d".as_bytes());
        t.resize(12, 4, None).unwrap();
        assert_eq!(plain(&t), "a中b文c字d");
    }

    fn preserves_sgr_styles_and_hyperlinks() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[1;31m\x1b]8;;https://example.com\x07abcdefgh\x1b]8;;\x07\x1b[0m");
        t.resize(4, 4, None).unwrap();
        assert_eq!(plain(&t), "abcd\nefgh");
        let st = t.active_cell_style(0, 1).unwrap();
        assert_eq!(st.fg, StyleColor::Palette(1));
        let (page, ly) = t.resolve_active_page(1).unwrap();
        assert_eq!(
            page.cell_hyperlink_uri(0, ly),
            Some(b"https://example.com".as_slice())
        );
    }

    fn preserves_grapheme_clusters() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed("abcdx\u{0301}ef".as_bytes());
        t.resize(4, 4, None).unwrap();
        assert_eq!(plain(&t), "abcd\nx\u{0301}ef");
        let (page, ly) = t.resolve_active_page(1).unwrap();
        assert_eq!(page.cell_graphemes(0, ly), Some(&[0x0301u32][..]));
    }

    fn shrink_rows_pushes_top_to_scrollback() {
        let mut t = Terminal::new(Config::new(8, 6));
        t.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        t.resize(8, 3, None).unwrap();
        assert_eq!(t.scrollback_rows(), 3);
        assert_eq!(active_plain(&t), "4\n5\n6");
        assert_eq!((t.cursor_x(), t.cursor_y()), (1, 2));
    }

    fn grow_rows_pulls_scrollback_by_default() {
        let mut t = Terminal::new(Config::new(8, 3));
        t.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        assert_eq!(t.scrollback_rows(), 3);
        t.resize(8, 5, None).unwrap();
        assert_eq!(t.scrollback_rows(), 1);
        assert_eq!(active_plain(&t), "2\n3\n4\n5\n6");
    }

    fn grow_rows_respects_pull_scrollback_false() {
        let mut t = Terminal::new(Config::new(8, 3));
        t.set_resize_pull_scrollback(false);
        t.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        assert_eq!(t.scrollback_rows(), 3);
        t.resize(8, 5, None).unwrap();
        assert_eq!(t.scrollback_rows(), 3);
        assert_eq!(active_plain(&t), "4\n5\n6");
    }

    fn alt_screen_truncates_without_reflow() {
        let mut t = Terminal::new(Config::new(10, 4));
        t.feed(b"\x1b[?1049habcdefghij\r\n12345");
        assert_eq!(t.active_screen(), ScreenId::Alternate);
        t.resize(5, 3, None).unwrap();
        assert_eq!(t.scrollback_rows(), 0);
        assert_eq!(plain(&t), "abcde\n12345");
    }

    fn resets_scroll_region_and_rebuilds_tabstops() {
        let mut t = Terminal::new(Config::new(20, 6));
        t.feed(b"\x1b[2;5r");
        t.resize(16, 8, None).unwrap();
        let sr = t.scrolling_region();
        assert_eq!((sr.top, sr.bottom, sr.left, sr.right), (0, 7, 0, 15));
        t.feed(b"\r\t");
        assert_eq!(t.cursor_x(), 8);
    }

    fn clamps_saved_cursor() {
        // Primary screen (reflow): saved_cursor is tracked as a pin across reflow
        // (matching Ghostty `Screen.zig:2149-2316`): cursor at (17, 8) wraps across
        // 3 rows at 8 cols while saved_cursor pin clamps to col 7 on row 8 -> active (7, 1).
        let mut t = Terminal::new(Config::new(20, 10));
        t.feed(b"\x1b[9;18H\x1b7");
        t.resize(8, 4, None).unwrap();
        t.feed(b"\x1b8");
        assert_eq!((t.cursor_x(), t.cursor_y()), (7, 1));

        // Alternate screen (non-reflow): saved_cursor clamps directly to (cols - 1, rows - 1).
        let mut alt = Terminal::new(Config::new(20, 10));
        alt.feed(b"\x1b[?1049h\x1b[9;18H\x1b7");
        alt.resize(8, 4, None).unwrap();
        alt.feed(b"\x1b8");
        assert_eq!((alt.cursor_x(), alt.cursor_y()), (7, 3));
    }
}

// =============================================================================
// Viewport scrolling, scrollbar, & scrollback limits tests
// =============================================================================
mod viewport_and_scrollback_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t3::viewport::top_bottom_delta", top_bottom_delta),
            case("t3::viewport::row_clamping", row_clamping),
            case(
                "t3::viewport::alt_screen_always_active",
                alt_screen_always_active,
            ),
            case(
                "t3::viewport::no_scrollback_disables_scrolling",
                no_scrollback_disables_scrolling,
            ),
            case(
                "t3::viewport::delta_prompt_navigation",
                delta_prompt_navigation,
            ),
            case(
                "t3::viewport::delta_prompt_continuation_skip",
                delta_prompt_continuation_skip,
            ),
            case(
                "t3::viewport::delta_prompt_final_continuation_snaps_active",
                delta_prompt_final_continuation_snaps_active,
            ),
            case(
                "t3::viewport::delta_prompt_no_markers_noop",
                delta_prompt_no_markers_noop,
            ),
            case(
                "t3::viewport::erase_scrollback_resets_viewport",
                erase_scrollback_resets_viewport,
            ),
            case(
                "t3::scrollback::max_lines_prunes_oldest",
                max_lines_prunes_oldest,
            ),
            case(
                "t3::scrollback::max_bytes_zero_prevents_growth",
                max_bytes_zero_prevents_growth,
            ),
            case(
                "t3::scrollback::pruning_shifts_pinned_viewport",
                pruning_shifts_pinned_viewport,
            ),
        ]
    }

    fn viewport_first_char(t: &Terminal, vp_y: u16) -> char {
        let (p, ly) = t.resolve_viewport_page(vp_y).unwrap();
        char::from_u32(p.cell(0, ly).unwrap().cp()).unwrap_or(' ')
    }

    fn top_bottom_delta() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"A\r\nB\r\nC\r\nD");
        assert!(t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 4,
                offset: 2,
                len: 2
            }
        );
        assert_eq!(viewport_first_char(&t, 0), 'C');

        t.scroll_viewport(ScrollViewport::Top);
        assert!(!t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 4,
                offset: 0,
                len: 2
            }
        );
        assert_eq!(viewport_first_char(&t, 0), 'A');

        t.scroll_viewport(ScrollViewport::Delta(1));
        assert!(!t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 4,
                offset: 1,
                len: 2
            }
        );
        assert_eq!(viewport_first_char(&t, 0), 'B');

        t.scroll_viewport(ScrollViewport::Bottom);
        assert!(t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 4,
                offset: 2,
                len: 2
            }
        );
    }

    fn row_clamping() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1\r\n2\r\n3\r\n4");
        t.scroll_viewport(ScrollViewport::Row(0));
        assert!(!t.viewport_active());
        assert_eq!(t.scrollbar().offset, 0);

        t.scroll_viewport(ScrollViewport::Row(1));
        assert_eq!(t.scrollbar().offset, 1);

        t.scroll_viewport(ScrollViewport::Row(9999));
        assert!(t.viewport_active());
        assert_eq!(t.scrollbar().offset, 2);
    }

    fn alt_screen_always_active() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1\r\n2\r\n3\r\n4\x1b[?1049h");
        t.scroll_viewport(ScrollViewport::Top);
        assert!(t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 2,
                offset: 0,
                len: 2
            }
        );
    }

    fn no_scrollback_disables_scrolling() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.set_scrollback_max_bytes(Some(0));
        t.feed(b"1\r\n2\r\n3\r\n4");
        assert_eq!(t.scrollback_rows(), 0);
        t.scroll_viewport(ScrollViewport::Top);
        assert!(t.viewport_active());
        assert_eq!(
            t.scrollbar(),
            Scrollbar {
                total: 2,
                offset: 0,
                len: 2
            }
        );
    }

    fn delta_prompt_navigation() {
        let mut t = Terminal::new(Config::new(40, 2));
        t.feed(
            concat!(
                "\x1b]133;P;k=i\x07p1\r\n\x1b]133;B\x07c1\r\n\x1b]133;C\x07o1\r\n",
                "\x1b]133;P;k=i\x07p2\r\n\x1b]133;B\x07c2\r\n\x1b]133;C\x07o2\r\n",
                "\x1b]133;P;k=i\x07p3\r\n\x1b]133;B\x07c3\r\n\x1b]133;C\x07o3\r\n",
                "\x1b]133;P;k=i\x07p4",
            )
            .as_bytes(),
        );
        t.scroll_viewport(ScrollViewport::DeltaPrompt(-1));
        assert_eq!(t.scrollbar().offset, 6);
        t.scroll_viewport(ScrollViewport::DeltaPrompt(-1));
        assert_eq!(t.scrollbar().offset, 3);
        t.scroll_viewport(ScrollViewport::DeltaPrompt(1));
        assert_eq!(t.scrollbar().offset, 6);
        t.scroll_viewport(ScrollViewport::DeltaPrompt(isize::MIN));
        assert_eq!(t.scrollbar().offset, 0);
        t.scroll_viewport(ScrollViewport::DeltaPrompt(isize::MAX));
        assert_eq!(t.scrollbar().offset, 8);
        assert!(t.viewport_active());
    }

    fn delta_prompt_continuation_skip() {
        let mut t = Terminal::new(Config::new(40, 2));
        t.feed(
            concat!(
                "\x1b]133;P;k=i\x07p1\r\n",
                "\x1b]133;P;k=c\x07p1c\r\n",
                "\x1b]133;B\x07cmd1\r\n",
                "\x1b]133;C\x07out1\r\n",
                "\x1b]133;P;k=i\x07p2\r\n",
                "\x1b]133;B\x07cmd2\r\n",
                "\x1b]133;C\x07out2",
            )
            .as_bytes(),
        );
        t.scroll_viewport(ScrollViewport::Row(0));
        t.scroll_viewport(ScrollViewport::DeltaPrompt(1));
        assert_eq!(t.scrollbar().offset, 4);
    }

    fn delta_prompt_final_continuation_snaps_active() {
        let mut t = Terminal::new(Config::new(40, 3));
        t.feed(
            concat!(
                "\x1b]133;P;k=i\x07prompt\r\n",
                "\x1b]133;P;k=c\x07c1\r\nc2\r\nc3\r\nc4\r\nc5\r\nc6",
            )
            .as_bytes(),
        );
        t.scroll_viewport(ScrollViewport::Row(1));
        assert_eq!(t.scrollbar().offset, 1);
        t.scroll_viewport(ScrollViewport::DeltaPrompt(1));
        assert_eq!(t.scrollbar().offset, 4);
        assert!(t.viewport_active());
    }

    fn delta_prompt_no_markers_noop() {
        let mut t = Terminal::new(Config::new(20, 2));
        t.feed(b"a\r\nb\r\nc\r\nd");
        t.scroll_viewport(ScrollViewport::Row(0));
        t.scroll_viewport(ScrollViewport::DeltaPrompt(1));
        assert_eq!(t.scrollbar().offset, 0);
    }

    fn erase_scrollback_resets_viewport() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"1\r\n2\r\n3\r\n4");
        t.scroll_viewport(ScrollViewport::Top);
        assert!(!t.viewport_active());
        t.feed(b"\x1b[3J");
        assert!(t.viewport_active());
        assert_eq!(t.scrollback_rows(), 0);
    }

    fn max_lines_prunes_oldest() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.set_scrollback_max_bytes(None);
        t.set_scrollback_max_lines(Some(3));
        t.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
        assert_eq!(t.scrollback_rows(), 3);
        assert_eq!(t.total_rows(), 5);
        t.scroll_viewport(ScrollViewport::Top);
        assert_eq!(viewport_first_char(&t, 0), '3');
    }

    fn max_bytes_zero_prevents_growth() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.set_scrollback_max_bytes(Some(0));
        t.feed(b"a\r\nb\r\nc\r\nd\r\ne");
        assert_eq!(t.scrollback_rows(), 0);
        assert_eq!(plain(&t), "d\ne");
    }

    fn pruning_shifts_pinned_viewport() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.set_scrollback_max_bytes(None);
        t.set_scrollback_max_lines(Some(5));
        t.feed(b"A\r\nB\r\nC\r\nD\r\nE\r\nF\r\nG");
        // Rows: A(0) B(1) C(2) D(3) E(4) | F(5) G(6)
        t.scroll_viewport(ScrollViewport::Row(2));
        assert_eq!(viewport_first_char(&t, 0), 'C');
        // Push one more row: A evicted -> B(0) C(1) D(2) E(3) F(4) | G(5) H(6)
        t.feed(b"\r\nH");
        assert_eq!(t.scrollbar().offset, 1);
        assert_eq!(viewport_first_char(&t, 0), 'C');
    }
}

// =============================================================================
// Tracked pins, OSC 133 cursor prompt, mode 2048, mode 2026, & resize window
// =============================================================================
mod tracked_pin_and_effects_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case(
                "t3::tracked::follows_scroll_into_history",
                follows_scroll_into_history,
            ),
            case(
                "t3::tracked::invalidated_on_scrollback_eviction",
                invalidated_on_scrollback_eviction,
            ),
            case(
                "t3::tracked::invalidated_on_reset_and_alt_reset",
                invalidated_on_reset_and_alt_reset,
            ),
            case(
                "t3::tracked::erase_scrollback_evicts_history_keeps_active",
                erase_scrollback_evicts_history_keeps_active,
            ),
            case(
                "t3::prompt::cursor_at_prompt_lifecycle",
                cursor_at_prompt_lifecycle,
            ),
            case(
                "t3::effects::mode_2048_enable_and_resize_reports",
                mode_2048_enable_and_resize_reports,
            ),
            case(
                "t3::effects::mode_2026_render_hold_and_resize_clear",
                mode_2026_render_hold_and_resize_clear,
            ),
            case(
                "t3::effects::csi_8_t_resize_window_effect",
                csi_8_t_resize_window_effect,
            ),
        ]
    }

    fn follows_scroll_into_history() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"A");
        let pin = t.track_pin(0, 0).unwrap();
        t.feed(b"\r\nB\r\nC");
        assert!(t.tracked_pin_has_value(pin));
        let (page, ly, x) = t.resolve_tracked_pin(pin).unwrap();
        assert_eq!(page.cell(x, ly).unwrap().cp(), u32::from(b'A'));
    }

    fn invalidated_on_scrollback_eviction() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.set_scrollback_max_bytes(None);
        t.set_scrollback_max_lines(Some(1));
        t.feed(b"A");
        let pin = t.track_pin(0, 0).unwrap();
        t.feed(b"\r\nB\r\nC");
        assert!(t.tracked_pin_has_value(pin));
        t.feed(b"\r\nD");
        assert!(!t.tracked_pin_has_value(pin));
    }

    fn invalidated_on_reset_and_alt_reset() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"\x1b[?1049hX");
        let pin = t.track_pin(0, 0).unwrap();
        assert!(t.tracked_pin_has_value(pin));
        t.feed(b"\x1bc");
        assert!(!t.tracked_pin_has_value(pin));
        t.feed(b"\x1b[?1049h");
        assert!(!t.tracked_pin_has_value(pin));
    }

    fn erase_scrollback_evicts_history_keeps_active() {
        let mut t = Terminal::new(Config::new(5, 2));
        t.feed(b"A\r\nB\r\nC");
        let hist_pin = t.track_pin(0, 0).unwrap();
        let active_pin = t.track_pin(1, 0).unwrap();
        t.feed(b"\x1b[3J");
        assert!(!t.tracked_pin_has_value(hist_pin));
        assert!(t.tracked_pin_has_value(active_pin));
        let (page, ly, x) = t.resolve_tracked_pin(active_pin).unwrap();
        assert_eq!(page.cell(x, ly).unwrap().cp(), u32::from(b'B'));
    }

    fn cursor_at_prompt_lifecycle() {
        let mut t = Terminal::new(Config::new(40, 4));
        assert!(!t.cursor_is_at_prompt());
        t.feed(b"\x1b]133;A\x07$ ");
        assert!(t.cursor_is_at_prompt());
        t.feed(b"\x1b]133;B\x07ls\r\n");
        assert!(t.cursor_is_at_prompt());
        t.feed(b"\x1b]133;C\x07file.txt");
        assert!(!t.cursor_is_at_prompt());
        t.feed(b"\x1b]133;A\x07\x1b[?1049h");
        assert!(!t.cursor_is_at_prompt());
    }

    fn mode_2048_enable_and_resize_reports() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut eff = ReplyCollector {
            size: Some(SizeReportSize {
                rows: 4,
                columns: 10,
                cell_width: 8,
                cell_height: 16,
            }),
            ..ReplyCollector::default()
        };
        t.feed_with_effects(b"\x1b[?2048h", &mut eff);
        assert_eq!(
            String::from_utf8(core::mem::take(&mut eff.bytes)).unwrap(),
            "\x1b[48;4;10;64;80t"
        );

        t.resize_with_effects(12, 5, Some((8, 16)), &mut eff)
            .unwrap();
        assert_eq!(
            String::from_utf8(core::mem::take(&mut eff.bytes)).unwrap(),
            "\x1b[48;5;12;80;96t"
        );
    }

    fn mode_2026_render_hold_and_resize_clear() {
        let mut t = Terminal::new(Config::new(10, 4));
        let mut eff = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[?2026h", &mut eff);
        assert!(t.get_mode(Mode::SynchronizedOutput));
        assert_eq!(eff.render_holds, vec![true]);

        t.resize_with_effects(12, 4, None, &mut eff).unwrap();
        assert!(!t.get_mode(Mode::SynchronizedOutput));
        assert_eq!(eff.render_holds, vec![true, false]);
    }

    fn csi_8_t_resize_window_effect() {
        let mut t = Terminal::new(Config::new(80, 24));
        let mut eff = ReplyCollector::default();
        t.feed_with_effects(b"\x1b[8;30;100t", &mut eff);
        assert_eq!(
            eff.resize_windows,
            vec![ResizeWindow {
                rows: 30,
                columns: 100
            }]
        );
    }
}
