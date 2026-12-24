"""Snapshot Editor: a pinch and Ctrl+wheel zoom at the pointer."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QEvent, QPoint, QPointF, Qt  # noqa: E402
from PySide6.QtGui import (  # noqa: E402
    QColor, QMouseEvent, QNativeGestureEvent, QPixmap, QPointingDevice, QWheelEvent,
)
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.stats import SnapshotEditorDialog  # noqa: E402

try:
    from tests import destroy_qt_widget
except Exception:  # pragma: no cover
    def destroy_qt_widget(w):
        w.close()
        w.deleteLater()

NONE = Qt.KeyboardModifier.NoModifier
CTRL = Qt.KeyboardModifier.ControlModifier
#: The Ctrl key of a Mac.
META = Qt.KeyboardModifier.MetaModifier


class SnapshotEditorZoomTests(unittest.TestCase):

    def setUp(self):
        self.app = QApplication.instance() or QApplication([])
        pm = QPixmap(1600, 1000)
        pm.fill(Qt.GlobalColor.white)
        self.ed = SnapshotEditorDialog(pm)
        self.ed._confirm_discard = lambda: True  # no question when it closes
        self.addCleanup(destroy_qt_widget, self.ed)
        self.ed.show()
        self.app.processEvents()

    def _wheel(self, widget, pos: QPointF, angle: int, mods) -> None:
        QApplication.sendEvent(widget, QWheelEvent(
            pos, QPointF(widget.mapToGlobal(pos)), QPoint(), QPoint(0, angle),
            Qt.MouseButton.NoButton, mods, Qt.ScrollPhase.NoScrollPhase, False))

    def _pinch(self, widget, pos: QPointF, value: float) -> None:
        QApplication.sendEvent(widget, QNativeGestureEvent(
            Qt.NativeGestureType.ZoomNativeGesture, QPointingDevice.primaryPointingDevice(),
            2, pos, pos, QPointF(widget.mapToGlobal(pos)), value, QPointF(0, 0)))

    def test_wheel_needs_ctrl(self):
        before = self.ed._scale
        c = self.ed._canvas
        self._wheel(c, QPointF(200, 150), 120, NONE)
        self.assertEqual(self.ed._scale, before)
        self._wheel(c, QPointF(200, 150), 120, CTRL)
        self.assertAlmostEqual(self.ed._scale, before * 1.15)
        self._wheel(c, QPointF(200, 150), 120, META)
        self.assertAlmostEqual(self.ed._scale, before * 1.15 ** 2)
        self._wheel(c, QPointF(200, 150), -240, CTRL)
        self.assertAlmostEqual(self.ed._scale, before)

    def test_small_steps_of_a_touch_pad_zoom_a_little(self):
        before = self.ed._scale
        for _ in range(12):
            self._wheel(self.ed._canvas, QPointF(200, 150), 10, CTRL)
        self.assertAlmostEqual(self.ed._scale, before * 1.15)

    def test_pinch_keeps_the_point_under_the_fingers(self):
        view, canvas = self.ed._scroll.viewport(), self.ed._canvas
        at = QPointF(view.width() * 0.7, view.height() * 0.6)

        def pixel() -> QPointF:
            return canvas.mapFrom(view, at) / self.ed._scale

        # Larger than the view, so that it can be moved.
        self.ed._zoom_by(3)
        self.app.processEvents()
        for bar in (self.ed._scroll.horizontalScrollBar(), self.ed._scroll.verticalScrollBar()):
            self.assertGreater(bar.maximum(), 100)
            bar.setValue(bar.maximum() // 2)
        first = pixel()
        for value in (0.3, 0.3, 0.1, -0.2, 0.25, -0.3):
            before = self.ed._scale
            self._pinch(canvas, canvas.mapFrom(view, at), value)
            self.assertAlmostEqual(self.ed._scale, before * (1 + value))
            self.assertLess((pixel() - first).manhattanLength(), 3.0)
        self.app.processEvents()
        self.assertLess((pixel() - first).manhattanLength(), 3.0)

    def _mouse(self, kind, pos: QPoint, held=Qt.MouseButton.LeftButton) -> None:
        """At *pos* of the view, whatever part of the picture is there."""
        canvas, view = self.ed._canvas, self.ed._scroll.viewport()
        at = QPointF(canvas.mapFrom(view, pos))
        QApplication.sendEvent(canvas, QMouseEvent(
            kind, at, QPointF(view.mapToGlobal(pos)), Qt.MouseButton.LeftButton, held, NONE))

    def _drag(self, a: QPoint, b: QPoint, press=QEvent.Type.MouseButtonPress) -> None:
        self._mouse(press, a)
        for i in range(1, 5):
            self._mouse(QEvent.Type.MouseMove, a + (b - a) * i / 4)
        self._mouse(QEvent.Type.MouseButtonRelease, b, Qt.MouseButton.NoButton)

    def _scrolled(self) -> tuple:
        s = self.ed._scroll
        return s.horizontalScrollBar().value(), s.verticalScrollBar().value()

    def _zoomed_with_a_shape(self) -> dict:
        shape = {'type': 'rect', 'color': QColor("red"), 'width': 3, 'dashed': False,
                 'x': 780.0, 'y': 480.0, 'w': 60.0, 'h': 60.0, 'x1': 780.0, 'y1': 480.0, 'x2': 840.0, 'y2': 540.0}
        self.ed._shapes.append(shape)
        self.ed._select(0)
        self.ed._set_zoom(2.0)
        self.app.processEvents()
        s = self.ed._scroll
        s.horizontalScrollBar().setValue(300)
        s.verticalScrollBar().setValue(60)
        return shape

    def test_a_drag_moves_a_zoomed_picture(self):
        self._zoomed_with_a_shape()
        x, y = self._scrolled()
        self._mouse(QEvent.Type.MouseMove, QPoint(20, 20), Qt.MouseButton.NoButton)
        self.assertEqual(self.ed._canvas.cursor().shape(), Qt.CursorShape.OpenHandCursor)
        self._drag(QPoint(20, 20), QPoint(80, 60))
        self.assertEqual(self._scrolled(), (x - 60, y - 40))
        self.assertEqual(self.ed._selected_idx, 0, "what was selected stays so")
        # One more from the same place, so quickly that it is a double click.
        self._drag(QPoint(20, 20), QPoint(10, 10), QEvent.Type.MouseButtonDblClick)
        self.assertEqual(self._scrolled(), (x - 50, y - 30))
        self._drag(QPoint(20, 20), QPoint(30, 30))
        self.assertEqual(len(self.ed._shapes), 1)
        # A click, also with an unsteady hand, moves nothing and deselects.
        self._drag(QPoint(20, 20), QPoint(22, 21))
        self.assertEqual(self._scrolled(), (x - 60, y - 40))
        self.assertEqual(self.ed._selected_idx, -1)

    def test_shapes_are_moved_and_drawn_in_a_zoomed_picture(self):
        shape = self._zoomed_with_a_shape()
        before = self._scrolled()
        k = self.ed._scale
        on_it = self.ed._canvas.mapTo(self.ed._scroll.viewport(), QPoint(round(810 * k), round(510 * k)))
        self._drag(on_it, on_it + QPoint(20, 10))
        self.assertAlmostEqual(shape['x'], 780 + 20 / k, delta=1)
        self.assertEqual(self._scrolled(), before)
        self.ed._select_tool('rect')
        self._drag(QPoint(20, 20), QPoint(90, 70))
        self.assertEqual((len(self.ed._shapes), self._scrolled()), (2, before))

    def test_nothing_to_move_when_all_of_it_shows(self):
        self.ed._select_tool('select')
        self._mouse(QEvent.Type.MouseMove, QPoint(60, 60), Qt.MouseButton.NoButton)
        self.assertEqual(self.ed._canvas.cursor().shape(), Qt.CursorShape.ArrowCursor)
        self._drag(QPoint(60, 60), QPoint(120, 90))
        self.assertEqual(self._scrolled(), (0, 0))

    def test_the_space_around_the_picture_zooms_too(self):
        before = self.ed._scale
        view = self.ed._scroll.viewport()
        self._pinch(view, QPointF(4, 4), 0.5)
        self._wheel(view, QPointF(4, 4), 120, CTRL)
        self.assertAlmostEqual(self.ed._scale, before * 1.5 * 1.15)

    def test_zooming_out_ends_where_all_of_it_is_seen(self):
        before = self.ed._scale
        self._pinch(self.ed._canvas, QPointF(100, 100), 0.5)
        for _ in range(6):
            self._pinch(self.ed._canvas, QPointF(100, 100), -0.4)
        self.assertAlmostEqual(self.ed._scale, before)


if __name__ == "__main__":
    unittest.main()
