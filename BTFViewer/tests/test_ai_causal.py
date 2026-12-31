"""Causal / temporal engines (Desktop)."""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: F401,E402 — applies QT_QPA_PLATFORM=offscreen
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.ai_causal import (  # noqa: E402
    analyze_distribution,
    analyze_periodicity,
    collect_periodicity_times,
    analyze_temporal_causality,
    build_task_dependency_graph,
    collect_dependency_edges,
    challenge_conclusion,
    close_investigation,
    cluster_incidents,
    decompose_response_time,
    investigation_memory,
    rank_root_causes,
    set_investigation_memory,
    summarize_investigation_context,
    verify_claim,
)
from btf_viewer_pkg.ai_tools import (  # noqa: E402
    AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY,
    AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH,
    AI_VIEWER_TOOL_NAMES,
    dependency_trace_context,
    distribution_trace_context,
    is_query_tool,
    periodicity_trace_context,
    validate_tool_call,
)
from btf_viewer_pkg.cli import _cli_load_trace  # noqa: E402


class CausalTests(unittest.TestCase):
    def setUp(self) -> None:
        set_investigation_memory([])
        self.findings = [
            {
                "id": "blk",
                "title": "Mutex blocking",
                "text": "CS[22] blocked waiting for Mutex held by Idle[1] jump:1000",
                "task": "CS[22]",
                "time": 1000,
            },
            {
                "id": "pre",
                "title": "Preemption",
                "text": "High[3] preempts CS[22] jump:2000",
                "task": "High[3]",
                "time": 2000,
            },
        ]

    def test_temporal_and_graph(self) -> None:
        chain = analyze_temporal_causality(self.findings, task="CS[22]")
        self.assertTrue(chain["ok"])
        self.assertGreaterEqual(len(chain["events"]), 1)
        graph = build_task_dependency_graph(self.findings)
        self.assertTrue(graph["nodes"])
        self.assertEqual(graph["source"], "findings")
        parts = decompose_response_time(self.findings, task="CS[22]")
        self.assertTrue(parts["parts"])
        ranked = rank_root_causes(self.findings)
        self.assertTrue(ranked["ranked"])

    def test_verify_and_challenge(self) -> None:
        hit = verify_claim(
            "CS[22] blocked on mutex",
            subject="CS[22]",
            findings=self.findings,
        )
        self.assertIn(hit["verdict"], ("confirmed", "rejected", "inconclusive"))
        alt = challenge_conclusion("mutex blocking", findings=self.findings)
        self.assertTrue(alt["ok"])

    def test_memory_and_close(self) -> None:
        stored = investigation_memory(
            "store",
            record={"finding": "Mutex blocking", "pattern": "mutex", "fix": "pin"},
            findings=self.findings,
        )
        self.assertEqual(stored["count"], 1)
        rec = investigation_memory("recall", findings=self.findings)
        self.assertTrue(rec["matches"])
        closed = close_investigation("mutex", findings=self.findings)
        self.assertEqual(closed["case"]["status"], "closed")

    def test_stats_and_summary(self) -> None:
        dist = analyze_distribution([1, 2, 3, 10], metric="ms")
        self.assertEqual(dist["n"], 4)
        self.assertEqual(dist["source"], "values")
        self.assertEqual(dist["p50"], 2)
        self.assertEqual(dist["p90"], 10)
        self.assertEqual(dist["p99.9"], 10)
        self.assertGreater(dist["stddev"], 0)
        self.assertGreater(dist["cv"], 0)
        self.assertEqual(dist["outlier_rate"], 0)
        tail = analyze_distribution([1] * 50 + [100])
        self.assertGreater(tail["outlier_rate"], 0)
        found = analyze_distribution(
            findings=[{"text": "blocked 12 ms jump:1000"}])
        self.assertEqual(found["source"], "findings")
        self.assertGreaterEqual(found["n"], 1)
        per = analyze_periodicity([10, 20, 30, 40])
        self.assertTrue(per["ok"])
        self.assertEqual(per["kind"], "stable period")
        self.assertEqual(per["expected"], 10)
        self.assertEqual(per["peak_to_peak"], 0)
        drift = analyze_periodicity(
            [0, 12, 24, 36], expected=10)
        self.assertEqual(drift["kind"], "period drift")
        jitter = analyze_periodicity(
            [0, 10, 19, 32, 41], expected=10)
        self.assertEqual(jitter["kind"], "release jitter")
        inter = analyze_periodicity(
            [0, 10, 20, 50],
            expected=10,
            findings=[{"title": "preempt", "text": "ISR preempts CS[22]"}],
        )
        self.assertEqual(inter["kind"], "scheduler interference")
        wcet = analyze_periodicity(
            [0, 10, 20, 30],
            expected=10,
            durations=[1, 8, 2, 9],
        )
        self.assertEqual(wcet["kind"], "execution-time variation")
        ticks = collect_periodicity_times(
            source="tick", tick_times=[0, 1000, 2000, 3000])
        self.assertEqual(ticks, [0.0, 1000.0, 2000.0, 3000.0])
        cl = cluster_incidents(self.findings, window_ns=500)
        self.assertTrue(cl["incidents"])
        summary = summarize_investigation_context(
            self.findings, tools_run=["investigate"], conclusion="mutex")
        self.assertEqual(summary["summary"]["finding_count"], 2)

    def test_btf_dependency_edges(self) -> None:
        holds = [
            {
                "kind": "mutex", "key": "mutex:M", "holder": "Holder[1]",
                "start_ns": 0, "stop_ns": 100, "duration_ns": 100,
            },
            {
                "kind": "mutex", "key": "mutex:M", "holder": "Waiter[2]",
                "start_ns": 100, "stop_ns": 150, "duration_ns": 50,
            },
        ]
        pre = [{"preemptor": "Hog[3]", "victim": "Waiter[2]", "count": 2, "weight": 80}]
        migs = [{"task": "Waiter[2]", "from_core": "Core_0", "to_core": "Core_1"}]
        pi = [{
            "task": "Holder[1]", "inherited": True, "start": 50, "stop": 100,
            "medium_tasks": ["Hog[3]"],
        }]
        kinds = {(e["from"], e["to"], e["kind"]) for e in collect_dependency_edges(
            sync_holds=holds, preemptions=pre, migrations=migs,
            priority_episodes=pi,
        )}
        self.assertIn(("Holder[1]", "mutex:M", "owns"), kinds)
        self.assertIn(("Waiter[2]", "mutex:M", "waits-for"), kinds)
        self.assertIn(("Holder[1]", "Waiter[2]", "blocks"), kinds)
        self.assertIn(("Hog[3]", "Waiter[2]", "preempts"), kinds)
        self.assertIn(("Waiter[2]", "Core_1", "migrates-to"), kinds)
        self.assertIn(("Holder[1]", "Waiter[2]", "inherits-priority-from"), kinds)
        self.assertNotIn(("Holder[1]", "Hog[3]", "inherits-priority-from"), kinds)
        graph = build_task_dependency_graph(
            [],
            sync_holds=holds,
            preemptions=pre,
            migrations=migs,
            priority_episodes=pi,
            task="Waiter[2]",
        )
        self.assertEqual(graph["source"], "btf")
        self.assertIn("Holder[1]", graph["responsible"])
        self.assertIn("Hog[3]", graph["responsible"])
        self.assertIn("BTF", graph["disclaimer"])

    def test_a_preempts_edge_counts_the_preemptions(self) -> None:
        edges = collect_dependency_edges(preemptions=[
            {"preemptor": "Hog[3]", "victim": "Low[2]", "count": 200, "weight": 80}])
        self.assertEqual([(e["count"], e["weight"]) for e in edges], [(200, 80.0)])

    def test_priority_is_inherited_from_the_waiter_only_if_it_is_known(self) -> None:
        def donors(holds, **episode):
            ep = {"task": "Low[1]", "inherited": True, "medium_tasks": ["Med[2]"], **episode}
            return [e["to"] for e in collect_dependency_edges(
                sync_holds=holds, priority_episodes=[ep])
                if e["kind"] == "inherits-priority-from"]

        def hold(key, holder, start, stop):
            return {"kind": "mutex", "key": key, "holder": holder,
                    "start_ns": start, "duration_ns": stop - start}

        one = [hold("mutex:A", "Low[1]", 0, 100), hold("mutex:A", "High[3]", 100, 120)]
        two = one + [hold("mutex:B", "Low[1]", 10, 90), hold("mutex:B", "Med[2]", 95, 99)]
        self.assertEqual(donors(one, start=50), ["High[3]"])
        self.assertEqual(donors(one, start=200), ["priority"])
        self.assertEqual(donors(one), ["priority"])
        self.assertEqual(donors(two, start=50), ["priority"])
        # A boost by vTaskPrioritySet() is not inheritance.
        self.assertEqual(donors(one, start=50, inherited=False, inversion_suspect=True), [])

    def test_the_example_trace_inherits_from_the_waiting_task(self) -> None:
        path = BTF_ROOT.parent / "tracedata" / "example.btf.gz"
        trace, error = _cli_load_trace(str(path))
        self.assertIsNotNone(trace, error)
        edges = collect_dependency_edges(**dependency_trace_context(trace))
        self.assertEqual(
            {(e["from"], e["to"], e["count"]) for e in edges
             if e["kind"] == "inherits-priority-from"},
            {("Low[63]", "High[65]", 3), ("Med[64]", "Low[63]", 3)})
        counts = {(e["from"], e["to"]): e["count"] for e in edges if e["kind"] == "preempts"}
        self.assertEqual(counts[("Med[64]", "Low[63]")], 228)

    def test_shares_come_from_times_not_from_task_ids(self) -> None:
        def findings(tid):
            return [
                {"title": "Highest CPU consumers",
                 "text": f"Largest share of active CPU time: Med[{tid}] (20.0%)."},
                {"title": "Largest execution-time maxima",
                 "text": f"Longest observed slices: Med[{tid}] (Max 500.000 µs)."},
                {"title": "Off-CPU gaps",
                 "text": f"blocked: Med[{tid}] (n=228, Max 0.500 ms), Low[1] (n=9, Max 1.500 ms)"},
                {"title": "Excessive core migration", "text": f"Med[{tid}] (Migr=595)"},
            ]
        for tid in (3, 9000):
            parts = decompose_response_time(findings(tid))
            self.assertEqual(
                [(p["bucket"], p["ms"], p["pct"]) for p in parts["parts"]],
                [("mutex_blocking", 1.5, 75.0), ("execution", 0.5, 25.0)])
            self.assertEqual(parts["findings_used"], 2)
            ranked = rank_root_causes(findings(tid))["ranked"]
            self.assertEqual([(r["id"], r["score"]) for r in ranked], [
                ("mutex_blocking", 0.75), ("execution", 0.25), ("migration", 0.0)])
            self.assertIn("note", ranked[2])
            self.assertNotIn("note", ranked[0])
            dist = analyze_distribution(findings=findings(tid))
            self.assertEqual((dist["n"], dist["min"], dist["max"]), (2, 0.5, 1.5))
            hyp = rank_root_causes([], hypotheses=[{"hypothesis": f"Med[{tid}] starves"}])
            self.assertEqual(hyp["ranked"][0]["score"], 0.55)
        # Without any time, each finding counts the same.
        ranked = rank_root_causes(self.findings)["ranked"]
        self.assertEqual([r["score"] for r in ranked], [0.5, 0.5])

    def test_a_claim_that_cannot_be_looked_up_is_inconclusive(self) -> None:
        for claim in ("中斷導致延遲", "CS[22] 被互斥鎖阻塞", "CS[22] wird zu oft verschoben"):
            for kwargs in ({}, {"evidence": ["jump:100"]}, {"subject": "CS[22]"}):
                out = verify_claim(claim, findings=self.findings, **kwargs)
                self.assertEqual(out["verdict"], "inconclusive", (claim, kwargs))
        checks = {c["check"]: c["ok"] for c in verify_claim(
            "CS[22] 被互斥鎖阻塞", findings=self.findings)["checks"]}
        self.assertEqual(checks, {"evidence_lookup": False, "tasks": True})
        checks = {c["check"]: c["ok"] for c in verify_claim(
            "XY[99] 被互斥鎖阻塞", findings=self.findings)["checks"]}
        self.assertEqual(checks, {"evidence_lookup": False, "tasks": False})
        self.assertEqual(verify_claim(
            "CS[22] blocked on mutex", findings=self.findings)["verdict"], "confirmed")
        self.assertEqual(verify_claim("mutex contention", findings=[
            {"title": "Excessive core migration"}])["verdict"], "rejected")

    def test_a_jump_time_counts_once_as_evidence(self) -> None:
        out = verify_claim("mutex", evidence=["jump:100", "200", 300], findings=self.findings)
        self.assertEqual(out["evidence_times"], [100.0, 200.0, 300.0])

    def test_percentiles_and_sigma_are_those_of_the_statistics_tables(self) -> None:
        from btf_viewer_pkg.stats import _hist_summarize
        for n in (1, 2, 4, 12, 20, 21, 1000):
            values = [float(v * v) for v in range(1, n + 1)]
            table, dist = _hist_summarize(values), analyze_distribution(values)
            for key in ("p50", "p95", "p99", "stddev"):
                self.assertAlmostEqual(dist[key], table[key], places=5, msg=(n, key))
        self.assertEqual(analyze_distribution(range(1, 1001))["p99.9"], 999)
        self.assertEqual(analyze_periodicity([0, 10, 30, 60, 100])["p50"], 20)

    def test_periodicity_of_a_task_is_not_that_of_the_tick(self) -> None:
        class _Seg:
            def __init__(self, start):
                self.start = start
                self.end = start + 1

        class _Trace:
            tasks = ["CS[22]"]
            tick_sti_times = [0, 1000, 2000, 3000]
            task_repr = {"CS[22]": "CS[22]"}
            seg_map_by_merge_key = {"CS[22]": [_Seg(t) for t in (0, 300, 600, 900)]}

        def run(task, **kwargs):
            return analyze_periodicity(**periodicity_trace_context(_Trace(), task), **kwargs)

        out = run("CS[22]")
        self.assertEqual((out["p50"], out["source"], out["task"]), (300, "release", "CS[22]"))
        out = run("CS[22]", source="tick")
        self.assertEqual((out["p50"], out["source"], out["task"]), (1000, "tick", ""))
        out = run("")
        self.assertEqual((out["p50"], out["source"], out["task"]), (1000, "tick", ""))
        # Too few releases in the window, or an unknown task: no answer, not the tick's.
        self.assertFalse(run("CS[22]", lo=500, hi=5000)["ok"])
        out = run("Nope[9]")
        self.assertFalse(out["ok"])
        self.assertIn("Nope[9]", out["message"])

    def test_tool_registration(self) -> None:
        self.assertIn(AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY, AI_VIEWER_TOOL_NAMES)
        self.assertTrue(is_query_tool(AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY))
        args, err = validate_tool_call(
            AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY, {"task": "CS[22]"})
        self.assertEqual(err, "")
        self.assertEqual(args["task"], "CS[22]")
        args, err = validate_tool_call(
            AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH, {"task": "Waiter[2]"})
        self.assertEqual(err, "")
        self.assertEqual(args["task"], "Waiter[2]")

    def test_dependency_trace_context_reads_sync_holds(self) -> None:
        class _Trace:
            sync_objects = {
                "mutex:M": {
                    "kind": "mutex",
                    "key": "mutex:M",
                    "ptr": "M",
                    "holds": [{
                        "start_ns": 10,
                        "stop_ns": 20,
                        "duration_ns": 10,
                        "holder_label": "A[1]",
                        "signal": False,
                    }],
                }
            }
            task_repr = {}
            priority_episodes = []

        ctx = dependency_trace_context(_Trace())
        self.assertEqual(ctx["sync_holds"][0]["holder"], "A[1]")
        self.assertEqual(ctx["sync_holds"][0]["key"], "mutex:M")

    def test_the_graph_finds_a_task_that_is_rarely_preempted(self) -> None:
        path = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"
        trace, error = _cli_load_trace(str(path))
        self.assertIsNotNone(trace, error)
        ctx = dependency_trace_context(trace)
        weights = [p["weight"] for p in ctx["preemptions"]]
        self.assertGreater(len(weights), 500)
        self.assertEqual(weights, sorted(weights, reverse=True))
        graph = build_task_dependency_graph(task="Aff[170]", **ctx)
        kinds = {(e["from"], e["kind"]) for e in graph["edges"] if e["to"] == "Aff[170]"}
        self.assertTrue(any(kind == "preempts" for _, kind in kinds), graph["edges"])
        near = {e[end] for e in graph["edges"] for end in ("from", "to")}
        self.assertLess(len(near), 10, "only what is around the task")
        self.assertEqual(len(build_task_dependency_graph(**ctx)["edges"]), 40)
        # Its neighbours have heavier edges than its own five.
        own = [p for p in ctx["preemptions"] if "QC[113]" in (p["preemptor"], p["victim"])]
        graph = build_task_dependency_graph(task="QC[113]", **ctx)
        shown = [e for e in graph["edges"] if "QC[113]" in (e["from"], e["to"])]
        self.assertGreaterEqual(len(shown), len(own))
        self.assertEqual(graph["edges"][:len(shown)], shown)
        self.assertEqual(len(graph["edges"]), 40)

    def test_response_time_of_a_task_leaves_out_the_times_of_others(self) -> None:
        findings = [
            {"title": "Largest execution-time maxima",
             "text": "Longest observed slices: Runner[1] (Max 839.000 µs), "
                     "Low[63] (Max 125.000 µs)."},
            {"title": "Off-CPU gaps",
             "text": "blocked: Med[64] (n=228, Max 9.000 ms), Low[63] (n=117, Max 6.969 ms)"},
            {"title": "Excessive core migration",
             "text": "High: Med[64] (Migr=30, Dwell=99.000 ms); Low[63] (Migr=22, Dwell=—)"},
            {"title": "Mutex wait", "text": "Low[63] waits 2 ms for Med[64]"},
        ]
        for task in ("Low[63]", "low"):
            parts = decompose_response_time(findings, task=task)["parts"]
            self.assertEqual({p["bucket"]: p["ms"] for p in parts},
                             {"mutex_blocking": 8.969, "execution": 0.125})
        # Without a task the longest of all counts.
        parts = decompose_response_time(findings)["parts"]
        self.assertEqual({p["bucket"]: p["ms"] for p in parts},
                         {"mutex_blocking": 11.0, "execution": 0.839, "migration": 99.0})

    def test_distribution_trace_context_tick_and_execution(self) -> None:
        class _Seg:
            def __init__(self, start, end):
                self.start = start
                self.end = end
                self.core = "Core_0"

        class _Trace:
            tasks = ["CS[22]"]
            tick_sti_times = [0, 1000, 2000, 4000]
            task_repr = {"CS[22]": "CS[22]"}
            seg_map_by_merge_key = {
                "CS[22]": [_Seg(0, 10), _Seg(20, 40)],
            }

        ticks = distribution_trace_context(_Trace(), metric="tick")
        self.assertEqual(ticks["values"], [1000, 1000, 2000])
        self.assertEqual(ticks["source"], "btf")
        execs = distribution_trace_context(_Trace(), "CS[22]", "execution")
        self.assertEqual(execs["values"], [10, 20])
        gaps = distribution_trace_context(_Trace(), "CS[22]", "blocking")
        self.assertEqual(gaps["values"], [10])


if __name__ == "__main__":
    unittest.main()
