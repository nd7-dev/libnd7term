//! T4 Dynamic colors, X11/palette generation, OSC/DCS/APC protocol callbacks,
//! DECRQSS/XTGETTCAP/DECRQCRA/XTCHECKSUM, and clipboard (OSC 52, iTerm2 1337, Kitty OSC 5522)
//! conformance suite.
//!
//! Translated from Ghostty's:
//! - `src/terminal/color.zig` (10 tests)
//! - `src/terminal/kitty/clipboard*.zig` & `src/simd/base64.zig` (14 tests)
//! - `src/terminal/stream_terminal.zig` OSC/DCS/APC/clipboard/query slices (20 tests)
//!
//! Pinned reference: Ghostty tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002).

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "conformance/ratchet.rs"]
mod ratchet;

use nd7term::clipboard::{
    Base64Padding, Base64Streaming, ClipboardLocation, ClipboardReadReply, ClipboardReadRequest,
    ClipboardWriteReply, ClipboardWriteRequest, KittyClipboardOp, KittyGrantDir, KittyGrants,
    KittyMetadata, KittyMetadataParse, KittyWriteError, KittyWriteState, OwnedClipboardContent,
    base64_decode_strict, is_text_mime,
};
use nd7term::color::{
    DEFAULT_PALETTE, PaletteMask, Rgb, generate_256_color, parse_palette_entry, parse_x11,
};
use nd7term::grid::{
    Config, Effects, MouseShape, ProgramStatusReport, ProgramStatusState, ReplyCollector,
    SemanticPromptEvent, SemanticPromptKind, Terminal,
};
use nd7term::osc::{ProgressState, Terminator as OscTerminator};
use ratchet::Case;

fn case(id: &'static str, run: fn()) -> Case {
    Case { id, run }
}

#[test]
fn t4_conformance_ratchet() {
    let expected =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/expected_failures.txt");

    let mut cases = Vec::with_capacity(44);
    cases.extend(color_tests::cases());
    cases.extend(clipboard_unit_tests::cases());
    cases.extend(terminal_protocol_tests::cases());

    assert_eq!(cases.len(), 44, "expected 44 translated T4 test cases");
    ratchet::run_suite("t4::", &expected, &cases);
}

type RecordedWrite = (
    ClipboardLocation,
    Vec<(Vec<u8>, Vec<u8>)>,
    Vec<u8>,
    bool,
    bool,
);
type RecordedRead = (ClipboardLocation, Vec<Vec<u8>>, bool, Vec<u8>, bool, bool);

#[derive(Default)]
struct FullCollector {
    pty: Vec<u8>,
    titles: Vec<String>,
    pwds: Vec<String>,
    resets: usize,
    notifications: Vec<(Vec<u8>, Vec<u8>)>,
    progress: Vec<(ProgressState, Option<u8>)>,
    program_status: Vec<ProgramStatusReport>,
    semantic_prompts: Vec<SemanticPromptEvent>,
    unknown_oscs: Vec<(Vec<u8>, bool, OscTerminator)>,
    unknown_apcs: Vec<(Vec<u8>, bool)>,
    enable_clipboard_write: bool,
    enable_clipboard_read: bool,
    write_reply: Option<ClipboardWriteReply>,
    read_reply: Option<ClipboardReadReply>,
    writes: Vec<RecordedWrite>,
    reads: Vec<RecordedRead>,
}

impl Effects for FullCollector {
    fn write_pty(&mut self, bytes: &[u8]) {
        self.pty.extend_from_slice(bytes);
    }

    fn has_write_pty(&self) -> bool {
        true
    }

    fn title_changed(&mut self, title: &str) {
        self.titles.push(title.to_string());
    }

    fn pwd_changed(&mut self, pwd: &str) {
        self.pwds.push(pwd.to_string());
    }

    fn reset(&mut self) {
        self.resets += 1;
    }

    fn desktop_notification(&mut self, title: &[u8], body: &[u8]) {
        self.notifications.push((title.to_vec(), body.to_vec()));
    }

    fn progress_report(&mut self, state: ProgressState, progress: Option<u8>) {
        self.progress.push((state, progress));
    }

    fn has_program_status(&self) -> bool {
        true
    }

    fn program_status(&mut self, report: &ProgramStatusReport) {
        self.program_status.push(report.clone());
    }

    fn semantic_prompt(&mut self, event: &SemanticPromptEvent) {
        self.semantic_prompts.push(event.clone());
    }

