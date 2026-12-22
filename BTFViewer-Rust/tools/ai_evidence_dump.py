#!/usr/bin/env python3
"""Drive the real Python AI panel's Evidence & Validation layer and record it
(see tools/ai_evidence_parity.sh).

    python3 tools/ai_evidence_dump.py TRACE [--lo LO --hi HI] -o out.json
    python3 tools/ai_evidence_dump.py --synthetic -o out.json

An offscreen ``AiAssistantPanel`` (``create_ai_assistant_panel``) is fed
events by calling its private methods directly: tool results
(``_update_evidence_from_tool_result``), ``_finalize_assistant_text``,
``_maybe_linkify_assistant_text``, ``_sns_fallback_reply``,
``_attach_response_validation``, ``_pin_evidence_log_entry``,
``_complete_final_assistant_reply``, ``_on_err``, the ``send_current``
interpret branch, language changes (``_refresh_localized_chrome``),
``add_finding_to_investigation_case`` and ``_clear_evidence_log_entry``.
After every event the payload, interpreted query, evidence entry (text +
fold ids), returned / appended text, ``investigation_context_summary`` and
the evidence-entry append count are recorded. The inputs each event saw
(findings, tab count, language, findings text, cursors, cost line) are
recorded too, so btf-ai-evidence-dump can replay the same events.

Trace mode takes tool results from the real ai_tools.py functions on the
trace's Analysis Findings; synthetic mode uses a hand-made result matrix.
Nothing leaves 127.0.0.1 (no request is ever sent); ``*_API_KEY`` env vars
are stripped.
"""
import argparse
import copy
import json
import os
import sys

os.environ["QT_QPA_PLATFORM"] = "offscreen"
for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ai_dump  # noqa: E402  (installs the BTFViewer package path)

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_case as C  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402

LANGS = list(I.EVIDENCE_PANEL_LABELS.keys())

# ai_tools.py calls these ai_case functions without importing them (they
# resolve in the single-namespace bundled build only), so in package mode
# explain_finding / interpret_query / validate_experiment / manage_hypotheses
# raise NameError. Give the module the names the bundle would.
for _name in ("explain_finding_payload", "interpret_investigation_query", "validate_experiment",
              "set_hypothesis_status"):
    if not hasattr(T, _name):
        setattr(T, _name, getattr(C, _name))


def jr(x):
    """JSON round trip (what both sides see): NaN / inf become None."""
    return json.loads(json.dumps(x, default=str), parse_constant=lambda _c: None)


def dumps(x):
    return json.dumps(x, default=str, ensure_ascii=False)


class FindingSets:
    def __init__(self):
        self.sets = []
        self.index = {}

    def ref(self, findings):
        key = json.dumps(findings, sort_keys=False, ensure_ascii=False)
        if key not in self.index:
            self.index[key] = len(self.sets)
            self.sets.append(findings)
        return self.index[key]


# ---------------------------------------------------------------------------
# Panel driver
# ---------------------------------------------------------------------------

