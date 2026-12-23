"""Where the timeline lands after jumps, range zooms and map drags, in both
layouts, and what follows a click or an import in the real window."""
from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QPoint, QPointF, Qt  # noqa: E402
from PySide6.QtGui import QContextMenuEvent, QWheelEvent  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QLabel, QPushButton, QTableWidget  # noqa: E402

from btf_viewer_pkg.config import default_section_table_heights  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.mvvm.tab_viewport import (  # noqa: E402
    apply_viewport, capture_viewport, viewport_from_json, viewport_to_json,
)
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from btf_viewer_pkg.timeline_util import _cursor_delta_frequency, _format_time  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"


@unittest.skipUnless(TRACE.is_file(), f"missing {TRACE}")
class TimelineNavigationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        cls.rc_path = _RcSettings.RC_PATH
        rc = os.path.join(tempfile.mkdtemp(prefix="btf_nav_"), "btf_viewer.rc")
        Path(rc).write_text(
            "[ai]\nbase_url = http://127.0.0.1:9/v1\n"
            "[stats]\ntable_height_exec = 300\ntable_height_worst = 201\n"
            "table_height_cores = 260\n", encoding="utf-8")
        _RcSettings.RC_PATH = rc
        cls.win = MainWindow()
        cls.win.resize(1500, 950)
        cls.win.show()
        cls.win._open_file(str(TRACE))
        end = time.monotonic() + 30
        while cls.win._trace is None or cls.win._load_in_progress:
            cls.app.processEvents()
            assert time.monotonic() < end, "the trace did not open"
        QTest.qWait(200)

    @classmethod
    def tearDownClass(cls) -> None:
        destroy_main_window(cls.win)
        _RcSettings.RC_PATH = cls.rc_path

    def setUp(self) -> None:
        self.view = self.win._view
        self.scene = self.view._scene
        self.trace = self.win._trace

    def layout(self, horizontal: bool) -> None:
        self.win._set_orientation(horizontal)
        QTest.qWait(150)

    def at(self, fraction: float) -> int:
        return self.trace.time_min + int(
            (self.trace.time_max - self.trace.time_min) * fraction)

    def zoom(self, lo: float, hi: float) -> None:
        self.view._fit_mode = False
        self.scene.zoom_to_range(
            self.at(lo), self.at(hi), self.view._time_axis_viewport_px())
        self.view.zoom_changed.emit(self.scene.timescale_per_px)
        QTest.qWait(80)

    def pos(self, ns: int) -> int:
        """Where *ns* is on the screen, along the time axis."""
        coord = self.scene.ns_to_scene_coord(ns)
        if self.scene._horizontal:
            return self.view.mapFromScene(coord, 0).x()
        return self.view.mapFromScene(0, coord).y()

    def test_jumps_and_range_zooms_use_the_time_area(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.layout(horizontal)
                left = self.scene._label_width
                right = self.view._time_axis_viewport_px()
                middle = (left + right) / 2
                self.zoom(.40, .45)
                for fraction in (.5, .3):
                    self.view.scroll_to_ns(self.at(fraction))
                    QTest.qWait(150)
                    self.assertAlmostEqual(self.pos(self.at(fraction)), middle, delta=2)
                    self.assertAlmostEqual(
                        self.view.view_center_ns(), self.at(fraction),
                        delta=2 * self.scene.timescale_per_px)
                # The zoom an AI answer or a range link starts, cursors at both ends.
                lo, hi = self.at(.6), self.at(.61)
                self.win._ai_zoom_to_range(lo, hi)
                QTest.qWait(600)
                self.assertGreater(self.pos(lo), left)
                self.assertLess(self.pos(hi), right)
                self.scene.clear_cursors()
                self.scene.add_cursor(lo)
                self.scene.add_cursor(hi)
                self.view.zoom_to_cursor_range()
                self.assertAlmostEqual(self.pos(lo), left, delta=2)
                self.assertAlmostEqual(self.pos(hi), right, delta=2)
                self.scene.clear_cursors()

    def test_the_wheel_zooms_with_ctrl_and_command(self) -> None:
        # On a Mac Qt calls the Ctrl key "Meta" and the ⌘ key "Control".
        self.layout(True)
        mods = Qt.KeyboardModifier
        for held, zooms in ((mods.ControlModifier, True), (mods.MetaModifier, True),
                            (mods.NoModifier, False)):
            self.zoom(.4, .5)
            before = self.scene.timescale_per_px
            at = QPointF(self.view.viewport().rect().center())
            QApplication.sendEvent(self.view.viewport(), QWheelEvent(
                at, self.view.viewport().mapToGlobal(at), QPoint(), QPoint(0, 120),
                Qt.MouseButton.NoButton, held, Qt.ScrollPhase.NoScrollPhase, False))
            QTest.qWait(200)
            self.assertEqual(self.scene.timescale_per_px < before * .95, zooms, held)

    def test_jump_reaches_the_end_from_anywhere(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.layout(horizontal)
                self.zoom(.40, .45)
                self.view.scroll_to_ns(self.trace.time_min)
                QTest.qWait(150)  # window shifts in quick succession are spread out
                self.assertAlmostEqual(
                    self.pos(self.trace.time_min), self.scene._label_width, delta=2)
                self.view.scroll_to_ns(self.trace.time_max)
                QTest.qWait(150)
                self.assertAlmostEqual(
                    self.pos(self.trace.time_max), self.view._time_axis_viewport_px(), delta=2)

    def test_the_map_reaches_both_ends(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.layout(horizontal)
                self.zoom(.02, .06)
                self.view.scroll_to_ns(self.at(.04))
                y = self.view._nav_popup_metrics()["vy1"]
                self.view._nav_popup_handle_drag(-50, y, 0, 0)
                QTest.qWait(150)
                self.assertAlmostEqual(
                    self.pos(self.trace.time_min), self.scene._label_width, delta=2)
                self.view._nav_popup_handle_drag(5000, y, 0, 0)
                QTest.qWait(150)
                self.assertAlmostEqual(
                    self.pos(self.trace.time_max), self.view._time_axis_viewport_px(), delta=2)

    def test_changing_the_layout_keeps_the_place(self) -> None:
        self.layout(True)
        self.view._view_pos_by_orientation.clear()
        self.zoom(.40, .45)
        self.view.scroll_to_ns(self.at(.5))
        for horizontal in (False, True):
            self.layout(horizontal)
            self.assertAlmostEqual(
                self.view.view_center_ns(), self.at(.5),
                delta=4 * self.scene.timescale_per_px)

    def test_the_vertical_timeline_ends_above_the_cpu_graph(self) -> None:
        stack = self.win._active_tab.cpu_splitter
        shown = stack.cpu_visible()
        self.addCleanup(stack.set_cpu_visible, shown)
        stack.set_cpu_visible(True)
        for horizontal in (False, True, False):
            self.layout(horizontal)
            bottom = self.view.mapTo(stack, QPoint(0, self.view.height())).y()
            if horizontal:
                self.assertGreater(bottom, stack.handle().y())
            else:
                self.assertLessEqual(bottom, stack.handle().y())
        self.view.zoom_fit()
        QTest.qWait(100)
        self.assertLessEqual(
            self.pos(self.trace.time_max), self.view.viewport().height() + 1)
        stack.set_cpu_visible(False)
        self.assertEqual(self.win._active_tab._timeline_pane.height(), stack.height())
        self.layout(True)

    def test_task_core_cell_stays_selected(self) -> None:
        panel = self.win._stats_panel
        panel.scroll_to_section("task_core")
        panel._ensure_section_body("task_core")
        QTest.qWait(300)

        def parts():
            body = panel._section_bodies["task_core"]
            table = next(t for t in body.findChildren(QTableWidget) if t.rowCount())
            label = next(w.text() for w in body.findChildren(QLabel)
                         if w.text().startswith("Select"))
            button = next(b for b in body.findChildren(QPushButton)
                          if b.text() == "Filter Timeline")
            return table, label, button

        table, label, button = parts()
        self.assertFalse(button.isEnabled())
        row, col = next((r, c) for r in range(table.rowCount())
                        for c in range(1, table.columnCount())
                        if table.item(r, c).text() != "—")
        name = table.item(row, 0).text()
        core = table.horizontalHeaderItem(col).text()
        table.cellClicked.emit(row, col)
        QTest.qWait(500)
        panel.rebuild(self.trace)
        panel._ensure_section_body("task_core")
        QTest.qWait(300)
        _, label, button = parts()
        self.assertEqual(label, f"Selected: {name} @ {core}")
        self.assertTrue(button.isEnabled())

    def test_marks_csv_keeps_its_time_unit(self) -> None:
        """The export starts with a BOM; it must not hide the header row."""
        ns = self.at(.5)
        self.win._annotations.clear()
        self.win._bookmarks.clear()
        self.win._add_bookmark_at_ns(ns)
        path = os.path.join(tempfile.mkdtemp(prefix="btf_marks_"), "marks.csv")
        with patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                   return_value=(path, "")):
            self.win._export_marks_csv()
        raw = Path(path).read_bytes()
        self.assertTrue(raw.startswith(b"\xef\xbb\xbf"))
        self.assertEqual(raw.decode("utf-8-sig").splitlines()[0],
                         '"type","time","us","label","end","duration","row"')
        # The same marks from a trace counted in ns: 1000 times larger numbers.
        text = raw.decode("utf-8-sig").replace('"us"', '"ns"', 1).replace(
            str(ns), str(ns * 1000))
        Path(path).write_text(text, encoding="utf-8-sig")
        self.win._bookmarks.clear()
        with patch("btf_viewer_pkg.mainwindow.QFileDialog.getOpenFileName",
                   return_value=(path, "")):
            self.win._import_marks_csv()
        self.assertEqual([b.ns for b in self.win._bookmarks], [ns])
        self.win._bookmarks.clear()


    def cursors(self, count: int) -> None:
        self.scene.clear_cursors()
        for i in range(count):
            self.scene.add_cursor(self.at((i + 1) / (count + 1)))
        self.view.cursors_changed.emit(self.scene.cursor_times())
        self.app.processEvents()

    def test_the_status_bar_cuts_whole_parts(self) -> None:
        win, bar = self.win, self.win._cursor_bar
        self.addCleanup(win.resize, win.size())
        self.addCleanup(self.cursors, 0)
        self.addCleanup(self.scene.set_max_cursors, self.scene._max_cursors)
        self.scene.set_max_cursors(8)
        for width in (1000, 1300, 1600, 2400):
            win.resize(width, 950)
            for count in (0, 1, 2, 4, 8):
                for message in ("", "Marks exported → example-4cores_marks.csv"):
                    with self.subTest(width=width, count=count, message=message):
                        self.cursors(count)
                        win.statusBar().showMessage(message)
                        QTest.qWait(20)
                        self.assertEqual(len(bar._pills), count)
                        end, whole = 0, 0
                        for i, pill in enumerate(bar._pills):
                            name = f"C{i + 1}"
                            if not pill[0].isVisible():
                                self.assertIn(name + ":", bar._more_label.toolTip())
                                self.assertTrue(bar._more_label.isVisible())
                                continue
                            text = pill[0].text()
                            self.assertIn(text, (name, bar._times[i]))
                            whole += text == bar._times[i]
                            for button in pill:
                                self.assertGreaterEqual(button.x(), end)
                                end = button.x() + button.width()
                            self.assertGreaterEqual(
                                pill[0].width(),
                                pill[0].fontMetrics().horizontalAdvance(text) + 2)
                        self.assertLessEqual(end, bar.width())
                        if width == 1600 and count <= 4:
                            self.assertEqual(whole, count)
                        if message and count <= 4:
                            free = bar.x() if count else win._status_range.x()
                            need = win.statusBar().fontMetrics().horizontalAdvance(message)
                            self.assertGreater(free, need)

    def test_status_bar_cursor_buttons_follow_the_cursors(self) -> None:
        bar = self.win._cursor_bar
        self.addCleanup(self.cursors, 0)
        self.cursors(3)
        jumps, removed = [], []
        bar.jump_requested.connect(jumps.append)
        bar.cursor_delete_requested.connect(removed.append)
        self.addCleanup(bar.jump_requested.disconnect, jumps.append)
        self.addCleanup(bar.cursor_delete_requested.disconnect, removed.append)
        times = self.scene.cursor_times()
        colors = [pill[0]._color for pill in bar._pills]
        # The first cursor goes past the others: its colour goes with it.
        bar.rebuild([self.at(.9)] + times[1:], self.trace)
        self.assertEqual([pill[0]._color for pill in bar._pills],
                         [colors[1], colors[2], colors[0]])
        bar.rebuild(times, self.trace)
        bar._pills[1][0].click()
        bar._pills[2][1].click()
        self.assertEqual((jumps, removed), ([times[1]], [times[2]]))
        self.app.processEvents()
        self.assertEqual(self.scene.cursor_times(), times[:2])

    def test_the_place_is_kept_for_the_next_start(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.layout(horizontal)
                self.zoom(.40, .45)
                self.view.scroll_to_ns(self.at(.6))
                QTest.qWait(150)
                left = self.view.time_at_left_edge()
                saved = viewport_to_json(capture_viewport(self.view))
                self.view.zoom_fit()
                QTest.qWait(100)
                self.assertNotIn("start", viewport_to_json(capture_viewport(self.view)))
                apply_viewport(self.view, viewport_from_json(saved))
                QTest.qWait(300)
                self.assertAlmostEqual(
                    self.view.time_at_left_edge(), left,
                    delta=2 * self.scene.timescale_per_px)
                self.assertAlmostEqual(self.pos(int(left)), self.scene._label_width, delta=2)
        self.layout(True)

    def test_the_status_bar_shows_the_time_that_can_be_seen(self) -> None:
        """At the zoom that fits, "… visible" is the whole trace: the columns
        with the names do not count."""
        want = _format_time(self.trace.time_max - self.trace.time_min,
                            self.trace.time_scale, decimals=1)
        for horizontal in (False, True):
            self.layout(horizontal)
            self.view.zoom_fit()
            QTest.qWait(100)
            self.assertEqual(self.win._zoom_visible_label.text(), f"{want} visible")

    def test_table_heights_are_kept_for_the_next_start(self) -> None:
        panel = self.win._stats_panel
        kept = panel.section_table_heights()
        self.assertEqual((kept["exec"], kept["worst"], kept["cores"]), (300, 201, 260))
        self.assertEqual(kept["period"], default_section_table_heights()["period"])
        self.addCleanup(panel.apply_section_table_heights, kept)
        panel.apply_section_table_heights({"worst": 222})
        self.win._persist_settings()
        rc = _RcSettings()
        self.assertEqual([rc.get_int("stats", f"table_height_{k}", 0) for k in ("exec", "worst")],
                         [300, 222])

    def test_the_menu_icons_are_visible_in_both_themes(self) -> None:
        import btf_viewer_pkg.view as view_mod
        colors = []
        real = view_mod._svg_icon

        def icon(path, color, *args, **kwargs):
            colors.append(color)
            return real(path, color, *args, **kwargs)

        was = self.win._is_dark
        menu = type("Menu", (view_mod.QMenu,), {"exec": lambda *_a: None})
        try:
            for dark, want in ((True, "#D4D4D4"), (False, "#555555")):
                self.win._apply_theme(dark)
                QTest.qWait(100)
                colors.clear()
                edge = int(self.scene._label_width) + 60
                at = QPoint(edge, edge)
                with patch.object(view_mod, "_svg_icon", icon), \
                        patch.object(view_mod, "QMenu", menu):
                    self.view.contextMenuEvent(QContextMenuEvent(
                        QContextMenuEvent.Reason.Mouse, at,
                        self.view.viewport().mapToGlobal(at)))
                self.assertEqual(set(colors), {want})
        finally:
            self.win._apply_theme(was)

    def test_a_session_of_another_trace_says_so(self) -> None:
        import json
        import btf_viewer_pkg.mainwindow as mw
        path = os.path.join(tempfile.mkdtemp(prefix="btf_nav_"), "s.json")
        data = self.win._build_portable_session_payload()
        for name, want in (
                (data["traceName"], "Session imported from s.json"),
                ("other.btf", 'Session imported from s.json — it is for '
                              '"other.btf" (current: example-4cores.btf.gz)')):
            with self.subTest(trace=name):
                with open(path, "w", encoding="utf-8") as fh:
                    json.dump(dict(data, traceName=name), fh)
                with patch.object(mw.QFileDialog, "getOpenFileName",
                                  return_value=(path, "")):
                    self.win._import_portable_session()
                self.assertEqual(self.win.statusBar().currentMessage(), want)

    def test_the_count_of_a_card_is_a_small_pill(self) -> None:
        from btf_viewer_pkg.mainwindow import _CollapsibleCard
        card = _CollapsibleCard("Cursors")
        card.setParent(self.win)
        card._count.setText("12")
        card._count.setVisible(True)
        card.resize(300, 120)
        card.show()
        QTest.qWait(50)
        self.assertLessEqual(card._count.height(), card._count.sizeHint().height())
        card.deleteLater()


class CursorFrequencyTests(unittest.TestCase):
    def test_uses_the_time_unit_of_the_trace(self) -> None:
        self.assertEqual(_cursor_delta_frequency(1000, "us"), "1000.0 Hz")
        self.assertEqual(_cursor_delta_frequency(1_000_000, "ns"), "1000.0 Hz")
        self.assertEqual(_cursor_delta_frequency(2, "ms"), "500.0 Hz")
        self.assertEqual(_cursor_delta_frequency(0, "us"), "∞ Hz")


if __name__ == "__main__":
    unittest.main()
