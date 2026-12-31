"""The selection of the Migration & Corridor Inspector in another scope."""
from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path

import tests  # noqa: F401  the settings file of the tests

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install

install()

from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _CorridorInspectorDialog  # noqa: E402

TRACE = Path(__file__).resolve().parents[2] / "tracedata" / "example-4cores.btf.gz"


class _TraceTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        cls.trace = _parse_btf(str(TRACE))


class InspectorSelectionTests(_TraceTest):
    def setUp(self) -> None:
        self.jumps: list = []
        self.dlg = _CorridorInspectorDialog(self.trace, on_jump=self.jumps.append)
        self.addCleanup(self.dlg.deleteLater)
        self.addCleanup(self.dlg.close)

    def _count(self, c: dict, lo: int, hi: int) -> int:
        return sum(1 for m in self.trace.migrations
                   if (m.from_core, m.to_core) == (c["from_core"], c["to_core"])
                   and lo <= m.ns < hi)

    def test_clear_filters_brings_all_migrations_back(self) -> None:
        dlg = self.dlg
        everything = sum(c["count"] for c in dlg._model["all_corridors"])
        dlg._bounce_btn.click()
        self.assertLess(sum(c["count"] for c in dlg._model["all_corridors"]), everything)
        dlg._clear_inspector_filters()
        self.assertEqual(dlg._inspector_filter_label(), "None")
        self.assertEqual(sum(c["count"] for c in dlg._model["all_corridors"]), everything)

    def test_path_info_follows_the_scope(self) -> None:
        dlg = self.dlg
        c = dlg._model["all_corridors"][0]
        task = c["tasks"][-1]
        dlg._select_corridor(c, task=task)
        lo, hi = dlg._selected_window()
        dlg.show_range(lo, lo + 2 * (hi - lo))
        now = next(x for x in dlg._model["all_corridors"] if x["label"] == c["label"])
        self.assertLess(now["count"], c["count"])
        self.assertIs(dlg._selected, now)
        self.assertIn(f"Migration volume:  {now['count']}\n", dlg._card.text())
        dlg.show_range(self.trace.time_min, self.trace.time_max)
        self.assertEqual(dlg._selected["count"], c["count"])
        self.assertEqual(dlg._selected_task["mk"], task["mk"])

    def test_path_without_migrations_in_the_scope(self) -> None:
        dlg = self.dlg
        c = dlg._model["all_corridors"][0]
        dlg._select_corridor(c)
        at = self.trace.time_min
        first = min(m.ns for m in self.trace.migrations)
        self.assertGreater(first, at + 1)
        dlg.show_range(at, first - 1)
        self.assertIn("Migration volume:  0\n", dlg._card.text())
        self.assertIsNone(dlg._selected_window())
        dlg._on_show_events()
        dlg.show_range(self.trace.time_min, self.trace.time_max)
        self.assertEqual(dlg._selected["count"], c["count"])

    def test_selected_time_stays_in_another_scope(self) -> None:
        dlg = self.dlg
        c = dlg._model["all_corridors"][0]
        dlg._select_corridor(c, c["peak_bin"])
        lo, hi = dlg._selected_window()
        n = self._count(c, lo, hi)
        self.assertEqual(n, c["peak_count"])
        dlg._on_show_events()
        width = hi - lo
        for scope in ((lo - width, hi + 5 * width), (lo, hi)):
            dlg.show_range(*scope)
            self.assertEqual(dlg._selected_window(), (lo, hi))
            self.assertTrue(dlg._bin_summary.text().startswith(f"Selected: jump:{lo}–jump:{hi} "))
            dlg._on_show_events()
        self.assertEqual([(j["binLo"], j["binHi"]) for j in self.jumps], [(lo, hi)] * 3)
        dlg.show_range(lo - width, hi + 5 * width)
        self.assertIn(f"{n} migration", dlg._bin_summary.text())
        # Another scope that has no part of it: there is no selected time.
        dlg.show_range(hi + width, hi + 9 * width)
        self.assertIsNone(dlg._selected_window())
        self.assertEqual(dlg._selected_bin(), -1)
        # Opening the row of the path keeps it, choosing a bin replaces it.
        dlg.show_range(lo - width, hi + 5 * width)
        dlg._toggle_corridor_expand(dlg._selected)
        self.assertEqual(dlg._selected_window(), (lo, hi))
        dlg._select_corridor(dlg._selected, 0)
        self.assertEqual(dlg._selected_window(), dlg._bin_window(0))


class InspectorCursorScopeTests(_TraceTest):
    def test_cursor_scope_follows_the_cursors(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            win = MainWindow()
            self.addCleanup(tests.destroy_main_window, win)
            tab = win._add_trace_tab(os.path.join(tmp, "a.btf"), self.trace)
            tab.view.load_trace(self.trace)
            win._open_corridor_inspector()
            dlg = win._heatmap_dlg
            combo = dlg._scope_combo
            item = combo.model().item(combo.findData("cursor"))
            self.assertFalse(item.isEnabled())
            t0, span = self.trace.time_min, self.trace.time_max - self.trace.time_min

            def place(*parts) -> None:
                tab.view.clear_cursors()
                for part in parts:
                    tab.view._scene.add_cursor(int(t0 + span * part))
                tab.view.cursors_changed.emit(tab.view._scene.cursor_times())
                QTest.qWait(250)

            before = (dlg._scope_lo, dlg._scope_hi)
            place(0.2, 0.4)
            self.assertTrue(item.isEnabled())
            self.assertEqual((dlg._scope_lo, dlg._scope_hi), before)
            combo.setCurrentIndex(combo.findData("cursor"))
            self.assertEqual([dlg._scope_lo, dlg._scope_hi], tab.view._scene.cursor_times())
            place(0.5, 0.6)
            self.assertEqual([dlg._scope_lo, dlg._scope_hi], tab.view._scene.cursor_times())
            place()
            self.assertFalse(item.isEnabled())
            self.assertEqual(combo.currentData(), "auto")


if __name__ == "__main__":
    unittest.main()
