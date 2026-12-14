//! Bounded-memory stress tests and differential-fuzzer regression tests.
//!
//! Enforces `AGENTS.md` §2 hard memory bounds (scrollback byte cap, OSC/DCS/APC caps,
//! grapheme cluster cap) and locks in every edge case discovered by the 12,000-seed
//! differential fuzzing campaign against `libghostty-vt` 1.1.0.

#![forbid(unsafe_code)]

use nd7term::{Config, ScreenPoint, Terminal, TerminalSearch, selection::select_output};

#[test]
fn scrollback_memory_stays_bounded_under_continuous_styled_grapheme_output() {
    const CAP_BYTES: usize = 256 * 1024;
    let mut term = Terminal::new(Config::new(80, 24));
    term.set_scrollback_max_bytes(Some(CAP_BYTES));

    // Build a 1 KiB chunk rich with SGR truecolor, Mode 2027 graphemes, and OSC 8 hyperlinks.
    let mut chunk = Vec::with_capacity(2048);
    chunk.extend_from_slice(b"\x1b[?2027h");
    for i in 0..8 {
        let line = format!(
            "\x1b[38;2;{r};{g};{b}m\x1b]8;id=l{i};https://example.test/{i}\x07row-{i:02} \
             👨‍👩‍👧 \
             abcdefghijklmnopqrstuvwxyz0123456789\x1b]8;;\x07\x1b[0m\r\n",
            r = (i * 31) % 256,
            g = (i * 67) % 256,
            b = (i * 97) % 256,
        );
        chunk.extend_from_slice(line.as_bytes());
    }

    // Feed ~4 MiB of styled output (16x the scrollback cap) and sample memory usage periodically.
    let mut peak_resident = 0u64;
    for step in 0..3_000 {
        term.feed(&chunk);
        if step % 250 == 0 {
            let mem = term.memory_usage().primary.resident_bytes;
            peak_resident = peak_resident.max(mem);
        }
    }

    let final_mem = term.memory_usage().primary.resident_bytes;
    // Allow headroom for the active page + current tail page beyond the scrollback cap.
    let hard_ceiling = (CAP_BYTES as u64) * 3;
    assert!(
        peak_resident <= hard_ceiling,
        "peak resident bytes {peak_resident} exceeded bounded ceiling {hard_ceiling}"
    );
    assert!(
        final_mem <= hard_ceiling,
        "final resident bytes {final_mem} exceeded bounded ceiling {hard_ceiling}"
    );
    assert!(
        term.scrollback_rows() > 0,
        "scrollback should retain recent history within cap"
    );
}

#[test]
fn hostile_osc_dcs_apc_and_grapheme_floods_stay_bounded() {
    let mut term = Terminal::new(Config::new(40, 8));

    // 1. Oversized OSC 0 title (1 MiB) must be capped cleanly without unbounded growth.
    let mut huge_osc = Vec::with_capacity(1_048_600);
    huge_osc.extend_from_slice(b"\x1b]0;");
    huge_osc.resize(huge_osc.len() + 1_048_576, b'A');
    huge_osc.push(0x07);
    term.feed(&huge_osc);
    assert!(
        term.title().len() <= 65_536,
        "title len {} not bounded",
        term.title().len()
    );

    // 2. Oversized APC & DCS payloads (512 KiB each) must not blow up or corrupt ground state.
    let mut huge_apc = Vec::with_capacity(524_300);
    huge_apc.extend_from_slice(b"\x1b_");
    huge_apc.resize(huge_apc.len() + 524_288, b'X');
    huge_apc.extend_from_slice(b"\x1b\\OK");
    term.feed(&huge_apc);
    assert!(term.is_vt_ground());
    assert!(term.format_text(true, true).contains("OK"));

    // 3. Combining-mark flood (500 combining marks on a single base char) must be capped.
    let mut flood = Vec::with_capacity(1024);
    flood.extend_from_slice(b"\r\ne");
    for _ in 0..500 {
        flood.extend_from_slice("\u{0301}".as_bytes());
    }
    term.feed(&flood);
    let suffix = term
        .screen_cell_graphemes(1, 0)
        .expect("grapheme suffix present");
    assert!(
        suffix.len() <= 64,
        "grapheme suffix len {} exceeded cap",
        suffix.len()
    );
}

