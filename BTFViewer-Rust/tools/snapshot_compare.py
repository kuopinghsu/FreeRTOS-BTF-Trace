#!/usr/bin/env python3
"""Compare tools/snapshot_dump.py (py.json, py-*.png) with btf-snapshot-dump
(rs.json, rs-*.png). Every per-step editor state must match exactly (floats
to 1e-9). Images: "aa" counts pixels differing by more than 8 levels
(anti-aliasing: Qt's gray raster / QStroker vs tiny-skia on thick strokes);
"hard" counts pixels with no match within their 3x3 neighbourhood (48
levels). An image fails when hard pixels exceed 0.05 % of its area (at least
16), which a
missing, misplaced or mis-coloured shape always does."""
import json
import math
import os
import sys

from PIL import Image, ImageChops, ImageFilter


def diff(a, b, path=""):
    if isinstance(a, float) or isinstance(b, float):
        if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool) \
                and not isinstance(b, bool) and math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-9):
            return None
        return f"{path}: {a!r} != {b!r}"
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                return f"{path}.{k}: missing on {'py' if k not in a else 'rs'} ({a.get(k, b.get(k))!r})"
            d = diff(a[k], b[k], f"{path}.{k}")
            if d:
                return d
        return None
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return f"{path}: len {len(a)} != {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            d = diff(x, y, f"{path}[{i}]")
            if d:
                return d
        return None
    return None if a == b else f"{path}: {a!r} != {b!r}"


def _hard(a, b, t):
    """Pixels of `a` whose channels fall more than `t` outside the 3x3
    neighbourhood range of `b` (anti-aliasing / half-pixel shifts pass)."""
    lo = b.filter(ImageFilter.MinFilter(3))
    hi = b.filter(ImageFilter.MaxFilter(3))
    over = ImageChops.subtract(a, hi)
    under = ImageChops.subtract(lo, a)
    m = ImageChops.lighter(over, under)
    return sum(1 for px in m.get_flattened_data() if max(px) > t)


def img_diff(pa, pb, t=48):
    a = Image.open(pa).convert("RGB")
    b = Image.open(pb).convert("RGB")
    if a.size != b.size:
        return f"size {a.size} != {b.size}", 1e9, 0, 0
    d = ImageChops.difference(a, b)
    hist = [max(px) for px in d.get_flattened_data()]
    mx = max(hist)
    n = sum(1 for v in hist if v > 8)
    hard = _hard(a, b, t) + _hard(b, a, t) if n else 0
    return None, mx, n, hard


def main():
    py_dir, rs_dir = sys.argv[1], sys.argv[2]
    verbose = "-v" in sys.argv
    py = {c["label"]: c for c in json.load(open(os.path.join(py_dir, "py.json")))["cases"]}
    rs = {c["label"]: c for c in json.load(open(os.path.join(rs_dir, "rs.json")))["cases"]}
    ok_state = ok_img = 0
    exact = {"export": 0, "canvas": 0}
    total = len(py)
    for label, pc in py.items():
        rc = rs.get(label)
        if rc is None:
            print(f"{label}: missing in rs")
            continue
        bad = None
        for i, (a, b) in enumerate(zip(pc["states"], rc["states"])):
            d = diff(a, b)
            if d:
                op = pc["ops"][i]
                bad = f"step {i} {json.dumps(op)}: {d}"
                break
        if bad is None:
            d = diff(pc["final"], rc["final"])
            bad = f"final: {d}" if d else None
        if bad:
            print(f"STATE {label}: {bad}")
        else:
            ok_state += 1
        line = []
        img_ok = True
        for kind in ("export", "canvas"):
            err, mx, n, hard = img_diff(os.path.join(py_dir, f"py-{label}-{kind}.png"),
                                  os.path.join(rs_dir, f"rs-{label}-{kind}.png"))
            line.append(f"{kind} {err or ''}max {mx} aa {n} hard {hard}")
            area = Image.open(os.path.join(py_dir, f"py-{label}-{kind}.png")).size
            if err or hard > max(16, 0.0005 * area[0] * area[1]):
                img_ok = False
            exact[kind] += hard == 0
        if img_ok:
            ok_img += 1
        if verbose or not img_ok:
            print(f"IMG {label}: " + " | ".join(line))
    print(f"state {ok_state}/{total}, images {ok_img}/{total} "
          f"(no hard pixel: export {exact['export']}/{total}, canvas {exact['canvas']}/{total})")
    return 0 if ok_state == total and ok_img == total else 1


if __name__ == "__main__":
    sys.exit(main())
