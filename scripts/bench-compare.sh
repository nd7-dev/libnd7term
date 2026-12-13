#!/usr/bin/env bash
set -euo pipefail

# Head-to-head throughput & secondary-op benchmark comparing `nd7term` against
# Ghostty `libghostty-vt` 1.1.0 (ReleaseFast) via the shared C ABI driver.
#
# Usage:
#   ./scripts/bench-compare.sh [ITERS=7] [MIB=16]

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GHOSTTY_PREFIX="$ROOT/third_party/ghostty-out-nokitty"
OUT_DIR="$ROOT/target/oracle"
ITERS="${1:-7}"
MIB="${2:-16}"
BYTES=$((MIB * 1024 * 1024))

if [[ ! -d "$GHOSTTY_PREFIX/lib" ]]; then
  echo "error: Ghostty oracle not found at $GHOSTTY_PREFIX" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"

cargo +stable build --release -p nd7term-vt-abi --manifest-path "$ROOT/Cargo.toml"
cargo +stable build --release --example gen_stream --manifest-path "$ROOT/Cargo.toml"

cc -O2 -Wall -Wextra \
  -I "$GHOSTTY_PREFIX/include" \
  "$ROOT/oracle/vtdriver.c" \
  -L "$GHOSTTY_PREFIX/lib" -lghostty-vt \
  -Wl,-rpath,"$GHOSTTY_PREFIX/lib" \
  -o "$OUT_DIR/vtdriver-ghostty"

cc -O2 -Wall -Wextra \
  -I "$GHOSTTY_PREFIX/include" \
  "$ROOT/oracle/vtdriver.c" \
  -L "$ROOT/target/release" -lnd7term_vt_abi \
  -Wl,-rpath,"$ROOT/target/release" \
  -o "$OUT_DIR/vtdriver-nd7term"

python3 - "$ROOT" "$OUT_DIR" "$ITERS" "$BYTES" <<'PY'
import os, re, subprocess, sys, tempfile

root, out_dir, iters, nbytes = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
gen = os.path.join(root, "target/release/examples/gen_stream")
g_bin = os.path.join(out_dir, "vtdriver-ghostty")
n_bin = os.path.join(out_dir, "vtdriver-nd7term")

presets = ["ascii", "sgr", "cjk", "cursor", "source"]
sizes = [(80, 24), (200, 50)]

with tempfile.TemporaryDirectory() as td:
    paths = {}
    for p in presets:
        path = os.path.join(td, f"{p}.vt")
        with open(path, "wb") as f:
            subprocess.run([gen, "--bench-preset", p, "--bytes", str(nbytes)], stdout=f, check=True)
        paths[p] = path

    ops_path = os.path.join(td, "ops_source.vt")
    with open(ops_path, "wb") as f:
        subprocess.run([gen, "--bench-preset", "source", "--bytes", str(512 * 1024)], stdout=f, check=True)

    def run_vt(bin_path, cols, rows, path):
        r = subprocess.run(
            [bin_path, "--cols", str(cols), "--rows", str(rows), "--bench", str(iters), "--input", path],
            capture_output=True, text=True, check=True,
        )
        m = re.search(r"best_mib_s=([0-9.]+)\s+mean_mib_s=([0-9.]+)", r.stdout)
        return float(m.group(1)), float(m.group(2))

    hdr = f"{'Size':<7} {'Preset':<8} {'Ghostty best':>14} {'nd7term best':>14} {'Ratio':>8}  {'Ghostty mean':>14} {'nd7term mean':>14} {'Ratio':>8}"
    print("=== VT Ingestion Throughput ===")
    print(hdr)
    print("-" * len(hdr))
    for cols, rows in sizes:
        for p in presets:
            gb, gm = run_vt(g_bin, cols, rows, paths[p])
            nb, nm = run_vt(n_bin, cols, rows, paths[p])
            print(f"{cols}x{rows:<4} {p:<8} {gb:10.1f} M/s {nb:10.1f} M/s {nb/gb:7.2f}x  {gm:10.1f} M/s {nm:10.1f} M/s {nm/gm:7.2f}x")

    def run_ops(bin_path):
        r = subprocess.run(
            [bin_path, "--cols", "80", "--rows", "24", "--bench-ops", str(max(iters, 5)), "--input", ops_path],
            capture_output=True, text=True, check=True,
        )
        return {k: float(v) for k, v in re.findall(r"(\w+)=([0-9.]+)", r.stdout)}

    g_ops = run_ops(g_bin)
    n_ops = run_ops(n_bin)
    print("\n=== Secondary Operations (80x24, 512 KiB source history; lower is better) ===")
    ohdr = f"{'Operation':<18} {'Ghostty':>12} {'nd7term':>12} {'Speedup':>10}"
    print(ohdr)
    print("-" * len(ohdr))
    for key, unit in [
        ("render_clean_us", "us"),
        ("render_dirty_us", "us"),
        ("fmt_plain_ms", "ms"),
        ("fmt_vt_ms", "ms"),
        ("search_ms", "ms"),
        ("reflow_ms", "ms"),
    ]:
        gv, nv = g_ops[key], n_ops[key]
        ratio = gv / nv if nv > 0 else 0.0
        print(f"{key:<18} {gv:9.3f} {unit:<2} {nv:9.3f} {unit:<2} {ratio:9.2f}x")
PY
