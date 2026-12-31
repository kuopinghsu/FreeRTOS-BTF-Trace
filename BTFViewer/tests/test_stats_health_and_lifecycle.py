"""Statistics: jump to a TICK gap, sort Task Lifecycle by value, and what the
report says about a critical tick, the active filter and hidden categories."""
from __future__ import annotations

import csv
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import Qt  # noqa: E402
from PySide6.QtWidgets import QApplication, QTableWidget  # noqa: E402

from btf_viewer_pkg import stats  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf, _tick_health_report  # noqa: E402
from btf_viewer_pkg.stats import _StatsPanel  # noqa: E402

_MS = 1_000_000  # the trace is in ns
_GAPS = (3000 * _MS, 3100 * _MS)  # after more ns than fit into 32 bits
_RUNS = {"Two": 2, "Ten": 10, "Hundred": 100}


def _trace_text() -> str:
    rows = [(t * _MS, f"{t * _MS},Core_0,0,STI,TICK,0,trigger,")
            for t in [*range(2990, 3001), 3003, *range(3004, 3101), *range(3130, 3140)]]
    start = 2990 * _MS
    for i, (name, runs) in enumerate(_RUNS.items(), 1):
        for k in range(runs):
            t = start + (k * 3 + i) * 100_000
            rows.append((t, f"{t},Core_0,0,T,[0/{i}]{name},0,resume,"))
            rows.append((t + 90_000, f"{t + 90_000},Core_0,0,T,[0/{i}]{name},0,preempt,"))
        # Deleted after 900 us, 1 ms and 1.1 ms: as text "1..." is before "9...".
        t = start + (8 + i) * 100_000
        rows.append((t, f"{t},Core_0,0,STI,task,0,trigger,delete {name}[{i}]"))
    return "#version 1.0.0\n#timeScale ns\n" + "".join(r[1] + "\n" for r in sorted(rows))


class StatsHealthAndLifecycleTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.tmp = Path(tmp.name)
        path = cls.tmp / "t.btf"
        path.write_text(_trace_text(), encoding="utf-8")
        cls.trace = _parse_btf(str(path))

    def setUp(self) -> None:
        self.panel = _StatsPanel()
        self.addCleanup(self.panel.deleteLater)
        self.panel.rebuild(self.trace)
        self.app.processEvents()

    def table(self, section: str) -> QTableWidget:
        self.panel._set_section_collapsed(section, False)
        return self.panel._section_bodies[section].findChild(QTableWidget)

    def test_click_on_a_tick_gap_jumps_there(self) -> None:
        table = self.table("health")
        self.assertEqual(table.rowCount(), 2)
        jumps = []
        self.panel.segment_jump.connect(jumps.append)
        table.sortItems(2, Qt.SortOrder.DescendingOrder)  # the longest gap first
        for row, col in ((0, 0), (1, 3)):
            table.cellClicked.emit(row, col)
        self.assertEqual(jumps, [_GAPS[1], _GAPS[0]])

    def test_lifecycle_sorts_by_value(self) -> None:
        table = self.table("lifecycle")
        heads = [table.horizontalHeaderItem(c).text() for c in range(table.columnCount())]
        for name in ("Deleted", "Alive", "Events", "Runs"):
            for order in (Qt.SortOrder.AscendingOrder, Qt.SortOrder.DescendingOrder):
                with self.subTest(column=name, order=order):
                    col = heads.index(name)
                    table.sortItems(col, order)
                    keys = [table.item(r, col)._sort_key for r in range(table.rowCount())]
                    self.assertTrue(all(isinstance(k, (int, float)) for k in keys), keys)
                    self.assertEqual(keys, sorted(
                        keys, reverse=order == Qt.SortOrder.DescendingOrder))
        table.sortItems(heads.index("Runs"), Qt.SortOrder.AscendingOrder)
        self.assertEqual(
            [table.item(r, heads.index("Runs")).text() for r in range(3)], ["2", "10", "100"])

    def _tick_shown(self) -> tuple:
        findings, _ = self.panel.build_analysis_findings()
        tick = next(f for f in findings if f["id"] == "tick_health")
        self.assertEqual(tick["title"], "Trace Health (TICK) = CRITICAL")
        page = self.panel.write_statistics_html_report(None, return_html=True)
        card = re.search(r'class="kpi (\w+)">\s*<div class="k">Tick health</div>', page)
        verdict = re.search(r'class="report-verdict (\w+)', page)
        return tick["severity"], card.group(1), verdict.group(1), tick["text"]

    def test_long_gaps_of_a_tickless_trace_are_no_error(self) -> None:
        *kinds, text = self._tick_shown()
        self.assertEqual(kinds, ["warning", "warn", "warn"])
        self.assertIn("Mode=TICKLESS", text)
        self.assertIn("normal while a tickless system idles", text)

    def test_critical_tick_is_an_error(self) -> None:
        def report(*args) -> dict:
            return {**_tick_health_report(*args), "is_tickless": False}
        with mock.patch.object(stats, "_tick_health_report", report):
            *kinds, text = self._tick_shown()
        self.assertEqual(kinds, ["error", "error", "error"])
        self.assertTrue(text.endswith("Investigate large TICK gaps and long slices."), text)

    def test_report_names_the_filter_while_another_tab_is_in_front(self) -> None:
        self.panel.set_active_filter_label("Ten[2]")
        self.assertFalse(self.panel._filter_label.isVisible())
        page = self.panel.write_statistics_html_report(None, return_html=True)
        self.assertRegex(page, r"<th>[^<]*Filters?[^<]*</th><td>Ten\[2\]</td>")
        self.assertEqual(self._csv_filter(), "Ten[2]")
        self.panel.set_active_filter_label(None)
        self.assertEqual(self._csv_filter(), "None")

    def _csv_filter(self) -> str:
        path = self.tmp / "o.csv"
        self.panel.write_statistics_csv_report(str(path))
        with open(path, newline="", encoding="utf-8-sig") as fh:
            return next(row[1] for row in csv.reader(fh) if row and row[0] == "Filters")

    def test_jump_shows_the_category_that_a_pill_hides(self) -> None:
        self.panel._cat_pills["TIMING"].setChecked(False)
        self.assertTrue(self.panel._section_header_rows["response"].isHidden())
        self.panel.scroll_to_section("response")
        self.assertTrue(self.panel._cat_pills["TIMING"].isChecked())
        self.assertFalse(self.panel._section_header_rows["response"].isHidden())
        self.assertFalse(self.panel._section_bodies["response"].isHidden())


if __name__ == "__main__":
    unittest.main()