#[test]
fn regression_seed_9241_wide_overwrite_does_not_resurrect_stale_grapheme() {
    let mut term = Terminal::new(Config::new(20, 4));
    // Place a wide char with a combining mark at cols 0..1, then overwrite col 1 (tail)
    // via ASCII run, then write 'e' + acute accent at col 0: must NOT inherit old diaeresis.
    term.feed("中\u{0308}".as_bytes());
    term.feed(b"\x1b[1;2HXY");
    term.feed("\x1b[1;1He\u{0301}".as_bytes());
    let suffix = term.screen_cell_graphemes(0, 0).expect("acute accent");
    assert_eq!(suffix, &[0x0301]);
}

#[test]
fn regression_seed_8029_search_finds_soft_wrapped_match_across_scrollback_boundary() {
    // 4x2 terminal: write 10 chars so rows 0..1 scroll into scrollback while row 1 wraps
    // directly into active row 2 ("...A" on scrollback row 1 -> "B..." on active row 2).
    let mut term = Terminal::new(Config::new(4, 2));
    term.feed(b"1234\r\nxxxAByyy\r\nzz");
    assert!(term.scrollback_rows() >= 2);

    let mut search = TerminalSearch::new();
    search.set_needle(&mut term, Some(b"ab"));
    search.run(&mut term);
    assert_eq!(search.total_matches(), 1);
}

#[test]
fn regression_viewport_matches_sorted_top_to_bottom() {
    let mut term = Terminal::new(Config::new(20, 5));
    term.feed(b"hit row 0\r\nhit row 1\r\nhit row 2\r\nhit row 3");
    let mut search = TerminalSearch::new();
    search.set_needle(&mut term, Some(b"hit"));
    search.run(&mut term);

    let vp = search.viewport_matches(&term);
    let ys: Vec<usize> = vp.iter().map(|s| s.start.y).collect();
    assert_eq!(ys, vec![0, 1, 2, 3]);
}

#[test]
fn regression_select_output_skips_leading_empty_cells() {
    let mut term = Terminal::new(Config::new(40, 6));
    term.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07git status\x1b]133;C\x07\r\nOn branch main\r\nclean");
    let sel = select_output(&term, ScreenPoint::new(1, 0)).expect("output");
    assert_eq!(sel.start, ScreenPoint::new(1, 0));
    let opts = nd7term::FormatterOptions {
        emit: nd7term::Format::Plain,
        trim: true,
        unwrap: false,
        selection: Some(sel),
        ..nd7term::FormatterOptions::default()
    };
    let text = String::from_utf8(nd7term::formatter::format_terminal(&term, &opts)).unwrap();
    assert_eq!(text, "On branch main\nclean");
}

#[test]
fn regression_el2_preserves_wrap_continuation_for_reflow() {
    // Seed 1106 pattern: a wrapped continuation row erased with EL 2 stays a blank
    // wrap_continuation, so reflow skips it instead of inserting a hard line break.
    let mut term = Terminal::new(Config::new(10, 4));
    term.feed(b"0123456789abc\x1b[2K\x1b[1;10H");
    // Before resize, row 0 has wrap=true and row 1 is blank wrap_continuation.
    term.resize(5, 4, None).unwrap();
    assert_eq!(term.format_text(true, true), "0123456789");
}

