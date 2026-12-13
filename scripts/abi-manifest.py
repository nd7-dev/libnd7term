#!/usr/bin/env python3
"""Offline check: compare nd7term-vt-abi's ghostty_type_json() to Ghostty's golden."""

import ctypes
import json
import platform
import sys
from pathlib import Path

BUILD_FIELDS = ("library_version", "commit", "dirty")


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    profile = sys.argv[1] if len(sys.argv) > 1 else "debug"
    system = platform.system()
    if system == "Darwin":
        lib_path = root / "target" / profile / "libnd7term_vt_abi.dylib"
        manifest_name = "aarch64-macos.json"
    else:
        lib_path = root / "target" / profile / "libnd7term_vt_abi.so"
        manifest_name = "x86_64-linux-gnu.json"

    ghostty_golden = root / "third_party/ghostty/src/terminal/c/abi" / manifest_name
    committed_golden = root / "crates/nd7term-vt-abi/src/manifest" / manifest_name
    golden_path = ghostty_golden if ghostty_golden.exists() else committed_golden

    if not lib_path.exists():
        print(f"error: library not found: {lib_path}", file=sys.stderr)
        return 1
    if not golden_path.exists():
        print(f"error: golden manifest not found: {golden_path}", file=sys.stderr)
        return 1

    lib = ctypes.CDLL(str(lib_path))
    lib.ghostty_type_json.argtypes = ()
    lib.ghostty_type_json.restype = ctypes.c_char_p
    raw = lib.ghostty_type_json()
    if raw is None:
        print("FAIL: ghostty_type_json() returned NULL", file=sys.stderr)
        return 1

    actual = json.loads(raw.decode("utf-8"))
    for field in BUILD_FIELDS:
        actual.pop(field, None)

    golden = json.loads(golden_path.read_text(encoding="utf-8"))
    for field in BUILD_FIELDS:
        golden.pop(field, None)

    if actual != golden:
        print("FAIL: ghostty_type_json() differs from golden", file=sys.stderr)
        for k in sorted(set(actual) | set(golden)):
            if actual.get(k) != golden.get(k):
                print(f"  top-level diff at key: {k}", file=sys.stderr)
        return 1

    print(f"OK: ghostty_type_json() matches {golden_path.name} ({len(actual['types'])} types)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
