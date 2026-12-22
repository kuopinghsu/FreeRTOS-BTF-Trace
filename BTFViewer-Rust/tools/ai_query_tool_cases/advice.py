"""Steps for the "advice" AI query tools (tools/ai_query_tools_parity.sh):
generate_report, check_budget, optimize, bookmark_finding,
investigation_replay, what_if, optimize_experiment, baseline_score,
recommend_experiments, find_related_findings.

Most steps run on hand-made Analysis Findings (cheap, and they reach the
keyword branches the sample traces do not); a smaller block runs on the
trace's own findings, with and without the Statistics cursor scope.
"""

ALL_PLAN_TOOLS = [
    "investigate", "detect_anomalies", "query_raw_metric", "search_timeline", "correlate_events",
    "find_critical_path", "compare_performance", "trigger_compare", "set_cursors", "zoom_to_range",
    "highlight_task", "open_corridor_inspector", "open_statistics_section", "add_annotation",
    "bookmark_finding", "check_budget", "optimize", "regression_explain", "what_if", "optimize_experiment",
    "analyze_traces", "investigation_replay", "generate_report", "export_report", "explain_finding",
    "interpret_query", "validate_experiment", "manage_hypotheses", "plan_investigation", "suggest_scope",
    "detect_contradictions", "assess_evidence_sufficiency", "cluster_findings", "generate_fingerprint",
    "find_similar_investigations", "regression_localize", "build_causal_chain", "generate_experiment_plan",
    "record_experiment_outcome", "score_investigation", "analyze_temporal_causality",
    "build_task_dependency_graph", "decompose_response_time", "rank_root_causes", "verify_claim",
    "challenge_conclusion", "investigation_memory", "cluster_incidents", "close_investigation",
    "analyze_distribution", "analyze_periodicity", "summarize_investigation_context",
]
REPORT_TYPES = ["executive", "performance", "root_cause", "regression", "optimization", "bug", "ci"]
METRICS = ["priority_inheritance", "execution", "migrations", "blocking", "sync", "findings"]
# What a model may send where a limit is expected.
LIMITS = [None, 0, 1, 2, 3, 5, 12, 13, 20, 21, 40, 41, 1000, -3, 2.9, "3", " 7 ", "abc", "", True, False,
          [4], [], [1, 2], {}, {"a": 1}, "0x10", "1e1", "1_0", "inf", "nan", "-2", 1e30]


def T(tool, **args):
    return {"tool": tool, "args": args}


def H(**host):
    return {"host": host}


def rich_findings(a, b, c, t0):
    """One finding per keyword family the engines look for, on real tasks."""
    return [
        {"id": "thrashing", "severity": "warning", "title": "Excessive core migration",
         "text": f"{a} migrated 90 times; thrash between Core_0 and Core_1 jump:{t0 + 500}",
         "task": a, "inspect": "Core Migrations (per task)",
         "evidence": [{"label": "burst", "time": t0 + 1000}, {"label": "second", "time": t0 + 2500.5}]},
        {"id": "blocking", "severity": "warning", "title": "Off-CPU / scheduling-delay candidates",
         "text": f"{b} blocked on a mutex for 3 ms", "inspect": "Off-CPU Gap",
         "evidence": [{"label": "gap", "time": t0 + 1400}]},
        {"id": "priority_inversion", "severity": "error", "title": "Priority inversion (L/M/H) suspected",
         "text": f"{c} gets an inherit boost while {a} holds the lock", "task": "",
         "evidence": [{"label": "episode", "time": str(t0 + 90000)}, {"label": "no time"}, "odd entry"]},
        {"id": "wcet_anomaly", "severity": "warning",
         "title": "Anomaly: max observed slice far above typical execution",
         "text": f"WCET spike on {b}: 12 ms vs 1 ms typical"},
        {"id": "load_imbalance", "severity": "info", "title": "Core Utilization balance",
         "text": "Load is uneven: Core_0 80%, Core_1 20%", "inspect": "Core Utilization (excl. IDLE/TICK)",
         "task": ""},
        {"id": "deadlines", "severity": "info", "title": "Deadline misses", "text": "2 jobs over budget",
         "task": c, "inspect": " (odd inspect)"},
        {"id": "tick_health", "severity": "info", "title": "Trace Health (TICK) = WARNING",
         "text": "missed ticks estimated", "inspect": "Trace Health (TICK)"},
        {"id": "sync_issues", "severity": "info", "title": "Something else", "text": "nothing special here"},
    ]


def odd_findings(a):
    """Missing, null and non-string fields; bad and duplicate ids."""
    return [
        {},
        {"title": None, "text": None, "severity": None, "id": None, "task": None, "evidence": None,
         "inspect": None},
        {"title": 5, "text": 7.5, "severity": "ERROR", "id": "Bad Id", "task": 7},
        {"title": "dup", "id": "dup", "severity": "critical", "text": "cpu hog", "task": "  "},
        {"title": "dup", "id": "dup", "severity": "Warning", "text": "see jump:1500.5 and JUMP:7"},
        {"title": True, "text": False, "evidence": [], "inspect": "Only Inspect"},
        {"title": "Ünïcode Tâche", "text": "Tâche[3] bloquée — mutex", "id": "ok_id", "severity": "info"},
        {"title": "x" * 60, "text": "balance " + "y" * 300, "id": "a" * 48, "severity": "warning",
         "evidence": [{"time": "abc"}, {"time": None}, {"label": "L", "time": 12.5}, 5, None]},
        {"title": "Core[1] load only", "text": "Core[1] is busy, tick[2] late", "id": "x" * 49},
        {"title": "", "text": "", "id": "", "severity": "", "task": a},
        {"title": "!!! ???", "text": "Core[1] and Core[2]x are busy", "severity": "info"},
        {"title": "glued", "text": "CORE[3]y then tick[2]late", "severity": "info"},
        {"title": "123 go", "text": "starts with a digit", "severity": "info"},
        {"title": "Ж кириллица", "text": "no ascii letters at all: 12 %", "severity": "error"},
    ]


