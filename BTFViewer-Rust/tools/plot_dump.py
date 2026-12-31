#!/usr/bin/env python3
"""Dump the Python metrics-plot data for parity with `btf-plot-dump`.

Usage (tools/plot_parity.sh runs it for every trace):

    python3 tools/plot_dump.py TRACE OUT.jsonl [--lo L --hi H] [--kinds REGEX]
                                               [--tags JSON]

One JSON line per plot request: the request (kind, mk, preemptor,
interval_id, mutex_object), the title, colour, every point's (x, y), a
sample of points with mark_ns / note / payload class / endpoints / colour,
the scatter reference statistics + axis labels, and the histogram model in
all four scale modes. Requests come from enumerating the trace: tasks,
cores, pairs, preemptors, IRQs, sync objects, mutex waits, intervals and
tag channels. `--tags` gives every tag channel these settings, for example
'{"format": "float32", "scale": "log2"}'.
"""
import argparse
import json
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(HERE, "..", "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import stats as S  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf, _tag_preferences  # noqa: E402

TASK_LIMIT = 40     # merge keys per task kind
NOTE_SAMPLES = 300  # points per plot with mark / note / payload


def sample_indexes(n):
    if n <= NOTE_SAMPLES:
        return list(range(n))
    return sorted({i * (n - 1) // (NOTE_SAMPLES - 1) for i in range(NOTE_SAMPLES)})


def hexcolor(c):
    if c is None:
        return None
    if isinstance(c, str):
        q = S.QColor(c)
    else:
        q = S.QColor(c)
    return q.name().upper()


def num(v):
    if isinstance(v, bool):
        return v
    if isinstance(v, (int, float)):
        return v
    return v


def hist_dump(model):
    if not model:
        return None
    return {
        "summary": model["summary"],
        "effective_mode": model["effective_mode"],
        "caption": model["caption"],
        "plot_w": model["plot_w"],
        "plot_h": model["plot_h"],
        "n": model["n"],
        "bars": [list(b) for b in model["bars"]],
        "x_ticks": [list(t) for t in model["x_ticks"]],
        "y_ticks": [list(t) for t in model["y_ticks"]],
        "cdf_points": [list(p) for p in model["cdf_points"]],
        "cdf_ticks": [list(t) for t in model["cdf_ticks"]],
        "ref_lines": [[x, lbl, c.name().upper()] for x, lbl, c in model["ref_lines"]],
        "sigma_band": list(model["sigma_band"]) if model["sigma_band"] else None,
        "log_y": model["log_y"],
        "max_count": model["max_count"],
    }


# What a user does to a histogram, one after the other: a zoom at a share of
# the chart's width, or a move by a share of it.
ZOOM_STEPS = (("zoom", 0.5, 1.15), ("zoom", 0.3, 4.0), ("pan", 0.25, 0), ("zoom", 0.8, 40.0),
              ("pan", -0.4, 0), ("zoom", 0.1, 1e6), ("zoom", 0.5, 1 / 1.5), ("pan", 30.0, 0),
              ("zoom", 0.6, 1e-2), ("zoom", 0.5, 1e-9))


def zoom_dump(build, ts, y_as_time):
    """The model after each of ZOOM_STEPS, the way there is to zoom on, and
    the tip of its first bar."""
    out, view = [], None
    for what, at, factor in ZOOM_STEPS:
        model = build(view)
        if what == "zoom":
            view = S._hist_zoom_view(model, model["margin_left"] + at * model["plot_w"], factor)
        elif view:
            view = S._hist_pan_view(model, view, at)
        model = build(view)
        bar = model["bars"][0] if model["bars"] else None
        tip = bar and list(S._hist_bar_tip_lines(*bar[4:], model["n"], ts, value_as_time=y_as_time,
                                                 decimals=model["bin_decimals"]))
        out.append([list(view) if view else None, list(S._hist_can_zoom(model)), tip, hist_dump(model)])
    return out


def scatter_dump(pts, ts, y_as_time, prefs):
    """Reference lines and axis labels exactly as _ScatterWidget.paintEvent."""
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    if y_as_time:
        y0, y1 = 0, (max(ys) if max(ys) > 0 else 1)
        chart = inv = (lambda v: v)
    else:
        y0, y1 = S._tag_axis_bounds(ys, prefs)
        chart = lambda v: S._tag_transform(v, prefs)  # noqa: E731
        inv = lambda v: S._tag_inverse(v, prefs)  # noqa: E731
    vals = sorted(ys)
    n = len(vals)
    p5 = vals[min(n - 1, math.ceil(n * 0.05) - 1)]
    p50 = vals[min(n - 1, math.ceil(n * 0.50) - 1)]
    avg = sum(ys) / len(ys)
    std = math.sqrt(sum((v - avg) ** 2 for v in ys) / n)
    p95 = vals[min(n - 1, math.ceil(n * 0.95) - 1)]
    ylabels = []
    for fi in range(5):
        val = inv(chart(y0) + (chart(y1) - chart(y0)) * fi / 4)
        ylabels.append(S._format_time(val, ts, decimals=1)
                       if y_as_time else S._format_tag_value(val))
    x0, x1 = min(xs), max(xs)
    xspan = max(x1 - x0, 1)
    xticks = [x0 + xspan * fi / 2 for fi in range(3)]
    decimals = S._hist_view_decimals(xticks, ts) if x1 > x0 else 1
    xlabels = [S._format_time(v, ts, decimals=decimals) for v in xticks]
    return {"p5": p5, "p50": p50, "avg": avg, "stddev": std, "p95": p95,
            "y0": y0, "y1": y1, "ylabels": ylabels, "xlabels": xlabels}


def requests(trace, panel, lo, hi):
    mks = list(trace.seg_map_by_merge_key.keys())[:TASK_LIMIT]
    for kind in ("exec", "block", "inter", "response", "dispatch", "activation",
                 "ready_gap", "mig_dwell", "mig_rate", "mig_gap"):
        for mk in mks:
            yield {"kind": kind, "mk": mk}
    ranks = S.preemptor_ranking(S.preemption_pairs(panel._ux_events(trace, lo, hi)), 16)
    for rec in ranks:
        mk = str(rec.get("mk") or "")
        if not mk:
            continue
        yield {"kind": "preempt", "mk": mk}
        for top in (rec.get("top") or [])[:3]:
            pre = str(top.get("task") or top.get("mk") or "")
            if pre:
                yield {"kind": "preempt", "mk": mk, "preemptor": pre}
    pairs = []
    for m in trace.migrations:
        key = (m.from_core, m.to_core)
        if key not in pairs:
            pairs.append(key)
    for fc, tc in pairs[:24]:
        for kind in ("pair_gap", "pair_rate"):
            yield {"kind": kind, "mk": S._pair_plot_key(fc, tc)}
    for core in trace.core_names:
        for kind in ("switch_overhead", "idle"):
            yield {"kind": kind, "mk": core}
    for n in range(0, len(trace.core_names) + 1):
        yield {"kind": "concurrency", "mk": str(n)}
    for row in S.interrupt_latency_rows(trace, lo, hi):
        yield {"kind": "irq_latency", "mk": S.irq_latency_plot_key(row["core"], row["irq"])}
    for key in list((trace.sync_objects or {}).keys()):
        yield {"kind": "sync_hold", "mk": key}
    seen = []
    for w in S.mutex_waits_in_range(trace, lo, hi):
        pair = (str(w.get("waiter_mk") or ""), str(w.get("object") or ""))
        if all(pair) and pair not in seen:
            seen.append(pair)
    for wk, obj in seen[:40]:
        yield {"kind": "mutex_wait", "mk": wk, "mutex_object": obj}
    for mk in trace.priority_episodes_by_mk:
        yield {"kind": "priority", "mk": mk}
    for iid in trace.interval_ids:
        yield {"kind": "interval", "mk": iid, "interval_id": iid}
    for ch in trace.tag_channels:
        yield {"kind": "tag", "mk": ch}
        yield {"kind": "tag_interval", "mk": ch}
    yield {"kind": "tick", "mk": "__tick_dist__"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("out")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    ap.add_argument("--kinds", default="")
    ap.add_argument("--tags", default="")
    a = ap.parse_args()
    trace = _parse_btf(a.trace)
    if a.tags:
        trace.tag_representations = {ch: _tag_preferences(json.loads(a.tags)) for ch in trace.tag_channels}
    panel = S._StatsPanel.__new__(S._StatsPanel)
    panel._trace = trace
    panel._export_scope_override = (a.lo, a.hi) if a.lo is not None and a.hi is not None else None
    panel._scope_to_cursors = False
    panel._cursor_times = []
    panel._cpu_budget_pct = 0.0
    panel._task_deadlines_ns = {}
    panel._ux_events_key = None
    panel._ux_events_cached = None
    panel._is_dark = True
    lo = hi = None
    rng = panel._stats_range()
    if rng is not None:
        lo, hi, _ = rng
    kinds = re.compile(a.kinds) if a.kinds else None
    ts = trace.time_scale
    with open(a.out, "w", encoding="utf-8") as out:
        for req in requests(trace, panel, lo, hi):
            if kinds and not kinds.fullmatch(req["kind"]):
                continue
            kind, mk = req["kind"], req["mk"]
            panel._plot_preemptor = req.get("preemptor")
            panel._plot_interval_id = req.get("interval_id")
            panel._plot_mutex_object = req.get("mutex_object")
            rec = dict(req)
            built = panel._build_plot_points(trace, mk, kind)
            if built is None:
                rec["none"] = True
                out.write(json.dumps(rec, ensure_ascii=False) + "\n")
                continue
            title, pts, color = built
            rec["title"] = title
            rec["color"] = hexcolor(color)
            rec["preemptor_resolved"] = panel._plot_preemptor if kind == "preempt" else None
            rec["xs"] = [p[0] for p in pts]
            rec["ys"] = [p[1] for p in pts]
            samples = []
            for i in sample_indexes(len(pts)):
                p = pts[i]
                payload = p[2]
                ends = S._plot_point_endpoints(payload)
                note = S._format_plot_point_note(trace, kind, mk, panel._plot_preemptor,
                                                 p[0], p[1], payload)
                samples.append([i, S._plot_point_mark_ns(payload, p[0]), note,
                                type(payload).__name__, list(ends) if ends else None,
                                hexcolor(p[3]) if len(p) >= 4 else None])
            rec["samples"] = samples
            if pts:
                y_as_time = kind not in ("tag",)
                show_var = kind in (
                    "exec", "block", "inter", "response", "dispatch", "switch_overhead",
                    "irq_latency", "activation", "ready_gap", "idle", "sync_hold",
                    "mutex_wait", "concurrency")
                prefs = S._tag_chart_preferences(trace, mk) if kind == "tag" else None
                rec["scatter"] = scatter_dump(pts, ts, y_as_time, prefs)
                values = [p[1] for p in pts]
                rec["hist"] = {
                    mode: hist_dump(S._hist_build_model(values, ts, mode, value_as_time=y_as_time,
                                                        show_variability=show_var))
                    for mode in ("auto", "linear", "percentile", "log")
                }
                rec["zoom"] = {
                    mode: zoom_dump(lambda view, mode=mode: S._hist_build_model(
                        values, ts, mode, value_as_time=y_as_time, show_variability=show_var,
                        view=view), ts, y_as_time)
                    for mode in ("linear", "percentile", "log")
                }
            out.write(json.dumps(rec, ensure_ascii=False) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
