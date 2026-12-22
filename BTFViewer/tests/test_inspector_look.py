"""What the Migration & Corridor Inspector draws itself, and texts it must not cut."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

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
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402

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

    def _use_theme(self, dark: bool) -> None:
        before = QPalette(self.app.palette())
        self.addCleanup(self.app.setPalette, before)
        pal = QPalette(before)
        ink, paper = ("#D4D4D4", "#1E1E1E") if dark else ("#1E1E1E", "#F5F5F5")
        for role in (QPalette.ColorRole.WindowText, QPalette.ColorRole.Text):
            pal.setColor(role, QColor(ink))
        for role in (QPalette.ColorRole.Window, QPalette.ColorRole.Base):
            pal.setColor(role, QColor(paper))
        self.app.setPalette(pal)

    def test_arrows_are_seen_in_both_themes(self) -> None:
        for dark in (True, False):
            self._use_theme(dark)
            dlg = self._open()
            color = stats._ci_chrome_colors(dlg)
            # An arrow to open a path, left of its name.
            tree = dlg._tree
            row = tree.visualItemRect(tree.topLevelItem(0))
            branch = QRect(0, row.y(), tree.indentation(), row.height())
            self.assertIn(color["dim"], _colors(tree.viewport(), branch), dark)
            # And one in each drop-down, right of its line.
            for combo in (dlg._scope_combo, dlg._top_combo, dlg._dir_combo):
                at = QRect(combo.width() - 15, 4, 12, combo.height() - 8)
                self.assertIn(color["text"].lower(), _colors(combo, at), dark)

    def test_large_fonts_do_not_cut_texts(self) -> None:
        font = QFont(self.app.font())
        self.addCleanup(self.app.setFont, font)
        big = QFont(font)
        big.setPixelSize(20)
        self.app.setFont(big)
        with patch.object(config, "_UI_PX_FONT_PT", 14):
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
