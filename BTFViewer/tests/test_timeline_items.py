"""Items of the timeline: popups, highlighted segments, names, the loaded window."""
from __future__ import annotations

import os
import sys
import types
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QPoint, QPointF, QRectF, Qt  # noqa: E402
from PySide6.QtGui import (  # noqa: E402
    QBrush,
    QColor,
    QFontMetrics,
    QImage,
    QPainter,
    QPen,
    QTransform,
)
from PySide6.QtWidgets import QApplication, QGraphicsScene  # noqa: E402

from btf_viewer_pkg import graphics_items as gi  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.view import TimelineView  # noqa: E402

from tests import destroy_main_window  # noqa: E402

EXAMPLE_BTF = Path(__file__).resolve().parents[2] / "tracedata" / "example.btf.gz"


class _Popup:
    """Takes the text that the info popup would show."""

    def __init__(self) -> None:
        self.text = ""

    def show_at(self, _pos, text, **_kw) -> None:
        self.text = text


class _Event:
    def __init__(self, x: float, y: float) -> None:
        self._pos = QPointF(x, y)

    def pos(self) -> QPointF:
        return self._pos

    def screenPos(self) -> QPoint:  # noqa: N802
        return self._pos.toPoint()

    def widget(self):
        return None


def _sti(time: int, note: str, target: str = "mutex"):
    return types.SimpleNamespace(time=time, note=note, core="Core_0", target=target, event="trigger")


class _ItemTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def hover(self, item, x: float, y: float) -> str:
        """The text of the popup with the pointer at *x*, *y*; empty without one."""
        popup = _Popup()
        with mock.patch.object(gi, "_get_popup", lambda: popup), \
                mock.patch.object(gi, "_hide_popup", lambda: None), \
                mock.patch.object(gi.QGraphicsItem, "hoverMoveEvent", lambda *_a: None):
            item.hoverMoveEvent(_Event(x, y))
        return popup.text


class PopupTests(_ItemTest):
    def test_marker_under_the_pointer_not_one_to_its_left(self) -> None:
        at = [10.0, 12.0, 15.0, 15.0, 18.0, 40.0]
        marks = [(c, QColor("red"), _sti(i, f"note{i}")) for i, c in enumerate(at)]
        for horiz in (True, False):
            size = (100, 20) if horiz else (20, 100)
            item = gi._BatchStiItem(QRectF(0, 0, *size), marks, "us", horiz, 10.0)
            for pos, note in ((10, 0), (12, 1), (15, 2), (17, 4), (18, 4), (2, 0),
                              (26, 4), (33, 5), (48, 5), (1, None), (29, None), (49, None)):
                with self.subTest(horiz=horiz, pos=pos):
                    text = self.hover(item, *((pos, 5) if horiz else (5, pos)))
                    if note is None:
                        self.assertEqual(text, "")
                    else:
                        self.assertIn(f"note{note}<", text)

    def test_names_of_the_trace_are_no_markup(self) -> None:
        seg = types.SimpleNamespace(task="[0/3]Queue<int>", start=0, end=50, core="C<0>")
        trace = types.SimpleNamespace()
        row = gi._BatchRowItem(
            QRectF(0, 0, 100, 20),
            [(QRectF(0, 1, 50, 18), QBrush(QColor("red")), QPen(), seg)], "us", trace=trace)
        near = types.SimpleNamespace(task="vector<Task>", start=60, end=70, core="C<0>")
        with mock.patch.object(gi, "_seg_core_neighbors", lambda *_a: (near, near, 1, 3)):
            texts = [self.hover(row, 10, 10)]
        ev = _sti(5, "len<8>", "a<b>c")
        marker = gi._BatchStiItem(QRectF(0, 0, 100, 20), [(5.0, QColor("red"), ev)], "us", True, 10.0)
        texts.append(self.hover(marker, 5, 10))
        wave = gi._BatchStiWaveformItem(QRectF(0, 0, 100, 40), [ev], "us", 0, 1.0, 0.0)
        texts.append(self.hover(wave, 5, 10))
        for text in texts:
            for raw in ("<int>", "<0>", "<Task>", "<8>", "a<b>c"):
                self.assertNotIn(raw, text)
        self.assertIn("Queue&lt;int&gt;", texts[0])
        self.assertIn("vector&lt;Task&gt;", texts[0])
        for text in texts[1:]:
            self.assertIn("len&lt;8&gt;", text)
            self.assertIn("a&lt;b&gt;c", text)

        scene = types.SimpleNamespace(_locked_task=None, _hover_highlight=False)
        label = gi._TaskLabelItem(QRectF(0, 0, 50, 20), "q", scene, tooltip_text="Queue<int>[3]")
        popup = _Popup()
        with mock.patch.object(gi, "_get_popup", lambda: popup), \
                mock.patch.object(gi.QGraphicsRectItem, "hoverMoveEvent", lambda *_a: None):
            label.hoverMoveEvent(_Event(5, 5))
        self.assertEqual(popup.text, "Queue&lt;int&gt;[3]")


