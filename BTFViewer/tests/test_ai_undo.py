#!/usr/bin/env python3
"""The AI Assistant's "Undo" in the real window: it takes back the whole last
answer that changed the window, but not the cursors and marks set since."""
from __future__ import annotations

import json
import os
import re
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
_ROOT = Path(__file__).resolve().parents[1]
if str(_ROOT) not in sys.path:
    sys.path.insert(0, str(_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QUrl  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402
from tests import destroy_main_window  # noqa: E402

TRACES = [_ROOT.parent / "tracedata" / f"example-{n}cores.btf.gz" for n in (2, 4)]
QUERY = ("search_timeline", {"query": "CS"})


class AiUndoTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        for trace in TRACES:
            if not trace.is_file():
                self.skipTest(f"missing {trace}")
        rc = os.path.join(tempfile.mkdtemp(prefix="btf_undo_"), "btf_viewer.rc")
        Path(rc).write_text("[ai]\nbase_url = http://127.0.0.1:9/v1\n", encoding="utf-8")
        self.addCleanup(setattr, _RcSettings, "RC_PATH", _RcSettings.RC_PATH)
        _RcSettings.RC_PATH = rc
        self.win = MainWindow()
        self.addCleanup(destroy_main_window, self.win)
        self.open(TRACES[0])
        self.panel = self.win._ai_panel
        # The replies come from the tests.
        stub = patch.object(self.panel, "_continue_with_messages")
        stub.start()
        self.addCleanup(stub.stop)
        # The user's own last change.
        self.win._add_bookmark_at_ns(self.at(0.4))
        self.settle()
        self.before = self.state()

    def open(self, trace: Path) -> None:
        count = len(self.win._tabs)
        self.win._open_file(str(trace))
        deadline = time.monotonic() + 30
        while self.win._load_in_progress or len(self.win._tabs) == count:
            self._app.processEvents()
            self.assertLess(time.monotonic(), deadline, "the trace did not open")
        self.settle()

    def settle(self) -> None:
        # The zoom of an AI action is animated.
        deadline = time.monotonic() + 5
        while getattr(self.win, "_ai_zoom_anim", None) is not None:
            self._app.processEvents()
            self.assertLess(time.monotonic(), deadline, "the zoom did not end")
        for _ in range(5):
            self._app.processEvents()

    def at(self, share: float) -> int:
        trace = self.win._trace
        return int(trace.time_min + (trace.time_max - trace.time_min) * share)

    def zoom(self, share: float) -> tuple:
        return ("zoom_to_range",
                {"start_time": self.at(share), "end_time": self.at(share + 0.02)})

    def state(self) -> dict:
        win, scene = self.win, self.win._view._scene
        return {
            "path": win._current_file,
            "cursors": list(scene.cursor_times()),
            "mode": win._view_mode,
            "horizontal": scene._horizontal,
            "scale": round(scene._timescale_per_px, 3),
            "task": scene._locked_task,
            "marks": [(b.id, b.ns) for b in win._bookmarks],
            "notes": [(a.id, a.ns) for a in win._annotations],
        }

    def ask(self, *replies: tuple) -> None:
        """One question; each reply is (text, tool call, ...)."""
        self.panel._tool_round = 0
        self.panel._append("user", "why?")
        self.reply(*replies)

    def reply(self, *replies: tuple) -> None:
        for text, *calls in replies:
            self.panel._set_busy(True)
            self.panel._on_ok(json.dumps({"content": text, "tool_calls": [
                {"id": f"c{i}", "name": name, "arguments": args}
                for i, (name, args) in enumerate(calls)
            ]}))
            self.settle()

    def links(self) -> list:
        return re.findall(r"btfaction:undo/\w+", self.panel._log.toHtml())

    def button(self) -> bool:
        return (self.panel._tool_bar.isVisibleTo(self.panel)
                and self.panel._undo_tools_btn.isVisibleTo(self.panel))

    def click(self) -> None:
        self.panel._on_jump_link(QUrl(self.links()[0]))
        self.settle()

    def test_takes_back_every_round_of_the_answer(self) -> None:
        self.ask(
            ("", self.zoom(0.3), ("set_view_mode", {"mode": "core", "orientation": "vertical"})),
            ("", QUERY),
            ("", ("set_cursors", {"timestamps": [self.at(0.1), self.at(0.2)]}),
             ("add_annotation", {"time": self.at(0.31), "note": "n"})),
            ("Done.",),
        )
        after = self.state()
        self.assertEqual(
            [k for k in after if after[k] != self.before[k]],
            ["cursors", "mode", "horizontal", "scale", "notes"])
        self.assertEqual(len(self.links()), 1)
        self.assertFalse(self.button())
        self.click()
        self.assertEqual(self.state(), self.before)
        self.assertEqual(self.links(), [])
        self.assertEqual(self.panel._status.text(), "Reverted last AI GUI actions.")
        status = {t["name"]: t["status"] for e in self.panel._entries
                  if isinstance(e, dict) for t in e.get("tools") or []}
        self.assertEqual(status.pop("search_timeline"), "applied")
        self.assertEqual(set(status.values()), {"undone"})
        # Edit ▸ Undo brings the answer's marks and cursors back.
        self.win._cmd_undo()
        self.assertEqual(self.state()["notes"], after["notes"])
        self.assertEqual(self.state()["cursors"], after["cursors"])

    def times(self) -> list:
        win = self.win
        return [list(win._view._scene.cursor_times())] + [
            [m.ns for m in marks] for marks in (win._bookmarks, win._annotations)]

    def test_keeps_what_the_user_set_since(self) -> None:
        win, scene = self.win, self.win._view._scene
        self.assertEqual(win._max_cursors_val, 4)

        def at(*percent: int) -> list:
            return [self.at(p / 100) for p in percent]

        def cursors(*percent: int) -> tuple:
            return ("set_cursors", {"timestamps": at(*percent)})

        def note(percent: int) -> tuple:
            return ("add_annotation", {"time": at(percent)[0], "note": "ai"})

        for ns in at(10, 12):
            scene.add_cursor(ns)
        win._add_bookmark_at_ns(*at(22))
        # While the model thinks, and after the answer.
        self.ask(("", cursors(30, 32), note(34)))
        scene.add_cursor(*at(40))
        win._add_annotation_at_ns(*at(42))
        self.reply(("", note(36), ("reset_view", {})), ("Done.",))
        scene.add_cursor(*at(44))
        win._add_bookmark_at_ns(*at(46))
        # The user's own from before the answer: it stays deleted.
        self.assertTrue(win._toggle_mark_near_ns("bookmark", self.at(0.4)))
        answered = self.times()
        self.assertEqual(answered, [at(30, 32, 40, 44), at(22, 46), at(34, 36, 42)])
        self.click()
        self.assertEqual(self.times(), [at(10, 12, 40, 44), at(22, 46), at(42)])
        win._add_bookmark_at_ns(*at(50))
        ids = {m.id for m in win._bookmarks + win._annotations}
        self.assertEqual(len(ids), 4, "every mark has its own id")
        win._cmd_undo()
        win._cmd_undo()
        self.assertEqual(self.times(), answered)

        # The oldest cursors go when there are too many.
        self.ask(("", cursors(60, 62)), ("Done.",))
        for ns in at(70, 72, 74):
            scene.add_cursor(ns)
        self.click()
        self.assertEqual(self.times()[0], at(44, 70, 72, 74))

    def test_an_answer_without_actions_has_nothing_to_undo(self) -> None:
        self.ask(("", QUERY), ("Because.",))
        self.assertEqual(self.links(), [])
        self.assertFalse(self.button())
        self.panel._on_tool_action("undo", "b1")
        self.assertEqual(self.state(), self.before)

    def test_the_last_answer_with_actions_keeps_its_undo(self) -> None:
        self.ask(("", self.zoom(0.3)), ("One.",))
        first = self.state()
        self.ask(("", self.zoom(0.6)), ("Two.",))
        self.ask(("", QUERY), ("Three.",))
        self.assertEqual(self.links(), ["btfaction:undo/b2"])
        self.click()
        self.assertEqual(self.state(), first)
        self.assertEqual(self.links(), [])

    def test_a_stopped_answer_has_a_button(self) -> None:
        hidden = self.state()["scale"]
        self.win.show()
        self.win._panel_tabs.setCurrentWidget(self.panel)
        # A moment after it has its size, the timeline fits the trace into it.
        deadline = time.monotonic() + 10
        while self.state()["scale"] == hidden:
            self._app.processEvents()
            self.assertLess(time.monotonic(), deadline, "the trace was not fitted")
        self.settle()
        before = self.state()
        self.ask(("", self.zoom(0.3)))
        self.panel._set_busy(True)
        self.assertFalse(self.button())
        self.panel._on_cancelled()
        self.assertEqual(self.links(), [])
        self.assertTrue(self.button())
        # The dock lets most of its buttons shrink to nothing.
        undo = self.panel._undo_tools_btn
        self.assertTrue(undo.isVisible())
        self.assertGreaterEqual(undo.width(), undo.sizeHint().width())
        undo.click()
        self.settle()
        self.assertEqual(self.state(), before)
        self.assertFalse(self.button())

    def test_undo_goes_to_the_trace_of_the_answer(self) -> None:
        self.ask(("", self.zoom(0.3)), ("Done.",))
        self.open(TRACES[1])
        other = self.state()
        self.click()
        self.assertEqual(self.state(), self.before)
        self.win._tab_widget.setCurrentIndex(1)
        self.settle()
        self.assertEqual(self.state(), other)

    def test_tools_do_not_run_on_a_trace_that_was_not_asked_about(self) -> None:
        self.open(TRACES[1])
        self.win._tab_widget.setCurrentIndex(0)
        self.settle()
        asked = self.win._trace
        context = self.win._ai_build_context()
        with patch("threading.Thread.start"):
            self.panel._send_query("why?", context)
        self.win._tab_widget.setCurrentIndex(1)
        self.settle()
        other = self.state()
        note = ("add_annotation", {"time": self.at(0.3), "note": "spike"})
        compare = ("compare_performance", {"tab_a": "0", "tab_b": "1"})

        def results(count: int) -> list:
            return [json.loads(m["content"]) for m in self.panel._chat_messages
                    if m.get("role") == "tool"][-count:]

        with patch.object(self.panel, "_export_ai_report") as export:
            self.reply(("", note, QUERY, ("export_report", {}), compare))
        export.assert_not_called()
        self.assertEqual(self.state(), other)
        self.assertFalse(self.links())
        done = results(4)
        self.assertEqual([r["ok"] for r in done], [False, False, False, True])
        self.assertIn("example-2cores", done[0]["message"])
        # The answer is checked against the trace that was asked about.
        self.assertEqual(
            self.panel._question_context()["time_max"], asked.time_max)
        # Back on that trace the tools run again.
        self.win._tab_widget.setCurrentIndex(0)
        self.settle()
        self.reply(("", note, QUERY))
        self.assertEqual([r["ok"] for r in results(2)], [True, True])
        self.assertEqual([a.note for a in self.win._annotations], ["spike"])

    def test_undo_goes_with_its_trace_and_with_the_chat(self) -> None:
        self.ask(("", self.zoom(0.3)), ("Done.",))
        self.open(TRACES[1])
        self.assertEqual(len(self.links()), 1)
        self.win._close_trace_tab(0)
        self.assertEqual(self.links(), [])
        self.assertFalse(self.button())
        self.ask(("", self.zoom(0.3)))
        self.panel._on_cancelled()
        self.assertTrue(self.button())
        self.panel.clear_conversation()
        self.assertFalse(self.button())


if __name__ == "__main__":
    unittest.main()
