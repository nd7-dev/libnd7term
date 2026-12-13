//! T0 parser and UTF-8 stream conformance test suite.
//!
//! Translated from Ghostty's:
//! - `src/terminal/Parser.zig` (25 tests)
//! - `src/terminal/parse_table.zig` (3 tests)
//! - `src/terminal/UTF8Decoder.zig` (3 tests)
//! - `src/terminal/stream.zig` (96 tests)
//! - `src/terminal/stream_continuation.zig` (11 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use ratchet::Case;

#[test]
fn t0_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(138);
    cases.extend(parser_tests::cases());
    cases.extend(parse_table_tests::cases());
    cases.extend(utf8_decoder_tests::cases());
    cases.extend(stream_tests::cases());
    cases.extend(stream_continuation_tests::cases());

    assert_eq!(cases.len(), 138, "expected 138 translated T0 test cases");
    ratchet::run_suite("t0::", &expected, &cases);
}

// =============================================================================
// Shared parser & stream test helpers
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParserEvent {
    Print(u8),
    Execute(u8),
    CsiDispatch {
        intermediates: Vec<u8>,
        params: Vec<u16>,
        params_sep: u32,
        final_byte: u8,
    },
    EscDispatch {
        intermediates: Vec<u8>,
        final_byte: u8,
    },
    OscDispatch {
        data: Vec<u8>,
        truncated: bool,
        terminator: u8,
    },
    DcsHook {
        intermediates: Vec<u8>,
        params: Vec<u16>,
        final_byte: u8,
    },
    DcsPut(u8),
    DcsUnhook,
    ApcStart,
    ApcPut(u8),
    ApcEnd,
}

#[derive(Default)]
struct StepSink {
    events: Vec<ParserEvent>,
}

impl nd7term::parser::ParserSink for StepSink {
    fn print(&mut self, byte: u8) {
        self.events.push(ParserEvent::Print(byte));
    }

    fn execute(&mut self, byte: u8) {
        self.events.push(ParserEvent::Execute(byte));
    }

    fn csi_dispatch(&mut self, csi: nd7term::parser::Csi<'_>) {
        self.events.push(ParserEvent::CsiDispatch {
            intermediates: csi.intermediates.to_vec(),
            params: csi.params.to_vec(),
            params_sep: csi.params_sep,
            final_byte: csi.final_byte,
        });
    }

    fn esc_dispatch(&mut self, esc: nd7term::parser::Esc<'_>) {
        self.events.push(ParserEvent::EscDispatch {
            intermediates: esc.intermediates.to_vec(),
            final_byte: esc.final_byte,
        });
    }

    fn osc_dispatch(&mut self, data: &[u8], truncated: bool, terminator: u8) {
        self.events.push(ParserEvent::OscDispatch {
            data: data.to_vec(),
            truncated,
            terminator,
        });
    }

    fn dcs_hook(&mut self, dcs: nd7term::parser::Dcs<'_>) {
        self.events.push(ParserEvent::DcsHook {
            intermediates: dcs.intermediates.to_vec(),
            params: dcs.params.to_vec(),
            final_byte: dcs.final_byte,
        });
    }

    fn dcs_put(&mut self, byte: u8) {
        self.events.push(ParserEvent::DcsPut(byte));
    }

    fn dcs_unhook(&mut self) {
        self.events.push(ParserEvent::DcsUnhook);
    }

    fn apc_start(&mut self) {
        self.events.push(ParserEvent::ApcStart);
    }

    fn apc_put(&mut self, byte: u8) {
        self.events.push(ParserEvent::ApcPut(byte));
    }

    fn apc_end(&mut self) {
        self.events.push(ParserEvent::ApcEnd);
    }
}

fn step(parser: &mut nd7term::parser::Parser, byte: u8) -> Vec<ParserEvent> {
    let mut sink = StepSink::default();
    parser.advance(byte, &mut sink);
    sink.events
}

fn is_colon_after(params_sep: u32, idx: usize) -> bool {
    idx < nd7term::parser::MAX_PARAMS && ((params_sep >> idx) & 1) != 0
}

// =============================================================================
// 1. Parser.zig (25 tests)
// =============================================================================

mod parser_tests {
    use super::*;
    use nd7term::parser::{MAX_PARAMS, Parser, State};

    pub fn cases() -> Vec<Case> {
        vec![
            Case {
                id: "t0::parser::esc_g0_ascii",
                run: esc_g0_ascii,
            },
            Case {
                id: "t0::parser::csi_esc_lbracket_h",
                run: csi_esc_lbracket_h,
            },
            Case {
                id: "t0::parser::csi_esc_lbracket_1_4_h",
                run: csi_esc_lbracket_1_4_h,
            },
            Case {
                id: "t0::parser::csi_sgr_38_colon_2_m",
                run: csi_sgr_38_colon_2_m,
            },
            Case {
                id: "t0::parser::csi_sgr_colon_followed_by_semicolon",
                run: csi_sgr_colon_followed_by_semicolon,
            },
            Case {
                id: "t0::parser::csi_sgr_mixed_colon_and_semicolon",
                run: csi_sgr_mixed_colon_and_semicolon,
            },
            Case {
                id: "t0::parser::csi_sgr_48_colon_2_m",
                run: csi_sgr_48_colon_2_m,
            },
            Case {
                id: "t0::parser::csi_sgr_4_colon_3_m",
                run: csi_sgr_4_colon_3_m,
            },
            Case {
                id: "t0::parser::csi_sgr_with_many_blank_and_colon",
                run: csi_sgr_with_many_blank_and_colon,
            },
            Case {
                id: "t0::parser::csi_sgr_mixed_colon_and_semicolon_with_blank",
                run: csi_sgr_mixed_colon_and_semicolon_with_blank,
            },
            Case {
                id: "t0::parser::csi_sgr_mixed_colon_and_semicolon_underline_bg_fg",
                run: csi_sgr_mixed_colon_and_semicolon_underline_bg_fg,
            },
            Case {
                id: "t0::parser::csi_colon_for_non_m_final",
                run: csi_colon_for_non_m_final,
            },
            Case {
                id: "t0::parser::csi_request_mode_decrqm",
                run: csi_request_mode_decrqm,
            },
            Case {
                id: "t0::parser::csi_change_cursor",
                run: csi_change_cursor,
            },
            Case {
                id: "t0::parser::osc_change_window_title",
                run: osc_change_window_title,
            },
            Case {
                id: "t0::parser::osc_change_window_title_end_in_esc",
                run: osc_change_window_title_end_in_esc,
            },
            Case {
                id: "t0::parser::osc_112_incomplete_sequence",
                run: osc_112_incomplete_sequence,
            },
            Case {
                id: "t0::parser::osc_104_empty",
                run: osc_104_empty,
            },
            Case {
                id: "t0::parser::osc_105_empty",
                run: osc_105_empty,
            },
            Case {
                id: "t0::parser::csi_too_many_params",
                run: csi_too_many_params,
            },
            Case {
                id: "t0::parser::csi_sgr_up_to_max_params",
                run: csi_sgr_up_to_max_params,
            },
            Case {
                id: "t0::parser::csi_sgr_beyond_max_drops_it",
                run: csi_sgr_beyond_max_drops_it,
            },
            Case {
                id: "t0::parser::dcs_xtgettcap",
                run: dcs_xtgettcap,
            },
            Case {
                id: "t0::parser::dcs_params",
                run: dcs_params,
            },
            Case {
                id: "t0::parser::dcs_too_many_params",
                run: dcs_too_many_params,
            },
        ]
    }

    // Ghostty: test "esc: ESC ( B"
    fn esc_g0_ascii() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, b'(').is_empty());

        let events = step(&mut p, b'B');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::EscDispatch {
                intermediates: vec![b'('],
                final_byte: b'B',
            }]
        );
    }

    // Ghostty: test "csi: ESC [ H"
    fn csi_esc_lbracket_h() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, 0x5B).is_empty());

        let events = step(&mut p, 0x48);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::CsiDispatch {
                intermediates: vec![],
                params: vec![],
                params_sep: 0,
                final_byte: b'H',
            }]
        );
    }

    // Ghostty: test "csi: ESC [ 1 ; 4 H"
    fn csi_esc_lbracket_1_4_h() {
        let mut p = Parser::new();
        for &b in b"\x1b[1;4" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'H');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::CsiDispatch {
                intermediates: vec![],
                params: vec![1, 4],
                params_sep: 0,
                final_byte: b'H',
            }]
        );
    }

    // Ghostty: test "csi: SGR ESC [ 38 : 2 m"
    fn csi_sgr_38_colon_2_m() {
        let mut p = Parser::new();
        for &b in b"\x1b[38:2" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(params, &[38, 2]);
                assert!(is_colon_after(*params_sep, 0));
                assert!(!is_colon_after(*params_sep, 1));
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: SGR colon followed by semicolon"
    fn csi_sgr_colon_followed_by_semicolon() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[48:2" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ParserEvent::CsiDispatch { .. }));

        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, b'[').is_empty());
        let events = step(&mut p, b'H');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::CsiDispatch {
                intermediates: vec![],
                params: vec![],
                params_sep: 0,
                final_byte: b'H',
            }]
        );
    }

    // Ghostty: test "csi: SGR mixed colon and semicolon"
    fn csi_sgr_mixed_colon_and_semicolon() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[38:5:1;48:5:0" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ParserEvent::CsiDispatch { .. }));
    }

    // Ghostty: test "csi: SGR ESC [ 48 : 2 m"
    fn csi_sgr_48_colon_2_m() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[48:2:240:143:104" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(params, &[48, 2, 240, 143, 104]);
                assert!(is_colon_after(*params_sep, 0));
                assert!(is_colon_after(*params_sep, 1));
                assert!(is_colon_after(*params_sep, 2));
                assert!(is_colon_after(*params_sep, 3));
                assert!(!is_colon_after(*params_sep, 4));
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: SGR ESC [4:3m colon"
    fn csi_sgr_4_colon_3_m() {
        let mut p = Parser::new();
        for &b in b"\x1b[4:3" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(params, &[4, 3]);
                assert!(is_colon_after(*params_sep, 0));
                assert!(!is_colon_after(*params_sep, 1));
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: SGR with many blank and colon"
    fn csi_sgr_with_many_blank_and_colon() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[58:2::240:143:104" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(params, &[58, 2, 0, 240, 143, 104]);
                for i in 0..5 {
                    assert!(is_colon_after(*params_sep, i), "expected colon at {i}");
                }
                assert!(!is_colon_after(*params_sep, 5));
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: SGR mixed colon and semicolon with blank"
    fn csi_sgr_mixed_colon_and_semicolon_with_blank() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[;4:3;38;2;175;175;215;58:2::190:80:70" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(
                    params,
                    &[0, 4, 3, 38, 2, 175, 175, 215, 58, 2, 0, 190, 80, 70]
                );
                let expected_colons = [
                    false, true, false, false, false, false, false, false, true, true, true, true,
                    true, false,
                ];
                for (i, &want) in expected_colons.iter().enumerate() {
                    assert_eq!(is_colon_after(*params_sep, i), want, "sep mismatch at {i}");
                }
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: SGR mixed colon and semicolon setting underline, bg, fg"
    fn csi_sgr_mixed_colon_and_semicolon_underline_bg_fg() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[4:3;38;2;51;51;51;48;2;170;170;170;58;2;255;97;136" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'm');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(events.len(), 1);
        match &events[0] {
            ParserEvent::CsiDispatch {
                params,
                params_sep,
                final_byte,
                ..
            } => {
                assert_eq!(*final_byte, b'm');
                assert_eq!(
                    params,
                    &[
                        4, 3, 38, 2, 51, 51, 51, 48, 2, 170, 170, 170, 58, 2, 255, 97, 136
                    ]
                );
                assert!(is_colon_after(*params_sep, 0));
                for i in 1..17 {
                    assert!(!is_colon_after(*params_sep, i), "unexpected colon at {i}");
                }
            }
            other => panic!("expected CsiDispatch, got {other:?}"),
        }
    }

    // Ghostty: test "csi: colon for non-m final"
    fn csi_colon_for_non_m_final() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[38:2h" {
            assert!(
                step(&mut p, b).is_empty(),
                "colon-separated CSI with non-'m' final must be dropped"
            );
        }
        assert_eq!(p.state(), State::Ground);
    }

    // Ghostty: test "csi: request mode decrqm"
    fn csi_request_mode_decrqm() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[?2026$" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'p');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::CsiDispatch {
                intermediates: vec![b'?', b'$'],
                params: vec![2026],
                params_sep: 0,
                final_byte: b'p',
            }]
        );
    }

    // Ghostty: test "csi: change cursor"
    fn csi_change_cursor() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"[3 " {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'q');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::CsiDispatch {
                intermediates: vec![b' '],
                params: vec![3],
                params_sep: 0,
                final_byte: b'q',
            }]
        );
    }

    // Ghostty: test "osc: change window title"
    fn osc_change_window_title() {
        let mut p = Parser::new();
        for &b in b"\x1b]0;abc" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, 0x07);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::OscDispatch {
                data: b"0;abc".to_vec(),
                truncated: false,
                terminator: 0x07,
            }]
        );
    }

    // Ghostty: test "osc: change window title (end in esc)"
    fn osc_change_window_title_end_in_esc() {
        let mut p = Parser::new();
        for &b in b"\x1b]0;abc" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, 0x1B);
        let _ = step(&mut p, b'\\');
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::OscDispatch {
                data: b"0;abc".to_vec(),
                truncated: false,
                terminator: 0x1B,
            }]
        );
    }

    // Ghostty: test "osc: 112 incomplete sequence"
    fn osc_112_incomplete_sequence() {
        let mut p = Parser::new();
        for &b in b"\x1b]112" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, 0x07);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::OscDispatch {
                data: b"112".to_vec(),
                truncated: false,
                terminator: 0x07,
            }]
        );
    }

    // Ghostty: test "osc: 104 empty"
    fn osc_104_empty() {
        let mut p = Parser::new();
        for &b in b"\x1b]104" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, 0x07);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::OscDispatch {
                data: b"104".to_vec(),
                truncated: false,
                terminator: 0x07,
            }]
        );
    }

    // Ghostty: test "osc: 105 empty"
    fn osc_105_empty() {
        let mut p = Parser::new();
        for &b in b"\x1b]105" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, 0x07);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::OscDispatch {
                data: b"105".to_vec(),
                truncated: false,
                terminator: 0x07,
            }]
        );
    }

    // Ghostty: test "csi: too many params"
    fn csi_too_many_params() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, b'[').is_empty());
        for _ in 0..100 {
            assert!(step(&mut p, b'1').is_empty());
            assert!(step(&mut p, b';').is_empty());
        }
        assert!(step(&mut p, b'1').is_empty());

        let events = step(&mut p, b'C');
        assert_eq!(p.state(), State::Ground);
        assert!(events.is_empty());
    }

    // Ghostty: test "csi: sgr with up to our max parameters"
    fn csi_sgr_up_to_max_params() {
        for max in 1..=MAX_PARAMS {
            let mut p = Parser::new();
            assert!(step(&mut p, 0x1B).is_empty());
            assert!(step(&mut p, b'[').is_empty());

            for _ in 0..(max - 1) {
                assert!(step(&mut p, b'1').is_empty());
                assert!(step(&mut p, b';').is_empty());
            }
            assert!(step(&mut p, b'2').is_empty());

            let events = step(&mut p, b'H');
            assert_eq!(p.state(), State::Ground);
            assert_eq!(events.len(), 1);
            match &events[0] {
                ParserEvent::CsiDispatch { params, .. } => {
                    assert_eq!(params.len(), max);
                    assert_eq!(params[max - 1], 2);
                }
                other => panic!("expected CsiDispatch, got {other:?}"),
            }
        }
    }

    // Ghostty: test "csi: sgr beyond our max drops it"
    fn csi_sgr_beyond_max_drops_it() {
        let max = MAX_PARAMS + 2;
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, b'[').is_empty());

        for _ in 0..(max - 1) {
            assert!(step(&mut p, b'1').is_empty());
            assert!(step(&mut p, b';').is_empty());
        }
        assert!(step(&mut p, b'2').is_empty());

        let events = step(&mut p, b'H');
        assert_eq!(p.state(), State::Ground);
        assert!(events.is_empty());
    }

    // Ghostty: test "dcs: XTGETTCAP"
    fn dcs_xtgettcap() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"P+" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'q');
        assert_eq!(p.state(), State::DcsPassthrough);
        assert_eq!(
            events,
            vec![ParserEvent::DcsHook {
                intermediates: vec![b'+'],
                params: vec![],
                final_byte: b'q',
            }]
        );
    }

    // Ghostty: test "dcs: params"
    fn dcs_params() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        for &b in b"P1000" {
            assert!(step(&mut p, b).is_empty());
        }

        let events = step(&mut p, b'p');
        assert_eq!(p.state(), State::DcsPassthrough);
        assert_eq!(
            events,
            vec![ParserEvent::DcsHook {
                intermediates: vec![],
                params: vec![1000],
                final_byte: b'p',
            }]
        );
    }

    // Ghostty: test "dcs: too many params"
    fn dcs_too_many_params() {
        let mut p = Parser::new();
        assert!(step(&mut p, 0x1B).is_empty());
        assert!(step(&mut p, b'P').is_empty());
        assert!(step(&mut p, b'6').is_empty());
        for _ in 0..MAX_PARAMS {
            assert!(step(&mut p, b';').is_empty());
        }
        assert!(step(&mut p, b'7').is_empty());

        let events = step(&mut p, b'p');
        assert!(events.is_empty());
    }
}

