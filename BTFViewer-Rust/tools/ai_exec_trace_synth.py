#!/usr/bin/env python3
"""Write small synthetic BTF traces for tools/ai_exec_trace_parity.sh that hit
query_raw_metric / search_timeline_hits edge cases the sample traces miss.

    python3 tools/ai_exec_trace_synth.py OUTDIR

- synth-exec.btf: hex / paren / bracket task ids, CS[28] vs CS[128], a task
  name with a space; > 40 interrupt_latency (core, IRQ) groups plus
  malformed rows (bad core, bad event, bad note, hz:0, zero ticks); tag
  channels with hex / negative / fractional notes; task lifecycle notes,
  priority inheritance, intervals with tids, sync objects with decimal
  pointers.
- synth-big.btf: ns timestamps above 2**53 (float rounding in range tests).
"""
import os
import sys


def write(path, ts, segs, extra=(), base=0):
    ev = []
    for core, task, s, e in segs:
        ev.append((base + s, 1, f"{base + s},Core_{core},0,T,{task},0,resume,"))
        ev.append((base + e, 0, f"{base + e},Core_{core},0,T,{task},0,preempt,"))
    for t, core, target, note in extra:
        ev.append((base + t, 2, f"{base + t},Core_{core},0,STI,{target},0,trigger,{note}"))
    ev.sort(key=lambda x: (x[0], x[1]))
    with open(path, "w", encoding="utf-8") as f:
        f.write(f"#version 2.2.0\n#creator ai_exec_trace_synth\n#timeScale {ts}\n")
        for _, _, line in ev:
            f.write(line + "\n")


def exec_trace():
    segs = []
    t = 1000
    for i in range(60):  # periodic Worker[0x8] alternating cores
        segs.append((i % 3, "Worker[0x8]", t, t + 150 + (i % 7) * 10))
        t += 1000 + (i % 5) * 3
    for i in range(30):
        segs.append((3, "Foo(0x1F)", 1500 + i * 2000, 1700 + i * 2000))
        segs.append((1, "[1/0x0A]Bar", 1800 + i * 2000, 2100 + i * 2000))
    segs += [(1, "CS[128]", 40000, 41000), (0, "CS[128]", 41500, 42000), (3, "CS[128]", 70000, 70100)]
    segs += [(0, "CS[28]", 43000, 44000), (3, "CS[28]", 44100, 44200)]
    segs += [(2, "Low[92]", 5000, 9000), (2, "Low[92]", 9500, 12000), (2, "Med[93]", 12100, 12500),
             (0, "My Task[7]", 13000, 14000), (1, "My Task[7]", 15000, 15500)]
    segs += [(0, "IDLE0[2]", 900, 1000), (1, "IDLE1[3]", 900, 1800)]
    extra = []
    # interrupt latency: 3 cores x 15 IRQs = 45 groups, several samples each
    for core in range(3):
        for irq in range(15):
            for k in range(3):
                extra.append((2000 + core * 7 + irq * 100 + k * 3000, core, "interrupt_latency",
                              f"irq:{irq} ticks:{(irq + 1) * (k + 2) * 7} hz:{20000000 - core}"))
    extra += [(3000, 0, "interrupt_latency", "irq:3 ticks:0 hz:1000"),
              (3100, 9, "interrupt_latency", "irq:1 ticks:5"),
              (3200, 1, "interrupt_latency", "irq:1 ticks:5 hz:0"),
              (3300, 2, "interrupt_latency", "garbage"),
              (52000, 1, "interrupt_latency", "irq:x ticks:1 hz:2")]
    extra += [(4000 + i * 700, i % 2, "tag0_event", v) for i, v in enumerate(
        ["12192", "0x10", "-5", "1.5", "4294967295", "7", "7", "0", "123456789"])]
    extra += [(4100 + i * 900, 1, "tag3_event", str(i * 3)) for i in range(5)]
    extra += [(20000, 0, "task", "suspend Foo(0x1F)"), (22000, 0, "task", "resume Foo(0x1F)"),
              (25000, 1, "task", "delete CS[28]"), (26000, 1, "task", "create"),
              (5100, 2, "task", "priority_inherit Low[92] pri:4"),
              (11900, 2, "task", "priority_disinherit Low[92] pri:2"),
              (5200, 2, "task", "set_priority Med[93] pri:3")]
    extra += [(1001, 0, "mutex", "create 2147487744"), (5050, 2, "mutex", "take 2147487744"),
              (11950, 2, "mutex", "give 2147487744"), (6000, 1, "sem", "create 0x8001C930"),
              (6100, 1, "sem", "give"), (6200, 1, "queue", "send 0x80016618")]
    extra += [(1100, 0, "interval_start", "0 tid:8"), (1900, 0, "interval_stop", "0 tid:8"),
              (30000, 1, "interval_start", "7"), (36000, 1, "interval_stop", "7"),
              (37000, 1, "interval_start", "orphan tid:0x1F")]
    return segs, extra


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "."
    os.makedirs(out, exist_ok=True)
    segs, extra = exec_trace()
    write(os.path.join(out, "synth-exec.btf"), "us", segs, extra)
    big = [(0, "A[1]", 10, 20), (1, "A[1]", 30, 41), (0, "B[2]", 21, 29), (1, "B[2]", 45, 47),
           (0, "A[1]", 50, 53)]
    write(os.path.join(out, "synth-big.btf"), "ns", big,
          [(31, 0, "mutex", "take 0x10"), (46, 1, "mutex", "give 0x10")], base=2 ** 53 + 1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
