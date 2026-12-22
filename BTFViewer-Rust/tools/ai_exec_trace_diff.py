#!/usr/bin/env python3
"""Compare tools/ai_exec_trace_dump.py (Python) and btf-ai-exec-dump (Rust).

    ai_exec_trace_diff.py PY.json RS.json NAME

Each case's "result" is compared through json.dumps without sort_keys, so key
order and int-vs-float typing count. Prints the first differences; exit 1 on
any mismatch. VERBOSE=1 prints every failing case.
"""
import json
import os
import sys


def canon(x):
    return json.dumps(x, ensure_ascii=False, sort_keys=False)


def first_path_diff(a, b, path="$"):
    """Path + values of the first structural difference (order/type aware)."""
    if type(a) is not type(b):
        return f"{path}: py={canon(a)[:200]} ({type(a).__name__}) rs={canon(b)[:200]} ({type(b).__name__})"
    if isinstance(a, dict):
        ka, kb = list(a), list(b)
        if ka != kb:
            return f"{path}: keys py={ka} rs={kb}"
        for k in ka:
            d = first_path_diff(a[k], b[k], f"{path}.{k}")
            if d:
                return d
        return None
    if isinstance(a, list):
        for i, (x, y) in enumerate(zip(a, b)):
            d = first_path_diff(x, y, f"{path}[{i}]")
            if d:
                return d
        if len(a) != len(b):
            return f"{path}: len py={len(a)} rs={len(b)}"
        return None
    if a != b:
        return f"{path}: py={canon(a)[:200]} rs={canon(b)[:200]}"
    return None


def main():
    py = json.load(open(sys.argv[1], encoding="utf-8"))
    rs = json.load(open(sys.argv[2], encoding="utf-8"))
    name = sys.argv[3] if len(sys.argv) > 3 else ""
    limit = 10**9 if os.environ.get("VERBOSE") else 12
    bad = total = 0
    for key, label in (("raw_metric", ("task", "metric", "lo", "hi")),
                       ("search", ("query", "mode"))):
        pc, rc = py.get(key) or [], rs.get(key) or []
        if len(pc) != len(rc):
            print(f"FAIL {name} {key}: case count py={len(pc)} rs={len(rc)}")
            bad += 1
        for a, b in zip(pc, rc):
            total += 1
            if canon(a["result"]) == canon(b["result"]):
                continue
            bad += 1
            if bad <= limit:
                case = " ".join(f"{k}={a.get(k)!r}" for k in label)
                if key == "search" and a.get("annotations"):
                    case += " +anns"
                print(f"FAIL {name} {key} [{case}]: {first_path_diff(a['result'], b['result'])}")
    status = "OK  " if not bad else "FAIL"
    print(f"{status} {name}: {total - bad}/{total}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
