"""The timeline under the mouse: clicks and drags of cursors and marks, the
wheel, the label column, and which rows are built, shown and jumped to."""
from __future__ import annotations

import os
import sys
import threading
import time
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QEvent, QPoint, QPointF, Qt  # noqa: E402
from PySide6.QtGui import QMouseEvent, QWheelEvent  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.graphics_items import _TaskLabelItem  # noqa: E402
from btf_viewer_pkg.parser import (  # noqa: E402
    TraceMeasurement, _parse_btf, _task_merge_key,
)
from btf_viewer_pkg.view import TimelineView  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACES = BTF_ROOT.parent / "tracedata"
LEFT = Qt.MouseButton.LeftButton


class TimelineViewTestCase(unittest.TestCase):
    TRACE = "example-4cores.btf.gz"
    SIZE = (1000, 600)

    @classmethod
    def setUpClass(cls) -> None:
        path = TRACES / cls.TRACE
        if not path.is_file():
            raise unittest.SkipTest(f"missing {path}")
        cls.app = QApplication.instance() or QApplication([])
        cls.trace = _parse_btf(str(path))

    def setUp(self) -> None:
        self.view = TimelineView()
        self.addCleanup(destroy_main_window, self.view)
        self.view.resize(*self.SIZE)
        self.view.show()
        self.view.load_trace(self.trace)
        self.scene = self.view._scene
        QTest.qWait(30)

    def zoom(self, lo: float, hi: float) -> None:
        span = self.trace.time_max - self.trace.time_min
        self.view._fit_mode = False
        self.scene.zoom_to_range(
            self.trace.time_min + int(span * lo), self.trace.time_min + int(span * hi),
            self.view._time_axis_viewport_px())
        self.view.zoom_changed.emit(self.scene.timescale_per_px)
        QTest.qWait(80)


