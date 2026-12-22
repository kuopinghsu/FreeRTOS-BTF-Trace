"""Steps for the `causal` group of AI query tools (tools/ai_query_tools_parity.sh):
analyze_temporal_causality, build_task_dependency_graph,
decompose_response_time, rank_root_causes, verify_claim,
investigation_memory, cluster_incidents, close_investigation,
analyze_distribution, analyze_periodicity.

Three parts: the trace's own Analysis Findings with and without cursors
(kept short on the large traces, since Python rebuilds the findings on every
call); hand-made findings that reach the branches of the `ai_causal.py`
engines the sample traces do not; arguments the validator rejects or
normalises. The `[ai] investigation_memory` setting is compared after the
calls that change it and at the end.

Left out on purpose: NaN / Infinity. Python's json writes them and
serde_json cannot read them back, so a step whose answer holds one (a "nan"
sample, a huge window) cannot go through the step file.
"""
import json
from bisect import bisect_left, bisect_right

ALL_TOOLS = [
    "analyze_temporal_causality", "build_task_dependency_graph", "decompose_response_time", "rank_root_causes",
    "verify_claim", "investigation_memory", "cluster_incidents", "close_investigation", "analyze_distribution",
    "analyze_periodicity",
]

# One finding per keyword family of _EDGE_KINDS / _BUCKETS, every key
# _time_of and _magnitude read, in an order that is not the time order.
FAMILIES = [
    {"id": "f_block", "severity": "warning", "title": "Low[266] blocked",
     "text": "Low[266] waits 3.5 ms on Mutex held by High[268]; jump:1205000"},
    {"id": "f_preempt", "title": "Preemption storm", "text": "Med[267] preempted Low[266] 120 times (45%)",
     "time": 1300000},
    {"id": "f_migr", "title": "Migration bounce", "text": "CS [13] migrated Core_0 -> Core_1, affinity 250 us",
     "ns": "1250000.5"},
    {"id": "f_mutex", "title": "Lock contention", "text": "mutex:0x80010000 owns the critical section for 900 ns",
     "t": 1100000.0},
    {"id": "f_wake", "title": "Wake chain", "text": "Runner[1] notify -> Tmr_Svc[6] give Sem", "start": True},
    {"id": "f_inherit", "title": "Priority inversion", "text": "Low[266] inherit from High[268]", "when": "bad",
     "time": None},
    {"id": "f_depend", "title": "Depends", "text": "caused after Queue overflow"},
    {"id": "f_wcet", "title": "WCET spike", "text": "execution runtime 12.5 ms cpu", "value": -7},
    {"id": "f_tick", "title": "Tick jitter", "text": "ready queue tick late", "pct": "33.3"},
    {"id": "f_isr", "title": "ISR load", "text": "interrupt handler UART_ISR", "duration": 0, "when": 1299999},
    {"id": "f_other", "title": "", "text": ""},
    {"title": "", "id": "", "task": "Solo[9]", "text": "nothing to see"},
]

# Odd and missing fields: non-string titles, a task with spaces, names the
# task regex reads in its own way, numbers in every spelling _NUM_RE knows.
ODD = [
    {"title": 42, "text": ["a", 1, None, True, {"k": "v'"}], "time": [1]},
    {"title": {"a": 1.5, "b": "x\ty"}, "text": 0, "id": 7, "t": "1e3"},
    {"title": None, "id": None, "task": "  Spaced Task  ", "text": "took 5.25 MS", "ns": " 12 "},
    {"title": "net.rx-1 \t[3] late", "text": "Tâche_é[5] and 9abc[1] and x[a b]", "start": "1_000"},
    {"title": "50% over budget", "text": "then 3 ms", "when": False},
    {"title": "delta", "text": "-.5ms early, +7 us late", "delta_ms": "abc", "ms": None, "duration": [3], "value": "2.5e1"},
    {"title": "greek", "text": "250 μs then 3 µS and 4µs"},
    {"title": "micro", "text": "about 250 µs"},
    {"title": "nano", "text": "exactly 1500\nNS"},
    {"title": "bare number", "text": "1.2.3 then 5."},
    {"title": "quote \"it's\" [x]", "text": "jump:12.75 Jump:99 jump:abc jump:7"},
    {"title": "a title that is far longer than forty-eight characters, with é and ü to slice by character",
     "text": "", "time": -3.5},
    {"title": "big", "text": "", "time": 123456789012345678},
    {"title": "bool magnitude", "text": "", "pct": True},
    {"title": "zero", "text": "0 ms", "time": 0},
    {"title": "", "id": "only_id", "text": "x", "time": "  7.5  "},
]

# For the wording fallback of build_task_dependency_graph (no BTF record in
# the cursor range): sources, up to three targets, resource tokens, repeats.
WORDING = [
    {"id": "w1", "title": "High[1] blocks Low[2]", "text": "High[1] holds Mutex; Low[2] and Med[3] and Aux[4] and Fifth[5] wait"},
    {"id": "w2", "title": "High[1] blocks Low[2]", "text": "again Low[2] waits for High[1]"},
    {"id": "w3", "title": "Semaphore starvation", "text": "nobody gives the sem"},
    {"id": "w4", "title": "", "text": "queue depth grows"},
    {"title": "", "id": "", "text": "ISR storm"},
    {"id": "w6", "title": "Low[2] preempted", "text": "by Med[3]", "task": "Low[2]"},
    {"id": "w7", "title": "Self[7] only", "text": "Self[7] Self [7]"},
    {"id": "w8", "title": "Core_1 hot", "text": "Mig[8] migrated to Core_1 [x] after affinity change"},
    {"id": "w9", "title": "nothing", "text": "no target at all"},
    {"id": "w10", "title": "Med[3] inherits", "text": "priority inversion: Med[3] inherit from Low[2]"},
    {"id": "w11", "title": "Aux[4] depends", "text": "Aux[4] caused by Med[3]"},
    {"id": "w12", "title": "mutex_ring", "text": "Queue_isr[1] wake"},
]

