"""Compare two Statistics CSV reports section by section.

A section starts at a single-cell title row after a blank row. Prints one
line per section (OK / DIFF / MISSING) unless everything matches; with
VERBOSE=1 prints a unified diff for each failing section. SECTIONS env var
(regex) limits which section titles are checked.
"""
import difflib, os, re, sys


def sections(path):
    with open(path, encoding="utf-8-sig", newline="") as fh:
        text = fh.read()
    lines = text.split("\r\n")
    out, cur, title = {}, [], None
    order = []
    prev_blank = True
    for ln in lines:
        if prev_blank and ln and "," not in ln.replace('","', "") and not ln.startswith('"'):
            # new section title
            if title is not None:
                out[title] = cur
            title, cur = ln, []
            # disambiguate repeated titles
            base, k = title, 2
            while title in out:
                title = f"{base} #{k}"; k += 1
            order.append(title)
        elif title is None:
            title, cur = "(preamble)", []
            order.append(title)
        cur.append(ln)
        prev_blank = (ln == "")
    if title is not None:
        out[title] = cur
    return out, order


def main():
    py, rs, label = sys.argv[1], sys.argv[2], sys.argv[3]
    want = os.environ.get("SECTIONS")
    verbose = os.environ.get("VERBOSE")
    a, order = sections(py)
    b, _ = sections(rs)
    bad = []
    for t in order:
        if want and not re.search(want, t):
            continue
        if t not in b:
            bad.append((t, "MISSING", a[t], []))
        elif a[t] != b[t]:
            bad.append((t, "DIFF", a[t], b[t]))
    extra = [t for t in b if t not in a and (not want or re.search(want, t))]
    if not bad and not extra:
        print(f"OK   {label}")
        return 0
    print(f"FAIL {label}: {len(bad)} section(s) differ, {len(extra)} extra")
    for t, kind, x, y in bad:
        print(f"  {kind:7} {t}")
        if verbose and kind == "DIFF":
            for d in list(difflib.unified_diff(x, y, "python", "rust", lineterm="", n=1))[:40]:
                print("      " + d)
    for t in extra:
        print(f"  EXTRA   {t}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
