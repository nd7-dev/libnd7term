//! T6 Terminal subsystems conformance suite:
//! Selection & SelectionGesture, Formatter (Plain / VT / HTML),
//! RenderState & Mode 2027 clustering, Incremental Search, and Snapshot /
//! continuation / compression activity / feed_until.
//!
//! Modelled on Ghostty's `src/terminal/{Selection,formatter,render,search,snapshot}.zig`
//! and `src/terminal/c/*.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::action::{CursorStyle, Mode};
use nd7term::color::Rgb;
use nd7term::formatter::{Format, FormatterOptions, extras, format_terminal};
use nd7term::grid::{Config, MouseShape, ScreenId, ScrollViewport, Terminal, style_flags};
use nd7term::render::{RenderCursorStyle, RenderDirty, RenderOverscan, RenderState};
use nd7term::search::{SearchDirection, SearchScroll, SearchStatus, TerminalSearch};
use nd7term::selection::{
    DEFAULT_GESTURE_BEHAVIORS, DEFAULT_LINE_WHITESPACE, DEFAULT_WORD_BOUNDARIES,
    GestureAutoscrollTick, GestureDrag, GestureGeometry, GesturePress, GestureRelease, ScreenPoint,
    SelectLineOptions, Selection, SelectionAdjust, SelectionGesture, SelectionGestureAutoscroll,
    SelectionOrder, select_all, select_line, select_output, select_word, select_word_between,
};
use nd7term::snapshot::{
    SNAPSHOT_MAGIC, SliceReader, SnapshotDecoder, SnapshotError, encode_terminal,
};
use nd7term::stream::{Boundary, BoundarySet};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t6_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(40);
    cases.extend(selection_tests::cases());
    cases.extend(formatter_tests::cases());
    cases.extend(render_tests::cases());
    cases.extend(search_tests::cases());
    cases.extend(snapshot_tests::cases());

    assert_eq!(cases.len(), 40, "expected 40 T6 test cases");
    ratchet::run_suite("t6::", &expected, &cases);
}

fn plain(term: &Terminal, sel: Option<Selection>) -> String {
    let opts = FormatterOptions {
        emit: Format::Plain,
        unwrap: true,
        trim: true,
        selection: sel,
        ..FormatterOptions::default()
    };
    String::from_utf8(format_terminal(term, &opts)).expect("valid utf8")
}