def family_findings(a, b):
    """Each keyword of each engine on its own, with and without a task."""
    words = ["migrat", "thrash", "bounc", "inversion", "mutex", "block", "inherit", "wcet", "spike",
             "execution", "cpu", "load", "balance", "deadline", "budget", "latency", "dispatch", "l/m/h",
             "tick", "missed", "imbalance", "plain"]
    out = []
    for i, w in enumerate(words):
        f = {"severity": ["info", "warning", "error"][i % 3], "title": f"Family {w}", "text": f"shows {w}ing"}
        if i % 2:
            f["task"] = a if i % 4 == 1 else b
        if i % 5 == 0:
            f["text"] += f" on {b}"
        out.append(f)
    return out


def generate_report_steps(ids):
    s = [T("generate_report")]
    s += [T("generate_report", report_type=r) for r in REPORT_TYPES]
    s += [T("generate_report", report_type=r) for r in
          ["Root-Cause", "root cause", "ROOT_CAUSE", " CI ", "", "unknown", None, 5, ["bug"], {"a": 1}, "-", "bug "]]
    s += [T("generate_report", report_type="root_cause", finding_id=f) for f in ids]
    s += [T("generate_report", finding_id=f) for f in
          ["", "1", "2", "0", "999", " 3 ", "-1", "1.0", "core", "CORE", "zzz-unknown", " blocking ", "BLOCKING",
           "dup", "dup_2", "finding", "finding_2", "ok_id", "true", "5", 2, 0, None, ["thrashing"],
           {"id": "blocking"}, True, "Family mutex", "family", "a" * 48, "xxxx"]]
    return s


def check_budget_steps(a, b):
    base = a.split("[")[0]
    rows = [
        {"task": a, "wcet_us": 150, "response_us": 99.5, "deadline_us": "200", "exec_max_us": 80,
         "blocking_max_us": 0},
        {"task": b, "wcet_us": "abc", "response_us": None, "deadline_us": [1], "exec_max_us": True,
         "blocking_max_us": {"x": 1}},
        {"task": "", "wcet_us": 1},
        {"wcet_us": 1},
        {"task": "  ", "wcet_us": 1},
        {"task": 7, "wcet_us": 1e21, "response_us": 1e-7, "deadline_us": -5, "exec_max_us": 123456789,
         "blocking_max_us": 0.1 + 0.2},
        {"task": "Tâche[1][2]", "wcet_us": "nan", "response_us": "inf", "deadline_us": "-inf",
         "exec_max_us": " 12.5 ", "blocking_max_us": "1_000"},
        {"task": a, "wcet_us": 100.04},
        {"task": "NoMetrics[3]"},
    ]
    budgets = {
        a: {"wcet_us": 100, "response_us": 99.5, "deadline_us": 0, "exec_us": 79, "blocking_us": 5},
        base: {"wcet_us": 1},
        b: {"wcet_us": 5, "exec_max_us": 0.5, "exec_us": 100, "blocking_max_us": "abc", "deadline_us": None},
        "7": {"wcet_us": "1e20", "response_us": -1, "deadline_us": 5, "exec_max_us": 123456788.5,
              "blocking_us": 0.3},
        "Tâche": {"wcet_us": 5, "response_us": 5, "deadline_us": 5, "exec_us": 12.5, "blocking_us": 1000},
    }
    s = [
        T("check_budget"),
        T("check_budget", tasks=None, budgets=None),
        T("check_budget", tasks=[], budgets={}),
        T("check_budget", tasks="CS[7]"),
        T("check_budget", tasks=5),
        T("check_budget", tasks={"task": a}),
        T("check_budget", budgets=[1]),
        T("check_budget", budgets="x"),
        T("check_budget", budgets=5, tasks="x"),
        T("check_budget", budgets=0),
        T("check_budget", budgets=False),
        T("check_budget", tasks=rows),
        T("check_budget", tasks=rows, budgets={}),
        T("check_budget", tasks=rows, budgets=budgets),
        T("check_budget", tasks=rows[:1], budgets={base: {"wcet_us": 149, "exec_max_us": 80}}),
        T("check_budget", tasks=rows[:1], budgets={a: {}, base: {"wcet_us": 150}}),
        T("check_budget", tasks=rows[:1], budgets={a: 0, base: {"wcet_us": 151}}),
        T("check_budget", tasks=rows[:1], budgets={a: None}),
        T("check_budget", tasks=rows[:1], budgets={a: []}),
        T("check_budget", tasks=rows[:1], budgets={a: ""}),
        T("check_budget", tasks=rows[:1], budgets={"other": {"wcet_us": 1}}),
        T("check_budget", tasks=["x", 5, None, [1], rows[0], rows[0]], budgets=budgets),
        T("check_budget", tasks=[{"task": a, "wcet_us": 1}, {"task": b, "wcet_us": 2}],
          budgets={a: {"wcet_us": 1}, b: {"wcet_us": 1}}),
        T("check_budget", budgets=budgets),
        T("check_budget", budgets={a: {"wcet_us": 1}, b: {"wcet_us": 1}}),
    ]
    # A truthy budget entry that is not an object raises in Python.
    for bad in [5, 1.5, True, "wcet_us", "x", [1], ["wcet_us"], -1]:
        s.append(T("check_budget", tasks=rows[:1], budgets={a: bad}))
        s.append(T("check_budget", tasks=[{"task": a}], budgets={base: bad}))
    s.append(T("check_budget", tasks=[{"task": "Free[1]", "wcet_us": 1}, {"task": a}], budgets={a: 5}))
    # Limits float() rejects, and limits that are not finite or not positive.
    for lims in [
        {"wcet_us": "abc", "response_us": [1], "deadline_us": {"x": 1}, "exec_max_us": "", "blocking_us": "1_0"},
        {"wcet_us": True, "response_us": " 50 ", "deadline_us": "1e2", "exec_us": False, "blocking_max_us": -0.0},
        {"wcet_us": "inf", "response_us": "nan", "deadline_us": "-inf", "exec_max_us": None, "exec_us": 1,
         "blocking_us": "Infinity"},
        {"wcet_us": 149.99999, "response_us": 99.5000001, "deadline_us": 200.0, "exec_us": 1e-3,
         "blocking_max_us": 1e300},
        {"wcet_us": 0.07, "response_us": 3, "deadline_us": 7, "exec_max_us": 0.3, "blocking_us": 1e-9},
    ]:
        s.append(T("check_budget", tasks=rows[:1], budgets={a: lims}))
        s.append(T("check_budget", tasks=[rows[5]], budgets={"7": lims}))
    s.append(T("check_budget", budgets={a: 5, b: "x", "7": [1], "Tâche[3]": True}))
    return s


