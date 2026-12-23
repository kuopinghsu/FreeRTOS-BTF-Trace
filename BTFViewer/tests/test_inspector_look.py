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
from PySide6.QtGui import QColor, QFont, QPalette  # noqa: E402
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


if __name__ == "__main__":
    unittest.main()
