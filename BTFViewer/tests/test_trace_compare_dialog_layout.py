"""Desktop Trace Compare: the few-column tables (Summary, Core Utilization, Response,
…) divide the full page width — no dead strip to the right of the last column,
whatever the Δ values are.  The 16-column Migrations table keeps content-width
columns and scrolls horizontally instead.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))
if str(BTF_ROOT / "tests") not in sys.path:
    sys.path.insert(0, str(BTF_ROOT / "tests"))

import tests  # noqa: F401,E402 — applies QT_QPA_PLATFORM=offscreen

from PySide6.QtWidgets import QApplication  # noqa: E402
from PySide6.QtWidgets import QHeaderView  # noqa: E402

from btf_viewer_pkg.stats import _TraceCompareDialog  # noqa: E402
from test_trace_compare import _mini_trace  # noqa: E402


class _Scene:
    def cursor_times(self):
        return []


class _View:
    _scene = _Scene()


class _Tab:
    def __init__(self, trace, path):
        self.trace = trace
        self.path = path
        self.view = _View()


class _FakeWin:
    _ai_enabled = False
    _stats_panel = None

    def __init__(self, tabs):
        self._tabs = tabs

    def _ai_read_settings(self):
        return {}


class TraceCompareColumnFitTest(unittest.TestCase):
    def _dialog(self):
        if QApplication.instance() is None:
            QApplication([])
        tr_ful = _mini_trace(
            {"A[1]": [(0, 100, "Core_0"), (200, 350, "Core_1")],
             "B[2]": [(50, 150, "Core_2")]},
            ticks=(1000, 2000, 3000), time_max=20000)
        tr_less = _mini_trace(
            {"A[1]": [(0, 60, "Core_0"), (120, 300, "Core_3")],
             "C[3]": [(10, 400, "Core_5")]},
            ticks=(), time_max=20000)
        dlg = _TraceCompareDialog(
            win=_FakeWin([_Tab(tr_ful, "tickful.btf"), _Tab(tr_less, "tickless.btf")]))
        self.addCleanup(dlg.deleteLater)
        return dlg

    def test_result_cards_lead_summary_and_keep_zero_warnings_visible(self):
        dlg = self._dialog()
        self.assertIs(dlg._decision.layout().itemAt(0).widget(), dlg._dec_counts)
        self.assertEqual(list(dlg._dec_card_values), ['regressions', 'improvements', 'warnings', 'mover'])
        self.assertEqual(dlg._dec_counts.layout().count(), 4)
        self.assertIs(dlg._dec_card_values['mover'], dlg._dec_largest)
        self.assertFalse(dlg._dec_card_values['warnings'].isHidden())

    def test_time_charts_use_the_unit_of_the_trace(self):
        dlg = self._dialog()
        for tab in dlg._win._tabs:
            tab.trace.time_scale = "us"
        dlg._refresh()
        chart, _ = dlg._paired_charts["execution"]
        rows = {r["label"]: r["a"] for r in chart._rows}
        self.assertEqual(rows["A[1]"], 150)
        for key in ("execution", "blocking", "inter_arrival", "mutex_block"):
            self.assertEqual(dlg._paired_charts[key][0]._value_text(110223), "110.223 ms", key)
        self.assertEqual(dlg._paired_charts["top"][0]._value_text(12.34), "12.3%")
        self.assertEqual(dlg._core_util_chart._value_text(12.34), "12.3%")

    def test_tables_under_a_chart_show_all_rows(self):
        if QApplication.instance() is None:
            QApplication([])
        tr = _mini_trace(
            {f"T{i}[{i}]": [(i * 100, i * 100 + 50, "Core_0"), (i * 100 + 5000, i * 100 + 5050, "Core_0")]
             for i in range(1, 31)}, time_max=20000)
        dlg = _TraceCompareDialog(win=_FakeWin([_Tab(tr, "a.btf"), _Tab(tr, "b.btf")]))
        self.addCleanup(dlg.deleteLater)
        for name in ("_top_table", "_exec_table", "_block_table", "_inter_table"):
            table = getattr(dlg, name)
            self.assertEqual(table.rowCount(), 30, name)
            self.assertGreaterEqual(table.height(), table.verticalHeader().length(), name)
        self.assertLess(dlg._mutex_table.height(), 60)      # no rows, no empty box

    def test_search_still_holds_after_another_trace_was_chosen(self):
        dlg = self._dialog()
        search, _ = dlg._evidence_filters["core_distribution"]
        table = dlg._evidence_tables["core_distribution"]

        def shown():
            return [table.item(r, 0).text() for r in range(table.rowCount())
                    if not table.isRowHidden(r)]

        search.setText("a[")
        self.assertEqual(shown(), ["A[1]"])
        self.assertEqual(table.rowCount(), 3)
        dlg._combo_a.setCurrentIndex(1)                     # now A[1] and C[3]
        self.assertEqual(table.rowCount(), 2)
        self.assertEqual(shown(), ["A[1]"])
        search.setText("c[")
        self.assertEqual(shown(), ["C[3]"])
        dlg._combo_a.setCurrentIndex(0)
        self.assertEqual(shown(), ["C[3]"])
        search.clear()
        self.assertEqual(len(shown()), 3)

    def test_narrow_tables_stretch_columns_wide_table_does_not(self):
        dlg = self._dialog()
        self.assertEqual(
            dlg._summary_table.horizontalHeader().sectionResizeMode(0),
            QHeaderView.ResizeMode.Stretch)
        self.assertTrue(dlg._mig_table.property("compareWideTable"))
        self.assertEqual(
            dlg._mig_table.horizontalHeader().sectionResizeMode(0),
            QHeaderView.ResizeMode.Interactive)

    def test_summary_columns_divide_the_full_width(self):
        dlg = self._dialog()
        dlg.resize(1200, 950)
        dlg.show()
        app = QApplication.instance()
        app.processEvents()
        dlg._combo_a.setCurrentIndex(0)
        for bi in (0, 1, 0):                     # identical, different, back
            dlg._combo_b.setCurrentIndex(bi)
            app.processEvents()
            t = dlg._summary_table
            widths = [t.columnWidth(i) for i in range(t.columnCount())]
            vp_w = t.viewport().width()
            self.assertGreater(vp_w, dlg._pages.widget(0).viewport().width() - 20)
            # All columns together span the viewport (flush right edge) and none
            # is starved so another can absorb the slack.
            self.assertAlmostEqual(sum(widths), vp_w, delta=6)
            self.assertGreater(min(widths), vp_w // len(widths) - 40)
        dlg.close()
        app.processEvents()


if __name__ == "__main__":
    unittest.main()
