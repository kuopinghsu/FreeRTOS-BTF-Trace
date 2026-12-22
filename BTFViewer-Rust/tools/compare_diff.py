#!/usr/bin/env python3
"""Diff two Trace Compare JSON-lines dumps (tools/compare_dump.py vs
btf-compare-dump), record by record.

    python3 tools/compare_diff.py PY.jsonl RS.jsonl LABEL [--verbose] [--alt PY2.jsonl ...]

Prints `OK LABEL (N records)` or one `DIFF` line per mismatching record
(first differing path + both values) and exits 1.

`--alt` dumps are the same Python dump re-run under other PYTHONHASHSEED
values: Python orders exact ties in `recurring_patterns_across` (equal count
and duration) by set iteration, i.e. by string hash, so such a record has
several legitimate Python outputs. A Rust record that equals the record of
any alternate dump is accepted and counted as a hash-order tie.
"""
import json
import sys


def load(path):
    out = {}
    order = []
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            rec = json.loads(line)
            out[rec["k"]] = rec["v"]
            order.append(rec["k"])
    return out, order


def first_diff(a, b, path=""):
    if type(a) is not type(b):
        return path, a, b
    if isinstance(a, dict):
        for k in list(a) + [k for k in b if k not in a]:
            if k not in a or k not in b:
                return f"{path}.{k}", a.get(k, "<missing>"), b.get(k, "<missing>")
            d = first_diff(a[k], b[k], f"{path}.{k}")
            if d:
                return d
        return None
    if isinstance(a, list):
        for i, (x, y) in enumerate(zip(a, b)):
            d = first_diff(x, y, f"{path}[{i}]")
            if d:
                return d
        if len(a) != len(b):
            return f"{path}.len", len(a), len(b)
        return None
    return None if a == b else (path, a, b)


def count_diffs(a, b):
    """Number of differing top-level list items (rows) in a record."""
    if isinstance(a, list) and isinstance(b, list):
        n = sum(1 for x, y in zip(a, b) if x != y)
        return n + abs(len(a) - len(b))
    return 0 if a == b else 1


def short(v, n=300):
    s = json.dumps(v, ensure_ascii=False)
    return s if len(s) <= n else s[:n] + "…"


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    py, py_order = load(sys.argv[1])
    rs, _ = load(sys.argv[2])
    label = sys.argv[3]
    rest = sys.argv[4:]
    verbose = "--verbose" in rest
    alts = []
    if "--alt" in rest:
        alts = [load(p)[0] for p in rest[rest.index("--alt") + 1:] if p != "--verbose"]
    bad = 0
    ties = 0
    for k in py_order + [k for k in rs if k not in py]:
        if k not in rs:
            print(f"DIFF {label} {k}: missing in Rust dump")
            bad += 1
            continue
        if k not in py:
            print(f"DIFF {label} {k}: missing in Python dump")
            bad += 1
            continue
        a, b = py[k], rs[k]
        if a == b:
            continue
        if any(alt.get(k) == b for alt in alts):
            ties += 1
            continue
        bad += 1
        d = first_diff(a, b) or ("", a, b)
        if isinstance(d[1], str) and isinstance(d[2], str):  # show where the strings part
            x, y = d[1], d[2]
            i = next((j for j in range(min(len(x), len(y))) if x[j] != y[j]), min(len(x), len(y)))
            lo = max(0, i - 60)
            d = (f"{d[0]} @{i}", ("…" if lo else "") + x[lo:i + 120], ("…" if lo else "") + y[lo:i + 120])
        print(f"DIFF {label} {k}{d[0]} ({count_diffs(a, b)} item(s)): py={short(d[1])} rs={short(d[2])}")
        if verbose and isinstance(a, list) and isinstance(b, list):
            shown = 0
            for i, (x, y) in enumerate(zip(a, b)):
                if x != y:
                    print(f"    [{i}] py={short(x, 600)}")
                    print(f"    [{i}] rs={short(y, 600)}")
                    shown += 1
                    if shown >= 5:
                        break
    if bad:
        print(f"FAIL {label}: {bad}/{len(py)} record(s) differ")
        sys.exit(1)
    tie_note = f"; {ties} matched only a PYTHONHASHSEED variant (hash-order tie)" if ties else ""
    print(f"OK {label} ({len(py)} records{tie_note})")


if __name__ == "__main__":
    main()
