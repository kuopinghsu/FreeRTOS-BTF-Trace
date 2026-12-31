"""``Task-N`` aliasing for the Export dialog's Anonymize option.

Parity with ``web/tests/anonymizeExport.test.js``.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg.anonymize_export import (  # noqa: E402
    ANON_PREFIX,
    anonymize_btf_text,
    anonymize_json_strings,
    anonymize_report_html,
    anonymize_with_map,
    build_task_alias_map,
    report_text_anonymizer,
)

_NAMES = ["ControlTask", "IdleHook", "ControlTaskHelper", "Sensor"]


class BuildMapTests(unittest.TestCase):
    def test_sorted_stable_numbering(self):
        m = build_task_alias_map(_NAMES)
        self.assertEqual(m, {
            "ControlTask": "Task-1",
            "ControlTaskHelper": "Task-2",
            "IdleHook": "Task-3",
            "Sensor": "Task-4",
        })

    def test_dedupes_and_trims_blanks(self):
        self.assertEqual(
            build_task_alias_map(["  A ", "A", "", None, "B"]),
            {"A": "Task-1", "B": "Task-2"})

    def test_unscheduled_names_do_not_shift_the_numbering(self):
        self.assertEqual(
            build_task_alias_map(["Zed", "Run"], ["Alpha", "Run", None]),
            {"Run": "Task-1", "Zed": "Task-2", "Alpha": "Task-3"})


class SubstitutionTests(unittest.TestCase):
    def setUp(self):
        self.m = build_task_alias_map(_NAMES)

    def test_whole_token_only(self):
        # "ControlTask" must not be replaced inside "ControlTaskHelper".
        out = anonymize_with_map("ControlTaskHelper ran after ControlTask", self.m)
        self.assertEqual(out, "Task-2 ran after Task-1")

    def test_name_before_punctuation(self):
        m = {"Alpha": "Task-1", "Beta": "Task-2"}
        for text, want in (
            ("Tasks: Beta, Alpha. Inspect", "Tasks: Task-2, Task-1. Inspect"),
            ("Ends with Alpha.", "Ends with Task-1."),
            ("Alpha... Beta?", "Task-1... Task-2?"),
            ("Alpha->Beta", "Task-1->Task-2"),
            ("Alpha.x Alpha-2 x.Alpha x-Alpha", "Alpha.x Alpha-2 x.Alpha x-Alpha"),
        ):
            self.assertEqual(anonymize_with_map(text, m), want)
        self.assertEqual(anonymize_report_html("<p>See Alpha.</p>", m), "<p>See Task-1.</p>")

    def test_btf_csv_line(self):
        line = "1000,Core_0,0,T,ControlTask,0,resume,\n2000,Core_0,0,T,Sensor,0,preempt,"
        out = anonymize_btf_text(line, self.m)
        self.assertIn(",T,Task-1,0,resume,", out)
        self.assertIn(",T,Task-4,0,preempt,", out)
        self.assertNotIn("ControlTask", out)

    def test_json_strings_recursive(self):
        obj = {
            "title": "ControlTask misses deadline",
            "rows": [{"label": "Sensor", "n": 3}],
            "nested": {"note": "see IdleHook"},
            "keep_number": 42,
        }
        out = anonymize_json_strings(obj, self.m)
        self.assertEqual(out["title"], "Task-1 misses deadline")
        self.assertEqual(out["rows"][0]["label"], "Task-4")
        self.assertEqual(out["rows"][0]["n"], 3)
        self.assertEqual(out["nested"]["note"], "see Task-3")
        self.assertEqual(out["keep_number"], 42)

    def test_empty_and_no_map_passthrough(self):
        self.assertEqual(anonymize_with_map("ControlTask", {}), "ControlTask")
        self.assertEqual(anonymize_with_map("", self.m), "")
        self.assertEqual(anonymize_with_map(None, self.m), "")


class FormatWordTests(unittest.TestCase):
    """Tasks named like words of the formats. Same data in web and Rust."""

    def setUp(self):
        self.m = build_task_alias_map(['Worker', 'display', 'mutex', 'resume', 'us'])

    def test_btf_fields_stay(self):
        src = [
            "#timeScale us",
            "#note Worker is late",
            "0,Core_0,0,C,Core_0,0,set_frequency,20",
            "0,Core_0,0,T,[0/1]mutex,0,preempt,create pri:4",
            "10,Core_0,0,T,[0/1]mutex,0,resume,",
            "20,[0/1]mutex,0,T,[0/2]resume,0,resume,",
            "25,Core_0,0,STI,mutex,0,trigger,take 0x10",
            "30,Core_0,0,STI,task,0,trigger,resume [0/2]resume",
            "40,Core_0,0,STI,task,0,trigger,set_priority Worker pri:5",
            "50,Core_0,0,STI,interval_start,0,trigger,display tid:1",
            "60,Core_0,0,STI,Worker,0,trigger,us, display",
            "bad line Worker",
        ]
        want = [
            "#timeScale us",
            "#note Task-1 is late",
            "0,Core_0,0,C,Core_0,0,set_frequency,20",
            "0,Core_0,0,T,[0/1]Task-3,0,preempt,create pri:4",
            "10,Core_0,0,T,[0/1]Task-3,0,resume,",
            "20,[0/1]Task-3,0,T,[0/2]Task-4,0,resume,",
            "25,Core_0,0,STI,mutex,0,trigger,take 0x10",
            "30,Core_0,0,STI,task,0,trigger,resume [0/2]Task-4",
            "40,Core_0,0,STI,task,0,trigger,set_priority Task-1 pri:5",
            "50,Core_0,0,STI,interval_start,0,trigger,Task-2 tid:1",
            "60,Core_0,0,STI,Task-1,0,trigger,Task-5, Task-2",
            "bad line Task-1",
        ]
        self.assertEqual(anonymize_btf_text("\n".join(src), self.m).split("\n"), want)

    def test_report_markup_stays(self):
        page = ('<style>.a{display:none}</style><p class="display" title="display &amp; x">display &lt;mutex&gt; us&amp;</p><script>var display=1</script><!-- display --><img alt=\'mutex\' src="mutex.png">')
        want = ('<style>.a{display:none}</style><p class="display" title="Task-2 &amp; x">Task-2 &lt;Task-3&gt; Task-5&amp;</p><script>var display=1</script><!-- display --><img alt=\'Task-3\' src="mutex.png">')
        self.assertEqual(anonymize_report_html(page, self.m), want)
        self.assertEqual(anonymize_report_html("a &amp; amp", {"amp": "Task-1"}), "a &amp; Task-1")
        self.assertEqual(anonymize_report_html("<b>R&amp;D</b>", {"R&D": "Task-1"}), "<b>Task-1</b>")

    def test_statistics_report_names(self):
        """Names of a Statistics report: ``Name[id]``, or bare without an id."""
        amap = {"Task": "Task-1", "Run[1]": "Task-2", "Run": "Task-3", "R&D[4]": "Task-4", "th": "Task-5"}
        swap = report_text_anonymizer(amap)
        for text, want in (
            ("Run[1] after Run, Task.", "Task-2 after Task-3, Task-1."),  # no alias is replaced again
            ("\u7531Run[1]\u5f15\u8d77 Runner Tasks", "\u7531Task-2\u5f15\u8d77 Runner Tasks"),
            ("Run_loop", "Task-3_loop"),
            ("", ""),
        ):
            self.assertEqual(swap(text), want)
        page = ('<h2>Task Health</h2><table class="th"><thead><tr><th>Task</th></tr></thead>'
                '<td title="R&amp;D[4]: 5%">R&amp;D[4] &amp; Task</td></table><h3>Run[1]</h3>')
        want = ('<h2>Task Health</h2><table class="th"><thead><tr><th>Task</th></tr></thead>'
                '<td title="Task-4: 5%">Task-4 &amp; Task-1</td></table><h3>Task-2</h3>')
        self.assertEqual(anonymize_report_html(page, amap, stats_names=True), want)

    def test_perfetto_codes_stay(self):
        self.assertEqual(anonymize_json_strings({"ph": "X", "cat": "task", "name": "X"}, {"X": "A", "task": "B"}),
                         {"ph": "X", "cat": "task", "name": "A"})
        fixed = {"s": "t", "displayTimeUnit": "ns", "timeScale": "us", "time_scale": "us"}
        self.assertEqual(anonymize_json_strings({**fixed, "name": "t"}, {"t": "A", "ns": "B", "us": "C"}),
                         {**fixed, "name": "A"})


class ParityTests(unittest.TestCase):
    def test_module_and_js_in_step(self):
        py = (BTF_ROOT / "btf_viewer_pkg" / "anonymize_export.py").read_text("utf-8")
        js = (BTF_ROOT / "web" / "src" / "utils" / "anonymizeExport.js").read_text("utf-8")
        for py_name, js_name in (
            ("def build_task_alias_map", "export function buildTaskAliasMap"),
            ("def trace_task_alias_map", "export function traceTaskAliasMap"),
            ("def anonymize_with_map", "export function anonymizeWithMap"),
            ("def anonymize_json_strings", "export function anonymizeJsonStrings"),
            ("def anonymize_btf_text", "export function anonymizeBtfText"),
            ('ANON_PREFIX = "Task-"', "export const ANON_PREFIX = 'Task-'"),
        ):
            self.assertIn(py_name, py, py_name)
            self.assertIn(js_name, js, js_name)


if __name__ == "__main__":
    unittest.main()
