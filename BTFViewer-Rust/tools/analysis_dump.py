#!/usr/bin/env python3
"""Record what the Analysis Findings window works with (see tools/analysis_parity.sh).

    python3 tools/analysis_dump.py [--trace TRACE] -o out.json

Runs the real ``findings_triage.py`` / ``ai_planner.py`` / ``ux_explore.py`` /
``evidence_nav.py`` / ``evidence_pack.py`` on made-up findings (always) and on
the findings of a trace (full, and a 20 %..45 % range), and writes every
case's inputs next to Python's outputs; ``btf-analysis-dump`` replays them.
"""
import argparse
import io
import json
import os
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "BTFViewer"))
sys.path.insert(0, HERE)

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_case as C  # noqa: E402
from btf_viewer_pkg import ai_planner as P  # noqa: E402
from btf_viewer_pkg import findings_triage as T  # noqa: E402
from btf_viewer_pkg import stats as S  # noqa: E402
from btf_viewer_pkg.analysis_context import build_analysis_context, format_analysis_context_lines  # noqa: E402
from btf_viewer_pkg.evidence_nav import resolve_finding_evidence  # noqa: E402
from btf_viewer_pkg.evidence_pack import build_evidence_pack_zip  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf, _parse_task_name  # noqa: E402
from btf_viewer_pkg.timeline_util import _to_ns  # noqa: E402
from btf_viewer_pkg.trace_quality import collect_trace_quality_warnings  # noqa: E402
from btf_viewer_pkg.ux_explore import (best_finding_scope, harvest_cpu_slices, harvest_ux_events,  # noqa: E402
                                       incident_overlay_times, mutex_waits_in_range)  # noqa: E402
from ai_dump import build_context  # noqa: E402

EVENT_KEYS = ("kind", "task", "mk", "start", "stop", "duration")


def J(x):
    return json.dumps(x, ensure_ascii=False, sort_keys=True)


def scope(s):
    return None if s is None else {k: s[k] for k in ("lo", "hi", "reason", "task", "section", "mk")}


def evidence(e):
    return {k: e[k] for k in ("ns", "task", "mk", "note", "multi")} if e["ok"] else None


def triage_of(findings):
    """The first finding done, the second dismissed, a third one both ways."""
    ids = [str(f.get("id") or "") for f in findings if isinstance(f, dict)]
    st = {}
    for i, (act, why) in enumerate((("done", ""), ("dismiss", "known issue"), ("done", ""), ("dismiss", ""), ("restore", ""))):
        if len(ids) > min(i, 2):
            st = T.apply_triage_action(st, ids[min(i, 2)], act, reason=why)
    return st


def outputs(findings, events, tmin, tmax, quality, title, waits, deadlines, time_scale, cpu):
    st = triage_of(findings)
    dash = P.analysis_dashboard(findings, quality_warnings=quality)
    cards = T.sort_findings_triage(findings)
    out = {
        "cards": J(cards),
        "clusters": J(dash["clusters"]),
        "categories": J(T.finding_filter_facets(findings)["categories"]),
        "story": P.format_analysis_story(findings, quality_warnings=quality, scope_title=title),
        "text": S._format_analysis_findings_text(findings, title, triage_state=st),
        "state": J(T.normalize_triage_state(st)),
        "sections": J([S.FINDING_SECTION_MAP.get(str(f.get("id") or "")) for f in cards]),
    }
    for by in T.SORT_KEYS:
        out[f"sort {by}"] = J([f.get("title") for f in T.sort_findings_triage(findings, sort_by=by)])
        items = T.filter_findings_triage(findings, sort_by=by)
        out[f"counts {by}"] = J(T.queue_counts(items, st))
        for q in ("open", "done", "dismissed"):
            rows = T.group_findings_by_incident(T.filter_by_queue(items, st, queue=q), dash["clusters"])
            out[f"rows {by} {q}"] = J([
                [r["label"], r["count"]] if r["kind"] == "header" else [r.get("title"), r.get("incident_id") or ""] for r in rows])
    for key, vals in (("severity", ("error", "warning", "info")), ("evidence_strength", ("direct", "derived", "estimated")),
                      ("category", T.FINDING_CATEGORIES)):
        for v in vals:
            out[f"filter {v}"] = J([f.get("title") for f in T.filter_findings_triage(findings, **{key: v})])
    out["marks"] = J(incident_overlay_times(findings, events, waits, None, time_scale, *cpu))
    out["marks deadlines"] = J(incident_overlay_times(findings, events, waits, deadlines, time_scale, *cpu))
    out["scopes"] = J([scope(best_finding_scope(f, events, tmin, tmax)) for f in cards])
    out["evidence"] = J([evidence(resolve_finding_evidence(f, events, tmin, tmax)) for f in cards])
    return out


