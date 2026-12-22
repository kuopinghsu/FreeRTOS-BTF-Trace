#!/usr/bin/env python3
"""Compare the Statistics HTML reports of tools/html_report_dump.py and
btf-html-report byte for byte.

    python3 tools/html_report_diff.py OUTDIR LABEL

The generation time is fixed in both. If the Python app version differs from
the one compiled into Rust, the Python text is rewritten to the Rust version
first, and a note says so. For a failing case the first differing line is
printed with the card it is in; VERBOSE=1 prints every differing line.
"""
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
RS_VERSION = os.path.join(HERE, "..", "crates", "btf-core", "src", "compare", "assets", "app_version.txt")


def card_of(lines, i):
    """Heading of the report card that line *i* belongs to."""
    for ln in reversed(lines[: i + 1]):
        m = re.findall(r"<h2>(.*?)</h2>", ln)
        if m:
            return m[-1]
    return "(head)"


def around(line, other):
    """The part of *line* where it first differs from *other*."""
    i = next((k for k, (x, y) in enumerate(zip(line, other)) if x != y), min(len(line), len(other)))
    return f"col {i}: …{line[max(0, i - 80):i + 120]}…"


def main():
    outdir, label = sys.argv[1:3]
    meta = json.load(open(os.path.join(outdir, "cases.json"), encoding="utf-8"))
    rs_version = open(RS_VERSION, encoding="utf-8").read()
    bad = []
    size = 0
    for name in meta["cases"]:
        a = open(os.path.join(outdir, f"{name}.py.html"), "rb").read()
        try:
            b = open(os.path.join(outdir, f"{name}.rs.html"), "rb").read()
        except OSError:
            b = b""
        if meta["app_version"] != rs_version:
            for pat in ("v%s", "BTFViewer %s"):
                a = a.replace((pat % meta["app_version"]).encode(), (pat % rs_version).encode())
        size += len(a)
        if a == b:
            continue
        bad.append(name)
        x = a.decode("utf-8", "replace").split("\n")
        y = b.decode("utf-8", "replace").split("\n")
        ops = [o for o in difflib.SequenceMatcher(None, x, y, autojunk=False).get_opcodes() if o[0] != "equal"]
        print(f"  DIFF {label} / {name}: {len(a)} vs {len(b)} bytes, {len(ops)} differing block(s)")
        for tag, i1, i2, j1, j2 in ops if os.environ.get("VERBOSE") else ops[:1]:
            p, r = "\n".join(x[i1:i2]), "\n".join(y[j1:j2])
            print(f"    [{card_of(x, max(i1 - 1, 0) if i1 == i2 else i1)}] {tag} at line {i1 + 1}")
            print(f"      py {around(p, r)}")
            print(f"      rs {around(r, p)}")
    n = len(meta["cases"])
    note = "" if meta["app_version"] == rs_version else f" (app version {meta['app_version']} vs {rs_version} ignored)"
    print(f"{'FAIL' if bad else 'OK  '} {label}: {n - len(bad)}/{n} reports identical, {size} bytes{note}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
