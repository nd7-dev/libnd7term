# Decisions

One entry per settled decision, newest last. Never edit an accepted entry;
supersede it with a new one and link both ways.

## Template

```
## ADR-NNNN: <short title>

- Date: YYYY-MM-DD
- Status: proposed | accepted | superseded by ADR-MMMM

### Context
What forced the decision. Facts, constraints, links.

### Decision
What we chose, in one or two sentences.

### Alternatives considered
Each with the reason it lost.

### Consequences
What becomes easier, what becomes harder, what we must revisit and when.
```

---

## ADR-0001: libnd7term lives in its own repository

- Date: 2026-12-12
- Status: accepted

### Context
`nd7-core` ADR-0009 proposed placing `libnd7term` at `crates/nd7term` inside
`nd7-core`'s Cargo workspace. The owner chose to develop `libnd7term` in a
separate repository, `~/code/nd7/libnd7term`, next to `nd7-core`.

### Decision
`libnd7term` lives in its own repository (`libnd7term`, Cargo package `nd7term`,
MIT licence). It never depends on `nd7-core`. `nd7-core` consumes it via a path
dependency (`../libnd7term`) during local development, and via a git dependency
once a remote repository exists.

### Alternatives considered
- **Workspace member inside `nd7-core`.** Lost because it couples release
  cadence and brings conformance harnesses, fuzz corpora, and terminal
  benchmarks into `nd7-core`.

### Consequences
- Cross-repo versions must be pinned explicitly between `nd7-core` and
  `libnd7term`.
- `libnd7term` maintains its own CI, decisions log, and spike reports.
- `nd7-core`'s documentation points here for `libnd7term`'s design.
- No remote exists yet: the repository is local until a GitHub remote is
  created.

---

## ADR-0002: Behavioural compatibility target is `libghostty-vt`

- Date: 2026-12-12
- Status: accepted

### Context
Terminal emulators disagree on many VT edge cases (wraparound, wide characters at margins, erase interactions, SGR sub-parameters, modes, and input encoding). Without a single authoritative oracle, conformance degrades into ad-hoc choices. Ghostty's `libghostty-vt` provides a well-tested, fuzzed, MIT-licensed VT implementation with a stable 1.x C ABI and ~3,481 in-scope unit tests.

### Decision
`libnd7term` targets behavioural compatibility with `libghostty-vt` at the pinned Ghostty commit (see ADR-0004). Wherever Ghostty and `xterm` disagree, Ghostty wins. Every deliberate exception is listed in a single exceptions manifest covering:

- **v1 non-goals:** Kitty graphics protocol, sixel, iTerm2 inline images, DRCS, VT52 mode, and tmux control mode.
- **Security defaults:** OSC 52 read queries are never answered automatically, and window title reporting (`CSI 21 t`) defaults to off.
- **Embedder policy:** policy-bearing OSC sequences (52, 8, 9/777, 7, 133, 0/2, 7501, 7577) are compared on the typed events surfaced, not on host actions.
- **Upstream bugs:** upstream behaviour at the pinned commit is matched unless explicitly listed as an exception; compatibility is defined strictly against the pinned commit.

Translated Ghostty tests and ABI differential goldens form the conformance specification. An expected-failures ratchet (`tests/conformance/expected_failures.txt`) keeps CI green while milestones `T0`–`T6` empty their slices.

### Alternatives considered
- **Match `xterm` as primary oracle.** Lost because `xterm` lacks modern protocols (Kitty keyboard, semantic prompts, mode 2027 graphemes) and has no embeddable C VT library for direct differential fuzzing.
- **Best-effort conformance against `vttest`/`esctest` alone.** Lost because neither suite covers UTF-8 grapheme layout, reflow, OSC families, or modern input encoding comprehensively.

### Consequences
- Settles `docs/DESIGN.md` §10 open question 3.
- Unicode codepoint and grapheme width tables must match Ghostty's `uucode`-generated tables rather than an independent crate's defaults.
- Re-pinning Ghostty requires regenerating differential goldens and auditing diffs.

---

## ADR-0003: Export the `libghostty-vt` C ABI from `nd7term-vt-abi`

