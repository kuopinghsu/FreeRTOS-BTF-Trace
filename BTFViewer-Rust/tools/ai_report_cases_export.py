"""Tool-card, conversation, report-builder and whole-export cases of the AI
report parity corpus (see tools/ai_report_cases.py).

Imported after ai_report_dump.py has set up the Python app, so realistic
Evidence text comes from the app's own `format_evidence_panel_markdown`.
"""
import copy
import os

from ai_report_cases_md import MD, NOTEBOOK_PROPOSAL, PROPOSALS

CLOCK = "2026-03-04T05:06:07.089010"
CLOCK0 = "2026-12-31T23:59:59"

# ---------------------------------------------------------------------------
# Tool cards
# ---------------------------------------------------------------------------


def tool(name, status=None, args=None, **kw):
    t = {"id": kw.pop("id", f"call_{name}"), "name": name}
    if args is not None:
        t["arguments"] = args
    if status is not None:
        t["status"] = status
    t.update(kw)
    return t


CURS = {"timestamps": [1200, 345678.5]}
TOOLSETS = {
    "empty": [],
    "one_pending": [tool("set_cursors", "pending", CURS)],
    "one_no_status": [tool("zoom_to_range", None, {"start": 1, "end": 2})],
    "one_applied": [tool("highlight_task", "applied", {"task": "Low[266]"}, result="Highlighted Low[266]")],
    "one_failed": [tool("set_cursors", "failed", {"timestamps": []}, result="  need two timestamps <b> & more  ")],
    "one_failed_error": [tool("set_view_mode", "failed", {"mode": "x"}, error="validation: bad \"mode\" & wrong")],
    "one_failed_both": [tool("add_annotation", "failed", {"time": 5, "note": "n"}, result="result wins", error="error loses")],
    "one_failed_nodetail": [tool("reset_view", "failed", {}, result="   ", error="")],
    "one_skipped": [tool("clear_marks", "skipped", {}, result="User declined to apply this GUI action.")],
    "one_undone": [tool("set_cursors", "undone", CURS, result="Set 2 cursors")],
    "two_pending": [tool("set_cursors", "pending", CURS), tool("zoom_to_range", "pending", {"start": 0, "end": 99.5})],
    "two_no_status": [tool("set_cursors", None, CURS), tool("highlight_task", None, {"task": "T"})],
    "inherit_status": [tool("set_cursors", None, CURS), tool("highlight_task", "applied", {"task": "T"})],
    "inherit_failed": [tool("set_cursors", None, CURS, result="inherited failure text"), tool("x", "failed", None, error="e2")],
    "pending_then_done": [tool("a", "pending"), tool("b", "applied"), tool("c", "failed", result="why")],
    "pending_skipped": [tool("set_cursors", "pending", CURS), tool("reset_view", "skipped"), tool("clear_marks", "applied")],
    "pending_applied": [tool("set_cursors", "pending", CURS), tool("reset_view", "applied"), tool("clear_marks", "undone")],
    "all_statuses": [
        tool("set_cursors", "pending", CURS), tool("zoom_to_range", "applied", {"start": 1, "end": 2}, result="ok"),
        tool("highlight_task", "failed", {"task": "<Nope>"}, result="No such task: <Nope>"),
        tool("clear_marks", "skipped", {}), tool("reset_view", "undone", {}),
    ],
    "resolved_mixed": [
        tool("investigate", "applied", {"goal": "why is High[268] late?"}, result="3 findings"),
        tool("query_raw_metric", "failed", {"metric": "wcet", "task": "Low[266]"}, result="unknown metric"),
        tool("verify_claim", "failed", {"claim": "x"}, error="  inconclusive  "),
        tool("export_report", "skipped", {"format": "html"}),
        tool("export_investigation", "undone", {"finding_id": "f1"}),
        tool("open_statistics_section", "applied", {"section": "wcet"}),
    ],
    "non_dicts": ["junk", 5, None, tool("set_cursors", "applied", CURS), ["list"]],
    "only_non_dicts": ["junk", 5, None],
    "args_shapes": [
        tool("set_cursors", "pending", None), tool("set_cursors", "pending", ["not", "a", "dict"]),
        tool("zoom_to_range", "pending", "text"),
        tool("custom_tool", "pending", {
            "none": None, "empty": "", "zero": 0, "false": False, "true": True, "float": 1.5, "whole": 2.0, "neg": -0.25,
            "big": 12345678901234567890, "exp": 1e-7, "list": [1, "two", None, [3.0, {"k": "v"}], True],
            "dict": {"a": [1, 2], "é": "ü", "n": None, "t": True}, "html": "<b>&\"'", "sp": "  spaced  ", "uni": "低優先權",
            "empty_list": [], "empty_dict": {},
        }),
    ],
    "names": [
        tool("", "applied"), tool("unknown_tool_name", "applied", {"x": 1}), tool("<script>", "applied"),
        tool("detect_anomalies", "applied"), tool("correlate_events", "applied", {"a": "x", "b": "y"}),
        tool("generate_report", "applied", {"report_type": "root_cause"}), tool("what_if", "applied", {"change": "raise prio"}),
        tool("open_corridor_inspector", "applied", {"start": 1, "end": 2}), tool("bookmark_finding", "applied", {"finding_id": "f1"}),
        tool("search_timeline", "applied", {"query": "mutex", "mode": "contains"}),
    ],
    "status_types": [tool("a", 5), tool("b", True), tool("c", "Applied"), tool("d", " pending "), tool("e", ""), tool("f", 0)],
    "status_types_first": [tool("a", "PENDING"), tool("b", "applied")],
    "failed_many": [tool(f"t{i}", "failed", {"i": i}, result=f"reason {i} <{i}>") for i in range(4)],
    "no_name_keys": [{"status": "applied"}, {"arguments": {"a": 1}}, {}],
}


def calls_summary(tools):
    tl = [t for t in tools if isinstance(t, dict)]
    failed = sum(1 for t in tl if str(t.get("status") or "") == "failed")
    base = f"Tool calls · {len(tl)}"
    return f"{base} · {failed} failed" if failed else base


def batch_summary(tools, batch_id):
    tl = [t for t in tools if isinstance(t, dict)]
    noun = f"{len(tl)} tool" if len(tl) == 1 else f"{len(tl)} tools"
    if batch_id and any(str(t.get("status") or "pending") == "pending" for t in tl):
        return f"{noun} — review, then Apply"
    failed = sum(1 for t in tl if str(t.get("status") or "") == "failed")
    if failed:
        return f"{noun} · {failed} failed"
    if any(str(t.get("status") or "") == "skipped" for t in tl):
        return f"{noun} · skipped"
    return f"{noun} · done"


