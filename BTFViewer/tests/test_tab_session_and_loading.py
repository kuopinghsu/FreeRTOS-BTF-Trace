"""Trace tabs: the keys that change them, which one comes back after a restart,
and what is shown while a further trace is loading."""
from __future__ import annotations

import json
import os
import sys
import tempfile
import time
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

from PySide6.QtCore import Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

import btf_viewer_pkg.mainwindow as mw  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402


class TabSessionAndLoadingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory(prefix="btf_tab_session_")
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        rc = mock.patch.object(_RcSettings, "RC_PATH", str(self.dir / "test.rc"))
        rc.start()
        self.addCleanup(rc.stop)
        self.win = mw.MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win.show()

    def trace(self, name: str) -> str:
        path = self.dir / f"{name}.btf"
        lines = ["#version 2.2.0", "#timeScale us"]
        for t in range(1000, 3000, 100):
            lines.append(f"{t},Core_0,0,T,{name}[1],0,resume,")
            lines.append(f"{t + 40},Core_0,0,T,{name}[1],0,preempt,")
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return str(path)

    def wait(self, ready) -> None:
        end = time.monotonic() + 60
        while not ready():
            self.app.processEvents()
            self.assertLess(time.monotonic(), end, "timed out")
        QTest.qWait(50)

    def open(self, *names: str) -> None:
        for name in names:
            count = len(self.win._tabs)
            self.win._open_file(self.trace(name))
            self.wait(lambda n=count: len(self.win._tabs) > n
                      and not self.win._load_in_progress)

    def front(self) -> str:
        return os.path.basename(self.win._active_tab.path)

    def assert_shows_front(self) -> None:
        win = self.win
        self.assertIs(win._stats_panel._trace, win._active_tab.trace)
        self.assertIn(self.front(), win.windowTitle())

    # --- Keys -------------------------------------------------------------

    def test_ctrl_tab_changes_the_tab(self) -> None:
        self.open("a", "b", "c")
        self.win.activateWindow()
        keys = [Qt.KeyboardModifier.ControlModifier]
        if sys.platform == "darwin":        # the Control key of a Mac
            keys.append(Qt.KeyboardModifier.MetaModifier)
        for key in keys:
            with self.subTest(key=key):
                self.win._tab_widget.setCurrentIndex(0)
                QTest.keyClick(self.win, Qt.Key.Key_Tab, key)
                self.assertEqual(self.front(), "b.btf")
                back = key | Qt.KeyboardModifier.ShiftModifier
                QTest.keyClick(self.win, Qt.Key.Key_Backtab, back)
                self.assertEqual(self.front(), "a.btf")

    # --- Settings ---------------------------------------------------------

    def test_time_decimals_reach_the_cpu_load_graph_of_every_tab(self) -> None:
        self.open("a", "b")
        self.win._time_decimals_val = 1
        QTest.qWait(50)
        self.open("c")
        self.assertEqual(
            [(t.view._scene._time_decimals, t.cpu_load_graph._time_decimals)
             for t in self.win._tabs], [(1, 1)] * 3)

    # --- Restart ----------------------------------------------------------

    def restore(self, names, active: int) -> None:
        paths = [str(self.dir / f"{n}.btf") for n in names]
        self.win._settings.set_many("files", {
            "open_tabs_json": json.dumps(paths), "active_tab_index": str(active),
            "last_file": paths[active]})
        self.win._restore_session_tabs()

    def restored(self) -> bool:
        return not self.win._load_in_progress and self.win._session_restore_active_idx < 0

    def test_a_deleted_trace_does_not_change_the_tab_in_front(self) -> None:
        self.trace("b"), self.trace("c")
        self.restore(["gone", "b", "c"], 1)
        # Closed before everything is open: the same tab is remembered.
        self.win._persist_open_tabs()
        self.assertEqual(os.path.basename(self.win._settings.get("files", "last_file")), "b.btf")
        self.wait(self.restored)
        self.assertEqual(len(self.win._tabs), 2)
        self.assertEqual(self.front(), "b.btf")
        self.assert_shows_front()

    def test_the_quality_warning_is_that_of_the_tab_in_front(self) -> None:
        self.trace("clean")
        with open(self.trace("cut"), "a", encoding="utf-8") as fh:
            fh.write("#comment ring overflow\n")
        for active, warned in ((0, False), (1, True)):
            for names in (["clean", "cut"], ["cut", "clean"]):
                front = ["clean", "cut"][active]
                with self.subTest(names=names, front=front):
                    self.restore(names, names.index(front))
                    self.wait(self.restored)
                    self.assertEqual(self.front(), f"{front}.btf")
                    self.assertEqual(self.win._trace_quality_banner.isVisible(), warned)
                    self.win._on_close_all_tabs_action()

    def test_the_front_tab_of_the_session_may_be_gone_itself(self) -> None:
        self.trace("a"), self.trace("b")
        self.restore(["a", "b", "gone"], 2)
        self.wait(self.restored)
        self.assertEqual(self.front(), "b.btf")

    def test_a_trace_that_did_not_open_does_not_change_the_tab_in_front(self) -> None:
        self.open("b", "c")
        win = self.win
        win._session_restore_active_idx = 1     # of a, b, c; a is damaged
        win._session_restore_front = str(self.dir / "b.btf")
        win._continue_session_restore()
        self.assertEqual(self.front(), "b.btf")

    def test_the_tabs_after_a_trace_that_does_not_open_are_restored(self) -> None:
        self.trace("a"), self.trace("c")
        (self.dir / "bad.btf.gz").write_bytes(b"\x1f\x8bnot a trace")
        paths = [str(self.dir / n) for n in ("a.btf", "bad.btf.gz", "c.btf")]
        self.win._settings.set_many("files", {
            "open_tabs_json": json.dumps(paths), "active_tab_index": "2",
            "last_file": paths[2]})
        with mock.patch.object(mw, "_critical_with_detail") as box:
            self.win._restore_session_tabs()
            self.wait(self.restored)
        self.assertEqual(box.call_count, 1)
        self.assertEqual([os.path.basename(t.path) for t in self.win._tabs],
                         ["a.btf", "c.btf"])
        self.assertEqual(self.front(), "c.btf")
        # The next start does not meet it again.
        self.win._persist_open_tabs()
        self.assertEqual(self.win._saved_tab_paths(), [paths[0], paths[2]])

    def test_a_cancelled_load_does_not_stop_the_restore(self) -> None:
        self.trace("a"), self.trace("b")
        start = mw._ParseThread.start

        def cancel_a(thread) -> None:
            if thread is self.win._parse_thread and not self.win._tabs and not cancelled:
                cancelled.append(1)
                thread.cancelled.emit()
            else:
                start(thread)

        cancelled: list = []
        with mock.patch.object(mw._ParseThread, "start", cancel_a):
            self.restore(["a", "b"], 0)
            self.wait(self.restored)
        self.assertEqual(cancelled, [1])
        self.assertEqual([os.path.basename(t.path) for t in self.win._tabs], ["b.btf"])

    # --- While loading ----------------------------------------------------

    def test_statistics_follow_a_tab_switch_while_loading(self) -> None:
        self.open("a", "b")
        win = self.win
        for end in ("cancelled", "errored"):
            with self.subTest(end=end), \
                    mock.patch.object(mw._ParseThread, "start"), \
                    mock.patch.object(mw, "_critical_with_detail") as box:
                win._tab_widget.setCurrentIndex(1)
                win._open_file(self.trace("big"))
                self.assertTrue(win._load_in_progress)
                win._tab_widget.setCurrentIndex(0)
                self.assert_shows_front()
                thread = win._parse_thread
                if end == "cancelled":
                    thread.cancelled.emit()
                    self.assertEqual(win.statusBar().currentMessage(), "Load cancelled")
                else:
                    thread.errored.emit("broken")
                    self.assertTrue(box.called)
                self.assertIn("a.btf", win._status_file.text())
                self.wait(lambda: not win._load_in_progress)
                self.assertEqual(self.front(), "a.btf")
                self.assert_shows_front()


if __name__ == "__main__":
    unittest.main()