// =============================================================================
// 2. parse_table.zig (3 tests)
// =============================================================================

mod parse_table_tests {
    use super::*;
    use nd7term::parser::{Parser, State};

    pub fn cases() -> Vec<Case> {
        vec![
            Case {
                id: "t0::parse_table::dcs_passthrough_high_bytes_are_payload_data",
                run: dcs_passthrough_high_bytes_are_payload_data,
            },
            Case {
                id: "t0::parse_table::dcs_ignore_high_bytes_are_ignored_payload_data",
                run: dcs_ignore_high_bytes_are_ignored_payload_data,
            },
            Case {
                id: "t0::parse_table::dcs_passthrough_esc_can_sub_still_exit",
                run: dcs_passthrough_esc_can_sub_still_exit,
            },
        ]
    }

    // Ghostty: test "dcs_passthrough: high bytes are payload data"
    fn dcs_passthrough_high_bytes_are_payload_data() {
        for c in 0x80u8..=0xFF {
            let mut p = Parser::new();
            let _ = step(&mut p, 0x1B);
            let _ = step(&mut p, b'P');
            let _ = step(&mut p, b'q');
            assert_eq!(p.state(), State::DcsPassthrough);

            let events = step(&mut p, c);
            assert_eq!(p.state(), State::DcsPassthrough);
            assert_eq!(events, vec![ParserEvent::DcsPut(c)]);
        }
    }

    // Ghostty: test "dcs_ignore: high bytes are ignored payload data"
    fn dcs_ignore_high_bytes_are_ignored_payload_data() {
        for c in 0x80u8..=0xFF {
            let mut p = Parser::new();
            let _ = step(&mut p, 0x1B);
            let _ = step(&mut p, b'P');
            let _ = step(&mut p, b':');
            assert_eq!(p.state(), State::DcsIgnore);

            let events = step(&mut p, c);
            assert_eq!(p.state(), State::DcsIgnore);
            assert!(events.is_empty());
        }
    }

    // Ghostty: test "dcs_passthrough: ESC, CAN, and SUB still exit"
    fn dcs_passthrough_esc_can_sub_still_exit() {
        let enter_passthrough = || {
            let mut p = Parser::new();
            let _ = step(&mut p, 0x1B);
            let _ = step(&mut p, b'P');
            let _ = step(&mut p, b'q');
            assert_eq!(p.state(), State::DcsPassthrough);
            p
        };

        let mut p = enter_passthrough();
        let events = step(&mut p, 0x1B);
        assert_eq!(p.state(), State::Escape);
        assert_eq!(events, vec![ParserEvent::DcsUnhook]);

        let mut p = enter_passthrough();
        let events = step(&mut p, 0x18);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::DcsUnhook, ParserEvent::Execute(0x18)]
        );

        let mut p = enter_passthrough();
        let events = step(&mut p, 0x1A);
        assert_eq!(p.state(), State::Ground);
        assert_eq!(
            events,
            vec![ParserEvent::DcsUnhook, ParserEvent::Execute(0x1A)]
        );
    }
}

// =============================================================================
// 3. UTF8Decoder.zig (3 tests)
// =============================================================================

mod utf8_decoder_tests {
    use super::*;
    use nd7term::stream::Utf8Decoder;

    pub fn cases() -> Vec<Case> {
        vec![
            Case {
                id: "t0::utf8_decoder::ascii",
                run: ascii,
            },
            Case {
                id: "t0::utf8_decoder::well_formed_utf8",
                run: well_formed_utf8,
            },
            Case {
                id: "t0::utf8_decoder::partially_invalid_utf8",
                run: partially_invalid_utf8,
            },
        ]
    }

    // Ghostty: test "ASCII"
    fn ascii() {
        let mut d = Utf8Decoder::new();
        let mut out = String::new();
        for &byte in b"Hello, World!" {
            let (cp, consumed) = d.next(byte);
            assert!(consumed);
            if let Some(ch) = cp {
                out.push(ch);
            }
        }
        assert_eq!(out, "Hello, World!");
    }

    // Ghostty: test "Well formed utf-8"
    fn well_formed_utf8() {
        let mut d = Utf8Decoder::new();
        let mut out = Vec::new();
        for &byte in "😄✤ÁA".as_bytes() {
            let mut consumed = false;
            while !consumed {
                let (cp, c) = d.next(byte);
                consumed = c;
                assert!(consumed);
                if let Some(ch) = cp {
                    out.push(ch as u32);
                }
            }
        }
        assert_eq!(out, vec![0x1F604, 0x2724, 0xC1, 0x41]);
    }

    // Ghostty: test "Partially invalid utf-8"
    fn partially_invalid_utf8() {
        let mut d = Utf8Decoder::new();
        let mut out = Vec::new();
        let input = b"\xF0\x9F\xF0\x9F\x98\x84\xED\xA0\x80";
        for &byte in input {
            let mut consumed = false;
            while !consumed {
                let (cp, c) = d.next(byte);
                consumed = c;
                if let Some(ch) = cp {
                    out.push(ch as u32);
                }
            }
        }
        assert_eq!(out, vec![0xFFFD, 0x1F604, 0xFFFD, 0xFFFD, 0xFFFD]);
    }
}

// =============================================================================
// 4. stream.zig (96 tests)
// =============================================================================

mod stream_tests {
    use super::*;
    use nd7term::action::{
        Action, ActionHandler, ActionStream, CursorStyle, DeviceStatus, DeviceStatusRequest,
        EraseDisplay, EraseLine, Mode, ProtectedMode, RawMode, ResizeWindow, SizeReportStyle,
        XtChecksumFlags, XtChecksumRequest,
    };
    use nd7term::osc::Terminator;
    use nd7term::parser::{Csi, Esc};
    use nd7term::sgr::Attribute;
    use nd7term::stream::{Handler, Stream};
    use std::fmt::Write as _;

    #[derive(Default)]
    struct PrintCollectHandler {
        chars: Vec<u32>,
        execs: Vec<u8>,
        csi_count: usize,
    }

    impl Handler for PrintCollectHandler {
        fn print(&mut self, ch: char) {
            self.chars.push(ch as u32);
        }

        fn execute(&mut self, byte: u8) {
            self.execs.push(byte);
        }

        fn csi_dispatch(&mut self, _csi: Csi<'_>) {
            self.csi_count += 1;
        }

        fn esc_dispatch(&mut self, _esc: Esc<'_>) {}
    }

    #[derive(Default)]
    struct ApcCollectHandler {
        started: usize,
        ended: usize,
        buf: Vec<u8>,
        printed: String,
    }

    impl Handler for ApcCollectHandler {
        fn print(&mut self, ch: char) {
            self.printed.push(ch);
        }

