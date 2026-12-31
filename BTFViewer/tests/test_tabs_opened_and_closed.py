"""What belongs to one trace ends with it when tabs are opened, closed and
switched: findings, a running demo, the trace itself. Also what is kept of the
window for the next start."""
from __future__ import annotations

import gc
import gzip
import os
import shutil
import sys
import tempfile
import threading
import time
import unittest
import weakref
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QMimeData, QRect, QUrl  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QTableWidget  # noqa: E402

from btf_viewer_pkg import mainwindow as mw  # noqa: E402
from btf_viewer_pkg.demo_inapp import InAppDemoRunner  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import (  # noqa: E402
    _AnalysisFindingsDialog, _CorridorInspectorDialog, _RcSettings)
from tests import destroy_main_window  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"
SCRIPT = """<?xml version="1.0"?>
<demo><scenario><step id="1" title="One"><wait seconds="60"/></step></scenario></demo>
"""


@unittest.skipUnless(TRACE.is_file(), f"missing {TRACE}")
class _WindowCase(unittest.TestCase):
    rc_text = ""

    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        self.app.setQuitOnLastWindowClosed(False)
        td = tempfile.TemporaryDirectory(prefix="btf_tabs_")
        self.addCleanup(td.cleanup)
        self.dir = Path(td.name).resolve()
        rc = self.dir / "btf_viewer.rc"
        rc.write_text(self.rc_text, encoding="utf-8")
        patch = mock.patch.object(_RcSettings, "RC_PATH", str(rc))
        patch.start()
        self.addCleanup(patch.stop)
        self.win = self.window()

    def window(self) -> MainWindow:
        win = MainWindow()
        self.addCleanup(destroy_main_window, win)
        win.show()
        self.until(lambda: win._startup_dock_layout_done, "the layout is not done")
        return win

    def until(self, ready, what: str) -> None:
        end = time.monotonic() + 60
        while not ready():
            self.assertLess(time.monotonic(), end, what)
            self.app.processEvents()
            time.sleep(0.005)

    def trace(self, name: str) -> str:
        path = self.dir / name
        # The first part is enough, and quick to open.
        with gzip.open(TRACE, "rt", encoding="utf-8") as src:
            text = "".join(line for line, _ in zip(src, range(1200)))
        with gzip.open(path, "wt", encoding="utf-8") as fh:
            fh.write(text)
        return str(path)

    def loaded(self, n: int) -> None:
        win = self.win
        self.until(lambda: len(win._tabs) == n and not win._load_in_progress
                   and not win._pending_open_paths, f"not {n} traces")
        QTest.qWait(20)

    def open(self, *names: str) -> None:
        for name in names:
            n = len(self.win._tabs) + 1
            self.win._open_file(self.trace(name))
            self.loaded(n)

    def names(self) -> list:
        return [os.path.basename(t.path) for t in self.win._tabs]


class FocusModeKeepsThePanelHiddenTests(_WindowCase):
    def test_open_a_trace(self) -> None:
        win = self.win
        win._toggle_focus_mode()
        self.assertFalse(win._panel_dock.isVisible())
        self.open("a.btf.gz")
        self.assertFalse(win._panel_dock.isVisible())
        # The same file again.
        win._open_file(win._tabs[0].path)
        QTest.qWait(20)
        self.assertTrue(win._focus_mode)
        self.assertFalse(win._panel_dock.isVisible())
        win._add_bookmark_at_ns(int(win._trace.time_min))
        self.assertFalse(win._panel_dock.isVisible())

        # Asking for a panel ends the mode as a whole.
        win._focus_find()
        self.assertFalse(win._focus_mode)
        self.assertFalse(win._act_focus_mode.isChecked())
        self.assertTrue(win._panel_dock.isVisible())
        self.assertTrue(win._tab_widget.tabBar().isVisible())

    def test_next_start(self) -> None:
        self.open("a.btf.gz")
        self.win._toggle_focus_mode()
        self.win.close()
        self.win = self.window()
        self.win._restore_session_tabs()
        self.loaded(1)
        self.assertTrue(self.win._focus_mode)
        self.assertFalse(self.win._panel_dock.isVisible())


