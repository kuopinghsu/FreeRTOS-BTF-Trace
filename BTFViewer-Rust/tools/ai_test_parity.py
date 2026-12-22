#!/usr/bin/env python3
"""Run ``ai-test`` of the Python app and of the Rust port on the same input and
compare stdout, stderr, exit code, the written report and, for a live run,
every request the mock server got (see tools/ai_test_parity.sh).

    python3 tools/ai_test_parity.py target/release/btf-ai-test-dump

A case is one or more command lines run one after the other in a folder of its
own, once per side. Masked: today's run ids, the "Generated:" line, and
latencies under a second (the mock answers at once).

Not covered, because the two differ: the wording of the error for a reply that
is not UTF-8, a dataset with NaN, Infinity or numbers too big for a float, a
suite file with an encoding Python does not know or with a broken DOCTYPE, and
wrong types in a dataset or an old report that is not UTF-8, on which Python
ends with a traceback.
"""
import difflib
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
PY_ROOT = os.path.realpath(os.environ.get("PY_ROOT") or os.path.join(HERE, "..", "..", "BTFViewer"))
DATA = os.path.join(PY_ROOT, "tests", "ai")
REPORT = os.path.join(PY_ROOT, "AI_BENCHMARK.md")
# No key of the user may reach a test; a case sets its own dummy ones.
ENV = {k: v for k, v in os.environ.items() if not k.upper().endswith("_API_KEY")}
ENV.update(PYTHONPATH=PY_ROOT, PYTHONDONTWRITEBYTECODE="1", QT_QPA_PLATFORM="offscreen")
# The command as `python3 -m btf_viewer_pkg` starts it, but without the wait between two tries.
PY_MAIN = """
import btf_viewer_pkg.__main__ as m
from btf_viewer_pkg import ai_assistant
ai_assistant.call_ai_with_retries.__kwdefaults__["delay_s"] = 0.0
m.main()
"""
TODAY = time.strftime("%Y-%m-%d", time.gmtime())

with open(os.path.join(DATA, "dataset.json"), encoding="utf-8") as fh:
    CASES = json.load(fh)["cases"]


# ---- mock server -----------------------------------------------------------

def reply(content=None, calls=(), usage=(1200, 80), finish="stop"):
    msg = {"role": "assistant", "content": content}
    if calls:
        msg["tool_calls"] = [{"id": f"c{i}", "type": "function", "function": {"name": n, "arguments": json.dumps(a)}}
                             for i, (n, a) in enumerate(calls)]
    body = {"choices": [{"index": 0, "finish_reason": finish, "message": msg}]}
    if usage:
        body["usage"] = {"prompt_tokens": usage[0], "completion_tokens": usage[1]}
    return 200, body


def answer(model, body, n):
    """The mock's answer by model name; ``n`` counts the requests of one side and model."""
    asked = json.dumps(body["messages"], ensure_ascii=False)
    case = next((c for c in CASES if c["question"] in asked), CASES[0])
    canned, first = case["response"], bool(body.get("tools"))
    calls = [(t, {"task": "CS[22]"}) for t in case["tools"]]
    kind = model.split(":")[0].split("/")[-1]
    if kind == "echo" or model.startswith(("gemini", "cloud")):
        return reply(canned)
    if kind == "tools":
        return reply(None, calls) if first else reply(canned, usage=(1500, 99))
    if kind == "plan":
        return reply("I will call investigate now.", calls) if first else reply(canned)
    if kind == "confident":
        return reply("CS[22] it is. Confidence: High.", calls)
    if kind == "loop":
        return reply("", calls) if first else reply("", calls[:1])
    if kind == "fence":
        return reply('Look.\n```btftool\n{"name": "investigate", "arguments": {"finding_id": "x"}}\n```') if first else reply(canned)
    if kind == "weak":
        return reply("No idea — 沒有想法. Ghost[99] at jump:5, caused by mutex contention. Confidence: High.", usage=None)
    if kind == "flaky":
        return (503, {"error": {"message": "The model is overloaded.\n Try again later."}}) if n % 3 else reply(canned)
    if kind == "down":
        return 503, {"error": {"message": "This model is currently experiencing high demand."}}
    if kind == "half":
        return reply(None, calls) if first else (400, {"error": {"message": "context | too long"}})
    if kind == "http400":
        return 400, {"error": {"message": "bad request " + "x" * 400}}
    if kind == "http401":
        return 401, "Unauthorized"
    if kind == "http404":
        return 404, "<!DOCTYPE html><html>nope</html>"
    if kind == "notools":
        return (400, {"error": {"message": f"{model} does not support tools"}}) if first else reply(canned)
    if kind == "html":
        return 200, "<html><body>\nproxy login</body></html>"
    if kind == "cut":
        return 200, '{"choices": [{"message": {"content": "abc'
    if kind == "empty":
        return reply("", usage=(7, 0))
    if kind in ("http502", "http529"):
        return int(kind[4:]), ""
    if kind == "drop":
        return 0, None
    raise ValueError(model)