LONG41 = "低" + "c" * 40
ARGS_FULL = {
    "timestamps": [1200, 345678.5, 7.25], "start_time": 100, "end_time": 2500.5, "task_name_or_id": "Low[266]",
    "mode": "task", "orientation": "vertical", "core_from": "0", "core_to": "2", "section": "wcet", "note": " note <text> ",
    "time": 1234.5, "task": "High[268]", "metric": "wcet", "format": "CSV", "what": "cursors", "query": "mutex \"take\"",
    "tab_a": 2, "tab_b": 3, "finding_id": "f-mutex", "depth": 3, "limit": 7, "timestamp": 3087194, "report_type": "root_cause",
    "tasks": [{"task": "A"}, {"task": "B"}], "kind": "root-cause", "change": "raise Low[266] priority", "level": "executive",
    "question": "why is High late?", "hypothesis_id": "h1", "status": "supported", "task_a": "A[1]", "task_b": "B[2]",
}
ARGS_ODD = {
    "timestamps": ["1200", " 3.5e3 ", [7], None, True, "abc", [1, 2], 1e21, 0.1, 1234567.5, -0.0, 1e-7, "", [], ["x"], [[["5"]]]],
    "start_time": "abc", "end_time": None, "task_name_or_id": 5, "mode": 0, "orientation": None, "core_from": 0, "core_to": 3,
    "section_id": "cpu load", "note": None, "time": "12.5", "task": ["T", 1], "metric": "WCET-ms", "format": " ", "what": "",
    "query": "q" * 41, "tab_a": "", "tab_b": " b ", "finding_id": 7, "depth": "3", "limit": None, "timestamp": "5000",
    "report_type": "", "tasks": "abc", "kind": "", "change": LONG41, "level": "", "question": "  " + LONG41 + "  ",
    "hypothesis_id": 0, "status": "", "task_a": None, "task_b": " B ",
}
ARGS_BLANK = {k: "  " for k in ARGS_FULL}
ARGS_BY_TOOL = {
    "set_cursors": [{"timestamps": v} for v in (
        [], "1,2", 5, {"a": 1}, list(range(10)), [1e21, 1e22, 123456789012345.0, 0.000125, -3.5, 2.0], [True, False, None],
        ["1_000", "inf", "-Infinity", "nan", " 7 ", "0x10", "1e400", "١٢", "+.5e1", "5."], [[1], [2, 3], [[4]], ["6"], [None], [True]])],
    "zoom_to_range": [{"start_time": a, "end_time": b} for a, b in (
        ("100", "2e3"), (None, 5), ([1], 2), (True, False), (1e21, 1e22), ("1_0", "  7  "), ("inf", "nan"), ("-Infinity", "1e400"),
        (0.1, 1234567.5), (-0.0, 0), ("", "5"), ("١٢", "３"), (5, "x"))] + [{"start_time": 5}, {"end_time": 5}],
    "highlight_task": [{"task_name_or_id": v} for v in ("", " Low[266] ", 0, 268, None, ["a"], "<b>&")],
    "set_view_mode": [{"mode": "core"}, {"orientation": "horizontal"}, {"mode": " ", "orientation": " h "}, {"mode": 5, "orientation": 0}],
    "open_corridor_inspector": [{"core_from": a, "core_to": b} for a, b in (("0", "1"), (0, 1), (1, 2), ("", "2"), (" Core 1 ", " Core 2 "))],
    "add_annotation": [{"time": v, "note": n} for v, n in (
        (1234.5, "note"), ("12.5", None), (None, "n"), ("abc", ""), ([5], "list time"), (True, 5), ("1_0", " x "), ("nan", "n"),
        ("inf", "n"), (1e21, "n"), (0.1, "n"), (" 7 ", "n"))] + [{"note": "no time"}, {"time": 5}],
    "bookmark_finding": [{"time": v, "kind": k} for v, k in (
        (1234.5, "evidence"), ("12.5", None), (None, " root_cause "), ("abc", ""), ([5], 7), (False, "k"), ("nan", "k"))],
    "find_critical_path": [{"task": "T", "timestamp": v} for v in (None, 5000, "5000", [3087194], "abc", [1, 2], True, 0, 1.5,
                                                                    {"a": 1}, "", " 12 ", 1e21, "nan")] + [{"timestamp": 5}],
    "investigate": [{"depth": v} for v in (None, "3", 2.5, [1], True, 0, 2.0, 1e21, {"a": 1})] + [{"finding_id": "  "}],
    "detect_anomalies": [{"limit": v} for v in (None, 3, "x", 2.0, 0, False, [1, "a", None], 1e-7)],
    "optimize": [{"limit": v} for v in (None, 3, "x", 2.0)],
    "optimize_experiment": [{"task": "T", "limit": 2.5}, {"task": " ", "limit": None}, {"limit": "three"}],
    "check_budget": [{"tasks": v} for v in ([], [1, 2, 3], "abc", None, {"a": 1}, [{"task": "A"}], [[]])],
    "generate_report": [{"report_type": v} for v in (None, "", "root_cause", 5, " spaced ", ["a"], 2.0, True)],
    "query_raw_metric": [{"task": a, "metric": b} for a, b in (
        ("", None), ("Low[266]", "wcet"), ("T", "WCET-ms"), ("T", "unknown metric"), ("T", 5), (" ", " response time "),
        ("T", "Response-Time"), ("T", "cpu load"), ("T", ""), (5, ["m"]), ("T", "execution_time"), ("T", "jitter"))],
    "export_report": [{"format": v} for v in (None, "CSV", " ", 5, "pdf", " Html ", "İ")],
    "clear_marks": [{"what": v} for v in (None, "", " cursors ", 0, "ALL", 5)],
    "search_timeline": [{"query": q, "mode": m} for q, m in (
        ("mutex \"take\"", "regex"), ("back\\slash", ""), ("new\nline\ttab", None), ("é 低 🚀 \u2028 \x01 \x7f", " exact "),
        ("q" * 40, "contains"), ("q" * 41, 5), ("低" * 41, "m"), ("  padded  ", "m"), (None, None), (5, "m"), ("</script>", "m"))],
    "trigger_compare": [{"tab_a": a, "tab_b": b} for a, b in (("", ""), (0, 1), (2, 3), (" a ", " b "), (None, 0), (1.0, 2.5))],
    "what_if": [{"change": v} for v in (None, "", "c" * 40, "c" * 41, LONG41, "  " + "c" * 40 + "  ", 5)],
    "compare_tasks": [{"task_a": a, "task_b": b} for a, b in ((None, None), ("A", ""), (" ", " B "), (1, 2))],
    "explain_finding": [{"finding_id": a, "level": b} for a, b in ((None, None), ("f1", "executive"), (" ", " "), (3, 4))],
    "interpret_query": [{"question": v} for v in (None, "", "why \"late\"?", "q" * 40, "q" * 41, LONG41, " \n ", 5)],
    "manage_hypotheses": [{"hypothesis_id": a, "status": b} for a, b in ((None, None), ("h1", "rejected"), (" ", " "), (2, 3))],
    "recommend_experiments": [{"finding_id": "f"}, {"task": "T"}, {"finding_id": " ", "task": " T "}, {"finding_id": 0, "task": 0}],
    "find_related_findings": [{"finding_id": "f"}, {"task": "T"}, {"metric": "wcet"}, {"finding_id": " ", "task": " ", "metric": " m "},
                              {"metric": 5}],
    "baseline_score": [{"task": "T"}, {"task": " "}, {"task": 5}],
    "detect_priority_inversion": [{"task": "T"}, {"task": " "}, {"task": None}],
    "investigation_replay": [{"finding_id": "f"}, {"finding_id": " "}, {"finding_id": 5}],
    "correlate_events": [{"task": "T"}, {"task": " "}, {"task": 5}, {"task": None}],
    "export_investigation": [{"finding_id": "f", "format": "json"}],
    "no_such_tool": [{"a": 1}],
    "": [{}],
    "__dunder__name_": [{}],
}


def tool_label_cases(env):
    """One card per tool name and argument shape: the card's title line
    (`format_tool_action_label`) and its `key=value` line."""
    from btf_viewer_pkg import ai_tools as T
    from btf_viewer_pkg import config as C

    names = sorted({v for k, v in vars(T).items() if k.startswith("AI_TOOL_") and isinstance(v, str)})
    assert len(names) > 50, names
    by_tool = {k: list(v) for k, v in ARGS_BY_TOOL.items()}
    sections = []
    for sid in list(C.STATS_PINNABLE_SECTIONS)[:6]:
        title = C.STATS_SECTION_TITLES.get(sid, sid)
        sections += [sid, sid.upper(), sid.replace("_", " "), sid.replace("_", "-"), title, title.lower(), title.upper(),
                     "btfstats:section/" + sid, "stats-section:" + sid + "/", "BTFSTATS:SECTION/ " + sid + " /", " " + sid + " "]
    sections += ["nonsense section", "cat:timing", "", 5, None, "wcet", "load", "ready", "Ready-Gap (Starvation)", "cpu", "İ"]
    by_tool[T.AI_TOOL_OPEN_STATS_SECTION] = (
        [{"section": s} for s in sections] + [{"section_id": s} for s in sections[:5]]
        + [{"section": "", "section_id": "wcet"}, {"section": "x", "section_id": "wcet"}])
    for name in names + [n for n in by_tool if n not in names]:
        argsets = [None, {}, ARGS_FULL, ARGS_ODD, ARGS_BLANK] + by_tool.get(name, [])
        for i, args in enumerate(argsets):
            yield {"id": f"label/{name or 'empty'}/{i}", "kind": "tool_cards",
                   "in": {"tools": [tool(name, "pending" if i % 2 else "applied", args)], "batch_id": "b" if i % 3 == 0 else "",
                          "light": i % 2 == 0, "open_folds": None}}


