#!/usr/bin/env python3
"""Record what the Python app writes for the AI `export_report` /
`export_investigation` tools (see tools/ai_report_parity.sh).

    python3 tools/ai_report_dump.py --scratch DIR -o out.json

A corpus of cases (tools/ai_report_cases*.py) is run through the real Python
code and each case's inputs and output are written, so btf-ai-report-dump
can replay the inputs through `btf_core::ai::report`:

* "export" cases drive the real, offscreen `AiAssistantPanel`
  (`create_ai_assistant_panel`): its `_entries`, `_busy`,
  `_evidence_payload` and `_investigation_plan` are set and
  `_export_ai_report(name, args)` is called. `QFileDialog.getSaveFileName`
  is replaced by a function that records its arguments and returns the
  case's path; `datetime.datetime.now()` is pinned to the case's clock; the
  file the panel writes (always under DIR) is read back and removed.
* every other kind calls one pure function (`mermaid_to_svg`,
  `markdown_to_safe_html`, `_tool_cards_html`, `build_ai_report_html`, ...)
  with the case's arguments.

Mermaid as an image (`as_img=True`) is rasterised through Qt in the app;
here `_svg_to_png_bytes` is replaced by `lambda *a, **k: None`, which makes
Python take its own SVG data-URI branch (the one the Rust port writes).

No request is sent anywhere, `*_API_KEY` variables are dropped, and the
settings file is DIR/btf_viewer.rc (never the user's).
"""
import argparse
import contextlib
import copy
import datetime as _datetime
import html as _html
import json
import os
import platform
import sys

os.environ["QT_QPA_PLATFORM"] = "offscreen"
for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)
# Nothing is written beside the Python sources (no __pycache__).
sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))


def _arg_after(flag, default=None):
    return sys.argv[sys.argv.index(flag) + 1] if flag in sys.argv else default


SCRATCH = os.path.abspath(_arg_after("--scratch") or os.path.join(HERE, "..", "target", "ai-report-scratch"))
os.makedirs(SCRATCH, exist_ok=True)

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

# The settings file must never be the user's: point it at the scratch folder
# before anything can read or write it.
from btf_viewer_pkg import stats as _stats  # noqa: E402

_stats._RcSettings.RC_PATH = os.path.join(SCRATCH, "btf_viewer.rc")

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg import ai_mermaid as M  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402

import ai_report_cases  # noqa: E402


def jr(x):
    """JSON round trip: what both sides see."""
    return json.loads(json.dumps(x, default=str))


@contextlib.contextmanager
def font(name):
    """`ai_mermaid._svg_sans_family()` pinned to the case's family."""
    real = M._svg_sans_family
    M._svg_sans_family = lambda: name
    try:
        yield
    finally:
        M._svg_sans_family = real


@contextlib.contextmanager
def no_raster():
    real = M._svg_to_png_bytes
    M._svg_to_png_bytes = lambda *_a, **_k: None
    try:
        yield
    finally:
        M._svg_to_png_bytes = real


@contextlib.contextmanager
def clock(iso):
    """`datetime.datetime.now()` pinned (ai_assistant and ai_tools both go
    through the `datetime` module attribute)."""
    fixed = _datetime.datetime.fromisoformat(iso)

    class Pinned(_datetime.datetime):
        @classmethod
        def now(cls, tz=None):
            return fixed

    real = _datetime.datetime
    _datetime.datetime = Pinned
    try:
        yield fixed
    finally:
        _datetime.datetime = real


def as_set(x):
    return set(x) if x is not None else None


def entries_in(entries):
    """JSON entries as the panel holds them: a 2-item list is the
    `(role, text)` tuple `_append` stores when a turn has no extras."""
    return [tuple(e) if isinstance(e, list) else copy.deepcopy(e) for e in entries]


def panel_entry(e):
    """An "export" case's entry (`{"role", "text", "tools", "batch_id"}`) as
    the panel's `_append(role, text, **extra)` stores it."""
    if not e.get("tools") and not e.get("batch_id"):
        return (e["role"], e["text"])
    entry = {"role": e["role"], "text": e["text"]}
    if e.get("tools"):
        entry["tools"] = copy.deepcopy(e["tools"])
    if e.get("batch_id"):
        entry["batch_id"] = e["batch_id"]
    return entry


