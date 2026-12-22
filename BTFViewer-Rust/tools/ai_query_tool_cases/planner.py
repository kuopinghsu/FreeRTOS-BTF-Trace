"""Steps of the "planner" group for tools/ai_query_tools_dump.py:
explain_finding, interpret_query, validate_experiment, manage_hypotheses, plan_investigation,
detect_contradictions, assess_evidence_sufficiency, cluster_findings,
generate_fingerprint, find_similar_investigations, regression_localize,
build_causal_chain, generate_experiment_plan, record_experiment_outcome,
score_investigation.

Layout of `steps(info)`:
  1. every tool over the trace's own Analysis Findings: a short pass with
     the findings the window computes (whole trace, then Statistics limited
     to two cursors), then the whole matrix over a copy of those findings;
  2. validate_experiment / regression_localize against last-compare
     payloads (a real compare_performance payload of the two traces, then
     hand-made shapes);
  3. every tool over hand-made finding lists that reach the branches the
     sample traces do not;
  4. arguments the validator rejects or coerces;
  5. the experiment-outcome store: record / find similar / restart / preset,
     broken and non-list `[ai] experiment_outcomes` settings.
The store section is last and leaves a store behind on purpose: the final
settings text is compared too.
"""
import json

from btf_viewer_pkg import ai_investigation as I
from btf_viewer_pkg import ai_planner as P


def T(tool, **args):
    return {"tool": tool, "args": args}


def TA(tool, args):
    return {"tool": tool, "args": args}


def H(**host):
    return {"host": host}


def STATE():
    """Compare the settings text (and annotations) as they are here."""
    return {"state": None}


# ---------------------------------------------------------------- findings

EMPTY = []

IDS = [
    {"title": "Foo"}, {"id": "foo", "title": "Bar"}, {"title": "123 abc"}, {"title": "!!!"},
    {"title": "A very long title that exceeds forty characters_ for sure yes"},
    {"title": "A very long title that exceeds forty characters_ for sure yes"},
    {"id": " padded_id ", "title": "x"}, {"id": 7, "title": "numeric id"},
    {"title": "jump:007 leading zeros", "evidence": [{"label": ": empty kind", "time": 3}]},
    {"title": "İstanbul ΣΑΣ", "text": "migration ΣΑΣ"},
]

NO_TIMES = [
    {"severity": "warning", "title": "Blocking latency on CS[22]",
     "text": "CS[22] blocked 5 ms waiting on mutex 0x2000", "evidence": [{"label": "block: wait"}]},
    {"severity": "info", "title": "Load balance", "text": "Load Balance Score 71 (imbalance)"},
    {"severity": "info", "title": "Quiet", "text": "nothing special", "evidence": []},
]

JUMPS = [
    {"severity": "error", "title": "WCET spike High[268]",
     "text": "Max slice at jump:1205000 and JUMP:1300000.5", "evidence": []},
    {"severity": "warning", "title": "Migration thrash", "id": "thrashing",
     "text": "Task Low[266] migrates; see jump:42.0"},
    {"title": "Tick health", "text": "missed ticks Jump:7.25", "task": "TICK"},
    {"severity": "warning", "title": "Deadline budget", "text": "deadline miss jump:12abc",
     "evidence": [{"label": "late", "time": None}]},
]

# Odd and missing fields (every item must stay a dict: the Statistics text
# export the dump makes of hand-made findings calls `.get` on each).
ODD = [
    {"severity": "ERROR", "title": "Priority inversion L/M/H", "id": "Bad ID",
     "text": "inherit episode on Mid[3] (Core[1] x)",
     "evidence": [{"label": "preempt: Mid[3]", "time": "123"}, {"kind": "block", "time": True},
                  {"label": "", "kind": "", "time": 77.5}, "not-a-dict", {"label": "x", "time": "abc"}]},
    {"severity": "warning", "title": "Priority inversion L/M/H", "id": "9abc", "time": "1e3",
     "text": "dispatch latency Tâche[3] σ",
     "evidence": [{"label": "sync: give", "time": 1e17}, {"label": "sync: take", "time": 2.5}]},
    {"severity": "info", "title": 5, "id": "x" * 60, "text": "Core[1]x load"},
    {"severity": None, "title": "", "id": "thrashing", "text": "Core[0] load only", "ns": "12"},
    {"severity": "critical", "title": 'Blocking "quoted" [x] {y} (z) | pipe\nnew  line',
     "text": "Task A [3] waits on lock; preempt by ISR", "t": "abc", "evidence": [
         {"label": "chain [a]|(b)", "time": 10}, {"label": "chain [a]|(b) jump:10", "time": 10.0}]},
    {"severity": "warning", "title": "CPU execution", "text": "", "task": "Worker[9]",
     "evidence": [{"label": "exec: max", "time": 5}]},
    {"title": "   ", "text": "cpu runtime queue", "start": None, "when": [1]},
    {},
    {"title": None, "text": None, "task": None, "id": None, "evidence": None, "severity": 0},
    {"title": 2.5, "text": True, "task": 7, "id": False, "evidence": "text evidence"},
    {"title": "evidence is a dict", "text": "wait hold", "evidence": {"label": "x", "time": 4}},
    {"title": "  padded task  ", "text": "x", "task": "  Pad[1]  "},
]

# Containers where strings are expected: Python prints them with str().
# (No list / dict as an evidence `time` here: explain_finding and
# manage_hypotheses would stop in ai_case.compute_evidence_coverage, which
# puts the times in a set, with an interpreter-worded "unhashable" TypeError.
# TIMES below has such times for the tools that do not go through it.)
CONTAINERS = [
    {"severity": "warning", "title": ["Mutex", 1, None, True, 2.5], "text": {"k": "migration", "n": [1, "a'b"]},
     "task": ["T[1]", "x"], "id": ["i", 1], "evidence": [{"label": ["l", {"m": None}], "time": 12}]},
    {"severity": ["warning"], "title": {"a": "deadline \"q\""}, "text": ["wcet", {"x": None}], "task": {"t": 1},
     "id": {"i": 1}},
    {"title": "plain", "text": "Runner[2] waits", "task": []},
]

MANY = []
_KINDS = ["exec", "block", "preempt", "sync", "mig"]
for _i in range(12):
    _ev = [{"label": f"{_KINDS[_k % 5]}: item {_k}", "time": 1000 * _i + 10 * _k + (0.5 if _k % 3 == 0 else 0)}
           for _k in range(15)]
    MANY.append({
        "severity": ("error", "warning", "info")[_i % 3],
        "title": ("WCET spike Task%d[%d]" % (_i, _i)) if _i % 2 else ("Migration thrash Hop%d[%d]" % (_i, _i)),
        "text": "blocking latency inversion deadline tick load spike migration Task%d[%d]" % (_i, _i),
        "id": ("wcet_anomaly", "blocking", "hot_pairs", "", "custom_one")[_i % 5],
        "task": "" if _i % 4 else "Task%d[%d]" % (_i, _i),
        "evidence": _ev,
    })

# One finding per keyword of every pattern family (ai_planner._PATTERN_KEYS)
# and of the experiment-plan / hypothesis heuristics.
_WORDS = [
    "migrat", "thrash", "bounce", "ping-pong", "mutex", "lock", "contention", "sync", "block", "wait", "hold",
    "deadline", "miss", "late", "imbalance", "load", "util", "inversion", "inherit", "boost", "preempt",
    "interrupt", "wcet", "execution", "runtime", "tick", "tickless", "invert", "priorit", "latency", "dispatch",
    "l/m/h", "cpu", "spike", "balance", "missed", "budget", "bounc",
]
FAMILIES = [{"severity": ("info", "warning", "error")[i % 3], "title": f"Word {i}", "text": f"about {w} here"}
            for i, w in enumerate(_WORDS)]


