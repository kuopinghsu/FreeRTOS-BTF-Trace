"""CPU time, mutex waits, preemptors and names when a cursor range cuts the slices,
and the largest changes in the Trace Compare summary.
"""
from __future__ import annotations

import csv
import os
import re
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg import _bootstrap  # noqa: E402

_bootstrap.install()

from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.cli import _cli_report_run  # noqa: E402
from btf_viewer_pkg.parser import (  # noqa: E402
    _collect_preemption_events, _parse_btf, _sched_load_over_time_rows,
)
from btf_viewer_pkg.ux_explore import (  # noqa: E402
    _harvest_ux_events_from_segments,
    compare_notable_changes,
    compare_p99_delta_chart_svg,
    compare_summary_change_bar_rows,
    compare_summary_change_bars_svg,
    compare_summary_decision_html,
    compare_summary_strip,
    core_util_over_time,
    detect_timeline_anomalies,
    harvest_cpu_slices,
    harvest_ux_events,
    health_inputs_from_events,
    mutex_waits_in_range,
    preemption_pairs,
    task_core_matrix,
    unified_jitter,
)

# Long runs 10-20000 on Core_0 and 21000 to the end; Short has whole slices.
_CUT_TRACE = """\
#version 2.2.0
#timeScale us
10,Core_0,0,T,Long[1],0,resume,
6000,Core_1,0,T,Short[2],0,resume,
7000,Core_1,0,T,Short[2],0,preempt,
20000,Core_0,0,T,Long[1],0,preempt,
21000,Core_0,0,T,Long[1],0,resume,
22000,Core_1,0,T,Short[2],0,resume,
23000,Core_1,0,T,Short[2],0,preempt,
30000,Core_1,0,STI,tick,0,trigger,end
"""

# V leaves Core_0 at 100 for A, and resumes on Core_1, where B ran meanwhile.
_MIGRATE_TRACE = """\
#version 2.2.0
#timeScale us
0,Core_0,0,T,V[1],0,resume,
0,Core_1,0,T,B[3],0,resume,
100,Core_0,0,T,V[1],0,preempt,
100,Core_0,0,T,A[2],0,resume,
200,Core_1,0,T,B[3],0,preempt,
200,Core_1,0,T,V[1],0,resume,
300,Core_1,0,T,V[1],0,preempt,
400,Core_0,0,T,A[2],0,preempt,
"""

# In 0-1000 Worker is dispatched, but its slice ends later.
_DISPATCH_TRACE = """\
#version 2.2.0
#timeScale us
0,Core_0,0,T,Main[1],0,resume,
100,Core_0,0,T,Worker[0x7],0,preempt,create pri:3
200,Core_0,0,T,Main[1],0,preempt,
210,Core_0,0,T,Worker[0x7],0,resume,
5000,Core_0,0,T,Worker[0x7],0,preempt,
5010,Core_0,0,T,Main[1],0,resume,
5100,Core_0,0,T,Main[1],0,preempt,
"""


class _TraceCase(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        # Before the report makes one: on macOS that would be on the screen.
        with mock.patch.dict(os.environ, {"QT_QPA_PLATFORM": "offscreen"}):
            cls.app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        env = mock.patch.dict(os.environ)  # the report drops QT_QPA_PLATFORM
        env.start()
        self.addCleanup(env.stop)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)

    def _parse(self, text: str):
        path = self.tmp / "t.btf"
        path.write_text(text, encoding="utf-8")
        return _parse_btf(str(path))

    def _report(self, text: str, fmt: str, lo: int, hi: int, anonymize: bool = False) -> str:
        path, out = self.tmp / "r.btf", self.tmp / f"r.{fmt}"
        path.write_text(text, encoding="utf-8")
        self.assertEqual(_cli_report_run(types.SimpleNamespace(
            trace=str(path), output=str(out), format=fmt, lo=lo, hi=hi,
            anonymize=anonymize, investigation=None, save_workspace=None,
            embed_trace=True)), 0)
        return out.read_text(encoding="utf-8")


