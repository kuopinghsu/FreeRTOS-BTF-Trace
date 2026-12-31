"""Distribution charts have the samples of their tables, and come back."""
from __future__ import annotations

import os
import re
import tempfile
import unittest
from pathlib import Path

import tests  # noqa: F401  the settings file of the tests

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install

install()

from PySide6.QtGui import QFont, QFontMetricsF  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.ai_tools import distribution_trace_context  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _exec_slice_samples, _parse_btf, _tick_health_report  # noqa: E402
from btf_viewer_pkg.stats import _load_balance_gauge_svg, _StatsPanel  # noqa: E402
from btf_viewer_pkg.timeline_util import _get_sans_font_family  # noqa: E402

TRACEDATA = Path(__file__).resolve().parents[2] / "tracedata"


def _points(trace, mk: str, kind: str) -> list:
    panel = _StatsPanel.__new__(_StatsPanel)
    panel._trace = trace
    panel._export_scope_override = None
    panel._scope_to_cursors = False
    panel._cursor_times = []
    return panel._build_plot_points(trace, mk, kind)[1]


class PlotSampleTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_exec_chart_leaves_out_the_slice_open_at_the_end(self) -> None:
        lines = ["#timeScale us"]
        for i in range(10):
            lines += [f"{i * 200},Core_0,0,T,W[1],0,resume,",
                      f"{i * 200 + 100},Core_0,0,T,W[1],0,preempt,"]
        lines += ["2000,Core_0,0,T,W[1],0,resume,", "7000,Core_0,0,STI,mark,0,trigger,end"]
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "open.btf")
            Path(path).write_text("\n".join(lines) + "\n", encoding="utf-8")
            trace = _parse_btf(path)
        (mk, segs), = trace.seg_map_by_merge_key.items()
        self.assertEqual(segs[-1].end - segs[-1].start, 5000)
        values = [p[1] for p in _points(trace, mk, "exec")]
        self.assertEqual(values, [100] * 10)
        self.assertEqual(values, _exec_slice_samples(segs, trace=trace))

    def test_tick_chart_leaves_out_caught_up_ticks(self) -> None:
        trace = _parse_btf(str(TRACEDATA / "example-4cores.btf.gz"))
        deltas = _tick_health_report(trace)["tick_deltas"]
        self.assertLess(len(deltas), len(trace.tick_sti_times) - 1)
        self.assertEqual([p[1] for p in _points(trace, "__tick_dist__", "tick")], deltas)
        self.assertEqual(
            distribution_trace_context(trace, metric="tick")["values"],
            [d for d in deltas if d > 0])


class GaugeTests(unittest.TestCase):
    def test_no_text_is_cut_off(self) -> None:
        QApplication.instance() or QApplication([])
        svg = _load_balance_gauge_svg({"score": 85, "gini": 0.15, "stddev": 12})
        found = re.findall(r'<text x="([\d.]+)" y="[\d.]+" text-anchor="middle"[^>]*'
                           r'font-size="(\d+)"[^>]*>([^<]*)</text>', svg)
        self.assertIn("100 = evenly distributed", [t for _x, _s, t in found])
        for x, size, text in found:
            font = QFont(_get_sans_font_family())
            font.setPixelSize(int(size))
            half = QFontMetricsF(font).horizontalAdvance(text) / 2
            self.assertGreaterEqual(float(x) - half, 0, text)
            self.assertLessEqual(float(x) + half, 300, text)


class MutexWaitPlotSessionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        cls.trace = _parse_btf(str(TRACEDATA / "example-2cores.btf.gz"))

    def test_chart_comes_back(self) -> None:
        from btf_viewer_pkg.ux_explore import harvest_mutex_holds, pair_mutex_waits

        wait = next(iter(pair_mutex_waits(
            harvest_mutex_holds(self.trace), time_scale=self.trace.time_scale)))
        with tempfile.TemporaryDirectory() as tmp:
            win = MainWindow()
            self.addCleanup(tests.destroy_main_window, win)
            for name in ("a.btf", "b.btf"):
                tab = win._add_trace_tab(os.path.join(tmp, name), self.trace)
                tab.view.load_trace(self.trace)
                self.app.processEvents()
            panel = win._stats_panel
            panel._open_plot(self.trace, wait["waiter_mk"], "mutex_wait",
                             mutex_object=wait["object"])
            title = panel._plot_dlg.windowTitle()
            session = win._build_portable_session_payload()
            self.assertEqual(session["openPlot"]["object"], wait["object"])
            back = win._tab_widget.currentIndex()
            win._tab_widget.setCurrentIndex(1 - back)
            self.assertIsNone(panel._plot_dlg)
            win._tab_widget.setCurrentIndex(back)
            self.assertEqual(panel._plot_dlg.windowTitle(), title)
            panel.clear_plot_session()
            win._apply_portable_session_payload(session)
            self.assertEqual(panel._plot_dlg.windowTitle(), title)

            # Also when it is empty in the range of the cursors.
            count = len(panel._plot_dlg._scatter._points)
            end = self.trace.time_max
            panel._scope_to_cursors = True
            for t in (end - 1, end):
                win._view._scene.add_cursor(t)
            panel.set_cursor_times([end - 1, end], refresh_stats=False)
            self.assertEqual(panel._plot_dlg._scatter._points, [])
            win._tab_widget.setCurrentIndex(1 - back)
            self.assertIsNone(panel._plot_dlg)
            win._tab_widget.setCurrentIndex(back)
            self.assertEqual(panel._plot_dlg.windowTitle(), title)
            self.assertEqual(panel._plot_dlg._scatter._points, [])
            panel._plot_dlg.grab()      # an empty chart can be drawn
            panel.set_cursor_times([], refresh_stats=False)
            self.assertEqual(len(panel._plot_dlg._scatter._points), count)


if __name__ == "__main__":
    unittest.main()
