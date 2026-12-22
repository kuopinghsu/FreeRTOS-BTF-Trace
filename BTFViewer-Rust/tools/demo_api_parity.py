#!/usr/bin/env python3
"""Guided demo: the same actions in the Python and the Rust app.

Starts both apps on TRACE with their localhost demo API on, posts one action
after the other to both and compares the answers and the view state each one
leaves behind (cursors, visible range, view mode, highlight, open sections…).

    tools/demo_api_parity.py [TRACE] [--shots DIR --script ACTIONS.json]

Settings are scratch files, API keys are taken out of the environment and nothing is played.
"""
import argparse
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
RUST = os.path.join(ROOT, "target", "release", "btf-viewer-rs")
DEFAULT = os.path.join(ROOT, "..", "tracedata", "example-4cores.btf.gz")
SIZE = "1600x1000"


def serve_python(trace: str, rc: str) -> int:
    sys.path.insert(0, HERE)
    from notebook_render import _load_pkg
    mw, cli = _load_pkg(True)
    mw._RcSettings.RC_PATH = rc
    own = mw.MainWindow._demo_handle

    def handle(self, payload):
        if payload.get("op") == "_state":
            return self._build_portable_session_payload()
        if payload.get("op") == "_tasks":
            return [mw._task_display_name(self._trace.task_repr.get(m, m)) for m in self._trace.tasks]
        if payload.get("op") == "_shot":
            return {"ok": self.grab().save(payload["path"])}
        if payload.get("op") == "_jump":
            self._on_segment_jump(int(payload["ns"]))
            return {}
        return own(self, payload)

    mw.MainWindow._demo_handle = handle
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    from PySide6.QtWidgets import QMessageBox
    for kind in ("information", "warning", "critical"):
        setattr(QMessageBox, kind, staticmethod(lambda *x, k=kind: print("BOX", k, x[1:3], flush=True)))
    win = mw.MainWindow()
    win.resize(*map(int, SIZE.split("x")))
    win.show()
    win._open_file(trace)
    app.exec()
    os._exit(0)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class App:
    def __init__(self, name, cmd, env):
        self.name, self.port = name, free_port()
        self.log = tempfile.NamedTemporaryFile("w+", suffix=f"-{name}.log")
        self.proc = subprocess.Popen(cmd, env={**env, "BTFVIEWER_DEMO_API": "1", "BTFVIEWER_DEMO_API_PORT": str(self.port)}, stdout=self.log, stderr=self.log)

    def post(self, payload, raw=None):
        data = raw if raw is not None else json.dumps(payload).encode()
        req = urllib.request.Request(f"http://127.0.0.1:{self.port}/demo", data=data, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return r.status, json.load(r)
        except urllib.error.HTTPError as e:
            return e.code, json.load(e)

    def wait_ready(self):
        end = time.time() + 40
        while time.time() < end and self.proc.poll() is None:
            try:
                if self.post({"op": "ping"})[1].get("result", {}).get("ready"):
                    return
            except (OSError, ValueError):
                pass
            time.sleep(0.1)
        self.log.seek(0)
        raise SystemExit(f"{self.name} did not start:\n{self.log.read()}")

    def state(self):
        """The view once it stands still."""
        last = None
        for _ in range(40):
            s = self.post({"op": "_state"})[1]["result"]
            if s["timelineViewport"] == last:
                return s
            last = s["timelineViewport"]
            time.sleep(0.12)
        return s

    def stop(self):
        self.proc.terminate()
        try:
            self.proc.wait(10)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def shots(both, folder, script):
    """`{"op": "_shot", "name": N}` saves N-python.png and N-rust.png."""
    os.makedirs(folder, exist_ok=True)
    for p in script:
        if p.get("op") == "_wait":
            time.sleep(p["s"])
            continue
        def run(x, p=p):
            q = {**p, "path": os.path.join(os.path.abspath(folder), f"{p.get('name')}-{x.name}.png")} if p["op"] == "_shot" else p
            return x.post(q)
        if p["op"] == "_shot":
            both(App.state)
        r = both(run)
        if any(c != 200 for c, _ in r):
            print(p, r)
    time.sleep(0.5)
    return 0


def compare(a, b):
    """What differs in the two view states."""
    out = []
    va, vb = a["timelineViewport"], b["timelineViewport"]
    px = max((va["timeEnd"] - va["timeStart"]) / max(va["canvasW"] - 160, 1), 1.0)
    # The two timelines are not the same number of pixels wide.
    slack = px * (abs(va["canvasW"] - vb["canvasW"]) + 4)
    for k in ("timeStart", "timeEnd"):
        m = vb[k] - va[k]
        if abs(m) > slack:
            out.append(f"{k}: {va[k]} / {vb[k]} ({m / px:.0f} px)")
    for k in ("showGrid", "showSti", "showCpuLoad", "viewMode"):
        if a["timelineOptions"].get(k) != b["timelineOptions"].get(k):
            out.append(f"{k}: {a['timelineOptions'].get(k)} / {b['timelineOptions'].get(k)}")
    for k in ("cursors", "marks", "findQuery", "findMode", "pinnedHighlightKey", "scopeToCursors", "openPlot"):
        if (a.get(k) or None) != (b.get(k) or None):
            out.append(f"{k}: {a.get(k)} / {b.get(k)}")
    ca, cb = a["statsSectionCollapsed"], b["statsSectionCollapsed"]
    diff = [k for k in sorted(set(ca) | set(cb)) if bool(ca.get(k, True)) != bool(cb.get(k, True))]
    if diff:
        out.append(f"open sections: {[k for k in diff if not ca.get(k, True)]} / {[k for k in diff if not cb.get(k, True)]}")
    return out


def actions(state, tasks):
    t0 = state["timelineViewport"]["timeStart"]
    span = state["timelineViewport"]["timeEnd"] - t0
    at = lambda f: int(t0 + span * f)  # noqa: E731
    a, b, last = tasks[0], tasks[len(tasks) // 2], tasks[-1]
    yield from (
        {"op": "health"}, {"op": "highlight", "task": b}, {"op": "highlight", "name": last.lower()}, {"op": "highlight", "task": "nobody"},
        {"op": "cursors", "times": [at(.3), at(.4)], "zoom": "true"}, {"op": "highlight", "task": a}, {"op": "clear_highlight"},
        {"op": "cursors", "times": f"{at(.1)};{at(.2)},{at(.35)}", "limit": 0}, {"op": "fit"}, {"op": "zoom_out"}, {"op": "zoom_in"}, {"op": "zoom_in"},
        {"op": "limit"}, {"op": "limit", "enabled": "off"}, {"op": "limit", "on": 1},
        {"op": "zoom_range", "start": f"{at(.5)}", "end": at(.55)}, {"op": "zoom_1to1"}, {"op": "zoom_view"},
        {"op": "zoom_range", "times": [f"{at(.2) / 1e6:.6f} ms", at(.25)], "unit": "ns"}, {"op": "move_view", "time": at(.7)}, {"op": "move_view", "time": "0", "task": last},
        {"op": "move_view", "task": b}, {"op": "move_view", "time": at(.5) / 1e9, "unit": "s", "task": a}, {"op": "move_view"},
        {"op": "jump_wcet", "task": a}, {"op": "jump_wcet", "task": b}, {"op": "clear_highlight"},
        # Without a cursor Tab starts at the view's left edge, which is not the same place.
        {"op": "zoom_range", "start": at(.5), "end": at(.52)}, {"op": "cursors", "times": [at(.51)], "limit": 0},
        {"op": "tab_nav"}, {"op": "tab_nav", "forward": "false"}, {"op": "tab_nav"}, {"op": "tab_nav"},
        {"op": "clear_highlight"}, {"op": "zoom_range", "start": at(.2), "end": at(.21)}, {"op": "cursors", "times": [at(.205)]}, {"op": "tab_nav", "forward": False}, {"op": "tab_nav"},
        {"op": "view_mode", "mode": "Core"}, {"op": "tab_nav"}, {"op": "tab_nav"}, {"op": "tab_nav", "forward": 0}, {"op": "highlight", "task": b}, {"op": "highlight", "task": "C1"},
        {"op": "tab_nav"}, {"op": "jump_wcet", "task": b}, {"op": "move_view", "task": last}, {"op": "view", "name": "task"}, {"op": "highlight", "task": "Core_0"}, {"op": "view_mode"},
        {"op": "cpu_load", "on": "false"}, {"op": "load"}, {"op": "stats_section", "id": "health"}, {"op": "stats_section", "ids": ["tasks", "cores", "nope"]},
        {"op": "stats_section", "id": "cores", "expand": "false", "collapse_others": "false"}, {"op": "stats_section", "id": "exec;block", "scroll": "block"},
        {"op": "stats_section", "section": "worst", "scroll": "top"}, {"op": "stats_section"}, {"op": "stats_section", "expand": "0", "collapse_others": 1},
        {"op": "set_text", "target": "stats_find", "text": "tri"}, {"op": "press_enter", "target": "stats_find"},
        {"op": "focus_widget", "target": "stats_find"}, {"op": "set_text", "target": "stats_find", "text": "mutex"}, {"op": "press_enter", "name": "stats_section_find"},
        {"op": "show_message", "text": "  Hello  "}, {"op": "clear_message"}, {"op": "show_message"}, {"op": "clear_message", "animate": "false"},
        {"op": "panel", "name": "Marks"}, {"op": "panel", "tab": "legend"}, {"op": "panel"}, {"op": "find", "query": a.split("[")[0]}, {"op": "find", "text": "TICK", "next": "false"}, {"op": "find", "clear": 1},
        {"op": "tick_dist"}, {"op": "tick_dist", "action": "close"}, {"op": "heatmap", "mode": "chord"}, {"op": "heatmap", "close": "yes"}, {"op": "chord", "open": 0}, {"op": "corridor"}, {"op": "heatmap", "action": "hide"},
        {"op": "notebook"}, {"op": "investigation_notebook", "action": "scaffold"}, {"op": "notebook", "action": "dismiss"}, {"op": "notebook", "close": True},
        {"op": "analysis"}, {"op": "analysis", "close": "true"}, {"op": "analysis", "action": "close"},
        {"op": "settings", "page": "layout"}, {"op": "settings", "close": 1}, {"op": "ui", "action": "settings", "page": "AI", "open": "true"}, {"op": "command", "name": "settings", "close": "1"},
        {"op": "ui", "action": "zoom_view"}, {"op": "ui", "command": "limit", "on": False}, {"op": "clear_bookmarks"}, {"op": "clear_annotations"},
        # Mistakes.
        {}, {"op": "nope"}, {"op": "ui"}, {"op": "ui", "action": "ui"}, {"op": "panel", "name": "x"}, {"op": "view_mode", "mode": "Both"}, {"op": "target", "name": "x"},
        {"op": "cursors"}, {"op": "cursors", "times": ""}, {"op": "cursors", "times": "1 parsec"}, {"op": "cursors", "times": "a,b", "unit": "ms"}, {"op": "cursors", "times": [1], "unit": "h"},
        {"op": "zoom_range", "times": "5"}, {"op": "zoom_range", "start": "", "end": 3}, {"op": "jump_wcet"}, {"op": "jump_wcet", "task": "nobody"},
        {"op": "move_view", "time": "soon"},
    )


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace", nargs="?", default=DEFAULT)
    ap.add_argument("--serve-python", metavar="RC")
    ap.add_argument("-v", action="store_true")
    ap.add_argument("--theme", default="dark")
    ap.add_argument("--shots", metavar="DIR", help="no comparison: run the actions of --script in both and save a picture of each `_shot`")
    ap.add_argument("--script", metavar="JSON", help="a file with the list of actions")
    a = ap.parse_args()
    trace = os.path.abspath(a.trace)
    if a.serve_python:
        return serve_python(trace, a.serve_python)
    env = {k: v for k, v in os.environ.items() if not k.upper().endswith("_API_KEY")}
    bad = n = 0
    with tempfile.TemporaryDirectory(prefix="demo-parity-") as tmp:
        rcs = [os.path.join(tmp, f"{x}.rc") for x in ("py", "rs")]
        for rc in rcs:
            open(rc, "w").write("[window]\nwidth = %s\nheight = %s\nx = 40\ny = 40\n[view]\ntheme = %s\n" % (*SIZE.split("x"), a.theme) + "[ai]\npreset = custom\ncustom_base_url = http://127.0.0.1:9/v1\n[stats]\npinned_sections = migrations\n")
        apps = []
        try:
            apps.append(App("python", [sys.executable, os.path.abspath(__file__), trace, "--serve-python", rcs[0]], env))
            apps.append(App("rust", [RUST, trace], {**env, "BTF_VIEWER_RC": rcs[1], "BTF_VIEWER_TEST_SIZE": SIZE, "BTF_VIEWER_TEST_STATE": "1"}))
            for x in apps:
                x.wait_ready()
            py = apps[0]
            pool = ThreadPoolExecutor(2)
            both = lambda f: list(pool.map(f, apps))  # noqa: E731
            first = both(App.state)
            for d in compare(*first):
                bad += 1
                print("DIFF at the start:", d)
            if a.shots:
                return shots(both, a.shots, json.load(open(a.script, encoding="utf-8")))
            tasks = py.post({"op": "_tasks"})[1]["result"]
            for p in actions(first[0], tasks):
                n += 1
                ra, rb = both(lambda x: x.post(p))
                states = both(App.state)
                diffs = compare(*states)
                if a.v:
                    print("view", *[{k: v for k, v in st["timelineViewport"].items() if k != "scrollX"} for st in states], states[1].get("pinnedHighlightKey"))
                if ra != rb:
                    diffs.insert(0, f"answer: {ra} / {rb}")
                if diffs:
                    bad += 1
                    print("DIFF", json.dumps(p, ensure_ascii=False))
                    for d in diffs:
                        print("     ", d)
                elif a.v:
                    print("same", json.dumps(p, ensure_ascii=False), rb[1])
            for raw in (b"", b"[1]", b"{", b'{"op": 5}'):
                n += 1
                ra, rb = both(lambda x: x.post(None, raw))
                if ra[0] != rb[0] or (ra != rb and "invalid JSON" not in str(ra)):
                    bad += 1
                    print("DIFF", raw, ra, rb)
        finally:
            for x in apps:
                x.stop()
    print(f"demo actions: {n} compared, {bad} differ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