def one(word, task="", **extra):
    return dict({"severity": "warning", "title": f"{word} finding", "text": f"{word} seen", "task": task}, **extra)


# Fingerprint bands: 3 x HIGH families, 1-2 x MEDIUM, none LOW.
HOT = ([one("migrat", "Hop[1]")] * 3 + [one("imbalance")] * 3 + [one("preempt")] * 3 + [one("wait")] * 3
       + [one("inversion")] * 3 + [one("wcet")] * 3 + [one("deadline")] * 3 + [one("tick")] * 2)
WARM = [one("migrat"), one("load"), one("preempt"), one("runtime"), one("unrelated")]

# build_causal_chain orders: none of the ordered patterns, two, all five.
CHAINS = {
    "no-pattern": [one("nothing"), one("special")],
    "unordered": [one("mutex"), one("load"), one("inversion"), one("tick"), one("tickless")],
    "mig-pre": [one("preempt"), one("migrat")],
    "mig-wcet": [one("wcet"), one("thrash")],
    "mig-block": [one("hold"), one("bounce")],
    "pre-wcet": [one("runtime"), one("interrupt")],
    "pre-dead": [one("late"), one("preempt")],
    "wcet-block-dead": [one("deadline"), one("wait"), one("execution")],
    "all-five": [one("deadline"), one("block"), one("wcet"), one("preempt"), one("migrat"), one("mutex")],
}

# Evidence times for plan_investigation (first / last) and
# regression_localize (min / max over every finding).
TIMES = {
    "ints": [one("migrat", "A[1]", evidence=[{"time": 30}, {"time": 10}, {"time": 20}]),
             one("wcet", evidence=[{"time": 5}, {"label": "no time"}, {"time": 99}])],
    "floats": [one("block", "B[2]", evidence=[{"time": 2.5}, {"time": 2}, {"time": 2.0}, {"time": True}])],
    "one": [one("mutex", evidence=[{"time": 7}])],
    "one-dict": [one("mutex", evidence=[{"time": {"a": 1}}])],
    "strings": [one("late", evidence=[{"time": "b"}, {"time": "a"}, {"time": "B"}, {"time": ""}])],
    "str-int": [one("late", evidence=[{"time": 3}, {"time": "a"}])],
    "int-str": [one("late", evidence=[{"time": "a"}, {"time": 3}, {"time": 1}])],
    "lists": [one("late", evidence=[{"time": [1, 2]}, {"time": [1, 2, 0]}, {"time": [1, 3]}, {"time": [0, "x"]}])],
    "lists-max-fails": [one("late", evidence=[{"time": [2, "a"]}, {"time": [1, 5]}, {"time": [2, 3]}])],
    "dicts": [one("late", evidence=[{"time": {}}, {"time": {}}])],
    "list-int": [one("late", evidence=[{"time": [1]}, {"time": 1}])],
    "none-first": [one("late", evidence=[{"time": None}, {"time": 0}, {"time": -1.5}, {"time": False}])],
    "big": [one("late", evidence=[{"time": 9007199254740993}, {"time": 9007199254740992.0}, {"time": 1e17}])],
    "evidence-str": [one("late", evidence="jump"), one("miss", evidence={"time": 3})],
}

UNICODE = [
    {"severity": "warning", "title": "Tâche[3] BLOQUÉE — ÉCHEC", "text": "Mutex ΣΑΣ İ ß latency", "task": "Tâche[3]",
     "evidence": [{"label": "σ: τ", "time": 12}]},
    {"severity": "info", "title": "日本語 タスク[7]", "text": "migration 移行 \u2028 line", "task": ""},
    {"severity": "error", "title": "Emoji 🚀 spike", "text": "wcet\tTask\u00a0X [9]\nnext"},
]

# Task names with characters on which "word character" definitions differ:
# a combining mark, superscript and fraction digits, a connector other than
# "_", a zero-width joiner, a letter number, a non-ASCII decimal digit.
# (Run without manage_hypotheses: the `task` it reports for the finding is
# guessed by ai_investigation._guess_task_name, whose `\b` / `\w` the Rust
# port of that function does not follow on such characters.)
MARKS = [
    {"severity": "warning", "title": "Decomposed Ta\u0302che[3] blocked", "text": "Ta\u0302che[3] waits on mutex"},
    {"severity": "info", "title": "Superscript", "text": "Task\u00b2[1] migrates; Task\u00bd[2] too"},
    {"severity": "info", "title": "Connector", "text": "Task\u203fx[4] load"},
    {"severity": "info", "title": "Joiner", "text": "Ta\u200dsk[5] preempt"},
    {"severity": "info", "title": "Letter number", "text": "Task\u2163[6] wcet"},
    {"severity": "info", "title": "Digit", "text": "Task\u0663[7] deadline"},
]

SETS = [("empty", EMPTY), ("ids", IDS), ("no-times", NO_TIMES), ("jumps", JUMPS), ("odd", ODD),
        ("containers", CONTAINERS), ("many", MANY), ("families", FAMILIES), ("hot", HOT), ("warm", WARM),
        ("unicode", UNICODE), ("marks", MARKS)]


# ------------------------------------------------------------------ matrix

TOOLS12 = ["investigate", "correlate_events", "query_raw_metric", "detect_contradictions", "find_critical_path",
           "manage_hypotheses", "assess_evidence_sufficiency", "verify_claim", "what_if", "optimize",
           "cluster_findings", "score_investigation"]

QUESTIONS = [
    "Compare before and after the patch", "regression vs baseline", "A versus B", "how to optimize it",
    "make it faster", "improve latency", "what-if we pin Runner[1]", "what if priority is raised",
    "write a report", "write-up please", "summary for management", "why is it slow", "root cause?",
    "investigate the stall", "what happened", "explain this", "triage", "hello there",
    "is it migration thrash?", "mutex lock inversion (invert)", "WHY do tasks MIGRATE and what LOCK is held",
    "  padded question  ",
]

PLAN_QUESTIONS = [
    "", "is it migration thrash?", "mutex lock", "blocked waiting", "deadline miss", "load imbalance",
    "priority inversion inherit", "preempt interrupt", "WCET runtime", "tickless tick",
    "ALL: migration mutex block deadline load inversion preempt wcet tick", "Ping-Pong bounce sync util boost late",
]

HYPOTHESES = [
    "", "Mutex contention on the queue", "task is BLOCKED", "contention only", "migration thrash", "Thrashing",
    "mutex and migration together", "deadline miss from wcet", "load imbalance", "something unrelated", "tick",
    "priority inversion via inherit boost", "preempt interrupt storm",
]

