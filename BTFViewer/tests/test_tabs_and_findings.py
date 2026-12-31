"""Two traces side by side: the Migration Filter gives each tab its own view
back, and the actions of Analysis Findings stay with the finding's own task."""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
import time
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _format_time, _task_display_name  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


@unittest.skipUnless(TRACE.is_file(), f"missing {TRACE}")
class TabsAndFindingsTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        self.rc_path = _RcSettings.RC_PATH
        self.dir = tempfile.mkdtemp(prefix="btf_tabs_")
        self.addCleanup(shutil.rmtree, self.dir, True)
        rc = os.path.join(self.dir, "btf_viewer.rc")
        Path(rc).write_text("", encoding="utf-8")
        _RcSettings.RC_PATH = rc
        self.win = MainWindow()
        self.win.show()
        self.open("new_trace.btf.gz")

    def tearDown(self) -> None:
        destroy_main_window(self.win)
        _RcSettings.RC_PATH = self.rc_path

    def open(self, name: str) -> None:
        path = os.path.join(self.dir, name)
        shutil.copy(TRACE, path)
        self.win._open_file(path)
        end = time.monotonic() + 30
        while (len(self.win._tabs) == 0 or self.win._load_in_progress
               or self.win._tabs[-1].path != path):
            self.app.processEvents()
            assert time.monotonic() < end, "the trace did not open"
        QTest.qWait(100)

    def front(self, index: int) -> None:
        self.win._tab_widget.setCurrentIndex(index)
        QTest.qWait(50)

    def at(self, percent: int) -> int:
        trace = self.win._trace
        return trace.time_min + (trace.time_max - trace.time_min) * percent // 100

    def set_cursors(self, *percent: int) -> list:
        view = self.win._view
        view._scene.clear_cursors()
        for part in percent:
            view._scene.add_cursor(self.at(part))
        view.cursors_changed.emit(view._scene.cursor_times())
        QTest.qWait(50)
        return self.cursors()

    def cursors(self) -> list:
        return [int(t) for t in self.win._view._scene.cursor_times()]

    def spotlight(self) -> None:
        self.win._on_heatmap_drill(
            "Core_0", "Core_1", "x", self.at(50), self.at(51),
            set(list(self.win._trace.migrations_by_mk)[:2]))
        QTest.qWait(50)

    def all_tasks(self) -> None:
        self.win._clear_heatmap_task_filter()
        QTest.qWait(50)

    def test_all_tasks_restores_the_view_of_its_own_tab(self) -> None:
        win = self.win
        self.open("b.btf.gz")
        own = self.set_cursors(10, 20, 33)
        win._open_migration_heatmap()
        self.spotlight()
        self.assertNotEqual(self.cursors(), own)

        self.front(0)
        other = self.set_cursors(75)
        win._open_migration_heatmap()
        win._heatmap_dlg.close()
        self.front(1)
        self.assertTrue(win._heatmap_filter_active())
        self.all_tasks()
        self.assertEqual(self.cursors(), own)
        self.front(0)
        self.assertEqual(self.cursors(), other)

    def test_all_tasks_restores_the_view_from_before_the_filter(self) -> None:
        win = self.win
        own = self.set_cursors(10, 20, 33)
        win._open_migration_heatmap()
        self.spotlight()
        # Opened again with the filter on.
        win._heatmap_dlg.close()
        win._open_migration_heatmap()
        self.all_tasks()
        self.assertEqual(self.cursors(), own)
        # Filtered again in the same window.
        self.spotlight()
        self.all_tasks()
        self.assertEqual(self.cursors(), own)

    def filter_from_statistics(self) -> None:
        self.win._on_stats_filter_timeline(
            list(self.win._trace.migrations_by_mk)[:1], "x")
        QTest.qWait(50)
        self.assertTrue(self.win._heatmap_filter_active())

    def test_all_tasks_keeps_the_cursors_of_a_filter_from_statistics(self) -> None:
        win = self.win
        own = self.set_cursors(10, 20, 33)
        win._stats_panel._scope_cb.setChecked(True)
        self.filter_from_statistics()
        self.all_tasks()
        self.assertFalse(win._heatmap_filter_active())
        self.assertEqual(self.cursors(), own)
        self.assertTrue(win._stats_panel._scope_to_cursors)

        # The Inspector was open before: its view is not the one to go back to.
        win._open_migration_heatmap()
        win._heatmap_dlg.close()
        own = self.set_cursors(40, 60)
        self.filter_from_statistics()
        self.all_tasks()
        self.assertEqual(self.cursors(), own)

        # The Inspector on top of such a filter does move the view.
        self.filter_from_statistics()
        self.spotlight()
        self.assertNotEqual(self.cursors(), own)
        self.all_tasks()
        self.assertEqual(self.cursors(), own)

    def test_cursors_replaced_by_all_tasks_come_back_with_undo(self) -> None:
        win = self.win
        self.set_cursors(10, 20)
        win._open_migration_heatmap()
        self.spotlight()
        own = self.set_cursors(70, 80, 90)
        self.all_tasks()
        self.assertNotEqual(self.cursors(), own)
        win._cmd_undo()
        self.assertEqual(self.cursors(), own)

    def test_cursors_replaced_by_a_statistics_row_come_back_with_undo(self) -> None:
        win = self.win
        row = {"start": self.at(50), "stop": self.at(55), "task": "x", "kind": "gap"}
        for _ in range(2):      # the second time its annotation is there already
            own = self.set_cursors(10, 20, 33, 44)
            win._stats_panel._navigate_ux_event(win._trace, row)
            self.assertEqual(self.cursors(), [self.at(50), self.at(55)])
            win._cmd_undo()
            self.assertEqual(self.cursors(), own)
        self.assertEqual(len(win._annotations), 1)

    def test_a_whole_tab_name_wins_over_a_part_of_one(self) -> None:
        self.open("trace.btf.gz")
        resolve = self.win._ai_resolve_tab_ref
        names = [t["name"] for t in self.win._ai_list_loaded_tabs()]
        self.assertIn(names[1], names[0])
        self.assertEqual((resolve(names[1], 0), resolve(names[0], 1)), (1, 0))
        self.assertEqual(resolve("new_", 1), 0)

    def _findings_by_task(self) -> list:
        """A finding for each of two tasks that are not active at the same time."""
        win = self.win
        from btf_viewer_pkg.ux_explore import best_finding_scope, harvest_ux_events
        trace = win._trace
        events = harvest_ux_events(trace)
        found = []
        for mk in trace.tasks:
            name = _task_display_name(trace.task_repr.get(mk, mk))
            finding = {"id": "blocking", "title": f"Long gap: {name}", "text": "", "task": name}
            scope = best_finding_scope(finding, events, trace.time_min, trace.time_max)
            if scope is None or scope["mk"] != mk:
                continue
            if found and not any(
                    e["mk"] == mk for e in
                    harvest_ux_events(trace, found[0][1]["lo"], found[0][1]["hi"])):
                return [found[0], (finding, scope)]
            if not found:
                found.append((finding, scope))
        self.skipTest("no two such tasks")

    def test_apply_cursors_on_the_next_finding(self) -> None:
        win = self.win
        first, second = self._findings_by_task()
        win._open_analysis_findings()
        for finding, scope in (first, second):
            self.assertTrue(win._apply_finding_scope(finding))
            self.assertEqual(self.cursors(), [scope["lo"], scope["hi"]])
            self.assertEqual(win._view._scene._locked_task, scope["mk"])

        # "Show on timeline" keeps to the finding's task as well.
        win._apply_finding_scope(first[0])
        win._show_finding_evidence(second[0])
        self.assertEqual(win._view._scene._locked_task, second[1]["mk"])

        # Recalculate: the findings are those of the cursors from now on.
        win._apply_finding_scope(first[0])
        dlg = win._analysis_findings_dlg
        everything = len(dlg._ux_events)
        dlg._recalculate_context()
        self.assertLess(len(dlg._ux_events), everything)
        before = self.cursors()
        self.assertFalse(win._apply_finding_scope(second[0]))
        self.assertEqual(self.cursors(), before)

    def test_the_evidence_bar_is_readable(self) -> None:
        win = self.win
        trace = win._trace
        mk = next(mk for mk in trace.tasks if mk.startswith("\x00"))
        ns = self.at(50)
        win._record_evidence_jump({"time": ns, "task": mk, "source_metric": "Finding"})
        name = _task_display_name(trace.task_repr.get(mk, mk))
        when = _format_time(ns, trace.time_scale, decimals=win._time_decimals_val)
        self.assertEqual(win._evidence_inspector_text.text(),
                         f"Task: {name} · Source: Finding · Time: {when}")
        # Back / Forward still go by the key.
        self.assertEqual(win._evidence_history["entries"][-1]["task"], mk)
        win._record_evidence_jump({"time": ns, "task": name})
        self.assertIn(f"Task: {name} ", win._evidence_inspector_text.text())


if __name__ == "__main__":
    unittest.main()
