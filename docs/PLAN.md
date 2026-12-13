# Plan

Legend: `[x]` done, `[~]` partly done with the remainder noted, `[ ]` not
started, `[-]` dropped with the reason noted.

## Spike

- [ ] **S1 — `libnd7term` design spike.**
  - Pin a Ghostty commit and record it.
  - Read Ghostty's `src/terminal/` and `src/input/` at that commit and write a
    design note covering page layout, parser, stream, reflow, and snapshot
    serialization — verifying or correcting [DESIGN.md](DESIGN.md) §3.
  - Prototype the parser and grid in Rust.
  - Measure throughput against `vte` and `alacritty_terminal` (bench-only
    dev-dependencies).
  - Set up the offline differential test harness against Ghostty.
  - Deliverable: `docs/spikes/<date>-S1-design.md` plus prototype code.
    Time-box: proposed in the S1 plan before starting.

## Milestones

- [ ] **T0.** Parser + UTF-8 stream + fuzzing harness.
- [ ] **T1.** Page/grid storage, print, cursor movement, erase, insert/delete,
  scroll regions, SGR.
- [ ] **T2.** DEC/ANSI modes, alternate screen, tabstops, charsets, query
  responses.
- [ ] **T3.** Resize/reflow + byte-capped scrollback.
- [ ] **T4.** OSC family surfaced as typed events.
- [ ] **T5.** Input encoding (legacy + kitty keyboard, mouse, bracketed paste,
  focus).
- [ ] **T6.** `snapshot_vt` + `format_text`.

## Consumer readiness

- `nd7-core`'s **F1 / F3** (headless server + CLI) require **T0–T3 + T6**.
- `nd7-core`'s **F5** (native macOS attach client) additionally requires
  **T4–T5** and `nd7-render`.
