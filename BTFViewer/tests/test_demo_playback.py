"""In-app demo behaviour on the real window: restart on an open trace, the
notebook step, the status bar's background, and pausing the narration."""
from __future__ import annotations

import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication, QWidget  # noqa: E402

from btf_viewer_pkg.demo_inapp import DemoStatusBanner, InAppDemoRunner  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402

from tests import destroy_main_window  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"
SCRIPT = """<?xml version="1.0"?>
<demo><scenario><step id="1" title="One"><wait seconds="0.01"/></step></scenario></demo>
"""


class DemoOnRealWindowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])
        cls._app.setQuitOnLastWindowClosed(False)

    def setUp(self) -> None:
        if not TRACE.is_file():
            self.skipTest(f"missing trace fixture: {TRACE}")
        td = tempfile.TemporaryDirectory(prefix="btf_demo_play_")
        self.addCleanup(td.cleanup)
        self.dir = Path(td.name).resolve()
        rc = mock.patch.object(_RcSettings, "RC_PATH", str(self.dir / "test.rc"))
        rc.start()
        self.addCleanup(rc.stop)
        self.win = MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win.show()

    def _open_trace(self, path: Path) -> None:
        # Not through the load thread, see test_trace_health_status_pill.py.
        self.win._add_trace_tab(str(path), _parse_btf(str(path)))

    def _pump(self, ready, seconds: float) -> None:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if ready():
                return
            self._app.processEvents()
            time.sleep(0.01)
        self.fail(f"still waiting after {seconds} s")

    def test_demo_starts_when_its_trace_is_already_open(self) -> None:
        trace = self.dir / "demo.btf.gz"
        shutil.copy(TRACE, trace)
        (self.dir / "demo.xml").write_text(SCRIPT, encoding="utf-8")
        self._open_trace(trace)
        tabs = self.win._tab_widget.count()
        with mock.patch.object(InAppDemoRunner, "run") as run:
            self.win._open_file(str(self.dir / "demo.xml"))
            self._pump(lambda: run.called, 5)
            self.assertIsNone(self.win._pending_demo)
            self.assertEqual(self.win._tab_widget.count(), tabs)
            self.win._demo_thread.join(5)
            self._app.processEvents()

    def test_demo_reports_its_end(self) -> None:
        trace = self.dir / "demo.btf.gz"
        shutil.copy(TRACE, trace)
        (self.dir / "demo.xml").write_text(SCRIPT, encoding="utf-8")
        self._open_trace(trace)
        messages: list = []
        self.win.statusBar().messageChanged.connect(messages.append)
        for error, text in ((None, "Demo finished"), (RuntimeError("boom"), "Demo failed: boom")):
            with self.subTest(text), mock.patch.object(
                    InAppDemoRunner, "run", side_effect=error) as run:
                self.win._open_file(str(self.dir / "demo.xml"))
                self._pump(lambda: run.called and self.win._demo_runner is None, 5)
                self.assertIn(text, messages)
                self.assertTrue(self.win._demo_status_banner.isHidden())

    def test_notebook_step_adds_the_findings(self) -> None:
        self._open_trace(TRACE)
        self.win._stats_panel.rebuild(self.win._active_tab.trace)
        got = self.win._demo_notebook({"scaffold": "true"})
        dlg = self.win._notebook_dlg
        self.addCleanup(self.win._demo_notebook, {"close": "true"})
        self.assertEqual(got, {"notebook": "open", "scaffolded": True})
        self.assertTrue(dlg.investigation().get("bookmarks"))


class DemoBarTests(unittest.TestCase):
    def test_background_is_painted(self) -> None:
        app = QApplication.instance() or QApplication([])
        host = QWidget()
        self.addCleanup(host.deleteLater)
        host.setStyleSheet("QWidget#demo_status_banner { background:#1b3a4a; }")
        bar = DemoStatusBanner(host)
        bar.resize(600, 32)
        bar.setVisible(True)
        host.show()
        app.processEvents()
        # From the parent: grabbing the bar itself fills the background anyway.
        # Left of the first button, so nothing else is drawn there.
        self.assertEqual(host.grab().toImage().pixelColor(3, 3).name(), "#1b3a4a")


@unittest.skipUnless(hasattr(signal, "SIGSTOP"), "needs SIGSTOP")
class NarrationPauseTests(unittest.TestCase):
    def _runner(self, proc: subprocess.Popen) -> InAppDemoRunner:
        runner = InAppDemoRunner.__new__(InAppDemoRunner)
        runner._audio_player = None
        runner._audio_proc = proc
        return runner

    def _state(self, pid: int) -> str:
        out = subprocess.run(
            ["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
        return out.stdout.strip()[:1]

    def _wait_state(self, pid: int, stopped: bool) -> bool:
        end = time.monotonic() + 3
        while time.monotonic() < end:
            if (self._state(pid) == "T") == stopped:
                return True
            time.sleep(0.02)
        return False

    def _start(self, cmd: list, **kw) -> subprocess.Popen:
        proc = subprocess.Popen(cmd, **kw)

        def _end() -> None:
            if proc.poll() is None:
                proc.kill()
            proc.wait(5)

        self.addCleanup(_end)
        return proc

    def test_pause_stops_the_player_and_resume_continues_it(self) -> None:
        proc = self._start(["sleep", "30"])
        runner = self._runner(proc)
        runner._pause_audio()
        self.assertTrue(self._wait_state(proc.pid, True), "still playing")
        runner._resume_audio()
        self.assertTrue(self._wait_state(proc.pid, False), "still paused")
        self.assertIsNone(proc.poll())

    def test_stop_ends_a_paused_player_at_once(self) -> None:
        proc = self._start(["sleep", "30"])
        runner = self._runner(proc)
        runner._pause_audio()
        self.assertTrue(self._wait_state(proc.pid, True))
        # Asked to end, not killed after the timeout.
        runner._audio_done = mock.Mock()
        runner.gui = lambda fn: fn()
        runner._stop_audio()
        self.assertEqual(proc.wait(5), -signal.SIGTERM)

    def test_helper_becomes_the_player(self) -> None:
        """The viewer pauses the process it started: that must be the player."""
        with tempfile.TemporaryDirectory(prefix="btf_play_") as td:
            seen = Path(td) / "pid"
            for name in ("afplay", "ffplay"):
                stub = Path(td) / name
                stub.write_text(f'#!/bin/sh\necho $$ > "{seen}"\nexec sleep 30\n')
                stub.chmod(0o755)
            (Path(td) / "pygame.py").write_text("raise ImportError\n")
            clip = Path(td) / "clip.mp3"
            clip.write_bytes(b"x")
            env = {**os.environ, "PATH": td + os.pathsep + os.environ["PATH"], "PYTHONPATH": td}
            proc = self._start(
                [sys.executable, str(BTF_ROOT / "scripts" / "play_audio_clip.py"), str(clip)], env=env)
            end = time.monotonic() + 10
            while time.monotonic() < end and not (seen.is_file() and seen.read_text().strip()):
                time.sleep(0.02)
            self.assertEqual(int(seen.read_text()), proc.pid)


if __name__ == "__main__":
    unittest.main()
