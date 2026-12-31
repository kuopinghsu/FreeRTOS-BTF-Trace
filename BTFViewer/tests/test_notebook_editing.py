"""Typing in the Investigation Notebook: what is written is kept, the button that
is clicked next works at once, and a visit without a change changes nothing."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QObject, Qt, Signal  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import (  # noqa: E402
    QApplication, QLabel, QLineEdit, QPlainTextEdit, QPushButton, QStyleFactory,
)

from btf_viewer_pkg.investigation_notebook import (  # noqa: E402
    add_bookmark, add_evidence, empty_notebook_history, new_investigation,
    notebook_history_state, push_notebook_state,
)
from btf_viewer_pkg.mainwindow import MainWindow, _InvestigationNotebookDialog  # noqa: E402


class _Panel(QObject):
    """The parts of the AI panel that the notebook uses."""
    busy_changed = Signal(bool)
    status_changed = Signal(str)

    def __init__(self) -> None:
        super().__init__()
        self.busy = False
        self.asked = []

    def request_status(self):
        return {"busy": self.busy, "status": "Working"}

    def ask(self, prompt) -> None:
        self.asked.append(prompt)

    def set_busy(self, busy) -> None:
        self.busy = busy
        self.busy_changed.emit(busy)


class NotebookEditingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.app = QApplication.instance() or QApplication([])
        self.said = []
        self.changes = []
        self.dlg = None

    def tearDown(self) -> None:
        # Really delete it while its style is there: left over, it crashed the
        # next window that set the stylesheet of the app.
        if self.dlg is not None:
            tests.destroy_qt_widget(self.dlg)

    def open(self, inv, step="", **kwargs):
        kw = dict(
            investigation=inv, history=push_notebook_state(empty_notebook_history(), inv),
            findings=[{"rule_id": "R1", "severity": "warning", "title": "Long block"},
                      {"rule_id": "R2", "severity": "info", "title": "Quiet"}],
            on_change=self.changes.append, on_status=self.said.append)
        kw.update(kwargs)
        self.dlg = dlg = _InvestigationNotebookDialog(**kw)
        # Its buttons take the focus when clicked, as on Windows and Linux.
        self.style = QStyleFactory.create("Fusion")
        dlg.setStyle(self.style)
        dlg.show()
        dlg.activateWindow()
        QTest.qWaitForWindowActive(dlg)
        if step:
            dlg._select_step(step)
        self.app.processEvents()
        return dlg

    def verify(self):
        inv = add_evidence(new_investigation(title="T"), title="ev", role="supporting")
        return self.open(add_bookmark(inv, type="hypothesis", title="H1", bookmark_id="h1"), "verify")

    def shown(self, kind, text):
        self.app.processEvents()  # new widgets show up with the next events
        return next(w for w in self.dlg.findChildren(kind) if w.isVisible() and text in (
            w.placeholderText() if kind is QPlainTextEdit else w.text()))

    def click(self, button) -> None:
        """A click as a person makes it: events run between press and release."""
        QTest.mousePress(button, Qt.MouseButton.LeftButton)
        QTest.qWait(20)
        QTest.mouseRelease(button, Qt.MouseButton.LeftButton)
        self.app.processEvents()

    def bookmark(self, bid="h1"):
        return next(b for b in self.dlg.investigation()["bookmarks"] if b["id"] == bid)

    def test_the_details_name_the_model_that_proposed_the_evidence(self) -> None:
        inv = add_evidence(new_investigation(title="T"), title="ev", role="supporting",
                           source="AI suggestion", bookmark_id="e1")
        inv["bookmarks"][0]["evidence"]["ai_provenance"] = {"model": "m1", "provider": "p1"}
        self.open(inv, "evidence")._toggle_evidence_details("e1")
        self.shown(QLabel, "Proposed by: p1 · m1")

    # ---- the next click ----
    def test_the_button_clicked_after_typing_works(self) -> None:
        inv = add_evidence(new_investigation(title="T"), title="ev", role="supporting", bookmark_id="e1")
        dlg = self.open(inv, "evidence", ai_panel=_Panel(), ai_enabled=True)
        note = self.shown(QPlainTextEdit, "Explanation")
        note.setFocus()
        QTest.keyClicks(note, "mine")
        self.click(self.shown(QPushButton, "Details"))
        self.assertEqual(self.bookmark("e1")["note"], "mine")
        self.assertEqual(dlg._expanded_evidence_ids, {"e1"})
        self.assertTrue(dlg._undo_btn.isEnabled())

        # The question to the AI has the text that was just typed.
        note = self.shown(QPlainTextEdit, "Explanation")
        note.setFocus()
        QTest.keyClicks(note, "all ")
        self.click(self.shown(QPushButton, "Ask AI about this"))
        self.assertIn("all mine", dlg._ai_panel.asked[0])

    def test_the_field_clicked_after_a_title_gets_the_keys(self) -> None:
        self.verify()
        title = self.shown(QLineEdit, "H1")
        title.setFocus()
        QTest.keyClicks(title, "x")
        reason = self.shown(QPlainTextEdit, "Reasoning")
        QTest.mouseClick(reason.viewport(), Qt.MouseButton.LeftButton)
        self.app.processEvents()
        self.assertEqual(self.bookmark()["title"], "H1x")
        self.assertIs(self.app.focusWidget(), reason)
        QTest.keyClicks(reason, "because")
        self.dlg._link_evidence_to = lambda bid: self.said.append(bid)
        self.click(self.shown(QPushButton, "Link evidence"))
        self.assertEqual((self.bookmark()["note"], self.said), ("because", ["h1"]))

    def test_an_emptied_title_comes_back(self) -> None:
        self.verify()
        title = self.shown(QLineEdit, "H1")
        title.setFocus()
        title.selectAll()
        QTest.keyClick(title, Qt.Key.Key_Delete)
        self.shown(QPlainTextEdit, "Reasoning").setFocus()
        self.assertEqual((title.text(), self.bookmark()["title"]), ("H1", "H1"))

    def test_enter_in_a_title_stays_on_the_step(self) -> None:
        dlg = self.verify()
        for typed in ("x", ""):
            title = self.shown(QLineEdit, "H1")
            title.setFocus()
            QTest.keyClicks(title, typed)
            QTest.keyClick(title, Qt.Key.Key_Return)
            self.app.processEvents()
            self.assertEqual((dlg._step, self.bookmark()["title"]), ("verify", "H1x"))
        # The form for new evidence, without and with a title.
        dlg._select_step("evidence")
        dlg._open_evidence_form("note")
        title = self.shown(QLineEdit, "")
        title.setFocus()
        QTest.keyClick(title, Qt.Key.Key_Return)
        self.assertEqual(dlg._step, "evidence")
        QTest.keyClicks(title, "new")
        QTest.keyClick(title, Qt.Key.Key_Return)
        self.assertEqual(dlg._step, "evidence")
        self.assertIn("new", [b["title"] for b in dlg.investigation()["bookmarks"]])

    # ---- the redo history ----
    def test_a_visit_keeps_what_can_be_redone(self) -> None:
        dlg = self.verify()
        dlg._add_explanation()
        self.click(dlg._undo_btn)
        self.assertTrue(dlg._redo_btn.isEnabled())
        self.shown(QLineEdit, "H1").setFocus()
        self.shown(QPlainTextEdit, "Reasoning").setFocus()
        self.click(dlg._redo_btn)
        self.assertEqual(len(dlg.investigation()["bookmarks"]), 3)

    def test_the_current_state_again_changes_no_history(self) -> None:
        one, two = new_investigation(title="1"), new_investigation(title="2")
        history = push_notebook_state(push_notebook_state(None, one), two)
        history["index"] = 0
        again = push_notebook_state(history, one)
        self.assertTrue(notebook_history_state(again)["can_redo"])
        self.assertEqual(again["index"], 0)

    # ---- controls that leave the focus in the field ----
    def test_text_is_saved_when_a_step_is_chosen(self) -> None:
        dlg = self.open(new_investigation(title="T"), "conclusion")
        dlg._conclusion_edit.setFocus()
        QTest.keyClicks(dlg._conclusion_edit, "done")
        QTest.mouseClick(dlg._step_tabs["evidence"], Qt.MouseButton.LeftButton)
        self.assertEqual(dlg._step, "evidence")
        self.assertEqual(dlg.investigation()["conclusion"], "done")

    def test_text_is_saved_when_the_notebook_closes(self) -> None:
        dlg = self.verify()
        title = self.shown(QLineEdit, "H1")
        title.setFocus()
        QTest.keyClicks(title, "x")
        seen = []
        dlg.finished.connect(lambda *_a: seen.append(dlg.history()["stack"][-1]["bookmarks"][-1]["title"]))
        dlg.close()
        self.assertEqual(seen, ["H1x"])

    # ---- the question ----
    def type_question(self, text) -> None:
        self.dlg._question_edit.selectAll()
        QTest.keyClicks(self.dlg._question_edit, text)

    def test_a_question_being_typed_survives_next(self) -> None:
        dlg = self.open(new_investigation(title="a.btf"))
        self.click(self.shown(QPushButton, "Edit question"))
        self.type_question("Why late?")
        self.click(dlg._next_btn)
        self.assertEqual((dlg._step, dlg.investigation()["title"]), ("evidence", "a.btf"))
        self.click(dlg._back_btn)
        self.assertEqual(dlg._question_edit.toPlainText(), "Why late?")
        self.click(self.shown(QPushButton, "Save question"))
        self.assertEqual(dlg.investigation()["title"], "Why late?")
        # Saved: the next edit starts from the saved one.
        self.click(self.shown(QPushButton, "Edit question"))
        self.assertEqual(dlg._question_edit.toPlainText(), "Why late?")

    def test_the_name_of_the_trace_is_no_question(self) -> None:
        for inv, name in (
                (new_investigation(title="a.btf"), "a.btf"),
                # Saved with the trace, whose file has another name now.
                (new_investigation(title="a.btf", trace_identity={"file": "a.btf"}), "b.btf")):
            with self.subTest(name):
                dlg = self.open(inv, trace_name=name)
                self.assertEqual(dlg._question_edit.toPlainText(), "")
                self.assertFalse([b for b in dlg.findChildren(QPushButton)
                                  if b.isVisible() and b.text() == "Edit question"])
                self.type_question("Why late?")
                self.click(self.shown(QPushButton, "Start investigation"))
                self.assertEqual((dlg._step, dlg.investigation()["title"]),
                                 ("evidence", "Why late?"))
                dlg._select_step("question")
                self.shown(QLabel, "Why late?")
                tests.destroy_qt_widget(dlg)

    # ---- the form for new evidence ----
    def test_the_form_closes_when_its_evidence_is_added(self) -> None:
        dlg = self.open(new_investigation(title="T"), "evidence")
        dlg._open_evidence_form("note")
        title = self.shown(QLineEdit, "")
        QTest.keyClicks(title, "one")
        self.click(self.shown(QPushButton, "Add"))
        self.assertEqual([b["title"] for b in dlg.investigation()["bookmarks"]], ["one"])
        self.assertFalse([w for w in dlg.findChildren(QLineEdit)
                          if w.isVisible() and w.placeholderText() == "Evidence title"])
        dlg._open_evidence_form("note")
        self.assertEqual(self.shown(QLineEdit, "").text(), "")

    def test_the_ai_refines_the_question_that_was_typed(self) -> None:
        sent = []
        dlg = self.open(new_investigation(title="a.btf"), ai_enabled=True,
                        on_collaborate=lambda _a, ctx, _s: sent.append(ctx["investigation"]["title"]))
        dlg._edit_question()
        self.type_question("Why late?")
        self.click(self.shown(QPushButton, "Help refine question"))
        self.assertEqual((sent, dlg.investigation()["title"]), (["Why late?"], "a.btf"))
        dlg.set_last_ai_reply("question", "Suggested question: Why is A late?")
        self.click(self.shown(QPushButton, "Use this question"))
        self.assertEqual(dlg._question_edit.toPlainText(), "Why is A late?")
        self.click(self.shown(QPushButton, "Save question"))
        self.assertEqual(dlg.investigation()["title"], "Why is A late?")

    def test_the_chosen_finding_is_added_in_a_new_notebook(self) -> None:
        # The app opens a new notebook with the name of the trace as its title.
        dlg = self.open(new_investigation(title="a.btf"))
        dlg._edit_question()
        dlg._selected_finding_id = "R2"
        self.type_question("Why late?")
        dlg._start_or_save_question()
        self.assertEqual(dlg._step, "evidence")
        self.assertEqual([it["text"] for it in dlg._sections()["evidence"]["items"]], ["Quiet"])
        # One step to undo, and only once.
        self.assertEqual(len(dlg.history()["stack"]), 2)
        self.assertEqual(dlg._selected_finding_id, "")

    # ---- the AI is busy ----
    def test_nothing_is_asked_while_the_ai_is_busy(self) -> None:
        panel, sent = _Panel(), []
        inv = add_evidence(new_investigation(title="T"), title="ev", role="supporting")
        dlg = self.open(inv, "evidence", ai_enabled=True, ai_panel=panel,
                        on_collaborate=lambda *a: sent.append(a))
        ask = self.shown(QPushButton, "Ask AI about this")
        self.assertTrue(ask.isEnabled())
        panel.set_busy(True)
        self.assertFalse(ask.isEnabled())
        dlg._ask_ai_about("why?")
        dlg._collaborate("review_investigation")
        self.assertTrue(dlg.isVisible())
        self.assertEqual((panel.asked, sent), ([], []))
        self.assertNotIn("Asked the AI Assistant.", self.said)
        self.assertEqual(len(self.said), 2)
        panel.set_busy(False)
        self.assertTrue(ask.isEnabled())

    # ---- the filters ----
    def test_the_active_filter_is_shown(self) -> None:
        dlg = self.open(new_investigation(title="T"), filters="Core: 1 of 2")
        self.assertEqual(dlg._ctx_filters_chip.text(), "Core: 1 of 2")
        dlg.set_filters(None)
        self.assertEqual(dlg._ctx_filters_chip.text(), "None")


class AiBusyNoticeTests(unittest.TestCase):
    def test_the_window_says_that_the_question_was_not_asked(self) -> None:
        said, asked = [], []

        class _Bar:
            def showMessage(self, text, *_a):  # noqa: N802 — Qt's name
                said.append(text)

        class _Window:
            _ai_panel = _Panel()
            _ai_busy_notice = MainWindow._ai_busy_notice
            _on_stats_query_ai = MainWindow._on_stats_query_ai

            def _ai_feature_enabled(self):
                return True

            def _focus_ai_panel(self):
                pass

            def statusBar(self):  # noqa: N802 — Qt's name
                return _Bar()

        app = QApplication.instance() or QApplication([])
        win = _Window()
        win._ai_panel.query_template = lambda t, **_k: asked.append(t)
        win._on_stats_query_ai("findings")
        app.processEvents()
        self.assertEqual((asked, said), (["findings"], []))
        win._ai_panel.busy = True
        win._on_stats_query_ai("findings")
        app.processEvents()
        self.assertEqual((asked, len(said)), (["findings"], 1))


if __name__ == "__main__":
    unittest.main()
