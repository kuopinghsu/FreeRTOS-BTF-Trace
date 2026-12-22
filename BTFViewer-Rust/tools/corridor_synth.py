#!/usr/bin/env python3
"""Write small synthetic BTF traces that hit Corridor Inspector edge cases
the sample traces miss (tools/corridor_parity.sh runs them by default).

    python3 tools/corridor_synth.py OUTDIR

- synth-corr-{ns,us,ms,s}.btf: one schedule in every time scale: a task
  ping-ponging Core_0 <-> Core_1 within the ping-pong window (Ping-pong /
  Short dwell concerns), a mutex held across cores (lock-bounce migration),
  an idle core (Imbalanced load balance), hex / bracket / paren task ids and
  `CS[28]` vs `CS[128]` for the exact-id task query.
- synth-one-mig.btf: a single migration.
- synth-zero.btf: zero-span trace (one empty slice).
- synth-same-time.btf: migrations of two tasks at the same timestamp.
"""
import os
import sys


def write(path, ts, segs, extra=()):
    ev = []
    for core, task, s, e in segs:
        ev.append((s, 1, f"{s},Core_{core},0,T,{task},0,resume,"))
        ev.append((e, 0, f"{e},Core_{core},0,T,{task},0,preempt,"))
    for t, line in extra:
        ev.append((t, 2, line))
    ev.sort(key=lambda x: (x[0], x[1]))
    with open(path, "w", encoding="utf-8") as f:
        f.write(f"#version 2.2.0\n#creator corridor_synth\n#timeScale {ts}\n")
        for _, _, line in ev:
            f.write(line + "\n")


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "."
    os.makedirs(out, exist_ok=True)
    segs = []
    t = 1000
    for i in range(40):  # PP[1]: Core_0 <-> Core_1, 200-unit slices, 100-unit gaps
        segs.append((i % 2, "PP[1]", t, t + 200))
        t += 300
    segs += [(2, "Worker[0x8]", 1000, 9000), (0, "Worker[0x8]", 20000, 30000),
             (2, "Worker[0x8]", 31000, 60000)]
    segs += [(1, "[1/0x0A]Bar", 15000, 16000), (2, "[1/0x0A]Bar", 61000, 62000),
             (1, "[1/0x0A]Bar", 63000, 63500)]
    segs += [(0, "Foo(0x1F)", 32000, 33000), (1, "Foo(0x1F)", 33500, 34000),
             (0, "Foo(0x1F)", 34100, 34200), (1, "Foo(0x1F)", 34300, 34400)]
    segs += [(1, "CS[128]", 40000, 41000), (0, "CS[128]", 41500, 42000), (3, "CS[128]", 70000, 70100)]
    segs += [(0, "CS[28]", 43000, 44000), (3, "CS[28]", 44100, 44200)]
    segs += [(0, "Mx[5]", 50000, 50500), (1, "Mx[5]", 50600, 51000), (0, "Mx[5]", 51100, 51200)]
    extra = [(1001, "1001,Core_0,0,STI,mutex,0,trigger,create 0x80001000"),
             (50100, "50100,Core_0,0,STI,mutex,0,trigger,take 0x80001000"),
             (50800, "50800,Core_1,0,STI,mutex,0,trigger,give 0x80001000")]
    for ts in ("ns", "us", "ms", "s"):
        write(os.path.join(out, f"synth-corr-{ts}.btf"), ts, segs, extra)
    write(os.path.join(out, "synth-one-mig.btf"), "us", [(0, "A[1]", 10, 20), (1, "A[1]", 30, 40)])
    write(os.path.join(out, "synth-zero.btf"), "us", [(0, "A[1]", 10, 10)])
    write(os.path.join(out, "synth-same-time.btf"), "us",
          [(0, "A[1]", 10, 20), (1, "A[1]", 20, 30), (0, "B[2]", 20, 25),
           (1, "B[2]", 25, 30), (2, "A[1]", 30, 40), (2, "B[2]", 40, 50)])
    return 0


if __name__ == "__main__":
    sys.exit(main())
