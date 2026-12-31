#!/usr/bin/env python3
"""Dump what the Python app answers for the AI query tools (see
tools/ai_query_tools_parity.sh).

    python3 tools/ai_query_tools_dump.py TRACE [--b TRACE_B] [--only GROUP,...] -o out.json

The tools run through the real `MainWindow._ai_execute_tools` (argument
validation, `_ai_dispatch_one`, result wrapping) on a stand-in window: a
headless Statistics panel for the Analysis Findings, a dict for the settings
file, plain lists for cursors, annotations and tabs. So what is compared is
what the model gets back from a tool call, host plumbing included.

The steps come from tools/ai_query_tool_cases/<group>.py, each a `steps(info)`
function returning a list of
    {"tool": name, "args": {...}}      one tool call
    {"host": {...}}                    change the window first (see Host.apply)
    {"state": null}                    record the stores as they are now
Steps of one group run in order on one window, so stores (`[ai]
experiment_outcomes`, `investigation_memory`, `baseline_profile`, the last
compare) carry over; every group starts from a fresh window.
btf-ai-query-tools-dump replays the same steps and must give the same results.
"""
import argparse
import importlib
import json
import os
import sys
import types

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))
sys.path.insert(0, HERE)

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_causal, ai_planner  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf, _task_display_name  # noqa: E402
from btf_viewer_pkg.stats import _StatsPanel, _format_analysis_findings_text  # noqa: E402

GROUPS = ["causal", "planner", "advice", "timeline", "compare"]
STORE_KEYS = ["experiment_outcomes", "investigation_memory", "baseline_profile"]


class _Scene:
    """`view._scene` as the AI code reads it."""
    _heatmap_filter_mks = None
    _heatmap_filter_label = ""
    _migrated_only_filter = False
    _locked_task = None

    def __init__(self):
        self.cursors = []

    def cursor_times(self):
        return list(self.cursors)

    def _core_filter_active(self):
        return False


class _Tab:
    def __init__(self, trace, path):
        self.trace, self.path = trace, path
        self.view = types.SimpleNamespace(_scene=_Scene())


class _Settings:
    def __init__(self):
        self.values = {}

    def get(self, section, key, default=""):
        return self.values.get((section, key), default)

    def set(self, section, key, value, flush=True):
        self.values[(section, key)] = str(value)


