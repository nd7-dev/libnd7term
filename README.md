# libnd7term

`libnd7term` (Cargo package `nd7term`) is a headless VT terminal core in Rust, modelled on Ghostty's terminal architecture. It performs pure computation — parsing VT/ANSI byte streams, maintaining screen and scrollback state with reflow, encoding keyboard/mouse input, and serializing VT snapshots — with no I/O, no threads, no clock, and no global state.

## Status

Design phase. Spike **S1** is next; no terminal implementation exists yet beyond the empty crate scaffold.

## Workspace layout

- Root crate **`nd7term`**: pure, `#![forbid(unsafe_code)]` Rust VT terminal core consumed by `nd7d` and `nd7-render`.
- **`crates/nd7term-vt-abi`**: thin FFI shim exporting the `libghostty-vt` 1.1.0 C ABI on top of `nd7term` for drop-in compatibility and offline differential testing (see [ADR-0003](docs/DECISIONS.md)).

## Where it fits

- Consumed by **`nd7d`** (in `nd7-core`) for server-side terminal state, `block.capture`, and `0x04` VT replay snapshots when clients attach.
- Consumed by **`nd7-render`** (planned in `nd7-core`), the client GPU renderer and font stack behind a C ABI.
- The native Swift/AppKit macOS shell reaches `libnd7term` only through `nd7-render`.

## Documents

- [AGENTS.md](AGENTS.md): rules and conventions for coding agents working in this repository.
- [docs/DESIGN.md](docs/DESIGN.md): architecture, security defaults, API sketch, conformance plan, and milestones.
- [docs/DECISIONS.md](docs/DECISIONS.md): architecture decision log.
- [docs/PLAN.md](docs/PLAN.md): spike S1 and milestone checklist (`T0`–`T6`).
- [docs/spikes/](docs/spikes/): time-boxed spike reports with measurements.

## Build and test

```sh
cargo build
cargo test
```

## Licence

MIT. See [LICENSE](LICENSE). Ghostty (MIT) is used as a design model and offline behavioural test oracle; any code or tables translated from Ghostty carry source attribution (see [AGENTS.md](AGENTS.md)).