METRICS = [
    {}, {"execution": 40, "blocking": 10}, {"execution": 30, "blocking": 10}, {"execution": 30.5, "blocking": 10},
    {"execution_pct": "90", "blocking_pct": "5"}, {"execution": 0, "execution_pct": 50, "blocking": 0, "blocking_pct": 1},
    {"execution": 5, "blocking": 0}, {"execution": 5, "blocking": 0, "blocking_pct": 0}, {"execution": -1, "blocking": -5},
    {"mutex_hold": 0}, {"mutex_hold": 0, "hold": 0}, {"mutex_hold": 1e-7}, {"hold": -5e-7}, {"mutex_hold": 0.5, "hold": 0},
    {"mutex_hold": "0.0", "hold": "0"}, {"migrations": 0}, {"migrations": 0.99}, {"migrations": 1}, {"migrations": "0"},
    {"migrations": True}, {"migrations": False}, {"migrations": None}, {"migrations": "many"}, {"migrations": [0]},
    {"execution": "x", "blocking": 1, "mutex_hold": None, "hold": {}, "migrations": -3},
    {"execution": 1e3, "blocking": 1.0, "extra": {"nested": [1, 2.0, "three", None, True]}, "Ünïcode": "ok"},
    # float() of text: inf / nan, underscores, padding, no hex. (Not here: a
    # number in non-ASCII digits, as "\u0660" for 0. Python's float() reads
    # it; the Rust float readers shared by all groups take ASCII digits only.)
    {"execution": "inf", "blocking": 1}, {"execution": "nan", "blocking": "nan", "mutex_hold": "nan", "migrations": "nan"},
    {"mutex_hold": "-0.0"}, {"migrations": "-inf"}, {"execution": " 1e3 ", "blocking": "0x10"},
    {"execution": "1_0", "blocking": "3"}, {"execution": True, "blocking": False, "blocking_pct": "0.3"},
    {"mutex_hold": "Infinity"}, {"migrations": " .5 "}, {"migrations": "1e-400"},
    {"execution": "+.5e1", "blocking": "1.", "mutex_hold": "1__0", "hold": "_1", "migrations": "1e5_0"},
]


def _enriched(findings):
    return I.enrich_findings_with_ids(findings) if findings else []


def matrix(findings, info, full=True, skip=()):
    """Every findings tool of the group over one finding list."""
    return [st for st in _matrix(findings, info, full) if st["tool"] not in skip]


def _matrix(findings, info, full):
    out = []
    items = _enriched(findings)
    ids = [str(f.get("id")) for f in items]
    n = len(items)
    pick = ids if len(ids) <= 5 else ids[:3] + ids[-2:]
    titles = [str(f.get("title") or "") for f in items if str(f.get("title") or "").strip()]
    frags = []
    for t in titles[:3] + titles[-1:]:
        words = t.split()
        frags += [t[:6].upper(), words[-1].lower(), t[1:9]]
    tasks = [P._task_of(f) for f in findings if isinstance(f, dict) and P._task_of(f)]

    # explain_finding
    out += [T("explain_finding")] + [T("explain_finding", level=lv) for lv in ("quick", "technical", "deep")]
    for k, fid in enumerate(pick):
        out.append(T("explain_finding", finding_id=fid, level=("deep", "quick", "technical")[k % 3]))
    for want in ["1", str(n), str(n + 1), "0", " 2 ", "007", "-1", "1.0", "no_such_finding"] + frags[:6]:
        out.append(T("explain_finding", finding_id=want, level="deep"))
    if ids:
        out += [T("explain_finding", finding_id=ids[-1].upper(), level=" Quick "),
                T("explain_finding", finding_id=2), T("explain_finding", finding_id=True, level="DEEP")]

    # manage_hypotheses
    statuses = ["supported", "possible", "rejected", "need_evidence"]
    for k, hid in enumerate(["h1", "H2", "h3", "1", "2", "3", "4", "9", "h9", " h1 "]):
        out.append(T("manage_hypotheses", hypothesis_id=hid, status=statuses[k % 4]))
    for k, fid in enumerate(pick + ["1", str(n), str(n + 1)] + frags[:3] + ["no_such_finding"]):
        focus = I.resolve_finding(items, fid) if items else None
        names = [h["hypothesis"] for h in I._hypotheses_for_finding(
            str(focus.get("title") or ""), str(focus.get("text") or ""))] if focus else ["x"]
        out += [
            T("manage_hypotheses", hypothesis_id=names[0].upper(), status=statuses[k % 4], finding_id=fid,
              reason="  because of the trace  "),
            T("manage_hypotheses", hypothesis_id=f"  {names[-1]} ", status=statuses[(k + 1) % 4].upper(), finding_id=fid),
            T("manage_hypotheses", hypothesis_id="h2", status="rejected", finding_id=fid, reason="ruled out"),
            T("manage_hypotheses", hypothesis_id="2", status="supported", finding_id=fid),
        ]

    # plan_investigation
    for q in (PLAN_QUESTIONS if full else PLAN_QUESTIONS[:4]):
        out.append(T("plan_investigation", question=q))
    for k, fid in enumerate(pick + frags[:6] + ["no_such_finding", "", "a", "1"]):
        out.append(T("plan_investigation", finding_id=fid, question=PLAN_QUESTIONS[k % 4]))
        out.append(T("plan_investigation", finding_id=str(fid).upper()))

    # detect_contradictions
    for k, hyp in enumerate(HYPOTHESES):
        out.append(T("detect_contradictions", hypothesis=hyp))
        if full:
            out.append(T("detect_contradictions", hypothesis=hyp, metrics=METRICS[(3 * k + 1) % len(METRICS)]))
    for m in (METRICS if full else METRICS[:6]):
        out.append(T("detect_contradictions", hypothesis="Mutex contention / blocking, with migration thrash", metrics=m))
    out.append(T("detect_contradictions", metrics={"execution": 9, "blocking": 1, "migrations": 0}))

    # assess_evidence_sufficiency / score_investigation
    for k in (0, 1, 2, 3, 5, 6, 7, 12):
        out.append(T("assess_evidence_sufficiency", tools_run=TOOLS12[:k]))
    conc = "Cause: " + " and ".join(tasks[:2]) if tasks else "no task named"
    for k, tools in enumerate([None, [], TOOLS12[:1], TOOLS12[1:3], TOOLS12[:4], TOOLS12[1:5], TOOLS12[:6],
                               ["what_if"] * 7, TOOLS12, TOOLS12 * 3, ["investigate"], ["verify_claim"]]):
        args = {"conclusion": (conc, conc.lower(), conc.upper(), "", "none of them")[k % 5],
                "confidence": ("", "High", "medium", "low", "Medium-High")[k % 5]}
        if tools is not None:
            args["tools_run"] = tools
        if k % 3:
            args["elapsed_s"] = (None, 12.5, 39.9, 40, 400)[k % 5]
        out.append(TA("score_investigation", args))

    # the argument-free ones
    out += [T("cluster_findings"), T("generate_fingerprint"), T("build_causal_chain")]

    # generate_experiment_plan
    task = info["tasks"][0] if info["tasks"] else "Runner[1]"
    out += [T("generate_experiment_plan"), T("generate_experiment_plan", task=task),
            T("generate_experiment_plan", task=f"  {task.lower()}  ", limit=1),
            T("generate_experiment_plan", limit=2), T("generate_experiment_plan", task="Nobody[404]", limit=8)]

    # interpret_query
    qs = list(QUESTIONS if full else QUESTIONS[::4])
    for t in titles[:2] + titles[-1:]:
        qs += [f"why: {t}", f"WHAT ABOUT {t.upper()} ?"]
    for t in tasks[:2] + info["tasks"][:1]:
        qs += [f"is {t} slow", f"optimize {t.lower()}"]
    out += [T("interpret_query", question=q) for q in qs]

    # the stores and the last compare, as they are at this point
    out += [T("regression_localize"), T("find_similar_investigations"),
            T("record_experiment_outcome", change=f"pin {task}", predicted="migrations -50%", actual="migrations -48%"),
            T("find_similar_investigations", limit=3)]
    return out


# --------------------------------------------------------- compare payloads

