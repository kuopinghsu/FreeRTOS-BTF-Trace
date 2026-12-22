"""Python's garbage collector must not run in the trace-loading thread.

PySide lets other threads run while it is halfway through replacing an object
that a widget holds, such as the tab style in the start-up theme pass. A
collection on the loading thread at that moment read the freed reference and
crashed the app (and, now and then, this test suite).
"""
from __future__ import annotations

import gc
import os
import sys
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg import stats  # noqa: E402
from btf_viewer_pkg.stats import _ParseThread  # noqa: E402


class ParseThreadGcTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self) -> None:
        self.assertTrue(gc.isenabled())
        self.assertEqual(_ParseThread._gc_holders, 0)
        self.addCleanup(gc.enable)

    def _parser(self, parse):
        patcher = patch.object(stats, "_parse_btf", parse)
        patcher.start()
        self.addCleanup(patcher.stop)
        thread = _ParseThread("trace.btf")
        self.addCleanup(thread.wait)
        return thread

    def _pump(self, until, seconds: float = 10.0) -> None:
        end = time.monotonic() + seconds
        while not until() and time.monotonic() < end:
            self.app.processEvents()
        self.assertTrue(until())

    def test_no_collection_in_the_loading_thread(self) -> None:
        collected_in = []

        def note(phase, _info):
            if phase == "start":
                collected_in.append(threading.get_ident())

        def parse(*_a, **_k):
            idents.append(threading.get_ident())
            return [[] for _ in range(200_000)]   # plenty to set the collector off

        idents: list = []
        gc.callbacks.append(note)
        self.addCleanup(gc.callbacks.remove, note)
        thread = self._parser(parse)
        thread.start()
        self._pump(gc.isenabled)
        self.assertEqual(len(idents), 1)
        self.assertNotIn(idents[0], collected_in)

    def test_off_while_loading_and_on_again_afterwards(self) -> None:
        go = threading.Event()
        self.addCleanup(go.set)
        thread = self._parser(lambda *_a, **_k: go.wait(10))
        thread.start()
        self.assertFalse(gc.isenabled())
        thread.release_gc()
        self.assertFalse(gc.isenabled(), "not while it is still loading")
        go.set()
        self._pump(gc.isenabled)
        self.assertEqual(_ParseThread._gc_holders, 0)

    def test_on_again_without_an_event_loop(self) -> None:
        """Closing the window waits for the thread and never returns to Qt."""
        thread = self._parser(lambda *_a, **_k: None)
        thread.start()
        self.assertTrue(thread.wait(10_000))
        thread.release_gc()
        self.assertTrue(gc.isenabled())
        self.app.processEvents()   # the finished signal comes later: no second release
        self.assertEqual(_ParseThread._gc_holders, 0)

    def test_the_last_of_two_parsers_turns_it_on(self) -> None:
        """A cancelled load can still be running when the next one starts."""
        first_go, second_go = threading.Event(), threading.Event()
        self.addCleanup(first_go.set)
        self.addCleanup(second_go.set)
        gates = {"first": first_go, "second": second_go}
        first = self._parser(lambda path, **_k: gates[path].wait(10))
        first._path = "first"
        second = _ParseThread("second")
        self.addCleanup(second.wait)
        first.start()
        second.start()
        first_go.set()
        self._pump(first.isFinished)
        self._pump(lambda: _ParseThread._gc_holders == 1)
        self.assertFalse(gc.isenabled())
        second_go.set()
        self._pump(gc.isenabled)

    def test_left_off_if_it_was_off(self) -> None:
        gc.disable()
        thread = self._parser(lambda *_a, **_k: None)
        thread.start()
        self.assertTrue(thread.wait(10_000))
        thread.release_gc()
        self.assertFalse(gc.isenabled())


if __name__ == "__main__":
    unittest.main()
