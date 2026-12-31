"""Phase 1–3 planner tools (Desktop)."""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg.ai_planner import (  # noqa: E402
    assess_evidence_sufficiency,
    build_causal_chain,
    cluster_findings,
    detect_contradictions,
    find_similar_investigations,
    generate_experiment_plan,
    generate_fingerprint,
    experiment_outcomes,
    load_experiment_outcomes,
    plan_investigation,
    record_experiment_outcome,
    regression_localize,
    score_hypotheses,
    score_investigation_metrics,
    set_experiment_outcomes,
    suggest_scope,
)
from btf_viewer_pkg.ai_tools import (  # noqa: E402
    AI_TOOL_PLAN_INVESTIGATION,
    AI_VIEWER_TOOL_NAMES,
    is_query_tool,
    validate_tool_call,
)


class PlannerTests(unittest.TestCase):
    def setUp(self) -> None:
        set_experiment_outcomes([])
        self.findings = [
            {
                "id": "mig1",
                "title": "Migration thrash",
                "text": "CS[22] ping-pong between cores",
                "task": "CS[22]",
                "severity": "error",
                "evidence": [{"time": 1060000, "label": "migration: burst"}],
            },
            {
                "id": "dl1",
                "title": "Deadline miss",
                "text": "CS[22] missed deadline after migrations",
                "task": "CS[22]",
                "severity": "error",
            },
        ]

    def test_saved_outcomes_are_loaded_before_recording(self) -> None:
        saved = '[{"id": "E1", "change": "pin"}, "junk", {"id": "E2"}]'
        load_experiment_outcomes(saved)
        rec = record_experiment_outcome(change="raise", findings=self.findings)
        self.assertEqual(rec["outcome"]["id"], "E3")
        self.assertEqual([r["id"] for r in experiment_outcomes()], ["E1", "E2", "E3"])
        # JSON that is not a list says nothing about the saved outcomes.
        load_experiment_outcomes("{}")
        self.assertEqual(len(experiment_outcomes()), 3)
        for nothing in ("", None, "[oops"):
            set_experiment_outcomes([{"id": "E1"}])
            load_experiment_outcomes(nothing)
            self.assertEqual(experiment_outcomes(), [])

    def test_plan_and_scope(self) -> None:
        plan = plan_investigation(self.findings, question="Why did CS[22] miss?")
        self.assertTrue(plan["ok"])
        self.assertTrue(plan["hypotheses"])
        self.assertIn("detect_contradictions", plan["steps"])
        scope = suggest_scope("Why did CS[22] miss its deadline?", self.findings)
        self.assertEqual(scope["task"], "CS[22]")
        self.assertTrue(scope["apply_scope"])

    def test_scope_is_the_finding_that_the_question_names(self) -> None:
        findings = [
            {"id": "a", "title": "Load imbalance with cores", "text": "x",
             "evidence": [{"time": 5}]},
            {"id": "b", "title": "Blocked", "text": "LP[1] waits for High[3]"},
            {"id": "c", "title": "Blocked", "text": "High[3] waits",
             "evidence": [{"time": 70}]},
            {"id": "d", "title": "Long slice", "text": "HLP[1] (n=2)"},
        ]
        for question, want in (
            ("What is wrong with High[3]?", ("c", "High[3]", 70.0)),
            ("why does HLP[1] run so long?", ("d", "HLP[1]", None)),
            ("why LP[1]?", ("b", "LP[1]", None)),
            # Without a task: the words, but not the common ones.
            ("What is with this long slice?", ("d", "HLP[1]", None)),
            ("What is wrong with it?", ("a", "", 5.0)),
        ):
            with self.subTest(question):
                scope = suggest_scope(question, findings)
                self.assertEqual(
                    (scope["finding_id"], scope["task"], scope["time_lo"]), want)
        # A task that only the list of another finding mentions.
        scope = suggest_scope("Why High[3]?", findings[:2])
        self.assertEqual((scope["finding_id"], scope["task"]), ("b", "High[3]"))
        self.assertEqual(scope["related_tasks"], ["LP[1]"])

    def test_scope_of_a_task_named_without_its_id(self) -> None:
        findings = [
            {"id": "a", "title": "Longest slices", "text": "Med[4] high share, long slice"},
            {"id": "b", "title": "Blocked", "text": "Runner[1] waits for High[3]"},
            {"id": "c", "title": "Blocked", "text": "High[3] waits"},
            {"id": "d", "title": "Slices", "text": "LP[5], HLP[6] (n=2)"},
        ]
        for question, want in (
            ("Why does Runner have such a long slice?", ("b", "Runner[1]")),
            ("why does runner wait?", ("b", "Runner[1]")),
            ("Why does High wait?", ("c", "High[3]")),
            ("Why HLP?", ("d", "HLP[6]")),
            ("Why LP?", ("d", "LP[5]")),
            # An ordinary word, and another task of that name.
            ("why is latency high?", ("a", "Med[4]")),
            ("Why Runner[9]?", ("a", "Med[4]")),
        ):
            with self.subTest(question):
                scope = suggest_scope(question, findings)
                self.assertEqual((scope["finding_id"], scope["task"]), want)

    def test_patterns_are_not_found_inside_other_words(self) -> None:
        for text, want in (
            ("missed≈5. Investigate large TICK gaps", ["tick"]),
            ("why is latency high", []),
            ("p99 above the threshold", []),
            ("Largest blocking of CS[1]", ["blocking"]),
            ("clock drift", []),
            ("This is deadline-to-handler lateness, including interrupt masking.",
             ["preemption"]),
            ("Spinlock held, holding mutex", ["mutex", "blocking"]),
            ("Deadlock, unlock missing", ["mutex"]),
            ("CS[22] missed its deadline", ["deadline"]),
            ("why does CS[22] run late?", ["deadline"]),
        ):
            with self.subTest(text):
                counts = generate_fingerprint([{"title": "", "text": text}])["counts"]
                self.assertEqual([k for k, n in counts.items() if n], want)

    def test_measured_zero_is_a_value(self) -> None:
        hit = detect_contradictions(
            [{"title": "Mutex contention"}], hypothesis="mutex contention",
            metrics={"mutex_hold": 0, "execution": 50, "blocking": 0})
        self.assertEqual(hit["verdict"], "CONTRADICTED")
        self.assertEqual(len(hit["reasons"]), 2)
        # A missing value still falls back to the other key.
        hit = detect_contradictions(
            [], hypothesis="mutex contention", metrics={"mutex_hold": None, "hold": 0})
        self.assertEqual(hit["verdict"], "CONTRADICTED")

    def test_contradiction_and_stop(self) -> None:
        hit = detect_contradictions(
            self.findings,
            hypothesis="Mutex contention causes deadline miss",
            metrics={"execution": 42, "blocking": 3, "mutex_hold": 0},
        )
        self.assertEqual(hit["verdict"], "CONTRADICTED")
        scored = score_hypotheses(plan_investigation(self.findings)["hypotheses"],
                                  findings=self.findings, contradictions=[hit])
        self.assertTrue(scored)
        stop = assess_evidence_sufficiency(
            self.findings,
            tools_run=["investigate", "correlate_events"],
        )
        self.assertIn(stop["recommendation"], ("STOP INVESTIGATION", "CONTINUE"))

    def test_cluster_fingerprint_similar_causal_plan(self) -> None:
        cl = cluster_findings(self.findings)
        self.assertGreaterEqual(cl["incidents"][0]["count"], 1)
        fp = generate_fingerprint(self.findings)
        self.assertIn(fp["scheduling"]["migration"], ("HIGH", "MEDIUM"))
        rec = record_experiment_outcome(
            change="pin CS[22] to Core_0",
            predicted="migrations -50%",
            actual="migrations -50%",
            findings=self.findings,
        )
        self.assertEqual(rec["outcome"]["quality"], "GOOD")
        sim = find_similar_investigations(self.findings)
        self.assertEqual([m["id"] for m in sim["matches"]], ["E1"])
        chain = build_causal_chain(self.findings)
        self.assertTrue(chain["edges"])
        self.assertIn("causation", chain["disclaimer"])
        loc = regression_localize(
            {"execution": 131, "migrations": 10},
            {"execution": 100, "migrations": 3},
            findings=self.findings,
        )
        self.assertIn("migration", loc["likely_mechanism"])
        plan = generate_experiment_plan(self.findings)
        self.assertTrue(plan["experiments"])

    def test_phase3_metrics_and_tool_schema(self) -> None:
        m = score_investigation_metrics(
            expected={"tasks": ["CS[22]"]},
            actual_conclusion="CS[22] migration thrash",
            tools=["plan_investigation", "detect_contradictions",
                   "assess_evidence_sufficiency"],
            passed=True,
            finding_score=80,
        )
        for key in (
            "evidence_efficiency", "investigation_cost", "false_confidence",
            "falsification_quality", "scope_accuracy", "stop_efficiency",
        ):
            self.assertIn(key, m)
        self.assertIn(AI_TOOL_PLAN_INVESTIGATION, AI_VIEWER_TOOL_NAMES)
        self.assertTrue(is_query_tool("plan_investigation"))
        args, err = validate_tool_call("detect_contradictions", {"hypothesis": "x"})
        self.assertFalse(err)
        self.assertEqual(args["hypothesis"], "x")


if __name__ == "__main__":
    unittest.main()
