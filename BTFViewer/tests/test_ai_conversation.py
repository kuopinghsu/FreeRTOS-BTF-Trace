"""One conversation in the AI panel: Stop, the time of each answer, the [Run]
links of earlier answers, Expand all, saved templates, and opening another case."""
from __future__ import annotations

import json
import os
import socket
import sys
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from tests import reap_qt_widgets  # noqa: E402
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QUrl  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.ai_assistant import (  # noqa: E402
    _ev_fold_id,
    ai_entry_role,
    ai_entry_text,
    create_ai_assistant_panel,
)


class _SlowServer:
    """Answers when told to; *headers_first* sends the headers at once."""

    def __init__(self, headers_first: bool) -> None:
        self.go = threading.Event()
        self.asked = threading.Event()
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_args) -> None:
                pass

            def do_GET(self) -> None:  # noqa: N802
                self.send_error(404)

            def do_POST(self) -> None:  # noqa: N802
                self.rfile.read(int(self.headers["Content-Length"]))
                body = json.dumps({"choices": [{
                    "message": {"role": "assistant", "content": "late answer"},
                }]}).encode("utf-8")
                try:
                    if not headers_first:
                        outer.asked.set()
                        outer.go.wait(20)
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.flush()
                    if headers_first:
                        outer.asked.set()
                        outer.go.wait(20)
                    self.wfile.write(body)
                except OSError:
                    pass

        self._srv = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._srv.daemon_threads = True
        self.url = f"http://127.0.0.1:{self._srv.server_port}/v1"
        threading.Thread(target=self._srv.serve_forever, daemon=True).start()

    def close(self) -> None:
        self.go.set()
        self._srv.shutdown()
        self._srv.server_close()


class AiConversationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    @classmethod
    def tearDownClass(cls) -> None:
        reap_qt_widgets()

    def _panel(self, **kwargs):
        kw = {
            "get_context": lambda: {"findings_text": "findings"},
            "get_settings": lambda: {"enabled": "true"},
        }
        kw.update(kwargs)
        panel = create_ai_assistant_panel(None, **kw)
        self.addCleanup(panel.deleteLater)
        return panel

    def _pump(self, seconds: float) -> None:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self._app.processEvents()
            time.sleep(0.005)

    def _answer(self, panel, text: str = "", calls=()) -> None:
        panel._on_ok(json.dumps({"content": text, "tool_calls": list(calls)}))

    def _stop_while_waiting(self, headers_first: bool) -> None:
        srv = _SlowServer(headers_first)
        self.addCleanup(srv.close)
        cfg = {"enabled": "true", "preset": "ollama",
               "ollama_base_url": srv.url, "ollama_model": "m"}
        panel = self._panel(get_settings=lambda: dict(cfg))
        panel._send_query("hello", {"findings_text": "x"})
        self.assertTrue(srv.asked.wait(20))
        self._pump(0.3)  # the client is waiting for the body
        self.assertTrue(panel._busy)
        started = time.monotonic()
        panel.stop_query()
        self.assertLess(time.monotonic() - started, 3.0)
        self.assertFalse(panel._busy)
        self.assertEqual(panel._status.text(), "Stopped.")
        # The reply that comes after all is not shown.
        srv.go.set()
        self._pump(0.5)
        self.assertNotIn("late answer", panel._log.toPlainText())
        self.assertFalse(panel._busy)

    def test_stop_before_the_server_answers(self) -> None:
        self._stop_while_waiting(headers_first=False)

    def test_stop_while_the_reply_is_coming(self) -> None:
        self._stop_while_waiting(headers_first=True)

    def test_stop_ends_the_connection_of_a_server_that_still_computes(self) -> None:
        """A local model would go on with the old answer and delay the next one."""
        srv = socket.create_server(("127.0.0.1", 0))
        self.addCleanup(srv.close)
        asked, left = threading.Event(), threading.Event()

        def serve() -> None:
            conn, _ = srv.accept()
            with conn:
                conn.settimeout(20)
                try:
                    while conn.recv(65536):
                        asked.set()
                except socket.timeout:
                    return
                except OSError:
                    pass  # a reset is an end, too
                left.set()

        threading.Thread(target=serve, daemon=True).start()
        cfg = {"enabled": "true", "preset": "ollama", "ollama_model": "m",
               "ollama_base_url": f"http://127.0.0.1:{srv.getsockname()[1]}/v1"}
        panel = self._panel(get_settings=lambda: dict(cfg))
        panel._send_query("hello", {"findings_text": "x"})
        self.assertTrue(asked.wait(20))
        self._pump(0.3)
        self.assertFalse(left.is_set())
        panel.stop_query()
        self.assertTrue(left.wait(5))

    def test_a_reply_is_still_delivered(self) -> None:
        srv = _SlowServer(False)
        self.addCleanup(srv.close)
        srv.go.set()
        cfg = {"enabled": "true", "preset": "ollama",
               "ollama_base_url": srv.url, "ollama_model": "m"}
        panel = self._panel(get_settings=lambda: dict(cfg))
        panel._send_query("hello", {"findings_text": "x"})
        deadline = time.monotonic() + 20
        while panel._busy and time.monotonic() < deadline:
            self._pump(0.05)
        self.assertFalse(panel._busy)
        self.assertIn("late answer", panel._log.toPlainText())

    def test_each_answer_has_its_own_time(self) -> None:
        panel = self._panel()
        for seconds in (10.0, 2.0):
            with patch("threading.Thread.start"):
                panel._send_query("why?", {"findings_text": "x"})
            panel._cost_started = time.monotonic() - seconds
            self._answer(panel, "Because.")
        times = [e["analysis_elapsed_s"] for e in panel._entries
                 if ai_entry_role(e) == "user"]
        self.assertEqual(len(times), 2)
        self.assertAlmostEqual(times[0], 10.0, delta=1.0)
        self.assertAlmostEqual(times[1], 2.0, delta=1.0)

    def test_run_links_of_earlier_answers_keep_their_step(self) -> None:
        panel = self._panel(get_context=lambda: {"findings_text": ""})
        self._answer(panel, "One.\nnextstep:{Check mutex blocking}")
        panel._update_evidence_from_tool_result("rank_root_causes", {
            "ok": True, "data": {"conclusion": "x", "causes": []}})
        self._answer(panel, "Two.\nnextstep:{Check migrations}")
        for step in ("Check mutex blocking", "Check migrations"):
            text = next(str(ai_entry_text(e)) for e in panel._entries
                        if ai_entry_role(e) == "assistant" and step in str(ai_entry_text(e)))
            line = next(ln for ln in text.splitlines() if step in ln)
            href = line.split("[Run](", 1)[1].split(")", 1)[0]
            with patch.object(panel, "send_current") as send:
                panel._on_jump_link(QUrl(href))
            send.assert_called_once()
            self.assertEqual(panel._input.toPlainText(), step)

    def test_closing_one_section_keeps_the_expanded_others(self) -> None:
        names = ("Alpha", "Beta", "Gamma")
        panel = self._panel()
        panel._entries = [("evidence", "\n\n".join(
            f'<details class="ai-ev-fold ai-ev-fold-l1">\n<summary>{n}</summary>\n\n'
            f"body {n}\n\n</details>" for n in names))]
        panel._refresh_log()

        def shown():
            text = panel._log.toPlainText()
            return [n for n in names if f"body {n}" in text]

        self.assertEqual(shown(), [])
        panel._toggle_evidence_subfolds()
        self.assertEqual(shown(), list(names))
        beta = _ev_fold_id("Beta", "body Beta")
        panel._on_jump_link(QUrl(f"btffold:close/{beta}"))
        self.assertEqual(shown(), ["Alpha", "Gamma"])
        self.assertFalse(panel._evidence_subfolds_expanded())
        panel._toggle_evidence_subfolds()
        panel._toggle_evidence_subfolds()
        self.assertEqual(shown(), [])
        panel._on_jump_link(QUrl(f"btffold:open/{beta}"))
        self.assertEqual(shown(), ["Beta"])

    def test_expand_all_leaves_the_folds_of_an_answer_alone(self) -> None:
        def fold(name):
            return f'<details class="ai-ev-fold">\n<summary>{name}</summary>\n\nbody {name}\n\n</details>'

        panel = self._panel()
        panel._entries = [("assistant", fold("One") + "\n\n" + fold("Two")),
                          ("evidence", fold("Alpha") + "\n\n" + fold("Beta"))]

        def shown():
            text = panel._log.toPlainText()
            return [n for n in ("One", "Two", "Alpha", "Beta") if f"body {n}" in text]

        panel._refresh_log()
        panel._on_jump_link(QUrl(f"btffold:open/{_ev_fold_id('One', 'body One')}"))
        panel._toggle_evidence_subfolds()
        self.assertEqual(shown(), ["One", "Alpha", "Beta"])
        panel._on_jump_link(QUrl(f"btffold:close/{_ev_fold_id('Beta', 'body Beta')}"))
        self.assertEqual(shown(), ["One", "Alpha"])

    def test_template_of_an_investigation_has_its_tools(self) -> None:
        cfg = {"enabled": "true"}
        panel = self._panel(get_settings=lambda: cfg, on_save_settings=cfg.update)
        with patch.object(panel, "send_current"):
            panel._start_investigation()
        self.assertTrue(panel._investigation_plan["steps"])
        # The case also names tools that were only suggested.
        panel._evidence_payload = {"investigation_case": {
            "tools_executed": ["highlight_task"]}}
        for name, status in (("investigate", "applied"), ("search_timeline", "failed"),
                             ("correlate_events", "applied"), ("investigate", "applied")):
            panel._append("assistant", "", tools=[{"name": name, "status": status}])

        def save():
            with patch("btf_viewer_pkg.ai_assistant.QInputDialog.getText",
                       return_value=("Mine", True)):
                panel._save_investigation_template()
            return panel._user_investigation_templates()[0]["steps"]

        self.assertEqual(save(), ["investigate", "correlate_events"])
        # The plan of an investigation mode is a list of tools already.
        with patch.object(panel, "send_current"):
            panel._run_investigation_mode("quick")
        self.assertEqual(save(), ["detect_anomalies", "investigate"])

    def test_opening_a_case_replaces_the_whole_conversation(self) -> None:
        panel = self._panel()
        panel._append("user", "old question")
        panel._chat_messages = [{"role": "user", "content": "old question"}]
        panel._evidence_payload = {"conclusion": "old conclusion"}
        panel._set_investigation_plan({"goal": "old", "steps": [{"id": "x"}]})
        panel._interpreted_query = {"mode": "old"}
        self.assertTrue(panel.restore_workspace_ai_case({
            "v": 1, "payload": None, "plan": None, "messages": [
                {"role": "user", "content": "new question"},
                {"role": "assistant",
                 "content": "new answer\nCheck it [Run](btfnext:text/0)"
                            " [Open Statistics](btfstats:section/exec)"},
            ]}))
        self.assertIsNone(panel._evidence_payload)
        self.assertIsNone(panel._investigation_plan)
        self.assertIsNone(panel._interpreted_query)
        self.assertNotIn("old", json.dumps(panel.workspace_ai_case()))
        with patch("threading.Thread.start"):
            panel._send_query("go on", {"findings_text": "x"})
        sent = panel._chat_messages
        self.assertEqual(sent[1:3], [
            {"role": "user", "content": "new question"},
            {"role": "assistant", "content": "new answer\nCheck it"},
        ])
        self.assertNotIn("old question", json.dumps(sent))

    def test_a_running_request_does_not_answer_into_an_opened_case(self) -> None:
        panel = self._panel()
        with patch("threading.Thread.start"):
            panel._send_query("old question", {"findings_text": "x"})
        worker = panel._worker
        panel.restore_workspace_ai_case({"messages": [
            {"role": "user", "content": "new question"}]})
        self.assertFalse(panel._busy)
        self.assertEqual(panel._status.text(), "")
        worker._report(True, json.dumps({"content": "old answer"}))
        self._pump(0.1)
        self.assertNotIn("old answer", panel._log.toPlainText())

    def _ask(self, panel, query: str, *replies, ask=None) -> list:
        """Ask with these replies (an exception: the request fails). Returns the
        messages of each request."""
        sent = []
        left = list(replies)

        def chat(**kwargs):
            sent.append(json.loads(json.dumps(kwargs["messages"])))
            reply = left.pop(0)
            if isinstance(reply, Exception):
                raise reply
            return reply

        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", side_effect=chat):
            (ask or panel.ask)(query)
            deadline = time.monotonic() + 20
            while (panel._busy or left) and time.monotonic() < deadline:
                self._pump(0.02)
        self.assertEqual(left, [])
        self.assertFalse(panel._busy)
        return sent

    @staticmethod
    def _call(name: str, text: str = "", **args) -> dict:
        return {"content": text, "tool_calls": [
            {"id": "c1", "name": name, "arguments": args}]}

    def test_redaction_covers_tool_results_and_history(self) -> None:
        ctx = {"findings_text": "Motor[7] waits", "tasks": ["Motor[7]", "Pump[8]"]}
        asked = []

        def execute(calls):
            asked.extend(c["arguments"]["task"] for c in calls)
            return [{"ok": True, "message": "2 slices for Motor[7]",
                     "data": {"task": "Motor[7]", "next": "Pump[8]"}} for _ in calls]

        cfg = {"enabled": "true", "redact_task_names": "true"}
        panel = self._panel(
            get_context=lambda: dict(ctx), get_settings=lambda: dict(cfg),
            on_execute_tools=execute, get_task_names=lambda: ["感測[9]"])
        replies = (self._call("query_raw_metric", task="Task-1", metric="execution"),
                   {"content": "Task-1 is late.", "tool_calls": []})
        with patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=False):
            sent = self._ask(panel, "Why Motor?", *replies)
            sent += self._ask(panel, "And 感測[9]?", *replies[1:])
        self.assertEqual(asked, ["Motor[7]"])
        self.assertEqual(len(sent), 3)
        text = json.dumps([m for ms in sent for m in ms if m["role"] != "system"],
                          ensure_ascii=False)
        for name in ("Motor", "Pump", "感測"):
            self.assertNotIn(name, text)
        self.assertIn("2 slices for Task-1", text)
        # A server on this computer gets the real names.
        with patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=True):
            panel.clear_conversation()
            sent = self._ask(panel, "Why Motor?", self._call(
                "query_raw_metric", task="Motor[7]", metric="execution"), replies[1])
        self.assertIn("2 slices for Motor[7]", json.dumps(sent[-1]))

    def test_the_screen_shows_the_names_of_redacted_tasks(self) -> None:
        ctx = {"findings_text": "Motor[7] waits", "tasks": ["Motor[7]", "Pump[8]"]}
        proposal = ('{"schema": "btf-viewer-nb-proposal/1", "summary": "Task-1 waits",'
                    ' "operations": [{"op": "add_note"}]}')
        panel, proposals = self._notebook_panel(
            get_context=lambda: dict(ctx),
            get_settings=lambda: {"enabled": "true", "redact_task_names": "true"},
            on_execute_tools=lambda calls: [{"ok": True} for _ in calls])
        with patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=False):
            sent = self._ask(
                panel, "Why Motor?", self._call("rank_root_causes", "I look at Task-1."),
                {"content": f"Task-1 is late. {proposal}", "tool_calls": []})
            shown = "\n".join(str(ai_entry_text(e)) for e in panel._entries)
            self.assertNotIn("Task-1", shown)
            for text in ("Why Motor[7]?", "I look at Motor[7].", "Motor[7] is late."):
                self.assertIn(text, shown)
            self.assertEqual([p["summary"] for p in proposals], ["Motor[7] waits"])
            # Only on the screen: the model still gets its aliases.
            sent += self._ask(panel, "And now?", {"content": "Done.", "tool_calls": []})
        text = json.dumps([m for ms in sent for m in ms if m["role"] != "system"])
        self.assertIn("Task-1 is late.", text)
        self.assertNotIn("Motor", text)

    def test_an_error_is_not_answered_with_the_last_evidence(self) -> None:
        panel = self._panel(on_execute_tools=lambda calls: [
            {"ok": True, "message": "Mutex stall", "data": {"causes": []}} for _ in calls])
        done = {"content": "The mutex stalls.", "tool_calls": []}
        error = RuntimeError("HTTP 503: overloaded")

        def answers():
            return [str(ai_entry_text(e)) for e in panel._entries
                    if ai_entry_role(e) == "assistant" and str(ai_entry_text(e)).strip()]

        self._ask(panel, "Why?", self._call("rank_root_causes"), done)
        self.assertEqual(panel._evidence_payload["conclusion"], "Mutex stall")
        before = answers()
        self._ask(panel, "How long does Idle run?", error)
        self.assertEqual(answers()[len(before):], ["(Error) HTTP 503: overloaded"])
        # Nor is a question that gets no text.
        before = answers()
        self._ask(panel, "How long does Tick run?", {"content": "", "tool_calls": []})
        self.assertNotIn("Mutex stall", "\n".join(answers()[len(before):]))
        # Evidence of the question itself is shown, and the error too.
        before = answers()
        self._ask(panel, "Why again?", self._call("rank_root_causes"), error)
        new = answers()[len(before):]
        self.assertEqual(len(new), 1)
        shown = panel._log.toPlainText()
        for text in ("Mutex stall", "(Error) HTTP 503: overloaded"):
            self.assertIn(text, new[0])
            # Only the last answer of a question is on the screen.
            self.assertIn(text, shown[shown.rindex("Why again?"):])

    def test_redaction_covers_what_was_said_without_it(self) -> None:
        cfg = {"enabled": "true", "redact_task_names": "true"}
        tasks = ["Motor[7]", "感測[9]"]
        done = {"content": "Motor waits for 感測.", "tool_calls": []}
        panel = self._panel(
            get_context=lambda: {"findings_text": "High load", "tasks": tasks},
            get_settings=lambda: dict(cfg), get_task_names=lambda: tasks)

        def local(value):
            return patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=value)

        def text_of(messages):
            return json.dumps([m for m in messages if m["role"] != "system"],
                              ensure_ascii=False)

        with local(True):
            sent = self._ask(panel, "Why does Motor miss?", done)
        self.assertIn("Motor", text_of(sent[-1]))
        with local(False):
            sent = self._ask(panel, "And now?", done)
        self.assertNotRegex(text_of(sent[-1]), "Motor|感測")
        self.assertRegex(text_of(sent[-1]), r"Task-\d waits for Task-\d\.")
        # The chat of an opened workspace.
        panel.restore_workspace_ai_case({"messages": [
            {"role": "user", "content": "Why does Motor miss?"},
            {"role": "assistant", "content": "Motor waits for 感測."}]})
        with local(False):
            sent = self._ask(panel, "And now?", done)
        self.assertIn("waits for Task-", text_of(sent[-1]))
        self.assertNotRegex(text_of(sent[-1]), "Motor|感測")

    def test_redaction_knows_the_tasks_of_a_closed_trace(self) -> None:
        tabs = {"a": ["Net Task[3]", "Motor Ctrl", "感測[9]"], "b": ["Pump[8]"]}
        front = ["a"]
        done = {"content": "Done.", "tool_calls": []}
        panel = self._panel(
            get_context=lambda: {"findings_text": "x", "tasks": tabs[front[0]]},
            get_settings=lambda: {"enabled": "true", "redact_task_names": "true"},
            on_execute_tools=lambda calls: [
                {"ok": True, "message": "ok", "data": {"tasks": tabs["a"]}} for _ in calls],
            get_task_names=lambda: [n for names in tabs.values() for n in names])
        with patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=False):
            first = self._ask(panel, "Which tasks?", self._call("rank_root_causes"), done)
            known = dict(panel._task_aliases)
            front[0] = "b"
            tabs["a"] = []
            sent = self._ask(panel, "And Pump?", done)
        tools = [[m["content"] for m in ms if m["role"] == "tool"] for ms in (first[-1], sent[-1])]
        self.assertTrue(tools[0])
        self.assertEqual(tools[1], tools[0])
        self.assertNotRegex(json.dumps(sent[-1][1:], ensure_ascii=False), "Net Task|Motor|感測")
        self.assertEqual({n: panel._task_aliases[n] for n in known}, known)

    def test_a_comparison_is_not_checked_against_the_trace_in_front(self) -> None:
        front = {"findings_text": "x", "time_min": 0, "time_max": 1000, "cursors": [1, 9]}
        panel = self._panel(get_context=lambda: dict(front))
        reply = {"content": "In b the longest run is at jump:5000.", "tool_calls": []}

        def flags(ctx):
            self._ask(panel, "Which is slower?", reply,
                      ask=lambda q: panel._send_query(q, ctx))
            return panel._evidence_payload["validation"]["flags"]

        self.assertEqual(flags({"findings_text": "a vs b"}), [])
        self.assertIn("timestamp outside the trace", flags({**front, "cursors": []}))

    def _notebook_panel(self, **kwargs):
        panel = self._panel(**kwargs)
        proposals = []
        panel.set_notebook_proposal_sink(proposals.append)
        panel.set_notebook_collab({"investigation_title": "T"})
        return panel, proposals

    def test_notebook_proposal_in_prose_or_with_a_tool_call(self) -> None:
        text = ('{"schema": "btf-viewer-nb-proposal/1", "summary": "s",'
                ' "operations": [{"op": "add_note"}]}')
        for replies in (
            [{"content": f"Here is my proposal: {text} Done.", "tool_calls": []}],
            [{"content": f"```json\n{text}\n```", "tool_calls": []}],
            [self._call("rank_root_causes", text), {"content": "Done.", "tool_calls": []}],
        ):
            panel, proposals = self._notebook_panel(
                on_execute_tools=lambda calls: [{"ok": True} for _ in calls])
            self._ask(panel, "Help", *replies,
                      ask=lambda q, p=panel: p.ask_notebook(q, "DIGEST"))
            self.assertEqual([p["operations"] for p in proposals], [[{"op": "add_note"}]])

    def test_failed_notebook_question_comes_back_without_the_digest(self) -> None:
        ctx = {"findings_text": "x", "tasks": ["Motor[7]"]}
        panel, _ = self._notebook_panel(
            get_context=lambda: dict(ctx),
            get_settings=lambda: {"enabled": "true", "redact_task_names": "true"})
        done = {"content": "Done.", "tool_calls": []}
        with patch("btf_viewer_pkg.ai_assistant.is_local_ai_host", return_value=False):
            self._ask(panel, "Why Motor?", RuntimeError("HTTP 503: x"),
                      ask=lambda q: panel.ask_notebook(q, "DIGEST"))
            self.assertEqual(panel._input.toPlainText(), "Why Motor?")
            # Send again: the digest goes along, but not into the log.
            sent = self._ask(panel, "", done, ask=lambda _q: panel.send_current())
            self.assertIn("DIGEST", sent[0][-1]["content"])
            self.assertNotIn("DIGEST", panel._log.toPlainText())
            panel.clear_conversation()
            sent = self._ask(panel, "Why Motor?", done)
        self.assertNotIn("DIGEST", json.dumps(sent))


if __name__ == "__main__":
    unittest.main()
