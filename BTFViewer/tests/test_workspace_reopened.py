"""What a user is told when a .btfw package is opened again."""
from __future__ import annotations

import json
import os
import sys
import tempfile
import time
import unittest
import zipfile
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: E402,F401  (a settings file of its own)

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication  # noqa: E402

import btf_viewer_pkg.mainwindow as mw  # noqa: E402
from btf_viewer_pkg.investigation_notebook import (  # noqa: E402
    detect_broken_references, trace_identity)
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from btf_viewer_pkg.workspace import KIND_DEMO, save_workspace  # noqa: E402
from tests import destroy_main_window  # noqa: E402


class WorkspaceReopenedTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory(prefix="btf_reopened_")
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        rc = mock.patch.object(_RcSettings, "RC_PATH", str(self.dir / "test.rc"))
        rc.start()
        self.addCleanup(rc.stop)
        self.win = mw.MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win.show()
        trace = self.dir / "own.btf"
        lines = ["#version 2.2.0", "#timeScale us"]
        for t in range(1000, 3000, 100):
            for i, name in enumerate(("Alpha[1]", "Zeta[2]")):
                lines.append(f"{t + 40 * i},Core_0,0,T,{name},0,resume,")
                lines.append(f"{t + 40 * i + 30},Core_0,0,T,{name},0,preempt,")
        trace.write_text("\n".join(lines) + "\n", encoding="utf-8")
        self.open(str(trace))

    def open(self, path: str) -> None:
        count = len(self.win._tabs)
        self.win._open_file(path)
        end = time.monotonic() + 60
        while len(self.win._tabs) == count or self.win._load_in_progress:
            self.app.processEvents()
            self.assertLess(time.monotonic(), end, "timed out")

    def export(self, **how) -> str:
        path = str(self.dir / "case.btfw")
        with mock.patch.object(mw.QFileDialog, "getSaveFileName", return_value=(path, "")):
            self.win._run_workspace_export(True, **how)
        return path

    def test_a_warning_is_in_the_last_message(self) -> None:
        path = self.export()
        with zipfile.ZipFile(path) as zf:
            members = {n: zf.read(n) for n in zf.namelist()}
        manifest = json.loads(members["manifest.json"])
        manifest["trace"]["sha256"] = "0" * 64
        members["manifest.json"] = json.dumps(manifest).encode()
        with zipfile.ZipFile(path, "w") as zf:
            for name, data in members.items():
                zf.writestr(name, data)
        self.open(path)
        text = self.win.statusBar().currentMessage()
        self.assertIn("hash does not match", text)
        self.assertIn("Workspace opened", text)

    def test_the_warning_of_a_demo_is_shown_after_its_trace_was_loaded(self) -> None:
        path = str(self.dir / "tour.btfw")
        save_workspace(
            path, kind=KIND_DEMO, trace_name="tour.btf", trace_sha256="0" * 64,
            trace_bytes=(self.dir / "own.btf").read_bytes(),
            demo_xml=b'<demo><scenario><step id="1" title="One"><wait seconds="60"/></step>'
                     b"</scenario></demo>")
        self.open(path)
        self.addCleanup(self.win._stop_inapp_demo)
        self.assertIsNotNone(self.win._demo_runner)
        text = self.win.statusBar().currentMessage()
        self.assertIn("hash does not match", text)
        self.assertIn("Opened demo pack", text)

    def test_the_name_of_an_anonymized_trace_is_no_question(self) -> None:
        win = self.win
        for title, saved in (("own.btf", "trace.btf"), ("Why late?", "Why late?")):
            with self.subTest(title):
                win._tab_widget.setCurrentIndex(0)
                win._ensure_investigation()["title"] = title
                self.open(self.export(anonymize=True))
                self.assertEqual(win._current_investigation()["title"], saved)
                win._open_investigation_notebook()
                self.assertEqual(win._notebook_dlg._question_recorded(), title != "own.btf")
                win._notebook_dlg.close()

    def test_notes_belong_to_the_trace_with_other_names(self) -> None:
        win = self.win

        def stale() -> bool:
            return detect_broken_references(
                win._current_investigation(), trace=win._trace,
                current_identity=trace_identity(win._trace))["stale_trace"]

        inv = win._ensure_investigation()
        self.open(self.export(anonymize=True))
        self.assertNotIn("Alpha", " ".join(win._trace.tasks))
        self.assertFalse(stale())
        self.assertNotIn("own", win._current_investigation()["trace_identity"]["file"])

        # Notes that did not fit before still do not.
        win._tab_widget.setCurrentIndex(0)
        inv["trace_identity"]["hash"] = "0" * 16
        self.open(self.export(anonymize=True))
        self.assertTrue(stale())


if __name__ == "__main__":
    unittest.main()