# More than _GRAPH_MAX_NODES nodes / _GRAPH_MAX_EDGES edges of wording.
MANY = [{"id": f"m{i}", "title": f"A{i}[{i}] blocks B{i}[{i}]", "text": f"and C{i % 5}[0]"} for i in range(30)]
CHAIN = [{"id": f"c{i}", "title": f"N{i}[{i}] preempts N{i + 1}[{i + 1}]", "text": ""} for i in range(50)]
STAR = [{"id": f"s{i}", "title": f"Hub[0] blocks S{i}[{i}]", "text": "", "task": "Hub[0]"} for i in range(1, 45)]

# Timed findings for cluster_incidents and the periodicity fallback.
TIMED = [
    {"id": "t1", "title": "first", "text": "A[1] preempt", "time": 1000},
    {"id": "t2", "title": "second", "text": "B[2]", "time": 1000 + 999999},
    {"id": "t3", "title": "third", "text": "A[1]", "time": 1000 + 999999 + 1000001},
    {"id": "t4", "title": "fourth", "text": "C[3] jump:5000000"},
    {"id": "t5", "title": "untimed one", "text": "D[4]"},
    {"id": "t6", "title": "fifth", "text": "", "task": "E[5]", "time": 5000000.5},
    {"id": "t7", "title": "untimed two", "text": ""},
    {"id": "t8", "title": "sixth", "text": "A [1]", "time": "5000001"},
    {"id": "t9", "title": "", "text": "", "time": 5000002},
    {"id": "t10", "title": "seventh", "text": "", "time": 5000003},
    {"id": "t11", "title": "eighth", "text": "", "time": 5000004},
    {"id": "t12", "title": "ninth", "text": "", "time": 5000005},
    {"id": "t13", "title": "tenth", "text": "", "time": 1000},
]

# Inside the cursor window [0, 1]: where analyze_periodicity (source auto)
# finds no tick, STI or release and falls back to finding times.
UNIT_TIMES = [
    {"id": "u1", "title": "a", "text": "", "time": 0},
    {"id": "u2", "title": "b", "text": "", "time": 0.25},
    {"id": "u3", "title": "c", "text": "", "time": 0.5},
    {"id": "u4", "title": "d", "text": "", "time": 1},
    {"id": "u5", "title": "e", "text": "", "time": 0.5},
    {"id": "u6", "title": "outside", "text": "", "time": 1.5},
    {"id": "u7", "title": "untimed", "text": ""},
]


def _tier(trace):
    """0, 1 or 2 by the size of the trace: what one Python call that walks
    it costs (segments, STI events, and the task list the findings scan)."""
    tasks = trace.seg_map_by_merge_key
    weight = sum(len(v) for v in tasks.values()) + len(trace.sti_events or []) + 20 * len(tasks)
    return 0 if weight < 30000 else 1 if weight < 100000 else 2


def _pick(info):
    """Task names and cursor windows of this trace the steps aim at."""
    trace = info["trace"]
    disp = dict(zip(info["task_mks"], info["tasks"]))
    counts = sorted(((len(trace.seg_map_by_merge_key.get(mk) or []), i, mk) for i, mk in enumerate(info["task_mks"])),
                    key=lambda c: (-c[0], c[1]))
    user = [c for c in counts if "idle" not in disp[c[2]].lower() and disp[c[2]] != "TICK"] or counts
    busy_mk = user[0][2] if user else ""
    busy = disp.get(busy_mk, "")
    pi = ""
    for ep in trace.priority_episodes or []:
        if ep.inherited and ep.mk in disp:
            pi = disp[ep.mk]
            break
    holder = ""
    for obj in (trace.sync_objects or {}).values():
        for h in obj.get("holds") or []:
            if h.get("holder_label"):
                holder = h["holder_label"]
                break
        if holder:
            break
    # A window between two ticks that holds three or more slice starts of
    # the busy task (and no tick): periodicity then reads STI / releases.
    gap = None
    ticks = list(trace.tick_sti_times or [])
    starts = sorted(s.start for s in trace.seg_map_by_merge_key.get(busy_mk) or [])
    edges = [info["t0"] - 1] + ticks + [info["t1"] + 1]
    for a, b in zip(edges, edges[1:]):
        if b - a > 2 and bisect_right(starts, b - 1) - bisect_left(starts, a + 1) >= 3:
            gap = [a + 1, b - 1]
            break
    return {"busy": busy, "pi": pi, "holder": holder, "tick_gap": gap, "ticks": ticks}


def _spellings(name):
    """Display name, bare name, lower case, id, padded, with a core suffix."""
    out = [name]
    if "[" in name:
        bare, tid = name.split("[", 1)
        out += [bare, name.lower(), tid.rstrip("]"), f"  {name}  ", f"{name} (Core 0)", bare.upper()]
    else:
        out += [name.lower(), name.upper(), f" {name} "]
    return out


