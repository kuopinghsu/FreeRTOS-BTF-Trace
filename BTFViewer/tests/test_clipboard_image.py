"""Copying an image: only tools that offer it as an image may be used."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtGui import QPixmap  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg import timeline_util as T  # noqa: E402


class ClipboardImageTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def test_xsel_is_not_used(self) -> None:
        pixmap = QPixmap(4, 4)
        pixmap.fill()
        # The clipboard is a mock, so that the test leaves the real one alone.
        with mock.patch.object(T, "_is_wsl", return_value=False), \
                mock.patch.object(T.shutil, "which", lambda tool: tool if tool == "xsel" else None), \
                mock.patch.object(T.subprocess, "Popen") as popen, \
                mock.patch.object(T, "QApplication") as qapp:
            popen.return_value.returncode = 0
            self.assertIsNone(T._copy_pixmap_to_clipboard(pixmap))
        popen.assert_not_called()
        qapp.clipboard.return_value.setPixmap.assert_called_once()

    def test_powershell_gets_the_path_in_the_script(self) -> None:
        path = "\\\\wsl.localhost\\Ubuntu\\tmp\\it's.png"
        with mock.patch.object(T.shutil, "which", return_value="powershell.exe"), \
                mock.patch.object(T.subprocess, "check_output", return_value=path + "\n"), \
                mock.patch.object(T.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=0, stderr="")) as run:
            self.assertTrue(T._copy_png_to_windows_clipboard(b"png"))
        args = run.call_args[0][0]
        self.assertEqual(args.index("-Command"), len(args) - 2)
        self.assertIn("FromFile('" + path.replace("'", "''") + "')", args[-1])
        self.assertNotIn("$args", args[-1])


if __name__ == "__main__":
    unittest.main()
