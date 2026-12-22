"""The Core Migrations header tips name the windows the counts really use.

The ping-pong and STI windows are counted in trace units, so on a trace
recorded in microseconds they are a thousand times longer than on one
recorded in nanoseconds. The tips used to say "1 µs" and "±500 ns" on both.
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

from PySide6.QtWidgets import QApplication, QTableWidget  # noqa: E402

from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.stats import _StatsPanel  # noqa: E402

_ROWS = """\
100,Core_0,0,T,PP[1],0,resume,
300,Core_0,0,T,PP[1],0,preempt,
400,Core_1,0,T,PP[1],0,resume,
600,Core_1,0,T,PP[1],0,preempt,
700,Core_0,0,T,PP[1],0,resume,
900,Core_0,0,T,PP[1],0,preempt,
"""


class CoreMigrationTipTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def _tips(self, scale: str) -> list:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "t.btf"
            path.write_text(f"#version 2.2.0\n#timeScale {scale}\n{_ROWS}", encoding="utf-8")
            trace = _parse_btf(str(path))
        panel = _StatsPanel()
        self.addCleanup(panel.deleteLater)
        panel.rebuild(trace)
        panel._set_section_collapsed("migrations", False)
        self.app.processEvents()
        for tbl in panel.findChildren(QTableWidget):
            heads = [tbl.horizontalHeaderItem(c) for c in range(tbl.columnCount())]
            names = [h.text() if h else "" for h in heads]
            if any(n.startswith("Ping") for n in names):
                return [h.toolTip() for h in heads if h.text().startswith(("Ping", "STI"))]
        self.fail("no Core Migrations table")

    def test_nanosecond_trace(self) -> None:
        self.assertEqual(self._tips("ns"), [
            "Ping-pong migrations (A→B→A within 1 µs)",
            "Migrations with an STI event within ±500 ns",
        ])

    def test_microsecond_trace(self) -> None:
        self.assertEqual(self._tips("us"), [
            "Ping-pong migrations (A→B→A within 1 ms)",
            "Migrations with an STI event within ±500 µs",
        ])


if __name__ == "__main__":
    unittest.main()
