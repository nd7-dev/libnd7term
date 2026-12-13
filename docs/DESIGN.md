# libnd7term Design

Status: design accepted in nd7-core ADR-0009 (2026-12-12); repository split, `libghostty-vt` compatibility target, ABI shim crate, and Ghostty `vt-1.1.0` pin recorded in [ADR-0001–ADR-0004](DECISIONS.md). §3 verified against Ghostty `vt-1.1.0` (`58deb5fb`) in spike S1.

## 1. Purpose and non-goals

`libnd7term` is our headless VT terminal core in Rust, shared by:
- **`nd7d` (the server):** maintains per-block terminal state for `block.capture` and emits `0x04` VT replay snapshots when clients attach.
- **Clients (via `nd7-render`):** maintains a local terminal replica for GPU rendering, local reflow, and input encoding.

`libnd7term` is pure computation: no I/O, no threads, no clock, and no global state.

**Non-goals for v1:**
- Image protocols (kitty graphics protocol, sixel, iTerm2 inline images).
- DRCS (dynamically redefinable character sets).
- VT52 mode.
- Rendering and fonts (handled separately by `nd7-render`).

## 2. Naming and workspace layout

- Repository name: `libnd7term` (Cargo workspace).
- Core package: `nd7term` (at the repository root), pure safe Rust (`#![forbid(unsafe_code)]`). Built library artifacts are `libnd7term.*`.
- ABI shim package: `nd7term-vt-abi` (at `crates/nd7term-vt-abi`), exporting the `libghostty-vt` 1.1.0 C ABI as `staticlib`, `cdylib`, and `rlib` on top of `nd7term` (ADR-0003).
- In prose, the project is referred to as `libnd7term`.
- `nd7-core` consumes `nd7term` as a path dependency (`../libnd7term`) during local development, and as a git dependency once a remote exists.

## 3. Ghostty's terminal architecture, as a model

Verified against Ghostty tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, 2026-12-10; see [docs/spikes/2026-12-12-S1-design.md](spikes/2026-12-12-S1-design.md)):

- `Parser.zig` + `parse_table.zig` — comptime-generated 14-state DEC/ANSI state machine after Paul Williams' vt100.net parser, extended for `:` sub-parameters (`MAX_PARAMS = 24`, `MAX_INTERMEDIATE = 4`), emitting `print`, `execute`, CSI/ESC/OSC dispatch, DCS hook/put/unhook, and APC start/put/end actions.
- `stream.zig` + `UTF8Decoder.zig` + `stream_terminal.zig` — Bjoern Hoehrmann DFA UTF-8 decoder plus optional C++ SIMD (`simdutf`/`highway`, with scalar fallback) for printable-run scanning, emitting batched `print_slice` and high-level `stream.Action`s into `Terminal`.
- `Terminal.zig` + `ScreenSet.zig` + `Screen.zig` — primary and lazily allocated alternate screens, DEC/ANSI modes (with XTSAVE/XTRESTORE), tabstops, scroll regions (DECSTBM/DECSLRM), charsets, dynamic colors/palette, title, and cwd.
- `PageList.zig` + `page.zig` — doubly-linked list of ~384 KiB OS-page-aligned contiguous pages (`std_capacity = 215×215`) using relative byte offsets, demand-paged pools, packed 64-bit `Row` and `Cell` layouts, per-page ref-counted style sets, grapheme side storage (capped at 64 suffix codepoints), hyperlink tables, tracked `Pin`s across reflow, optional LZ4 scrollback compression, and byte + line scrollback caps.
- `osc.zig` (`osc/parsers/*`), `dcs.zig`, `csi.zig`, `sgr.zig`, `modes.zig`, `charsets.zig` — sequence and attribute handlers, including OSC 7501 (`program_status.zig`) and bounded unknown-OSC capture (`UNKNOWN_SEQUENCE`).
- `kitty/` — Kitty keyboard protocol stack and flags (plus Kitty graphics/clipboard/DnD).
- `src/input/` — key encoding (Kitty keyboard, Win32 input, legacy xterm + `modifyOtherKeys`), mouse encoding (X10/UTF-8/SGR/URxvt/SGR-Pixels), and paste safety/framing.
- `src/unicode/` — compressed 3-stage lookup tables generated from `uucode` (`0.2.0`) for codepoint width and mode-2027 grapheme segmentation.
- `formatter.zig`, `render.zig`, `Selection.zig`, `search/`, `snapshot/`, and `src/terminal/c/` + `include/ghostty/vt.h` — the stable 211-symbol `libghostty-vt` 1.1.0 C ABI (with 10 compile-time feature gates).

We use Ghostty's architecture as a design model and `libghostty-vt` 1.1.0 as our behavioural and C ABI compatibility target (ADR-0002, ADR-0003) — never as a build or runtime dependency.

