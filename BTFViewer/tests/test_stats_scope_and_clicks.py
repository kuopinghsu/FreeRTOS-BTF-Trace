"""What the Statistics panel shows for a cursor range, and what a click on its
charts, percentiles, anomalies and matrices does."""
from __future__ import annotations

import csv
import os
import sys
import tempfile
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QComboBox, QPushButton, QTableWidget  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import (  # noqa: E402
    _dispatch_latency_by_mk,
    _exec_slice_samples,
    _parse_btf,
    _plot_point_segment,
    _task_metric_compare_by_name,
)
from btf_viewer_pkg.ux_explore import (  # noqa: E402
    harvest_mutex_holds, pair_mutex_waits, preemption_pairs)

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


@unittest.skipUnless(TRACE.is_file(), f"missing {TRACE}")
class StatsScopeAndClicksTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        cls.trace = _parse_btf(str(TRACE))
        cls.win = MainWindow()
        tab = cls.win._add_trace_tab(str(TRACE), cls.trace)
        tab.view.load_trace(cls.trace)
        cls.win._tab_widget.setCurrentIndex(0)
        cls.panel = cls.win._stats_panel
        cls.panel.rebuild(cls.trace)
        cls.app.processEvents()

    @classmethod
    def tearDownClass(cls) -> None:
        tests.destroy_main_window(cls.win)

    def setUp(self) -> None:
        self.panel.clear_plot_session()
        self.panel._scope_to_cursors = True
        self.panel._ai_enabled = True
        self.panel.set_cursor_times([], refresh_stats=False)
        self.scene = self.win._view._scene
        self.scene.set_highlighted_task(None)
        self.clicks = []
        self.panel.plot_point_clicked.connect(self._clicked)
        self.addCleanup(self.panel.plot_point_clicked.disconnect, self._clicked)

    def test_the_guide_names_the_symptom_of_the_top_finding(self) -> None:
        panel = self.panel
        self.addCleanup(panel._set_symptom_guide_open, False)
        self.addCleanup(panel.__dict__.pop, "build_analysis_findings", None)
        found = [{"id": "a", "severity": "info", "title": "Period jitter"},
                 {"id": "b", "severity": "warning", "title": "Migration thrashing"}]
        panel.build_analysis_findings = lambda: (found, "")
        panel._set_symptom_guide_open(True)
        self.assertEqual(panel._symptom_guide_rec.text(),
                         "Recommended from Findings: Migration / thrash")
        self.assertFalse(panel._symptom_guide_rec.isHidden())
        found[1] = {"id": "tick_health", "severity": "error", "title": "Missed ticks"}
        panel._refresh_open_symptom_guide()
        self.assertEqual(panel._symptom_guide_rec.text(),
                         "Recommended from Findings: Unknown issue")
        # Open it follows the Scope; what is left is no problem.
        del found[1]
        panel._refresh_open_symptom_guide()
        self.assertTrue(panel._symptom_guide_rec.isHidden())

    def _clicked(self, payload, ns, note) -> None:
        self.clicks.append((payload, ns, note))

    def _scope(self, *cursors: int) -> None:
        """Limit the statistics to *cursors*; without any, to nothing."""
        self.panel._scope_to_cursors = True
        self.panel.set_cursor_times(list(cursors), refresh_stats=False)

    def _table(self, section: str, first_header: str) -> QTableWidget:
        self.panel._set_section_collapsed(section, False)
        return next(
            t for t in self.panel._section_bodies[section].findChildren(QTableWidget)
            if t.horizontalHeaderItem(0).text() == first_header)

    # ---- CPU% -----------------------------------------------------------
    def test_cpu_share_counts_slices_cut_by_the_range(self) -> None:
        lo, hi = 1102493, 1103087
        top = {mk: pct for mk, _name, pct in
               self.panel._task_cpu_rows(self.trace, 1000, lo, hi)}
        for rows in (self.panel._exec_slice_rows(self.trace, lo, hi),
                     self.panel._exec_slice_rows_export(self.trace, lo, hi)):
            self.assertTrue(rows)
            for row in rows:
                self.assertAlmostEqual(row[3], top[row[0]], msg=row[1])
            self.assertEqual([r[3] for r in rows],
                             sorted((r[3] for r in rows), reverse=True))
        compared = _task_metric_compare_by_name(
            self.trace, _exec_slice_samples, lo, hi, include_cpu=True)
        self.assertAlmostEqual(compared["SM[31]"]["cpu"], 55.2, places=1)

    # ---- charts ---------------------------------------------------------
    def test_open_chart_is_empty_in_a_range_without_samples(self) -> None:
        by_mk = _dispatch_latency_by_mk(self.trace)
        mk = max(by_mk, key=lambda k: len(by_mk[k]["samples"]))
        core = self.trace.core_names[0]
        for key, kind in ((mk, "dispatch"), (core, "idle")):
            with self.subTest(kind):
                self._scope()
                self.panel._open_plot(self.trace, key, kind)
                dlg = self.panel._plot_dlg
                self.assertTrue(dlg._scatter._points)
                points = dlg._scatter._points
                lo = max(p[0] for p in points) + max(p[1] for p in points) + 1
                self._scope(lo, lo + 1)
                self.assertEqual(dlg._scatter._points, [])
                self.assertEqual(dlg._scope_detail, self.panel._plot_scope_banner()[2])
                dlg.grab()      # an empty chart can be drawn
                self._scope()
                self.assertEqual(len(dlg._scatter._points), len(points))

    def test_a_cell_without_samples_leaves_the_open_chart_alone(self) -> None:
        once = next(mk for mk, segs in self.trace.seg_map_by_merge_key.items() if len(segs) == 1)
        wait = next(iter(pair_mutex_waits(
            harvest_mutex_holds(self.trace), time_scale=self.trace.time_scale)))
        pair = preemption_pairs(self.panel._ux_events(self.trace, None, None))[0]
        for mk, kind, what in (
                (wait["waiter_mk"], "mutex_wait", {"mutex_object": wait["object"]}),
                (pair["victim_mk"], "preempt", {"preemptor": pair["preemptor"]})):
            with self.subTest(kind):
                self._scope()
                self.panel._open_plot(self.trace, mk, kind, **what)
                session = self.panel.capture_plot_session()
                points = len(self.panel._plot_dlg._scatter._points)
                self.assertTrue(points)
                self.panel._open_plot(self.trace, once, "block")
                self.assertEqual(self.panel.capture_plot_session(), session)
                self._scope(self.trace.time_min, self.trace.time_max)
                self.assertEqual(len(self.panel._plot_dlg._scatter._points), points)

    def test_open_histogram_shows_the_preemptions_of_every_task(self) -> None:
        self.panel._set_section_collapsed("distrib", False)
        boxes = self.panel._section_bodies["distrib"].findChildren(QComboBox)
        victims = {p["victim_mk"] for p in preemption_pairs(
            self.panel._ux_events(self.trace, None, None))}
        self.assertGreater(len(victims), 40)
        metric = next(b for b in boxes if b.findData("preempt") >= 0)
        tasks = next(b for b in boxes if b.findData(max(victims)) >= 0)
        metric.setCurrentIndex(metric.findData("preempt"))
        for mk in victims:
            tasks.setCurrentIndex(tasks.findData(mk))
            self.panel._distrib_open_btn.click()
            self.assertEqual((self.panel._plot_mk, self.panel._plot_kind), (mk, "preempt"))
            self.panel.clear_plot_session()

    def test_points_of_every_chart_without_payload_jump(self) -> None:
        tasks = list(self.trace.seg_map_by_merge_key)
        for kind, keys in (("idle", self.trace.core_names),
                           ("ready_gap", tasks), ("activation", tasks)):
            with self.subTest(kind):
                key = next(k for k in keys
                           if self.panel._build_plot_points(self.trace, k, kind))
                self.panel._open_plot(self.trace, key, kind)
                self.clicks.clear()
                point = self.panel._plot_dlg._scatter._points[0]
                self.panel._plot_dlg._on_scatter_click(point)
                self.assertEqual([c[1] for c in self.clicks], [point[0]])

    def test_a_point_after_2_31_ns_still_jumps(self) -> None:
        self.panel._plot_kind = "tick"
        self.addCleanup(setattr, self.panel, "_plot_kind", None)
        self.panel._on_plot_scatter_click(3_000_000_000, 5, None)
        self.assertEqual([c[1] for c in self.clicks], [3_000_000_000])
        bar, got = self.win._cursor_bar, []
        for signal in (bar.jump_requested, bar.cursor_delete_requested):
            signal.connect(got.append)
            self.addCleanup(signal.disconnect, got.append)
            signal.emit(3_000_000_000)
        self.assertEqual(got, [3_000_000_000] * 2)

    def test_a_response_highlights_the_slice_that_completes_it(self) -> None:
        mk, segs = max(self.trace.seg_map_by_merge_key.items(), key=lambda kv: len(kv[1]))
        points = self.panel._build_plot_points(self.trace, mk, "response")[1]
        start, _length, response = points[len(points) // 2]
        want = next(s for s in segs if s.end == response["stop"])
        self.addCleanup(self.win._annotations.clear)
        self.win._on_stats_plot_point_clicked(response, start, "r")
        self.assertEqual((self.scene._locked_task, self.scene._locked_ns), (mk, want.start))
        self.assertEqual([a.ns for a in self.win._annotations if a.note == "r"], [start])

    def test_a_mutex_wait_highlights_the_slice_after_it(self) -> None:
        mk, segs = max(self.trace.seg_map_by_merge_key.items(), key=lambda kv: len(kv[1]))
        segs = sorted(segs, key=lambda s: s.start)
        wait = {"waiter_mk": mk, "object": "m", "start": segs[0].end, "stop": segs[1].start}
        self.assertIs(_plot_point_segment(self.trace, wait), segs[1])
        # The slice that ends with the wait is not the one that goes on.
        self.assertIs(_plot_point_segment(self.trace, {**wait, "stop": segs[0].end}), segs[1])
        self.assertIsNone(_plot_point_segment(self.trace, {**wait, "stop": segs[-1].end}))
        self.assertIsNone(_plot_point_segment(self.trace, None))

    # ---- sections -------------------------------------------------------
    def test_a_section_opened_by_a_jump_is_saved_as_open(self) -> None:
        panel, saved = self.panel, []
        panel._set_section_collapsed("jitter", True)
        panel.section_collapsed_changed.connect(saved.append)
        self.addCleanup(panel.section_collapsed_changed.disconnect, saved.append)
        panel.scroll_to_section("jitter")
        self.assertEqual([flags["jitter"] for flags in saved], [False])
        panel.scroll_to_section("jitter")     # it is open: nothing to save
        self.assertEqual(len(saved), 1)

    # ---- tables ---------------------------------------------------------
    def test_dispatch_percentile_jumps_to_its_sample(self) -> None:
        by_mk = _dispatch_latency_by_mk(self.trace)
        mk = max(by_mk, key=lambda k: len(by_mk[k]["samples"]))
        latency_at = {seg.start: lat for _at, lat, seg in by_mk[mk]["points"]}
        ranked = sorted(by_mk[mk]["samples"])
        for p in (0.50, 0.95, 0.99):
            self.clicks.clear()
            self.panel._on_percentile_click(self.trace, mk, "dispatch", None, None, p)
            (_seg, ns, note), = self.clicks
            want = ranked[min(len(ranked), -int(-len(ranked) * p // 1)) - 1]
            self.assertEqual(latency_at[ns], want)
            self.assertIn(f"p{round(p * 100)} dispatch latency", note)

    def test_recurring_patterns_count_every_anomaly(self) -> None:
        table = self._table("patterns", "Task")
        shown = {(table.item(r, 0).text(), table.item(r, 1).text()): int(table.item(r, 2).text())
                 for r in range(table.rowCount())}
        self.assertGreater(sum(shown.values()), 12)    # the rows of Timeline Anomalies
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "s.csv"
            self.panel.write_statistics_csv_report(str(path))
            with open(path, newline="", encoding="utf-8-sig") as fh:
                rows = list(csv.reader(fh))
        at = next(i for i, r in enumerate(rows) if r and r[0].startswith("Recurring Patterns"))
        exported = {}
        for row in rows[at + 2:]:
            if not row:
                break
            exported[row[0], row[1]] = int(row[2])
        self.assertEqual(exported, shown)

    def test_preemption_ranking_names_the_victim(self) -> None:
        table = self._table("preempt_matrix", "Victim")
        victim = table.item(0, 0).text()
        asked = []
        self.panel._activate_ux_event = lambda _trace, ev: asked.append(ev)
        self.addCleanup(self.panel.__dict__.pop, "_activate_ux_event")
        table.cellClicked.emit(0, 0)
        self.assertEqual(asked[0]["task"], victim)
        self.assertIn(asked[0]["mk"], self.trace.seg_map_by_merge_key)
        self.assertGreater(asked[0]["stop"], asked[0]["start"])

    def test_preemption_matrix_cell_covers_its_longest_overlap(self) -> None:
        table = self._table("preempt_matrix", "Victim \\ Preemptor")
        row, col = next((r, c) for r in range(table.rowCount())
                        for c in range(1, table.columnCount())
                        if table.item(r, c).data(256))
        cell = table.item(row, col).data(256)
        longest = max(
            (p for p in preemption_pairs(self.panel._ux_events(self.trace, None, None))
             if (p["victim"], p["preemptor"]) == (cell["victim"], cell["preemptor"])),
            key=lambda p: p["duration"])
        asked = []
        self.panel._activate_ux_event = lambda _trace, ev: asked.append(ev)
        self.addCleanup(self.panel.__dict__.pop, "_activate_ux_event")
        table.cellClicked.emit(row, col)
        self.assertEqual((asked[0]["start"], asked[0].get("stop")),
                         (longest["start"], longest["stop"]))
        self.assertGreater(longest["stop"], longest["start"] + 1)

    def test_health_band_click_keeps_the_task_selected(self) -> None:
        table = self._table("task_health", "Task")
        mk = table.item(0, 0).data(256)["mk"]
        self.panel.scroll_to_section = lambda _sid: None
        self.addCleanup(self.panel.__dict__.pop, "scroll_to_section")
        for col in (2, 3):
            table.cellClicked.emit(0, col)
            self.assertEqual(self.scene._locked_task, mk)
        table.cellClicked.emit(0, 0)     # the task itself still toggles
        self.assertIsNone(self.scene._locked_task)

    def test_show_migrations_keeps_the_task_selected(self) -> None:
        table = self._table("task_core", "Task")
        self.panel.scroll_to_section = lambda _sid: None
        self.addCleanup(self.panel.__dict__.pop, "scroll_to_section")
        table.cellClicked.emit(0, 0)
        mk = self.scene._locked_task
        self.assertTrue(mk)
        for text in ("Highlight Task", "Show Migrations"):
            next(b for b in self.panel._section_bodies["task_core"].findChildren(QPushButton)
                 if b.text() == text).click()
            self.assertEqual(self.scene._locked_task, mk, text)

    # ---- the anomaly for the assistant ------------------------------------
    def test_investigate_takes_the_anomaly_of_this_trace_and_range(self) -> None:
        old = {"kind": "exec", "task": "Old", "start": 1100000, "stop": 1100100}
        top = {"kind": "idle", "task": "Top", "start": 1200000, "stop": 1200100}
        asked = []
        ask = lambda _template, extra: asked.append(extra)  # noqa: E731
        self.panel.query_ai_requested.connect(ask)
        self.addCleanup(self.panel.query_ai_requested.disconnect, ask)

        def investigated() -> str:
            asked.clear()
            self.panel._investigate_anomaly([top])
            return asked[0]

        self.panel._last_anomaly = dict(old)
        self.assertIn("task=Old", investigated())
        # The click on it places the cursors around it.
        self._scope(1100000, 1100100)
        self.assertIn("task=Old", investigated())
        self._scope(1150000, 1250000)
        self.assertIn("task=Top", investigated())

        self._scope()
        self.panel.rebuild(self.trace)
        self.assertIn("task=Old", investigated())
        self.panel.rebuild(_parse_btf(str(TRACE)))
        self.addCleanup(self.panel.rebuild, self.trace)
        self.assertIn("task=Top", investigated())


if __name__ == "__main__":
    unittest.main()