class Mock(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server_address[1]}"
        self.seen, self.lock = [], threading.Lock()
        threading.Thread(target=self.serve_forever, daemon=True).start()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode("utf-8")
        body = json.loads(raw)
        with self.server.lock:
            n = 1 + sum(b == body["model"] for _, b, _, _ in self.server.seen)
            self.server.seen.append((self.path, body["model"], self.headers.get("Authorization") or "", raw))
        status, out = answer(body["model"], body, n)
        if not status:
            self.close_connection = True
            return
        data = (out if isinstance(out, str) else json.dumps(out, ensure_ascii=False)).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


# ---- cases -----------------------------------------------------------------

def suite(*models, dataset=DATA, head="", endpoint="<base-url>{URL}/v1</base-url>"):
    rows = "\n".join(m if m.startswith("<") else f'    <model id="{m}"/>' for m in models)
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<!-- test -->\n<ai-benchmark version="1">\n  <dataset>{dataset}</dataset>\n{head}'
            f"  <endpoint>{endpoint}</endpoint>\n  <models>\n{rows}\n  </models>\n</ai-benchmark>\n")


def random_dataset(seed, n):
    """Cases that mix right and wrong answers to every rule of the scorer."""
    rnd = random.Random(seed)
    tasks = ["CS[22]", "Idle[0]", "Waiter[2]", "Periodic[4]", "cs[22]", "Ghost[7]"]
    words = ["mutex", "contention", "starvation", "jitter", "migration thrash", "affinity", "caused", "due to", "because of", "not", "no",
             "never", "isn't", "without", "Period/Jitter", "waiter × owner", "Waiter-Owner", "Task-Core", "ready gap", "Response-Time",
             "Confidence: High", "confidence: low", "high.", "priority inversion", "tick", "blocking", "jump:1500", "jump:1500.5", "jump:9",
             "JUMP:2500", "wcet", "—", "延遲", "İ", "Statistics → Task Health", "queue_backlog", "crit path", "_", "\n"] + tasks
    tools = ["investigate", "detect_anomalies", "correlate_events", "what_if"]
    pages = ["period / jitter", "waiter × owner", "task × core", "response time", "ready-gap (starvation)", "queue backlog / semaphore level",
             "migrations", "critical path", "idle analysis", "", "worst events"]

    def some(seq, most):
        return [rnd.choice(seq) for _ in range(rnd.randint(0, most))]

    out = []
    for i in range(n):
        exp = {"finding_types": some(words, 3), "tasks": some(tasks, 3), "root_cause_class": rnd.choice(["", "mutex contention", "jitter", "no_causal", None]),
               "evidence": {"required_metrics": some(pages, 3)}, "allowed_tools": some(tools, 4), "pass_under": rnd.choice([0, 50, 70, 80, "90", 60.9]),
               "forbidden": rnd.choice([{}, {"invented_task_names": True}, {"out_of_scope_timestamps": True}, {"invented_task_names": True, "out_of_scope_timestamps": True}])}
        for key, seq in (("trap_phrases", words), ("root_cause_aliases", words), ("required_tools", tools)):
            if rnd.random() < 0.4:
                exp[key] = some(seq, 2)
        for key in list(exp):
            if rnd.random() < 0.1:
                del exp[key]
        case = {"id": rnd.choice([f"case_{i}", f"case_{i}", f"case_{i}", i + 1, f"長い名前_{i}"]), "trace": "x.btf", "question": f"Q{i}?", "expected": exp,
                "catalog": {"tasks": some(tasks, 4), "times": some([1500, 1500.5, 2500, 7], 3), "cursor_lo": rnd.choice([1000, None, 1500.25]), "cursor_hi": rnd.choice([2000, None, 2.4e3])},
                "tools": some(tools, 7), "response": " ".join(some(words, 14))}
        if rnd.random() < 0.1:
            case.update(case.pop("expected"))
        if rnd.random() < 0.1:
            case["actual"] = {"response": " ".join(some(words, 9)), "tools": some(tools, 3)}
        out.append(case)
    return json.dumps(out, ensure_ascii=False)