mod selection_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t6::selection::word_and_word_between", || {
                let mut t = Terminal::new(Config::new(20, 4));
                t.feed(b"hello world_foo bar");
                let w =
                    select_word(&t, ScreenPoint::new(0, 7), DEFAULT_WORD_BOUNDARIES).expect("word");
                assert_eq!(plain(&t, Some(w)), "world_foo");

                let mut t2 = Terminal::new(Config::new(20, 4));
                t2.feed(b"\x1b[7Gworld_foo");
                let span = select_word_between(
                    &t2,
                    ScreenPoint::new(0, 0),
                    ScreenPoint::new(0, 10),
                    DEFAULT_WORD_BOUNDARIES,
                )
                .expect("span");
                assert_eq!(plain(&t2, Some(span)), "world_foo");
            }),
            case("t6::selection::line_trim_and_soft_wrap", || {
                let mut t = Terminal::new(Config::new(5, 4));
                t.feed(b"abcdefgh\r\n  xy  ");
                let wrapped = select_line(
                    &t,
                    SelectLineOptions {
                        pin: ScreenPoint::new(0, 1),
                        whitespace: None,
                        semantic_prompt_boundary: false,
                    },
                )
                .expect("wrapped line");
                assert_eq!(plain(&t, Some(wrapped)), "abcdefgh");

                let trimmed = select_line(
                    &t,
                    SelectLineOptions {
                        pin: ScreenPoint::new(2, 2),
                        whitespace: Some(DEFAULT_LINE_WHITESPACE),
                        semantic_prompt_boundary: false,
                    },
                )
                .expect("trimmed line");
                assert_eq!(plain(&t, Some(trimmed)), "xy");
            }),
            case(
                "t6::selection::select_all_covers_scrollback_and_active",
                || {
                    let mut t = Terminal::new(Config::new(10, 2));
                    t.feed(b"one\r\ntwo\r\nthree");
                    let all = select_all(&t).expect("all");
                    assert_eq!(plain(&t, Some(all)), "one\ntwo\nthree");
                },
            ),
            case("t6::selection::select_output_uses_osc_133_markers", || {
                let mut t = Terminal::new(Config::new(20, 6));
                t.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07ls\x1b]133;C\x07\r\nfile1\r\nfile2\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ");
                let out = select_output(&t, ScreenPoint::new(1, 0)).expect("output");
                assert_eq!(plain(&t, Some(out)).trim(), "file1\nfile2");
            }),
            case("t6::selection::linear_and_rectangular_bounds", || {
                let lin = Selection::new(ScreenPoint::new(2, 5), ScreenPoint::new(0, 2), false);
                assert_eq!(lin.order(), SelectionOrder::Reverse);
                assert_eq!(lin.top_left(10), ScreenPoint::new(0, 2));
                assert_eq!(lin.bottom_right(10), ScreenPoint::new(2, 5));
                assert_eq!(lin.row_bounds(10, 0), Some((2, 9)));
                assert_eq!(lin.row_bounds(10, 1), Some((0, 9)));
                assert_eq!(lin.row_bounds(10, 2), Some((0, 5)));
                assert!(lin.contains(10, ScreenPoint::new(1, 0)));

                let rect = Selection::new(ScreenPoint::new(0, 6), ScreenPoint::new(2, 2), true);
                assert_eq!(rect.top_left(10), ScreenPoint::new(0, 2));
                assert_eq!(rect.bottom_right(10), ScreenPoint::new(2, 6));
                assert_eq!(rect.row_bounds(10, 1), Some((2, 6)));
                assert!(!rect.contains(10, ScreenPoint::new(1, 1)));
                assert!(rect.contains(10, ScreenPoint::new(1, 4)));
            }),
            case("t6::selection::ordered_and_adjust_end", || {
                let mut t = Terminal::new(Config::new(10, 3));
                t.feed(b"0123456789\r\nabcdefghij\r\nABCDEFGHIJ");
                let mut sel = Selection::new(ScreenPoint::new(1, 4), ScreenPoint::new(0, 2), false)
                    .ordered(10, SelectionOrder::Forward);
                assert_eq!(sel.order(), SelectionOrder::Forward);
                sel.adjust(&t, SelectionAdjust::Right);
                assert_eq!(sel.end, ScreenPoint::new(1, 5));
                sel.adjust(&t, SelectionAdjust::Down);
                assert_eq!(sel.end, ScreenPoint::new(2, 5));
            }),
            case("t6::selection::gesture_drag_and_multiclick", || {
                let mut t = Terminal::new(Config::new(20, 4));
                t.feed(b"alpha beta gamma");
                let mut g = SelectionGesture::new();
                let geom = GestureGeometry {
                    columns: 20,
                    cell_width: 10,
                    padding_left: 0,
                    screen_height: 80,
                };
                // Single click + drag selects characters.
                let _ = g.press(
                    &mut t,
                    GesturePress {
                        time_ns: Some(100_000_000),
                        pin: ScreenPoint::new(0, 0),
                        xpos: 2.0,
                        ypos: 10.0,
                        max_distance: 5.0,
                        repeat_interval_ns: 400_000_000,
                        word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                        behaviors: DEFAULT_GESTURE_BEHAVIORS,
                    },
                );
                let dragged = g
                    .drag(
                        &t,
                        GestureDrag {
                            pin: ScreenPoint::new(0, 4),
                            xpos: 48.0,
                            ypos: 10.0,
                            rectangle: false,
                            word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                            geometry: geom,
                        },
                    )
                    .expect("dragged selection");
                assert_eq!(plain(&t, Some(dragged)), "alpha");
                g.release(
                    &t,
                    GestureRelease {
                        pin: Some(ScreenPoint::new(0, 4)),
                    },
                );

                // Double click selects a word.
                let _ = g.press(
                    &mut t,
                    GesturePress {
                        time_ns: Some(1_000_000_000),
                        pin: ScreenPoint::new(0, 7),
                        xpos: 75.0,
                        ypos: 10.0,
                        max_distance: 5.0,
                        repeat_interval_ns: 400_000_000,
                        word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                        behaviors: DEFAULT_GESTURE_BEHAVIORS,
                    },
                );
                let word = g
                    .press(
                        &mut t,
                        GesturePress {
                            time_ns: Some(1_150_000_000),
                            pin: ScreenPoint::new(0, 7),
                            xpos: 75.0,
                            ypos: 10.0,
                            max_distance: 5.0,
                            repeat_interval_ns: 400_000_000,
                            word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                            behaviors: DEFAULT_GESTURE_BEHAVIORS,
                        },
                    )
                    .expect("double-click word");
                assert_eq!(g.click_count(), 2);
                assert_eq!(plain(&t, Some(word)), "beta");
            }),
            case("t6::selection::gesture_autoscroll_direction", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"line1\r\nline2\r\nline3\r\nline4");
                let mut g = SelectionGesture::new();
                let geom = GestureGeometry {
                    columns: 10,
                    cell_width: 10,
                    padding_left: 0,
                    screen_height: 40,
                };
                let _ = g.press(
                    &mut t,
                    GesturePress {
                        time_ns: Some(0),
                        pin: ScreenPoint::new(2, 1),
                        xpos: 15.0,
                        ypos: 10.0,
                        max_distance: 5.0,
                        repeat_interval_ns: 400_000_000,
                        word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                        behaviors: DEFAULT_GESTURE_BEHAVIORS,
                    },
                );
                let _ = g.drag(
                    &t,
                    GestureDrag {
                        pin: ScreenPoint::new(2, 1),
                        xpos: 15.0,
                        ypos: -15.0,
                        rectangle: false,
                        word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                        geometry: geom,
                    },
                );
                assert_eq!(g.autoscroll(), SelectionGestureAutoscroll::Up);
                t.scroll_viewport(ScrollViewport::Delta(-1));
                let _ = g.autoscroll_tick(
                    &mut t,
                    GestureAutoscrollTick {
                        viewport_x: 1,
                        viewport_y: 0,
                        xpos: 15.0,
                        ypos: -15.0,
                        rectangle: false,
                        word_boundary_codepoints: DEFAULT_WORD_BOUNDARIES,
                        geometry: geom,
                    },
                );
                assert!(!t.viewport_active());
            }),
        ]
    }
}

