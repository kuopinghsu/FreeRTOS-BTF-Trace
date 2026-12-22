"""Core Migrations ▸ Ping counts A→B→A bounces, as the Corridor Inspector does.

It used to count only loops through three cores (A→B→C→A), so a task thrown
back and forth between two cores showed Ping 0. The web and Rust apps have the
same cases.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.parser import (  # noqa: E402
    MigrationEvent,
    _attach_corridor_path_metrics,
    _count_ping_pong,
    _migration_rows,
    _parse_btf,
)

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"

CASES = [
    ("there and back", [(300, 0, 1), (600, 1, 0)], 1),
    ("back and forth", [(300, 0, 1), (600, 1, 0), (900, 0, 1)], 2),
    ("a loop through three cores", [(300, 0, 1), (600, 1, 2), (900, 2, 0)], 0),
    ("a bounce inside a longer way", [(100, 0, 1), (200, 1, 2), (300, 2, 1), (400, 1, 0)], 1),
    ("just inside the window", [(0, 0, 1), (1000, 1, 0)], 1),
    ("just outside the window", [(0, 0, 1), (1001, 1, 0)], 0),
    ("one way only", [(300, 0, 1)], 0),
    ("no migration", [], 0),
]


class PingCountTests(unittest.TestCase):
    def test_cases(self) -> None:
        for name, hops, want in CASES:
            with self.subTest(name):
                migs = [MigrationEvent(ns=ns, merge_key="T", from_core=f"Core_{a}", to_core=f"Core_{b}")
                        for ns, a, b in hops]
                self.assertEqual(_count_ping_pong(migs), want)

    @unittest.skipUnless(TRACE.exists(), "sample trace not available")
    def test_adds_up_to_the_corridor_inspector(self) -> None:
        trace = _parse_btf(str(TRACE))
        paths: dict = {}
        for m in trace.migrations:
            paths.setdefault((m.from_core, m.to_core), {"count": 0})["count"] += 1
        _attach_corridor_path_metrics(paths, trace.migrations, trace.time_scale)
        column = sum(row[7] for row in _migration_rows(trace))
        self.assertGreater(column, 0)
        self.assertEqual(column, sum(p["ping_pong"] for p in paths.values()))


if __name__ == "__main__":
    unittest.main()
