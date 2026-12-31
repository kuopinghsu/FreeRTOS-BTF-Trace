"""Settings are previewed while the dialog is open; Cancel takes all of it back."""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: E402,F401  (a settings file of its own)

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QDialog  # noqa: E402

import btf_viewer_pkg.mainwindow as mw  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402


class SettingsCancelTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory(prefix="btf_settings_")
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        rc = mock.patch.object(_RcSettings, "RC_PATH", str(self.dir / "test.rc"))
        rc.start()
        self.addCleanup(rc.stop)
        self.win = mw.MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win.show()

    def add_trace(self, name: str, cursors: int) -> None:
        path = self.dir / f"{name}.btf"
        lines = ["#version 2.2.0", "#timeScale us"]
        for t in range(1000, 3000, 100):
            lines.append(f"{t},Core_0,0,T,{name}[1],0,resume,")
            lines.append(f"{t + 40},Core_0,0,T,{name}[1],0,preempt,")
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        self.win._add_trace_tab(str(path), _parse_btf(str(path)))
        view = self.win._view
        for i in range(cursors):
            view._scene.add_cursor(1000 + 100 * i)
        view.cursors_changed.emit(view._scene.cursor_times())

    def settings(self, change, result) -> None:
        def run(dlg, _parent):
            change(dlg)
            self.app.processEvents()
            return result

        with mock.patch.object(mw, "_exec_centred", run):
            self.win._open_settings("Layout")
        self.app.processEvents()

    def counts(self) -> list:
        return [len(t.view._scene.cursor_times()) for t in self.win._tabs]

    def test_a_lower_cursor_limit(self) -> None:
        win = self.win
        win._max_cursors_val = 8
        self.add_trace("a", 5)
        self.add_trace("b", 6)
        before = win._view._scene.cursor_times()

        def lower(dlg) -> None:
            dlg._cursor_spin.setValue(4)
            dlg.live_preview.emit()
            self.app.processEvents()

        self.settings(lower, QDialog.Rejected)
        self.assertEqual(win._max_cursors_val, 8)
        self.assertEqual(win._view._scene.cursor_times(), before)
        self.assertEqual(self.counts(), [5, 6])

        self.settings(lower, QDialog.Accepted)
        self.assertEqual(self.counts(), [4, 4])
        self.assertEqual(win._view._scene.cursor_times(), before[2:])
        self.assertEqual([t.view._scene._max_cursors for t in win._tabs], [4, 4])
        win._cmd_undo()
        self.assertEqual(win._view._scene.cursor_times(), before)

        # A higher limit counts in every tab, too.
        def higher(dlg) -> None:
            dlg._cursor_spin.setValue(7)
            dlg.live_preview.emit()

        self.settings(higher, QDialog.Accepted)
        self.assertEqual([t.view._scene._max_cursors for t in win._tabs], [7, 7])

    def test_the_theme_follows_the_system_again(self) -> None:
        win = self.win
        win._follow_system = True
        asked = []
        with mock.patch.object(mw, "_set_color_scheme", asked.append):
            now = win._is_dark

            def force(dlg) -> None:
                with mock.patch.object(type(dlg), "follow_system", False, create=True), \
                        mock.patch.object(type(dlg), "is_dark", now, create=True):
                    dlg.live_preview.emit()
                self.assertEqual(asked[-1], now)

            self.settings(force, QDialog.Rejected)
        self.assertTrue(win._follow_system)
        self.assertIsNone(asked[-1])


if __name__ == "__main__":
    unittest.main()
