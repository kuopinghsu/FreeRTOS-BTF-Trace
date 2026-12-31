"""AI tools give the right times, tasks and hypothesis statuses."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402
from btf_viewer_pkg.ai_causal import _causal_task_of, _edges_from_findings  # noqa: E402
from btf_viewer_pkg.ai_investigation import (  # noqa: E402
    append_wcet_anomaly_finding,
    build_correlation_timeline,
    build_critical_path,
    compare_performance_metrics,
    conclusion_status_from_payload,
    default_investigation_plan,
    detect_anomalies,
    extract_evidence_panel_payload,
    format_evidence_panel_markdown,
    mark_plan_steps_from_tools,
    merge_evidence_panel_payload,
    parse_what_if_change,
    run_optimization_experiments,
    score_against_baseline,
    simulate_what_if,
    update_baseline_profile,
)
from btf_viewer_pkg.ai_assistant import _split_md_table_row  # noqa: E402
from btf_viewer_pkg.ai_planner import _task_of  # noqa: E402
from btf_viewer_pkg.ai_tool_usage import tool_brief_result  # noqa: E402
from btf_viewer_pkg.ai_tools import (  # noqa: E402
    baseline_score_finding,
    build_ai_report_csv,
    build_ai_report_html,
    build_task_dependency_graph_tool,
    check_budget_finding,
    cluster_incidents_tool,
    challenge_conclusion_tool,
    correlate_task_events,
    dependency_trace_context,
    detect_priority_inversion_host,
    distribution_trace_context,
    find_critical_path_task,
    find_related_findings_finding,
    gather_simulation_inputs,
    investigate_finding,
    manage_hypotheses_tool,
    periodicity_trace_context,
    query_raw_metric,
    resolve_task_key,
    summarise_tool_call,
    verify_claim_tool,
    what_if_estimate,
)
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import BtfTrace, StiEvent, TaskSegment  # noqa: E402


def _sti(time, note, target="mutex"):
    return StiEvent(time=time, core="Core_0", target=target, event="trigger", note=note)


def _trace(sti=(), **kw):
    runner, cs = "\x001\x00Runner", "\x0014\x00CS"
    segs = {
        runner: [TaskSegment(task="Runner[1]", start=s, end=e, core="Core_0")
                 for s, e in ((0, 100), (400, 500), (500, 600))],
        cs: [TaskSegment(task="CS[14]", start=100, end=400, core="Core_0")],
    }
    return BtfTrace(
        time_scale="us", tasks=[runner, cs], segments=[], sti_events=list(sti),
        sti_channels=[], sti_events_by_target={}, time_min=0, time_max=10_000_000,
        task_repr={runner: "Runner[1]", cs: "CS[14]"}, seg_map_by_merge_key=segs, **kw)


class TimeWindowUnitTests(unittest.TestCase):
    """Windows are given in ns, evidence times are in the unit of the trace."""

    def _findings(self, *times):
        words = ("alpha", "bravo", "charlie")
        return [{"title": w, "text": f"jump:{t}", "severity": "warning",
                 "evidence": [{"time": t}]} for w, t in zip(words, times)]

    def test_cluster_incidents(self) -> None:
        findings = self._findings(1_500_000, 2_200_000, 2_200_900)
        out = cluster_incidents_tool(findings, time_scale="us")
        self.assertEqual([r["size"] for r in out["data"]["incidents"]], [2, 1])
        self.assertEqual(out["data"]["window_ns"], 1e6)
        self.assertEqual(len(cluster_incidents_tool(findings)["data"]["incidents"]), 1)

    def test_find_related_findings(self) -> None:
        findings = self._findings(1_000, 1_900, 900_000)

        def near(window):
            out = find_related_findings_finding(
                findings, finding_id="alpha", window=window, time_scale="us")
            return [r["title"] for r in out["data"]["related"]
                    if "within time window" in str(r)]

        self.assertEqual(near(1e6), ["bravo"])
        self.assertEqual(near(1e3), [])

    def test_detect_priority_inversion(self) -> None:
        ep = SimpleNamespace(
            mk="\x001\x00Runner", start_ns=1000, stop_ns=3000, inherited=True,
            inversion_suspect=True, medium_tasks=[], pattern="", base_pri=1, peak_pri=3)
        trace = _trace(priority_episodes=[ep])
        for window, count in ((1e6, 1), (3e6, 0)):
            out = detect_priority_inversion_host(trace, [], window=window)
            self.assertEqual(out["data"]["count"], count, window)


class TaskLookupTests(unittest.TestCase):
    def test_bare_name_of_a_unique_task(self) -> None:
        names = ["\x001\x00Runner", "\x0010\x00Sync0", "Runner[1]", "Sync0[10]"]
        self.assertEqual(resolve_task_key("Runner", names), "Runner[1]")
        self.assertEqual(resolve_task_key("runn", names), "Runner[1]")
        self.assertIsNone(resolve_task_key("CS", names + ["CS[4]", "CS[14]"]))
        # A core or an id is not looked for inside the names of tasks.
        for want in ("C0", "Core_0", "0"):
            self.assertIsNone(resolve_task_key(want, names), want)
        self.assertEqual(
            query_raw_metric(_trace(), "Runner", "execution")["data"]["count"], 3)

    def test_sync_events_of_a_small_id(self) -> None:
        trace = _trace([
            _sti(1, "create 0x800148b1"),
            _sti(2, "7 tid:1", "interval_start"),
            _sti(3, "7 tid:11", "interval_start"),
            _sti(4, "suspend Runner[1]", "task"),
            _sti(5, "delete CS[14]", "task"),
            _sti(6, "7 tid:0x1", "interval_stop"),
        ])
        data = query_raw_metric(trace, "Runner[1]", "sync")["data"]
        self.assertEqual([r["time"] for r in data["events"]], [2, 4, 6])
        data = query_raw_metric(trace, "14", "sync")["data"]
        self.assertEqual([r["time"] for r in data["events"]], [5])

    def test_findings_that_mention_the_task(self) -> None:
        lines = ["Runner[1] is slow", "took 1100 us", "CS[14] fine", "jump:1013290",
                 "task runner waits", "Runner[12] too"]
        out = query_raw_metric(
            _trace(), "Runner[1]", "findings", findings_text="\n".join(lines))
        self.assertEqual(out["data"]["rows"], [lines[0], lines[4]])


class RawTaskNameTests(unittest.TestCase):
    """Traces that write their tasks as "[core/id]name"."""

    def setUp(self) -> None:
        runner, cs = "\x001\x00Runner", "\x0014\x00CS"
        self.trace = _trace(
            [_sti(1, "suspend CS[14]", "task"), _sti(2, "7 tid:14", "interval_start"),
             _sti(3, "suspend Runner[1]", "task"), _sti(4, "suspend [0/14]CS", "task")],
            priority_episodes=[SimpleNamespace(
                mk=cs, start_ns=100, stop_ns=300, inherited=True, inversion_suspect=False,
                medium_tasks=[], pattern="", base_pri=1, peak_pri=3)])
        self.trace.task_repr.update({runner: "[0/1]Runner", cs: "[0/14]CS"})

    def test_sync_events_and_findings(self) -> None:
        text = "CS[14] is slow\n[0/14]CS migrates\nRunner[1] fine\nCS[4] too"
        for name in ("[0/14]CS", "CS[14]", "CS", "14"):
            with self.subTest(name=name):
                data = query_raw_metric(self.trace, name, "sync")["data"]
                self.assertEqual([e["time"] for e in data["events"]], [1, 2, 4])
                data = query_raw_metric(
                    self.trace, name, "findings", findings_text=text)["data"]
                self.assertEqual(data["rows"], text.splitlines()[:2])

    def test_dependency_graph_has_one_node_for_a_task(self) -> None:
        self.trace.sync_objects = {"m": {"kind": "mutex", "key": "mutex:0x1", "holds": [
            {"holder_label": "CS[14]", "start_ns": 50, "stop_ns": 310, "duration_ns": 260},
            {"holder_label": "Runner[1]", "start_ns": 310, "stop_ns": 350, "duration_ns": 40}]}}
        ctx = dependency_trace_context(self.trace)
        self.assertEqual([e["task"] for e in ctx["priority_episodes"]], ["CS[14]"])
        for name in ("CS[14]", "[0/14]CS"):
            with self.subTest(name=name):
                data = build_task_dependency_graph_tool([], task=name, **ctx)["data"]
                self.assertIn(
                    ("CS[14]", "inherits-priority-from", "Runner[1]"),
                    [(e["from"], e["kind"], e["to"]) for e in data["edges"]])

    def test_no_internal_key_in_answers(self) -> None:
        for name in ("CS", "CS[14]", "14", "[0/14]CS"):
            with self.subTest(name=name):
                self.assertEqual(periodicity_trace_context(self.trace, name)["task"], "CS[14]")
                self.assertEqual(
                    distribution_trace_context(self.trace, name, "execution")["task"],
                    "CS[14]")


class BlockingGapTests(unittest.TestCase):
    def test_gap_is_shown_where_the_task_was_off_cpu(self) -> None:
        gap = query_raw_metric(_trace(), "Runner[1]", "blocking")["data"]["gaps"][0]
        self.assertEqual(gap, {"time": 400, "start": 100, "gap": 300})
        events = correlate_task_events(_trace(), "Runner[1]")["data"]["events"]
        blocked = [e for e in events if e["kind"] == "blocking"][0]
        self.assertEqual((blocked["start"], blocked["stop"]), (100, 400))

    def test_gap_that_begins_before_the_cursors(self) -> None:
        events = correlate_task_events(_trace(), "Runner[1]", lo=300, hi=600)["data"]["events"]
        blocked = [e for e in events if e["kind"] == "blocking"][0]
        self.assertEqual((blocked["time"], blocked["start"], blocked["stop"]), (300, 100, 400))

    def test_gap_from_time_zero(self) -> None:
        trace = _trace()
        trace.seg_map_by_merge_key["\x001\x00Runner"][0] = TaskSegment(
            task="Runner[1]", start=-5, end=0, core="Core_0")
        events = correlate_task_events(trace, "Runner[1]")["data"]["events"]
        blocked = [e for e in events if e["kind"] == "blocking"][0]
        self.assertEqual((blocked["start"], blocked["stop"]), (0, 400))

    def test_gap_that_ends_near_the_asked_time_is_kept(self) -> None:
        events = [{"time": 1000, "stop": 9000, "kind": "blocking"},
                  {"time": 1000, "stop": 2000, "kind": "execution"}]
        out = build_correlation_timeline(events, around_time=9100, window=200)
        self.assertEqual([e["kind"] for e in out["events"]], ["blocking"])

    def test_path_inside_a_long_wait_or_slice(self) -> None:
        trace = _trace()
        trace.seg_map_by_merge_key["\x001\x00Runner"] = [
            TaskSegment(task="Runner[1]", start=s, end=e, core="Core_0")
            for s, e in ((0, 100), (20_000, 40_000))]
        for at, kind in ((10_000, "blocking"), (30_000, "execution")):
            out = find_critical_path_task(trace, "Runner[1]", timestamp=at)
            self.assertTrue(out["ok"], at)
            self.assertEqual([p["kind"] for p in out["data"]["path"]], [kind])

    def test_path_around_a_time_runs_forward(self) -> None:
        events = [{"time": t, "kind": "sync", "detail": str(t)}
                  for t in (400, 900, 1100, 1300, 1900)]
        out = build_critical_path(events, timestamp=1200, limit=4)
        self.assertEqual([p["time"] for p in out["path"]], [900, 1100, 1300, 1900])


class PriorityInversionTaskTests(unittest.TestCase):
    def test_low_and_medium_task(self) -> None:
        low, med = "\x003\x00Low", "\x0014\x00CS"
        ep = SimpleNamespace(
            mk=low, start_ns=1000, stop_ns=3000, inherited=True, inversion_suspect=True,
            medium_tasks=["CS[14]"], pattern="L/M/H (CS[14])", base_pri=1, peak_pri=3)
        trace = _trace(priority_episodes=[ep])
        trace.tasks.append(low)
        trace.task_repr.update({low: "[0/3]Low", med: "[1/14]CS"})
        for task, count in (("", 1), ("CS[14]", 1), ("CS", 1), ("Low[3]", 1),
                            ("Runner[1]", 0), ("nobody", 0)):
            data = detect_priority_inversion_host(trace, [], task=task)["data"]
            self.assertEqual(data["count"], count, task)
            if count:
                self.assertEqual(data["inversions"][0]["low"], "Low[3]")


class FindingTaskNameTests(unittest.TestCase):
    def test_names_with_spaces_and_hyphens(self) -> None:
        findings = append_wcet_anomaly_finding(
            [], [("Tmr Svc[3]", 1.0, 9.0, 9), ("net-rx[4]", 1.0, 8.0, 9)])
        self.assertEqual(detect_anomalies(findings)["anomalies"][0]["task"], "Tmr Svc[3]")
        self.assertEqual(_task_of(findings[0]), "Tmr Svc[3]")
        self.assertEqual(_causal_task_of(findings[0]), "Tmr Svc[3]")
        self.assertEqual(
            [(e["from"], e["to"]) for e in _edges_from_findings(findings)],
            [("Tmr Svc[3]", "net-rx[4]")])

    def test_names_in_sentences(self) -> None:
        for text, task in (("CS[28] blocked by High[268]", "CS[28]"),
                           ("Mutex held by net-rx[4]", "net-rx[4]"),
                           ("Core[1] runs Worker[0x8]", "Worker[0x8]")):
            finding = {"title": "x", "text": text}
            self.assertEqual(detect_anomalies([finding])["anomalies"][0]["task"], task)
        self.assertEqual(
            parse_what_if_change("First, raise priority of CS[28].")["task"], "CS[28]")


class ToolResultTests(unittest.TestCase):
    def test_brief_counts_what_was_found(self) -> None:
        trace = _trace([_sti(i, "suspend Runner[1]", "task") for i in range(100)])
        result = query_raw_metric(trace, "Runner[1]", "sync")
        self.assertEqual(len(result["data"]["events"]), 40)
        self.assertEqual(tool_brief_result("query_raw_metric", result), "100 events")

    def test_suggested_findings_query_works(self) -> None:
        finding = {"title": "Core Utilization balance", "text": "Load Balance Score 90%"}
        tools = investigate_finding([finding])["data"]["suggested_tools"]
        args = next(t for t in tools if t["name"] == "query_raw_metric")["arguments"]
        text = "Findings\n\n1. [INFO] Load\n" + "x\n" * 50
        out = query_raw_metric(_trace(), args["task"], args["metric"], findings_text=text)
        self.assertTrue(out["ok"])
        self.assertEqual(out["data"]["rows"][:2], ["Findings", "1. [INFO] Load"])
        self.assertEqual((len(out["data"]["rows"]), out["data"]["count"]), (40, 52))
        self.assertFalse(query_raw_metric(_trace(), "*", "execution")["ok"])

    def test_steps_named_after_tools(self) -> None:
        plan = {"goal": "g", "steps": [
            {"id": s, "label": s, "status": "pending"}
            for s in ("compare_performance", "regression_explain", "export_report")]}
        plan = mark_plan_steps_from_tools(plan, ["compare_performance"])
        self.assertEqual([s["status"] for s in plan["steps"]], ["done", "active", "pending"])
        phases = mark_plan_steps_from_tools(default_investigation_plan(), ["investigate"])
        self.assertEqual(len(phases["steps"]), len(default_investigation_plan()["steps"]))


class EvidencePanelContentTests(unittest.TestCase):
    finding = {"title": "Core thrashing", "severity": "warning",
               "text": "CS[14] migrates", "evidence": [{"label": "x", "time": 5}]}

    def test_only_tools_that_ran_are_listed(self) -> None:
        res = investigate_finding([self.finding])
        self.assertTrue(res["data"]["suggested_tools"])
        case = extract_evidence_panel_payload("investigate", res)["investigation_case"]
        self.assertEqual(case["tools_executed"], ["investigate"])
        self.assertEqual(
            [(c["name"], c["ok"]) for c in case["tool_usage"]["calls"]],
            [("investigate", True)])

    def test_regression_is_the_finding(self) -> None:
        def conclusion(migrations):
            data = compare_performance_metrics({"migrations": 100}, {"migrations": migrations})
            return extract_evidence_panel_payload(
                "compare_performance", {"ok": True, "data": data})["conclusion"]

        self.assertEqual(conclusion(200), "Migrations (total)")
        self.assertEqual(conclusion(100), "Performance comparison")

    def test_bar_in_a_note_stays_in_its_cell(self) -> None:
        md = format_evidence_panel_markdown({
            "conclusion": "c",
            "evidence": [{"label": "sync: rx|tx", "time": 5, "task": "A[1]", "core": "Core_0"}],
            "checks": [{"label": "a|b", "status": "pass", "detail": "c|d"}],
        }, "English")
        rows = [_split_md_table_row(ln) for ln in md.splitlines() if ln.startswith("|")]
        self.assertIn(["jump:5", "sync: rx|tx", "A[1]", "Core_0"], rows)
        check = next(r for r in rows if r[0] == "a|b")
        self.assertEqual(len(check), 2)
        self.assertTrue(check[1].endswith("c|d"), check)

    def test_unknown_finding_id(self) -> None:
        res = investigate_finding([self.finding], "nosuch")
        self.assertFalse(res["ok"])
        self.assertIn("nosuch", res["message"])
        known = [f["id"] for f in res["data"]["findings"]]
        self.assertEqual(len(known), 1)
        self.assertIn(known[0], res["message"])
        self.assertEqual(
            investigate_finding([], "nosuch")["message"], "No Analysis Findings in scope")


class RegressionFindingsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        install()

    def test_findings_are_those_of_the_candidate(self) -> None:
        def tab(trace, times):
            scene = SimpleNamespace(cursor_times=lambda: times)
            return SimpleNamespace(trace=trace, view=SimpleNamespace(_scene=scene))

        base, cand = _trace(), _trace()
        asked = []

        def analysis(trace, rng):
            asked.append((trace, rng))
            return [{"title": "Candidate problem", "severity": "warning", "text": "t"}], ""

        win = SimpleNamespace(
            _tabs=[tab(base, []), tab(cand, [30, 10])],
            _ai_resolve_tab_ref=lambda ref, default: int(ref or default),
            _ai_compare_performance=lambda a, b: {"ok": True, "data": {"failed": True}},
            _stats_panel=SimpleNamespace(
                _analysis_findings=analysis,
                build_analysis_findings=lambda: (
                    [{"title": "Front problem", "severity": "warning", "text": "t"}], "")))
        explain = MainWindow._ai_regression_explain.__get__(win)
        text = explain("", "")["data"]["markdown"]
        self.assertIn("Candidate problem", text)
        self.assertNotIn("Front problem", text)
        explain("1", "0")
        self.assertIs(asked[0][0], cand)
        self.assertEqual(asked[0][1], (10, 30, 2))
        self.assertIs(asked[1][0], base)
        self.assertIsNone(asked[1][1])


class WhatIfWordingTests(unittest.TestCase):
    def _kind(self, text, task=""):
        action = parse_what_if_change(text, task)
        return action["kind"], action.get("core", action.get("factor"))

    def test_names_and_parts_of_words(self) -> None:
        for text, task, want in (
            ("reduce spinlock contention 50% for Net[3]", "", ("reduce_contention", 0.5)),
            ("reduce spinlock wait 30%", "", ("reduce_contention", 0.3)),
            ("reduce blocking by 30%", "", ("reduce_contention", 0.3)),
            ("raise priority of Ping[5]", "", ("priority", None)),
            ("raise priority of Pin", "Pin[5]", ("priority", None)),
            ("reduce migrations 50% for Block[4]", "", ("reduce_migration", 0.5)),
            ("reduce migrations of Lock", "Lock", ("reduce_migration", 0.5)),
            ("reduce migrations by 80%", "", ("reduce_migration", 0.8)),
            ("pin Pin[3] to core 1", "Pin[3]", ("pin", 1)),
            ("pin to core 1", "Pin[3]", ("pin", 1)),
            ("raise the clock speed", "", ("unknown", None)),
        ):
            with self.subTest(text=text):
                self.assertEqual(self._kind(text, task), want)

    def test_core(self) -> None:
        for text, core in (
            ("pin Worker-2 to core 1", 1), ("pin X from core 0 to core 1", 1),
            ("pin CS[7] to Core_3", 3), ("pin CS[7] on c3", 3), ("pin to 2", 2),
            ("bind CS[7] to CPU1", 1), ("pin 9 to preferred core", None),
            ("pin CS[7] and cut its load to 50%", None), ("pin CS[7] to 2 cores", None),
            # Another number that comes first, or a core that is left.
            ("raise priority to 1 and pin to core 0", 0),
            ("lower priority to 3 and pin to core 1", 1),
            ("lower priority to 3 and pin to 1", 1),
            ("lower priority to 3 and pin core 1", 1),
            ("pin core 1 and lower priority to 3", 1),
            ("pin it and lower priority to 3", None),
            ("pin to 1, raise priority to 3", 1),
            ("pin CS[7] from core 0 to 1", 1), ("set affinity from 0 to 1", 1),
            ("pin to 1 instead of core 0", 1),
        ):
            with self.subTest(text=text):
                self.assertEqual(self._kind(text), ("pin", core))

    def test_core_that_the_trace_does_not_have(self) -> None:
        utils = [("Core_0", 40.0), ("Core_1", 60.0)]
        out = simulate_what_if(change="pin CS[7] to core 50", core_utils=utils)
        self.assertFalse(out["ok"])
        self.assertIn("50", out["message"])
        self.assertTrue(simulate_what_if(change="pin CS[7] to core 1", core_utils=utils)["ok"])

    def test_experiments_for_a_task_named_ping(self) -> None:
        out = run_optimization_experiments(
            task="Ping[5]",
            slices=[{"start": 0, "stop": 100, "duration": 100, "core": "Core_0"}],
            migrations=[{"time": t} for t in range(4)],
            blocking_gaps=[{"gap": 1000}],
            core_utils=[("Core_0", 40.0), ("Core_1", 60.0)])
        by_change = {e["change"]: e for e in out["experiments"]}
        cut = by_change["reduce mutex contention 50% for Ping[5]"]
        self.assertEqual(cut["simulated"]["blocking_ns"], 500)
        self.assertEqual(cut["deltas"]["load_balance_score"], 0)
        self.assertEqual(
            by_change["reduce migrations 50% for Ping[5]"]["simulated"]["migrations"], 2)

    def test_blocking_time_is_in_ns(self) -> None:
        """The trace is timed in µs; Runner[1] is off the CPU for 300 µs."""
        inputs = gather_simulation_inputs(_trace(), "Runner[1]")
        out = simulate_what_if(
            change="reduce mutex contention 50%", task="Runner[1]",
            blocking_gaps=inputs["blocking_gaps"])
        self.assertEqual(out["baseline"]["blocking_ns"], 300_000)
        self.assertEqual(out["deltas"]["blocking_ns"], -150_000)
        self.assertEqual(out["deltas"]["cost"], -0.15)


class VerifiedClaimTests(unittest.TestCase):
    """What verify_claim says is what the Evidence panel shows."""

    findings = [{"title": "Excessive core migration", "text": "CS[14] migrates"}]

    def _panel(self, claim, prev=None):
        out = verify_claim_tool(claim, findings=self.findings, evidence=[100])
        return out, merge_evidence_panel_payload(
            prev, extract_evidence_panel_payload("verify_claim", out))

    def _strong(self):
        return merge_evidence_panel_payload(None, extract_evidence_panel_payload(
            "find_critical_path", {"ok": True, "data": {"task": "CS[14]", "path": [
                {"time": 1, "detail": "Core migration: a", "kind": "migration"},
                {"time": 2, "detail": "Sync / mutex: b", "kind": "sync"}]}}))

    def test_rejected_claim(self) -> None:
        prev = self._strong()
        before = prev["evidence_score"]
        self.assertEqual(conclusion_status_from_payload(prev), "correlated")
        out, panel = self._panel("Mutex contention stalls Low", prev)
        self.assertEqual(out["data"]["verdict"], "rejected")
        self.assertEqual(panel["conclusion"], "Rejected: Mutex contention stalls Low")
        self.assertEqual(panel["verification"]["verdict"], "rejected")
        self.assertIn("not mutex", panel["verification"]["reason"])
        self.assertIs(panel["validation"]["ok"], False)
        self.assertEqual(panel["evidence_score"], before)
        self.assertFalse(panel["evidence_quality"]["flags"]["metric_correlation"])
        self.assertNotEqual(conclusion_status_from_payload(panel), "confirmed")
        text = format_evidence_panel_markdown(panel, "English")
        self.assertIn("| evidence lookup | Not observed", text)
        self.assertIn("| agrees with findings | Not observed", text)
        self.assertNotIn("Performance comparison", text)

    def test_verdict_outlives_later_tools_and_the_final_reply(self) -> None:
        panel = self._panel("Mutex contention stalls Low", self._strong())[1]
        later = challenge_conclusion_tool("Mutex", findings=self.findings)
        panel = merge_evidence_panel_payload(
            panel, extract_evidence_panel_payload("challenge_conclusion", later))
        panel["validation"] = {"ok": True}
        panel["evidence_quality"] = {"band": "strong", "flags": {"direct_evidence": True}}
        self.assertEqual(conclusion_status_from_payload(panel), "suspected")
        # New evidence of its own, or a claim that holds, ends it.
        self.assertNotIn("verification", merge_evidence_panel_payload(panel, self._strong()))
        panel = self._panel("CS migrates", panel)[1]
        self.assertEqual(panel["verification"]["verdict"], "confirmed")
        self.assertIs(panel["validation"]["ok"], True)
        self.assertEqual(conclusion_status_from_payload(panel), "confirmed")


class BusyTaskTests(unittest.TestCase):
    """More rows than the 40 that a tool result shows."""

    def _busy_trace(self):
        trace = _trace()
        mk = "\x001\x00Runner"
        trace.seg_map_by_merge_key[mk] = [
            TaskSegment(task="Runner[1]", start=i * 1000, end=i * 1000 + 100,
                        core=f"Core_{i % 2}") for i in range(200)]
        trace.migrations_by_mk = {mk: [
            {"ns": i * 1000, "from_core": f"Core_{(i + 1) % 2}", "to_core": f"Core_{i % 2}"}
            for i in range(1, 200)]}
        return trace

    def test_events_around_a_late_time(self) -> None:
        trace = self._busy_trace()
        for at in (100_000, 190_000):
            out = find_critical_path_task(trace, "Runner[1]", timestamp=at)
            self.assertTrue(out["ok"], out["message"])
            times = [p["time"] for p in out["data"]["path"]]
            self.assertIn(at, times)
            self.assertLessEqual(max(abs(t - at) for t in times), 3000)
        # Too many events in the window, or no window: the nearest ones.
        for window in (0, 150_000):
            data = correlate_task_events(
                trace, "Runner[1]", around_time=150_000, window=window)["data"]
            times = [e["time"] for e in data["events"]]
            self.assertTrue(data["truncated"])
            self.assertEqual(times, sorted(times))
            self.assertLess(max(abs(t - 150_000) for t in times), 15_000)
            # The panel has room for 15 of them: around the time, not before it.
            panel = extract_evidence_panel_payload(
                "correlate_events", {"ok": True, "data": data})
            shown = [e["time"] for e in panel["evidence"]]
            self.assertEqual(len(shown), 15)
            self.assertEqual(shown, sorted(shown))
            self.assertIn(150_000, shown)
            self.assertGreater(max(shown), 150_000)

    def test_panel_shows_the_first_events_without_a_time(self) -> None:
        events = [{"time": t, "kind": "sync", "detail": "x"} for t in range(20)]
        panel = extract_evidence_panel_payload(
            "correlate_events", {"ok": True, "data": {"events": events}})
        self.assertEqual([e["time"] for e in panel["evidence"]], list(range(15)))

    def test_what_if_baseline_counts_everything(self) -> None:
        trace = self._busy_trace()
        base = what_if_estimate(
            "pin Runner[1] to core 1",
            **gather_simulation_inputs(trace, "Runner[1]"))["data"]["baseline"]
        self.assertEqual((base["migrations"], base["slices"]), (199, 200))
        gaps = gather_simulation_inputs(trace, "Runner[1]")["blocking_gaps"]
        # The trace is in us, the gaps are given in ns.
        self.assertEqual(sum(g["gap"] for g in gaps), 199 * 900 * 1000)
        # What the model is shown stays short.
        shown = query_raw_metric(trace, "Runner[1]", "execution")["data"]
        self.assertEqual((len(shown["slices"]), shown["truncated"]), (40, True))


class BudgetTests(unittest.TestCase):
    """The rows of check_budget are measured when the model gives none."""

    def _check(self, budgets, **kw):
        return check_budget_finding(None, budgets, trace=_trace(), **kw)

    def test_longest_slice_and_wait_are_checked(self) -> None:
        for name in ("CS[14]", "cs[14]", "CS", "14"):
            with self.subTest(name=name):
                data = self._check({name: {"wcet_us": 250}})["data"]
                self.assertEqual(data["violations"], 1)
                self.assertEqual(data["tasks"][0]["task"], "CS[14]")
        data = self._check({"Runner[1]": {"wcet_us": 100, "blocking_us": 299}})["data"]
        self.assertEqual({c["metric"]: c["status"] for c in data["tasks"][0]["checks"]},
                         {"wcet_us": "pass", "blocking_max_us": "fail"})

    def test_values_are_in_microseconds(self) -> None:
        trace = _trace()
        trace.time_scale = "ms"
        out = check_budget_finding(None, {"CS[14]": {"wcet_us": 299_000}}, trace=trace)
        self.assertEqual(out["data"]["violations"], 1)

    def test_what_was_not_measured_is_said(self) -> None:
        out = self._check({"CS[14]": {"response_us": 5}, "Nope": {"wcet_us": 1}})
        self.assertEqual(out["data"]["not_measured"],
                         ["Nope (no such task)", "CS[14] response_us"])
        self.assertIn("CS[14] response_us", out["message"])

    def test_a_budget_without_a_limit_is_said(self) -> None:
        for bad in (100, {"wcet": 100}, {"wcet_us": "fast"}, {}):
            with self.subTest(budget=bad):
                out = self._check({"CS[14]": bad})
                self.assertEqual(out["data"]["budgets_without_limit"], ["CS[14]"])
                self.assertFalse(out["data"]["budgets_applied"])
                self.assertIn("not checked, no limit given: CS[14]", out["message"])
                self.assertIn("wcet_us", out["message"])
        out = self._check({"CS[14]": {"wcet_us": 250}, "Runner[1]": 100})
        self.assertEqual(out["data"]["budgets_without_limit"], ["Runner[1]"])
        self.assertTrue(out["data"]["budgets_applied"])
        self.assertEqual(out["data"]["violations"], 1)
        out = self._check({"Runner[1]": {"blocking_us": 299}})
        self.assertNotIn("budgets_without_limit", out["data"])

    def test_values_of_the_model_are_kept(self) -> None:
        out = check_budget_finding(
            [{"task": "CS[14]", "wcet_us": 7}], {"CS[14]": {"wcet_us": 8}}, trace=_trace())
        self.assertEqual(out["data"]["violations"], 0)
        self.assertEqual(len(out["data"]["tasks"]), 1)
        self.assertNotIn("not_measured", out["data"])

    def test_limits_that_the_model_gave_no_value_for_are_measured(self) -> None:
        rows = [{"task": "Runner[1]", "wcet_us": 7}]
        out = check_budget_finding(
            rows, {"Runner[1]": {"wcet_us": 8, "blocking_us": 299, "response_us": 5}},
            trace=_trace())
        self.assertEqual(
            [(t["task"], {c["metric"]: c["status"] for c in t["checks"]})
             for t in out["data"]["tasks"]],
            [("Runner[1]", {"wcet_us": "pass", "blocking_max_us": "fail"})])
        self.assertEqual(out["data"]["not_measured"], ["Runner[1] response_us"])
        self.assertEqual(rows, [{"task": "Runner[1]", "wcet_us": 7}])

    def test_long_times_keep_their_digits(self) -> None:
        def details(row, budget):
            out = check_budget_finding([{"task": "X", **row}], {"X": budget})
            return [c["detail"] for c in out["data"]["tasks"][0]["checks"]]

        row = {"wcet_us": 1234567.891, "blocking_max_us": 12345.678}
        self.assertEqual(details(row, {"wcet_us": 1000000}),
                         ["1234567.891 / 1000000 µs (+23.5%)", "12345.678 µs"])
        self.assertEqual(details(row, {"wcet_us": 2000000.5}),
                         ["1234567.891 / 2000000.5 µs", "12345.678 µs"])

    def test_measured_nanoseconds_have_no_rounding_noise(self) -> None:
        trace = _trace()
        trace.time_scale = "ns"
        with patch("btf_viewer_pkg.ai_tools.query_raw_metric",
                   return_value={"data": {"count": 1, "max": 9}}):
            out = check_budget_finding(None, {"CS[14]": {"wcet_us": 1}}, trace=trace)
        self.assertEqual(out["data"]["tasks"][0]["checks"][0]["detail"], "0.009 / 1 µs")


class BaselineTaskNameTests(unittest.TestCase):
    def test_any_spelling_of_the_task(self) -> None:
        trace = _trace()
        mk = "\x0014\x00CS"
        trace.task_repr[mk] = "[0/14]CS"
        win = SimpleNamespace(_trace=trace, _stats_panel=None)
        for name in ("CS[14]", "cs[14]", "14", "CS"):
            with self.subTest(name=name):
                snap = MainWindow._ai_current_task_metrics_snapshot(win, name)
                self.assertEqual(list(snap["tasks"]), ["CS[14]"])
                self.assertIn("3 metric", baseline_score_finding(snap, task=name)["message"])

    def test_baseline_stored_under_the_raw_name(self) -> None:
        old = {"version": 2, "samples": 2, "tasks": {
            "[0/14]CS": {"wcet_us": {"n": 2, "mean": 10.0, "m2": 2.0}}}}
        snap = {"tasks": {"CS[14]": {"wcet_us": 100.0}}}
        self.assertEqual(len(score_against_baseline(old, snap)["flagged"]), 1)
        new = update_baseline_profile(old, snap)
        self.assertEqual(list(new["tasks"]), ["[0/14]CS"])
        self.assertEqual(new["tasks"]["[0/14]CS"]["wcet_us"]["n"], 3)


class ReportTests(unittest.TestCase):
    def test_csv_and_labels_keep_all_digits(self) -> None:
        text = build_ai_report_csv(gui={"cursors": [3087194, 3133007.0, 3133007.5]})
        self.assertIn("gui,cursors,3087194;3133007;3133007.5", text)
        self.assertIn("3087194.5", summarise_tool_call(
            "set_cursors", {"timestamps": [3087194.5]}))

    def test_html_points_at_the_cursors_and_time_zero(self) -> None:
        html = build_ai_report_html(
            meta={}, gui={"cursors": [1000, 2000]}, findings="",
            annotations=[{"time": 0, "note": "begin"}, {"note": "no time"}],
            conversation_html="",
            evidence_payload={"conclusion": "x", "evidence": [
                {"label": f"point{t}", "time": t, "start": t, "stop": t}
                for t in (999, 1000, 1500, 2000)]})
        self.assertIn("<tr><td>0</td><td>begin</td></tr>", html)
        self.assertIn("<tr><td></td><td>no time</td></tr>", html)
        self.assertEqual(html.count("Excluded"), 1)


class HypothesisStatusTests(unittest.TestCase):
    findings = [{"title": "Blocking latency", "severity": "warning",
                 "text": "CS[14] block, priority inherit", "evidence": [{"time": 5}]}]

    def _window(self, payload=None):
        win = SimpleNamespace(
            _trace=_trace(), _ai_tool_undo=[], _active_tab=None,
            _ai_panel=SimpleNamespace(_evidence_payload=payload),
            _stats_panel=SimpleNamespace(
                build_analysis_findings=lambda: (self.findings, "")))
        for name in ("_ai_dispatch_one", "_ai_current_hypotheses",
                     "_ai_current_investigation", "_ai_execute_tools"):
            setattr(win, name, getattr(MainWindow, name).__get__(win))
        return win

    def _run(self, win, *changes):
        """One round of calls; the panel gets the results after it."""
        results = win._ai_execute_tools([
            {"name": "manage_hypotheses",
             "arguments": {"hypothesis_id": hid, "status": status}}
            for hid, status in changes])
        for res in results:
            new = extract_evidence_panel_payload("manage_hypotheses", res)
            if new:
                win._ai_panel._evidence_payload = merge_evidence_panel_payload(
                    win._ai_panel._evidence_payload, new)
        return results

    def _statuses(self, win):
        return {h["id"]: h["status"]
                for h in win._ai_panel._evidence_payload["hypotheses_managed"]}

    def test_earlier_statuses_stay(self) -> None:
        start = extract_evidence_panel_payload(
            "investigate", investigate_finding(self.findings))
        for rounds in ([("h1", "rejected"), ("h2", "supported")],), \
                ([("h1", "rejected")], [("h2", "supported")]):
            win = self._window(dict(start))
            for changes in rounds:
                self._run(win, *changes)
            self.assertEqual(self._statuses(win), {
                "h1": "rejected", "h2": "supported", "h3": "need_evidence"})

    def _look(self, win, tool, *before):
        """One round that ends with *tool*; *before* are changes in the same round."""
        calls = [{"name": "manage_hypotheses",
                  "arguments": {"hypothesis_id": hid, "status": status}}
                 for hid, status in before] + [{"name": tool, "arguments": {}}]
        results = win._ai_execute_tools(calls)
        for call, res in zip(calls, results):
            self.assertTrue(res["ok"], res)
            win._ai_panel._evidence_payload = merge_evidence_panel_payload(
                win._ai_panel._evidence_payload,
                extract_evidence_panel_payload(call["name"], res))
        return results[-1]

    def test_another_look_at_the_finding_keeps_the_statuses(self) -> None:
        for tool in ("investigate", "explain_finding"):
            with self.subTest(tool=tool):
                win = self._window()
                self._look(win, "investigate")
                self.assertEqual(self._statuses(win)["h1"], "supported")
                self._run(win, ("h1", "rejected"))
                res = self._look(win, tool, ("h2", "supported"))
                self.assertEqual(
                    [h["status"] for h in res["data"]["hypotheses"]][:2],
                    ["rejected", "supported"])
                now = self._statuses(win)
                self.assertEqual((now["h1"], now["h2"]), ("rejected", "supported"))

    def test_the_finding_of_another_range_starts_anew(self) -> None:
        win = self._window()
        self._look(win, "investigate")
        self._run(win, ("h1", "rejected"))
        win._stats_panel.build_analysis_findings = lambda: (
            [{**self.findings[0], "text": "CS[15] block, priority inherit"}], "")
        self._look(win, "investigate")
        self.assertEqual(self._statuses(win)["h1"], "supported")

    def test_unknown_id_is_an_error(self) -> None:
        win = self._window()
        self._run(win, ("h1", "rejected"))
        res = self._run(win, ("h99", "supported"))[0]
        self.assertFalse(res["ok"])
        self.assertIn("h99", res["message"])
        self.assertEqual(self._statuses(win)["h1"], "rejected")

    def test_hypotheses_of_another_finding(self) -> None:
        current = [{"id": "h1", "hypothesis": "Uneven core placement", "status": "possible"},
                   {"id": "h2", "hypothesis": "Something else", "status": "rejected"}]
        out = manage_hypotheses_tool(self.findings, "h1", "supported", current=current)
        self.assertEqual([h["status"] for h in out["data"]["hypotheses"]],
                         ["supported", "rejected"])
        out = manage_hypotheses_tool(
            self.findings, "h1", "supported", finding_id="1", current=current)
        self.assertIn("Off-CPU blocking", out["data"]["hypotheses"][0]["hypothesis"])


if __name__ == "__main__":
    unittest.main()
