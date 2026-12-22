#!/usr/bin/env python3
"""Dump Python `query_raw_metric` / `search_timeline_hits` results for one trace
(see tools/ai_exec_trace_parity.sh).

    python3 tools/ai_exec_trace_dump.py TRACE [--lo LO --hi HI] -o out.json

Runs a case matrix (every raw metric x a spread of task spellings, full trace
and the --lo/--hi scope; Find queries x every Find mode with annotations)
through btf_viewer_pkg.ai_tools. The Rust side (btf-ai-exec-dump) reads the
cases from this file and must produce the same "result" for each.
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf, _task_display_name  # noqa: E402


def uniq(seq):
    out = []
    for x in seq:
        if x not in out:
            out.append(x)
    return out


def task_spellings(trace):
    mks = list(trace.tasks or [])[:6]
    disp = [_task_display_name(trace.task_repr.get(mk, mk)) for mk in mks]
    out = list(mks)
    out += disp
    if disp:
        out.append(f"{disp[0]} (Core 0)")
        out.append(f"  {disp[0].lower()}  ")
        out.append(disp[0][:2])
    reprs = list(trace.task_repr.values())
    out += reprs[:2]
    # bare numeric ids
    for mk in mks[:3]:
        if mk.startswith("\x00"):
            out.append(mk[1:mk.find("\x00", 1)])
    # tasks with priority-inheritance episodes / migrations (by display name)
    for mk in list(trace.priority_episodes_by_mk or {})[:3] + list(trace.migrations_by_mk or {})[:1]:
        out.append(_task_display_name(trace.task_repr.get(mk, mk)))
    out += ["IDLE0", "idle", "TICK", "CS", "NoSuchTask", "*", "", "999999"]
    return uniq(out)


def findings_text(trace):
    mks = list(trace.tasks or [])[:6]
    disp = [_task_display_name(trace.task_repr.get(mk, mk)) for mk in mks]
    lines = ["Analysis findings (synthetic)"]
    for i, d in enumerate(disp):
        lines.append(f"- [{i}] {d} exceeded its execution budget at jump:{1000 + i}")
        if i % 2 == 0:
            lines.append(f"  {d.upper()} migrated 3x between Core_0 and Core_1")
    if disp:
        lines.append(f"Note: {disp[0].split('[')[0]} is noisy\r\nsecond half line")
    lines.append("Unrelated line about IDLE0 and TICK\x0bvertical-tab line")
    lines.append("")
    return "\n".join(lines)


METRICS = list(T.AI_RAW_METRIC_NAMES) + ["wcet", "Ready-Gap", "irq", "mutex", "bogus"]


def search_queries(trace):
    mks = list(trace.tasks or [])[:4]
    disp = [_task_display_name(trace.task_repr.get(mk, mk)) for mk in mks]
    qs = list(disp)
    if disp:
        qs += [disp[0].lower(), disp[0][:2], disp[0].split("[")[0]]
    qs += mks[:2]
    for ch in list(trace.tag_channels or [])[:2]:
        qs += [ch, "Tag " + ch[3:4] if ch[3:4].isdigit() else "Tag"]
    qs += ["tag", "TAG0_EVENT"]
    qs += [r"^C.*\[\d+\]$", r"T(ASK|mr)", "(", "[a-", "a" * 201, r"Runner|IDLE\d"]
    qs += ["Core_0", "Core_1", "core_1", "mutex", "take", "give", "create", "delete",
           "suspend", "resume", "sem", "queue", "TICK", "trigger", "0x", "spike", "note"]
    for key in list(trace.sync_objects or {})[:2]:
        ptr = key.split(":", 1)[-1]
        qs += [ptr, ptr.upper(), f"take {ptr}"]
    for iid in list(trace.interval_ids or [])[:2]:
        qs += [iid, f"{iid} tid:"]
    qs += ["interval_start", "tid:1", "266", "  ", ""]
    return uniq(qs)


MODES = list(T.AI_FIND_MODES) + ["tag", "Contains", "bogus", "", " tag"]

# Regex-mode corpus for the Python ``re`` -> ``regex`` crate translation
# (btf_core::ai::exec_trace::PyRegex). Constructs the Rust port reports as
# "Regex error" although Python accepts them (look-around, back-references,
# possessive / atomic repeats, the x / a flags, \N{...}) are left out.
REGEX_QUERIES = [
    r"a{,3}", r"{x}", r"a{", r"R{1,2}unner", r"n{2}", r"n{2,}", r"n{,}", r"n{3,1}", r"{3}",
    r"a{}", r"x{99999999999}", r"x{4294967295}", r"x{1,4294967295}",
    r"Runner\Z", r"Runner\z", r"Runner$", r"spike$", r"(?m)spike$", r"(?m)^C", r"^\x00",
    r"\x52unner", r"\x5", r"\u0052unner", r"\U00000052unner", r"\U00110000", r"\122unner",
    r"\0", r"\08", r"\1", r"\8", r"\q", r"\_", r"\-", r"\ ", r"\\", "\\",
    r"[[:alpha:]]", r"[]a]", r"[^]a]", r"[a-]", r"[-a]", r"[\d-z]", r"[z-a]", r"[\w.]+\[\d+\]",
    r"[\s]", r"[\S]", r"[^\W\d]", r"[\b]", r"[\A]", r"[a", r"[\x41-\x5a]", r"[&&]", r"[a--]",
    r"[\8]", r"[\777]", r"[\101-\132]", r"[^\]]", r"[\]]",
    r"(?P<n>Run)ner", r"(?P<1n>x)", r"(?P<n>a)(?P<n>b)", r"(?P<>a)", r"(?<n>L)", r"(?P=n)",
    r"(?Px)", r"(?#comment)Runner", r"(?#unterminated", r"C(?#c)*S",
    r"(?i)runner", r"(?s)C.S", r"(?i)(?m)CS", r"x(?i)y", r"(?i:CS)\[", r"(?-i:cs)",
    r"(?im-s:CS)", r"(?u)CS", r"(?L)CS", r"(?z)", r"(?i-i:x)", r"(?-u:x)", r"(?i", r"(?-",
    r"(?i-:x)", r"(?m:^C)", r"(?-m:^C)",
    r"\p{L}", r"\h", r"a**", r"a*?", r"a+?", r"a??", r"a*??", r"^*", r"\b+", r"$?",
    r"(?:)", r"()", r"(", r")", r"a)", r"(?", r"(?:a|b)*c", r"Runner|", r"|", r"(?:)*",
    r"Core_\d+", r"\bCS\b", r"\d+\.\d+", r"\s+", r"T\x{6D}r", r"\.", r"\$", r"\*",
    r"CS\[\d{1,3}\]", r"(Low|Med)\[", r"Tmr_Svc|Runner", r"^[A-Z]\w*\[\d+\] ",
]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    trace = parse_btf(args.trace)
    lo, hi = args.lo, args.hi
    if lo is None or hi is None:
        span = trace.time_max - trace.time_min
        lo = trace.time_min + int(span * 0.2)
        hi = trace.time_min + int(span * 0.45)
    ftext = findings_text(trace)

    scopes = [(None, None), (lo, hi)]
    if len(trace.segments) <= 5000:
        # odd offsets: on synth-big (timestamps > 2**53) float(t) rounds
        scopes.append((lo + 1, hi + 1))
    raw = []
    for scope in scopes:
        for metric in METRICS:
            tasks = task_spellings(trace)
            if T.normalize_raw_metric(metric) in ("interrupt_latency", ""):
                tasks = tasks[:2]
            for task in tasks:
                res = T.query_raw_metric(trace, task, metric, lo=scope[0], hi=scope[1],
                                         findings_text=ftext)
                raw.append({"task": task, "metric": metric, "lo": scope[0], "hi": scope[1],
                            "result": res})

    span = trace.time_max - trace.time_min
    ann_sets = [
        [],
        [[trace.time_min + span // 3, "Investigate Runner spike"],
         [trace.time_min + span // 2, "mutex take note (Core_0)"],
         [trace.time_min + span // 3, "duplicate time CS note"],
         [trace.time_min + span // 4, "Runner spike\n"]],
    ]
    search = []
    for ai, anns in enumerate(ann_sets):
        for q in search_queries(trace):
            for mode in MODES:
                if ai == 0 and mode not in ("contains", "regex"):
                    continue
                res = T.search_timeline_hits(
                    trace, q, mode, [{"ns": ns, "note": note} for ns, note in anns])
                search.append({"query": q, "mode": mode, "annotations": anns, "result": res})

    for q in REGEX_QUERIES:
        anns = ann_sets[1]
        res = T.search_timeline_hits(
            trace, q, "regex", [{"ns": ns, "note": note} for ns, note in anns])
        search.append({"query": q, "mode": "regex", "annotations": anns, "result": res})

    out = {"trace": args.trace, "lo": lo, "hi": hi, "findings_text": ftext,
           "raw_metric": raw, "search": search}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