def tool_card_cases(env):
    yield from tool_label_cases(env)
    fold_id = env["fold_id"]
    for name, tools in TOOLSETS.items():
        for bname, batch in (("nobatch", ""), ("batch", "batch-7"), ("oddbatch", "b\"<&>'/ é")):
            # Every fold id this card could have, so the "expanded" branch runs.
            ids = [fold_id(s, batch or s) for s in (calls_summary(tools), batch_summary(tools, batch))]
            for vname, light, folds in (("light", True, None), ("dark", False, None), ("dark-open", False, ids),
                                        ("light-open", True, ids), ("dark-other", False, ["nope"])):
                if bname == "oddbatch" and vname not in ("light", "dark-open"):
                    continue
                yield {"id": f"cards/{name}/{bname}/{vname}", "kind": "tool_cards",
                       "in": {"tools": tools, "batch_id": batch, "light": light, "open_folds": folds}}


# ---------------------------------------------------------------------------
# Conversations (entries as the panel holds them: dicts or (role, text) pairs)
# ---------------------------------------------------------------------------

EVIDENCE_PAYLOADS = {
    "rich": {
        "conclusion": "Low[266] holds mutex_a across a 12.5 ms critical section, blocking High[268] on Core 1.",
        "confidence": "High",
        "evidence_chain": "Low[266] takes mutex_a → preempted by Mid[267] → High[268] waits <12.5 ms> & misses its deadline",
        "evidence_quality": {"band": "strong", "score": 0.9,
                             "flags": {"direct_evidence": True, "timeline_correlation": False, "metric_correlation": None}},
        "evidence": [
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
            {"label": "Low[266] mutex hold Duration = 12.5 on core-2", "time": 1234.5678},
            {"label": "late <b>event</b> & \"quoted\"", "time": 345678.5, "task": "", "core": "  "},
            {"label": "span in window", "start": 1300, "stop": 1300.0004},
            {"label": "span crossing window edge", "start": 1000, "stop": 1250, "duration": None},
            {"label": "no times at all c7 Task.A-b[3]"},
            {"label": "gap only", "gap": "2.5", "time": 2000},
            {"label": "duration zero dur = 0", "time": 2500, "duration": 0},
            {"label": "negative", "time": -5, "duration": -1},
        ],
        "checks": [
            {"label": "Blocking chain", "status": "Observed", "detail": "Low[266] → High[268] at jump:1234.5"},
            {"metric": "wcet", "status": "", "detail": ""},
            {"label": "", "metric": "", "status": None},
            {"label": "Long detail", "status": "Not observed", "detail": "d" * 200},
            "junk",
            {"label": "<i>html</i> & more", "status": 5, "detail": ["a", 1]},
        ],
        "validation": {"ok": True, "status": "confirmed"},
        "falsify": {"next_check": "  Re-run with priority inheritance enabled and compare jump:1234.5  "},
        "hypotheses": [{"id": "h1", "hypothesis": "Mutex contention", "status": "supported", "why": "hold overlaps"}],
    },
    "strong_invalid": {"conclusion": "Looks strong but verify_claim failed", "evidence_quality": {"band": "Strong"},
                       "evidence": [{"label": "e", "time": 1}], "validation": {"ok": False}},
    "strong_flag_only": {"conclusion": "flag only", "evidence_quality": {"band": "strong", "flags": {"direct_evidence": 1}}},
    "medium": {"conclusion": "Correlated only", "evidence_quality": {"band": "medium-high", "flags": {"x": 1}},
               "evidence": [{"label": "Core 2 busy", "time": 1500}]},
    "conf_high": {"conclusion": "High confidence prose", "confidence": " HIGH ", "evidence": [{"label": "ev C3", "start": 5}]},
    "conf_high_invalid": {"conclusion": "c", "confidence": "high", "evidence": [{"label": "ev"}],
                          "validation": {"ok": False}, "evidence_quality": {"band": ""}},
    "conf_high_strong_noflag": {"conclusion": "c", "confidence": "high", "evidence_quality": {"band": "weird"},
                                "evidence": [{"label": "ev"}]},
    "insufficient_band": {"conclusion": "x", "evidence_quality": {"band": " Insufficient "}, "evidence": [{"label": "e"}]},
    "nothing": {"confidence": "low"},
    "not_observed": {"conclusion": "Nothing found", "checks": [{"label": "a", "status": "Not observed"}, {"label": "b", "status": ""},
                                                             {"label": "c", "status": "ABSENT"}, {"label": "d", "status": "none"}]},
    "checks_mixed": {"conclusion": "Some checks", "checks": [{"label": f"check {i}", "status": ["Observed", "not_observed"][i % 2],
                                                              "detail": f"detail {i}"} for i in range(15)]},
    "flags_only": {"conclusion": "Flags", "evidence_quality": {"band": "low", "flags": {
        "direct_evidence": False, "timeline_correlation": "partial", "metric_correlation": 1, "other": True}}},
    "flags_missing": {"evidence": [{"label": "only evidence", "time": 1250}], "evidence_quality": {"flags": {"unrelated": 0}}},
    "conclusion_only": {"conclusion": "  Just a conclusion with <html> & \"quotes\"  " + "long " * 60},
    "odd_types": {"conclusion": 12.5, "evidence_chain": ["a", "b"], "evidence_quality": "strong", "checks": "abc",
                  "evidence": {"k": "v"}, "falsify": "text", "validation": [1], "confidence": None},
    "odd_quality": {"conclusion": "c", "evidence_quality": {"band": 5, "flags": [1, 2]}, "falsify": {"next_check": 0},
                    "evidence": [{"label": 5, "task": 7, "core": 3, "time": [1], "start": None, "stop": 5}]},
    "many_evidence": {"conclusion": "Many", "evidence_quality": {"band": "medium"},
                      "evidence": [{"label": f"event {i} on Core {i % 4} dur={i / 8}", "time": 1000 + i * 10} for i in range(90)]},
    "empty": {},
    "flags_true": {"conclusion": "Flags without checks", "evidence_quality": {"band": "strong", "flags": {
        "direct_evidence": True, "timeline_correlation": False, "metric_correlation": None}}},
    "flags_values": {"conclusion": "Flag values", "checks": ["not a dict"], "evidence_quality": {"band": "medium", "flags": {
        "direct_evidence": 0, "timeline_correlation": 2.5, "metric_correlation": ["a", None], "extra": True}}},
    # Spans and durations Python's float() refuses or reads in its own way.
    "bad_spans": {"conclusion": "Odd spans", "evidence": [
        {"label": "start is text", "start": "abc", "stop": 5},
        {"label": "stop is a list dur=2.5", "start": 1300, "stop": [1400]},
        {"label": "both text, duration=7", "start": "x", "stop": "y", "time": 1250},
        {"label": "time is text", "time": "soon"},
        {"label": "time is a dict", "time": {"t": 1}},
        {"label": "bool span", "start": False, "stop": True},
        {"label": "underscores", "start": "1_300", "stop": "1_301.5"},
        {"label": "padded", "start": " 1300 ", "stop": "\t1302\n", "duration": " 4 "},
        {"label": "inf stop", "start": 1300, "stop": "inf"},
        {"label": "nan start", "start": "nan", "stop": 1400},
        {"label": "infinite duration", "time": 1300, "duration": "Infinity"},
        {"label": "nan duration DURATION = 0.5", "time": 1300, "duration": "nan"},
        {"label": "huge duration", "time": 1300, "duration": "1e400"},
        {"label": "exp duration", "time": "1.3e3", "duration": "+2.5E-1"},
        {"label": "arabic digits", "time": "١٣٠٠", "duration": "٢"},
        {"label": "fullwidth digits", "time": "１３００", "gap": "３.５"},
        {"label": "hex", "time": "0x514", "duration": "0x2"},
        {"label": "dots", "time": "1300.", "duration": ".5"},
        {"label": "duration list", "time": 1300, "duration": [3]},
        {"label": "duration bool", "time": 1300, "duration": True},
        {"label": "gap when duration is null", "time": 1300, "duration": None, "gap": 9},
        {"label": "time null, start only", "time": None, "start": 1310},
        {"label": "time missing, start only", "start": 1320},
        {"label": "zero-length span dur = 3", "start": 1300, "stop": 1300},
        {"label": "backwards span Duration=1500", "start": 1400, "stop": 1300},
        {"label": "sub-µs", "time": 1300, "duration": 0.0000004},
        {"label": "just under 1 s", "time": 1300, "duration": 0.9999996},
        {"label": "just under 1000", "time": 1300, "duration": 999.9996},
        {"label": "rounds to even", "time": 1300, "duration": 0.0000025},
        {"label": "big", "time": 1e15, "duration": 123456789.5},
        {"label": "time rounds", "time": 999.9999996},
        {"label": "time half", "time": 1000.5},
        {"label": "time neg", "time": -1234.5},
        {"label": "time tiny", "time": 1e-7},
    ]},
    "many_rejected": {"conclusion": "Mostly outside the cursor window", "evidence_quality": {"band": "medium"},
                      "evidence": [{"label": f"early {i}", "time": i} for i in range(55)]
                      + [{"label": "inside", "time": 1500}]},
}

