#!/usr/bin/env python3
"""Dump Python results of the findings-based AI tools (see
tools/ai_investigation_parity.sh).

    python3 tools/ai_investigation_dump.py TRACE [--lo LO --hi HI] -o out.json
    python3 tools/ai_investigation_dump.py --synthetic -o out.json

Trace mode builds the Analysis Findings the way MainWindow._ai_dispatch_one
does (headless Statistics panel -> build_analysis_findings()), synthetic mode
uses hand-made finding lists for edge branches. Each group then runs a case
matrix through the ai_tools.py wrappers investigate_finding,
detect_anomalies_finding, suggest_scope_tool, challenge_conclusion_tool and
summarize_investigation_context_tool. btf-ai-investigation-dump reads the
cases from this file and must produce the same "result" for each.
"""
import argparse
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402


def trace_findings(path, lo, hi):
    from btf_viewer_pkg.parser import _parse_btf as parse_btf
    from btf_viewer_pkg.stats import _StatsPanel

    trace = parse_btf(path)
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
    findings, _scope = panel.build_analysis_findings()
    return trace, findings


def synthetic_groups():
    no_times = [
        {"severity": "warning", "title": "Blocking latency on CS[22]",
         "text": "CS[22] blocked 5 ms waiting on mutex 0x2000", "evidence": [{"label": "block: wait"}]},
        {"severity": "info", "title": "Load balance", "text": "Load Balance Score 71 (imbalance)"},
        {"severity": "info", "title": "Quiet", "text": "nothing special", "evidence": []},
    ]
    jumps = [
        {"severity": "error", "title": "WCET spike High[268]",
         "text": "Max slice at jump:1205000 and JUMP:1300000.5", "evidence": []},
        {"severity": "warning", "title": "Migration thrash", "id": "thrashing",
         "text": "Task Low[266] migrates; see jump:42.0"},
        {"title": "Tick health", "text": "missed ticks Jump:7.25", "task": "TICK"},
        {"severity": "warning", "title": "Deadline budget", "text": "deadline miss jump:12abc",
         "evidence": [{"label": "late", "time": None}]},
    ]
    odd = [
        None,
        {"severity": "ERROR", "title": "Priority inversion L/M/H", "id": "Bad ID",
         "text": "inherit episode on Mid[3] (Core[1] x)",
         "evidence": [{"label": "preempt: Mid[3]", "time": "123"}, {"kind": "block", "time": True},
                      {"label": "", "kind": "", "time": 77.5}, "not-a-dict", {"label": "x", "time": "abc"}]},
        {"severity": "warning", "title": "Priority inversion L/M/H", "id": "9abc", "time": "1e3",
         "text": "dispatch latency Tâche[3] σ",
         "evidence": [{"label": "sync: give", "time": 1e17}, {"label": "sync: take", "time": 2.5}]},
        {"severity": "info", "title": 5, "id": "x" * 60, "text": "Core[1]x load"},
        {"severity": None, "title": "", "id": "thrashing", "text": "Core[0] load only", "ns": "12"},
        {"severity": "critical", "title": 'Blocking "quoted" [x] {y} (z) | pipe\nnew  line',
         "text": "Task A [3] waits on lock; preempt by ISR", "t": "abc", "evidence": [
             {"label": "chain [a]|(b)", "time": 10}, {"label": "chain [a]|(b) jump:10", "time": 10.0}]},
        {"severity": "warning", "title": "CPU execution", "text": "", "task": "Worker[9]",
         "evidence": [{"label": "exec: max", "time": 5}]},
        {"title": "   ", "text": "cpu runtime queue", "start": None, "when": [1]},
    ]
    many = []
    kinds = ["exec", "block", "preempt", "sync", "mig"]
    for i in range(12):
        ev = [{"label": f"{kinds[k % 5]}: item {k}", "time": 1000 * i + 10 * k + (0.5 if k % 3 == 0 else 0)}
              for k in range(15)]
        many.append({
            "severity": ("error", "warning", "info")[i % 3],
            "title": ("WCET spike Task%d[%d]" % (i, i)) if i % 2 else ("Migration thrash Hop%d[%d]" % (i, i)),
            "text": "blocking latency inversion deadline tick load spike migration Task%d[%d]" % (i, i),
            "id": ("wcet_anomaly", "blocking", "hot_pairs", "", "custom_one")[i % 5],
            "task": "" if i % 4 else "Task%d[%d]" % (i, i),
            "evidence": ev,
        })
    ids = [
        {"title": "Foo"}, {"id": "foo", "title": "Bar"}, {"title": "123 abc"}, {"title": "!!!"},
        {"title": "A very long title that exceeds forty characters_ for sure yes"},
        {"title": "A very long title that exceeds forty characters_ for sure yes"},
        {"id": " padded_id ", "title": "x"}, {"id": 7, "title": "numeric id"},
        {"title": "jump:007 leading zeros", "evidence": [{"label": ": empty kind", "time": 3}]},
        {"title": "İstanbul ΣΑΣ", "text": "migration ΣΑΣ"},
    ]
    return [
        {"name": "empty", "findings": []},
        {"name": "ids", "findings": ids},
        {"name": "no-times", "findings": no_times},
        {"name": "jump-text", "findings": jumps},
        {"name": "odd", "findings": odd},
        {"name": "many", "findings": many},
    ]