class LineClickTests(TimelineViewTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.changes = []
        self.view.pre_change.connect(lambda: self.changes.append(1))

    def mouse(self, kind, along: float) -> None:
        # In the ruler, where no segment is.
        pos = QPointF(along, 8) if self.scene._horizontal else QPointF(8, along)
        none = Qt.MouseButton.NoButton
        event = QMouseEvent(
            kind, pos, self.view.viewport().mapToGlobal(pos),
            none if kind == QEvent.Type.MouseMove else LEFT,
            none if kind == QEvent.Type.MouseButtonRelease else LEFT,
            Qt.KeyboardModifier.NoModifier)
        {QEvent.Type.MouseButtonPress: self.view.mousePressEvent,
         QEvent.Type.MouseMove: self.view.mouseMoveEvent,
         QEvent.Type.MouseButtonRelease: self.view.mouseReleaseEvent}[kind](event)

    def drag(self, *along: float) -> None:
        self.mouse(QEvent.Type.MouseButtonPress, along[0])
        for at in along[1:]:
            self.mouse(QEvent.Type.MouseMove, at)
        self.mouse(QEvent.Type.MouseButtonRelease, along[-1])

    def test_a_click_on_a_cursor_removes_it(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.view.set_horizontal(horizontal)
                self.drag(400)
                self.assertEqual(len(self.scene.cursor_times()), 1)
                self.changes.clear()
                self.drag(403, 404)
                self.assertEqual(self.scene.cursor_times(), [])
                self.assertEqual(len(self.changes), 1)
                # The end of a double click must not place another one.
                self.mouse(QEvent.Type.MouseButtonRelease, 404)
                self.assertEqual(self.scene.cursor_times(), [])

    def test_a_drag_moves_the_cursor(self) -> None:
        self.drag(400)
        (before,) = self.scene.cursor_times()
        self.changes.clear()
        self.drag(400, 403, 450)
        (after,) = self.scene.cursor_times()
        self.assertGreater(after, before)
        self.assertEqual(len(self.changes), 1)
        # Back to where it was held is still a drag.
        self.drag(450, 500, 450)
        self.assertEqual(len(self.scene.cursor_times()), 1)

    def test_a_click_on_a_mark_changes_nothing(self) -> None:
        ns = self.scene.scene_to_ns(400)
        self.scene._mark_data = [(ns, "mark", "#ff0000", "bookmark", 1)]
        moved = []
        self.view.mark_moved.connect(lambda *a: moved.append(a))
        self.drag(400, 402)
        self.assertEqual((self.changes, moved), ([], []))
        self.assertEqual(self.scene._mark_data[0][0], ns)
        self.drag(400, 450)
        self.assertEqual((len(self.changes), len(moved)), (1, 1))
        self.assertNotEqual(self.scene._mark_data[0][0], ns)

    def test_a_click_on_a_label_spares_the_cursor_scrolled_below_it(self) -> None:
        self.zoom(.4, .5)
        ns = self.scene.scene_to_ns(self.view.mapToScene(50, 0).x())
        self.scene.add_cursor(ns)
        self.drag(50)
        self.assertEqual(self.scene.cursor_times(), [ns])
        self.assertEqual(self.changes, [])


class WheelTests(TimelineViewTestCase):
    def wheel(self, x: int, y: int, mods=Qt.KeyboardModifier.NoModifier) -> None:
        at = QPointF(self.view.viewport().rect().center())
        self.view.wheelEvent(QWheelEvent(
            at, self.view.viewport().mapToGlobal(at), QPoint(), QPoint(x, y),
            Qt.MouseButton.NoButton, mods, Qt.ScrollPhase.NoScrollPhase, False))
        QTest.qWait(150)

    def test_ctrl_and_a_sideways_wheel_do_not_zoom(self) -> None:
        self.zoom(.4, .5)
        before = self.scene.timescale_per_px
        for x in (120, -120, 0):
            self.wheel(x, 0, Qt.KeyboardModifier.ControlModifier)
            self.assertEqual(self.scene.timescale_per_px, before)
        self.wheel(0, -120, Qt.KeyboardModifier.ControlModifier)
        self.assertGreater(self.scene.timescale_per_px, before)

    def test_the_wheel_moves_time_like_the_scroll_bar(self) -> None:
        """Down (vertical layout) and to the right (horizontal) is later."""
        for horizontal, later in ((True, (-120, 0)), (False, (0, -120))):
            with self.subTest(horizontal=horizontal):
                self.view.set_horizontal(horizontal)
                self.zoom(.4, .5)
                start = self.view._visible_time_ns_range()[0]
                self.wheel(*later)
                moved = self.view._visible_time_ns_range()[0]
                self.assertGreater(moved, start)
                self.wheel(-later[0], -later[1])
                self.assertLess(self.view._visible_time_ns_range()[0], moved)


class RowTests(TimelineViewTestCase):
    def row(self, core: str, mk: str) -> tuple:
        """Where the builder put the row, from the shared list of rows."""
        name = next(k for k, _lo, _hi in self.scene._orth_rows()
                    if k.startswith(f"sub:{core}:")
                    and self.names[k.split(":", 2)[2]] == mk)
        return next((lo, hi) for k, lo, hi in self.scene._orth_rows() if k == name)

    def test_core_view_finds_the_row_with_filters(self) -> None:
        from btf_viewer_pkg.parser import _measure_task_name
        core = self.trace.core_names[-1]
        self.view.set_view_mode("core")
        for name in self.trace.core_names:
            self.scene._core_expanded[name] = True
        filters = {
            "none": lambda: None,
            "core": lambda: self.scene.set_core_filter([core]),
            "migrated": lambda: self.scene.set_migrated_only_filter(True),
        }
        for horizontal in (True, False):
            self.view.set_horizontal(horizontal)
            for name, set_filter in filters.items():
                with self.subTest(filter=name, horizontal=horizontal):
                    self.scene.set_core_filter(None)
                    self.scene.set_migrated_only_filter(False)
                    set_filter()
                    _cores, tasks = self.scene._filtered_core_view_tasks()
                    raw = tasks[core][-1]
                    mk = _task_merge_key(raw)
                    self.names = {_measure_task_name(_task_merge_key(t)): _task_merge_key(t)
                                  for t in tasks[core]}
                    lo, hi = self.row(core, mk)
                    self.assertEqual(self.scene.task_orth_scene_span(mk, core), (lo, hi))
                    if name == "core":
                        self.assertEqual(
                            self.scene.task_orth_scene_coord(mk), (lo + hi) / 2)

    def test_the_overview_follows_the_core_filter(self) -> None:
        self.view._paint_nav_pixmap()
        self.scene.set_core_filter(self.trace.core_names[:1])
        shown = self.view._paint_nav_pixmap().toImage()
        self.view._nav_bg_pix = None
        self.assertEqual(shown, self.view._paint_nav_pixmap().toImage())

    def test_a_fitted_trace_stays_fitted_with_other_labels(self) -> None:
        for horizontal in (True, False):
            self.view.set_horizontal(horizontal)
            for width in (300, 100, 160):
                with self.subTest(horizontal=horizontal, width=width):
                    self.view.set_label_width(width)
                    self.assertAlmostEqual(
                        self.scene.ns_to_scene_coord(self.trace.time_max),
                        self.view._time_axis_viewport_px(), delta=2)
        self.view.set_horizontal(True)
        self.zoom(.4, .5)
        before = self.scene.timescale_per_px
        self.view.set_label_width(300)
        self.assertEqual(self.scene.timescale_per_px, before)
        span = self.trace.time_max - self.trace.time_min
        self.assertAlmostEqual(
            self.scene._timescale_per_px_fit,
            span / (self.view._time_axis_viewport_px() - 300), delta=1e-6)


class EnlargedWindowTests(TimelineViewTestCase):
    TRACE = "example-128cores.btf.gz"
    SIZE = (1000, 250)

    def test_an_enlarged_window_is_filled_with_rows(self) -> None:
        for horizontal, fitted in ((True, True), (True, False), (False, False)):
            with self.subTest(horizontal=horizontal, fitted=fitted):
                self.view.resize(1000, 250) if horizontal else self.view.resize(250, 600)
                QTest.qWait(400)
                self.view.set_horizontal(horizontal)
                if fitted:
                    self.view.zoom_fit()
                else:
                    self.zoom(.4, .5)
                QTest.qWait(200)
                self.view.resize(1000, 1600) if horizontal else self.view.resize(1900, 600)
                until = time.monotonic() + 10
                QTest.qWait(200)
                while self.missing(horizontal) > 40 and time.monotonic() < until:
                    QTest.qWait(50)
                self.assertLessEqual(self.missing(horizontal), 40)

    def missing(self, horizontal: bool) -> float:
        """Pixels of the viewport after the last row that was built."""
        end = self.view.mapToScene(self.view.viewport().rect().bottomRight())
        labels = [i.sceneBoundingRect() for i in self.scene.items()
                  if isinstance(i, _TaskLabelItem)]
        last = max(r.bottom() if horizontal else r.right() for r in labels)
        return (end.y() if horizontal else end.x()) - last


class BadgeTests(TimelineViewTestCase):
    def test_badges_that_meet_do_not_hang(self) -> None:
        """Positions near a power of two, where the sum is rounded."""
        self.view.set_horizontal(False)
        row = self.scene._orth_rows()[0][0]
        self.scene._measurement_data = [
            TraceMeasurement(ns=1, end=2, label="", id=i, row=row) for i in (1, 2, 3)]
        at = [0.0]
        self.scene._measure_shape = lambda *_a: {
            "lo": at[0], "hi": at[0] + 30, "badge": at[0],
            "along": 18.3, "width": 60.0, "height": 18.3}
        self.scene._add_measure_items = lambda *_a, **_k: None
        done = threading.Event()

        def sweep() -> None:
            for i in range(3000):
                at[0] = 1003.7 + i * 0.00677
                self.scene._draw_measurements()
                tops = sorted(s[1]["badge"] for s in self.scene._measurement_shapes)
                if any(b - a < 20.3 - 1e-6 for a, b in zip(tops, tops[1:])):
                    return
            done.set()

        # In a thread, so that a loop without an end fails and does not hang.
        thread = threading.Thread(target=sweep, daemon=True)
        thread.start()
        thread.join(60)
        self.assertTrue(done.is_set())


if __name__ == "__main__":
    unittest.main()