class HighlightTests(_ItemTest):
    def _drawn(self, height: float, gap: float, horiz: bool = True) -> tuple:
        """Size of a highlighted segment across the time axis, and of its row item."""
        if horiz:
            band, bar = QRectF(0, 50, 400, height), QRectF(20, 51, 100, height - 2)
        else:
            band, bar = QRectF(50, 0, height + gap, 400), QRectF(51, 20, height + gap - 2, 100)
        item = gi._BatchRowItem(
            band, [(bar, QBrush(QColor("red")), QPen(QColor("blue"), 2.5), None)], "us", row_gap=gap)
        drawn = []

        class Painter:
            def __getattr__(self, _name):
                return lambda *_a: None

            def worldTransform(self):  # noqa: N802
                return QTransform()

            def drawRect(self, rect):  # noqa: N802
                drawn.append(QRectF(rect))

        option = types.SimpleNamespace(exposedRect=item.boundingRect())
        item.paint(Painter(), option)
        self.assertTrue(item.boundingRect().contains(drawn[0]))
        self.assertEqual(drawn[0].center(), bar.center())
        return drawn[0].height() if horiz else drawn[0].width()

    def test_highlighted_segment_follows_the_row_height(self) -> None:
        for height, gap in ((22, 4), (60, 4), (12, 4), (30, 0)):
            for horiz in (True, False):
                with self.subTest(height=height, gap=gap, horiz=horiz):
                    self.assertAlmostEqual(
                        self._drawn(height, gap, horiz), (height + gap) * 1.1)

    def test_name_starts_at_the_visible_part_of_a_long_segment(self) -> None:
        font = QApplication.font()
        font.setPixelSize(12)
        for horiz in (True, False):
            with self.subTest(horiz=horiz):
                if horiz:
                    band, bar = QRectF(100, 0, 3000, 22), QRectF(200, 1, 2800, 20)
                else:
                    band, bar = QRectF(0, 100, 22, 3000), QRectF(1, 200, 20, 2800)
                scene = QGraphicsScene()
                scene.addItem(gi._BatchRowItem(
                    band, [(bar, QBrush(QColor("#000000")), QPen(Qt.PenStyle.NoPen), None)], "us",
                    label_font=font, label_fm=QFontMetrics(font), label_text="Worker"))
                size = (600, 22) if horiz else (22, 600)
                image = QImage(*size, QImage.Format.Format_RGB32)
                image.fill(QColor("#000000"))
                painter = QPainter(image)
                source = QRectF(1000, 0, 600, 22) if horiz else QRectF(0, 1000, 22, 600)
                scene.render(painter, QRectF(0, 0, *size), source)
                painter.end()
                light = [i for i in range(600) for j in range(22)
                         if QColor(image.pixel(*((i, j) if horiz else (j, i)))).lightness() > 100]
                # The first 100 px are under the frozen labels.
                self.assertTrue(light)
                self.assertGreaterEqual(min(light), 100)
                self.assertLess(min(light), 110)


