#!/usr/bin/env python3
"""Compare tools/corridor_dump.py (Python) and btf-corridor-dump (Rust) outputs.

    python3 tools/corridor_diff.py PY.jsonl RS.jsonl LABEL [--verbose]

Records are compared line by line (streamed). Numbers compare as floats
(Python int 5 == Rust 5.0), exactly; strings, bools and nulls exactly.
Prints one line per record family: OK n or FAIL k/n with the first
differences. Exit 1 on any mismatch.
"""
import json
import sys
from collections import OrderedDict


def diff(a, b, path="$"):
    """First difference between a and b as (path, a, b), else None."""
    if isinstance(a, bool) or isinstance(b, bool):
        return None if a is b or (type(a) is type(b) and a == b) else (path, a, b)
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
    per = OrderedDict()
    n_py = n_rs = 0
    with open(py_path, encoding="utf-8") as fp, open(rs_path, encoding="utf-8") as fr:
        while True:
            lp, lr = fp.readline(), fr.readline()
            if not lp and not lr:
                break
            if not lp or not lr:
                n_py += bool(lp)
                n_rs += bool(lr)
                print(f"FAIL {label}: Python and Rust record counts differ")
                return 1
            n_py += 1
            n_rs += 1
            p, r = json.loads(lp), json.loads(lr)
            fam = p["fam"]
            st = per.setdefault(fam, [0, 0, []])
            st[1] += 1
            d = None
            if r.get("fam") != fam or diff(p["req"], r.get("req")) is not None:
                d = ("$.req", p["req"], r.get("req"))
            else:
                d = diff(p["out"], r.get("out"), "$.out")
            if d is None:
                st[0] += 1
            else:
                st[2].append((p["req"], d))
    bad = 0
    for fam, (ok, n, fails) in per.items():
        if ok == n:
            print(f"OK   {label} {fam} {n}")
            continue
        bad = 1
        print(f"FAIL {label} {fam} {n - ok}/{n}")
        for req, (path, a, b) in fails[: (8 if verbose else 2)]:
            print(f"     req={short(req)}")
            print(f"       {path}: py={short(a)} rs={short(b)}")
    return bad


if __name__ == "__main__":
    sys.exit(main())
