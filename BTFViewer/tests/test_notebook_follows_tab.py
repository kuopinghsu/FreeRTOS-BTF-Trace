"""The Investigation Notebook belongs to one trace: with several open, it shows
the one in front and never writes into another."""
from __future__ import annotations

import os
import shutil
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

from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


@unittest.skipUnless(TRACE.is_file(), f"missing {TRACE}")
class NotebookFollowsTabTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        self.rc_path = _RcSettings.RC_PATH
        self.dir = tempfile.mkdtemp(prefix="btf_nb_tab_")
        rc = os.path.join(self.dir, "btf_viewer.rc")
        Path(rc).write_text("[ai]\nbase_url = http://127.0.0.1:9/v1\n", encoding="utf-8")
        _RcSettings.RC_PATH = rc
        self.win = MainWindow()
        self.win.show()
        for name in ("a.btf.gz", "b.btf.gz"):
            path = os.path.join(self.dir, name)
            shutil.copy(TRACE, path)
            self.win._open_file(path)
            end = time.monotonic() + 30
            while (len(self.win._tabs) == 0 or self.win._load_in_progress
                   or self.win._tabs[-1].path != path):
                self.app.processEvents()
                assert time.monotonic() < end, "the trace did not open"
            QTest.qWait(100)
        self.front(0)

    def tearDown(self) -> None:
        destroy_main_window(self.win)
        _RcSettings.RC_PATH = self.rc_path

    def front(self, index: int) -> None:
        self.win._tab_widget.setCurrentIndex(index)
        QTest.qWait(50)

    def marks(self, index: int):
        inv = self.win._tabs[index]._investigation
        return None if inv is None else [b["title"] for b in inv["bookmarks"]]

    def add(self, title: str) -> None:
        self.win._add_finding_to_investigation({"title": title, "rule_id": title})

    def test_it_shows_the_trace_in_front(self) -> None:
        win = self.win
        self.add("one")
        first = win._notebook_dlg
        self.assertIs(first.owner_tab, win._tabs[0])

        # The other trace has no notebook: nothing to show, nothing written.
        self.front(1)
        self.assertIsNone(win._notebook_dlg)
        self.assertIsNone(self.marks(1))
        self.assertIsNone(win._stats_panel._export_investigation)

        # Back again it is there; with its own notebook the other one shows it.
        self.front(0)
        self.assertIs(win._notebook_dlg.owner_tab, win._tabs[0])
        self.front(1)
        self.add("two")
        self.assertIs(win._notebook_dlg.owner_tab, win._tabs[1])
        self.assertEqual((self.marks(0), self.marks(1)), (["one"], ["two"]))
        self.front(0)
        self.assertEqual(win._notebook_dlg.investigation()["bookmarks"][0]["title"], "one")
        self.assertIs(win._stats_panel._export_investigation, win._tabs[0]._investigation)

        # A late edit of the window that was left goes to its own trace.
        left = win._notebook_dlg
        self.front(1)
        left._on_change(dict(left.investigation(), conclusion="mine"))
        self.assertEqual(win._tabs[0]._investigation["conclusion"], "mine")
        self.assertFalse(win._tabs[1]._investigation.get("conclusion"))

        # Closed by the user it stays closed.
        win._notebook_dlg.close()
        self.front(0)
        self.assertIsNone(win._notebook_dlg)

    def test_it_goes_with_its_trace(self) -> None:
        win = self.win
        self.add("one")
        win._close_trace_tab(0)
        self.assertIsNone(win._notebook_dlg)
        self.add("two")
        self.assertIs(win._notebook_dlg.owner_tab, win._tabs[0])
        win._close_trace_tab(0)
        self.assertIsNone(win._notebook_dlg)

    def test_closing_another_tab_keeps_this_one(self) -> None:
        win = self.win
        self.front(1)
        self.add("two")
        shown, dlg = win._tabs[1], win._notebook_dlg
        win._close_trace_tab(0)
        self.assertIs(win._active_tab, shown)
        self.assertIs(win._vm.active_tab, shown.vm)
        self.assertEqual(win._previous_tab_index, 0)
        self.assertIs(win._notebook_dlg, dlg)

    def test_an_addition_reaches_the_open_notebook(self) -> None:
        win = self.win
        win._open_investigation_notebook()
        dlg = win._notebook_dlg
        scene = win._view._scene
        lo, span = win._trace.time_min, win._trace.time_max - win._trace.time_min
        for part in (3, 2):
            scene.add_cursor(lo + span // part)
        win._view.cursors_changed.emit(scene.cursor_times())
        self.add("one")
        win._on_add_region_to_investigation()
        self.assertIs(win._notebook_dlg, dlg)
        # Its next edit keeps both.
        dlg._commit(dict(dlg.investigation(), conclusion="done"))
        self.assertEqual(len(self.marks(0)), 2)
        self.assertEqual(win._tabs[0]._investigation["conclusion"], "done")


if __name__ == "__main__":
    unittest.main()
