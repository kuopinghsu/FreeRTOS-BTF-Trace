#!/usr/bin/env python3
"""Chat-client parity against a scripted local mock server.

    python3 tools/ai_chat_mock.py [--rs target/release/btf-ai-dump]

Starts an OpenAI-compatible mock on 127.0.0.1 (no key, nothing leaves the
machine), runs every scenario through Python ``ai_chat_completion`` and the
Rust ``btf_core::ai::client::chat_completion`` (``btf-ai-dump --chat``), then
compares the exact request bodies each side POSTed and the returned turn /
error text.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "BTFViewer"))

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402


def ok_text(text, **extra):
    body = {"id": "x", "model": "mock", "choices": [{"index": 0, "finish_reason": "stop",
            "message": {"role": "assistant", "content": text}}],
            "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}}
    body.update(extra)
    return (200, body)


def ok_calls(calls, content=None, finish="tool_calls"):
    return (200, {"choices": [{"finish_reason": finish, "message": {
        "role": "assistant", "content": content, "tool_calls": calls}}],
        "usage": {"prompt_tokens": 5, "completion_tokens": 3}})


def empty(finish="stop"):
    return (200, {"model": "gemini-x", "choices": [{"finish_reason": finish,
            "message": {"role": "assistant", "content": ""}}],
            "usage": {"completion_tokens": 0}})


CALL = {"id": "c1", "type": "function", "function": {
    "name": "set_cursors", "arguments": "{\"timestamps\": [1200, 3400.5]}"}}

SCENARIOS = {
    "text": [ok_text("Hello **world** — jump:1205000")],
    "calls": [ok_calls([CALL, {"id": "c2", "function": {"name": "nextstep:open_statistics",
                                                        "arguments": {"section": "Ready-Gap"}}}])],
    "no_tools_support": [(400, {"error": {"message": "registry.ollama.ai/x does not support tools"}}),
                         ok_text("plain answer")],
    "blind_retry": [empty(), ok_text("second try")],
    "nudge": [empty(), empty(), ok_text("after nudge")],
    "malformed": [empty("MALFORMED_FUNCTION_CALL"), ok_text("plain after malformed")],
    "all_empty": [empty(), empty(), empty()],
    "all_empty_no_tools": [empty("length"), empty("length")],
    "http503": [(503, {"error": {"code": 503, "message": "The model is overloaded.\n Please try again later.",
                                 "status": "UNAVAILABLE"}})],
    "http401": [(401, "Unauthorized")],
    "http429": [(429, [{"error": {"message": "Quota exceeded", "status": "RESOURCE_EXHAUSTED"}}])],
    "http404_html": [(404, "<!DOCTYPE html><html>nope</html>")],
    "fence": [ok_text("I'll zoom.\n```btftool\n{\"name\": \"zoom_to_range\", \"arguments\": "
                      "{\"start_time\": 900, \"end_time\": 100}}\n```\n\n\n\nDone.")],
    "gemini": [ok_calls([CALL], content="thinking", finish="stop")],
    "content_parts": [(200, {"choices": [{"message": {"role": "assistant", "content": [
        {"type": "text", "text": "part A"}, {"type": "output_text", "text": "part B"}]}}],
        "usage": {"prompt_token_count": 3, "candidates_token_count": 4}})],
    "reasoning_only": [(200, {"choices": [{"message": {"role": "assistant", "content": None,
                                                       "reasoning_content": "deep thought 繁體"}}]})],
    "filter": [(200, {"choices": [{"finish_reason": "content_filter", "message": {"content": ""}}]}),
               (200, {"choices": [{"finish_reason": "content_filter", "message": {"content": ""}}]})],
}

RECORD = {}
COUNT = {}
LOCK = threading.Lock()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _reply(self, status, body):
        raw = body if isinstance(body, str) else json.dumps(body, ensure_ascii=False)
        data = raw.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "text/plain" if isinstance(body, str) else "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        parts = self.path.strip("/").split("/")
        side, scen = parts[0], parts[1]
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n).decode("utf-8")
        with LOCK:
            RECORD.setdefault((side, scen), []).append(
                {"body": body, "auth": self.headers.get("Authorization") or ""})
            i = COUNT.get((side, scen), 0)
            COUNT[(side, scen)] = i + 1
        script = SCENARIOS[scen]
        status, resp = script[min(i, len(script) - 1)]
        self._reply(status, resp)


def build_requests(port, side):
    tools = T.ai_viewer_tools_for_mode("balanced", "investigate")
    base_msgs = [
        {"role": "system", "content": "sys ✓"},
        {"role": "user", "content": "Why is CS[22] late? 1.5e-05 ns"},
    ]
    history = base_msgs + [
        {"role": "assistant", "content": "", "tool_calls": [CALL]},
        {"role": "tool", "content": "{\"ok\":true}"},
        {"role": "assistant", "content": None, "tool_calls": [
            {"id": "c9", "function": {"name": "zoom_to_range", "arguments": {"start_time": 1, "end_time": 2}}}]},
        {"role": "tool", "tool_call_id": "c9", "content": "{\"ok\":true,\"message\":\"Zoomed\"}"},
        {"role": "user", "content": "继续"},
    ]
    reqs = []
    for scen in SCENARIOS:
        msgs = history if scen == "gemini" else base_msgs
        use_tools = scen not in ("all_empty_no_tools", "filter")
        reqs.append({
            "scenario": scen,
            "base_url": f"http://127.0.0.1:{port}/{side}/{scen}/v1",
            "model": "qwen3.5:9b" if scen != "gemini" else "gemini-flash-latest",
            "preset": "gemini" if scen == "gemini" else "ollama",
            "messages": msgs,
            "tools": tools if use_tools else [],
            "max_tokens": 500 if scen in ("text", "nudge") else None,
            "response_language": "Traditional Chinese (繁體中文)" if scen in ("nudge", "malformed") else "English",
            "timeout_s": 30.0,
        })
    return reqs


def run_python(reqs):
    out = []
    for r in reqs:
        try:
            turn = A.ai_chat_completion(
                "", base_url=r["base_url"], model=r["model"], preset=r["preset"],
                messages=json.loads(json.dumps(r["messages"])), tools=r["tools"],
                max_tokens=r["max_tokens"], response_language=r["response_language"],
                timeout_s=r["timeout_s"])
            out.append({"turn": json.loads(json.dumps(turn, default=str))})
        except Exception as exc:  # noqa: BLE001
            out.append({"error": str(exc)})
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rs", default=os.path.join(HERE, "..", "target", "release", "btf-ai-dump"))
    args = ap.parse_args()
    # The gemini scenario must not borrow a real key from the environment.
    for k in ("GEMINI_API_KEY", "OPENAI_API_KEY", "OLLAMA_API_KEY"):
        os.environ.pop(k, None)
    srv = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    py_res = run_python(build_requests(port, "py"))
    with tempfile.TemporaryDirectory() as td:
        rin, rout = os.path.join(td, "reqs.json"), os.path.join(td, "out.json")
        with open(rin, "w", encoding="utf-8") as fh:
            json.dump(build_requests(port, "rs"), fh, ensure_ascii=False)
        env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
        subprocess.run([args.rs, "--chat", rin, "-o", rout], check=True, env=env)
        rs_res = json.load(open(rout, encoding="utf-8"))
    srv.shutdown()
    bad = 0
    for i, scen in enumerate(SCENARIOS):
        pb = RECORD.get(("py", scen), [])
        rb = RECORD.get(("rs", scen), [])
        problems = []
        if len(pb) != len(rb):
            problems.append(f"request count py={len(pb)} rs={len(rb)}")
        for j, (a, b) in enumerate(zip(pb, rb)):
            if a["body"] != b["body"]:
                k = next((x for x in range(min(len(a["body"]), len(b["body"])))
                          if a["body"][x] != b["body"][x]), min(len(a["body"]), len(b["body"])))
                problems.append(f"request {j} body differs at {k}:\n    py=…{a['body'][max(0, k - 80):k + 80]!r}"
                                f"\n    rs=…{b['body'][max(0, k - 80):k + 80]!r}")
            if a["auth"] != b["auth"]:
                problems.append(f"request {j} auth py={a['auth']!r} rs={b['auth']!r}")
        pa, ra = json.dumps(py_res[i], ensure_ascii=False), json.dumps(rs_res[i], ensure_ascii=False)
        if pa != ra:
            problems.append(f"result:\n    py={pa[:700]}\n    rs={ra[:700]}")
        tag = "OK  " if not problems else "FAIL"
        print(f"{tag} chat {scen} ({len(pb)} request(s))")
        for p in problems:
            print("   ", p)
        bad += bool(problems)
    print(f"{'OK  ' if not bad else 'FAIL'} chat mock: {len(SCENARIOS) - bad}/{len(SCENARIOS)}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