T_USER ="Why is High[268] late around jump:345678?"
T_ASSIST = (
    "## Finding\n\n**Low[266]** holds `mutex_a` too long — see jump:1234.5 and range:1200/1300.\n\n"
    "| Task | Wait |\n|---|--:|\n| High[268] | 12.5 ms |\n\n"
    "```mermaid\nsequenceDiagram\nparticipant L as Low[266]\nparticipant H as High[268]\nL->>H: blocks jump:1234.5\n"
    "Note over L,H: 12.5 ms\n```\n\n1. Check jump:100\n2. Then [highlight](btfhighlight:Low%5B266%5D)\n"
)


def entry_sets(env):
    from btf_viewer_pkg import ai_investigation as I
    ev_en = I.format_evidence_panel_markdown(copy.deepcopy(EVIDENCE_PAYLOADS["rich"]), "English")
    ev_zh = I.format_evidence_panel_markdown(copy.deepcopy(EVIDENCE_PAYLOADS["rich"]), "Traditional Chinese (繁體中文)")
    ev_small = I.format_evidence_panel_markdown(copy.deepcopy(EVIDENCE_PAYLOADS["medium"]), "English")
    return {
        "empty": [],
        "tuples": [["user", T_USER], ["assistant", T_ASSIST], ["user", "thanks & <bye>\nsecond line jump:7"]],
        "dicts": [
            {"role": "user", "text": T_USER},
            {"role": "assistant", "text": T_ASSIST, "tools": TOOLSETS["all_statuses"], "batch_id": "b1"},
            {"role": "evidence", "text": ev_en},
            {"role": "assistant", "text": "", "tools": TOOLSETS["resolved_mixed"]},
            {"role": "assistant", "content": "Final answer via the content key jump:42.", "turn_complete": True,
             "analysis_elapsed_s": 3.25},
        ],
        "evidence": [["user", "q"], {"role": "evidence", "text": ev_zh}, ["evidence", ev_small],
                     {"role": "evidence", "text": "", "tools": TOOLSETS["one_applied"]}, {"role": "evidence", "text": "  "}],
        "roles": [
            ["user", "u"], ["assistant", "a"], ["evidence", "e"], ["tool", "tool role **md**"], ["system", "sys <x>"],
            ["", "empty role **not md**"], ["USER", "upper role"], {"text": "no role key **md**"}, {"role": "", "text": "empty role in dict"},
            {"role": None, "text": "none role"}, {"role": 5, "text": "number role"}, {"role": "user", "text": None},
            {"role": "assistant", "text": 12.5}, {"role": "assistant", "text": "", "content": "content **wins** when text is empty"},
            {"role": "assistant", "text": ["list", "text"]}, ["assistant", None], ["assistant", 7], ["assistant"],
            ["user", "x", "third item"], {"role": "user", "text": 0, "content": 0},
        ],
        "tools_shapes": [
            {"role": "assistant", "text": "tools is a string", "tools": "abc"},
            {"role": "assistant", "text": "tools is a dict", "tools": {"a": 1}},
            {"role": "assistant", "text": "tools is empty", "tools": []},
            {"role": "assistant", "text": "tools is None", "tools": None},
            {"role": "assistant", "text": "", "tools": "abc"},
            {"role": "assistant", "text": "  ", "tools": TOOLSETS["non_dicts"]},
            {"role": "user", "text": "", "tools": TOOLSETS["one_pending"]},
            {"role": "assistant", "text": "pending pair", "tools": TOOLSETS["two_pending"], "batch_id": "b2"},
            {"role": "assistant", "text": "args shapes", "tools": TOOLSETS["args_shapes"]},
        ],
        "export_noise": [
            ["assistant", "Export HTML report is pending"], ["assistant", "export_report … PENDING"],
            ["assistant", "The export_report tool is pending, and this sentence is long enough to pass eighty characters in total."],
            ["assistant", "export_report done"], ["user", "please Export HTML Report (pending)"],
            {"role": "assistant", "text": "  export html report pending  ", "tools": TOOLSETS["one_applied"]},
            ["assistant", "pending export_report " + "é" * 57], ["assistant", "pending export_report " + "é" * 58],
        ],
        "markdown": [["user", MD["raw_html"]], ["assistant", MD["everything"]], ["assistant", MD["details_nested"]],
                     ["evidence", MD["details"]], ["assistant", NOTEBOOK_PROPOSAL], ["assistant", MD["html_table"]],
                     ["assistant", PROPOSALS["full"]], ["evidence", PROPOSALS["no_ops"]], ["user", PROPOSALS["one_op"]],
                     ["assistant", MD["mermaid_bare"]], ["assistant", "</section>\n<section class=\"report-card\"><h2>x</h2></section>"]],
        "no_assistant": [["user", "only a question"], ["evidence", ev_small]],
        "jumps": [["user", "jump:1"], ["assistant", "see jump:10 and jump:20.5 then jump:10 again"], ["evidence", "jump:99"],
                  {"role": "assistant", "text": "later jump:30, `jump:40`, jump:0.000001 and jump:" + "9" * 30,
                   "tools": [tool("set_cursors", "applied", CURS), tool("zoom_to_range", "failed"), tool("", "applied"),
                             tool("highlight_task", "applied", {"task": "T"}), "junk", {"status": "applied"}]},
                  {"role": "assistant", "text": "", "tools": [tool("investigate", "applied"), tool("export_report", "pending")]},
                  {"role": "evidence", "text": "e", "tools": [tool("verify_claim", "applied")]}],
        "long_conclusion": [["assistant", "first reply"], ["assistant", "  " + "長" * 2500 + " tail  "], ["assistant", "   "],
                            ["user", "last word"]],
        "huge_jump": [["assistant", "at jump:" + "1" * 400 + " and jump:5"]],
    }


LANGS = ["English", "Traditional Chinese (繁體中文)", "Japanese (日本語)", "german", "Klingon", "",
         "Simplified Chinese (简体中文)", "Korean (한국어)", "  english  ", "ENGLISH", "traditional", "TRADITIONAL chinese", "繁體", "繁体字",
         "简体", "simplified", "日本", "japanese please", "한국", "KOREAN", "zh-TW", "ja", "ko", "e", "chinese", "(", "İngilizce",
         "Reply in Korean (한국어) or English", "español", "Deutsch (German)", "French",
         "simplified zh", "简体 zh", "korean lang", "한국 말", "traditional zh", "日本 go", "SIMPLIFIED-ZH"]


