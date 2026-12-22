#!/usr/bin/env python3
"""AI panel conversation parity: Python ``AiAssistantPanel`` vs Rust
``btf_core::ai::session::Session`` against one scripted local mock LLM.

    python3 tools/ai_session_parity.py TRACE [--rs target/release/btf-ai-session-dump]

Both sides run the same scenarios (template runs, tool rounds, the agent
round limit, errors, follow-ups) with the same deterministic tool executor;
every request body each side POSTs is compared byte for byte, then the
resulting log entries / status / cost / plan / template history.
Nothing leaves 127.0.0.1; ``*_API_KEY`` env vars are stripped.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ai_dump  # noqa: E402  (installs the BTFViewer package path)

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402


def call(cid, name, args):
    return {"id": cid, "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}


def calls(*cs, content=None):
    return (200, {"choices": [{"finish_reason": "tool_calls", "message": {
        "role": "assistant", "content": content, "tool_calls": list(cs)}}],
        "usage": {"prompt_tokens": 120, "completion_tokens": 9}})


def text(t):
    return (200, {"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": t}}],
                  "usage": {"prompt_tokens": 1500, "completion_tokens": 42, "total_tokens": 1542}})


SCRIPTS = {
    "verify_tools": [
        calls(call("c1", "set_cursors", {"timestamps": [1000, 2000]}),
              call("c2", "highlight_task", {"task_name_or_id": "T1"}),
              call("c3", "nextstep:open_stats", {"section": "x"}),
              call("c4", "zoom_to_range", {}), content="Placing cursors."),
        calls(call("c5", "query_raw_metric", {"task": "T1", "metric": "wcet"})),
        text("WCET peaks at jump:1500 — see **T1**."),
        text("Latency is fine."),
    ],
    "agent_limit": [calls(call(f"z{i}", "zoom_to_range", {"start_time": 1, "end_time": 9 + i})) for i in range(10)]
    + [text("final")],
    "zh_compact": [text("摘要 jump:12")],
    "err503": [(503, {"error": {"code": 503, "message": "The model is overloaded.", "status": "UNAVAILABLE"}})],
    "region": [text("Region looks idle.")],
    "ask_followups": [text("Balanced."), text("Still balanced."), text("Third.")],
    "full_mode": [calls(call("f1", "search_timeline", {"query": "IDLE"})), text("ok")],
    "interpret": [text("CS[12] is preempted by MX[26] at jump:1500.")],
    "empty_after_tools": [
        calls(call("e1", "investigate", {"finding_id": "exec_max"}),
              call("e2", "verify_claim", {"claim": "CS[12] misses its deadline"})),
        (200, {"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": ""}}],
               "usage": {"prompt_tokens": 10, "completion_tokens": 0}}),
    ],
    "compare_section": [text("Sync regressed.")],
    "compare_summary": [text("Overall neutral.")],
    "compare_template": [text("Compared.")],
    "compare_one_tab": [text("unused")],
    "compare_same": [text("unused")],
    "validate": [text("VALIDATED")],
    "notebook_collab": [
        text("Two explanations fit.\n\n```json\n" + json.dumps({
            "schema": "btf-viewer-nb-proposal/1", "summary": "Draft explanations",
            "operations": [{"op": "add", "role": "hypothesis", "title": "CS[12] is preempted by MX[26]"}],
        }) + "\n```\n"),
        text("Plain follow-up."),
    ],
    "next_step": [
        calls(call("n1", "investigate", {"finding_id": "exec_max"}),
              call("n2", "verify_claim", {"claim": "CS[12] misses its deadline"})),
        text("CS[12] peaks at jump:1500.\nnextstep: {Inspect CS[12] preemption around jump:1500}"),
        text("Checked the generated step."),
        text("Checked the prose step."),
    ],
}

NB_HEADER = {"investigation_title": "Why is CS[12] slow?", "status_label": "Open", "trace": "t.btf",
             "scope": "Full trace", "evidence_count": 2, "selected_count": 1}
NB_DIGEST = "## Question\nWhy is CS[12] slow?\n\n## Evidence\n- E1 CS[12] Max 4.1 ms at jump:1500\n- E2 MX[26] preempts CS[12]"

RECORD = {}
COUNT = {}
LOCK = threading.Lock()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_POST(self):
        side, scen = self.path.strip("/").split("/")[:2]
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode("utf-8")
        with LOCK:
            RECORD.setdefault((side, scen), []).append(body)
            i = COUNT.get((side, scen), 0)
            COUNT[(side, scen)] = i + 1
        script = SCRIPTS[scen]
        status, resp = script[min(i, len(script) - 1)]
        data = json.dumps(resp, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def scenarios(port, side, ctx_full, ctx_region, cmp_tabs=None):
    def cfg(scen, lang="English", mode="balanced"):
        return {"enabled": "true", "preset": "ollama", "ollama_base_url": f"http://127.0.0.1:{port}/{side}/{scen}/v1",
                "ollama_model": "qwen3.5:9b", "response_language": lang, "context_mode": mode,
                "mcp_log": "false", "extra_presets": "[]"}
    return [
        {"name": "verify_tools", "cfg": cfg("verify_tools"), "context": ctx_full,
         "steps": [{"kind": "template", "id": "verify"}, {"kind": "send", "text": "And the latency of T1?"}]},
        {"name": "agent_limit", "cfg": cfg("agent_limit"), "context": ctx_full, "steps": [{"kind": "start"}]},
        {"name": "zh_compact", "cfg": cfg("zh_compact", "Traditional Chinese (繁體中文)", "compact"), "context": ctx_full,
         "steps": [{"kind": "template", "id": "findings", "finding_id": "F1", "extra": "Focus on CPU."}]},
        {"name": "err503", "cfg": cfg("err503"), "context": ctx_full, "steps": [{"kind": "template", "id": "triage"}]},
        {"name": "region", "cfg": cfg("region", "Japanese (日本語)"), "context": ctx_region,
         "steps": [{"kind": "template", "id": "explain_region"}]},
        {"name": "ask_followups", "cfg": cfg("ask_followups", "English", "compact"), "context": ctx_full,
         "steps": [{"kind": "ask", "text": "Summarize core balance"}, {"kind": "send", "text": "more?"},
                   {"kind": "send", "text": "and again?"}]},
        {"name": "full_mode", "cfg": cfg("full_mode", "English", "full"), "context": ctx_full,
         "steps": [{"kind": "template", "id": "latency"}]},
        # Free-form first Ask → interpret_investigation_query → Investigate.
        {"name": "interpret", "cfg": cfg("interpret"), "context": ctx_region,
         "steps": [{"kind": "send", "text": "Why is CS[12] slow here?"}]},
        # Evidence tools, then an empty assistant message (on_err evidence path).
        {"name": "empty_after_tools", "cfg": cfg("empty_after_tools", "Traditional Chinese (繁體中文)"),
         "context": ctx_full, "steps": [{"kind": "template", "id": "verify"}]},
        # Trace Compare → Ask AI about this / Validate experiment… / the AI
        # panel's compare template (MainWindow._ai_build_compare_context).
        {"name": "compare_section", "cfg": cfg("compare_section"), "context": ctx_full, "compare_tabs": cmp_tabs,
         "steps": [{"kind": "trace_compare", "a": 0, "b": 1, "section": "Sync"}]},
        {"name": "compare_summary", "cfg": cfg("compare_summary", "Japanese (日本語)"), "context": ctx_full,
         "compare_tabs": cmp_tabs, "steps": [{"kind": "trace_compare", "a": 1, "b": 0, "section": "Summary"}]},
        {"name": "compare_template", "cfg": cfg("compare_template"), "context": ctx_full, "compare_tabs": cmp_tabs,
         "steps": [{"kind": "template", "id": "compare"}]},
        {"name": "compare_one_tab", "cfg": cfg("compare_one_tab"), "context": ctx_full,
         "compare_tabs": cmp_tabs[:1], "steps": [{"kind": "trace_compare", "a": 0, "b": 1, "section": ""}]},
        {"name": "compare_same", "cfg": cfg("compare_same"), "context": ctx_full, "compare_tabs": cmp_tabs,
         "steps": [{"kind": "validate", "a": 1, "b": 1}]},
        {"name": "validate", "cfg": cfg("validate", "English", "compact"), "context": ctx_full,
         "compare_tabs": cmp_tabs, "steps": [{"kind": "validate", "a": 0, "b": 1}]},
        # Investigation Notebook collaboration: digest folded into the sent
        # query only, 4096-token floor, proposal + reply routed to the sinks;
        # cleared banner → normal budget, no routing.
        {"name": "notebook_collab", "cfg": cfg("notebook_collab", "English", "compact"), "context": ctx_full,
         "steps": [{"kind": "nb_collab", "header": NB_HEADER, "digest": NB_DIGEST},
                   {"kind": "ask_notebook", "text": "Suggest explanations", "context": NB_DIGEST},
                   {"kind": "nb_clear"}, {"kind": "send", "text": "and now?"}]},
        # Evidence card "Run" links: btfnext:run/0 then btfnext:text/0.
        {"name": "next_step", "cfg": cfg("next_step"), "context": ctx_full,
         "steps": [{"kind": "template", "id": "verify"}, {"kind": "next", "action": "run", "index": 0},
                   {"kind": "next", "action": "text", "index": 0}]},
    ]


def fake_execute(log):
    def run(host_tools):
        log.append([{"name": t.get("name"), "arguments": t.get("arguments"), "error": t.get("error") or ""}
                    for t in host_tools])
        out = []
        for t in host_tools:
            name = str(t.get("name") or "")
            if t.get("error"):
                out.append(T.tool_result_payload(False, str(t.get("error"))))
            elif name == "highlight_task":
                out.append({"ok": False, "message": "No such task"})
            else:
                out.append({"ok": True, "message": f"ran {name}", "data": {"rows": [{"label": f"row {name}"}]}})
        return out
    return run


class _Scene:
    def __init__(self, cur):
        self._cur = list(cur)

    def cursor_times(self):
        return list(self._cur)


class _Tab:
    def __init__(self, path, trace, cursors):
        self.path, self.trace = path, trace
        self.view = type("V", (), {})()
        self.view._scene = _Scene(cursors)


class _Win:
    """Just enough of MainWindow for the real ``_ai_build_compare_context``."""

    def __init__(self, tabs):
        self._tabs = tabs

    def _remember_trace_compare(self, *a, **k):
        pass


def compare_win(cmp_tabs):
    cache = {}
    tabs = []
    for t in cmp_tabs or []:
        if t["path"] not in cache:
            cache[t["path"]] = parse_btf(t["path"])
        tabs.append(_Tab(t["path"], cache[t["path"]], t["cursors"]))
    return _Win(tabs)


def run_python(scens):
    from PySide6.QtWidgets import QApplication
    from btf_viewer_pkg.mainwindow import MainWindow
    app = QApplication.instance() or QApplication(sys.argv)
    out = []
    for sc in scens:
        cfg = dict(sc["cfg"])
        log = []
        ctx = sc["context"]
        win = compare_win(sc.get("compare_tabs"))
        tabs_list = ([{"index": i, "name": os.path.basename(t.path)} for i, t in enumerate(win._tabs)]
                     if sc.get("compare_tabs") is not None else [{"index": 0, "name": "t"}])
        panel = A.create_ai_assistant_panel(
            None, get_context=lambda c=ctx: dict(c), get_settings=lambda c=cfg: dict(c),
            on_save_settings=lambda patch, c=cfg: c.update(patch), on_execute_tools=fake_execute(log),
            get_loaded_tabs=lambda tl=tabs_list: list(tl),
            build_compare_context=lambda a, b, sec="", w=win: MainWindow._ai_build_compare_context(w, a, b, sec))
        nb_props, nb_replies = [], []
        panel.set_notebook_proposal_sink(nb_props.append)
        panel.set_notebook_reply_sink(nb_replies.append)
        # Let the deferred init timers (_restore_investigation_session) run
        # first, as they do in the app before any user action.
        for _ in range(10):
            app.processEvents()
        for st in sc["steps"]:
            kind = st["kind"]
            if kind == "template":
                panel.query_template(st["id"], finding_id=st.get("finding_id", ""), extra=st.get("extra", ""))
            elif kind == "start":
                panel._start_investigation()
            elif kind == "ask":
                panel.ask(st["text"])
            elif kind == "trace_compare":
                panel.query_trace_compare(st["a"], st["b"], st["section"])
            elif kind == "validate":
                panel.query_validate_experiment(st["a"], st["b"])
            elif kind == "nb_collab":
                panel.set_notebook_collab(st["header"], digest=st["digest"])
            elif kind == "nb_clear":
                panel.clear_notebook_collab()
            elif kind == "ask_notebook":
                panel.ask_notebook(st["text"], st["context"])
            elif kind == "next":
                if st["action"] == "run":
                    panel._run_generated_next_step(st["index"])
                else:
                    panel._run_prose_nextstep(st["index"])
            else:
                panel._input.setPlainText(st["text"])
                panel.send_current()
            t0 = time.time()
            while time.time() - t0 < 60:
                app.processEvents()
                if not panel._busy and panel._worker is None:
                    break
                time.sleep(0.005)
            for _ in range(5):
                app.processEvents()
        lang = cfg.get("response_language") or "English"
        cm = panel._cost_meter
        meter = {k: cm.get(k, 0) for k in ("prompt_tokens", "completion_tokens", "total_tokens", "tool_calls", "trace_queries")}
        out.append({
            "name": sc["name"],
            "entries": [{
                "role": A.ai_entry_role(e), "text": A.ai_entry_text(e),
                "tools": [{"name": t.get("name"), "status": t.get("status"), "result": t.get("result", ""),
                           "error": t.get("error") or ""} for t in (A.ai_entry_tools(e) or [])],
                "turn_complete": bool(e.get("turn_complete")) if isinstance(e, dict) else False,
                "has_ctx": isinstance(e, dict) and isinstance(e.get("request_context"), dict),
            } for e in panel._entries],
            "status": panel._status.text(),
            "status_is_error": bool(getattr(panel, "_status_is_error", False)),
            "cost": meter,
            "usage_status": A.format_context_usage_status({**cm, "model_time_s": 0.0}, panel._context_mode()),
            "plan": I.format_investigation_plan_status(panel._investigation_plan, lang) if panel._investigation_plan else "",
            "recent": A.dump_recent_ai_templates(panel._recent_templates),
            "usage": A.dump_ai_template_usage(panel._template_usage),
            "input": panel._input.toPlainText(),
            "tool_log": log,
            "nb_proposals": nb_props,
            "nb_replies": nb_replies,
        })
        panel.deleteLater()
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--trace-b", default="", help="second trace for the Trace Compare scenarios")
    ap.add_argument("--rs", default=os.path.join(HERE, "..", "target", "release", "btf-ai-session-dump"))
    args = ap.parse_args()
    tr = parse_btf(args.trace)
    span = tr.time_max - tr.time_min
    lo, hi = tr.time_min + int(span * 0.2), tr.time_min + int(span * 0.45)
    ctx_full = ai_dump.build_context(tr, None, None)
    ctx_region = ai_dump.build_context(tr, lo, hi)
    ctx_full = json.loads(json.dumps(ctx_full, default=str))
    ctx_region = json.loads(json.dumps(ctx_region, default=str))
    # Trace Compare tabs: Trace A full trace, Trace B the --trace-b file (or the
    # same one) scoped to two cursors.
    tb_path = args.trace_b or args.trace
    trb = parse_btf(tb_path) if args.trace_b else tr
    sb = trb.time_max - trb.time_min
    cmp_tabs = [{"path": os.path.abspath(args.trace), "cursors": []},
                {"path": os.path.abspath(tb_path),
                 "cursors": [trb.time_min + int(sb * 0.6), trb.time_min + int(sb * 0.1), trb.time_min + int(sb * 0.3)]}]
    srv = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    py = run_python(scenarios(port, "py", ctx_full, ctx_region, cmp_tabs))
    with tempfile.TemporaryDirectory() as td:
        rin, rout = os.path.join(td, "in.json"), os.path.join(td, "out.json")
        json.dump({"scenarios": scenarios(port, "rs", ctx_full, ctx_region, cmp_tabs)}, open(rin, "w", encoding="utf-8"),
                  ensure_ascii=False)
        env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
        subprocess.run([args.rs, rin, "-o", rout], check=True, env=env)
        rs = json.load(open(rout, encoding="utf-8"))
    srv.shutdown()
    dump = os.environ.get("AI_SESSION_DUMP")
    if dump:
        json.dump({"py": py, "rs": rs, "requests": {f"{k[0]}/{k[1]}": v for k, v in RECORD.items()}},
                  open(dump, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    bad = 0
    for p, r in zip(py, rs):
        name = p["name"]
        probs = []
        pb, rb = RECORD.get(("py", name), []), RECORD.get(("rs", name), [])
        if len(pb) != len(rb):
            probs.append(f"request count py={len(pb)} rs={len(rb)}")
        for j, (a, b) in enumerate(zip(pb, rb)):
            if a != b:
                k = next((x for x in range(min(len(a), len(b))) if a[x] != b[x]), min(len(a), len(b)))
                probs.append(f"request {j} differs at {k}:\n      py=…{a[max(0, k - 100):k + 100]!r}\n      rs=…{b[max(0, k - 100):k + 100]!r}")
        # Evidence entries carry the cost line: mask its wall-clock model time.
        def norm(entries):
            out = []
            for e in entries:
                e = dict(e)
                e["text"] = re.sub(r"Model time [0-9.]+s", "Model time Ts", e["text"])
                out.append(e)
            return out
        pe, re_ = norm(p["entries"]), norm(r["entries"])
        if len(pe) != len(re_):
            probs.append(f"entry count py={len(pe)} rs={len(re_)}")
        for j, (a, b) in enumerate(zip(pe, re_)):
            for key in ("role", "tools", "turn_complete", "has_ctx", "text"):
                if a[key] != b[key]:
                    probs.append(f"entry {j} {key}: py={json.dumps(a[key], ensure_ascii=False)[:300]} "
                                 f"rs={json.dumps(b[key], ensure_ascii=False)[:300]}")
        for key in ("status", "status_is_error", "cost", "usage_status", "plan", "recent", "usage", "input", "tool_log",
                    "nb_proposals", "nb_replies"):
            if p[key] != r[key]:
                probs.append(f"{key}: py={json.dumps(p[key], ensure_ascii=False)[:400]} "
                             f"rs={json.dumps(r[key], ensure_ascii=False)[:400]}")
        if name == "notebook_collab" and (len(p["nb_proposals"]) != 1 or len(p["nb_replies"]) != 1):
            probs.append(f"expected 1 proposal + 1 reply, got {len(p['nb_proposals'])} + {len(p['nb_replies'])}")
        print(f"{'OK  ' if not probs else 'FAIL'} session {name} ({len(pb)} request(s))")
        for x in probs:
            print("   ", x)
        bad += bool(probs)
    print(f"session parity: {len(py) - bad}/{len(py)} OK")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
