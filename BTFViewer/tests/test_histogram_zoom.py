"""Zoom of the histograms along their values, and of the samples over time.

``fixtures/histogram-zoom-golden.json`` has what the Python, the web and the
Rust viewer all have to show. After a wanted change of the zoom, write it anew:

    python3 tests/test_histogram_zoom.py --write
"""
from __future__ import annotations

import json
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

from PySide6.QtCore import QEvent, QPoint, QPointF, QSize, Qt  # noqa: E402
from PySide6.QtGui import QColor, QMouseEvent, QWheelEvent  # noqa: E402
from PySide6.QtWidgets import QApplication, QComboBox  # noqa: E402

from btf_viewer_pkg import stats as S  # noqa: E402

GOLDEN = BTF_ROOT / "tests" / "fixtures" / "histogram-zoom-golden.json"
SAMPLES = {
    "whole": [(i * i * 37) % 5000 + 20 for i in range(200)] + [60000, 90000],
    "fractions": [((i * 7919) % 1000) / 64 - 5 for i in range(150)],
    "few": [10, 20, 30],
    "same": [5, 5, 5],
}
# One after the other: a zoom at a share of the width, or a move by a share.
STEPS = [["zoom", 0.5, 1.15], ["zoom", 0.3, 4.0], ["pan", 0.25], ["zoom", 0.8, 40.0], ["pan", -0.4],
         ["zoom", 0.1, 1e6], ["zoom", 0.5, 0.5], ["pan", 30.0], ["zoom", 0.6, 0.01], ["zoom", 0.5, 1e-9]]


def _after_steps(values: list, mode: str) -> list:
    out, view = [], None
    for what, at, *factor in STEPS:
        model = S._hist_build_model(values, "ns", mode, value_as_time=False, view=view)
        if what == "zoom":
            view = S._hist_zoom_view(model, model["margin_left"] + at * model["plot_w"], factor[0])
        elif view:
            view = S._hist_pan_view(model, view, at)
        model = S._hist_build_model(values, "ns", mode, value_as_time=False, view=view)
        bars = model["bars"]
        out.append({"view": view and list(view), "can": list(S._hist_can_zoom(model)),
                    "counts": [b[5] for b in bars], "from": bars[0][6], "to": bars[-1][7]})
    return out


def _golden() -> dict:
    return {"steps": STEPS, "cases": [
        {"name": name, "mode": mode, "values": values, "after": _after_steps(values, mode)}
        for name, values in SAMPLES.items() for mode in ("linear", "percentile", "log")]}


