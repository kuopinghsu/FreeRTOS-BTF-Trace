#!/usr/bin/env python3
"""Generate crates/btf-core/src/report/assets/* (the static parts of the
Statistics HTML report) from BTFViewer's html_report.py / stats_html.py. The
document shell itself comes from compare/assets (gen_compare_assets.py). Run
from BTFViewer-Rust/ after the Python report CSS, table-of-contents groups,
metric definitions or glossary change:

    python3 tools/gen_report_assets.py            # PY_ROOT=…/BTFViewer to override
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(ROOT, "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import html_report as H  # noqa: E402
from btf_viewer_pkg import stats_html as S  # noqa: E402

OUT = os.path.join(ROOT, "crates", "btf-core", "src", "report", "assets")
os.makedirs(OUT, exist_ok=True)

FILES = {
    # write_statistics_html_report: stats_extra_css
    "stats_extra.css": f"{H.REPORT_THEME_CSS}\n{S.STATS_HTML_EXTRA_CSS}\n{H.HTML_REPORT_TOC_CSS}".strip(),
    "metric_definitions.html": S.html_metric_definitions_card(),
    # report::html::glossary swaps the marker item for the cursor-range note.
    "glossary.html": S.html_glossary(range_note="<li>@@RANGE_NOTE@@</li>"),
    "toc_groups.json": json.dumps(S.STATS_TOC_GROUPS, ensure_ascii=False, indent=1) + "\n",
}
assert FILES["glossary.html"].count("<li>@@RANGE_NOTE@@</li>") == 1
assert FILES["glossary.html"].replace("<li>@@RANGE_NOTE@@</li>", "") == S.html_glossary()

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
