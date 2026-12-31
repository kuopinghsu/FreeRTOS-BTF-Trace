"""Cursor-range BTF slice export (GUI + CLI)."""
from __future__ import annotations

import argparse
import gzip
import os
import sys
import tempfile
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.btf_slice import (  # noqa: E402
    filter_btf_file_to_range,
    filter_btf_text_to_range,
    reconstruct_btf_slice,
    write_btf_text,
)
from btf_viewer_pkg.cli import _cli_slice_run  # noqa: E402
from btf_viewer_pkg.parser import BtfTrace, StiEvent, TaskSegment, _parse_btf  # noqa: E402

_SRC = """\
#version 1.0.0
#timeScale us
0,Core_0,0,C,1000000
100,Core_0,0,T,Worker,0,resume,
150,Core_0,0,T,Worker,0,preempt,
200,Core_0,0,T,Worker,0,resume,
250,Core_0,0,STI,ERR,0,trigger,boom
300,Core_0,0,T,Worker,0,preempt,
"""


class BtfSliceTests(unittest.TestCase):
    def test_filter_keeps_meta_c_and_in_range_events(self) -> None:
        text, kept = filter_btf_text_to_range(_SRC, 200, 250)
        self.assertIn("#version 1.0.0", text)
        self.assertIn("#sliced 200-250", text)
        self.assertIn("0,Core_0,0,C,1000000", text)
        self.assertIn("200,Core_0,0,T,Worker,0,resume,", text)
        self.assertIn("250,Core_0,0,STI,ERR,0,trigger,boom", text)
        self.assertNotIn("100,Core_0,0,T,Worker,0,resume,", text)
        self.assertNotIn("300,Core_0,0,T,Worker,0,preempt,", text)
        self.assertEqual(kept, 2)

    def test_filter_swaps_inverted_range(self) -> None:
        text, kept = filter_btf_text_to_range(_SRC, 250, 200)
        self.assertEqual(kept, 2)
        self.assertIn("#sliced 200-250", text)

    def test_tasks_running_at_the_edges_stay(self) -> None:
        src = (
            "#timeScale us\n"
            "0,Core_0,0,T,A[1],0,preempt,create pri:3\n"
            "0,Core_0,0,T,B[2],0,preempt,create pri:4\n"
            "10,Core_0,0,T,A[1],0,resume,\n"
            "1000,A[1],0,T,B[2],0,resume,\n"
            "1100,B[2],0,T,A[1],0,resume,\n"
            "2000,Core_0,0,T,A[1],0,preempt,\n")
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "t.btf")

            def parse(text):
                Path(path).write_text(text, encoding="utf-8")
                return _parse_btf(path)

            def part(trace, lo, hi):
                return sorted((s.core, s.task, max(s.start, lo), min(s.end, hi))
                              for s in trace.segments if max(s.start, lo) < min(s.end, hi))

            whole = parse(src)
            for lo, hi in ((500, 1500), (1000, 1100), (200, 300), (1050, 2000), (10, 1050)):
                text, _ = filter_btf_text_to_range(src, lo, hi, whole)
                t = parse(text)
                self.assertEqual(part(t, lo, hi), part(whole, lo, hi), text)
                self.assertEqual((t.time_min, t.time_max), (lo, hi), text)
                self.assertEqual(t.task_base_priority, whole.task_base_priority)

    def test_write_gz_roundtrip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "win.btf.gz"
            write_btf_text("#ok\n1,Core_0,0,T,A,0,resume,\n", str(dest))
            with gzip.open(dest, "rt", encoding="utf-8") as fh:
                body = fh.read()
            self.assertIn("#ok", body)

    def test_reconstruct_from_segments(self) -> None:
        trace = BtfTrace(
            time_scale="us",
            meta={"creator": "test"},
            tasks=["Worker"],
            segments=[
                TaskSegment(task="Worker", start=100, end=400, core="Core_0"),
            ],
            sti_events=[
                StiEvent(time=220, core="Core_0", target="ERR", event="trigger", note="boom"),
            ],
            sti_channels=[],
            sti_events_by_target={},
            time_min=100,
            time_max=400,
            task_repr={"Worker": "Worker"},
        )
        text, kept = reconstruct_btf_slice(trace, 150, 250)
        self.assertIn("#creator test", text)
        self.assertIn("#sliced 150-250", text)
        self.assertIn("150,Core_0,0,T,Worker,0,resume,", text)
        self.assertIn("250,Core_0,0,T,Worker,0,preempt,", text)
        self.assertIn("220,Core_0,0,STI,ERR,0,trigger,boom", text)
        self.assertEqual(kept, 3)

    def test_reconstruct_keeps_the_order_within_a_tick(self) -> None:
        src = (
            "#timeScale us\n"
            "10,Core_0,0,T,A[1],0,resume,\n"
            "10,Core_1,0,T,B[2],0,resume,\n"
            "100,Core_0,0,STI,mutex,0,trigger,take 0x10\n"
            "100,Core_0,0,STI,mutex,0,trigger,give 0x10\n"
            "150,Core_0,0,STI,interval_start,0,trigger,x tid:1\n"
            "160,Core_0,0,STI,interval_stop,0,trigger,x tid:1\n"
            "160,Core_0,0,STI,interval_start,0,trigger,x tid:1\n"
            "170,Core_0,0,STI,interval_stop,0,trigger,x tid:1\n"
            "500,A[1],0,T,[0/3]IDLE,0,resume,\n"
            "500,B[2],0,T,A[1],0,resume,\n"         # A goes on on the other core
            "900,A[1],0,T,[1/4]IDLE,0,resume,\n"    # both cores idle
            "1000,Core_0,0,T,[0/3]IDLE,0,preempt,\n"
            "1000,Core_1,0,T,[1/4]IDLE,0,preempt,\n")
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "t.btf")

            def parse(text):
                Path(path).write_text(text, encoding="utf-8")
                return _parse_btf(path)

            def content(trace):
                return (sorted((s.core, s.task, s.start, s.end) for s in trace.segments),
                        [(i.start_ns, i.stop_ns) for i in trace.interval_instances],
                        len(trace.sync_issues))

            whole = parse(src)
            self.assertEqual(content(whole)[1:], ([(150, 160), (160, 170)], 0))
            self.assertIn(("Core_1", "A[1]", 500, 900), content(whole)[0])
            text, _ = reconstruct_btf_slice(whole, 10, 1000)
            self.assertEqual(content(parse(text)), content(whole), text)

    @staticmethod
    def _parse_text(text: str):
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "t.btf")
            Path(path).write_text(text, encoding="utf-8")
            return _parse_btf(path)

    def test_a_slice_keeps_its_range_when_nothing_runs_at_the_edges(self) -> None:
        src = "#timeScale us\n" + "".join(
            f"{k * 1000},Core_0,0,T,Ctl[3],0,resume,\n{k * 1000 + 100},Core_0,0,T,Ctl[3],0,preempt,\n"
            for k in range(10))
        whole = self._parse_text(src)
        self.assertEqual((whole.time_min, whole.time_max), (0, 9100))
        text, _ = filter_btf_text_to_range(src, 500, 1500, whole)
        part = self._parse_text(text)
        self.assertEqual((part.time_min, part.time_max), (500, 1500))
        again, _ = reconstruct_btf_slice(whole, 500, 1500)
        self.assertEqual((self._parse_text(again).time_min, self._parse_text(again).time_max), (500, 1500))
        # A slice of a slice has the inner range, also one written before with both.
        for inner in (filter_btf_text_to_range(text, 800, 1200, part)[0],
                      reconstruct_btf_slice(part, 800, 1200)[0]):
            self.assertEqual(inner.count("#sliced"), 1)
            t = self._parse_text(inner)
            self.assertEqual((t.time_min, t.time_max), (800, 1200))
        t = self._parse_text("#sliced 800-1200\n#sliced 500-1500\n" + src.split("\n")[0] +
                             "\n1000,Core_0,0,T,Ctl[3],0,resume,\n1100,Core_0,0,T,Ctl[3],0,preempt,\n")
        self.assertEqual((t.time_min, t.time_max), (800, 1200))

    def test_a_wrong_range_in_the_header_hides_nothing(self) -> None:
        body = "100,Core_0,0,T,A[1],0,resume,\n200,Core_0,0,T,A[1],0,preempt,\n"
        for value, want in (("150-160", (100, 200)), ("160-150", (100, 200)), ("x", (100, 200)),
                            ("0-9999999999999999999", (100, 200)), ("-5-250", (-5, 250))):
            t = self._parse_text(f"#sliced {value}\n{body}")
            self.assertEqual((t.time_min, t.time_max), want, value)

    def test_the_core_is_known_when_a_resume_names_the_task_before(self) -> None:
        src = (
            "#timeScale us\n"
            "0,Core_0,0,T,IDLE0,0,resume,\n"
            "0,Core_1,0,T,IDLE1,0,resume,\n"
            "100,IDLE1,0,T,Worker[5],0,resume,\n"
            "200,Worker[5],0,T,IDLE1,0,resume,\n"
            "300,IDLE0,0,T,Motor[6],0,resume,\n"
            "400,Motor[6],0,T,IDLE0,0,resume,\n")
        whole = self._parse_text(src)
        for lo in (100, 101, 200, 300):
            text, _ = filter_btf_text_to_range(src, lo, 350, whole)
            part = self._parse_text(text)
            self.assertEqual(
                sorted((s.core, s.task, s.start, s.end) for s in part.segments),
                sorted((s.core, s.task, max(s.start, lo), min(s.end, 350)) for s in whole.segments
                       if max(s.start, lo) < min(s.end, 350)), text)
            self.assertEqual((part.time_min, part.time_max), (lo, 350))
        # Lines that name the core need no help.
        named = src.replace("IDLE1,0,T,Worker", "Core_1,0,T,Worker").replace("Worker[5],0,T", "Core_1,0,T")
        self.assertNotIn(",preempt,", filter_btf_text_to_range(named, 100, 150, whole)[0].split("150,")[0])

    def test_reconstruct_keeps_a_run_that_touches_the_one_before(self) -> None:
        trace = self._parse_text(
            "#timeScale us\n"
            "0,Core_0,0,T,A[1],0,resume,\n"
            "100,Core_0,0,T,A[1],0,resume,\n"
            "200,Core_0,0,T,A[1],0,preempt,\n"
            "200,Core_0,0,T,IDLE,0,resume,\n"
            "300,Core_0,0,T,IDLE,0,preempt,\n")
        again = self._parse_text(reconstruct_btf_slice(trace, 0, 300)[0])
        self.assertEqual(sum(s.end - s.start for s in again.segments if s.task == "A[1]"), 200)

    def test_reconstruct_keeps_who_took_a_lock_in_the_tick_of_a_switch(self) -> None:
        trace = self._parse_text(
            "#timeScale us\n"
            "0,Core_0,0,T,A[1],0,resume,\n"
            "50,Core_0,0,STI,mutex,0,trigger,take 0x10\n"
            "100,Core_0,0,STI,mutex,0,trigger,give 0x10\n"
            "100,Core_0,0,T,A[1],0,preempt,\n"
            "100,Core_0,0,T,B[2],0,resume,\n"
            "100,Core_0,0,STI,mutex,0,trigger,take 0x10\n"
            "200,Core_0,0,STI,mutex,0,trigger,give 0x10\n"
            "300,Core_0,0,T,B[2],0,preempt,\n")

        def holds(t):
            return ([(h["holder_label"], h["start_ns"], h["stop_ns"])
                     for h in t.sync_objects["mutex:0x10"]["holds"]], t.sync_issues)

        self.assertEqual(holds(trace), ([("A[1]", 50, 100), ("B[2]", 100, 200)], []))
        self.assertEqual(holds(self._parse_text(reconstruct_btf_slice(trace, 0, 300)[0])), holds(trace))

    def test_cli_slice_writes_window(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "full.btf"
            dest = Path(tmp) / "window.btf"
            src.write_text(_SRC, encoding="utf-8")
            rc = _cli_slice_run(argparse.Namespace(
                trace=str(src), output=str(dest), lo=200, hi=250))
            self.assertEqual(rc, 0)
            body = dest.read_text(encoding="utf-8")
            self.assertIn("200,Core_0,0,T,Worker,0,resume,", body)
            self.assertNotIn("100,Core_0,0,T,Worker,0,resume,", body)

    def test_filter_file_gz(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "full.btf.gz"
            with gzip.open(src, "wt", encoding="utf-8") as fh:
                fh.write(_SRC)
            text, kept = filter_btf_file_to_range(str(src), 200, 300)
            self.assertEqual(kept, 3)
            self.assertIn("300,Core_0,0,T,Worker,0,preempt,", text)


if __name__ == "__main__":
    unittest.main()