class FindingsBelongToOneTraceTests(_WindowCase):
    def findings(self):
        self.win._open_analysis_findings()
        dlg = self.win._analysis_findings_dlg
        self.assertTrue(dlg.isVisible())
        # A dialog hands its marks over when it closes.
        dlg.triage_state = lambda: {"reviewed": ["x"]}
        return dlg

    def gone(self) -> None:
        QTest.qWait(20)
        # Not even hidden: it would keep all events of the trace.
        self.assertEqual(self.win.findChildren(_AnalysisFindingsDialog), [])
        self.assertIsNone(self.win._analysis_findings_dlg)
        self.assertEqual(self.win._findings_triage_state, {})

    def test_they_close_with_their_trace(self) -> None:
        win = self.win
        self.open("a.btf.gz")
        self.findings()
        self.open("b.btf.gz")
        self.gone()

        win._tab_widget.setCurrentIndex(0)
        dlg = self.findings()
        win._close_trace_tab(1)
        self.assertTrue(dlg.isVisible(), "the other trace was closed")
        self.open("b.btf.gz")
        win._tab_widget.setCurrentIndex(0)
        self.findings()
        win._close_trace_tab(0)
        self.gone()
        self.findings()
        win._on_close_all_tabs_action()
        self.gone()


class ClosedTraceIsFreedTests(_WindowCase):
    def test_close_and_forget(self) -> None:
        win = self.win
        seen = []
        for name in ("a.btf.gz", "b.btf.gz", "c.btf.gz"):
            self.open(name)
            seen.append(weakref.ref(win._trace))
            win._open_corridor_inspector()
            self.assertIsNotNone(win._heatmap_dlg)
            win._heatmap_dlg.close()
            win._add_finding_to_investigation({"title": "one", "rule_id": "one"})
            self.assertIsNotNone(win._notebook_dlg)
            if name != "c.btf.gz":   # a click there would replace the selection in b
                win._stats_panel._set_section_collapsed("task_core", False)
                next(t for t in win._stats_panel._section_bodies["task_core"].findChildren(QTableWidget)
                     if t.horizontalHeaderItem(0).text() == "Task").cellClicked.emit(0, 0)
                self.assertIs(win._stats_panel._task_core_selection[0](), win._trace)
            win._close_trace_tab(0)
            QTest.qWait(50)
        gc.collect()
        # The last one may still be in a cache for the trace shown last.
        self.assertEqual([r() is None for r in seen[:2]], [True, True])
        self.assertEqual(win.findChildren(_CorridorInspectorDialog), [])
        self.assertIsNone(win._wired_tab_vm)


class DemoStaysOnItsTraceTests(_WindowCase):
    def demo(self) -> str:
        folder = self.dir / "demo_t"
        folder.mkdir()
        shutil.move(self.trace("d.btf.gz"), folder / "d.btf.gz")
        (folder / "d.xml").write_text(SCRIPT, encoding="utf-8")
        return str(folder / "d.xml")

    def started(self):
        self.until(lambda: self.win._demo_runner is not None, "no demo")
        self.assertEqual(os.path.basename(self.win._active_tab.path), "d.btf.gz")
        self.addCleanup(self.win._stop_inapp_demo)
        return self.win._demo_runner

    def test_it_waits_for_its_own_trace(self) -> None:
        win = self.win
        # As at a start: a trace is loading, another waits behind the demo.
        win._open_file(self.trace("a.btf.gz"))
        self.assertTrue(win._load_in_progress)
        win._open_file(self.demo())
        win._open_file(self.trace("b.btf.gz"))
        self.loaded(3)
        self.assertEqual(self.names(), ["a.btf.gz", "d.btf.gz", "b.btf.gz"])
        self.assertFalse(self.started().aborted)

    def test_it_ends_when_another_trace_comes_to_the_front(self) -> None:
        win = self.win
        self.open("a.btf.gz")
        demo = self.demo()
        win._open_file(demo)
        runner = self.started()
        win._tab_widget.setCurrentIndex(0)
        self.assertTrue(runner.aborted)
        self.assertIsNone(win._demo_runner)
        self.assertIn("Demo stopped", win.statusBar().currentMessage())

        win._open_file(demo)
        runner = self.started()
        win._close_trace_tab(0)
        self.assertFalse(runner.aborted, "the trace of the demo is still there")
        win._close_trace_tab(0)
        self.assertTrue(runner.aborted)

    def test_a_trace_that_does_not_open_takes_its_demo_along(self) -> None:
        win = self.win
        self.open("a.btf.gz")
        demo = self.demo()
        with open(os.path.join(os.path.dirname(demo), "d.btf.gz"), "wb") as fh:
            fh.write(b"\x1f\x8bnot a trace")
        with mock.patch.object(mw, "_critical_with_detail") as told:
            win._open_file(demo)
            self.until(lambda: told.called and win._pending_demo is None, "still pending")
        self.open("b.btf.gz")
        self.assertIsNone(win._demo_runner)

    def test_a_script_with_endless_variables_does_not_start(self) -> None:
        demo = self.demo()
        meta = "<v0>xxxxxxxxxx</v0>" + "".join(
            f"<v{i}>{('${v%d}' % (i - 1)) * 10}</v{i}>" for i in range(1, 6))
        Path(demo).write_text(
            SCRIPT.replace("<demo>", f"<demo><meta>{meta}</meta>"), encoding="utf-8")
        self.win._open_file(demo)
        self.loaded(1)
        self.assertIsNone(self.win._demo_runner)
        self.assertIsNone(self.win._demo_overlay)
        self.assertIn("Demo failed", self.win.statusBar().currentMessage())

    def test_a_step_under_way_does_not_reach_the_next_trace(self) -> None:
        asked = []
        xml = self.demo()
        self.open("a.btf.gz")
        runner = InAppDemoRunner(
            self.win, asked.append, mock.Mock(), xml_path=Path(xml))
        ended = []

        def _step() -> None:
            try:
                runner._api({"op": "clear_bookmarks"})
            except Exception as exc:
                ended.append(type(exc).__name__)

        # The step waits for the window, which is busy with the click on the tab.
        thread = threading.Thread(target=_step, daemon=True)
        thread.start()
        time.sleep(0.1)
        runner.stop()
        self.until(lambda: not thread.is_alive(), "the step hangs")
        self.assertEqual((asked, ended), ([], ["DemoAborted"]))