def tasks_in(findings):
    out = []
    for f in findings:
        if not isinstance(f, dict):
            continue
        cands = [str(f.get("task") or "")]
        cands += re.findall(r"[A-Za-z_][\w]*\[[0-9]+\]", f"{f.get('title') or ''} {f.get('text') or ''}")
        for t in cands:
            if t and t not in out:
                out.append(t)
    return out[:3]


def make_cases(findings, cursor_pairs):
    cases = []
    enriched = I.enrich_findings_with_ids(findings) if findings else []
    ids = [f["id"] for f in enriched]
    fids = [""] + ids + ["unknown_id", "1", "2", "0", "99", " 3 ", "WCET", "migr", "  ", "LOAD"]
    for f in enriched[:3]:
        words = str(f.get("title") or "").split()
        if words:
            fids.append(words[-1].upper())
    for fid in fids:
        for depth in (1, 2, 3, 4, 5):
            cases.append({"tool": "investigate", "args": {"finding_id": fid, "depth": depth}})
    for fid in ([""] + ids[:1]):
        for depth in (0, -3, 6, 9):
            cases.append({"tool": "investigate", "args": {"finding_id": fid, "depth": depth}})
    for limit in (1, 3, 10, 40, 0, -2, 100):
        cases.append({"tool": "detect_anomalies", "args": {"limit": limit}})
    tasks = tasks_in(findings)
    questions = ["", "Why is the system slow?", "zz", "Explain migration thrash",
                 "blocking latency on mutex", "  WCET spike  ", "a b c d", "load\tbalance\u3000issue",
                 "x" * 50 + " " + "y" * 100]
    for t in tasks:
        questions += [f"Why is {t} late?", f"check {t.lower()}"]
    for q in questions:
        for lo, hi in cursor_pairs:
            cases.append({"tool": "suggest_scope", "args": {"question": q, "cursor_lo": lo, "cursor_hi": hi}})
    conclusions = ["", "Mutex contention on CS[22]", "Lock wait dominates", "preemption by ISR",
                   "Interrupt storm", "migration thrash due to affinity", "WCET execution spike",
                   "CPU runtime", "tick queue backlog", "ready queue", "nothing matches here", "  ",
                   "BLOCKING", "Bounce between cores"]
    for f in enriched[:3]:
        conclusions.append(str(f.get("title") or ""))
    for c in conclusions:
        cases.append({"tool": "challenge_conclusion", "args": {"conclusion": c}})
    for tools_run in ([], ["investigate"], ["investigate", "detect_anomalies", "correlate_events"],
                      ["t%d" % i for i in range(12)]):
        for conc in ("", "Root cause: mutex contention"):
            cases.append({"tool": "summarize_investigation_context",
                          "args": {"tools_run": tools_run, "conclusion": conc}})
    for c in cases:
        c["result"] = run_case(findings, c["tool"], c["args"])
    return cases


def run_case(findings, tool, a):
    if tool == "investigate":
        return T.investigate_finding(findings, a["finding_id"], depth=a["depth"])
    if tool == "detect_anomalies":
        return T.detect_anomalies_finding(findings, limit=a["limit"])
    if tool == "suggest_scope":
        return T.suggest_scope_tool(a["question"], findings, cursor_lo=a["cursor_lo"], cursor_hi=a["cursor_hi"])
    if tool == "challenge_conclusion":
        return T.challenge_conclusion_tool(a["conclusion"], findings=findings)
    if tool == "summarize_investigation_context":
        return T.summarize_investigation_context_tool(
            findings, tools_run=a["tools_run"], conclusion=a["conclusion"])
    raise ValueError(tool)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace", nargs="?")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    ap.add_argument("--synthetic", action="store_true")
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    groups = []
    if args.synthetic:
        pairs = [(None, None), (1000, 5000), (5000, 1000), (7, 7), (1000, None)]
        for g in synthetic_groups():
            groups.append({"name": g["name"], "source": "synthetic", "findings": g["findings"],
                           "cases": make_cases(g["findings"], pairs)})
    else:
        trace, findings = trace_findings(args.trace, args.lo, args.hi)
        t0, t1 = int(trace.time_min), int(trace.time_max)
        mid = (t0 + t1) // 2
        pairs = [(None, None), (t0, mid), (t1, mid), (mid, mid), (None, t1)]
        if args.lo is not None:
            pairs.append((args.lo, args.hi))
        groups.append({"name": "trace", "source": "trace", "findings": findings,
                       "cases": make_cases(findings, pairs)})
    out = {"trace": args.trace, "lo": args.lo, "hi": args.hi, "groups": groups}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
