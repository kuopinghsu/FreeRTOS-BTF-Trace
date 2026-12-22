"""Unit tests for Universal Evidence Navigation (Step 2)."""
from __future__ import annotations

import unittest

from btf_viewer_pkg.evidence_nav import (
    EVIDENCE_GLYPH,
    EVIDENCE_TOOLTIP,
    parse_evidence_timestamps,
    resolve_finding_evidence,
    resolve_timestamp_evidence,
)


class EvidenceNavTests(unittest.TestCase):
    def test_glyph_and_tooltip(self) -> None:
        self.assertEqual(EVIDENCE_GLYPH, "\u2197")
        self.assertIn("Scope", EVIDENCE_TOOLTIP)

    def test_only_jump_links_are_timestamps(self) -> None:
        self.assertEqual(
            parse_evidence_timestamps("jump:2000, Jump:7.5", "", None, "again jump:2000"), [2000, 7])
        # Durations, counts and rates; "132 slice" and "32 sync" once read as seconds.
        for text in ("NC[66] (Max 30.741 ms)", "132 slice deadline violation(s)",
                     "32 sync object(s)", "Rate=3132.19/s", "count 42 gaps", "1234567 segments"):
            self.assertEqual(parse_evidence_timestamps(text), [], text)

    def test_resolve_finding_from_evidence_list(self) -> None:
        finding = {
            "title": "Tail",
            "task": "Worker[3]",
            "evidence": [{"time": 1000}, {"time": 5000}],
        }
        out = resolve_finding_evidence(finding, [], 0, 10_000)
        self.assertTrue(out["ok"])
        self.assertEqual(out["ns"], 5000)
        self.assertTrue(out["multi"])
        self.assertEqual(out["task"], "Worker[3]")

    def test_a_quoted_duration_leads_to_its_slice_or_gap(self) -> None:
        def ev(kind, task, start, duration, jump):
            return {"kind": kind, "task": task, "mk": f"mk {task}", "start": start,
                    "stop": start + duration, "duration": duration, "jump_ns": jump}

        events = [ev("exec", "A[1]", 1000, 20, 1000), ev("exec", "A[1]", 5000, 90, 5000),
                  ev("block", "A[1]", 7000, 300, 7300), ev("inter", "A[1]", 1000, 4000, 5000),
                  ev("exec", "B[2]", 9000, 500, 9000)]

        def resolve(fid, title, text):
            finding = {"id": fid, "title": title, "text": text, "evidence_text": text}
            return resolve_finding_evidence(finding, events, 0, 10_000)

        out = resolve("exec_max", "Largest execution-time maxima", "A[1] (Max 90.000 ms), B[2] (Max 80 ms)")
        self.assertEqual(
            (out["ns"], out["task"], out["mk"], out["note"], out["multi"]),
            (5000, "A[1]", "mk A[1]", "Longest slice of A[1]", False))
        out = resolve("blocking", "Off-CPU", "A[1] (n=1, Max 300 ms)")
        self.assertEqual((out["ns"], out["note"]), (7300, "Longest off-CPU gap of A[1]"))
        # Its own time wins; a finding about a task goes to one of its episodes.
        self.assertEqual(resolve("exec_max", "", "A[1] at jump:1000")["ns"], 1000)
        out = resolve("top_cpu", "Highest CPU consumers", "A[1] (13.8%)")
        self.assertTrue(1000 <= out["ns"] <= 5000, out)
        # About the whole range: no moment to invent.
        for fid, text in (("load_balance_ok", "Load Balance Score 93% (σ=9.7%, G=0.068)"),
                          ("deadlines", "132 slice deadline violation(s)"),
                          ("sync_bounce", "32 sync object(s) with Core bounce > 0")):
            out = resolve(fid, "", text)
            self.assertFalse(out["ok"], fid)
            self.assertIn("No locatable", out["reason"])

    def test_resolve_finding_missing(self) -> None:
        out = resolve_finding_evidence({"title": "x"}, [], 0, 0)
        self.assertFalse(out["ok"])
        self.assertIn("No locatable", out["reason"])

    def test_resolve_timestamp_clamps(self) -> None:
        out = resolve_timestamp_evidence(
            50, task="T", time_min=100, time_max=200)
        self.assertTrue(out["ok"])
        self.assertEqual(out["ns"], 100)

    def test_resolve_timestamp_invalid(self) -> None:
        out = resolve_timestamp_evidence(None)
        self.assertFalse(out["ok"])


if __name__ == "__main__":
    unittest.main()
