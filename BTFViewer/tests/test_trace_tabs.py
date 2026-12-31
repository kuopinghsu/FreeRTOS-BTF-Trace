"""Several traces open at once: every tab keeps its own trace, evidence jumps and
baseline, also after tabs were dragged to another place or closed."""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: E402,F401  (a settings file of its own)

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QMessageBox  # noqa: E402

from btf_viewer_pkg.ai_investigation import build_correlation_timeline  # noqa: E402
from btf_viewer_pkg.ai_tools import query_raw_metric  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings, _TraceCompareDialog  # noqa: E402
from tests import destroy_main_window  # noqa: E402

FULL_TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


def _small_trace(task: str, start: int, header: str = "") -> str:
    lines = ["#version 2.2.0", "#timeScale us"]
    if header:
        lines.append(header)
    for i in range(20):
        t = start + i * 100
        lines.append(f"{t},Core_0,0,T,{task}[1],0,resume,")
        lines.append(f"{t + 40},Core_0,0,T,{task}[1],0,preempt,")
    return "\n".join(lines) + "\n"


class TraceTabsTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory(prefix="btf_tabs_")
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        rc = mock.patch.object(_RcSettings, "RC_PATH", str(self.dir / "test.rc"))
        rc.start()
        self.addCleanup(rc.stop)
        self.win = MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win.show()

    def open_small(self, name: str, start: int = 1000, header: str = "") -> None:
        path = self.dir / f"{name}.btf"
        path.write_text(_small_trace(name.upper(), start, header), encoding="utf-8")
        self.open(path)

    def open(self, path: Path) -> None:
        self.win._open_file(str(path))
        end = time.monotonic() + 30
        while (not self.win._tabs or self.win._load_in_progress
               or self.win._tabs[-1].path != str(path)):
            self.app.processEvents()
            self.assertLess(time.monotonic(), end, "the trace did not open")
        for _ in range(10):
            self.app.processEvents()
            time.sleep(0.01)

    def check_order(self, *names: str) -> None:
        win = self.win
        files = [f"{n}.btf" for n in names]
        self.assertEqual([os.path.basename(t.path) for t in win._tabs], files)
        self.assertEqual([os.path.basename(vm.path) for vm in win._vm.tabs], files)
        for i, tab in enumerate(win._tabs):
            self.assertIs(win._tab_widget.widget(i), tab.cpu_splitter)
        self.assertIs(win._active_tab.cpu_splitter, win._tab_widget.currentWidget())
        if win._vm.active_tab is not None:      # not set before the first switch
            self.assertIs(win._vm.active_tab, win._active_tab.vm)
        self.assertIs(win._stats_panel._trace, win._active_tab.trace)
        self.assertEqual(win._previous_tab_index, win._tab_widget.currentIndex())

    # --- Moving -----------------------------------------------------------

    def test_a_dragged_tab_keeps_its_trace(self) -> None:
        win = self.win
        for name in ("a", "b", "c"):
            self.open_small(name)
        self.check_order("a", "b", "c")
        with mock.patch.object(win, "_restore_tab_state") as restore:
            win._tab_widget.tabBar().moveTab(2, 0)
        restore.assert_not_called()     # the same trace is still in front
        self.check_order("c", "a", "b")
        self.assertIn("c.btf", win.windowTitle())
        win._tab_widget.setCurrentIndex(1)
        self.check_order("c", "a", "b")
        self.assertIn("a.btf", win.windowTitle())
        # One that is not in front.
        win._tab_widget.tabBar().moveTab(2, 0)
        self.check_order("b", "c", "a")
        win._close_trace_tab(0)
        self.check_order("c", "a")
        self.assertIn("a.btf", win.windowTitle())

    def test_open_compare_follows_its_traces(self) -> None:
        win = self.win
        for name in ("a", "b", "c"):
            self.open_small(name)
        a, b = win._tabs[0].trace, win._tabs[1].trace
        win._ai_show_trace_compare(0, 1)
        dlg = win._ai_compare_dlg
        self.addCleanup(dlg.close)
        win._tab_widget.tabBar().moveTab(2, 0)
        self.assertIs(dlg._trace_for_combo(dlg._combo_a), a)
        self.assertIs(dlg._trace_for_combo(dlg._combo_b), b)
        win._close_trace_tab(0)
        self.assertIs(dlg._trace_for_combo(dlg._combo_a), a)
        self.assertIs(dlg._trace_for_combo(dlg._combo_b), b)
        win._close_trace_tab(0)
        self.assertIsNone(dlg._trace_for_combo(dlg._combo_a))
        self.assertIs(dlg._trace_for_combo(dlg._combo_b), b)

    # --- What belongs to one trace ----------------------------------------

    def test_quality_warning_goes_with_the_last_tab(self) -> None:
        self.open_small("a", header="#comment ring buffer overflow")
        self.assertFalse(self.win._trace_quality_banner.isHidden())
        self.win._on_close_all_tabs_action()
        self.assertTrue(self.win._trace_quality_banner.isHidden())

    def test_evidence_jumps_belong_to_their_trace(self) -> None:
        win = self.win
        self.open_small("a", 1000)
        win._on_segment_jump(1100)
        win._on_segment_jump(1500)
        self.assertFalse(win._evidence_inspector_bar.isHidden())
        self.open_small("b", 900000)
        self.assertTrue(win._evidence_inspector_bar.isHidden())
        win._on_segment_jump(900100)
        text_b = win._evidence_inspector_text.text()
        self.assertFalse(win._evidence_back_btn.isEnabled())
        win._tab_widget.setCurrentIndex(0)
        self.assertNotEqual(win._evidence_inspector_text.text(), text_b)
        self.assertTrue(win._evidence_back_btn.isEnabled())
        with mock.patch.object(win._view, "scroll_to_ns") as scroll:
            win._step_evidence_back()
        scroll.assert_called_once_with(1100)
        win._close_trace_tab(0)
        self.assertEqual(win._evidence_inspector_text.text(), text_b)

    # --- Regression baseline ----------------------------------------------

    def _compare(self) -> _TraceCompareDialog:
        dlg = _TraceCompareDialog(self.win, parent=self.win, idx_a=0, idx_b=1)
        self.addCleanup(dlg.deleteLater)
        return dlg

    @unittest.skipUnless(FULL_TRACE.is_file(), f"missing {FULL_TRACE}")
    def test_baseline_is_the_one_of_trace_a(self) -> None:
        win = self.win
        path = self.dir / "full.btf.gz"
        shutil.copy(FULL_TRACE, path)
        self.open(path)
        in_front = win._ai_current_task_metrics_snapshot(trace=win._tabs[0].trace)
        self.assertTrue(in_front["tasks"])
        self.open_small("b")
        self.assertEqual(
            win._ai_current_task_metrics_snapshot(trace=win._tabs[0].trace), in_front)
        dlg = self._compare()
        with mock.patch.object(QMessageBox, "information") as box:
            dlg._save_as_baseline()
        self.assertIn("Saved", box.call_args[0][2])
        self.assertEqual(set(win._ai_load_baseline_profile()["tasks"]), set(in_front["tasks"]))
        # The trace is timed in µs, and so is the snapshot.
        task, metrics = next(iter(in_front["tasks"].items()))
        longest = query_raw_metric(win._tabs[0].trace, task, "execution")["data"]["max"]
        self.assertEqual(win._tabs[0].trace.time_scale, "us")
        self.assertEqual(metrics["wcet_us"], longest)

    def test_baseline_says_when_there_is_nothing_to_save(self) -> None:
        path = self.dir / "a.btf"
        path.write_text(
            "#version 2.2.0\n#timeScale us\n1,Core_0,0,T,IDLE0[1],0,resume,\n"
            "9,Core_0,0,T,IDLE0[1],0,preempt,\n", encoding="utf-8")
        self.open(path)
        self.open_small("b")
        dlg = self._compare()
        with mock.patch.object(QMessageBox, "information") as box:
            dlg._save_as_baseline()
            self.assertNotIn("Saved", box.call_args[0][2])
            dlg._score_vs_baseline()
            self.assertIn("no task", box.call_args[0][2])
        self.assertEqual(self.win._ai_load_baseline_profile(), {})

    # --- Limit to C1-Cn ---------------------------------------------------

    def test_correlation_tools_keep_to_the_cursors(self) -> None:
        win = self.win
        self.open_small("a", 1000)
        win._stats_panel.set_cursor_times([2000, 2500], refresh_stats=True)
        for limit, first in ((False, 1000), (True, 2000)):
            win._stats_panel._scope_to_cursors = limit
            for tool in ("correlate_events", "find_critical_path"):
                with self.subTest(limit=limit, tool=tool), mock.patch(
                        "btf_viewer_pkg.ai_tools.build_correlation_timeline",
                        wraps=build_correlation_timeline) as build:
                    win._ai_dispatch_one(tool, {"task": "A[1]"})
                    times = [ev["time"] for ev in build.call_args[0][0]]
                    self.assertEqual(min(times), first)
                    self.assertLessEqual(max(times), 2500 if limit else 2940)


if __name__ == "__main__":
    unittest.main()
