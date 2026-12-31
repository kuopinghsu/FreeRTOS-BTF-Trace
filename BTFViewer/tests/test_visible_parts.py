"""What the timeline finds for a view: the slice summaries and the STI lookup."""
from __future__ import annotations

import os
import tempfile
import unittest
from bisect import bisect_left, bisect_right
from pathlib import Path

import tests  # noqa: F401  the settings file of the tests

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install

install()

from btf_viewer_pkg.parser import _parse_btf, _task_merge_key  # noqa: E402


def _trace(lines: list):
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "t.btf")
        Path(path).write_text("#timeScale us\n" + "\n".join(lines) + "\n", encoding="utf-8")
        return _parse_btf(path)


class SliceSummaryTest(unittest.TestCase):
    def test_a_long_slice_after_a_short_one_stays(self) -> None:
        lines = []

        def run(start: int, end: int) -> None:
            lines.append(f"{start},Core_0,0,T,W[1],0,resume,")
            lines.append(f"{end},Core_0,0,T,W[1],0,preempt,")

        for i in range(6000):
            run(i * 100, i * 100 + 50)
        # Interrupted right after its start, then a quarter of the trace long.
        run(600_000, 600_001)
        run(600_002, 800_000)
        trace = _trace(lines)
        long_run = (600_002, 800_000)
        mk = _task_merge_key("W[1]")
        for name, segs, starts in (
                ("task", trace.seg_lod_by_merge_key[mk],
                 trace.seg_lod_starts_by_merge_key[mk]),
                ("task, small", trace.seg_lod_ultra_by_merge_key[mk],
                 trace.seg_lod_ultra_starts_by_merge_key[mk]),
                ("core", trace.core_seg_lod["Core_0"], trace.core_seg_lod_starts["Core_0"]),
                ("core, small", trace.core_seg_lod_ultra["Core_0"],
                 trace.core_seg_lod_ultra_starts["Core_0"])):
            with self.subTest(summary=name):
                self.assertLess(len(segs), 6000)
                self.assertTrue(any((s.start, s.end) == long_run for s in segs))
                self.assertEqual([s.start for s in segs], starts)
                self.assertEqual(starts, sorted(starts))


class StiOrderTest(unittest.TestCase):
    def test_logs_joined_core_by_core(self) -> None:
        lines = ["0,Core_0,0,T,W[1],0,resume,", "1000,Core_0,0,T,W[1],0,preempt,"]
        for core in (0, 1):
            lines += [f"{at + core},Core_{core},0,STI,mark,0,trigger,n{core}"
                      for at in range(0, 1000, 10)]
        # One tick: as in the file.
        lines += ["500,Core_0,0,STI,mark,0,trigger,last"]
        trace = _trace(lines)
        events = trace.sti_events_by_target["mark"]
        starts = trace.sti_starts_by_target["mark"]
        self.assertEqual(len(events), 201)
        self.assertEqual(starts, sorted(starts))
        self.assertEqual(starts, [e.time for e in events])
        seen = events[bisect_left(starts, 100):bisect_right(starts, 150)]
        self.assertEqual(len(seen), 11)
        self.assertEqual([e.note for e in events if e.time == 500], ["n0", "last"])


if __name__ == "__main__":
    unittest.main()
