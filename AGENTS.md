# AGENTS.md

Instructions for coding agents working in `libnd7term`.

## 1. Purpose

`libnd7term` (Cargo package `nd7term`) is the headless VT terminal core shared by `nd7d` (the multiplexer server) and `nd7-render` (the client GPU renderer). It is a Rust-native design modelled on Ghostty's terminal architecture and verified against Ghostty's behaviour, `vttest`, and `esctest`.

## 2. Library rules

- **Pure computation only:** no filesystem or network I/O, no threads, no wall-clock access, and no global mutable state inside the library.
- **`#![forbid(unsafe_code)]`** across the core `nd7term` crate. `unsafe` is permitted only inside `crates/nd7term-vt-abi` for C FFI exports, under `#![deny(unsafe_op_in_unsafe_fn)]` and `#![warn(clippy::undocumented_unsafe_blocks)]`, with a `// SAFETY:` comment on every `unsafe` block ([ADR-0003](docs/DECISIONS.md)). An optional, audited SIMD fast path in `nd7term` may only be introduced behind a Cargo feature flag after a decision is recorded in `docs/DECISIONS.md`.
- **Bounded memory:** never allow untrusted terminal input to trigger unbounded allocations. Enforce hard caps on OSC/DCS lengths, grapheme cluster sizes, and scrollback bytes.
- **Embedder decides policy:** policy-bearing escape sequences are parsed and surfaced as typed events, never acted on by the library. This includes OSC 52, OSC 8, OSC 9/777, OSC 7, OSC 133, OSC 0/2, OSC 7501, and OSC 7577.
- **Safe query defaults:** OSC 52 read requests are never answered automatically, and window title reporting (`CSI 21 t`) is off.

## 3. Build purity

- **No Zig, no `libghostty`, and no C toolchain** in the build or runtime dependency graph.
- Ghostty (`libghostty-vt`) and a C compiler may be invoked only in the offline differential test harness that is never part of `cargo build`, `cargo test`, or CI.

## 4. Attribution

- Ghostty is MIT-licensed. Whenever logic or state tables are translated from Ghostty, add a file-header comment naming the Ghostty source path and the pinned reference commit.
- Create `THIRD_PARTY_NOTICES` at the repository root containing Ghostty's MIT licence text when the first translated logic lands.
- Record the pinned Ghostty reference commit in the S1 spike report.

## 5. Checks before every commit

Every commit must pass:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 6. Commits and remotes

- Keep commits small with a short, imperative subject line (matching `nd7-core`, e.g. `Give the hook definitions and the atomic write one owner each`).
- There is no remote configured yet; never push.

## 7. Decisions

Record settled architecture and design choices in `docs/DECISIONS.md` as ADRs using the template at the top of that file. Never edit accepted entries; supersede them with a new ADR linked both ways.

## 8. Spike reports

Write spike reports under `docs/spikes/YYYY-MM-DD-<name>.md` with concrete measurements and reproducible commands.

## 9. Documentation style

Write plain, declarative sentences in short paragraphs, using tables where helpful. Avoid marketing language.

## 10. When to ask the user

Ask the user before changing the public API sketch, scope, or non-goals in `docs/DESIGN.md`.

## 11. Obsidian mirror

Keep `~/Library/Mobile Documents/iCloud~md~obsidian/Documents/Azarita/ND7-Dev/libnd7term/` in sync with `docs/` whenever documentation, specs, ADRs, plans, or spike reports change:

- Mirror `docs/DESIGN.md`, `docs/PLAN.md`, `docs/DECISIONS.md`, and `docs/spikes/*.md` to the same relative paths inside that folder.
- Update `Index.md` in that folder whenever milestone status, completed checks, or the document list changes.
- `docs/` in this repository remains the source of truth.