class CpuSlicesTests(_TraceCase):
    def test_slices_cut_by_the_range_count_as_cpu_time(self) -> None:
        trace = self._parse(_CUT_TRACE)
        cores = ["Core_0", "Core_1"]
        lo, hi = 5000, 19000
        cpu = harvest_cpu_slices(trace, lo, hi)
        self.assertEqual(
            [(e["task"], e["start"], e["stop"]) for e in cpu],
            [("Long[1]", 5000, 19000), ("Short[2]", 6000, 7000)])
        for row in core_util_over_time(cpu, cores, lo, hi)["bins"]:
            self.assertEqual(row["cells"]["Core_0"]["pct"], 100.0)
        for row in _sched_load_over_time_rows(trace, cpu, lo, hi):
            self.assertEqual(row["busiest_core"], "Core_0")
        matrix = task_core_matrix(cpu, cores, hi - lo)
        self.assertEqual(matrix["rows"][0]["task"], "Long[1]")
        self.assertAlmostEqual(matrix["rows"][0]["cells"]["Core_0"]["pct_span"], 100.0)
        # Durations stay samples of whole slices.
        events = harvest_ux_events(trace, lo, hi)
        self.assertEqual([e["task"] for e in events if e["kind"] == "exec"], ["Short[2]"])
        health = {r["task"]: r for r in health_inputs_from_events(events, hi - lo, None, cpu)}
        self.assertAlmostEqual(health["Long[1]"]["cpu_pct"], 100.0)
        self.assertEqual(health["Long[1]"]["exec_n"], 0)
        self.assertEqual(health["Short[2]"]["exec_n"], 1)

    def test_slice_open_at_trace_end_counts_as_cpu_time(self) -> None:
        trace = self._parse(_CUT_TRACE)
        self.assertTrue(trace.open_at_end_tasks)
        total = {}
        for ev in harvest_cpu_slices(trace):
            total[ev["task"]] = total.get(ev["task"], 0) + ev["duration"]
        self.assertEqual(total, {
            "Long[1]": 19990 + trace.time_max - 21000, "Short[2]": 2000})

    def test_report_of_a_range_inside_one_slice(self) -> None:
        rows = list(csv.reader(self._report(_CUT_TRACE, "csv", 8000, 18000).splitlines()))

        def section(title: str) -> list:
            at = next(i for i, r in enumerate(rows) if r and r[0].startswith(title))
            end = next(i for i in range(at, len(rows)) if not rows[i])
            return rows[at + 1:end]

        for row in section("Core Utilization Over Time")[1:]:
            self.assertEqual(row[1], "100.0%")
        self.assertEqual(section("Task × Core")[1][:2], ["Long[1]", "100.0%"])
        self.assertEqual(section("Task Health")[1][0], "Long[1]")
        self.assertEqual(section("Scheduling Load Over Time")[1][3], "Core_0")


class PreemptorCoreTests(_TraceCase):
    def test_preemptors_ran_on_the_core_the_victim_left(self) -> None:
        trace = self._parse(_MIGRATE_TRACE)
        pairs = [(p["preemptor"], p["core"], p["duration"])
                 for p in preemption_pairs(harvest_ux_events(trace)) if p["victim"] == "V[1]"]
        self.assertEqual(pairs, [("A[2]", "Core_0", 100)])
        chain = [(name, dur) for mk, name, _t, dur, _s in _collect_preemption_events(trace)
                 if mk.endswith("V")]
        self.assertEqual(chain, [("A[2]", 100)])

    def test_no_preemptor_from_other_cores_when_none_ran_on_the_known_core(self) -> None:
        block = {"kind": "block", "task": "V[1]", "mk": "V[1]", "start": 0, "stop": 50,
                 "core": "Core_1", "prev_core": "Core_0"}
        other = {"kind": "exec", "task": "B[3]", "mk": "B[3]", "start": 0, "stop": 50,
                 "core": "Core_1"}
        self.assertEqual(preemption_pairs([block, other]), [])


    def test_matrix_and_chain_count_the_same_gaps_in_a_range(self) -> None:
        rows = []
        for i in range(8):
            task = ("V[1]", "A[2]")[i % 2]
            rows += [f"{i * 100},Core_0,0,T,{task},0,resume,",
                     f"{i * 100 + 100},Core_0,0,T,{task},0,preempt,"]
        trace = self._parse("#version 2.2.0\n#timeScale us\n" + "\n".join(rows) + "\n")
        # The whole trace; V's slice 0-100 cut; its slice 600-700 cut as well.
        for lo, hi, gaps in ((0, 800, 3), (50, 800, 2), (50, 650, 1)):
            with self.subTest(lo=lo, hi=hi):
                events = harvest_ux_events(trace, lo, hi)
                pairs = [p["start"] for p in preemption_pairs(events) if p["victim"] == "V[1]"]
                chain = [at for mk, _n, at, _d, _s in _collect_preemption_events(trace, lo, hi)
                         if mk.endswith("V")]
                self.assertEqual(pairs, chain)
                self.assertEqual(len(pairs), gaps)
                self.assertEqual(
                    [e for e in events if e["kind"] in ("exec", "block")],
                    [e for e in _harvest_ux_events_from_segments(trace, lo, hi)
                     if e["kind"] in ("exec", "block")])


