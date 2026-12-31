"""The temporary copies of traces from opened packages (``.btfw``)."""
from __future__ import annotations

import os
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

import tests  # noqa: E402,F401  (a settings file of its own)

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import staged_traces as st  # noqa: E402
from btf_viewer_pkg import workspace  # noqa: E402

_TRACE = "#version 2.2.0\n#timeScale us\n1,Core_0,0,T,A[1],0,resume,\n9,Core_0,0,T,A[1],0,preempt,\n"


class StageTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        patch = mock.patch.object(tempfile, "tempdir", tmp.name)
        patch.start()
        self.addCleanup(patch.stop)
        self.addCleanup(st._stages_in_use.clear)
        self.rc = str(self.tmp / "a.rc")
        self.package = self.tmp / "case.btfw"
        self.package.write_bytes(b"x")

    def stage(self, rc: str = "") -> str:
        path = os.path.join(st.new_stage(rc or self.rc, str(self.package)), "t.btf")
        Path(path).write_text(_TRACE, encoding="utf-8")
        return path

    def as_another_program(self):
        """What a second running copy of the app sees and writes."""
        return mock.patch.multiple(st, _STAGE_USE_NAME=".use-other", _stages_in_use=set())

    def test_goes_when_the_tab_closes(self) -> None:
        path = self.stage()
        self.assertEqual(st.stage_package(path), str(self.package))
        st.leave_stage(path, self.rc)
        self.assertFalse(os.path.exists(os.path.dirname(path)))

    def test_stays_while_another_window_uses_it(self) -> None:
        path = self.stage()
        with self.as_another_program():
            st.use_stage(path)
        st.leave_stage(path, self.rc)
        self.assertTrue(os.path.isfile(path))
        self.assertEqual(st.clean_stages(self.rc, []), [])
        # It crashed, long ago.
        old = time.time() - 8 * 24 * 3600
        os.utime(Path(path).with_name(".use-other"), (old, old))
        self.assertEqual(st.clean_stages(self.rc, []), [os.path.dirname(path)])

    def test_stays_while_the_program_runs_for_weeks(self) -> None:
        path = self.stage()
        old = time.time() - 8 * 24 * 3600
        folder = os.path.dirname(path)
        own = os.path.join(folder, st._STAGE_USE_NAME)
        os.utime(own, (old, old))
        with self.as_another_program():
            self.assertEqual(st.clean_stages(self.rc, []), [])
            self.assertTrue(os.path.isfile(path))
            # The program with this number has ended.
            ended = subprocess.Popen([sys.executable, "-c", ""])
            ended.wait()
            mark = os.path.join(folder, f"{st._STAGE_USE_PREFIX}{ended.pid}-0")
            os.rename(own, mark)
            self.assertEqual(st.clean_stages(self.rc, []), [folder])

    def test_the_end_keeps_what_the_next_start_opens(self) -> None:
        kept, gone = self.stage(), self.stage()
        st.leave_all_stages(self.rc, [kept])
        self.assertEqual((os.path.isfile(kept), os.path.isfile(gone)), (True, False))
        self.assertEqual(st.clean_stages(self.rc, [kept]), [])
        self.assertTrue(os.path.isfile(kept))
        self.assertEqual(st.clean_stages(self.rc, []), [os.path.dirname(kept)])

    def test_leaves_the_folders_of_others_alone(self) -> None:
        theirs = self.stage(str(self.tmp / "b.rc"))
        st._stages_in_use.clear()
        os.unlink(os.path.join(os.path.dirname(theirs), st._STAGE_USE_NAME))
        earlier = self.tmp / "btfw_old"
        earlier.mkdir()
        (earlier / "t.btf").write_text(_TRACE, encoding="utf-8")
        self.assertEqual(st.clean_stages(self.rc, []), [])
        for path in (str(earlier / "t.btf"), str(self.tmp / "data" / "t.btf"), ""):
            st.use_stage(path)
            st.leave_stage(path, self.rc)
            self.assertIsNone(st.stage_package(path))
        self.assertTrue(os.path.isfile(theirs) and (earlier / "t.btf").is_file())


class WindowTests(unittest.TestCase):
    def test_open_and_close_a_package(self) -> None:
        from PySide6.QtWidgets import QApplication
        from btf_viewer_pkg.mainwindow import MainWindow
        app = QApplication.instance() or QApplication([])
        with tempfile.TemporaryDirectory() as td, mock.patch.object(tempfile, "tempdir", td):
            package = os.path.join(td, "case.btfw")
            workspace.save_workspace(package, trace_bytes=_TRACE.encode(), trace_name="t.btf")
            win = MainWindow()
            try:
                win._open_file(package)
                end = time.time() + 30
                while not win._tabs and time.time() < end:
                    app.processEvents()
                (tab,) = win._tabs
                folder = os.path.dirname(tab.path)
                self.assertTrue(os.path.basename(folder).startswith("btfw_"))
                self.assertEqual(win._recent_entries()[0]["path"], package)
                win._close_trace_tab(0)
                self.assertFalse(os.path.exists(folder))
            finally:
                win.close()


class SizeTests(unittest.TestCase):
    def test_too_large_to_open_again(self) -> None:
        with tempfile.TemporaryDirectory() as td, \
                mock.patch.object(workspace, "MAX_UNCOMPRESSED_BYTES", 3 * 2 ** 20):
            path = os.path.join(td, "w.btfw")
            with self.assertRaisesRegex(ValueError, r"would hold 5 MB, and no more than 3 MB"):
                workspace.save_workspace(path, trace_bytes=b"x" * (4 * 2 ** 20 + 1))
            self.assertEqual(os.listdir(td), [])
            workspace.save_workspace(path, trace_bytes=os.urandom(2 ** 20))
            workspace.open_workspace(path)


if __name__ == "__main__":
    unittest.main()
