#!/usr/bin/env python3
"""Settings → AI → Test connection parity (``ai_test_connection`` vs Rust
``client::test_connection``) against a scripted 127.0.0.1 mock."""
import json
import os
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ai_dump  # noqa: E402,F401
from btf_viewer_pkg import ai_assistant as A  # noqa: E402

MODELS = {"data": [{"id": "qwen3.5:9b"}, {"id": "llama3:8b"}] + [{"id": f"m{i}"} for i in range(14)]}


def chat(content=None, calls=None):
    msg = {"role": "assistant", "content": content}
    if calls:
        msg["tool_calls"] = [{"id": f"c{i}", "type": "function", "function": {"name": n, "arguments": "{}"}} for i, n in enumerate(calls)]
    return {"choices": [{"message": msg}]}


SCEN = {
    "ok2": {"models": (200, MODELS), "probe": (200, chat('{"ok":true}')), "tools": (200, chat(None, ["btf_ping", "btf_pong"]))},
    "ok1": {"models": (200, MODELS), "probe": (200, chat("```json\n{\"ok\": true}\n```")), "tools": (200, chat(None, ["btf_ping"]))},
    "notools": {"models": (200, MODELS), "probe": (200, chat("sure thing, here you go")), "tools": (200, chat("PONG"))},
    "toolerr": {"models": (200, MODELS), "probe": (200, chat("")), "tools": (500, {"error": "boom"})},
    "nomodels": {"models": (404, {"error": "nope"}), "probe": (200, chat("hi")), "tools": (200, chat("PONG"))},
    "missing": {"models": (200, {"data": [{"id": "other:1b"}] + [{"id": f"x{i}"} for i in range(13)]}), "probe": (200, chat("x")), "tools": (200, chat("x"))},
    "chat500": {"models": (200, MODELS), "probe": (503, {"error": {"message": "The model is overloaded.", "code": 503}}), "tools": (200, chat("x"))},
    "chat401": {"models": (200, MODELS), "probe": (401, {"error": "bad key"}), "tools": (200, chat("x"))},
}


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, code, obj):
        data = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        scen = self.path.strip("/").split("/")[0]
        self._send(*SCEN[scen]["models"])

    def do_POST(self):
        scen = self.path.strip("/").split("/")[0]
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
        self._send(*SCEN[scen]["tools" if body.get("tools") else "probe"])


def main():
    rs = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "target", "release", "btf-ai-settings-dump")
    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    cases = [(f"http://127.0.0.1:{port}/{s}/v1", "qwen3.5:9b", "ollama") for s in SCEN]
    cases += [(f"http://127.0.0.1:{port}/ok2/v1", "llama3", "ollama"), (f"http://127.0.0.1:{port}/ok2/v1", "", "ollama"),
              ("http://127.0.0.1:9/v1", "qwen3.5:9b", "ollama"), ("https://api.example.invalid/v1", "x", "custom")]
    bad = 0
    for url, model, preset in cases:
        prog = []
        try:
            py = {"ok": A.ai_test_connection(url, model, preset_id=preset, on_progress=prog.append), "progress": prog}
        except RuntimeError as exc:
            py = {"error": str(exc), "progress": prog}
        out = subprocess.run([rs, "--test-conn", url, model, preset], capture_output=True, text=True,
                             env={k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")})
        r = json.loads(out.stdout)
        ok = py == r
        bad += not ok
        print(("OK  " if ok else "FAIL"), url.split(str(port))[-1], model or "(default)")
        if not ok:
            print("   py:", json.dumps(py, ensure_ascii=False)[:600])
            print("   rs:", json.dumps(r, ensure_ascii=False)[:600])
    srv.shutdown()
    print(f"test connection: {len(cases) - bad}/{len(cases)} OK")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
