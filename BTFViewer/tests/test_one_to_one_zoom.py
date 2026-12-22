"""The "1:1 zoom level" setting is in ns/px and is kept when traces open,
whatever their time unit."""
from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QTimer  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402


def _trace(unit: str) -> str:
    rows = ["#version 2.2.0", "#creator FreeRTOS trace", f"#timeScale {unit}"]
    for i in range(200):
        name = f"[0/{i % 2 + 1}]T{i % 2 + 1}"
        rows += [f"{i * 1000},Core_0,0,T,{name},0,resume",
                 f"{i * 1000 + 900},Core_0,0,T,{name},0,preempt"]
    return "\n".join(rows) + "\n"


class OneToOneZoomTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        self.rc_path = _RcSettings.RC_PATH
        self.dir = tempfile.mkdtemp(prefix="btf_1to1_")
        self.rc = Path(self.dir, "btf_viewer.rc")
        _RcSettings.RC_PATH = str(self.rc)
        self.win = None

    def tearDown(self) -> None:
        if self.win is not None:
            destroy_main_window(self.win)
        _RcSettings.RC_PATH = self.rc_path

    def start(self, level: str) -> None:
        self.rc.write_text(
            f"[view]\ntimescale_per_px_default = {level}\n"
            "[ai]\nbase_url = http://127.0.0.1:9/v1\n", encoding="utf-8")
        self.win = MainWindow()
        self.win.show()

    def open(self, unit: str) -> None:
        path = Path(self.dir, f"{unit}.btf")
        path.write_text(_trace(unit), encoding="utf-8")
        self.win._open_file(str(path))
        end = time.monotonic() + 30
        while (not self.win._tabs or self.win._load_in_progress
               or self.win._tabs[-1].path != str(path)):
            self.app.processEvents()
            assert time.monotonic() < end, "the trace did not open"
        QTest.qWait(100)

    def settings(self, change) -> str:
        """Open Settings, apply *change*, press OK; the box's text at first."""
        seen = []

        def go() -> None:
            dlg = self.app.activeModalWidget()
            seen.append(dlg._timescale_per_px_spin.text())
            change(dlg)
            QTest.qWait(50)   # the live preview comes in the next event turn
            dlg.accept()

        QTimer.singleShot(200, go)
        self.win._open_settings("Layout")
        return seen[0]

    def limits(self) -> list:
        return [t.view._scene._timescale_per_px_default for t in self.win._tabs]

    def test_kept_in_every_trace(self) -> None:
        self.start("10.0")
        self.open("ns")
        self.open("us")
        self.assertEqual(self.limits(), [10.0, 0.01])
        self.assertEqual(self.win._act_zoom_1to1.toolTip(), "Zoom to 10.0 ns/pixel")
        # Another setting leaves it alone.
        text = self.settings(lambda d: d._row_height_spin.setValue(30))
        self.assertEqual(text, "10.0 ns/px")
        self.assertEqual(self.limits(), [10.0, 0.01])
        self.settings(lambda d: d._timescale_per_px_spin.setValue(4))
        self.assertEqual(self.limits(), [4.0, 0.004])
        self.win._view.zoom_1to1()
        self.assertEqual(self.win._view._scene.timescale_per_px, 0.004)
        self.assertIn("timescale_per_px_default = 4.0", self.rc.read_text(encoding="utf-8"))

    def test_value_saved_in_trace_units(self) -> None:
        """Older versions wrote 0.002 after a trace in microseconds."""
        self.start("0.002")
        self.assertEqual(self.win._timescale_per_px_default_val, 2.0)


if __name__ == "__main__":
    unittest.main()
