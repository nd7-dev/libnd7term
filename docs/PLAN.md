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
- [ ] **T3.** Resize/reflow + byte-capped scrollback.
- [ ] **T4.** OSC family surfaced as typed events.
- [ ] **T5.** Input encoding (legacy + kitty keyboard, mouse, bracketed paste,
  focus).
- [ ] **T6.** `snapshot_vt` + `format_text`.

## Consumer readiness

- `nd7-core`'s **F1 / F3** (headless server + CLI) require **T0–T3 + T6**.
- `nd7-core`'s **F5** (native macOS attach client) additionally requires
  **T4–T5** and `nd7-render`.