class BusyCoreAnomalyTests(_TraceCase):
    def test_core_kept_busy_by_one_long_slice(self) -> None:
        trace = self._parse(_CUT_TRACE)
        lo, hi = 5000, 19000
        found = detect_timeline_anomalies(
            harvest_ux_events(trace, lo, hi), None,
            cpu_slices=harvest_cpu_slices(trace, lo, hi), lo=lo, hi=hi)
        busy = [e for e in found if e["kind"] == "cpu"]
        self.assertEqual({e["task"] for e in busy}, {"Core_0"})
        self.assertEqual((min(e["start"] for e in busy), max(e["stop"] for e in busy)), (lo, hi))
        self.assertIn("CPU Core_0 utilization spike 100.0%",
                      self._report(_CUT_TRACE, "csv", lo, hi))


class MutexBlockingExportTests(_TraceCase):
    def test_exports_list_every_pair(self) -> None:
        rows = []
        for m in range(30):
            t = m * 100
            for task, at in (("Low[1]", t), ("High[2]", t + 20)):
                rows += [f"{at},Core_0,0,T,{task},0,resume,",
                         f"{at + 1},Core_0,0,STI,mutex,0,trigger,take 0x{m + 16:x}",
                         f"{at + 19},Core_0,0,STI,mutex,0,trigger,give 0x{m + 16:x}",
                         f"{at + 20},Core_0,0,T,{task},0,preempt,"]
        text = "#version 2.2.0\n#timeScale us\n" + "\n".join(rows) + "\n"
        table = self._report(text, "csv", 0, 3000).split("\nMutex Blocking")[1]
        self.assertEqual(table.split("\n\n")[0].count("High[2],"), 30)
        page = self._report(text, "html", 0, 3000).split("<h2>Mutex Blocking")[1]
        self.assertEqual(page.split("</section>")[0].count("<td>High[2]</td>"), 30)


class PreemptionMatrixExportTests(_TraceCase):
    def test_exports_list_every_victim(self) -> None:
        rows = [f"{(t + end) * 10},Core_0,0,T,T{t % 20}[{t % 20 + 1}],0,{state},"
                for t in range(40) for end, state in enumerate(("resume", "preempt"))]
        text = "#version 2.2.0\n#timeScale us\n" + "\n".join(rows) + "\n"
        table = self._report(text, "csv", 0, 400).split("\nPreemption Matrix")[1]
        page = self._report(text, "html", 0, 400).split("<h2>Preemption Matrix")[1]
        for t in range(20):
            self.assertIn(f"\nT{t}[{t + 1}],", table.split("\n\n")[0])
            self.assertIn(f"<tr><td>T{t}[{t + 1}]</td>", page.split("</section>")[0])


