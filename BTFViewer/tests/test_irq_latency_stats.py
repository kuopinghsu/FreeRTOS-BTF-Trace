"""Interrupt latency STI summaries for Statistics and AI."""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.parser import (  # noqa: E402
    _parse_btf,
    format_interrupt_latency_ns,
    format_interrupt_latency_rejected,
    interrupt_latency_round1,
    interrupt_latency_plot_points,
    interrupt_latency_rejected_count,
    interrupt_latency_rows,
    interrupt_latency_summary,
    irq_latency_plot_key,
    parse_irq_latency_plot_key,
)
from btf_viewer_pkg.trace_health import _metric_availability  # noqa: E402
from btf_viewer_pkg.stats import _build_workflow_analysis_findings  # noqa: E402


def _ev(time, core, note, target="interrupt_latency"):
    return SimpleNamespace(time=time, core=core, target=target, note=note, event="trigger")


class TestInterruptLatencyRows(unittest.TestCase):
    def test_groups_by_core_and_irq_and_keeps_zero(self) -> None:
        trace = SimpleNamespace(sti_events=[
            _ev(10, "Core_0", "irq:7 ticks:0 hz:20000000"),
            _ev(20, "Core_0", "irq:7 ticks:59 hz:20000000"),
            _ev(30, "Core_1", "irq:7 ticks:100 hz:20000000"),
            _ev(40, "Core_0", "not a sample"),
            _ev(50, "Core_0", "irq:7 ticks:4 hz:20000000", target="TICK"),
        ], sti_events_by_target={})
        rows = interrupt_latency_rows(trace)
        self.assertEqual([(r["core"], r["irq"], r["count"]) for r in rows], [
            ("Core_0", 7, 2),
            ("Core_1", 7, 1),
        ])
        core0 = rows[0]
        self.assertEqual(core0["min_ns"], 0.0)
        self.assertAlmostEqual(core0["max_ns"], 2950.0)
        self.assertAlmostEqual(core0["jitter_ns"], 2950.0)
        self.assertEqual(core0["worst_time"], 20)
        self.assertEqual(format_interrupt_latency_ns(2950), "2.95 us")
        self.assertEqual(format_interrupt_latency_ns(59), "59 ns")
        self.assertEqual(interrupt_latency_rejected_count(trace), 1)
        self.assertEqual(
            format_interrupt_latency_rejected(1),
            "Warning: 1 malformed interrupt latency row excluded.",
        )
        oversized = SimpleNamespace(sti_events=[
            _ev(10, "Core_0", "irq:7 ticks:9999999999 hz:20000000"),
            _ev(20, "Core_128", "irq:7 ticks:12 hz:20000000"),
            _ev(30, "Core_0", "irq:7 ticks:12 hz:20000000 extra"),
        ], sti_events_by_target={})
        self.assertEqual(interrupt_latency_rows(oversized), [])
        self.assertEqual(interrupt_latency_rejected_count(oversized), 3)

    def test_scope_uses_marker_time(self) -> None:
        trace = SimpleNamespace(sti_events=[
            _ev(10, "Core_0", "irq:7 ticks:20 hz:20000000"),
            _ev(50, "Core_0", "irq:7 ticks:40 hz:20000000"),
        ], sti_events_by_target={})
        rows = interrupt_latency_rows(trace, 40, 60)
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["count"], 1)
        self.assertAlmostEqual(rows[0]["max_ns"], 2000.0)

    def test_finding_reports_tail(self) -> None:
        rows = interrupt_latency_rows(SimpleNamespace(sti_events=[
            _ev(10, "Core_2", "irq:7 ticks:40000 hz:20000000"),
        ], sti_events_by_target={}))
        summary = interrupt_latency_summary(rows)
        self.assertEqual(summary["worst_core"], "Core_2")
        findings = _build_workflow_analysis_findings(
            core_rows=[],
            exec_rows=[],
            block_rows=[],
            mig_rows=[],
            pair_rows=[],
            priority_rows=[],
            sync_rows=[],
            sync_issues=[],
            tick={},
            irq_latency_rows=rows,
        )
        hit = next(f for f in findings if f.get("id") == "irq_latency")
        self.assertEqual(hit["severity"], "warning")
        self.assertIn("Core_2", hit["text"])
        self.assertIn("2.000 ms", hit["text"])

    def test_finding_and_health_report_malformed_notes(self) -> None:
        trace = SimpleNamespace(
            sti_events=[
                _ev(10, "Core_0", "irq:7 ticks:59 hz:20000000"),
                _ev(20, "Core_0", "not a sample"),
            ],
            sti_events_by_target={},
            sti_channels=["interrupt_latency"],
            segments=[],
            core_names=["Core_0"],
        )
        rows = interrupt_latency_rows(trace)
        findings = _build_workflow_analysis_findings(
            core_rows=[],
            exec_rows=[],
            block_rows=[],
            mig_rows=[],
            pair_rows=[],
            priority_rows=[],
            sync_rows=[],
            sync_issues=[],
            tick={},
            irq_latency_rows=rows,
            irq_latency_rejected=interrupt_latency_rejected_count(trace),
        )
        hit = next(f for f in findings if f.get("id") == "irq_latency")
        self.assertIn("1 malformed interrupt latency row excluded", hit["text"])
        by = {
            a["metric"]: a
            for a in _metric_availability(trace, [], 0, 20, [])
        }
        self.assertEqual(by["Interrupt Latency"]["state"], "limited")
        malformed = SimpleNamespace(
            sti_events=[_ev(10, "Core_0", "not a sample")],
            sti_events_by_target={},
            sti_channels=["interrupt_latency"],
            segments=[],
            core_names=["Core_0"],
        )
        by_bad = {
            a["metric"]: a
            for a in _metric_availability(malformed, [], 0, 20, [])
        }
        self.assertEqual(by_bad["Interrupt Latency"]["state"], "unavailable")

    def test_plot_points_convert_ns_to_trace_units(self) -> None:
        trace = SimpleNamespace(
            time_scale="us",
            sti_events=[
                _ev(10, "Core_0", "irq:7 ticks:0 hz:20000000"),
                _ev(20, "Core_0", "irq:7 ticks:59 hz:20000000"),
                _ev(30, "Core_1", "irq:7 ticks:100 hz:20000000"),
            ],
            sti_events_by_target={},
        )
        self.assertEqual(parse_irq_latency_plot_key(irq_latency_plot_key("Core_0", 7)),
                         ("Core_0", 7))
        pts = interrupt_latency_plot_points(trace, "Core_0", 7)
        self.assertEqual([p[0] for p in pts], [10, 20])
        self.assertEqual(pts[0][1], 0.0)
        self.assertAlmostEqual(pts[1][1], 2.95)
        scoped = interrupt_latency_plot_points(trace, "Core_0", 7, 15, 25)
        self.assertEqual(len(scoped), 1)
        self.assertEqual(scoped[0][0], 20)

    def test_parser_keeps_extra_note_fields_and_rejects_them(self) -> None:
        text = "\n".join([
            "#version 2.2.0",
            "#timeScale ns",
            "0,Core_0,0,C,Core_0,0,set_frequency,20000000",
            "100,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20000000",
            "200,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20000000,extra",
            "300,Core_0,0,T,IDLE0[0],0,resume,",
            "400,Core_0,0,T,IDLE0[0],0,preempt,",
            "",
        ])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "irq.btf"
            path.write_text(text, encoding="utf-8")
            trace = _parse_btf(str(path))
        notes = [ev.note for ev in trace.sti_events if ev.target == "interrupt_latency"]
        self.assertEqual(notes, [
            "irq:7 ticks:12 hz:20000000",
            "irq:7 ticks:12 hz:20000000,extra",
        ])
        rows = interrupt_latency_rows(trace)
        self.assertEqual([(r["core"], r["irq"], r["count"]) for r in rows], [
            ("Core_0", 7, 1),
        ])
        self.assertEqual(interrupt_latency_rejected_count(trace), 1)


