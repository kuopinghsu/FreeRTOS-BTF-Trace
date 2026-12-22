#!/usr/bin/env python3
"""Dump the Python Trace Compare data layer for parity with
`btf-compare-dump` (tools/compare_parity.sh runs both and diffs them).

    python3 tools/compare_dump.py TRACE [TRACE] OUT.jsonl
        [--lo-a L --hi-a H] [--lo-b L --hi-b H]

TRACE arguments are resolved exactly like `python -m btf_viewer_pkg compare`
(two paths, or one .zip holding two .btf members). One JSON line per record:
{"k": key, "v": value}. Floats are written as their Python repr() so the
Rust side has to reproduce them digit for digit.

Records, for both table variants ("full" = row_limit/top_limit None as the
export uses, "default" = the dialog's 15/10 caps):
  table.<name>     every row: [cell, str(cell), compare_cell_sort_key(cell)]
  lt.<name>        per column, `_StatsSortItem.__lt__` both ways for each
                   adjacent row pair ("10" = a<b, not b<a)
  shared           shared_patterns dicts (raw cells, without "worst")
  evidence.<key>   raw evidence rows + format_evidence_cell text
  charts.<key>     evidence['_charts'] items
  shape, notable (compare_notable_changes(t, 8)), strip
  (compare_summary_strip(t, 4)), chart.* (chart-row helpers), paired.*
  (_paired_bar_items for the dialog charts), mig.<view>.<filter>.<sort>.<fam>
  (filter_compare_migration_rows)
plus a "deadline" variant (dialog caps, 1 ms budgets for the first three
Response P99 tasks, listed in the "deadlines" record) and trends.current
(`_current_trend_rows` over [A, B]).
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(HERE, "..", "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import parser as P  # noqa: E402
from btf_viewer_pkg import ux_explore as U  # noqa: E402
from btf_viewer_pkg import compare_evidence as E  # noqa: E402
from btf_viewer_pkg import cli as C  # noqa: E402

try:  # the real Qt sort item when the package imports cleanly
    from btf_viewer_pkg.stats import _StatsSortItem as _SortItem  # noqa: E402

    def item_lt(ta, ka, tb, kb):
        return _SortItem(ta, ka) < _SortItem(tb, kb)
except Exception:  # pragma: no cover - same rule as _StatsSortItem.__lt__
    def item_lt(ta, ka, tb, kb):
        if isinstance(ka, (int, float)) and isinstance(kb, (int, float)):
            return ka < kb
        return str(ka).lower() < str(kb).lower()

TABLES = ["summary", "top", "core_util", "migrations", "execution", "blocking",
          "inter_arrival", "preemption", "sync", "response", "mutex_block", "trends"]
PAIRED = [("top", 12, False), ("execution", 10, True), ("blocking", 10, True),
          ("inter_arrival", 10, True), ("mutex_block", 10, False), ("core_util", 16, False)]


def fl(v):
    return repr(float(v))


def cell(v):
    if v is None:
        return {"t": "n"}
    if isinstance(v, bool):
        return {"t": "b", "v": v}
    if isinstance(v, int):
        return {"t": "i", "v": v}
    if isinstance(v, float):
        return {"t": "f", "v": repr(v)}
    if isinstance(v, str):
        return {"t": "s", "v": v}
    if isinstance(v, list) and all(isinstance(x, str) for x in v):
        return {"t": "l", "v": list(v)}
    return {"t": "?", "v": repr(v)}


def skey(v):
    k = U.compare_cell_sort_key(v)
    if isinstance(k, (int, float)) and not isinstance(k, bool):
        return ["n", fl(k)]
    return ["s", str(k)]


def table_rows(rows):
    return [[[cell(v), str(v), skey(v)] for v in row] for row in rows]


def lt_checks(rows):
    ncol = max((len(r) for r in rows), default=0)
    out = []
    for c in range(ncol):
        bits = []
        for i in range(len(rows) - 1):
            a, b = rows[i], rows[i + 1]
            if c >= len(a) or c >= len(b):
                bits.append("--")
                continue
            ta, tb = str(a[c]), str(b[c])
            ka, kb = U.compare_cell_sort_key(a[c]), U.compare_cell_sort_key(b[c])
            bits.append(("1" if item_lt(ta, ka, tb, kb) else "0")
                        + ("1" if item_lt(tb, kb, ta, ka) else "0"))
        out.append("".join(bits))
    return out


def chart_row(r):
    d = r.get("delta")
    return {
        "label": str(r.get("label", "")),
        "a": fl(r.get("a", 0.0)),
        "b": fl(r.get("b", 0.0)),
        "cand": fl(r["cand"]) if "cand" in r else None,
        "delta": fl(d) if isinstance(d, (int, float)) and not isinstance(d, bool) else fl(0.0),
        "change": str(r.get("change", "")),
        "status": str(r.get("status", "")),
    }


def notable_row(r):
    return {k: (fl(r[k]) if k == "signed" else str(r.get(k, "")))
            for k in ("status", "label", "metric", "a", "b", "delta", "change",
                      "signed", "kind", "section", "task")}


def notable_out(n):
    ident = n.get("identity") or {}
    comp = n.get("comparability") or {}
    inv = n.get("investigate") or {}
    return {
        "verdict": n.get("verdict"),
        "verdict_label": n.get("verdict_label"),
        "verdict_tone": n.get("verdict_tone"),
        "verdict_bullets": [{k: b.get(k) for k in ("label", "change", "status")}
                            for b in n.get("verdict_bullets") or []],
        "comparable": bool(comp.get("comparable", True)),
        "comparability_warnings": list(comp.get("warnings") or []),
        "identity_a": {k: str((ident.get("a") or {}).get(k, "")) for k in ("file", "span", "tick_mode")},
        "identity_b": {k: str((ident.get("b") or {}).get(k, "")) for k in ("file", "span", "tick_mode")},
        "cards": {k: int((n.get("cards") or {}).get(k, 0)) for k in
                  ("regressions", "improvements", "significant", "warnings", "comparability")},
        "rows": [notable_row(r) for r in n.get("rows") or []],
        "warnings": list(n.get("warnings") or []),
        "next_investigation": n.get("next_investigation"),
        "small_omitted_count": int(n.get("small_omitted_count") or 0),
        "investigate": {k: str(inv.get(k, "")) for k in ("section_id", "task", "label", "section_label")},
    }


def strip_out(s):
    return {
        "headline": [[h["label"], h["delta"]] for h in s.get("headline") or []],
        "regressions": [notable_row(r) for r in s.get("regressions") or []],
        "improvements": [notable_row(r) for r in s.get("improvements") or []],
        "notable": notable_out(s.get("notable") or {}),
        "warnings": list(s.get("warnings") or []),
        "why": s.get("why"),
    }


def dump_tables(emit, tag, t, name_a, name_b):
    for name in TABLES:
        rows = t.get(name) or []
        emit(f"{tag}.table.{name}", table_rows(rows))
        emit(f"{tag}.lt.{name}", lt_checks(rows))
    emit(f"{tag}.shared", [{k: cell(v) for k, v in r.items() if k != "worst"}
                           for r in t.get("shared_patterns") or []])
    ev = t.get("evidence") or {}
    for key, *_ in E.COMPARE_EVIDENCE:
        emit(f"{tag}.evidence.{key}", [[[cell(v), E.format_evidence_cell(key, v, i)]
                                        for i, v in enumerate(row)] for row in ev.get(key, [])])
    charts = ev.get("_charts") or {}
    emit(f"{tag}.charts.keys", list(charts))
    for key, items in charts.items():
        emit(f"{tag}.charts.{key}", [[it["label"], fl(it["a"]), fl(it["b"])] for it in items])
    sh = t.get("shape") or {}
    emit(f"{tag}.shape", {k: sh.get(k) for k in
                          ("cores_a", "cores_b", "task_names_a", "task_names_b", "span_a_ns", "span_b_ns")})
    emit(f"{tag}.notable", notable_out(U.compare_notable_changes(t, 8, name_a, name_b)))
    emit(f"{tag}.strip", strip_out(U.compare_summary_strip(t, 4, name_a, name_b)))
    emit(f"{tag}.chart.core_util", [chart_row(r) for r in U.compare_core_util_chart_rows(t)])
    emit(f"{tag}.chart.p99", [chart_row(r) for r in U.compare_p99_delta_chart_rows(t, 12)])
    emit(f"{tag}.chart.summary", [chart_row(r) for r in U.compare_summary_change_bar_rows(t, 8)])
    emit(f"{tag}.chart.mig_heatmap", [chart_row(r) for r in U.compare_migration_heatmap_rows(t.get("migrations") or [], 12)])
    for key, limit, by_delta in PAIRED:
        items = charts.get(key, t.get(key) or [])
        emit(f"{tag}.paired.{key}", [chart_row(r) for r in U._paired_bar_items(items, limit=limit, sort_by_delta=by_delta)])
    mig = t.get("migrations") or []
    fams = U.compare_migration_families(mig)
    for view in ("count", "dwell", "cores"):
        for filt in ("top", "changed", "regressed", "all"):
            for sort_by in ("abs", "rel"):
                for fam in [""] + fams[:1]:
                    r = U.filter_compare_migration_rows(mig, view, filt, fam, 10, sort_by)
                    emit(f"{tag}.mig.{view}.{filt}.{sort_by}.{fam or '-'}", {
                        "headers": r["headers"],
                        "rows": [[[cell(v), str(v)] for v in row] for row in r["rows"]],
                        "families": r["families"], "shown": r["shown"], "total": r["total"],
                    })


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("paths", nargs="+")
    for k in ("lo-a", "hi-a", "lo-b", "hi-b"):
        ap.add_argument("--" + k, type=int, default=None)
    args = ap.parse_args()
    traces, out_path = args.paths[:-1], args.paths[-1]
    path_a, path_b, err = C._cli_resolve_compare_traces(traces)
    if err:
        sys.exit(err)
    ta, err_a = C._cli_load_trace(path_a)
    tb, err_b = C._cli_load_trace(path_b)
    if err_a or err_b:
        sys.exit(err_a or err_b)
    name_a, name_b = P._trace_display_name(path_a), P._trace_display_name(path_b)
    lo_a, hi_a, lo_b, hi_b = args.lo_a, args.hi_a, args.lo_b, args.hi_b
    with open(out_path, "w", encoding="utf-8") as fh:
        def emit(k, v):
            fh.write(json.dumps({"k": k, "v": v}, ensure_ascii=False) + "\n")
        full = P._build_trace_compare_rows(ta, tb, lo_a, hi_a, lo_b, hi_b,
                                           row_limit=None, top_limit=None)
        dump_tables(emit, "full", full, name_a, name_b)
        default = P._build_trace_compare_rows(ta, tb, lo_a, hi_a, lo_b, hi_b)
        dump_tables(emit, "default", default, name_a, name_b)
        # Deadlines (the dialog's per-task budgets): 1 ms for the first three
        # Response P99 tasks so misses and deadline anomalies show up. The first
        # by its plain name, which stands for every task of that name.
        dl = {str(row[0]): 1_000_000 for row in (full.get("response") or [])[:3]}
        dl = {P._parse_task_name(name)[2] if i == 0 else name: ns for i, (name, ns) in enumerate(dl.items())}
        emit("deadlines", dl)
        dlt = P._build_trace_compare_rows(ta, tb, lo_a, hi_a, lo_b, hi_b, deadlines=dl)
        dump_tables(emit, "deadline", dlt, name_a, name_b)
        trends = P._compare_trend_table_rows(P.cross_trace_trends([
            {"name": os.path.basename(path_a), "snap": P._trace_summary_snapshot(ta, lo_a, hi_a)},
            {"name": os.path.basename(path_b), "snap": P._trace_summary_snapshot(tb, lo_b, hi_b)},
        ]))
        emit("trends.current", table_rows(trends))


if __name__ == "__main__":
    main()
