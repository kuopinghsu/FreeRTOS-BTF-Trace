"""Tests for advanced scheduler / SMP statistics helpers."""
from __future__ import annotations

import unittest

from btf_viewer_pkg import _bootstrap

_bootstrap.install()

from btf_viewer_pkg.parser import (  # noqa: E402
    StiEvent,
    TaskSegment,
    _concurrency_level_plot_points,
    _concurrent_core_active_rows,
    _dispatch_latency_by_mk,
    _dispatch_latency_plot_points,
    _switch_overhead_plot_points,
    _switch_overhead_rows,
)
from btf_viewer_pkg.config import STATS_PINNABLE_SECTIONS  # noqa: E402


def _seg(task: str, start: int, end: int, core: str) -> TaskSegment:
    return TaskSegment(task=task, start=start, end=end, core=core)


class _FakeTrace:
    def __init__(self):
        self.time_min = 0
        self.time_max = 1000
        self.time_scale = "ns"
        self.core_names = ["Core_0", "Core_1"]
        self.core_segs = {
            "Core_0": [
                _seg("A[1]", 0, 100, "Core_0"),
                _seg("idle", 100, 110, "Core_0"),
                _seg("B[2]", 120, 200, "Core_0"),
            ],
            "Core_1": [
                _seg("B[2]", 50, 150, "Core_1"),
                _seg("A[1]", 150, 250, "Core_1"),
            ],
        }
        self.seg_map_by_merge_key = {
            "\x001\x00A": [
                _seg("A[1]", 0, 100, "Core_0"),
                _seg("A[1]", 150, 250, "Core_1"),
            ],
            "\x002\x00B": [
                _seg("B[2]", 50, 150, "Core_1"),
                _seg("B[2]", 120, 200, "Core_0"),
            ],
        }
        self.task_repr = {
            "\x001\x00A": "A[1]",
            "\x002\x00B": "B[2]",
        }
        self.task_create_times = {"\x001\x00A": 0}
        self.sti_events = []


class SchedulerSmpMetricsTest(unittest.TestCase):
    def test_catalogue_includes_new_sections(self) -> None:
        for sid in ("dispatch", "switch_overhead", "concurrency"):
            self.assertIn(sid, STATS_PINNABLE_SECTIONS)

    def test_switch_overhead_gap(self) -> None:
        rows = _switch_overhead_rows(_FakeTrace())
        by_core = {r[0]: r for r in rows}
        self.assertIn("Core_0", by_core)
        _core, n_sw, _mn, _avg, mx, total, _pct = by_core["Core_0"]
        self.assertEqual(n_sw, 2)
        self.assertEqual(mx, 10)
        self.assertEqual(total, 10)

    def test_concurrent_active_distribution(self) -> None:
        rows = _concurrent_core_active_rows(_FakeTrace())
        by_n = {r[0]: r[1] for r in rows}
        self.assertTrue(any(n >= 1 for n in by_n))
        self.assertEqual(sum(by_n.values()), 1000)

    def test_dispatch_from_create(self) -> None:
        by_mk = _dispatch_latency_by_mk(_FakeTrace())
        self.assertIn("\x001\x00A", by_mk)
        self.assertEqual(by_mk["\x001\x00A"]["samples"][0], 0)

    def test_unnamed_isr_resume_is_not_a_task(self) -> None:
        from btf_viewer_pkg.parser import StiEvent, _task_lifecycle_rows
        tr = _FakeTrace()
        tr.sti_events = [
            StiEvent(60, "Core_0", "task", "trigger", "resume/isr"),
            StiEvent(70, "Core_0", "task", "trigger", "resume"),
            StiEvent(80, "Core_0", "task", "trigger", "resume B[2]"),
        ]
        by_mk = _dispatch_latency_by_mk(tr)
        self.assertFalse(any(k.endswith("isr") or k == "resume" for k in by_mk))
        labels = [r[1] for r in _task_lifecycle_rows(tr)]
        self.assertNotIn("resume", labels)
        self.assertNotIn("/isr", labels)

    def test_dispatch_plot_points(self) -> None:
        pts = _dispatch_latency_plot_points(_FakeTrace(), "\x001\x00A")
        self.assertEqual(len(pts), 1)
        self.assertEqual(pts[0][0], 0)  # dispatch at create/start
        self.assertEqual(pts[0][1], 0)

    def test_dispatch_takes_the_next_slice_in_scope(self) -> None:
        tr = _FakeTrace()
        mk = "\x002\x00B"
        tr.task_create_times = {}
        tr.sti_events = [StiEvent(t, "Core_0", "task", "trigger", "resume B[2]")
                         for t in (40, 60, 70, 130)]
        self.assertEqual(_dispatch_latency_by_mk(tr)[mk]["samples"], [10, 60])
        self.assertEqual(_dispatch_latency_by_mk(tr)[mk]["duplicates"], 1)
        self.assertNotIn(mk, _dispatch_latency_by_mk(tr, 55, 110))

    def test_dispatch_does_not_read_all_slices_for_each_resume(self) -> None:
        reads = [0]

        class _CountedSeg:
            core, task = "Core_0", "B[2]"

            def __init__(self, start):
                self._start = start

            @property
            def start(self):
                reads[0] += 1
                return self._start

        tr, n = _FakeTrace(), 500
        mk = "\x002\x00B"
        tr.task_create_times = {}
        tr.seg_map_by_merge_key = {mk: [_CountedSeg(i * 10 + 5) for i in range(n)]}
        tr.sti_events = [StiEvent(i * 10, "Core_0", "task", "trigger", "resume B[2]")
                         for i in range(n)]
        self.assertEqual(_dispatch_latency_by_mk(tr)[mk]["samples"], [5] * n)
        self.assertLess(reads[0], 20 * n)

    def test_switch_overhead_plot_points(self) -> None:
        pts = _switch_overhead_plot_points(_FakeTrace(), "Core_0")
        self.assertEqual(len(pts), 2)
        gaps = sorted(p[1] for p in pts)
        self.assertEqual(gaps, [0, 10])

    def test_concurrency_level_plot_points(self) -> None:
        pts = _concurrency_level_plot_points(_FakeTrace(), 2)
        self.assertTrue(pts)
        self.assertEqual(sum(p[1] for p in pts), dict(
            (n, d) for n, d, _ in _concurrent_core_active_rows(_FakeTrace())
        ).get(2, 0))

    def test_concurrency_stretch_goes_on_over_a_switch(self) -> None:
        """A task directly after another does not change the number of active cores."""
        tr = _FakeTrace()
        tr.core_segs = {
            "Core_0": [_seg("A[1]", 100, 200, "Core_0"), _seg("B[2]", 200, 300, "Core_0"),
                       _seg("A[1]", 400, 500, "Core_0")],
            "Core_1": [_seg("B[2]", 500, 600, "Core_1")],
        }
        self.assertEqual(_concurrency_level_plot_points(tr, 1),
                         [(100, 200, None), (400, 200, None)])
        self.assertEqual(_concurrency_level_plot_points(tr, 0),
                         [(0, 100, None), (300, 100, None), (600, 400, None)])


if __name__ == "__main__":
    unittest.main()