class ZoomedViewTests(_ItemTest):
    @classmethod
    def setUpClass(cls) -> None:
        super().setUpClass()
        if not EXAMPLE_BTF.is_file():
            raise unittest.SkipTest(f"missing trace fixture: {EXAMPLE_BTF}")
        cls.trace = _parse_btf(str(EXAMPLE_BTF))

    def _view(self, fraction: float, horizontal: bool = True, setup=None):
        """A view that shows *fraction* of the trace around its middle."""
        view = TimelineView()
        self.addCleanup(destroy_main_window, view)
        view.resize(1200, 700)
        view.show()
        view.load_trace(self.trace)
        self.app.processEvents()
        view.zoom_fit()
        view.set_horizontal(horizontal)
        scene, trace = view._scene, self.trace
        if setup:
            setup(scene)
        middle = (trace.time_min + trace.time_max) // 2
        half = int((trace.time_max - trace.time_min) * fraction / 2)
        view._fit_mode = False
        scene.zoom_to_range(middle - half, middle + half, view._time_axis_viewport_px())
        view._navigate_time_to_ns(middle)
        self.app.processEvents()
        return view, scene

    def test_rebuilds_keep_the_loaded_window(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                view, scene = self._view(0.002, horizontal)
                self.assertTrue(view._virtual_time_scroll_active)
                window = (scene._vp_ns_lo, scene._vp_ns_hi)
                shown = view._visible_time_ns_range()
                self.assertLess(window[1] - window[0],
                                (self.trace.time_max - self.trace.time_min) * 0.1)
                for task in list(self.trace.tasks)[:4]:
                    scene.set_highlighted_task(task, locked=True)
                    self.app.processEvents()
                    self.assertEqual((scene._vp_ns_lo, scene._vp_ns_hi), window)
                    now = view._visible_time_ns_range()
                    for a, b in zip(now, shown):
                        self.assertAlmostEqual(a, b, delta=2 * scene._timescale_per_px)

    def test_expanded_tag_of_a_column_is_drawn_at_its_time(self) -> None:
        for mode in ("task", "core"):
            with self.subTest(mode=mode):
                def setup(scene) -> None:
                    scene._sti_expanded.add("tag0_event")
                    scene._view_mode = mode
                _view, scene = self._view(0.05, False, setup)
                self.assertGreater(scene._scene_origin_ns, self.trace.time_min)
                wave, = [i for i in scene.items() if isinstance(i, gi._BatchStiWaveformColumnItem)]
                self.assertTrue(wave._events)
                for ev in (wave._events[0], wave._events[-1]):
                    drawn = wave._y_offset + (ev.time - wave._time_min) * wave._px_per_ns
                    self.assertAlmostEqual(drawn, scene.ns_to_scene_coord(ev.time), places=3)

    def test_popups_follow_the_decimals_of_times(self) -> None:
        kinds = (gi._BatchRowItem, gi._BatchStiItem, gi._BatchStiWaveformItem)
        for horizontal in (True, False):
            for mode in ("task", "core"):
                with self.subTest(horizontal=horizontal, mode=mode):
                    def setup(scene) -> None:
                        scene._sti_expanded.add("tag0_event")
                        scene._view_mode = mode
                        scene._time_decimals = 6
                    _view, scene = self._view(0.05, horizontal, setup)
                    items = [i for i in scene.items() if isinstance(i, kinds)]
                    want = kinds if horizontal else kinds[:2]
                    self.assertEqual({type(i) for i in items}, set(want))
                    self.assertEqual({i._time_decimals for i in items}, {6})
        item = gi._BatchStiItem(QRectF(0, 0, 100, 20), [(5.0, QColor("red"), _sti(1234567, "n"))],
                                "ns", True, 10.0, time_decimals=6)
        self.assertIn("1.234567 ms", self.hover(item, 5, 5))


if __name__ == "__main__":
    unittest.main()