def steps(info):
    out = []

    def T(tool, **args):
        out.append({"tool": tool, "args": args})

    def H(**h):
        out.append({"host": h})

    def S():
        """Record the `[ai]` stores as they are now."""
        out.append({"state": None})

    t0, t1, span = info["t0"], info["t1"], info["span"]
    tasks = info["tasks"]
    tier = _tier(info["trace"])
    stride = (1, 2, 8)[tier]
    seen = [0]

    def X(tool, **args):
        """A step whose answer is the same on every trace but whose Python
        call still reads the trace: every one on the small traces, every
        second or eighth on the large ones."""
        seen[0] += 1
        if seen[0] % stride == 0:
            T(tool, **args)

    def L(upto, tool, **args):
        """A step for the traces of tier `upto` and below only."""
        if tier <= upto:
            T(tool, **args)

    p = _pick(info)
    busy, pi, holder = p["busy"], p["pi"], p["holder"]
    first = tasks[0] if tasks else ""
    names = [n for n in dict.fromkeys([busy, pi, holder, first]) if n]
    spell = _spellings(busy) if busy else []

    # ---------------------------------------------------------------- 1.
    # The trace's own findings, no cursors: every tool with no arguments,
    # then the tools that read a task out of the findings.
    for tool in ALL_TOOLS:
        if tool == "verify_claim":
            T(tool, claim="mutex contention blocks the low priority task")
        else:
            T(tool)
    for name in spell[:(4, 2, 1)[tier]] + ["NoSuchTask[9999]"]:
        T("analyze_temporal_causality", task=name)
        T("decompose_response_time", task=name)
    for name in (names[1:], names[1:2], [])[tier]:
        T("analyze_temporal_causality", task=name)
        T("decompose_response_time", task=name)
    L(1, "build_task_dependency_graph", task=busy)
    L(1, "analyze_distribution", task=busy)
    T("analyze_distribution", task="NoSuchTask[9999]")
    L(1, "analyze_distribution", task="NoSuchTask[9999]", metric="blocking")
    L(1, "analyze_periodicity", task=busy)
    T("analyze_periodicity", source="release", task="NoSuchTask[9999]")
    L(1, "rank_root_causes", hypotheses=[{"id": "H1", "hypothesis": "mutex", "status": "supported"}])
    T("verify_claim", claim="migration thrash delays " + (busy or "the task"), subject=busy, object="Core_1")
    L(1, "verify_claim", claim="priority inversion on " + (pi or "Low"), subject=(pi or "Low").lower(), claim_type="temporal")
    L(1, "verify_claim", claim="mutex hold", evidence=[t0 + 5, f"jump:{t0 + span // 2}", str(t1), "jump:1 and jump:2.5"])
    L(1, "cluster_incidents", window_ns=1)
    T("cluster_incidents", window_ns=span)
    L(1, "close_investigation", conclusion="Mutex contention on " + (holder or "a task"), confidence="high")

    # The trace readers (sync holds, preemptions, migrations, priority
    # episodes, ticks, slices) do not look at the findings: hand-made ones
    # from here on, so Python does not rebuild the trace's on every call.
    H(findings=FAMILIES)
    others = ["NoSuchTask[9999]", "", "Core_0", "mutex", "sem:", "queue"]
    graph_names = (spell + others + names[1:], spell[:3] + others + names[1:2], spell[:1] + ["NoSuchTask[9999]", "mutex"])[tier]
    for name in graph_names:
        T("build_task_dependency_graph", task=name)
    metrics = ["", "auto", "execution", "blocking", "priority_inheritance", "tick"]
    aliases = ["wcet", "CPU", "slices", "block", "wait", "response", "priority", "pi", "inherit", "jitter", "period",
               "Priority-Inheritance", "priority inheritance", " Tick ", "foo", "exec"]
    for m in metrics:
        T("analyze_distribution", metric=m)
        T("analyze_distribution", metric=m, task=busy)
    for m in aliases:
        T("analyze_distribution", metric=m, task=busy if m not in ("jitter", "foo") else "")
    for name in spell[1:] + ["NoSuchTask[9999]", "9999999", "idle", "IDLE0", "TICK"]:
        T("analyze_distribution", task=name)
        T("analyze_distribution", task=name, metric="blocking")
    for name in names:
        for m in ("priority_inheritance", "execution", "blocking"):
            T("analyze_distribution", task=name, metric=m)
    sources = ["auto", "tick", "sti", "isr", "timer", "release"]
    for s in sources:
        T("analyze_periodicity", source=s)
        L(1, "analyze_periodicity", source=s, task=busy)
    L(1, "analyze_periodicity", source=" TICK ")
    T("analyze_periodicity", source="Release", task=busy.lower())
    L(1, "analyze_periodicity", source="release", task="NoSuchTask[9999]")
    T("analyze_periodicity", source="release", task=first, expected=1000)
    T("analyze_periodicity", task=busy, expected="250.5", durations=[1, 2, 3])
    L(1, "analyze_periodicity", source="tick", expected=0)
    L(1, "analyze_periodicity", source="tick", expected=-1000)
    T("analyze_periodicity", source="tick", expected=span)
    L(1, "analyze_periodicity", source="tick", expected=1)
    T("analyze_periodicity", source="tick", durations=[100, 100, 5000, 100])
    L(1, "analyze_periodicity", source="tick", durations=[100, 101, 99])
    for name in spell[1:4]:
        L(1, "analyze_periodicity", source="release", task=name)

    # ---------------------------------------------------------------- 2.
    # Cursors: the trace readers follow the cursor range (two or more),
    # verify_claim checks evidence against it; Statistics stays unscoped.
    mid = [t0 + span // 4, t0 + (span * 6) // 10]
    windows = [
        mid,
        [mid[1], mid[0]],
        [t0 + span // 2],
        [t0 + span // 3, t0 + span // 3],
        [t0 + span // 10, t0 + span // 2, t0 + (span * 9) // 10],
        [t0 - 100, t1 + 100],
        [0, 1],
    ]
    for w in (windows, windows[:3] + windows[5:], [windows[0], windows[2], windows[5], windows[6]])[tier]:
        H(cursors=w)
        L(1, "build_task_dependency_graph")
        T("build_task_dependency_graph", task=busy)
        T("analyze_distribution", metric="tick")
        for m in ("execution", "blocking", "priority_inheritance"):
            T("analyze_distribution", task=pi or busy, metric=m)
        T("analyze_distribution", task=busy)
        T("analyze_periodicity")
        L(1, "analyze_periodicity", source="tick")
        T("analyze_periodicity", source="isr")
        T("analyze_periodicity", source="release", task=busy)
        L(1, "analyze_periodicity", task=busy)
        T("verify_claim", claim="blocking seen in the window", evidence=[w[0], w[-1]])
        T("verify_claim", claim="blocking seen in the window", evidence=[w[0] - 1, f"jump:{w[-1]}"])
        T("verify_claim", claim="blocking seen in the window", evidence=[(w[0] + w[-1]) / 2, True])
        T("verify_claim", claim="blocking seen in the window")
    if p["tick_gap"]:
        # No tick between the cursors: auto goes on to ISR / timer / releases.
        H(cursors=p["tick_gap"])
        for s in sources if tier < 2 else ["auto", "isr", "release"]:
            T("analyze_periodicity", source=s, task=busy)
        T("analyze_periodicity")
        T("analyze_periodicity", task=busy, durations=[5, 50, 500, 5000])
        T("analyze_distribution", metric="tick")
        T("analyze_distribution", task=busy)
        T("build_task_dependency_graph", task=busy)
    if len(p["ticks"]) >= 6:
        k = len(p["ticks"]) // 2
        H(cursors=[p["ticks"][k], p["ticks"][k + 3]])
        T("analyze_periodicity", source="tick")
        T("analyze_distribution", metric="tick")
        H(cursors=[p["ticks"][k], p["ticks"][k + 1]])
        T("analyze_periodicity", source="tick")
        T("analyze_distribution", metric="tick")
        H(cursors=[p["ticks"][k] + 1, p["ticks"][k + 1]])
        T("analyze_distribution", metric="tick")

    # ---------------------------------------------------------------- 3.
    # Statistics limited to the cursors: the trace's findings change, the
    # cursor range stays what the trace readers use.
    H(findings=None, cursors=mid, scope_to_cursors=True)
    scoped = [t for t in ALL_TOOLS if t != "investigation_memory"]
    for tool in scoped if tier < 2 else scoped[:4] + ["cluster_incidents"]:
        if tool == "verify_claim":
            T(tool, claim="preemption delays " + (busy or "the task"), subject=busy, evidence=[mid[0] + 1])
        else:
            T(tool)
    L(1, "analyze_temporal_causality", task=busy)
    L(1, "decompose_response_time", task=busy)
    H(cursors=[], scope_to_cursors=True)
    T("rank_root_causes")
    L(1, "cluster_incidents")
    H(scope_to_cursors=False)

    # ---------------------------------------------------------------- 4.
    # Hand-made findings (no trace reading unless a tool does it itself).
    for made in (FAMILIES, ODD, [], [{}], TIMED):
        H(findings=made)
        T("analyze_temporal_causality")
        T("decompose_response_time")
        T("rank_root_causes")
        T("cluster_incidents")
        T("close_investigation")
        T("close_investigation", conclusion="  It was the mutex.  ")
        T("verify_claim", claim="mutex blocks Low and migration follows")
        T("analyze_distribution", task="NoSuchTask[9999]")
        T("analyze_distribution", values=["x", None, [1], {}])
    H(findings=FAMILIES)
    for name in ["Low[266]", "Low", "low[266]", "LOW", "266", "Low[266] and friends", "High", "Mutex", "mutex", "Nobody[0]",
                 "Solo", "Solo[9]x", "é", "]", " [ "]:
        T("analyze_temporal_causality", task=name)
        T("decompose_response_time", task=name)
    for w in (0, 1, 999, 49999.5, 50000, 100000, 100001, 150000.5, "2e5", 1e6, 1e12, -1, -1e6, True, False, "0", " 7 "):
        T("cluster_incidents", window_ns=w)
    H(findings=TIMED)
    for w in (None, 0, 1, 999998, 999999, 1000000, 1000001, 3999999, 4000000, 1e7, -5, 0.5, "1000001"):
        if w is None:
            T("cluster_incidents")
        else:
            T("cluster_incidents", window_ns=w)
    T("analyze_temporal_causality", task="A[1]")
    T("analyze_temporal_causality", task="A")
    T("analyze_temporal_causality", task="E[5]")
    H(findings=ODD)
    for name in ["Spaced", "Spaced Task", "net.rx-1", "abc[1]", "x[ab]", "Tâche_é[5]", "42"]:
        T("analyze_temporal_causality", task=name)
        T("decompose_response_time", task=name)
    # Times int() cannot take: the exception text is the answer.
    for bad in ("nan", "inf", "-Infinity", "1e999"):
        H(findings=[{"title": "ok", "time": 5}, {"title": "Broken[2] clock", "time": bad}, {"title": "later", "time": 9}])
        T("analyze_temporal_causality")
        T("analyze_temporal_causality", task="Broken")
        # The finding of another task is dropped before its time is read.
        T("analyze_temporal_causality", task="Elsewhere[1]")
        T("close_investigation")
    H(findings=[{"title": "T[1] x", "time": "inf"}, {"title": "U[2] y", "time": "-inf"}, {"title": "V[3] z", "time": 5},
                {"title": "W[4]", "time": "inf"}])
    T("cluster_incidents")
    T("cluster_incidents", window_ns=10)
    # Magnitudes that tie, cancel or are all zero.
    for made in (
        [{"title": "mutex", "text": "", "value": 1}, {"title": "preempt", "text": "", "value": 1},
         {"title": "migrat", "text": "", "value": 1}],
        [{"title": "mutex", "text": "", "value": 0}, {"title": "wcet", "text": "", "value": "0.0"}],
        [{"title": "tick", "text": "", "value": 1}, {"title": "cpu", "text": "", "value": 2},
         {"title": "bounce", "text": "", "value": 3}, {"title": "isr", "text": "", "value": 4},
         {"title": "lock", "text": "", "value": 5}, {"title": "plain", "text": "", "value": 6}],
        [{"title": "queue", "text": "", "value": 1e-9}, {"title": "runtime", "text": "", "value": 1e9},
         {"title": "wait", "text": "", "value": 0.1}, {"title": "wait", "text": "", "value": 0.2}],
        [{"title": "ready", "text": "", "value": 1e16}, {"title": "ready", "text": "", "value": 1.0},
         {"title": "ready", "text": "", "value": -1e16}, {"title": "affinity", "text": "", "value": 1e-300}],
        [{"title": "x", "text": "", "value": 1}, {"title": "y", "text": "", "value": 2},
         {"title": "contention", "text": "", "value": 3}],
        [{"title": "interrupt", "text": "", "ms": 12.345678}, {"title": "execution", "text": "", "delta_ms": -24.691356}],
    ):
        H(findings=made)
        T("decompose_response_time")
        T("rank_root_causes")
        T("analyze_distribution")

    # build_task_dependency_graph from wording: only where the cursors hold
    # no BTF record ([0, 1] is before every trace starts).
    H(cursors=[0, 1])
    for made in (WORDING, MANY, CHAIN, STAR, [], ODD, FAMILIES):
        H(findings=made)
        T("build_task_dependency_graph")
    H(findings=WORDING)
    for name in ["Low[2]", "Low", "low", "High[1]", "Med[3]", "Mutex", "sem", "ISR", "Core_1", "Aux[4]", "Fifth[5]", "Self[7]",
                 "Nobody[0]", "w9", "Queue_isr[1]", "mutex_ring", "["]:
        T("build_task_dependency_graph", task=name)
    H(findings=MANY)
    for name in ["A29[29]", "C0[0]", "B7", "A1"]:
        T("build_task_dependency_graph", task=name)
    H(findings=CHAIN)
    for name in ["N0[0]", "N25[25]", "N49[49]", "N50[50]", "N4"]:
        T("build_task_dependency_graph", task=name)
    H(findings=STAR)
    for name in ["Hub[0]", "S44[44]", "S1"]:
        T("build_task_dependency_graph", task=name)
    # The same window: no tick, STI or release, so periodicity (auto) reads
    # the finding times inside [0, 1].
    H(findings=UNIT_TIMES)
    for s in sources:
        T("analyze_periodicity", source=s)
    T("analyze_periodicity", task=busy)
    T("analyze_periodicity", expected=0.25)
    T("analyze_periodicity", expected=0.2, durations=[1, 1, 1])
    T("analyze_distribution", metric="tick")
    T("analyze_distribution", task=busy)
    T("verify_claim", claim="window check", evidence=[0, 0.5, 1, "jump:1"])
    T("verify_claim", claim="window check", evidence=[0, 1.0000001])
    T("verify_claim", claim="window check", evidence=[-0.0])
    T("verify_claim", claim="window check", evidence=["-1"])
    H(findings=[{"title": "one", "time": 0.5}, {"title": "two", "time": 0.75}])
    T("analyze_periodicity")
    H(cursors=[], findings=UNIT_TIMES)

    # ---------------------------------------------------------------- 5.
    # verify_claim: every check, verdict and evidence spelling.
    H(findings=FAMILIES)
    claims = [
        dict(claim="mutex hold blocks Low[266]"),
        dict(claim="Mutex", subject="Low[266]", object="High[268]"),
        dict(claim="the task was late", subject="low[266]", object="MUTEX"),
        dict(claim="xyz", subject="Nobody", object="Nothing"),
        dict(claim="a b c d"),
        dict(claim="this that with from task"),
        dict(claim="zzzz yyyy xxxx wwww vvvv uuuu preempted"),
        dict(claim="zzzz yyyy xxxx wwww vvvv uuuu tttt"),
        dict(claim="preempted migrated waits zzzz"),
        dict(claim="PREEMPTED Migrated wAITS"),
        dict(claim="preempted preempted preempted nope nope0nope"),
        dict(claim="  padded claim about affinity  ", claim_type="  correlation  "),
        dict(claim="c", claim_type=""),
        dict(claim="c", claim_type=0),
        dict(claim="c", claim_type=["a"]),
        dict(claim="quoted subject", subject="it's", object='say "hi"'),
        dict(claim="quoted subject", subject="it's \"both\"", object="back\\slash\tand\nnewline"),
        dict(claim="unicode subject", subject="Tâche é\u00a0x", object="zero\u200bwidth \U0001f600"),
        dict(claim="subject in task only", subject="Solo[9]"),
        dict(claim="subject in task only", subject="olo["),
        dict(claim="subject case", subject="solo[9]"),
        dict(statement="statement alias about preempt"),
        dict(hypothesis="hypothesis alias", conclusion="ignored"),
        dict(conclusion="conclusion alias"),
        dict(text="text alias"),
        dict(assertion="assertion alias"),
        dict(finding="finding alias"),
        dict(summary="summary alias"),
        dict(message="message alias"),
        dict(query="query alias"),
        dict(description="description alias"),
        dict(subject="Low[266]", object="High[268]"),
        dict(subject="Low[266]", target="Mutex"),
        dict(subject="Low[266]"),
        dict(object="Mutex"),
        dict(target="Mutex"),
        dict(claim="   ", statement=0, hypothesis=[], subject=" ", object=""),
        dict(claim=123),
        dict(claim=["list", "claim"]),
        dict(claim={"k": "v"}),
        dict(claim=True),
        dict(),
        dict(claim=""),
        dict(claim=None),
        dict(claim="x", evidence="jump:5"),
        dict(claim="x", evidence=5),
        dict(claim="x", evidence={"t": 5}),
        dict(claim="x", evidence=None),
        dict(claim="x", evidence=[]),
        dict(claim="x", evidence=[5]),
        dict(claim="x", evidence=[5.5, -2, 0, True, False]),
        dict(claim="x", evidence=["jump:123", "123", " 12 ", "jump: 5", "jump:1 jump:2", "abc", "", "1e3", "1_000", "+7",
                                  "jump:jump:9", "0x10", ".5", "5."]),
        dict(claim="x", evidence=[None, [1, "jump:4"], {"jump:6": "jump:7.5"}, ["8"], "None"]),
        dict(claim="x", evidence=[123456789012345678, 1e300, 2.5e-7]),
        dict(claim="preempted", evidence=["jump:1299999"]),
    ]
    for c in claims:
        T("verify_claim", **c)
    H(cursors=[1200000, 1300000])
    for ev in ([1250000], [1200000, 1300000], [1199999.5], [1300000.5], ["jump:1250000"], ["jump:1250000", "9"], [],
               [True], ["x"]):
        T("verify_claim", claim="Low[266] waits on the mutex", subject="Low[266]", evidence=ev)
    H(cursors=[1300000, 1200000, 1250000])
    T("verify_claim", claim="order of cursors", evidence=[1200000, 1300000])
    H(cursors=[1250000])
    T("verify_claim", claim="one cursor is no window", evidence=[5])
    H(cursors=[])
    # Contradiction: a mutex claim against findings that only speak of migration.
    for made, claim in (
        ([{"title": "Migration burst", "text": "CS[13] migrated 40 times"}], "mutex contention delays CS[13]"),
        ([{"title": "Migration burst", "text": "CS[13] migrated 40 times"}], "MUTEX"),
        ([{"title": "Migration burst", "text": "CS[13] migrated; Mutex held"}], "mutex contention delays CS[13]"),
        ([{"title": "Load", "text": "balanced"}], "mutex contention delays CS[13]"),
        ([{"title": "Migration burst", "text": "CS[13] migrated 40 times"}], "migrated tasks thrash"),
        ([], "mutex contention"),
        ([], "nothing"),
    ):
        H(findings=made)
        T("verify_claim", claim=claim)
        T("verify_claim", claim=claim, subject="CS[13]", evidence=["jump:5"])

    # ---------------------------------------------------------------- 6.
    # close_investigation: conclusion fallbacks and confidence bands.
    H(findings=FAMILIES)
    for conf in ("high", "H", " Medium ", "med", "m", "mid", "low", "L", "very high confidence", "Medium-High", "low_ish",
                 "medium rare", "unknown", "", None, 0, 1, True, ["high"], {"a": 1}, "HIGH", "lowmedhigh", "sure"):
        T("close_investigation", conclusion="done", confidence=conf)
    T("close_investigation", conclusion=None)
    T("close_investigation", conclusion=0)
    T("close_investigation", conclusion=["a", "b"])
    T("close_investigation", conclusion=" \t\n ")
    T("close_investigation", conclusion="ünïcödé conclusion “quoted”")
    for made in ([{"title": "", "text": "no title"}], [{"title": 0}], [{"title": ["t"]}], [{"id": "only"}], [{"title": " padded "}]):
        H(findings=made)
        T("close_investigation")
        T("close_investigation", confidence="low")

    # ---------------------------------------------------------------- 7.
    # analyze_distribution on caller values.
    H(findings=FAMILIES)
    value_sets = [
        [5],
        [5, 5],
        [1, 2],
        [3, 1, 2],
        [1, 2, 3, 4],
        [1, 2, 3, 4, 5, 6],
        list(range(1, 101)),
        list(range(1, 1002)),
        [1] * 20 + [1000],
        [10] * 50 + [11] * 50 + [500, 900],
        [0, 0, 0, 5],
        [0, 0, 0],
        [-5, -1, 0, 1, 5],
        [-3, -2, -1],
        [0.1, 0.2, 0.30000000000000004, 1e-9],
        [1e15 + 0.5, 1e15, 1e15 - 0.5],
        [123456.789, 234567.891, 345678.912, 456789.123, 567891.234],
        [614219518925.9357, -783721.5825316639, 491716.6882559657, 336562.0208915146, 2.7799978366426187e-128],
        [1e-300, 2e-300, 3e-300],
        [1e150, 2e150, 3e150],
        ["1", " 2.5 ", "3e0", "1_0", True, False, None, "x", "", [4], {"v": 5}, "0x10"],
        ["12.5"],
        [1.5, "abc"],
        [9007199254740993, 9007199254740992, 1],
        [2.5, 3.5, 4.5, 5.5],
        [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5],
        [1234.5678, 0.000123456, 9.9996, 99.95, 12345.5, 12344.5],
        [33.333333333333336, 66.66666666666667, 0.125],
        [1e22, 1e21, 1.5],
        [7.25] * 9,
    ]
    for vals in value_sets:
        T("analyze_distribution", values=vals)
    T("analyze_distribution", values=[1, 2, 3], metric="execution", task="Anything")
    T("analyze_distribution", values=[1, 2, 3], metric="tick")
    T("analyze_distribution", values=[1, 2, 3], metric="foo", task=["x"])
    T("analyze_distribution", values=[1e200, -1e200, 3])
    T("analyze_distribution", values=[1e200, 1e200])
    # 3-sigma outliers at and around the limit, built from the trace size.
    T("analyze_distribution", values=[span % 97 + i * 3.25 for i in range(40)] + [span])
    T("analyze_distribution", values=[(t0 * (i + 1)) % 1009 / 7 for i in range(257)])
    H(findings=[])
    T("analyze_distribution")
    T("analyze_distribution", values=[])
    T("analyze_distribution", values=["x"])
    T("analyze_distribution", metric="execution")
    T("analyze_distribution", task="NoSuchTask[9999]", metric="blocking")
    T("analyze_distribution", task="NoSuchTask[9999]", metric="pi")
    H(findings=[{"title": "one", "text": "4 ms"}])
    T("analyze_distribution", task="NoSuchTask[9999]")
    T("analyze_distribution", values=[None])

    # ---------------------------------------------------------------- 8.
    # analyze_periodicity on caller times: every kind, expected and
    # durations spelling. FAMILIES names preemption (scheduler interference).
    time_sets = [
        [0, 1000, 2000, 3000, 4000],
        [4000, 0, 3000, 1000, 2000, 1000, "2000"],
        [0, 1000, 2000],
        [0, 1000],
        [5],
        [0, 1000, 2000, 3000, 9000],
        [0, 1000, 2100, 2900, 4000, 5050],
        [0, 1000, 2000.5, 3000.25, 4000.125],
        [0, 900, 2100, 2900, 4100, 4900, 6100],
        [0, 100, 1000, 1100, 2000, 2100],
        ["0", " 10 ", "2e1", True, None, "x", [30], "4_0"],
        [-3000, -2000, -1000, 0.0, -0.0],
        [0.1, 0.2, 0.30000000000000004, 0.4],
        [1e15, 1e15 + 2, 1e15 + 4, 1e15 + 8],
        [614219518925.9357, 783721.5825316639, 491716.6882559657, 336562.0208915146, 1.5],
        [i * 1000 + (i * i * 37) % 11 for i in range(300)],
        [i * 250.25 for i in range(101)],
    ]
    for made in (FAMILIES, [{"title": "calm", "text": "nothing"}]):
        H(findings=made)
        for ts in time_sets:
            X("analyze_periodicity", times=ts)
        for exp in (1000, 1100, 1121, 880, 500, 499.99, 2000, 0, -1000, 1e-9, "1000", " 1e3 ", "", None, [], [1200], True,
                    "0x3e8"):
            X("analyze_periodicity", times=[0, 1000, 2000, 3000, 4000], expected=exp)
            X("analyze_periodicity", times=[0, 1000, 2100, 2900, 4000, 5050], expected=exp)
        for durs in ([], [1, 2], [100, 100, 100], [100, 105, 95], [100, 300, 20, 1000], [0, 0, 0], [-1, -2, -3],
                     ["100", "400", " 20 ", None, "x", True], [1e200, 1, 1], ["inf", 1, 2], [1e-200, 2e-200, 9e-200]):
            X("analyze_periodicity", times=[0, 1000, 2000, 3000, 4000], durations=durs)
            X("analyze_periodicity", times=[0, 1000, 2100, 2900, 4000, 5050], durations=durs, expected=1000)
        X("analyze_periodicity", times=[0, 1000, 2000, 3000, 9000], expected=1000)
        X("analyze_periodicity", times=[0, 1000, 2000, 3000, 9000], expected=3000)
        X("analyze_periodicity", times=[0, 1000, 2000, 3000, 4001], expected=2000)
        X("analyze_periodicity", times=[0, 1, 2], source="release", task="NoSuchTask[9999]")
        X("analyze_periodicity", times=[0, 1e200, 2e200])
        X("analyze_periodicity", times=[0, 1, 2], expected=1e200)
        X("analyze_periodicity", times=[0, 1, 2], durations=[1e200, -1e200, 5])
    H(cursors=[1000, 3000])
    X("analyze_periodicity", times=[0, 1000, 2000, 3000, 4000])
    X("analyze_periodicity", times=[1000, 1500, 2000, 2500, 3000, 3000.5, 999.5])
    X("analyze_periodicity", times=[0, 500, 5000])
    H(cursors=[])

    # ---------------------------------------------------------------- 9.
    # investigation_memory: the [ai] setting is the store. Each call loads
    # it (a list replaces the in-memory rows, anything unreadable empties
    # them, other JSON leaves them) and writes the rows back.
    rec1 = {"finding": "Mutex contention on Low[266]", "root_cause": "long critical section", "pattern": "blocking",
            "fix": "shorten the hold"}
    rec2 = {"root_cause": "migration thrash", "fix": "pin the task", "n": 3, "ratio": 1.5, "tags": ["a", {"b": None}],
            "score": 99}
    H(findings=FAMILIES)
    T("investigation_memory")
    S()
    T("investigation_memory", action="recall")
    T("investigation_memory", action="store", record=rec1)
    S()
    T("investigation_memory", action="recall")
    T("investigation_memory", action="save", record=rec2)
    T("investigation_memory", action="ADD", record={"finding": "", "pattern": "preempted interrupt handler"})
    T("investigation_memory", action=" Add ", record={})
    T("investigation_memory", action="store", record={"finding": 0, "fix": 12.5, "pattern": ["waits", "mutex"]})
    T("investigation_memory", action="recall")
    for limit in (1, 2, 3, 0, -1, 100, "2", "2.9", " 3 items", 2.9, "x", None, True, [2], [], {}, "", "-0", 1e3, "1e3"):
        T("investigation_memory", action="recall", limit=limit)
    T("investigation_memory", action="store")
    T("investigation_memory", action="store", record="not a dict")
    T("investigation_memory", action="store", record=["x"])
    T("investigation_memory", action="store", record=None)
    T("investigation_memory", action="forget", record=rec1)
    T("investigation_memory", action="", record=rec1)
    T("investigation_memory", action=None)
    T("investigation_memory", action=0)
    T("investigation_memory", action=["store"], record=rec1)
    S()
    H(findings=[{"title": "Unrelated", "text": "xyzzy"}])
    T("investigation_memory")
    T("investigation_memory", action="save", record={"root_cause": "xyzzy loop"})
    T("investigation_memory", action="save", record={"finding": "kept as given", "fix": "Xyzzy"})
    T("investigation_memory")
    H(findings=[])
    T("investigation_memory")
    T("investigation_memory", action="save", record={"pattern": "stored with no findings"})
    H(findings=[{"title": 0, "text": "zero title"}])
    T("investigation_memory", action="save", record={"pattern": "first finding has no title"})
    H(findings=[{"text": "no title key"}, {"title": "second"}])
    T("investigation_memory", action="save", record={"finding": None, "pattern": "null finding"})
    T("investigation_memory", action="save", record={"finding": [], "pattern": "empty list finding"})
    H(findings=FAMILIES)
    T("investigation_memory")
    # A new process: the rows come back from the setting.
    H(restart=True)
    T("investigation_memory")
    T("investigation_memory", limit=2)
    S()
    # Preset settings.
    preset = [
        {"finding": "Priority inversion", "root_cause": "mutex without inheritance", "fix": "enable inherit", "score": 7},
        "a string row",
        {"pattern": "preempted by interrupt", "seen": 2, "ratio": 0.1, "big": 12345678901234567890, "neg": -1.5e-7,
         "txt": "é ü \u2028 \"q\""},
        7,
        None,
        {"finding": "queue overflow", "fix": "bigger queue", "nested": {"a": [1, 2.0, True, None]}},
        {},
        ["list", "row"],
    ]
    H(settings={"investigation_memory": json.dumps(preset)})
    T("investigation_memory")
    S()
    T("investigation_memory", limit=1)
    T("investigation_memory", action="save", record={"finding": "Tick jitter", "fix": "tickless idle"})
    H(settings={"investigation_memory": json.dumps(preset, ensure_ascii=False, separators=(",", ":"))})
    T("investigation_memory")
    S()
    # Invalid JSON empties the rows; a later save starts from nothing.
    H(settings={"investigation_memory": "{not json"})
    T("investigation_memory")
    S()
    T("investigation_memory", action="save", record={"pattern": "after invalid json: mutex"})
    S()
    T("investigation_memory")
    # Valid JSON that is no list: the in-memory rows stay and overwrite it.
    for text in ('{"finding": "a dict, not a list: mutex"}', "5", '"text"', "null", "true", "1.5"):
        H(settings={"investigation_memory": text})
        T("investigation_memory")
        S()
        T("investigation_memory", action="save", record={"pattern": "kept across " + text[:6]})
        S()
    H(restart=True)
    H(settings={"investigation_memory": '{"still": "no list"}'})
    T("investigation_memory")
    S()
    T("investigation_memory", action="save", record={"pattern": "after a restart and a dict setting"})
    S()
    H(settings={"investigation_memory": "   "})
    T("investigation_memory")
    S()
    H(settings={"investigation_memory": "[]"})
    T("investigation_memory")
    S()
    H(settings={"investigation_memory": ' [ {"finding" : "spaced json, mutex" , "x" : 1.50, "y": 1E2, "z": -0.0} ] '})
    T("investigation_memory")
    S()
    H(settings={"investigation_memory": '[{"finding": "dup", "finding": "preempted wins", "k": 1, "k": 2}]'})
    T("investigation_memory")
    S()
    H(settings={"investigation_memory": "[1, 2, 3]"})
    T("investigation_memory")
    S()
    T("investigation_memory", action="save", record={"pattern": "after non-dict rows"})
    S()
    H(settings={"investigation_memory": '[{"a": 1},]'})
    T("investigation_memory")
    S()
    H(settings={"investigation_memory": ""})
    T("investigation_memory")
    S()
    # What the group leaves in the setting.
    H(settings={"investigation_memory": json.dumps(preset[:1])})
    T("investigation_memory", action="save", record={"finding": "final ünïcödé row", "fix": "é", "n": 1.0, "m": 10 ** 15})

    # --------------------------------------------------------------- 10.
    # Arguments the validator rejects or reshapes.
    # (Cursors before the trace starts: the graph then reads no BTF record.)
    H(findings=FAMILIES, cursors=[0, 1])
    for tool in ("analyze_temporal_causality", "build_task_dependency_graph", "decompose_response_time"):
        for task in (None, 0, 5, 12.5, True, ["Low[266]"], {"a": 1}, "  Low[266]  ", "\tLow\n"):
            T(tool, task=task)
        T(tool, task="Low[266]", extra="ignored")
    H(cursors=[])
    T("rank_root_causes", hypotheses="x", anything=1)
    for w in ("abc", None, [], [5], {}, "", "1e3", " 12 ", "0x10", "1_000", "1__0", "+5", "-5", ".5", "5.", "1e", 0.0, -0.0):
        T("cluster_incidents", window_ns=w)
    for vals in ("1,2,3", 5, {"a": 1}, True, None):
        T("analyze_distribution", values=vals)
    for m in ("latency", "interrupt_latency", "IRQ Latency", "irq", "interrupt", "isr-latency", "timer latency", " Latency ", 0,
              None, 5, ["tick"], "auto ", "AUTO", "pri ority"):
        T("analyze_distribution", metric=m)
        T("analyze_distribution", metric=m, task="Low[266]", values=[1, 2, 3])
    for times in ("0,1,2", 5, {"a": 1}, True, None):
        X("analyze_periodicity", times=times)
        X("analyze_periodicity", times=[0, 1, 2], durations=times)
    for exp in ("abc", "nan", "inf", "-Infinity", "1_000", {"a": 1}, [1, 2], ["x"], ["7"], [[5]], False, " ", "1e999", "0x", "12px"):
        X("analyze_periodicity", times=[0, 1000, 2000, 3000], expected=exp)
    for src in ("ticks", "ISR", " Timer ", "", None, 0, 5, ["tick"], "auto|tick", "release "):
        X("analyze_periodicity", times=[0, 1000, 2000, 3000], source=src)
    for task in (None, 0, 7, ["x"], "  "):
        X("analyze_periodicity", times=[0, 1000, 2000, 3000], task=task)
        T("analyze_distribution", values=[1, 2], task=task)
    H(findings=None)
    T("analyze_temporal_causality")
    T("rank_root_causes")
    return out
