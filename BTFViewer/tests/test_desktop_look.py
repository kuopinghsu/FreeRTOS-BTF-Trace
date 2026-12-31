"""What the desktop and its fonts change: title bars, tabs, room for typed numbers."""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import Qt  # noqa: E402
from PySide6.QtGui import QShowEvent  # noqa: E402
from PySide6.QtWidgets import QApplication, QHBoxLayout, QLabel, QWidget, QWidgetItem  # noqa: E402

from btf_viewer_pkg import config  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings, _SectionHeadRow, _SizeBox, _StatsPinButton  # noqa: E402

from tests import destroy_main_window  # noqa: E402

EXAMPLE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


class _Hints:
    """Style hints of a light desktop that note what they are asked for."""

    def __init__(self) -> None:
        self.asked: list = []

    def setColorScheme(self, scheme) -> None:  # noqa: N802
        self.asked.append(scheme)

    def colorScheme(self):  # noqa: N802
        forced = self.asked and self.asked[-1] != Qt.ColorScheme.Unknown
        return self.asked[-1] if forced else Qt.ColorScheme.Light


class DesktopLookTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        rc = patch.object(_RcSettings, "RC_PATH",
                          os.path.join(tempfile.mkdtemp(prefix="btf_look_"), "btf_viewer.rc"))
        rc.start()
        cls.addClassCleanup(rc.stop)
        cls.win = MainWindow()
        cls.addClassCleanup(destroy_main_window, cls.win)
        cls.win.resize(1200, 800)
        cls.win.show()
        cls.app.processEvents()

    def test_file_tab_looks_the_same_after_a_restyle(self) -> None:
        win = self.win
        win._add_trace_tab(str(EXAMPLE), _parse_btf(str(EXAMPLE)))
        self.app.processEvents()
        bar = win._tab_widget.tabBar()
        at_start = bar.tabRect(0)
        win._apply_theme(win._is_dark)
        self.app.processEvents()
        self.assertEqual(bar.tabRect(0), at_start)

    def _text_size(self, px: int) -> None:
        self.win._vm.settings.set_ui_font_size_only(px)
        self.win._apply_theme(self.win._is_dark)
        self.app.processEvents()

    def test_scale_in_the_status_bar_is_never_cut(self) -> None:
        label = self.win._zoom_scale_label
        self.addCleanup(self._text_size, self.win._ui_font_size_val)
        self.addCleanup(label.setText, label.text())
        for px in (13, 20, 28):
            self._text_size(px)
            for text in ("—", "1.1 ms/px", "12.345 ms/px"):
                label.setText(text)
                # What the status bar leaves it at the least.
                least = QWidgetItem(label).minimumSize().width()
                self.assertGreaterEqual(least, 80)
                self.assertGreaterEqual(least, label.fontMetrics().horizontalAdvance(text), (px, text))

    def test_section_badge_returns_when_the_title_gets_shorter(self) -> None:
        """It was fitted only when the row changed its width, not its font."""
        row = _SectionHeadRow()
        self.addCleanup(row.deleteLater)
        lay = QHBoxLayout(row)
        row.title, row.badge = QLabel("Core Utilization " * 4), QLabel("OVERVIEW")
        row.title.setMinimumWidth(10)
        lay.addWidget(row.title)
        lay.addWidget(row.badge)
        row.resize(260, 40)
        row.show()
        self.app.processEvents()
        self.assertFalse(row.badge.isVisible())
        row.title.setText("Core")
        self.app.processEvents()
        self.assertTrue(row.badge.isVisible())

    def test_undo_works_in_a_trace_just_opened(self) -> None:
        """It was greyed out until the tab was changed."""
        win, trace = self.win, _parse_btf(str(EXAMPLE))
        for _ in range(2):
            win._add_trace_tab(str(EXAMPLE), trace)
            self.assertFalse(win._act_undo.isEnabled())
            win._add_bookmark_at_ns(trace.time_min + 1000)
            self.assertTrue(win._act_undo.isEnabled())
            win._act_undo.trigger()
            self.assertEqual(win._bookmarks, [])
            self.assertTrue(win._act_redo.isEnabled())

    def test_start_hint_waits_for_the_loading_text(self) -> None:
        win, bar = self.win, self.win.statusBar()
        self.addCleanup(bar.clearMessage)
        bar.showMessage("Something of before")
        win._begin_inline_load("trace.btf")
        self.addCleanup(win._end_inline_load)
        self.assertEqual(bar.currentMessage(), "")
        win._show_interaction_status_hint()
        self.assertEqual(bar.currentMessage(), "")
        win._end_inline_load()
        bar.showMessage("Warning: read this")
        win._show_interaction_status_hint()
        self.assertEqual(bar.currentMessage(), "Warning: read this")
        bar.clearMessage()
        win._show_interaction_status_hint()
        self.assertIn("zoom", bar.currentMessage())

    def test_statistics_sections_are_styled_once(self) -> None:
        win = self.win
        win._add_trace_tab(str(EXAMPLE), _parse_btf(str(EXAMPLE)))
        self.app.processEvents()
        def info_widths() -> set:
            return {i.width() for i in win._stats_panel.findChildren(QLabel, "stats_section_help_icon")
                    if i.isVisible()}
        win._stats_panel.rebuild(win._trace)
        self.app.processEvents()
        self.assertEqual(info_widths(), {20})
        win._apply_theme(win._is_dark)
        self.app.processEvents()
        self.assertEqual(info_widths(), {20})
        with patch.object(_StatsPinButton, "set_pinned", autospec=True) as styled:
            win._stats_panel.rebuild(win._trace)
            win._stats_panel._flush_pending_sections()
        sections = len(win._stats_panel._section_pin_btns)
        self.assertGreater(sections, 30)
        self.assertLessEqual(styled.call_count, 4 * sections)

    def test_the_window_hears_the_keys_again_after_a_restyle(self) -> None:
        """Its filter for all events of the app is off meanwhile, also when an error ends it."""
        win = self.win
        with win._app_filter_off(), win._app_filter_off():
            self.assertFalse(win._app_filter_on)
        with self.assertRaises(ValueError), win._app_filter_off():
            raise ValueError
        win._apply_theme(win._is_dark)
        self.assertTrue(win._app_filter_on)
        # What it does for each tip that shows.
        tip = QWidget(None, Qt.WindowType.ToolTip)
        self.addCleanup(tip.deleteLater)
        self.app.sendEvent(tip, QShowEvent())
        self.assertTrue(tip.testAttribute(Qt.WidgetAttribute.WA_TranslucentBackground))

    def test_an_icon_can_be_painted_on(self) -> None:
        """It is drawn once and kept; who gets it may change it all the same."""
        icon = config._svg_pixmap("M2 2h4v4h-4z", "#ff0000", 16)
        before = icon.toImage()
        icon.fill(Qt.GlobalColor.blue)
        self.assertEqual(config._svg_pixmap("M2 2h4v4h-4z", "#ff0000", 16).toImage(), before)

    def test_size_boxes_have_room_for_two_digits(self) -> None:
        for px in (config.UI_FONT_PX_MIN, config.UI_FONT_SIZE, config.UI_FONT_PX_MAX):
            with self.subTest(px=px):
                self.app.setStyleSheet(self.win_style(px))
                box = _SizeBox()
                self.addCleanup(box.deleteLater)
                box.setFixedWidth(round(76 * max(1.0, px / config.UI_FONT_SIZE)))
                box.set_px(28)
                box.show()
                self.app.processEvents()
                edit = box.lineEdit()
                # A wide font, as some languages have, needs half as much again.
                self.assertGreater(edit.width(), 1.5 * edit.fontMetrics().horizontalAdvance("28"))

    def win_style(self, px: int) -> str:
        from btf_viewer_pkg.mainwindow import _app_stylesheet
        self.addCleanup(self.app.setStyleSheet, self.app.styleSheet())
        return _app_stylesheet(True, px)

    def test_fonts_are_found_without_a_screen(self) -> None:
        from PySide6.QtGui import QFontDatabase
        from btf_viewer_pkg import platform

        self.assertTrue(QFontDatabase.families())
        for system, screen, told in (("win32", "offscreen", True), ("win32", "windows", False),
                                     ("linux", "offscreen", False)):
            with self.subTest(system=system, screen=screen), \
                    patch.object(platform.sys, "platform", system), \
                    patch.dict(os.environ, QT_QPA_PLATFORM=screen):
                os.environ.pop("QT_QPA_FONTDIR", None)
                platform._find_windows_fonts()
                self.assertEqual("QT_QPA_FONTDIR" in os.environ, told)

    def test_title_bars_go_with_the_app_or_the_desktop(self) -> None:
        scheme, hints = Qt.ColorScheme, _Hints()
        with patch.object(config, "QApplication") as app, patch.dict(config._COLOR_SCHEME, dark=None):
            app.instance.return_value.styleHints.return_value = hints
            config._set_color_scheme(True)
            config._set_color_scheme(True)
            self.assertEqual(hints.asked, [scheme.Dark])
            config._set_color_scheme(False)
            self.assertEqual(hints.asked[1:], [scheme.Light])
            config._set_color_scheme(True)
            self.assertIs(config._system_is_dark(), False)     # not what was asked for
            self.assertEqual(hints.asked[-1], scheme.Unknown)

    def test_theme_change_reaches_the_title_bars(self) -> None:
        win = self.win
        self.addCleanup(win._apply_theme, win._is_dark)
        self.addCleanup(setattr, win, "_follow_system", win._follow_system)
        with patch("btf_viewer_pkg.mainwindow._set_color_scheme") as asked:
            for follow, dark, want in ((False, True, True), (False, False, False), (True, False, None)):
                win._follow_system = follow
                win._apply_theme(dark)
                asked.assert_called_with(want)


if __name__ == "__main__":
    unittest.main()