mod formatter_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t6::formatter::plain_unwrap_and_trim", || {
                let mut t = Terminal::new(Config::new(5, 4));
                t.feed(b"abcdefg\r\nhi   ");
                let unwrapped = String::from_utf8(format_terminal(
                    &t,
                    &FormatterOptions {
                        emit: Format::Plain,
                        unwrap: true,
                        trim: true,
                        ..FormatterOptions::default()
                    },
                ))
                .unwrap();
                assert_eq!(unwrapped, "abcdefg\nhi");

                let wrapped = String::from_utf8(format_terminal(
                    &t,
                    &FormatterOptions {
                        emit: Format::Plain,
                        unwrap: false,
                        trim: true,
                        ..FormatterOptions::default()
                    },
                ))
                .unwrap();
                assert_eq!(wrapped, "abcde\nfg\nhi");
            }),
            case("t6::formatter::plain_rectangular_selection", || {
                let mut t = Terminal::new(Config::new(8, 3));
                t.feed(b"01234567\r\nabcdefgh\r\nABCDEFGH");
                let sel = Selection::new(ScreenPoint::new(0, 2), ScreenPoint::new(2, 4), true);
                assert_eq!(plain(&t, Some(sel)), "234\ncde\nCDE");
            }),
            case("t6::formatter::vt_emits_palette_modes_pwd_cursor", || {
                let mut t = Terminal::new(Config::new(20, 5));
                t.feed(
                    b"\x1b]4;1;rgb:11/22/33\x07\x1b[?2004h\x1b]7;file://host/tmp\x07\x1b[2;4r\x1b[2;5HHi",
                );
                let out = String::from_utf8(format_terminal(
                    &t,
                    &FormatterOptions {
                        emit: Format::Vt,
                        extras: extras::PALETTE
                            | extras::MODES
                            | extras::SCROLLING_REGION
                            | extras::PWD
                            | extras::CURSOR,
                        ..FormatterOptions::default()
                    },
                ))
                .unwrap();
                assert!(out.contains("\x1b]4;1;rgb:11/22/33\x1b\\"));
                assert!(out.contains("\x1b[?2004h"));
                assert!(out.contains("\x1b]7;file://host/tmp\x1b\\"));
                assert!(out.contains("\x1b[2;4r"));
                assert!(out.contains("\x1b[2;7H"));
            }),
            case(
                "t6::formatter::vt_emits_sgr_hyperlinks_protection_kitty",
                || {
                    let mut t = Terminal::new(Config::new(20, 3));
                    t.feed(
                    b"\x1b[>3u\x1b[1;38;2;10;20;30m\x1b[1\"q\x1b]8;;https://example.com\x07ok\x1b]8;;\x07",
                );
                    let out = String::from_utf8(format_terminal(
                        &t,
                        &FormatterOptions {
                            emit: Format::Vt,
                            extras: extras::STYLE
                                | extras::HYPERLINK
                                | extras::PROTECTION
                                | extras::KITTY_KEYBOARD,
                            ..FormatterOptions::default()
                        },
                    ))
                    .unwrap();
                    assert!(out.contains("38:2:10:20:30") || out.contains("38;2;10;20;30"));
                    assert!(out.contains("\x1b]8;;https://example.com\x1b\\"));
                    assert!(out.contains("\x1b[1\"q"));
                    assert!(out.contains("\x1b[=3;1u"));
                },
            ),
            case("t6::formatter::vt_round_trip_restores_screen", || {
                let mut src = Terminal::new(Config::new(20, 4));
                src.feed(b"\x1b[1;31mRed\x1b[0m plain\r\n\x1b[3;6HBottom");
                let vt = format_terminal(
                    &src,
                    &FormatterOptions {
                        emit: Format::Vt,
                        extras: extras::STYLE | extras::CURSOR | extras::MODES,
                        ..FormatterOptions::default()
                    },
                );
                let mut dst = Terminal::new(Config::new(20, 4));
                dst.feed(&vt);
                assert_eq!(plain(&dst, None), plain(&src, None));
                assert_eq!(dst.cursor_x(), src.cursor_x());
                assert_eq!(dst.cursor_y(), src.cursor_y());
                assert_eq!(
                    dst.active_cell_style(0, 0).unwrap().fg,
                    src.active_cell_style(0, 0).unwrap().fg
                );
                assert_ne!(
                    dst.active_cell_style(0, 0).unwrap().flags & style_flags::BOLD,
                    0
                );
            }),
            case("t6::formatter::html_emits_css_and_escapes_entities", || {
                let mut t = Terminal::new(Config::new(20, 2));
                t.feed(b"\x1b[1;38;2;255;0;128m<a&b>\x1b[0m");
                let html = String::from_utf8(format_terminal(
                    &t,
                    &FormatterOptions {
                        emit: Format::Html,
                        extras: extras::PALETTE | extras::STYLE,
                        ..FormatterOptions::default()
                    },
                ))
                .unwrap();
                assert!(html.contains("<style>"));
                assert!(html.contains("--vt-palette-"));
                assert!(html.contains("&lt;a&amp;b&gt;"));
                assert!(html.contains("rgb(255, 0, 128)"));
                assert!(html.contains("font-weight: bold"));
            }),
            case(
                "t6::formatter::html_filters_unsafe_hyperlink_schemes",
                || {
                    let mut t = Terminal::new(Config::new(30, 2));
                    t.feed(
                    b"\x1b]8;;https://ok.test\x07safe\x1b]8;;\x07 \x1b]8;;javascript:alert(1)\x07bad\x1b]8;;\x07",
                );
                    let html = String::from_utf8(format_terminal(
                        &t,
                        &FormatterOptions {
                            emit: Format::Html,
                            extras: extras::HYPERLINK,
                            ..FormatterOptions::default()
                        },
                    ))
                    .unwrap();
                    assert!(html.contains("href=\"https://ok.test\""));
                    assert!(!html.contains("javascript:alert"));
                    assert!(html.contains("bad"));
                },
            ),
            case("t6::formatter::vt_tabstops_and_modify_other_keys", || {
                let mut t = Terminal::new(Config::new(20, 2));
                t.feed(b"\x1b[3g\x1b[5G\x1bH\x1b[>4;2m");
                let out = String::from_utf8(format_terminal(
                    &t,
                    &FormatterOptions {
                        emit: Format::Vt,
                        extras: extras::TABSTOPS | extras::KEYBOARD,
                        ..FormatterOptions::default()
                    },
                ))
                .unwrap();
                assert!(out.contains("\x1b[3g"));
                assert!(out.contains("\x1bH"));
                assert!(out.contains("\x1b[>4;2m"));
            }),
        ]
    }
}

