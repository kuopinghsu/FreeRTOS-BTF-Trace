"""What the Migration & Corridor Inspector draws itself, and texts it must not cut."""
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

from PySide6.QtCore import QRect  # noqa: E402
from PySide6.QtGui import QColor, QFont, QPalette, QTextDocument  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg import config, stats  # noqa: E402
from btf_viewer_pkg.mainwindow import _app_stylesheet  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.ui_theme import UI_THEME  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"


def _colors(widget, rect: QRect) -> set:
    img = widget.grab(rect).toImage()
    return {img.pixelColor(x, y).name() for x in range(img.width()) for y in range(img.height())}


class InspectorLookTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        cls.trace = _parse_btf(str(TRACE))

    def _open(self) -> stats._CorridorInspectorDialog:
        dlg = stats._CorridorInspectorDialog(self.trace)
        self.addCleanup(dlg.deleteLater)
        self.addCleanup(dlg.close)
        dlg.show()
        self.app.processEvents()
        return dlg

    def _use_theme(self, dark: bool, px: int = 13) -> None:
        self.addCleanup(self.app.setStyleSheet, self.app.styleSheet())
        self.addCleanup(config._set_ui_px_font_size, config._ui_font_px())
        config._set_ui_px_font_size(px)
        self.addCleanup(self.app.setPalette, QPalette(self.app.palette()))
        t = UI_THEME["dark" if dark else "light"]
        self.app.setPalette(QPalette(QColor(t["control"]), QColor(t["workspace"])))
        self.app.setStyleSheet(_app_stylesheet(dark, px))

    def test_arrows_are_seen_in_both_themes(self) -> None:
        for dark in (True, False):
            self._use_theme(dark)
            dlg = self._open()
            dim = str(UI_THEME["dark" if dark else "light"]["fg_dim"]).lower()
            # An arrow to open a path, left of its name.
            tree = dlg._tree
            row = tree.visualItemRect(tree.topLevelItem(0))
            branch = QRect(0, row.y(), tree.indentation(), row.height())
            self.assertIn(dim, _colors(tree.viewport(), branch), dark)
            # And one in each drop-down, right of its line.
            for combo in (dlg._scope_combo, dlg._top_combo, dlg._dir_combo):
                at = QRect(combo.width() - 24, 4, 20, combo.height() - 8)
                self.assertIn(dim, _colors(combo, at), dark)

    def test_large_fonts_do_not_cut_texts(self) -> None:
        font = QFont(self.app.font())
        self.addCleanup(self.app.setFont, font)
        self.app.setFont(config._application_ui_font(20))
        self._use_theme(True, 20)
        dlg = self._open()
        dlg._select_corridor(dlg._display_corridors[0], 3)
        dlg._set_right_pane("info")
        for _ in range(3):
            self.app.processEvents()
        for combo in (dlg._scope_combo, dlg._top_combo, dlg._dir_combo):
            self.assertGreaterEqual(combo.width(), combo.minimumSizeHint().width())
        self.assertIs(dlg._right_stack.currentWidget(), dlg._info_scroll)
        self.assertGreater(dlg._info_scroll.verticalScrollBar().maximum(), 0)
        for label in (dlg._card_title, dlg._card, dlg._card_assessment, dlg._card_quality):
            self.assertGreaterEqual(label.height(), label.heightForWidth(label.width()), label.text())


    def test_hidden_directions_cannot_be_clicked(self) -> None:
        w = stats._ChordDiagramWidget(compact=True)
        self.addCleanup(w.deleteLater)
        w.resize(400, 400)
        cores = [f"Core_{i}" for i in range(4)]
        w.set_data(cores, [[0 if i == j else 5 for j in range(4)] for i in range(4)])
        points = [(x, y) for x in range(20, 390, 10) for y in range(70, 390, 10)]
        for view in ("circle", "matrix"):
            w.set_view_mode(view)
            w.set_direction_mode("all")
            w.set_focus_cores([0])
            hits = {w._hit_corridor(*p) for p in points} - {None}
            self.assertGreater(len({i for i, _j in hits}), 1, view)
            w.set_direction_mode("egress")
            hits = {w._hit_corridor(*p) for p in points} - {None}
            self.assertEqual({i for i, _j in hits}, {0}, view)
            w.set_direction_mode("ingress")
            hits = {w._hit_corridor(*p) for p in points} - {None}
            self.assertEqual({j for _i, j in hits}, {0}, view)

    def test_matrix_of_128_cores_fits_the_pane(self) -> None:
        n = 128
        grid = [[0] * n for _ in range(n)]
        grid[0][n - 1] = grid[n - 1][0] = 7
        w = stats._ChordDiagramWidget(compact=True)
        self.addCleanup(w.deleteLater)
        w.resize(305, 418)
        w.set_data([f"Core_{i}" for i in range(n)], grid)
        cell = w._matrix_cell(w.width(), w.height())
        pad_l, pad_t = w._matrix_pads()
        self.assertLessEqual(pad_l + n * cell, w.width())
        self.assertLessEqual(pad_t + n * cell, w.height())
        self.assertEqual(
            w._hit_corridor(pad_l + (n - 0.5) * cell, pad_t + 0.5 * cell), (0, n - 1))
        self.assertIsNone(w._hit_corridor(pad_l - 0.5 * cell, pad_t + (n - 0.5) * cell))
        # One pixel beside the tiny cell is near enough, the middle is not.
        self.assertEqual(
            w._hit_corridor(pad_l + 0.5 * cell + 1, pad_t + (n - 0.5) * cell), (n - 1, 0))
        self.assertIsNone(w._hit_corridor(pad_l + 40 * cell, pad_t + 60 * cell))

    def test_heatmap_tip_names_the_top_task_of_the_cell(self) -> None:
        dlg = self._open()
        often = {"mk": "a", "label": "Often[1]", "count": 9, "bins": [9, 0, 2]}
        seldom = {"mk": "b", "label": "Seldom[2]", "count": 4, "bins": [0, 3, 1]}
        path = {"label": "c0→c1", "bins": [9, 3, 3], "bounce_bins": [0, 0, 0],
                "tasks": [often, seldom]}
        canvas = dlg._grid._canvas
        self.assertIn("top task: Often[1]", canvas._bin_tip(path, 0))
        self.assertIn("top task: Seldom[2]", canvas._bin_tip(path, 1))
        self.assertIn("top task: Often[1]", canvas._bin_tip(path, 2))

    def test_ai_is_told_the_selected_bin(self) -> None:
        dlg = self._open()
        asked = []
        dlg._on_query_ai = lambda _enabled, extra: asked.append(extra)
        dlg._query_with_ai("burst")
        self.assertIn("Selected time bin: none", asked[-1])
        path = next(c for c in dlg._display_corridors if any(c["bins"]))
        bi = next(i for i, v in enumerate(path["bins"]) if v)
        dlg._on_grid_clicked(path, bi)
        dlg._query_with_ai("burst")
        lo, hi = stats._heatmap_bin_range(
            dlg._model["t_min"], dlg._model["bin_w"], dlg._model["time_bins"],
            dlg._model["t_max"], bi)[:2]
        self.assertIn(f"Selected time bin: jump:{lo}–jump:{hi} · ", asked[-1])
        self.assertIn(f"{path['bins'][bi]} migration", asked[-1])
        dlg._on_chord_core({"clear": True})
        dlg._query_with_ai("burst")
        self.assertIn("Selected time bin: none", asked[-1])

    def test_names_are_no_markup(self) -> None:
        dlg = self._open()
        name = "Queue<int>[5]"
        for c in dlg._model["all_corridors"]:
            for t in c["tasks"]:
                t["label"] = name
            c["primary_task"]["label"] = name
            c["ping_pong_pct"], c["ping_pong"] = 200, 1
        dlg._refresh_overview()
        dlg._select_corridor(dlg._display_corridors[0], 0)

        def plain(text: str) -> str:
            doc = QTextDocument()
            doc.setHtml(text)
            return doc.toPlainText()

        for text in (dlg._ov_task.text(), dlg._ov_concern.toolTip(), dlg._card_assessment.text()):
            self.assertIn(name, plain(text))
        self.assertIn(name, dlg._card.text())


if __name__ == "__main__":
    unittest.main()
