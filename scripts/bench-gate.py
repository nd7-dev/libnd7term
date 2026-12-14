#!/usr/bin/env python3
"""Run the libnd7term throughput benchmark gate and compare against bench/baseline.json."""

from __future__ import annotations

import argparse
import datetime
import json
import os
import platform
import re
import shlex
import statistics
import subprocess
import sys
from pathlib import Path

PRESETS = [
    "ascii",
    "sgr",
    "cjk",
    "cursor",
    "source",
    "arabic",
    "arabic-harakat",
    "mixed",
]

MODES = ["nd7term", "nd7term-2027"]

THRPT_RE = re.compile(
    r"thrpt:\s*\[\s*([0-9.]+)\s+([KMG]iB/s)\s+([0-9.]+)\s+([KMG]iB/s)\s+([0-9.]+)\s+([KMG]iB/s)\s*\]"
)


def to_mib_s(val: float, unit: str) -> float:
    if unit == "GiB/s":
        return val * 1024.0
    if unit == "MiB/s":
        return val
    if unit == "KiB/s":
        return val / 1024.0
    raise ValueError(f"unknown throughput unit: {unit}")


def locate_bench_binary(cargo_cmd: list[str]) -> str:
    cmd = [*cargo_cmd, "bench", "--bench", "throughput", "--no-run", "--message-format=json"]
    res = subprocess.run(cmd, capture_output=True, text=True, check=True)
    exe: str | None = None
    for line in res.stdout.splitlines():
        if not line.startswith("{"):
            continue
        msg = json.loads(line)
        if msg.get("reason") != "compiler-artifact":
            continue
        target = msg.get("target", {})
        if target.get("name") == "throughput" and "bench" in target.get("kind", []):
            exe = msg.get("executable")
    if not exe:
        raise RuntimeError("failed to locate compiled `throughput` benchmark binary")
    return exe


def measure_one(bin_path: str, bench_id: str) -> float:
    cmd = [bin_path, "--bench", f"^{re.escape(bench_id)}$", "--noplot"]
    res = subprocess.run(cmd, capture_output=True, text=True, check=True)
    match = THRPT_RE.search(res.stdout)
    if not match:
        raise RuntimeError(
            f"failed to parse Criterion throughput for {bench_id}:\n{res.stdout}\n{res.stderr}"
        )
    return round(to_mib_s(float(match.group(3)), match.group(4)), 1)


def git_head_short() -> str:
    try:
        res = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            capture_output=True,
            text=True,
            check=True,
        )
        return res.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def rustc_version(cargo_cmd: list[str]) -> str:
    rustc_cmd = ["rustc", "--version"]
    if len(cargo_cmd) >= 2 and cargo_cmd[0] == "cargo" and cargo_cmd[1].startswith("+"):
        rustc_cmd = ["rustc", cargo_cmd[1], "--version"]
    try:
        res = subprocess.run(rustc_cmd, capture_output=True, text=True, check=True)
        return res.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def default_metric_ids(size: str) -> list[str]:
    return [f"terminal_{size}/{mode}/{preset}" for preset in PRESETS for mode in MODES]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--baseline", default="bench/baseline.json", help="Path to baseline JSON")
    ap.add_argument("--bin", dest="bin_path", help="Path to compiled throughput binary")
    ap.add_argument(
        "--cargo",
        default=os.environ.get("CARGO", "cargo +stable"),
        help="Cargo command used to locate the benchmark binary",
    )
    ap.add_argument("--size", default="80x24", help="Terminal grid size group (default: 80x24)")
    ap.add_argument(
        "--max-regression",
        type=float,
        default=None,
        help="Maximum allowed regression percent (default: baseline value or 5.0)",
    )
    ap.add_argument(
        "--update",
        action="store_true",
        help="Measure all gated metrics and write a fresh baseline JSON",
    )
    ap.add_argument(
        "--reps",
        type=int,
        default=1,
        help="Measurements per metric when running with --update (median is saved)",
    )
    args = ap.parse_args()

    cargo_cmd = shlex.split(args.cargo)
    bin_path = args.bin_path or locate_bench_binary(cargo_cmd)
    baseline_path = Path(args.baseline)

    if args.update:
        threshold = 5.0 if args.max_regression is None else args.max_regression
        metric_ids = default_metric_ids(args.size)
        metrics: dict[str, float] = {}
        print(f"{'Metric':<42} {'MiB/s':>10}")
        print("-" * 54)
        for metric_id in metric_ids:
            samples = [measure_one(bin_path, metric_id) for _ in range(max(1, args.reps))]
            med = round(statistics.median(samples), 1)
            metrics[metric_id] = med
            print(f"{metric_id:<42} {med:10.1f}", flush=True)

        payload = {
            "schema_version": 1,
            "suite": "throughput",
            "size": args.size,
            "max_regression_pct": threshold,
            "unit": "MiB/s",
            "higher_is_better": True,
            "recorded_at": datetime.datetime.now(datetime.timezone.utc)
            .replace(microsecond=0)
            .isoformat(),
            "git_commit": git_head_short(),
            "rustc": rustc_version(cargo_cmd),
            "platform": f"{platform.system()}-{platform.machine()}",
            "metrics": metrics,
        }
        baseline_path.parent.mkdir(parents=True, exist_ok=True)
        baseline_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        print(f"\nWrote {baseline_path} ({len(metrics)} metrics).")
        return 0

    if not baseline_path.exists():
        print(f"error: baseline file not found: {baseline_path}", file=sys.stderr)
        return 2

    baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    threshold = (
        args.max_regression
        if args.max_regression is not None
        else float(baseline.get("max_regression_pct", 5.0))
    )
    base_metrics: dict[str, float] = baseline["metrics"]

    print(
        f"{'Metric':<42} {'Baseline':>10} {'Current':>10} {'Delta':>9} {'Status':>8}"
    )
    print("-" * 83)

    failures: list[tuple[str, float, float, float]] = []
    for metric_id, base_val in base_metrics.items():
        cur = measure_one(bin_path, metric_id)
        delta_pct = (cur - base_val) / base_val * 100.0
        if delta_pct < -threshold:
            # Confirm with two extra runs (median of 3) to rule out transient contention.
            samples = [cur, measure_one(bin_path, metric_id), measure_one(bin_path, metric_id)]
            cur = round(statistics.median(samples), 1)
            delta_pct = (cur - base_val) / base_val * 100.0
        ok = delta_pct >= -threshold
        status = "PASS" if ok else "FAIL"
        if not ok:
            failures.append((metric_id, base_val, cur, delta_pct))
        print(
            f"{metric_id:<42} {base_val:10.1f} {cur:10.1f} {delta_pct:+8.1f}% {status:>8}",
            flush=True,
        )

    if failures:
        print(
            f"\nBenchmark gate FAILED ({len(failures)} metric(s) regressed > {threshold:.1f}%):",
            file=sys.stderr,
        )
        for metric_id, base_val, cur, delta_pct in failures:
            print(
                f"  {metric_id}: {base_val:.1f} -> {cur:.1f} MiB/s ({delta_pct:+.1f}%)",
                file=sys.stderr,
            )
        return 1

    print(
        f"\nBenchmark gate PASSED ({len(base_metrics)} metrics within -{threshold:.1f}% of baseline)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