def completed_query(i):
    """A query with tools that is over (its narration is hidden), then one that is not."""
    done = {"name": "get_trace_overview", "arguments": {}, "status": "applied", "result": "{\"ok\": true}"}
    failed = {"name": "find_events", "arguments": {"task": "Low[266]"}, "status": "failed", "error": "none"}
    return [
        {"role": "user", "text": "Why is it late?", "turn_complete": True, "analysis_elapsed_s": [28.25, 0.05, 0, 61.35][i % 4]},
        {"role": "assistant", "text": "Let me look.", "tools": [done, failed], "batch_id": "b1"},
        {"role": "assistant", "text": "", "tools": [done], "batch_id": "b2"},
        {"role": "assistant", "text": "Because of **Low[266]**."},
        {"role": "evidence", "text": "checked"},
        {"role": "user", "text": "And now?"},
        {"role": "assistant", "text": "Looking.", "tools": [{**done, "status": "pending"}]},
    ]


def conversation_cases(env):
    sets = entry_sets(env)
    for name, entries in sets.items():
        yield {"id": f"conv/{name}/html", "kind": "conv_html", "in": {"entries": entries, "lang": "English", "font": env["sans"]}}
        yield {"id": f"conv/{name}/text", "kind": "conv_text", "in": {"entries": entries, "lang": "English", "clock": CLOCK}}
        yield {"id": f"conv/{name}/markdown", "kind": "conv_markdown", "in": {"entries": [e for e in entries if e != []], "lang": "English", "clock": CLOCK}}
        yield {"id": f"conv/{name}/page", "kind": "conv_page", "in": {"entries": entries, "lang": "English", "font": env["sans"], "clock": CLOCK}}
        yield {"id": f"conv/{name}/filter", "kind": "filter_entries", "in": {"entries": entries}}
        yield {"id": f"conv/{name}/parts", "kind": "entry_parts", "in": {"entries": [e for e in entries if e != []]}}
    for i, lang in enumerate(LANGS):
        yield {"id": f"conv/lang{i}/html", "kind": "conv_html", "in": {"entries": sets["evidence"], "lang": lang, "font": "Arial"}}
        yield {"id": f"conv/lang{i}/markdown", "kind": "conv_markdown", "in": {"entries": completed_query(i), "lang": lang, "clock": CLOCK0}}
        yield {"id": f"conv/lang{i}/text", "kind": "conv_text", "in": {"entries": sets["dicts"], "lang": lang, "clock": CLOCK0}}
    for i, t in enumerate(["", " one ", "two  words", "x" * 40 + " y", "a" * 27 + " b", "a" * 26 + " b", "互斥鎖", "互斥鎖等", "長" * 40, "tab\there\nnow", "ｆｕｌｌ", "한국어로", "🙂🙂🙂🙂"]):
        yield {"id": f"conv/ask_label/{i}", "kind": "ask_label", "in": {"text": t}}
    texts = ["", "none", "jump:1", "jump:1.5 jump:2. jump:.5 jump:1e3 JUMP:4 xjump:5jump:6", "jump:007 jump:0.10 jump:" + "9" * 25,
             "jump:" + "1" * 400, "jump:1.7976931348623157e308", "jump:0." + "0" * 330 + "1", "jump:٣ jump:１"]
    for i, t in enumerate(texts):
        yield {"id": f"conv/jump_times/{i}", "kind": "jump_times", "in": {"text": t}}


# ---------------------------------------------------------------------------
# Report builders
# ---------------------------------------------------------------------------

FINDINGS = "\n".join([
    "[CRITICAL] 1. Priority inversion: Low[266] holds mutex while High[268] waits (dur=12.5 ms) on Core_1",
    "",
    "[WARNING] 2) Deadline miss for Mid[267] at jump:345678 — slow response",
    "  [INFO] Tick jitter within limits  ",
    "3. allow higher lowlands information (no severity brackets)",
    "- plain bullet - with: punctuation —",
    "ERROR: stack overflow risk in Task.Name-x[12] & <b>markup</b> \"quoted\"",
    "high medium low",
    "[INFO]",
    "12) [ warn ] spaced brackets around Task_9[0]",
    "İnfo ınfo crıtıcal CRİTİCAL Turkish letters Görev[5]",
    "²Sup[1] éAcc[2] x.Dot[3] _Under[4] 9Num[5] -Dash[6]",
    "x" * 200 + " Late[77]",
    "13th line",
    "14th line",
])
# What the app sends: `_format_analysis_findings_text`, plus shapes it never writes.
FINDINGS_PANEL = "\n".join([
    "Analysis Findings (cursor range)",
    "",
    "Heuristic summary of load balance, WCET, and high-priority delay.",
    "",
    "1. [INFO] id=top_cpu Highest CPU consumers",
    "   High CPU share: Med[151] (13.8%), Low[150] (9.1%).",
    "",
    "2. [WARNING] id=pi Priority inversion suspected",
    "   Low[150] is slow; High[268] waits — 12.5 ms <b>on</b> Core_1.",
    "   evidence: boost Low[150] jump:1234",
    "   evidence: mutex jump:5678",
    "",
    "3. [ERROR] Deadline miss",
    "4. [CRITICAL] id=stack  Stack overflow in Task.Name-x[12]  ",
    "\tfirst line",
    "",
    "   after a blank line",
    "5. [warn] id=no_title",
    "   text without a title",
    "6. [ODD] id=w Unknown label " + "長" * 200 + " Late[77]",
    "not indented, so not part of 6",
    "   nor is this",
    " 7. [ERROR] indented title",
    "8.[ERROR] no space",
    "9. [ERROR]",
    "10. [HIGH] id=x",
    *[f"{n}. [INFO] id=f{n} Finding {n}" for n in range(11, 16)],
    "",
    "Triage (session / workspace):",
    "Dismissed:",
    "  - Tick jitter (id=tick): known",
])
FINDINGS_NONE = "Analysis Findings (full trace)\n\nHeuristic summary of high load.\n\nNo findings under the current rules\n"
FINDINGS_ODD = "first\r\nsecond\rthird\x0cform feed\x1cfile sep\u2028line sep\x85next line\x0bvt\n\n   \nlast,\"quoted\""

GUI = {
    "full": {
        "file": "example-4cores.btf", "span": "0 – 2,000,000 µs", "cores": "4", "scope": "cursor range",
        "findings": FINDINGS, "cursors": [1200.0, 345678.5], "highlight": "Low[266]", "view_mode": "task",
        "orientation": "horizontal",
        "annotations": [{"time": 1200.0, "note": "AI jump:1200"}, {"time": 0, "note": "zero time <b>"}, {"time": 5.5, "note": ""},
                        "junk", {"note": "no time"}, {"time": None, "note": None}, {"time": "12", "note": 7},
                        {"time": 1e21, "note": "a,b \"c\"\nd"}],
    },
    "empty": {},
    "none": None,
    "no_cursors": {"file": "t.btf", "scope": "full trace", "view_mode": "core", "highlight": None, "annotations": []},
    "one_cursor": {"file": "t.btf", "cursors": [5], "findings": "one finding"},
    "panel_findings": {"file": "t.btf", "scope": "cursor range", "findings": FINDINGS_PANEL},
    "panel_no_findings": {"file": "t.btf", "findings": FINDINGS_NONE},
    "three_cursors": {"cursors": [3000, 100.25, 2000.5], "file": "after cursors", "annotations": "not a list"},
    "cursor_strings": {"cursors": ["10", " 2500.75 ", True], "view_mode": "task"},
    "cursor_bad": {"cursors": [1, "abc", 3], "findings": 5},
    "cursor_none_item": {"cursors": [1, None], "findings": ["a", "b"]},
    "cursor_text": {"cursors": "1,2", "span": ["a", 1]},
    "cursor_number": {"cursors": 5, "cores": 4},
    "cursor_null": {"cursors": None, "cores": 0, "file": None, "scope": False},
    "cursor_values": {"cursors": [0, -0.0, 999.9996, 1000, 1e-7, 123456789.125, 1e22, 0.1, 2.5, 1234567.5]},
    "types": {"file": "ty\"pes,<&>.btf", "span": 12.5, "cores": 8, "scope": {"lo": 1, "hi": 2.0},
              "flag": True, "off": False, "nothing": None, "ratio": 0.1, "whole": 3.0, "big": 1e20, "list": [1, "a", None, 2.5],
              "dict": {"k": "v", "n": [True]}, "": "empty key", "text": " padded ", "multi": "line1\nline2\rline3", "quote": "say \"hi\"",
              "comma": "a,b", "uni": "低優先權 🚀", "zero": 0, "empty": ""},
    "annotations_only": {"annotations": [{"time": 7.25, "note": "only <note> & more"}]},
    "odd_findings": {"findings": FINDINGS_ODD, "file": "odd.btf"},
}

