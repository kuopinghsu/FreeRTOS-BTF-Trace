"""Host tests of the trace.bin converter, with dumps of the real recorder and made-up ones."""
import os
import shlex
import shutil
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
CC = shlex.split(os.environ.get("CC", "cc"))
SWITCHED_IN, SWITCHED_OUT, SUSPEND, RESUME, RESUME_FROM_ISR, TICK = 1, 2, 5, 6, 7, 12


def dump(events, *, names=(), tasks=1024, name_len=12, capacity=4096, count=None, next_index=None):
    """A trace.bin; events are (cycles, param1, type) in the order of the ring."""
    slots = dict(names)
    count = len(events) if count is None else count
    next_index = len(events) % capacity if next_index is None else next_index
    return (struct.pack("<4s10I", b"BTF2", 1, 0x10004, 1_000_000, 1, tasks, name_len,
                        capacity, len(slots), count, next_index)
            + b"".join(slots.get(i, b"").ljust(name_len, b"\0") for i in range(tasks))
            + b"".join(struct.pack("<IIII", cycles, param1, 0, kind) for cycles, param1, kind in events)
            + bytes(16 * (capacity - len(events))))


@unittest.skipUnless(shutil.which(CC[0]), "no C compiler")
class GentraceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.temp = Path(folder.name)
        cls.converter = cls.build("gentrace", ROOT / "tools/gentrace.c")

    @classmethod
    def build(cls, name, *arguments):
        executable = cls.temp / (name + (".exe" if os.name == "nt" else ""))
        subprocess.run([*CC, "-I" + str(ROOT / "FreeRTOS-Trace"), *map(str, arguments), "-o", str(executable)],
                       check=True, capture_output=True, text=True)
        return executable

    def record(self, *defines):
        """trace.bin and the output of the recorder, built with these settings."""
        stubs = ROOT / "tools/tests/irq_latency"
        recorder = self.build("recorder", "-std=c11", "-D__riscv", "-DPRINT_BTF_DUMP",
                              "-DconfigNUMBER_OF_CORES=1", *defines, "-I" + str(stubs),
                              ROOT / "tools/tests/gentrace/recorder.c", ROOT / "FreeRTOS-Trace/btf_trace.c")
        run = subprocess.run([str(recorder)], cwd=self.temp, check=True, capture_output=True)
        return (self.temp / "trace.bin").read_bytes(), run.stdout.decode("ascii").splitlines()

    def convert(self, blob, *options, code=0):
        source, target = self.temp / "in.bin", self.temp / "out"
        source.write_bytes(blob)
        run = subprocess.run([str(self.converter), *options, str(source), str(target)],
                             capture_output=True, text=True)
        self.assertEqual(run.returncode, code, run.stdout + run.stderr)
        return target.read_text(encoding="ascii").splitlines()

    @staticmethod
    def rows(lines):
        return [line for line in lines if line[:1].isdigit() and "," in line]

    def test_table_sizes_of_the_firmware(self):
        for tasks, name_len, events in ((1024, 8, 4096), (64, 8, 4096), (1024, 16, 4096),
                                        (64, 8, 1024), (2000, 24, 9000)):
            with self.subTest(tasks=tasks, name_len=name_len, events=events):
                blob, live = self.record(f"-DconfigMAX_TRACE_TASKS={tasks}",
                                         f"-DconfigMAX_TRACE_TASK_NAME_LEN={name_len}",
                                         f"-DconfigMAX_TRACE_EVENTS={events}")
                lines = self.convert(blob)
                self.assertEqual(len(self.rows(lines)), 1 + 18)
                self.assertEqual(self.rows(lines), self.rows(live))
                self.assertNotIn("#truncated true", lines)
                self.assertTrue(any(f",Last[{tasks - 1}],0,resume," in line for line in lines))

    def test_task_ids_beyond_the_name_table(self):
        blob, live = self.record("-DconfigMAX_TRACE_TASKS=64")
        for lines in (self.convert(blob), live):
            self.assertIn("#taskTableOverflow true", lines)
            targets = {line.split(",")[4] for line in self.rows(lines)}
            self.assertEqual(targets, {"Core_0", "Ctrl[1]", "rx_tx_[2]", "Last[63]",
                                       "[64]", "[67]", "[9000000]"})

    def test_name_with_a_comma_keeps_the_columns(self):
        blob, live = self.record()
        for lines in (self.convert(blob), live):
            self.assertEqual({line.count(",") for line in self.rows(lines)}, {7})

    def test_file_that_was_cut(self):
        events = [(i + 1, 1, SWITCHED_IN + i % 2) for i in range(6000)]
        blob = dump(events, names={1: b"Ctrl"}, capacity=8000)
        self.assertNotIn("#truncated true", self.convert(blob))
        table = 44 + 1024 * 12
        for size, left in ((table + 16 * 5000 + 7, 5000), (table, 0), (100, 0)):
            with self.subTest(size=size):
                lines = self.convert(blob[:size])
                self.assertIn("#truncated true", lines)
                self.assertEqual(len(self.rows(lines)), 1 + left)
                self.assertEqual(sum(line.startswith("#") and line[1:].isdigit()
                                     for line in self.convert(blob[:size], "-v")), left)

    def test_full_ring_that_was_cut(self):
        # The oldest event is number 6: 7..10 are the first, then 11..16.
        events = [(i, 1, SWITCHED_IN) for i in (11, 12, 13, 14, 15, 16, 7, 8, 9, 10)]
        blob = dump(events, names={1: b"Ctrl"}, capacity=10, next_index=6)

        def times(data):
            return [int(line.split(",")[0]) for line in self.rows(self.convert(data))]

        self.assertEqual(times(blob), [7, *range(7, 17)])
        self.assertEqual(times(blob[:-32]), [7, 7, 8, *range(11, 17)])
        self.assertEqual(times(blob[:-96]), [11, *range(11, 15)])

    def test_impossible_header(self):
        for wrong in (dict(count=9), dict(next_index=8), dict(capacity=0, next_index=0, count=0),
                      dict(name_len=0)):
            with self.subTest(wrong=wrong):
                self.convert(dump([], **{"capacity": 8, "tasks": 4, **wrong}), code=1)

    def test_vcd(self):
        blob = dump([(10, 1, SWITCHED_IN), (20, 1, SUSPEND), (21, 1, SWITCHED_OUT),
                     (22, 2, SWITCHED_IN), (30, 1, RESUME), (31, 1, RESUME_FROM_ISR),
                     (40, 2, SWITCHED_OUT), (41, 1, SWITCHED_IN)], names={1: b"One", 2: b"Two"})
        lines = self.convert(blob, "-v")
        self.assertIn("$timescale 1us $end", lines)
        self.assertIn("$timescale 1ns $end", self.convert(blob, "-v", "-t", "0"))
        one, two = ("".join(line.split()[3] for line in lines if name in line)
                    for name in ("(0001)One", "(0002)Two"))
        self.assertEqual(lines[lines.index("$dumpvars") + 1:],
                         ["#10", "1" + one, "#20", "0" + one, "#21", "0" + one, "#22", "1" + two,
                          "#30", "#31", "#40", "0" + two, "#41", "1" + one])

    def test_vcd_time_does_not_go_back_after_a_tick(self):
        blob = dump([(10, 0, TICK), (10, 1, SWITCHED_OUT), (10, 2, SWITCHED_IN), (11, 2, SWITCHED_OUT),
                     (20, 0, TICK), (21, 0, TICK), (30, 0, TICK)], names={1: b"One", 2: b"Two"})
        lines = self.convert(blob, "-v")
        self.assertEqual(lines[lines.index("$dumpvars") + 1:],
                         ["#10", "1!", "#10", '0"', "#10", "1#", "#11", "0!", "#11", "0#",
                          "#20", "1!", "#21", "0!", "#21", "1!", "#22", "0!", "#30", "1!", "#31", "0!"])

    def test_vcd_identifiers_are_unique(self):
        count = 9100
        blob = dump([(10, 30, SWITCHED_IN), (20, 9000, SWITCHED_IN)], tasks=count,
                    names={i: b"T%d" % i for i in range(1, count)})
        lines = self.convert(blob, "-v")
        signals = [line.split()[3] for line in lines if line.startswith("$var")]
        self.assertEqual((len(signals), len(set(signals))), (count, count))
        self.assertEqual([signals[i] for i in (0, 30, 93, 94, 8929)], ["!", "?", "~", "!!", "~~"])
        self.assertEqual(lines[lines.index("$dumpvars") + 1:], ["#10", "1?", "#20", "1" + signals[9000]])


if __name__ == "__main__":
    unittest.main()