mod render_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t6::render::dirty_lifecycle_full_clean_partial", || {
                let mut t = Terminal::new(Config::new(10, 3));
                t.feed(b"row0\r\nrow1\r\nrow2");
                let mut rs = RenderState::new();
                rs.update(&mut t);
                assert_eq!(rs.dirty(), RenderDirty::Full);
                assert_eq!(rs.cols(), 10);
                assert_eq!(rs.rows(), 3);
                rs.clean();
                assert_eq!(rs.dirty(), RenderDirty::False);

                // No changes -> stays clean.
                rs.update(&mut t);
                assert_eq!(rs.dirty(), RenderDirty::False);

                // Edit single row -> Partial dirty with only that row flagged.
                t.feed(b"\x1b[2;1Hedit");
                rs.update(&mut t);
                assert_eq!(rs.dirty(), RenderDirty::Partial);
                assert!(!rs.row_data()[0].dirty);
                assert!(rs.row_data()[1].dirty);
                assert!(!rs.row_data()[2].dirty);
            }),
            case("t6::render::overscan_clamps_to_available_history", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"l0\r\nl1\r\nl2\r\nl3");
                t.scroll_viewport(ScrollViewport::Delta(-1));
                let mut rs = RenderState::new();
                rs.set_overscan_request(RenderOverscan { above: 5, below: 5 });
                rs.update(&mut t);
                // Viewport shows [l1, l2]; 1 row above (l0) and 1 row below (l3).
                assert_eq!(rs.overscan(), RenderOverscan { above: 1, below: 1 });
                assert_eq!(rs.row_data().len(), 4);
                assert_eq!(rs.viewport_y_base(), -1);
            }),
            case("t6::render::row_id_stable_across_content_edit", || {
                let mut t = Terminal::new(Config::new(10, 3));
                t.feed(b"aaa\r\nbbb\r\nccc");
                let mut rs = RenderState::new();
                rs.update(&mut t);
                let ids_before: Vec<[u64; 2]> = rs.row_data().iter().map(|r| r.id).collect();
                assert_ne!(ids_before[0], ids_before[1]);
                assert_ne!(ids_before[1], ids_before[2]);
                rs.clean();

                t.feed(b"\x1b[2;1HBBB");
                rs.update(&mut t);
                let ids_after: Vec<[u64; 2]> = rs.row_data().iter().map(|r| r.id).collect();
                assert_eq!(ids_before, ids_after);
            }),
            case("t6::render::cursor_style_visibility_and_wide_tail", || {
                let mut t = Terminal::new(Config::new(10, 3));
                t.feed(b"\x1b[5 q\xe4\xb8\xad\x1b[1;2H");
                let mut rs = RenderState::new();
                rs.update(&mut t);
                let c = rs.cursor();
                assert!(c.visible);
                assert!(c.blinking);
                assert_eq!(c.visual_style, RenderCursorStyle::Bar);
                let vp = c.viewport.expect("cursor in viewport");
                assert_eq!((vp.x, vp.y), (1, 0));
                assert!(vp.wide_tail);

                t.feed(b"\x1b[?25l");
                rs.update(&mut t);
                assert!(!rs.cursor().visible);
            }),
            case("t6::render::reverse_video_swaps_fg_bg_colors", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.set_default_foreground(Some(Rgb::new(10, 20, 30)));
                t.set_default_background(Some(Rgb::new(200, 210, 220)));
                let mut rs = RenderState::new();
                rs.update(&mut t);
                assert_eq!(rs.colors().foreground, Rgb::new(10, 20, 30));
                assert_eq!(rs.colors().background, Rgb::new(200, 210, 220));

                t.feed(b"\x1b[?5h");
                rs.update(&mut t);
                assert_eq!(rs.colors().foreground, Rgb::new(200, 210, 220));
                assert_eq!(rs.colors().background, Rgb::new(10, 20, 30));
            }),
            case("t6::render::dynamic_osc_colors_propagate", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"\x1b]10;#123456\x07\x1b]11;#654321\x07\x1b]12;#abcdef\x07");
                let mut rs = RenderState::new();
                rs.update(&mut t);
                assert_eq!(rs.colors().foreground, Rgb::new(0x12, 0x34, 0x56));
                assert_eq!(rs.colors().background, Rgb::new(0x65, 0x43, 0x21));
                assert_eq!(rs.colors().cursor, Some(Rgb::new(0xab, 0xcd, 0xef)));
            }),
            case("t6::render::mode_2027_clusters_zwj_and_flags", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"\x1b[?2027h");
                // Family ZWJ emoji + US flag regional indicators.
                t.feed("👨‍👩‍👧‍👦🇺🇸".as_bytes());
                let mut rs = RenderState::new();
                rs.update(&mut t);
                let row = &rs.row_data()[0];
                // Cell 0..1 is wide family emoji, cell 2..3 is wide US flag.
                assert_eq!(row.raws[0].cp(), '👨' as u32);
                assert!(row.raws[0].has_grapheme());
                assert_eq!(row.graphemes[0].len(), 6);
                assert_eq!(row.raws[2].cp(), '🇺' as u32);
                assert!(row.raws[2].has_grapheme());
                assert_eq!(row.graphemes[2].as_slice(), &['🇸' as u32][..]);
                assert_eq!(t.cursor_x(), 4);
            }),
            case("t6::render::cell_fg_bg_rgb_resolution", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"\x1b[38;2;1;2;3;48;5;4mX");
                let mut rs = RenderState::new();
                rs.update(&mut t);
                let palette = &rs.colors().palette;
                let row = &rs.row_data()[0];
                assert_eq!(row.cell_fg_rgb(0, palette), Some(Rgb::new(1, 2, 3)));
                assert_eq!(row.cell_bg_rgb(0, palette), Some(palette[4]));
            }),
        ]
    }
}

