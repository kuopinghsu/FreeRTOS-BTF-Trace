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

from PySide6.QtCore import QPoint, QPointF, Qt  # noqa: E402
from PySide6.QtGui import (  # noqa: E402
    QNativeGestureEvent, QPixmap, QPointingDevice, QWheelEvent,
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
