"""Steps for the "timeline" group of AI query tools: correlate_events,
find_critical_path, detect_priority_inversion, compare_tasks
(see tools/ai_query_tools_dump.py).

The four tools walk the trace, so the arguments are picked from it: task
spellings (display name, bare name, case, merge key, id, tasks with and
without priority-inheritance episodes / migrations, idle tasks, unknown
names), times at, between and outside its events, windows that keep or drop
a known episode, cursor ranges that cut an episode at its edges, and
hand-made Analysis Findings naming the boosted task, a mutex and a waiter.

Every call pays for the window's Analysis Findings, so the step list is
thinned by trace size: `lvl=1` steps are left out on the biggest traces
(more than 60000 segments), `lvl=2` steps also on the 64-core-and-up ones.

Run as a script it writes a small trace with what the sample traces lack
(`[core/id]Name` task entities with priority episodes, a boost with no
medium task, an episode still open at the end, zero-length slices, a task
with one slice, delimiters in a task name), to compare as an extra trace:

    python3 tools/ai_query_tool_cases/timeline.py DIR
    ONLY=timeline tools/ai_query_tools_parity.sh DIR/synth-timeline.btf
"""
import os
import sys


def _uniq(seq):
    out = []
    for x in seq:
        if x not in out:
            out.append(x)
    return out


def _close_totals(trace, mks):
    """Two tasks whose on-CPU totals differ by less than 0.05 % (their
    `delta_pct` rounds to -0.0 / 0.0), if the trace has such a pair."""
    tot = []
    for mk in mks:
        segs = trace.seg_map_by_merge_key.get(mk) or []
        total = sum(s.end - s.start for s in segs)
        if total > 0:
            tot.append((total, mk))
    tot.sort()
    for (a, mk_a), (b, mk_b) in zip(tot, tot[1:]):
        if a < b and (b - a) * 2000 < b:
            return mk_a, mk_b
    return None