class MutexWaitRangeTests(unittest.TestCase):
    @staticmethod
    def _trace():
        def hold(task, start, stop):
            return {"holder_label": task, "holder_mk": task, "start_ns": start, "stop_ns": stop}
        return types.SimpleNamespace(time_scale="ns", sync_objects={"m": {
            "kind": "mutex", "key": "m",
            "holds": [hold("L[1]", 0, 10_000_000), hold("H[2]", 10_000_000, 10_000_500)]}})

    def test_waits_are_cut_to_the_range(self) -> None:
        trace = self._trace()
        self.assertEqual([w["duration"] for w in mutex_waits_in_range(trace)], [10_000_000])
        # The handoff inside the range, and after it.
        for lo, hi, want in ((9_999_000, 10_001_000, (9_999_000, 10_000_000)),
                             (4_000, 6_000, (4_000, 6_000))):
            waits = mutex_waits_in_range(trace, lo, hi)
            self.assertEqual([(w["start"], w["stop"]) for w in waits], [want])
            self.assertEqual(waits[0]["duration"], want[1] - want[0])
            self.assertEqual(waits[0]["jump_ns"], want[0])
        self.assertEqual(mutex_waits_in_range(trace, 10_000_000, 10_001_000), [])


class JitterNameTests(_TraceCase):
    def test_task_with_only_dispatch_samples_has_its_name(self) -> None:
        self.assertEqual(
            unified_jitter([], {"\x007\x00Worker": [5, 50]})[0]["task"], "Worker[7]")
        self.assertEqual(
            unified_jitter([], {"\x007\x00Worker": [5, 50]},
                           {"\x007\x00Worker": "[0/0x7]Worker"})[0]["task"], "Worker[0x7]")

    def test_report_of_a_range_has_no_internal_key(self) -> None:
        for fmt in ("csv", "html"):
            plain = self._report(_DISPATCH_TRACE, fmt, 0, 1000)
            self.assertIn("Worker[0x7]", plain)
            self.assertNotIn("\0", plain)
            anon = self._report(_DISPATCH_TRACE, fmt, 0, 1000, anonymize=True)
            self.assertNotIn("\0", anon)
            self.assertNotIn("Worker", anon)


class CompareSummaryTests(unittest.TestCase):
    TABLES = {"summary": [
        ["Blocking time /s", "9 ms", "1 ms", "+8 ms"],
        ["Core gap max", "8 ms", "1 ms", "+7 ms"],
        ["Core gap avg", "7 ms", "1 ms", "+6 ms"],
        ["Mutex blocking (total)", "6 ms", "1 ms", "+5 ms"],
        ["Response P99 (worst task)", "1 ms (A[1])", "2 ms (A[1])", "−1 ms"],
    ]}

    def test_largest_regression_is_named_behind_larger_improvements(self) -> None:
        strip = compare_summary_strip(self.TABLES, 4)
        self.assertEqual([r["label"] for r in strip["regressions"]], ["Response P99 (worst task)"])
        self.assertEqual(len(strip["improvements"]), 4)
        notable = compare_notable_changes(self.TABLES, 4)
        self.assertEqual(notable["investigate"]["section_id"], "response")
        self.assertEqual(notable["investigate"]["task"], "A[1]")
        self.assertEqual(len(notable["rows"]), 4)
        self.assertRegex(
            compare_summary_decision_html(self.TABLES),
            r"Biggest mover</span><span[^>]*>Response P99 \(worst task\)")

    def test_change_bars_of_rates_below_one(self) -> None:
        small, large = compare_summary_change_bar_rows({"summary": [
            ["Migrations /s", "0.10/s", "0.50/s", "−0.40/s"],
            ["Context switches /s", "10/s", "50/s", "−40/s"],
        ]})
        self.assertAlmostEqual(small["rel_pct"], 80.0)
        self.assertAlmostEqual(large["rel_pct"], 80.0)
        self.assertIn("+80.0%", small["change"])

    def test_change_bars_have_whole_labels(self) -> None:
        names = ["Context switches", "Context switches /s", "Mutex blocking (total)",
                 "Mutex blocking /s", "Response P99 (worst task)"]
        svg = compare_summary_change_bars_svg(
            [{"label": n, "cand": 0.5, "change": "x"} for n in names])
        self.assertEqual(re.findall(r'cmp-chart-label"[^>]*>([^<]*)<', svg), names)
        # The bars and the axis start behind the longest label.
        axis = float(re.search(r'x="([\d.]+)" y="34"', svg).group(1))
        self.assertGreater(axis, 12 + 6 * len(names[-1]))
        svg = compare_p99_delta_chart_svg([{"label": "N" * 40, "cand": 1.0, "change": "x"}])
        self.assertIn(">" + "N" * 25 + "…<", svg)


if __name__ == "__main__":
    unittest.main()
