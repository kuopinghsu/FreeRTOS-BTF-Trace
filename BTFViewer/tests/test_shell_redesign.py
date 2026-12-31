"""Desktop port of the web main-window shell redesign:

* left activity rail (investigation entry points)
* unified context strip (trace-quality / evidence / cursor-scope share one zone)
* collapse-to-rail for the right panel

Mirrors web/src/App.vue `.activity-rail`, `.context-strip`, and the
`rightPanelCollapsed` behaviour.
"""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QElapsedTimer, QSize  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.config import _PANEL_TAB_FIND  # noqa: E402
from btf_viewer_pkg.mainwindow import _IconRail  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _LoadProgressBridge, _RcSettings  # noqa: E402

from tests import destroy_main_window  # noqa: E402


def _wait_ms(app: QApplication, ms: int) -> None:
    timer = QElapsedTimer()
    timer.start()
    while timer.elapsed() < ms:
        app.processEvents()


class ShellRedesignTest(unittest.TestCase):
    _app: QApplication | None = None

    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])
        cls._app.setQuitOnLastWindowClosed(False)

    def setUp(self) -> None:
        self._tmpdir = tempfile.mkdtemp(prefix="btf_shell_")
        self._orig_rc = _RcSettings.RC_PATH
        _RcSettings.RC_PATH = os.path.join(self._tmpdir, "btf_viewer.rc")
        with open(_RcSettings.RC_PATH, "w", encoding="utf-8") as fh:
            fh.write(
                "[view]\nshow_stats=true\nshow_legend=true\nshow_marks=true\n"
                "show_find=true\nshow_ai=true\n"
                "[window]\ndock_layout_version=12\nmaximized=false\n"
                "width=1280\nheight=800\n"
            )

    def tearDown(self) -> None:
        _RcSettings.RC_PATH = self._orig_rc

    def _make_win(self) -> MainWindow:
        win = MainWindow()
        self.addCleanup(destroy_main_window, win)
        win.resize(1280, 800)
        win.show()
        _wait_ms(self._app, 200)
        return win

    def test_a_closed_window_leaves_no_widget_behind(self) -> None:
        before = set(self._app.topLevelWidgets())
        win = MainWindow()
        win.show()
        _wait_ms(self._app, 100)
        destroy_main_window(win)
        left = [w for w in self._app.topLevelWidgets() if w not in before]
        self.assertEqual([w.objectName() or type(w).__name__ for w in left], [])

    # ---- Left activity rail -------------------------------------------------

    def test_activity_rail_entry_points_dispatch(self) -> None:
        win = self._make_win()
        rail = win._activity_rail
        self.assertEqual(rail.width(), rail.RAIL_W)
        self.assertEqual(
            sorted(rail._buttons),
            ["analysis", "compare", "heatmap", "help", "notebook", "settings",
             "snapshot"],
        )

        calls: list[str] = []
        for name, key in (
            ("_open_migration_heatmap", "heatmap"),
            ("_open_analysis_findings", "analysis"),
            ("_open_investigation_notebook", "notebook"),
            ("_open_trace_compare", "compare"),
            ("_on_save_image", "snapshot"),
            ("_on_keyboard_shortcuts", "help"),
            ("_open_settings", "settings"),
        ):
            setattr(win, name, (lambda k=key: calls.append(k)))
        for key in ("heatmap", "analysis", "notebook", "compare", "snapshot",
                    "help", "settings"):
            win._on_activity_rail_activated(key)
        self.assertEqual(
            calls,
            ["heatmap", "analysis", "notebook", "compare", "snapshot", "help",
             "settings"])

    def test_activity_rail_visibility_tracks_trace(self) -> None:
        win = self._make_win()
        rail = win._activity_rail
        # No trace loaded → trace-scoped entries hidden, Settings always shown.
        win._sync_activity_rail()
        self.assertFalse(rail._buttons["analysis"].isVisibleTo(rail))
        self.assertFalse(rail._buttons["snapshot"].isVisibleTo(rail))
        self.assertFalse(rail._buttons["compare"].isVisibleTo(rail))
        self.assertTrue(rail._buttons["settings"].isVisibleTo(rail))

    def test_activity_rail_compare_shows_disabled_until_two_traces(self) -> None:
        from unittest.mock import PropertyMock, patch

        win = self._make_win()
        rail = win._activity_rail
        cbtn = rail._buttons["compare"]
        # Fake tabs must not reach the real teardown (it walks tab.view).
        self.addCleanup(setattr, win, "_tabs", [])

        class _FakeTrace:
            core_names = ["Core_0", "Core_1"]

        def _icon_alpha(btn) -> float:
            img = btn.icon().pixmap(QSize(36, 36)).toImage()
            total = sum(
                img.pixelColor(x, y).alpha()
                for y in range(img.height()) for x in range(img.width()))
            return total / max(1, img.width() * img.height())

        with patch.object(type(win), "_trace",
                          new_callable=PropertyMock, return_value=_FakeTrace()):
            # One trace tab → compare visible but greyed out.
            win._tabs = [object()]
            win._sync_activity_rail()
            self.assertTrue(cbtn.isVisibleTo(rail))
            self.assertFalse(cbtn.isEnabled())
            self.assertIn("second trace", cbtn.toolTip().lower())
            faded = _icon_alpha(cbtn)

            # Two trace tabs → compare enabled.
            win._tabs = [object(), object()]
            win._sync_activity_rail()
            self.assertTrue(cbtn.isVisibleTo(rail))
            self.assertTrue(cbtn.isEnabled())
            self.assertEqual(cbtn.toolTip(), "Compare traces")
            full = _icon_alpha(cbtn)

        # A styled QToolButton gets no auto grey disabled pixmap — the rail
        # bakes the fade into the glyph, so the disabled icon must be dimmer.
        self.assertLess(faded, full * 0.6)

    def test_web_activity_rail_compare_button_matches_desktop(self) -> None:
        """web App.vue renders the compare rail button whenever a trace is
        loaded and only greys it out below two traces (parity with the
        desktop ``_sync_activity_rail`` behaviour above)."""
        app = (BTF_ROOT / "web" / "src" / "App.vue").read_text(encoding="utf-8")
        i = app.index('data-demo-target="rail_compare"')
        btn = app[app.rindex("<button", 0, i):app.index("</button>", i)]
        self.assertIn('v-if="traceInfo"', btn)
        self.assertIn(':disabled="compareTabs.length < 2"', btn)
        self.assertNotIn('v-if="compareTabs.length >= 2"', btn)
        self.assertIn(".rail-btn:disabled", app)

    # ---- Unified context strip -------------------------------------------

    def test_context_strip_wraps_the_three_bars(self) -> None:
        win = self._make_win()
        strip = win._context_strip
        for bar in (win._trace_quality_banner, win._trace_quality_details,
                    win._evidence_inspector_bar, win._cursor_scope_banner):
            self.assertIs(bar.parent(), strip)
        # Nothing to show yet → the whole strip is hidden.
        win._sync_context_strip_visibility()
        self.assertFalse(strip.isVisibleTo(win))
        # One bar visible → the strip shows.
        win._cursor_scope_banner.setVisible(True)
        win._sync_context_strip_visibility()
        self.assertTrue(strip.isVisibleTo(win))

    # ---- Collapse-to-rail ------------------------------------------------

    def test_collapse_to_rail_and_reopen(self) -> None:
        win = self._make_win()
        self.assertFalse(win._panel_collapsed)
        open_w = win._panel_dock.width()
        self.assertGreater(open_w, _IconRail.RAIL_W + 8)

        win._toggle_panel_collapsed()
        _wait_ms(self._app, 100)
        self.assertTrue(win._panel_collapsed)
        self.assertFalse(win._rp_content.isVisibleTo(win))
        self.assertTrue(win._icon_rail.isVisibleTo(win))
        self.assertLessEqual(win._panel_dock.maximumWidth(), _IconRail.RAIL_W)
        self.assertTrue(win._settings.get_bool("panel", "collapsed", False))

        # Clicking any rail panel icon re-opens the panel (web selectRightPanelTab).
        win._on_icon_rail_activated(_PANEL_TAB_FIND)
        _wait_ms(self._app, 100)
        self.assertFalse(win._panel_collapsed)
        self.assertTrue(win._rp_content.isVisibleTo(win))
        self.assertEqual(win._panel_tabs.currentIndex(), _PANEL_TAB_FIND)
        self.assertFalse(win._settings.get_bool("panel", "collapsed", False))

    # ---- Status-bar Find position pill ---------------------------------

    def test_status_find_pill_tracks_counter(self) -> None:
        win = self._make_win()
        pill = win._status_find_btn
        self.assertFalse(pill.isVisibleTo(win))
        win._set_find_counter("3 / 17")
        self.assertTrue(pill.isVisibleTo(win))
        self.assertIn("3 / 17", pill.text())
        self.assertIn("Find", pill.text())
        win._set_find_counter("")
        self.assertFalse(pill.isVisibleTo(win))

    def test_collapsed_state_restores_from_rc(self) -> None:
        with open(_RcSettings.RC_PATH, "a", encoding="utf-8") as fh:
            fh.write("[panel]\ncollapsed=true\n")
        win = self._make_win()
        _wait_ms(self._app, 200)
        self.assertTrue(win._panel_collapsed)
        self.assertFalse(win._rp_content.isVisibleTo(win))

    # ---- Focus mode ---------------------------------------------------------

    def test_focus_mode_hides_chrome_and_persists(self) -> None:
        win = self._make_win()
        self.assertFalse(win._focus_mode)

        win._toggle_focus_mode()
        _wait_ms(self._app, 80)
        self.assertTrue(win._focus_mode)
        self.assertTrue(win._act_focus_mode.isChecked())
        self.assertFalse(win._activity_rail.isVisibleTo(win))
        self.assertFalse(win._panel_dock.isVisible())
        self.assertFalse(win._tab_widget.tabBar().isVisibleTo(win))
        self.assertTrue(win._settings.get_bool("view", "focus_mode", False))

        win._toggle_focus_mode()
        _wait_ms(self._app, 80)
        self.assertFalse(win._focus_mode)
        self.assertTrue(win._activity_rail.isVisibleTo(win))
        self.assertFalse(win._settings.get_bool("view", "focus_mode", False))

    # ---- Inline loading (no modal card) ---------------------------------

    def test_load_progress_bridge_is_headless(self) -> None:
        win = self._make_win()
        dlg = _LoadProgressBridge(win)
        self.addCleanup(dlg.deleteLater)
        # Plain QObject signal hub — no window, no show/isVisible surface.
        self.assertFalse(hasattr(dlg, "isVisible"))
        self.assertFalse(hasattr(dlg, "show_centered"))
        seen: list = []
        dlg.progressed.connect(lambda p, m: seen.append((p, m)))
        dlg.update_progress(42, "parsing")
        self.assertEqual(seen[-1][0], 42)

    def test_inline_load_uses_statusbar_and_skeleton(self) -> None:
        win = self._make_win()
        skel = win._load_skeleton
        self.assertIs(win._central_stack.widget(2), skel)
        self.assertFalse(win._status_load_lbl.isVisibleTo(win))

        win._begin_inline_load("demo_8cores.btf.gz")
        self.assertTrue(win._status_load_lbl.isVisibleTo(win))
        self.assertTrue(win._status_load_cancel.isVisibleTo(win))
        self.assertIs(win._central_stack.currentWidget(), skel)  # no trace yet

        win._on_load_progress(60, "Building timeline")
        self.assertIn("60%", win._status_load_lbl.text())
        self.assertIn("Building timeline", win._status_load_lbl.text())

        win._end_inline_load()
        self.assertFalse(win._status_load_lbl.isVisibleTo(win))
        self.assertIsNot(win._central_stack.currentWidget(), skel)

    def test_focus_mode_restores_from_rc(self) -> None:
        with open(_RcSettings.RC_PATH, "w", encoding="utf-8") as fh:
            fh.write(
                "[view]\nshow_stats=true\nshow_legend=true\nshow_marks=true\n"
                "show_find=true\nshow_ai=true\nfocus_mode=true\n"
                "[window]\ndock_layout_version=12\nmaximized=false\n"
                "width=1280\nheight=800\n"
            )
        win = self._make_win()
        _wait_ms(self._app, 200)
        self.assertTrue(win._focus_mode)
        self.assertFalse(win._activity_rail.isVisibleTo(win))


if __name__ == "__main__":
    unittest.main()
