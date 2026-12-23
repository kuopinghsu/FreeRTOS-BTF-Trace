"""Settings → UI font size scales desktop stylesheet text (web type-scale parity)."""
from __future__ import annotations

import ast
import os
import re
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QLabel  # noqa: E402

from btf_viewer_pkg import config as _config  # noqa: E402
from btf_viewer_pkg.config import (  # noqa: E402
    UI_FONT_SIZE,
    UI_TEXT_MIN_PX,
    _set_ui_px_font_size,
    _ui_px,
)
from btf_viewer_pkg.mainwindow import (  # noqa: E402
    _CursorListWidget,
    _MarkRowWidget,
    _UI_PX_FIXED_PROP,
    _rescale_stale_px_stylesheets,
    _snapshot_px_stylesheets,
)
from btf_viewer_pkg.stats import _StatsSummaryCard  # noqa: E402

PKG = BTF_ROOT / "btf_viewer_pkg"
# Qt widget modules. Exported HTML reports keep fixed sizes on purpose.
QT_MODULES = ("ai_assistant.py", "stats.py", "mainwindow.py", "demo_inapp.py")
EXPORT_FUNCS = {"write_statistics_html_report"}
PX = re.compile(r"font-size\s*:\s*\d+(?:\.\d+)?px")


class UiPxHelperTests(unittest.TestCase):
    def tearDown(self) -> None:
        _set_ui_px_font_size(UI_FONT_SIZE)

    def test_default_size_keeps_reference_px(self) -> None:
        _set_ui_px_font_size(UI_FONT_SIZE)
        self.assertEqual(_ui_px(11), "11px")
        self.assertEqual(_ui_px(13), "13px")

    def test_scales_with_ui_font_and_keeps_floor(self) -> None:
        _set_ui_px_font_size(UI_FONT_SIZE * 1.5)
        self.assertEqual(_ui_px(12), "18px")
        _set_ui_px_font_size(6)
        self.assertEqual(_ui_px(11), f"{UI_TEXT_MIN_PX}px")
        self.assertEqual(_ui_px(9), f"{UI_TEXT_MIN_PX}px")

    def test_settings_view_model_publishes_size(self) -> None:
        from btf_viewer_pkg.mvvm.app_settings import AppSettingsViewModel
        vm = AppSettingsViewModel()
        vm.ui_font_size = 12
        self.assertEqual(_config._ui_font_px(), 12)


class NoFixedPxInQtModulesTests(unittest.TestCase):
    def test_qt_stylesheets_use_ui_px(self) -> None:
        offenders = []
        for name in QT_MODULES:
            src = (PKG / name).read_text(encoding="utf-8")
            skip = []
            for node in ast.walk(ast.parse(src)):
                if isinstance(node, ast.FunctionDef) and node.name in EXPORT_FUNCS:
                    skip.append((node.lineno, node.end_lineno))
            for i, line in enumerate(src.splitlines(), 1):
                if PX.search(line) and not any(a <= i <= b for a, b in skip):
                    offenders.append(f"{name}:{i}: {line.strip()[:80]}")
        self.assertEqual(offenders, [])


class StaleStylesheetRescaleTests(unittest.TestCase):
    _app: QApplication | None = None

    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def _label(self, ss: str) -> QLabel:
        lbl = QLabel("x")
        lbl.setStyleSheet(ss)
        self.addCleanup(lbl.deleteLater)
        return lbl

    def test_stale_restyled_and_fixed_widgets(self) -> None:
        stale = self._label("color:#888; font-size:11px;")
        restyled = self._label("font-size:11px;")
        fixed = self._label("font-size:20px;")
        fixed.setProperty(_UI_PX_FIXED_PROP, True)
        before = _snapshot_px_stylesheets()
        restyled.setStyleSheet("font-size:16px;")  # its own hook ran
        _rescale_stale_px_stylesheets(before, 8, 12)
        self.assertEqual(stale.styleSheet(), "color:#888; font-size:16px;")
        self.assertEqual(restyled.styleSheet(), "font-size:16px;")
        self.assertEqual(fixed.styleSheet(), "font-size:20px;")

    def test_round_trip_restores_original_sizes(self) -> None:
        lbl = self._label("font-size:11px; padding:2px;")
        tiny = self._label("font-size:9px;")
        for old, new in ((8, 13), (13, 7), (7, 8)):
            _rescale_stale_px_stylesheets(_snapshot_px_stylesheets(), old, new)
        # Scaled from the stored original each time, so no rounding drift.
        self.assertEqual(lbl.styleSheet(), "font-size:11px; padding:2px;")
        # Text is never rescaled below the readability floor.
        self.assertEqual(tiny.styleSheet(), f"font-size:{UI_TEXT_MIN_PX}px;")



class LayoutAtEverySizeTests(unittest.TestCase):
    """Texts are shown whole at the smallest and at the largest text size."""

    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def test_statistics_numbers_are_not_cut(self) -> None:
        items = [("Span", "762.415 ms", ""), ("Tasks", "95", ""), ("Segments", "8,911", ""),
                 ("STI events", "9,682", ""), ("Switches", "8,907", ""), ("Core gap", "16.0 / 22.0 µs", "")]
        for px in (9, 13, 20, 28):
            card = _StatsSummaryCard(items, px)
            self.addCleanup(card.deleteLater)
            card.resize(371, 300)
            card.show()
            self.addCleanup(card.hide)
            self._app.processEvents()
            for _label, number in card._cells:
                self.assertGreaterEqual(number.width(), number.sizeHint().width(), f"{number.text()} at {px}")

    def test_statistics_numbers_go_below_their_names_when_there_is_no_room(self) -> None:
        items = [("STI events", "9,682", ""), ("Core gap", "16.0 / 22.0 µs", "")]
        card = _StatsSummaryCard(items, 28)
        self.addCleanup(card.deleteLater)
        card.show()
        self.addCleanup(card.hide)
        # Room for the widest text, whatever the font, but not for a name beside it.
        tight = 40 + max(w.sizeHint().width() for cell in card._cells for w in cell)
        for width, below in ((tight, True), (3 * tight, False), (tight, True)):
            card.resize(width, 300)
            for _ in range(3):
                self._app.processEvents()
            for name, number in card._cells:
                self.assertGreaterEqual(number.width(), number.sizeHint().width(), f"{number.text()} at {width}")
                self.assertEqual(number.y() >= name.y() + name.height(), below, f"{number.text()} at {width}")

    def test_marks_panel_hint_wraps(self) -> None:
        cursors = _CursorListWidget()
        self.addCleanup(cursors.deleteLater)
        self.assertTrue(cursors._empty.wordWrap())

    def test_long_mark_name_shows_its_beginning(self) -> None:
        row = _MarkRowWidget("bookmark", 1, 1000, "A rather long name of a mark " * 3, "1.000 s", "")
        self.addCleanup(row.deleteLater)
        self.assertEqual(row._edit.cursorPosition(), 0)


if __name__ == "__main__":
    unittest.main()
