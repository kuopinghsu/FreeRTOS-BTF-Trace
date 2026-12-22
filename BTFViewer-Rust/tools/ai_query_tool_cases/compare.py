"""Steps for the tools that read more than one tab: trigger_compare,
compare_performance, regression_explain, analyze_traces (and the
`[ai] baseline_profile` they keep up to date)."""
import json
import os


def steps(info):
    t0, span = info["t0"], info["span"]
    name_a = os.path.basename(str(getattr(info["trace"], "source_path", "") or ""))
    out = []

    def call(tool, **args):
        out.append({"tool": tool, "args": args})

    def state():
        out.append({"state": None})

    pairs = [{}, {"tab_a": "1", "tab_b": "0"}, {"tab_a": "0"}, {"tab_b": "1"}, {"tab_a": 1, "tab_b": 0},
             {"tab_a": " 1 ", "tab_b": "+0"}, {"tab_a": "0", "tab_b": "0"}, {"tab_a": "1"},
             {"tab_a": "7", "tab_b": "-1"}, {"tab_a": "no such tab"}, {"tab_a": "EXAMPLE", "tab_b": "btf"},
             {"tab_a": "example", "tab_b": "stress"}, {"tab_a": ".gz", "tab_b": "0_0"}, {"tab_a": "it's \"x\""},
             {"tab_a": "TICKLESS", "tab_b": "trace"}, {"tab_a": "0.0", "tab_b": "１"}]
    for p in pairs:
        call("trigger_compare", **p)
    for p in pairs[:8] + pairs[9:12]:
        call("compare_performance", **p)
    state()
    for p in pairs[:3] + pairs[6:8]:
        call("regression_explain", **p)
    call("analyze_traces")
    call("analyze_traces", extra="ignored")
    state()
    # cursors on one tab, then both (a point range, a real one, more than two)
    for cur_a, cur_b in ([[t0 + span // 5, t0 + span // 2], []],
                         [[t0 + span // 2, t0 + span // 5, t0 + span // 3], [5, 5]],
                         [[t0 + span // 4], [0, 10 ** 15]],
                         [[t0 + span // 10, t0 + span // 10 + max(1, span // 50)], [t0 + span // 3, t0 + span // 2]]):
        out.append({"host": {"cursors": cur_a, "cursors_b": cur_b}})
        call("trigger_compare")
        call("compare_performance")
        call("compare_performance", tab_a="1", tab_b="0")
        call("regression_explain")
        call("analyze_traces")
    out.append({"host": {"scope_to_cursors": True}})
    call("compare_performance")
    call("regression_explain", tab_a="1", tab_b="0")
    state()
    out.append({"host": {"scope_to_cursors": False, "cursors": [], "cursors_b": []}})
    # hand-made findings: the tasks named in them feed the baseline profile
    tasks = info["tasks"]
    made = [
        [],
        [{"severity": "warning", "title": f"WCET spike {t}", "text": f"{t} ran long", "task": t,
          "evidence": [{"label": "exec: max", "time": t0 + 10}]} for t in tasks[:14]],
        [{"severity": "error", "title": "Migration thrash", "text": "no task named here"},
         {"severity": "info", "title": "x", "text": "y", "task": "  "},
         {"severity": "warning", "title": "Unknown", "text": "z", "task": "NoSuchTask[9999]"},
         {"severity": "warning", "title": "Dup", "text": "z", "task": tasks[0] if tasks else "T"},
         {"severity": "warning", "title": "Dup2", "text": "z", "task": tasks[0] if tasks else "T"}],
    ]
    for f in made:
        out.append({"host": {"findings": f, "settings": {"baseline_profile": ""}}})
        call("compare_performance")
        state()
        call("regression_explain")
        call("analyze_traces")
        state()
    out.append({"host": {"findings": None}})
    # what the stored profile may hold
    profiles = [
        "not json", "[1, 2]", "null", "{}", '{"version": "x"}', '{"version": 2.9, "samples": "4"}',
        '{"samples": null, "tasks": []}', '{"tasks": [1]}', '{"tasks": "abc"}', '{"tasks": {"T": 5, "U": {"k": 1, "wcet_us": {"n": 2}}}}',
        json.dumps({"version": 3, "samples": 7, "extra": "dropped", "tasks": {
            (tasks[0] if tasks else "T"): {"wcet_us": {"n": 2, "mean": 10.5, "m2": 0.5, "note": "kept"},
                                           "blocking_us": {"n": "3", "mean": "1.5", "m2": True},
                                           "migrations": {"mean": 2}, "odd": {"a": 1}}}}),
        json.dumps({"tasks": {(tasks[0] if tasks else "T"): {"wcet_us": {"n": None}}}}),
        json.dumps({"tasks": {(tasks[0] if tasks else "T"): {"wcet_us": {"n": 1, "mean": "abc"}}}}),
        # (no NaN / Infinity here: Python's json reads them, serde_json cannot hold them)
        json.dumps({"tasks": {(tasks[0] if tasks else "T"): {"wcet_us": {"n": 1.7, "mean": 1e120, "m2": 1e-300}}}}),
        '{"version": 0, "samples": 0, "tasks": {"Ünï[1]": {"wcet_us": {"n": 1, "mean": 3, "m2": 0}}}}',
    ]
    for p in profiles:
        out.append({"host": {"settings": {"baseline_profile": p}}})
        call("compare_performance")
        state()
    call("analyze_traces")
    state()
    return out