- Date: 2026-12-12
- Status: accepted

### Context
Comparing `nd7term` and `libghostty-vt` through a bespoke dump format requires maintaining glue code on both sides and still leaves C-API semantics untested. Ghostty `vt-1.1.0` ships a stable 211-symbol C ABI (`include/ghostty/vt.h`) with machine-readable layout manifests (`aarch64-macos.json`, `x86_64-linux-gnu.json`), built-in feature gates (`GHOSTTY_UNSUPPORTED`), and 20+ standalone C examples. However, `nd7term` itself must remain `#![forbid(unsafe_code)]`, and exporting `#[unsafe(no_mangle)]` C symbols requires `unsafe`.

### Decision
Convert the repository into a Cargo workspace with two crates:
- `nd7term` (root package): the pure, safe Rust core (`#![forbid(unsafe_code)]`). `nd7d` and `nd7-render` consume `nd7term`'s safe Rust API directly.
- `crates/nd7term-vt-abi` (package `nd7term-vt-abi`, `staticlib` + `cdylib` + `rlib`): a thin FFI adapter exporting all 211 native `ghostty_*` symbols and the exact `libghostty-vt` 1.1.0 C ABI layout and `ghostty_type_json()` manifest.

`unsafe` code is permitted **only** inside `crates/nd7term-vt-abi`, under `#![deny(unsafe_op_in_unsafe_fn)]` and `#![warn(clippy::undocumented_unsafe_blocks)]`, with every `unsafe` block carrying a `// SAFETY:` comment. Building `nd7term-vt-abi` requires neither Zig nor a C toolchain; a C compiler and the real `libghostty-vt` are used only in the offline differential harness.

### Alternatives considered
- **Allow `unsafe` in `nd7term` directly.** Lost because keeping `#![forbid(unsafe_code)]` on the entire parser/grid/terminal engine provides a strong safety boundary against untrusted terminal input.
- **No C ABI; compare via custom dump scripts.** Lost because sharing one C harness against `<ghostty/vt.h>` enables exact ABI layout checks, running Ghostty's own C examples unchanged, and direct differential fuzzing.
- **Make `nd7-render` call the C ABI.** Lost because `nd7-render` is written in Rust and should use `nd7term`'s safe Rust API without FFI overhead.

### Consequences
- One C driver (`oracle/vtdriver.c`) links either `libghostty-vt` or `nd7term-vt-abi` for differential testing and benchmarking.
- Feature-gated non-goals (such as `%kitty_graphics`) remain exported and return `GHOSTTY_UNSUPPORTED` while reporting `false` in `ghostty_build_info`, staying 100% ABI-conformant.
- Core pages in `nd7term` must live at stable heap addresses (`Box<Page>`) with per-page style/grapheme/hyperlink tables so `GhosttyGridRef.node` can be dereferenced without a terminal handle.

---

## ADR-0004: Pin Ghostty `vt-1.1.0` (`58deb5fb`) in git-ignored `third_party/ghostty/`

- Date: 2026-12-12
- Status: accepted

### Context
Spike S1 requires a concrete, reproducible Ghostty reference commit for source attribution, ABI layout goldens, test translation, and offline differential testing, without vendoring Ghostty into git or pulling Zig into Cargo builds or CI.

### Decision
Pin Ghostty at tag `vt-1.1.0`, peeled commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c` (2026-12-10). Local offline checkouts, the matching Zig `0.17.0` toolchain, Zig caches, and oracle build outputs live under git-ignored `third_party/`.

### Alternatives considered
- **Pin Ghostty `main`.** Lost because `vt-1.1.0` is an immutable, ABI-checked release tag with a published `libghostty-vt` 1.1.0 header and manifest.
- **Store checkout outside the repository (`../ghostty`).** Lost because keeping it git-ignored under `third_party/` simplifies local scripts and sandboxed tool access without affecting tracked files or Cargo packaging.

### Consequences
- All source-attribution file headers cite `58deb5fb92503433c9da25047f9e7932b0ef1a2c` and the Ghostty source path.
- `Cargo.toml` excludes `third_party/`, `oracle/`, and `tests/difftest/` from packaged artifacts.
