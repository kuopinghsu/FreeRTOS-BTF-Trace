#!/usr/bin/env python3
"""Generate crates/btf-core/src/compare/assets/* (the static HTML report
chrome the Trace Compare export embeds) from BTFViewer's html_report.py /
parser.py. Run from BTFViewer-Rust/ after the Python report CSS/JS or the
app version changes:

    python3 tools/gen_compare_assets.py            # PY_ROOT=…/BTFViewer to override
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(ROOT, "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import html_report as H  # noqa: E402
from btf_viewer_pkg import parser as P  # noqa: E402

OUT = os.path.join(ROOT, "crates", "btf-core", "src", "compare", "assets")
os.makedirs(OUT, exist_ok=True)

FILES = {
    "report.css": H._BTF_HTML_REPORT_CSS,
    "compare_extra.css": P._COMPARE_HTML_EXTRA_CSS,
    "toc_script.html": H.HTML_REPORT_TOC_SCRIPT,
    "interactive_script.html": H.HTML_REPORT_INTERACTIVE_SCRIPT,
    "theme_toggle.js": H._BTF_THEME_TOGGLE_JS,
    "app_icon_48.svg": H.app_icon_svg_markup(48),
    "product_name.txt": H.PRODUCT_NAME,
    "product_tagline.txt": H.PRODUCT_TAGLINE,
    "app_version.txt": H.APP_VERSION,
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
