#!/usr/bin/env python3
"""tools/workspace_diff.py PY.btfw RS.btfw — compare two workspaces member by member.

Prints one line per member and exits 1 on a difference that matters. Times
(created / modified / exportedAt) and the window's own canvas size are ignored;
report.html is compared by tools/html_report_diff.py.
"""
import hashlib
import json
import sys
import zipfile

SKIP = {("created",), ("modified",), ("exportedAt",),
        ("timelineViewport", "canvasW"), ("timelineViewport", "canvasH"),
        # the window's width decides the last visible pixel
        ("timelineViewport", "timeEnd"),
        ("report", "size"), ("report", "sha256")}


def walk(a, b, path=()):
    if path in SKIP:
        return
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                yield path + (k,), a.get(k, "<absent>"), b.get(k, "<absent>")
            else:
                yield from walk(a[k], b[k], path + (k,))
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            yield from walk(x, y, path + (i,))
    elif type(a) is not type(b) or a != b:
        yield path, a, b


def main() -> int:
    pz, rz = (zipfile.ZipFile(p) for p in sys.argv[1:3])
    pn, rn = ([i.filename for i in z.infolist()] for z in (pz, rz))
    bad = 0
    if pn != rn:
        print("members differ:", pn, rn)
        bad = 1
    for n in [x for x in pn if x in rn]:
        a, b = pz.read(n), rz.read(n)
        if a == b:
            print(f"  same      {n} ({len(a)} bytes)")
        elif n.endswith(".json"):
            d = list(walk(json.loads(a), json.loads(b)))
            print(f"  {'DIFFERS' if d else 'same data'} {n}")
            for p, x, y in d[:12]:
                print("     ", ".".join(map(str, p)), repr(x)[:120], "|", repr(y)[:120])
            bad |= bool(d)
        else:
            h = [hashlib.sha256(x).hexdigest()[:12] for x in (a, b)]
            print(f"  DIFFERS   {n} {len(a)} / {len(b)} bytes {h}")
            bad |= not n.endswith(".html")
    return bad


if __name__ == "__main__":
    sys.exit(main())
