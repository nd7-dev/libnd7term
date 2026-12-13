# libnd7term Design

Status: design accepted in nd7-core ADR-0009 (2026-12-12); repository split recorded in [ADR-0001](DECISIONS.md) here; details are proposed until spike S1.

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

## 2. Naming (proposed)

- Repository name: `libnd7term`.
- Cargo package and library name: `nd7term`, so built library artifacts are `libnd7term.a` / `libnd7term.dylib` (naming the package `libnd7term` would produce `liblibnd7term.*`).
- In prose, the library is referred to as `libnd7term`.
- `nd7-core` consumes `nd7term` as a path dependency (`../libnd7term`) during local development, and as a git dependency once a remote exists.

## 3. Ghostty's terminal architecture, as a model

The summary below reflects Ghostty's `src/terminal/` layout from memory (**to verify against the pinned Ghostty commit in S1**):

- `Parser.zig` — DEC/ANSI state machine after Paul Williams' vt100.net parser, emitting `print`, `execute`, CSI/ESC/OSC dispatch, DCS hook/put/unhook, and APC actions.
- `stream.zig` — UTF-8 decoding with a fast path for plain printable runs, dispatching to a typed handler.
- `Terminal.zig` — primary and alternate screens, DEC/ANSI modes, tabstops, scroll regions, and charsets.
- `Screen.zig` + `PageList.zig` / `page.zig` — scrollback stored as a list of fixed-size memory pages holding rows, cells, an interned style set, grapheme side storage, and hyperlinks; "pins" track logical positions across reflow; scrollback is capped by byte size.
- `osc.zig`, `csi.zig`, `sgr.zig`, `modes.zig`, `charsets.zig` — sequence and attribute handlers.
- `kitty/` — kitty keyboard protocol stack and flags.
- `src/input/` — key encoding (legacy xterm + kitty keyboard protocol) and mouse encoding.
- Screen formatter — formats visible screen and scrollback to text/VT.

Note: Ghostty also packages this layer as `libghostty-vt`. We use Ghostty's architecture as a design model and behavioural oracle — not as a dependency and not as a file-by-file port.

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

- `#![forbid(unsafe_code)]` across the crate, with an optional audited SIMD fast path gated behind a Cargo feature flag if benchmarks justify it.

## 5. API sketch (proposed, illustrative)

```rust
Terminal::new(Config { cols, rows, scrollback_bytes })
terminal.feed(&[u8], &mut impl Sink)      // Sink receives events and query write-backs
terminal.resize(cols, rows)
terminal.screen()                         // read-only view: rows, cells, styles, cursor, selection
terminal.take_dirty()                     // dirty rows since last call
terminal.snapshot_vt() -> Vec<u8>
terminal.format_text(FormatOpts { trim, unwrap, scrollback })

input::encode_key(&KeyEvent, &Modes) -> Vec<u8>
input::encode_mouse(&MouseEvent, &Modes) -> Vec<u8>
input::encode_paste(&str, &Modes) -> Vec<u8>
```

`libnd7term` does not expose a C ABI of its own; native clients interact with it through `nd7-render`'s C ABI.

## 6. Conformance and quality plan

- **Unit tests** covering each escape-sequence family, mode toggle, scroll region, and edge case.
- **Differential golden tests:** feed identical byte streams into Ghostty and `libnd7term` and compare formatted screen dumps. Ghostty runs only in an offline test harness, keeping Zig completely out of our build and CI.
- **`vttest`** manual and scripted runs.
- **`esctest`** automated via a small headless PTY host binary (e.g. `nd7term-host`) that answers terminal queries.
- **`cargo-fuzz`** targets over `parser`, `stream`, and `reflow`.
- **Throughput benchmark** comparing against `vte` + `alacritty_terminal` on large streams.
- **Scrollback memory-cap test** verifying RSS stays bounded under continuous output.

## 7. Attribution

Ghostty is MIT-licensed.
- Whenever logic or state tables are translated from Ghostty, include a file-header comment naming the Ghostty source path and the pinned reference commit.
- Add Ghostty's MIT licence text to a `THIRD_PARTY_NOTICES` file in the repository root.
- Record the pinned Ghostty commit hash used as the reference in S1's spike report.

## 8. Milestones (proposed)

| Milestone | Scope |
| --- | --- |
| **T0** | Parser + UTF-8 stream + fuzzing harness |
| **T1** | Page/grid storage, print, cursor movement, erase, insert/delete, scroll regions, SGR |
| **T2** | DEC/ANSI modes, alternate screen, tabstops, charsets, query responses |
| **T3** | Resize/reflow + byte-capped scrollback |
| **T4** | OSC family surfaced as typed events |
| **T5** | Input encoding (legacy + kitty keyboard, mouse, bracketed paste, focus) |
| **T6** | `snapshot_vt` + `format_text` |

- `nd7-core`'s **F1 / F3** require **T0–T3 + T6**.
- `nd7-core`'s **F5** additionally requires **T4–T5** plus `nd7-render`.

## 9. Consumers

- **`nd7d`** (in `nd7-core`): the multiplexer server, which runs one `Terminal` per block to serve `block.capture` and emit `0x04` attach snapshots.
- **`nd7-render`** (planned in `nd7-core`, which owns its design): the client GPU renderer and font stack behind a C ABI, consumed by the native Swift/AppKit macOS shell (and future native shells on other platforms).

`libnd7term` never depends on `nd7-core`.

## 10. Open questions

1. Build our own parser tables from scratch vs. reusing `vte`'s table generator?
2. What should the default scrollback byte cap be?
3. How strictly should `libnd7term` match Ghostty in edge cases where Ghostty and `xterm` disagree?
4. Should `nd7-core`'s F1 be allowed to start against an interim `alacritty_terminal` backend while `libnd7term` reaches T3, or wait for T3 directly?
