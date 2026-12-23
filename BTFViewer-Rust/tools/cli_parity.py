#!/usr/bin/env python3
"""Runs command lines with both apps and compares what they print, their exit
codes and the files they write. See cli_parity.sh."""
import concurrent.futures
import difflib
import gzip
import io
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.environ.get("TRACEDATA") or os.path.join(HERE, "..", "..", "tracedata")
RS = [os.path.abspath(sys.argv[1])]
PY = [sys.executable, os.path.join(HERE, "cli_run.py")]
TRACES = {"a.btf.gz": "example-2cores.btf.gz", "b.btf.gz": "example.btf.gz"}
A_LO, A_HI = "1050000", "1150000"  # within a.btf.gz
B_LO, B_HI = "1030000", "1080000"  # within b.btf.gz


def rules(*items, **more):
    return json.dumps({"schema_version": 1, "rules": list(items), **more})


NOTEBOOK = json.dumps({
    "schema": "btf-viewer-investigation/2", "title": "Late task", "question": "Why is CS[7] late?",
    "hypotheses": [{"id": "h1", "text": "The mutex is held too long", "status": "open"}],
    "evidence": [{"id": "e1", "kind": "note", "text": "CS[7] waits <here> & there"}],
    "conclusion": "CS[7] waits for the bus"})


