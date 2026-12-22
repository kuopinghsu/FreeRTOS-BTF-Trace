#!/usr/bin/env python3
"""Timeline incident markers in the real window (Settings ▸ Display)."""
from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
_ROOT = Path(__file__).resolve().parents[1]
if str(_ROOT) not in sys.path:
    sys.path.insert(0, str(_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACE = _ROOT.parent / "tracedata" / "example-2cores.btf.gz"


class IncidentMarkerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        if not TRACE.is_file():
            self.skipTest(f"missing {TRACE}")
        rc = os.path.join(tempfile.mkdtemp(prefix="btf_marks_"), "btf_viewer.rc")
        Path(rc).write_text("[view]\nshow_incident_overlay=true\n", encoding="utf-8")
        self.addCleanup(setattr, _RcSettings, "RC_PATH", _RcSettings.RC_PATH)
        _RcSettings.RC_PATH = rc
        self.win = MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.win._open_file(str(TRACE))
        deadline = time.monotonic() + 30
        while self.win._load_in_progress or not self.win._tabs:
            self._app.processEvents()
            self.assertLess(time.monotonic(), deadline, "the trace did not open")
        self.settle()

    def settle(self) -> None:
        for _ in range(5):
            self._app.processEvents()

    def marks(self) -> list:
        return list(self.win._view._scene._finding_overlay_ns)

    def place_cursors(self, *shares: float) -> None:
        trace, scene = self.win._trace, self.win._view._scene
        scene.clear_cursors()
        for share in shares:
            scene.add_cursor(int(trace.time_min + (trace.time_max - trace.time_min) * share))
        self.win._view.cursors_changed.emit(scene.cursor_times())
        self.settle()

    def test_markers_show_as_soon_as_the_trace_is_open(self) -> None:
        # The longest slice and the most-blocked task's longest gap, as the
        # findings quote them, then the rows of Statistics ▸ Timeline Anomalies.
        text = " ".join(f["text"] for f in self.win._stats_panel.build_analysis_findings()[0])
        self.assertEqual(self.marks(), self.win._stats_panel.incident_times())
        events = self.win._stats_panel._ux_events(self.win._trace)
        for kind, t in zip(("exec", "block"), self.marks()):
            durations = [e["duration"] for e in events if e["kind"] == kind and e["jump_ns"] == t]
            self.assertTrue(
                any(f"Max {d / 1000:.3f} ms" in text for d in durations), (kind, t, durations))
        self.assertLess(len(self.marks()), 20)

    def test_markers_follow_the_statistics_range(self) -> None:
        whole = self.marks()
        self.place_cursors(0.4, 0.6)
        lo, hi = sorted(self.win._view._scene.cursor_times())
        self.win._stats_panel._scope_cb.setChecked(True)
        self.settle()
        part = self.marks()
        self.assertTrue(part)
        self.assertNotEqual(part, whole)
        self.assertEqual([t for t in part if not lo <= t <= hi], [])

        self.place_cursors(0.7, 0.9)
        self.assertNotEqual(self.marks(), part)
        self.assertEqual(self.marks(), self.win._stats_panel.incident_times())

        # Not worked out again for every step of a drag.
        part = self.marks()
        self.win._view._dragging_cursor_idx = 0
        self.place_cursors(0.2, 0.5)
        self.assertEqual(self.marks(), part)
        self.win._view._dragging_cursor_idx = -1
        self.place_cursors(0.2, 0.5)
        self.assertNotEqual(self.marks(), part)

        self.place_cursors()
        self.assertEqual(self.marks(), whole)

    def test_a_new_deadline_adds_its_misses(self) -> None:
        panel = self.win._stats_panel
        before = self.marks()
        panel.set_analysis_settings(0.0, {"Runner[1]": 1})
        self.settle()
        by_id = self.marks()
        self.assertEqual(by_id, panel.incident_times())
        self.assertNotEqual(by_id, before)
        panel.set_analysis_settings(0.0, {"Runner": 1})
        self.settle()
        self.assertEqual(self.marks(), by_id)

    def test_a_deadline_in_ms_finds_its_misses_in_a_trace_in_us(self) -> None:
        panel = self.win._stats_panel

        def report() -> str:
            path = os.path.join(tempfile.mkdtemp(prefix="btf_marks_"), "stats.csv")
            panel.write_statistics_csv_report(path)
            text = Path(path).read_text(encoding="utf-8")
            return text[text.index("Timeline Anomalies"):].split("\n\n")[0].replace("\r", "")

        self.assertNotIn("deadline miss", report())
        panel.set_analysis_settings(0.0, {"Runner[1]": 100_000_000})
        self.assertNotIn("deadline miss", report())
        panel.set_analysis_settings(0.0, {"Runner[1]": 20_000_000})
        rows = report()
        self.assertIn("deadline miss (60.561 ms > 20.000 ms)", rows)
        self.assertIn("deadline miss (40.570 ms > 20.000 ms)", rows)
        self.assertIn("within 1 ms", rows)

    def test_show_on_timeline_goes_to_the_markers_of_the_findings(self) -> None:
        win, trace = self.win, self.win._trace
        marks = self.marks()
        findings = {f["id"]: f for f in win._stats_panel.build_analysis_findings()[0]}
        for fid, mark in zip(("exec_max", "blocking", "wcet_anomaly"), marks):
            win._view._scene.clear_cursors()
            win._show_finding_evidence(findings[fid])
            self.assertEqual(win._view._scene.cursor_times(), [mark], fid)
            said = win.statusBar().currentMessage()
            self.assertIn("Longest", said)
            self.assertIn(f"{mark / 1e6:.3f} s", said)
        win._view._scene.clear_cursors()
        win._show_finding_evidence(findings["load_balance_ok"])
        self.assertEqual(win._view._scene.cursor_times(), [])
        self.assertIn("No locatable", win.statusBar().currentMessage())
        self.assertEqual(trace.time_scale, "us")

    def test_the_setting_turns_them_off(self) -> None:
        self.win._vm.settings._model.show_incident_overlay = False
        self.win._refresh_finding_overlays()
        self.assertEqual(self.marks(), [])


if __name__ == "__main__":
    unittest.main()