## 4. `libnd7term` architecture (proposed)

### Modules

- `parser` — our own table-driven DEC state machine (not the `vte` crate).
- `stream` — UTF-8 decoding (with ASCII/plain-text fast path) dispatching to a `Handler` trait.
- `terminal` — primary/alternate screens, cursor, modes, scroll region, tabstops, charsets, title, and cwd state.
- `page` / `grid` — page-based row/cell storage with interned styles, grapheme side table, and hyperlink table; scrollback capped in bytes.
- `reflow` — line re-wrapping on resize, preserving tracked positions/selections.
- `sgr` — SGR attribute parsing and style encoding.
- `osc` — OSC sequence parsing and dispatch.
- `input` — key encoding (legacy xterm + kitty keyboard protocol), mouse encoding (X10 / SGR / urxvt), bracketed paste, and focus events.
- `query` — answers DA1/DA2, DSR, DECRQM, and XTVERSION through a caller-supplied write-back sink.
- `snapshot` — serializes terminal state to VT replay bytes (`0x04`) and formats plain text for `block.capture`.

### Embedder decides policy

`libnd7term` parses and surfaces the following as **events** and never acts on them itself:
- OSC 52 clipboard write and read requests
- OSC 8 hyperlinks
- OSC 9 / OSC 777 desktop notifications
- OSC 7 working directory reports
- OSC 133 shell prompt marks
- OSC 0 / OSC 2 window titles
- OSC 7501 (Program Status) and OSC 7577 (Program Resume) — parsed and surfaced only; never acted on by the library

### Security defaults

- OSC 52 **read** queries are never answered automatically.
- Window title reporting (`CSI 21 t`) is disabled.
- Hard length caps on OSC/DCS payloads and grapheme cluster sizes.
- No unbounded allocations driven by untrusted terminal input.

### Safety

- `#![forbid(unsafe_code)]` across the core `nd7term` crate, with an optional audited SIMD fast path gated behind a Cargo feature flag only if benchmarks justify it and an ADR records the decision.
- `unsafe` is permitted only inside `crates/nd7term-vt-abi` for C FFI exports, under `#![deny(unsafe_op_in_unsafe_fn)]` and `#![warn(clippy::undocumented_unsafe_blocks)]` (ADR-0003).

## 5. Safe Rust API

```rust
use nd7term::{Config, Event, RenderState, Terminal};
use nd7term::input::key::{Key, KeyAction, KeyEvent};
use nd7term::input::mouse::MouseEncoderSize;

let mut term = Terminal::new(Config::new(cols, rows));
let events: Vec<Event> = term.feed_events(bytes);       // or feed_with_effects(&mut impl Effects)
term.resize(cols, rows, None)?;

let mut render = RenderState::new();
render.update(&mut term);                               // incremental dirty rows, styles, cursor, colors

let plain: String = term.format_text(true, true);       // for block.capture
let html: String  = term.format_html();
let vt: Vec<u8>   = term.snapshot_vt();                 // VT attach replay (0x04)
let bin: Vec<u8>  = term.encode_snapshot()?;            // GHOSTSNP binary snapshot
let restored      = Terminal::from_snapshot(&bin)?;

let key_bytes   = term.encode_key(&key_event);
let paste_bytes = term.encode_paste(clipboard_bytes);
let focus_bytes = term.encode_focus(focus_event);
let mut mouse   = term.mouse_encoder(MouseEncoderSize { .. });
```

`nd7d` and `nd7-render` consume `nd7term`'s safe Rust API directly. The workspace crate `crates/nd7term-vt-abi` exports a `libghostty-vt` 1.1.0-compatible C ABI (`ghostty_*` symbols and `ghostty_type_json()` manifest) on top of `nd7term` for drop-in C compatibility and differential testing (ADR-0003). Native `nd7` clients still reach `nd7term` through `nd7-render`'s C ABI.

## 6. Conformance and quality plan

Behavioural compatibility targets `libghostty-vt` at the pinned commit (ADR-0002), with all deliberate divergences recorded in a single exceptions manifest (non-goals, security defaults, policy-as-events, and documented upstream bug exceptions):

