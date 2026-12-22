#!/usr/bin/env python3
"""Compare tools/notebook_dump.py output with btf-notebook-dump output.

    python3 tools/notebook_diff.py CORPUS.json PY.json RS.json [LABEL]

Every step of every program is a case. Prints one DIFF line per failing case
(program, step index, function, first differing JSON path), then a summary
``OK   LABEL: N/N cases`` or ``FAIL LABEL: ...``. VERBOSE=1 prints both sides
around the first difference; MAXDIFF=N caps the DIFF lines (default 40).
"""
import json
import os
import sys
from collections import Counter

MISSING = object()


def first_diff(a, b, path="$"):
    """First path where the parsed JSON values differ (key order counts)."""
    if type(a) is not type(b):
        return path, a, b
    if isinstance(a, dict):
        ka, kb = list(a), list(b)
        for i in range(max(len(ka), len(kb))):
            x = ka[i] if i < len(ka) else MISSING
            y = kb[i] if i < len(kb) else MISSING
            if x != y:
                return f"{path}.<key #{i}>", x, y
            d = first_diff(a[x], b[y], f"{path}.{x}")
            if d:
                return d
        return None
    if isinstance(a, list):
        for i in range(max(len(a), len(b))):
            x = a[i] if i < len(a) else MISSING
            y = b[i] if i < len(b) else MISSING
            if x is MISSING or y is MISSING:
                return f"{path}[{i}]", x, y
            d = first_diff(x, y, f"{path}[{i}]")
            if d:
                return d
        return None
    if a != b or (isinstance(a, float) and repr(a) != repr(b)):
        return path, a, b
    return None


def describe(pr, rr):
    if "err" in pr or "err" in rr:
        return "$", pr.get("err", "ok"), rr.get("err", "ok")
    try:
        d = first_diff(json.loads(pr["ok"]), json.loads(rr["ok"]))
    except ValueError:
        d = None
    if d:
        return d
    a, b = pr["ok"], rr["ok"]
    i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
    return f"<text @{i}>", a[max(0, i - 30):i + 50], b[max(0, i - 30):i + 50]


def short(v, n=160):
    s = "<missing>" if v is MISSING else repr(v)
    return s if len(s) <= n else s[:n] + "…"


def main():
    corpus_p, py_p, rs_p = sys.argv[1:4]
    label = sys.argv[4] if len(sys.argv) > 4 else os.path.basename(py_p)
    verbose = os.environ.get("VERBOSE") == "1"
    maxdiff = int(os.environ.get("MAXDIFF", "40"))
    corpus = json.load(open(corpus_p, encoding="utf-8"))
    py = json.load(open(py_p, encoding="utf-8"))
    rs = json.load(open(rs_p, encoding="utf-8"))
    total = ok = shown = 0
    bad_fns = Counter()
    progs_py, progs_rs = py["programs"], rs["programs"]
    if len(progs_py) != len(progs_rs):
        print(f"DIFF {label}: program count {len(progs_py)} vs {len(progs_rs)}")
    for prog, pp, rp in zip(corpus["programs"], progs_py, progs_rs):
        steps = prog["steps"]
        po, ro = pp["out"], rp["out"]
        if len(po) != len(ro):
            print(f"DIFF {label}/{prog['name']}: step count {len(po)} vs {len(ro)}")
        for i, (st, pr, rr) in enumerate(zip(steps, po, ro)):
            total += 1
            if pr == rr:
                ok += 1
                continue
            bad_fns[st["fn"]] += 1
            if shown < maxdiff:
                shown += 1
                path, a, b = describe(pr, rr)
                print(f"DIFF {label}/{prog['name']}#{i} {st['fn']} at {path}: py={short(a)} rs={short(b)}")
                if verbose:
                    print("  args:", short(json.dumps(st.get("args"), ensure_ascii=False), 600))
                    print("  py:", short(pr, 2000))
                    print("  rs:", short(rr, 2000))
    if ok == total and len(progs_py) == len(progs_rs):
        print(f"OK   {label}: {ok}/{total} cases ({len(progs_py)} programs)")
        return 0
    worst = ", ".join(f"{k}×{v}" for k, v in bad_fns.most_common(8))
    print(f"FAIL {label}: {ok}/{total} cases OK; failing: {worst}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
