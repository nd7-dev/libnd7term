# Conformance Exceptions

Deliberate behavioural divergences between `libnd7term` and Ghostty `vt-1.1.0` (`58deb5fb92503433c9da25047f9e7932b0ef1a2c`), per [ADR-0002](DECISIONS.md).

Any behaviour not listed here is a bug to fix, not an exception.

## v1 non-goals (feature-gated `GHOSTTY_UNSUPPORTED` in C ABI)

| Area | Ghostty behaviour | `libnd7term` behaviour | Rationale |
| --- | --- | --- | --- |
| Kitty graphics protocol | Implemented behind `-Dvt-features=kitty_graphics` | `ghostty_build_info(KITTY_GRAPHICS)` returns `false`; `ghostty_kitty_graphics_*` return `GHOSTTY_UNSUPPORTED` | v1 non-goal (`docs/DESIGN.md` §2) |
| Tmux control mode | Implemented behind `tmux_control_mode` | `ghostty_build_info(TMUX_CONTROL_MODE)` returns `false` | v1 non-goal (`docs/DESIGN.md` §2) |
| Sixel, iTerm2 inline images, DRCS, VT52 | Partial / app-level support | Ignored cleanly without mutating screen state | v1 non-goal (`docs/DESIGN.md` §2) |
| Scrollback LZ4 compression | Optional virtual-memory page compression | `ghostty_terminal_compress` returns `GHOSTTY_TERMINAL_COMPRESSION_RESULT_UNSUPPORTED`; `memory_usage.compression_supported = false` | Documented valid ABI response (`terminal.h`); deferred post-T6 |
| SIMD build info flag | `ghostty_build_info(SIMD)` reflects C++ Highway/simdutf build | `ghostty_build_info(SIMD)` returns `false` | Pure safe Rust (`#![forbid(unsafe_code)]`, `AGENTS.md` §2–§3) |

## Security defaults

| Area | Ghostty behaviour | `libnd7term` behaviour | Rationale |
| --- | --- | --- | --- |
| OSC 52 clipboard read | Configurable via effect callback | Never answered automatically; surfaced as a typed event for embedder policy | Safe query default (`AGENTS.md` §2) |
| Window title query (`CSI 21 t`) | Configurable via effect callback | Off by default; never replies automatically | Safe query default (`AGENTS.md` §2) |

## Embedder-owned policy

Policy-bearing OSC sequences (`OSC 0/2`, `OSC 7`, `OSC 8`, `OSC 9/777`, `OSC 52`, `OSC 133`, `OSC 7501`, `OSC 7577`) are parsed and surfaced as typed events or C ABI callbacks; `libnd7term` never performs host I/O or OS actions.

## Upstream bugs / edge-case exceptions

| Area | Ghostty `vt-1.1.0` behaviour | `libnd7term` behaviour | Rationale |
| --- | --- | --- | --- |
| Search 1-char match at `(0, 0)` on alternate screen | `src/terminal/search/screen.zig:722` prunes matches with `!tl.before(hl.endPin())` on `no_scrollback` screens, which uses strict `<` and drops a valid 1-cell match at `(0, 0)` where `endPin() == tl` | Preserves valid 1-cell matches at `(0, 0)` on both primary and alternate screens | Upstream off-by-one bug in Ghostty `vt-1.1.0` (`58deb5fb`), discovered by `scripts/difffuzz.sh 10000 1024 20 6 --full` |
