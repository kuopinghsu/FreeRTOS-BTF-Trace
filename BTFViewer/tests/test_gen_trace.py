"""``scripts/gen_trace.py`` writes traces of a system that could exist."""
from __future__ import annotations

import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402

SCRIPT = ROOT / "scripts" / "gen_trace.py"


class GenTraceTests(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def run_script(self, *options: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(SCRIPT), *options], cwd=str(self.folder),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)

    def events(self, *options: str) -> list:
        run = self.run_script(*options, "-o", "out.btf")
        self.assertEqual(run.returncode, 0, run.stdout)
        text = (self.folder / "out.btf").read_text(encoding="utf-8")
        return [line.split(",") for line in text.splitlines() if not line.startswith("#")]

    @staticmethod
    def resumes(events: list) -> list:
        """(core, task) of every start of a worker task."""
        found = []
        for event in events:
            task = re.match(r"\[(\d+)/(\d+)\]", event[4])
            if event[3] == "T" and event[6] == "resume" and task:
                found.append(task.groups())
        return found

    def test_a_mutex_has_one_owner(self) -> None:
        held = set()
        takes = 0
        for event in self.events("-c", "4", "-t", "30", "-e", "8000"):
            if event[4] != "mutex":
                continue
            action, mutex = event[7].split()
            if action == "take":
                self.assertNotIn(mutex, held)
                held.add(mutex)
                takes += 1
            elif action == "give":
                held.remove(mutex)
        self.assertGreater(takes, 0)
        # Mutexes may still be held when the trace ends, also by several tasks,
        # which the viewer reports as a deadlock risk.
        issues = {i["kind"] for i in _parse_btf(str(self.folder / "out.btf")).sync_issues}
        self.assertLessEqual(issues, {"unmatched_take", "deadlock_risk"})

    def test_fewer_tasks_than_cores(self) -> None:
        running = {}
        for event in self.events("-c", "8", "-t", "3", "-e", "3000"):
            task = re.match(r"\[(\d+)/(\d+)\]", event[4])
            if event[3] != "T" or not task:
                continue
            core, number = task.groups()
            if event[6] == "resume":
                self.assertNotIn(number, running.values())
                running[core] = number
            elif running.get(core) == number:
                del running[core]

    def test_no_migration_keeps_every_task_on_its_core(self) -> None:
        for tasks in ("3", "50"):
            cores = {}
            events = self.events("-c", "4", "-t", tasks, "-e", "8000", "--no-migration")
            for core, number in self.resumes(events):
                cores.setdefault(number, set()).add(core)
            self.assertTrue(cores)
            self.assertEqual({n: c for n, c in cores.items() if len(c) > 1}, {})

    def test_without_options_writes_the_default_trace(self) -> None:
        run = self.run_script()
        self.assertEqual(run.returncode, 0, run.stdout)
        self.assertTrue((self.folder / "freertos_4c_100t_8k_events.btf").stat().st_size)

    def test_short_intervals(self) -> None:
        for options in (("--sti-interval-us", "999"), ("--sti-interval-us", "1"),
                        ("--tick-hz", "1000000", "-c", "2", "-t", "2", "--no-sti")):
            self.assertGreaterEqual(len(self.events("-e", "1000", *options)), 1000, options)

    def test_options_that_give_no_trace_are_refused(self) -> None:
        for options in (("--no-sti", "--idle-prob", "1"), ("--sti-interval-us", "0")):
            run = self.run_script(*options, "-o", "none.btf")
            self.assertNotEqual(run.returncode, 0)
            self.assertIn(b"error: --", run.stdout)
            self.assertFalse((self.folder / "none.btf").exists())


if __name__ == "__main__":
    unittest.main()