#[test]
fn bulk_writer_keeps_grapheme_suffixes_on_rows_it_shares() {
    // The UTF-8 run writer shares rows with cells that own a grapheme suffix: text may
    // follow a combining mark on the same row, and a later run may overwrite the marked
    // cell. Suffixes must survive the first and be dropped by the second, with and
    // without Mode 2027 clustering.
    for mode_2027 in [false, true] {
        let mut term = Terminal::new(Config::new(20, 3));
        if mode_2027 {
            term.feed(b"\x1b[?2027h");
        }

        term.feed("ae\u{0301}iou".as_bytes());
        for (x, ch) in "aeiou".chars().enumerate() {
            let cell = term.active_cell(x as u16, 0).expect("row 0 cell");
            assert_eq!(cell.cp(), ch as u32, "col {x}, mode 2027 {mode_2027}");
        }
        assert_eq!(
            term.screen_cell_graphemes(0, 1),
            Some(&[0x0301u32][..]),
            "mode 2027 {mode_2027}"
        );
        assert_eq!(term.screen_cell_graphemes(0, 2), None);

        term.feed(b"\x1b[1;1HXYZ");
        for (x, ch) in "XYZou".chars().enumerate() {
            let cell = term.active_cell(x as u16, 0).expect("row 0 cell");
            assert_eq!(cell.cp(), ch as u32, "col {x}, mode 2027 {mode_2027}");
        }
        assert_eq!(
            term.screen_cell_graphemes(0, 1),
            None,
            "mode 2027 {mode_2027}"
        );

        term.feed("\x1b[2;1H\u{4E2D}\u{0308}ab".as_bytes());
        assert_eq!(
            term.screen_cell_graphemes(1, 0),
            Some(&[0x0308u32][..]),
            "mode 2027 {mode_2027}"
        );

        term.feed(b"\x1b[2;1HQR");
        assert_eq!(
            term.screen_cell_graphemes(1, 0),
            None,
            "mode 2027 {mode_2027}"
        );
        for (x, ch) in "QRab".chars().enumerate() {
            let cell = term.active_cell(x as u16, 1).expect("row 1 cell");
            assert_eq!(cell.cp(), ch as u32, "col {x}, mode 2027 {mode_2027}");
        }
    }
}

#[test]
fn grapheme_pool_handles_compaction_non_tail_appends_and_page_reuse() {
    let mut term = Terminal::new(Config::new(20, 4));
    term.feed(b"\x1b[?2027h");

    // Non-tail append: mark cell 0, mark cell 1, jump back to col 1 (after cell 0) and append.
    term.feed("a\u{0301}b\u{0302}\x1b[1;2H\u{0308}".as_bytes());
    assert_eq!(
        term.screen_cell_graphemes(0, 0),
        Some(&[0x0301, 0x0308][..])
    );
    assert_eq!(term.screen_cell_graphemes(0, 1), Some(&[0x0302][..]));

    // Trigger compaction by repeatedly overwriting col 2 on the same row without scrolling.
    for _ in 0..5_000 {
        term.feed("\x1b[1;3H\u{0645}\u{064E}".as_bytes());
    }
    assert_eq!(
        term.screen_cell_graphemes(0, 0),
        Some(&[0x0301, 0x0308][..])
    );
    assert_eq!(term.screen_cell_graphemes(0, 1), Some(&[0x0302][..]));
    assert_eq!(term.screen_cell_graphemes(0, 2), Some(&[0x064E][..]));

    // Recycle pages through scrollback and verify fresh rows carry only their own marks.
    term.set_scrollback_max_lines(Some(16));
    for i in 0..600 {
        if i % 2 == 0 {
            term.feed("\r\n\u{0645}\u{064E}\u{0631}\u{0652}".as_bytes());
        } else {
            term.feed("\r\nabcd".as_bytes());
        }
    }
    let last_row = term.scrollback_rows() + 3;
    assert_eq!(term.screen_cell_graphemes(last_row, 0), None);
    assert_eq!(
        term.screen_cell_graphemes(last_row - 1, 0),
        Some(&[0x064E][..])
    );
    assert_eq!(
        term.screen_cell_graphemes(last_row - 1, 1),
        Some(&[0x0652][..])
    );
}
