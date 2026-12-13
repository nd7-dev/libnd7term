# Plan

Legend: `[x]` done, `[~]` partly done with the remainder noted, `[ ]` not
started, `[-]` dropped with the reason noted.

## Spike

- [x] **S1 — `libnd7term` design and `libghostty-vt` ABI spike.**
  - Pin Ghostty `vt-1.1.0` (`58deb5fb`) and build the offline `libghostty-vt` oracle (full and `-kitty_graphics`).
  - Inventory the `libghostty-vt` 1.1.0 C ABI (211 symbols, 217 types, feature gates, and Ghostty Zig test counts).
  - Read Ghostty's `src/terminal/`, `src/input/`, and `src/unicode/` and write a design note verifying and updating [DESIGN.md](DESIGN.md) §3.
  - Convert the repo into a Cargo workspace and add the `crates/nd7term-vt-abi` shim skeleton with layout and symbol checks.
  - Prototype the parser, UTF-8 stream, and page-based grid in `nd7term` and wire them into the shim.
  - Set up the offline ABI differential test harness and fuzzer against `libghostty-vt`.
  - Measure throughput against `vte`, `alacritty_terminal`, and `libghostty-vt`.
  - Deliverable: `docs/spikes/2026-12-12-S1-design.md` plus workspace prototype and offline harness. Time-box: 5 working days (2026-12-14 to 2026-12-18).

## Milestones

- [x] **C0.** Seed `docs/EXCEPTIONS.md`, `tests/conformance/expected_failures.txt` ratchet, CI ABI checks, all 457 non-kitty C ABI tests, and 138 T0 parser/stream tests (595 translated Ghostty tests total; remaining T1–T6 internal core slices added at the start of each milestone).

- [x] **T0.** Parser + UTF-8 stream + fuzzing harness (138/138 T0 parser/stream/continuation/action conformance tests passing with 0 xfail, 151/457 C ABI conformance tests passing, safe-Rust bulk UTF-8 ground-state fast path at 884 MiB/s CJK parser throughput, 20/20 curated differential corpus and 500/500 deterministic differential fuzz seeds with 0 divergences against `libghostty-vt` 1.1.0).
- [x] **T1.** Page/grid storage, print, cursor movement, erase, insert/delete,
  scroll regions, SGR (offline-generated 3-stage Unicode width & grapheme LUT verified across all 1,114,112 codepoints, bounded per-page grapheme & OSC 8 hyperlink storage, cell protection, scroll regions `DECSTBM`/`DECSLRM`, edit/shift ops `ICH`/`DCH`/`IL`/`DL`/`ECH`/`DECIC`/`DECDC`/`DECBI`/`DECFI`/`SU`/`SD`/`REP`/`DECALN`, `DECSC`/`DECRC`/`SCOSC`/`SCORC`, `DECSCA`/`SPA`/`EPA`/`DECSED`/`DECSEL`, `RIS`/`DECSTR`; 83/83 T1 conformance tests passing with 0 xfail, 159/457 C ABI conformance tests passing, 30/30 curated differential corpus and 500/500 T1 differential fuzz seeds with 0 divergences against `libghostty-vt` 1.1.0, ~900 MiB/s ASCII / ~130 MiB/s CJK terminal throughput).
- [x] **T2.** DEC/ANSI modes, alternate screen, tabstops, charsets, query
  responses (full 44-mode `ModeState` with defaults/`XTSAVE`/`XTRESTORE`/DECRPM & `ghostty_mode_report_encode`, primary/alternate screen switching `?47`/`?1047`/`?1049` with independent saved cursors & no alt scrollback, reverse wrap `?45`/`?1045`, per-column `Tabstops` bitset `HTS`/`TBC`/`CHT`/`CBT`, G0–G3/GL/GR/`SS2`/`SS3` charsets including DEC Special Graphics & British, per-screen 8-entry Kitty keyboard stack, DA1/2/3 + DSR + DECRQM + XTVERSION + Kitty/modifyOtherKeys queries & C ABI terminal mode/effect callbacks; 60/60 T2 conformance tests passing with 0 xfail, 186/457 C ABI conformance tests passing, 40/40 curated differential corpus and 500/500 T2 differential fuzz seeds with 0 divergences including PTY replies against `libghostty-vt` 1.1.0).
