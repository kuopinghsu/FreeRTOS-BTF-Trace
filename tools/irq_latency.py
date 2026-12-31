#!/usr/bin/env python3
"""Summarize interrupt-latency STI samples from BTF (no dependencies)."""

import argparse
import bz2
import csv
import gzip
import math
import re
from collections import defaultdict
from pathlib import Path
from statistics import fmean


NOTE = re.compile(r"irq:(\d+) ticks:(\d+) hz:(\d+)", re.ASCII)
CORE = re.compile(r"Core_(\d+)", re.ASCII)
QUALITY = ("#ringOverflow true", "#taskTableOverflow true", "#truncated true")
U32_MAX = (1 << 32) - 1


def analyze(lines):
    """Return rows grouped by (servicing core, IRQ), metadata, and bad rows.

    Durations come from captured counter deltas, not BTF marker timestamps.
    """
    groups = defaultdict(list)
    warnings = set()
    rejected = 0
    for line in lines:
        if line.strip() in QUALITY:
            warnings.add(line.strip())
        if line.startswith("#"):
            continue
        row = next(csv.reader([line]))
        if len(row) < 5 or row[4].strip() != "interrupt_latency":
            continue
        core = CORE.fullmatch(row[1].strip())
        note = NOTE.fullmatch(row[7].strip()) if len(row) == 8 else None
        if not core or not note or row[3].strip() != "STI" or row[6].strip() != "trigger":
            rejected += 1
            continue
        irq, ticks, hz = map(int, note.groups())
        core_id = int(core.group(1))
        if not (0 <= core_id <= 127 and irq <= U32_MAX and ticks <= U32_MAX
                and 0 < hz <= U32_MAX):
            rejected += 1
            continue
        groups[(core_id, irq)].append(ticks * 1_000_000_000 / hz)
    rows = []
    for (core_id, irq), values in sorted(groups.items()):
        values.sort()
        n = len(values)

        def percentile(p):
            return values[math.ceil(n * p) - 1]

        rows.append({
            "core": core_id, "irq": irq, "count": n,
            "min": values[0], "avg": fmean(values), "p50": percentile(.50),
            "p95": percentile(.95), "p99": percentile(.99), "max": values[-1],
            "jitter": values[-1] - values[0],
        })
    return rows, sorted(warnings), rejected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path, help="BTF, BTF.GZ or BTF.BZ2")
    args = parser.parse_args()
    opener = {".gz": gzip.open, ".bz2": bz2.open}.get(args.trace.suffix.lower(), open)
    # A task name may hold any bytes: the recorder can cut one in the middle of a character.
    with opener(args.trace, "rt", encoding="utf-8-sig", errors="replace", newline="") as trace:
        rows, warnings, rejected = analyze(trace)
    for warning in warnings:
        print(f"Warning: {warning}; retained samples only.")
    if rejected:
        print(f"Warning: {rejected} malformed interrupt latency row(s) excluded.")
    if not rows:
        print("No valid interrupt latency samples; measurement unavailable.")
        return 1
    print("Interrupt latency (ns), grouped by servicing core and IRQ")
    print("Observed maxima only; marker times are trace-write times, not ISR-entry times.")
    print(f"{'Core':>5} {'IRQ':>5} {'Count':>8} {'Min':>12} {'Avg':>12} "
          f"{'p50':>12} {'p95':>12} {'p99':>12} {'Max':>12} {'Jitter':>12}")
    for row in rows:
        duration_text = " ".join(f"{row[key]:12.2f}" for key in
                                 ("min", "avg", "p50", "p95", "p99", "max", "jitter"))
        print(f"{row['core']:5d} {row['irq']:5d} {row['count']:8d} {duration_text}")
    if any(row["count"] < 100 for row in rows):
        print("Small sample: p99 equals Max for groups with fewer than 100 samples.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
