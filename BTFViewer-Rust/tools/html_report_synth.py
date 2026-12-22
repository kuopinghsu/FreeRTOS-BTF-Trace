#!/usr/bin/env python3
"""Write small synthetic BTF traces with inputs the sample traces lack
(tools/html_report_parity.sh runs them, and tools/corridor_synth.py's, too).

    python3 tools/html_report_synth.py OUTDIR

- synth-markup.btf: task names with HTML special characters, spaces and no
  ``[id]``, some contained in others (``A``, ``A B``, ``A B C``), which is
  where redaction order and escaping matter.
- synth-onecore.btf: one core, no TICK, three slices (sparse-sample note, no
  load balance).
- synth-events.btf: TICK with large gaps, mutex / semaphore / queue pairs and
  pairing errors, priority inheritance, affinity changes and violations,
  lifecycle notes, valid and malformed interrupt latency, intervals and tags.
- synth-idle.btf: only idle slices, so nearly every table is empty.
"""
import os
import sys


def write(path, ts, segs, sti=()):
    """*segs*: (core, task, start, end); *sti*: (time, core, channel, note)."""
    ev = []
    for core, task, s, e in segs:
        ev.append((s, 1, f"{s},Core_{core},0,T,{task},0,resume,"))
        ev.append((e, 0, f"{e},Core_{core},0,T,{task},0,preempt,"))
    for t, core, channel, note in sti:
        ev.append((t, 2, f"{t},Core_{core},0,STI,{channel},0,trigger,{note}"))
    ev.sort(key=lambda x: (x[0], x[1]))
    with open(path, "w", encoding="utf-8") as f:
        f.write(f"#version 2.2.0\n#creator html_report_synth\n#timeScale {ts}\n")
        for _, _, line in ev:
            f.write(line + "\n")


def markup():
    names = ["A", "A B", "A B C", "<b>x</b>", "R&D \"q\" it's", "Täsk-µ", "Task-1", "[7]", "IDLE0", "Long name over sixteen chars"]
    segs, t = [], 1000
    for i in range(120):
        dur = 37 + (i * 53) % 91
        segs.append((i % 2, names[i % len(names)], t, t + dur))
        t += dur + (i * 29) % 17
    return segs


def events():
    segs, sti, t = [], [], 5000
    order = ["Hi[3]", "Mid[2]", "Lo[1]", "IDLE0[9]", "Lo[1]", "Hi[3]"]
    for i in range(150):
        dur = 80 + (i * 67) % 140
        segs.append((0, order[i % 6], t, t + dur))
        segs.append((1, order[(i + 3 + i // 40) % 6], t + 7, t + dur - 5))
        t += dur + 9
    end = t
    for i, at in enumerate(range(5000, end, 1000)):
        if i % 17 not in (5, 6, 7):  # large TICK gaps
            sti.append((at + i % 3, 0, "TICK", str(i)))
    for i, at in enumerate(range(5200, end - 900, 700)):
        obj = f"0x{0x8000 + 16 * (i % 3):x}"
        sti.append((at, i % 2, "mutex", f"take {obj}"))
        if i % 9:  # every ninth give is missing
            sti.append((at + 120 + 40 * (i % 5), (i + i // 4) % 2, "mutex", f"give {obj}"))
        sti.append((at + 30, 1, "queue", "send 0x9000"))
        sti.append((at + 260 + i, 0, "queue", "recv 0x9000"))
        sti.append((at + 55, 0, "sem", "give 0xa000" if i % 4 else "take 0xa000"))
        sti.append((at + 300, 1, "sem", "take 0xa000"))
        sti.append((at + 5, i % 2, "interval_start", f"{i % 2} tid:{1 + i % 3}"))
        sti.append((at + 420 + 3 * i, 1, "interval_stop", f"{i % 2} tid:{1 + i % 3}"))
        sti.append((at + 11, 0, "tag1_event", str(i * i * 31)))
        sti.append((at + 13, 1, "tag_event", str(4294967295 - i)))
        note = f"irq:{i % 3} ticks:{100 + i} hz:20000000" if i % 5 else "irq:x bad"
        sti.append((at + 17, i % 2, "interrupt_latency", note))
        if i % 6 == 0:
            sti.append((at + 60, 0, "task", "priority_inherit Lo[1] pri:3"))
            sti.append((at + 340, 0, "task", "priority_disinherit Lo[1] pri:1"))
    sti += [(5100, 0, "task", "affinity_set Hi[3] 0x1"), (9000, 0, "task", "affinity_set Hi[3] 0x2"),
            (5150, 0, "task", "create Hi[3]"), (7000, 0, "task", "suspend Mid[2]"), (7600, 0, "task", "resume Mid[2]"),
            (8000, 0, "task", "create Never[8]"), (end - 50, 0, "task", "delete Lo[1]")]
    return segs, sti


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "."
    os.makedirs(out, exist_ok=True)
    write(os.path.join(out, "synth-markup.btf"), "ns", markup())
    write(os.path.join(out, "synth-onecore.btf"), "ms", [(0, "Solo[1]", 10, 60), (0, "Solo[1]", 90, 100), (0, "Two[2]", 60, 90)])
    segs, sti = events()
    write(os.path.join(out, "synth-events.btf"), "us", segs, sti)
    write(os.path.join(out, "synth-idle.btf"), "us", [(0, "IDLE0[1]", 0, 100), (0, "IDLE0[1]", 100, 900), (1, "IDLE1[2]", 0, 900)])


if __name__ == "__main__":
    main()
