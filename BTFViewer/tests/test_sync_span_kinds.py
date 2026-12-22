"""Sync span kinds, object lifecycle generations, and post-create give exclusions."""
from __future__ import annotations

import os
import tempfile
import unittest

from btf_viewer_pkg import _bootstrap

_bootstrap.install()

from btf_viewer_pkg.parser import (  # noqa: E402
    _parse_btf,
    _post_create_give_window,
    _sync_exclusion_note,
    _sync_kind_display,
    _sync_object_hold_detail_rows,
    _sync_object_stats_rows,
)


_TEXT = "\n".join([
    "#version 2.2.0",
    "#timeScale ns",
    "0,Core_0,0,T,[0/0001]A,0,resume,",
    "10,Core_0,0,STI,mutex,0,trigger,create 0x1",
    "12,Core_0,0,STI,mutex,0,trigger,give 0x1",
    "1500,Core_0,0,STI,mutex,0,trigger,take 0x1",
    "1600,Core_0,0,STI,mutex,0,trigger,give 0x1",
    "900,Core_0,0,STI,sem,0,trigger,create 0x2",
    "2000,Core_0,0,STI,sem,0,trigger,give 0x2",
    "2100,Core_0,0,STI,sem,0,trigger,take 0x2",
    "2200,Core_0,0,STI,queue,0,trigger,send 0x3",
    "2300,Core_0,0,STI,queue,0,trigger,recv 0x3",
    "2400,Core_0,0,STI,mutex,0,trigger,delete 0x1",
    "2500,Core_0,0,STI,mutex,0,trigger,create 0x1",
    "2510,Core_0,0,STI,mutex,0,trigger,give 0x1",
    "3600,Core_0,0,STI,mutex,0,trigger,take 0x1",
    "3700,Core_0,0,STI,mutex,0,trigger,give 0x1",
    "5000,Core_0,0,T,[0/0001]A,0,preempt,",
    "",
])


def _parse(text: str):
    fd, path = tempfile.mkstemp(suffix=".btf")
    with os.fdopen(fd, "w") as fh:
        fh.write(text)
    try:
        return _parse_btf(path)
    finally:
        os.unlink(path)


class SyncSpanKindTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.trace = _parse(_TEXT)
        cls.rows = {r[3]: r for r in _sync_object_stats_rows(cls.trace)}

    def test_span_kind_per_object_type(self) -> None:
        kinds = {h["span_kind"] for o in self.trace.sync_objects.values()
                 for h in o["holds"]}
        self.assertEqual(kinds, {"mutex_hold", "sem_give_take", "queue_send_recv"})
        self.assertEqual(_sync_kind_display(self.rows["sem 0x2"]), "sem · give→take")
        self.assertEqual(_sync_kind_display(self.rows["queue 0x3"]), "queue · send→recv")

    def test_recreated_handle_gets_own_generation(self) -> None:
        self.assertIn("mutex:0x1#1", self.trace.sync_objects)
        self.assertEqual(self.trace.sync_objects["mutex:0x1"]["generation"], 2)
        gen1 = self.rows["mutex 0x1 (gen 1)"]
        gen2 = self.rows["mutex 0x1 (gen 2)"]
        self.assertEqual(gen1[1], "mutex")
        self.assertEqual(_sync_kind_display(gen2), "mutex · hold")
        details = {(d["object"], d["span"]) for d in _sync_object_hold_detail_rows(self.trace)}
        self.assertIn(("mutex 0x1 (gen 1)", "hold"), details)
        self.assertIn(("mutex 0x1 (gen 2)", "hold"), details)

    def test_post_create_gives_counted_in_note(self) -> None:
        self.assertEqual(sum(r[21] for r in self.rows.values()), 2)
        self.assertIn("2 kernel give(s) right after create",
                      _sync_exclusion_note(list(self.rows.values())))


# A µs trace, per-kind kernel post-create give rule:
# - mutex 0x1 / 0x4: the first give before any take is the kernel's, even 30 µs late;
# - mutex 0x6: a take first means the later give is a normal hold;
# - sem 0x2: a give 500 µs after create is an application give→take span (the
#   old 1000-native-unit window, 1 ms here, hid it);
# - sem 0x5: a give within 1 µs of create is the kernel's.
_US_TEXT = "\n".join([
    "#version 2.2.0",
    "#timeScale us",
    "0,Core_0,0,T,[0/0001]A,0,resume,",
    "10,Core_0,0,STI,mutex,0,trigger,create 0x1",
    "11,Core_0,0,STI,mutex,0,trigger,give 0x1",
    "100,Core_0,0,STI,sem,0,trigger,create 0x2",
    "600,Core_0,0,STI,sem,0,trigger,give 0x2",
    "700,Core_0,0,STI,sem,0,trigger,take 0x2",
    "1000,Core_0,0,STI,mutex,0,trigger,create 0x4",
    "1030,Core_0,0,STI,mutex,0,trigger,give 0x4",
    "1100,Core_0,0,STI,mutex,0,trigger,take 0x4",
    "1200,Core_0,0,STI,mutex,0,trigger,give 0x4",
    "1300,Core_0,0,STI,sem,0,trigger,create 0x5",
    "1301,Core_0,0,STI,sem,0,trigger,give 0x5",
    "2000,Core_0,0,STI,mutex,0,trigger,create 0x6",
    "2010,Core_0,0,STI,mutex,0,trigger,take 0x6",
    "2020,Core_0,0,STI,mutex,0,trigger,give 0x6",
    "5000,Core_0,0,T,[0/0001]A,0,preempt,",
    "",
])


class PostCreateWindowTests(unittest.TestCase):
    def test_window_is_one_microsecond_in_every_unit(self) -> None:
        self.assertEqual(_post_create_give_window("ns"), 1000)
        self.assertEqual(_post_create_give_window("us"), 1)
        self.assertEqual(_post_create_give_window("ms"), 0.001)
        self.assertEqual(_post_create_give_window("s"), 1e-6)
        self.assertEqual(_post_create_give_window(None), 1000)
        self.assertEqual(_post_create_give_window("bogus"), 1000)

    def test_per_kind_post_create_rule(self) -> None:
        trace = _parse(_US_TEXT)
        objs = trace.sync_objects
        excluded = {k: o["post_create_gives"] for k, o in objs.items()}
        self.assertEqual(excluded, {"mutex:0x1": 1, "sem:0x2": 0, "mutex:0x4": 1,
                                    "sem:0x5": 1, "mutex:0x6": 0})

        def spans(key):
            return [(h["span_kind"], h["start_ns"], h["stop_ns"]) for h in objs[key]["holds"]]
        self.assertEqual(spans("sem:0x2"), [("sem_give_take", 600, 700)])
        self.assertEqual(spans("mutex:0x4"), [("mutex_hold", 1100, 1200)])
        self.assertEqual(spans("mutex:0x6"), [("mutex_hold", 2010, 2020)])
        self.assertEqual([i["kind"] for o in objs.values() for i in o["issues"]], [])
        rows = _sync_object_stats_rows(trace)
        self.assertIn("3 kernel give(s) right after create", _sync_exclusion_note(rows))


if __name__ == "__main__":
    unittest.main()