MODES = ["summary", "technical", "full", " FULL ", "", "weird"]


def split(gui):
    """What `_export_ai_report` passes on: meta, the rest, findings, annotations."""
    g = dict(gui or {})
    findings = str(g.pop("findings", "") or "")
    meta = {k: g.pop(k, "") or "" for k in ("file", "span", "cores", "scope")}
    ann = g.get("annotations") if isinstance(g.get("annotations"), list) else []
    return meta, g, findings, ann


_REAL = []


def real_payloads(env):
    """Evidence payloads, with the Evidence entry's text and its language, as
    the real panel builds them: the offscreen panel of
    tools/ai_evidence_dump.py is fed that tool's synthetic tool results
    (every Evidence-panel tool, several reply languages) and each distinct
    `panel._evidence_payload` is kept."""
    if _REAL:
        return _REAL
    import json

    import ai_evidence_dump as E
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance()
    fsets = E.FindingSets()
    want = ("isolated", "flow-English", "flow-Traditional Chinese (繁體中文)", "findings-German", "experiments")
    seen = {}
    for sc in E.synthetic_scenarios():
        if sc["name"] not in want:
            continue
        for ev in E.run_scenario(app, sc, fsets)["events"]:
            p = ev["expect"]["payload"]
            key = (p, ev["expect"]["evidence"] or "")
            if p and p != "null" and key not in seen:
                seen[key] = sc.get("lang", "English")
    for (p, text), lang in seen.items():
        _REAL.append((json.loads(p, parse_constant=lambda _c: None), lang, text))
    assert len(_REAL) > 100, len(_REAL)
    return _REAL


REAL_GUI = {"file": "synthetic.btf", "span": "0 – 10,000 µs", "cores": 2, "scope": "cursor range",
            "cursors": [1000.0, 5000.0], "highlight": "CS[22]", "view_mode": "task"}


def report_cases(env):
    conv_html = "<section class=\"msg user\"><h3>Your prompt</h3><div class=\"body\">q</div></section>\n" \
                "<section class=\"msg assistant\"><h3>AI Assistant</h3><div class=\"body\"><p>a</p></div></section>"
    conv_text = "BTFViewer — AI Conversation\nSaved 2026-03-04 05:06:07\n\nYour prompt:\nq, \"quoted\"\n\nAI Assistant:\na\n"

    done = set()
    for i, (payload, _lang, _text) in enumerate(real_payloads(env)):
        key = repr(payload)
        if key in done:  # the same payload under another Evidence text
            continue
        done.add(key)
        meta, rest, findings, ann = split(REAL_GUI if i % 2 == 0 else GUI["no_cursors"])
        yield {"id": f"html/real/{i}", "kind": "report_html",
               "in": {"meta": meta, "gui": rest, "findings": FINDINGS if i % 3 == 0 else "", "annotations": ann,
                      "conversation_html": "", "evidence_payload": payload, "analysis_complete": i % 5 != 0,
                      "report_mode": MODES[i % 3], "clock": CLOCK}}

    for gname, gui in GUI.items():
        meta, rest, findings, ann = split(gui)
        yield {"id": f"csv/{gname}", "kind": "report_csv",
               "in": {"meta": meta, "gui": rest, "findings": findings, "annotations": ann, "conversation": conv_text}}
        yield {"id": f"html/gui/{gname}", "kind": "report_html",
               "in": {"meta": meta, "gui": rest, "findings": findings, "annotations": ann, "conversation_html": conv_html,
                      "evidence_payload": None, "analysis_complete": True, "report_mode": "summary", "clock": CLOCK}}
    # The builder's own argument shapes (not reachable through the panel).
    meta, rest, findings, ann = split(GUI["full"])
    yield {"id": "csv/args/explicit-annotations", "kind": "report_csv",
           "in": {"meta": meta, "gui": dict(rest, annotations=[{"time": 1, "note": "from gui"}]), "findings": FINDINGS_ODD,
                  "annotations": [{"time": 2, "note": "explicit"}, "junk"], "conversation": "a\r\nb\n\nc,\"d\"\n"}}
    yield {"id": "csv/args/empty", "kind": "report_csv",
           "in": {"meta": {}, "gui": {}, "findings": "", "annotations": [], "conversation": ""}}
    yield {"id": "csv/args/none", "kind": "report_csv",
           "in": {"meta": None, "gui": None, "findings": "x", "annotations": [], "conversation": "y"}}
    yield {"id": "csv/args/gui-annotations-tuple", "kind": "report_csv",
           "in": {"meta": {"k": None}, "gui": {"annotations": [{"time": 3.5}], "cursors": []}, "findings": "\n\n",
                  "annotations": [], "conversation": "\n"}}
    for pname, payload in EVIDENCE_PAYLOADS.items():
        for vname, gui_name, findings_on, complete, mode in (
            ("cursors", "full", True, True, "summary"),
            ("nocursors-nofindings", "no_cursors", False, False, "full"),
            ("panel-findings", "panel_findings", True, True, "technical"),
        ):
            meta, rest, findings, ann = split(GUI[gui_name])
            yield {"id": f"html/payload/{pname}/{vname}", "kind": "report_html",
                   "in": {"meta": meta, "gui": rest, "findings": findings if findings_on else "", "annotations": ann,
                          "conversation_html": conv_html if findings_on else "", "evidence_payload": payload,
                          "analysis_complete": complete, "report_mode": mode, "clock": CLOCK}}
    for i, mode in enumerate(MODES):
        yield {"id": f"html/mode/{i}", "kind": "report_html",
               "in": {"meta": meta, "gui": rest, "findings": "  \n one finding line\n", "annotations": [],
                      "conversation_html": "  " + conv_html + "\n", "evidence_payload": EVIDENCE_PAYLOADS["medium"],
                      "analysis_complete": i % 2 == 0, "report_mode": mode, "clock": CLOCK0}}
    yield {"id": "html/args/payload-list", "kind": "report_html",
           "in": {"meta": {}, "gui": {}, "findings": "", "annotations": [{"time": 9, "note": "explicit"}],
                  "conversation_html": "", "evidence_payload": ["not", "a", "dict"], "analysis_complete": True,
                  "report_mode": "summary", "clock": CLOCK}}
    yield {"id": "html/args/long-first-finding", "kind": "report_html",
           "in": {"meta": {"scope": 0, "span": ["s"], "cores": 0.0}, "gui": {"cursors": [1, 2]},
                  "findings": "\n  \n" + "長" * 330 + " tail\nsecond line", "annotations": [],
                  "conversation_html": "", "evidence_payload": {"confidence": "high"}, "analysis_complete": False,
                  "report_mode": "Technical", "clock": CLOCK}}
    # Sections inside the transcript: the Appendix card ends at the first
    # `</section>`, so later ones are cards of their own (ids kept, titles
    # numbered when they repeat).
    yield {"id": "html/args/conversation-with-ids", "kind": "report_html",
           "in": {"meta": {}, "gui": {}, "findings": "f", "annotations": [],
                  "conversation_html": "<section class=\"msg user\"><h3>q</h3></section>"
                                       "<section class=\"report-card wide\" id=\"mine\" data-id=\"d1\" title=\"t\"><h2>Evidence</h2>a</section>"
                                       "<section class=\"report-card\"  id=\"\" lang=\"en\"><h2>Evidence</h2>b</section>"
                                       "<section class=\"report-card\" data-x=\"1\" id=\"sec-evidence\"><h2>Evidence &amp; <b>more</b></h2>c</section>"
                                       "<section class=\"report-card\" id='single'><h2>Executive summary again</h2>d</section>"
                                       "<section class=\"report-card\" ID=\"upper\"><h2 id=\"h\">Évidence 低 !!</h2>e</section>"
                                       "<section class=\"report-card\"><h2></h2>f</section>"
                                       "<section class=\"report-cardx y\"><h2>Evidence</h2>\ng\n</section>"
                                       "<section id=\"first\" class=\"report-card\"><h2>id first</h2>h</section>"
                                       "<section class=\"other\"><h2>not a card</h2>i</section>",
                  "evidence_payload": None, "analysis_complete": True, "report_mode": "full", "clock": CLOCK}}
    yield {"id": "html/args/conversation-with-cards", "kind": "report_html",
           "in": {"meta": {"file": "<f>"}, "gui": {"cursors": [2000, 1000]}, "findings": FINDINGS_ODD, "annotations": [],
                  "conversation_html": "<p>no sections</p><section class=\"report-card\" id=\"x\" data-a=\"1\"><h2 class=\"t\">Inner <i>card</i></h2>z</section>"
                                       "<section class=\"report-card\"><p>no heading</p></section>"
                                       "<section class=\"report-card\"><h2>Appendix</h2>dup</section>",
                  "evidence_payload": EVIDENCE_PAYLOADS["conclusion_only"], "analysis_complete": True,
                  "report_mode": "technical", "clock": CLOCK}}


