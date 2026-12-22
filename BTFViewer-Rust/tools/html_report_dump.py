#!/usr/bin/env python3
"""Write the Python Statistics HTML report of one trace for several cases
(see tools/html_report_parity.sh).

    python3 tools/html_report_dump.py TRACE -d OUTDIR [--cases full,scoped,…]

Builds the Statistics panel headless, exactly like ``cli.py report``, and
calls the real ``_StatsPanel.write_statistics_html_report``. Each case goes to
``OUTDIR/CASE.py.html``; ``OUTDIR/cases.json`` holds what the host passed to
it (scope, limits, notebook, …), from which ``btf-html-report --cases``
renders ``CASE.rs.html``. Only the clock is replaced, by a fixed time.

Cases:
  full      the whole trace
  scoped    cursor range 20 %..45 % of the span
  anon      task names redacted
  limits    CPU budget and per-task deadlines
  tags      a format, scale and name for every tag channel
  notebook  an Investigation Notebook with every bookmark and evidence kind
  combo     three cursors, redaction, limits, a filter label and a notebook
            written for another trace, all at once
"""
import argparse
import datetime
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import investigation_notebook as nb  # noqa: E402
from btf_viewer_pkg import stats as S  # noqa: E402
from btf_viewer_pkg.cli import _bootstrap_qt_app  # noqa: E402
from btf_viewer_pkg.html_report import APP_VERSION  # noqa: E402
from btf_viewer_pkg.parser import (  # noqa: E402
    _from_ns, _is_idle_task_name, _parse_btf, _parse_task_name, _tag_preferences, _task_display_name,
)
from btf_viewer_pkg.timeline_util import _get_fixed_font_family, _get_sans_font_family  # noqa: E402

NOW = datetime.datetime(2026, 1, 2, 3, 4, 5)
STAMP = NOW.strftime("%Y-%m-%d %H:%M:%S")
CASES = ("full", "scoped", "anon", "limits", "tags", "notebook", "combo")


class FixedDatetime:
    """Stands in for the ``datetime`` module inside stats.py."""

    class datetime(datetime.datetime):
        @classmethod
        def now(cls, tz=None):
            return NOW


class FilterLabel:
    """A visible QLabel, as far as the report looks at it."""

    def __init__(self, text):
        self._text = text

    def isVisible(self):
        return True

    def text(self):
        return self._text


def make_panel(trace, path, case):
    panel = S._StatsPanel.__new__(S._StatsPanel)
    panel._trace = trace
    trace.tag_representations = {ch: _tag_preferences(v) for ch, v in case["tags"].items()}
    panel._export_trace_path = path
    panel._export_anonymize = case["anonymize"]
    panel._export_scope_override = None
    panel._scope_to_cursors = bool(case["cursors"])
    panel._cursor_times = list(case["cursors"])
    panel._cpu_budget_pct = case["cpu_budget_pct"]
    panel._task_deadlines_ns = dict(case["task_deadlines_ns"])
    panel._ux_events_key = None
    panel._ux_events_cached = None
    panel._export_investigation = case["investigation"]
    if case["filter_label"]:
        panel._filter_label = FilterLabel(case["filter_label"])
    return panel


def busy_tasks(trace):
    """``[(mk, segments)]`` of the real tasks, most on-CPU time first."""
    out = []
    for mk, segs in trace.seg_map_by_merge_key.items():
        _, _, name = _parse_task_name(trace.task_repr.get(mk, mk))
        if segs and name != "TICK" and not _is_idle_task_name(name):
            out.append((mk, segs))
    out.sort(key=lambda kv: -sum(s.end - s.start for s in kv[1]))
    return out