    fn unknown_osc(&mut self, content: &[u8], truncated: bool, terminator: OscTerminator) {
        self.unknown_oscs
            .push((content.to_vec(), truncated, terminator));
    }

    fn unknown_apc(&mut self, content: &[u8], truncated: bool) {
        self.unknown_apcs.push((content.to_vec(), truncated));
    }

    fn has_clipboard_write(&self) -> bool {
        self.enable_clipboard_write
    }

    fn has_clipboard_read(&self) -> bool {
        self.enable_clipboard_read
    }

    fn clipboard_write(&mut self, req: &ClipboardWriteRequest<'_>) -> Option<ClipboardWriteReply> {
        let items = req
            .contents
            .iter()
            .map(|c| (c.mime.to_vec(), c.data.to_vec()))
            .collect();
        self.writes.push((
            req.location,
            items,
            req.name.to_vec(),
            req.granted,
            req.can_remember,
        ));
        self.write_reply
    }

    fn clipboard_read(&mut self, req: &ClipboardReadRequest<'_>) -> Option<ClipboardReadReply> {
        self.reads.push((
            req.location,
            req.mimes.iter().map(|m| m.to_vec()).collect(),
            req.list,
            req.name.to_vec(),
            req.granted,
            req.can_remember,
        ));
        self.read_reply.clone()
    }
}