        fn execute(&mut self, _byte: u8) {}
        fn csi_dispatch(&mut self, _csi: Csi<'_>) {}
        fn esc_dispatch(&mut self, _esc: Esc<'_>) {}

        fn apc_start(&mut self) {
            self.started += 1;
        }

        fn apc_put(&mut self, byte: u8) {
            self.buf.push(byte);
        }

        fn apc_end(&mut self) {
            self.ended += 1;
        }
    }

    #[derive(Default)]
    struct NullHandler;

    impl Handler for NullHandler {
        fn print(&mut self, _ch: char) {}
        fn execute(&mut self, _byte: u8) {}
        fn csi_dispatch(&mut self, _csi: Csi<'_>) {}
        fn esc_dispatch(&mut self, _esc: Esc<'_>) {}
    }

    pub fn cases() -> Vec<Case> {
        vec![
            Case {
                id: "t0::stream::print",
                run: stream_print,
            },
            Case {
                id: "t0::stream::simd_print_invalid_utf8",
                run: simd_print_invalid_utf8,
            },
            Case {
                id: "t0::stream::simd_complete_incomplete_utf8",
                run: simd_complete_incomplete_utf8,
            },
            Case {
                id: "t0::stream::ground_state_c0_controls_executed_not_printed",
                run: ground_state_c0_controls_executed_not_printed,
            },
            Case {
                id: "t0::stream::ground_state_utf8_decoded_c1_controls_ignored",
                run: ground_state_utf8_decoded_c1_controls_ignored,
            },
            Case {
                id: "t0::stream::cursor_right_cuf",
                run: cursor_right_cuf,
            },
            Case {
                id: "t0::stream::xtqmodkeys_query_modify_other_keys",
                run: xtqmodkeys_query_modify_other_keys,
            },
            Case {
                id: "t0::stream::dec_set_mode_and_reset_mode",
                run: dec_set_mode_and_reset_mode,
            },
            Case {
                id: "t0::stream::ansi_set_mode_and_reset_mode",
                run: ansi_set_mode_and_reset_mode,
            },
            Case {
                id: "t0::stream::decstr_dispatch",
                run: decstr_dispatch,
            },
            Case {
                id: "t0::stream::device_status_dispatch",
                run: device_status_dispatch,
            },
            Case {
                id: "t0::stream::decrqcra_dispatch",
                run: decrqcra_dispatch,
            },
            Case {
                id: "t0::stream::xtchecksum_dispatch",
                run: xtchecksum_dispatch,
            },
            Case {
                id: "t0::stream::decrqm_dispatch",
                run: decrqm_dispatch,
            },
            Case {
                id: "t0::stream::ansi_set_mode_and_reset_mode_unknown_value",
                run: ansi_set_mode_and_reset_mode_unknown_value,
            },
            Case {
                id: "t0::stream::restore_mode",
                run: restore_mode,
            },
            Case {
                id: "t0::stream::pop_kitty_keyboard_no_params_defaults_to_1",
                run: pop_kitty_keyboard_no_params_defaults_to_1,
            },
            Case {
                id: "t0::stream::decsca",
                run: decsca,
            },
            Case {
                id: "t0::stream::deced_decsed",
                run: deced_decsed,
            },
            Case {
                id: "t0::stream::decel_decsel",
                run: decel_decsel,
            },
            Case {
                id: "t0::stream::decscusr",
                run: decscusr,
            },
            Case {
                id: "t0::stream::decscusr_without_space",
                run: decscusr_without_space,
            },
            Case {
                id: "t0::stream::xtshiftescape",
                run: xtshiftescape,
            },
            Case {
                id: "t0::stream::change_window_title_with_invalid_utf8",
                run: change_window_title_with_invalid_utf8,
            },
            Case {
                id: "t0::stream::osc_52_large_payload_in_chunks",
                run: osc_52_large_payload_in_chunks,
            },
            Case {
                id: "t0::stream::osc_bulk_path_matches_per_byte_path",
                run: osc_bulk_path_matches_per_byte_path,
            },
            Case {
                id: "t0::stream::printable_ascii_with_c0_controls_matches_per_byte_path",
                run: printable_ascii_with_c0_controls_matches_per_byte_path,
            },
            Case {
                id: "t0::stream::insert_characters",
                run: insert_characters,
            },
            Case {
                id: "t0::stream::insert_characters_explicit_zero_clamps_to_1",
                run: insert_characters_explicit_zero_clamps_to_1,
            },
            Case {
                id: "t0::stream::decic_and_decdc",
                run: decic_and_decdc,
            },
            Case {
                id: "t0::stream::decbi_and_decfi",
                run: decbi_and_decfi,
            },
            Case {
                id: "t0::stream::scosc",
                run: scosc,
            },
            Case {
                id: "t0::stream::scorc",
                run: scorc,
            },
            Case {
                id: "t0::stream::too_many_csi_params",
                run: too_many_csi_params,
            },
            Case {
                id: "t0::stream::csi_param_too_long",
                run: csi_param_too_long,
            },
            Case {
                id: "t0::stream::send_report_with_csi_t",
                run: send_report_with_csi_t,
            },
            Case {
                id: "t0::stream::csi_8_t_resize_window",
                run: csi_8_t_resize_window,
            },
            Case {
                id: "t0::stream::invalid_csi_t",
                run: invalid_csi_t,
            },
            Case {
                id: "t0::stream::csi_t_push_title",
                run: csi_t_push_title,
            },
            Case {
                id: "t0::stream::csi_t_push_title_explicit_window",
                run: csi_t_push_title_explicit_window,
            },
            Case {
                id: "t0::stream::csi_t_push_title_explicit_icon",
                run: csi_t_push_title_explicit_icon,
            },
            Case {
                id: "t0::stream::csi_t_push_title_with_index",
                run: csi_t_push_title_with_index,
            },
            Case {
                id: "t0::stream::csi_t_pop_title",
                run: csi_t_pop_title,
            },
            Case {
                id: "t0::stream::csi_t_pop_title_explicit_window",
                run: csi_t_pop_title_explicit_window,
            },
            Case {
                id: "t0::stream::csi_t_pop_title_explicit_icon",
                run: csi_t_pop_title_explicit_icon,
            },
            Case {
                id: "t0::stream::csi_t_pop_title_with_index",
                run: csi_t_pop_title_with_index,
            },
            Case {
                id: "t0::stream::csi_w_clear_tab_stops",
                run: csi_w_clear_tab_stops,
            },
            Case {
                id: "t0::stream::csi_w_tab_set",
                run: csi_w_tab_set,
            },
            Case {
                id: "t0::stream::csi_question_w_reset_tab_stops",
                run: csi_question_w_reset_tab_stops,
            },
            Case {
                id: "t0::stream::sgr_17_plus_params_underline_color",
                run: sgr_17_plus_params_underline_color,
            },
            Case {
                id: "t0::stream::tab_clear_no_param_clears_current_stop",
                run: tab_clear_no_param_clears_current_stop,
            },
            Case {
                id: "t0::stream::tab_clear_overflowing_param",
                run: tab_clear_overflowing_param,
            },
            Case {
                id: "t0::stream::apc_bulk_slice",
                run: apc_bulk_slice,
            },
            Case {
                id: "t0::stream::apc_bulk_slice_c1_st",
                run: apc_bulk_slice_c1_st,
            },
            Case {
                id: "t0::stream::apc_bulk_slice_split_across_inputs",
                run: apc_bulk_slice_split_across_inputs,
            },
            Case {
                id: "t0::stream::apc_bulk_slice_keeps_c0_bytes_as_data",
                run: apc_bulk_slice_keeps_c0_bytes_as_data,
            },
            Case {
                id: "t0::stream::apc_aborted_by_can",
                run: apc_aborted_by_can,
            },
            Case {
                id: "t0::stream::apc_scalar_path_matches",
                run: apc_scalar_path_matches,
            },
            Case {
                id: "t0::stream::apc_vector_boundaries_match_scalar_path",
                run: apc_vector_boundaries_match_scalar_path,
            },
            Case {
                id: "t0::stream::next_slice_until_ground_stops_at_earliest_boundary",
                run: next_slice_until_ground_stops_at_earliest_boundary,
            },
            Case {
                id: "t0::stream::next_slice_until_ground_consumes_all_input_without_boundary",
                run: next_slice_until_ground_consumes_all_input_without_boundary,
            },
            Case {
                id: "t0::stream::next_slice_until_ground_handles_utf8_boundaries",
                run: next_slice_until_ground_handles_utf8_boundaries,
            },
            Case {
                id: "t0::stream::next_slice_until_ground_handles_aborts_and_bulk_strings",
                run: next_slice_until_ground_handles_aborts_and_bulk_strings,
            },
            Case {
                id: "t0::stream::next_slice_until_ground_tracks_only_consumed_prefix",
                run: next_slice_until_ground_tracks_only_consumed_prefix,
            },
            Case {
                id: "t0::stream::next_slice_until_every_apc_exit",
                run: next_slice_until_every_apc_exit,
            },
            Case {
                id: "t0::stream::next_slice_until_every_apc_exit_scalar_path",
                run: next_slice_until_every_apc_exit_scalar_path,
            },
            Case {
                id: "t0::stream::next_slice_until_apc_st_esc_leaves_next_byte",
                run: next_slice_until_apc_st_esc_leaves_next_byte,
            },
            Case {
                id: "t0::stream::next_slice_until_apc_introducers",
                run: next_slice_until_apc_introducers,
            },
            Case {
                id: "t0::stream::next_slice_until_stops_do_not_depend_on_split",
                run: next_slice_until_stops_do_not_depend_on_split,
            },
            Case {
                id: "t0::stream::next_slice_until_c1_introducer_inside_apc_dropped",
                run: next_slice_until_c1_introducer_inside_apc_dropped,
            },
            Case {
                id: "t0::stream::next_slice_until_combined_ground_and_apc_end",
                run: next_slice_until_combined_ground_and_apc_end,
            },
            Case {
                id: "t0::stream::next_slice_until_apc_start_with_ground_requested",
                run: next_slice_until_apc_start_with_ground_requested,
            },
            Case {
                id: "t0::stream::next_slice_until_every_osc_exit",
                run: next_slice_until_every_osc_exit,
            },
            Case {
                id: "t0::stream::next_slice_until_every_osc_exit_scalar_path",
                run: next_slice_until_every_osc_exit_scalar_path,
            },
            Case {
                id: "t0::stream::next_slice_until_osc_end_without_dispatch",
                run: next_slice_until_osc_end_without_dispatch,
            },
            Case {
                id: "t0::stream::next_slice_until_osc_st_esc_leaves_next_byte",
                run: next_slice_until_osc_st_esc_leaves_next_byte,
            },
            Case {
                id: "t0::stream::next_slice_until_every_dcs_exit",
                run: next_slice_until_every_dcs_exit,
            },
            Case {
                id: "t0::stream::next_slice_until_every_dcs_exit_scalar_path",
                run: next_slice_until_every_dcs_exit_scalar_path,
            },
            Case {
                id: "t0::stream::next_slice_until_dcs_header_restart_not_boundary",
                run: next_slice_until_dcs_header_restart_not_boundary,
            },
            Case {
                id: "t0::stream::next_slice_until_dcs_and_osc_introducers",
                run: next_slice_until_dcs_and_osc_introducers,
            },
            Case {
                id: "t0::stream::next_slice_until_osc_stops_do_not_depend_on_split",
                run: next_slice_until_osc_stops_do_not_depend_on_split,
            },
            Case {
                id: "t0::stream::next_slice_until_dcs_stops_do_not_depend_on_split",
                run: next_slice_until_dcs_stops_do_not_depend_on_split,
            },
            Case {
                id: "t0::stream::next_slice_until_string_end_also_string_start",
                run: next_slice_until_string_end_also_string_start,
            },
            Case {
                id: "t0::stream::next_slice_until_combined_ground_and_osc_end",
                run: next_slice_until_combined_ground_and_osc_end,
            },
            Case {
                id: "t0::stream::next_slice_until_differential_on_generated_streams",
                run: next_slice_until_differential_on_generated_streams,
            },
            Case {
                id: "t0::stream::next_slice_until_differential_on_fuzz_corpus",
                run: next_slice_until_differential_on_fuzz_corpus,
            },
            Case {
                id: "t0::stream::continuation_lifecycle",
                run: continuation_lifecycle,
            },
            Case {
                id: "t0::stream::continuation_suffixes_are_replay_safe",
                run: continuation_suffixes_are_replay_safe,
            },
            Case {
                id: "t0::stream::continuation_reconstructs_every_unfinished_vt_state",
                run: continuation_reconstructs_every_unfinished_vt_state,
            },
            Case {
                id: "t0::stream::continuation_chunking_independent_and_idempotent",
                run: continuation_chunking_independent_and_idempotent,
            },
            Case {
                id: "t0::stream::continuation_rebuilds_apc_handler_input",
                run: continuation_rebuilds_apc_handler_input,
            },
            Case {
                id: "t0::stream::continuation_cap_and_recovery",
                run: continuation_cap_and_recovery,
            },
            Case {
                id: "t0::stream::continuation_spans_multiple_bulk_feeds",
                run: continuation_spans_multiple_bulk_feeds,
            },
            Case {
                id: "t0::stream::continuation_exact_cap_and_large_unfinished_string",
                run: continuation_exact_cap_and_large_unfinished_string,
            },
            Case {
                id: "t0::stream::continuation_allocation_failure_recovers",
                run: continuation_allocation_failure_recovers,
            },
            Case {
                id: "t0::stream::continuation_every_byte_cuts_preserve_future_behavior",
                run: continuation_every_byte_cuts_preserve_future_behavior,
            },
        ]
    }

    // Ghostty: test "stream: print"
    fn stream_print() {
        let mut s = Stream::new();
        let mut h = PrintCollectHandler::default();
        s.feed(b"x", &mut h);
        assert_eq!(h.chars, vec![u32::from(b'x')]);
    }

    // Ghostty: test "simd: print invalid utf-8"
    fn simd_print_invalid_utf8() {
        let mut s = Stream::new();
        let mut h = PrintCollectHandler::default();
        s.feed(&[0xFF], &mut h);
        assert_eq!(h.chars, vec![0xFFFD]);
    }

    // Ghostty: test "simd: complete incomplete utf-8"
    fn simd_complete_incomplete_utf8() {
        let mut s = Stream::new();
        let mut h = PrintCollectHandler::default();
        s.feed(&[0xE0], &mut h);
        assert!(h.chars.is_empty());
        s.feed(&[0xA0], &mut h);
        assert!(h.chars.is_empty());
        s.feed(&[0x80], &mut h);
        assert_eq!(h.chars, vec![0x0800]);
    }

    // Ghostty: test "stream: ground state C0 controls are executed, not printed"
    fn ground_state_c0_controls_executed_not_printed() {
        for c in 0u8..0x20 {
            if c == 0x1B {
                continue;
            }

            // Byte-by-byte path.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                s.feed(b"A", &mut h);
                s.feed(&[c], &mut h);
                s.feed(b"B", &mut h);
                assert_eq!(h.chars, vec![u32::from(b'A'), u32::from(b'B')]);
                assert_eq!(h.execs, vec![c]);
            }

            // Batched path.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                s.feed(&[b'A', b'B', c, b'C', b'D'], &mut h);
                assert_eq!(
                    h.chars,
                    vec![
                        u32::from(b'A'),
                        u32::from(b'B'),
                        u32::from(b'C'),
                        u32::from(b'D')
                    ]
                );
                assert_eq!(h.execs, vec![c]);
            }

            // Long run exercising chunked printable scan around control.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                let mut input = [b'A'; 65];
                input[32] = c;
                s.feed(&input, &mut h);
                assert_eq!(h.chars.len(), 64);
                assert!(h.chars.iter().all(|&cp| cp == u32::from(b'A')));
                assert_eq!(h.execs, vec![c]);
            }
        }
    }

    // Ghostty: test "stream: ground state UTF-8-decoded C1 controls are ignored"
    fn ground_state_utf8_decoded_c1_controls_ignored() {
        for c in 0x80u8..0xA0 {
            let enc = [0xC2, c];

            // Byte-by-byte path.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                s.feed(b"A", &mut h);
                s.feed(&[enc[0]], &mut h);
                s.feed(&[enc[1]], &mut h);
                s.feed(b"B", &mut h);
                assert_eq!(h.chars, vec![u32::from(b'A'), u32::from(b'B')]);
                assert_eq!(h.csi_count, 0);
            }

            // Batched path.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                s.feed(&[b'A', b'B', enc[0], enc[1], b'C', b'D'], &mut h);
                assert_eq!(
                    h.chars,
                    vec![
                        u32::from(b'A'),
                        u32::from(b'B'),
                        u32::from(b'C'),
                        u32::from(b'D')
                    ]
                );
            }

            // Long run around C1 control.
            {
                let mut s = Stream::new();
                let mut h = PrintCollectHandler::default();
                let mut input = [b'A'; 66];
                input[32] = enc[0];
                input[33] = enc[1];
                s.feed(&input, &mut h);
                assert_eq!(h.chars.len(), 64);
                assert!(h.chars.iter().all(|&cp| cp == u32::from(b'A')));
            }
        }

        // U+00A0 (NBSP) must still print.
        {
            let mut s = Stream::new();
            let mut h = PrintCollectHandler::default();
            s.feed(&[0xC2, 0xA0], &mut h);
            assert_eq!(h.chars, vec![0xA0]);
        }

        // "Ü" (0xC3 0x9C) must still print.
        {
            let mut s = Stream::new();
            let mut h = PrintCollectHandler::default();
            s.feed("Ü".as_bytes(), &mut h);
            assert_eq!(h.chars, vec![0xDC]);
        }

        // Raw C1 byte is ill-formed UTF-8 and produces U+FFFD.
        {
            let mut s = Stream::new();
            let mut h = PrintCollectHandler::default();
            s.feed(&[0x9B], &mut h);
            assert_eq!(h.chars, vec![0xFFFD]);
        }
    }

    // Ghostty: test "stream: cursor right (CUF)"
    fn cursor_right_cuf() {
        #[derive(Default)]
        struct H {
            amount: u16,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::CursorRight(v) = action {
                    self.amount = v;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[C", &mut h);
        assert_eq!(h.amount, 1);

        s.feed(b"\x1b[5C", &mut h);
        assert_eq!(h.amount, 5);

        h.amount = 0;
        s.feed(b"\x1b[5;4C", &mut h);
        assert_eq!(h.amount, 0);

        h.amount = 0;
        s.feed(b"\x1b[?3C", &mut h);
        assert_eq!(h.amount, 0);
    }

    // Ghostty: test "stream: XTQMODKEYS query modifyOtherKeys (CSI ? 4 m)"
    fn xtqmodkeys_query_modify_other_keys() {
        #[derive(Default)]
        struct H {
            queries: u32,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::ModifyKeyQuery) {
                    self.queries += 1;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();

        s.feed(b"\x1b[?4m", &mut h);
        assert_eq!(h.queries, 1);

        s.feed(b"\x1b[?0m", &mut h);
        s.feed(b"\x1b[?1m", &mut h);
        s.feed(b"\x1b[?2m", &mut h);
        assert_eq!(h.queries, 1);

        s.feed(b"\x1b[?4;2m", &mut h);
        assert_eq!(h.queries, 1);
    }

    // Ghostty: test "stream: dec set mode (SM) and reset mode (RM)"
    fn dec_set_mode_and_reset_mode() {
        struct H {
            mode: Mode,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::SetMode(m) => self.mode = m,
                    Action::ResetMode(_) => self.mode = Mode::CursorKeys,
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H {
            mode: Mode::CursorKeys,
        };
        s.feed(b"\x1b[?6h", &mut h);
        assert_eq!(h.mode, Mode::Origin);

        s.feed(b"\x1b[?6l", &mut h);
        assert_eq!(h.mode, Mode::CursorKeys);

        h.mode = Mode::CursorKeys;
        s.feed(b"\x1b[6 h", &mut h);
        assert_eq!(h.mode, Mode::CursorKeys);
    }

    // Ghostty: test "stream: ansi set mode (SM) and reset mode (RM)"
    fn ansi_set_mode_and_reset_mode() {
        #[derive(Default)]
        struct H {
            mode: Option<Mode>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::SetMode(m) => self.mode = Some(m),
                    Action::ResetMode(_) => self.mode = None,
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[4h", &mut h);
        assert_eq!(h.mode, Some(Mode::Insert));

        s.feed(b"\x1b[4l", &mut h);
        assert_eq!(h.mode, None);

        h.mode = None;
        s.feed(b"\x1b[>5h", &mut h);
        assert_eq!(h.mode, None);
    }

    // Ghostty: test "stream: DECSTR dispatch"
    fn decstr_dispatch() {
        #[derive(Default)]
        struct H {
            calls: usize,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::SoftReset) {
                    self.calls += 1;
                }
            }
        }

        let cases: &[(&[u8], usize)] = &[
            (b"\x1b[!p", 1),
            (b"\x1b[1!p", 0),
            (b"\x1b[?!p", 0),
            (b"\x1b[$p", 0),
        ];
        for &(input, expected) in cases {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(input, &mut h);
            assert_eq!(h.calls, expected, "input={input:?}");
        }
    }

    // Ghostty: test "stream: device status dispatch"
    fn device_status_dispatch() {
        #[derive(Default)]
        struct H {
            calls: usize,
            value: Option<DeviceStatus>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::DeviceStatus(v) = action {
                    self.calls += 1;
                    self.value = Some(v);
                }
            }
        }

        let cases: &[(&[u8], Option<DeviceStatus>)] = &[
            (
                b"\x1b[5n",
                Some(DeviceStatus {
                    request: DeviceStatusRequest::OperatingStatus,
                    id: 0,
                }),
            ),
            (
                b"\x1b[?26n",
                Some(DeviceStatus {
                    request: DeviceStatusRequest::KeyboardStatus,
                    id: 0,
                }),
            ),
            (
                b"\x1b[?63;123n",
                Some(DeviceStatus {
                    request: DeviceStatusRequest::MemoryChecksum,
                    id: 123,
                }),
            ),
            (
                b"\x1b[?63n",
                Some(DeviceStatus {
                    request: DeviceStatusRequest::MemoryChecksum,
                    id: 0,
                }),
            ),
            (b"\x1b[?26;1n", None),
            (b"\x1b[?63;1;2n", None),
            (b"\x1b[n", None),
            (b"\x1b[?64n", None),
        ];

        for &(input, expected) in cases {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(input, &mut h);
            assert_eq!(h.calls, usize::from(expected.is_some()), "input={input:?}");
            assert_eq!(h.value, expected, "input={input:?}");
        }
    }

    // Ghostty: test "stream: DECRQCRA dispatch"
    fn decrqcra_dispatch() {
        #[derive(Default)]
        struct H {
            calls: usize,
            req: Option<XtChecksumRequest>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::RequestXtChecksum(req) = action {
                    self.calls += 1;
                    self.req = Some(req);
                }
            }
        }

        let cases: &[(&[u8], Option<XtChecksumRequest>)] = &[
            (
                b"\x1b[7;1;2;3;4;5*y",
                Some(XtChecksumRequest {
                    id: 7,
                    top: 2,
                    left: 3,
                    bottom: 4,
                    right: 5,
                }),
            ),
            (
                b"\x1b[7*y",
                Some(XtChecksumRequest {
                    id: 7,
                    ..XtChecksumRequest::default()
                }),
            ),
            (b"\x1b[*y", Some(XtChecksumRequest::default())),
            (
                b"\x1b[1;1;2;3*y",
                Some(XtChecksumRequest {
                    id: 1,
                    top: 2,
                    left: 3,
                    bottom: 0,
                    right: 0,
                }),
            ),
            (b"\x1b[1;1;1;1;1;1;1*y", None),
            (b"\x1b[1;1;1;1;1;1y", None),
            (b"\x1b[1;1;1;1;1;1\"y", None),
        ];

        for &(input, expected) in cases {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(input, &mut h);
            if let Some(req) = expected {
                assert_eq!(h.calls, 1, "input={input:?}");
                assert_eq!(h.req, Some(req), "input={input:?}");
            } else {
                assert_eq!(h.calls, 0, "input={input:?}");
            }
        }
    }

    // Ghostty: test "stream: XTCHECKSUM dispatch"
    fn xtchecksum_dispatch() {
        #[derive(Default)]
        struct H {
            calls: usize,
            flags: Option<XtChecksumFlags>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::XtChecksumExtension(flags) = action {
                    self.calls += 1;
                    self.flags = Some(flags);
                }
            }
        }

        let cases: &[(&[u8], Option<XtChecksumFlags>)] = &[
            (b"\x1b[#y", Some(XtChecksumFlags::default())),
            (b"\x1b[0#y", Some(XtChecksumFlags::default())),
            (
                b"\x1b[5#y",
                Some(XtChecksumFlags {
                    positive: true,
                    no_trim: true,
                    ..XtChecksumFlags::default()
                }),
            ),
            (
                b"\x1b[48#y",
                Some(XtChecksumFlags {
                    full: true,
                    ..XtChecksumFlags::default()
                }),
            ),
            (b"\x1b[1;2#y", None),
        ];

        for &(input, expected) in cases {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(input, &mut h);
            if let Some(flags) = expected {
                assert_eq!(h.calls, 1, "input={input:?}");
                assert_eq!(h.flags, Some(flags), "input={input:?}");
            } else {
                assert_eq!(h.calls, 0, "input={input:?}");
            }
        }
    }

    // Ghostty: test "stream: DECRQM dispatch"
    fn decrqm_dispatch() {
        #[derive(Default)]
        struct H {
            calls: usize,
            mode: Option<Mode>,
            raw: Option<RawMode>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::RequestMode(m) => {
                        self.calls += 1;
                        self.mode = Some(m);
                    }
                    Action::RequestModeUnknown(raw) => {
                        self.calls += 1;
                        self.raw = Some(raw);
                    }
                    _ => {}
                }
            }
        }

        let cases: &[(&[u8], Option<Mode>, Option<RawMode>)] = &[
            (b"\x1b[4$p", Some(Mode::Insert), None),
            (b"\x1b[?4$p", Some(Mode::SlowScroll), None),
            (
                b"\x1b[9999$p",
                None,
                Some(RawMode {
                    mode: 9999,
                    ansi: true,
                }),
            ),
            (
                b"\x1b[?9999$p",
                None,
                Some(RawMode {
                    mode: 9999,
                    ansi: false,
                }),
            ),
            (b"\x1b[4p", None, None),
            (b"\x1b[?4p", None, None),
            (b"\x1b[4!p", None, None),
            (b"\x1b[4 p", None, None),
            (b"\x1b[>4$p", None, None),
            (b"\x1b[?4!p", None, None),
            (b"\x1b[$p", None, None),
            (b"\x1b[?$p", None, None),
            (b"\x1b[4;20$p", None, None),
            (b"\x1b[?4;7$p", None, None),
            (b"\x1b[4:20$p", None, None),
        ];

        for &(input, mode, raw) in cases {
            for split in 0..=input.len() {
                let mut s = ActionStream::new();
                let mut h = H::default();
                s.feed(&input[..split], &mut h);
                if split < input.len() {
                    assert_eq!(h.calls, 0, "input={input:?} split={split}");
                }
                s.feed(&input[split..], &mut h);
                let expected_calls = usize::from(mode.is_some() || raw.is_some());
                assert_eq!(h.calls, expected_calls, "input={input:?} split={split}");
                assert_eq!(h.mode, mode, "input={input:?} split={split}");
                assert_eq!(h.raw, raw, "input={input:?} split={split}");
            }
        }
    }