def cases():
    """``(name, files, command lines, environment)``"""
    offline = ["--dataset", DATA]
    live = ["-c", "s.xml"]
    two = ["--only-cases", "migration_thrash,period_jitter"]
    with open(REPORT, encoding="utf-8") as fh:
        report = fh.read()
    add = []

    def case(name, *runs, files=None, env=None):
        add.append((name, files or {}, [r if isinstance(r, list) else r.split() for r in runs], env or {}))

    # Offline
    case("offline default", "")
    case("offline folder", offline)
    case("offline file", ["--dataset", DATA + "/dataset.json"])
    case("offline odd path", ["--dataset", DATA + "/../ai//./"])
    for n in (0, 98, 99):
        case(f"offline fail-under {n}", offline + ["--fail-under", str(n)])
    case("offline only-cases", offline + ["--only-cases", " period_jitter , migration_thrash,,period_jitter"])
    case("offline unknown case", offline + ["--only-cases", "nope,migration_thrash,also-nope"])
    case("offline missing dataset", "--dataset nowhere/../gone.json", "--dataset /nonexistent-dir/x")
    case("offline models without config", "--models a,b")
    case("offline split folder", "--dataset d", "--dataset d --only-cases z -o r.md", files={
        "d/b.json": '{"id": "b", "response": "x"}', "d/a.json": '[{"id": "z"}, {"id": "b", "response": "late"}, 5, {"response": "no id"}, {"question": "?"}]',
        "d/package.json": "nope", "d/c.txt": "nope"})
    case("offline empty folder", "--dataset d", files={"d/package.json": "{}"})
    case("offline no cases", "--dataset d.json -o r.md", files={"d.json": "[]"})
    bad = ["", "{", "[1,]", '{"cases": 5}', "7", '"x"', '{"cases": [\r\n  {"id": "a",}\r\n]}', "\ufeff[]", "<html>", '{"a": "b\nc"}', '[{"id": "a", "expected": {"pass_under": "x"}}]', "[] []"]
    case("offline bad json", *[f"--dataset {i}.json" for i in range(len(bad))], files={f"{i}.json": t for i, t in enumerate(bad)})
    case("offline bad utf-8", *[f"--dataset {i}.json" for i in range(4)], files={"0.json": b'[{"id": "\xff"}]', "1.json": b"[\xe4\xb8", "2.json": b"\xe4\xb8(", "3.json": b"\xc3("})
    for seed in range(4):
        case(f"offline random {seed}", "--dataset d.json --fail-under 0 -o r.md", "--dataset d.json --fail-under 65 -o r.md", files={"d.json": random_dataset(seed, 400)})

    # Reports
    case("report new", offline + ["-o", "r.md"])
    case("report new only-cases", offline + two + ["-o", "r.md"])
    case("report twice", offline + ["-o", "r.md"], offline + two + ["-o", "r.md"], offline + two + ["-o", "r.md", "--replace-report"])
    case("report no folder", offline + ["-o", "no/r.md"])
    case("report is a folder", offline + ["-o", "d"], files={"d/x": ""})
    case("report merge", offline + ["-o", "r.md"], files={"r.md": report})
    case("report merge only-cases", offline + two + ["-o", "r.md"], files={"r.md": report})
    case("report merge crlf", offline + two + ["-o", "r.md"], files={"r.md": report.replace("\n", "\r\n")})
    case("report replace", offline + ["-o", "r.md", "--replace-report"], files={"r.md": report})
    case("report over other text", offline + ["-o", "a.md"], offline + ["-o", "b.md"], offline + ["-o", "c.md"], files={
        "a.md": " \n", "b.md": "# Notes\n\nhello\n", "c.md": "## Live models\n\n### `x`\n\n## Offline fixture scorer\n\n| Case |\n|--|\n| a | b |\n"})
    rnd, lines = random.Random(5), report.split("\n")
    broken = {}
    for i in range(12):
        some = [ln for ln in lines if rnd.random() > 0.08]
        broken[f"{i}.md"] = "\n".join(ln[: rnd.randint(0, len(ln))] if rnd.random() < 0.05 else ln for ln in some)
    case("report merge damaged", *[offline + two + ["-o", name] for name in broken], files=broken)

    # Suite file
    good = suite("echo")
    xml = {
        "empty": "", "text": "hello", "cut": good[:300], "tag": good.replace("</endpoint>", "</endpont>"), "amp": good.replace("/v1<", "/v1?a=1&b=2<"),
        "quote": good.replace('"echo"', "echo"), "twice": good.replace('id="echo"', 'id="echo" id="b"'), "comment": good.replace("<!-- test", "<!-- a -- b"),
        "tail": good + "<more/>", "entity": good.replace("echo", "&nope;"), "head": "\n" + good, "root": "<nope/>", "ns": '<nope xmlns="urn:x"/>',
        "decl name": good.replace("version=\"1.0\"", "versi\u00e9n=\"1.0\"", 1), "decl order": good.replace('version="1.0" ', "", 1), "noise": '"\ufffe1', "word": "<!DOC TYPE>",
        "no models": "<suite/>", "no url": "<suite><model id=\"it's\"/></suite>", "no ids": '<suite><models><model id=" "/></models></suite>', "bytes": good.encode().replace(b"echo", b"\xe9cho"),
        "ns ok": '<ai-benchmark xmlns="urn:x"><models><model id="a"/></models></ai-benchmark>',
    }
    case("xml broken", *[["-c", f"{k}.xml"] for k in xml], ["-c", "none.xml"], ["-c", "./a//b/../none.xml"], ["-c", "."], files={f"{k}.xml": v for k, v in xml.items()})
    case("xml no dataset", live, files={"s.xml": suite("echo", dataset="tests/none")})
    case("xml dataset by suite", ["-c", "sub/s.xml", "--fail-under", "0"], files={"sub/s.xml": suite("echo", dataset="d.json"), "sub/d.json": '[{"id": "a"}]'})
    case("xml dataset by cwd", ["-c", "sub/s.xml", "--fail-under", "0"],
         files={"sub/s.xml": suite("echo", dataset="d.json"), "sub/d.json": '[{"id": "a"}]', "d.json": '[{"id": "b"}]'})
    case("xml spelling", live + two + ["-o", "r.md"], files={"s.xml": f"""<suite><!-- one --><fail_under> 60 </fail_under><dataset>{DATA}</dataset>
  <defaults insecure="YES" timeout-s="1_0"><url>{{URL}}/api/</url><!-- c --><api_key> 'Bearer dummy-1' </api_key></defaults>
  <model name="echo:n"/><model>echo:<!-- c -->t</model><model/><model id="echo:u" base_url="{{URL}}/v1/chat/completions" tls_verify="on" preset="gemini"/>
  <model id="echo:v" tls-verify=""><tls-verify value="no"/><timeout>x</timeout><preset>custom</preset><api-key env="BENCH_KEY">xxx</api-key></model>
  <model id="echo:w"><tls-verify>secure</tls-verify><base-url>{{URL}}</base-url></model></suite>"""}, env={"BENCH_KEY": "dummy-2"})

    # Live
    every = suite("tools", "plan", "weak", "gemini-3.7-flash", "echo:27b", head="  <fail-under>0</fail-under>\n  <output> out.md </output>\n")
    case("live full", live, files={"s.xml": every})
    case("live full again", live, live, files={"s.xml": suite("tools", "weak", head="  <output>out.md</output>\n<fail-under>50</fail-under>")})
    case("live fail-under 0", live + two + ["--fail-under", "0"], files={"s.xml": suite("echo", "weak", "down")})
    case("live fail-under 99", live + two + ["--fail-under", "99"], files={"s.xml": suite("echo")})
    case("live turns", live + ["-o", "r.md"], files={"s.xml": suite("confident", "loop", "fence", "empty")})
    errors = ["flaky", "down", "half", "http400", "http401", "http404", "notools", "html", "cut", "empty", "drop", "http502", "http529"]
    case("live errors", live + two + ["-o", "r.md"], live + two[:1] + ["migration_thrash", "--models", "http401,half", "-o", "r.md"], files={"s.xml": suite(*errors)})
    case("live no server", live + two + ["-o", "r.md"], files={"s.xml": suite("echo", endpoint="<base-url>http://127.0.0.1:9/v1</base-url>")})
    case("live compare-context", live + two + ["--compare-context", "-o", "r.md"], live + two + ["--models", "echo", "--context-mode", "compact", "-o", "r.md"],
         files={"s.xml": suite("tools", "echo", "weak")})
    for mode in ("compact", "balanced", "full", "full evidence", "compact,balanced,full", "full, compact", "compact,", " compact , full,compact", "compact,nope", "nope", "ALL", "low max"):
        case(f"live context-mode {mode}", live + two + ["--context-mode", mode, "-o", "r.md"], files={"s.xml": suite("tools")})
    case("live base-url", live + two + ["--base-url", "{URL}/other/chat/completions/", "--insecure"], files={"s.xml": suite("echo", endpoint="<base-url>https://api.example.invalid/v1</base-url>")})
    case("live models", *[live + two + ["--models", m] for m in ("echo", " weak , echo ,", "echo,echo", "nope,echo,nada")],
         files={"s.xml": suite("tools", "echo", "weak", '<model id="echo" preset="custom"><base-url>{URL}/second/v1</base-url></model>')})
    case("live unknown case", live + ["--only-cases", "x"], files={"s.xml": suite("echo")})
    remote = '<model id="{}" optional="{}"><base-url>https://api.example.invalid/v1</base-url>{}</model>'
    optional = suite("echo", remote.format("cloud-a", "true", '<api-key env="BENCH_KEY"/>'), remote.format("cloud-b", "yes", ""), '<model id="echo:o" opt="1"/>')
    case("live optional", live + two, live + ["--models", "cloud-a"], live + ["--models", "echo,cloud-b"], files={"s.xml": optional})
    case("live optional with key", live + two + ["--base-url", "{URL}"], files={"s.xml": optional}, env={"BENCH_KEY": '"dummy-3"', "GEMINI_API_KEY": "dummy-4"})
    case("live only optional", live, files={"s.xml": suite(remote.format("cloud-a", "on", ""))})
    case("live shared key", live + two, files={"s.xml": suite("echo", '<model id="echo:k"><api-key>your-api-key</api-key></model>', '<model id="echo:e"><api-key env="BENCH_KEY"/></model>')},
         env={"OLLAMA_API_KEY": "dummy-5"})
    case("live missing key", live + two, files={"s.xml": suite("echo", remote.format("cloud-a", "", '<api-key env="BENCH_KEY"/>'))})
    case("live report merge", live + ["-o", "r.md"], live + two + ["-o", "r.md", "--context-mode", "balanced"], live + two + ["-o", "r.md", "--replace-report"],
         files={"s.xml": suite("gemini-3.7-flash", "echo"), "r.md": report})
    case("live random", live + ["--fail-under", "0", "-o", "r.md"], files={"s.xml": suite("tools", dataset="d.json"), "d.json": random_dataset(9, 60)})
    return add


