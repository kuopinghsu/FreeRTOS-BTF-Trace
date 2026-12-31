"""Where the timeline lands after jumps, range zooms and map drags, in both
layouts, and what follows a click or an import in the real window."""
from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QEvent, QPoint, QPointF, Qt  # noqa: E402
from PySide6.QtGui import QContextMenuEvent, QMouseEvent, QWheelEvent  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QLabel, QPushButton, QTableWidget  # noqa: E402

from btf_viewer_pkg.config import RULER_HEIGHT, default_section_table_heights  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.mvvm.tab_viewport import (  # noqa: E402
    apply_viewport, capture_viewport, viewport_from_json, viewport_to_json,
)
from btf_viewer_pkg.parser import _task_merge_key  # noqa: E402
from btf_viewer_pkg.stats import (  # noqa: E402
    _RcSettings, _parse_jump_time, _parse_time_input,
)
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

    def far_zoomed_in(self, start: float = .1) -> None:
        """A small part of the trace, the rest is not loaded."""
        self.zoom(start, start + .002)
        self.view.scroll_to_ns(self.at(start + .001))
        QTest.qWait(150)

    def assert_shown(self, ns: int, middle: bool = True) -> None:
        QTest.qWait(150)
        lo, hi = self.view._visible_time_ns_range()
        self.assertTrue(lo <= ns <= hi, (lo, ns, hi))
        self.assertLessEqual(self.scene._vp_ns_lo, lo)
        self.assertGreaterEqual(self.scene._vp_ns_hi, hi)
        if middle:
            self.assertAlmostEqual(
                self.view.view_center_ns(), ns, delta=3 * self.scene.timescale_per_px)

    def test_plot_points_far_from_the_loaded_part(self) -> None:
        win, trace = self.win, self.trace
        late = [i for i in trace.interval_instances if i.start_ns > self.at(.8)
                and i.stop_ns < self.at(.95)][-1]
        episode = [e for e in trace.priority_episodes if e.start_ns > self.at(.8)
                   and e.stop_ns < self.at(.95)][-1]
        seg = next(s for s in trace.core_segs[trace.core_names[0]] if s.start > self.at(.8))
        sample = SimpleNamespace(time_ns=self.at(.85), channel=trace.sti_channels[0])
        issue = SimpleNamespace(time_ns=seg.start, core=seg.core)
        jumps = (
            ("interval", win._scroll_to_interval, late, (late.start_ns + late.stop_ns) // 2),
            ("episode", win._scroll_to_priority_episode, episode,
             (episode.start_ns + episode.stop_ns) // 2),
            ("tag", win._scroll_to_tag_sample, sample, sample.time_ns),
            ("sync", win._scroll_to_sync_issue, issue, (seg.start + seg.end) // 2),
        )
        self.addCleanup(self.scene.set_highlighted_task, None)
        for horizontal in (True, False):
            self.layout(horizontal)
            for name, jump, target, ns in jumps:
                with self.subTest(horizontal=horizontal, jump=name):
                    self.far_zoomed_in()
                    jump(target, ns)
                    self.assert_shown(ns)

    def test_range_far_from_the_loaded_part(self) -> None:
        self.addCleanup(self.scene.clear_cursors)
        for horizontal in (True, False):
            self.layout(horizontal)
            left = self.scene._label_width
            right = self.view._time_axis_viewport_px()
            for start, lo, hi in ((.1, .93, .95), (.5, .93, .95), (.9, .02, .04), (.1, 0, 1)):
                with self.subTest(horizontal=horizontal, start=start, lo=lo):
                    self.far_zoomed_in(start)
                    self.scene.clear_cursors()
                    self.scene.add_cursor(self.at(lo))
                    self.scene.add_cursor(self.at(hi))
                    self.view.zoom_to_cursor_range()
                    self.assert_shown(self.at((lo + hi) / 2), middle=False)
                    self.assertAlmostEqual(self.pos(self.at(lo)), left, delta=2)
                    self.assertAlmostEqual(self.pos(self.at(hi)), right, delta=2)

    def test_all_tasks_goes_back_to_the_time_before_the_filter(self) -> None:
        win = self.win
        for turned in (False, True):
            with self.subTest(turned=turned):
                self.layout(True)
                self.view._view_pos_by_orientation.clear()
                self.far_zoomed_in(.7)
                before = self.view.view_center_ns()
                win._open_migration_heatmap()
                win._on_heatmap_drill(
                    "Core_0", "Core_1", "x", self.at(.2), self.at(.21),
                    set(list(self.trace.migrations_by_mk)[:2]))
                QTest.qWait(100)
                if turned:
                    self.layout(False)
                win._clear_heatmap_task_filter()
                self.assert_shown(before)
                win._heatmap_dlg.close()
                self.scene.clear_cursors()

    def test_undo_of_an_ai_zoom_goes_back(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.layout(horizontal)
                self.far_zoomed_in(.5)
                before = self.view.view_center_ns()
                snap = self.win._ai_capture_gui_snapshot()
                self.far_zoomed_in(.9)
                self.win._ai_restore_gui_snapshot(snap)
                self.assert_shown(before)

    def test_jump_to_time_goes_to_the_typed_time(self) -> None:
        """The trace is in µs; the typed time was used as if it were in ns."""
        self.assertEqual(self.trace.time_scale, "us")
        self.layout(True)
        want = self.at(0.5)

        def go(text):
            def answer(dlg, _parent):
                dlg._edit.setText(text)
                dlg._accept()
                return dlg.result()
            self.win._view.scroll_to_ns(self.trace.time_min)
            with patch("btf_viewer_pkg.mainwindow._exec_centred", side_effect=answer), \
                    patch.object(self.win, "_jump_to_ns", wraps=self.win._jump_to_ns) as jump:
                self.win._on_jump_to_time()
            jump.assert_called_once_with(want)

        for text in (f"{want / 1e6:.6f} s", f"{want / 1e3:.3f} ms", f"{want}us",
                     f"{want} \u00b5s", f"{want} \u03bcs", str(want)):
            with self.subTest(text=text):
                go(text)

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
        # Back to the place this layout showed last, far from the other one's.
        self.view._view_pos_by_orientation.clear()
        self.far_zoomed_in(.1)
        self.layout(False)
        self.far_zoomed_in(.9)
        self.layout(True)
        self.assert_shown(self.at(.101))
        self.view._view_pos_by_orientation.clear()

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

    def test_the_vertical_timeline_fits_again_after_the_cpu_graph_was_dragged(self) -> None:
        stack = self.win._active_tab.cpu_splitter
        self.addCleanup(stack.set_cpu_visible, stack.cpu_visible())
        self.addCleanup(self.layout, True)
        self.addCleanup(stack.setSizes, stack.sizes())
        stack.set_cpu_visible(True)
        self.layout(False)
        self.view.zoom_fit()
        QTest.qWait(100)
        height = self.view.viewport().height()
        handle = stack.handle()
        at = handle.rect().center()
        QTest.mousePress(handle, Qt.MouseButton.LeftButton, pos=at)
        for up in (20, 60):
            QTest.mouseMove(handle, at - QPoint(0, up))
        QTest.mouseRelease(handle, Qt.MouseButton.LeftButton, pos=handle.rect().center())
        end = time.monotonic() + 10
        while (abs(self.pos(self.trace.time_max) - self.view.viewport().height()) > 2
               and time.monotonic() < end):
            QTest.qWait(50)
        self.assertNotEqual(self.view.viewport().height(), height)
        self.assertAlmostEqual(
            self.pos(self.trace.time_max), self.view.viewport().height(), delta=2)

    def test_the_label_width_of_the_settings_keeps_the_trace_fitted(self) -> None:
        self.layout(True)
        self.view.zoom_fit()
        width = self.scene._label_width
        self.addCleanup(self.win._persist_label_width, width)
        self.addCleanup(self.view.set_label_width, width)
        self.win._label_width_val = 320
        self.win._apply_view_settings(self.view)
        self.assertEqual(self.scene._label_width, 320)
        self.assertAlmostEqual(
            self.pos(self.trace.time_max), self.view._time_axis_viewport_px(), delta=2)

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

    def dbl_click(self, x: float, y: float) -> None:
        """What Qt sends for a double-click: press, release, double-click, release."""
        at = QPointF(x, y)
        for kind, held in ((QEvent.Type.MouseButtonPress, Qt.MouseButton.LeftButton),
                           (QEvent.Type.MouseButtonRelease, Qt.MouseButton.NoButton),
                           (QEvent.Type.MouseButtonDblClick, Qt.MouseButton.LeftButton),
                           (QEvent.Type.MouseButtonRelease, Qt.MouseButton.NoButton)):
            QApplication.sendEvent(self.view.viewport(), QMouseEvent(
                kind, at, self.view.viewport().mapToGlobal(at),
                Qt.MouseButton.LeftButton, held, Qt.KeyboardModifier.NoModifier))

    def test_zoom_presets_keep_the_centre(self) -> None:
        for horizontal in (True, False):
            self.layout(horizontal)
            for index in range(len(self.win._zoom_presets) - 1):   # the last is Fit
                with self.subTest(horizontal=horizontal, preset=index):
                    self.zoom(.4, .6)
                    self.view.scroll_to_ns(self.at(.5))
                    QTest.qWait(150)
                    before = self.scene.timescale_per_px
                    self.win._on_zoom_preset_selected(index)
                    QTest.qWait(150)
                    self.assertAlmostEqual(
                        self.scene.timescale_per_px, self.win._zoom_presets[index][1])
                    self.assertAlmostEqual(
                        self.view.view_center_ns(), self.at(.5),
                        delta=2 * max(before, self.scene.timescale_per_px))

    def test_double_click_zooms_to_a_segment_and_back(self) -> None:
        self.layout(True)
        for fit in (False, True):
            with self.subTest(fit=fit):
                if fit:
                    self.view.zoom_fit()
                else:
                    self.zoom(.4, .6)
                    self.view.scroll_to_ns(self.at(.5))
                QTest.qWait(150)
                lo, hi = self.view._visible_time_ns_range()
                seg = max((s for s in self.trace.segments
                           if s.start > lo and s.end < hi
                           and _task_merge_key(s.task) in self.trace.tasks),
                          key=lambda s: s.end - s.start)
                self.win._select_task(_task_merge_key(seg.task))
                y = self.view.mapFromScene(
                    0, self.scene.task_orth_scene_coord(_task_merge_key(seg.task))).y()
                before = (self.scene.timescale_per_px, self.view.view_center_ns())
                self.dbl_click(self.pos((seg.start + seg.end) // 2), y)
                QTest.qWait(150)
                left = self.scene._label_width
                self.assertLess(self.scene.timescale_per_px, before[0])
                self.assertGreater(self.pos(seg.start), left)
                self.assertLess(self.pos(seg.end), self.view._time_axis_viewport_px())
                self.dbl_click(self.pos((seg.start + seg.end) // 2), y)
                QTest.qWait(150)
                self.assertAlmostEqual(self.scene.timescale_per_px, before[0])
                self.assertAlmostEqual(self.view.view_center_ns(), before[1],
                                       delta=2 * before[0])
        # Left with Fit in between: the next double-click zooms in again.
        self.dbl_click(self.pos((seg.start + seg.end) // 2), y)
        QTest.qWait(150)
        self.view.zoom_fit()
        QTest.qWait(150)
        self.dbl_click(self.pos((seg.start + seg.end) // 2), y)
        QTest.qWait(150)
        self.assertLess(self.scene.timescale_per_px, before[0])
        self.assertFalse(self.view._fit_mode)
        self.scene.clear_cursors()

    def test_a_double_click_elsewhere_keeps_the_cursor(self) -> None:
        self.layout(True)
        self.view.zoom_fit()
        QTest.qWait(80)
        lw = self.scene._label_width
        self.addCleanup(self.view.clear_cursors)
        for x in (lw / 2, lw):      # a task name, the edge of the names
            with self.subTest(x=x):
                self.scene.clear_cursors()
                QTest.mouseClick(self.view.viewport(), Qt.MouseButton.LeftButton,
                                 Qt.KeyboardModifier.NoModifier, QPoint(int(lw) + 300, 12))
                placed = self.scene.cursor_times()
                self.assertEqual(len(placed), 1)
                self.dbl_click(x, 60)
                self.assertEqual(self.scene.cursor_times(), placed)
        # The one a double-click on the ruler places itself still goes.
        self.scene.clear_cursors()
        self.dbl_click(lw + 300, 12)
        self.assertEqual(self.scene.cursor_times(), [])
        # And the oldest one, which it pushed out, comes back.
        for part in range(self.scene._max_cursors):
            self.scene.add_cursor(self.at(.5 + part / 20))
        placed = self.scene.cursor_times()
        self.dbl_click(lw + 300, 12)
        self.assertEqual(self.scene.cursor_times(), placed)

    def test_shift_turns_the_wheel_sideways(self) -> None:
        # macOS has turned the event itself, the other systems have not.
        for horizontal in (True, False):
            self.layout(horizontal)
            rows = (self.view.verticalScrollBar() if horizontal
                    else self.view.horizontalScrollBar())
            for angle in (QPoint(0, -120), QPoint(-120, 0)):
                with self.subTest(horizontal=horizontal, angle=angle):
                    self.zoom(.4, .5)
                    self.view.scroll_to_ns(self.at(.45))
                    QTest.qWait(150)
                    rows.setValue(0)
                    before = self.view.view_center_ns()
                    at = QPointF(self.view.viewport().rect().center())
                    QApplication.sendEvent(self.view.viewport(), QWheelEvent(
                        at, self.view.viewport().mapToGlobal(at), QPoint(), angle,
                        Qt.MouseButton.NoButton, Qt.KeyboardModifier.ShiftModifier,
                        Qt.ScrollPhase.NoScrollPhase, False))
                    QTest.qWait(150)
                    moved = abs(self.view.view_center_ns() - before)
                    if horizontal:
                        self.assertGreater(moved, 5 * self.scene.timescale_per_px)
                        self.assertEqual(rows.value(), 0)
                    else:
                        self.assertLess(moved, 2 * self.scene.timescale_per_px)

    def test_a_row_behind_the_ruler_or_the_cpu_graph_is_shown(self) -> None:
        self.layout(True)
        self.view.zoom_fit()
        bar = self.view.verticalScrollBar()
        height = self.view.viewport().height()
        graph = self.view._nav_bottom_inset
        self.assertGreater(graph, 30, "needs the CPU load graph")
        self.assertGreater(bar.maximum(), 60, "needs more rows than fit")
        self.addCleanup(self.scene.set_highlighted_task, None)
        top = self.view.mapFromScene

        def edges(task: str) -> tuple:
            mid = top(0, self.scene.task_orth_scene_coord(task)).y()
            return mid - self.scene._row_height / 2, mid + self.scene._row_height / 2

        def in_sight(task: str) -> bool:
            lo, hi = edges(task)
            return lo >= RULER_HEIGHT - 2 and hi <= height - graph + 2

        bar.setValue(0)
        covered = next(t for t in self.trace.tasks
                       if not in_sight(t) and edges(t)[1] <= height)
        self.win._on_legend_task_clicked(covered)
        self.assertTrue(in_sight(covered), edges(covered))
        self.scene.set_highlighted_task(None)
        bar.setValue(60)
        first = self.trace.tasks[0]
        self.assertFalse(in_sight(first))
        self.win._on_legend_task_clicked(first)
        self.assertTrue(in_sight(first), edges(first))
        self.scene.set_highlighted_task(None)

    def test_marks_import_and_cursor_delete_can_be_undone(self) -> None:
        win = self.win
        win._clear_all_marks()
        self.scene.clear_cursors()
        self.addCleanup(win._clear_all_marks)
        self.addCleanup(self.view.clear_cursors)
        win._add_bookmark_at_ns(self.at(.1))
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "marks.csv")
            unit = self.trace.time_scale
            Path(path).write_text(
                f"type,time,{unit},label\nbookmark,x,{self.at(.2)},a\n"
                f"annotation,x,{self.at(.3)},b\n", encoding="utf-8")
            with patch("btf_viewer_pkg.mainwindow.QFileDialog.getOpenFileName",
                       return_value=(path, "")):
                win._import_marks_csv()
                self.assertEqual((len(win._bookmarks), len(win._annotations)), (2, 1))
                steps = len(win._undo_stack)
                win._import_marks_csv()     # nothing new, so no step
                self.assertEqual(len(win._undo_stack), steps)
        win._cmd_undo()
        self.assertEqual([b.ns for b in win._bookmarks], [self.at(.1)])
        self.assertEqual(win._annotations, [])
        self.scene.add_cursor(self.at(.5))
        win._on_cursor_delete(self.at(.5))
        self.assertEqual(self.scene.cursor_times(), [])
        win._cmd_undo()
        self.assertEqual(self.scene.cursor_times(), [self.at(.5)])
        self.assertEqual(len(win._bookmarks), 1)

    def test_task_at_cursor_names_the_cursors_like_the_timeline(self) -> None:
        self.addCleanup(self.view.clear_cursors)
        self.scene.clear_cursors()
        for f in (.8, .2):
            self.scene.add_cursor(self.at(f))
        self.win._rebuild_cursor_table()
        table = self.win._cursor_table
        self.assertEqual(
            [(table.item(r, 0).text(), table.item(r, 0).data(Qt.ItemDataRole.UserRole))
             for r in range(table.rowCount())],
            [("C2", self.at(.2)), ("C1", self.at(.8))])
        self.assertEqual(table.horizontalHeaderItem(3).text(), "Δ C2")
        self.assertEqual(table.item(0, 3).text(), "—")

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

    def test_restored_cursors_take_the_place_of_those_there(self) -> None:
        """Workspaces of version 1.0.0 hold the cursors twice."""
        self.addCleanup(self.cursors, 0)
        self.scene.clear_cursors()
        times = [self.at(.8), self.at(.2)]
        for ns in times:
            self.scene.add_cursor(ns)
        saved = viewport_to_json(capture_viewport(self.view))
        apply_viewport(self.view, viewport_from_json(saved))
        self.assertEqual(self.scene.cursor_times(), times)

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


class JumpTimeInputTests(unittest.TestCase):
    def test_in_the_unit_of_the_trace(self) -> None:
        for text, scale, want in (
                ("1.5 s", "us", 1_500_000), ("1.5 s", "ns", 1_500_000_000),
                ("2 ms", "ms", 2), ("1.5 ns", "ps", 1500), ("1500000", "us", 1_500_000),
                ("1e3", "us", 1000), ("-4 us", "us", -4), ("abc", "us", None),
                ("", "us", None), ("1e999", "us", None), ("1e305 s", "ns", None)):
            with self.subTest(text=text, scale=scale):
                self.assertEqual(_parse_jump_time(text, scale), want)

    def test_both_characters_for_micro(self) -> None:
        for text in ("1.5 \u00b5s", "1.5 \u03bcs", "1.5\u03bc", "1.5 us"):
            with self.subTest(text=text):
                self.assertEqual(_parse_time_input(text), 1500)


class CursorFrequencyTests(unittest.TestCase):
    def test_uses_the_time_unit_of_the_trace(self) -> None:
        self.assertEqual(_cursor_delta_frequency(1000, "us"), "1000.0 Hz")
        self.assertEqual(_cursor_delta_frequency(1_000_000, "ns"), "1000.0 Hz")
        self.assertEqual(_cursor_delta_frequency(2, "ms"), "500.0 Hz")
        self.assertEqual(_cursor_delta_frequency(0, "us"), "∞ Hz")


if __name__ == "__main__":
    unittest.main()