def cases():
    out = []

    def case(name, *lines, files=None):
        out.append((name, [ln.split() if isinstance(ln, str) else ln for ln in lines], files or {}))

    rng_a, rng_b = f"--lo {A_LO} --hi {A_HI}", f"--lo {B_LO} --hi {B_HI}"

    # Usage
    commands = ["report", "compare", "analyze", "info", "migrations", "snapshot", "perfetto", "slice", "workspace", "verify", "ai-test"]
    case("help", "-h", "--help", *[f"{c} -h" for c in commands], *[f"{c} --help" for c in commands[:2]])
    case("no arguments", *commands)
    case("unknown", "--nope", "-x a.btf.gz", "--he", "-h x")
    for c in commands:
        case(f"usage {c}", f"{c} a.btf.gz --nope", f"{c} --lo x a.btf.gz", f"{c} a.btf.gz b.btf.gz c.btf.gz d.btf.gz", f"{c} --he", f"{c} a.btf.gz --lo", f"{c} -o")
    case("usage values", "report a.btf.gz -o r --format pdf", "report a.btf.gz -o r --form=html", "report --an a.btf.gz -o r2.html", "report a.btf.gz -o", "report a.btf.gz --output=eq.html",
         "report a.btf.gz -oglued.csv", "info a.btf.gz --lo=-5 --hi 1_100_000", "info a.btf.gz --lo -5 --hi 1050000", "info --js a.btf.gz", "info --json=1 a.btf.gz", "info -- a.btf.gz",
         "info --l 1 a.btf.gz", "snapshot a.btf.gz --view chrod -o x.png", "snapshot a.btf.gz --view timeline --width 1.5 -o x.png", "verify a.btf.gz --rules", "snapshot a.btf.gz --t CS -o x.png --view timeline")
    missing = [f"{c} nope.btf" for c in ("info", "analyze", "migrations")] + [f"{c} nope.btf -o x" for c in ("report", "perfetto", "slice", "migrations")]
    case("missing trace", *missing, "compare a.btf.gz nope.btf -o x", "compare nope.btf -o x", "verify nope.btf --rules r.json", "snapshot nope.btf --view timeline -o x.png",
         "analyze a.btf.gz --baseline nope.btf", "workspace nope.btfw", files={"r.json": rules({"metric": "tasks", "max": 1})})
    bad = {"empty.btf": "", "text.btf": "hello\nworld\n", "bad.btf.gz": "not gzip", "bad.zip": "not a zip", "comment.btf": "#version 2.2.0\n"}
    case("cut-off archives", *[f"{c} {f}" for f in ("cut.btf.gz", "cut.zip") for c in ("info", "slice --lo 1050000 --hi 1060000 -o x.btf", "compare -o c b.btf.gz", "report -o r")])
    case("damaged traces", *[f"{c} {f}" for f in bad for c in ("info", "analyze")], *[f"report {f} -o r" for f in bad], *[f"slice {f} --lo 1 --hi 2 -o x.btf" for f in bad],
         *[f"perfetto {f} -o x.json" for f in bad], *[f"compare a.btf.gz {f} -o c" for f in bad], files=bad)
    ranges = ["--lo 5", "--hi 5", "--lo 9 --hi 5", "--lo 5 --hi 5", "--lo 1 --hi 2", "--lo 9000000 --hi 9000001"]
    for c, more in (("report", "-o r.html"), ("info", ""), ("info", "--json"), ("analyze", ""), ("migrations", ""), ("perfetto", "-o p.json"), ("slice", "-o s.btf"), ("snapshot", "--view timeline -o s.png")):
        case(f"range {c} {more[:6]}".strip(), *[f"{c} a.btf.gz {more} {r}" for r in ranges])
    case("no folder", *[f"{c} -o no/such/x" for c in ("report a.btf.gz", "perfetto a.btf.gz", f"slice a.btf.gz {rng_a}", "migrations a.btf.gz", "compare a.btf.gz b.btf.gz")],
         "report a.btf.gz -o r --save-workspace no/x.btfw", "report a.btf.gz -o r --ai-package no/x.zip", "snapshot a.btf.gz --view timeline -o no/x.png", "snapshot a.btf.gz --view timeline -o no/x.svg")

    # Reports
    case("report", "report a.btf.gz -o r", "report b.btf.gz -o r.html", "report b.btf.gz -o r.csv", "report b.btf.gz -o both.csv --format both", "report b.btf.gz -o t.txt --format csv", "report b.btf.gz -o t.html --format csv")
    case("report range", f"report a.btf.gz -o r --format both {rng_a}")
    case("report names hidden", "report a.btf.gz -o r --format both --anonymize", f"report b.btf.gz -o s --format both --anonymize {rng_b}")
    case("report notebook", "report b.btf.gz -o r.html --investigation n.json", "report b.btf.gz -o s.html --anonymize --investigation n.json", "report b.btf.gz -o t.html --investigation bad.json",
         "report b.btf.gz -o t.html --investigation no.json", files={"n.json": NOTEBOOK, "bad.json": "{", "no.json/x": ""})
    case("report workspace", "report b.btf.gz -o r --save-workspace w.btfw --investigation n.json", "workspace w.btfw", "workspace w.btfw --json", "workspace w.btfw --extract out", "workspace w.btfw --report rep.html",
         "workspace w.btfw --report no/rep.html", f"report a.btf.gz -o s --save-workspace v.btfw --no-embed-trace {rng_a}", "workspace v.btfw", "workspace v.btfw --extract out2",
         "report b.btf.gz -o u --anonymize --save-workspace x.btfw", "workspace x.btfw --json", files={"n.json": NOTEBOOK})
    case("workspace damaged", "workspace w.btfw", "workspace e.btfw", "workspace a.btf.gz --json", files={"w.btfw": "x", "e.btfw": ""})
    case("report package", "report b.btf.gz -o r --ai-package p.zip", ["report", "b.btf.gz", "-o", "r", "--ai-package", "q.zip", "--question", "Why is CS[7] late?", "--investigation", "n.json"],
         f"report a.btf.gz -o r --ai-package s.zip --redact-names {rng_a}", "report b.btf.gz -o r --ai-package t.zip --anonymize", files={"n.json": NOTEBOOK})

    # Compare
    case("compare", "compare a.btf.gz b.btf.gz -o c", "compare a.btf.gz b.btf.gz -o d.csv", "compare a.btf.gz b.btf.gz -o e.csv --format both", "compare a.btf.gz a.btf.gz -o f --name-a Old --name-b New<1>")
    case("compare range", f"compare a.btf.gz b.btf.gz -o c --format both {rng_b}", f"compare a.btf.gz b.btf.gz -o d --lo-a {A_LO} --hi-a {A_HI} --lo-b {B_LO} --hi-b {B_HI}", f"compare a.btf.gz b.btf.gz -o e --lo-a {A_LO}",
         "compare a.btf.gz b.btf.gz -o e --lo 9 --hi 5", f"compare a.btf.gz b.btf.gz -o e {rng_b} --lo-a {A_LO} --hi-a {A_HI}", "compare a.btf.gz b.btf.gz -o e --lo-b 9 --hi-b 9")
    case("compare one", "compare a.btf.gz -o c", "compare a.btf.gz b.btf.gz b.btf.gz -o c")

    # Analyze and verify
    case("analyze", "analyze a.btf.gz", "analyze b.btf.gz", f"analyze a.btf.gz {rng_a}", "analyze a.btf.gz --fail-on-regression")
    case("analyze baseline", "analyze a.btf.gz --baseline a.btf.gz --fail-on-regression", "analyze b.btf.gz --baseline a.btf.gz", "analyze b.btf.gz --baseline a.btf.gz --fail-on-regression",
         f"analyze a.btf.gz --baseline b.btf.gz --fail-on-regression {rng_a} --lo-b {B_LO} --hi-b {B_HI}", f"analyze a.btf.gz --baseline b.btf.gz --lo-b {B_LO}", f"analyze a.btf.gz --lo-b {B_LO} --hi-b {B_HI}")
    case("analyze saved baseline", "analyze a.btf.gz --save-baseline base.json", "analyze b.btf.gz --baseline base.json --fail-on-regression", "analyze a.btf.gz --baseline base.json --fail-on-regression",
         "analyze a.btf.gz --save-baseline no/base.json", "analyze a.btf.gz --baseline bad.json", files={"bad.json": "{}"})
    case("analyze ai", "analyze b.btf.gz --ai", "analyze b.btf.gz --ai --baseline a.btf.gz")
    all_metrics = ["context_switches", "gap_avg_us", "gap_max_us", "gap_max_ns", "load_balance_score", "load_balance_sigma", "migrated_tasks", "migration_rate_per_s", "migrations", "missed_ticks", "segments", "span_ms",
                   "sti_events", "tasks", "tick_count", "tick_health", "trace_health", "nope"]
    many = [r for m in all_metrics for r in ({"id": f"{m}-max", "metric": m, "maximum": 10}, {"metric": m, "minimum": 10}, {"metric": m, "equals": 2}, {"metric": m, "max": 1e9, "severity": "warning"})]
    files = {"many.json": rules(*many), "pass.json": rules({"id": "few", "metric": "tasks", "maximum": 999, "description": "Few tasks"}), "warn.json": rules({"metric": "tasks", "maximum": 1, "severity": "warning"}),
             "units.json": rules({"metric": "gap_max_ns", "maximum_us": 100}, {"metric": "gap_max", "maximum_ms": 0.001}, {"metric": "tasks", "maximum": "x"}, {"metric": "tasks", "maximum": True}, {"metric": "tasks", "maximum": None}),
             "v2.json": '{"schema_version": 2, "rules": [{"metric": "x", "max": 1}]}', "empty.json": '{"rules": []}', "text.json": "not json", "list.json": "[]", "nometric.json": '{"schema_version": 1, "rules": [{"max": 1}]}',
             "nolimit.json": '{"schema_version": 1, "rules": [{"metric": "x"}]}', "nothing.json": ""}
    names = list(files)
    case("verify", "verify --list-metrics", "verify --list-metrics nope", "verify a.btf.gz", *[f"verify a.btf.gz --rules {f}" for f in names + ["no.json"]], files=files)
    case("verify json", *[f"verify b.btf.gz --rules {f} --json" for f in names[:5]], *[f"verify b.btf.gz --rules {f} --strict" for f in names[:4]], f"verify a.btf.gz --rules many.json --strict --json {rng_a}",
         "verify a.btf.gz --rules many.json --lo 5", "verify a.btf.gz --rules pass.json --lo 9 --hi 5", files=files)

    # The rest
    case("info", "info a.btf.gz", "info b.btf.gz --json", f"info a.btf.gz {rng_a}", f"info a.btf.gz --json {rng_a}", "info z.zip")
    case("migrations", "migrations a.btf.gz", "migrations b.btf.gz", f"migrations a.btf.gz {rng_a}", f"migrations a.btf.gz -o m.json {rng_a}", "migrations a.btf.gz -o m")
    case("perfetto", "perfetto b.btf.gz -o p.json", f"perfetto a.btf.gz -o q.json {rng_a}", "perfetto b.btf.gz -o r")
    case("slice", f"slice a.btf.gz -o s.btf {rng_a}", f"slice a.btf.gz -o s.btf.gz {rng_a}", f"slice b.btf.gz -o t.btf {rng_b}", "slice b.btf.gz -o u.btf", "info s.btf", "info s.btf.gz")

    # Pictures: their size only
    size = "--width 700 --height 420"
    case("snapshot timeline", f"snapshot a.btf.gz --view timeline -o t.png {size}", f"snapshot a.btf.gz --view timeline -o t.svg {size}", f"snapshot a.btf.gz --view timeline --view-mode core --cpu-load -o c.png --task CS[7] {rng_a}",
         "snapshot b.btf.gz --view timeline -o x.png --task nope", "snapshot b.btf.gz --view timeline -o x.png --task CS", f"snapshot b.btf.gz --view timeline --metric tick -o m.png {size}", f"snapshot b.btf.gz --view timeline -o x.gif {size}",
         f"snapshot b.btf.gz --view timeline -o x --format svg {size}", f"snapshot b.btf.gz --view timeline -o tiny.png --width 1 --height 1 --theme light", *[f"snapshot b.btf.gz --view timeline -o small{i}.png --width {w} --height {h}" for i, (w, h) in enumerate(((200, 100), (90, 700), (900, 30), (-5, 300), (0, 0)))], f"snapshot b.btf.gz --view timeline -o y.png --format svg {size}")
    case("snapshot inspector", "snapshot a.btf.gz --view chord -o c.png --theme light", f"snapshot a.btf.gz --view heatmap -o h.svg --drill-row 1 --drill-bin 3 {rng_a}", "snapshot a.btf.gz --view heatmap -o h.png --drill-row 99",
         "snapshot a.btf.gz --view heatmap -o h.png --drill-bin 1", "snapshot a.btf.gz --view chord -o c.png --view-mode core --cpu-load --metric exec --task CS[7]", "snapshot b.btf.gz --view heatmap -o x.png", "snapshot b.btf.gz --view chord -o x.png")
    plots = ["tick", "exec --task CS[7]", "exec", "exec --task nope", "block --task CS[7]", "inter --task CS[7]", "response --task CS[7]", "priority --task CS[7]", "preempt --task CS[7]", "preempt --task CS[7] --preemptor nope",
             "interval", "interval --interval-id nope", "interval --interval-id 1", "tag", "tag --channel nope", "tag_interval --channel nope", "mig_dwell --task CS[7]", "mig_rate --task CS[7]", "mig_gap --task CS[7]", "pair_gap", "pair_gap --from-core 0",
             "pair_gap --from-core 0 --to-core 1", "pair_rate --from-core Core_1 --to-core Core_0", "pair_gap --from-core 0 --to-core 9", "dispatch --task CS[7]", "switch_overhead", "switch_overhead --core 0", "switch_overhead --core 7", "irq_latency",
             "irq_latency --core 0", "irq_latency --core 0 --irq 7", "concurrency", "concurrency --active-cores 2", "concurrency --active-cores 9", "tick --task CS[7]", "exec --task CS[7] --core 0 --irq 1 --active-cores 1 --channel x --interval-id y",
             "exec --task CS[7] --from-core 0 --to-core 1 --preemptor x --view-mode core --cpu-load", "concurrency --active-cores 2 --task CS[7]", "pair_gap --from-core 0 --to-core 1 --task CS[7]"]
    for i in range(0, len(plots), 8):
        case(f"snapshot plot {i // 8 + 1}", *[f"snapshot a.btf.gz --view plot -o p{i + k}.png --metric {p}" for k, p in enumerate(plots[i:i + 8])])
    case("snapshot plot size", f"snapshot a.btf.gz --view plot -o p.png --metric exec --task CS[7] --width 900 --height 700 {rng_a}", "snapshot a.btf.gz --view plot -o p.svg --metric exec --task CS[7]", "snapshot a.btf.gz --view plot -o q.png",
         "snapshot a.btf.gz --view plot -o small.png --metric exec --task CS[7] --width 10 --height 10", "snapshot a.btf.gz --view chord -o small2.png --width 10 --height 10",
         "snapshot a.btf.gz --view plot -o p.png --metric exec --task CS[7] --lo 1 --hi 2")
    return out