def case(label, findings, events, tmin, tmax, quality, title, trace="", waits=(), time_scale="ns", cpu=()):
    # A deadline (in ns) the longest slice misses, set by plain name: it stands
    # for every task of that name.
    longest = max((e for e in events if e["kind"] == "exec"), key=lambda e: e["duration"], default=None)
    deadlines = {_parse_task_name(longest["task"])[2]: max(int(_to_ns(longest["duration"], time_scale)) // 2, 1)} if longest else {}
    c = {"label": label, "trace": trace, "in": {
        "findings": findings, "tmin": tmin, "tmax": tmax, "quality": quality, "title": title, "deadlines": deadlines,
        "time_scale": time_scale,
        "base": S._format_analysis_findings_text(findings, title)},
        "out": outputs(findings, events, tmin, tmax, quality, title, waits, deadlines, time_scale, cpu)}
    if not trace:
        c["in"]["events"] = events
    return c


def ev(kind, task, mk, start, stop):
    return {"kind": kind, "task": task, "mk": mk, "start": start, "stop": stop, "duration": stop - start,
            "jump_ns": stop if kind == "block" else start}


EVENTS = [ev("exec", "CS[1]", "CS|1", 1_000, 9_000), ev("inter", "CS[1]", "CS|1", 1_000, 20_000),
          ev("block", "CS[1]", "CS|1", 9_000, 20_000), ev("exec", "MX[2]", "MX|2", 30_000, 38_000),
          ev("block", "MX[2]", "MX|2", 38_000, 90_000), ev("migration", "MX[2]", "MX|2", 90_000, 90_001),
          ev("exec", "MX[2]", "MX|2", 90_000, 98_000), ev("idle", "MX[2]", "MX|2", 95_000, 95_500)]


def f(fid, sev, title, text, *times, **more):
    return dict({"id": fid, "severity": sev, "title": title, "text": text,
                 "evidence": [{"label": f"P{i}", "time": t} for i, t in enumerate(times)]}, **more)


FINDINGS = [
    f("top_cpu", "info", "Top CPU task", "CS[1] uses 40 % of Core_0"),
    f("blocking", "warning", "Long wait", "MX[2] waits on a mutex", 38_000, 90_000),
    f("thrashing", "error", "Core thrashing", "MX[2] migrates often: bounce at jump:90000"),
    f("irq_latency", "warning", "Interrupt latency", "deadline-to-handler jitter 3.5 ms at 0.05 ms", check_next="Look at the ISR."),
    f("deadlines", "Error", "deadline Miss", "Task Idle[x] missed its budget", 12.5, task="CS[1] "),
    f("load_balance_ok", "info", "Load balance fine", "G=0.05, no imbalance", evidence=["a note"]),
    f("", "info", "No id", "", evidence=[{"text": "second name"}, {"start": 40_000, "stop": 41_000}, 7]),
    f("jitter", "ask", "Period jitter", "", evidence=None),
    f("exec_max", "info", "Longest slices", "CS[1] (Max 8 us), MX[2] (Max 8 us)"),
    f("blocking", "info", "Longest gaps", "of all", task=" mx[2]"),
    f("wcet_anomaly", "info", "Not in the events", "ZZ[9] (Max 1 us)"),
    f("exec_max", "info", "No task", "none named"),
    f("odd", None, "Dispatch latency — ünïcode", "seen 1200000 times; jump:7 us and 2 S", 5, 200_000),
    {"id": "bare", "text": "no more"},
]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--trace")
    ap.add_argument("-o", required=True)
    a = ap.parse_args()
    cases = []
    if a.trace:
        trace = _parse_btf(a.trace)
        span = trace.time_max - trace.time_min
        for label, lo, hi in (("full", None, None), ("range", trace.time_min + span // 5, trace.time_min + span * 45 // 100)):
            ctx = build_context(trace, lo, hi)
            cases.append(case(label, ctx["findings"], harvest_ux_events(trace, lo, hi), trace.time_min, trace.time_max,
                              collect_trace_quality_warnings(trace), "" if lo is None else " (C1–C2)", a.trace,
                              mutex_waits_in_range(trace, lo, hi), trace.time_scale,
                              (harvest_cpu_slices(trace, lo, hi), lo, hi)))
            cases[-1]["in"]["range"] = None if lo is None else [lo, hi]
    else:
        quality = ["Ring overflow.", " ", "Truncated.", "Third", "Fourth"]
        cases.append(case("mixed", FINDINGS, EVENTS, 0, 100_000, quality, " (C1–C3)"))
        cases.append(case("no events", FINDINGS, [], 0, 100_000, [], ""))
        # More times than the timeline marks: 80 from findings, 120 in all.
        many = [f("many", "info", "Many", "jump:1.5 jump:3", *range(30 * i, 30 * i + 37)) for i in range(4)]
        steps = [ev("exec", "CS[1]", "CS|1", 100 + i, 101 + i) for i in range(90)]
        cases.append(case("many marks", many, steps, 0, 100_000, [], ""))
        cases.append(case("few findings", many[:1], steps, 0, 100_000, [], ""))
        cases.append(case("few findings in us", many[:1], steps, 0, 100_000, [], "", time_scale="us"))
        cases.append(case("no span", FINDINGS, EVENTS, 5, 5, [], ""))
        cases.append(case("nothing", [], EVENTS, 0, 100_000, [], ""))
        recipes = ["", "[]", "not json", '{"a": 1}', json.dumps([
            {"label": " A b ", "steps": ["x", " ", 3]}, {"label": "", "steps": ["x"]}, {"label": "é", "steps": ["y"]},
            {"id": "analysis_recipe", "label": "Old", "steps": ["z"]}, 5, {"label": "none"}])]
        out = {}
        for i, saved in enumerate(recipes):
            out[f"prompts {i}"] = [C.investigation_template_prompt(t) for t in C.builtin_investigation_templates() + C.parse_user_investigation_templates(saved)]
            for name in ("Analysis recipe", "  ", "Über Test!"):
                out[f"recipe {i} {name}"] = C.dump_user_investigation_templates(C.add_user_investigation_template(
                    C.parse_user_investigation_templates(saved), name, ["investigate", "correlate", "generate_report"]))
        for name in ("a.btf", "My Trace.BTF.gz", "x y+z", ".btf"):
            data, fn = build_evidence_pack_zip(base_name=S.re.sub(r"\.btf(\.gz)?$", "", name, flags=S.re.IGNORECASE), findings_text="t",
                                               session_json=json.dumps({"traceName": "é", "cursors": [1, None]}, indent=2),
                                               notes=f"Trace: {name}\nScope: C1\nRe-open the .btf in BTFViewer and Import Session to "
                                                     "restore cursors/marks.\n")
            with zipfile.ZipFile(io.BytesIO(data)) as z:
                out[f"pack {name}"] = J([fn[:-24], {n: z.read(n).decode() for n in z.namelist()}])
        for i, kw in enumerate((
                dict(trace_name="t.btf", sample_count=1234567, cursor_count=0),
                dict(trace_name=" ", sample_count=0, cursor_count=3, filter_labels=["Core: 1 of 4"]),
                dict(trace_name="t", scope_label="C1–C2", scope_duration="1.5 ms", limit_to_cursors=True, sample_count=9, cursor_count=2))):
            out[f"context {i}"] = J(format_analysis_context_lines(build_analysis_context(panel="analysis", **kw)))
        cases.append({"label": "exports", "trace": "", "in": {"recipes": recipes}, "out": out})
    json.dump({"cases": cases}, open(a.o, "w", encoding="utf-8"), ensure_ascii=False)


if __name__ == "__main__":
    main()
