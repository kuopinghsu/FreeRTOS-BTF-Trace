"""Snapshot Editor: the settings panel, moving numbers and texts with their own
tool, dashes of thick lines, and what must not get lost.
"""
from __future__ import annotations

import os
import unittest

try:
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtCore import QEvent, QPointF, Qt
    from PySide6.QtGui import QColor, QImage, QKeyEvent, QMouseEvent, QPixmap
    from PySide6.QtWidgets import QApplication
    from btf_viewer_pkg._bootstrap import install

    install()
    from btf_viewer_pkg.stats import SnapshotEditorDialog
    from tests import destroy_qt_widget
    _HAS_QT = True
except (ImportError, ModuleNotFoundError):
    _HAS_QT = False

W, H = 800, 500


@unittest.skipUnless(_HAS_QT, "PySide6 required")
class SnapshotEditorUxTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        # Not plain: what is painted in the wrong place shows.
        img = QImage(W, H, QImage.Format.Format_RGB32)
        for y in range(H):
            for x in range(W):
                img.setPixel(x, y, 0xFF000000 | (x * 7 % 60) << 16 | (y * 5 % 60) << 8 | 40)
        self.dlg = SnapshotEditorDialog(QPixmap.fromImage(img))
        self.asked, self.discard = 0, True
        self.dlg._confirm_discard = self._answer
        self.addCleanup(self._finish)
        self.dlg.resize(1200, 760)
        self.dlg.show()
        self._app.processEvents()

    def _finish(self) -> None:
        self.discard = True
        destroy_qt_widget(self.dlg)

    def _answer(self) -> bool:
        self.asked += 1
        return self.discard

    def _mouse(self, kind, x: float, y: float) -> None:
        at = QPointF(x * self.dlg._scale, y * self.dlg._scale)
        left, none = Qt.MouseButton.LeftButton, Qt.MouseButton.NoButton
        moved, up = kind == QEvent.Type.MouseMove, kind == QEvent.Type.MouseButtonRelease
        QApplication.sendEvent(self.dlg._canvas, QMouseEvent(
            kind, at, QPointF(self.dlg._canvas.mapToGlobal(at)),
            none if moved else left, none if up else left, Qt.KeyboardModifier.NoModifier))

    def _drag(self, x0: float, y0: float, x1: float, y1: float) -> None:
        self._mouse(QEvent.Type.MouseButtonPress, x0, y0)
        self._mouse(QEvent.Type.MouseMove, (x0 + x1) / 2, (y0 + y1) / 2)
        self._mouse(QEvent.Type.MouseMove, x1, y1)
        self._mouse(QEvent.Type.MouseButtonRelease, x1, y1)

    def _click(self, x: float, y: float) -> None:
        self._mouse(QEvent.Type.MouseButtonPress, x, y)
        self._mouse(QEvent.Type.MouseButtonRelease, x, y)

    def _key(self, key) -> None:
        self.dlg.keyPressEvent(QKeyEvent(QEvent.Type.KeyPress, key, Qt.KeyboardModifier.NoModifier))

    # ---- numbers and texts ----------------------------------------------
    def test_a_number_is_moved_with_the_number_tool(self) -> None:
        self.dlg._select_tool('badge')
        self._click(200, 200)
        self._drag(200, 200, 320, 260)
        self.assertEqual(len(self.dlg._shapes), 1, "no second number")
        s = self.dlg._shapes[0]
        self.assertAlmostEqual(s['x'], 320, delta=2)
        self.assertAlmostEqual(s['y'], 260, delta=2)
        self._click(500, 200)
        self.assertEqual([s['n'] for s in self.dlg._shapes], [1, 2])

    def test_a_text_is_moved_with_the_text_tool(self) -> None:
        self.dlg._select_tool('text')
        self._click(200, 200)
        self.dlg._text_input.setText("Late wake-up")
        self.dlg._commit_text_edit()
        self._drag(215, 210, 315, 250)
        self.assertEqual(len(self.dlg._shapes), 1)
        self.assertFalse(self.dlg._text_edit_active())
        self.assertAlmostEqual(self.dlg._shapes[0]['x'], 300, delta=2)
        self.assertAlmostEqual(self.dlg._shapes[0]['y'], 240, delta=2)

    def test_size_slider_is_for_the_selected_and_the_next_number(self) -> None:
        dlg = self.dlg
        dlg._select_tool('badge')
        self.assertTrue(dlg._insp_size_row.isVisible())
        self._click(200, 200)
        dlg._insp_size.setValue(64)
        self.assertEqual(dlg._shapes[0]['r'], 32)
        self._click(400, 200)
        self.assertEqual(dlg._shapes[1]['r'], 32)
        dlg._select_tool('rect')
        dlg._select(-1)
        self.assertFalse(dlg._insp_size_row.isVisible())

    # ---- drawing ----------------------------------------------------------
    def _runs(self, y: int, x0: int, x1: int, color: str) -> list:
        """How long the stretches in and out of *color* are along a row."""
        img = self.dlg._render_final_pixmap().toImage()
        want, runs, last = QColor(color), [], None
        for x in range(x0, x1):
            c = QColor(img.pixel(x, y))
            hit = abs(c.red() - want.red()) + abs(c.green() - want.green()) + abs(c.blue() - want.blue()) < 60
            if hit == last:
                runs[-1][1] += 1
            else:
                runs.append([hit, 1])
            last = hit
        return runs

    def test_dashes_stay_visible_on_thick_lines(self) -> None:
        for kind in ('line', 'rect'):
            for width in (2, 3, 10, 20):
                with self.subTest(kind=kind, width=width):
                    self.dlg._shapes = [{
                        'type': kind, 'color': QColor('#ff4444'), 'width': width, 'dashed': True,
                        'x': 100., 'y': 200., 'w': 600., 'h': 200.,
                        'x1': 100., 'y1': 200., 'x2': 700., 'y2': 200.}]
                    runs = self._runs(200, 160, 640, '#ff4444')[1:-1]
                    gaps = [n for hit, n in runs if not hit]
                    self.assertGreater(len(gaps), 4)
                    self.assertGreaterEqual(min(gaps), 4)

    def test_partial_redraws_leave_nothing_behind(self) -> None:
        dlg = self.dlg
        dlg._select_tool('rect')
        self._drag(100, 100, 300, 220)
        dlg._shapes[-1].update(label="blocked", label_font_size=30)
        dlg._set_default_width(12)
        dlg._select_tool('arrow')
        self._drag(350, 300, 600, 120)
        dlg._select_tool('badge')
        self._click(420, 380)
        dlg._insp_size.setValue(90)
        dlg._insp_size.setValue(20)
        dlg._select_tool('blur')
        self._drag(500, 300, 700, 420)
        dlg._select_tool('crop')
        self._drag(50, 50, 750, 450)
        dlg._select_tool('select')
        self._drag(101, 150, 180, 210)
        dlg._clear_crop()
        dlg._select(1)
        dlg._delete_selected()
        dlg._undo()
        self._app.processEvents()
        kept = dlg._canvas.grab().toImage()       # what the partial redraws need
        self.assertEqual(dlg._canvas._shown, dlg._visible_parts())
        dlg._canvas.update()
        self._app.processEvents()
        self.assertEqual(kept, dlg._canvas.grab().toImage())

    # ---- what must not get lost -------------------------------------------
    def test_escape_leaves_the_crop_alone(self) -> None:
        self.dlg._select_tool('crop')
        self._drag(100, 100, 400, 300)
        self.assertIsNotNone(self.dlg._crop)
        self.discard = False
        for _ in range(4):
            self._key(Qt.Key.Key_Escape)
        self.assertIsNotNone(self.dlg._crop)
        self.assertTrue(self.dlg.isVisible())
        self.assertGreaterEqual(self.asked, 1)

    def test_a_slip_with_the_crop_tool_keeps_the_crop(self) -> None:
        self.dlg._select_tool('crop')
        self._drag(100, 100, 400, 300)
        crop = dict(self.dlg._crop)
        for x, y in ((250, 50), (50, 250)):
            self._drag(50, 50, x, y)
            self.assertEqual(self.dlg._crop, crop)

    def test_a_side_dragged_across_the_opposite_one_turns_the_shape_over(self) -> None:
        dlg = self.dlg
        for handle, start, end, want in (
                ('e', (300, 250), (40, 250), (40, 200, 160, 100)),
                ('w', (200, 250), (460, 250), (300, 200, 160, 100)),
                ('s', (250, 300), (250, 40), (200, 40, 100, 160)),
                ('n', (250, 200), (250, 460), (200, 300, 100, 160))):
            dlg._shapes = []
            dlg._select_tool('rect')
            self._drag(200, 200, 300, 300)
            self.assertEqual(dlg._hit_control_point(*start), handle)
            self._drag(*start, *end)
            for key, value in zip('xywh', want):
                self.assertAlmostEqual(dlg._shapes[0][key], value, delta=2, msg=handle + key)

    def test_a_crop_dragged_beyond_the_picture_ends_at_its_edge(self) -> None:
        for x, y, want in ((-50, -40, (0, 0, 100, 120)),
                           (W + 50, H + 40, (100, 120, W - 100, H - 120))):
            self.dlg._set_crop(min(100, x), min(120, y), abs(x - 100), abs(y - 120))
            self.assertEqual(tuple(self.dlg._crop[k] for k in 'xywh'), want)

    def test_no_question_after_the_picture_is_copied(self) -> None:
        self.dlg._select_tool('badge')
        self._click(200, 200)
        self.dlg._on_copy()
        self.dlg.close()
        self.assertEqual(self.asked, 0)
        self.assertFalse(self.dlg.isVisible())

    def test_question_keeps_the_window_open(self) -> None:
        self.dlg._select_tool('badge')
        self._click(200, 200)
        self.discard = False
        self.dlg.close()
        self.assertEqual(self.asked, 1)
        self.assertTrue(self.dlg.isVisible())
        self.assertEqual(len(self.dlg._shapes), 1)

    def test_undo_in_the_middle_of_a_drag(self) -> None:
        self.dlg._select_tool('badge')
        self._click(200, 200)
        self._mouse(QEvent.Type.MouseButtonPress, 200, 200)
        self._mouse(QEvent.Type.MouseMove, 260, 200)
        self.dlg._undo()
        self.dlg._undo()
        self._mouse(QEvent.Type.MouseMove, 300, 200)
        self._mouse(QEvent.Type.MouseButtonRelease, 300, 200)
        self.assertEqual(self.dlg._shapes, [])

    # ---- colours -----------------------------------------------------------
    def test_color_goes_to_the_shape_and_the_next_ones(self) -> None:
        dlg = self.dlg
        dlg._select_tool('rect')
        self._drag(100, 100, 300, 220)
        dlg._insp_swatches.picked.emit('#44cc44')
        self.assertEqual(dlg._shapes[0]['color'].name(), '#44cc44')
        self.assertEqual(dlg._color.name(), '#44cc44')

    def test_pick_a_color_from_the_picture(self) -> None:
        dlg = self.dlg
        dlg._pick_btn.click()
        self.assertTrue(dlg._eyedrop and dlg._pick_tip.isVisible())
        self._click(100, 100)
        self.assertFalse(dlg._eyedrop)
        self.assertEqual(dlg._color.name(), QColor(dlg._orig_image.pixel(100, 100)).name())
        self.assertEqual(dlg._shapes, [])
        dlg._pick_btn.click()
        self._key(Qt.Key.Key_Escape)
        self.assertFalse(dlg._eyedrop or dlg._pick_tip.isVisible())


if __name__ == "__main__":
    unittest.main()