# ---- run -------------------------------------------------------------------

def mask(text):
    text = re.sub(r"\d{4}-\d\d-\d\d-\d{6}", lambda m: "RUN" if m[0][:10] >= TODAY else m[0], text)
    return re.sub(r"\b0\.\d(?=s\b)", "T", re.sub(r"(?m)^Generated: .*$", "Generated: NOW", text))


def run_side(side, exe, folder, spec, mock):
    """Everything one side left behind, as ``{what: text}``."""
    _, files, runs, env = spec
    fill = lambda t: t.replace("{URL}", mock.url)
    for name, body in files.items():
        path = os.path.join(folder, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as fh:
            fh.write(body if isinstance(body, bytes) else fill(body).encode("utf-8"))
    cmd = [sys.executable, "-c", PY_MAIN, "ai-test"] if side == "py" else [exe, "--default-dataset", DATA, "--retry-delay", "0"]
    out, mock.seen = {}, []
    for i, args in enumerate(runs):
        p = subprocess.run(cmd + [fill(a) for a in args], cwd=folder, env={**ENV, **env}, capture_output=True, timeout=120)
        for what, data in (("stdout", p.stdout), ("stderr", p.stderr), ("exit code", str(p.returncode).encode())):
            out[f"{what} {i}"] = data.decode("utf-8", "replace").replace(folder, "FOLDER")
        for name in sorted(os.listdir(folder)):
            if name.endswith(".md") and os.path.isfile(os.path.join(folder, name)):
                with open(os.path.join(folder, name), "rb") as fh:
                    out[f"{name} {i}"] = fh.read().decode("utf-8").replace(folder, "FOLDER")
    # One line per message, so that a difference is easy to see.
    out["requests"] = "\n".join(f"{path} {auth}\n{raw}" for path, _, auth, raw in mock.seen)
    return {k: mask(v) for k, v in out.items()}, len(mock.seen)


def main():
    exe = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "target", "release", "btf-ai-test-dump"))
    root = os.environ.get("AI_TEST_PARITY_OUT")
    keep = bool(root)
    root = os.path.realpath(root or tempfile.mkdtemp(prefix="btf-ai-test-parity."))
    only, verbose = os.environ.get("ONLY", ""), bool(os.environ.get("VERBOSE"))

    def both(spec):
        mock, got = Mock(), {}
        base = os.path.join(root, re.sub(r"\W+", "-", spec[0]))
        shutil.rmtree(base, ignore_errors=True)
        for side in ("py", "rs"):
            folder = os.path.join(base, side)
            os.makedirs(folder)
            got[side], asked = run_side(side, exe, folder, spec, mock)
        mock.shutdown()
        return spec, got["py"], got["rs"], asked

    bad = runs = requests = compared = 0
    specs = [s for s in cases() if only in s[0]]
    with ThreadPoolExecutor(min(8, os.cpu_count() or 4)) as pool:
        for spec, py, rs, asked in pool.map(both, specs):
            wrong = [k for k in dict.fromkeys([*py, *rs]) if py.get(k) != rs.get(k)]
            bad += bool(wrong)
            runs += len(spec[2])
            requests += asked
            compared += len(py)
            print(f"{'FAIL' if wrong else 'OK  '} {spec[0]}" + (f": {', '.join(wrong)}" if wrong else ""))
            for k in wrong if verbose else []:
                diff = difflib.unified_diff(py.get(k, "").splitlines(), rs.get(k, "").splitlines(), "py", "rs", lineterm="", n=1)
                print("\n".join("    " + ln[:600] for ln in list(diff)[:40]))
    if not keep:
        shutil.rmtree(root)
    print(f"ai-test: {len(specs) - bad}/{len(specs)} cases OK ({runs} command lines, {compared} outputs, {requests} requests per side)")
    sys.exit(1 if bad or not specs else 0)


if __name__ == "__main__":
    main()
