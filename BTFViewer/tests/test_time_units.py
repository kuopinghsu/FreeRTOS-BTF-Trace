"""The unit of a trace: reading it, and comparing traces of two units."""
from __future__ import annotations

import os
import tempfile
import unittest

import tests  # noqa: F401  the settings file of the tests

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install

install()

from btf_viewer_pkg.parser import (  # noqa: E402
    _build_compare_html, _build_trace_compare_rows, _parse_btf, cross_trace_trends)
from btf_viewer_pkg.perfetto_export import build_perfetto_chrome_events  # noqa: E402
from btf_viewer_pkg.timeline_util import _common_time_scale, _format_time  # noqa: E402
from btf_viewer_pkg.trace_health import build_trace_health_result  # noqa: E402

# One second in ms: A runs, is preempted by B, and moves to the other core.
EVENTS = [
    (0, "Core_0", "A[1]", "resume"), (10, "Core_0", "A[1]", "preempt"),
    (10, "Core_0", "B[2]", "resume"), (20, "Core_0", "B[2]", "preempt"),
    (20, "Core_0", "A[1]", "resume"), (30, "Core_0", "A[1]", "preempt"),
    (50, "Core_1", "A[1]", "resume"), (60, "Core_1", "A[1]", "preempt"),
    (60, "Core_1", "IDLE1[3]", "resume"), (1000, "Core_1", "IDLE1[3]", "preempt"),
]


def _trace(unit: str, per_ms: int = 1):
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "t.btf")
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(f"#version 2.2.0\n#timeScale {unit}\n")
            for at, core, task, event in EVENTS:
                fh.write(f"{at * per_ms},{core},0,T,{task},0,{event},\n")
        return _parse_btf(path)


def _tables(a, b) -> dict:
    return _build_trace_compare_rows(a, b, None, None, None, None)


class ReadUnitsTest(unittest.TestCase):
    def test_other_spellings(self) -> None:
        for text in ("us", "US", "\u00b5s", "\u03bcs", " Us "):
            with self.subTest(text=text):
                self.assertEqual(_trace(text, 1000).time_scale, "us")

    def test_ps(self) -> None:
        trace = _trace("ps")
        self.assertEqual(trace.time_scale, "ps")
        self.assertEqual(_format_time(1500, trace.time_scale), "1.500 ns")

    def test_an_unknown_unit_is_reported(self) -> None:
        trace = _trace("ticks")
        self.assertEqual(trace.time_scale, "ticks")
        self.assertIn("ticks", str(build_trace_health_result(trace)))


class CompareUnitsTest(unittest.TestCase):
    def test_rates_are_per_second(self) -> None:
        for unit, per_ms in (("ms", 1), ("us", 1000), ("ns", 1_000_000)):
            with self.subTest(unit=unit):
                trace = _trace(unit, per_ms)
                rows = {r[0]: r for r in _tables(trace, trace)["summary"]}
                self.assertEqual(rows["Span"][1], "1 s")
                self.assertEqual(rows["Context switches /s"][1],
                                 f"{int(rows['Context switches'][1])}.00/s")
                self.assertEqual(rows["Migrations /s"][1], "1.00/s")
                # B for 10 ms, and 20 ms until A runs on the other core.
                self.assertEqual(rows["Blocking time /s"][1], "30 ms/s")

    def test_two_units_as_one(self) -> None:
        us, ms = _trace("us", 1000), _trace("ms")
        want = _tables(us, us)
        for a, b in ((us, ms), (ms, us)):
            got = _tables(a, b)
            for name in ("summary", "execution", "blocking", "inter_arrival",
                         "preemption", "response", "mutex_block", "trends", "evidence"):
                with self.subTest(a=a.time_scale, table=name):
                    self.assertEqual(got[name], want[name])
            self.assertEqual(got["shape"]["span_a_ns"], got["shape"]["span_b_ns"])

    def test_report_names_the_unit(self) -> None:
        for unit, per_ms in (("us", 1000), ("ns", 1_000_000)):
            with self.subTest(unit=unit):
                trace = _trace(unit, per_ms)
                report = _build_compare_html("A", "B", False, _tables(trace, trace))
                self.assertIn(f"Timing values are {unit}.", report)
        mixed = _build_compare_html(
            "A", "B", False, _tables(_trace("us", 1000), _trace("ms")))
        self.assertIn("Timing values are us.", mixed)

    def test_trends_of_open_tabs(self) -> None:
        rows = cross_trace_trends([
            {"name": "a", "snap": {"span_ns": 5, "time_scale": "ms"}},
            {"name": "b", "snap": {"span_ns": 700, "time_scale": "us"}},
            {"name": "c", "snap": {"span_ns": None}},
        ])
        self.assertEqual([r["span_ns"] for r in rows], [5_000_000, 700_000, None])

    def test_common_unit(self) -> None:
        self.assertEqual(_common_time_scale("us", "us"), ("us", 1, 1))
        self.assertEqual(_common_time_scale("ms", "us"), ("us", 1000, 1))
        self.assertEqual(_common_time_scale("ps", "ns"), ("ps", 1, 1000))


class PerfettoGapTest(unittest.TestCase):
    def test_gap_is_in_ns(self) -> None:
        events = build_perfetto_chrome_events(_trace("us", 1000))
        gaps = [e["args"]["gap_ns"] for e in events if e.get("name") == "migrate"]
        self.assertEqual(gaps, [20_000_000])


if __name__ == "__main__":
    unittest.main()
