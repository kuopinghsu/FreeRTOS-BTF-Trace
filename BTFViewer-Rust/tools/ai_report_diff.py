#!/usr/bin/env python3
"""Compare the Python and Rust dumps of the AI report export cases
(tools/ai_report_dump.py vs btf-ai-report-dump).

    ai_report_diff.py PY.json RS.json [label]

Prints `OK   label: n/n`, or for each differing case its id and the first
differing line. VERBOSE=1 adds a unified diff; ONLY=text keeps the cases
whose id contains the text. Exit status 1 when a case differs.
"""
import difflib
import json
import os
import sys


def text_of(x):
    if isinstance(x, str):
        return x
    return json.dumps(x, ensure_ascii=False, indent=1, sort_keys=False)


def first_diff(a, b):
    la, lb = a.split("\n"), b.split("\n")
    for i in range(max(len(la), len(lb))):
        x = la[i] if i < len(la) else "<missing>"
        y = lb[i] if i < len(lb) else "<missing>"
        if x != y:
            col = next((k for k in range(min(len(x), len(y))) if x[k] != y[k]), min(len(x), len(y)))
            lo = max(0, col - 60)
            return f"line {i + 1} col {col + 1}: py={x[lo:col + 100]!r} rs={y[lo:col + 100]!r}"
    return "(same text, different type)"


def main():
    py = json.load(open(sys.argv[1], encoding="utf-8"))
    rs = json.load(open(sys.argv[2], encoding="utf-8"))
    label = sys.argv[3] if len(sys.argv) > 3 else "ai-report"
    only = os.environ.get("ONLY", "")
    verbose = bool(os.environ.get("VERBOSE"))
    rs_by_id = {c["id"]: c for c in rs["cases"]}
    total = bad = 0
    kinds = {}
    for c in py["cases"]:
        if only and only not in c["id"]:
            continue
        total += 1
        k = kinds.setdefault(c["kind"], [0, 0])
        k[0] += 1
        r = rs_by_id.get(c["id"])
        if r is not None and r["out"] == c["out"]:
            k[1] += 1
            continue
        bad += 1
        a, b = text_of(c["out"]), text_of(r["out"] if r is not None else "<no such case in the Rust dump>")
        print(f"FAIL {c['id']}: {first_diff(a, b)}")
        if verbose:
            for line in difflib.unified_diff(a.split("\n"), b.split("\n"), "python", "rust", lineterm="", n=1):
                print("    " + line[:400])
    if bad:
        for kind, (n, ok) in kinds.items():
            if ok != n:
                print(f"     {kind}: {ok}/{n}")
        print(f"FAIL {label}: {total - bad}/{total}")
        sys.exit(1)
    print(f"OK   {label}: {total}/{total}")


if __name__ == "__main__":
    main()
