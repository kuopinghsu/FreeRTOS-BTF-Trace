"""CLI ``report`` command: headless Statistics export (CSV + HTML).

Regression for the headless report path, which built ``_StatsPanel`` via
``__new__`` (no window):
  * CSV crashed with ``NameError: trace_name`` / ``scope_type``.
  * HTML crashed on ``self.window()`` under newer shiboken, then on
    ``QFontDatabase`` with no QGuiApplication.
"""
from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import types
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.cli import _cli_report_run  # noqa: E402
from btf_viewer_pkg.investigation_findings import RULE_IDS as _RULE_IDS  # noqa: E402

# Two cores, a handful of switches — enough for every Statistics section to
# render without error.
_MINI_TRACE = """\
#version 1.0.0
#timeScale us
1000,Core_0,0,T,[0/1]Worker,1,resume
1000,Core_1,0,T,[0/2]Other,1,resume
1500,Core_0,0,T,[0/1]Worker,1,preempt
1500,Core_1,0,T,[0/2]Other,1,preempt
2000,Core_0,0,T,[0/1]Worker,1,resume
2600,Core_0,0,T,[0/1]Worker,1,terminate
2000,Core_1,0,T,[0/2]Other,1,resume
2800,Core_1,0,T,[0/2]Other,1,terminate
"""

# Names that used to survive anonymizing: longer than every chart label, owning
# an interval (labelled with the bare name), and a task that never runs.
_LONG = ("Confidential_Motor_Controller", "Confidential_Radio_Scheduler")
_NEVER = "Confidential_Unused_Worker"
_LEAKY_TRACE = "#version 1.0.0\n#timeScale us\n" + "".join(
    f"{t},Core_{c},0,T,[{c}/{c + 1}]{name},1,resume\n"
    f"{t + 300 + 40 * c},Core_{c},0,T,[{c}/{c + 1}]{name},1,preempt\n"
    for t in range(1000, 41000, 1000) for c, name in enumerate(_LONG)
) + f"""\
1100,Core_0,0,STI,interval_start,0,trigger,7 tid:1
1200,Core_0,0,STI,interval_stop,0,trigger,7 tid:1
1250,Core_0,0,STI,task,0,trigger,create {_NEVER}[9]
"""


def _args(trace: str, output: str, fmt: str, *, anonymize: bool = False,
          investigation: str = None, save_workspace: str = None,
          embed_trace: bool = True) -> types.SimpleNamespace:
    return types.SimpleNamespace(
        trace=trace, output=output, format=fmt, lo=None, hi=None,
        anonymize=anonymize, investigation=investigation,
        save_workspace=save_workspace, embed_trace=embed_trace)


class CliReportTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = Path(self._tmp.name)
        self.trace = self.tmp / "mini.btf"
        self.trace.write_text(_MINI_TRACE, encoding="utf-8")
        self.addCleanup(self._tmp.cleanup)

    def test_csv_report_writes_summary_rows(self) -> None:
        out = self.tmp / "r.csv"
        rc = _cli_report_run(_args(str(self.trace), str(out), "csv"))
        self.assertEqual(rc, 0)
        self.assertTrue(out.is_file())
        body = out.read_text(encoding="utf-8-sig")
        # The two previously-undefined variables land in these rows.
        self.assertIn("Trace file,mini.btf", body)
        self.assertIn("Scope,Full Trace", body)
        self.assertIn("Core Utilization", body)

    def test_html_report_renders_without_gui(self) -> None:
        out = self.tmp / "r.html"
        rc = _cli_report_run(_args(str(self.trace), str(out), "html"))
        self.assertEqual(rc, 0)
        self.assertTrue(out.is_file())
        body = out.read_text(encoding="utf-8")
        self.assertIn("<html", body.lower())
        self.assertIn("mini.btf", body)
        self.assertIn('class="kpi metric-util"', body)
        self.assertIn('class="kpi metric-latency"', body)
        self.assertIn('class="kpi metric-migration"', body)
        import re
        verdict = re.search(r'<p class="report-verdict[^"]*"[^>]*>', body)
        self.assertIsNotNone(verdict)
        self.assertNotIn("style=", verdict.group(0))
        self.assertNotIn("#fdf3e3", body)
        self.assertIn("tbody tr:hover td,", body)
        self.assertIn("--data-bar:", body)
        # Report CSS/components come from stats_html only — no second copy.
        self.assertEqual(body.count(".util-bar {"), 1)
        self.assertIn("Highest response P99", body)
        self.assertIn("Load balance over time", body)
        self.assertIn("chart-point", body)
        self.assertIn("p99-chart", body)

    def test_html_report_keeps_tables_table_tools_and_heatmaps(self) -> None:
        """The charts are summaries: the raw tables, their CSV/search/pagination
        chrome and the heat matrices all have to survive alongside them."""
        out = self.tmp / "full.html"
        self.assertEqual(_cli_report_run(_args(str(self.trace), str(out), "html")), 0)
        body = out.read_text(encoding="utf-8")

        # Full source tables: the P99 chart shows 8 tasks, the table keeps every
        # percentile column for every task.
        response = body.split("<h2>Response Time")[1].split("</section>")[0]
        for col in ("<th>p50</th>", "<th>p90</th>", "<th>p95</th>", "<th>p99</th>",
                    "<th>p99.9</th>", "<th>Jitter</th>", "<th>CV</th>"):
            self.assertIn(col, response, col)
        self.assertIn("p99-chart", response)
        self.assertGreaterEqual(response.count("<tr><td>"), 2)
        for section in ("Core Migration Count", "Scheduling Load Over Time",
                        "Task Health", "Core Utilization Over Time"):
            head = body.split(f"<h2>{section}")[1].split("</section>")[0]
            self.assertIn("<table>", head, section)

        # CSV / search / pagination chrome (attached at runtime by the script).
        self.assertIn("table-csv table-action", body)
        self.assertIn("table-search", body)
        self.assertIn("table-pager", body)
        self.assertIn("text/csv", body)
        self.assertIn("data-problems", body)
        self.assertIn("table-tools", body)

        # Heatmaps: six fixed bins plus the legend, themed for light and dark.
        self.assertIn("heat-grid", body)
        self.assertIn("heat-legend-bar", body)
        for i in range(6):
            self.assertIn(f"--data-{i}-bg:", body)
            self.assertIn(f".heat-{i} {{ background: var(--data-{i}-bg)", body)
        self.assertIn('html[data-theme="dark"] {', body)
        self.assertIn("prefers-color-scheme: dark", body)
        self.assertIn(".heat-grid-cell:hover", body)

    def test_both_formats(self) -> None:
        stem = self.tmp / "r"
        rc = _cli_report_run(_args(str(self.trace), str(stem), "both"))
        self.assertEqual(rc, 0)
        self.assertTrue((self.tmp / "r.html").is_file())
        self.assertTrue((self.tmp / "r.csv").is_file())

    def test_all_formats(self) -> None:
        stem = self.tmp / "everything"
        rc = _cli_report_run(_args(str(self.trace), str(stem), "all"))
        self.assertEqual(rc, 0)
        self.assertTrue((self.tmp / "everything.html").is_file())
        self.assertTrue((self.tmp / "everything.csv").is_file())
        self.assertTrue((self.tmp / "everything.json").is_file())

    def test_json_report_snapshot(self) -> None:
        import json
        out = self.tmp / "r.json"
        rc = _cli_report_run(_args(str(self.trace), str(out), "json"))
        self.assertEqual(rc, 0)
        self.assertTrue(out.is_file())
        d = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(d["schema"], "btf-viewer-stats/2")
        self.assertEqual(d["trace_file"], "mini.btf")
        self.assertIn("summary", d)
        self.assertIn("tasks", d["summary"])
        self.assertIsInstance(d["findings"], list)
        self.assertIsInstance(d["core_utilisation"], list)
        self.assertEqual(d["scope"]["type"], "full")
        # Investigation Findings — the structured, reproducible model.
        self.assertIsInstance(d["investigation_findings"], list)
        for f in d["investigation_findings"]:
            self.assertIn(f["rule_id"], _RULE_IDS)
            self.assertIn(f["status"], ("new", "reviewed", "bookmarked", "dismissed"))
            self.assertIsInstance(f["measured_values"], list)
            self.assertIn("comparison_basis", f)
            self.assertNotIn("evidence_text", f)  # display text kept out of the snapshot
        if d["findings"]:
            self.assertIn("rule_id", d["findings"][0])

    def test_json_report_migration_dwell_is_a_time(self) -> None:
        import json
        trace = self.tmp / "mig.btf"
        trace.write_text("#version 1.0.0\n#timeScale us\n" + "".join(
            f"{t},Core_{t // 1000 % 2},0,T,[0/1]Rover,1,resume\n"
            f"{t + 300},Core_{t // 1000 % 2},0,T,[0/1]Rover,1,preempt\n"
            for t in range(1000, 9000, 1000)), encoding="utf-8")
        out = self.tmp / "mig.json"
        self.assertEqual(_cli_report_run(_args(str(trace), str(out), "json")), 0)
        top = json.loads(out.read_text(encoding="utf-8"))["migrations_top"]
        self.assertEqual([r["migrations"] for r in top], [7])
        self.assertRegex(top[0]["dwell"], r"^[\d.]+ (ns|µs|ms|s)$")

    def test_json_report_inferred_from_extension(self) -> None:
        out = self.tmp / "auto.json"
        rc = _cli_report_run(_args(str(self.trace), str(out), None))
        self.assertEqual(rc, 0)
        self.assertTrue(out.is_file())

    def test_investigation_section_in_html_and_json(self) -> None:
        import json
        from btf_viewer_pkg.investigation_notebook import (
            add_bookmark, dump_investigation, link_bookmarks, new_investigation,
            set_conclusion,
        )
        inv = new_investigation(title="Case", analysis_range={"start": 0, "end": 3000})
        inv = add_bookmark(inv, type="observation", title="Worker preempted",
                           bookmark_id="obs", refs=[{"kind": "entity", "entity": "Worker"}])
        inv = add_bookmark(inv, type="conclusion", title="Contention on core 0",
                           bookmark_id="con", refs=[{"kind": "entity", "entity": "Worker"}])
        inv = link_bookmarks(inv, "con", "obs", "concludes")
        inv = set_conclusion(inv, "Needs affinity change")
        inv_path = self.tmp / "case.json"
        inv_path.write_text(dump_investigation(inv), encoding="utf-8")

        stem = self.tmp / "withinv"
        rc = _cli_report_run(_args(str(self.trace), str(stem), "all",
                                   investigation=str(inv_path)))
        self.assertEqual(rc, 0)
        html = (self.tmp / "withinv.html").read_text(encoding="utf-8")
        self.assertIn("<h2>Investigation</h2>", html)
        self.assertIn("Contention on core 0", html)
        d = json.loads((self.tmp / "withinv.json").read_text(encoding="utf-8"))
        self.assertIn("investigation", d)
        self.assertEqual(d["investigation"]["schema"], "btf-viewer-investigation/2")
        self.assertTrue(d["investigation"]["chains"])
        self.assertIn("broken_references", d["investigation"])

    def test_investigation_with_a_byte_order_mark(self) -> None:
        """As Windows PowerShell 5 and some editors save it."""
        from btf_viewer_pkg.investigation_notebook import (
            dump_investigation, new_investigation, set_conclusion,
        )
        inv = set_conclusion(new_investigation(title="Case"), "Needs affinity change")
        inv_path = self.tmp / "bom.json"
        inv_path.write_text(dump_investigation(inv), encoding="utf-8-sig")
        out = self.tmp / "bom.html"
        rc = _cli_report_run(_args(str(self.trace), str(out), "html",
                                   investigation=str(inv_path)))
        self.assertEqual(rc, 0)
        self.assertIn("Needs affinity change", out.read_text(encoding="utf-8"))

    def test_damaged_investigation_file_errors(self) -> None:
        bad = self.tmp / "bad.json"
        out = self.tmp / "bad.html"
        for blob in (b'{"title": "Ca', b"[]", "{}".encode("utf-16")):
            bad.write_bytes(blob)
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                rc = _cli_report_run(_args(str(self.trace), str(out), "html",
                                           investigation=str(bad)))
            self.assertEqual(rc, 1, blob)
            self.assertIn("error: cannot read investigation: ", err.getvalue())
            self.assertFalse(out.exists())

    def test_missing_investigation_file_errors(self) -> None:
        rc = _cli_report_run(_args(str(self.trace), str(self.tmp / "x.html"),
                                   "html", investigation=str(self.tmp / "nope.json")))
        self.assertEqual(rc, 1)

    def test_save_workspace_bundles_trace_and_report(self) -> None:
        from btf_viewer_pkg.investigation_notebook import (
            add_bookmark, dump_investigation, new_investigation,
        )
        from btf_viewer_pkg.workspace import open_workspace

        inv = add_bookmark(new_investigation(title="C"), type="observation",
                           title="obs", bookmark_id="o")
        inv_path = self.tmp / "case.json"
        inv_path.write_text(dump_investigation(inv), encoding="utf-8")
        ws_path = self.tmp / "case.btfw"

        rc = _cli_report_run(_args(
            str(self.trace), str(self.tmp / "r"), "all",
            investigation=str(inv_path), save_workspace=str(ws_path)))
        self.assertEqual(rc, 0)
        self.assertTrue(ws_path.is_file())

        ws = open_workspace(str(ws_path))
        self.assertEqual(ws["trace_bytes"], self.trace.read_bytes())
        self.assertEqual(ws["manifest"]["trace"]["name"], "mini.btf")
        self.assertTrue(ws["manifest"]["trace"]["embedded"])
        self.assertIn("<html", (ws["report_html"] or "").lower())
        self.assertEqual([b["id"] for b in ws["investigation"]["bookmarks"]], ["o"])
        self.assertIsInstance(ws["health"], dict)
        self.assertIsInstance(ws["findings"], list)

    def test_save_workspace_no_embed_uses_reference(self) -> None:
        from btf_viewer_pkg.workspace import open_workspace
        ws_path = self.tmp / "ref.btfw"
        rc = _cli_report_run(_args(str(self.trace), str(self.tmp / "r2.html"),
                                   "html", save_workspace=str(ws_path),
                                   embed_trace=False))
        self.assertEqual(rc, 0)
        ws = open_workspace(str(ws_path))
        self.assertIsNone(ws["trace_bytes"])
        self.assertFalse(ws["manifest"]["trace"]["embedded"])
        self.assertEqual(ws["trace_ref"], str(self.trace))

    def test_anonymize_aliases_task_names(self) -> None:
        plain = self.tmp / "p.csv"
        anon = self.tmp / "a.csv"
        self.assertEqual(_cli_report_run(_args(str(self.trace), str(plain), "csv")), 0)
        self.assertEqual(
            _cli_report_run(_args(str(self.trace), str(anon), "csv", anonymize=True)), 0)
        p = plain.read_text(encoding="utf-8-sig")
        a = anon.read_text(encoding="utf-8-sig")
        self.assertIn("Worker", p)
        self.assertNotIn("Worker", a)
        self.assertIn("Task-", a)

    def test_anonymize_html_report_leaves_no_task_names(self) -> None:
        plain = self.tmp / "p.html"
        anon = self.tmp / "a.html"
        self.assertEqual(
            _cli_report_run(_args(str(self.trace), str(plain), "html")), 0)
        self.assertEqual(
            _cli_report_run(
                _args(str(self.trace), str(anon), "html", anonymize=True)), 0)
        self.assertIn("Worker", plain.read_text(encoding="utf-8"))
        html = anon.read_text(encoding="utf-8")
        self.assertNotIn("Worker", html)
        self.assertIn("Task-", html)

    def test_anonymize_hides_cut_bare_and_unscheduled_names(self) -> None:
        trace = self.tmp / "leaky.btf"
        trace.write_text(_LEAKY_TRACE, encoding="utf-8")
        for fmt in ("html", "csv", "json"):
            with self.subTest(fmt=fmt):
                plain, anon = self.tmp / f"p.{fmt}", self.tmp / f"a.{fmt}"
                self.assertEqual(_cli_report_run(_args(str(trace), str(plain), fmt)), 0)
                self.assertEqual(_cli_report_run(
                    _args(str(trace), str(anon), fmt, anonymize=True)), 0)
                before = plain.read_text(encoding="utf-8-sig")
                after = anon.read_text(encoding="utf-8-sig")
                if fmt == "html":
                    # Every route is present in the readable report.
                    self.assertIn(f">{_LONG[0][:16]}</div>", before)   # Task × Core
                    self.assertIn(f">{_LONG[0][:16]}</text>", before)  # Response
                    self.assertIn(f">{_LONG[0][:18]}</span>", before)  # Health
                if fmt != "json":
                    self.assertIn(f"Interval 7 · {_LONG[0]}", before)
                    self.assertIn(f"{_NEVER}[9]", before)
                    self.assertIn("Interval 7 · Task-1", after)
                    self.assertIn("Task-3", after)  # numbered after those that ran
                self.assertNotIn("Confidential", after)

    def _report_of(self, names: list, fmt: str, anonymize: bool) -> str:
        """The report of a trace whose tasks have exactly these names."""
        trace = self.tmp / "named.btf"
        trace.write_text("#version 1.0.0\n#timeScale us\n" + "".join(
            f"{t + 60 * i},Core_0,0,T,{name},0,resume,\n"
            f"{t + 60 * i + 50 + i},Core_0,0,T,{name},0,preempt,\n"
            for t in range(1000, 41000, 1000) for i, name in enumerate(names)), encoding="utf-8")
        out = self.tmp / f"named-{anonymize}.{fmt}"
        self.assertEqual(
            _cli_report_run(_args(str(trace), str(out), fmt, anonymize=anonymize)), 0)
        return out.read_text(encoding="utf-8-sig")

    def test_anonymize_tasks_without_an_id(self) -> None:
        """Their names can be words of the page, its styles and its titles."""
        import re
        names = ["Sensor", "Task", "main", "table", "display"]
        plain, anon = (self._report_of(names, "html", a) for a in (False, True))
        self.assertNotIn("Sensor", anon)
        code = r"<(style|script)\b.*?</\1>"
        codes = [[m.group(0) for m in re.finditer(code, page, re.S)] for page in (plain, anon)]
        self.assertEqual(*codes)
        plain, anon = (re.sub(code, "", page, flags=re.S) for page in (plain, anon))
        for what in (r"<table\b", r"<main\b", r"<h2[^>]*>.*?</h2>", r"<th\b[^>]*>.*?</th>"):
            self.assertEqual(re.findall(what, anon, re.S), re.findall(what, plain, re.S), what)
        self.assertNotRegex(anon, r"Task-\d-\d")  # an alias is no task name
        self.assertNotRegex(re.sub(r"<[^>]*>", "", anon), r"\b(main|display)\b")

        text = self._report_of(names, "csv", True)
        self.assertIn("Top Tasks by CPU (excl. IDLE/TICK)\nTask,CPU %\nTask-", text)
        self.assertIn("\nTask,Duration,Exec,Preempt,Wait,Mig,Other\n", text)
        self.assertNotRegex(text, r"Sensor|\bmain\b|\bdisplay\b|Task-\d-\d")

    def test_anonymize_bare_names_in_interval_names(self) -> None:
        trace = self.tmp / "intervals.btf"
        trace.write_text(_MINI_TRACE + "".join(
            f"{t},Core_0,0,STI,interval_{edge},0,trigger,{name} tid:1\n"
            for name in ("Worker loop", "Worker_loop", "Workers")
            for t, edge in ((1100, "start"), (1200, "stop"))), encoding="utf-8")
        for fmt in ("html", "csv"):
            with self.subTest(fmt=fmt):
                out = self.tmp / f"intervals.{fmt}"
                self.assertEqual(_cli_report_run(
                    _args(str(trace), str(out), fmt, anonymize=True)), 0)
                text = out.read_text(encoding="utf-8-sig")
                self.assertNotRegex(text, r"Worker(?!s)")
                for name in ("Task-2 loop", "Task-2_loop", "Workers"):
                    self.assertIn(name, text)

    def test_anonymize_a_notebook_with_a_task_called_task(self) -> None:
        import json
        from btf_viewer_pkg.investigation_notebook import (
            dump_investigation, new_investigation, set_conclusion)
        trace, case, out = (self.tmp / n for n in ("task.btf", "task.json", "out.json"))
        trace.write_text(_MINI_TRACE.replace("Other", "Task"), encoding="utf-8")
        case.write_text(dump_investigation(set_conclusion(
            new_investigation(title="Worker_loop is late"), "Worker waits for Task")),
            encoding="utf-8")
        self.assertEqual(_cli_report_run(_args(
            str(trace), str(out), "json", investigation=str(case), anonymize=True)), 0)
        inv = json.loads(out.read_text(encoding="utf-8"))["investigation"]
        self.assertEqual(inv["title"], "Task-2_loop is late")
        self.assertEqual(inv["conclusion"], "Task-2 waits for Task-1")

    def test_anonymize_names_that_html_escapes(self) -> None:
        names = ["R&D[1]", "Motor<L>[2]", 'Say"hi"[3]', "It's[4]"]
        plain, anon = (self._report_of(names, "html", a) for a in (False, True))
        for part in ("R&amp;D[1]", "Motor&lt;L&gt;[2]", "Say&quot;hi&quot;[3]", "It&#x27;s[4]"):
            self.assertIn(part, plain)
            self.assertNotIn(part, anon)
        self.assertNotRegex(anon, r"R&amp;D|Motor|&quot;hi|It&#")

    def test_ns_values_of_a_trace_in_us(self) -> None:
        import json
        from btf_viewer_pkg.cli import _trace_info_payload
        from btf_viewer_pkg.parser import _parse_btf
        trace = self.tmp / "ticks.btf"
        trace.write_text(_MINI_TRACE + "".join(
            f"{t},Core_0,0,STI,TICK,0,trigger,\n" for t in (3000, 4000, 5000, 8000)),
            encoding="utf-8")
        out, package = self.tmp / "ticks.json", self.tmp / "package.json"
        args = _args(str(trace), str(out), "json")
        args.ai_package = str(package)
        self.assertEqual(_cli_report_run(args), 0)
        report = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(report["tick_health"]["avg_period_ns"], 1_667_000)
        self.assertEqual(report["tick_health"]["max_gap_ns"], 3_000_000)
        summary = report["summary"]
        self.assertEqual(summary["span_ns"], 7_000_000)
        self.assertGreater(summary["gap_max_ns"], 0)
        self.assertEqual(summary["gap_max_ns"] % 1000, 0)
        sent = json.loads(package.read_text(encoding="utf-8"))["trace"]["summary"]
        for key in ("span_ns", "gap_avg_ns", "gap_max_ns"):
            self.assertEqual(sent[key], summary[key])
        info = _trace_info_payload(_parse_btf(str(trace)), str(trace), None, None)
        self.assertEqual((info["span_ns"], info["span"]), (7_000_000, "7.000 ms"))

    def _leaky_case(self) -> Path:
        """A saved Notebook that writes the tasks by their bare names."""
        from btf_viewer_pkg.investigation_notebook import (
            add_bookmark, dump_investigation, new_investigation, set_conclusion,
        )
        case = self.tmp / "case.json"
        case.write_text(dump_investigation(set_conclusion(add_bookmark(
            new_investigation(title=f"{_LONG[0]} is late"), type="observation",
            title=f"{_LONG[1]} preempted", note=f"by {_LONG[0]}[1]", bookmark_id="o",
            refs=[{"kind": "entity", "entity": f"{_LONG[1]}[2]"},
                  {"kind": "entity", "entity": f"{_LONG[1]}[77]"}],
        ), f"{_NEVER} is missing")), encoding="utf-8")
        return case

    def test_anonymize_hides_bare_names_in_the_notebook(self) -> None:
        import json
        trace = self.tmp / "leaky.btf"
        trace.write_text(_LEAKY_TRACE, encoding="utf-8")
        case = str(self._leaky_case())
        out = {}
        for fmt in ("html", "json"):
            for anon in (False, True):
                path = self.tmp / f"{anon}.{fmt}"
                self.assertEqual(_cli_report_run(_args(
                    str(trace), str(path), fmt, investigation=case, anonymize=anon)), 0)
                out[fmt, anon] = path.read_text(encoding="utf-8")
            self.assertIn(f"{_LONG[0]} is late", out[fmt, False])
            self.assertNotIn("Confidential", out[fmt, True])
        self.assertIn("Task-1 is late", out["html", True])
        self.assertIn("by Task-1", out["html", True])
        # References are checked against the real names, then replaced: the
        # other order would report every task as "not in the trace".
        self.assertNotIn("is not in the trace", out["html", True])
        for anon in (False, True):
            inv = json.loads(out["json", anon])["investigation"]
            self.assertEqual(inv["broken_references"]["issues"], [])
        self.assertEqual([r["entity"] for r in inv["bookmarks"][0]["refs"]],
                         ["Task-2", "Task-2[77]"])

    def test_anonymized_workspace_holds_no_task_names(self) -> None:
        import gzip
        import json
        import zipfile
        from btf_viewer_pkg.parser import _parse_btf

        trace = self.tmp / "leaky.btf.gz"
        trace.write_bytes(gzip.compress(_LEAKY_TRACE.encode("utf-8")))
        case = self._leaky_case()

        def members(name: str, **kw) -> dict:
            path = self.tmp / f"{name}.btfw"
            self.assertEqual(_cli_report_run(_args(
                str(trace), str(self.tmp / f"{name}.html"), "html",
                investigation=str(case), save_workspace=str(path), **kw)), 0)
            with zipfile.ZipFile(path) as zf:
                return {n: zf.read(n) for n in zf.namelist()}

        plain, anon = members("plain"), members("anon", anonymize=True)
        self.assertEqual(plain["trace/source.btf"], trace.read_bytes())
        self.assertEqual(set(plain), set(anon))
        self.assertIn(b"Confidential", plain["analysis/findings.json"])
        for name, data in anon.items():
            with self.subTest(member=name):
                self.assertNotIn(b"Confidential", data)
        manifest = json.loads(anon["manifest.json"])
        self.assertEqual(manifest["trace"]["name"], "trace.btf")  # no longer gzip
        self.assertTrue(manifest["analysis"]["settings"]["anonymized"])

        # The embedded trace still opens, and every member uses the same aliases.
        out = self.tmp / "embedded.btf"
        out.write_bytes(anon["trace/source.btf"])
        self.assertEqual({s.task for s in _parse_btf(str(out)).segments},
                         {"[0/1]Task-1", "[1/2]Task-2"})
        self.assertIn(b"Interval 7 \xc2\xb7 Task-1<", anon["reports/report.html"])
        book = json.loads(next(v for k, v in anon.items() if "bookmarks" in k))
        self.assertEqual(book["title"], "Task-1 is late")
        self.assertEqual(book["conclusion"], "Task-3 is missing")

    def test_full_labels_leave_no_cut_name_for_a_later_replacement(self) -> None:
        from btf_viewer_pkg.stats_html import (
            evidence_refs_from_findings, html_health_bars, html_matrix_heatmap,
            html_percentile_bars,
        )
        name = _LONG[0]
        row = {"task": name, "score": 5, "p50_ns": 1, "p95_ns": 2, "p99_ns": 3}
        finding = {"title": "t", "evidence_text": "x" * 150 + " " + name}
        for clip in (True, False):
            with self.subTest(clip=clip):
                texts = [
                    html_health_bars([row], clip=clip).split('class="lab">')[1],
                    html_percentile_bars([row], clip=clip),
                    html_matrix_heatmap([name], ["C0"], [[1]], title="t", clip=clip)
                    .split('rowlabel"')[1].split(">")[1],
                    evidence_refs_from_findings([finding], clip=clip)[0]["time_text"],
                ]
                self.assertEqual([name in t for t in texts], [not clip] * 4)

    def test_scoped_report_labels_cursor_range(self) -> None:
        out = self.tmp / "s.csv"
        args = _args(str(self.trace), str(out), "csv")
        args.lo, args.hi = 1000, 2000
        rc = _cli_report_run(args)
        self.assertEqual(rc, 0)
        body = out.read_text(encoding="utf-8-sig")
        self.assertIn("Scope,C1", body)


if __name__ == "__main__":
    unittest.main()