class Host:
    """Stands in for MainWindow: only what the AI tool code touches."""
    for _n in ("_ai_execute_tools", "_ai_dispatch_one", "_ai_compare_performance", "_ai_regression_explain",
               "_ai_analyze_traces", "_ai_load_baseline_profile", "_ai_save_baseline_profile",
               "_ai_current_task_metrics_snapshot", "_ai_update_baseline_from_trace", "_ai_resolve_tab_ref",
               "_ai_list_loaded_tabs", "_ai_trigger_compare", "_ai_build_compare_context", "_ai_build_context",
               "_remember_trace_compare", "_ai_current_hypotheses", "_ai_current_investigation"):
        locals()[_n] = getattr(MainWindow, _n)
    del _n

    def __init__(self, tabs):
        self._tabs = tabs
        self._trace = tabs[0].trace
        self._view = tabs[0].view
        self._settings = _Settings()
        self._annotations = []
        self._last_ai_compare = None
        self._ai_tool_undo = []
        self.effects = []
        panel = _StatsPanel.__new__(_StatsPanel)
        panel._trace = self._trace
        panel._export_trace_path = ""
        panel._export_anonymize = False
        panel._export_scope_override = None
        panel._scope_to_cursors = False
        panel._cursor_times = []
        panel._cpu_budget_pct = 0.0
        panel._task_deadlines_ns = {}
        panel._ux_events_key = None
        panel._ux_events_cached = None
        panel._export_investigation = None
        self._stats_panel = panel
        self._ai_panel = types.SimpleNamespace(_evidence_payload=None)
        # A fresh process: the module-level stores start empty.
        ai_planner.set_experiment_outcomes([])
        ai_causal.set_investigation_memory([])

    # -- what the tools call on the window besides the methods above
    def _ai_capture_gui_snapshot(self):
        return None

    def _push_undo_snapshot(self):
        pass

    def _ai_show_trace_compare(self, idx_a, idx_b):
        self.effects.append(["open_compare", idx_a, idx_b])

    def _jump_to_ns(self, ns):
        self.effects.append(["jump", int(ns)])

    def _add_annotation_with_note(self, ns, note, show_marks_panel=False, push_undo=False):
        self._annotations.append(types.SimpleNamespace(ns=int(ns), note=str(note)))

    # -- steps
    def apply(self, h):
        """{"cursors": [..]} tab A's cursors; {"cursors_b": [..]} tab B's;
        {"scope_to_cursors": bool} Statistics ▸ Limit to cursors;
        {"settings": {key: text}} `[ai]` keys ("" removes one);
        {"annotations": [[ns, note], ..]}; {"last_compare": null} forget it;
        {"restart": true} empty the in-memory stores, as a new process has;
        {"findings": [..]} hand-made Analysis Findings in place of the
        trace's (null: the trace's again) — the step then records the
        `findings_text` Python makes of them, for the Rust side to use."""
        if "findings" in h:
            if h["findings"] is None:
                self._stats_panel.__dict__.pop("build_analysis_findings", None)
            else:
                made = h["findings"]
                self._stats_panel.build_analysis_findings = lambda: (json.loads(json.dumps(made)), "")
                h["findings_text"] = _format_analysis_findings_text(made, "")
        if "cursors" in h:
            self._view._scene.cursors = [int(c) for c in h["cursors"]]
            self._stats_panel._cursor_times = list(self._view._scene.cursors)
        if "cursors_b" in h and len(self._tabs) > 1:
            self._tabs[1].view._scene.cursors = [int(c) for c in h["cursors_b"]]
        if "scope_to_cursors" in h:
            self._stats_panel._scope_to_cursors = bool(h["scope_to_cursors"])
        for k, v in (h.get("settings") or {}).items():
            if v == "":
                self._settings.values.pop(("ai", k), None)
            else:
                self._settings.values[("ai", k)] = str(v)
        if "annotations" in h:
            self._annotations = [types.SimpleNamespace(ns=int(ns), note=str(note)) for ns, note in h["annotations"]]
        if "last_compare" in h:
            self._last_ai_compare = h["last_compare"]
        if h.get("restart"):
            ai_planner.set_experiment_outcomes([])
            ai_causal.set_investigation_memory([])

    def run(self, name, args):
        self.effects = []
        res = self._ai_execute_tools([{"name": name, "arguments": args}])
        out = {"result": res[0] if res else None}
        if self.effects:
            out["effects"] = self.effects
        return out

    def state(self):
        return {
            "settings": {k: self._settings.values.get(("ai", k), "") for k in STORE_KEYS},
            "annotations": [[a.ns, a.note] for a in self._annotations],
        }


def trace_info(trace, trace_b, host):
    """What the case generators may use to build arguments."""
    findings, _scope = host._stats_panel.build_analysis_findings()
    mks = list(trace.tasks or [])
    disp = [_task_display_name(trace.task_repr.get(mk, mk)) for mk in mks]
    t0, t1 = int(trace.time_min), int(trace.time_max)
    return {
        "trace": trace, "trace_b": trace_b, "findings": findings, "tasks": disp, "task_mks": mks,
        "cores": list(trace.core_names or []), "t0": t0, "t1": t1, "span": t1 - t0,
        "has_b": trace_b is not None,
    }


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--b")
    ap.add_argument("--only", default="")
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    trace = parse_btf(args.trace)
    trace_b = parse_btf(args.b) if args.b else None
    only = [g for g in args.only.split(",") if g] or GROUPS
    groups = []
    for g in GROUPS:
        if g not in only:
            continue
        try:
            mod = importlib.import_module(f"ai_query_tool_cases.{g}")
        except ModuleNotFoundError as exc:
            if exc.name != f"ai_query_tool_cases.{g}":
                raise
            continue
        tabs = [_Tab(trace, args.trace)] + ([_Tab(trace_b, args.b)] if trace_b is not None else [])
        host = Host(tabs)
        steps = []
        for st in mod.steps(trace_info(trace, trace_b, host)):
            st = json.loads(json.dumps(st))
            if "host" in st:
                host.apply(st["host"])
            elif "state" in st:
                st["state"] = host.state()
            else:
                st.update(host.run(st["tool"], st["args"]))
            steps.append(st)
        groups.append({"name": g, "steps": steps, "state": host.state()})
    out = {"trace": args.trace, "trace_b": args.b, "groups": groups}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
