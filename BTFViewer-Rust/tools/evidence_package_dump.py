#!/usr/bin/env python3
"""Record the Python AI evidence package layer (see tools/evidence_package_parity.sh).

    python3 tools/evidence_package_dump.py --synthetic DIR -o out.json
    python3 tools/evidence_package_dump.py --trace TRACE -o out.json

Runs the real ``trace_health.py`` / ``investigation_findings.py`` /
``ai_evidence_package.py`` and writes every case's inputs next to Python's
outputs; ``btf-evidence-package-dump`` replays the inputs and must produce
the same strings.

* ``--synthetic DIR``: small BTF files written to DIR that trip every
  structural health check, a raw-finding corpus through normalise / dedupe /
  rank / export, measured-value texts, and packages built from hand-made
  inputs (statistics, event context, redaction, odd investigations).
* ``--trace``: trace health (full trace, a 20 %..45 % range, and with a
  ``format_ns``), the summary snapshot, the real Analysis Findings through
  the pipeline, and the Notebook's ``_notebook_evidence_package`` path for a
  few cursor / Statistics-scope / redaction / investigation combinations.

Outputs are ``json.dumps(x, ensure_ascii=False, sort_keys=True)`` so int vs
float and key sets are compared exactly.
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))
sys.path.insert(0, HERE)

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_evidence_package as P  # noqa: E402
from btf_viewer_pkg import investigation_findings as F  # noqa: E402
from btf_viewer_pkg import trace_health as H  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402
from btf_viewer_pkg.parser import _task_display_name, _trace_summary_snapshot, trace_task_names  # noqa: E402
from btf_viewer_pkg.trace_quality import collect_trace_quality_warnings  # noqa: E402
from ai_dump import build_context  # noqa: E402


def J(x):
    return json.dumps(x, ensure_ascii=False, sort_keys=True)


def fmt_ns(v):
    """The ``format_ns`` both sides use for the formatted health variant."""
    return f"<{int(v)}ns>"


def health_outputs(trace, lo, hi, formatted):
    res = H.build_trace_health_result(trace, lo, hi, format_ns=fmt_ns if formatted else None)
    return {
        "result": J(res),
        "summary": H.trace_health_summary(res),
        "lines": J(H.metric_availability_lines(res)),
        "quality": J(collect_trace_quality_warnings(trace)),
    }


def findings_outputs(raw, total_span_ns, dedupe):
    built = F.build_investigation_findings(raw, total_span_ns=total_span_ns, dedupe=dedupe)
    return {
        "normalized": J([F.normalize_investigation_finding(f, total_span_ns=total_span_ns)
                         for f in raw if isinstance(f, dict)]),
        "built": J(built),
        "export": J([F.investigation_finding_export(x) for x in built]),
    }


def package_outputs(pkg):
    return {
        "package": J(pkg),
        "file": json.dumps(pkg, ensure_ascii=False, indent=2, sort_keys=True),
        "tokens": P.estimate_tokens(pkg),
        "size": J(P.evidence_package_size(pkg)),
        "preview": P.format_evidence_package_preview(pkg),
    }


SAMPLE_INVESTIGATION = {
    "schema": "btf-viewer-investigation/1",
    "title": "Why does Core 1 stall?",
    "conclusion": "Lock contention on the shared mutex  ",
    "unresolved_questions": ["Is the TICK gap real?", 42, {"q": "nested"}],
    "bookmarks": [
        {"id": "b1", "type": "observation", "title": "Long gap", "note": "see C1",
         "refs": [{"kind": "range", "range": {"start": 10, "end": 20}}, "junk", {"kind": "finding", "rule_id": "thrashing"}]},
        {"id": "", "type": "", "title": "Untitled", "note": None, "refs": None},
        "not-a-bookmark",
        {"id": "b3", "type": "hypothesis", "title": "Mutex hold", "note": "", "refs": []},
    ],
}


# ---------------------------------------------------------------------------
# Synthetic traces (each trips some structural checks)
# ---------------------------------------------------------------------------
HDR = "#version 2.2.0\n#creator synth\n#timeScale us\n"


def _t(lines):
    return "\n".join(lines) + "\n"


SYNTH_TRACES = {
    # Two tasks on Core_0 at once; odd core ids; a long idle stretch.
    "overlap": HDR + _t([
        "100,Core_0,0,T,A[1],0,preempt,create pri:2",
        "100,Core_0,0,T,B[2],0,preempt,create pri:3",
        "110,Core_0,0,T,A[1],0,resume,",
        "150,Core_0,0,T,B[2],0,resume,",
        "300,Core_0,0,T,A[1],0,preempt,",
        "400,Core_0,0,T,B[2],0,preempt,",
        "120,Core_1,0,T,C[3],0,resume,",
        "200,Core_1,0,T,C[3],0,preempt,",
        "5000,Core_1,0,T,C[3],0,resume,",
        "5100,Core_1,0,T,C[3],0,preempt,",
        "5200,Core_45,0,T,D[4],0,resume,",
        "5300,Core_45,0,T,D[4],0,preempt,",
        "5400,GPU0,0,T,E[5],0,resume,",
        "5500,GPU0,0,T,E[5],0,preempt,",
    ]),
    # Header flags: unknown version, odd unit, quality flags, comment.
    "header": ("#version 9.9.9\n#creator synth\n#timeScale cycles\n"
               "#comment ring buffer overflow at 12s\n#traceQuality truncated capture\n"
               "#ringOverflow 1\n#taskTableOverflow yes\n#truncated true\n") + _t([
        "10,Core_0,0,T,A[1],0,resume,",
        "20,Core_0,0,T,A[1],0,preempt,",
        "15,Core_0,0,STI,TICK,0,trigger,0",
    ]),
    # Unparseable timestamps, unmatched intervals, unpaired sync, placeholders.
    "broken": HDR + _t([
        "abc,Core_0,0,T,A[1],0,resume,",
        "1x2,Core_0,0,T,A[1],0,preempt,",
        "10,Core_0,0,T,A[1],0,resume,",
        "20,Core_0,0,STI,interval_start,0,trigger,0 tid:1",
        "25,Core_0,0,STI,interval_stop,0,trigger,7 tid:1",
        "30,Core_0,0,STI,mutex,0,trigger,create 0x1000",
        "31,Core_0,0,STI,mutex,0,trigger,give 0x2000",
        "32,Core_0,0,STI,mutex,0,trigger,take 0x1000",
        "40,Core_0,0,T,A[1],0,preempt,",
        "41,Core_1,0,T,[0x80],0,resume,",
        "45,Core_1,0,T,[0x80],0,preempt,",
        "50,Core_1,0,T,B[2],0,resume,",
        "60,Core_1,0,T,B[2],0,preempt,",
    ]),
    # Lifecycle / affinity / interrupt-latency notes, priority, TICKs.
    "lifecycle": HDR + _t([
        "5,Core_0,0,T,A[1],0,preempt,create pri:2",
        "10,Core_0,0,T,A[1],0,resume,",
        "11,Core_0,0,STI,task,0,trigger,suspend A[1]",
        "12,Core_0,0,STI,task,0,trigger,resume   /bogus",
        "13,Core_0,0,STI,task,0,trigger,RESUME A[1]",
        "14,Core_0,0,STI,task,0,trigger,affinity_set A[1] 0x3",
        "15,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:59 hz:20000000",
        "16,Core_0,0,STI,interrupt_latency,0,trigger,irq:x ticks:? hz:0",
        "17,Core_0,0,STI,TICK,0,trigger,0",
        "18,Core_0,0,T,A[1],0,preempt,",
        "19,Core_0,0,T,A[1],0,set_priority,pri:5",
        "20,Core_1,0,T,B[2],0,resume,",
        "30,Core_1,0,T,B[2],0,preempt,",
        "40,Core_0,0,STI,TICK,0,trigger,1",
    ]),
    # Only suspend (no resume), single core, no TICK.
    "single": HDR + _t([
        "10,Core_0,0,T,A[1],0,resume,",
        "11,Core_0,0,STI,task,0,trigger,suspend A[1]",
        "20,Core_0,0,T,A[1],0,preempt,",
        "30,Core_0,0,T,B[2],0,resume,",
        "40,Core_0,0,T,B[2],0,preempt,",
    ]),
    # Headers only.
    "empty": HDR,
}

SYNTH_SCOPES = {
    "overlap": [None, (100, 350), (1000, 4000)],
    "header": [None],
    "broken": [None, (0, 35)],
    "lifecycle": [None, (12, 16)],
    "single": [None],
    "empty": [None],
}


# ---------------------------------------------------------------------------
# Raw-finding corpus (normalise / dedupe / rank / export branches)
# ---------------------------------------------------------------------------
RAW_FINDINGS = [
    {"id": "thrashing", "rule_id": "thrashing", "severity": "warning", "title": "Migration thrash",
     "text": "Task A migrates 40 times; Migr 40, Dwell 12us", "task": "A",
     "evidence": [{"label": "burst", "time": 120}, {"label": "peak", "time": 900}],
     "measured_values": [{"name": "rate", "value": 4.5, "unit": "us", "threshold": 3}],
     "confidence": "Medium — heuristic"},
    {"id": "thrashing-2", "severity": "warning", "title": "Migration thrash", "text": "Task A again",
     "task": "A", "evidence": [{"label": "burst", "time": 120}, {"label": "tail", "start": 950.7}]},
    {"id": "thrashing-3", "severity": "error", "title": "Migration thrash on B", "text": "x", "task": "B",
     "affected_range": {"start": "5", "end": 9.9}},
    {"id": "load_imbalance", "severity": "warning", "title": "Load imbalance across Core_0 and core 3",
     "text": "Gini G 0.41, CV 22.5%", "evidence": "C1 sees 80%",
     "measured_values": [{"name": "ratio", "value": "7.5"}, {"name": "x"}]},
    {"id": "load_imbalance-2", "severity": "warning", "title": "Load imbalance",
     "text": "Core_0 hot; Core 2 cold", "evidence": [{"text": "only text"}, {}, None, 0, "loose", 7]},
    {"id": "wcet_anomaly", "rule_id": "", "severity": "warning", "title": "WCET spike",
     "text": "Max 950us vs Avg 120us; p95=300 µs, p99: 410μs, n 42 samples, Max 950us",
     "evidence": [{"label": "", "time": "1234"}, {"label": "bad", "time": "n/a"}, {"label": "f", "ns": True}]},
    {"id": "deadlines", "severity": "", "title": "Deadline miss", "text": "", "task": "  T1  ",
     "entities": ["  ", "T1", "T2", "T1", 3],
     "measured_values": [{"name": "over", "value": 25, "sample_count": "12", "threshold": None},
                         {"name": "slice", "value": 30, "unit": "μs", "sample_count": "x", "threshold": 0}]},
    {"id": "deadlines-2", "severity": "error", "title": "Deadline miss T2", "text": "T2 late", "entities": ["T2"],
     "measured_values": [{"name": "slice", "value": 30, "threshold": 10}], "status": " Reviewed "},
    {"id": "custom_rule-7", "severity": "INFO", "title": "Something odd with dispatch latency",
     "text": "Rate=12.5% Score: 80", "category": "", "observation_kind": "custom", "status": "bogus",
     "limitations": ["  ", "kept"], "evidence_strength": "Configured"},
    {"id": "", "rule_id": "", "fid": "tick_health", "severity": "warning", "title": "TICK jitter",
     "text": "TICK CV 4.2%; missed 3", "limitations": [], "confidence": "low"},
    {"id": "irq_latency", "severity": "warning", "title": "IRQ deadline-to-handler jitter",
     "text": "p99 120 ns over budget", "observation": "  IRQ tail long  ",
     "measured_values": [{"name": "p99", "value": 120, "unit": "ns", "threshold": 100}]},
    {"id": "blocking", "severity": "info", "title": "Blocked on mutex wait", "text": "Off-CPU gap Max 40ms",
     "confidence": "estimate only", "merged_count": 3},
    {"id": "blocking-2", "severity": "info", "title": "Blocked again", "text": "mutex", "merged_count": "2",
     "affected_range": {"start": 0, "end": 10}},
    {"id": "period_instability", "severity": "warning", "title": "Period jitter", "text": "CV=1e3 jitter",
     "affected_range": {"start": 100, "end": 4000}, "evidence": [{"label": "a", "stop": 200}]},
    {"id": "none", "severity": "ask", "title": "", "text": "", "observation": ""},
    {"title": "No id at all", "text": "budget exceeded by budget"},
    "not-a-dict",
    {"id": "exec_max", "severity": "info", "title": "Execution max", "text": "cpu heavy; Max 10us Max 10us Max 11us",
     "measured_values": [{"name": "Max", "value": 10, "unit": "us"}]},
    {"id": "hot_pairs", "severity": "warning", "title": "Core pair bounce", "text": "Core_1→Core_2 40%",
     "measured_values": [{"name": "excess", "value": None}, {"name": "share", "value": 40, "threshold": "0"},
                         {"name": "share2", "value": 40, "threshold": False}]},
]

MEASURE_TEXTS = [
    "Max 10us, Min 2 µs, Avg 4.5μs, n 42",
    "rate=12.5% score: 80 G 0.41 CV 4.2% p95=300ms p99: 410s Gap 7",
    "x=1 x=1.0 X=1 y=-3.25ns z=007 w=-0",
    "a=1 b=2 c=3 d=4 e=5 f=6 g=7 h=8 i=9",
    "σ=2.5 µs=3 Ping 4 Dwell 5us Migr 6 Count 7 missed 8 Rate 9 Score 10",
    "no numbers here",
    "Maximum 5 Mean 7 Median 9.5 longname_that_is_way_too_long_for_the_pattern=1",
    "evidence: jump:120 jump:900 Core_1 Core 2",
]


def synthetic_package_inputs():
    """build_evidence_package keyword sets (all plain JSON)."""
    stats = [
        {"name": "Execution time max", "value": 950.5, "unit": "µs", "sample_count": 42, "entity": "A"},
        {"name": "Off-CPU gap p95", "value": 12, "unit": "", "sample_count": None, "entity": ""},
        {"name": "Mutex hold", "value": "n/a", "unit": None, "entity": "B"},
        "junk",
        {"name": "Queue residence", "value": None, "sample_count": 0, "entity": "A"},
    ]
    evc = [
        {"time": 100, "kind": "resume", "detail": "", "task": "A", "core": "Core_0"},
        {"time": 150.5, "kind": "", "detail": "B preempts", "core": None},
        {"time": None},
        5,
    ]
    health = {"status": "caution", "issueCount": "3", "metricLimitations": ["Core Utilization"],
              "metricAvailability": [{"metric": "Interrupt Latency", "state": "limited", "reason": "x"},
                                     {"metric": "Core Migrations", "state": "available", "reason": ""},
                                     "bad", {"metric": "Suspended time", "state": "unavailable"}]}
    fnd = [
        {"rule_id": "thrashing", "severity": "warning", "observation": "Migr 40",
         "entities": ["A", "B", "", None], "measured_values": [{"name": "Migr", "value": 40, "unit": ""}],
         "comparison_basis": "vs heuristic", "limitations": ["heuristic"]},
        "skipped-but-counted",
        {"id": "plain", "title": "Fallback title", "text": "t", "entities": ["B", "C"]},
        {},
    ]
    base = dict(question="  Why is Core_1 hot?  ", scope=" C1–C2 ", analysis_range={"start": 10, "end": 900},
                trace_name="demo.btf", trace_summary={"span_ns": 1000, "tasks": 3, "load_balance_score": None,
                                                      "tick_health": "ok", "time_scale": "us", "extra": 1},
                health=health, findings=fnd, investigation=SAMPLE_INVESTIGATION,
                entities=["A", "B", "C", "D"], cores=["Core_0", "Core_1"],
                statistics=stats, event_context=evc)
    out = []
    out.append(("pkg-full", dict(base, redact_names=False)))
    out.append(("pkg-redact", dict(base, redact_names=True)))
    out.append(("pkg-redact-texts", dict(
        question="Why is Runner late?", scope="Runner[1]", entities=["CS[13]", "IDLE"], redact_names=True,
        task_names=["CS[13]", "Runner[1]", "Net[2]", "Net[3]", "Logger", "blocking[4]", "IDLE"],
        findings=[{"observation": "Slow: Runner[1], Net, Other[9] and Logger, IDLE short", "entities": ["Runner[1]"],
                   "measured_values": [{"name": "Max of CS[13]", "value": 3}], "comparison_basis": "against CS[13]",
                   "limitations": ["no exit of Logger", 5]}],
        investigation={"bookmarks": [{"id": "runner-1", "title": "Runner[1] is late", "note": "Net blocking CS, Runners",
                                      "refs": [{"kind": "entity", "entity": "CS", "label": "由Net引起", "metric": "Runner"}]}],
                       "conclusion": "Logger. Runner?", "unresolved_questions": ["Net[3]?", 4]})))
    out.append(("pkg-minimal", dict(question="")))
    out.append(("pkg-redact-empty", dict(question="q", redact_names=True, entities=["", ""])))
    out.append(("pkg-health-snake", dict(question="q", health={"status": "pass", "issue_count": 0,
                                                                "metric_limitations": [], "metric_availability": []},
                                         investigation={"bookmarks": None, "conclusion": None})))
    out.append(("pkg-health-none-count", dict(question="q", health={"status": None, "issue_count": None},
                                              investigation="not-a-dict")))
    return out


def package_kwargs_for_json(kw):
    """The Rust side takes analysis_range as [lo, hi]."""
    d = dict(kw)
    rng = d.get("analysis_range")
    d["analysis_range"] = [rng["start"], rng["end"]] if rng else None
    return d


def synthetic_cases(dirpath):
    os.makedirs(dirpath, exist_ok=True)
    cases = []
    for name, text in SYNTH_TRACES.items():
        path = os.path.join(dirpath, f"synth-{name}.btf")
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)
        trace = parse_btf(path)
        for scope in SYNTH_SCOPES[name]:
            lo, hi = scope if scope else (None, None)
            for formatted in (False, True):
                cases.append({"kind": "health", "label": f"{name}@{scope}{'+fmt' if formatted else ''}",
                              "trace": path, "lo": lo, "hi": hi, "formatted": formatted,
                              "out": health_outputs(trace, lo, hi, formatted)})
    cases.append({"kind": "health_none", "label": "health(None)",
                  "out": {"result": J(H.build_trace_health_result(None)),
                          "summary": H.trace_health_summary(H.build_trace_health_result(None))}})
    for span in (None, 0, 1000, 8000):
        for dedupe in (True, False):
            cases.append({"kind": "findings", "label": f"findings span={span} dedupe={dedupe}",
                          "raw": RAW_FINDINGS, "total_span_ns": span, "dedupe": dedupe,
                          "out": findings_outputs(RAW_FINDINGS, span, dedupe)})
    for i, text in enumerate(MEASURE_TEXTS):
        cases.append({"kind": "measured", "label": f"measured#{i}", "text": text,
                      "out": {"values": J(F.parse_measured_values(text))}})
    for label, kw in synthetic_package_inputs():
        pkg = P.build_evidence_package(**kw)
        cases.append({"kind": "package", "label": label, "input": package_kwargs_for_json(kw),
                      "out": package_outputs(pkg)})
    return cases


# ---------------------------------------------------------------------------
# Real traces
# ---------------------------------------------------------------------------
def notebook_package(trace, path, cursors, stats_scope, question, redact, investigation):
    """MainWindow._notebook_evidence_package with a headless Statistics panel."""
    rng = (min(cursors), max(cursors)) if len(cursors) >= 2 else None
    lo, hi = rng if rng else (None, None)
    s_lo, s_hi = stats_scope if stats_scope else (None, None)
    try:
        raw = build_context(trace, s_lo, s_hi)["findings"]
        pkg_findings = [F.investigation_finding_export(x) for x in F.build_investigation_findings(raw)]
    except Exception:
        raw, pkg_findings = [], []
    try:
        health = H.build_trace_health_result(trace, lo, hi)
    except Exception:
        health = None
    pkg = P.build_evidence_package(
        question=str(question or ""),
        scope=f"C1–C{len(cursors)}" if rng else "Full trace",
        analysis_range={"start": lo, "end": hi} if rng else None,
        trace_name=os.path.basename(path or "trace.btf"),
        trace_summary=_trace_summary_snapshot(trace, lo, hi),
        health=health,
        findings=pkg_findings,
        investigation=investigation,
        entities=[_task_display_name(trace.task_repr.get(mk, mk)) for mk in trace.tasks[:40]],
        cores=[str(c) for c in getattr(trace, "core_names", [])],
        redact_names=redact,
        task_names=trace_task_names(trace),
    )
    return raw, pkg


def trace_cases(path):
    trace = parse_btf(path)
    t0, t1 = trace.time_min, trace.time_max
    span = t1 - t0
    mid = (t0 + span * 20 // 100, t0 + span * 45 // 100)
    cases = []
    for scope in (None, mid):
        lo, hi = scope if scope else (None, None)
        for formatted in (False, True):
            cases.append({"kind": "health", "label": f"health@{scope}{'+fmt' if formatted else ''}",
                          "trace": path, "lo": lo, "hi": hi, "formatted": formatted,
                          "out": health_outputs(trace, lo, hi, formatted)})
        cases.append({"kind": "summary", "label": f"summary@{scope}", "trace": path, "lo": lo, "hi": hi,
                      "out": {"summary": J(_trace_summary_snapshot(trace, lo, hi))}})
    for scope in (None, mid):
        s_lo, s_hi = scope if scope else (None, None)
        raw = build_context(trace, s_lo, s_hi)["findings"]
        for span_arg in (None, span):
            cases.append({"kind": "findings", "label": f"findings@{scope} span={span_arg}",
                          "trace": path, "scope": list(scope) if scope else None,
                          "raw": raw, "total_span_ns": span_arg, "dedupe": True,
                          "out": findings_outputs(raw, span_arg, True)})
    combos = [
        ("nb-full", [], None, "", False, None),
        ("nb-cursors", [mid[1], mid[0]], None, "Why is this window slow?", False, SAMPLE_INVESTIGATION),
        ("nb-scoped", [mid[0], mid[0] + (mid[1] - mid[0]) // 2, mid[1]], mid, "  scoped  ", False, None),
        ("nb-redact", [mid[0], mid[1]], mid, "Redacted?", True, SAMPLE_INVESTIGATION),
        ("nb-redact-full", [], None, "q", True, None),
    ]
    for label, cursors, stats_scope, question, redact, inv in combos:
        raw, pkg = notebook_package(trace, path, cursors, stats_scope, question, redact, inv)
        cases.append({"kind": "notebook", "label": label, "trace": path, "cursors": cursors,
                      "stats_scope": list(stats_scope) if stats_scope else None, "question": question,
                      "redact": redact, "investigation": inv, "raw": raw, "out": package_outputs(pkg)})
    return cases


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--synthetic", metavar="DIR")
    ap.add_argument("--trace")
    ap.add_argument("-o", "--out", required=True)
    a = ap.parse_args()
    if a.synthetic:
        cases = synthetic_cases(a.synthetic)
    elif a.trace:
        cases = trace_cases(a.trace)
    else:
        ap.error("--synthetic DIR or --trace TRACE")
    with open(a.out, "w", encoding="utf-8") as fh:
        json.dump({"cases": cases}, fh, ensure_ascii=False)


if __name__ == "__main__":
    main()