PLAN = {"goal": "Investigate: late High[268]", "steps": [
    {"id": "findings", "label": "Review findings", "status": "done"},
    {"id": "hypotheses", "label": "Form hypotheses", "status": "active"},
    {"id": "metrics", "label": "Query metrics", "status": "pending"},
    {"id": "narrow", "label": "Narrow the window", "status": "pending"},
    {"id": "related", "label": "Related events", "status": "pending"},
    {"id": "validate", "label": "Validate", "status": "pending"},
    {"id": "recommend", "label": "Recommend", "status": "pending"},
]}
PLANS = {
    "none": None,
    "empty": {},
    "default": PLAN,
    "template": {"goal": "tpl", "steps": [{"id": "investigate", "label": "investigate", "status": "pending"},
                                         {"id": "set_cursors", "label": "set_cursors", "status": "pending"}]},
    "dup_ids": {"steps": [{"id": "metrics", "label": "first", "status": "pending"}, {"id": "narrow", "label": "n"},
                          {"id": "metrics", "label": "second", "status": "pending"}, {"id": "narrow", "status": "done", "extra": 1}]},
    "odd_steps": {"goal": 5, "steps": [{"id": None, "label": None}, {}, {"id": 7, "label": ["l"], "status": "weird"},
                                       {"id": "validate", "status": "done"}, {"id": "recommend", "label": "r", "status": "active"}]},
    "no_steps": {"goal": "g only"},
    "empty_steps": {"goal": "g", "steps": []},
    "null_steps": {"goal": "g", "steps": None},
    "all_done": {"steps": [{"id": "findings", "label": "f", "status": "done"}, {"id": "narrow", "label": "n", "status": "done"}]},
}
TOOLS_RUN = {
    "none": [],
    "viewer": ["set_cursors", "zoom_to_range", "highlight_task"],
    "analysis": ["investigate", "query_raw_metric", "verify_claim", "export_report", "generate_report"],
    "unknown": ["no_such_tool", "", "set_cursors", ""],
    "all_steps": ["investigate", "correlate_events", "set_cursors", "regression_explain"],
}
TIMES = {
    "none": [],
    "few": [1200, 345678.5, 0.000125],
    "many": [i * 1.5 for i in range(25)],
    "nine": [1e15, 1e16, 1e17, 123456789012345680000.0, 0.1, 1 / 3, -2.5, 5, 7],
    "inf": [5, "inf", 2.5],
    "nonfinite": ["nan", "-inf", "inf"] + [1.0] * 8 + ["inf"],
}
FINDING_ARGS = {
    "none": None,
    "empty": {},
    "id": {"id": "f-mutex", "title": "f-mutex"},
    "full": {"id": "f1", "title": "Priority inversion é <b>", "severity": "high", "extra": [1]},
    "no_title": {"id": 7, "title": "", "severity": None},
}


def package_cases(env):
    def case(cid, **kw):
        base = {"trace_name": "example-4cores.btf", "scope": "cursor range", "finding": None, "plan": None, "tools_run": [],
                "conclusion": "", "evidence_times": [], "timestamp": CLOCK}
        base.update(kw)
        return {"id": f"package/{cid}", "kind": "package", "in": base}

    for pname, plan in PLANS.items():
        for tname, tools in TOOLS_RUN.items():
            yield case(f"plan/{pname}/{tname}", plan=plan, tools_run=tools, finding=FINDING_ARGS["full"])
    for fname, finding in FINDING_ARGS.items():
        yield case(f"finding/{fname}", finding=finding, tools_run=["investigate"])
    for tname, times in TIMES.items():
        yield case(f"times/{tname}", evidence_times=times, conclusion="  Root cause: \"mutex\" 低 \x00 \\ @@BTF-NONFINITE  ")
    yield case("plan/list/analysis", plan=[1], tools_run=TOOLS_RUN["analysis"])
    yield case("meta/types", trace_name=5, scope=["a", None], timestamp="  ")
    yield case("meta/none", trace_name=None, scope="", timestamp="")
    yield case("meta/marker", trace_name="@@BTF-NONFINITEInfinity", scope="\"@@BTF-NONFINITE@Infinity\"",
               evidence_times=["inf"], conclusion="@@BTF-NONFINITE@@")


# ---------------------------------------------------------------------------
# The whole export (the real panel)
# ---------------------------------------------------------------------------


def export_entries(sets):
    """Entries in the "export" shape: `{"role", "text", "tools", "batch_id"}`
    with tool cards `{"id", "name", "arguments", "status", "error", "result"}`."""
    def card(t):
        return {"id": str(t.get("id", "")), "name": str(t.get("name", "")), "arguments": t.get("arguments", {}),
                "status": str(t.get("status") or ""), "error": str(t.get("error") or ""), "result": str(t.get("result") or "")}

    out = {}
    for name in ("empty", "tuples", "dicts", "evidence", "export_noise", "markdown", "no_assistant", "jumps", "long_conclusion",
                 "huge_jump"):
        entries = []
        for e in sets[name]:
            if isinstance(e, list):
                if len(e) != 2 or not all(isinstance(x, str) for x in e):
                    continue
                entries.append({"role": e[0], "text": e[1], "tools": [], "batch_id": ""})
            else:
                text = e.get("text") or e.get("content") or ""
                if not isinstance(text, str) or not isinstance(e.get("role"), str):
                    continue
                tools = [card(t) for t in (e.get("tools") or []) if isinstance(t, dict)]
                entries.append({"role": e["role"], "text": text, "tools": tools, "batch_id": e.get("batch_id", "")})
        out[name] = entries
    return out


