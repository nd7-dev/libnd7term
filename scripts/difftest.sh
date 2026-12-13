#!/usr/bin/env bash
set -euo pipefail

# Offline ABI differential test runner.
# Compiles oracle/vtdriver.c twice against <ghostty/vt.h>:
#   1. target/oracle/vtdriver-ghostty  -> third_party/ghostty-out-nokitty
#   2. target/oracle/vtdriver-nd7term  -> target/release/libnd7term_vt_abi.dylib
# Feeds every file in tests/difftest/corpus/*.vt to both and diffs outputs.

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GHOSTTY_PREFIX="$ROOT/third_party/ghostty-out-nokitty"
GHOSTTY_SHA="58deb5fb92503433c9da25047f9e7932b0ef1a2c"
OUT_DIR="$ROOT/target/oracle"
CORPUS_DIR="$ROOT/tests/difftest/corpus"
GOLDEN_DIR="$ROOT/tests/difftest/golden"
UPDATE_GOLDENS=0
COLS=20
ROWS=6

for arg in "$@"; do
  case "$arg" in
    --update-goldens) UPDATE_GOLDENS=1 ;;
    *) echo "unknown arg: $arg" >&2; exit 2 ;;
  esac
done

if [[ ! -d "$GHOSTTY_PREFIX/lib" ]]; then
  echo "error: Ghostty oracle not found at $GHOSTTY_PREFIX" >&2
  exit 1
fi

mkdir -p "$OUT_DIR" "$GOLDEN_DIR"

cargo build --release -p nd7term-vt-abi --manifest-path "$ROOT/Cargo.toml"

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

PASS=0
FAIL=0
TMP_G="$(mktemp)"
TMP_N="$(mktemp)"
trap 'rm -f "$TMP_G" "$TMP_N"' EXIT

shopt -s nullglob
FILES=("$CORPUS_DIR"/*.vt)
if [[ ${#FILES[@]} -eq 0 ]]; then
  echo "No corpus files found in $CORPUS_DIR"
  exit 0
fi

for f in "${FILES[@]}"; do
  name="$(basename "$f" .vt)"
  "$OUT_DIR/vtdriver-ghostty" --cols "$COLS" --rows "$ROWS" < "$f" > "$TMP_G"
  "$OUT_DIR/vtdriver-nd7term" --cols "$COLS" --rows "$ROWS" < "$f" > "$TMP_N"

  if [[ "$UPDATE_GOLDENS" -eq 1 ]]; then
    {
      echo "# ghostty_commit=$GHOSTTY_SHA cols=$COLS rows=$ROWS"
      cat "$TMP_G"
    } > "$GOLDEN_DIR/$name.out"
  fi

  if diff -u "$TMP_G" "$TMP_N" > /dev/null; then
    PASS=$((PASS + 1))
    echo "PASS  $name"
  else
    FAIL=$((FAIL + 1))
    echo "DIFF  $name"
    diff -u --label "ghostty:$name" --label "nd7term:$name" "$TMP_G" "$TMP_N" || true
  fi
done

echo "----------------------------------------"
echo "Differential summary: $PASS passed, $FAIL diverged (total $((PASS + FAIL)))"
