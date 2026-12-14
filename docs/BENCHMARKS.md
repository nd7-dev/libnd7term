# Benchmarks

Current VT ingestion throughput numbers and regression gate for `libnd7term` (`nd7term`, `#![forbid(unsafe_code)]`, pure safe Rust).

## Environment

- **Hardware:** Apple M1 Pro (`Darwin-arm64`)
- **Compiler:** `rustc 1.97.1 (8bab26f4f 2026-07-14)` (default `[profile.release]`)
- **Suite:** `benches/throughput.rs` (`terminal_80x24`, 16 MiB deterministic streams per preset, Mode 2027 off and on)
- **Baseline file:** [`bench/baseline.json`](../bench/baseline.json) (recorded at commit `5ba8ec9`)

## Targets

From the ND7 terminal performance plan (`2026-12-14`, Apple M1 Pro):

| Metric | Round 3 start (`bd055f9`) | Target | Current (`5ba8ec9`) |
| --- | ---: | ---: | ---: |
| `arabic` (Mode 2027 off / on) | 324.4 / 289.2 MiB/s | ≥ CJK (~1,400 MiB/s) | 1,555.5 / 1,558.2 MiB/s |
| `arabic-harakat` (Mode 2027 off / on) | 57.2 / 34.7 MiB/s | ≥ CJK (~1,400 MiB/s) | 1,404.0 / 1,403.3 MiB/s |
| `mixed` (Mode 2027 off / on) | 103.7 / 67.9 MiB/s | SGR + emoji bound (~300–400 MiB/s) | 398.4 / 316.6 MiB/s |
| Existing presets (`ascii`, `sgr`, `cjk`, `cursor`, `source`) | baseline | No regression (>5% gate) | Within ±1% of baseline |

The `mixed` stream embeds five SGR escape sequences and three multi-codepoint emoji clusters (`👩‍💻`, `👍🏽`, `🇸🇦`) per 72-cell line, placing its ceiling near the SGR-heavy `sgr` (~385 MiB/s) and `source` (~485 MiB/s) presets rather than escape-free prose.

## Current throughput (`80x24`, MiB/s)

Higher is better. Numbers match [`bench/baseline.json`](../bench/baseline.json).

| Preset | `nd7term` (Mode 2027 off) | `nd7term-2027` (Mode 2027 on) |
| --- | ---: | ---: |
| `ascii` | 4,199.8 | 4,280.0 |
| `sgr` | 384.5 | 386.6 |
| `cjk` | 1,448.0 | 1,388.0 |
| `cursor` | 671.5 | 664.4 |
| `source` | 485.0 | 487.3 |
| `arabic` | 1,555.5 | 1,558.2 |
| `arabic-harakat` | 1,404.0 | 1,403.3 |
| `mixed` | 398.4 | 316.6 |

## Running the benchmark gate

All benchmark runs use `lockf -k /tmp/nd7-bench.lock` so concurrent builds or workers never measure at the same time.

```sh
# Build the throughput harness and check all 16 metrics against bench/baseline.json.
# Fails with exit code 1 if any metric regresses by more than 5%.
make bench

# Record a fresh bench/baseline.json after a kept optimization round.
make bench-baseline
```

To run a single Criterion benchmark manually under the lock:

```sh
cargo +stable bench --bench throughput --no-run
lockf -k /tmp/nd7-bench.lock cargo +stable bench --bench throughput -- "terminal_80x24/nd7term-2027/arabic-harakat"
```

## Round logs

- [2026-12-13 / 2026-12-14 Rounds 1–2](spikes/2026-12-13-perf.md) — initial parity-to-throughput pass across ASCII, SGR, CJK, cursor, source, and secondary operations.
- [2026-12-14 Round 3](spikes/2026-12-14-perf-round-3.md) — Arabic, Arabic with harakat, and mixed-script ingestion optimization.