    // Ghostty: test "stream: ansi set mode (SM) and reset mode (RM) with unknown value"
    fn ansi_set_mode_and_reset_mode_unknown_value() {
        #[derive(Default)]
        struct H {
            mode: Option<Mode>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::SetMode(m) => self.mode = Some(m),
                    Action::ResetMode(_) => self.mode = None,
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[6h", &mut h);
        assert_eq!(h.mode, None);

        s.feed(b"\x1b[6l", &mut h);
        assert_eq!(h.mode, None);
    }

    // Ghostty: test "stream: restore mode"
    fn restore_mode() {
        #[derive(Default)]
        struct H {
            called: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::TopAndBottomMargin(_)) {
                    self.called = true;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[?42r" {
            s.feed_byte(b, &mut h);
        }
        assert!(!h.called);
    }

    // Ghostty: test "stream: pop kitty keyboard with no params defaults to 1"
    fn pop_kitty_keyboard_no_params_defaults_to_1() {
        #[derive(Default)]
        struct H {
            n: u16,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::KittyKeyboardPop(n) = action {
                    self.n = n;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[<u" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.n, 1);
    }

    // Ghostty: test "stream: DECSCA"
    fn decsca() {
        #[derive(Default)]
        struct H {
            v: Option<ProtectedMode>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::ProtectedModeOff => self.v = Some(ProtectedMode::Off),
                    Action::ProtectedModeIso => self.v = Some(ProtectedMode::Iso),
                    Action::ProtectedModeDec => self.v = Some(ProtectedMode::Dec),
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[\"q" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.v, Some(ProtectedMode::Off));

        for &b in b"\x1b[0\"q" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.v, Some(ProtectedMode::Off));

        for &b in b"\x1b[2\"q" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.v, Some(ProtectedMode::Off));

        for &b in b"\x1b[1\"q" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.v, Some(ProtectedMode::Dec));
    }

    // Ghostty: test "stream: DECED, DECSED"
    fn deced_decsed() {
        #[derive(Default)]
        struct H {
            mode: Option<EraseDisplay>,
            protected: Option<bool>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::EraseDisplayBelow { protected } => {
                        self.mode = Some(EraseDisplay::Below);
                        self.protected = Some(protected);
                    }
                    Action::EraseDisplayAbove { protected } => {
                        self.mode = Some(EraseDisplay::Above);
                        self.protected = Some(protected);
                    }
                    Action::EraseDisplayComplete { protected } => {
                        self.mode = Some(EraseDisplay::Complete);
                        self.protected = Some(protected);
                    }
                    Action::EraseDisplayScrollback { protected } => {
                        self.mode = Some(EraseDisplay::Scrollback);
                        self.protected = Some(protected);
                    }
                    Action::EraseDisplayScrollComplete { protected } => {
                        self.mode = Some(EraseDisplay::ScrollComplete);
                        self.protected = Some(protected);
                    }
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        let seqs: &[(&[u8], EraseDisplay, bool)] = &[
            (b"\x1b[?J", EraseDisplay::Below, true),
            (b"\x1b[?0J", EraseDisplay::Below, true),
            (b"\x1b[?1J", EraseDisplay::Above, true),
            (b"\x1b[?2J", EraseDisplay::Complete, true),
            (b"\x1b[?3J", EraseDisplay::Scrollback, true),
            (b"\x1b[J", EraseDisplay::Below, false),
            (b"\x1b[0J", EraseDisplay::Below, false),
            (b"\x1b[1J", EraseDisplay::Above, false),
            (b"\x1b[2J", EraseDisplay::Complete, false),
            (b"\x1b[3J", EraseDisplay::Scrollback, false),
            // Invalid and ignored; previous state retained
            (b"\x1b[>0J", EraseDisplay::Scrollback, false),
        ];
        for &(input, mode, protected) in seqs {
            for &b in input {
                s.feed_byte(b, &mut h);
            }
            assert_eq!(h.mode, Some(mode), "input={input:?}");
            assert_eq!(h.protected, Some(protected), "input={input:?}");
        }
    }

    // Ghostty: test "stream: DECEL, DECSEL"
    fn decel_decsel() {
        #[derive(Default)]
        struct H {
            mode: Option<EraseLine>,
            protected: Option<bool>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::EraseLineRight { protected } => {
                        self.mode = Some(EraseLine::Right);
                        self.protected = Some(protected);
                    }
                    Action::EraseLineLeft { protected } => {
                        self.mode = Some(EraseLine::Left);
                        self.protected = Some(protected);
                    }
                    Action::EraseLineComplete { protected } => {
                        self.mode = Some(EraseLine::Complete);
                        self.protected = Some(protected);
                    }
                    Action::EraseLineRightUnlessPendingWrap { protected } => {
                        self.mode = Some(EraseLine::RightUnlessPendingWrap);
                        self.protected = Some(protected);
                    }
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        let seqs: &[(&[u8], EraseLine, bool)] = &[
            (b"\x1b[?K", EraseLine::Right, true),
            (b"\x1b[?0K", EraseLine::Right, true),
            (b"\x1b[?1K", EraseLine::Left, true),
            (b"\x1b[?2K", EraseLine::Complete, true),
            (b"\x1b[K", EraseLine::Right, false),
            (b"\x1b[0K", EraseLine::Right, false),
            (b"\x1b[1K", EraseLine::Left, false),
            (b"\x1b[2K", EraseLine::Complete, false),
            // Invalid and ignored; previous state retained
            (b"\x1b[<1K", EraseLine::Complete, false),
        ];
        for &(input, mode, protected) in seqs {
            for &b in input {
                s.feed_byte(b, &mut h);
            }
            assert_eq!(h.mode, Some(mode), "input={input:?}");
            assert_eq!(h.protected, Some(protected), "input={input:?}");
        }
    }

    // Ghostty: test "stream: DECSCUSR"
    fn decscusr() {
        #[derive(Default)]
        struct H {
            style: Option<CursorStyle>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::CursorStyle(st) = action {
                    self.style = Some(st);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[ q", &mut h);
        assert_eq!(h.style, Some(CursorStyle::Default));

        s.feed(b"\x1b[1 q", &mut h);
        assert_eq!(h.style, Some(CursorStyle::BlinkingBlock));

        s.feed(b"\x1b[?0 q", &mut h);
        assert_eq!(h.style, Some(CursorStyle::BlinkingBlock));
    }

    // Ghostty: test "stream: DECSCUSR without space"
    fn decscusr_without_space() {
        #[derive(Default)]
        struct H {
            style: Option<CursorStyle>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::CursorStyle(st) = action {
                    self.style = Some(st);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[q", &mut h);
        assert_eq!(h.style, None);

        s.feed(b"\x1b[1q", &mut h);
        assert_eq!(h.style, None);
    }

    // Ghostty: test "stream: XTSHIFTESCAPE"
    fn xtshiftescape() {
        #[derive(Default)]
        struct H {
            escape: Option<bool>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::MouseShiftCapture(v) = action {
                    self.escape = Some(v);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[>2s", &mut h);
        assert_eq!(h.escape, None);

        s.feed(b"\x1b[>s", &mut h);
        assert_eq!(h.escape, Some(false));

        s.feed(b"\x1b[>0s", &mut h);
        assert_eq!(h.escape, Some(false));

        s.feed(b"\x1b[>1s", &mut h);
        assert_eq!(h.escape, Some(true));

        s.feed(b"\x1b[1 s", &mut h);
        assert_eq!(h.escape, Some(true));
    }

    // Ghostty: test "stream: change window title with invalid utf-8"
    fn change_window_title_with_invalid_utf8() {
        #[derive(Default)]
        struct H {
            seen: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::WindowTitle(_)) {
                    self.seen = true;
                }
            }
        }

        {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(b"\x1b]2;abc\x1b\\", &mut h);
            assert!(h.seen);
        }
        {
            let mut s = ActionStream::new();
            let mut h = H::default();
            s.feed(b"\x1b]2;abc\xc0\x1b\\", &mut h);
            assert!(!h.seen);
        }
    }

    // Ghostty: test "stream: osc 52 large payload in chunks"
    fn osc_52_large_payload_in_chunks() {
        #[derive(Default)]
        struct H {
            data: Vec<u8>,
            kind: u8,
            terminator: Option<Terminator>,
            count: usize,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::ClipboardContents {
                    kind,
                    data,
                    terminator,
                } = action
                {
                    self.count += 1;
                    self.kind = kind;
                    self.terminator = Some(terminator);
                    self.data.extend_from_slice(data);
                }
            }
        }

        let prefix = b"\x1b]52;c;";
        let payload_len = 150_000usize;
        let mut input = Vec::with_capacity(prefix.len() + payload_len + 2);
        input.extend_from_slice(prefix);
        for i in 0..payload_len {
            input.push(b'A' + (i % 26) as u8);
        }
        input.extend_from_slice(b"\x1b\\");

        let mut s = ActionStream::new();
        let mut h = H::default();
        let mut i = 0;
        while i < input.len() {
            let end = (i + 4093).min(input.len());
            s.feed(&input[i..end], &mut h);
            i = end;
        }

        assert_eq!(h.count, 1);
        assert_eq!(h.kind, b'c');
        assert_eq!(h.terminator, Some(Terminator::St));
        assert_eq!(
            h.data.as_slice(),
            &input[prefix.len()..prefix.len() + payload_len]
        );
    }

    // Ghostty: test "stream: osc bulk path matches per-byte path"
    fn osc_bulk_path_matches_per_byte_path() {
        #[derive(Default)]
        struct H {
            journal: String,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::ClipboardContents {
                        kind,
                        data,
                        terminator,
                    } => {
                        let t = match terminator {
                            Terminator::St => "st",
                            Terminator::Bel => "bel",
                        };
                        let _ = writeln!(
                            self.journal,
                            "clip kind={} term={t} data={}",
                            kind as char,
                            String::from_utf8_lossy(data)
                        );
                    }
                    Action::KittyClipboard {
                        metadata, payload, ..
                    } => {
                        let _ = writeln!(
                            self.journal,
                            "kitty meta={} payload={:?}",
                            String::from_utf8_lossy(metadata),
                            payload.map(|p| String::from_utf8_lossy(p).into_owned())
                        );
                    }
                    Action::WindowTitle(title) => {
                        let _ = writeln!(self.journal, "title {title}");
                    }
                    Action::Print(ch) => {
                        let _ = writeln!(self.journal, "print {ch}");
                    }
                    Action::PrintAscii(bytes) => {
                        for &b in bytes {
                            let _ = writeln!(self.journal, "print {}", b as char);
                        }
                    }
                    Action::PrintUtf8(s) => {
                        for ch in s.chars() {
                            if !(0x80..=0x9F).contains(&(ch as u32)) {
                                let _ = writeln!(self.journal, "print {ch}");
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut long_52 = Vec::with_capacity(3016);
        long_52.extend_from_slice(b"\x1b]52;c;");
        long_52.resize(long_52.len() + 3000, b'y');
        long_52.extend_from_slice(b"\x1b\\");

        let mut long_title = Vec::with_capacity(3010);
        long_title.extend_from_slice(b"\x1b]0;");
        long_title.resize(long_title.len() + 3000, b'x');
        long_title.push(0x07);

        let cases: Vec<&[u8]> = vec![
            b"\x1b]52;c;aGVsbG8=\x1b\\",
            b"\x1b]52;c;aGVsbG8=\x07",
            b"\x1b]52;;aGVsbG8=\x07",
            b"\x1b]52;c;aGVs\x01bG8=\x07",
            b"\x1b]52;c;aGVsbG8=\x18",
            b"\x1b]52;c;aGVsbG8=\x1a",
            b"\x1b]0;ab\x9ccd\x07",
            b"\x1b]0;a title\x07x",
            b"\x1b]2;another title\x1b\\\x1b]0;t2\x07",
            b"\x1b]5522;type=write;aGVsbG8=\x1b\\",
            b"\x1b]999;junk\x07",
            &long_52,
            &long_title,
        ];

        for case in cases {
            let mut ref_s = ActionStream::new();
            let mut ref_h = H::default();
            for &b in case {
                ref_s.feed_byte(b, &mut ref_h);
            }

            {
                let mut s = ActionStream::new();
                let mut h = H::default();
                s.feed(case, &mut h);
                assert_eq!(h.journal, ref_h.journal, "whole slice mismatch");
            }

            for split in 0..=case.len() {
                let mut s = ActionStream::new();
                let mut h = H::default();
                s.feed(&case[..split], &mut h);
                s.feed(&case[split..], &mut h);
                assert_eq!(h.journal, ref_h.journal, "mismatch at split {split}");
            }
        }
    }

    // Ghostty: test "stream: printable ASCII with C0 controls matches per-byte path"
    fn printable_ascii_with_c0_controls_matches_per_byte_path() {
        #[derive(Default)]
        struct JournalHandler {
            journal: String,
            ascii_slices: usize,
            wrong_hint: bool,
        }

        impl Handler for JournalHandler {
            fn print(&mut self, ch: char) {
                let _ = writeln!(self.journal, "print {:x}", ch as u32);
            }

            fn print_ascii(&mut self, bytes: &[u8]) {
                self.ascii_slices += 1;
                for &cp in bytes {
                    if !(0x20..=0x7F).contains(&cp) {
                        self.wrong_hint = true;
                    }
                    let _ = writeln!(self.journal, "print {cp:x}");
                }
            }

            fn execute(&mut self, byte: u8) {
                match byte {
                    0x07 => self.journal.push_str("bell\n"),
                    0x08 => self.journal.push_str("bs\n"),
                    0x09 => self.journal.push_str("ht 1\n"),
                    0x0A => self.journal.push_str("lf\n"),
                    0x0D => self.journal.push_str("cr\n"),
                    _ => {}
                }
            }

            fn csi_dispatch(&mut self, csi: Csi<'_>) {
                if csi.final_byte == b'm' {
                    self.journal.push_str("sgr\n");
                }
            }

            fn esc_dispatch(&mut self, _esc: Esc<'_>) {}
        }

        let mut input = vec![0u8; 4096 * 2 + 64];
        for (i, b) in input.iter_mut().enumerate() {
            *b = 0x20 + (i % 0x60) as u8;
        }
        let len = input.len();
        let c0s: &[(usize, &[u8])] = &[
            (0, b"\x07"),
            (1, b"\x08"),
            (15, b"\t"),
            (16, b"\r\n"),
            (31, b"\n"),
            (33, b"\r"),
            (63, b"\x07"),
            (64, b"\x08"),
            (100, b"\r\x1b[m"),
            (200, b"\n\xc3\xa9"),
            (4094, b"\r\n"),
            (4096, b"\t"),
            (4097, b"\n"),
            (4096 * 2 - 1, b"\r"),
            (len - 1, b"\n"),
        ];
        for &(pos, seq) in c0s {
            input[pos..pos + seq.len()].copy_from_slice(seq);
        }

        let mut ref_stream = Stream::new();
        let mut ref_h = JournalHandler::default();
        for &b in &input {
            ref_stream.feed(&[b], &mut ref_h);
        }

        let mut splits = Vec::with_capacity(c0s.len() * 3 + 1);
        splits.push(input.len());
        for &(pos, _) in c0s {
            for d in 0..3 {
                splits.push(input.len().min((pos + d).saturating_sub(1)));
            }
        }
        for split in splits {
            let mut s = Stream::new();
            let mut h = JournalHandler::default();
            s.feed(&input[..split], &mut h);
            s.feed(&input[split..], &mut h);
            assert!(h.ascii_slices > 0);
            assert!(!h.wrong_hint);
            assert_eq!(h.journal, ref_h.journal, "mismatch at split {split}");
        }
    }

    // Ghostty: test "stream: insert characters"
    fn insert_characters() {
        #[derive(Default)]
        struct H {
            called: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::InsertBlanks(_)) {
                    self.called = true;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[42@" {
            s.feed_byte(b, &mut h);
        }
        assert!(h.called);

        h.called = false;
        for &b in b"\x1b[?42@" {
            s.feed_byte(b, &mut h);
        }
        assert!(!h.called);
    }

    // Ghostty: test "stream: insert characters explicit zero clamps to 1"
    fn insert_characters_explicit_zero_clamps_to_1() {
        #[derive(Default)]
        struct H {
            value: Option<usize>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::InsertBlanks(v) = action {
                    self.value = Some(v);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[0@" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.value, Some(1));
    }

    // Ghostty: test "stream: DECIC and DECDC"
    fn decic_and_decdc() {
        #[derive(Default)]
        struct H {
            insert: Option<usize>,
            delete: Option<usize>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::InsertColumns(v) => self.insert = Some(v),
                    Action::DeleteColumns(v) => self.delete = Some(v),
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b['}" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.insert, Some(1));
        for &b in b"\x1b[3'}" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.insert, Some(3));
        for &b in b"\x1b[0'~" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.delete, Some(1));
        for &b in b"\x1b[5'~" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.delete, Some(5));

        h = H::default();
        for &b in b"\x1b[3}\x1b[3~" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.insert, None);
        assert_eq!(h.delete, None);
    }

    // Ghostty: test "stream: DECBI and DECFI"
    fn decbi_and_decfi() {
        #[derive(Default)]
        struct H {
            back: usize,
            forward: usize,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::BackIndex => self.back += 1,
                    Action::ForwardIndex => self.forward += 1,
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b6\x1b9\x1b9" {
            s.feed_byte(b, &mut h);
        }
        assert_eq!(h.back, 1);
        assert_eq!(h.forward, 2);
    }

    // Ghostty: test "stream: SCOSC"
    fn scosc() {
        #[derive(Default)]
        struct H {
            called: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::LeftAndRightMargin(_) => panic!("bad: unexpected DECSLRM"),
                    Action::LeftAndRightMarginAmbiguous => self.called = true,
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[s" {
            s.feed_byte(b, &mut h);
        }
        assert!(h.called);
    }

    // Ghostty: test "stream: SCORC"
    fn scorc() {
        #[derive(Default)]
        struct H {
            called: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::RestoreCursor) {
                    self.called = true;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        for &b in b"\x1b[u" {
            s.feed_byte(b, &mut h);
        }
        assert!(h.called);
    }

    // Ghostty: test "stream: too many csi params"
    fn too_many_csi_params() {
        struct H;
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::CursorRight(_)) {
                    panic!("unexpected CursorRight on too many CSI params");
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H;
        s.feed(b"\x1b[1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1C", &mut h);
    }

    // Ghostty: test "stream: csi param too long"
    fn csi_param_too_long() {
        let mut s = Stream::new();
        let mut h = NullHandler;
        s.feed(
            b"\x1b[1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111C",
            &mut h,
        );
        assert!(s.is_ground());
    }

    // Ghostty: test "stream: send report with CSI t"
    fn send_report_with_csi_t() {
        #[derive(Default)]
        struct H {
            style: Option<SizeReportStyle>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::SizeReport(st) = action {
                    self.style = Some(st);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();

        s.feed(b"\x1b[14t", &mut h);
        assert_eq!(h.style, Some(SizeReportStyle::Csi14T));

        s.feed(b"\x1b[16t", &mut h);
        assert_eq!(h.style, Some(SizeReportStyle::Csi16T));

        s.feed(b"\x1b[18t", &mut h);
        assert_eq!(h.style, Some(SizeReportStyle::Csi18T));

        s.feed(b"\x1b[19t", &mut h);
        assert_eq!(h.style, Some(SizeReportStyle::Csi19T));

        s.feed(b"\x1b[21t", &mut h);
        assert_eq!(h.style, Some(SizeReportStyle::Csi21T));
    }

    // Ghostty: test "stream: CSI 8 t resize window"
    fn csi_8_t_resize_window() {
        #[derive(Default)]
        struct H {
            size: Option<ResizeWindow>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::ResizeWindow(sz) = action {
                    self.size = Some(sz);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();

        s.feed(b"\x1b[8;40;120t", &mut h);
        assert_eq!(
            h.size,
            Some(ResizeWindow {
                rows: 40,
                columns: 120
            })
        );

        s.feed(b"\x1b[8;;100t", &mut h);
        assert_eq!(
            h.size,
            Some(ResizeWindow {
                rows: 0,
                columns: 100
            })
        );

        s.feed(b"\x1b[8;30t", &mut h);
        assert_eq!(
            h.size,
            Some(ResizeWindow {
                rows: 30,
                columns: 0
            })
        );

        s.feed(b"\x1b[8t", &mut h);
        assert_eq!(
            h.size,
            Some(ResizeWindow {
                rows: 0,
                columns: 0
            })
        );

        h.size = None;
        s.feed(b"\x1b[8;30;100;1t", &mut h);
        assert_eq!(h.size, None);
    }

    // Ghostty: test "stream: invalid CSI t"
    fn invalid_csi_t() {
        #[derive(Default)]
        struct H {
            style: Option<SizeReportStyle>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, _action: Action<'_>) {}
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[19t", &mut h);
        assert_eq!(h.style, None);
    }

    // Ghostty: test "stream: CSI t push title"
    fn csi_t_push_title() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePush(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[22;0t", &mut h);
        assert_eq!(h.index, Some(0));
    }

    // Ghostty: test "stream: CSI t push title with explicit window"
    fn csi_t_push_title_explicit_window() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePush(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[22;2t", &mut h);
        assert_eq!(h.index, Some(0));
    }

    // Ghostty: test "stream: CSI t push title with explicit icon"
    fn csi_t_push_title_explicit_icon() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePush(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[22;1t", &mut h);
        assert_eq!(h.index, None);
    }

    // Ghostty: test "stream: CSI t push title with index"
    fn csi_t_push_title_with_index() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePush(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[22;0;5t", &mut h);
        assert_eq!(h.index, Some(5));
    }

    // Ghostty: test "stream: CSI t pop title"
    fn csi_t_pop_title() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePop(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[23;0t", &mut h);
        assert_eq!(h.index, Some(0));
    }

    // Ghostty: test "stream: CSI t pop title with explicit window"
    fn csi_t_pop_title_explicit_window() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePop(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[23;2t", &mut h);
        assert_eq!(h.index, Some(0));
    }

    // Ghostty: test "stream: CSI t pop title with explicit icon"
    fn csi_t_pop_title_explicit_icon() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePop(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[23;1t", &mut h);
        assert_eq!(h.index, None);
    }

    // Ghostty: test "stream: CSI t pop title with index"
    fn csi_t_pop_title_with_index() {
        #[derive(Default)]
        struct H {
            index: Option<u16>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::TitlePop(idx) = action {
                    self.index = Some(idx);
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[23;0;5t", &mut h);
        assert_eq!(h.index, Some(5));
    }

    // Ghostty: test "stream CSI W clear tab stops"
    fn csi_w_clear_tab_stops() {
        #[derive(Default)]
        struct H {
            last: Option<&'static str>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                self.last = match action {
                    Action::TabClearCurrent => Some("tab_clear_current"),
                    Action::TabClearAll => Some("tab_clear_all"),
                    _ => Some("other"),
                };
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[2W", &mut h);
        assert_eq!(h.last, Some("tab_clear_current"));

        s.feed(b"\x1b[5W", &mut h);
        assert_eq!(h.last, Some("tab_clear_all"));
    }

    // Ghostty: test "stream CSI W tab set"
    fn csi_w_tab_set() {
        #[derive(Default)]
        struct H {
            last: Option<&'static str>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                self.last = match action {
                    Action::TabSet => Some("tab_set"),
                    _ => Some("other"),
                };
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();

        s.feed(b"\x1b[W", &mut h);
        assert_eq!(h.last, Some("tab_set"));

        h.last = None;
        s.feed(b"\x1b[0W", &mut h);
        assert_eq!(h.last, Some("tab_set"));

        h.last = None;
        s.feed(b"\x1b[>W", &mut h);
        assert_eq!(h.last, None);

        h.last = None;
        s.feed(b"\x1b[99W", &mut h);
        assert_eq!(h.last, None);
    }

    // Ghostty: test "stream CSI ? W reset tab stops"
    fn csi_question_w_reset_tab_stops() {
        #[derive(Default)]
        struct H {
            last: Option<&'static str>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                self.last = match action {
                    Action::TabReset => Some("tab_reset"),
                    _ => Some("other"),
                };
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();

        s.feed(b"\x1b[?2W", &mut h);
        assert_eq!(h.last, None);

        s.feed(b"\x1b[?5W", &mut h);
        assert_eq!(h.last, Some("tab_reset"));

        h.last = None;
        s.feed(b"\x1b[?1;2;3W", &mut h);
        assert_eq!(h.last, None);
    }

    // Ghostty: test "stream: SGR with 17+ parameters for underline color"
    fn sgr_17_plus_params_underline_color() {
        #[derive(Default)]
        struct H {
            attrs: usize,
            last_is_unset: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if let Action::SetAttributes(sgr) = action {
                    let mut p = sgr.parser();
                    while let Some(attr) = p.next_attr() {
                        self.attrs += 1;
                        self.last_is_unset = attr == Attribute::Unset;
                    }
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(
            b"\x1b[4:3;38;2;51;51;51;48;2;170;170;170;58;2;255;97;136;0m",
            &mut h,
        );
        assert_eq!(h.attrs, 5);
        assert!(h.last_is_unset);
    }

    // Ghostty: test "stream: tab clear with no param clears the current stop"
    fn tab_clear_no_param_clears_current_stop() {
        #[derive(Default)]
        struct H {
            last: Option<&'static str>,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                match action {
                    Action::TabClearCurrent => self.last = Some("tab_clear_current"),
                    Action::TabClearAll => self.last = Some("tab_clear_all"),
                    _ => {}
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[g", &mut h);
        assert_eq!(h.last, Some("tab_clear_current"));

        h.last = None;
        s.feed(b"\x1b[0g", &mut h);
        assert_eq!(h.last, Some("tab_clear_current"));

        h.last = None;
        s.feed(b"\x1b[3g", &mut h);
        assert_eq!(h.last, Some("tab_clear_all"));
    }

    // Ghostty: test "stream: tab clear with overflowing param"
    fn tab_clear_overflowing_param() {
        #[derive(Default)]
        struct H {
            called: bool,
        }
        impl ActionHandler for H {
            fn handle(&mut self, action: Action<'_>) {
                if matches!(action, Action::TabClearCurrent | Action::TabClearAll) {
                    self.called = true;
                }
            }
        }

        let mut s = ActionStream::new();
        let mut h = H::default();
        s.feed(b"\x1b[388888888888888888888888888888888888g\x1b[0m", &mut h);
        assert!(!h.called);
    }

    // Ghostty: test "stream: apc bulk slice"
    fn apc_bulk_slice() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        s.feed(b"\x1b_Gf=24,s=10,v=20;aGVsbG8=\x1b\\", &mut h);
        assert_eq!(h.started, 1);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gf=24,s=10,v=20;aGVsbG8=");
    }

    // Ghostty: test "stream: apc bulk slice C1 ST"
    fn apc_bulk_slice_c1_st() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        s.feed(b"\x1b_Gpayload\x9c", &mut h);
        assert_eq!(h.started, 1);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gpayload");
    }

    // Ghostty: test "stream: apc bulk slice split across inputs"
    fn apc_bulk_slice_split_across_inputs() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        s.feed(b"\x1b_Gf=24,s=10", &mut h);
        s.feed(b",v=20;aGVs", &mut h);
        s.feed(b"bG8=\x1b\\", &mut h);
        assert_eq!(h.started, 1);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gf=24,s=10,v=20;aGVsbG8=");
    }

    // Ghostty: test "stream: apc bulk slice keeps C0 bytes as data"
    fn apc_bulk_slice_keeps_c0_bytes_as_data() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        s.feed(b"\x1b_Gx\x07y\x1b\\", &mut h);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gx\x07y");
    }

    // Ghostty: test "stream: apc aborted by CAN"
    fn apc_aborted_by_can() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        s.feed(b"\x1b_Gabcdefghijklmnopqrstuvwxyz0123456789\x18def", &mut h);
        assert_eq!(h.started, 1);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gabcdefghijklmnopqrstuvwxyz0123456789");
        assert_eq!(h.printed, "def");
    }

    // Ghostty: test "stream: apc scalar path matches"
    fn apc_scalar_path_matches() {
        let mut s = Stream::new();
        let mut h = ApcCollectHandler::default();
        for &b in b"\x1b_Gf=24;aGVsbG8=\x1b\\" {
            s.feed(&[b], &mut h);
        }
        assert_eq!(h.started, 1);
        assert_eq!(h.ended, 1);
        assert_eq!(h.buf, b"Gf=24;aGVsbG8=");
    }

    // Ghostty: test "stream: apc vector boundaries match scalar path"
    fn apc_vector_boundaries_match_scalar_path() {
        let positions = [15usize, 16, 17, 31, 32, 33, 63, 64, 65];
        let controls = [0x18u8, 0x1A, 0x1B, 0x80, 0xFF];

        for &position in &positions {
            for &control in &controls {
                let mut input = vec![0u8; 5 + position];
                input[0..3].copy_from_slice(b"\x1b_G");
                input[3..3 + position].fill(b'a');
                input[3 + position] = control;
                input[4 + position] = b'\\';

                let mut bulk = Stream::new();
                let mut bulk_h = ApcCollectHandler::default();
                bulk.feed(&input, &mut bulk_h);

                let mut scalar = Stream::new();
                let mut scalar_h = ApcCollectHandler::default();
                for &b in &input {
                    scalar.feed(&[b], &mut scalar_h);
                }

                assert_eq!(scalar_h.started, bulk_h.started);
                assert_eq!(scalar_h.ended, bulk_h.ended);
                assert_eq!(scalar_h.buf, bulk_h.buf);
            }
        }
    }

    #[derive(Default, Debug, PartialEq, Eq)]
    struct BoundaryLogHandler {
        committed: usize,
        prints: String,
        execs: Vec<u8>,
        csis: Vec<(Vec<u8>, Vec<u16>, u32, u8)>,
        escs: Vec<(Vec<u8>, u8)>,
        oscs: Vec<(Vec<u8>, u8)>,
        dcs_hooks: Vec<(Vec<u8>, Vec<u16>, u8)>,
        dcs_data: Vec<u8>,
        dcs_unhooks: usize,
        apc_starts: usize,
        apc_data: Vec<u8>,
        apc_ends: usize,
    }

    impl Handler for BoundaryLogHandler {
        fn print(&mut self, ch: char) {
            self.committed += 1;
            self.prints.push(ch);
        }
        fn print_ascii(&mut self, bytes: &[u8]) {
            self.committed += bytes.len();
            self.prints.push_str(std::str::from_utf8(bytes).unwrap());
        }
        fn execute(&mut self, byte: u8) {
            self.committed += 1;
            self.execs.push(byte);
        }
        fn csi_dispatch(&mut self, csi: Csi<'_>) {
            self.committed += 1;
            self.csis.push((
                csi.intermediates.to_vec(),
                csi.params.to_vec(),
                csi.params_sep,
                csi.final_byte,
            ));
        }
        fn esc_dispatch(&mut self, esc: Esc<'_>) {
            self.committed += 1;
            self.escs.push((esc.intermediates.to_vec(), esc.final_byte));
        }
        fn osc_dispatch(&mut self, data: &[u8], _truncated: bool, terminator: u8) {
            self.committed += 1;
            self.oscs.push((data.to_vec(), terminator));
        }
        fn dcs_hook(&mut self, dcs: nd7term::parser::Dcs<'_>) {
            self.dcs_hooks.push((
                dcs.intermediates.to_vec(),
                dcs.params.to_vec(),
                dcs.final_byte,
            ));
        }
        fn dcs_put(&mut self, byte: u8) {
            self.dcs_data.push(byte);
        }
        fn dcs_unhook(&mut self) {
            self.committed += 1;
            self.dcs_unhooks += 1;
        }
        fn apc_start(&mut self) {
            self.apc_starts += 1;
        }
        fn apc_put(&mut self, byte: u8) {
            self.apc_data.push(byte);
        }
        fn apc_end(&mut self) {
            self.committed += 1;
            self.apc_ends += 1;
        }
    }

    fn collect_stops(
        input: &[u8],
        chunk_size: usize,
        set: nd7term::stream::BoundarySet,
    ) -> (Vec<(usize, nd7term::stream::Stop)>, BoundaryLogHandler) {
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let mut stops = Vec::new();
        let mut global_off = 0usize;
        for chunk in input.chunks(chunk_size.max(1)) {
            let mut rem = chunk;
            while !rem.is_empty() {
                match s.feed_until(rem, set, &mut h) {
                    Some(stop) => {
                        let abs = global_off + stop.consumed;
                        stops.push((abs, stop));
                        if stop.consumed == 0 {
                            // Ground reached at start; feed 1 byte to make progress.
                            s.feed(&rem[..1], &mut h);
                            rem = &rem[1..];
                            global_off += 1;
                        } else {
                            rem = &rem[stop.consumed..];
                            global_off += stop.consumed;
                        }
                    }
                    None => {
                        global_off += rem.len();
                        break;
                    }
                }
            }
        }
        (stops, h)
    }

    // Ghostty: test "stream: nextSliceUntil ground stops at the earliest boundary"
    fn next_slice_until_ground_stops_at_earliest_boundary() {
        use nd7term::stream::{Boundary, BoundarySet};
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b[31", &mut h);
        assert!(!s.is_ground());
        h.committed = 0;

        let input = b"mABC\x1b[";
        let stop = s
            .feed_until(input, BoundarySet::one(Boundary::Ground), &mut h)
            .unwrap();
        assert_eq!(stop.consumed, 1);
        assert!(s.is_ground());
        assert_eq!(h.committed, 1);

        s.feed(&input[stop.consumed..], &mut h);
        assert!(!s.is_ground());
        assert_eq!(s.parser_state(), nd7term::parser::State::CsiEntry);
        assert_eq!(h.committed, 4);
    }

    // Ghostty: test "stream: nextSliceUntil ground consumes all input without a boundary"
    fn next_slice_until_ground_consumes_all_input_without_boundary() {
        use nd7term::stream::{Boundary, BoundarySet};
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let g = BoundarySet::one(Boundary::Ground);

        let st0 = s.feed_until(b"unprocessed", g, &mut h).unwrap();
        assert_eq!(st0.consumed, 0);
        assert!(s.is_ground());

        s.feed(b"\x1b[", &mut h);
        assert_eq!(s.feed_until(b"123", g, &mut h), None);
        assert!(!s.is_ground());

        let st1 = s.feed_until(b"m", g, &mut h).unwrap();
        assert_eq!(st1.consumed, 1);
        assert!(s.is_ground());
    }

    // Ghostty: test "stream: nextSliceUntil ground handles UTF-8 boundaries"
    fn next_slice_until_ground_handles_utf8_boundaries() {
        use nd7term::stream::{Boundary, BoundarySet};
        let g = BoundarySet::one(Boundary::Ground);

        let mut valid = Stream::new();
        let mut h = BoundaryLogHandler::default();
        valid.feed(&[0xF0], &mut h);
        let st = valid
            .feed_until(&[0x9F, 0x98, 0x84, b'X'], g, &mut h)
            .unwrap();
        assert_eq!(st.consumed, 3);
        assert!(valid.is_ground());
        assert_eq!(h.committed, 1);

        let mut malformed = Stream::new();
        let mut hm = BoundaryLogHandler::default();
        malformed.feed(&[0xE0, 0xA0], &mut hm);
        let st = malformed.feed_until(b"A!", g, &mut hm).unwrap();
        assert_eq!(st.consumed, 1);
        assert!(malformed.is_ground());
        assert_eq!(hm.committed, 2);

        let mut retry_esc = Stream::new();
        let mut he = BoundaryLogHandler::default();
        retry_esc.feed(&[0xE0, 0xA0], &mut he);
        let st = retry_esc.feed_until(b"\x1b[mX", g, &mut he).unwrap();
        assert_eq!(st.consumed, 3);
        assert!(retry_esc.is_ground());
    }

    // Ghostty: test "stream: nextSliceUntil ground handles aborts and bulk strings"
    fn next_slice_until_ground_handles_aborts_and_bulk_strings() {
        use nd7term::stream::{Boundary, BoundarySet};
        let g = BoundarySet::one(Boundary::Ground);

        let mut aborted = Stream::new();
        let mut ha = BoundaryLogHandler::default();
        aborted.feed(b"\x1b[123", &mut ha);
        let st = aborted.feed_until(&[0x18, b'X'], g, &mut ha).unwrap();
        assert_eq!(st.consumed, 1);
        assert!(aborted.is_ground());

        let mut apc = Stream::new();
        let mut hp = BoundaryLogHandler::default();
        apc.feed(b"\x1b_Gseed", &mut hp);
        let mut input = vec![b'a'; 128];
        input.extend_from_slice(b"\x1b\\X");
        let st = apc.feed_until(&input, g, &mut hp).unwrap();
        assert_eq!(st.consumed, 130);
        assert!(apc.is_ground());
    }

    // Ghostty: test "stream: nextSliceUntil ground tracks only the consumed prefix"
    fn next_slice_until_ground_tracks_only_consumed_prefix() {
        use nd7term::stream::{Boundary, BoundarySet};
        let mut s = Stream::new();
        s.enable_continuation(64);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b[31", &mut h);
        let st = s
            .feed_until(b"mX\x1b[", BoundarySet::one(Boundary::Ground), &mut h)
            .unwrap();
        assert_eq!(st.consumed, 1);
        assert_eq!(s.continuation_bytes().unwrap(), b"");
    }

    // Ghostty: test "stream: nextSliceUntil every apc exit"
    fn next_slice_until_every_apc_exit() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::ApcEnd);
        let cases: &[(u8, EndReason)] = &[
            (0x1B, EndReason::StEsc),
            (0x9C, EndReason::StC1),
            (0x18, EndReason::Cancelled),
            (0x1A, EndReason::Cancelled),
            (0x9B, EndReason::Aborted),
            (0x9D, EndReason::Aborted),
            (0x90, EndReason::Aborted),
        ];
        for &(term_byte, expected_reason) in cases {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let input = [0x1B, b'_', b'G', b'a', term_byte, b'x'];
            let stop = s.feed_until(&input, set, &mut h).unwrap();
            assert_eq!(stop.consumed, 5);
            assert!(stop.reached.contains(Boundary::ApcEnd));
            let end = stop.end.unwrap();
            assert_eq!(end.kind, StringKind::Apc);
            assert_eq!(end.reason, expected_reason);
            assert_eq!(end.byte, term_byte);
        }
    }

    // Ghostty: test "stream: nextSliceUntil every apc exit through the scalar path"
    fn next_slice_until_every_apc_exit_scalar_path() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::ApcEnd);
        for &(term_byte, reason) in &[
            (0x1B, EndReason::StEsc),
            (0x9C, EndReason::StC1),
            (0x18, EndReason::Cancelled),
        ] {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let input = [0x1B, b'_', b'G', term_byte];
            let mut got = None;
            for b in input {
                if let Some(st) = s.feed_until(&[b], set, &mut h) {
                    got = Some(st);
                }
            }
            let end = got.unwrap().end.unwrap();
            assert_eq!(end.kind, StringKind::Apc);
            assert_eq!(end.reason, reason);
        }
    }

    // Ghostty: test "stream: nextSliceUntil apc st_esc leaves the next byte for the next call"
    fn next_slice_until_apc_st_esc_leaves_next_byte() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason};
        let set = BoundarySet::one(Boundary::ApcEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b_Gab", &mut h);
        let st = s.feed_until(b"\x1b\\x", set, &mut h).unwrap();
        assert_eq!(st.consumed, 1);
        assert_eq!(st.end.unwrap().reason, EndReason::StEsc);
        assert_eq!(s.feed_until(b"\\x", set, &mut h), None);
        assert!(s.is_ground());

        let mut s2 = Stream::new();
        let mut h2 = BoundaryLogHandler::default();
        s2.feed(b"\x1b_Gab", &mut h2);
        let st2 = s2.feed_until(b"\x1b[1mx", set, &mut h2).unwrap();
        assert_eq!(st2.consumed, 1);
        assert_eq!(s2.feed_until(b"[1mx", set, &mut h2), None);
        assert_eq!(h2.csis.len(), 1);
    }

    // Ghostty: test "stream: nextSliceUntil apc introducers"
    fn next_slice_until_apc_introducers() {
        use nd7term::stream::{Boundary, BoundarySet, Introducer, StringKind};
        let set = BoundarySet::one(Boundary::ApcStart);
        for &(byte, intro) in &[
            (b'_', Introducer::Esc),
            (b'X', Introducer::Esc),
            (b'^', Introducer::Esc),
        ] {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let input = [0x1B, byte, b'a'];
            let st = s.feed_until(&input, set, &mut h).unwrap();
            assert_eq!(st.consumed, 2);
            let start = st.start.unwrap();
            assert_eq!(start.kind, StringKind::Apc);
            assert_eq!(start.introducer, intro);
            assert_eq!(start.byte, byte);
        }
        // C1 introducer inside escape sequence:
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let st = s.feed_until(&[0x1B, 0x9F, b'a'], set, &mut h).unwrap();
        assert_eq!(st.consumed, 2);
        assert_eq!(st.start.unwrap().introducer, Introducer::C1);
        assert_eq!(st.start.unwrap().byte, 0x9F);
    }

    // Ghostty: test "stream: nextSliceUntil stops do not depend on the split"
    fn next_slice_until_stops_do_not_depend_on_split() {
        use nd7term::stream::{Boundary, BoundarySet};
        let set = BoundarySet::one(Boundary::ApcStart).with(Boundary::ApcEnd);
        let input = b"hi\x1b_Gab\x1b\\mid\x1bXfoo\x9cend";
        let (bulk, hb) = collect_stops(input, input.len(), set);
        let (byte_by_byte, hs) = collect_stops(input, 1, set);
        assert_eq!(bulk.len(), byte_by_byte.len());
        for ((pos_b, st_b), (pos_s, st_s)) in bulk.iter().zip(byte_by_byte.iter()) {
            assert_eq!(pos_b, pos_s);
            assert_eq!(st_b.reached, st_s.reached);
            assert_eq!(st_b.start, st_s.start);
            assert_eq!(st_b.end, st_s.end);
        }
        assert_eq!(hb, hs);
    }

    // Ghostty: test "stream: nextSliceUntil C1 introducer inside an apc is dropped"
    fn next_slice_until_c1_introducer_inside_apc_dropped() {
        use nd7term::stream::{Boundary, BoundarySet};
        let set = BoundarySet::one(Boundary::ApcStart).with(Boundary::ApcEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b_a", &mut h);
        // 0x98, 0x9E, 0x9F stay inside SosPmApcString and must not emit start or end.
        assert_eq!(s.feed_until(&[0x98, 0x9E, 0x9F, b'b'], set, &mut h), None);
    }

    // Ghostty: test "stream: nextSliceUntil combined ground and apc end"
    fn next_slice_until_combined_ground_and_apc_end() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason};
        let set = BoundarySet::one(Boundary::Ground).with(Boundary::ApcEnd);

        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b_a", &mut h);
        let st = s.feed_until(b"\x18x", set, &mut h).unwrap();
        assert_eq!(st.consumed, 1);
        assert!(st.reached.contains(Boundary::ApcEnd));
        assert!(st.reached.contains(Boundary::Ground));
        assert_eq!(st.end.unwrap().reason, EndReason::Cancelled);

        let mut s2 = Stream::new();
        let mut h2 = BoundaryLogHandler::default();
        s2.feed(b"\x1b_a", &mut h2);
        let st2 = s2.feed_until(b"\x1b\\x", set, &mut h2).unwrap();
        assert_eq!(st2.consumed, 1);
        assert!(st2.reached.contains(Boundary::ApcEnd));
        assert!(!st2.reached.contains(Boundary::Ground));
        let st3 = s2.feed_until(b"\\x", set, &mut h2).unwrap();
        assert_eq!(st3.consumed, 1);
        assert!(st3.reached.contains(Boundary::Ground));
    }

    // Ghostty: test "stream: nextSliceUntil apc start with ground requested"
    fn next_slice_until_apc_start_with_ground_requested() {
        use nd7term::stream::{Boundary, BoundarySet};
        let apc_set = BoundarySet::one(Boundary::ApcStart);
        let all_set = BoundarySet::ALL;
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let st = s.feed_until(b"\x1b_Gab\x1b\\", apc_set, &mut h).unwrap();
        assert_eq!(st.consumed, 2);
        assert!(st.reached.contains(Boundary::ApcStart));

        let end = s.feed_until(b"Gab\x1b\\\x1b_x", all_set, &mut h).unwrap();
        assert_eq!(end.consumed, 4);
        assert!(end.reached.contains(Boundary::ApcEnd));
        assert!(!end.reached.contains(Boundary::Ground));

        let ground = s.feed_until(b"\\\x1b_x", all_set, &mut h).unwrap();
        assert_eq!(ground.consumed, 1);
        assert!(ground.reached.contains(Boundary::Ground));
    }

    // Ghostty: test "stream: nextSliceUntil every osc exit"
    fn next_slice_until_every_osc_exit() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::OscEnd);
        for &(term_byte, reason) in &[
            (0x07, EndReason::Bel),
            (0x1B, EndReason::StEsc),
            (0x18, EndReason::Cancelled),
            (0x1A, EndReason::Cancelled),
        ] {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let input = [0x1B, b']', b'0', b';', b'a', term_byte, b'x'];
            let st = s.feed_until(&input, set, &mut h).unwrap();
            assert_eq!(st.consumed, 6);
            let end = st.end.unwrap();
            assert_eq!(end.kind, StringKind::Osc);
            assert_eq!(end.reason, reason);
            assert_eq!(end.byte, term_byte);
        }
    }

    // Ghostty: test "stream: nextSliceUntil every osc exit through the scalar path"
    fn next_slice_until_every_osc_exit_scalar_path() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::OscEnd);
        for &(term_byte, reason) in &[(0x07, EndReason::Bel), (0x1B, EndReason::StEsc)] {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let mut got = None;
            for b in [0x1B, b']', b'0', b';', b'a', term_byte] {
                if let Some(st) = s.feed_until(&[b], set, &mut h) {
                    got = Some(st);
                }
            }
            let end = got.unwrap().end.unwrap();
            assert_eq!(end.kind, StringKind::Osc);
            assert_eq!(end.reason, reason);
        }
    }

    // Ghostty: test "stream: nextSliceUntil osc end without a dispatch"
    fn next_slice_until_osc_end_without_dispatch() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::OscEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let st = s.feed_until(b"\x1b]9999;ab\x07x", set, &mut h).unwrap();
        assert_eq!(st.consumed, 10);
        let end = st.end.unwrap();
        assert_eq!(end.kind, StringKind::Osc);
        assert_eq!(end.reason, EndReason::Bel);
    }

    // Ghostty: test "stream: nextSliceUntil osc st_esc leaves the next byte for the next call"
    fn next_slice_until_osc_st_esc_leaves_next_byte() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason};
        let set = BoundarySet::one(Boundary::OscEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b]0;hi", &mut h);
        let st = s.feed_until(b"\x1b\\x", set, &mut h).unwrap();
        assert_eq!(st.consumed, 1);
        assert_eq!(st.end.unwrap().reason, EndReason::StEsc);
        assert_eq!(s.feed_until(b"\\x", set, &mut h), None);
        assert!(s.is_ground());
    }

    // Ghostty: test "stream: nextSliceUntil every dcs exit"
    fn next_slice_until_every_dcs_exit() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::DcsEnd);
        for &(term_byte, reason) in &[
            (0x1B, EndReason::StEsc),
            (0x18, EndReason::Cancelled),
            (0x1A, EndReason::Cancelled),
        ] {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let input = [0x1B, b'P', b'q', b'a', term_byte, b'x'];
            let st = s.feed_until(&input, set, &mut h).unwrap();
            assert_eq!(st.consumed, 5);
            let end = st.end.unwrap();
            assert_eq!(end.kind, StringKind::Dcs);
            assert_eq!(end.reason, reason);
        }
    }

    // Ghostty: test "stream: nextSliceUntil every dcs exit through the scalar path"
    fn next_slice_until_every_dcs_exit_scalar_path() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, StringKind};
        let set = BoundarySet::one(Boundary::DcsEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let mut got = None;
        for b in [0x1B, b'P', b'q', b'a', 0x1B] {
            if let Some(st) = s.feed_until(&[b], set, &mut h) {
                got = Some(st);
            }
        }
        let end = got.unwrap().end.unwrap();
        assert_eq!(end.kind, StringKind::Dcs);
        assert_eq!(end.reason, EndReason::StEsc);
    }

    // Ghostty: test "stream: nextSliceUntil dcs header restart is not a boundary"
    fn next_slice_until_dcs_header_restart_not_boundary() {
        use nd7term::stream::{Boundary, BoundarySet};
        let set = BoundarySet::one(Boundary::DcsStart).with(Boundary::DcsEnd);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1bP1", &mut h);
        // 0x90 inside DCS header stays in the DCS family and must not trigger start or end.
        assert_eq!(s.feed_until(&[0x90, b'2', b'q', b'a'], set, &mut h), None);
    }

    // Ghostty: test "stream: nextSliceUntil dcs and osc introducers"
    fn next_slice_until_dcs_and_osc_introducers() {
        use nd7term::stream::{Boundary, BoundarySet, Introducer, StringKind};
        let set = BoundarySet::one(Boundary::DcsStart).with(Boundary::OscStart);
        let cases: &[(&[u8], StringKind, Introducer, u8)] = &[
            (b"\x1bPq", StringKind::Dcs, Introducer::Esc, b'P'),
            (b"\x1b]0;a", StringKind::Osc, Introducer::Esc, b']'),
            (&[0x1B, 0x90, b'q'], StringKind::Dcs, Introducer::C1, 0x90),
            (&[0x1B, 0x9D, b'0'], StringKind::Osc, Introducer::C1, 0x9D),
        ];
        for &(input, kind, intro, byte) in cases {
            let mut s = Stream::new();
            let mut h = BoundaryLogHandler::default();
            let st = s.feed_until(input, set, &mut h).unwrap();
            let start = st.start.unwrap();
            assert_eq!(start.kind, kind);
            assert_eq!(start.introducer, intro);
            assert_eq!(start.byte, byte);
        }
    }

    // Ghostty: test "stream: nextSliceUntil osc stops do not depend on the split"
    fn next_slice_until_osc_stops_do_not_depend_on_split() {
        use nd7term::stream::{Boundary, BoundarySet};
        let set = BoundarySet::one(Boundary::OscStart).with(Boundary::OscEnd);
        let input = b"a\x1b]0;title\x07b\x1b]2;st\x1b\\c";
        let (bulk, hb) = collect_stops(input, input.len(), set);
        let (byte_by_byte, hs) = collect_stops(input, 1, set);
        assert_eq!(bulk.len(), byte_by_byte.len());
        for ((pb, sb), (ps, ss)) in bulk.iter().zip(byte_by_byte.iter()) {
            assert_eq!(pb, ps);
            assert_eq!(sb.reached, ss.reached);
            assert_eq!(sb.start, ss.start);
            assert_eq!(sb.end, ss.end);
        }
        assert_eq!(hb, hs);
    }

    // Ghostty: test "stream: nextSliceUntil dcs stops do not depend on the split"
    fn next_slice_until_dcs_stops_do_not_depend_on_split() {
        use nd7term::stream::{Boundary, BoundarySet};
        let set = BoundarySet::one(Boundary::DcsStart).with(Boundary::DcsEnd);
        let input = b"a\x1bP+q41\x1b\\b\x1bP1qxy\x18c";
        let (bulk, hb) = collect_stops(input, input.len(), set);
        let (byte_by_byte, hs) = collect_stops(input, 1, set);
        assert_eq!(bulk.len(), byte_by_byte.len());
        for ((pb, sb), (ps, ss)) in bulk.iter().zip(byte_by_byte.iter()) {
            assert_eq!(pb, ps);
            assert_eq!(sb.reached, ss.reached);
            assert_eq!(sb.start, ss.start);
            assert_eq!(sb.end, ss.end);
        }
        assert_eq!(hb, hs);
    }

    // Ghostty: test "stream: nextSliceUntil string end that is also a string start"
    fn next_slice_until_string_end_also_string_start() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason, Introducer, StringKind};
        let set = BoundarySet::one(Boundary::ApcEnd).with(Boundary::OscStart);
        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        let st = s.feed_until(b"\x1b_a\x9d2;t\x07", set, &mut h).unwrap();
        assert_eq!(st.consumed, 4);
        assert!(st.reached.contains(Boundary::ApcEnd));
        assert!(st.reached.contains(Boundary::OscStart));
        assert_eq!(st.end.unwrap().kind, StringKind::Apc);
        assert_eq!(st.end.unwrap().reason, EndReason::Aborted);
        assert_eq!(st.start.unwrap().kind, StringKind::Osc);
        assert_eq!(st.start.unwrap().introducer, Introducer::C1);
        assert_eq!(st.start.unwrap().byte, 0x9D);
    }

    // Ghostty: test "stream: nextSliceUntil combined ground and osc end"
    fn next_slice_until_combined_ground_and_osc_end() {
        use nd7term::stream::{Boundary, BoundarySet, EndReason};
        let set = BoundarySet::one(Boundary::Ground).with(Boundary::OscEnd);

        let mut s = Stream::new();
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b]0;hi", &mut h);
        let st = s.feed_until(b"\x07x", set, &mut h).unwrap();
        assert_eq!(st.consumed, 1);
        assert!(st.reached.contains(Boundary::OscEnd));
        assert!(st.reached.contains(Boundary::Ground));
        assert_eq!(st.end.unwrap().reason, EndReason::Bel);

        let mut s2 = Stream::new();
        let mut h2 = BoundaryLogHandler::default();
        s2.feed(b"\x1b]0;hi", &mut h2);
        let st2 = s2.feed_until(b"\x1b\\x", set, &mut h2).unwrap();
        assert_eq!(st2.consumed, 1);
        assert!(st2.reached.contains(Boundary::OscEnd));
        assert!(!st2.reached.contains(Boundary::Ground));
        let st3 = s2.feed_until(b"\\x", set, &mut h2).unwrap();
        assert_eq!(st3.consumed, 1);
        assert!(st3.reached.contains(Boundary::Ground));
    }

    // Ghostty: test "stream: nextSliceUntil differential on generated streams"
    fn next_slice_until_differential_on_generated_streams() {
        use nd7term::stream::BoundarySet;
        let samples: &[&[u8]] = &[
            b"hello\x1b[31mworld\x1b]0;t\x07\x1b_Gab\x1b\\\x1bP+q41\x1b\\end",
            b"\x1b_a\x9d2;t\x07\x1bP1\x9fa\x9c\x1b[1;2;3m",
            "日本語\x1b[1m🦀\x1b]2;title\x1b\\done".as_bytes(),
        ];
        for &sample in samples {
            let mut plain = Stream::new();
            let mut hp = BoundaryLogHandler::default();
            plain.feed(sample, &mut hp);

            let (_stops, hu) = collect_stops(sample, sample.len(), BoundarySet::ALL);
            assert_eq!(hp, hu);
        }
    }

    // Ghostty: test "stream: nextSliceUntil differential on the fuzz corpus"
    fn next_slice_until_differential_on_fuzz_corpus() {
        use nd7term::stream::BoundarySet;
        let corpus: &[&[u8]] = &[
            b"\x1b[:31m\x1b[38:2:1:2:3m\x1b]8;;https://x\x07hi\x1b]8;;\x1b\\",
            b"\xF0\x9F\x1b[31m\x1b_G\x18\x1bP1;2\x90qdata\x1b\\",
            b"\xE0\xA0\x1b]0;t\x1b[1m\x7F\x00\x07",
        ];
        for &sample in corpus {
            let mut plain = Stream::new();
            let mut hp = BoundaryLogHandler::default();
            plain.feed(sample, &mut hp);

            let (_stops, hu) = collect_stops(sample, 3, BoundarySet::ALL);
            assert_eq!(hp, hu);
        }
    }

    // Ghostty: test "stream: continuation lifecycle"
    fn continuation_lifecycle() {
        let mut s = Stream::new();
        s.enable_continuation(64);
        let mut h = BoundaryLogHandler::default();
        assert_eq!(s.continuation_bytes().unwrap(), b"");

        s.feed(b"abc\x1b[31", &mut h);
        assert_eq!(s.continuation_bytes().unwrap(), b"\x1b[31");

        s.feed(b";1m", &mut h);
        assert!(s.is_ground());
        assert_eq!(s.continuation_bytes().unwrap(), b"");
    }

    // Ghostty: test "stream: continuation suffixes are replay safe"
    fn continuation_suffixes_are_replay_safe() {
        use nd7term::stream_continuation::validate;
        let mut s = Stream::new();
        s.enable_continuation(64);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"hi\x1b[1\x07;2", &mut h);
        let cont = s.continuation_bytes().unwrap();
        assert_eq!(cont, b"\x1b[1;2");
        assert_eq!(validate(&cont), Ok(()));
    }

    // Ghostty: test "stream: continuation reconstructs every unfinished VT state"
    fn continuation_reconstructs_every_unfinished_vt_state() {
        use nd7term::stream_continuation::validate;
        let prefixes: &[&[u8]] = &[
            b"\x1b",
            b"\x1b(",
            b"\x1b[",
            b"\x1b[1;2",
            b"\x1b[1 ",
            b"\x1b[:1",
            b"\x1bP",
            b"\x1bP1",
            b"\x1bP+",
            b"\x1bPqdata",
            b"\x1b]0;title",
            b"\x1b_Gapc",
            b"\xF0\x9F",
        ];
        for &prefix in prefixes {
            let mut orig = Stream::new();
            orig.enable_continuation(128);
            let mut ho = BoundaryLogHandler::default();
            orig.feed(prefix, &mut ho);
            let cont = orig.continuation_bytes().unwrap();
            assert_eq!(validate(&cont), Ok(()), "prefix={prefix:?}");

            let mut restored = Stream::new();
            let mut hr = BoundaryLogHandler::default();
            restored.feed(&cont, &mut hr);
            assert_eq!(restored.parser_state(), orig.parser_state());
            assert_eq!(restored.is_ground(), orig.is_ground());
        }
    }

    // Ghostty: test "stream: continuation is chunking-independent and idempotent"
    fn continuation_chunking_independent_and_idempotent() {
        let input = b"prefix\x1b[1\x07;38;2;10";
        let mut bulk = Stream::new();
        bulk.enable_continuation(64);
        let mut hb = BoundaryLogHandler::default();
        bulk.feed(input, &mut hb);
        let cont_bulk = bulk.continuation_bytes().unwrap();

        let mut single = Stream::new();
        single.enable_continuation(64);
        let mut hs = BoundaryLogHandler::default();
        for &b in input {
            single.feed(&[b], &mut hs);
        }
        let cont_single = single.continuation_bytes().unwrap();
        assert_eq!(cont_bulk, cont_single);

        // Idempotent round-trip through a fresh stream.
        let mut replay = Stream::new();
        replay.enable_continuation(64);
        let mut hr = BoundaryLogHandler::default();
        replay.feed(&cont_bulk, &mut hr);
        assert_eq!(replay.continuation_bytes().unwrap(), cont_bulk);
    }

    // Ghostty: test "stream: continuation rebuilds APC handler input"
    fn continuation_rebuilds_apc_handler_input() {
        let mut orig = Stream::new();
        orig.enable_continuation(128);
        let mut ho = BoundaryLogHandler::default();
        orig.feed(b"\x1b_Gabc", &mut ho);
        let cont = orig.continuation_bytes().unwrap();

        let mut restored = Stream::new();
        let mut hr = BoundaryLogHandler::default();
        restored.feed(&cont, &mut hr);
        restored.feed(b"def\x1b\\", &mut hr);
        assert_eq!(hr.apc_starts, 1);
        assert_eq!(hr.apc_data, b"Gabcdef");
        assert_eq!(hr.apc_ends, 1);
    }

    // Ghostty: test "stream: continuation cap and recovery"
    fn continuation_cap_and_recovery() {
        let mut s = Stream::new();
        s.enable_continuation(4);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b[1234", &mut h);
        assert!(s.continuation_broken());
        assert_eq!(s.continuation_bytes(), None);

        // New shorter unfinished sequence recovers automatically.
        s.feed(b"\x1b[1", &mut h);
        assert!(!s.continuation_broken());
        assert_eq!(s.continuation_bytes().unwrap(), b"\x1b[1");
    }

    // Ghostty: test "stream: continuation spans multiple bulk feeds"
    fn continuation_spans_multiple_bulk_feeds() {
        let mut s = Stream::new();
        s.enable_continuation(64);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"hello\x1b]0;", &mut h);
        s.feed(b"part1-", &mut h);
        s.feed(b"part2", &mut h);
        assert_eq!(s.continuation_bytes().unwrap(), b"\x1b]0;part1-part2");
    }

    // Ghostty: test "stream: continuation exact cap and large unfinished string"
    fn continuation_exact_cap_and_large_unfinished_string() {
        let mut s = Stream::new();
        s.enable_continuation(8);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b]0;1234", &mut h);
        assert!(!s.continuation_broken());
        assert_eq!(s.continuation_bytes().unwrap(), b"\x1b]0;1234");

        s.feed(b"5", &mut h);
        assert!(s.continuation_broken());
        assert_eq!(s.continuation_bytes(), None);
    }

    // Ghostty: test "stream: continuation allocation failure recovers"
    fn continuation_allocation_failure_recovers() {
        let mut s = Stream::new();
        s.enable_continuation_failing_once(64);
        let mut h = BoundaryLogHandler::default();
        s.feed(b"\x1b[1", &mut h);
        assert!(s.continuation_broken());

        // Reaching ground clears broken state and subsequent tracking succeeds.
        s.feed(b"m\x1b[2", &mut h);
        assert!(!s.continuation_broken());
        assert_eq!(s.continuation_bytes().unwrap(), b"\x1b[2");
    }

    // Ghostty: test "stream: continuation every-byte cuts preserve future behavior"
    fn continuation_every_byte_cuts_preserve_future_behavior() {
        let full = b"AB\x1b[1;32mCD\x1b]0;hi\x07\xF0\x9F\x98\x84Z";
        for cut in 0..=full.len() {
            let (head, tail) = full.split_at(cut);

            let mut direct = Stream::new();
            direct.enable_continuation(128);
            let mut hd = BoundaryLogHandler::default();
            direct.feed(head, &mut hd);
            let cont = direct.continuation_bytes().unwrap();

            // Record future effects of `tail` on `direct`.
            let mut hd_tail = BoundaryLogHandler::default();
            direct.feed(tail, &mut hd_tail);

            // Replay `cont` into a fresh stream, then run `tail`.
            let mut restored = Stream::new();
            let mut hr_replay = BoundaryLogHandler::default();
            restored.feed(&cont, &mut hr_replay);
            assert_eq!(hr_replay.committed, 0, "cut={cut} cont={cont:?}");

            let mut hr_tail = BoundaryLogHandler::default();
            restored.feed(tail, &mut hr_tail);
            assert_eq!(hd_tail, hr_tail, "cut={cut}");
        }
    }
}

// =============================================================================
// 5. stream_continuation.zig (11 tests)
// =============================================================================

mod stream_continuation_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            Case {
                id: "t0::stream_continuation::boundary_scanner_classifies_effects_and_ground",
                run: boundary_scanner_classifies_effects_and_ground,
            },
            Case {
                id: "t0::stream_continuation::boundary_scanner_preserves_unfinished_builder_actions",
                run: boundary_scanner_preserves_unfinished_builder_actions,
            },
            Case {
                id: "t0::stream_continuation::boundary_scanner_handles_utf8_and_malformed_retries",
                run: boundary_scanner_handles_utf8_and_malformed_retries,
            },
            Case {
                id: "t0::stream_continuation::find_vt_replay_start_across_vector_boundaries",
                run: find_vt_replay_start_across_vector_boundaries,
            },
            Case {
                id: "t0::stream_continuation::find_utf8_replay_start_finds_pending_lead_byte",
                run: find_utf8_replay_start_finds_pending_lead_byte,
            },
            Case {
                id: "t0::stream_continuation::tracker_retains_and_normalizes_replay_safe_bytes",
                run: tracker_retains_and_normalizes_replay_safe_bytes,
            },
            Case {
                id: "t0::stream_continuation::tracker_restarts_at_c1_introducer_aborting_string",
                run: tracker_restarts_at_c1_introducer_aborting_string,
            },
            Case {
                id: "t0::stream_continuation::validate_matches_documented_examples",
                run: validate_matches_documented_examples,
            },
            Case {
                id: "t0::stream_continuation::validate_rejects_c1_introducers_as_non_canonical",
                run: validate_rejects_c1_introducers_as_non_canonical,
            },
            Case {
                id: "t0::stream_continuation::tracker_cap_reset_and_broken_recovery",
                run: tracker_cap_reset_and_broken_recovery,
            },
            Case {
                id: "t0::stream_continuation::tracker_reports_writer_failure_and_defers_allocation_failure",
                run: tracker_reports_writer_failure_and_defers_allocation_failure,
            },
        ]
    }

    // Ghostty: test "boundary scanner classifies effects and ground"
    fn boundary_scanner_classifies_effects_and_ground() {
        use nd7term::stream_continuation::{BoundaryScanner, Effect};
        let mut scanner = BoundaryScanner::new();
        assert!(scanner.ground());
        assert_eq!(scanner.next(b'A'), Effect::Committed);
        assert!(scanner.ground());

        assert_eq!(scanner.next(0x1B), Effect::Uncommitted);
        assert!(!scanner.ground());
        assert_eq!(scanner.next(b'['), Effect::Uncommitted);
        assert_eq!(scanner.next(b'1'), Effect::Uncommitted);

        // BEL commits an execute action without changing the unfinished CSI.
        assert_eq!(scanner.next(0x07), Effect::Omittable);
        assert!(!scanner.ground());

        assert_eq!(scanner.next(b'm'), Effect::Committed);
        assert!(scanner.ground());
    }

    // Ghostty: test "boundary scanner preserves unfinished builder actions"
    fn boundary_scanner_preserves_unfinished_builder_actions() {
        use nd7term::stream_continuation::{BoundaryScanner, Effect};
        let mut apc = BoundaryScanner::new();
        assert_eq!(apc.next(0x1B), Effect::Uncommitted);
        assert_eq!(apc.next(b'_'), Effect::Uncommitted);
        assert_eq!(apc.next(b'G'), Effect::Uncommitted);
        assert_eq!(apc.next(0x1B), Effect::Committed);

        let mut dcs = BoundaryScanner::new();
        assert_eq!(dcs.next(0x1B), Effect::Uncommitted);
        assert_eq!(dcs.next(b'P'), Effect::Uncommitted);
        assert_eq!(dcs.next(b'q'), Effect::Uncommitted);
        assert_eq!(dcs.next(b'x'), Effect::Uncommitted);
        assert_eq!(dcs.next(0x1B), Effect::Committed);
    }

    // Ghostty: test "boundary scanner handles UTF-8 and malformed retries"
    fn boundary_scanner_handles_utf8_and_malformed_retries() {
        use nd7term::stream_continuation::{BoundaryScanner, Effect};
        let mut valid = BoundaryScanner::new();
        assert_eq!(valid.next(0xF0), Effect::Uncommitted);
        assert!(!valid.ground());
        assert_eq!(valid.next(0x9F), Effect::Uncommitted);
        assert_eq!(valid.next(0x98), Effect::Uncommitted);
        assert_eq!(valid.next(0x84), Effect::Committed);
        assert!(valid.ground());

        let mut malformed = BoundaryScanner::new();
        assert_eq!(malformed.next(0xE0), Effect::Uncommitted);
        assert_eq!(malformed.next(0xA0), Effect::Uncommitted);
        assert_ne!(malformed.next(0xF0), Effect::Uncommitted);
        assert!(!malformed.ground());
    }

    // Ghostty: test "findVTReplayStart finds the latest ESC across vector boundaries"
    fn find_vt_replay_start_across_vector_boundaries() {
        use nd7term::stream_continuation::find_vt_replay_start;
        assert_eq!(find_vt_replay_start(b""), None);
        assert_eq!(find_vt_replay_start(b"no escapes here"), None);
        assert_eq!(find_vt_replay_start(b"\x1b"), Some(0));
        assert_eq!(find_vt_replay_start(b"\x1b[1m \x1b[2"), Some(5));

        let mut buf = [b'a'; 193];
        assert_eq!(find_vt_replay_start(&buf), None);
        for idx in 0..buf.len() {
            buf.fill(b'a');
            buf[idx] = 0x1B;
            assert_eq!(find_vt_replay_start(&buf), Some(idx));
            if idx > 0 {
                buf[idx - 1] = 0x1B;
                assert_eq!(find_vt_replay_start(&buf), Some(idx));
            }
        }
    }

    // Ghostty: test "findUtf8ReplayStart finds the pending lead byte"
    fn find_utf8_replay_start_finds_pending_lead_byte() {
        use nd7term::stream_continuation::find_utf8_replay_start;
        assert_eq!(find_utf8_replay_start(b""), None);
        assert_eq!(find_utf8_replay_start(b"text\xF0"), Some(4));
        assert_eq!(find_utf8_replay_start(b"text\xF0\x9F"), Some(4));
        assert_eq!(find_utf8_replay_start(b"text\xF0\x9F\x98"), Some(4));
        assert_eq!(find_utf8_replay_start(b"\xE0\xA0"), Some(0));
        assert_eq!(find_utf8_replay_start(b"\xE0\xA0\xF0"), Some(2));
        assert_eq!(find_utf8_replay_start(b"\x9F"), None);
        assert_eq!(find_utf8_replay_start(b"\x9F\x98"), None);
    }

    // Ghostty: test "tracker retains and normalizes replay-safe bytes"
    fn tracker_retains_and_normalizes_replay_safe_bytes() {
        use nd7term::stream_continuation::{Pending, Tracker};
        let mut tracker = Tracker::new(64);

        tracker.append(Pending::Vt, b"committed\x1b[1\x07");
        tracker.append(Pending::Vt, b";2");
        assert!(!tracker.is_broken());
        assert_eq!(tracker.to_bytes(), b"\x1b[1;2");

        tracker.append(Pending::Vt, b"committed\x1b]0;t");
        assert_eq!(tracker.to_bytes(), b"\x1b]0;t");

        tracker.append(Pending::Utf8, b"committed\xF0");
        tracker.append(Pending::Utf8, b"\x9F");
        assert_eq!(tracker.to_bytes(), b"\xF0\x9F");
    }

    // Ghostty: test "tracker restarts at a C1 introducer that aborts a string"
    fn tracker_restarts_at_c1_introducer_aborting_string() {
        use nd7term::stream_continuation::{Pending, Tracker, validate};
        let mut tracker = Tracker::new(64);
        let cases: &[(&[u8], &[u8])] = &[
            (b"\x1b_hello\x9b", b"\x1b["),
            (b"\x1b_hello\x9b1;2", b"\x1b[1;2"),
            (b"\x1b_hello\x90q", b"\x1bPq"),
            (b"\x1b_hello\x9d2;t", b"\x1b]2;t"),
            (b"\x1b[1\x9fx", b"\x1b_x"),
            (b"\x1b[1\x9b2", b"\x1b[2"),
            (b"\x1b\x98", b"\x1bX"),
            (b"\x1b[1\x9e", b"\x1b^"),
            (b"\x1b]2;\x9b", b"\x1b]2;\x9b"),
            (b"\x1bPq\x9b", b"\x1bPq\x9b"),
            (b"\x1b_a\x9fb", b"\x1b_a\x9fb"),
        ];
        for &(input, expected) in cases {
            tracker.reset();
            tracker.append(Pending::Vt, input);
            let out = tracker.to_bytes();
            assert_eq!(out, expected, "input={input:?}");
            assert_eq!(validate(&out), Ok(()));
        }

        tracker.reset();
        tracker.append(Pending::Vt, b"\x1b_hello");
        tracker.append(Pending::Vt, b"\x9b");
        tracker.append(Pending::Vt, b"3");
        assert_eq!(tracker.to_bytes(), b"\x1b[3");
    }

    // Ghostty: test "validate matches its documented examples"
    fn validate_matches_documented_examples() {
        use nd7term::stream_continuation::{ValidateError, validate};
        assert_eq!(validate(b""), Ok(()));
        assert_eq!(validate(b"\x1b[31"), Ok(()));
        assert_eq!(validate(b"\x1b[31m"), Err(ValidateError::NoPendingState));
        assert_eq!(
            validate(b"A\x1b[31"),
            Err(ValidateError::NonCanonicalContinuation)
        );
        assert_eq!(
            validate(b"\x1b_G\x9b1"),
            Err(ValidateError::NonCanonicalContinuation)
        );
        assert_eq!(
            validate(b"\x1b[3\x071"),
            Err(ValidateError::ReplayWouldCommit)
        );
    }

    // Ghostty: test "validate rejects C1 introducers as non-canonical"
    fn validate_rejects_c1_introducers_as_non_canonical() {
        use nd7term::stream_continuation::{ValidateError, validate};
        assert_eq!(validate(b"\x9b"), Err(ValidateError::NoPendingState));
        assert_eq!(
            validate(b"\x1b_hello\x9b"),
            Err(ValidateError::NonCanonicalContinuation)
        );
        assert_eq!(
            validate(b"\x1b[1\x9b2"),
            Err(ValidateError::NonCanonicalContinuation)
        );
        assert_eq!(validate(b"\x1b]2;\x9b"), Ok(()));
        assert_eq!(validate(b"\x1bPq\x9b"), Ok(()));
    }

    // Ghostty: test "tracker cap, reset, and broken recovery"
    fn tracker_cap_reset_and_broken_recovery() {
        use nd7term::stream_continuation::{Pending, Tracker};
        let mut tracker = Tracker::new(4);

        tracker.append(Pending::Vt, b"\x1b[123");
        assert!(tracker.is_broken());

        tracker.append(Pending::Vt, b"4");
        assert!(tracker.is_broken());
        assert_eq!(tracker.raw_len(), 0);

        tracker.reset();
        tracker.append(Pending::Vt, b"\x1b[1");
        tracker.append(Pending::Vt, b"23");
        assert!(tracker.is_broken());

        tracker.append(Pending::Vt, b"\x1b[");
        assert!(!tracker.is_broken());
        assert_eq!(tracker.to_bytes(), b"\x1b[");

        tracker.append(Pending::Vt, b"\x1b[123");
        assert!(tracker.is_broken());
        tracker.reset();
        assert!(!tracker.is_broken());
        assert!(tracker.to_bytes().is_empty());
    }

    // Ghostty: test "tracker reports writer failure and defers allocation failure"
    fn tracker_reports_writer_failure_and_defers_allocation_failure() {
        use nd7term::stream_continuation::{Pending, Tracker};
        struct SmallWriter {
            cap: usize,
            len: usize,
        }
        impl std::io::Write for SmallWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                if self.len + buf.len() > self.cap {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "buffer full",
                    ));
                }
                self.len += buf.len();
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let mut tracker = Tracker::new(64);
        tracker.append(Pending::Vt, b"\x1b[");
        let mut writer = SmallWriter { cap: 1, len: 0 };
        assert!(tracker.write(&mut writer).is_err());

        let mut failing = Tracker::new_failing_once(64);
        assert!(!failing.is_broken());
        failing.append(Pending::Vt, b"\x1b[");
        assert!(failing.is_broken());
    }
}
