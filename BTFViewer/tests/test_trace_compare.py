"""Trace Compare tables: summary extras, multi-section dict, empty sync."""
from __future__ import annotations

import re
import sys
import types
import unittest
from collections import defaultdict
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.parser import (  # noqa: E402
    BtfTrace,
    StiEvent,
    TaskSegment,
    _build_compare_csv,
    _build_compare_html,
    _build_trace_compare_rows,
    _parse_btf,
    _task_merge_key,
    _trace_summary_snapshot,
)


def _mini_trace(
    segs_by_label,
    *,
    cores=("Core_0", "Core_1"),
    ticks=(),
    time_max=10_000,
    sync_objects=None,
    lock_bounce_migration_ns=None,
):
    seg_map = {}
    task_repr = {}
    core_segs = defaultdict(list)
    segments = []
    for label, segs in segs_by_label.items():
        mk = _task_merge_key(label)
        task_repr[mk] = label
        built = [TaskSegment(task=label, start=s, end=e, core=c) for s, e, c in segs]
        seg_map[mk] = built
        segments.extend(built)
        for seg in built:
            core_segs[seg.core].append(seg)
    tick_sti = list(ticks)
    sti = [StiEvent(t, "Core_0", "TICK", "trigger", "") for t in tick_sti]
    return BtfTrace(
        time_scale="ns",
        tasks=list(seg_map.keys()),
        segments=segments,
        sti_events=sti,
        sti_channels=["TICK"] if tick_sti else [],
        sti_events_by_target={"TICK": sti} if tick_sti else {},
        time_min=0,
        time_max=time_max,
        seg_map_by_merge_key=seg_map,
        core_names=list(cores),
        core_segs=dict(core_segs),
        task_repr=task_repr,
        tick_sti_times=tick_sti,
        sync_objects=sync_objects or {},
        has_sync_object_instrumentation=bool(sync_objects),
        lock_bounce_migration_ns=frozenset(lock_bounce_migration_ns or ()),
    )