# ---- the AI ---------------------------------------------------------------

class Mock(BaseHTTPRequestHandler):
    asked = {}

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        Mock.asked.setdefault(self.path, []).append(body)
        text = json.dumps({"model": "mock", "choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": "CS[7] waits at jump:1050000. Confidence: High."}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)

    def log_message(self, *_):
        pass


# ---- run ------------------------------------------------------------------

def run(who, name, lines, files, port, root):
    """What came out: a list of (title, text or bytes)."""
    side = re.sub(r"\W+", "-", name) + "-" + who
    folder = os.path.join(root, side, "work")
    os.makedirs(folder)
    for to, src in TRACES.items():
        os.symlink(os.path.realpath(os.path.join(DATA, src)), os.path.join(folder, to))
        if to != "a.btf.gz":
            continue
        with zipfile.ZipFile(os.path.join(folder, "z.zip"), "w") as z:
            z.writestr("one.btf", gzip.open(os.path.join(DATA, src)).read())
        for whole, part in (("a.btf.gz", "cut.btf.gz"), ("z.zip", "cut.zip")):
            with open(os.path.join(folder, whole), "rb") as fh, open(os.path.join(folder, part), "wb") as to_fh:
                to_fh.write(fh.read()[:20_000])
    made = {"a.btf.gz", "b.btf.gz", "z.zip", "cut.btf.gz", "cut.zip"}
    for to, text in files.items():
        os.makedirs(os.path.dirname(os.path.join(folder, to)), exist_ok=True)
        with open(os.path.join(folder, to), "w", encoding="utf-8") as fh:
            fh.write(text)
        made.add(to)
    rc = os.path.join(root, side, "settings.rc")
    with open(rc, "w", encoding="utf-8") as fh:
        fh.write(f"[ai]\nenabled = true\npreset = custom\ncustom_base_url = http://127.0.0.1:{port}/{side}/v1\ncustom_model = mock\n")
    env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
    env.update(BTF_VIEWER_RC=rc, COLUMNS="80", NO_COLOR="1", PYTHONDONTWRITEBYTECODE="1", PYTHONWARNINGS="ignore", QT_QPA_PLATFORM="offscreen", QT_LOGGING_RULES="*=false", PYTHONHASHSEED="0")
    out = []
    for ln in lines:
        done = subprocess.run((PY if who == "py" else RS) + ln, cwd=folder, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        title = " ".join(ln)
        out += [(f"{title} [code]", str(done.returncode)), (f"{title} [stdout]", done.stdout), (f"{title} [stderr]", done.stderr)]
    for at, _, names in sorted(os.walk(folder)):
        for f in sorted(names):
            path = os.path.join(at, f)
            rel = os.path.relpath(path, folder)
            if rel not in made:
                with open(path, "rb") as fh:
                    out += content(rel, fh.read())
    asked = Mock.asked.get(f"/{side}/v1/chat/completions", [])
    if any("--ai" in ln and "--baseline" in ln for ln in lines) and not asked:
        out.append((f"{who}: the question did not reach the server of this test", who))
    out += [(f"request {i}", b) for i, b in enumerate(asked)]
    return [(t.replace(side, "SIDE"), mask(b, side)) for t, b in out]


def content(name, data):
    if data[:4] == b"PK\x03\x04":
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            return [x for i in z.infolist() for x in content(f"{name}/{i.filename}", z.read(i))]
    if data[:2] == b"\x1f\x8b":
        return content(f"{name} (unpacked)", gzip.decompress(data))
    if data[:4] == b"\x89PNG":
        return [(name, "PNG %d x %d" % struct.unpack(">II", data[16:24]))]
    if data.lstrip()[:5] == b"<?xml" or data.lstrip()[:4] == b"<svg":
        root = re.search(rb'viewBox="([^"]*)"', data)
        return [(name, b"SVG " + (root[1] if root else b"?"))]
    return [(name, data)]


def mask(data, side):
    text = data.decode("utf-8", "backslashreplace") if isinstance(data, bytes) else data
    text = text.replace(side, "SIDE")
    text = re.sub(r"20\d\d-\d\d-\d\d[T ]\d\d:\d\d(:\d\d)?(\.\d+)?(Z|[+-]\d\d:\d\d| UTC)?", "TIME", text)
    text = re.sub(r"#20\d\d-\d\d-\d\d-\d{6}\b", "#TIME", text)  # the name of an AI benchmark
    text = re.sub(r'(reports/report\.html",\s+"sha256": )"\w+"', r'\1"SHA"', text)  # it holds the time
    # Qt's own chatter
    return re.sub(r"(?m)^(qt\.|This plugin does not support|QFont|2026-.* python).*\n", "", text)


def compare(case, port, root):
    name, lines, files = case
    a, b = (run(who, name, lines, files, port, root) for who in ("py", "rs"))
    a, b, bad = dict(a), dict(b), []
    for t in [*a, *[t for t in b if t not in a]]:
        if a.get(t) != b.get(t):
            bad.append((t, a.get(t), b.get(t)))
    return name, len(lines), len(a), bad


def show(title, a, b, verbose):
    print(f"  {title}")
    if a is None or b is None:
        print(f"    only {'Rust' if a is None else 'Python'} has it: {(a or b or '')[:200]!r}")
        return
    if len(a) > 200_000 and a.count("\n") < 50:
        i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
        print(f"    sizes {len(a)} {len(b)}, first difference at {i}:\n    py {a[max(0, i - 80):i + 80]!r}\n    rs {b[max(0, i - 80):i + 80]!r}")
        return
    # Of long texts only the part around the first difference.
    x, y = a.split("\n"), b.split("\n")
    i = next((k for k in range(min(len(x), len(y))) if x[k] != y[k]), min(len(x), len(y)))
    x, y = x[max(0, i - 2):i + 40], y[max(0, i - 2):i + 40]
    for ln in list(difflib.unified_diff(x, y, "py", "rs", lineterm="", n=1))[2:40 if verbose else 12]:
        print("    " + ln[:400 if verbose else 180])


def main():
    only, verbose = os.environ.get("ONLY", ""), bool(os.environ.get("VERBOSE"))
    root = os.path.realpath(os.environ.get("CLI_PARITY_OUT") or tempfile.mkdtemp(prefix="btf-cli-parity."))
    os.makedirs(root, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Mock)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    todo = [c for c in cases() if only in c[0]]
    failed = runs = outputs = 0
    with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("JOBS", "8"))) as pool:
        for name, n, m, bad in pool.map(lambda c: compare(c, server.server_port, root), todo):
            runs, outputs, failed = runs + n, outputs + m, failed + bool(bad)
            print(("FAIL " if bad else "OK   ") + name)
            for t, a, b in bad:
                show(t, a, b, verbose)
    print(f"cli: {len(todo) - failed}/{len(todo)} cases OK ({runs} command lines, {outputs} outputs per side)")
    if not os.environ.get("CLI_PARITY_OUT"):
        shutil.rmtree(root)
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main())
