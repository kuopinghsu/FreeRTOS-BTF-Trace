"""Investigation Notebook: a wrong file must not replace what the user has, and
what was selected goes with the evidence it belongs to."""
from __future__ import annotations

import json
import os
import sys
import tempfile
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

from PySide6.QtCore import Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

import btf_viewer_pkg.mainwindow as mw  # noqa: E402
from btf_viewer_pkg.investigation_notebook import (  # noqa: E402
    add_bookmark,
    dump_investigation,
    new_investigation,
    parse_investigation_file,
    set_conclusion,
)
from tests import destroy_qt_widget  # noqa: E402


def _notebook(title: str, *evidence: str) -> dict:
    inv = new_investigation(title=title)
    for text in evidence:
        inv = add_bookmark(inv, type="supporting", title=text)
    return inv


class ParseInvestigationFileTests(unittest.TestCase):
    def test_exports_are_read(self) -> None:
        inv = set_conclusion(_notebook("Mine", "E one"), "done")
        text = dump_investigation(inv)
        old = json.dumps({**json.loads(text), "schema": "btf-viewer-investigation/1"})
        by_hand = json.dumps({"title": "Mine", "bookmarks": [
            {"type": "supporting", "title": "E one"}]})
        for name, data in (("export", text), ("byte order mark", "\ufeff" + text),
                           ("schema 1", old), ("no schema", by_hand)):
            with self.subTest(name):
                got = parse_investigation_file(data)
                self.assertEqual(got["title"], "Mine")
                self.assertEqual([b["title"] for b in got["bookmarks"]], ["E one"])

    def test_other_files_are_refused(self) -> None:
        text = dump_investigation(_notebook("Mine", "E one"))
        for name, data in (
                ("text", "not json at all"), ("empty", ""), ("cut off", text[:len(text) // 2]),
                ("list", "[1, 2]"), ("other object", '{"cursors": [1, 2]}'),
                ("other schema", '{"schema": "other", "bookmarks": []}'),
                ("session", '{"bookmarks": [{"ns": 5, "label": "x"}]}'),
                ("no end", '{"schema": "btf-viewer-investigation/2",'
                           ' "analysis_range": {"start": 1}}'),
                ("bookmarks is a number", '{"schema": "btf-viewer-investigation/2",'
                                          ' "bookmarks": 5}')):
            with self.subTest(name), self.assertRaises(ValueError):
                parse_investigation_file(data)


class NotebookDialogTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        tmp = tempfile.TemporaryDirectory(prefix="btf_nb_import_")
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)

    def open(self, inv: dict):
        dlg = mw._InvestigationNotebookDialog(None, investigation=inv, ai_enabled=True)
        self.addCleanup(destroy_qt_widget, dlg)
        dlg.show()
        QTest.qWait(20)
        return dlg

    def import_file(self, dlg, data: bytes):
        path = self.dir / "in.json"
        path.write_bytes(data)
        with mock.patch.object(mw.QFileDialog, "getOpenFileName", return_value=(str(path), "")), \
                mock.patch.object(mw.QMessageBox, "warning") as warning:
            dlg._import_json()
        return warning

    def test_a_wrong_file_leaves_the_notebook_as_it_is(self) -> None:
        dlg = self.open(_notebook("Mine", "E one"))
        before, history = dlg.investigation(), dlg.history()
        for data in (b"{oops", b'{"cursors": [1]}', b"\xff\xfe\x00"):
            with self.subTest(data=data):
                self.assertIn("Could not import", self.import_file(dlg, data).call_args[0][2])
                self.assertEqual(dlg.investigation(), before)
                self.assertEqual(dlg.history(), history)

    def test_import_replaces_the_notebook(self) -> None:
        dlg = self.open(_notebook("Mine", "E one"))
        dlg._select_step("conclusion")
        dlg._conclusion_edit.setPlainText("my text")
        data = dump_investigation(_notebook("Other", "E two"))
        self.assertFalse(self.import_file(dlg, data.encode("utf-8-sig")).called)
        self.assertEqual(dlg.investigation()["title"], "Other")
        self.assertEqual(dlg.investigation()["conclusion"], "")
        dlg._undo()
        self.assertEqual(dlg.investigation()["title"], "Mine")
        self.assertEqual(dlg.investigation()["conclusion"], "my text")

    def test_selection_goes_with_the_evidence(self) -> None:
        dlg = self.open(_notebook("Mine", "E one", "E three"))
        dlg._select_step("evidence")
        dlg._on_evidence_next_action("select")
        self.assertEqual(len(dlg._selected_evidence_ids), 2)
        for bid in list(dlg._selected_evidence_ids):
            dlg._toggle_evidence_details(bid)
        self.assertEqual(dlg._evidence_next_action()["id"], "check")
        self.import_file(dlg, dump_investigation(_notebook("Other", "E two")).encode())
        self.assertEqual(dlg._selected_evidence_ids, set())
        self.assertEqual(dlg._expanded_evidence_ids, set())
        self.assertEqual(dlg._evidence_next_action()["id"], "select")
        # Undo of an addition: only the item that is gone loses its tick.
        first = dlg.investigation()["bookmarks"][0]["id"]
        dlg._commit(add_bookmark(dlg.investigation(), type="supporting", title="E four"))
        dlg._on_evidence_next_action("select")
        dlg._undo()
        self.assertEqual(dlg._selected_evidence_ids, {first})

    def test_conclusion_is_kept_when_a_step_tab_is_clicked(self) -> None:
        dlg = self.open(_notebook("Mine", "E one"))
        dlg._select_step("conclusion")
        dlg.activateWindow()
        dlg._conclusion_edit.setFocus()
        QTest.keyClicks(dlg._conclusion_edit, "my text")
        tab = dlg._step_tabs["evidence"]
        QTest.mouseClick(dlg.windowHandle(), Qt.MouseButton.LeftButton,
                         Qt.KeyboardModifier.NoModifier, tab.mapTo(dlg, tab.rect().center()))
        self.assertEqual(dlg._step, "evidence")
        self.assertEqual(dlg.investigation()["conclusion"], "my text")
        dlg._select_step("conclusion")
        self.assertEqual(dlg._conclusion_edit.toPlainText(), "my text")


if __name__ == "__main__":
    unittest.main()
