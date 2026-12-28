"""Statistics and Trace Compare tables open as filled, worst first where ranked."""
from __future__ import annotations

import inspect
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QPoint, Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QTableWidget  # noqa: E402

from btf_viewer_pkg import stats  # noqa: E402
from btf_viewer_pkg.cli import _cli_load_trace  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-4cores.btf.gz"


def _pump(done, seconds: float = 30) -> None:
    end = time.monotonic() + seconds
    while not done():
        if time.monotonic() > end:
            raise AssertionError("timed out")
        QApplication.processEvents()


class StatsTableOrderTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        rc = stats._RcSettings
        cls.rc_path = rc.RC_PATH
        rc.RC_PATH = os.path.join(tempfile.mkdtemp(prefix="btf_order_"), "btf_viewer.rc")
        cls.win = MainWindow()
        cls.win.show()
        cls.win._open_file(str(TRACE))
        _pump(lambda: cls.win._trace is not None and not cls.win._load_in_progress)
        cls.panel = cls.win._stats_panel
        cls.panel.set_analysis_settings(5.0, {"Runner": 50_000})
        cls.panel._expand_all_sections()
        _pump(lambda: not cls.panel._pending_sections and not cls.panel._deferred_sections)
        for section in list(cls.panel._section_bodies):
            cls.panel._ensure_section_body(section)
        QApplication.processEvents()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.win.close()
        cls.win.deleteLater()
        QApplication.processEvents()
        stats._RcSettings.RC_PATH = cls.rc_path

    def tables(self, section: str) -> list:
        return self.panel._section_bodies[section].findChildren(QTableWidget)

    @staticmethod
    def column(table: QTableWidget, name: str) -> list:
        heads = [table.horizontalHeaderItem(c).text() for c in range(table.columnCount())]
        col = heads.index(name)
        return [table.item(r, col)._sort_key for r in range(table.rowCount())]

    def test_no_table_opens_sorted_by_a_column(self) -> None:
        seen = 0
        for section in self.panel._section_bodies:
            for table in self.tables(section):
                if table.isSortingEnabled():
                    seen += 1
                    self.assertEqual(table.horizontalHeader().sortIndicatorSection(), -1, section)
        self.assertGreater(seen, 35)

    def test_ranked_tables_open_with_the_worst_first(self) -> None:
        slices, cpu = self.tables("deadline")
        for table, name in ((slices, "Duration"), (cpu, "CPU %"), (self.tables("exec")[0], "CPU%"),
                            (self.tables("migrations")[0], "Migr"), (self.tables("core_pairs")[0], "Count")):
            keys = self.column(table, name)
            self.assertGreater(len(set(keys)), 1, name)
            self.assertEqual(keys, sorted(keys, reverse=True), name)

    def test_a_header_sorts_up_first_and_then_down(self) -> None:
        table = self.tables("idle")[0]
        header = table.horizontalHeader()
        self.addCleanup(header.setSortIndicator, -1, Qt.SortOrder.AscendingOrder)
        at = QPoint(header.sectionViewportPosition(0) + 12, header.height() // 2)
        cores = sorted(self.column(table, "Core"))
        for want in (cores, cores[::-1]):
            QTest.mouseClick(header.viewport(), Qt.MouseButton.LeftButton, pos=at)
            self.assertEqual(self.column(table, "Core"), want)

    def test_every_table_is_opened_the_same_way(self) -> None:
        self.assertNotIn("setSortingEnabled(True)", inspect.getsource(stats._StatsPanel))


class _Tab:
    def __init__(self, path: Path) -> None:
        self.trace, error = _cli_load_trace(str(path))
        assert self.trace is not None, error
        self.path = str(path)
        self.view = SimpleNamespace(_scene=SimpleNamespace(cursor_times=list))


class _Win:
    _ai_enabled = False
    _stats_panel = None

    def __init__(self, tabs: list) -> None:
        self._tabs = tabs

    def _ai_read_settings(self) -> dict:
        return {}


class CompareTableOrderTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])
        tabs = [_Tab(TRACE.with_name("example-2cores.btf.gz")), _Tab(TRACE)]
        cls.dlg = stats._TraceCompareDialog(win=_Win(tabs))

    @classmethod
    def tearDownClass(cls) -> None:
        cls.dlg.deleteLater()
        QApplication.processEvents()

    @staticmethod
    def rows(table: QTableWidget) -> list:
        return [[table.item(r, c).text() for c in range(table.columnCount())]
                for r in range(table.rowCount())]

    def test_every_table_opens_as_filled(self) -> None:
        dlg = self.dlg
        filled = dlg._tables_for_export()
        tables = {
            "summary": dlg._summary_table, "top": dlg._top_table, "core_util": dlg._core_util_table,
            "execution": dlg._exec_table, "blocking": dlg._block_table,
            "inter_arrival": dlg._inter_table, "preemption": dlg._preempt_table,
            "sync": dlg._sync_table, "response": dlg._response_table,
            "mutex_block": dlg._mutex_table, "trends": dlg._trends_table,
        }
        for key, table in tables.items():
            self.assertGreater(table.rowCount(), 1, key)
            self.assertEqual(self.rows(table), [[str(c) for c in row] for row in filled[key]], key)
        for table in dlg._all_tables:
            self.assertEqual(table.horizontalHeader().sortIndicatorSection(), -1)
        most = [max(int(r[1]), int(r[2])) for r in self.rows(dlg._preempt_table)]
        self.assertEqual(most, sorted(most, reverse=True))

    def test_the_migrations_follow_their_sort_menu(self) -> None:
        menu, table = self.dlg._mig_sort, self.dlg._mig_table
        self.addCleanup(menu.setCurrentIndex, menu.currentIndex())
        for how in ("abs", "rel"):
            menu.setCurrentIndex(menu.findData(how))
            shown = stats.filter_compare_migration_rows(self.dlg._mig_all_rows, sort_by=how)["rows"]
            self.assertEqual(self.rows(table), [[str(c) for c in row] for row in shown], how)

    def test_a_chosen_column_stays_when_the_traces_change(self) -> None:
        header = self.dlg._top_table.horizontalHeader()
        self.addCleanup(self.dlg._refresh)
        self.addCleanup(header.setSortIndicator, -1, Qt.SortOrder.AscendingOrder)
        header.setSortIndicator(0, Qt.SortOrder.AscendingOrder)
        self.dlg._refresh()
        names = [r[0].lower() for r in self.rows(self.dlg._top_table)]
        self.assertEqual(names, sorted(names))

    def test_every_table_is_opened_the_same_way(self) -> None:
        self.assertNotIn("setSortingEnabled(True)", inspect.getsource(stats._TraceCompareDialog))


if __name__ == "__main__":
    unittest.main()