def run_scenario(app, sc, fsets):
    cfg = {
        "enabled": "true", "preset": "ollama", "ollama_base_url": "http://127.0.0.1:9/v1",
        "ollama_model": "qwen3.5:9b", "response_language": sc.get("lang", "English"),
        "mcp_log": "false", "extra_presets": "[]",
        "user_historical_knowledge": sc.get("knowledge", ""),
    }
    ctx = {
        "findings_text": "", "findings": [], "scope": "full trace", "span": "", "cores": 2,
        "cursors": [], "filters": [], "selection": None, "selected_finding": "", "time_scale": "",
    }
    ctx.update(jr(sc.get("ctx") or {}))
    tabs = [int(sc.get("tabs", 1))]
    panel = A.create_ai_assistant_panel(
        None,
        get_context=lambda: copy.deepcopy(ctx),
        get_settings=lambda: dict(cfg),
        on_save_settings=lambda patch, *_a, **_k: cfg.update(patch),
        on_execute_tools=lambda *_a, **_k: None,
        get_loaded_tabs=lambda: [{"index": i, "name": f"t{i}"} for i in range(tabs[0])],
    )
    for _ in range(10):
        app.processEvents()
    seq = [0]
    appended = []
    orig_append = panel._append

    def wrapped_append(role, text, **extra):
        if role == "evidence":
            seq[0] += 1
        appended.append((role, text))
        return orig_append(role, text, **extra)

    panel._append = wrapped_append
    out_events = []
    for ev in sc["events"]:
        op = ev["op"]
        if op == "ctx":
            for k in ("findings", "findings_text", "cursors"):
                if k in ev:
                    ctx[k] = jr(ev[k])
            if "tabs" in ev:
                tabs[0] = int(ev["tabs"])
            continue
        if op == "lang":
            cfg["response_language"] = ev["lang"]
        nctx = A.normalize_ai_context(copy.deepcopy(ctx))
        cursors_raw = list(nctx.get("cursors") or [])
        lohi = None
        if len(cursors_raw) >= 2:
            try:
                lohi = [min(float(t) for t in cursors_raw), max(float(t) for t in cursors_raw)]
            except (TypeError, ValueError):
                lohi = None  # send_current would raise here; no interpret op uses such cursors
        inp = {
            "fi": fsets.ref(jr(panel._analysis_findings())),
            "cfi": fsets.ref(jr(list(nctx.get("findings") or []))),
            "tabs": len(panel._loaded_tabs() or []),
            "lang": panel._reply_language(),
            "findings_text": str(nctx.get("findings_text") or ""),
            "cursors": A.placed_cursor_times(nctx.get("cursors")),
            "lohi": lohi,
            "cost": C.format_cost_meter(panel._cost_meter),
        }
        args = {k: v for k, v in ev.items() if k != "op"}
        ret = None
        before = len(appended)
        if op == "tool":
            args["result"] = jr(args["result"])
            panel._update_evidence_from_tool_result(args["name"], copy.deepcopy(args["result"]))
        elif op == "finalize":
            ret = panel._finalize_assistant_text(args["text"])
        elif op == "linkify":
            ret = panel._maybe_linkify_assistant_text(args["text"])
        elif op == "sns":
            ret = panel._sns_fallback_reply()
        elif op == "attach":
            panel._attach_response_validation(args["text"])
        elif op == "pin":
            panel._pin_evidence_log_entry()
        elif op in ("final", "err"):
            if op == "final":
                panel._complete_final_assistant_reply(args["text"])
            else:
                panel._on_err(args["msg"])
            bodies = [t for (r, t) in appended[before:] if r == "assistant"]
            ret = bodies[0] if bodies else None
        elif op == "interpret":
            query = args["query"]
            lo, hi = (lohi or [None, None])
            data = C.interpret_investigation_query(
                query, findings=list(nctx.get("findings") or []), cursor_lo=lo, cursor_hi=hi)
            panel._update_evidence_from_tool_result("interpret_query", {"ok": True, **data})
            interpreted = getattr(panel, "_interpreted_query", None) or data
            ret = C.interpreted_run_prompt(interpreted)
        elif op == "lang":
            panel._refresh_localized_chrome()
        elif op == "save":
            # "Save current finding…": the label offered, what is stored, the status.
            offered = []

            class Asked:
                @staticmethod
                def getText(_parent, title, label, text=""):
                    offered.extend([title, label, text])
                    return (args["name"] or "", args["name"] is not None)

            real, A.QInputDialog = A.QInputDialog, Asked
            status, panel._set_status = [], lambda msg, **_k: status.append(msg)
            try:
                panel._save_user_knowledge()
            finally:
                A.QInputDialog = real
                del panel._set_status
            ret = dumps([offered, cfg["user_historical_knowledge"], status])
        elif op == "share":
            # The session as an anonymized workspace stores it.
            ret = dumps(json.loads(panel._investigation_session_blob(saved_knowledge=False)))
        elif op == "add_finding":
            args["finding"] = jr(args["finding"])
            ret = str(bool(panel.add_finding_to_investigation_case(copy.deepcopy(args["finding"]))))
        elif op == "clear":
            panel._clear_evidence_log_entry()
            panel._interpreted_query = None
        else:
            raise ValueError(op)
        for _ in range(2):
            app.processEvents()
        ev_text = None
        for e in panel._entries:
            if A.ai_entry_role(e) == "evidence":
                ev_text = A.ai_entry_text(e)
        payload = getattr(panel, "_evidence_payload", None)
        out_events.append({
            "op": op,
            "args": args,
            "in": inp,
            "expect": {
                "op": op,
                "payload": dumps(payload),
                "interpreted": dumps(getattr(panel, "_interpreted_query", None)),
                "evidence": ev_text,
                "fold_ids": list(I.evidence_panel_inner_fold_ids(ev_text)) if ev_text else [],
                "closed_ids": list(I.evidence_panel_default_closed_fold_ids(ev_text)) if ev_text else [],
                "ret": ret,
                "summary": C.investigation_context_summary(payload),
                "sync_seq": seq[0],
            },
        })
    panel.deleteLater()
    app.processEvents()
    return {"name": sc["name"], "knowledge": sc.get("knowledge", ""), "events": out_events}


# ---------------------------------------------------------------------------
# Assistant texts
# ---------------------------------------------------------------------------

REPLY_TAGS = (
    "Root cause: mutex contention on CS[22] at jump:1200.\n\n"
    "nextstep:{Open Statistics mutex blocking}\n"
    "nextstep: plain step here  \n"
    "  NextStep:{indented step}\n"
    "nextstep:{}\n"
    "nextstep:{already [Run](btfnext:run/0)}\n"
)
REPLY_IDS = (
    "### Blocking (id=blocking)\nWaits dominate.\nnextstep:{Investigate more}\n"
    "### Other (id=BLOCKING)\nnextstep:{check core-pair hops}\n"
    "### Exec (id=exec_max)\n\tnextstep:Inspect execution time — wcet spike\n"
    "(id=unknown_x)\nnextstep:{Look at load balance}\n"
)
REPLY_CRLF = "Summary\r\nnextstep:{crlf step}\r\nnextstep:{second crlf}\r\ntail"
REPLY_SEP = "x\u2028nextstep:{sep step}\u2028y\x1cnextstep:{fs step}\x1c\x85end"
REPLY_PLAIN = "Plain reply about Task[3] at jump:99999999 with migrations and blocking latency."
REPLY_OUT = "See jump:1 and jump:5000000000.5 plus Unknown[9] and CS[22]; JUMP:1200 again; wcet."


def pick_tasks(findings, limit=3):
    import re
    out = []
    for f in findings:
        if not isinstance(f, dict):
            continue
        cands = [str(f.get("task") or "")]
        cands += re.findall(r"[A-Za-z_][\w]*\[[0-9]+\]", f"{f.get('title') or ''} {f.get('text') or ''}")
        for t in cands:
            if t and t not in out:
                out.append(t)
    return out[:limit]


def evidence_times(findings):
    out = []
    for f in findings:
        for e in (f.get("evidence") or []) if isinstance(f, dict) else []:
            if isinstance(e, dict) and isinstance(e.get("time"), (int, float)):
                out.append(e["time"])
    return out


# ---------------------------------------------------------------------------
# Trace mode: real tool functions
# ---------------------------------------------------------------------------

