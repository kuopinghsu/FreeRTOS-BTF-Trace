#!/usr/bin/env python3
"""Compare tools/plot_dump.py (Python) and btf-plot-dump (Rust) outputs.

    python3 tools/plot_diff.py PY.jsonl RS.jsonl LABEL [--verbose]

Numbers compare as floats (Python int 5 == Rust 5.0); strings exactly. The
plot colour is compared only when Rust resolved it to a hex value (task /
core / interval / tag colours are resolved by the viewer theme).
Prints one line per kind: OK n or FAIL k/n with the first differences.
"""
import json
import sys
from collections import OrderedDict


def diff(a, b, path="$"):
    """First difference between a and b as (path, a, b), else None."""
    if isinstance(a, bool) or isinstance(b, bool):
        return None if a == b else (path, a, b)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return None if float(a) == float(b) else (path, a, b)
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return (path + ".len", len(a), len(b))
        for i, (x, y) in enumerate(zip(a, b)):
            d = diff(x, y, f"{path}[{i}]")
            if d:
                return d
        return None
    if isinstance(a, dict) and isinstance(b, dict):
        for k in a:
            if k not in b:
                return (f"{path}.{k}", a[k], "<missing>")
            d = diff(a[k], b[k], f"{path}.{k}")
            if d:
                return d
        for k in b:
            if k not in a:
                return (f"{path}.{k}", "<missing>", b[k])
        return None
    return None if a == b else (path, a, b)


def short(v):
    s = json.dumps(v, ensure_ascii=False)
    return s if len(s) <= 160 else s[:157] + "..."


def main():
    py_path, rs_path, label = sys.argv[1:4]
    verbose = "--verbose" in sys.argv
    py = [json.loads(l) for l in open(py_path, encoding="utf-8")]
    rs = [json.loads(l) for l in open(rs_path, encoding="utf-8")]
    if len(py) != len(rs):
        print(f"FAIL {label}: {len(py)} Python records vs {len(rs)} Rust")
        return 1
    per = OrderedDict()
    for p, r in zip(py, rs):
        kind = p["kind"]
        ok, n, fails = per.setdefault(kind, [0, 0, []])
        per[kind][1] += 1
        pc, rc = p.get("color"), r.get("color")
        p2, r2 = dict(p), dict(r)
        if not (isinstance(rc, str) and rc.startswith("#")):
            p2.pop("color", None)
            r2.pop("color", None)
        d = diff(p2, r2)
        if d is None:
            per[kind][0] += 1
        else:
            fails.append((p.get("mk"), p.get("preemptor"), p.get("mutex_object"), d))
    bad = 0
    for kind, (ok, n, fails) in per.items():
        if ok == n:
            print(f"OK   {label} {kind} {n}")
            continue
        bad = 1
        print(f"FAIL {label} {kind} {n - ok}/{n}")
        for mk, pre, obj, (path, a, b) in fails[: (8 if verbose else 2)]:
            extra = f" pre={pre}" if pre else (f" obj={obj}" if obj else "")
            print(f"     mk={mk!r}{extra} {path}: py={short(a)} rs={short(b)}")
    return bad


if __name__ == "__main__":
    sys.exit(main())
