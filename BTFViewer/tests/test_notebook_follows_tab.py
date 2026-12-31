"""The Investigation Notebook belongs to one trace: with several open, it shows
the one in front and never writes into another."""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QLabel, QMessageBox  # noqa: E402

from btf_viewer_pkg.investigation_notebook import add_bookmark  # noqa: E402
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

    def test_a_question_being_typed_comes_back(self) -> None:
        win = self.win
        win._open_investigation_notebook()
        win._notebook_dlg._question_edit.setPlainText("Why late?")
        self.front(1)
        win._open_investigation_notebook()
        self.assertEqual(win._notebook_dlg._question_edit.toPlainText(), "")
        self.front(0)
        self.assertEqual(win._notebook_dlg._question_edit.toPlainText(), "Why late?")

        # Closed by the user, and with a question that was saved before.
        win._notebook_dlg._start_or_save_question()
        win._notebook_dlg._select_step("question")
        win._notebook_dlg._edit_question()
        win._notebook_dlg._question_edit.setPlainText("Why so late?")
        win._notebook_dlg.reject()
        self.assertEqual(win._tabs[0]._investigation["title"], "Why late?")
        win._open_investigation_notebook()
        self.assertEqual(win._notebook_dlg._question_edit.toPlainText(), "Why so late?")

        # Saved, there is nothing left to bring back.
        win._notebook_dlg._start_or_save_question()
        win._notebook_dlg.close()
        win._open_investigation_notebook()
        self.assertFalse(win._notebook_dlg._question_editing)
        self.assertEqual(win._notebook_dlg.investigation()["title"], "Why so late?")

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

    def _set_cursors(self, *parts: int) -> tuple:
        view, trace = self.win._view, self.win._trace
        view._scene.clear_cursors()
        for part in parts:
            view._scene.add_cursor(
                trace.time_min + (trace.time_max - trace.time_min) // part)
        view.cursors_changed.emit(view._scene.cursor_times())
        QTest.qWait(400)
        times = sorted(int(t) for t in view._scene.cursor_times())
        return times[0], times[-1]

    def test_the_open_notebook_follows_the_cursors(self) -> None:
        win = self.win
        win._open_investigation_notebook()
        dlg = win._notebook_dlg
        # What is being typed is in no way touched by it.
        dlg._edit_question()
        dlg._question_edit.setPlainText("Why is it")
        self._set_cursors(4, 2)
        dlg.set_context(findings=[], cursor_range=dlg._cursor_range)
        self.assertEqual(dlg._question_edit.toPlainText(), "Why is it")

        dlg._select_step("evidence")
        dlg._open_evidence_form("measurement")
        dlg._ev_draft["title"] = "here"
        lo, hi = self._set_cursors(3, 2)
        dlg._add_evidence_draft()
        self.assertEqual(dlg.investigation()["bookmarks"][0]["refs"][0]["range"],
                         {"start": lo, "end": hi})

    def test_the_open_notebook_follows_the_settings_of_the_ai(self) -> None:
        win = self.win
        win._open_investigation_notebook()
        dlg = win._notebook_dlg
        self.assertTrue(dlg._ai_enabled)
        self.assertTrue(dlg._has_second_trace)
        win._settings.set("ai", "enabled", "false")
        win._sync_ai_menu()
        self.assertFalse(dlg._ai_enabled)
        win._close_trace_tab(1)
        QTest.qWait(300)
        self.assertIs(win._notebook_dlg, dlg)
        self.assertFalse(dlg._has_second_trace)

    def test_an_investigation_of_another_trace_is_marked(self) -> None:
        win = self.win
        self.add("one")
        dlg = win._notebook_dlg
        self.assertFalse(dlg._broken()["stale_trace"])
        ident = dict(dlg.investigation()["trace_identity"], hash="0" * 16)
        dlg._commit(dict(dlg.investigation(), trace_identity=ident))
        dlg._select_step("conclusion")
        self.assertTrue(any("different trace" in label.text()
                            for label in dlg._main_host.findChildren(QLabel)))
        # A new one is about the trace that is open.
        with mock.patch("btf_viewer_pkg.mainwindow.QMessageBox.question",
                        return_value=QMessageBox.StandardButton.Yes):
            dlg._start_new_investigation()
        self.assertFalse(dlg._broken()["stale_trace"])

    def test_it_shows_the_active_filter(self) -> None:
        win = self.win
        core = win._trace.core_names[0]
        win._on_legend_core_filter([core])
        win._open_investigation_notebook()
        chip = win._notebook_dlg._ctx_filters_chip
        self.assertEqual(chip.text(), win._active_filter_summary_label())
        # The notebook does not block the window: the filter can change behind it.
        win._clear_core_filter()
        self.assertEqual(chip.text(), "None")
        win._on_legend_core_filter([core])
        self.assertIn("Core: 1 of", chip.text())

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

    def test_undo_takes_back_only_the_addition(self) -> None:
        win = self.win
        win._open_investigation_notebook()
        dlg = win._notebook_dlg
        for title in ("typed 1", "typed 2"):
            dlg._commit(add_bookmark(dlg.investigation(), type="observation", title=title))
        self.add("finding")
        self.assertEqual(self.marks(0), ["typed 1", "typed 2", "finding"])
        dlg._undo()
        self.assertEqual(self.marks(0), ["typed 1", "typed 2"])
        dlg._undo()
        self.assertEqual(self.marks(0), ["typed 1"])

    def test_a_late_answer_stays_out_of_the_other_notebook(self) -> None:
        win, panel = self.win, self.win._ai_panel
        self.front(1)
        self.add("two")
        win._notebook_dlg.close()
        self.front(0)
        self.add("one")
        with mock.patch.object(panel, "ask_notebook"):
            win._notebook_collaborate("gather_evidence", {"header": {"title": "one"}})
            QTest.qWait(20)
        answer = '{"schema": "btf-viewer-nb-proposal/1", "operations": []}'
        # The notebook is closed, but its trace still in front.
        win._notebook_dlg.close()
        with mock.patch.object(panel, "_notebook_proposal_sink") as sink:
            panel._maybe_emit_notebook_proposal(answer)
            sink.assert_called_once()
        self.front(1)
        panel._maybe_emit_notebook_proposal(answer)
        self.assertIsNone(win._notebook_dlg)
        self.assertIsNone(panel._nb_collab)

    def _evidence_package(self) -> dict:
        path = os.path.join(self.dir, "evidence.json")
        with mock.patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                        return_value=(path, "")):
            self.win._notebook_evidence_package("why")
        return json.loads(Path(path).read_text(encoding="utf-8"))

    def test_the_evidence_package_has_the_scope_of_its_findings(self) -> None:
        win = self.win
        lo, hi = self._set_cursors(4, 2)
        package = self._evidence_package()
        self.assertEqual((package["scope"], package["analysis_range"]), ("Full trace", None))
        win._stats_panel._scope_cb.setChecked(True)
        QTest.qWait(50)
        package = self._evidence_package()
        self.assertEqual((package["scope"], package["analysis_range"]),
                         ("C1–C2", {"start": lo, "end": hi}))

    def test_the_evidence_package_names_the_tasks(self) -> None:
        package = self._evidence_package()
        self.assertIn("Runner[1]", package["entities"])
        self.assertFalse([e for e in package["entities"] if "\x00" in e])


if __name__ == "__main__":
    unittest.main()