def real_compare(info, lo=None, hi=None):
    """compare_performance's payload for the two traces (what the tool
    leaves in `_last_ai_compare`), or None without a second trace."""
    if not info.get("has_b"):
        return None
    from btf_viewer_pkg.ai_tools import compare_performance_tabs
    from btf_viewer_pkg.parser import _trace_summary_snapshot
    snap_a = _trace_summary_snapshot(info["trace"], lo, hi)
    snap_b = _trace_summary_snapshot(info["trace_b"], None, None)
    payload = compare_performance_tabs(snap_a, snap_b, label_a="base.btf.gz", label_b="cand.btf.gz")
    try:
        json.dumps(payload, allow_nan=False)
    except ValueError:
        return None
    return payload


def metrics(**kw):
    base = {"span_ns": 762415, "tasks": 95, "segments": 8911, "migrations": 4282, "migrated_tasks": 74,
            "load_balance_score": 93.16543438311638, "load_balance_sigma": 9.694737415495513, "missed_ticks": 5,
            "tick_health": "warning", "context_switches": 8907}
    base.update(kw)
    return base


CHECKS = [
    {"id": "migrations", "label": "Migrations (total)", "status": "pass", "detail": "-85.8% (threshold 20%)",
     "candidate": 610, "baseline": 4282, "delta": -85.75432041102289},
    {"id": "load_balance", "label": "Load Balance Score", "status": "pass", "detail": "\u0394 score -7.2 (threshold \u221210)",
     "candidate": 85.99318625874903, "baseline": 93.16543438311638, "delta": 7.172248124367343},
    {"id": "missed_ticks", "label": "Missed ticks (est.)", "status": "pass", "detail": "-5.0 (threshold 1)",
     "candidate": 0, "baseline": 5, "delta": -5.0},
    {"id": "migrated_tasks", "label": "Migrated tasks", "status": "pass", "detail": "-41.9% (threshold 25%)",
     "candidate": 43, "baseline": 74, "delta": -41.891891891891895},
]

ODD_CHECKS = [
    "not a dict", None, 5, [],
    {"label": "Core migrations", "detail": "", "candidate": "120", "baseline": "100", "delta": 20},
    {"label": "Time BLOCKED", "detail": None, "candidate": 30, "baseline": -40, "delta": 0},
    {"label": "Execution time", "candidate": 1.5, "baseline": 3, "delta": "x"},
    {"label": "nameless", "candidate": 1, "baseline": 2, "delta": 1},
    {"metric": " Mutex Hold ", "detail": "+12%", "delta": "12.5"},
    {"id": "zero_base", "candidate": 4, "baseline": 0, "delta": 4},
    {"id": "false_base", "candidate": 4, "baseline": False, "delta": 4},
    {"id": "true_base", "candidate": False, "baseline": True, "delta": -1},
    {"id": "no_delta", "detail": "50%", "candidate": 4, "baseline": 2},
    {"id": "null_delta", "detail": "50%", "candidate": 4, "baseline": 2, "delta": None},
    {"id": "bad_pct", "detail": "50%", "delta": "fifty"},
    {"id": "list_pct", "detail": "50%", "delta": [50]},
    {"id": "bad_cand", "candidate": "n/a", "baseline": 2, "delta": 1},
    {"id": "bad_base", "candidate": 2, "baseline": None, "delta": 1},
    {"id": 42, "candidate": 3, "baseline": 2, "delta": 1},
    {"id": "Blocking", "detail": "%", "delta": True},
    {"id": "EXECUTION", "candidate": 1e3, "baseline": 8e2, "delta": 200.0},
    {"id": "migrated_tasks", "detail": "%", "delta": -9},
    {"id": "migrations", "detail": "%", "delta": -8},
    {"id": "under_score name", "candidate": "1_0", "baseline": " 5 ", "delta": 5},
]

ROWS = [
    "row", None,
    {"metric": "Execution", "field": "avg", "delta_pct": 9},
    {"metric": "Mutex Hold", "field": "total", "delta_pct": 2.5},
    {"metric": "Preemptions", "field": "count", "delta_pct": "-3.25"},
    {"metric": "Context Switches", "delta_pct": 4},
    {"metric": "Wake Ups", "field": "", "delta_pct": True},
    {"metric": "", "field": "count", "delta_pct": 1},
    {"metric": "No pct", "field": "count"},
    {"metric": "Null pct", "delta_pct": None},
    {"metric": "Bad pct", "delta_pct": "x"},
    {"metric": 12, "field": None, "delta_pct": 0},
    {"metric": "migrated tasks", "field": "total", "delta_pct": 33},
]


