#!/usr/bin/env python3
"""Dump the Python AI request contract for one trace (see tools/ai_parity.sh).

    python3 tools/ai_dump.py TRACE [--lo LO --hi HI] -o out.json

Builds the AI context the way MainWindow._ai_build_context does (headless
Statistics panel, like the CLI), then runs a scenario matrix through
_build_chat_messages / ai_viewer_tools_for_mode. The Rust side
(btf-ai-dump) reads the scenarios from this file and must produce the same
"messages" / "tools".
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_case as C  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _StatsPanel, _format_analysis_findings_text  # noqa: E402
from btf_viewer_pkg.timeline_util import _format_time  # noqa: E402


def build_context(trace, lo, hi):
    panel = _StatsPanel.__new__(_StatsPanel)
    panel._trace = trace
    panel._export_trace_path = ""
    panel._export_anonymize = False
    panel._export_scope_override = (lo, hi) if lo is not None else None
    panel._scope_to_cursors = False
    panel._cursor_times = []
    panel._cpu_budget_pct = 0.0
    panel._task_deadlines_ns = {}
    panel._ux_events_key = None
    panel._ux_events_cached = None
    panel._export_investigation = None
    findings, scope_title = panel.build_analysis_findings()
    text = _format_analysis_findings_text(findings, scope_title)
    ctx = {
        "findings_text": text,
        "findings": findings,
        "scope": scope_title or "full trace",
        "span": _format_time(trace.time_max - trace.time_min, trace.time_scale),
        "cores": len(trace.core_names or []),
        "cursors": [lo, hi] if lo is not None else [],
        "filters": [],
        "selection": None,
        "selected_finding": "",
        "time_scale": getattr(trace, "time_scale", "") or "",
    }
    return A.normalize_ai_context(ctx)


def history_fixture():
    """Eight prior user turns with assistant tool calls and long tool rows."""
    msgs = []
    for i in range(8):
        msgs.append({"role": "user", "content": f"Earlier question {i + 1} about CS[22]."})
        msgs.append({
            "role": "assistant", "content": "",
            "tool_calls": [{"id": f"call_{i}", "type": "function", "function": {
                "name": "query_raw_metric", "arguments": json.dumps({"task": "CS[22]", "metric": "execution"})}}],
        })
        rows = [{"time": 1000 * k + 0.5, "value": k, "title": f"Row {k}"} for k in range(30)]
        payload = {"ok": True, "message": f"rows {i}", "rows": rows,
                   "experiments": [{"n": k} for k in range(9)],
                   "findings": [{"title": "Migration thrash", "text": "no time"},
                                {"title": "Other", "text": "see jump:1200"}]}
        msgs.append({"role": "tool", "tool_call_id": f"call_{i}", "name": "query_raw_metric",
                     "content": json.dumps(payload)})
        msgs.append({"role": "assistant", "content": f"Answer {i + 1}."})
        if i == 3:
            msgs.append({"role": "user", "content": "REPLY LANGUAGE (mandatory): German. keep"})
            msgs.append({"role": "user", "content": "You hit the tool-call limit. answer"})
    return msgs


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    trace = parse_btf(args.trace)
    ctx = build_context(trace, args.lo, args.hi)

    scenarios = []
    tpl = {t[0]: t for t in A.AI_TEMPLATE_QUESTIONS}
    query = tpl["investigate"][2]
    for mode in C.AI_CONTEXT_MODES:
        for lang in A.AI_RESPONSE_LANGUAGES:
            scenarios.append({"id": f"{mode}/{lang}", "query": query, "mode": mode,
                              "language": lang, "history": [], "summary": ""})
    for tid, _label, prompt in A.AI_TEMPLATE_QUESTIONS:
        q = prompt
        if tid == "explain_region":
            q = A.append_explain_region_bounds(prompt, ctx.get("cursors"))
        scenarios.append({"id": f"template/{tid}", "query": q, "mode": "balanced",
                          "language": "English", "history": [], "summary": ""})
    hist = history_fixture()
    for mode in C.AI_CONTEXT_MODES:
        scenarios.append({"id": f"history/{mode}", "query": "  Why is CS[22] slow?  ",
                          "mode": mode, "language": "German", "history": hist, "summary": ""})
        scenarios.append({"id": f"history+summary/{mode}", "query": "Next?", "mode": mode,
                          "language": "English", "history": hist,
                          "summary": "Focus: Migration thrash\nVerdict: open\nfocus:  Other "})
    for sc in scenarios:
        sc["messages"] = A._build_chat_messages(
            sc["query"],
            findings_text=ctx.get("findings_text", ""),
            findings=ctx.get("findings"),
            metrics=ctx.get("metrics"),
            span=ctx.get("span", ""),
            cores=ctx.get("cores", ""),
            scope=ctx.get("scope", ""),
            cursors=ctx.get("cursors"),
            response_language=sc["language"],
            history=sc["history"],
            context_mode=sc["mode"],
            investigation_summary=sc["summary"],
            trace_time_unit=str(ctx.get("trace_time_unit") or ""),
        )

    tools = []
    for mode in C.AI_CONTEXT_MODES:
        for stage in ("", "idle", "triage", "scope", "investigate", "verify",
                      "experiment", "compare", "report", "bogus"):
            for tid in ("", "auto_investigate", "investigate", "findings"):
                st = I.elevate_guide_stage_for_template(stage, tid)
                tools.append({"mode": mode, "stage": stage, "template": tid,
                              "elevated": st, "max_rounds": T.max_tool_rounds(tid),
                              "tools": T.ai_viewer_tools_for_mode(mode, st)})

    out = {"trace": args.trace, "lo": args.lo, "hi": args.hi,
           "context": {k: v for k, v in ctx.items() if k != "findings"},
           "findings": ctx.get("findings"),
           "scenarios": scenarios, "tools": tools}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
