#!/usr/bin/env bash
set -euo pipefail

# Offline differential stream fuzzer.
# Feeds N deterministic VT byte streams to both vtdriver-ghostty and vtdriver-nd7term
# (in parallel across DIFFFUZZ_JOBS workers) and saves any divergent inputs and diffs
# under target/difffuzz/.
#
# Usage:
#   scripts/difffuzz.sh [COUNT] [LEN] [COLS] [ROWS] [EXTRA_VTDRIVER_ARGS...]
# Example:
#   scripts/difffuzz.sh 10000 1024 20 6 --full --resize 13x5 --resize 27x8

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
COUNT="${1:-50}"
LEN="${2:-1024}"
COLS="${3:-20}"
ROWS="${4:-6}"
shift $(( $# >= 4 ? 4 : $# )) || true
EXTRA_ARGS=("$@")
JOBS="${DIFFFUZZ_JOBS:-8}"

OUT_DIR="$ROOT/target/oracle"
FUZZ_DIR="$ROOT/target/difffuzz"

# Always ensure nd7term-vt-abi and both drivers are up-to-date.
"$ROOT/scripts/difftest.sh" > /dev/null

cargo +stable build --release --example gen_stream --manifest-path "$ROOT/Cargo.toml"
GEN="$ROOT/target/release/examples/gen_stream"

rm -rf "$FUZZ_DIR"
mkdir -p "$FUZZ_DIR"

run_worker() {
  local wid="$1"
  local tmp_in tmp_g tmp_n
  tmp_in="$(mktemp)"
  tmp_g="$(mktemp)"
  tmp_n="$(mktemp)"
  trap 'rm -f "$tmp_in" "$tmp_g" "$tmp_n"' RETURN

  local seed
  for ((seed = wid; seed <= COUNT; seed += JOBS)); do
    "$GEN" --seed "$seed" --len "$LEN" > "$tmp_in"
    "$OUT_DIR/vtdriver-ghostty" --cols "$COLS" --rows "$ROWS" "${EXTRA_ARGS[@]}" < "$tmp_in" > "$tmp_g"
    "$OUT_DIR/vtdriver-nd7term" --cols "$COLS" --rows "$ROWS" "${EXTRA_ARGS[@]}" < "$tmp_in" > "$tmp_n"

    if ! diff -u "$tmp_g" "$tmp_n" > /dev/null; then
      cp "$tmp_in" "$FUZZ_DIR/seed_${seed}.vt"
      diff -u --label "ghostty:seed_${seed}" --label "nd7term:seed_${seed}" \
        "$tmp_g" "$tmp_n" > "$FUZZ_DIR/seed_${seed}.diff" || true
    fi
  done
}

PIDS=()
for ((w = 1; w <= JOBS; w++)); do
  run_worker "$w" &
  PIDS+=("$!")
done
for pid in "${PIDS[@]}"; do
  wait "$pid"
done

shopt -s nullglob
DIFFS=("$FUZZ_DIR"/*.diff)
FAIL="${#DIFFS[@]}"
PASS=$((COUNT - FAIL))

echo "Differential fuzz summary ($COUNT seeds, len=$LEN, ${COLS}x${ROWS}, args=${EXTRA_ARGS[*]:-none}): $PASS passed, $FAIL diverged"
if [[ "$FAIL" -gt 0 ]]; then
  echo "Divergent inputs and diffs saved under $FUZZ_DIR"
  exit 1
fi
