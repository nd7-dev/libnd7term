#!/usr/bin/env bash
set -euo pipefail

# Offline differential stream fuzzer.
# Feeds N deterministic VT byte streams to both vtdriver-ghostty and vtdriver-nd7term
# and saves any divergent inputs and diffs under target/difffuzz/.

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
COUNT="${1:-50}"
LEN="${2:-1024}"
COLS="${3:-20}"
ROWS="${4:-6}"

OUT_DIR="$ROOT/target/oracle"
FUZZ_DIR="$ROOT/target/difffuzz"

if [[ ! -x "$OUT_DIR/vtdriver-ghostty" || ! -x "$OUT_DIR/vtdriver-nd7term" ]]; then
  "$ROOT/scripts/difftest.sh" > /dev/null
fi

cargo build --release --example gen_stream --manifest-path "$ROOT/Cargo.toml"
GEN="$ROOT/target/release/examples/gen_stream"

rm -rf "$FUZZ_DIR"
mkdir -p "$FUZZ_DIR"

PASS=0
FAIL=0
TMP_IN="$(mktemp)"
TMP_G="$(mktemp)"
TMP_N="$(mktemp)"
trap 'rm -f "$TMP_IN" "$TMP_G" "$TMP_N"' EXIT

for ((seed = 1; seed <= COUNT; seed++)); do
  "$GEN" --seed "$seed" --len "$LEN" > "$TMP_IN"
  "$OUT_DIR/vtdriver-ghostty" --cols "$COLS" --rows "$ROWS" < "$TMP_IN" > "$TMP_G"
  "$OUT_DIR/vtdriver-nd7term" --cols "$COLS" --rows "$ROWS" < "$TMP_IN" > "$TMP_N"

  if diff -u "$TMP_G" "$TMP_N" > /dev/null; then
    PASS=$((PASS + 1))
  else
    FAIL=$((FAIL + 1))
    cp "$TMP_IN" "$FUZZ_DIR/seed_${seed}.vt"
    diff -u --label "ghostty:seed_${seed}" --label "nd7term:seed_${seed}" \
      "$TMP_G" "$TMP_N" > "$FUZZ_DIR/seed_${seed}.diff" || true
  fi
done

echo "Differential fuzz summary ($COUNT seeds, len=$LEN, ${COLS}x${ROWS}): $PASS passed, $FAIL diverged"
if [[ "$FAIL" -gt 0 ]]; then
  echo "Divergent inputs and diffs saved under $FUZZ_DIR"
fi
