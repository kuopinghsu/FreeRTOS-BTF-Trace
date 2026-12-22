#!/usr/bin/env python3
"""Generate crates/btf-core/src/ai/report/assets/* (static text and Unicode
tables the AI report export embeds) from BTFViewer's Python sources and the
Python standard library. Run from BTFViewer-Rust/ after the Python report
CSS / export script changes, or with a newer Python (Unicode tables):

    python3 tools/gen_ai_report_assets.py          # PY_ROOT=…/BTFViewer to override
"""
import html.entities
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(ROOT, "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

# Only constants are read here; should anything touch the settings file, it
# must not be the user's.
import tempfile  # noqa: E402

from btf_viewer_pkg import stats as _stats  # noqa: E402

_stats._RcSettings.RC_PATH = os.path.join(tempfile.gettempdir(), "btf-ai-report-assets.rc")

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import html_report as H  # noqa: E402

OUT = os.path.join(ROOT, "crates", "btf-core", "src", "ai", "report", "assets")
os.makedirs(OUT, exist_ok=True)


def ranges(pred):
    """Inclusive code point ranges where `pred(chr(cp))` holds."""
    out = []
    start = None
    for cp in range(0x110000):
        if pred(chr(cp)):
            if start is None:
                start = cp
        elif start is not None:
            out.append([start, cp - 1])
            start = None
    if start is not None:
        out.append([start, 0x10FFFF])
    return out


UNICODE = {
    # The zero of every run of ten decimal digits (`str.isdecimal()`): the
    # value of a digit is its distance from the run's zero.
    "decimal_zeros": [cp for cp in range(0x110000) if chr(cp).isdecimal() and int(chr(cp)) == 0],
    # `str.isdigit()` but not `isdecimal()` (superscripts, circled digits):
    # `int()` raises on them.
    "digit_not_decimal": ranges(lambda c: c.isdigit() and not c.isdecimal()),
    # The regex class \w on str: str.isalnum() or "_" (for \b).
    "word": ranges(lambda c: c.isalnum() or c == "_"),
}

FILES = {
    "toc.css": H.HTML_REPORT_TOC_CSS,
    "evidence_panel_export_script.html": A.AI_EVIDENCE_PANEL_EXPORT_SCRIPT,
    "html5_entities.json": json.dumps(html.entities.html5, sort_keys=True, ensure_ascii=True, separators=(",", ":")),
    "unicode_tables.json": json.dumps(UNICODE, separators=(",", ":")),
}

changed = 0
for name, text in FILES.items():
    path = os.path.join(OUT, name)
    data = text.encode("utf-8")
    try:
        with open(path, "rb") as fh:
            if fh.read() == data:
                continue
    except OSError:
        pass
    with open(path, "wb") as fh:
        fh.write(data)
    changed += 1
    print(f"wrote {os.path.relpath(path, ROOT)}")
print(f"{changed} asset(s) updated")