class HistogramZoomModelTest(unittest.TestCase):
    def test_all_viewers_show_the_same(self) -> None:
        self.assertEqual(json.loads(json.dumps(_golden())), json.loads(GOLDEN.read_text("utf-8")))

    def test_names_beside_the_samples_keep_apart(self):
        # The same numbers are in web/tests/plotTimeAxis.test.js.
        self.assertEqual(S._spread_names([20, 100, 60], 12, 200), [20, 100, 60])
        self.assertEqual(S._spread_names([195, 200, 200, 90], 12, 200), [176, 188, 200, 90])
        self.assertEqual(S._spread_names([50, 50, 55, 50], 12, 200), [50, 62, 86, 74])
        self.assertEqual(S._spread_names([], 12, 200), [])

    def test_a_log_axis_has_names_up_to_its_end(self):
        values = [29_000 * 1.05 ** i for i in range(158)]   # to about 60 ms
        model = S._hist_build_model(values, "ns", "log")
        self.assertEqual([t[1] for t in model["x_ticks"]], ["100.0 µs", "1.0 ms", "10.0 ms"])
        few = S._hist_build_model([v for v in values if v < 1e6], "ns", "log")
        self.assertEqual([t[1] for t in few["x_ticks"]], ["50.0 µs", "100.0 µs", "200.0 µs", "500.0 µs"])
        same = S._hist_build_model([7000] * 5, "ns", "log")
        self.assertEqual(len(same["x_ticks"]), 3)

    def test_bars_have_all_samples_of_the_view(self) -> None:
        for name, values in SAMPLES.items():
            for mode in ("linear", "percentile", "log"):
                view = None
                for factor in (3.0, 2.0, 5.0):
                    model = S._hist_build_model(values, "ns", mode, view=view)
                    view = S._hist_zoom_view(model, 300, factor)
                model = S._hist_build_model(values, "ns", mode, view=view)
                lo, hi = view or model["limits"][:2]
                bars = [b for b in model["bars"] if b[4] == "regular"]
                with self.subTest(name=name, mode=mode, view=view):
                    if view is None:
                        continue  # nothing to zoom into
                    self.assertGreaterEqual(sum(b[5] for b in bars), sum(lo <= v < hi for v in values))
                    # Each bar has what is between its edges.
                    for b in bars[:-1]:
                        self.assertEqual(b[5], sum(b[6] <= v < b[7] for v in values))
                    self.assertTrue(all(a[7] == b[6] for a, b in zip(bars, bars[1:])))

    def test_names_on_the_axis_differ(self) -> None:
        values = SAMPLES["whole"]
        for mode in ("linear", "log"):
            view = None
            for _ in range(40):
                model = S._hist_build_model(values, "ns", mode, view=view)
                names = [t[1] for t in model["x_ticks"]]
                self.assertEqual(len(names), len(set(names)), names)
                view = S._hist_zoom_view(model, 400, 1.5)
            self.assertAlmostEqual(view[1] - view[0], 10)  # the narrowest view of whole numbers

    def test_times_around_a_second_that_are_nanoseconds_apart(self) -> None:
        values = [10 ** 9 + i * 7 for i in range(200)]
        model = S._hist_build_model(values, "ns", "linear", view=(1e9 + 300, 1e9 + 420))
        self.assertEqual([t[1] for t in model["x_ticks"]], [f"1.000000{i} s" for i in range(30, 43, 2)])

    def test_times_less_than_a_unit_apart_fill_the_axis(self) -> None:
        values = [0.3 + i / 400 for i in range(201)]   # interrupt latencies
        for scale, last in (("us", "800.0 ns"), ("ms", "800.0 µs")):
            for mode in ("auto", "linear", "percentile"):
                model = S._hist_build_model(values, scale, mode)
                self.assertTrue(all(b[5] for b in model["bars"]), (scale, mode, model["bars"]))
                if mode != "percentile":
                    self.assertEqual(model["x_ticks"][-1][1], last)
        # Equal ones still get a unit, also when they differ by rounding only.
        for same in ([0.3] * 5, [0.3, 0.30000000000000004]):
            model = S._hist_build_model(same, "us", "linear")
            self.assertEqual([t[1] for t in model["x_ticks"]], ["300.0 ns", "800.0 ns", "1.3 µs"])
        self.assertEqual(S._hist_positive_span(5, 5), 1.0)
        self.assertEqual(S._hist_positive_span(5, 7), 2)

    def test_names_on_the_axis_are_not_cut_to_whole_units(self) -> None:
        def names(values, scale, mode="linear"):
            return [t[1] for t in S._hist_build_model(values, scale, mode)["x_ticks"]]

        self.assertEqual(names([27, 27, 27], "ms"), ["27.0 ms", "27.5 ms", "28.0 ms"])
        self.assertEqual(names([0, 99], "us"), ["0.0 ns", "49.5 µs", "99.0 µs"])
        # As many decimals as tell them apart.
        self.assertEqual(names([10 ** 6, 10 ** 6 + 100], "ns"), ["1.00000 ms", "1.00005 ms", "1.00010 ms"])
        self.assertIn("full range 300.0 ns–20.0 µs", S._hist_build_model([0.3, 19.96], "us")["caption"])

    def test_a_huge_step_out_of_a_log_axis_shows_all(self) -> None:
        values = SAMPLES["whole"]
        model = S._hist_build_model(values, "ns", "log", view=(100.0, 200.0))
        self.assertIsNone(S._hist_zoom_view(model, 400, 1e-9))


class HistogramZoomWidgetTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        points = [(i, v, i) for i, v in enumerate(SAMPLES["whole"])]
        self.dlg = S._MetricsPlotDialog(
            "Task - Execution Time", points, "ns", QColor("#4CAF50"), lambda *a: None,
            False, False, "FULL TRACE", "all")
        self.dlg.resize(900, 700)
        self.dlg.show()
        self._app.processEvents()
        self.hist = self.dlg._histogram
        self.scale = self.dlg._hist_scale
        self.scale.setCurrentIndex(1)
        self.dlg.grab()
        self.addCleanup(self.dlg.deleteLater)

    def _wheel(self, x: float, dy: int = 0, dx: int = 0,
               mods=Qt.KeyboardModifier.ControlModifier) -> bool:
        pos = QPointF(x, self.hist.height() / 2)
        event = QWheelEvent(pos, self.hist.mapToGlobal(pos), QPoint(), QPoint(dx, dy),
                            Qt.MouseButton.NoButton, mods, Qt.ScrollPhase.NoScrollPhase, False)
        self._app.sendEvent(self.hist, event)
        self.dlg.grab()
        return event.isAccepted()

    def _mouse(self, kind: QEvent.Type, x: float) -> None:
        pos = QPointF(x, self.hist.height() / 2)
        held = Qt.MouseButton.NoButton if kind == QEvent.Type.MouseButtonRelease else Qt.MouseButton.LeftButton
        self._app.sendEvent(self.hist, QMouseEvent(
            kind, pos, self.hist.mapToGlobal(pos), Qt.MouseButton.LeftButton, held,
            Qt.KeyboardModifier.NoModifier))
        self.dlg.grab()

    def _value_at(self, x: float) -> float:
        lo, hi = self.hist._view or self.hist._model()["axis"][2:4]
        return lo + (x - self.hist._plot_left) / self.hist._plot_w * (hi - lo)

    def test_ctrl_wheel_zooms_at_the_pointer(self) -> None:
        x = self.hist._plot_left + self.hist._plot_w * 0.3
        before = self._value_at(x)
        for _ in range(4):
            self.assertTrue(self._wheel(x, 120))
        lo, hi = self.hist._view
        self.assertAlmostEqual((90001 - 20) / (hi - lo), 1.15 ** 4, places=2)
        self.assertAlmostEqual(self._value_at(x), before, delta=(hi - lo) / 200)
        for _ in range(4):
            self._wheel(x, -120)
        self.assertIsNone(self.hist._view)

    def test_the_plain_wheel_is_left_to_the_page(self) -> None:
        plain = Qt.KeyboardModifier.NoModifier
        self.assertFalse(self._wheel(300, 120, mods=plain))
        self._wheel(300, 120)
        view = self.hist._view
        self.assertFalse(self._wheel(300, 120, mods=plain))
        self.assertEqual(self.hist._view, view)

    def test_drag_and_sideways_wheel_move_the_view(self) -> None:
        for _ in range(8):
            self._wheel(300, 120)
        lo, hi = self.hist._view
        self._mouse(QEvent.Type.MouseButtonPress, 400)
        self._mouse(QEvent.Type.MouseMove, 400 - self.hist._plot_w / 10)
        self._mouse(QEvent.Type.MouseButtonRelease, 400 - self.hist._plot_w / 10)
        moved = self.hist._view
        self.assertAlmostEqual(moved[0] - lo, (hi - lo) / 10, delta=(hi - lo) / 100)
        self.assertAlmostEqual(moved[1] - moved[0], hi - lo, places=3)
        self._mouse(QEvent.Type.MouseMove, 100)  # no button: nothing moves
        self.assertEqual(self.hist._view, moved)
        self.assertTrue(self._wheel(300, -120, mods=Qt.KeyboardModifier.ShiftModifier))
        self.assertNotEqual(self.hist._view, moved)
        self._mouse(QEvent.Type.MouseButtonDblClick, 300)
        self.assertIsNone(self.hist._view)

    def test_buttons(self) -> None:
        out, inn, fit = self.dlg._hist_zoom.buttons
        self.assertEqual([b.isEnabled() for b in (out, inn, fit)], [False, True, False])
        inn.click()
        self.assertEqual([b.isEnabled() for b in (out, inn, fit)], [True, True, True])
        lo, hi = self.hist._view
        self.assertAlmostEqual((90001 - 20) / (hi - lo), 1.5, places=3)
        out.click()
        self.assertIsNone(self.hist._view)
        for _ in range(40):
            inn.click()
        self.assertEqual([b.isEnabled() for b in (out, inn, fit)], [True, False, True])
        fit.click()
        self.assertEqual([b.isEnabled() for b in (out, inn, fit)], [False, True, False])
        self.assertTrue(all(b.accessibleName() and b.toolTip() for b in (out, inn, fit)))

    def test_p5_to_p95_can_be_zoomed_out_to_all(self) -> None:
        self.scale.setCurrentIndex(2)
        out, _inn, fit = self.dlg._hist_zoom.buttons
        self.assertTrue(out.isEnabled())
        for _ in range(20):
            out.click()
        self.assertEqual(self.hist._view, (20, 90001))
        self.assertEqual(self.hist._model()["bars"][-1][5], 1)  # the largest value has a thin bar
        self.assertFalse(out.isEnabled())
        fit.click()
        self.assertTrue(any(b[4] == "overflow" for b in self.hist._model()["bars"]))

    def test_another_scale_or_other_samples_show_all_again(self) -> None:
        self._wheel(300, 120)
        self.scale.setCurrentIndex(3)
        self.assertIsNone(self.hist._view)
        self._wheel(300, 120)
        self.assertIsNotNone(self.hist._view)
        self.hist.set_values([1, 2, 3])
        self.assertIsNone(self.hist._view)

    def test_no_samples(self) -> None:
        self.hist.set_values([])
        self.assertEqual(self.hist.can_zoom(), (False, False, False))
        self._wheel(300, 120)
        self.assertIsNone(self.hist._view)

    def test_the_buttons_go_below_the_scale_in_a_narrow_panel(self) -> None:
        scale = QComboBox()
        scale.addItems(["Auto", "Log duration"])
        zoom = S._PlotZoomButtons(self.hist, "histogram")
        row = S._HistScaleRow(scale, zoom)
        self.addCleanup(row.deleteLater)
        row.show()
        narrow = zoom.sizeHint().width() + 10
        for width in (600, narrow, 600):
            row.resize(width, row.sizeHint().height())
            self._app.processEvents()
            below = zoom.mapTo(row, QPoint(0, 0)).y() > scale.mapTo(row, QPoint(0, 0)).y() + 10
            self.assertEqual(below, width == narrow, width)
            for button in zoom.buttons:
                self.assertGreater(button.width(), button.iconSize().width())
                self.assertLessEqual(button.mapTo(row, QPoint(button.width(), 0)).x(), width)


