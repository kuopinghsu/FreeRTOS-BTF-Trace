"""A new text size in Settings shows quickly: nothing is done twice for it, and
what does not depend on it is left alone."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QLabel  # noqa: E402

from btf_viewer_pkg import mainwindow as mw  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.scene import TimelineScene  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings, _StatsPanel  # noqa: E402

EXAMPLE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


class TextSizeChangeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])
        if not EXAMPLE.is_file():
            raise unittest.SkipTest(f"missing {EXAMPLE}")
        cls._rc_path = Path(_RcSettings.RC_PATH)
        cls._rc_backup = cls._rc_path.read_bytes() if cls._rc_path.is_file() else None
        cls.win = mw.MainWindow()
        cls.win.resize(1300, 800)
        cls.win.show()
        trace = _parse_btf(str(EXAMPLE))
        for _ in range(2):
            cls.win._add_trace_tab(str(EXAMPLE), trace).view.load_trace(trace)
        cls.win._tab_widget.setCurrentIndex(0)
        cls._pump(cls)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.win.close()
        cls.win.deleteLater()
        if cls._rc_backup is not None:
            cls._rc_path.write_bytes(cls._rc_backup)
        elif cls._rc_path.is_file():
            cls._rc_path.unlink()

    def _pump(self) -> None:
        for _ in range(12):
            self._app.processEvents()
            mw.time.sleep(0.01)

    def _change(self, **vals) -> dict:
        """Preview other values, as the open Settings do; what that ran."""
        win = self.win
        now = {
            "is_dark": win._is_dark, "font_size": win._font_size_val,
            "ui_font_size": win._ui_font_size_val, "max_cursors": win._max_cursors_val,
            "show_sti": win._show_sti, "show_grid": win._show_grid,
            "show_legend": win._show_legend, "show_stats": win._show_stats,
            "show_marks": win._show_marks, "show_hover_highlight": win._hover_highlight_val,
            "colorblind_safe": win._colorblind_val, "label_width": win._label_width_val,
            "row_height": win._row_height_val, "row_gap": win._row_gap_val,
            "sti_row_h": win._sti_row_h_val, "sti_waveform_h": win._sti_waveform_h_val,
            "sti_line_style": win._sti_line_style_val,
            "timescale_per_px_default": win._timescale_per_px_default_val,
        }
        ran = dict.fromkeys(("restyled", "timelines", "statistics", "findings"), 0)

        def counted(name, method):
            def run(*args, **kw):
                ran[name] += 1
                return method(*args, **kw)
            return run

        def rebuild(scene):
            ran["timelines"] += scene._rebuild_suspend == 0
            return whole(scene)

        whole = TimelineScene.rebuild
        with mock.patch.object(mw, "_app_stylesheet",
                               counted("restyled", mw._app_stylesheet)), \
                mock.patch.object(TimelineScene, "rebuild", rebuild), \
                mock.patch.object(_StatsPanel, "rebuild",
                                  counted("statistics", _StatsPanel.rebuild)), \
                mock.patch.object(_StatsPanel, "_analysis_findings",
                                  counted("findings", _StatsPanel._analysis_findings)):
            win._apply_settings_preview({**now, **vals})
            self._pump()
        return ran

    def test_interface_text(self) -> None:
        self.win._stats_panel.build_analysis_findings()
        ran = self._change(ui_font_size=16)
        self.assertEqual((ran["restyled"], ran["statistics"], ran["findings"]), (1, 1, 0))
        self.assertLessEqual(ran["timelines"], 2)          # one for each tab
        self.assertIn("font-size:16px", self._app.styleSheet())
        self._change(ui_font_size=13)

    def test_timeline_text_in_every_tab(self) -> None:
        ran = self._change(font_size=16)
        self.assertEqual((ran["restyled"], ran["statistics"]), (0, 0))
        self.assertLessEqual(ran["timelines"], 4)          # two for each tab
        self.assertEqual([t.view._scene._font_size for t in self.win._tabs], [16, 16])
        self._change(font_size=12)

    def test_statistics_keep_their_content_and_place(self) -> None:
        panel = self.win._stats_panel
        self.win._panel_tabs.setCurrentIndex(mw._PANEL_TAB_STATS)
        self._pump()
        texts = lambda: sorted(
            lab.text() for lab in panel._inner.findChildren(QLabel)
            if lab.text() and not lab.isHidden()
            # A heading drops its category when there is no room for it.
            and lab.objectName() != "stats_section_category")
        before = texts()
        bar = panel._scroll.verticalScrollBar()
        bar.setValue(bar.maximum() // 2)
        at = bar.value()
        self.assertGreater(at, 0)
        self._change(ui_font_size=14)
        for _ in range(4):
            self._pump()
        self.assertEqual(texts(), before)
        self.assertGreater(bar.value(), 0)
        self._change(ui_font_size=13)
        for _ in range(4):
            self._pump()
        self.assertAlmostEqual(bar.value(), at, delta=40)


class FindingsAreRememberedTests(unittest.TestCase):
    def test_until_the_scope_or_the_limits_change(self) -> None:
        QApplication.instance() or QApplication([])
        panel = _StatsPanel()
        panel.rebuild(_parse_btf(str(EXAMPLE)))
        with mock.patch.object(panel, "_analysis_findings",
                               side_effect=lambda *_: ([{"id": "x", "rows": [1]}], "")) as made:
            first, _ = panel.build_analysis_findings()
            first[0]["rows"].append(2)          # the caller's own copy
            self.assertEqual(panel.build_analysis_findings()[0], [{"id": "x", "rows": [1]}])
            self.assertEqual(made.call_count, 1)
            panel._scope_to_cursors = True
            panel._cursor_times = [panel._trace.time_min, panel._trace.time_max]
            panel.build_analysis_findings()
            self.assertEqual(made.call_count, 2)
            panel.set_analysis_settings(50.0, {})
            made.reset_mock()
            panel.build_analysis_findings()
            self.assertLessEqual(made.call_count, 1)
            self.assertEqual(panel._findings_for[1][1], 50.0)
        panel.deleteLater()


class HintHeightTests(unittest.TestCase):
    def test_a_hint_gets_lower_again_with_its_text(self) -> None:
        from btf_viewer_pkg.mainwindow import _MarksWrappedHint

        app = QApplication.instance() or QApplication([])
        hint = _MarksWrappedHint("Place 2 or more cursors to measure a range")
        self.addCleanup(hint.deleteLater)
        heights = []
        for px in (13, 26, 13):
            hint.setStyleSheet(f"font-size:{px}px")
            hint.resize(200, 20)
            hint.show()
            app.processEvents()
            heights.append(hint.minimumHeight())
        self.assertGreater(heights[1], heights[0])
        self.assertEqual(heights[2], heights[0])


if __name__ == "__main__":
    unittest.main()