mod search_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t6::search::case_insensitive_ascii_matching", || {
                let mut t = Terminal::new(Config::new(20, 3));
                t.feed(b"Hello HELLO hello");
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"hello"));
                s.run(&mut t);
                assert_eq!(s.status(), SearchStatus::Complete);
                assert_eq!(s.total_matches(), 3);
            }),
            case("t6::search::matches_across_soft_wrapped_lines", || {
                let mut t = Terminal::new(Config::new(4, 3));
                t.feed(b"foobar");
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"obar"));
                s.run(&mut t);
                assert_eq!(s.total_matches(), 1);
                let m = s.matches(&t)[0];
                assert_eq!(plain(&t, Some(m)), "obar");
            }),
            case("t6::search::newest_to_oldest_and_wrap_selection", || {
                let mut t = Terminal::new(Config::new(10, 3));
                t.feed(b"hit 1\r\nhit 2\r\nhit 3");
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"hit"));
                s.run(&mut t);
                assert_eq!(s.total_matches(), 3);
                assert!(s.select(&mut t, SearchDirection::Next));
                assert_eq!(s.selected_index(), Some(0));
                assert_eq!(s.selected_match(&t).unwrap().start.y, 2);
                assert!(s.select(&mut t, SearchDirection::Next));
                assert_eq!(s.selected_index(), Some(1));
                assert_eq!(s.selected_match(&t).unwrap().start.y, 1);
                assert!(s.select(&mut t, SearchDirection::Next));
                assert_eq!(s.selected_index(), Some(2));
                assert!(s.select(&mut t, SearchDirection::Next));
                assert_eq!(s.selected_index(), Some(0));
                assert!(s.select(&mut t, SearchDirection::Prev));
                assert_eq!(s.selected_index(), Some(2));
            }),
            case("t6::search::select_scrolls_viewport_when_enabled", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"needle\r\na\r\nb\r\nc\r\nd");
                let mut s = TerminalSearch::new();
                s.set_select_scroll(SearchScroll::IfNeeded);
                s.set_needle(&mut t, Some(b"needle"));
                s.run(&mut t);
                assert!(t.viewport_active());
                assert!(s.select(&mut t, SearchDirection::Next));
                assert!(!t.viewport_active());
            }),
            case("t6::search::incremental_tick_over_history", || {
                let mut t = Terminal::new(Config::new(10, 2));
                for i in 0..80 {
                    t.feed(format!("row {i:02}\r\n").as_bytes());
                }
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"row"));
                s.feed(&mut t);
                let mut ticks = 0;
                while s.status() != SearchStatus::Complete {
                    let _ = s.tick(&mut t);
                    ticks += 1;
                    assert!(ticks < 200);
                }
                assert_eq!(s.total_matches(), 80);
            }),
            case(
                "t6::search::feed_updates_active_without_rescanning_history",
                || {
                    let mut t = Terminal::new(Config::new(10, 2));
                    t.feed(b"old\r\nx\r\ny");
                    let mut s = TerminalSearch::new();
                    s.set_needle(&mut t, Some(b"old"));
                    s.run(&mut t);
                    assert_eq!(s.total_matches(), 1);
                    t.feed(b" old");
                    s.feed(&mut t);
                    assert_eq!(s.total_matches(), 2);
                },
            ),
            case("t6::search::survives_alt_screen_switch", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"primary");
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"primary"));
                s.run(&mut t);
                assert_eq!(s.total_matches(), 1);

                t.feed(b"\x1b[?1049hAlt");
                s.feed(&mut t);
                assert_eq!(s.total_matches(), 0);

                t.feed(b"\x1b[?1049l");
                s.feed(&mut t);
                assert_eq!(s.total_matches(), 1);
            }),
            case("t6::search::clear_and_deinit_reset_state", || {
                let mut t = Terminal::new(Config::new(10, 2));
                t.feed(b"abc abc");
                let mut s = TerminalSearch::new();
                s.set_needle(&mut t, Some(b"abc"));
                s.run(&mut t);
                assert_eq!(s.total_matches(), 2);
                s.clear_needle(&mut t);
                assert_eq!(s.needle(), None);
                assert_eq!(s.total_matches(), 0);
                s.deinit(Some(&mut t));
                assert_eq!(s.status(), SearchStatus::Complete);
            }),
        ]
    }
}

