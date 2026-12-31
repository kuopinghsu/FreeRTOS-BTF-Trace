"""Preemptions of a whole gap, events of one tick, and damaged times."""
from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path

import tests  # noqa: F401  the settings file of the tests

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install

install()

from btf_viewer_pkg.parser import (  # noqa: E402
    _build_interval_data, _build_interval_marker_index, _classify_offcpu_gaps,
    _collect_preemption_events, _parse_btf, _priority_stats_rows, _task_merge_key)

EXAMPLE = Path(__file__).resolve().parents[2] / "tracedata" / "example-2cores.btf.gz"


def _trace(*lines: str):
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "t.btf")
        Path(path).write_text("#timeScale us\n" + "\n".join(lines) + "\n", encoding="utf-8")
        return _parse_btf(path)


def _runs(*runs) -> list:
    """One core: (task, start, end) as lines."""
    out = []
    for task, start, end in runs:
        out += [f"{start},Core_0,0,T,{task},0,resume,", f"{end},Core_0,0,T,{task},0,preempt,"]
    return out


class PreemptionTest(unittest.TestCase):
    def test_every_task_of_the_gap_counts(self) -> None:
        trace = _trace(*_runs(
            ("V[1]", 0, 100), ("A[2]", 100, 200), ("B[3]", 200, 300),
            ("IDLE0[4]", 300, 1400), ("V[1]", 1400, 1500)))
        events = [(name, at, ns) for _mk, name, at, ns, _seg in _collect_preemption_events(trace)]
        self.assertEqual(events, [("A[2]", 100, 100), ("B[3]", 200, 100)])
        gaps = _classify_offcpu_gaps(trace)
        self.assertEqual(gaps[_task_merge_key("V[1]")], [(1300, "preempted", 1400)])

    def test_a_gap_with_idle_only(self) -> None:
        trace = _trace(*_runs(("A[2]", 0, 100), ("V[1]", 100, 200), ("IDLE0[4]", 200, 900),
                              ("V[1]", 900, 1000)))
        self.assertEqual(_collect_preemption_events(trace), [])
        self.assertEqual(_classify_offcpu_gaps(trace)[_task_merge_key("V[1]")],
                         [(700, "period_wait", 900)])


class SameTickTest(unittest.TestCase):
    def test_intervals_without_a_gap(self) -> None:
        lines = _runs(("A[1]", 0, 400))
        for i in range(3):
            lines += [f"{i * 100},Core_0,0,STI,interval_start,0,trigger,1 tid:1",
                      f"{(i + 1) * 100},Core_0,0,STI,interval_stop,0,trigger,1 tid:1"]
        # Within one tick.
        lines += ["350,Core_0,0,STI,interval_start,0,trigger,1 tid:1",
                  "350,Core_0,0,STI,interval_stop,0,trigger,1 tid:1"]
        trace = _trace(*lines)
        want = [(0, 100), (100, 200), (200, 300), (350, 350)]
        self.assertEqual([(i.start_ns, i.stop_ns) for i in trace.interval_instances], want)
        self.assertEqual(
            [(i.start_ns, i.stop_ns) for i in _build_interval_data(trace.sti_events)[0]], want)
        self.assertEqual(_build_interval_marker_index(trace.sti_events),
                         trace.interval_marker_by_id)

    def test_take_and_give(self) -> None:
        events = ((10, "create"), (10, "give"), (50, "take"), (50, "give"),
                  (60, "take"), (90, "give"))
        trace = _trace(*_runs(("A[1]", 0, 400)),
                       *(f"{at},Core_0,0,STI,mutex,0,trigger,{what} 0x10" for at, what in events))
        self.assertEqual(trace.sync_issues, [])
        (obj,) = trace.sync_objects.values()
        self.assertEqual([h["duration_ns"] for h in obj["holds"]], [0, 30])


def _spans(trace, task: str) -> list:
    return [(s.start, s.end, s.core)
            for s in trace.seg_map_by_merge_key.get(_task_merge_key(task), [])]


class SameTickSwitchTest(unittest.TestCase):
    def test_resumed_in_the_tick_of_its_preemption(self) -> None:
        trace = _trace(
            "0,Core_0,0,T,W[1],0,resume,", "100,Core_0,0,T,W[1],0,preempt,",
            "100,Core_0,0,T,Short[2],0,resume,", "100,Core_0,0,T,Short[2],0,preempt,",
            "100,Core_0,0,T,W[1],0,resume,", "900,Core_0,0,T,W[1],0,preempt,",
            *_runs(("IDLE0[3]", 900, 1000)))
        self.assertEqual(_spans(trace, "W[1]"), [(0, 100, "Core_0"), (100, 900, "Core_0")])
        self.assertEqual(_spans(trace, "Short[2]"), [])
        self.assertEqual(round(trace.core_util_pct["Core_0"]), 90)

    def test_moved_to_another_core_in_one_tick(self) -> None:
        stop, go = "100,Core_1,0,T,W[1],0,preempt,", "100,Core_0,0,T,W[1],0,resume,"
        for lines in ((stop, go), (go, stop)):
            with self.subTest(first=lines[0]):
                trace = _trace("0,Core_1,0,T,W[1],0,resume,", *lines,
                               "300,Core_0,0,T,W[1],0,preempt,")
                self.assertEqual(_spans(trace, "W[1]"),
                                 [(0, 100, "Core_1"), (100, 300, "Core_0")])

    def test_a_run_within_one_tick_ends(self) -> None:
        trace = _trace(*_runs(("A[1]", 0, 100), ("B[2]", 100, 100), ("A[1]", 200, 400)))
        self.assertEqual(_spans(trace, "B[2]"), [])
        self.assertEqual(_spans(trace, "A[1]"), [(0, 100, "Core_0"), (200, 400, "Core_0")])


class PriorityScopeTest(unittest.TestCase):
    def test_inversion_within_the_cursors(self) -> None:
        trace = _parse_btf(str(EXAMPLE))
        self.assertGreater(max(r[11] for r in _priority_stats_rows(trace)), 100)
        seen = 0
        for ep in trace.priority_episodes:
            for row in _priority_stats_rows(trace, ep.start_ns, ep.start_ns + 10):
                self.assertLessEqual(row[11], 10)
                self.assertLessEqual(row[11], row[9])
                seen += 1
        self.assertGreater(seen, 0)
        # The parts of an episode add up to the whole.
        ep = max(trace.priority_episodes, key=lambda e: e.stop_ns - e.start_ns)
        mid = (ep.start_ns + ep.stop_ns) // 2

        def total(lo: int, hi: int) -> int:
            return sum(r[11] for r in _priority_stats_rows(trace, lo, hi) if r[0] == ep.mk)

        self.assertEqual(total(ep.start_ns, mid) + total(mid, ep.stop_ns),
                         total(ep.start_ns, ep.stop_ns))


class DamagedTimeTest(unittest.TestCase):
    def test_a_time_out_of_range_is_skipped(self) -> None:
        good = _runs(("A[1]", 0, 400))
        for bad in ("99999999999999999999", "-99999999999999999999", str((1 << 61) + 1)):
            with self.subTest(time=bad):
                trace = _trace(good[0], f"{bad},Core_0,0,T,A[1],0,preempt,", good[1])
                self.assertEqual((trace.time_min, trace.time_max), (0, 400))
                self.assertEqual(trace.meta["_skipped_lines"], "1")


if __name__ == "__main__":
    unittest.main()