mod color_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t4::color::x11_lookup_case_and_whitespace", || {
                assert_eq!(parse_x11(b"red"), Some(Rgb::new(0xFF, 0x00, 0x00)));
                assert_eq!(parse_x11(b"AliceBlue"), Some(Rgb::new(0xF0, 0xF8, 0xFF)));
                assert_eq!(parse_x11(b"alice blue"), Some(Rgb::new(0xF0, 0xF8, 0xFF)));
                assert_eq!(parse_x11(b"ALICE BLUE"), Some(Rgb::new(0xF0, 0xF8, 0xFF)));
                assert_eq!(parse_x11(b"not_a_real_color"), None);
            }),
            case("t4::color::parse_rgb_prefix_all_digit_widths", || {
                assert_eq!(Rgb::parse(b"rgb:f/0/8"), Some(Rgb::new(0xFF, 0x00, 0x88)));
                assert_eq!(
                    Rgb::parse(b"rgb:12/34/56"),
                    Some(Rgb::new(0x12, 0x34, 0x56))
                );
                assert_eq!(
                    Rgb::parse(b"rgb:123/456/789"),
                    Some(Rgb::new(0x12, 0x45, 0x78))
                );
                assert_eq!(
                    Rgb::parse(b"rgb:abcd/1234/ef01"),
                    Some(Rgb::new(0xAB, 0x12, 0xEE))
                );
                assert_eq!(Rgb::parse(b"rgb:12345/00/00"), None);
            }),
            case("t4::color::parse_rgbi_fractions", || {
                assert_eq!(Rgb::parse(b"rgbi:0.0/0.5/1.0"), Some(Rgb::new(0, 127, 255)));
                assert_eq!(Rgb::parse(b"rgbi:1/0/1"), Some(Rgb::new(255, 0, 255)));
                assert_eq!(Rgb::parse(b"rgbi:1.5/0/0"), None);
                assert_eq!(Rgb::parse(b"rgbi:-0.1/0/0"), None);
            }),
            case("t4::color::parse_hash_3_6_9_12_digits", || {
                assert_eq!(Rgb::parse(b"#f08"), Some(Rgb::new(0xFF, 0x00, 0x88)));
                assert_eq!(Rgb::parse(b"#123456"), Some(Rgb::new(0x12, 0x34, 0x56)));
                assert_eq!(Rgb::parse(b"#123456789"), Some(Rgb::new(0x12, 0x45, 0x78)));
                assert_eq!(
                    Rgb::parse(b"#abcd1234ef01"),
                    Some(Rgb::new(0xAB, 0x12, 0xEE))
                );
                assert_eq!(Rgb::parse(b"#1234"), None);
            }),
            case("t4::color::parse_palette_entry", || {
                assert_eq!(
                    parse_palette_entry(b"5=#112233"),
                    Some((5, Rgb::new(0x11, 0x22, 0x33)))
                );
                assert_eq!(
                    parse_palette_entry(b"255=rgb:ff/00/aa"),
                    Some((255, Rgb::new(0xFF, 0x00, 0xAA)))
                );
                assert_eq!(parse_palette_entry(b"256=#ffffff"), None);
                assert_eq!(parse_palette_entry(b"no_equals"), None);
            }),
            case("t4::color::wcag_contrast_and_luminance", || {
                let black = Rgb::new(0, 0, 0);
                let white = Rgb::new(255, 255, 255);
                assert!((black.luminance() - 0.0).abs() < 1e-6);
                assert!((white.luminance() - 1.0).abs() < 1e-6);
                assert!((white.contrast(black) - 21.0).abs() < 1e-3);
                assert!((black.contrast(white) - 21.0).abs() < 1e-3);
                assert!((white.contrast(white) - 1.0).abs() < 1e-6);
            }),
            case("t4::color::generate_256_palette_preserves_0_to_15", || {
                let mut pal = DEFAULT_PALETTE;
                pal[0] = Rgb::new(10, 20, 30);
                pal[15] = Rgb::new(240, 230, 220);
                let generated = generate_256_color(
                    pal,
                    PaletteMask::default(),
                    Rgb::new(15, 15, 25),
                    Rgb::new(250, 250, 250),
                    false,
                );
                assert_eq!(generated[0], pal[0]);
                assert_eq!(generated[15], pal[15]);
                // Cube corners and grayscale ramp are populated.
                assert_ne!(generated[16], generated[231]);
                assert_ne!(generated[232], generated[255]);
            }),
            case("t4::color::osc_10_11_12_set_query_reset", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                t.set_default_foreground(Some(Rgb::new(0xAA, 0xBB, 0xCC)));
                t.set_default_background(Some(Rgb::new(0x10, 0x20, 0x30)));
                t.feed_with_effects(b"\x1b]10;rgb:11/22/33\x1b\\", &mut fx);
                assert_eq!(
                    t.colors().foreground.get(),
                    Some(Rgb::new(0x11, 0x22, 0x33))
                );
                t.feed_with_effects(b"\x1b]10;?\x07", &mut fx);
                assert_eq!(fx.bytes, b"\x1b]10;rgb:1111/2222/3333\x07");
                fx.bytes.clear();
                t.feed_with_effects(b"\x1b]110\x1b\\", &mut fx);
                assert_eq!(
                    t.colors().foreground.get(),
                    Some(Rgb::new(0xAA, 0xBB, 0xCC))
                );
            }),
            case("t4::color::osc_4_104_palette_set_query_reset", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                t.feed_with_effects(b"\x1b]4;1;#ff0080;2;rgb:00/ff/40\x1b\\", &mut fx);
                assert_eq!(t.colors().palette.current[1], Rgb::new(0xFF, 0x00, 0x80));
                assert_eq!(t.colors().palette.current[2], Rgb::new(0x00, 0xFF, 0x40));
                t.feed_with_effects(b"\x1b]4;1;?\x1b\\", &mut fx);
                assert_eq!(fx.bytes, b"\x1b]4;1;rgb:ffff/0000/8080\x1b\\");
                t.feed_with_effects(b"\x1b]104;1\x1b\\", &mut fx);
                assert_eq!(t.colors().palette.current[1], DEFAULT_PALETTE[1]);
                assert_eq!(t.colors().palette.current[2], Rgb::new(0x00, 0xFF, 0x40));
                t.feed_with_effects(b"\x1b]104\x1b\\", &mut fx);
                assert_eq!(t.colors().palette.current[2], DEFAULT_PALETTE[2]);
            }),
            case("t4::color::full_reset_restores_default_colors", || {
                let mut t = Terminal::new(Config::new(80, 24));
                t.set_default_foreground(Some(Rgb::new(1, 2, 3)));
                t.feed(b"\x1b]10;#abcdef\x1b\\");
                assert_eq!(
                    t.colors().foreground.get(),
                    Some(Rgb::new(0xAB, 0xCD, 0xEF))
                );
                t.feed(b"\x1bc");
                assert_eq!(t.colors().foreground.get(), Some(Rgb::new(1, 2, 3)));
            }),
        ]
    }
}