def compare_payloads(info):
    """(name, last_compare) pairs: what validate_experiment and
    regression_localize may find on the window."""
    cand = metrics(migrations=610, migrated_tasks=43, load_balance_score=85.99318625874903, missed_ticks=0, tasks=59)
    data = {"label_a": "base.btf.gz", "label_b": "cand.btf.gz", "baseline_a": metrics(), "candidate_b": cand,
            "failed": False, "checks": CHECKS, "primary_regression": CHECKS[0], "confidence": "Medium"}
    up = {"execution": 12.5005, "migrations": 40, "preemptions": "7", "blocking": 3, "load_balance_score": 80.0625}
    down = {"execution": 12.5, "migrations": 4, "preemptions": 2, "blocking": 3.0001, "load_balance_score": 80}
    out = [
        ("none", None),
        ("real", real_compare(info)),
        ("real-scoped", real_compare(info, info["t0"] + info["span"] // 4, info["t0"] + info["span"] // 2)),
        ("envelope", {"ok": True, "message": "No regression vs baseline", "data": data}),
        ("flat", data),
        ("envelope-with-checks", {"ok": True, "checks": [CHECKS[3]], "data": data}),
        ("envelope-with-baseline", {"baseline_a": {"migrations": 1}, "data": data}),
        ("envelope-with-candidate", {"candidate_b": {"migrations": 9, "execution": "3"}, "data": data}),
        ("data-not-dict", {"data": [1, 2], "baseline_a": up, "candidate_b": down}),
        ("older-names", {"baseline": down, "candidate": up, "label_a": "old", "label_b": "new"}),
        ("oldest-names", {"a": down, "b": up}),
        ("mixed-names", {"baseline_a": None, "baseline": None, "a": down, "candidate_b": None, "candidate": up, "b": {}}),
        ("first-name-wins", {"baseline_a": {}, "baseline": down, "candidate_b": up, "candidate": down}),
        ("nested-metrics", {"baseline_a": {"metrics": down, "name": "A"}, "candidate_b": {"metrics": up}}),
        ("metrics-not-dict", {"baseline_a": dict(down, metrics=[1]), "candidate_b": dict(up, metrics="x")}),
        ("double-metrics", {"baseline_a": {"metrics": {"metrics": down, "migrations": 100}},
                            "candidate_b": {"metrics": {"metrics": up, "migrations": 1}}}),
        ("up", {"baseline_a": down, "candidate_b": up}),
        ("down", {"baseline_a": up, "candidate_b": down}),
        ("only-preempt", {"baseline_a": {"preemptions": 1}, "candidate_b": {"preemptions": 2.5, "migrations": 3}}),
        ("only-execution", {"baseline_a": {"execution": "1e2", "migrations": 0}, "candidate_b": {"execution": 100.0004}}),
        ("rounding", {"baseline_a": {"execution": 1, "migrations": 1, "preemptions": 1, "blocking": 0.0001,
                                     "load_balance_score": 2},
                      "candidate_b": {"execution": 1.0625, "migrations": 1.1875, "preemptions": 1.0005, "blocking": 0,
                                      "load_balance_score": 2.0004999}}),
        ("strings", {"baseline_a": {"migrations": " 12 ", "execution": "1_000", "blocking": "abc", "preemptions": ""},
                     "candidate_b": {"migrations": "15.5", "execution": "+1e3", "blocking": "1", "preemptions": "2"}}),
        ("bools-nulls", {"baseline_a": {"migrations": True, "execution": None, "blocking": [1], "preemptions": {}},
                         "candidate_b": {"migrations": False, "execution": 1, "blocking": 2, "preemptions": 3}}),
        ("not-dicts", {"baseline_a": [1, 2], "candidate_b": "metrics"}),
        ("numbers", {"baseline_a": 5, "candidate_b": 0}),
        ("empty", {}),
        ("a-list", [data]),
        ("a-string", "compare"),
        ("a-number", 12),
        ("false", False),
        ("checks-int", {"checks": 3, "baseline_a": down, "candidate_b": up}),
        ("checks-float", {"data": {"checks": 2.5}}),
        ("checks-true", {"checks": True, "rows": ROWS}),
        ("checks-zero", {"checks": 0, "rows": ROWS, "baseline_a": down, "candidate_b": up}),
        ("checks-string", {"checks": "abc", "rows": ROWS}),
        ("checks-dict", {"checks": {"id": "migrations", "delta": 5, "detail": "%"}, "baseline": up, "candidate": down}),
        ("rows-int", {"rows": 7}),
        ("rows-string", {"rows": "abc", "checks": [CHECKS[0]]}),
        ("odd-checks", {"checks": ODD_CHECKS}),
        ("rows", {"data": {"rows": ROWS}}),
        ("checks-and-rows", {"data": {"checks": ODD_CHECKS, "rows": ROWS, "baseline_a": up, "candidate_b": down}}),
        ("labels", {"label_a": "  left  ", "label_b": 7, "baseline_a": down, "candidate_b": up}),
    ]
    return [(name, p) for name, p in out if p is not None or name == "none"]


EXPECTED = [
    None, {}, {"migrations": -50}, {"migrations": -85, "blocking": -30, "execution": 0},
    {"migrations": -200, "load_balance": -5}, {"migrations": 40}, {"migrations": "x", "execution": None},
    {"migrated_tasks": -40, "missed_ticks": -100, "context_switches": 3, "mutex_hold": 12, "preemptions": -3},
]

# expected, actual: each status and verdict of validate_experiment.
PAIRS = [
    ({"m": -50}, {"m": -45}), ({"m": -50}, {"m": -20}), ({"m": -50}, {"m": 20}), ({"m": -50}, {"m": -75}),
    ({"m": -50}, {"m": -75.1}), ({"m": -10}, {"m": -20}), ({"m": -10}, {"m": -20.5}), ({"m": 0}, {"m": 4.9}),
    ({"m": 0}, {"m": 5}), ({"m": 0}, {"m": -4.99}), ({"m": 4.9}, {"m": -7.9}), ({"m": 4.9}, {"m": -8}),
    ({"m": -4}, {"m": 6}), ({"m": 5}, {"m": -1}), ({"m": 3}, {"m": 0}), ({"m": 0}, {"m": 0}), ({"m": 30}, {"m": 0}),
    ({"m": 100}, {"m": 150}), ({"m": 100}, {"m": 150.5}), ({"m": 100}, {"m": 49.5}), ({"m": -1e3}, {"m": -1.5e3}),
    ({"a": 1, "b": 2}, {"b": 3, "c": 4}), ({"a": None, "b": "x", "c": [1], "d": {"k": 1}}, {"a": None, "c": 2, "e": "y"}),
    ({"up": "10", "down": " -10 ", "t": True, "f": False}, {"up": "12.5", "down": "-30", "t": 1, "f": "0"}),
    ({"b": 1, "B": 1, "a": 1, "_": 1, "10": 1, "9": 1, "é": 1, "Z": 1}, {"zz": 1, "": 1, " a": 1}),
    ({"good": -50, "bad": -50}, {"good": -50, "bad": 50}), ({"bad1": 10, "bad2": -10}, {"bad1": -10, "bad2": 10}),
    ({"only": 5}, {"other": 5}), ({}, {"x": 1}), ({"x": 1}, {}), ({"x": 1}, {"x": None}), ({"x": 1e30}, {"x": 1e30}),
    ({"x": 12345678901234567890}, {"x": 12345678901234567000}),
]


def compare_steps(info):
    held = held_findings(info)
    out = [H(findings=held)]
    for name, payload in compare_payloads(info):
        out.append(H(last_compare=payload))
        out += [T("validate_experiment"), T("regression_localize"),
                T("regression_localize", label_a="before.btf", label_b="after.btf")]
        if name.startswith("real"):
            # also with the findings the window computes
            out += [H(findings=None), T("regression_localize"), T("validate_experiment", expected={"migrations": -50}),
                    H(findings=held)]
        deep = name in ("none", "real", "real-scoped", "envelope", "odd-checks", "rows", "checks-and-rows")
        for exp in (EXPECTED if deep else EXPECTED[2:4]):
            out.append(TA("validate_experiment", {} if exp is None else {"expected": exp}))
        # An empty `actual` falls back to the compare, a given one wins.
        out += [T("validate_experiment", expected={"migrations": -80}, actual={}),
                T("validate_experiment", expected={"migrations": -80}, actual={"migrations": -70, "extra": 1})]
    out.append(H(last_compare=None))
    for exp, act in PAIRS:
        out.append(T("validate_experiment", expected=exp, actual=act))
    out += [
        T("validate_experiment", expected="-50%", actual="-45%"), T("validate_experiment", expected=[1], actual=None),
        T("validate_experiment", expected={"m": 1}, actual=[{"m": 1}]), T("validate_experiment", actual={"m": 1}),
        TA("validate_experiment", None), TA("validate_experiment", ["expected"]),
    ]
    # regression_localize: the region is min / max of every evidence time.
    both = {"baseline_a": {"migrations": 4, "execution": 1}, "candidate_b": {"migrations": 9, "execution": 3}}
    for name, findings in TIMES.items():
        out += [H(findings=findings, last_compare=both), T("regression_localize"), T("plan_investigation"),
                T("regression_localize", label_a=name, label_b="  B2  "),
                T("regression_localize", label_a="", label_b=None), T("regression_localize", label_a=5, label_b=["x"])]
    out.append(H(findings=held, last_compare=None))
    return out


# ------------------------------------------------------------------ stores

# A stored history as the settings file may hold it: numbers of every form,
# escapes, a repeated key, rows that are not dicts. (No integer beyond 64
# bits and no NaN / Infinity: the Rust reader cannot hold them.)
ODD_ROWS = (
    r'[{"pattern": "nominal", "id": 1e2, "f": [1.0, -0.0, 1e-7, 1e22, 1.5e300, 0.1, 100, 12345678901234567890, '
    r'-9223372036854775808, 5e-324, 1.7976931348623157e308, 123456789.12345678, 0.30000000000000004, 1E+2, 2.50], '
    r'"s": "é\n\"\\\u2028🚀\ud83d\ude80\u0000\u007f\/\t", "ключ": {"nested": [null, true, false, {}, []]}, '
    r'"dup": 1, "dup": 2, "fingerprint": {"scheduling": {"migration": "MEDIUM"}, "pattern": "nominal"}}, '
    r'7, "x", null, [], {"id": "E9", "change": "kept", "actual": 0.5, "pattern": "nominal"}]'
)


def tagged(pattern="nominal", **groups):
    """A history row shaped like a fingerprint: group -> {key: band}."""
    row = {"pattern": pattern}
    row.update(groups)
    return row


def store_steps(info):
    rec = lambda **kw: T("record_experiment_outcome", **kw)
    sim = lambda **kw: T("find_similar_investigations", **kw)
    out = [H(restart=True, settings={"experiment_outcomes": ""}, findings=held_findings(info))]
    # Nothing recorded yet.
    out += [sim(), sim(limit=1)]
    # Record: every quality rule.
    out += [
        rec(change="pin Runner[1] to Core_0", predicted="migrations -50%", actual="migrations -48%"),
        rec(change="shorten lock", predicted="blocking -30%", actual="blocking +5%"),
        rec(change="nothing measured", predicted="x"),
        rec(change="explicit", predicted="a", actual="b", quality=" good "),
        rec(change="explicit bad", predicted="same text", actual="same text", quality="BAD"),
        rec(change="odd quality", actual="y", quality="straße"),
        rec(predicted="12345678", actual="12345678 and more"),
        rec(predicted="1234567", actual="1234567"),
        rec(predicted="ÀÉÎÕÜàéîx", actual="ÀÉÎÕÜàéîy"),
        rec(predicted="", actual=""),
        rec(),
        rec(change="  Pin Tâche[3] → Core_0 ✓ \"quoted\" \\ back\tslash  ", predicted="→", actual="→ ✓"),
        rec(change=5, predicted=["a"], actual={"b": 1}, quality=True),
        STATE(),
    ]
    # Find similar: the setting record wrote is loaded into the store, so
    # every row is seen twice (history + store).
    for lim in (None, 0, 1, 2, 5, 19, 20, 21, 100, -3, "7", "3 rows", 2.9, [4], "", True):
        out.append(sim() if lim is None else sim(limit=lim))
    out += [sim(limit="abc"), sim(limit={"n": 1}), sim(limit=None)]
    # A new process: the store is empty, the setting is not. Record does not
    # read the setting, so the history written so far is replaced.
    out += [H(restart=True), rec(change="after restart", predicted="p", actual="p"), STATE(), sim(), sim(limit=1)]
    # Restart, then find similar first: the setting comes back into the store.
    out += [H(restart=True), sim(), rec(change="second after reload", actual="z"), STATE(), sim()]
    # Other findings change the current fingerprint and so the similarity.
    for name, findings in [("hot", HOT), ("warm", WARM), ("empty", EMPTY), ("families", FAMILIES)]:
        out += [H(findings=findings), sim(limit=20), rec(change=f"with {name} findings", predicted="q", actual="q"), sim()]
    # Preset histories. Current tags for WARM: migration, load_balance,
    # preemption, wcet_pressure (MEDIUM) and "nominal".
    extra = {f"k{i}": "HIGH" for i in range(8)}
    warm = {"scheduling": {"migration": "MEDIUM", "load_balance": "medium", "preemption": "High"},
            "timing": {"wcet_pressure": "MEDIUM"}}
    history = [
        tagged(),                                                            # 1/5 = 20
        tagged(scheduling={"migration": "HIGH"}),                            # 2/5 = 40
        tagged(**warm),                                                      # 5/5 = 100
        tagged(scheduling=dict(warm["scheduling"], **{k: "HIGH" for k in list(extra)[:3]}), timing=warm["timing"]),  # 5/8 = 62.5
        tagged("other", scheduling={"migration": "HIGH", "load_balance": "HIGH", "preemption": "HIGH",
                                    "a": "HIGH", "b": "MEDIUM", "c": "high", "d": "Medium"}),  # 3/9
        tagged("other", scheduling={"migration": "HIGH", "load_balance": "LOW", "x": "low", "y": None, "z": 3}),  # 1/6
        tagged("NOMINAL", synchronization=extra),                            # 1/13
        tagged("nominal", scheduling=dict(list(extra.items())[:3])),         # 1/8 = 12.5
        tagged("nominal", scheduling=dict(list(extra.items())[:7], migration="HIGH", load_balance="HIGH")),  # 3/12 = 25
        tagged("nominal", scheduling=dict(list(extra.items())[:3], migration="HIGH", load_balance="HIGH")),  # 3/8 = 37.5
        tagged("unrelated"),                                                 # 0: dropped
        {"fingerprint": tagged(**warm), "id": "E7", "change": "pinned", "actual": "better", "pattern": "row pattern"},
        {"fingerprint": {"scheduling": {"migration": "HIGH"}}, "id": 0, "solution": "sol", "change": "chg",
         "result": "res", "actual": "act", "pattern": "nominal"},
        {"fingerprint": {"scheduling": {"migration": "HIGH"}, "pattern": ""}, "id": "", "solution": "",
         "change": ["list"], "result": None, "actual": 0},
        {"fingerprint": "not a dict", "scheduling": {"migration": "HIGH"}, "id": 12.5, "solution": {"s": 1}},
        {"fingerprint": {"scheduling": "not a dict", "synchronization": ["x"], "timing": None, "pattern": "Nominal"},
         "id": ["E", 1]},
        {"fingerprint": {}, "pattern": "nominal"},
        {"id": "no tags at all"},
        "a string row", 17, None, ["nominal"], True,
        {"pattern": 5, "scheduling": {"migration": 1}},
        {"pattern": ["nominal"]},
    ]
    out += [H(findings=WARM, settings={"experiment_outcomes": json.dumps(history)}), sim(limit=20), sim(limit=4), sim()]
    # Recording after the preset: the id continues from the loaded rows and
    # the setting is rewritten from the store (dict rows only).
    out += [rec(change="after preset", predicted="same", actual="same"), STATE(), sim(limit=20)]
    # Without findings the current tags are {"nominal"} alone.
    out += [H(findings=EMPTY, settings={"experiment_outcomes": json.dumps(history, ensure_ascii=False, indent=2)}), sim(limit=20)]
    out += [H(findings=HOT, settings={"experiment_outcomes": json.dumps(history[:12])}), sim(limit=20)]
    # A setting that is not JSON empties the store.
    for bad in ("{not json", "[1, 2", "[1,]", "nul", "'single'", "[] trailing", "   "):
        out += [H(settings={"experiment_outcomes": bad}), sim(), rec(change=f"after broken setting {bad}", actual="a"),
                STATE()]
    # A setting that is JSON but not a list leaves the store alone and gives
    # no history.
    out += [rec(change="kept in memory 1", predicted="k", actual="k"), rec(change="kept in memory 2", actual="other")]
    for not_list in ('{"id": "E1", "pattern": "nominal"}', '"text"', "5", "null", "true", "1.5", '{}', ' {"a": [1]} '):
        out += [H(settings={"experiment_outcomes": not_list}), sim(limit=20)]
    out += [STATE(), rec(change="written over the dict setting", actual="w"), STATE()]
    # Lists of every kind, the empty one included.
    for listy in ("[]", " [ ] ", "[[]]", '[{"pattern": "nominal"}]', '\n[\n{"pattern": "NOMINAL", "id": "ws"}\n]\n',
                  '[{"id": "esc\\u00e9\\n", "pattern": "nominal", "change": "\\ud83d\\ude80"}]',
                  '[{"id": 1e2, "pattern": "nominal", "solution": 1.0, "result": -0.5, "x": 12345678901234567890}]',
                  '[{"pattern": "nominal", "pattern": "x"}, {"id": "dup", "id": "dup2", "pattern": "nominal"}]'):
        out += [H(settings={"experiment_outcomes": listy}), sim(limit=20),
                rec(change="after " + listy.strip()[:12], predicted="p", actual="p"), STATE()]
    # An empty setting counts as an empty list: it empties the store.
    out += [H(settings={"experiment_outcomes": ""}), sim(), STATE(), rec(change="first again", actual="a"), STATE()]
    # A restart after a record: what record wrote is what find similar reads.
    out += [H(restart=True, findings=UNICODE, settings={"experiment_outcomes": json.dumps(history[:3] + [history[11]])}),
            sim(limit=2), rec(change="written, then read back", predicted="same", actual="same"), STATE(),
            H(restart=True), sim(limit=20)]
    # What stays behind for the state comparison: a preset with numbers and
    # text of every form, then two records on top of it (the last one with
    # the findings the window computes).
    out += [H(restart=True, settings={"experiment_outcomes": ODD_ROWS}), sim(limit=20),
            rec(change="Épingler Tâche[3] → Core_0", predicted="migrations −50 %", actual="migrations −50 % ✓"),
            H(restart=True), sim(limit=20), H(findings=None),
            rec(change="final", predicted="done", actual="done", quality="good"), sim()]
    return out


# ---------------------------------------------------------------- validator

# `limit` is read as JavaScript's parseInt reads it.
LIMITS = [
    [None, 3], [[2]], [" 6"], [], 2.0, -0.0, 0.5, 1e20, 1e21, 1e22, 1e-7, 1.5e3,
    "99999999999999999999", "-99999999999999999999", 9223372036854775807, -9223372036854775808,
    "0x10", "+4", " -2", "\t3\n", "\u00a04", "3e2", ".5", "-", "٣", "1٣", "-०७", "𝟜", "７", "²", False, {}, "null",
]


def validator_steps(info):
    task = info["tasks"][-1] if info["tasks"] else "Runner[1]"
    return [
        # explain_finding
        T("explain_finding", level="expert"), T("explain_finding", level=""), T("explain_finding", level=None),
        T("explain_finding", level=0), T("explain_finding", level="  TECHNICAL  "), T("explain_finding", level=["deep"]),
        T("explain_finding", finding_id=None), T("explain_finding", finding_id=["a", 1]),
        T("explain_finding", finding_id={"id": 1}), T("explain_finding", finding_id=1.0), T("explain_finding", finding_id=0),
        T("explain_finding", finding_id="   "), T("explain_finding", unknown_argument=1),
        # interpret_query
        T("interpret_query"), T("interpret_query", question=""), T("interpret_query", question="   "),
        T("interpret_query", question=None), T("interpret_query", question=0), T("interpret_query", question=12),
        T("interpret_query", question=["why", "slow"]), T("interpret_query", question={"q": "compare"}),
        T("interpret_query", question=True), T("interpret_query", query="why"),
        # manage_hypotheses
        T("manage_hypotheses"), T("manage_hypotheses", hypothesis_id="", status="supported"),
        T("manage_hypotheses", hypothesis_id="   ", status="supported"), T("manage_hypotheses", hypothesis_id="h1"),
        T("manage_hypotheses", hypothesis_id="h1", status=""), T("manage_hypotheses", hypothesis_id="h1", status="confirmed"),
        T("manage_hypotheses", hypothesis_id="h1", status="needs_evidence"),
        T("manage_hypotheses", hypothesis_id="h1", status=" Need_Evidence "),
        T("manage_hypotheses", hypothesis_id=1, status="POSSIBLE"), T("manage_hypotheses", hypothesis_id=2.0, status="rejected"),
        T("manage_hypotheses", hypothesis_id=["h1"], status="rejected"), T("manage_hypotheses", hypothesis_id=True, status="supported"),
        T("manage_hypotheses", hypothesis_id="h1", status="supported", reason=5, finding_id=1),
        T("manage_hypotheses", hypothesis_id="h1", status="supported", reason=["r", 1], finding_id=None),
        T("manage_hypotheses", hypothesis_id="h1", status="supported", reason="   "),
        # plan_investigation
        T("plan_investigation", question=None, finding_id=None), T("plan_investigation", question=5, finding_id=2),
        T("plan_investigation", question=["migration", 1], finding_id={"a": "b"}),
        T("plan_investigation", question="  Deadline  ", finding_id="  BLOCK  "), T("plan_investigation", question=True),
        # detect_contradictions
        T("detect_contradictions", hypothesis=None, metrics=None), T("detect_contradictions", hypothesis=5, metrics=[1]),
        T("detect_contradictions", hypothesis=["mutex"], metrics="execution=5"),
        T("detect_contradictions", hypothesis="  mutex  ", metrics={"mutex_hold": 0, "hold": 0}),
        T("detect_contradictions", hypothesis={"h": "migration"}, metrics={"migrations": 0}),
        # assess_evidence_sufficiency / score_investigation: tools_run
        T("assess_evidence_sufficiency"), T("assess_evidence_sufficiency", tools_run=None),
        T("assess_evidence_sufficiency", tools_run="investigate"), T("assess_evidence_sufficiency", tools_run={"a": 1}),
        T("assess_evidence_sufficiency", tools_run=5), T("assess_evidence_sufficiency", tools_run=0),
        T("assess_evidence_sufficiency", tools_run=""), T("assess_evidence_sufficiency", tools_run=False),
        T("assess_evidence_sufficiency", tools_run=[1, None, True, 2.5, "", "x", 0, False]),
        T("assess_evidence_sufficiency", tools_run=[["nested", 1], {"k": "v"}, [None, True, 1.0, "q'uote"]]),
        T("score_investigation"), T("score_investigation", tools_run="investigate"), T("score_investigation", tools_run={"a": 1}),
        T("score_investigation", tools_run=3), T("score_investigation", tools_run=None, elapsed_s=None),
        T("score_investigation", tools_run=[1, None, True, 2.5, "", "investigate", ["assess_evidence_sufficiency"]]),
        T("score_investigation", tools_run=[["nested", 1], {"k": "v"}, None]),
        T("score_investigation", tools_run=["Investigate", " investigate"]),
        T("score_investigation", tools_run=["assess_evidence_sufficiency"] + ["x"] * 9),
        T("score_investigation", tools_run=["manage_hypotheses"]), T("score_investigation", tools_run=["x"] * 40),
        # score_investigation: elapsed_s
        T("score_investigation", elapsed_s=""), T("score_investigation", elapsed_s=0), T("score_investigation", elapsed_s=0.4),
        T("score_investigation", elapsed_s=12.5), T("score_investigation", elapsed_s=39.999), T("score_investigation", elapsed_s=40),
        T("score_investigation", elapsed_s=40.5), T("score_investigation", elapsed_s=1e9), T("score_investigation", elapsed_s=-5),
        T("score_investigation", elapsed_s=-0.5), T("score_investigation", elapsed_s=-1000), T("score_investigation", elapsed_s="7.5"),
        T("score_investigation", elapsed_s=" 99 "), T("score_investigation", elapsed_s="1_0"), T("score_investigation", elapsed_s="abc"),
        T("score_investigation", elapsed_s=[1]), T("score_investigation", elapsed_s={"s": 1}), T("score_investigation", elapsed_s=True),
        T("score_investigation", elapsed_s=False), T("score_investigation", elapsed_s="  "),
        T("score_investigation", elapsed_s="nan"), T("score_investigation", elapsed_s="inf"),
        T("score_investigation", elapsed_s="-inf"), T("score_investigation", elapsed_s="1e999"),
        T("score_investigation", elapsed_s="-Infinity", tools_run=["a", "b"]), T("score_investigation", elapsed_s="NaN", tools_run=["a"]),
        T("score_investigation", tools_run=["a", "b", "c"], elapsed_s=3.75), T("score_investigation", tools_run=["a"] * 4, elapsed_s=3.75),
        T("score_investigation", tools_run=["a"] * 20, elapsed_s=25), T("score_investigation", tools_run=["a"] * 16, elapsed_s=35.5),
        # score_investigation: conclusion / confidence
        T("score_investigation", conclusion=f"  {task} is the cause  ", confidence="HIGH"),
        T("score_investigation", conclusion=task.upper(), confidence="very high"), T("score_investigation", conclusion=5, confidence=5),
        T("score_investigation", conclusion=["x"], confidence=["high"]), T("score_investigation", conclusion=None, confidence=None),
        T("score_investigation", confidence="med"), T("score_investigation", confidence="m"), T("score_investigation", confidence="L"),
        T("score_investigation", confidence="medium_high"), T("score_investigation", confidence="no idea"),
        T("score_investigation", confidence="sort of medium"), T("score_investigation", confidence="rather low"),
        T("score_investigation", confidence="mid"), T("score_investigation", confidence="h"),
        T("score_investigation", confidence=0.9), T("score_investigation", confidence={"band": "low"}),
        # the argument-free ones ignore whatever they get
        T("cluster_findings", limit=3, task="x"), T("generate_fingerprint", metrics={"migrations": 50}),
        T("build_causal_chain", events=[{"t": 1}]), TA("cluster_findings", None), TA("generate_fingerprint", []),
        TA("build_causal_chain", "text"),
        # generate_experiment_plan
        T("generate_experiment_plan", task=None, limit=None), T("generate_experiment_plan", task=5, limit=0),
        T("generate_experiment_plan", task=["T[1]"], limit=-1), T("generate_experiment_plan", task="   ", limit=9),
        T("generate_experiment_plan", limit="2"), T("generate_experiment_plan", limit="abc"),
        T("generate_experiment_plan", limit=2.9), T("generate_experiment_plan", limit=[4]),
        T("generate_experiment_plan", limit=[1, 2]), T("generate_experiment_plan", limit={"n": 2}),
        T("generate_experiment_plan", limit=True), T("generate_experiment_plan", limit=" 1 plan"),
        T("generate_experiment_plan", limit=100), T("generate_experiment_plan", limit="-2"),
        T("generate_experiment_plan", limit=1e3), T("generate_experiment_plan", limit=""),
        T("generate_experiment_plan", task=f" {task} ", limit=4),
        *[T(tool, limit=lim) for tool in ("generate_experiment_plan", "find_similar_investigations") for lim in LIMITS],
        # regression_localize labels
        T("regression_localize", label_a="   ", label_b=""), T("regression_localize", label_a=0, label_b=False),
        T("regression_localize", label_a=" A side ", label_b={"b": 1}), T("regression_localize", label_a=1.5, label_b=[1, "b"]),
        # record_experiment_outcome is in store_steps; names that are not tools of this window
        T("no_such_tool"), T("explain_findings"),
    ]


# -------------------------------------------------------------------- steps

def held_findings(info):
    """The trace's Analysis Findings as a hand-made list. With `findings:
    null` the window analyses the trace again on every call (0.1 s on the
    large samples), so only `live_steps` and a few others run that way; the
    long sections run over this copy of the same findings."""
    found = info["findings"]
    try:
        json.dumps(found, allow_nan=False)
    except (TypeError, ValueError):
        return WARM
    return found if all(isinstance(f, dict) for f in found) else WARM


def live_steps(info):
    """Every tool over the findings the window makes of the trace itself:
    whole trace, then Statistics limited to two cursors."""
    t0, span = info["t0"], info["span"]
    task = info["tasks"][0] if info["tasks"] else "Runner[1]"
    lo, hi = t0 + span // 4, t0 + span // 2
    calls = [
        T("explain_finding"), T("explain_finding", finding_id="1", level="deep"),
        T("explain_finding", finding_id="2", level="quick"), T("explain_finding", finding_id="no_such_finding"),
        T("interpret_query", question="why is it slow"), T("interpret_query", question=f"optimize {task}"),
        T("manage_hypotheses", hypothesis_id="h1", status="supported"),
        T("manage_hypotheses", hypothesis_id="2", status="rejected", finding_id="2", reason="ruled out"),
        T("plan_investigation"), T("plan_investigation", question="migration mutex deadline", finding_id="1"),
        T("detect_contradictions"),
        T("detect_contradictions", hypothesis="mutex contention and migration thrash",
          metrics={"execution": 9, "blocking": 1, "migrations": 0, "mutex_hold": 0}),
        T("assess_evidence_sufficiency"), T("assess_evidence_sufficiency", tools_run=TOOLS12[:4]),
        T("cluster_findings"), T("generate_fingerprint"), T("build_causal_chain"),
        T("generate_experiment_plan"), T("generate_experiment_plan", task=task, limit=8),
        T("score_investigation"),
        T("score_investigation", tools_run=TOOLS12[:5], elapsed_s=12.5, conclusion=f"{task} is the cause", confidence="High"),
        T("regression_localize"), T("validate_experiment", expected={"migrations": -50}),
        T("find_similar_investigations"),
        T("record_experiment_outcome", change=f"pin {task}", predicted="migrations -50%", actual="migrations -48%"),
        T("find_similar_investigations", limit=3),
    ]
    out = [H(findings=None)] + calls
    out += [H(cursors=[hi, lo], scope_to_cursors=True)] + calls
    out += [H(cursors=[lo], scope_to_cursors=True), T("cluster_findings"), T("interpret_query", question="what happened"),
            H(cursors=[], scope_to_cursors=False)]
    if info["has_b"]:
        # The last compare as the compare_performance tool itself leaves it.
        out += [T("compare_performance"), T("validate_experiment"), T("validate_experiment", expected={"migrations": -50}),
                T("regression_localize"), T("regression_localize", label_a="before", label_b="after"),
                H(last_compare=None)]
    return out


def trace_steps(info):
    """The whole matrix over the trace's findings, then interpret_query's
    cursor window."""
    t0, span = info["t0"], info["span"]
    held = held_findings(info)
    out = [H(findings=held)] + matrix(held, info)
    for cursors in ([t0 + 10], [t0 + 10, t0 + span // 2], [t0 + span // 2, t0 + 10, t0 + span // 3],
                    [t0 + 7, t0 + 7], [t0 - 5, t0 + span * 2], []):
        out.append(H(cursors=cursors))
        out += [T("interpret_query", question=q) for q in ("why is it slow", "compare before and after")]
    return out


def handmade_steps(info):
    out = [H(restart=True, settings={"experiment_outcomes": ""})]
    for name, findings in SETS:
        out.append(H(findings=findings))
        out += matrix(findings, info, full=name in ("odd", "many", "families", "hot"),
                      skip=("manage_hypotheses",) if name == "marks" else ())
    for findings in CHAINS.values():
        out += [H(findings=findings), T("build_causal_chain"), T("plan_investigation"), T("cluster_findings"),
                T("generate_fingerprint"), T("generate_experiment_plan"), T("detect_contradictions"),
                T("assess_evidence_sufficiency", tools_run=["a", "b", "c", "d", "e", "f"]),
                T("score_investigation", tools_run=["investigate", "detect_contradictions"], conclusion="none")]
    return out


def steps(info):
    out = live_steps(info)
    out += trace_steps(info)
    out += compare_steps(info)
    out += handmade_steps(info)
    # The validator, over hand-made findings and then the trace's.
    out += [H(findings=JUMPS)] + validator_steps(info) + [H(findings=held_findings(info))] + validator_steps(info)
    # Last, so that its final steps decide the settings text that is compared.
    out += store_steps(info)
    return out
