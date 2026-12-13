#!/usr/bin/env python3
"""Generate `src/x11_color_table.rs` from Ghostty's `src/terminal/res/rgb.txt`."""

from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "third_party/ghostty/src/terminal/res/rgb.txt"
DST = ROOT / "src/x11_color_table.rs"


def main() -> None:
    entries: list[tuple[str, int, int, int]] = []
    for raw in SRC.read_text(encoding="utf-8").splitlines():
        line = raw.rstrip("\r")
        if not line:
            continue
        r = int(line[0:3].strip())
        g = int(line[4:7].strip())
        b = int(line[8:11].strip())
        name = line[12:].strip(" \t")
        entries.append((name, r, g, b))

    # Build deduplicated lowercase lookup table (last-wins if duplicate, matching StaticStringMap).
    by_lower: dict[str, tuple[int, int, int]] = {}
    for name, r, g, b in entries:
        low = name.lower()
        if low in by_lower and by_lower[low] != (r, g, b):
            raise RuntimeError(f"conflicting RGB for {low}: {by_lower[low]} vs {(r, g, b)}")
        by_lower[low] = (r, g, b)

    sorted_lookup = sorted(by_lower.items(), key=lambda kv: kv[0].encode("ascii"))

    out: list[str] = []
    out.append("//! Static X11 color table generated from Ghostty's `src/terminal/res/rgb.txt`")
    out.append("//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT/X11).")
    out.append("//! Regenerate with `python3 scripts/gen-x11-colors.py`.")
    out.append("//! See `THIRD_PARTY_NOTICES`.")
    out.append("")
    out.append("use core::ffi::CStr;")
    out.append("")
    out.append("/// All X11 colors in exact `rgb.txt` file order (null-terminated names).")
    out.append("#[allow(clippy::large_const_arrays)]")
    out.append(f"pub const X11_ENTRIES: [(&CStr, u8, u8, u8); {len(entries)}] = [")
    for name, r, g, b in entries:
        esc = name.replace("\\", "\\\\").replace('"', '\\"')
        out.append(f'    (c"{esc}", {r}, {g}, {b}),')
    out.append("];")
    out.append("")
    out.append("/// ASCII-lowercase sorted lookup table for O(log N) case-insensitive X11 lookup.")
    out.append(f"pub static X11_LOOKUP: [(&[u8], u8, u8, u8); {len(sorted_lookup)}] = [")
    for low, (r, g, b) in sorted_lookup:
        esc = low.replace("\\", "\\\\").replace('"', '\\"')
        out.append(f'    (b"{esc}", {r}, {g}, {b}),')
    out.append("];")
    out.append("")

    DST.write_text("\n".join(out), encoding="utf-8")
    print(f"Generated {DST} ({len(entries)} entries, {len(sorted_lookup)} unique lowercase keys)")


if __name__ == "__main__":
    main()