def bookmark_steps(t0):
    s = [T("bookmark_finding")]
    for kind in ["root_cause", "evidence", "correlated", "reference", "root", "cause", "rca", "corr",
                 "related", "ok", "normal", "ref", "Root-Cause", "root cause", " EVIDENCE ", "", None, "bogus",
                 5, ["evidence"], "root__cause", "normal reference"]:
        s.append(T("bookmark_finding", time=t0 + 100, kind=kind, note=f"kind {kind}"))
    for time in [t0 + 7, t0 + 7.9, -5.7, 0, "0", -0.0, str(t0 + 9), f" {t0 + 9}.75 ", [t0 + 11], "2e3", 9e18,
                 None, "abc", "", True, [1, 2], [], {}, "nan", "inf", "-inf", "1e400", "Infinity", [["5"]],
                 "1_000"]:
        s.append(T("bookmark_finding", time=time, kind="evidence", note="t"))
    for note in ["", None, "  padded  ", 5, 0, ["a", "b"], {"k": 1}, "é" * 300, "n" * 239 + " tail",
                 "a" * 215 + "   " + "b" * 40, "multi\nline\tnote", "🔴 emoji"]:
        s.append(T("bookmark_finding", time=t0 + 200, kind="correlated", note=note))
    # The same bookmark again, then the same time with another kind / note.
    s += [
        T("bookmark_finding", time=t0 + 300, kind="root_cause", note="held"),
        T("bookmark_finding", time=t0 + 300, kind="rca", note=" held "),
        T("bookmark_finding", time=t0 + 300.9, kind="root-cause", note="held"),
        T("bookmark_finding", time=t0 + 300, kind="evidence", note="held"),
        T("bookmark_finding", time=t0 + 300, kind="root_cause", note="held longer"),
        T("bookmark_finding", time=t0 + 300, kind="root_cause"),
        T("bookmark_finding", time=t0 + 300, kind="root_cause", note=""),
        H(annotations=[[t0 + 400, "🟠 Important evidence: preset"], [t0 + 401, "plain"],
                       [t0 + 402, "🟢 Normal reference"]]),
        T("bookmark_finding", time=t0 + 400, kind="evidence", note="preset"),
        T("bookmark_finding", time=t0 + 400, kind="evidence", note="Preset"),
        T("bookmark_finding", time=t0 + 401, kind="evidence", note="plain"),
        T("bookmark_finding", time=t0 + 402, kind="ok"),
        T("bookmark_finding", time=t0 + 402.5, kind="reference", note=None),
        H(annotations=[]),
        T("bookmark_finding", time=t0 + 400, kind="evidence", note="preset"),
        T("bookmark_finding", time=t0 + 400, kind="evidence", note="preset"),
    ]
    return s


def replay_steps(ids, t0):
    s = [
        T("investigation_replay"),
        T("investigation_replay", finding_id="", conclusion="", tools_run=[], evidence_times=[]),
        T("investigation_replay", conclusion="  Mutex hold is the root cause.  "),
        T("investigation_replay", conclusion=5, finding_id=1),
        T("investigation_replay", conclusion=["a"], finding_id=["blocking"]),
        T("investigation_replay", tools_run=ALL_PLAN_TOOLS),
        T("investigation_replay", tools_run=["investigate"]),
        T("investigation_replay", tools_run=["what_if", "generate_report"]),
        T("investigation_replay", tools_run=["set_cursors", "bookmark_finding", "unknown_tool", "Investigate"]),
        T("investigation_replay", tools_run=[5, True, 0, "", None, "investigate", " investigate ", ["a"],
                                              {"k": 1}, 2.5, False]),
        T("investigation_replay", tools_run="investigate"),
        T("investigation_replay", tools_run=5),
        T("investigation_replay", tools_run={"a": 1}),
        T("investigation_replay", tools_run={}),
        T("investigation_replay", tools_run=0),
        T("investigation_replay", tools_run=None, evidence_times=None),
        T("investigation_replay", evidence_times="x"),
        T("investigation_replay", evidence_times=7),
        T("investigation_replay", evidence_times={"t": 1}),
        T("investigation_replay", evidence_times=0),
        T("investigation_replay", evidence_times=[t0 + 1, "2.5", [3], "abc", None, True, [1, 2], {"a": 1},
                                                   "nan", " 4 ", -1.5, 1e21, "1_0"]),
        T("investigation_replay", evidence_times=[t0 + i * 10 for i in range(25)], tools_run=["zoom_to_range"]),
        T("investigation_replay", evidence_times=[t0 + i for i in range(8)]),
        T("investigation_replay", evidence_times=[t0 + i + 0.5 for i in range(9)]),
    ]
    for f in list(ids) + ["1", "999", "zzz-unknown", "core", "dup", "finding", " 2 "]:
        s.append(T("investigation_replay", finding_id=f, tools_run=["detect_anomalies", "verify_claim"],
                   evidence_times=[t0 + 5], conclusion="c"))
    return s