class TestSamplesOverTime(unittest.TestCase):
    """The same numbers are in web/tests/plotTimeAxis.test.js and in hist.rs."""

    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        self.points = [(1_000_000_000 + i * 1_000_000, 100 + i % 7, i) for i in range(101)]
        self.jumps: list = []
        self.dlg = S._MetricsPlotDialog(
            "Task - Execution Time", self.points, "ns", QColor("#4CAF50"), lambda *point: self.jumps.append(point),
            False, False, "FULL TRACE", "all")
        self.addCleanup(self.dlg.deleteLater)
        self.dlg.resize(900, 700)
        self.dlg.show()
        self._app.processEvents()
        self.plot = self.dlg._scatter
        self.dlg.grab()

    def _at(self, share: float) -> float:
        left, width = self.plot._plot_box()
        return left + share * width

    def _point(self, i: int) -> QPointF:
        ml, mt, _mb, _mr, pw, ph = self.plot._plot_margins()
        sx, sy, _, _ = self.plot._plot_coord_funcs(ml, mt, pw, ph)
        return QPointF(sx(self.points[i][0]), sy(self.points[i][1]))

    def _wheel(self, share: float, dy: int = 0, dx: int = 0,
               mods=Qt.KeyboardModifier.ControlModifier) -> bool:
        pos = QPointF(self._at(share), self.plot.height() / 3)
        event = QWheelEvent(pos, self.plot.mapToGlobal(pos), QPoint(), QPoint(dx, dy),
                            Qt.MouseButton.NoButton, mods, Qt.ScrollPhase.NoScrollPhase, False)
        self._app.sendEvent(self.plot, event)
        self.dlg.grab()
        return event.isAccepted()

    def _mouse(self, kind: QEvent.Type, pos: QPointF, held=Qt.MouseButton.LeftButton) -> None:
        self._app.sendEvent(self.plot, QMouseEvent(
            kind, pos, self.plot.mapToGlobal(pos), Qt.MouseButton.LeftButton, held,
            Qt.KeyboardModifier.NoModifier))
        self.dlg.grab()

    def _click(self, pos: QPointF) -> None:
        self._mouse(QEvent.Type.MouseButtonPress, pos)
        self._mouse(QEvent.Type.MouseButtonRelease, pos, Qt.MouseButton.NoButton)

    def _part(self) -> None:
        """A zoom to a fifth, around the time at a quarter."""
        self.plot._show_view(S._hist_zoom_view(self.plot._model(), self._at(0.25), 5.0))
        self.dlg.grab()

    def test_what_a_view_says(self) -> None:
        self.assertEqual(self.dlg._scatter_lbl.text(), "Samples over time")
        self.assertEqual(self.plot.can_zoom(), (True, False, False))
        self._part()
        self.assertEqual(self.plot._view, (1_020_000_000.0, 1_040_000_000.0))
        self.assertEqual(self.dlg._scatter_lbl.text(), "zoomed to 1.0200 s–1.0400 s · 21 of 101 samples")
        self.assertEqual([name for _, name in self.plot._x_ticks()],
                         ["1.020 s", "1.025 s", "1.030 s", "1.035 s", "1.040 s"])
        self.plot._show_view(S._hist_zoom_view(self.plot._model(), self._at(0.25), 0.2))
        self.assertIsNone(self.plot._view)

    def test_wheel_drag_and_double_click(self) -> None:
        plain = Qt.KeyboardModifier.NoModifier
        self.assertFalse(self._wheel(0.5, 120, mods=plain))
        for _ in range(8):
            self.assertTrue(self._wheel(0.5, 120))
        lo, hi = self.plot._view
        self.assertAlmostEqual(100e6 / (hi - lo), 1.15 ** 8, places=2)
        # A drag, from a point too, moves the view and is no click.
        start = self._point(50)
        self._mouse(QEvent.Type.MouseButtonPress, start)
        self._mouse(QEvent.Type.MouseMove, start - QPointF(self.plot._plot_box()[1] / 10, 0))
        self._mouse(QEvent.Type.MouseButtonRelease, start - QPointF(60, 0), Qt.MouseButton.NoButton)
        self.assertAlmostEqual(self.plot._view[0] - lo, (hi - lo) / 10, delta=(hi - lo) / 100)
        self.assertEqual(self.jumps, [])
        self.assertTrue(self._wheel(0.5, -120, mods=Qt.KeyboardModifier.ShiftModifier))
        self._mouse(QEvent.Type.MouseButtonDblClick, QPointF(self._at(0.5), 20))
        self.assertIsNone(self.plot._view)

    def test_a_point_can_be_clicked_in_a_view(self) -> None:
        self._part()
        self._click(self._point(30))
        self.assertEqual([p[2] for p in self.jumps], [30])
        self._mouse(QEvent.Type.MouseButtonDblClick, self._point(30))
        self.assertIsNotNone(self.plot._view, "a double click on a point is no Fit")
        # Those outside are neither shown nor found.
        for share in (0.0, 0.5, 1.0):
            self.assertIn(self.plot._nearest_point_index(self._at(share), 60), range(20, 41))

    def test_the_same_samples_keep_the_view(self) -> None:
        def update(points: list) -> None:
            self.dlg.update_data("x", points, scope_scoped=False, scope_badge="", scope_detail="")
        self._part()
        self.dlg._hist_scale.setCurrentIndex(1)
        self.dlg._histogram.zoom_by(2)
        views = self.plot._view, self.dlg._histogram._view
        update(list(self.points))
        self.assertEqual((self.plot._view, self.dlg._histogram._view), views)
        self.assertEqual(self.dlg._hist_scale.currentIndex(), 1)
        update(self.points[:50])
        self.assertEqual((self.plot._view, self.dlg._histogram._view), (None, None))
        self.assertEqual(self.dlg._hist_scale.currentIndex(), 0)
        self.assertEqual(self.dlg._scatter_lbl.text(), "Samples over time")

    def test_other_samples_drop_the_clicked_one(self) -> None:
        self._click(self._point(3))
        self.assertEqual(self.plot._highlight, 3)
        self.plot.set_points(list(self.points))
        self.assertEqual(self.plot._highlight, 3)
        self.plot.set_points([(x, y + 1, p) for x, y, p in self.points])
        self.assertEqual(self.plot._highlight, -1)

    def test_buttons_with_icons(self) -> None:
        out, inn, fit = buttons = self.dlg._scatter_zoom.buttons
        self.assertEqual([b.isEnabled() for b in buttons], [False, True, False])
        inn.click()
        self.assertAlmostEqual(100e6 / (self.plot._view[1] - self.plot._view[0]), 1.5, places=3)
        self.assertEqual([b.isEnabled() for b in buttons], [True, True, True])
        out.click()
        self.assertIsNone(self.plot._view)
        inn.click()
        fit.click()
        self.assertIsNone(self.plot._view)
        self.assertIsNone(self.dlg._histogram._view)
        for button in buttons:
            self.assertEqual(button.text(), "")
            self.assertFalse(button.icon().isNull())
            self.assertEqual(button.size(), button.iconSize() + QSize(10, 10))
            self.assertTrue(button.accessibleName() and button.toolTip())
        light = fit.icon().pixmap(16).toImage()
        self.dlg.set_dark(True)
        self.assertNotEqual(fit.icon().pixmap(16).toImage(), light)

    def test_one_sample_and_none(self) -> None:
        for points in ([(5, 7, 0)], []):
            self.plot.set_points(points)
            self.assertEqual(self.plot.can_zoom(), (False, False, False))
            self._wheel(0.5, 120)
            self.assertIsNone(self.plot._view)

    def test_the_names_of_a_short_range_differ(self) -> None:
        for times, names in (
                ([1_613_033, 1_622_905], ["1.613 s", "1.618 s", "1.623 s"]),
                ([1_000_000, 3_000_000], ["1.0 s", "2.0 s", "3.0 s"]),
                ([1_613_033], ["1.6 s"] * 3)):
            plot = S._ScatterWidget([(t, 5, None) for t in times], "us", QColor("#4CAF50"), None)
            self.addCleanup(plot.deleteLater)
            self.assertEqual([name for _, name in plot._x_ticks()], names)


if __name__ == "__main__":
    if "--write" in sys.argv:
        GOLDEN.write_text(json.dumps(_golden(), separators=(",", ":")).replace('{"name"', '\n{"name"') + "\n", "utf-8")
    else:
        unittest.main()