def export_cases(env):
    yield from tool_card_cases(env)
    yield from conversation_cases(env)
    yield from report_cases(env)
    yield from package_cases(env)

    sets = export_entries(entry_sets(env))
    out_dir = os.path.join(env["scratch"], "out")
    n = [0]

    def case(cid, name="export_report", args=None, entries="tuples", gui="full", path="report", **kw):
        n[0] += 1
        base = {
            "name": name, "args": {} if args is None else args,
            "entries": sets[entries] if isinstance(entries, str) else entries, "busy": False,
            "gui": copy.deepcopy(GUI[gui]) if isinstance(gui, str) else gui, "gui_error": None, "findings_text": "",
            "evidence_payload": None, "plan": None, "lang": "English", "clock": CLOCK, "font": env["sans"],
            "path": None if path is None else (path if path == "" else os.path.join(out_dir, f"{n[0]:03d}-{path}")),
            "mkdir": out_dir,
        }
        base.update(kw)
        return {"id": f"export/{cid}", "kind": "export", "in": base}

    # Formats and tool names.
    formats = [("html", {"format": "html"}), ("csv", {"format": "csv"}), ("json", {"format": "json"}), ("missing", {}),
               ("upper", {"format": " HTML "}), ("csv-mixed", {"format": "Csv"}), ("unknown", {"format": "pdf"}),
               ("null", {"format": None}), ("number", {"format": 5}), ("list", {"format": ["csv"]}), ("empty", {"format": ""})]
    for fname, args in formats:
        yield case(f"format/{fname}/report", args=args, entries="dicts")
        yield case(f"format/{fname}/investigation", name="export_investigation", args=args, entries="dicts")
    yield case("name/empty", name="", entries="dicts")
    yield case("name/other", name="some_other_tool", args={"format": "csv"})
    yield case("args/null", args=None, entries="dicts")
    # Modes.
    for i, mode in enumerate(MODES):
        yield case(f"mode/{i}/mode", args={"mode": mode}, entries="dicts", evidence_payload=EVIDENCE_PAYLOADS["rich"])
        yield case(f"mode/{i}/report_mode", args={"report_mode": mode, "format": "html"})
    yield case("mode/both", args={"mode": "technical", "report_mode": "full"})
    yield case("mode/empty-then-full", args={"mode": "", "report_mode": "full"})
    yield case("mode/number", args={"mode": 5})
    yield case("mode/csv-ignores", args={"mode": "full", "format": "csv"}, entries="dicts")
    # Conversations.
    for ename in sets:
        yield case(f"entries/{ename}/html", entries=ename, evidence_payload=EVIDENCE_PAYLOADS["medium"])
        yield case(f"entries/{ename}/csv", args={"format": "csv"}, entries=ename)
        yield case(f"entries/{ename}/json", args={"format": "json"}, entries=ename, plan=PLAN)
    # GUI state.
    for gname in GUI:
        yield case(f"gui/{gname}/html", gui=gname, entries="dicts", clock=CLOCK0)
        yield case(f"gui/{gname}/csv", args={"format": "csv"}, gui=gname)
        yield case(f"gui/{gname}/json", name="export_investigation", gui=gname)
    yield case("gui/error/html", gui_error="trace is closing: <no tab> & \"x\"")
    yield case("gui/error/json", name="export_investigation", gui_error="")
    yield case("gui/findings-from-context", gui="no_cursors", findings_text=FINDINGS, entries="dicts")
    yield case("gui/findings-from-context-csv", args={"format": "csv"}, gui="empty", findings_text=FINDINGS_ODD)
    yield case("gui/findings-gui-wins", gui="one_cursor", findings_text="context findings are not used")
    yield case("gui/context-error", gui="no_cursors", context_error=True, entries="dicts")
    yield case("gui/context-error-csv", args={"format": "csv"}, gui="empty", context_error=True)
    yield case("gui/no-callbacks/html", gui={}, no_gui_callback=True, no_context_callback=True, entries="dicts")
    yield case("gui/no-callbacks/json", name="export_investigation", gui={}, no_gui_callback=True, no_context_callback=True)
    yield case("gui/no-context-callback", gui="no_cursors", no_context_callback=True, args={"format": "csv"})
    # Evidence payloads and plans. First the real panel's own payloads, each
    # with its Evidence entry in the transcript.
    real = real_payloads(env)
    for i in range(0, len(real), 6):
        payload, lang, text = real[i]
        entries = [{"role": "user", "text": T_USER, "tools": [], "batch_id": ""},
                   {"role": "assistant", "text": T_ASSIST, "tools": [], "batch_id": ""}]
        if text:
            entries.append({"role": "evidence", "text": text, "tools": [], "batch_id": ""})
        kind = (i // 6) % 4
        yield case(f"real/{i}", name="export_investigation" if kind == 3 else "export_report",
                   args=[{}, {"mode": "full"}, {"format": "csv"}, {}][kind], entries=entries,
                   gui=copy.deepcopy(REAL_GUI) if i % 4 else "no_cursors", evidence_payload=payload, lang=lang,
                   findings_text=FINDINGS if i % 12 == 0 else "", plan=PLAN if kind == 3 else None)
    for pname, payload in EVIDENCE_PAYLOADS.items():
        yield case(f"payload/{pname}", evidence_payload=payload, entries="dicts", args={"mode": "full"})
    for pname, plan in PLANS.items():
        yield case(f"plan/{pname}/collected-tools", name="export_investigation", entries="jumps", plan=plan)
        yield case(f"plan/{pname}/given-tools", args={"format": "json", "tools_run": TOOLS_RUN["all_steps"]}, plan=plan)
    # Busy.
    yield case("busy/html", busy=True, entries="dicts")
    yield case("busy/html-no-assistant", busy=True, entries="no_assistant")
    yield case("busy/csv", busy=True, args={"format": "csv"})
    yield case("busy/json", busy=True, args={"format": "json"})
    yield case("idle/no-assistant", entries="no_assistant")
    yield case("idle/empty", entries="empty", gui="empty")
    # export_investigation arguments.
    inv = [
        ("all", {"finding_id": " f-mutex ", "conclusion": "  Low[266] blocks High[268].  ", "tools_run": ["investigate", "set_cursors"],
                 "evidence_times": [1200, 345678.5]}),
        ("missing", {}),
        ("empty", {"finding_id": "", "conclusion": "   ", "tools_run": [], "evidence_times": []}),
        ("nulls", {"finding_id": None, "conclusion": None, "tools_run": None, "evidence_times": None}),
        ("types", {"finding_id": 7, "conclusion": ["a", "b"], "tools_run": ["a", 5, None, "", 0, True, 2.5, ["x"], {"k": 1}],
                   "evidence_times": [1, 2.5, True, False, "3", None, [4], {"t": 5}, 0, -1e-9, 1e300]}),
        ("tools-string", {"tools_run": "abc", "evidence_times": "123"}),
        ("tools-dict", {"tools_run": {"investigate": 1, "": 2, "set_cursors": None}, "evidence_times": {"1": 2}}),
        ("times-many", {"evidence_times": list(range(30)), "finding_id": "低優先權 <id>"}),
        ("times-only-bad", {"evidence_times": ["a", None], "tools_run": ["", None]}),
        ("conclusion-long", {"conclusion": "c" * 3000}),
        ("false-values", {"finding_id": False, "conclusion": 0, "tools_run": False, "evidence_times": 0}),
    ]
    for iname, args in inv:
        yield case(f"investigation/{iname}/jumps", name="export_investigation", args=args, entries="jumps", plan=PLAN)
        yield case(f"investigation/{iname}/long", name="export_report", args=dict(args, format="json"), entries="long_conclusion")
    yield case("investigation/huge-jump", name="export_investigation", entries="huge_jump")
    yield case("investigation/no-entries", name="export_investigation", entries="empty", gui="none")
    # The save dialog and the file.
    paths = [("cancel-none", None), ("cancel-empty", ""), ("no-ext", "plain"), ("right-ext", "ok.{ext}"), ("upper-ext", "UP.{EXT}"),
             ("other-ext", "note.txt"), ("dotted", "a.b.c"), ("unicode", "報告 é"), ("ext-only-dot", "trail."),
             ("space", "with space.{ext} "), ("double", "x.{ext}.{ext}"), ("turkish", "x.{ext}İ")]
    kinds = [("html", "export_report", {}), ("csv", "export_report", {"format": "csv"}), ("json", "export_investigation", {})]
    for pname, path in paths:
        for ext, name, args in kinds:
            p = path if not path else path.replace("{ext}", ext).replace("{EXT}", ext.upper())
            yield case(f"dialog/{pname}/{ext}", name=name, args=args, path=p, entries="dicts")
    yield case("dialog/htm/html", path="page.htm")
    yield case("dialog/htm-upper/html", path="page.HTM")
    yield case("dialog/htm/csv", args={"format": "csv"}, path="page.htm")
    yield case("dialog/html/json", name="export_investigation", path="page.html")
    for ext, name, args in kinds:
        c = case(f"write-error/missing-dir/{ext}", name=name, args=args, path=os.path.join("no-such-dir", f"x.{ext}"))
        yield c
        c = case(f"write-error/is-dir/{ext}", name=name, args=args, path=f"a-folder.{ext}")
        c["in"]["mkdir"] = c["in"]["path"]
        yield c
        yield case(f"write-error/quote-in-name/{ext}", name=name, args=args, path=os.path.join("it's \"missing\" é", f"x.{ext}"))