def what_if_changes(a, b):
    """Every phrasing family of parse_what_if_change / estimate_what_if."""
    return [
        f"pin {a} to Core_1", f"pin {a} to core 0", f"Pin {a} to CORE-0", f"pin {a} to core_ 1",
        f"pin {a} c1", f"bind {a} to 0", f"stick {a} on 1", f"set affinity of {a}", f"pin {a}",
        f"pin {a} to core 99", f"pin {a} to core1x", f"pin {a} to 3]", f"pin {a} to [3", f"pin {a} to x3",
        f"pin {a} to preferred core", "pin to core 1", "pin", "pinning 2 tasks", "bind c0", "affinity 12 7",
        f"pin {a} and {b} to core 1", f"pin {b} to scores 1", "spin lock 1",
        f"raise priority of {a}", f"lower priority of {a}", f"increase the priority for {b}",
        f"decrease {a} priority", f"boost priority {a}", f"priority of {a} up", f"priority of {a} down",
        f"regroup priority of {a}", f"priority {a}", f"higher priority than {b}", f"reduce priority {a}",
        f"prioritize {a} lower", "PRIORITY UP",
        f"reduce mutex contention 30% for {a}", f"reduce mutex contention for {a}", f"shorten lock hold of {a}",
        f"critical section 99.9% shorter in {a}", f"contention 0% {a}", f"contention 12.5 % {a}",
        f"contention 4.9% {a}", f"contention 5% {a}", f"contention 95% {a}", f"contention 100% {a}",
        f"lock {a} 1.2.3%", f"mutex 50 percent {a}", f"mutex .5% {a}", "unlock 33%",
        f"reduce migrations for {a}", f"stop {a} migrating", "fewer migrations", f"migration cap for {b}",
        f"make {a} faster", f"move {a} to another core", "double the tick rate", f"shrink stack of {b}",
        f"give {a} more cpu", "x",
        # digits Python's \d and int() accept, and long core numbers
        f"pin {a} to core \u0661", f"pin {a} to core \uff12", f"pin {a} to c\u0663", f"pin {a} to core 007",
        f"pin {a} to core 9223372036854775807", f"pin {a} to \u0969", f"pin {a} to core \u00b2",
        f"contention \u0665\u0660% {a}", f"mutex \u0661.\u0665% {a}", f"PIN {a.upper()} TO CORE 1",
        f"pin\t{a}\nto\u00a0core\u2003 1", f"pin {a} to core-1", f"pin {a} to core__1", f"pin {a} to core_-1",
    ]