mod clipboard_unit_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t4::clipboard::is_text_mime_variants", || {
                assert!(is_text_mime(b"text/plain"));
                assert!(is_text_mime(b"text/plain;charset=utf-8"));
                assert!(is_text_mime(b"UTF8_STRING"));
                assert!(is_text_mime(b"TEXT"));
                assert!(is_text_mime(b"STRING"));
                assert!(!is_text_mime(b"text/html"));
                assert!(!is_text_mime(b"image/png"));
            }),
            case("t4::clipboard::base64_strict_required_and_optional", || {
                let mut out = Vec::new();
                assert_eq!(
                    base64_decode_strict(b"R2hvc3R0eQ==", Base64Padding::Required, &mut out),
                    Ok(7)
                );
                assert_eq!(out, b"Ghostty");
                // Missing padding rejected in Required mode, accepted in Optional mode.
                out.clear();
                assert!(
                    base64_decode_strict(b"R2hvc3R0eQ", Base64Padding::Required, &mut out).is_err()
                );
                assert_eq!(
                    base64_decode_strict(b"R2hvc3R0eQ", Base64Padding::Optional, &mut out),
                    Ok(7)
                );
                assert_eq!(out, b"Ghostty");
                // Whitespace and illegal chars rejected in both modes.
                out.clear();
                assert!(
                    base64_decode_strict(b"R2hv c3R0eQ==", Base64Padding::Required, &mut out)
                        .is_err()
                );
                assert!(base64_decode_strict(b"%%%", Base64Padding::Optional, &mut out).is_err());
            }),
            case(
                "t4::clipboard::base64_streaming_arbitrary_boundaries",
                || {
                    let mut dec = Base64Streaming::default();
                    let mut out = Vec::new();
                    dec.feed(b"R2h", &mut out).unwrap();
                    dec.feed(b"vc3R0", &mut out).unwrap();
                    dec.feed(b"eQ==", &mut out).unwrap();
                    dec.finish().unwrap();
                    assert_eq!(out, b"Ghostty");
                },
            ),
            case(
                "t4::clipboard::base64_streaming_independent_padded_chunks",
                || {
                    let mut dec = Base64Streaming::default();
                    let mut out = Vec::new();
                    dec.feed(b"R2hvc3Q=", &mut out).unwrap();
                    dec.feed(b"dHk=", &mut out).unwrap();
                    dec.finish().unwrap();
                    assert_eq!(out, b"Ghostty");
                },
            ),
            case(
                "t4::clipboard::base64_streaming_unpadded_tail_fails_finish",
                || {
                    let mut dec = Base64Streaming::default();
                    let mut out = Vec::new();
                    dec.feed(b"R2hvc3R0eQ", &mut out).unwrap();
                    assert!(dec.finish().is_err());
                },
            ),
            case(
                "t4::clipboard::kitty_metadata_sanitizes_id_and_last_key_wins",
                || {
                    match KittyMetadata::parse(b"type=bobr:type=read:loc=primary:id=*4 2*a-b_c+d.e")
                    {
                        KittyMetadataParse::Ok(m) => {
                            assert_eq!(m.op, KittyClipboardOp::Read);
                            assert_eq!(m.loc, ClipboardLocation::Primary);
                            assert_eq!(m.id, b"42a-b_c+d.e");
                        }
                        other => panic!("unexpected parse result: {other:?}"),
                    }
                    assert!(matches!(
                        KittyMetadata::parse(b"type=read:bare"),
                        KittyMetadataParse::Drop
                    ));
                    assert!(matches!(
                        KittyMetadata::parse(b"type=wdata:mime=!!!"),
                        KittyMetadataParse::InvalidValue(KittyClipboardOp::Wdata)
                    ));
                },
            ),
            case(
                "t4::clipboard::kitty_write_state_chunks_and_aliases",
                || {
                    let KittyMetadataParse::Ok(meta) = KittyMetadata::parse(b"type=write:id=t1")
                    else {
                        panic!("expected valid write metadata");
                    };
                    let mut st = KittyWriteState::new(&meta, 1024);
                    st.data(b"text/plain", b"SGVsbG8=").unwrap();
                    st.data(b"text/plain", b"V29ybGQ=").unwrap();
                    st.alias(b"text/plain", b"VVRGOF9TVFJJTkcgU1RSSU5H")
                        .unwrap();
                    let committed = st.commit().unwrap();
                    assert_eq!(committed.len(), 3);
                    assert_eq!(committed[0].mime, b"text/plain");
                    assert_eq!(committed[0].data, b"HelloWorld");
                    assert_eq!(committed[1].mime, b"UTF8_STRING");
                    assert_eq!(committed[1].data, b"HelloWorld");
                    assert_eq!(committed[2].mime, b"STRING");
                    assert_eq!(committed[2].data, b"HelloWorld");
                },
            ),
            case(
                "t4::clipboard::kitty_write_state_reused_mime_overwrites",
                || {
                    let KittyMetadataParse::Ok(meta) = KittyMetadata::parse(b"type=write") else {
                        panic!();
                    };
                    let mut st = KittyWriteState::new(&meta, 1024);
                    st.data(b"text/plain", b"YQ==").unwrap();
                    st.data(b"text/html", b"Yg==").unwrap();
                    st.data(b"text/plain", b"Yw==").unwrap();
                    let committed = st.commit().unwrap();
                    assert_eq!(committed.len(), 2);
                    assert_eq!(committed[0].data, b"c");
                    assert_eq!(committed[1].data, b"b");
                },
            ),
            case("t4::clipboard::kitty_write_state_enforces_max_size", || {
                let KittyMetadataParse::Ok(meta) = KittyMetadata::parse(b"type=write") else {
                    panic!();
                };
                let mut st = KittyWriteState::new(&meta, 4);
                st.data(b"text/plain", b"SGVsbA==").unwrap();
                assert_eq!(
                    st.data(b"text/plain", b"bw=="),
                    Err(KittyWriteError::TooLarge)
                );
            }),
            case(
                "t4::clipboard::kitty_grants_persistent_one_time_and_eviction",
                || {
                    let mut g = KittyGrants::default();
                    assert!(!g.use_grant(b"pw1", KittyGrantDir::Read));
                    g.grant(b"pw1", KittyGrantDir::Read, false);
                    assert!(g.use_grant(b"pw1", KittyGrantDir::Read));
                    assert!(g.use_grant(b"pw1", KittyGrantDir::Read));
                    assert!(!g.use_grant(b"pw1", KittyGrantDir::Write));

                    // One-time grant consumed even on direction mismatch.
                    g.grant(b"otp", KittyGrantDir::Read, true);
                    assert!(!g.use_grant(b"otp", KittyGrantDir::Write));
                    assert!(!g.use_grant(b"otp", KittyGrantDir::Read));

                    // Eviction beyond MAX_ENTRIES.
                    let mut g2 = KittyGrants::default();
                    for i in 0..=KittyGrants::MAX_ENTRIES {
                        g2.grant(format!("pw{i}").as_bytes(), KittyGrantDir::Write, false);
                    }
                    assert!(!g2.use_grant(b"pw0", KittyGrantDir::Write));
                    assert!(g2.use_grant(
                        format!("pw{}", KittyGrants::MAX_ENTRIES).as_bytes(),
                        KittyGrantDir::Write
                    ));
                },
            ),
            case(
                "t4::clipboard::osc52_and_iterm2_copy_write_dispatch",
                || {
                    let mut t = Terminal::new(Config::new(80, 24));
                    let mut fx = FullCollector {
                        enable_clipboard_write: true,
                        write_reply: Some(ClipboardWriteReply::Success { remember: false }),
                        ..FullCollector::default()
                    };
                    t.feed_with_effects(b"\x1b]52;p;aGVsbG8Ad29ybGQ=\x1b\\", &mut fx);
                    t.feed_with_effects(b"\x1b]52;s;\x1b\\", &mut fx);
                    t.feed_with_effects(b"\x1b]1337;Copy=:aVRlcm0=\x1b\\", &mut fx);
                    assert_eq!(fx.writes.len(), 3);
                    assert_eq!(fx.writes[0].0, ClipboardLocation::Primary);
                    assert_eq!(fx.writes[0].1[0].1, b"hello\0world");
                    assert_eq!(fx.writes[1].0, ClipboardLocation::Selection);
                    assert!(fx.writes[1].1.is_empty());
                    assert_eq!(fx.writes[2].0, ClipboardLocation::Standard);
                    assert_eq!(fx.writes[2].1[0].1, b"iTerm");
                },
            ),
            case("t4::clipboard::osc52_read_success_and_denied", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector {
                    enable_clipboard_read: true,
                    read_reply: Some(ClipboardReadReply::Success {
                        contents: vec![OwnedClipboardContent {
                            mime: b"text/plain".to_vec(),
                            data: b"hello".to_vec(),
                        }],
                        available: Vec::new(),
                        remember: false,
                    }),
                    ..FullCollector::default()
                };
                t.feed_with_effects(b"\x1b]52;p;?\x07", &mut fx);
                assert_eq!(fx.pty, b"\x1b]52;p;aGVsbG8=\x07");
                fx.pty.clear();
                fx.read_reply = Some(ClipboardReadReply::Denied);
                t.feed_with_effects(b"\x1b]52;c;?\x1b\\", &mut fx);
                assert_eq!(fx.pty, b"\x1b]52;c;\x1b\\");
            }),
            case("t4::clipboard::kitty_5522_write_and_grant_remember", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector {
                    enable_clipboard_write: true,
                    write_reply: Some(ClipboardWriteReply::Success { remember: true }),
                    ..FullCollector::default()
                };
                for seq in [
                    b"\x1b]5522;type=write:id=g1:pw=c2VjcmV0:name=YXBw\x1b\\".as_slice(),
                    b"\x1b]5522;type=wdata:mime=dGV4dC9wbGFpbg==;aGk=\x1b\\".as_slice(),
                    b"\x1b]5522;type=wdata\x1b\\".as_slice(),
                    b"\x1b]5522;type=write:id=g2:pw=c2VjcmV0:name=YXBw\x1b\\".as_slice(),
                    b"\x1b]5522;type=wdata\x1b\\".as_slice(),
                ] {
                    t.feed_with_effects(seq, &mut fx);
                }
                assert_eq!(fx.writes.len(), 2);
                assert!(!fx.writes[0].3);
                assert!(fx.writes[0].4);
                assert!(fx.writes[1].3);
                assert_eq!(
                    fx.pty,
                    b"\x1b]5522;type=write:status=DONE:id=g1\x1b\\\x1b]5522;type=write:status=DONE:id=g2\x1b\\"
                );
            }),
            case(
                "t4::clipboard::kitty_5522_read_targets_listing_and_data",
                || {
                    let mut t = Terminal::new(Config::new(80, 24));
                    let mut fx = FullCollector {
                        enable_clipboard_read: true,
                        read_reply: Some(ClipboardReadReply::Success {
                            contents: vec![OwnedClipboardContent {
                                mime: b"text/plain".to_vec(),
                                data: b"hi".to_vec(),
                            }],
                            available: vec![b"text/plain".to_vec(), b"image/png".to_vec()],
                            remember: false,
                        }),
                        ..FullCollector::default()
                    };
                    // "." and "text/plain" -> base64(". text/plain") = "LiB0ZXh0L3BsYWlu"
                    t.feed_with_effects(
                        b"\x1b]5522;type=read:id=r1;LiB0ZXh0L3BsYWlu\x1b\\",
                        &mut fx,
                    );
                    assert_eq!(
                    fx.pty,
                    concat!(
                        "\x1b]5522;type=read:status=OK:id=r1\x1b\\",
                        "\x1b]5522;type=read:status=DATA:id=r1:mime=Lg==;dGV4dC9wbGFpbiBpbWFnZS9wbmcK\x1b\\",
                        "\x1b]5522;type=read:status=DATA:id=r1:mime=dGV4dC9wbGFpbg==;aGk=\x1b\\",
                        "\x1b]5522;type=read:status=DONE:id=r1\x1b\\",
                    )
                    .as_bytes()
                );
                },
            ),
        ]
    }
}