# Shared desktop↔web parity fixture: web/tests/irqLatency.test.js uses the
# same cases and expected values. Change both together.
IRQ_FORMAT_PARITY = [
    (0.5, "1 ns"), (2.5, "3 ns"), (999.5, "1000 ns"), (1125, "1.13 us"),
    (2950, "2.95 us"), (1_234_567, "1.235 ms"), (float("nan"), "—"),
]
IRQ_ROW_KEYS = [
    "core", "irq", "count", "min_ns", "avg_ns", "p50_ns", "p95_ns", "p99_ns",
    "max_ns", "jitter_ns", "worst_time", "hz",
]
IRQ_SUMMARY_KEYS = [
    "groups", "samples", "worst_core", "worst_irq", "worst_max_ns",
    "worst_p99_ns", "worst_jitter_ns", "worst_time", "min_ns",
]
IRQ_FINDING = {
    "id": "irq_latency",
    "title": "Interrupt latency tail",
    "text": "This is deadline-to-handler lateness; p99 jitter is high.",
}


class TestInterruptLatencyWebParity(unittest.TestCase):
    def test_format_rounds_half_up_like_web(self) -> None:
        for ns, text in IRQ_FORMAT_PARITY:
            with self.subTest(ns=ns):
                self.assertEqual(format_interrupt_latency_ns(ns), text)
        self.assertEqual(interrupt_latency_round1(0.25), 0.3)
        self.assertEqual(interrupt_latency_round1(1234.45), 1234.5)

    def test_ai_payload_keys_match_web(self) -> None:
        from btf_viewer_pkg.ai_tools import query_raw_metric
        trace = SimpleNamespace(sti_events=[
            _ev(10, "Core_0", "irq:7 ticks:3 hz:20000000"),
        ], sti_events_by_target={})
        data = query_raw_metric(trace, "*", "irq\tlatency")["data"]
        self.assertEqual(list(data["groups"][0]), IRQ_ROW_KEYS)
        self.assertEqual(list(data["summary"]), IRQ_SUMMARY_KEYS)

    def test_finding_routes_by_id_not_wording(self) -> None:
        from btf_viewer_pkg.findings_triage import finding_category
        from btf_viewer_pkg.stats_symptom_landing import recommend_symptom_from_finding
        self.assertEqual(finding_category(IRQ_FINDING), "general")
        self.assertEqual(recommend_symptom_from_finding(IRQ_FINDING), "unknown")
        self.assertEqual(recommend_symptom_from_finding(
            {"id": "missed_ticks", "title": "Estimated missed ticks"}), "unknown")


if __name__ == "__main__":
    unittest.main()
