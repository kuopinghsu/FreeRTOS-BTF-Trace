#!/usr/bin/env python3
"""Compare tools/evidence_package_dump.py output with btf-evidence-package-dump.

    python3 tools/evidence_package_diff.py PY.json RS.json LABEL

Every case's ``out`` (the port's own findings) and, where present,
``out_fed`` (Python's findings fed to the Rust pipeline) must equal Python's
``out`` key by key. VERBOSE=1 prints both sides around the first difference.
"""
import json
import os
import sys


def first_diff(a, b):
    a, b = str(a), str(b)
    for i, (x, y) in enumerate(zip(a, b)):
        if x != y:
            return i
    return min(len(a), len(b))


def main():
    py_path, rs_path, label = sys.argv[1:4]
    py = json.load(open(py_path, encoding="utf-8"))["cases"]
    rs = json.load(open(rs_path, encoding="utf-8"))["cases"]
    verbose = bool(os.environ.get("VERBOSE"))
    bad = 0
    total = 0
    if len(py) != len(rs):
        print(f"FAIL {label}: {len(py)} Python cases vs {len(rs)} Rust cases")
        return 1
    for pc, rc in zip(py, rs):
        for variant in ("out", "out_fed"):
            if variant not in rc:
                continue
            total += 1
            for key, pv in pc["out"].items():
                rv = rc[variant].get(key)
                if pv != rv:
                    bad += 1
                    i = first_diff(pv, rv)
                    print(f"  MISMATCH {label} / {pc['label']} [{variant}.{key}] at {i}")
                    if verbose:
                        print(f"    py: …{str(pv)[max(0, i - 160):i + 160]}")
                        print(f"    rs: …{str(rv)[max(0, i - 160):i + 160]}")
                    break
    print(f"{'OK  ' if not bad else 'FAIL'} {label}: {total - bad}/{total} case runs match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
