"""Exercise statistics navigation through Qt's mouse event dispatch."""
from __future__ import annotations

import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from tests import destroy_main_window

from btf_viewer_pkg._bootstrap import install

install()

from PySide6.QtCore import Qt
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QTableWidget
from shiboken6 import isValid

from btf_viewer_pkg.config import _PANEL_TAB_MARKS, _PANEL_TAB_STATS
from btf_viewer_pkg.mainwindow import MainWindow
from btf_viewer_pkg.stats import _RcSettings


class StatsEventClickTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def _wait_for(self, predicate, timeout, message):
        deadline = time.monotonic() + timeout
        while not predicate() and time.monotonic() < deadline:
            QTest.qWait(10)
        self.assertTrue(predicate(), message)

    def _open_window(self, ui_size=None):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        rc = Path(tmp.name) / "viewer.rc"
        if ui_size is not None:
            rc.write_text(f"[view]\nui_font_size = {ui_size}\n", encoding="utf-8")
        settings_path = patch.object(_RcSettings, "RC_PATH", str(rc))
        settings_path.start()
        self.addCleanup(settings_path.stop)
        win = MainWindow()
        self.addCleanup(destroy_main_window, win)
        win.resize(1280, 800)
        win.show()
        return win

    def _open_trace(self, filename="example.btf.gz", ui_size=None):
        win = self._open_window(ui_size)
        trace_path = Path(__file__).resolve().parents[2] / "tracedata" / filename
        win._open_file(str(trace_path))
        self._wait_for(lambda: win._trace is not None and not win._load_in_progress,
                       10, "The example trace did not load")
        win._focus_panel_tab(_PANEL_TAB_STATS)
        return win

    def _check_event_click(self, section, column, event_key=None):
        win = self._open_trace()
        panel = win._stats_panel
        panel._set_section_collapsed(section, False)
        table = panel._section_bodies[section].findChild(QTableWidget)
        self.assertIsNotNone(table)
        item = table.item(0, column)
        self.assertIsNotNone(item)
        event = table.item(0, 0).data(Qt.ItemDataRole.UserRole)
        if event_key:
            event = event.get(event_key) or event
        start = int(event.get("start") or 0)
        stop = max(int(event.get("stop") or start), start + 1)
        ranges = []
        panel.explore_range_requested.connect(ranges.append)
        table.scrollToItem(item)
        panel._scroll.ensureWidgetVisible(table, 0, 0)
        self.app.processEvents()
        pos = table.visualItemRect(item).center()
        self.assertTrue(table.viewport().rect().contains(pos))
        self.assertTrue(table.isVisible())
        old_widgets = [panel._ilay.itemAt(i).widget() for i in range(panel._ilay.count())]
        rebuild = panel.rebuild
        stale_visible = []

        def observe_rebuild(trace):
            rebuild(trace)
            stale_visible.extend(w for w in old_widgets
                                 if w is not None and isValid(w) and w.isVisible())

        with patch.object(panel, "rebuild", side_effect=observe_rebuild) as rebuild_spy:
            QTest.mouseClick(table.viewport(), Qt.MouseButton.LeftButton, pos=pos)

            self.assertEqual(ranges, [], "The click must finish before Statistics rebuilds")
            self._wait_for(lambda: bool(ranges), 5, "The click did not activate the event")
            self.assertEqual(rebuild_spy.call_count, 1)
        self.assertEqual(stale_visible, [], "Retired widgets overlap the new layout")
        self.assertEqual([(r["lo"], r["hi"]) for r in ranges], [(start, stop)])
        self.assertEqual(list(win._view._scene.cursor_times()), [start, stop])
        self._wait_for(lambda: not isValid(table), 5, "The old table was not removed")

    def test_worst_events_click_scopes_after_mouse_release(self):
        self._check_event_click("worst", 0)

    def test_critical_path_cell_scopes_after_mouse_release(self):
        self._check_event_click("crit_path", 2, "exec_ev")

    def test_saved_font_size_applies_to_demo_banner_at_startup(self):
        # Sizes were in points before; 18 of them are 27 pixels.
        win = self._open_window(ui_size=18)
        self.assertEqual(win._ui_font_size_val, 27)
        self.assertIn("font-size:25px", win._demo_status_banner._hint.styleSheet())

    def test_worst_events_rows_fit_the_live_ui_font(self):
        win = self._open_trace()
        panel = win._stats_panel
        panel._set_section_collapsed("worst", False)
        table = panel._section_bodies["worst"].findChild(QTableWidget)
        usual = win._ui_font_size_val
        original_height = table.rowHeight(0)
        original_viewport = panel._section_table_heights["worst"]

        win._ui_font_size_val = 18
        panel.apply_ui_font_size(18)
        table = panel._section_bodies["worst"].findChild(QTableWidget)
        header = table.horizontalHeader()
        self.assertGreater(table.rowHeight(0), original_height)
        self.assertGreaterEqual(table.rowHeight(0), table.fontMetrics().height())
        self.assertGreaterEqual(header.height(), header.fontMetrics().height())
        self.assertEqual(panel._apply_table_display_height(table, 1, section_id="worst"),
                         panel._section_height_bounds("worst")[0])
        self.assertGreaterEqual(table.height(), header.height() + table.rowHeight(0))

        win._ui_font_size_val = usual
        panel.apply_ui_font_size(usual)
        table = panel._section_bodies["worst"].findChild(QTableWidget)
        self.assertEqual(table.rowHeight(0), original_height)
        self.assertEqual(panel._section_table_heights["worst"], original_viewport)

    def test_marks_keeps_wrapped_core_rows_visible_at_a_large_font(self):
        win = self._open_trace("example-8cores.btf.gz", ui_size=18)
        win._focus_panel_tab(_PANEL_TAB_MARKS)
        win._view._scene.add_cursor(win._trace.time_min + 1)
        win._rebuild_cursor_table()
        win.resizeDocks([win._panel_dock], [260], Qt.Orientation.Horizontal)
        chips = win._cursor_core_chips
        buttons = list(chips._chips.values())
        self.assertEqual(len(buttons), 8)
        self._wait_for(
            lambda: win._marks_scroll.verticalScrollBar().maximum() > 0
            and all(chips.rect().contains(b.geometry()) for b in buttons)
            and len({b.y() for b in buttons}) > 1,
            5, "Wrapped core rows were clipped in Marks",
        )
        self.assertTrue(all(not chips._label.geometry().intersects(b.geometry())
                            for b in buttons))
        table = win._cursor_table
        self.assertGreaterEqual(table.rowHeight(0), table.fontMetrics().height())
        self.assertGreaterEqual(win._cursor_range_hint.height(),
                                win._cursor_range_hint.heightForWidth(win._cursor_range_hint.width()))