def trace_tool_results(trace, findings, lo, hi):
    results = []
    skipped = []
    enriched = I.enrich_findings_with_ids(findings) if findings else []
    ids = [str(f.get("id") or "") for f in enriched]
    tasks = pick_tasks(findings) or (T._task_candidates_from_trace(trace)[:2] if hasattr(T, "_task_candidates_from_trace") else [])
    task = tasks[0] if tasks else ""
    times = evidence_times(findings)
    t_mid = (trace.time_min + trace.time_max) / 2.0
    t0 = times[0] if times else t_mid
    conclusion = str((enriched[0] if enriched else {}).get("title") or "Mutex contention")

    def add(name, fn):
        try:
            out = fn()
        except Exception as exc:  # pragma: no cover - recorded for the report
            skipped.append(f"{name}: {type(exc).__name__}: {exc}")
            return
        if not isinstance(out, dict):
            out = T.tool_result_payload(True, str(out))
        results.append((name, jr(out)))

    for fid in ([""] + ids[:3]):
        add("investigate", lambda fid=fid: T.investigate_finding(findings, fid, depth=2))
    add("explain_finding", lambda: T.explain_finding_tool(findings, ids[0] if ids else "", level="technical"))
    add("interpret_query", lambda: T.interpret_query_tool(f"Why is {task or 'the system'} slow?", findings,
                                                          cursor_lo=lo, cursor_hi=hi))
    for tk in tasks[:2]:
        add("correlate_events", lambda tk=tk: T.correlate_task_events(trace, tk, around_time=t0, window=0.0))
        add("find_critical_path", lambda tk=tk: T.find_critical_path_task(trace, tk, timestamp=t0, window=2000.0))
    add("correlate_events", lambda: T.correlate_task_events(trace, "", around_time=None, window=0.0))
    add("detect_priority_inversion", lambda: T.detect_priority_inversion_host(trace, findings, task="", lo=lo, hi=hi))
    add("search_timeline", lambda: T.search_timeline_hits(trace, task or "IDLE", "contains"))
    add("search_timeline", lambda: T.search_timeline_hits(trace, "zz_no_such_thing", "contains"))
    add("plan_investigation", lambda: T.plan_investigation_tool(findings, question="Why is it slow?"))
    add("suggest_scope", lambda: T.suggest_scope_tool("blocking latency on mutex", findings, cursor_lo=lo, cursor_hi=hi))
    add("detect_contradictions", lambda: T.detect_contradictions_tool(findings, hypothesis="mutex contention"))
    add("assess_evidence_sufficiency", lambda: T.assess_evidence_sufficiency_tool(findings, tools_run=["investigate"]))
    add("cluster_findings", lambda: T.cluster_findings_tool(findings))
    add("generate_fingerprint", lambda: T.generate_fingerprint_tool(findings))
    add("find_similar_investigations", lambda: T.find_similar_investigations_tool(findings, history=[]))
    add("build_causal_chain", lambda: T.build_causal_chain_tool(findings))
    add("generate_experiment_plan", lambda: T.generate_experiment_plan_tool(findings, task=task))
    add("record_experiment_outcome", lambda: T.record_experiment_outcome_tool(
        change="pin task", predicted="fewer migrations", actual="fewer migrations", quality="good", findings=findings))
    add("score_investigation", lambda: T.score_investigation_metrics_tool(
        findings, tools_run=["investigate", "correlate_events"], conclusion=conclusion, confidence="Medium"))
    add("analyze_temporal_causality", lambda: T.analyze_temporal_causality_tool(findings, task=task))

    def deps():
        dctx = T.dependency_trace_context(trace, lo, hi)
        return T.build_task_dependency_graph_tool(
            findings, task=task, sync_holds=dctx.get("sync_holds") or [],
            preemptions=dctx.get("preemptions") or [], migrations=dctx.get("migrations") or [],
            priority_episodes=dctx.get("priority_episodes") or [])
    add("build_task_dependency_graph", deps)
    add("decompose_response_time", lambda: T.decompose_response_time_tool(findings, task=task))
    add("rank_root_causes", lambda: T.rank_root_causes_tool(findings, hypotheses=[]))
    add("verify_claim", lambda: T.verify_claim_tool(f"{task} is blocked by a mutex", findings=findings,
                                                    cursor_lo=lo, cursor_hi=hi))
    add("challenge_conclusion", lambda: T.challenge_conclusion_tool(conclusion, findings=findings))
    add("investigation_memory", lambda: T.investigation_memory_tool("recall", findings=findings))
    add("cluster_incidents", lambda: T.cluster_incidents_tool(findings))
    add("close_investigation", lambda: T.close_investigation_tool(conclusion, findings=findings, confidence="Medium"))

    def dist():
        dctx = T.distribution_trace_context(trace, task, "", lo, hi)
        return T.analyze_distribution_tool(list(dctx.get("values") or []), findings=findings,
                                           metric=str(dctx.get("metric") or ""), source="btf",
                                           task=str(dctx.get("task") or task),
                                           truncated=bool(dctx.get("truncated")))
    add("analyze_distribution", dist)

    def peri():
        pctx = T.periodicity_trace_context(trace, task)
        return T.analyze_periodicity_tool([], findings=findings, source="auto",
                                          tick_times=pctx.get("tick_times") or [],
                                          sti_events=pctx.get("sti_events") or [],
                                          release_times=pctx.get("release_times") or [], lo=lo, hi=hi)
    add("analyze_periodicity", peri)
    add("summarize_investigation_context", lambda: T.summarize_investigation_context_tool(
        findings, tools_run=["investigate", "correlate_events"], conclusion=conclusion))
    add("validate_experiment", lambda: T.validate_experiment_tool(
        {"migrations": 10, "blocking": 5}, {"migrations": 4, "blocking": 6}))
    add("manage_hypotheses", lambda: T.manage_hypotheses_tool(findings, "h1", "supported", reason="seen"))
    return results, skipped


