#!/usr/bin/env python3
"""Compare tools/ai_query_tools_dump.py (Python) with btf-ai-query-tools-dump (Rust).

    ai_query_tools_diff.py PY.json RS.json NAME

Results are compared through json.dumps, so key order and int-vs-float
count. One line per mismatching step (first differing line), then a tally
per tool; exit 1 on any mismatch. VERBOSE=1 prints a unified diff of the
first mismatch of each tool; TOOLS=a,b limits the report to those tools.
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
            return f"line {i + 1}: py={x[:170]!r} rs={y[:170]!r}"
    return f"length py={len(al)} rs={len(bl)}"


def main():
    py = json.load(open(sys.argv[1], encoding="utf-8"))
    rs = json.load(open(sys.argv[2], encoding="utf-8"))
    name = sys.argv[3] if len(sys.argv) > 3 else ""
    verbose = os.environ.get("VERBOSE")
    want = [t for t in os.environ.get("TOOLS", "").split(",") if t]
    rgroups = {g["name"]: g for g in rs["groups"]}
    bad = total = 0
    tally, shown = {}, set()
    for pg in py["groups"]:
        rg = rgroups.get(pg["name"])
        if rg is None:
            continue
        gname = f"{name} {pg['name']}"
        if len(pg["steps"]) != len(rg["steps"]):
            bad += 1
            print(f"FAIL {gname}: step count py={len(pg['steps'])} rs={len(rg['steps'])}")
        for i, (ps, rst) in enumerate(zip(pg["steps"], rg["steps"])):
            if "state" in ps:
                ps = {"tool": "(stores)", "args": {}, "result": ps["state"]}
                rst = {"result": rst.get("state")}
            if "tool" not in ps or (want and ps["tool"] not in want):
                continue
            total += 1
            a = canon({"result": ps.get("result"), "effects": ps.get("effects")})
            b = canon({"result": rst.get("result"), "effects": rst.get("effects")})
            t = tally.setdefault(ps["tool"], [0, 0])
            t[1] += 1
            if a == b:
                t[0] += 1
                continue
            bad += 1
            if bad <= int(os.environ.get("MAXFAIL", "40")):
                print(f"FAIL {gname} #{i} {ps['tool']} {json.dumps(ps['args'], ensure_ascii=False)[:110]}: "
                      f"{first_diff(a, b)}")
            if verbose and ps["tool"] not in shown:
                shown.add(ps["tool"])
                sys.stdout.writelines(difflib.unified_diff(a.splitlines(True), b.splitlines(True), "py", "rs", n=2))
                print()
        if not want:
            total += 1
            a, b = canon(pg["state"]), canon(rg["state"])
            if a != b:
                bad += 1
                print(f"FAIL {gname} state after the steps: {first_diff(a, b)}")
    if bad or verbose:
        for tool, (ok, n) in tally.items():
            if ok != n or verbose:
                print(f"     {tool}: {ok}/{n}")
    print(f"{'OK  ' if not bad else 'FAIL'} {name}: {total - bad}/{total}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
