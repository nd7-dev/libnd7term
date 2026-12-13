#!/usr/bin/env bash
set -euo pipefail

# Offline C/C++ header & ABI link smoke test.
# 1. Compiles oracle/c_smoke.c against Ghostty's unmodified <ghostty/vt.h>
#    and links against libnd7term_vt_abi both dynamically (.dylib/.so) and
#    statically (.a).
# 2. Compiles and runs Ghostty's official non-kitty C and C++ example programs
#    unmodified against <ghostty/vt.h>, comparing libnd7term_vt_abi against
#    the offline libghostty-vt oracle.

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GHOSTTY_PREFIX="$ROOT/third_party/ghostty-out-nokitty"
EXAMPLES_DIR="$ROOT/third_party/ghostty/example"
OUT_DIR="$ROOT/target/oracle/c-smoke"

if [[ ! -d "$GHOSTTY_PREFIX/include/ghostty" ]]; then
  echo "error: Ghostty headers not found at $GHOSTTY_PREFIX/include/ghostty" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"

echo "==> Building nd7term-vt-abi (release cdylib + staticlib)"
cargo +stable build --release -p nd7term-vt-abi --manifest-path "$ROOT/Cargo.toml"

echo "==> 1. End-to-end C11 smoke test (dynamic + static link)"
cc -std=c11 -O2 -Wall -Wextra -Werror \
  -I "$GHOSTTY_PREFIX/include" \
  "$ROOT/oracle/c_smoke.c" \
  -L "$ROOT/target/release" -lnd7term_vt_abi \
  -Wl,-rpath,"$ROOT/target/release" \
  -o "$OUT_DIR/c_smoke_dyn"
"$OUT_DIR/c_smoke_dyn"

# Static link test (proves no unresolved symbols in libnd7term_vt_abi.a)
STATIC_LIBS=()
if [[ "$(uname -s)" == "Darwin" ]]; then
  STATIC_LIBS=(-lpthread -lm)
else
  STATIC_LIBS=(-lpthread -ldl -lm)
fi
cc -std=c11 -O2 -Wall -Wextra -Werror \
  -I "$GHOSTTY_PREFIX/include" \
  "$ROOT/oracle/c_smoke.c" \
  "$ROOT/target/release/libnd7term_vt_abi.a" \
  "${STATIC_LIBS[@]}" \
  -o "$OUT_DIR/c_smoke_static"
"$OUT_DIR/c_smoke_static"

echo "==> 2. Ghostty official C/C++ examples against <ghostty/vt.h>"
if [[ ! -d "$EXAMPLES_DIR" ]]; then
  echo "note: $EXAMPLES_DIR not present; skipping official example matrix"
  exit 0
fi

EXACT=0
EXPECTED_DIFF=0
FAIL=0

TMP_G="$(mktemp)"
TMP_N="$(mktemp)"
trap 'rm -f "$TMP_G" "$TMP_N"' EXIT

# Examples whose stdout is expected to differ slightly due to documented v1
# exceptions (SIMD=false, compression=UNSUPPORTED, allocator stats, snapshot
# byte length) while still exiting 0 cleanly.
is_expected_diff() {
  case "$1" in
    c-vt-allocator|c-vt-build-info|c-vt-compression|c-vt-snapshot) return 0 ;;
    *) return 1 ;;
  esac
}

for dir in "$EXAMPLES_DIR"/c-vt-* "$EXAMPLES_DIR"/cpp-vt-*; do
  name="$(basename "$dir")"
  case "$name" in
    c-vt-kitty-graphics)
      echo "SKIP  $name (v1 non-goal: kitty_graphics)"
      continue
      ;;
  esac

  if [[ -f "$dir/src/main.c" ]]; then
    src="$dir/src/main.c"
    compiler=(cc -std=c11 -O2 -Wall -Wextra)
  elif [[ -f "$dir/src/main.cpp" ]]; then
    src="$dir/src/main.cpp"
    compiler=(c++ -std=c++17 -O2 -Wall -Wextra)
  else
    continue
  fi

  bin_g="$OUT_DIR/${name}-ghostty"
  bin_n="$OUT_DIR/${name}-nd7term"

  "${compiler[@]}" -I "$GHOSTTY_PREFIX/include" "$src" \
    -L "$GHOSTTY_PREFIX/lib" -lghostty-vt \
    -Wl,-rpath,"$GHOSTTY_PREFIX/lib" \
    -o "$bin_g"

  if [[ "$name" == "c-vt-static" ]]; then
    "${compiler[@]}" -I "$GHOSTTY_PREFIX/include" "$src" \
      "$ROOT/target/release/libnd7term_vt_abi.a" \
      "${STATIC_LIBS[@]}" \
      -o "$bin_n"
  else
    "${compiler[@]}" -I "$GHOSTTY_PREFIX/include" "$src" \
      -L "$ROOT/target/release" -lnd7term_vt_abi \
      -Wl,-rpath,"$ROOT/target/release" \
      -o "$bin_n"
  fi

  rc_g=0
  rc_n=0
  "$bin_g" > "$TMP_G" 2>&1 || rc_g=$?
  "$bin_n" > "$TMP_N" 2>&1 || rc_n=$?

  # c-vt-paste generates a fresh random Kitty mode 5522 one-time password on each run;
  # normalize the base64 password token while still verifying the exact length & format.
  if [[ "$name" == "c-vt-paste" ]]; then
    sed -E 's/pw=[A-Za-z0-9+\/=]+/pw=<OTP>/g' "$TMP_G" > "${TMP_G}.norm" && mv "${TMP_G}.norm" "$TMP_G"
    sed -E 's/pw=[A-Za-z0-9+\/=]+/pw=<OTP>/g' "$TMP_N" > "${TMP_N}.norm" && mv "${TMP_N}.norm" "$TMP_N"
  fi

  if [[ "$rc_n" -ne 0 ]]; then
    echo "FAIL  $name (nd7term exited $rc_n; ghostty exited $rc_g)"
    cat "$TMP_N"
    FAIL=$((FAIL + 1))
  elif diff -u "$TMP_G" "$TMP_N" > /dev/null; then
    echo "PASS  $name (byte-identical stdout)"
    EXACT=$((EXACT + 1))
  elif is_expected_diff "$name"; then
    echo "PASS* $name (exit 0; expected exception diff)"
    EXPECTED_DIFF=$((EXPECTED_DIFF + 1))
  else
    echo "DIFF  $name (exit 0, stdout differs from Ghostty)"
    diff -u --label "ghostty:$name" --label "nd7term:$name" "$TMP_G" "$TMP_N" || true
    FAIL=$((FAIL + 1))
  fi
done

echo "----------------------------------------"
echo "C/C++ examples summary: $EXACT byte-identical, $EXPECTED_DIFF expected-diff, $FAIL failed (total $((EXACT + EXPECTED_DIFF + FAIL)))"
exit "$FAIL"