def trace_scenarios(trace_path, lo, hi):
    trace = parse_btf(trace_path)
    ctx = ai_dump.build_context(trace, lo, hi)
    findings = ctx["findings"]
    results, skipped = trace_tool_results(trace, findings, lo, hi)
    base_ctx = dict(ctx)
    first = jr(findings[0]) if findings else {"title": "none"}
    scen = []
    iso = []
    for name, res in results:
        iso += [{"op": "tool", "name": name, "result": res}, {"op": "pin"},
                {"op": "linkify", "text": REPLY_TAGS}, {"op": "clear"}]
    scen.append({"name": "isolated", "lang": "English", "ctx": base_ctx, "events": iso})
    flow = [{"op": "interpret", "query": "Why is the system slow?"}]
    for k, (name, res) in enumerate(results):
        flow.append({"op": "tool", "name": name, "result": res})
        if k % 6 == 5:
            flow.append({"op": "finalize", "text": REPLY_IDS if k % 12 == 5 else REPLY_TAGS})
    flow += [{"op": "final", "text": REPLY_OUT}, {"op": "sns"}, {"op": "err", "msg": "Empty assistant message"},
             {"op": "add_finding", "finding": first}, {"op": "attach", "text": REPLY_PLAIN}]
    for lg in LANGS[1:] + LANGS[:1]:
        flow.append({"op": "lang", "lang": lg})
    flow += [{"op": "ctx", "tabs": 2}, {"op": "finalize", "text": REPLY_PLAIN}, {"op": "pin"}]
    scen.append({"name": "flow", "lang": "English", "ctx": base_ctx, "events": flow})
    for lg in LANGS[1:]:
        short = [{"op": "interpret", "query": f"Explain {lg} migration thrash"}]
        for name, res in results[:: max(1, len(results) // 8)]:
            short.append({"op": "tool", "name": name, "result": res})
        short += [{"op": "finalize", "text": REPLY_TAGS}, {"op": "final", "text": ""},
                  {"op": "err", "msg": "HTTP 503 overloaded"}, {"op": "add_finding", "finding": first},
                  {"op": "sns"}, {"op": "pin"}, {"op": "save", "name": ""}] + short[1:3] + [{"op": "save", "name": None}]
        short += [{"op": "clear"}, {"op": "add_finding", "finding": first}] + short[1:3]
        scen.append({"name": f"flow-{lg}", "lang": lg, "ctx": base_ctx, "events": short})
    return scen, {"tools": len(results), "skipped": skipped, "findings": len(findings)}


# ---------------------------------------------------------------------------
# Synthetic mode
# ---------------------------------------------------------------------------

F_A = [
    {"id": "blocking", "severity": "warning", "title": "Blocking latency on CS[22]",
     "text": "CS[22] blocked 5 ms waiting on mutex 0x2000", "task": "CS[22]",
     "evidence": [{"label": "block: wait", "time": 1200}, {"label": "preempt: ISR[1]", "time": 1300.5}]},
    {"id": "thrashing", "severity": "error", "title": "Migration thrash Low[266]",
     "text": "Task Low[266] migrates between Core 0 and Core 1", "task": "Low[266]",
     "migrations": 47, "migration_rate": "3.5", "blocking": None, "wcet": "abc",
     "evidence": [{"label": "mig: hop", "time": 42.0}]},
    {"id": "exec_max", "severity": "info", "title": "WCET spike High[268]", "text": "max slice"},
    {"id": "load_imbalance", "severity": "critical", "title": "Load imbalance", "text": "Load Balance Score 41"},
    {"title": "No id finding", "severity": "high", "text": "tick queue"},
    {"id": "deadlines", "severity": "warn", "title": "Deadline budget", "text": "deadline miss"},
    "not-a-dict",
    {"id": "", "title": "", "severity": "error"},
]
F_B = [
    {"id": "priority_inversion", "severity": "warning", "title": "Priority inversion L/M/H",
     "text": "inherit episode on Mid[3]", "evidence": []},
    {"id": "Blocking", "severity": "Error", "title": "Mutex hold", "text": "mutex contention"},
    {"id": "sync_bounce", "severity": "warning", "title": "Größe Straße ﬁx", "text": "sync bounce"},
    {"severity": "critical", "title": "İstanbul ΣΑΣ", "text": "migration ΣΑΣ", "task": "Σ[1]"},
]
REPLY_FOLD = ("Remaining:\nnextstep:{investigate remaining finding grösse strasse fix}\n"
              "nextstep:{İSTANBUL σας}\n")


def ev_rich():
    return [
        {"label": "exec: max slice High[268] on Core 1", "time": 100, "start": 100, "stop": 100.5},
        {"label": "block: wait C2", "time": "200", "duration": 1500, "origin": "measured"},
        {"label": "preempt: ISR dur=0.25", "time": 300.25, "source": "derived"},
        {"label": "sync: give", "time": True, "gap": 3, "result_kind": "heuristic"},
        {"label": "", "text": "text-only", "time": None, "origin": "simulated"},
        {"label": "mig: hop Core_3", "start": 10, "stop": 5, "task": "Mig[1]", "core": "Core 3"},
        {"label": "range", "start": "1", "stop": "2001", "origin": "what_if"},
        {"label": "big", "time": 1e17, "duration": 0.000001},
        "junk",
        {"label": "x", "time": "abc", "duration": "zz"},
    ]


def hyps_all():
    zh = I.EVIDENCE_PANEL_LABELS.get(LANGS[1], {})
    return [
        {"id": "h1", "hypothesis": "Mutex contention", "status": "supported", "why": "hold overlaps"},
        {"id": "h2", "hypothesis": "ISR storm", "status": "possible"},
        {"id": "h3", "hypothesis": "Migration thrash", "status": "rejected", "why": "no hops"},
        {"id": "h4", "hypothesis": "Tick drift", "status": "need_evidence"},
        {"id": "h5", "hypothesis": "Load imbalance", "status": "untested"},
        {"id": "", "hypothesis": "No id hyp", "status": ""},
        {"id": "h7", "hypothesis": "Localized", "status": zh.get("supported", "supported")},
        {"id": "h8", "hypothesis": "", "status": "possible"},
        {"id": "h9 bad/id", "hypothesis": "Odd id", "status": "Needs_Evidence"},
        "junk",
    ]


def synthetic_results():
    R = {}
    R["investigate_rich"] = ("investigate", {"ok": True, "message": "Investigation context", "data": {
        "finding": {"id": "blocking", "title": "Blocking latency on CS[22]", "text": "CS[22] waits on mutex",
                    "task": "CS[22]", "evidence": ev_rich()},
        "hypotheses": hyps_all(), "alternatives": hyps_all()[1:4], "evidence_chain": "hold → wait → late",
        "confidence": "High", "root_cause_chain": [{"label": "Mutex held [long]", "time": 5},
                                                   {"label": "Waiter blocked", "time": 7.5}, "junk",
                                                   {"label": ""}],
        "suggested_tools": [{"name": "correlate_events", "arguments": {}, "reason": "x"},
                            {"name": "verify_claim"}, "find_critical_path", {"name": ""}],
        "plan": {"goal": "g", "steps": [{"id": "s1", "label": "Investigate", "status": "done"}]},
        "evidence_quality": {"band": "strong", "bar": "██████████ Strong",
                             "flags": {"direct_evidence": True, "timeline_correlation": False,
                                       "metric_correlation": None, "alternative_tested": "partial"}},
        "falsification": {"next_check": "Inspect mutex hold around jump:1200"},
        "historical_knowledge": {"previous_issue": "Mutex contention", "known_fix": "PI", "last_occurrence": "v1.2",
                                 "flags": ["migrations 47 vs typical 12", "x", "y", "z", "w"],
                                 "typical": {"migrations": 12, "wcet": 0.5}, "current": {"migrations": 47.5},
                                 "message": "This resembles the Mutex contention issue"},
    }})
    R["investigate_min"] = ("investigate", {"ok": True, "data": {"finding": {"title": "Bare finding"}}})
    R["investigate_empty"] = ("investigate", {"ok": True, "data": {"finding": {}, "confidence": ""}})
    R["investigate_toplevel"] = ("other_tool", {"ok": True, "message": "top", "hypotheses": hyps_all()[:3],
                                                 "evidence_chain": "chain at top", "confidence": "Low",
                                                 "events": [{"kind": "block", "detail": "d", "time": 3}],
                                                 "data": {"explanation": "Explained here"}})
    R["path"] = ("find_critical_path", {"ok": True, "message": "Critical path", "data": {
        "task": "CS[22]", "mermaid": "graph TD\nA-->B",
        "path": [{"detail": "exec on Core 1 dur=12", "time": 100, "duration": 12},
                 {"detail": "", "time": "200"}, {"detail": "block C3", "time": 300, "stop": 900},
                 "junk", {"detail": "late", "time": 1000.5, "core": "Core 0"}]}})
    R["path_notask"] = ("find_critical_path", {"ok": True, "data": {"path": []}})
    R["path_by_data"] = ("mystery", {"ok": True, "data": {"path": [{"detail": "p", "time": 1}]}})
    R["correlate"] = ("correlate_events", {"ok": True, "data": {
        "task": "X[1]", "correlation": 0.87,
        "events": [{"kind": ("exec", "block", "preempt", "sync")[k % 4], "detail": f"item {k}",
                    "time": 10 * k + (0.5 if k % 3 == 0 else 0), "duration": k} for k in range(18)] + ["junk"]}})
    R["correlate_nocorr"] = ("correlate_events", {"ok": True, "data": {"events": [{"kind": "x"}]}})
    R["search"] = ("search_timeline", {"ok": True, "message": "", "data": {
        "times": [1, 2.5, "3", "x", 1e17, None, True] + [100 + k for k in range(25)], "query": "IDLE", "task": "IDLE"}})
    R["search_top"] = ("search_timeline", {"ok": True, "times": [7.0, 8], "query": " q ", "message": "2 hits"})
    R["search_none"] = ("search_timeline", {"ok": True, "data": {"times": []}})
    R["inversion"] = ("detect_priority_inversion", {"ok": True, "data": {"task": "H[3]", "inversions": [
        {"pattern": "", "low": "L[1]", "medium": "M[2]", "high": "H[3]", "time": 10, "duration": 5, "core": "Core 2"},
        {"pattern": "chain", "time": None, "duration": 4},
        {"pattern": "x", "time": 20.5, "duration": None, "task": "T[9]"},
        {"time": 0, "duration": 0}, "junk"]}})
    R["inversion_none"] = ("detect_priority_inversion", {"ok": True, "message": "", "data": {"inversions": []}})
    R["compare"] = ("compare_performance", {"ok": True, "data": {
        "primary": {"label": "Sync regressed"}, "confidence": "Low",
        "checks": [{"label": "wcet", "status": "observed", "detail": "x"},
                   {"metric": "blocking", "status": "Not observed"}, {"status": ""},
                   {"label": "conf", "status": "high"}, "junk"]}})
    R["compare_notobs"] = ("compare_performance", {"ok": True, "data": {
        "primary": "x", "checks": [{"label": "a", "status": "absent"}, {"label": "b", "status": "none"}]}})
    R["interpret"] = ("interpret_query", {"ok": True, **C.interpret_investigation_query(
        "Why is CS[22] slow with mutex lock?", findings=F_A, cursor_lo=1000.0, cursor_hi=5000.0)})
    R["interpret_mode_only"] = ("interpret_query", {"ok": True, "data": {"interpreted_question": "Q?", "kind": "quick"}})
    R["interpret_none"] = ("interpret_query", {"ok": True, "data": {"interpreted_question": "", "scope": []}})
    for res in ("VALIDATED", "DISPROVED", "PARTIALLY VALIDATED", "INCONCLUSIVE"):
        R["validate_" + res] = ("validate_experiment", {"ok": True, "message": res, "data": {
            "result": res, "rows": [{"metric": "migrations", "expected": 10, "actual": 4, "status": "ok"},
                                    {"metric": "", "expected": None, "actual": 2.5}, "junk"]}})
    R["validate_by_data"] = ("mystery2", {"ok": True, "data": {"result": "DISPROVED"}})
    R["validate_empty"] = ("validate_experiment", {"ok": True, "data": {}})
    for verdict in ("refuted", "supported", "", "Inconclusive"):
        R["verify_" + (verdict or "blank")] = ("verify_claim", {"ok": True, "message": "", "data": {
            "verdict": verdict, "reason": "hold does not overlap" if verdict == "refuted" else ""}})
    R["challenge"] = ("challenge_conclusion", {"ok": True, "message": "Conclusion challenged",
                                               "data": {"status": "failed", "summary": "contradicted by tick"}})
    R["planner"] = ("plan_investigation", {"ok": True, "message": "Plan ready", "data": {
        "steps": [{"id": "s1", "label": "Investigate"}], "mermaid": "graph TD\nP-->Q", "confidence": "Medium"}})
    R["planner_nomsg"] = ("rank_root_causes", {"ok": True, "data": {"ranked": []}})
    R["planner_pattern"] = ("mystery3", {"ok": True, "message": "pattern found", "data": {"pattern": "bounce"}})
    R["next_steps"] = ("assess_evidence_sufficiency", {"ok": True, "message": "Need more", "data": {
        "limit": 2, "stop_reason": "  ",
        "steps": [{"prompt": "Verify hold", "kind": "Verify", "label": "", "reason": "gap"},
                  {"prompt": "verify HOLD", "kind": "x"},
                  {"prompt": "Compare traces A and B in scope", "kind": "compare"},
                  {"prompt": "Third", "kind": "follow-up"}]}})
    R["next_steps_stop"] = ("assess_evidence_sufficiency", {"ok": True, "data": {
        "steps": [{"kind": "statistics"}], "stop_reason": "Evidence is sufficient"}})
    R["fail"] = ("investigate", {"ok": False, "message": "boom"})
    R["empty"] = ("investigate", {"ok": True})
    R["empty_steps"] = ("cluster_findings", {"ok": True, "data": {"steps": []}})
    R["not_dict"] = ("investigate", ["x"])
    R["status_failed"] = ("summarize_investigation_context", {"ok": True, "status": "failed",
                                                              "message": "partial", "error": "",
                                                              "data": {"evidence_score": 55}})
    R["error_field"] = ("score_investigation", {"ok": True, "error": "bad", "message": "scored",
                                                "data": {"evidence_score": True}})
    R["hk_only"] = ("investigate", {"ok": True, "data": {"finding": {"title": "HK", "task": "Low[266]",
                                                                     "migrations": 30},
                                                         "historical_knowledge": {"message": "Within historical range",
                                                                                  "flags": []}}})
    R["localized_conc"] = ("compare_performance", {"ok": True, "data": {
        "primary": {"label": I.EVIDENCE_PANEL_LABELS[LANGS[1]].get("critical_path", "Critical path") + ": X[1]"},
        "checks": [{"label": "c", "status": I.EVIDENCE_PANEL_LABELS[LANGS[3]].get("low", "low")}]}})
    return R


def synthetic_scenarios():
    R = synthetic_results()
    ctx_a = {"findings": F_A, "findings_text": "Findings:\n- CS[22] blocked\n- Low[266] migrates\nTask[3] ok",
             "cursors": [5000.0, 1000.0]}
    scen = []
    iso = []
    for key, (name, res) in R.items():
        iso += [{"op": "tool", "name": name, "result": res}, {"op": "sns"}, {"op": "linkify", "text": REPLY_IDS},
                {"op": "attach", "text": REPLY_OUT}, {"op": "pin"}, {"op": "final", "text": ""}, {"op": "clear"}]
    scen.append({"name": "isolated", "lang": "English", "ctx": ctx_a, "events": iso})
    order = ["interpret", "investigate_rich", "correlate", "path", "search", "inversion", "compare",
             "validate_VALIDATED", "verify_refuted", "planner", "next_steps", "status_failed", "error_field",
             "investigate_toplevel", "validate_DISPROVED", "challenge", "search_top", "path", "correlate",
             "planner_pattern", "next_steps_stop", "hk_only", "localized_conc", "fail", "empty"]
    for li, lg in enumerate(LANGS):
        evs = [{"op": "sns"}, {"op": "finalize", "text": REPLY_PLAIN}]
        for k, key in enumerate(order):
            name, res = R[key]
            evs.append({"op": "tool", "name": name, "result": res})
            if k % 5 == 2:
                evs.append({"op": "finalize", "text": (REPLY_TAGS, REPLY_IDS, REPLY_CRLF, REPLY_SEP)[k % 4]})
            if k == 9:
                evs += [{"op": "final", "text": REPLY_OUT}, {"op": "ctx", "tabs": 2}]
            if k == 14:
                evs += [{"op": "add_finding", "finding": F_A[1]}, {"op": "lang", "lang": LANGS[(li + 1) % len(LANGS)]},
                        {"op": "ctx", "cursors": []}]
        evs += [{"op": "linkify", "text": REPLY_SEP}, {"op": "final", "text": "  "},
                {"op": "err", "msg": "Model returned an EMPTY assistant message"},
                {"op": "err", "msg": "HTTP 401"}, {"op": "lang", "lang": lg}, {"op": "sns"}, {"op": "pin"},
                {"op": "clear"}, {"op": "err", "msg": "after clear"}, {"op": "sns"},
                {"op": "add_finding", "finding": "junk"}, {"op": "add_finding", "finding": F_A[0]},
                {"op": "add_finding", "finding": F_A[0]}, {"op": "add_finding", "finding": F_B[0]},
                {"op": "finalize", "text": REPLY_TAGS}]
        scen.append({"name": f"flow-{lg}", "lang": lg, "ctx": ctx_a, "events": evs})
    # No case, no findings: text only / prose payload / attach-created payload.
    scen.append({"name": "bare", "lang": "English", "events": [
        {"op": "finalize", "text": REPLY_PLAIN}, {"op": "linkify", "text": REPLY_PLAIN},
        {"op": "linkify", "text": "   "}, {"op": "sns"}, {"op": "final", "text": ""},
        {"op": "err", "msg": "boom"}, {"op": "finalize", "text": REPLY_TAGS},
        {"op": "finalize", "text": REPLY_CRLF}, {"op": "pin"}, {"op": "clear"},
        {"op": "attach", "text": REPLY_OUT}, {"op": "pin"}, {"op": "final", "text": REPLY_PLAIN},
        {"op": "clear"}, {"op": "final", "text": REPLY_PLAIN},
        {"op": "interpret", "query": "tell me more"}, {"op": "interpret", "query": ""},
    ]})
    # Findings only (remaining findings drive next steps).
    for lg in (LANGS[0], LANGS[2], LANGS[5]):
        scen.append({"name": f"findings-{lg}", "lang": lg, "ctx": {"findings": F_A}, "events": [
            {"op": "finalize", "text": REPLY_PLAIN}, {"op": "finalize", "text": REPLY_IDS},
            {"op": "ctx", "findings": F_B, "tabs": 3}, {"op": "finalize", "text": REPLY_TAGS},
            {"op": "finalize", "text": REPLY_FOLD}, {"op": "linkify", "text": REPLY_FOLD},
            {"op": "tool", "name": "investigate", "result": R["investigate_min"][1]},
            {"op": "final", "text": REPLY_IDS}, {"op": "ctx", "findings": []},
            {"op": "final", "text": REPLY_TAGS}, {"op": "ctx", "findings": F_A, "cursors": [1300, 1100, None, "x"]},
            {"op": "attach", "text": REPLY_OUT}, {"op": "ctx", "cursors": [1300.0, 1100]},
            {"op": "attach", "text": REPLY_OUT}, {"op": "interpret", "query": "compare before and after"},
            {"op": "interpret", "query": "optimise the pinning"}, {"op": "interpret", "query": "write a report"},
            {"op": "interpret", "query": "what is this?"}, {"op": "pin"}]})
    # Experiment applies to managed hypotheses; merges keep timed evidence.
    scen.append({"name": "experiments", "lang": "English", "ctx": ctx_a, "events": [
        {"op": "tool", "name": "investigate", "result": R["investigate_rich"][1]},
        {"op": "tool", "name": "validate_experiment", "result": R["validate_VALIDATED"][1]},
        {"op": "tool", "name": "validate_experiment", "result": R["validate_DISPROVED"][1]},
        {"op": "tool", "name": "plan_investigation", "result": R["planner"][1]},
        {"op": "tool", "name": "verify_claim", "result": R["verify_Inconclusive"][1]},
        {"op": "attach", "text": REPLY_OUT},
        {"op": "tool", "name": "rank_root_causes", "result": R["planner_nomsg"][1]},
        {"op": "tool", "name": "rank_root_causes", "result": R["planner_nomsg"][1]},
        {"op": "tool", "name": "rank_root_causes", "result": R["planner_nomsg"][1]},
        {"op": "final", "text": REPLY_TAGS}, {"op": "clear"},
        {"op": "tool", "name": "validate_experiment", "result": R["validate_PARTIALLY VALIDATED"][1]},
        {"op": "tool", "name": "validate_experiment", "result": R["validate_INCONCLUSIVE"][1]},
        {"op": "tool", "name": "mystery2", "result": R["validate_by_data"][1]},
        {"op": "pin"}]})
    scen += knowledge_scenarios(R, ctx_a)
    return scen


def knowledge_scenarios(R, ctx):
    """"Save to knowledge": saving, naming, replacing, and matching later findings.

    A finding reaches the panel in a tool result, as `investigate` returns it.
    The next result names none, which must keep the match.
    """
    tool = {"op": "tool", "name": "investigate", "result": {"ok": True, "data": {"conclusion": "Seen again"}}}

    def named(finding):
        data = {"finding": finding, "historical_knowledge": C.historical_knowledge_for_finding(finding)}
        return {"op": "tool", "name": "investigate", "result": {"ok": True, "data": data}}

    def look(finding):
        return [{"op": "clear"}, named(finding), tool, {"op": "share"}]

    out = []
    added = [ev for f in F_A[:3] for ev in ({"op": "clear"}, {"op": "add_finding", "finding": f}, tool)]
    swapped = [{"op": "clear"}] + [named(f) for f in F_A[:6] + F_B] + [{"op": "share"}]
    seen = [ev for f in F_A[:6] + F_B for ev in look(f)] + added + swapped
    saves = []
    for name in (None, "", "  ", " Bus lock ", "匯流排鎖定"):
        for ev in (look(F_A[0]), look(F_A[1]), look(F_B[2]), look(F_B[3])[1:],
                   [{"op": "tool", "name": "investigate", "result": R["investigate_rich"][1]}]):
            saves += ev + [{"op": "save", "name": name}]
    out.append({"name": "knowledge-save", "lang": "English", "ctx": ctx, "events": [{"op": "save", "name": ""}] + saves + seen})
    # Nothing but a suspected finding, and a conclusion of spaces.
    out.append({"name": "knowledge-case", "lang": "English", "ctx": ctx, "events": [
        {"op": "add_finding", "finding": F_A[1]}, {"op": "save", "name": "one"},
        {"op": "tool", "name": "investigate", "result": {"ok": True, "data": {"conclusion": "   ", "finding": F_A[0]}}},
        {"op": "save", "name": ""}, {"op": "clear"}, {"op": "save", "name": ""}]})
    stores = {
        "odd": "not json", "object": '{"task": "CS[22]"}', "empty": "[]",
        "fields": [{"task": "cs[22] ", "previous_issue": "Old wait", "known_fix": "Shorten it", "last_occurrence": "v1.2"}],
        "title": [{"title": "Load imbalance", "build": "b7"}, 5, {}, {"task": " ", "issue": None}],
        "words": [{"issue": "Any", "keywords": ["", None, 0, "MIGRA", "zzz"], "metrics": {"migrations": 12, "migration_rate": "0.25", "blocking": 3, "wcet": "x"}}],
        "allwords": [{"issue": "Any", "keywords": ["", None, 0, "MIGRA"], "build": "typical"}],
        "ranked": [{"task": f.get("task"), "issue": f.get("title"), "keywords": (f.get("title") or "").lower().split()[:2], "build": f"b{i}"}
                   for i, f in enumerate(F_A[:6] + F_B + F_A[:2]) if f.get("title")],
        "zero": [{"task": "Low[266]", "issue": "Zero", "metrics": {"migrations": 0, "migration_rate": 1.75}}],
        "loose": [{"task": "Low[266]", "issue": "Loose", "fix": "Pin it", "build": "v9", "migrations": "4", "migration_rate": 7}],
        "greek": [{"task": "σ[1]", "issue": "Größe"}, {"task": "", "issue": "strasse"}],
        "string": [{"issue": "Letters", "keywords": "qz"}, {"task": 7, "issue": 1.5}],
    }
    for key, st in stores.items():
        raw = st if isinstance(st, str) else json.dumps(st)
        out.append({"name": f"knowledge-{key}", "lang": LANGS[len(out) % len(LANGS)], "ctx": ctx, "knowledge": raw,
                    "events": seen + [{"op": "save", "name": "x"}]})
    return out


def pure_checks(fsets):
    out = []
    for q in ["", "  ", "Why is it slow?", "tell me more", "More details.", "and then?", "continue.",
              "please continue", "x Investigation scope: y Interpreted as z", "Investigation scope: only",
              "GO ON", "keep going!", "explain more"]:
        for already in (False, True):
            for conv in (False, True):
                out.append({"fn": "should_confirm", "args": {"query": q, "already": already, "has_conv": conv},
                            "expect": C.should_confirm_interpreted_query(q, already_interpreted=already,
                                                                         has_conversation=conv)})
    for m in ["", "Empty assistant message", "x EMPTY ASSISTANT MESSAGE y", "empty assistant", "HTTP 500"]:
        out.append({"fn": "is_empty_err", "args": {"msg": m}, "expect": T.is_empty_assistant_message_error(m)})
    for n in list(I.EVIDENCE_PANEL_TOOLS) + ["", "zoom_to_range", "Investigate", "query_raw_metric"]:
        out.append({"fn": "is_evidence_tool", "args": {"name": n}, "expect": n in I.EVIDENCE_PANEL_TOOLS})
    for q in ["", "Why is CS[22] slow?", "compare A vs B", "optimize pin", "write a report", "explain",
              "migration thrash with mutex lock", "blocking latency on cs[22]", "WCET spike High[268]",
              "nothing at all", "triage invert"]:
        for fs in (F_A, F_B, []):
            for lo, hi in ((None, None), (1.0, 2.5), (5, None)):
                data = C.interpret_investigation_query(q, findings=jr(fs), cursor_lo=lo, cursor_hi=hi)
                out.append({"fn": "interpret", "args": {"query": q, "fi": fsets.ref(jr(fs)), "lo": lo, "hi": hi},
                            "expect": dumps(data)})
    for it in [{}, {"interpreted_question": "Q", "mode": "quick", "scope": ["a", "", "b"], "finding_id": " f1 "},
               {"question": "Alt", "kind": "compare", "scope": "xy"}, {"scope": []}, None, "junk"]:
        out.append({"fn": "run_prompt", "args": {"interpreted": it}, "expect": C.interpreted_run_prompt(it)})
    odd = [None, [], "x", {}, {"conclusion": "Correlation 0.5"}, {"confidence": "High", "evidence": "abc"},
           {"evidence": [{"time": 1}], "evidence_quality": {"band": "insufficient"}, "confidence": "high"},
           {"conclusion": "x", "checks": [{"status": "absent"}], "coverage": {"percent": "85", "bar": "b",
                                                                              "claims": 0}},
           {"conclusion": "y", "coverage": {"percent": 50, "directly_observed": "3/7", "timeline_verified": 2,
                                            "metric_verified": "1/2", "unverified_assumptions": "n/a"}},
           {"conclusion": "z", "validation": {"ok": False, "unverified": 0, "issues": [{"kind": "k"}, "x"],
                                              "flags": ["f1"]}, "cost": " c "},
           {"tool_usage": {"calls": [{"name": "a"}, {"name": "a", "ok": False}, {"name": "b", "category": "Viewer",
                                                                                 "brief": " br "}, {"name": ""}]}},
           {"next_steps": [], "stop_reason": "done"}, {"next_steps": None, "falsify": {"next_check": "nc"}},
           {"interpreted": {"scope": ["custom scope"]}}, {"experiment": {"result": "weird", "verdict": ""}},
           {"falsify": {"supporting": ["s1", "", "s2"], "contradictions": ["c1"], "would_disprove": ["d1"]}},
           {"confidence_evolution": "a\n\n b \r\nc", "root_cause_chain": [{"label": "r", "time": 2.0}],
            "hypotheses": [{"hypothesis": "h (x) [y]\nz"}]},
           {"historical_knowledge": {"flags": ["only flag"], "typical": {"wcet": 1.5}, "current": {"blocking": 2}}}]
    for lg in LANGS + ["Klingon", ""]:
        for d in odd:
            out.append({"fn": "markdown", "args": {"data": jr(d), "lang": lg},
                        "expect": I.format_evidence_panel_markdown(jr(d), lg)})
    for p in [None, {}, {"investigation_case": {"goal": "G", "hypotheses": [{"hypothesis": "h", "status": "s"}],
                                                "tools_executed": ["a", " ", "b"]}},
              {"finding": {"id": "fid", "evidence": [{"time": 1.5, "label": ""}, {"time": None}, {"time": "  "}]},
               "evidence_chain": "c" * 300, "evidence_quality": {"band": " Strong "}},
              {"evidence": [{"time": k, "label": f"e{k}"} for k in range(6)], "hypotheses": [{"id": "x"}] * 12}]:
        out.append({"fn": "summary", "args": {"payload": jr(p)}, "expect": C.investigation_context_summary(jr(p))})
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace", nargs="?")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    ap.add_argument("--synthetic", action="store_true")
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    from PySide6.QtWidgets import QApplication
    app = QApplication.instance() or QApplication(sys.argv)
    fsets = FindingSets()
    info = {}
    pure = []
    if args.synthetic:
        scens = synthetic_scenarios()
        pure = pure_checks(fsets)
    else:
        scens, info = trace_scenarios(args.trace, args.lo, args.hi)
    out_scens = [run_scenario(app, sc, fsets) for sc in scens]
    doc = {"trace": args.trace, "lo": args.lo, "hi": args.hi, "info": info,
           "findings_sets": fsets.sets, "scenarios": out_scens, "pure": pure}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(doc, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