class TraceCompareTests(unittest.TestCase):
    def test_summary_includes_load_balance_and_tick(self):
        tr = _mini_trace(
            {
                "Worker[1]": [
                    (0, 4000, "Core_0"),
                    (0, 1000, "Core_1"),
                ],
                "IDLE[0]": [(4000, 10000, "Core_0")],
            },
            ticks=(0, 1000, 2000, 3000, 4000),
            time_max=10_000,
        )
        snap = _trace_summary_snapshot(tr)
        self.assertIsNotNone(snap["load_balance_score"])
        self.assertIsNotNone(snap["load_balance_sigma"])
        self.assertEqual(snap["tick_mode"], "TICK")
        self.assertEqual(snap["tick_count"], 5)
        self.assertIn(snap["tick_health"], ("good", "warning", "critical", "unknown"))

        tables = _build_trace_compare_rows(tr, tr)
        labels = [r[0] for r in tables["summary"]]
        self.assertIn("Load Balance Score", labels)
        self.assertIn("Load Balance σ", labels)
        self.assertIn("Context switches /s", labels)
        self.assertIn("Migrations /s", labels)
        self.assertIn("Blocking time /s", labels)
        self.assertIn("Tick health", labels)
        self.assertIn("Tick mode", labels)
        self.assertIn("Tick count", labels)
        self.assertIn("Missed ticks (est.)", labels)
        lb_row = next(r for r in tables["summary"] if r[0] == "Load Balance Score")
        self.assertTrue(str(lb_row[1]).endswith("%"))
        self.assertRegex(str(lb_row[1]), r"^\d+\.\d%$")
        self.assertIn("pp", str(lb_row[3]))

    def test_migrated_tasks_within_the_cursors(self):
        path = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"
        if not path.exists():
            self.skipTest("sample trace not available")
        tr = _parse_btf(str(path))
        span = tr.time_max - tr.time_min
        lo, hi = tr.time_min + span * 50 // 100, tr.time_min + span * 52 // 100
        moved = {m.merge_key for m in tr.migrations if lo <= m.ns <= hi}
        self.assertTrue(moved)
        self.assertEqual(_trace_summary_snapshot(tr, lo, hi)["migrated_tasks"], len(moved))
        self.assertEqual(
            _trace_summary_snapshot(tr, tr.time_min, tr.time_max)["migrated_tasks"],
            _trace_summary_snapshot(tr)["migrated_tasks"])

    def test_multi_section_dict_keys(self):
        tr_a = _mini_trace({
            "A[1]": [(0, 100, "Core_0"), (200, 350, "Core_0"), (400, 500, "Core_1")],
        })
        tr_b = _mini_trace({
            "A[1]": [(0, 80, "Core_0"), (150, 250, "Core_0")],
            "B[2]": [(0, 200, "Core_1")],
        })
        tables = _build_trace_compare_rows(tr_a, tr_b)
        expected = {
            "summary", "top", "core_util", "migrations", "execution",
            "blocking", "inter_arrival", "preemption", "sync",
            "response", "mutex_block", "shared_patterns", "trends", "shape", "evidence",
        }
        self.assertEqual(set(tables.keys()), expected)
        self.assertTrue(tables["core_util"])
        self.assertTrue(tables["execution"])
        self.assertTrue(tables["trends"])
        self.assertTrue(any(r[0] == "A[1]" for r in tables["blocking"]))
        # Runs is the number of samples here, as on the web: one less than the slices.
        self.assertEqual(
            [r[1:3] for r in tables["inter_arrival"] if r[0] == "A[1]"], [[2, 1]])

        csv = _build_compare_csv("A", "B", False, tables)
        html = _build_compare_html("A", "B", False, tables)
        self.assertIn("BTFViewer", html)
        self.assertIn('class="report-head"', html)
        self.assertIn('class="brand-icon"', html)
        self.assertIn('fill="#1C3A6E"', html)
        self.assertIn('class="report-toc"', html)
        self.assertIn("Table of Contents", html)
        self.assertIn("<details", html)
        self.assertIn("Overview", html)
        self.assertIn("Notable Changes", html)
        self.assertIn("Baseline A", html)
        self.assertIn("Candidate B", html)
        self.assertIn("Δ = Baseline A", html)
        for section in (
            "Core Utilization", "Execution Time", "Off-CPU Gap",
            "Inter-Arrival Time", "Sync Objects", "Response P99", "Mutex Blocking",
            "Shared Patterns", "Trends",
        ):
            self.assertIn(section, csv)
            self.assertIn(section, html)
        self.assertIn("Cores A", csv)
        self.assertIn("Primary A", csv)
        self.assertIn("Max A", csv)
        self.assertRegex(html, r'<details class="report-card" id="sec-overview" open>')
        self.assertIn("compare-chart", html)
        self.assertIn("hydrateTraceCompareCharts", html)
        self.assertIn("Preemption count profile", html)
        self.assertIn("Synchronization activity profile", html)
        self.assertIn("Load-balance trend", html)
        self.assertIn("compare-chart-active", html)
        self.assertIn("compare-bar-in", html)
        self.assertIn("Core Utilization", html)
        self.assertIn("Summary changes", html)
        # Paired A/B bars lead the ranked tables and replace the Core
        # Utilization SVG; the migration delta chart replaces the Δ heatmap.
        self.assertIn('class="compare-visual"', html)
        self.assertIn('class="paired-bars"', html)
        self.assertIn('class="paired-fill a"', html)
        self.assertIn('class="paired-fill b"', html)
        self.assertIn("Top CPU consumers", html)
        self.assertIn("Core utilization", html)
        self.assertIn("Largest execution-time changes", html)
        self.assertIn("Largest blocking-time changes", html)
        self.assertIn("Largest inter-arrival changes", html)
        # The delta chart's stylesheet ships with the report; its markup is
        # covered by the unit test, since this fixture has no non-zero deltas.
        self.assertIn(".migration-delta-unified .delta-bars", html)
        self.assertNotIn("Core Utilization Baseline A vs Candidate B", html)
        self.assertNotIn("Migration count change heatmap", html.split("compare-visual")[0])
        # Series tones, one shared bar geometry, no retired literals.
        self.assertIn("var(--series-a)", html)
        self.assertIn("var(--series-b)", html)
        self.assertIn('html[data-theme="dark"] .paired-fill.a', html)
        self.assertIn("repeating-linear-gradient", html)
        self.assertIn('html[data-theme="dark"] .cmp-chart-bar.minus', html)
        self.assertIn("--std-bar-h: 10px", html)
        self.assertIn("--row-hover-bg", html)
        # Bars hover like the statistics export and carry row tooltips.
        self.assertIn(".paired-row:hover .paired-track", html)
        self.assertIn(".paired-row:hover .paired-fill", html)
        self.assertIn(".migration-delta-unified .delta-row:hover .delta-track", html)
        self.assertRegex(html, r'<div class="paired-row" title="[^"]+: A [^"]+ \u00b7 B ')
        # Verdict badge colours remain; SVG chart axis + bars use blue series.
        self.assertIn("--success: #10B981;", html)
        self.assertIn("--success: #34D399;", html)
        self.assertIn("--danger: #E11D48;", html)
        self.assertIn("--danger: #FB7185;", html)
        self.assertIn(".cmp-chart-improved { fill: var(--series-a-text); }", html)
        self.assertIn(".cmp-chart-regressed { fill: var(--series-b-text); }", html)
        self.assertIn(".cmp-chart-bar.minus { fill: var(--series-a); }", html)
        self.assertIn(".cmp-chart-bar.plus { fill: var(--series-b); }", html)
        self.assertNotIn(".cmp-chart-bar.improved", html)
        self.assertNotIn(".cmp-chart-bar.regressed", html)
        self.assertIn('class="compare-decision"', html)
        self.assertIn('class="compare-verdict-banner tone-', html)
        self.assertRegex(html, r"<h2>Summary</h2>[\s\S]*class=\"compare-decision\"")
        self.assertIn("CPU A (%)", html)
        self.assertIn("Util A (%)", html)
        self.assertIn("Δ (pp)", html)
        self.assertIn("detail-note", html)
        # Metric shorthand lives on the owning table's note, not the top banner.
        self.assertNotIn("STI = software trace item", html.split("<h2>Overview</h2>")[1].split("<h2>Trace Quality / Comparability</h2>")[0])
        self.assertIn("σ = util stddev.", html)          # Summary note
        self.assertIn("Ping = A↔B core ping-pong; /tick", html)  # Core Migrations note
        self.assertIn("STI = software trace item.", html)        # Sync Objects note
        self.assertIn("P99 = 99th percentile.", html)            # Response P99 note
        self.assertIn("Metric glossary,", csv)
        self.assertIn("Search table", html)
        self.assertIn("Show all", html)
        # Each interactive table offers a per-table CSV download.
        self.assertIn('class="table-csv table-action"', html)
        self.assertIn("text/csv", html)
        self.assertIn("toc-count", html)
        self.assertIn("report-toc-lead", html)
        self.assertIn("CPU &amp; Cores", html)
        self.assertIn("Expand all", html)
        self.assertIn("Collapse all", html)
        self.assertIn('data-toc="expand"', html)

    def test_html_export_includes_every_task_when_unlimited(self):
        segs_a = {f"W[{i}]": [(0, 50 + i, "Core_0")] for i in range(16)}
        segs_b = {f"W[{i}]": [(0, 40 + i, "Core_0")] for i in range(16)}
        tr_a = _mini_trace(segs_a, cores=("Core_0",))
        tr_b = _mini_trace(segs_b, cores=("Core_0",))
        capped = _build_trace_compare_rows(tr_a, tr_b)
        full = _build_trace_compare_rows(
            tr_a, tr_b, row_limit=None, top_limit=None)
        self.assertEqual(len(capped["top"]), 10)
        self.assertEqual(len(full["top"]), 16)
        self.assertEqual(len(capped["execution"]), 15)
        self.assertEqual(len(full["execution"]), 16)
        html = _build_compare_html("A", "B", False, full)
        self.assertIn("W[15]", html)
        self.assertIn("W[10]", html)

    def _slower_pair(self) -> list:
        """Two traces: each of 20 tasks runs 1 ms in A and 3 ms in B."""
        return [_mini_trace({f"W[{i}]": [(i * step, i * step + step, "Core_0")]
                             for i in range(20)}, cores=("Core_0",), time_max=20 * step)
                for step in (1_000_000, 3_000_000)]

    def test_ai_context_counts_all_changes(self):
        from btf_viewer_pkg.mainwindow import MainWindow
        from btf_viewer_pkg.ux_explore import compare_notable_changes
        traces = self._slower_pair()
        view = types.SimpleNamespace(_scene=types.SimpleNamespace(cursor_times=lambda: []))
        win = types.SimpleNamespace(_tabs=[
            types.SimpleNamespace(trace=t, path="", view=view) for t in traces])
        text = MainWindow._ai_build_compare_context(win, 0, 1)["findings_text"]
        cards = compare_notable_changes(_build_trace_compare_rows(
            *traces, row_limit=None, top_limit=None))["cards"]
        self.assertGreaterEqual(cards["regressions"], 20)
        self.assertIn(f"Status cards,regressions {cards['regressions']},", text)
        # The tables stay short, and say so.
        table = text.split("\nExecution Time\n")[1].split("\n\n")[0].splitlines()
        self.assertEqual(len(table), 1 + 15 + 1)
        self.assertEqual(table[-1], "… 5 more row(s) not listed")

    def test_paired_bars_of_times_have_a_unit(self):
        html = _build_compare_html("A", "B", False, _build_trace_compare_rows(
            *self._slower_pair(), row_limit=None, top_limit=None))
        bars = html.split("Largest execution-time changes")[1].split("<table")[0]
        self.assertRegex(bars, r'title="W\[\d+\]: A 1 ms · B 3 ms"')
        self.assertEqual(set(re.findall(r'paired-value">([^<]*)<', bars)), {"1 ms", "3 ms"})
        bars = html.split("Top CPU consumers")[1].split("<table")[0]
        self.assertEqual(set(re.findall(r'paired-value">([^<]*)<', bars)), {"5.0"})

    def test_empty_sync_still_works(self):
        tr = _mini_trace({"T[1]": [(0, 50, "Core_0")]}, cores=("Core_0",))
        tables = _build_trace_compare_rows(tr, tr)
        sync = tables["sync"]
        self.assertTrue(sync)
        labels = [r[0] for r in sync]
        self.assertIn("Sync objects", labels)
        self.assertIn("Lock-bounce migrations", labels)
        self.assertIn("Core Affinity Violations (bounce)", labels)
        self.assertEqual(sync[0][1], 0)
        self.assertEqual(sync[0][2], 0)
        # No load balance with a single core
        snap = _trace_summary_snapshot(tr)
        self.assertIsNone(snap["load_balance_score"])
        lb = next(r for r in tables["summary"] if r[0] == "Load Balance Score")
        self.assertEqual(lb[1], "—")
        self.assertEqual(lb[2], "—")

    def test_deadline_misses_use_settings_map(self):
        tr_a = _mini_trace({
            "Worker[1]": [(0, 100, "Core_0"), (200, 400, "Core_0")],
        }, cores=("Core_0",))
        tr_b = _mini_trace({
            "Worker[1]": [(0, 50, "Core_0"), (80, 120, "Core_0")],
        }, cores=("Core_0",))
        none = _build_trace_compare_rows(tr_a, tr_b)
        dl_none = next(r for r in none["summary"] if r[0] == "Deadline misses")
        self.assertEqual(dl_none[1], 0)
        self.assertEqual(dl_none[2], 0)

        tables = _build_trace_compare_rows(
            tr_a, tr_b, deadlines={"Worker[1]": 150})
        dl = next(r for r in tables["summary"] if r[0] == "Deadline misses")
        self.assertGreater(dl[1], 0)
        self.assertEqual(dl[2], 0)
        self.assertTrue(tables["response"])
        self.assertTrue(any(r[0] == "Worker[1]" for r in tables["response"]))

        # A plain name stands for every task of that name.
        for deadlines in ({"Worker": 150}, {"Worker": 1, "Worker[1]": 150}):
            by_name = _build_trace_compare_rows(tr_a, tr_b, deadlines=deadlines)
            self.assertEqual(by_name["summary"], tables["summary"], deadlines)
            self.assertEqual(by_name["shared_patterns"], tables["shared_patterns"], deadlines)

        # Deadlines are set in ns: 150 µs is met by the ns trace, missed in µs.
        tr_a.time_scale = "us"
        tables = _build_trace_compare_rows(
            tr_a, tr_a, deadlines={"Worker[1]": 150_000})
        dl_us = next(r for r in tables["summary"] if r[0] == "Deadline misses")
        self.assertEqual(dl_us[1:3], dl[1:2] * 2)
        tr_b.time_scale = "ns"
        tr_a.time_scale = "ns"
        tables = _build_trace_compare_rows(
            tr_a, tr_b, deadlines={"Worker[1]": 150_000})
        dl_ns = next(r for r in tables["summary"] if r[0] == "Deadline misses")
        self.assertEqual(list(dl_ns[1:3]), [0, 0])

    def test_top_tasks_lookup_uses_full_dataset(self):
        tr_a = _mini_trace({
            "W[0]": [(0, 1000, "Core_0")],
            "W[1]": [(0, 900, "Core_0")],
            "W[2]": [(0, 800, "Core_0")],
            "W[3]": [(0, 50, "Core_0")],
        }, cores=("Core_0",), time_max=1000)
        tr_b = _mini_trace({
            "W[0]": [(0, 40, "Core_0")],
            "W[1]": [(0, 30, "Core_0")],
            "W[2]": [(0, 20, "Core_0")],
            "W[3]": [(0, 900, "Core_0")],
        }, cores=("Core_0",), time_max=1000)
        tables = _build_trace_compare_rows(tr_a, tr_b, top_limit=3)
        by_name = {r[0]: r for r in tables["top"]}
        self.assertIn("W[2]", by_name)
        self.assertIn("W[3]", by_name)
        self.assertNotEqual(by_name["W[2]"][2], "—")
        self.assertNotEqual(by_name["W[3]"][1], "—")
        p99 = next(r for r in tables["summary"] if r[0] == "Response P99 (worst task)")
        self.assertIn("(", str(p99[1]))
        self.assertIn("(", str(p99[2]))


if __name__ == "__main__":
    unittest.main()
