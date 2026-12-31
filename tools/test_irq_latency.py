"""Host tests including synthetic 16-byte ring records and the real converter."""
import os
import shlex
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from irq_latency import analyze


ROOT = Path(__file__).resolve().parent.parent
CONVERTER = Path(os.environ.get("GENTRACE") or ROOT / "build/tools/gentrace")


def event(timestamp, core, irq, ticks):
    return struct.pack("<IIII", timestamp, irq, ticks, (core << 24) | 19)


def binary_trace(cores, records, *, hz=20_000_000, capacity=None, next_index=None):
    capacity = capacity or 4096
    next_index = len(records) if next_index is None else next_index
    # 44 byte v1.4 header, default 1024 x 12-byte task table, 16-byte records.
    return (struct.pack("<4s10I", b"BTF2", 1, 0x10004, hz, cores, 1024, 12,
                        capacity, 0, len(records), next_index)
            + bytes(1024 * 12) + b"".join(records) + bytes(16 * (capacity - len(records))))


class InterruptLatencyTests(unittest.TestCase):
    def convert(self, blob, *options):
        with tempfile.TemporaryDirectory() as temp:
            raw = Path(temp) / "trace.bin"
            output = Path(temp) / "trace.btf"
            raw.write_bytes(blob)
            subprocess.run([str(CONVERTER), *options, str(raw), str(output)],
                           check=True, capture_output=True, text=True)
            return analyze(output.read_text().splitlines())

    def test_single_core_zero_and_submicrosecond(self):
        rows, warnings, rejected = self.convert(binary_trace(1, [
            event(100, 0, 7, 0), event(101, 0, 7, 3), event(102, 0, 7, 9)]))
        self.assertEqual((warnings, rejected), ([], 0))
        self.assertEqual(rows[0]["count"], 3)
        self.assertEqual(rows[0]["min"], 0)
        self.assertEqual(rows[0]["avg"], 200)
        self.assertEqual(rows[0]["p99"], 450)

    def test_smp_and_clock_wrap(self):
        records = [event(0xfffffff0, 0, 7, 12), event(0xfffffffe, 1, 7, 8),
                   event(5, 127, 7, 10), event(12, 1, 3, 20)]
        rows, _, rejected = self.convert(binary_trace(128, records), "-t", "0")
        self.assertEqual(rejected, 0)
        self.assertEqual([(r["core"], r["irq"], r["max"]) for r in rows],
                         [(0, 7, 600), (1, 3, 1000), (1, 7, 400), (127, 7, 500)])

    def test_ring_overflow_retains_self_contained_samples(self):
        rows, warnings, rejected = self.convert(binary_trace(
            2, [event(4100, 1, 7, 20)] + [event(i, 0, 7, 10) for i in range(1, 4096)],
            capacity=4096, next_index=1))
        self.assertEqual(rejected, 0)
        self.assertIn("#ringOverflow true", warnings)
        self.assertEqual([r["max"] for r in rows], [500, 1000])

    def test_recorder_live_and_binary_single_and_smp(self):
        stubs = ROOT / "tools/tests/irq_latency"
        for cores in (1, 2, 8):
            with self.subTest(cores=cores), tempfile.TemporaryDirectory() as temp:
                executable = Path(temp) / ("recorder.exe" if os.name == "nt" else "recorder")
                subprocess.run([
                    *shlex.split(os.environ.get("CC", "cc")), "-std=c11",
                    "-D__riscv", "-DPRINT_BTF_DUMP", f"-DconfigNUMBER_OF_CORES={cores}",
                    "-I" + str(stubs), "-I" + str(ROOT / "FreeRTOS-Trace"),
                    str(stubs / "recorder.c"), str(ROOT / "FreeRTOS-Trace/btf_trace.c"),
                    "-o", str(executable),
                ], check=True, capture_output=True, text=True)
                run = subprocess.run([str(executable)], cwd=temp, check=True,
                                     capture_output=True, text=True)
                binary = self.convert((Path(temp) / "trace.bin").read_bytes())
                live = analyze(run.stdout.splitlines())
                self.assertEqual(binary, live)
                self.assertEqual(sum(row["count"] for row in live[0]), 3)
                self.assertEqual(live[0][-1]["core"], cores - 1)
                self.assertEqual(live[0][0]["max"], 500 if cores == 1 else 150)
                self.assertIn("interrupt latency sample(s) dropped", run.stdout)

    def test_ring_wrap_warning_on_latency_event(self):
        stubs = ROOT / "tools/tests/irq_latency"
        with tempfile.TemporaryDirectory() as temp:
            executable = Path(temp) / ("wrap_warn.exe" if os.name == "nt" else "wrap_warn")
            subprocess.run([
                *shlex.split(os.environ.get("CC", "cc")), "-std=c11",
                "-D__riscv", "-DPRINT_BTF_DUMP", "-DconfigNUMBER_OF_CORES=1",
                "-DconfigMAX_TRACE_EVENTS=4",
                "-I" + str(stubs), "-I" + str(ROOT / "FreeRTOS-Trace"),
                str(stubs / "wrap_warn.c"), str(ROOT / "FreeRTOS-Trace/btf_trace.c"),
                "-o", str(executable),
            ], check=True, capture_output=True, text=True)
            run = subprocess.run([str(executable)], cwd=temp, check=True,
                                 capture_output=True, text=True)
            self.assertIn("trace data wrap", run.stdout)

    def test_task_name_that_is_not_utf8(self):
        with tempfile.TemporaryDirectory() as temp:
            trace = Path(temp) / "trace.btf"
            trace.write_bytes(
                b"100,Core_0,0,T,K\xfchl[1],0,resume,\n"
                b"200,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20000000\n")
            run = subprocess.run([sys.executable, str(ROOT / "tools/irq_latency.py"), str(trace)],
                                 capture_output=True, text=True)
        self.assertEqual((run.returncode, run.stderr), (0, ""))
        self.assertIn("600.00", run.stdout)

    def test_legacy_and_malformed(self):
        rows, _, rejected = analyze([
            "100,Core_0,0,STI,TICK,0,trigger,7",
            "200,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:0",
            "300,Core_128,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20",
            "400,Core_0,0,STI,interrupt_latency,0,trigger,bad",
        ])
        self.assertEqual(rows, [])
        self.assertEqual(rejected, 3)


if __name__ == "__main__":
    unittest.main()