def what_if_steps(a, b, tasks):
    bare = a.split("[")[0]
    s = [
        T("what_if"),
        T("what_if", change="", task=""),
        T("what_if", change="   ", task="  "),
        T("what_if", change=None, task=None, task_id=None, task_name_or_id=None),
        T("what_if", task=a),
        T("what_if", task_id=a),
        T("what_if", task_name_or_id=a),
        T("what_if", task="", task_id="", task_name_or_id=b),
        T("what_if", task=0, task_id=b, task_name_or_id=a),
        T("what_if", task=" ", task_id=b),
        T("what_if", task=[a]),
        T("what_if", task={"name": a}),
        T("what_if", task=5),
        T("what_if", change=5),
        T("what_if", change=["pin", a]),
        T("what_if", change={"pin": a}),
        T("what_if", change=True, task=True),
    ]
    for ch in what_if_changes(a, b):
        s.append(T("what_if", change=ch))
    for ch in what_if_changes(a, b)[::3]:
        s.append(T("what_if", change=ch, task=b))
    # Task spellings: display name, bare name, lower / upper case, id, with a
    # core suffix, unknown, and names that carry an estimate keyword.
    for task in [a, bare, a.lower(), a.upper(), bare.lower(), a.split("[")[-1].rstrip("]"), f"{a} (Core 0)",
                 f"  {a}  ", "Nope[99]", "nope", "99999", "Locker[1]", "Priority_T[2]", "Migrator[3]",
                 "Pinball[4]", "Core_Task[5]", "Bindweed[6]", "C7[8]", tasks[-1], tasks[len(tasks) // 2]]:
        s.append(T("what_if", task=task))
        s.append(T("what_if", task=task, change="reduce lock contention 25%"))
        s.append(T("what_if", task=task, change="tune it"))
    s += [
        T("what_if", task="Locker[1]", change="raise priority"),
        T("what_if", task="Nope[99]", change="reduce migrations"),
        T("what_if", task="Nope[99]", change="pin it"),
        T("what_if", task="Nope[99]", change="pin it to core 0"),
        T("what_if", change="pin Nope[99] somewhere"),
        T("what_if", change=f"tune {a.lower()}"),
        T("what_if", change="tune Core[1] not a task"),
    ]
    return s


def optimize_experiment_steps(a, b, tasks):
    bare = a.split("[")[0]
    s = [T("optimize_experiment")]
    s += [T("optimize_experiment", limit=lim) for lim in LIMITS]
    s += [T("optimize_experiment", task=a, limit=lim) for lim in [1, 2, 3, 4, 5, 6, 12]]
    for task in [a, b, bare, a.lower(), "Nope[99]", "  ", 5, [a], tasks[-1], tasks[len(tasks) // 2],
                 f"{a} (Core 1)"]:
        s.append(T("optimize_experiment", task=task, limit=12))
    # Names that turn a candidate's change text into another kind of action.
    for task in ["Spinner[3]", "Blocker[2]", "Sticky[1]", "Bindweed[6]", "Migrator[3]", "Critical_T[9]",
                 "Priority_T[2]", "Pin_50_T[4]", "Up_T[1]", "C7[8]"]:
        s.append(T("optimize_experiment", task=task, limit=12))
    return s


def baseline_profile(labels):
    """A stored profile around a few real task labels."""
    tasks = {}
    for i, lab in enumerate(labels):
        tasks[lab] = {
            "wcet_us": {"n": 4 + i, "mean": 0.0, "m2": 3.0 + i},
            "blocking_us": {"n": 2, "mean": 1.0, "m2": 0.0},
            "migrations": {"n": 1, "mean": 5.0, "m2": 9.0},
        }
    return {"version": 1, "samples": 4, "tasks": tasks}


def baseline_steps(a, b, label_a, label_b):
    snap = {"tasks": {
        "A": {"wcet_us": 20, "blocking_us": 9.5, "migrations": 3, "response_us": "7"},
        " B ": {"wcet_us": -30, "blocking_us": None, "migrations": "x", "response_us": [1]},
        "C": {"wcet_us": 10.0, "other": 1},
        "D": "not a dict",
        "E": {},
        "F": {"wcet_us": True, "migrations": 1e9},
        "G": {"wcet_us": 13.000001, "blocking_us": 12.999},
    }}
    prof = {"tasks": {
        "A": {"wcet_us": {"n": 5, "mean": 10.0, "m2": 16.0}, "blocking_us": {"n": 2, "mean": 9.5, "m2": 0.0},
              "migrations": {"n": 1, "mean": 0, "m2": 0}, "response_us": {"n": "3", "mean": "6.5", "m2": "0.5"}},
        "B": {"wcet_us": {"n": 2.9, "mean": 0, "m2": 25}},
        "C": {"wcet_us": "not a stat"},
        "D": {"wcet_us": {"n": 9, "mean": 1, "m2": 1}},
        "F": {"wcet_us": {"n": 3}, "migrations": {"n": True, "mean": 1, "m2": 1}},
        "G": {"wcet_us": {"n": 10, "mean": 10.0, "m2": 9.0}, "blocking_us": {"n": 10, "m2": 9.0, "mean": 16.0}},
        "H": 5,
    }}
    s = [
        T("baseline_score"),
        T("baseline_score", task=a),
        T("baseline_score", task=a.split("[")[0]),
        T("baseline_score", task=label_a),
        T("baseline_score", task=f"  {label_b}  "),
        T("baseline_score", task="Nope[99]"),
        T("baseline_score", task=5),
        T("baseline_score", baseline=[1]),
        T("baseline_score", baseline="x"),
        T("baseline_score", snapshot=5),
        T("baseline_score", snapshot=[{"tasks": {}}]),
        T("baseline_score", baseline=None, snapshot=None, task=None),
        T("baseline_score", baseline={}, snapshot={}),
        T("baseline_score", snapshot=snap),
        T("baseline_score", snapshot=snap, baseline=prof),
        T("baseline_score", snapshot=snap, baseline=prof, task="A"),
        T("baseline_score", snapshot=snap, baseline=prof, task="B"),
        T("baseline_score", snapshot=snap, baseline=prof, task=" B "),
        T("baseline_score", snapshot=snap, baseline=prof, task="D"),
        T("baseline_score", snapshot=snap, baseline=prof, task="Z"),
        T("baseline_score", snapshot={"tasks": [1]}, baseline=prof),
        T("baseline_score", snapshot={"tasks": [1]}, baseline=prof, task="A"),
        T("baseline_score", snapshot={"other": 1}, baseline={"tasks": [1]}),
        T("baseline_score", snapshot=snap, baseline={"tasks": "x"}),
        T("baseline_score", snapshot=snap, baseline={"tasks": {}}),
        T("baseline_score", snapshot=snap, baseline={"tasks": {"Q": {}}}),
        T("baseline_score", baseline=prof),
        T("baseline_score", baseline=baseline_profile([label_a, label_b])),
        T("baseline_score", baseline=baseline_profile([label_a, label_b]), task=label_a),
    ]
    # Statistics Python's int() / float() / round() reject.
    one = {"tasks": {"A": {"wcet_us": 1}}}
    for stat in [{"n": "abc"}, {"n": None}, {"n": [2]}, {"n": {"v": 2}}, {"n": "3.5"}, {"n": " 2 "},
                 {"n": "1_0", "mean": 2, "m2": 9}, {"n": 3, "mean": None}, {"n": 3, "mean": "abc"},
                 {"n": 3, "mean": [1]}, {"n": 3, "m2": "x"}, {"n": 3, "m2": None}, {"n": 3, "m2": {}},
                 {"n": 3, "m2": -8}, {"n": 3, "m2": -0.0}, {"n": 3, "mean": " a'b "},
                 {"n": 2, "mean": 1, "m2": 1e-30}, {"n": 2, "mean": 1, "m2": 2e-18}, {"n": 1, "mean": None},
                 {"n": 0}, {"n": -5, "mean": "x"}, {"n": False, "mean": "x"}, {"mean": "x", "m2": "y"},
                 {"n": 4, "mean": 1.23456789, "m2": 0.333333333}, {"n": 2, "mean": 1e300, "m2": 1e300},
                 {"n": 1e3, "mean": -1, "m2": 1}, {"n": 3, "mean": -0.0, "m2": 4},
                 {"n": 3, "mean": 1.00001, "m2": 200}, {"n": 5, "mean": 1, "m2": 0},
                 {"n": 2, "mean": 0.99999, "m2": 1e-17}, {"n": 2, "mean": 1, "m2": 1e-18},
                 {"n": 3, "mean": -0.00001, "m2": 0.000000002}, {"n": "007", "mean": "1e0", "m2": " 4 "},
                 {"n": 2, "mean": 12345.678949999, "m2": 0.25}, {"n": 9007199254740993, "mean": 0, "m2": 1}]:
        s.append(T("baseline_score", snapshot=one, baseline={"tasks": {"A": {"wcet_us": stat}}}))
    # Several flagged rows sort by |z|, ties in snapshot order.
    many_s = {"tasks": {k: {"wcet_us": v, "migrations": v} for k, v in
                        [("t1", 5), ("t2", -9), ("t3", 9), ("t4", 2), ("t5", 3), ("t6", -3)]}}
    many_p = {"tasks": {k: {"wcet_us": {"n": 2, "mean": 0, "m2": 1}, "migrations": {"n": 5, "mean": 0, "m2": 4}}
                        for k in ["t1", "t2", "t3", "t4", "t5", "t6"]}}
    s.append(T("baseline_score", snapshot=many_s, baseline=many_p))
    s.append(T("baseline_score", snapshot=many_s, baseline=many_p, task="t2"))
    return s


def baseline_store_steps(a, label_a, label_b):
    """The stored `[ai] baseline_profile`: unset, valid, not an object, not JSON."""
    import json

    snap = {"tasks": {label_a: {"wcet_us": 50, "blocking_us": 1, "migrations": 5}}}
    prof = baseline_profile([label_a, label_b])
    return [
        H(settings={"baseline_profile": json.dumps(prof, ensure_ascii=True)}),
        T("baseline_score"),
        T("baseline_score", task=a),
        T("baseline_score", task=label_a),
        T("baseline_score", snapshot=snap),
        T("baseline_score", snapshot=snap, baseline={}),
        T("baseline_score", snapshot=snap, baseline={"tasks": {}}),
        # The profile is a setting: a new process still has it.
        H(restart=True),
        T("baseline_score", snapshot=snap),
        T("baseline_score", snapshot=snap, baseline=[1]),
        H(settings={"baseline_profile": "[1, 2]"}),
        T("baseline_score", snapshot=snap),
        H(settings={"baseline_profile": "{not json"}),
        T("baseline_score", snapshot=snap),
        H(settings={"baseline_profile": "5"}),
        T("baseline_score", snapshot=snap),
        H(settings={"baseline_profile": "  " + json.dumps(
            {"tasks": {label_a: {"wcet_us": {"n": 2, "mean": 1, "m2": 2}}}}) + "\n"}),
        T("baseline_score", snapshot=snap),
        T("baseline_score"),
        H(settings={"baseline_profile": '{"tasks": {"A": {"wcet_us": {"n": "abc"}}}}'}),
        T("baseline_score", snapshot={"tasks": {"A": {"wcet_us": 1}}}),
    ] + [
        step
        # JSON texts both readers must take, or refuse, alike.
        for text in [
            '{"tasks": {"\\u0041": {"wcet_us": {"n": 2.0, "mean": 1.0e0, "m2": 2E+0}}}}',
            '{"tasks": {"A": {"wcet_us": {"n": 3, "mean": -0, "m2": 0.5}, "wcet_us ": 1}}}',
            '{"tasks": {"A": {"wcet_us": {"n": 3, "mean": 0.1, "m2": 0.30000000000000004}}}}',
            '{"tasks": {"A": {"wcet_us": {"n": 3, "mean": 1, "m2": 1}}, "A": {"wcet_us": {"n": 9, "mean": 5, "m2": 8}}}}',
            '{"tasks": {"A": {"wcet_us": {"n": 3, "mean": 1, "m2": 1,}}}}',
            "{'tasks': {}}", "null", "true", '"text"', "{}", "[]", "0", " ", "\ufeff{}", '{"tasks": null}',
            '{"tasks": {"A": null}}', '{"tasks": {"A": {"wcet_us": null}}}', '{"tasks": {"A": {"wcet_us": []}}}',
            '{"tasks": {"A": {"wcet_us": {"n": 4, "mean": 1}}}} trailing',
        ]
        for step in (H(settings={"baseline_profile": text}),
                     T("baseline_score", snapshot={"tasks": {"A": {"wcet_us": 1, "migrations": 2}}}))
    ] + [
        H(settings={"baseline_profile": ""}),
        T("baseline_score", snapshot=snap),
    ]


def recommend_steps(ids, a, b):
    s = [T("recommend_experiments")]
    s += [T("recommend_experiments", limit=lim) for lim in LIMITS]
    for f in list(ids) + ["1", "2", "999", "zzz-unknown", "core", "dup", "finding", "ok_id", "family", "true"]:
        s.append(T("recommend_experiments", finding_id=f))
        s.append(T("recommend_experiments", finding_id=f, limit=1))
        s.append(T("recommend_experiments", finding_id=f, task="Fallback[1]", limit=20))
    for task in [a, a.lower(), a.upper(), f"  {a}  ", b, a.split("[")[0], "Nope[99]", "7", 7, "Tâche[3]",
                 "tâche[3]", "Core[1]", ["x"]]:
        s.append(T("recommend_experiments", task=task))
        s.append(T("recommend_experiments", task=task, limit=20))
        s.append(T("recommend_experiments", task=task, finding_id="zzz-unknown", limit=2))
    return s


def related_steps(ids, a, b, t0):
    s = [T("find_related_findings")]
    s += [T("find_related_findings", limit=lim, finding_id="1") for lim in LIMITS]
    s += [T("find_related_findings", metric=m) for m in METRICS + ["SYNC", " Blocking ", "priority", "x", 5,
                                                                    None, ["sync"]]]
    for f in list(ids) + ["1", "2", "3", "999", "zzz-unknown", "core", "dup", "dup_2", "finding", "ok_id",
                          "true"]:
        s.append(T("find_related_findings", finding_id=f))
        for m in ["migrations", "blocking"]:
            s.append(T("find_related_findings", finding_id=f, metric=m, limit=3))
        s.append(T("find_related_findings", finding_id=f, task=a))
        s.append(T("find_related_findings", finding_id=f, window=1000))
    for task in [a, a.lower(), f" {a} ", b, a.split("[")[0], "Nope[99]", "7", 7, "Tâche[3]", "TÂCHE[3]"]:
        s.append(T("find_related_findings", task=task))
        s.append(T("find_related_findings", task=task, finding_id="1", metric="sync"))
    for w in [None, 0, -5, 1, 399, 400, 401, 1500, 1500.5, 1e9, "1000", " 2e3 ", "abc", "", "  ", True, False,
              [], [600], [1, 2], {}, "0x10", "1_0", "inf", "nan", -0.0]:
        s.append(T("find_related_findings", finding_id="1", window=w))
        s.append(T("find_related_findings", finding_id="2", window=w, limit=2))
    s.append(T("find_related_findings", finding_id="3", window=1e12, metric="priority_inheritance", task=a))
    return s


def own_findings_steps(info, a, b, ids, big):
    """The trace's own Analysis Findings, unscoped then cursor-scoped."""
    t0, span = info["t0"], info["span"]
    some = ids[:3] if big else ids
    s = [
        T("generate_report"),
        T("generate_report", report_type="root_cause"),
        T("generate_report", report_type="executive", finding_id=ids[-1] if ids else ""),
        T("generate_report", finding_id="2"),
        T("generate_report", finding_id="core"),
        T("check_budget"),
        T("check_budget", budgets={a: {"wcet_us": 1}}),
        T("optimize"),
        T("optimize", limit=20),
        T("optimize", limit=2),
        T("investigation_replay"),
        T("investigation_replay", finding_id=ids[0] if ids else "", tools_run=["investigate", "optimize"],
          evidence_times=[t0 + 10, t0 + 20.5], conclusion=" done "),
        T("what_if", task=a),
        T("what_if", change=f"pin {a} to core 0"),
        T("what_if", change=f"raise priority of {b}"),
        T("what_if", change="make it faster"),
        T("optimize_experiment"),
        T("optimize_experiment", task=a, limit=12),
        T("baseline_score"),
        T("baseline_score", task=a),
        T("recommend_experiments"),
        T("recommend_experiments", limit=20),
        T("recommend_experiments", task=a),
        T("find_related_findings"),
        T("find_related_findings", task=a),
        T("find_related_findings", metric="blocking"),
    ]
    for f in some:
        s += [
            T("generate_report", report_type="bug", finding_id=f),
            T("recommend_experiments", finding_id=f),
            T("find_related_findings", finding_id=f, metric="migrations"),
            T("find_related_findings", finding_id=f, window=span),
            T("investigation_replay", finding_id=f),
        ]
    s += [
        H(cursors=[t0 + span // 4, t0 + span // 2], scope_to_cursors=True),
        T("generate_report", report_type="performance"),
        T("check_budget"),
        T("optimize", limit=20),
        T("what_if", task=a),
        T("what_if", change=f"reduce mutex contention 40% for {b}"),
        T("optimize_experiment"),
        T("optimize_experiment", task=b, limit=12),
        T("baseline_score"),
        T("recommend_experiments", limit=20),
        T("find_related_findings", finding_id="1", metric="execution"),
        T("investigation_replay"),
        H(scope_to_cursors=False),
        T("what_if", task=a),
        T("optimize_experiment", task=a),
        H(cursors=[]),
    ]
    return s


def scope_steps(info, a, b):
    """Statistics cursor scope shapes, on hand-made findings."""
    t0, t1, span = info["t0"], info["t1"], info["span"]
    probes = [
        T("what_if", task=a),
        T("what_if", change=f"reduce migrations for {b}"),
        T("what_if", change=f"reduce mutex contention 10% for {a}"),
        T("what_if", change=f"pin {b} to core 0"),
        T("optimize_experiment", task=a, limit=12),
        T("optimize_experiment"),
        T("baseline_score", task=a),
    ]
    s = []
    for cursors in [
        [t0 + span // 4, t0 + span // 2],
        [t0 + span // 2, t0 + span // 4, t0 + span // 3],
        [t0, t1],
        [t0 - 1000, t1 + 1000],
        [t0 + span // 2, t0 + span // 2 + 1],
        [t1 + 10, t1 + 5000],
        [t0 + 5],
        [t0 + 7, t0 + 7],
        [],
    ]:
        s.append(H(cursors=cursors, scope_to_cursors=True))
        s += probes
    s.append(H(cursors=[t0 + span // 8, t0 + span // 6], scope_to_cursors=False))
    s += probes[:3]
    s.append(H(cursors=[]))
    return s


def steps(info):
    tasks = info["tasks"]
    if len(tasks) < 3:
        return [T("generate_report"), T("check_budget"), T("optimize"), T("investigation_replay"),
                T("what_if", change="pin X[1] to core 0"), T("optimize_experiment"), T("baseline_score"),
                T("recommend_experiments"), T("find_related_findings")]
    trace = info["trace"]
    a, b, c = tasks[0], tasks[1], tasks[2]
    label_a = trace.task_repr.get(info["task_mks"][0], a)
    label_b = trace.task_repr.get(info["task_mks"][1], b)
    t0 = info["t0"]
    ids = [str(f.get("id") or "") for f in info["findings"]]
    big = len(tasks) > 200 or len(info["cores"]) > 8

    rich = rich_findings(a, b, c, t0)
    rich_ids = [f["id"] for f in rich]
    s = own_findings_steps(info, a, b, ids, big)

    # ---- hand-made findings: one of each keyword family, on real tasks
    s.append(H(findings=rich))
    s += generate_report_steps(rich_ids)
    s += check_budget_steps(a, b)
    s += [T("optimize", limit=lim) for lim in LIMITS]
    s += bookmark_steps(t0)
    s += replay_steps(rich_ids, t0)
    s += what_if_steps(a, b, tasks)
    s += optimize_experiment_steps(a, b, tasks)
    s += baseline_steps(a, b, label_a, label_b)
    s += baseline_store_steps(a, label_a, label_b)
    s += recommend_steps(rich_ids, a, b)
    s += related_steps(rich_ids, a, b, t0)
    s += scope_steps(info, a, b)

    # ---- no findings at all
    s.append(H(findings=[]))
    s += [
        T("generate_report"), T("generate_report", report_type="ci", finding_id="1"),
        T("check_budget"), T("check_budget", budgets={a: 5}), T("check_budget", tasks=[{"task": a, "wcet_us": 3}]),
        T("optimize"), T("optimize", limit=20),
        T("investigation_replay"), T("investigation_replay", finding_id="x", tools_run=["investigate"]),
        T("what_if", task=a), T("what_if", change="make it faster"), T("what_if", change="pin to core 0"),
        T("optimize_experiment"), T("optimize_experiment", task=a), T("optimize_experiment", task="Nope[99]"),
        T("baseline_score"), T("baseline_score", task=a),
        T("recommend_experiments"), T("recommend_experiments", finding_id="1", task=a),
        T("find_related_findings"), T("find_related_findings", finding_id="1", task=a, metric="sync", window=5),
    ]

    # ---- odd fields
    odd = odd_findings(a)
    s.append(H(findings=odd))
    s += generate_report_steps(["dup", "dup_2", "finding", "ok_id", "true", "a" * 48])
    s += [T("check_budget"), T("check_budget", budgets={"7": {"wcet_us": 1}}), T("check_budget", budgets={"7": 5})]
    s += [T("optimize", limit=lim) for lim in [1, 3, 5, 20]]
    s += replay_steps(["dup", "ok_id"], t0)[-9:]
    s += [T("what_if", task=a), T("what_if", change="tune it"), T("what_if", change="pin it")]
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize_experiment", task=a, limit=12)]
    s += [T("baseline_score"), T("baseline_score", task="7"), T("baseline_score", task=a)]
    s += recommend_steps(["dup", "dup_2", "ok_id"], a, b)
    s += related_steps(["dup", "dup_2", "ok_id", "finding", "finding_2", "finding_3"], a, b, t0)

    # ---- every keyword on its own
    fam = family_findings(a, b)
    s.append(H(findings=fam))
    s += [T("generate_report", report_type="root_cause", finding_id=str(i + 1)) for i in range(len(fam))]
    s += [T("optimize", limit=lim) for lim in [1, 7, 20]]
    s += [T("check_budget"), T("check_budget", budgets={a: {"wcet_us": 1}})]
    s += [T("recommend_experiments", finding_id=str(i + 1), limit=20) for i in range(len(fam))]
    s += [T("recommend_experiments", limit=lim) for lim in [1, 2, 3, 4, 6, 9, 20]]
    s += [T("recommend_experiments", task=b, limit=20), T("recommend_experiments", task="Nope[9]", limit=20)]
    s += [T("find_related_findings", finding_id=str(i + 1), metric=METRICS[i % 6]) for i in range(len(fam))]
    s += [T("find_related_findings", metric=m, limit=40) for m in METRICS]
    s += [T("find_related_findings", task=a, limit=40), T("find_related_findings", task=b, metric="execution")]
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("baseline_score")]
    s += [T("investigation_replay", finding_id="family l/m/h"), T("what_if", change="tune it")]

    # ---- findings that steer optimize_experiment / the snapshot
    s.append(H(findings=[
        {"title": "No task anywhere", "text": "nothing to see", "severity": "info"},
        {"title": "Still none", "text": "Core[1] only", "severity": "warning"},
    ]))
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("baseline_score"), T("check_budget"),
          T("what_if", change="pin it"), T("recommend_experiments", task="Extra[1]")]
    s.append(H(findings=[
        {"title": "Blank task", "text": "nothing", "severity": "warning", "task": "  "},
        {"title": "Thrash elsewhere", "text": "migrations", "severity": "info", "task": b},
    ]))
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize_experiment", task=a, limit=12),
          T("baseline_score"), T("check_budget")]
    s.append(H(findings=[
        {"title": "Thrash A", "text": f"{b} migrates a lot", "severity": "error"},
        {"title": "Thrash numeric", "text": "thrash thrash", "severity": "error", "task": 7},
        {"title": "Migration C", "text": "migrations again", "severity": "error", "task": c},
        {"title": "Fourth", "text": "thrash but ranked fourth", "severity": "error", "task": "Late[1]"},
    ]))
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize_experiment", task=a, limit=12),
          T("optimize_experiment", task=a, limit=6), T("optimize_experiment", task=a, limit=7),
          T("optimize_experiment", task=b, limit=12), T("optimize_experiment", task="Nope[99]", limit=12),
          T("baseline_score"), T("check_budget"), T("optimize", limit=20), T("recommend_experiments", limit=20),
          T("find_related_findings", finding_id="1", limit=40)]
    # No warning or error to prefer: the first finding is the focus.
    s.append(H(findings=[
        {"title": "Info only", "text": "calm trace", "severity": "info"},
        {"title": "Second", "text": "load is fine", "severity": "Warning"},
        {"title": "Third", "text": "nothing", "task": ""},
    ]))
    s += [T("generate_report"), T("generate_report", report_type="root_cause"),
          T("generate_report", report_type="bug", finding_id="2"), T("investigation_replay"),
          T("what_if", change="tune it"), T("what_if", change="pin it"), T("what_if", task=a, change="tune"),
          T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize", limit=20),
          T("recommend_experiments"), T("find_related_findings"), T("find_related_findings", finding_id="1"),
          T("baseline_score"), T("check_budget")]
    # No task in the three top findings: the experiment tool has nothing to pin.
    s.append(H(findings=[
        {"title": "First", "text": "nothing to see", "severity": "error"},
        {"title": "Second", "text": "still nothing", "severity": "error", "task": None},
        {"title": "Third", "text": "none", "severity": "error", "task": ""},
        {"title": "Fourth", "text": f"{a} thrash", "severity": "error", "task": a},
    ]))
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize_experiment", task="  "),
          T("what_if", change="pin it"), T("what_if", change="reduce migrations"), T("baseline_score"),
          T("check_budget"), T("recommend_experiments", limit=20)]
    # A blank task name is all the three top findings carry.
    s.append(H(findings=[
        {"title": "First", "text": "nothing to see", "severity": "error", "task": "  "},
        {"title": "Second", "text": "migrations thrash", "severity": "error", "task": "\t"},
        {"title": "Third", "text": "none", "severity": "error"},
        {"title": "Fourth", "text": f"{a} thrash", "severity": "error", "task": a},
    ]))
    s += [T("optimize_experiment"), T("optimize_experiment", limit=12), T("optimize_experiment", task=b, limit=12),
          T("what_if", change="pin it"), T("baseline_score"), T("check_budget"),
          T("recommend_experiments", limit=20), T("find_related_findings", finding_id="2")]
    # Evidence times of every shape, for the time window of related findings.
    s.append(H(findings=[
        {"title": "Focus", "text": "thrash", "severity": "warning",
         "evidence": [{"time": t0 + 100}, {"time": True}, {"time": "1e3"}, {"time": " 7 "}, {"time": [5]},
                      {"time": {"a": 1}}, {"time": "abc"}, {"time": -50.5}, {"label": "none"}]},
        {"title": "Near", "text": "block", "severity": "info", "evidence": [{"time": t0 + 600}]},
        {"title": "Edge", "text": "wcet", "severity": "info", "evidence": [{"time": t0 + 1100}]},
        {"title": "Far", "text": "tick", "severity": "error", "evidence": [{"time": str(t0 + 5000)}]},
        {"title": "Text jump", "text": f"see jump:{t0 + 900}.25 here", "severity": "info"},
        {"title": "Small", "text": "x", "evidence": [{"time": 0}, {"time": 1.0}, {"time": "6.5"}, {"time": False}]},
        {"title": "Words", "text": "one", "evidence": [{"time": "nan"}, {"time": "1_000"}, {"time": ""}]},
    ]))
    for fid in ["1", "2", "3", "4", "5", "6", "7"]:
        s += [T("find_related_findings", finding_id=fid, window=w)
              for w in [None, 0, 0.5, 1, 6, 500, 999.99, 1000, 4900, 1e9]]
        s += [T("investigation_replay", finding_id=fid), T("generate_report", report_type="bug", finding_id=fid),
              T("recommend_experiments", finding_id=fid)]
    s += [T("optimize", limit=20), T("generate_report", report_type="executive")]
    # More than twelve tasks: the snapshot keeps the first twelve.
    many = tasks[:16] if not big else tasks[:14]
    s.append(H(findings=[{"title": f"T{i}", "text": f"{t} spike", "severity": "warning"}
                         for i, t in enumerate(many + [many[0], "Nope[99]"])]))
    s += [T("baseline_score"), T("baseline_score", baseline=baseline_profile([label_a, label_b])),
          T("check_budget"), T("check_budget", budgets={many[3]: {"wcet_us": 1}, many[5].split("[")[0]: 5})]
    s.append(H(findings=None))
    s += [T("generate_report", report_type="ci"), T("find_related_findings", finding_id="1")]
    return s