- [x] **T3.** Resize/reflow + byte-capped scrollback (`Terminal::resize` & `ghostty_terminal_resize` with soft-wrap logical-line reflow, wide-char `SpacerHead`/`SpacerTail` & grapheme/hyperlink/style preservation, `resize_pull_scrollback`, alt-screen non-reflow, byte/line scrollback caps `GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_{BYTES,LINES}`, pixel geometry `width_px`/`height_px`, `size_report` encoder & `ghostty_size_report_encode`, mode 2048 in-band size reports & mode 2026 `render_hold`, `CSI 8 t` `resize_window`, viewport scrolling `Top`/`Bottom`/`Delta`/`Row`/`DeltaPrompt` & `ghostty_terminal_scroll_viewport` + `scrollbar` + `viewport_active`, OSC 133 semantic prompt row markers & `cursor_at_prompt`, tracked grid refs `ghostty_terminal_grid_ref_track` / `ghostty_tracked_grid_ref_*`; 42/42 T3 conformance tests passing with 0 xfail, 225/457 C ABI conformance tests passing, 40/40 corpus + 12/12 resize/scroll differential scenarios + 500/500 fuzz seeds with 0 divergences against `libghostty-vt` 1.1.0).
- [x] **T4.** OSC family, dynamic colors, metadata, clipboard, and effects (`nd7term::color` with 782-entry X11 table, `rgb:`/`rgbi:`/`#` parsing, WCAG luminance/contrast, CIELAB `generate_256_color`, and all 12 `ghostty_color_*` + `ghostty_color_scheme_report_encode` C APIs; dynamic terminal colors & OSC 4/5/10–19/104/105/110–119 queries; title/PWD/title-report `CSI 21 t`, 34 W3C/xterm `MouseShape` values, `mouse_shift_capture`, `memory_usage`, `reset` callback; DCS `DECRQSS` & `XTGETTCAP` with `terminfo_name`, `DECRQCRA`/`XTCHECKSUM` opt-in & reset-surviving default, allocator error flag `vt_processing_error`; OSC 9/777 desktop notifications, OSC 9;4 progress reports, OSC 7501 program status, OSC 133 semantic prompt events, unknown OSC/APC capture with `unknown_max_bytes`, `25a1;` glyph protocol; OSC 52, iTerm2 OSC 1337 Copy/CurrentDir, and Kitty OSC 5522 chunked multi-MIME clipboard protocol with password grants and strict RFC 4648 streaming base64; 44/44 T4 conformance tests passing with 0 xfail, 290/457 C ABI conformance tests passing, 40/40 corpus + 500/500 fuzz seeds with 0 divergences against `libghostty-vt` 1.1.0).
- [x] **T5.** Input encoding (focus `CSI I`/`CSI O` in `nd7term::focus`; paste safety `is_safe`/`is_safe_with`, bracketed/unbracketed encoding, xterm control stripping, and `ghostty_terminal_paste` including Kitty mode 5522 paste events with one-time passwords in `nd7term::paste`; mouse event/encoder across X10, UTF-8, SGR, URXVT, and SGR-Pixels with viewport bounds, button modes, and motion cell deduplication in `nd7term::mouse`; keyboard event/encoder across legacy PC function keys, DECBKM, xterm `modifyOtherKeys` mode 2, fixterms CSI u, all 5 Kitty keyboard protocol flags, and `win32-input-mode` with 176 physical keys & Windows scan codes in `nd7term::key`; 44/44 T5 conformance tests passing with 0 xfail, 338/457 C ABI conformance tests passing, 211/211 ABI symbols, 217/217 manifest types, 40/40 corpus differential checks with 0 divergences against `libghostty-vt` 1.1.0).
- [ ] **T6.** `snapshot_vt` + `format_text`.

## Consumer readiness

- `nd7-core`'s **F1 / F3** (headless server + CLI) require **T0–T3 + T6**.
- `nd7-core`'s **F5** (native macOS attach client) additionally requires
  **T4–T5** and `nd7-render`.