def html_events(text):
    """What `HTMLParser(convert_charrefs=True)` calls for one whole text."""
    from html.parser import HTMLParser
    events = []

    class Log(HTMLParser):
        def handle_starttag(self, tag, attrs):
            events.append(["S", tag, [[k, v] for k, v in attrs]])

        def handle_endtag(self, tag):
            events.append(["E", tag])

        def handle_data(self, data):
            events.append(["D", data])

    p = Log(convert_charrefs=True)
    try:
        p.feed(text)
        p.close()
    except ValueError:
        events.append(["RAISED"])
    return events


# ---------------------------------------------------------------------------
# One case
# ---------------------------------------------------------------------------

def run_pure(kind, a):
    if kind == "mermaid_svg":
        with font(a["font"]):
            return M.mermaid_to_svg(a["source"], interactive=a["interactive"], is_dark=a["is_dark"])
    if kind == "mermaid_block":
        with font(a["font"]), no_raster():
            return M.mermaid_block_html(a["source"], as_img=a["as_img"], zoomable=a["zoomable"], is_dark=a["is_dark"])
    if kind == "mermaid_links":
        return [list(p) for p in M.mermaid_link_targets(a["source"])]
    if kind == "wrap":
        return M.wrap_node_label(a["label"], a["max_chars"])
    if kind == "inline":
        return A._md_inline_to_html_escaped(a["text"])
    if kind == "sanitize_table":
        return A._sanitize_html_table_block(a["block"], is_dark=a["is_dark"])
    if kind == "unescape":
        try:
            return _html.unescape(a["text"])
        except ValueError:
            return {"raised": True}
    if kind == "htmlparse":
        return html_events(a["text"])
    if kind == "markdown":
        with font(a["font"]), no_raster():
            return A.markdown_to_safe_html(
                a["text"], as_img=a["as_img"], is_dark=a["is_dark"],
                open_folds=as_set(a["open_folds"]), closed_folds=as_set(a["closed_folds"]))
    if kind == "message_body":
        with font(a["font"]), no_raster():
            return A._ai_message_body_html(
                a["role"], a["text"], as_img=a["as_img"], is_dark=a["is_dark"],
                open_folds=as_set(a["open_folds"]), closed_folds=as_set(a["closed_folds"]))
    if kind == "tool_cards":
        return A._tool_cards_html(
            copy.deepcopy(a["tools"]), a["batch_id"], light=a["light"], page=a["light"], open_folds=as_set(a["open_folds"]))
    if kind == "conv_html":
        with font(a["font"]), no_raster():
            return A.format_ai_conversation_html_body(entries_in(a["entries"]), a["lang"])
    if kind == "conv_text":
        with clock(a["clock"]):
            return A.format_ai_conversation_text(entries_in(a["entries"]), a["lang"])
    if kind == "conv_markdown":
        with clock(a["clock"]):
            return A.format_ai_conversation_markdown(entries_in(a["entries"]), a["lang"])
    if kind == "conv_page":
        with font(a["font"]), no_raster(), clock(a["clock"]):
            return A.format_ai_conversation_html(entries_in(a["entries"]), a["lang"])
    if kind == "mermaid_hits":
        return [[h[k] for k in ("x", "y", "w", "h", "kind", "value")] for h in M.mermaid_hit_regions(a["source"])]
    if kind == "ask_label":
        return A.ask_ai_selection_menu_label(a["text"])
    if kind == "filter_entries":
        return jr(T.filter_entries_for_ai_report(entries_in(a["entries"])))
    if kind == "entry_parts":
        return [[A.ai_entry_role(e), A.ai_entry_text(e), A.ai_entry_tools(e)] for e in entries_in(a["entries"])]
    if kind == "jump_times":
        return [repr(x) for x in A.extract_jump_times(a["text"])]
    if kind == "report_csv":
        return T.build_ai_report_csv(
            meta=copy.deepcopy(a["meta"]), gui=copy.deepcopy(a["gui"]), findings=a["findings"],
            annotations=copy.deepcopy(a["annotations"]), conversation=a["conversation"])
    if kind == "report_html":
        with clock(a["clock"]):
            return T.build_ai_report_html(
                meta=copy.deepcopy(a["meta"]), gui=copy.deepcopy(a["gui"]), findings=a["findings"],
                annotations=copy.deepcopy(a["annotations"]), conversation_html=a["conversation_html"],
                evidence_payload=copy.deepcopy(a["evidence_payload"]),
                analysis_complete=a["analysis_complete"], report_mode=a["report_mode"])
    if kind == "package":
        plan = copy.deepcopy(a["plan"])
        package = I.build_investigation_package(
            trace_name=a["trace_name"], scope=a["scope"], finding=copy.deepcopy(a["finding"]), plan=plan,
            tools_run=list(a["tools_run"]), conclusion=a["conclusion"],
            evidence_times=[float(t) for t in a["evidence_times"]], timestamp=a["timestamp"])
        return {
            "json": json.dumps(package, ensure_ascii=True, indent=2),
            "plan_after": plan if plan != a["plan"] else None,
            "value_matches": True,
        }
    raise ValueError(kind)