def deadlines(trace):
    """Limits hit by some slices, keyed by merge key, task name and display name."""
    unit_ns = 1e9 / (_from_ns(10 ** 9, trace.time_scale) or 1)
    out = {"NoSuchTask": 1000}
    for i, (mk, segs) in enumerate(busy_tasks(trace)[:6]):
        raw = trace.task_repr.get(mk, mk)
        key = (_task_display_name(raw), _parse_task_name(raw)[2], mk)[i % 3]
        durs = sorted(s.end - s.start for s in segs)
        out[key] = int(durs[int(0.97 * (len(durs) - 1))] * unit_ns) + 1
    return out


def notebook(trace, path, findings, foreign=False):
    """A notebook with every bookmark type, evidence kind and reference kind."""
    span = trace.time_max - trace.time_min
    a, b = trace.time_min + span // 5, trace.time_min + span // 3
    tasks = [_task_display_name(trace.task_repr.get(mk, mk)) for mk, _ in busy_tasks(trace)[:3]] or ["T1"]
    core = (list(trace.core_names) or ["Core_0"])[0]
    rule = next((str(f.get("rule_id") or f.get("id") or "") for f in findings), "") or "exec_max"
    ident = nb.trace_identity(trace, os.path.basename(path))
    if foreign:
        ident = {**ident, "file": "other.btf", "hash": "0123456789abcdef", "event_count": 7}
    inv = nb.new_investigation(title="Why does <A> & \"B\" run late?", trace_identity=ident,
                               analysis_range={"start": a, "end": b} if foreign else None)
    ref = {
        "finding": {"kind": "finding", "rule_id": rule},
        "gone": {"kind": "finding", "rule_id": "no_such_rule"},
        "metric": {"kind": "metric", "metric": "Response P99 “tail”"},
        "entity": {"kind": "entity", "entity": tasks[0]},
        "missing": {"kind": "entity", "entity": "Ghost[999]"},
        "range": {"kind": "range", "range": {"start": a, "end": b}},
        "outside": {"kind": "range", "range": {"start": trace.time_max + 10, "end": trace.time_max + 20}},
        "time": {"kind": "evidence", "time": a, "label": "first late slice"},
        "bare": {"kind": "range", "label": "  whole <trace> "},
    }
    inv = nb.add_bookmark(inv, type="observation", title=f"{tasks[0]} runs late", note="  seen\ttwice \n",
                          refs=[ref["finding"], ref["range"]], bookmark_id="obs-1")
    inv = nb.add_bookmark(inv, type="hypothesis", title=f"{tasks[-1]} preempts <{tasks[0]}>",
                          note="Lock & priority", refs=[ref["entity"], ref["metric"], ref["bare"]], bookmark_id="hyp-1")
    inv = nb.add_bookmark(inv, type="hypothesis", title="Tick jitter", bookmark_id="hyp-2",
                          note=f"not {tasks[0].split('[')[0]}, nor x{tasks[-1].split('[')[0]}")
    kinds = [
        ("supporting", nb.EV_SOURCE_STATISTICS, "measured", "btfviewer", ["finding", "metric"], 12.5, "%"),
        ("supporting", nb.EV_SOURCE_TIMELINE, "derived", "user", ["range", "time"], 3, "ms"),
        ("contradicting", nb.EV_SOURCE_FINDINGS, "heuristic", "btfviewer", ["gone"], None, ""),
        ("supporting", nb.EV_SOURCE_COMPARE, "estimate", "user", ["outside", "bare"], "4.25", "us"),
        ("contradicting", nb.EV_SOURCE_AI, "measured", "ai", ["missing"], None, ""),
        ("observation", nb.EV_SOURCE_USER, "", "user", [], None, ""),
    ]
    ids = []
    for i, (role, source, kind, author, refs, value, unit) in enumerate(kinds):
        ids.append(f"ev-{i}")
        inv = nb.add_evidence(inv, title=f"Evidence {i} <{source}>", note="n' \"q\"\nline 2" if i % 2 else "",
                              role=role, source=source, kind=kind, author=author, refs=[ref[r] for r in refs],
                              task=tasks[i % len(tasks)], core=core, value=value, unit=unit,
                              scope={"start": a, "end": b} if i % 2 else None, hypothesis_id="hyp-1",
                              created_at="2026-01-01T00:00:00", bookmark_id=ids[-1])
    inv = nb.add_bookmark(inv, type="verification", title="Raise the priority & re-measure", bookmark_id="ver-1")
    inv = nb.add_bookmark(inv, type="conclusion", title=f"{tasks[0]} is blocked", note="ok",
                          refs=[ref["entity"], ref["range"]], bookmark_id="con-1")
    inv = nb.add_bookmark(inv, type="conclusion", title="Unsupported <claim>", bookmark_id="con-2")
    for x in ids[:3] + ["hyp-1"]:
        inv = nb.link_bookmarks(inv, x, "con-1")
    inv = nb.add_unresolved_question(inv, "Is the ISR <masked>?")
    return nb.set_conclusion(inv, f"  {tasks[0]} waits for the mutex; raise its priority & retest.  ")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("trace")
    ap.add_argument("-d", "--outdir", required=True)
    ap.add_argument("--cases", default=",".join(CASES))
    args = ap.parse_args()
    os.makedirs(args.outdir, exist_ok=True)

    # The viewer drops QT_QPA_PLATFORM=offscreen unless argv[1] is a headless
    # CLI subcommand, so start Qt under the name of the one this mirrors.
    argv, sys.argv = sys.argv, [sys.argv[0], "report"]
    app = _bootstrap_qt_app()
    sys.argv = argv
    if app.platformName() != "offscreen":
        sys.exit(f"Qt runs on {app.platformName()!r}, not offscreen")
    S.datetime = FixedDatetime
    trace = _parse_btf(args.trace)
    span = trace.time_max - trace.time_min
    at = lambda f: trace.time_min + int(span * f)  # noqa: E731
    base = {"cursors": [], "cpu_budget_pct": 0.0, "task_deadlines_ns": {}, "investigation": None,
            "anonymize": False, "filter_label": "", "tags": {}}
    findings, _ = make_panel(trace, args.trace, base).build_analysis_findings()
    limits = {"cpu_budget_pct": 7.25, "task_deadlines_ns": deadlines(trace)}
    formats, scales = ("float32", "int32", "uint32"), ("log2", "linear")
    tags = {ch: {"format": formats[i % 3], "scale": scales[i // 3 % 2], "includeZero": i % 2 == 1,
                 "alias": f"Motor <{i}> & \"speed\"" if i % 4 != 3 else ""}
            for i, ch in enumerate(trace.tag_channels)}
    changes = {
        "tags": {"tags": tags},
        "full": {},
        "scoped": {"cursors": [at(0.2), at(0.45)]},
        "anon": {"anonymize": True},
        "limits": limits,
        "notebook": {"investigation": notebook(trace, args.trace, findings)},
        "combo": {**limits, "cpu_budget_pct": 5.0, "cursors": [at(0.45), at(0.2), at(0.3)], "anonymize": True, "tags": tags,
                  "filter_label": " Filtered:  <3 tasks> on Core_0 ",
                  "investigation": notebook(trace, args.trace, findings, foreign=True)},
    }
    meta = {"trace": os.path.abspath(args.trace), "stamp": STAMP, "app_version": APP_VERSION,
            "sans": _get_sans_font_family(), "mono": _get_fixed_font_family(), "cases": {}}
    for name in [c for c in args.cases.split(",") if c]:
        case = {**base, **changes[name]}
        panel = make_panel(trace, args.trace, case)
        text = panel.write_statistics_html_report(None, return_html=True)
        with open(os.path.join(args.outdir, f"{name}.py.html"), "w", encoding="utf-8", newline="") as fh:
            fh.write(text)
        meta["cases"][name] = case
    with open(os.path.join(args.outdir, "cases.json"), "w", encoding="utf-8") as fh:
        json.dump(meta, fh, ensure_ascii=False)


if __name__ == "__main__":
    main()