mod snapshot_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t6::snapshot::magic_and_deterministic_encoding", || {
                let mut t1 = Terminal::new(Config::new(20, 4));
                t1.set_continuation_max_bytes(4096);
                t1.feed(b"\x1b[32mhello\x1b[0m\r\nworld");

                let mut t2 = Terminal::new(Config::new(20, 4));
                t2.set_continuation_max_bytes(0);
                t2.feed(b"\x1b[32mhello\x1b[0m\r\nworld");

                let b1 = encode_terminal(&t1).expect("encode t1");
                let b2 = encode_terminal(&t2).expect("encode t2");
                assert_eq!(&b1[..8], SNAPSHOT_MAGIC);
                assert_eq!(b1, b2);
            }),
            case("t6::snapshot::round_trip_full_terminal_state", || {
                let mut src = Terminal::new(Config::new(20, 4));
                src.set_default_cursor_shape(CursorStyle::SteadyBar);
                src.feed(
                    b"\x1b]0;MyTitle\x07\x1b]7;file://h/dir\x07\x1b]22;pointer\x07\x1b[>5u\x1b[?2004h\x1b[2;3r\x1b[1;38;2;9;8;7m\x1b]8;id=1;https://a.test\x07Hi\x1b]8;;\x07\x1b[?1049h\x1b[HAltLine",
                );
                let bytes = encode_terminal(&src).expect("encode");
                let mut dec = SnapshotDecoder::new();
                let (mut dst, meta) = dec.decode_all(&bytes).expect("decode");
                assert_eq!(meta.history_rows_primary, 0);
                assert_eq!(dst.cols(), 20);
                assert_eq!(dst.rows(), 4);
                assert_eq!(dst.active_screen(), ScreenId::Alternate);
                assert_eq!(dst.title(), "MyTitle");
                assert_eq!(dst.pwd(), "file://h/dir");
                assert_eq!(dst.mouse_shape(), MouseShape::Pointer);
                assert!(dst.modes_state().get(Mode::BracketedPaste));
                assert_eq!(dst.scrolling_region(), src.scrolling_region());
                assert_eq!(plain(&dst, None), "AltLine");

                // Switch back to primary and check preserved state.
                dst.feed(b"\x1b[?1049l");
                assert_eq!(plain(&dst, None), "Hi");
                assert_eq!(dst.kitty_keyboard_flags(), 5);
                assert_eq!(
                    dst.active_cell_style(0, 0).unwrap().fg,
                    src.active_cell_style(0, 0).unwrap().fg
                );
            }),
            case(
                "t6::snapshot::incremental_history_decode_and_progress",
                || {
                    let mut src = Terminal::new(Config::new(10, 2));
                    for i in 0..70 {
                        src.feed(format!("L{i:03}\r\n").as_bytes());
                    }
                    let expected_plain = plain(&src, None);
                    let bytes = encode_terminal(&src).expect("encode");
                    let mut reader = SliceReader::new(&bytes);
                    let mut dec = SnapshotDecoder::new();
                    let (mut dst, meta) = dec.decode_ready(&mut reader).expect("ready");
                    assert!(meta.history_rows_primary > 0);
                    let mut restored_rows = 0u64;
                    while let Some(prog) = dec.decode_next(&mut reader, &mut dst).expect("next") {
                        assert_eq!(prog.screen, ScreenId::Primary);
                        restored_rows += prog.rows as u64;
                    }
                    assert_eq!(restored_rows, meta.history_rows_primary);
                    assert_eq!(plain(&dst, None), expected_plain);
                },
            ),
            case(
                "t6::snapshot::mid_decode_resize_drops_incompatible_history",
                || {
                    let mut src = Terminal::new(Config::new(10, 2));
                    for i in 0..30 {
                        src.feed(format!("H{i:02}\r\n").as_bytes());
                    }
                    let bytes = encode_terminal(&src).expect("encode");
                    let mut reader = SliceReader::new(&bytes);
                    let mut dec = SnapshotDecoder::new();
                    let (mut dst, _) = dec.decode_ready(&mut reader).expect("ready");
                    dst.resize(15, 2, None).expect("resize");
                    while let Some(prog) = dec.decode_next(&mut reader, &mut dst).expect("next") {
                        assert_eq!(prog.rows, 0);
                    }
                },
            ),
            case("t6::snapshot::continuation_preserves_mid_sequence", || {
                let mut src = Terminal::new(Config::new(20, 3));
                src.set_continuation_max_bytes(4096);
                // Mid-CSI sequence: ESC [ 3 1
                src.feed(b"A\x1b[31");
                assert!(!src.is_vt_ground());
                let bytes = encode_terminal(&src).expect("encode mid-sequence");

                let mut dec = SnapshotDecoder::new();
                dec.retain_continuation = true;
                dec.max_continuation_bytes = 4096;
                let (mut dst, _) = dec.decode_all(&bytes).expect("decode");
                assert!(!dst.is_vt_ground());
                // Complete the SGR sequence and write 'B'.
                dst.feed(b"mB");
                assert!(dst.is_vt_ground());
                assert_eq!(plain(&dst, None), "AB");
                assert_ne!(
                    dst.active_cell_style(1, 0).unwrap().fg,
                    dst.active_cell_style(0, 0).unwrap().fg
                );
            }),
            case("t6::snapshot::continuation_limit_exceeded_rejected", || {
                let mut src = Terminal::new(Config::new(20, 2));
                src.set_continuation_max_bytes(4096);
                src.feed(b"\x1b]0;long-in-progress-title");
                let bytes = encode_terminal(&src).expect("encode");
                let mut dec = SnapshotDecoder::new();
                dec.retain_continuation = true;
                dec.max_continuation_bytes = 4;
                let err = dec.decode_all(&bytes).err();
                assert_eq!(err, Some(SnapshotError::LimitExceeded));
            }),
            case("t6::snapshot::rejects_corrupt_and_truncated_inputs", || {
                let mut dec = SnapshotDecoder::new();
                assert_eq!(
                    dec.decode_all(b"BADMAGIC12345678").err(),
                    Some(SnapshotError::InvalidValue)
                );

                let t = Terminal::new(Config::new(10, 2));
                let full = encode_terminal(&t).expect("encode");
                let truncated = &full[..full.len() - 3];
                let mut dec2 = SnapshotDecoder::new();
                assert_eq!(
                    dec2.decode_all(truncated).err(),
                    Some(SnapshotError::InvalidValue)
                );
            }),
            case("t6::snapshot::compression_activity_and_feed_until", || {
                let mut t = Terminal::new(Config::new(10, 2));
                assert_eq!(t.compression_activity(), 0);
                t.feed(b"a\r\nb\r\nc");
                assert!(t.compression_activity() >= 1);

                let mut t2 = Terminal::new(Config::new(20, 3));
                let input = b"hello\x1b]0;Title\x07world";
                let stop = t2
                    .feed_until(input, BoundarySet::one(Boundary::OscEnd))
                    .expect("stopped at OscEnd");
                assert!(stop.reached.contains(Boundary::OscEnd));
                assert_eq!(t2.title(), "Title");
                assert_eq!(plain(&t2, None), "hello");
                t2.feed(&input[stop.consumed..]);
                assert_eq!(plain(&t2, None), "helloworld");
            }),
        ]
    }
}