def run_export(a):
    """`_export_ai_report(name, args)` on the real panel."""
    calls = []

    def fake_dialog(_parent, title, start, filters, *_rest, **_kw):
        calls.append([title, start, filters])
        return (a.get("path") or "", "")

    def gui_state():
        if a.get("gui_error") is not None:
            raise RuntimeError(a["gui_error"])
        return copy.deepcopy(a["gui"])

    def context():
        if a.get("context_error"):
            raise RuntimeError("no trace")
        return {"findings_text": a["findings_text"]}

    # "no_gui_callback" / "no_context_callback": a panel made without the
    # callback (the case's "gui" is then {} and its "findings_text" "").
    panel = A.create_ai_assistant_panel(
        None,
        get_context=None if a.get("no_context_callback") else context,
        get_settings=lambda: {"response_language": a["lang"]},
        on_gui_state=None if a.get("no_gui_callback") else gui_state,
    )
    statuses = []
    panel._set_status = lambda msg, **_k: statuses.append(msg)
    panel._entries = [panel_entry(e) for e in a["entries"]]
    panel._evidence_payload = copy.deepcopy(a["evidence_payload"])
    panel._investigation_plan = copy.deepcopy(a["plan"])
    if a.get("mkdir"):
        os.makedirs(a["mkdir"], exist_ok=True)
    path = a.get("path")
    assert not path or os.path.abspath(path).startswith(SCRATCH + os.sep), path
    real = A.QFileDialog.getSaveFileName
    A.QFileDialog.getSaveFileName = staticmethod(fake_dialog)
    panel._busy = bool(a["busy"])
    try:
        with clock(a["clock"]), font(a["font"]), no_raster():
            result = panel._export_ai_report(a["name"], copy.deepcopy(a["args"]))
    finally:
        panel._busy = False
        A.QFileDialog.getSaveFileName = real
    plan_after = panel._investigation_plan
    panel.deleteLater()
    if not calls:
        return {"result": result}
    written = None
    if result.get("ok"):
        with open(result["path"], encoding="utf-8", newline="") as fh:
            written = fh.read()
        os.remove(result["path"])
    return {
        "dialog": calls[0],
        "result": result,
        "status": statuses[-1] if statuses else None,
        "written": written,
        "plan_after": plan_after if plan_after != a["plan"] else None,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--scratch", default=SCRATCH)
    ap.add_argument("-o", "--out", required=True)
    ap.add_argument("--only", default="", help="comma-separated case kinds")
    a = ap.parse_args()
    only = {k for k in a.only.split(",") if k}

    from PySide6.QtWidgets import QApplication
    app = QApplication.instance() or QApplication([])
    sans = M._svg_sans_family()

    cases = []
    seen = set()
    env = {"scratch": SCRATCH, "sans": sans, "fold_id": A._ev_fold_id}
    for case in ai_report_cases.cases(env):
        if only and case["kind"] not in only:
            continue
        assert case["id"] not in seen, case["id"]
        seen.add(case["id"])
        case = {"id": case["id"], "kind": case["kind"], "in": jr(case["in"])}
        if case["kind"] == "export":
            case["out"] = jr(run_export(case["in"]))
        else:
            case["out"] = jr(run_pure(case["kind"], case["in"]))
        cases.append(case)
    app.processEvents()
    doc = {"python": platform.python_version(), "sans": sans, "cases": cases}
    with open(a.out, "w", encoding="utf-8") as fh:
        json.dump(doc, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
