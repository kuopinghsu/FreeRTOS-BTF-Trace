#!/usr/bin/env python3
"""Compare tools/ai_evidence_dump.py output with btf-ai-evidence-dump output.

    python3 tools/ai_evidence_diff.py PY.json RS.json LABEL

Every recorded field of every event (payload JSON, interpreted query,
evidence entry text, fold ids, returned text, context summary, sync count)
and every pure-function check must match byte for byte. Prints one summary
line, plus the first differences (VERBOSE=1: a unified diff for each).
"""
import difflib
import json
import os
import sys

FIELDS = ("payload", "interpreted", "evidence", "fold_ids", "closed_ids", "ret", "summary", "sync_seq")


def show(a, b):
    if not isinstance(a, str) or not isinstance(b, str):
        a, b = json.dumps(a, ensure_ascii=False), json.dumps(b, ensure_ascii=False)
    if os.environ.get("VERBOSE"):
        if a.startswith("{") and b.startswith("{"):
            try:
                a = json.dumps(json.loads(a), ensure_ascii=False, indent=1)
                b = json.dumps(json.loads(b), ensure_ascii=False, indent=1)
            except ValueError:
                pass
        for line in list(difflib.unified_diff(a.splitlines(), b.splitlines(), "py", "rs", lineterm="", n=2))[:60]:
            print("      " + line)
    else:
        i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
        print(f"      py: ...{a[max(0, i - 60):i + 80]!r}")
        print(f"      rs: ...{b[max(0, i - 60):i + 80]!r}")


def main():
    py = json.load(open(sys.argv[1], encoding="utf-8"))
    rs = json.load(open(sys.argv[2], encoding="utf-8"))
    label = sys.argv[3] if len(sys.argv) > 3 else ""
    n_ev = n_ok = n_fields = 0
    shown = 0
    limit = 40 if os.environ.get("VERBOSE") else 12
    bad_ops = {}
    for sp, sr in zip(py["scenarios"], rs["scenarios"]):
        evs_r = sr["events"]
        for k, ep in enumerate(sp["events"]):
            n_ev += 1
            er = evs_r[k] if k < len(evs_r) else {}
            exp = ep["expect"]
            bad = [f for f in FIELDS if exp.get(f) != er.get(f)]
            n_fields += len(FIELDS) - len(bad)
            if not bad:
                n_ok += 1
                continue
            bad_ops[exp["op"]] = bad_ops.get(exp["op"], 0) + 1
            if shown < limit:
                shown += 1
                print(f"  DIFF {label} {sp['name']} #{k} {exp['op']} fields={','.join(bad)}")
                f = bad[0]
                show(exp.get(f), er.get(f))
    if len(py["scenarios"]) != len(rs["scenarios"]):
        print(f"  DIFF {label} scenario count {len(py['scenarios'])} vs {len(rs['scenarios'])}")
    n_pure = p_ok = 0
    for pp, pr in zip(py.get("pure", []), rs.get("pure", [])):
        n_pure += 1
        if pp["expect"] == pr.get("got"):
            p_ok += 1
        elif shown < limit:
            shown += 1
            print(f"  DIFF {label} pure {pp['fn']} args={json.dumps(pp['args'], ensure_ascii=False)[:160]}")
            show(pp["expect"], pr.get("got"))
    ok = n_ok == n_ev and p_ok == n_pure and len(py["scenarios"]) == len(rs["scenarios"])
    extra = f"; mismatched ops {bad_ops}" if bad_ops else ""
    info = py.get("info") or {}
    tools = f", {info.get('tools')} tool results ({len(info.get('skipped') or [])} skipped)" if info else ""
    print(f"{'OK  ' if ok else 'FAIL'} {label}: events {n_ok}/{n_ev}, pure {p_ok}/{n_pure}"
          f"{tools}{extra}")
    for s in (info.get("skipped") or [])[:5]:
        print(f"      skipped tool: {s}")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
