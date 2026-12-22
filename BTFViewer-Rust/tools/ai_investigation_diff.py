#!/usr/bin/env python3
"""Compare tools/ai_investigation_dump.py (Python) with
btf-ai-investigation-dump (Rust) output.

    ai_investigation_diff.py PY.json RS.json NAME

Values are compared through json.dumps, so key order and int-vs-float count.
Prints one line per mismatching case (first differing line); exit 1 on any
mismatch. VERBOSE=1 prints a unified diff of the first mismatch per tool.
"""
import difflib
import json
import os
import sys


def canon(x):
    return json.dumps(x, ensure_ascii=False, indent=1)


def first_diff(a, b):
    al, bl = a.splitlines(), b.splitlines()
    for i, (x, y) in enumerate(zip(al, bl)):
        if x != y:
            return f"line {i + 1}: py={x[:160]!r} rs={y[:160]!r}"
    return f"length py={len(al)} rs={len(bl)}"


def main():
    py = json.load(open(sys.argv[1], encoding="utf-8"))
    rs = json.load(open(sys.argv[2], encoding="utf-8"))
    name = sys.argv[3] if len(sys.argv) > 3 else ""
    verbose = os.environ.get("VERBOSE")
    bad = total = 0
    shown = set()
    if len(py["groups"]) != len(rs["groups"]):
        print(f"FAIL {name}: group count py={len(py['groups'])} rs={len(rs['groups'])}")
        sys.exit(1)
    for pg, rg in zip(py["groups"], rs["groups"]):
        gname = f"{name} {pg['name']}"
        total += 1
        if canon(pg["findings"]) != canon(rg["findings"]):
            bad += 1
            print(f"FAIL {gname} findings: {first_diff(canon(pg['findings']), canon(rg['findings']))}")
        if len(pg["cases"]) != len(rg["cases"]):
            bad += 1
            print(f"FAIL {gname}: case count py={len(pg['cases'])} rs={len(rg['cases'])}")
        for pc, rc in zip(pg["cases"], rg["cases"]):
            total += 1
            a, b = canon(pc["result"]), canon(rc["result"])
            if a != b:
                bad += 1
                if bad <= 40:
                    print(f"FAIL {gname} {pc['tool']} {json.dumps(pc['args'], ensure_ascii=False)[:120]}: "
                          f"{first_diff(a, b)}")
                if verbose and pc["tool"] not in shown:
                    shown.add(pc["tool"])
                    sys.stdout.writelines(difflib.unified_diff(
                        a.splitlines(True), b.splitlines(True), "py", "rs", n=2))
    print(f"{'OK  ' if not bad else 'FAIL'} {name}: {total - bad}/{total}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