def steps(info):
    from btf_viewer_pkg.parser import _task_display_name

    trace = info["trace"]
    disp, mks = info["tasks"], info["task_mks"]
    t0, t1, span = info["t0"], info["t1"], info["span"]
    nsegs = sum(len(v) for v in trace.seg_map_by_merge_key.values())
    big = nsegs > 60000
    heavy = big or len(info["cores"]) >= 64
    out = []

    def call(tool, args, lvl=0):
        if (lvl >= 1 and big) or (lvl >= 2 and heavy):
            return
        out.append({"tool": tool, "args": args})

    def host(**h):
        out.append({"host": h})

    def name_of(mk):
        return _task_display_name(trace.task_repr.get(mk, mk))

    # ------------------------------------------------------------ the trace
    pi_by_mk = trace.priority_episodes_by_mk or {}
    mig_by_mk = trace.migrations_by_mk or {}
    first = disp[0]
    last = disp[-1]
    second = disp[1] if len(disp) > 1 else first
    bare = first.split("[")[0]
    tid = first[first.find("[") + 1:-1] if "[" in first else ""
    raw_repr = trace.task_repr.get(mks[0], mks[0])
    pi = [name_of(mk) for mk in list(pi_by_mk)[:3]]
    mig = [name_of(mk) for mk in list(mig_by_mk)[:2]]
    plain = [d for mk, d in zip(mks, disp) if mk not in mig_by_mk and mk not in pi_by_mk][:1]
    idle = [d for d in disp if "idle" in d.lower()][:2]
    eps = list(trace.priority_episodes or [])
    suspects = [e for e in eps if e.inversion_suspect]
    segs = list(trace.seg_map_by_merge_key.get(mks[0]) or [])
    s0 = segs[0].start if segs else t0
    s5 = segs[min(5, len(segs) - 1)].start if segs else t0 + span // 3
    mid = t0 + span // 2
    w5 = max(1, s5 - s0)

    spell = _uniq([
        first, bare, first.lower(), "NoSuchTask", f"{first} (Core 0)", mks[0], *pi[:2], *mig[:1], *idle[:1],
        first.upper(), f"  {first}  ", f"{first} (1)", raw_repr, tid, first[:2], *pi, *mig, *plain, *idle,
        "IDLE", "TICK", "Core_0", "*", "999999", "[", "é",
    ])
    spell = [s for s in spell if s]

    # ===================================================== correlate_events
    call("correlate_events", {})
    call("correlate_events", {"task": ""})
    call("correlate_events", {"task": "   "}, 1)
    call("correlate_events", {"task": None, "around_time": mid}, 1)
    call("correlate_events", {"task": 7})
    call("correlate_events", {"task": ["x"]})
    call("correlate_events", {"task": ["it's", None, True, 1.5, {"k": "v"}], "around_time": mid}, 1)
    call("correlate_events", {"task": {"name": first}}, 2)
    call("correlate_events", {"task": 2.50}, 2)
    call("correlate_events", {"task": f"\x1f{first}\x1c\n", "around_time": "\x1d", "window": "\x1e7\x1f"}, 1)
    for i, s in enumerate(spell):
        call("correlate_events", {"task": s}, 2 if i >= 14 else (1 if i >= 8 else 0))
    # around_time / window: inside, at the edges of, and outside the trace.
    for i, (at, win) in enumerate([
        (s0, 0), (s0, 0.5), (s0 + w5, w5), (mid, span), (t0 - 1, 1), (t1 + 1, 1), (t1 + 10 * span + 7, 1000),
        (s0 + 0.25, 0.2), (s0, -5), (-5000, 2500.5),
        (s0, 1), (s0 + w5, w5 - 1), (s5, 1), (s5, w5 * 2.5), (mid, 1e15), (mid, 1e-9), (t0, 10), (t0 - 1, 0.5),
        (t1, 10), (0, 1000), (s0 + 0.5, 0.5), (s0, -0.0), (float(s5), 3), (-0.0, 5), (1e300, 1e299), (-1e300, 1e300),
        (s5, 1e-320), (0.1 + 0.2, 0.30000000000000004), (2 ** 53 + 1, 10), (10 ** 25, 2 ** 63 + 5),
        (-2 ** 63 - 5, 2 ** 64), (s5, 2 ** 70),
    ]):
        call("correlate_events", {"task": first, "around_time": at, "window": win}, 0 if i < 10 else (1 if i < 22 else 2))
    call("correlate_events", {"task": first, "around_time": s5}, 2)
    call("correlate_events", {"task": first, "window": 500})
    call("correlate_events", {"task": first, "around_time": None, "window": None}, 1)
    call("correlate_events", {"task": first, "around_time": "", "window": "  "})
    call("correlate_events", {"task": first, "around_time": str(s5), "window": "250"})
    call("correlate_events", {"task": first, "around_time": f" {s5}.5 ", "window": " 1e3 "}, 1)
    call("correlate_events", {"task": first, "around_time": [s5], "window": [40.5]})
    call("correlate_events", {"task": first, "around_time": [[s5]], "window": "1_000"}, 1)
    call("correlate_events", {"task": first, "around_time": f"+{s5}", "window": "+.5e1"}, 2)
    call("correlate_events", {"task": first, "around_time": f"{s5}.", "window": "1_0.0_1"}, 2)
    for i, bad in enumerate([[s0, s5], "abc", True, "nan", "1__0", [], False, {"t": 1}, "0x10", "_1", "1_", "1e_3",
                             "1._5", "--1", "1e", ".", [None], [[]], ["x"]]):
        call("correlate_events", {"task": first, "around_time": bad, "window": 10}, 0 if i < 5 else (1 if i < 9 else 2))
    for i, bad in enumerate([[1, 2], "wide", True, {"w": 1}, "NaN", "1__0", "-nan", "1_"]):
        call("correlate_events", {"task": first, "around_time": s5, "window": bad}, 0 if i < 2 else (1 if i < 5 else 2))
    for s in pi[:2] + mig[:1] + idle[:1] + plain:
        call("correlate_events", {"task": s, "around_time": mid, "window": span})
        call("correlate_events", {"task": s, "around_time": t1, "window": span // 3}, 2)
    for i, e in enumerate(suspects[:2]):
        low = name_of(e.mk)
        call("correlate_events", {"task": low, "around_time": e.start_ns, "window": 0.5}, i)
        call("correlate_events", {"task": low, "around_time": e.stop_ns, "window": e.stop_ns - e.start_ns}, 1)
        call("correlate_events", {"task": low.lower(), "around_time": (e.start_ns + e.stop_ns) / 2, "window": 3.5}, 2)
    # The window's cursors / Statistics range do not reach these two tools.
    host(cursors=[s0, s5], scope_to_cursors=True)
    call("correlate_events", {"task": first})
    call("find_critical_path", {"task": first}, 1)
    host(cursors=[], scope_to_cursors=False)
    # Annotations join through the Find hits (note text contains the task text).
    odd = f'{first} {{x}} "q" (Core 0)'
    long_name = f"{first} " + "long-annotation-text " * 5
    host(annotations=[
        [s0 + 3, f"check {first} here"], [t1 + 50, f"late {first.upper()}"], [t0 - 40, bare.lower()],
        [mid, "unrelated note"], [-7, f"{first}"], [mid + 1, odd], [mid + 2, f"pre {odd} post"],
        [mid + 3, long_name], [s5, f"dup {first}"], [s5, f"dup2 {first}"], [mid + 9, "NoSuchTask é [ * 999999"],
    ])
    for i, s in enumerate([first, odd, "NoSuchTask", long_name, bare, bare.lower(), "é", "unrelated note", "999999"]):
        call("correlate_events", {"task": s}, 0 if i < 3 else (1 if i < 5 else 2))
        call("find_critical_path", {"task": s}, 0 if i < 3 else (1 if i < 5 else 2))
    call("correlate_events", {"task": first, "around_time": t1 + 50, "window": 1})
    call("correlate_events", {"task": first, "around_time": -7, "window": 0.5}, 1)
    call("find_critical_path", {"task": first, "timestamp": t1 + 50, "window": 1})
    call("find_critical_path", {"task": first, "timestamp": -7, "window": 40}, 1)
    call("find_critical_path", {"task": odd, "timestamp": mid + 1})
    call("find_critical_path", {"task": odd, "timestamp": mid + 1, "window": 0.5})
    call("find_critical_path", {"task": odd, "timestamp": mid + 2, "window": 0.25}, 1)
    call("find_critical_path", {"task": long_name, "timestamp": mid + 3, "window": 0.5})
    call("find_critical_path", {"task": long_name, "timestamp": mid + 3, "window": span}, 1)
    call("correlate_events", {"task": long_name, "around_time": mid + 3, "window": 2}, 1)
    call("find_critical_path", {"task": "NoSuchTask", "timestamp": mid + 9, "window": 3})
    call("find_critical_path", {"task": "unrelated note", "timestamp": mid - 1, "window": 1}, 1)
    call("find_critical_path", {"task": "unrelated note", "timestamp": mid - 1, "window": 0.5}, 2)
    host(annotations=[])

    # =================================================== find_critical_path
    call("find_critical_path", {})
    call("find_critical_path", {"task": " "}, 1)
    call("find_critical_path", {"task": None, "timestamp": mid}, 2)
    call("find_critical_path", {"task": ["x", 1]}, 1)
    for i, s in enumerate(spell):
        call("find_critical_path", {"task": s}, 2 if i >= 10 else (1 if i >= 5 else 0))
    for i, (ts, win) in enumerate([
        (None, 0), (s0, None), (s0, 0.5), (s5, w5), (mid, span), (t0 - 1, 0.5), (t1 + 1, 1),
        (t1 + 10 * span + 7, 1000), (s0, -5), (t1 + 2001, None), (t1 + 1999, None), (s5 + 0.5, 0.5),
        (None, None), (None, 5), (s0, 0), (s0, 1), (s5, w5 * 3), (mid, 1e15), (mid, 1e-9), (t0, 10), (t0 - 1, 1),
        (t1, 10), (0, 1000), (-5000, 2500.5), (mid, None), (t1, None), (t0, None), (float(s5), 3),
        (-0.0, None), (1e300, 1e299), (s5, 2000), (s5, 1999.999), (s0 - 2000, None), (s0 - 2000.5, None),
        (2 ** 53 + 1, 2 ** 54), (-2 ** 63 - 5, 10 ** 25),
    ]):
        args = {"task": first}
        if ts is not None:
            args["timestamp"] = ts
        if win is not None:
            args["window"] = win
        call("find_critical_path", args, 0 if i < 12 else (1 if i < 28 else 2))
    call("find_critical_path", {"task": first, "timestamp": "", "window": ""}, 1)
    call("find_critical_path", {"task": first, "timestamp": str(s5), "window": "250"})
    call("find_critical_path", {"task": first, "timestamp": [s5], "window": [40.5]}, 1)
    for i, bad in enumerate([[s0, s5], "abc", True, {"t": 1}, "nan", "0x10", "1__0"]):
        call("find_critical_path", {"task": first, "timestamp": bad}, 0 if i < 2 else (1 if i < 5 else 2))
    for i, bad in enumerate([[1, 2], "wide", False, "NaN"]):
        call("find_critical_path", {"task": first, "timestamp": s5, "window": bad}, 0 if i < 1 else (1 if i < 3 else 2))
    for i, s in enumerate(pi[:3] + mig[:2] + idle[:2] + plain):
        call("find_critical_path", {"task": s, "timestamp": mid}, i % 2)
        call("find_critical_path", {"task": s, "timestamp": mid, "window": span})
        call("find_critical_path", {"task": s, "timestamp": t0, "window": span // 3}, 2)
        call("find_critical_path", {"task": s, "timestamp": t1, "window": span * 2}, 2)
    for i, e in enumerate(suspects[:3]):
        low = name_of(e.mk)
        dur = e.stop_ns - e.start_ns
        # One episode alone, the episode and its neighbours, a window ending at its start.
        call("find_critical_path", {"task": low, "timestamp": e.start_ns, "window": 0.5})
        call("find_critical_path", {"task": low, "timestamp": e.start_ns, "window": 1}, 1)
        call("find_critical_path", {"task": low, "timestamp": e.start_ns, "window": dur}, min(i, 1))
        call("find_critical_path", {"task": low, "timestamp": e.stop_ns, "window": dur}, 2)
        call("find_critical_path", {"task": low, "timestamp": e.start_ns - 10, "window": 10}, 2)
        call("find_critical_path", {"task": low, "timestamp": e.start_ns + dur / 2, "window": dur * 4}, 1)
    for i, mk in enumerate(list(mig_by_mk)[:2]):
        m = mig_by_mk[mk][0]
        call("find_critical_path", {"task": name_of(mk), "timestamp": m.ns, "window": 0.5}, i)
        call("find_critical_path", {"task": name_of(mk), "timestamp": m.ns, "window": 50}, 2)
        call("find_critical_path", {"task": name_of(mk), "timestamp": m.ns + 1, "window": 2}, 2)

    # ============================================ detect_priority_inversion
    call("detect_priority_inversion", {})
    call("detect_priority_inversion", {"task": ""}, 1)
    call("detect_priority_inversion", {"task": None, "window": None})
    call("detect_priority_inversion", {"task": "   ", "window": ""}, 1)
    call("detect_priority_inversion", {"task": ["x"]})
    call("detect_priority_inversion", {"task": {"a": [1, "b"]}, "window": 5}, 2)
    medium = [m for e in suspects for m in e.medium_tasks][:1]
    pi_spell = _uniq([
        *pi, *[p.lower() for p in pi[:1]], *[p.split("[")[0] for p in pi[:1]], *medium, "NoSuchTask", first,
        *[p.lower() for p in pi[:2]], *[p.upper() for p in pi[:1]], *[p.split("[")[0] for p in pi[:2]],
        *[f" {p}  " for p in pi[:1]], *[f"{p} (Core 0)" for p in pi[:1]],
        *[mk for mk in list(pi_by_mk)[:1]], *[trace.task_repr.get(mk, mk) for mk in list(pi_by_mk)[:1]],
        *[p[p.find("[") + 1:-1] for p in pi[:1] if "[" in p], *mig[:1], *idle[:1], bare, "*", "é",
    ])
    for i, s in enumerate([s for s in pi_spell if s]):
        call("detect_priority_inversion", {"task": s}, 2 if i >= 12 else (1 if i >= 8 else 0))
    durs = sorted({e.stop_ns - e.start_ns for e in eps}) or [1000]
    wins = _uniq([
        0, 0.5, durs[0], durs[0] + 1, durs[-1], durs[-1] + 1, durs[0] + 0.5, "100", [durs[0]], True,
        1, durs[0] - 1, durs[-1] - 0.25, durs[len(durs) // 2], 1e15, -3, " 12.5 ", "0x40", "1e3", [50], False, [],
        [None], "0X40", "-0x1", ".5", "5.", "1e400", "0b11",
    ])
    for i, w in enumerate(wins):
        call("detect_priority_inversion", {"window": w}, 0 if i < 10 else (1 if i < 16 else 2))
    for i, bad in enumerate(["abc", "1_000", "nan", [1, 2], {"w": 1}, "inf", "0xZZ", "12px", "Infinity", "-inf"]):
        call("detect_priority_inversion", {"window": bad}, 0 if i < 2 else (1 if i < 5 else 2))
    for p in pi[:2]:
        for w in [durs[0], durs[-1], durs[-1] + 1]:
            call("detect_priority_inversion", {"task": p, "window": w}, 0 if w == durs[-1] else 2)
    # The Statistics range (Limit to cursors with two or more cursors) scopes the episodes.
    ranges = [[t0, t1], [t1, t1 + 100], [t0 + span // 4, t0 + span // 2], [mid], [t0, t0 + span // 3, t1]]
    for e in suspects[:1]:
        ranges += [[e.start_ns, e.stop_ns], [e.stop_ns, e.stop_ns + 10], [e.start_ns - 10, e.start_ns]]
    ranges += [[t0 - 100, t0], [mid, mid], [t1 + 10, t1 + 20], [t1, t0], [mid + 5, mid, mid - 5, mid]]
    for e in suspects[:2]:
        ranges += [[e.start_ns - 10, e.start_ns + 1], [e.stop_ns - 1, e.stop_ns + 10],
                   [e.start_ns + 1, e.stop_ns - 1], [e.stop_ns, e.start_ns]]
    for e in suspects[1:2]:
        ranges += [[e.start_ns, e.stop_ns], [e.stop_ns, e.stop_ns + 10], [e.start_ns - 10, e.start_ns]]
    for i, cur in enumerate(ranges):
        if (big and i >= 8) or (heavy and i >= 10):
            break
        host(cursors=cur, scope_to_cursors=True)
        call("detect_priority_inversion", {})
        for p in pi[:1]:
            call("detect_priority_inversion", {"task": p, "window": durs[0]}, 2)
        call("compare_tasks", {"task_a": (pi + [first])[0], "task_b": (pi + [second])[-1]}, 1 if i % 2 == 0 else 2)
    host(scope_to_cursors=False)
    call("detect_priority_inversion", {})
    host(cursors=[], scope_to_cursors=True)
    call("detect_priority_inversion", {}, 2)
    host(scope_to_cursors=False)
    # Hand-made findings: the mutex address and the blocked waiter come from their text.
    low = name_of(suspects[0].mk) if suspects else first
    low2 = name_of(suspects[-1].mk) if suspects else second
    med = (suspects[0].medium_tasks[0] if suspects and suspects[0].medium_tasks else second)
    made = [
        [],
        [{"severity": "warning", "title": f"Priority inversion {low}",
          "text": f"{low} holds mutex 0x8001c930 while High[999] waits"}],
        [{"severity": "info", "title": "Lock", "text": f"{low.upper()} keeps MUTEX: 0XABCDEF12 for long"}],
        [{"severity": "info", "title": f"{low} preempted", "text": f"by {med} and Zed_9[77] then Yy[1]"}],
        [{"title": f"{low.lower()} only", "text": f"{low} and {med} run"},
         {"title": "second", "text": f"mutex at 0xdeadBEEF held by {low}; waiter Top[5]"}],
        [{"title": "elsewhere", "text": "Other[3] holds mutex 0x1 while High[9] waits"}],
        [{"title": 5, "text": None}, {"text": f"{low} mutex ............. 0x1"},
         {"title": f"{low}", "text": "mutex 5 0x1f"}, {"title": None, "text": f"{low}: mutex0x1F, _w[0] é[3] 9a[4]"}],
        [{"id": "pi", "title": f"{low2} boosted", "text": "mutex=0xAA waits Hi_1[2]", "evidence": [{"time": mid}]},
         {"id": "pi", "title": f"{low} boosted", "text": f"jump:{mid} mutex (sem) 0xbb waits {low}, {med}, Hi_2[3]"}],
        [{"title": "all", "text": " ".join(_uniq([name_of(e.mk) for e in suspects])) + " share mutex\n0xC0FFEE"}],
        [{"title": "", "text": ""}, {}],
        [{"title": f"x{low}y", "text": f"Mutex-\t-0xG 0x12 a{low} {low.upper()} é{low} Wait_é[12] end"}],
        [{"title": f"{low}", "text": "mutex 0x mutexes: 0xF00D, MUTEX0xBAD [7] a[] b[x] _[0]"}],
        [{"title": f"{low}", "text": "no address: mutex twelve chars..0x1G Ünï[4]"},
         {"title": f"{low2}", "text": f"{med.lower()} {low2.lower()} only"}],
    ]
    for i, f in enumerate(made):
        host(findings=f)
        call("detect_priority_inversion", {})
        call("detect_priority_inversion", {"task": low}, 2 if i in (0, 5, 9) else 0)
        call("detect_priority_inversion", {"task": low2, "window": durs[0]}, 0 if i in (1, 7) else 2)
        call("compare_tasks", {"task_a": low, "task_b": low2, "metrics": ["priority"]}, 0 if i == 1 else 2)
    host(findings=None)

    # ======================================================== compare_tasks
    call("compare_tasks", {})
    call("compare_tasks", {"task_a": first})
    call("compare_tasks", {"task_b": first}, 1)
    call("compare_tasks", {"task_a": "", "task_b": " "}, 1)
    call("compare_tasks", {"task_a": first, "task_b": None}, 2)
    call("compare_tasks", {"task_a": first, "task_b": first})
    call("compare_tasks", {"task_a": first, "task_b": last})
    call("compare_tasks", {"task_a": last, "task_b": first})
    call("compare_tasks", {"task_a": first, "task_b": second}, 1)
    call("compare_tasks", {"task_a": first, "task_b": "NoSuchTask"})
    call("compare_tasks", {"task_a": "NoSuchTask", "task_b": first})
    call("compare_tasks", {"task_a": "NoSuchTask", "task_b": "AlsoMissing"})
    call("compare_tasks", {"task_a": 7, "task_b": 8}, 2)
    call("compare_tasks", {"task_a": ["a", "b"], "task_b": {"k": first}})
    pairs = [(bare, first.lower()), (f"  {first} ", f"{second} (Core 0)"), (mks[0], raw_repr), (tid or first, first[:2]),
             ("*", first), ("IDLE", "TICK"), ("Core_0", first)]
    pairs += [(a, b) for a in pi[:2] for b in (pi[1:3] + mig[:1])]
    pairs += [(a, b) for a in mig[:2] for b in (idle[:1] + plain)]
    pairs += [(a, b) for a in idle[:1] for b in idle[1:2] + plain]
    for i, (a, b) in enumerate(_uniq(pairs)):
        call("compare_tasks", {"task_a": a, "task_b": b}, 2 if i >= 9 else (1 if i >= 4 else 0))
    close = _close_totals(trace, mks)
    if close:
        ca, cb = name_of(close[0]), name_of(close[1])
        call("compare_tasks", {"task_a": ca, "task_b": cb, "metrics": ["execution"]})
        call("compare_tasks", {"task_a": cb, "task_b": ca}, 1)
    a, b = (mig + pi + [first])[0], (pi + mig + [second])[0]
    metric_sets = [
        None, [], ["execution"], ["blocking"], ["migrations"], ["priority_inheritance"],
        ["wcet"], ["pi"], ["block"], ["thrash"], ["Priority-Inheritance"], ["sync"], ["bogus"],
        ["blocking", "execution"], ["execution", "execution"], [5, None, True, "", " ", "pi"],
        ["cpu"], ["slices"], ["run"], ["wait"], ["migration"], ["migr"],
        ["priority"], ["inversion"], ["inherit"], ["priority inheritance"],
        [" EXECUTION "], ["findings"], ["activation"], ["ready_gap"], ["switch_reason"],
        ["interrupt_latency"], ["sync", "bogus"],
        ["priority_inheritance", "migrations", "blocking", "execution"],
        ["wcet", "cpu", "pi"], ["execution", "mutex", "blocking"],
        [["execution"]], [{"m": 1}], ["exec"], ["mig rations"], ["priority\tinheritance"], ["PRIORITY--INHERITANCE"],
        [0, False, 1.5, ["pi"]], ["pi", "priority", "inversion", "inherit", "priority_inheritance"],
        ["priority\x1finheritance"], ["\x1c wcet\x1f", "ready\u00a0gap", "priority\u2028inheritance"],
        ["priority\u200binheritance"], ["migrations\n"],
    ]
    for i, m in enumerate(metric_sets):
        call("compare_tasks", {"task_a": a, "task_b": b, "metrics": m}, 0 if i < 16 else (1 if i < 26 else 2))
    for i, bad in enumerate(["execution", 5, {"a": 1}, "", True, 0]):
        call("compare_tasks", {"task_a": a, "task_b": b, "metrics": bad}, 0 if i < 2 else (1 if i < 4 else 2))
    call("compare_tasks", {"task_a": a, "task_b": "NoSuchTask", "metrics": ["execution", "pi"]})
    call("compare_tasks", {"task_a": "NoSuchTask", "task_b": b, "metrics": ["migrations"]}, 1)
    # Statistics range: the metrics are clipped / filtered to it.
    scopes = [[s0, s5], [mid, t1], [t1 + 10, t1 + 20], [s0, s0 + 1],
              [t0 + span // 3, t0 + span // 3 + max(2, span // 50)], [t0, mid], [t0 - 50, t0], [mid], [mid, mid],
              [s5, s0], [s0 + 1, s5 - 1]]
    for e in suspects[:1]:
        scopes += [[e.start_ns, e.stop_ns], [e.stop_ns, e.stop_ns + 5]]
    for i, cur in enumerate(scopes):
        if (big and i >= 4) or (heavy and i >= 5):
            break
        host(cursors=cur, scope_to_cursors=True)
        call("compare_tasks", {"task_a": a, "task_b": b})
        call("compare_tasks", {"task_a": b, "task_b": a}, 1)
        call("compare_tasks", {"task_a": first, "task_b": last, "metrics": ["execution", "blocking"]}, i % 2)
        call("compare_tasks", {"task_a": last, "task_b": first, "metrics": ["wcet"]}, 2)
        call("compare_tasks", {"task_a": first, "task_b": first}, 2)
        call("compare_tasks", {"task_a": (idle + [last])[0], "task_b": (plain + [second])[0]}, 2)
        call("compare_tasks", {"task_a": a, "task_b": "NoSuchTask", "metrics": ["pi", "migr"]}, 2)
    host(scope_to_cursors=False)
    call("compare_tasks", {"task_a": a, "task_b": b})
    host(cursors=[])
    call("compare_tasks", {"task_a": a, "task_b": b}, 2)
    return out


def write_synth(path):
    """The extra trace of the module docstring."""
    lines = []

    def task(t, core, name, event, note=""):
        lines.append((t, f"{t},Core_{core},0,T,{name},0,{event},{note}"))

    def sti(t, core, target, note):
        lines.append((t, f"{t},Core_{core},0,STI,{target},0,trigger,{note}"))

    def run(core, name, start, end):
        task(start, core, name, "resume")
        task(end, core, name, "preempt")

    quoted = 'Q"uo{t}e(d)[10]'
    for i, (core, name, pri) in enumerate([
        (0, "[0/5]Lo", 2), (0, "[0/6]Mid", 3), (1, "[1/7]Hi", 5), (0, "Solo[8]", 1), (1, "One[9]", 1),
        (0, quoted, 1), (1, "Zero[11]", 1), (1, "Late[12]", 2), (0, "IDLE0", 0),
    ]):
        task(100 + i, core, name, "preempt", f"create pri:{pri}")
    for i in range(30):  # Lo runs often, mostly on core 0, sometimes on core 1
        s = 1000 + i * 100
        if i % 7 == 3:
            run(1, "[1/5]Lo", s, s + 40)
        else:
            run(0, "[0/5]Lo", s, s + 30 + i % 4)
        run(0, "[0/6]Mid", s + 50, s + 70)
        if i % 3 == 0:
            run(1, "[1/7]Hi", s + 45, s + 95)
    run(0, "Solo[8]", 4100, 4150)
    run(1, "Solo[8]", 4200, 4260)
    run(1, "One[9]", 4300, 4310)
    run(0, quoted, 4400, 4420)
    run(0, quoted, 4500, 4530)
    run(1, "Zero[11]", 4600, 4600)
    run(1, "Zero[11]", 4700, 4700)
    run(1, "Zero[11]", 4800, 4805)
    run(1, "Late[12]", 4900, 4950)
    run(0, "IDLE0", 5000, 5200)
    # Priority episodes: L/M/H boost, inherit with two mediums, a plain boost,
    # a zero-length change, one still open at the end.
    sti(1200, 0, "task", "set_priority Lo[5] pri:4")
    sti(1400, 0, "task", "set_priority Lo[5] pri:2")
    sti(2000, 0, "task", "priority_inherit [0/5]Lo pri:6")
    sti(2600, 0, "task", "priority_disinherit [0/5]Lo pri:2")
    sti(3000, 0, "task", "set_priority Lo[5] pri:3")
    sti(3000, 0, "task", "set_priority Lo[5] pri:2")
    sti(4110, 0, "task", "set_priority Solo[8] pri:2")
    sti(4140, 0, "task", "set_priority Solo[8] pri:1")
    sti(4410, 0, "task", f"set_priority {quoted} pri:4")
    sti(4415, 0, "task", f"set_priority {quoted} pri:1")
    sti(4920, 1, "task", "priority_inherit Late[12] pri:3")
    sti(1205, 0, "mutex", "create 0x10")
    sti(1210, 0, "mutex", "take 0x10 Lo[5]")
    sti(1390, 0, "mutex", "give 0x10 Lo[5]")
    sti(2005, 1, "mutex", "take 0x10 Hi[7] blocked")
    sti(4405, 0, "sem", f"give {quoted}")
    lines.sort(key=lambda x: x[0])
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("#version 2.2.0\n#creator ai_query_tool_cases.timeline\n#timeScale ns\n")
        for _, line in lines:
            fh.write(line + "\n")


if __name__ == "__main__":
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "."
    os.makedirs(out_dir, exist_ok=True)
    write_synth(os.path.join(out_dir, "synth-timeline.btf"))
