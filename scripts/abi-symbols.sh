#!/usr/bin/env bash
set -euo pipefail

# Offline ABI symbol check: compares exported `ghostty_*` symbols in
# libnd7term_vt_abi against Ghostty's canonical symbols.txt.

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SYMBOLS_GOLDEN="${1:-$ROOT/third_party/ghostty/src/terminal/c/abi/symbols.txt}"
PROFILE="${2:-debug}"

if [[ ! -f "$SYMBOLS_GOLDEN" ]]; then
  echo "error: golden symbols file not found: $SYMBOLS_GOLDEN" >&2
  exit 1
fi

if [[ "$PROFILE" == "release" ]]; then
  cargo build --release -p nd7term-vt-abi --manifest-path "$ROOT/Cargo.toml"
else
  cargo build -p nd7term-vt-abi --manifest-path "$ROOT/Cargo.toml"
fi

if [[ "$(uname -s)" == "Darwin" ]]; then
  LIB="$ROOT/target/$PROFILE/libnd7term_vt_abi.dylib"
  ACTUAL="$(mktemp)"
  trap 'rm -f "$ACTUAL"' EXIT
  nm -gU "$LIB" | awk '$3 ~ /^_ghostty_/ { sub(/^_/, "", $3); print $3 }' | sort > "$ACTUAL"
else
  LIB="$ROOT/target/$PROFILE/libnd7term_vt_abi.so"
  ACTUAL="$(mktemp)"
  trap 'rm -f "$ACTUAL"' EXIT
  nm -D --defined-only "$LIB" | awk '$3 ~ /^ghostty_/ { print $3 }' | sort > "$ACTUAL"
fi

if diff -u "$SYMBOLS_GOLDEN" "$ACTUAL"; then
  COUNT="$(wc -l < "$ACTUAL" | tr -d ' ')"
  echo "OK: exported symbol set matches Ghostty ($COUNT/211 symbols)"
else
  echo "FAIL: exported symbol mismatch against $SYMBOLS_GOLDEN" >&2
  exit 1
fi
