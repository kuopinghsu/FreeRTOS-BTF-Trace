#!/usr/bin/env python3
"""Compare tools/ai_dump.py (Python) and btf-ai-dump (Rust) output.

    ai_diff.py PY.json RS.json NAME

Values are compared through json.dumps so int-vs-float and key order count.
Prints one line per mismatching scenario (first differing line of the message
text); exit 1 on any mismatch. VERBOSE=1 prints a unified diff.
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
    bad = 0
    total = 0
    for key in ("findings",):
        total += 1
        if canon(py.get(key)) != canon(rs.get(key)):
            bad += 1
            print(f"FAIL {name} {key}: {first_diff(canon(py.get(key)), canon(rs.get(key)))}")
    for k in ("findings_text", "span", "cores", "scope", "trace_time_unit"):
        total += 1
        if canon(py["context"].get(k)) != canon(rs["context"].get(k)):
            bad += 1
            print(f"FAIL {name} context.{k}: py={py['context'].get(k)!r:.200} rs={rs['context'].get(k)!r:.200}")
    for ps, rsc in zip(py["scenarios"], rs["scenarios"]):
        total += 1
        a, b = canon(ps["messages"]), canon(rsc["messages"])
        if a != b:
            bad += 1
            # compare message by message for a readable hint
            hint = ""
            for i, (ma, mb) in enumerate(zip(ps["messages"], rsc["messages"])):
                if canon(ma) != canon(mb):
                    ca = ma.get("content") if isinstance(ma.get("content"), str) else canon(ma)
                    cb = mb.get("content") if isinstance(mb.get("content"), str) else canon(mb)
                    hint = f"msg {i} ({ma.get('role')}): {first_diff(ca, cb)}"
                    if verbose:
                        sys.stdout.writelines(difflib.unified_diff(
                            ca.splitlines(True), cb.splitlines(True), "py", "rs", n=1))
                    break
            if not hint:
                hint = f"count py={len(ps['messages'])} rs={len(rsc['messages'])}"
            print(f"FAIL {name} {ps['id']}: {hint}")
    if len(py["scenarios"]) != len(rs["scenarios"]):
        bad += 1
        print(f"FAIL {name} scenario count")
    for pt, rt in zip(py["tools"], rs["tools"]):
        total += 1
        if canon(pt) != canon(rt):
            bad += 1
            pn = [t["function"]["name"] for t in pt["tools"]]
            rn = [t["function"]["name"] for t in rt["tools"]]
            print(f"FAIL {name} tools {pt['mode']}/{pt['stage']}/{pt['template']}: "
                  f"elevated py={pt['elevated']} rs={rt['elevated']} rounds py={pt['max_rounds']} "
                  f"rs={rt['max_rounds']} names py={pn} rs={rn}")
    print(f"{'OK  ' if not bad else 'FAIL'} {name}: {total - bad}/{total}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