- **Translated Ghostty tests:** translate in-scope Zig `test "..."` blocks from `src/terminal/` and `src/input/` (~3,481 tests, excluding Kitty graphics, tmux, and app keybindings) into Rust with MIT attribution.
- **Expected-failures ratchet:** `tests/conformance/expected_failures.txt` tracks not-yet-implemented conformance tests so CI stays green while failing on regressions or newly passing tests that have not been removed from the list.
- **ABI layout and symbol checks:** Rust layout tests (`crates/nd7term-vt-abi/tests/layout.rs`) verify all 217 types against Ghostty's `aarch64-macos.json` / `x86_64-linux-gnu.json` manifests in CI (zero C toolchain). Offline scripts verify exact 211-symbol parity (`scripts/abi-symbols.sh`) and `ghostty_type_json()` parity.
- **ABI-level differential golden tests:** a single C driver (`oracle/vtdriver.c`) written against `<ghostty/vt.h>` links either `libghostty-vt` (offline `-kitty_graphics` oracle build) or `nd7term-vt-abi`; identical streams must match byte-for-byte. Committed goldens allow `cargo test` without Zig or C.
- **Offline differential fuzzing:** generate random VT-ish byte streams and feed both ABI drivers; every divergence becomes a regression golden.
- **Unit tests** covering each escape-sequence family, mode toggle, scroll region, and edge case.
- **`vttest`** manual and scripted runs, and **`esctest`** automated via a small headless PTY host binary (`nd7term-host`).
- **`cargo-fuzz`** targets over `parser`, `stream`, and `reflow`.
- **Throughput benchmark** comparing against `vte`, `alacritty_terminal`, and `libghostty-vt` on large streams.
- **Scrollback memory-cap test** verifying RSS stays bounded under continuous output.

## 7. Attribution

Ghostty is MIT-licensed.
- Whenever logic or state tables are translated from Ghostty, include a file-header comment naming the Ghostty source path and the pinned reference commit.
- Add Ghostty's MIT licence text to a `THIRD_PARTY_NOTICES` file in the repository root.
- Record the pinned Ghostty commit hash used as the reference in S1's spike report.

## 8. Milestones

| Milestone | Scope | ABI coverage |
| --- | --- | --- |
| **C0** | Translate in-scope Ghostty tests (~3,481) and generate ABI differential goldens; seed `expected_failures.txt` ratchet and exceptions manifest | Layout + 211 symbol exports + harness green |
| **T0** | Parser + UTF-8 stream + fuzzing harness | `allocator`, `build_info`, `types`, `sys`, `vt_write`/`vt_write_until` |
| **T1** | Page/grid storage, print, cursor movement, erase, insert/delete, scroll regions, SGR, Unicode width tables | `terminal` core, `screen`, `grid_ref`, `sgr`, `style`, `color`, `unicode` |
| **T2** | DEC/ANSI modes, alternate screen, tabstops, charsets, query responses | `modes`, `color_scheme`, `size_report`, `terminal` modes/callbacks/reset |
| **T3** | Resize/reflow + byte-capped scrollback + tracked pins | `terminal_resize`, `scroll_viewport`, `grid_ref_tracked`, `compress` (`UNSUPPORTED`) |
| **T4** | OSC family surfaced as typed events | `osc`, `terminal` effect callbacks (title/pwd/clipboard/notifications/OSC 133/7501/unknown) |
| **T5** | Input encoding (legacy + kitty keyboard, mouse, bracketed paste, focus) | `key/*`, `mouse/*`, `focus`, `paste` |
| **T6** | `snapshot_vt` + `format_text` | `formatter` (plain/VT/HTML + extras), `continuation_*` |
| **Post-T6** | Optional client/persistence ABI features | `render_state`, `selection`, `search`, binary `snapshot` |

- `nd7-core`'s **F1 / F3** require **T0–T3 + T6**.
- `nd7-core`'s **F5** additionally requires **T4–T5** plus `nd7-render`.

## 9. Consumers

- **`nd7d`** (in `nd7-core`): the multiplexer server, which runs one `Terminal` per block to serve `block.capture` and emit `0x04` attach snapshots.
- **`nd7-render`** (planned in `nd7-core`, which owns its design): the client GPU renderer and font stack behind a C ABI, consumed by the native Swift/AppKit macOS shell (and future native shells on other platforms).

`libnd7term` never depends on `nd7-core`.

## 10. Open questions

1. ~~Build our own parser tables from scratch vs. reusing `vte`'s table generator?~~ **Settled (S1):** own const 14-state table modelled on Ghostty's `parse_table.zig` (`src/parser.rs`) for native `:` sub-parameter support and exact Ghostty transition parity.
2. ~~What should the default scrollback byte cap be?~~ **Settled (S1):** `10_000_000` bytes (~10 MiB) per terminal, matching Ghostty's default and configurable via `Config.scrollback_bytes` / `GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES`.
3. ~~How strictly should `libnd7term` match Ghostty in edge cases where Ghostty and `xterm` disagree?~~ **Settled ([ADR-0002](DECISIONS.md)):** match Ghostty at the pinned commit, recording any deliberate exception in the exceptions manifest.
4. Should `nd7-core`'s F1 be allowed to start against an interim `alacritty_terminal` backend while `libnd7term` reaches T3, or wait for T3 directly?