class DropSeveralFilesTests(_WindowCase):
    def test_all_are_opened(self) -> None:
        paths = [self.trace(n) for n in ("a.btf.gz", "b.btf.gz", "c.btf.gz")]
        mime = QMimeData()
        mime.setUrls([QUrl.fromLocalFile(p) for p in paths + paths[:1]])
        event = mock.Mock()
        event.mimeData.return_value = mime
        self.win.dropEvent(event)
        self.loaded(3)
        self.assertEqual(self.names(), ["a.btf.gz", "b.btf.gz", "c.btf.gz"])
        # Two that are open and one that is not.
        mime.setUrls([QUrl.fromLocalFile(p) for p in paths[:2] + [self.trace("d.btf.gz")]])
        self.win.dropEvent(event)
        self.loaded(4)


class WindowOfTheLastSessionTests(_WindowCase):
    def test_expanded_report_keeps_the_width_before(self) -> None:
        win = self.win
        win._resize_right_dock_column(450)
        QTest.qWait(20)
        win._set_report_expanded(True)
        QTest.qWait(20)
        self.assertGreater(win._panel_dock.width(), 520)
        self.assertEqual(win._collect_dock_metrics().split(",")[0], "450")
        win._set_report_expanded(False)
        QTest.qWait(20)
        self.assertEqual(win._collect_dock_metrics().split(",")[0], "450")

    def test_place_on_a_screen_that_is_there(self) -> None:
        def _screen(*rect):
            screen = mock.Mock()
            screen.availableGeometry.return_value = QRect(*rect)
            return screen

        def _at(x: int, y: int, *screens) -> bool:
            with mock.patch.object(mw.QApplication, "screens", return_value=list(screens)):
                return MainWindow._title_bar_on_screen(x, y, 1200)

        main, right, left = (
            _screen(0, 0, 1920, 1040), _screen(1920, 0, 1920, 1040),
            _screen(-1920, -200, 1920, 1040))
        self.assertTrue(_at(254, 47, main))
        self.assertTrue(_at(2500, 100, main, right))
        self.assertFalse(_at(2500, 100, main))
        self.assertFalse(_at(1900, 100, main))
        self.assertFalse(_at(200, 1200, main))
        self.assertTrue(_at(-1500, -100, main, left))
        self.assertFalse(_at(-1500, -100, main))


class WindowOffTheScreenTests(_WindowCase):
    rc_text = "[window]\nwidth=1200\nheight=800\nx=90000\ny=90000\n"

    def test_it_is_not_put_there(self) -> None:
        self.assertLess(self.win.x(), 80000)


if __name__ == "__main__":
    unittest.main()