mod terminal_protocol_tests {
    use super::*;

    pub fn cases() -> Vec<Case> {
        vec![
            case("t4::protocol::title_and_pwd_callbacks", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1b]2;Hello Title\x1b\\\x1b]7;file:///tmp\x1b\\", &mut fx);
                assert_eq!(t.title(), "Hello Title");
                assert_eq!(t.pwd(), "file:///tmp");
                assert_eq!(fx.titles, vec!["Hello Title"]);
                assert_eq!(fx.pwds, vec!["file:///tmp"]);
            }),
            case("t4::protocol::iterm2_current_dir_sets_pwd", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1b]1337;CurrentDir=/var/log\x1b\\", &mut fx);
                assert_eq!(t.pwd(), "/var/log");
                assert_eq!(fx.pwds, vec!["/var/log"]);
            }),
            case("t4::protocol::title_report_csi_21_t_opt_in", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.set_title("Secret");
                t.feed_with_effects(b"\x1b[21t", &mut fx);
                assert!(fx.pty.is_empty());
                t.set_title_report_enabled(true);
                t.feed_with_effects(b"\x1b[21t", &mut fx);
                assert_eq!(fx.pty, b"\x1b]lSecret\x1b\\");
            }),
            case("t4::protocol::mouse_shape_and_reset", || {
                let mut t = Terminal::new(Config::new(80, 24));
                assert_eq!(t.mouse_shape(), MouseShape::Text);
                t.feed(b"\x1b]22;pointer\x1b\\");
                assert_eq!(t.mouse_shape(), MouseShape::Pointer);
                t.feed(b"\x1b]22;xterm\x1b\\");
                assert_eq!(t.mouse_shape(), MouseShape::Text);
                t.feed(b"\x1b]22;wait\x1b\\");
                assert_eq!(t.mouse_shape(), MouseShape::Wait);
                t.feed(b"\x1b]22;\x1b\\");
                assert_eq!(t.mouse_shape(), MouseShape::Text);
            }),
            case("t4::protocol::mouse_shift_capture_states", || {
                let mut t = Terminal::new(Config::new(80, 24));
                assert_eq!(t.mouse_shift_capture(), None);
                t.feed(b"\x1b[>1s");
                assert_eq!(t.mouse_shift_capture(), Some(true));
                t.feed(b"\x1b[>0s");
                assert_eq!(t.mouse_shift_capture(), Some(false));
            }),
            case("t4::protocol::decrqss_sgr_cursor_margins", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                t.feed_with_effects(b"\x1b[1;31m\x1bP$qm\x1b\\", &mut fx);
                assert_eq!(fx.bytes, b"\x1bP1$r0;1;31m\x1b\\");
                fx.bytes.clear();
                t.feed_with_effects(b"\x1b[5 q\x1bP$q q\x1b\\", &mut fx);
                assert_eq!(fx.bytes, b"\x1bP1$r5 q\x1b\\");
                fx.bytes.clear();
                t.feed_with_effects(b"\x1b[3;10r\x1bP$qr\x1b\\", &mut fx);
                assert_eq!(fx.bytes, b"\x1bP1$r3;10r\x1b\\");
                fx.bytes.clear();
                t.feed_with_effects(b"\x1bP$qunknown\x1b\\", &mut fx);
                assert_eq!(fx.bytes, b"\x1bP0$r\x1b\\");
            }),
            case("t4::protocol::xtgettcap_terminfo_name_and_rgb", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                assert!(t.set_terminfo_name(Some("xterm-ghostty")));
                // hex("TN") = "544E", hex("RGB") = "524742"
                t.feed_with_effects(b"\x1bP+q544E;524742\x1b\\", &mut fx);
                assert!(
                    fx.bytes
                        .starts_with(b"\x1bP1+r544E=787465726D2D67686F73747479\x1b\\")
                );
                assert!(fx.bytes.ends_with(b"\x1bP1+r524742=38\x1b\\"));
            }),
            case("t4::protocol::decrqcra_and_xtchecksum_opt_in", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                t.feed(b"AB");
                t.feed_with_effects(b"\x1b[7;1;1;1;1;2*y", &mut fx);
                assert!(fx.bytes.is_empty());
                t.set_xt_checksum_report(true);
                t.feed_with_effects(b"\x1b[7;1;1;1;1;2*y", &mut fx);
                assert!(fx.bytes.starts_with(b"\x1bP7!~"));
                assert!(fx.bytes.ends_with(b"\x1b\\"));
            }),
            case("t4::protocol::xtchecksum_default_survives_reset", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = ReplyCollector::default();
                assert!(t.set_default_xt_checksum(0b00001));
                assert!(!t.set_default_xt_checksum(0b100000));
                t.set_xt_checksum_report(true);
                t.feed(b"\x1bcA");
                t.feed_with_effects(b"\x1b[1;1;1;1;1;1*y", &mut fx);
                let positive = fx.bytes.clone();
                fx.bytes.clear();
                assert!(t.set_default_xt_checksum(0));
                t.feed(b"\x1bcA");
                t.feed_with_effects(b"\x1b[1;1;1;1;1;1*y", &mut fx);
                assert_ne!(positive, fx.bytes);
            }),
            case("t4::protocol::desktop_notifications_osc_9_and_777", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1b]9;Build done\x1b\\", &mut fx);
                t.feed_with_effects(b"\x1b]777;notify;CI;Passed\x1b\\", &mut fx);
                assert_eq!(fx.notifications.len(), 2);
                assert_eq!(fx.notifications[0], (Vec::new(), b"Build done".to_vec()));
                assert_eq!(fx.notifications[1], (b"CI".to_vec(), b"Passed".to_vec()));
            }),
            case("t4::protocol::progress_report_osc_9_4_states", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(
                    b"\x1b]9;4;1;42\x1b\\\x1b]9;4;3\x1b\\\x1b]9;4;2;99\x1b\\\x1b]9;4;4;50\x1b\\\x1b]9;4;0\x1b\\",
                    &mut fx,
                );
                assert_eq!(
                    fx.progress,
                    vec![
                        (ProgressState::Set, Some(42)),
                        (ProgressState::Indeterminate, None),
                        (ProgressState::Error, Some(99)),
                        (ProgressState::Pause, Some(50)),
                        (ProgressState::Remove, None),
                    ]
                );
            }),
            case(
                "t4::protocol::program_status_osc_7501_query_and_records",
                || {
                    let mut t = Terminal::new(Config::new(80, 24));
                    let mut fx = FullCollector::default();
                    t.feed_with_effects(b"\x1b]7501;?\x1b\\", &mut fx);
                    assert_eq!(
                        fx.pty,
                        b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"
                    );
                    t.feed_with_effects(
                        b"\x1b]7501;state=working:app=build:id=1:progress=50:title=Q29tcGlsaW5n\x1b\\",
                        &mut fx,
                    );
                    assert_eq!(fx.program_status.len(), 1);
                    let r = &fx.program_status[0];
                    assert_eq!(r.state, ProgramStatusState::Working);
                    assert_eq!(r.app, b"build");
                    assert_eq!(r.id, b"1");
                    assert_eq!(r.progress, 50);
                    assert_eq!(r.title, b"Compiling");
                },
            ),
            case("t4::protocol::semantic_prompt_osc_133_events", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(
                    b"\x1b]133;A\x1b\\\x1b]133;C;cmdline_url=ls%20-la\x1b\\\x1b]133;D;0\x1b\\",
                    &mut fx,
                );
                assert_eq!(fx.semantic_prompts.len(), 3);
                assert_eq!(fx.semantic_prompts[0].kind, SemanticPromptKind::PromptStart);
                assert_eq!(fx.semantic_prompts[1].command, b"ls -la");
                assert_eq!(fx.semantic_prompts[2].exit_code, Some(0));
            }),
            case("t4::protocol::unknown_osc_and_apc_with_cap", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.set_unknown_max_bytes(8);
                t.feed_with_effects(b"\x1b]9999;hello\x07", &mut fx);
                t.feed_with_effects(b"\x1b_abcdefghij\x1b\\", &mut fx);
                assert_eq!(fx.unknown_oscs.len(), 1);
                assert_eq!(fx.unknown_oscs[0].0, b"9999;hel");
                assert!(fx.unknown_oscs[0].1);
                assert_eq!(fx.unknown_oscs[0].2, OscTerminator::Bel);
                assert_eq!(fx.unknown_apcs.len(), 1);
                assert_eq!(fx.unknown_apcs[0].0, b"abcdefgh");
                assert!(fx.unknown_apcs[0].1);
            }),
            case("t4::protocol::aborted_apc_does_not_fire_unknown", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.set_unknown_max_bytes(64);
                t.feed_with_effects(b"\x1b_partial\x18", &mut fx);
                assert!(fx.unknown_apcs.is_empty());
            }),
            case(
                "t4::protocol::glyph_protocol_toggle_clears_glossary",
                || {
                    let mut t = Terminal::new(Config::new(80, 24));
                    let mut fx = FullCollector::default();
                    t.set_unknown_max_bytes(64);
                    t.set_glyph_protocol(true);
                    t.feed_with_effects(b"\x1b_25a1;0041\x1b\\", &mut fx);
                    assert!(fx.unknown_apcs.is_empty());
                    assert!(t.glyph_protocol());
                    t.set_glyph_protocol(false);
                    assert!(!t.glyph_protocol());
                    t.feed_with_effects(b"\x1b_25a1;0042\x1b\\", &mut fx);
                    assert_eq!(fx.unknown_apcs.len(), 1);
                },
            ),
            case("t4::protocol::reset_callback_fires_on_ris", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1bc", &mut fx);
                assert_eq!(fx.resets, 1);
            }),
            case("t4::protocol::memory_usage_reports_pages_and_bytes", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let fresh = t.memory_usage();
                assert!(fresh.primary.pages >= 1);
                assert!(fresh.primary.resident_bytes > 0);
                for i in 0..4000 {
                    t.feed(format!("line {i}\r\n").as_bytes());
                }
                let after = t.memory_usage();
                assert!(after.primary.pages > fresh.primary.pages);
                assert!(after.primary.resident_bytes > fresh.primary.resident_bytes);
            }),
            case("t4::protocol::kitty_5522_no_write_callback_enosys", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1b]5522;type=write:id=x1\x1b\\", &mut fx);
                assert_eq!(fx.pty, b"\x1b]5522;type=write:status=ENOSYS:id=x1\x1b\\");
            }),
            case("t4::protocol::kitty_5522_no_read_callback_eperm", || {
                let mut t = Terminal::new(Config::new(80, 24));
                let mut fx = FullCollector::default();
                t.feed_with_effects(b"\x1b]5522;type=read:id=r1;dGV4dC9wbGFpbg==\x1b\\", &mut fx);
                assert_eq!(fx.pty, b"\x1b]5522;type=read:status=EPERM:id=r1\x1b\\");
            }),
        ]
    }
}
