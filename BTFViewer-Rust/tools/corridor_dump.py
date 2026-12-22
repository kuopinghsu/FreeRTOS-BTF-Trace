#!/usr/bin/env python3
"""Dump the Python Migration & Corridor Inspector outputs for parity with
`btf-corridor-dump` (tools/corridor_parity.sh runs it for every trace).

    python3 tools/corridor_dump.py TRACE OUT.jsonl [--lo L --hi H]

One JSON line per record: {"fam": family, "req": request, "out": result}.
The Rust side replays every `req` and writes the same shape. Corridors are
referenced by index into the default model's `all_corridors` (`ci`), tasks
by index into a corridor's `tasks` (`ti`). Dict results are dumped as-is so
a key added on the Python side shows up as a mismatch.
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

TREE_KEYS = [k for k, _ in P._CORRIDOR_TREE_COLS] + ["bogus"]
SORT_KEYS = list(P._CORRIDOR_SORT_KEYS) + ["bogus"]
EVID_FULL = 120       # corridors with every evidence variant
CHUNK = 200           # corridors per record for the bulk families
SYNTH_QUERIES = ["12", "0012", "0xc", "foo", "o", "1", "bar", "[12]", "cs", "x"]


class Out:
    def __init__(self, path):
        self.f = open(path, "w", encoding="utf-8")

    def emit(self, fam, req, out):
        self.f.write(json.dumps({"fam": fam, "req": req, "out": out}, ensure_ascii=False) + "\n")

    def close(self):
        self.f.close()


def ckey(c):
    return (c.get("from_core"), c.get("to_core"))


def index_map(src):
    return {ckey(c): i for i, c in enumerate(src)}


def indices(rows, src):
    im = index_map(src)
    return [im[ckey(c)] for c in rows]


def group_out(g, src):
    im = index_map(src)
    return {"source": g["source"], "label": g["label"], "count": g["count"],
            "corridors": [im[ckey(c)] for c in g["corridors"]]}


def model_out(m, full):
    d = dict(m)
    src = m["all_corridors"]
    d["corridors"] = indices(m["corridors"], src)
    d["groups"] = [group_out(g, m["corridors"]) for g in m["groups"]]
    if not full:
        d["all_corridors"] = [list(ckey(c)) for c in src]
    return d


def cdiff(src_c, nc):
    return {k: v for k, v in nc.items() if k not in src_c or src_c[k] != v}


def scope_of(trace, req):
    if req is None:
        return None
    vp = req.get("viewport")
    return P._inspector_analysis_scope(
        req["mode"], req["cursors"], trace.time_min, trace.time_max,
        req.get("ts", trace.time_scale), tuple(vp) if vp is not None else None,
        fit_mode=req["fit"])


def distinct_tasks(m):
    seen, out = set(), []
    for c in m["all_corridors"]:
        for t in c["tasks"]:
            if t["mk"] not in seen:
                seen.add(t["mk"])
                out.append(t)
    return out


def task_queries(m):
    tasks = distinct_tasks(m)
    qs = ["", "   ", "zzz_no_match_zzz", "c", "C", "0x", "1_0", "\t", "→"]
    names = []
    for t in tasks:
        nm = t["label"].split("[")[0]
        if nm not in names:
            names.append(nm)
    picks = []
    for t in tasks:
        if t["label"].split("[")[0] in names[:3] and t["label"].split("[")[0] not in [
                p["label"].split("[")[0] for p in picks]:
            picks.append(t)
    for t in picks[:3]:
        lab, tid, mk = t["label"], t["task_id"], t["mk"]
        nm = lab.split("[")[0]
        qs += [lab[:3], lab[1:4].upper(), "  " + lab + "  ", lab.swapcase(), nm, nm + "[",
               mk.replace("\x00", "")[:4], mk]
        if tid is not None:
            qs += [str(tid), "00" + str(tid), hex(tid), "0X%X" % tid, "0x_%x" % tid,
                   f"[{tid}]", str(tid)[:1], "\t" + str(tid) + "\n", f"{nm}[{tid}"]
    out = []
    for q in qs:
        if q not in out:
            out.append(q)
    return out


def chord_out(cores, grid):
    lay = P._build_chord_layout(cores, grid)
    n = len(cores)
    if n <= 12:
        probe = list(range(n + 1))
    else:
        probe = sorted({0, 1, 2, n // 3, n // 2, n - 2, n - 1, n})
    mx = max([max(r) for r in grid if r] or [0])
    ticks, eg, ing, rib = [], [], [], []
    for i in probe:
        for j in probe:
            ticks.append(lay.tick_angle(i, j))
            eg.append(lay.egress_tick_angle(i, j))
            ing.append(lay.ingress_tick_angle(i, j))
            for m in (mx, 0, 3.5):
                rib.append(list(lay.ribbon_half_widths(i, j, m)))
    return {
        "arcs": [{"core": a.core, "index": a.index, "start_angle": a.start_angle,
                  "end_angle": a.end_angle, "total": a.total, "out_total": a.out_total,
                  "in_total": a.in_total} for a in lay.arcs],
        "tick_angles": [[[j, a] for j, a in d.items()] for d in lay.tick_angles],
        "egress_ticks": [[[j, a] for j, a in d.items()] for d in lay.egress_ticks],
        "ingress_ticks": [[[j, a] for j, a in d.items()] for d in lay.ingress_ticks],
        "grid": lay.grid,
        "probe": probe,
        "tick": ticks, "egress": eg, "ingress": ing, "ribbon": rib,
    }


def bins_out(t_min, t_hi, time_bins):
    span = max(t_hi - t_min, 1)
    bin_w = span / time_bins
    ranges = [list(P._heatmap_bin_range(t_min, bin_w, time_bins, t_hi, b))
              for b in range(time_bins + 1)]
    probes = {t_min - 10, t_min - 1, t_hi, t_hi + 1, t_hi + 10}
    for lo_b, hi_b in ranges:
        for d in (-1, 0, 1):
            probes.add(lo_b + d)
            probes.add(hi_b + d)
    idx = [[ns, P._heatmap_bin_index_for_ns(t_min, bin_w, time_bins, t_hi, ns)]
           for ns in sorted(probes)]
    inbin = [[ns, b, P._migration_ns_in_bin(ns, r[0], r[1], bin_index=b, time_bins=time_bins)]
             for b, r in enumerate(ranges[:time_bins]) for ns in (r[0] - 1, r[0], r[1] - 1, r[1])]
    return {"bin_w": bin_w, "ranges": ranges, "idx": idx, "in_bin": inbin}


def pipeline(m, req):
    q = (req["q"] or "").strip()
    src = (m.get("all_corridors") or m.get("corridors") or []) if q else (m.get("corridors") or [])
    vis = P._filter_corridors_by_task_query(src, q)
    if not q:
        vis = P._filter_corridors_by_top_n(vis, req["top_n"])
    sel = req["sel"]
    selected = vis[sel] if sel is not None and sel < len(vis) else None
    vis = P._filter_corridors_by_direction(vis, req["mode"], selected)
    vis = P._sort_corridors(vis, req["key"], req["desc"])
    groups = P._corridor_groups_by_source(vis) if m.get("group_by_source") else []
    return {
        "n": len(vis),
        "rows": [[c["from_core"], c["to_core"], c["count"], c["bounces"], c["handoff_pct"],
                  c["bounce_pct"], c["net"], c["rev_count"],
                  [P._corridor_tree_cell(c, k) for k in TREE_KEYS]] for c in vis[:300]],
        "groups": [[g["source"], g["label"], g["count"], len(g["corridors"])] for g in groups[:50]],
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("out")
    ap.add_argument("--lo", type=int)
    ap.add_argument("--hi", type=int)
    a = ap.parse_args()
    tr = P._parse_btf(a.trace)
    lo, hi = a.lo, a.hi
    ts = tr.time_scale
    o = Out(a.out)
    models = {}

    def model(bounce_only=False, top_pct=None, time_bins=32):
        k = (bounce_only, top_pct, time_bins)
        if k not in models:
            models[k] = P._build_corridor_inspector_model(
                tr, lo, hi, bounce_only=bounce_only, top_pct=top_pct, time_bins=time_bins)
        return models[k]

    # -- models ------------------------------------------------------------
    for bo, pct, nb, full in [
            (False, None, 32, True), (False, 25, 32, False), (False, 100, 32, False),
            (True, None, 32, True), (True, 25, 32, False), (True, 100, 32, False),
            (False, None, 7, True), (False, 1, 32, False), (False, 0, 32, False),
            (False, None, 1, True)]:
        o.emit("model", {"bounce_only": bo, "top_pct": pct, "time_bins": nb, "full": full},
               model_out(model(bo, pct, nb), full))

    m0 = model()
    allc = m0["all_corridors"]
    span = max(tr.time_max - tr.time_min, 0)
    tmin, tmax = tr.time_min, tr.time_max
    ca, cb, cc = tmin + span * 3 // 10, tmin + span * 6 // 10, tmin + span // 10
    vp50 = [tmin + span // 4, tmin + span * 3 // 4]
    match = ({"mode": "cursor", "cursors": [lo, hi], "viewport": None, "fit": False}
             if lo is not None and hi is not None else
             {"mode": "auto", "cursors": [], "viewport": None, "fit": True})
    vscope = {"mode": "viewport", "cursors": [], "viewport": vp50, "fit": False}

    # -- overview ----------------------------------------------------------
    for mreq in ({"bounce_only": False, "top_pct": None}, {"bounce_only": False, "top_pct": 100},
                 {"bounce_only": True, "top_pct": None}):
        mm = model(mreq["bounce_only"], mreq["top_pct"])
        for sreq in (None, match, vscope):
            o.emit("overview", {"model": mreq, "scope": sreq},
                   P._build_corridor_overview(tr, mm, scope_of(tr, sreq)))

    # -- concern -----------------------------------------------------------
    o.emit("concern", {"none": True}, P._classify_corridor_concern(None))
    for s in range(0, len(allc), CHUNK):
        e = min(len(allc), s + CHUNK)
        o.emit("concern", {"start": s, "end": e},
               [P._classify_corridor_concern(c) for c in allc[s:e]])

    # -- evidence ----------------------------------------------------------
    o.emit("evidence", {"none": True}, P._build_corridor_evidence(None, {"time_scale": ts}))

    def evidence(c, v):
        ti, use_bin, label, vts = v
        opts = {"time_scale": vts}
        if ti is not None:
            opts["selected_task"] = c["tasks"][ti]
        if use_bin:
            opts["bin_lo"], opts["bin_hi"] = P._heatmap_bin_range(
                m0["t_min"], m0["bin_w"], m0["time_bins"], m0["t_max"], c["peak_bin"])
        if label is not None:
            opts["scope_label"] = label
        return P._build_corridor_evidence(c, opts)

    full_n = min(EVID_FULL, len(allc))
    for ci in range(full_n):
        c = allc[ci]
        vs = []
        for ti in [None] + list(range(min(2, len(c["tasks"])))):
            for use_bin in (False, True):
                for label in (None, "Viewport", ""):
                    vs.append([ti, use_bin, label, ts])
        vs += [[None, False, None, "ns"], [None, False, None, ""], [None, True, None, "ms"]]
        o.emit("evidence", {"start": ci, "end": ci + 1, "variants": vs}, [[evidence(c, v) for v in vs]])
    for s in range(full_n, len(allc), CHUNK):
        e = min(len(allc), s + CHUNK)
        vs = [[None, False, None, ts], [None, True, "Viewport", ts]]
        o.emit("evidence", {"start": s, "end": e, "variants": vs},
               [[evidence(c, v) for v in vs] for c in allc[s:e]])

    # -- AI context --------------------------------------------------------
    scopes = [None, {"mode": "auto", "cursors": [], "viewport": None, "fit": False},
              {"mode": "cursor", "cursors": [ca, cb], "viewport": None, "fit": False}, vscope]
    cis = [None] + sorted({i for i in (0, 1, len(allc) - 1) if 0 <= i < len(allc)})
    combos = [(None, None, False, None, None), (0, "bin 3", True, "Top 10 · egress", None),
              (None, None, True, "", ts), (0, None, False, None, "ns"),
              (1, "x", True, "none", ""), (0, "", False, "q=CS", ts)]
    for sreq in scopes:
        sc = scope_of(tr, sreq)
        for ci in cis:
            c = allc[ci] if ci is not None else None
            for ti, bl, ov, flt, vts in combos:
                if ti is not None and (c is None or ti >= len(c["tasks"])):
                    ti = None
                task = c["tasks"][ti] if ti is not None else None
                ovd = P._build_corridor_overview(tr, m0, sc or {}) if ov else None
                o.emit("ai_context", {"scope": sreq, "ci": ci, "ti": ti, "bin_label": bl,
                                      "overview": ov, "filters": flt, "ts": vts},
                       P._build_corridor_ai_context(scope=sc, corridor=c, task=task, bin_label=bl,
                                                    overview=ovd, inspector_filters=flt,
                                                    time_scale=vts))

    # -- tree cells --------------------------------------------------------
    for s in range(0, len(allc), CHUNK):
        e = min(len(allc), s + CHUNK)
        o.emit("tree", {"start": s, "end": e}, [
            {"c": {k: P._corridor_tree_cell(c, k) for k in TREE_KEYS},
             "t": [{k: P._corridor_tree_cell(t, k, kind="task") for k in TREE_KEYS}
                   for t in c["tasks"]]}
            for c in allc[s:e]])
    for src in ("all", "corridors"):
        rows = allc if src == "all" else m0["corridors"]
        o.emit("tree", {"groups": src}, [
            {k: P._corridor_tree_cell(g, k, kind="group") for k in TREE_KEYS}
            for g in P._corridor_groups_by_source(rows)])

    # -- sort / filters / groups -------------------------------------------
    srcs = {"all": allc, "corridors": m0["corridors"]}
    for src, rows in srcs.items():
        for key in SORT_KEYS:
            for desc in (None, True, False):
                o.emit("sort", {"src": src, "key": key, "desc": desc},
                       indices(P._sort_corridors(rows, key, desc), rows))
        for n in (0, 5, 10, 25, -1, 10 ** 9):
            o.emit("top_n", {"src": src, "n": n}, indices(P._filter_corridors_by_top_n(rows, n), rows))
        for pct in (1, 10, 25, 33, 50, 99, 100, 150, 0, -5):
            o.emit("top_pct", {"src": src, "pct": pct},
                   indices(P._filter_corridors_by_top_pct(rows, pct), rows))
        o.emit("groups", {"src": src}, [group_out(g, rows) for g in P._corridor_groups_by_source(rows)])
    for mode in ("egress", "ingress", "all", "", "bogus"):
        for sel in [None] + list(range(min(3, len(allc)))):
            o.emit("direction", {"src": "all", "mode": mode, "sel": sel},
                   indices(P._filter_corridors_by_direction(
                       allc, mode, allc[sel] if sel is not None else None), allc))

    # -- task query --------------------------------------------------------
    qs = task_queries(m0)
    for src in ("all", "corridors"):
        rows = srcs[src]
        im = index_map(rows)
        for q in (qs if src == "all" else qs[:6]):
            res = P._filter_corridors_by_task_query(rows, q)
            o.emit("task_query", {"src": src, "q": q},
                   [{"ci": im[ckey(c)], "diff": cdiff(rows[im[ckey(c)]], c)} for c in res])

    # -- Inspector view pipeline (stats.py _refresh_filtered_view) ----------
    mp = model(False, 100)
    for q in [""] + qs[3:7]:
        for top_n in (0, P._default_corridor_top_n(len(mp["cores"])), 5):
            for mode, sel in (("all", None), ("egress", 0), ("ingress", 1)):
                for key in ("handoff", "share", "label") if mode == "all" else ("rate", "net"):
                    req = {"q": q, "top_n": top_n, "mode": mode, "sel": sel, "key": key, "desc": True}
                    o.emit("pipeline", req, pipeline(mp, req))

    # -- ids / names -------------------------------------------------------
    tasks = distinct_tasks(m0)
    for s in range(0, len(tasks), 500):
        e = min(len(tasks), s + 500)
        o.emit("ids_name", {"start": s, "end": e},
               [list(P._corridor_task_ids_and_name(t)) for t in tasks[s:e]])
    synth = [
        [None, "\x0012\x00Foo", "Foo[12]"], [None, "\ufffd12\ufffdFoo", ""],
        [7, "12abc", "abc"], [None, "Foo(0x1F)", "Foo(0x1F)"], [None, "[0/0x0A]Bar", "Bar[0x0A]"],
        [None, "", ""], [None, "\x00123", "x"], [None, "idle0", "idle0"], [None, "TICK", "TICK"],
        [None, "  007  ", "007"], [3, "", "Name"], [None, "0012\x00CS", "CS[12]"],
        [None, "12\n", "12\n"], [None, "12a\nb", "q"], [None, "Worker_0(0x6000d200)", ""],
        [None, "\x0099\x00", "[99]"], [12, "\x0012\x00Foo", "Foo[12]"], [None, "CS[128]", "CS[128]"],
        [None, "[0/0128]CS", "CS[128]"], [None, "x\x00y", "Bar"],
    ]
    rows = []
    for tid, mk, lab in synth:
        t = {"task_id": tid, "mk": mk, "label": lab}
        ids, nm = P._corridor_task_ids_and_name(t)
        rows.append([ids, nm, [P._corridor_task_query_hit(t, q) for q in SYNTH_QUERIES]])
    o.emit("ids_name", {"synth": synth, "queries": SYNTH_QUERIES}, rows)
    tokens = ["", " ", "0", "007", "0x1F", "0X1f", "0x", "0x_1f", "0x__1f", "0x1f_", "0x1_f",
              "0x_", "12a", "-5", "+5", " 42 ", "1_000", "0b101", "\x1c42\x1f", "\u00a012\u3000",
              "0x" + "f" * 40, "9" * 4300, "0" * 4301, "0x" + "f" * 3570, "0x" + "f" * 3572,
              "0xg", "00", "0x0", "abc"]
    o.emit("canon", {"tokens": tokens}, [P._canon_numeric_id(t) for t in tokens])

    # -- restricted / nets -------------------------------------------------
    multi = [i for i, c in enumerate(allc) if len(c["tasks"]) >= 2][:5]
    for ci in multi:
        c = allc[ci]
        nt = len(c["tasks"])
        for sub in ([0], list(range(1, nt)), [], [1, 0], [nt - 1]):
            o.emit("restricted", {"ci": ci, "sub": sub},
                   P._corridor_restricted_to_tasks(c, [c["tasks"][k] for k in sub]))
    for sl in ([0, 3, 1], [0, 7, 1], [0, len(allc), 2], [1, len(allc), 3]):
        rows = allc[sl[0]:sl[1]:sl[2]]
        o.emit("nets", {"slice": sl}, [[c["net"], c["rev_count"]] for c in P._recompute_corridor_nets(rows)])

    # -- chord ------------------------------------------------------------
    cores = m0["cores"]
    n = len(cores)
    for g in ("grid", "filtered", "zero", "empty", "bounce"):
        if g == "grid":
            grid = m0["matrix"]["grid"]
        elif g == "filtered":
            grid = m0["filtered_matrix"]["grid"]
        elif g == "bounce":
            grid = model(True)["matrix"]["grid"]
        elif g == "zero":
            grid = [[0] * n for _ in range(n)]
        else:
            grid = []
        o.emit("chord", {"grid": g}, chord_out(cores if g != "empty" else [], grid))
    o.emit("chord", {"grid": "ragged"}, chord_out(["A", "B", "C"], [[0, 2], [1]]))

    # -- analysis scope ----------------------------------------------------
    cursor_sets = [[], [ca], [ca, cb], [cb, cc, ca], [ca, ca]]
    viewports = [None, [tmin, tmax], vp50,
                 [tmin + span // 40, tmin + span // 40 + span * 95 // 100], [cb, ca]]
    for mode in ("auto", "full", "viewport", "cursor", "bogus", ""):
        for cur in cursor_sets:
            for vp in viewports:
                for fit in (False, True):
                    req = {"mode": mode, "cursors": cur, "viewport": vp, "fit": fit}
                    o.emit("scope", req, scope_of(tr, req))
    for vts in ("ns", "", "ms", "s"):
        req = {"mode": "cursor", "cursors": [ca, cb], "viewport": None, "fit": False, "ts": vts}
        o.emit("scope", req, scope_of(tr, req))
    vf = []
    for lo_v, hi_v, fit in [(None, None, False), (tmin, None, False), (tmin, tmax, False),
                            (tmin, tmin + span * 92 // 100, False), (tmin, tmin + span * 91 // 100, False),
                            (tmin, tmin + span // 2, True), (tmax, tmin, False), (0, 0, False)]:
        vf.append([lo_v, hi_v, fit, P._inspector_viewport_is_full(lo_v, hi_v, tmin, tmax, fit)])
    vf.append([0, 92, False, P._inspector_viewport_is_full(0, 92, 0, 100, False)])
    vf.append([5, 5, False, P._inspector_viewport_is_full(5, 5, 7, 7, False)])
    o.emit("viewport_full", {"tmin": tmin, "tmax": tmax}, vf)

    # -- chord labels / rings ----------------------------------------------
    ns = sorted(set(list(range(0, 20)) + [31, 32, 33, 50, 63, 64, 65, 100, 127, 128, 129, 150, 200]))
    for min_px, span_px in [(0, 0), (16, 628.25), (16, 251.5), (14, 300), (14, 1000), (0, 500),
                            (14, 0), (14, 0.001), (3, 0.000001), (14, 1792), (16, 6283.5)]:
        o.emit("label_step", {"min_px": min_px, "span_px": span_px, "ns": ns},
               [P._chord_label_step(k, min_px=min_px, span_px=span_px) for k in ns])
    raws = [-3, 0, 1, 2, 3, 5, 6, 9, 10, 11, 19, 20, 21, 49, 50, 51, 99, 100, 101, 999, 1000, 1001,
            12345, 10 ** 9, 10 ** 9 + 1, 14000000000]
    o.emit("nice_step", {"raws": raws}, [P._chord_label_nice_step(r) for r in raws])
    cases = [[0, 1, []], [3, 1, []], [3, 5, []], [5, 5, []], [10, 5, []], [7, 5, [7]], [7, 5, [8]],
             [0, 0, []], [12, 8, [1, 2]], [16, 8, []], [9, 10, [9]]]
    o.emit("label_visible", {"cases": cases},
           [P._chord_label_visible(i, s, set(x) or None) for i, s, x in cases])
    for radius in (0, 10, 50, 100.5, 200):
        dists = [d / 2 for d in range(0, int(radius * 2) + 60, 3)]
        o.emit("ring", {"radius": radius, "dists": dists},
               {"geom": list(P._chord_ring_geometry(radius)),
                "hits": [P._chord_hit_ring(d, radius) for d in dists]})

    # -- heatmap bins ------------------------------------------------------
    for t_min, t_hi, nb in [(m0["t_min"], m0["t_max"], 32), (m0["t_min"], m0["t_max"], 7),
                            (0, 10, 3), (1000, 1007, 32), (5, 5, 4), (0, 1, 1), (-50, 77, 9)]:
        o.emit("bins", {"t_min": t_min, "t_hi": t_hi, "time_bins": nb}, bins_out(t_min, t_hi, nb))

    # -- defaults / misc ---------------------------------------------------
    counts = list(range(0, 20)) + [64, 128]
    lbs = [P._corridor_load_balance_status(tr, None, None)]
    if lo is not None and hi is not None:
        lbs.append(P._corridor_load_balance_status(tr, lo, hi))
    lbs.append(P._corridor_load_balance_status(tr, vp50[0], vp50[1]))
    lbs.append(P._corridor_load_balance_status(tr, tmin, tmin))
    splits = []
    for sizes, total, mins in [(None, 900, None), ((1, 2, 1), 400, None), ((3, 3, 3), 1000, (10, 10, 10)),
                               ((0, -5, 7), 777, None), ((1, 2), 900, None), ((10, 20, 30), 50, (5, 5, 5))]:
        splits.append([list(sizes) if sizes is not None else None, total,
                       list(mins) if mins is not None else None,
                       list(P._scale_split_sizes(sizes, total, mins))])
    o.emit("defaults", {"lo": lo, "hi": hi}, {
        "top_n": [P._default_corridor_top_n(k) for k in counts],
        "top_pct": [P._default_corridor_top_pct(k) for k in counts],
        "bounce_holds": P._trace_has_core_bounce_holds(tr),
        "lb": lbs,
        "short_th": [P._corridor_short_dwell_threshold(x) for x in ("ns", "us", "ms", "s", "", "xx")],
        "tree_col_defaults": list(P._corridor_tree_col_defaults()),
        "split": splits,
    })
    o.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
