//! Rust side of the Migration & Corridor Inspector parity check
//! (`tools/corridor_parity.sh`).
//!
//!   btf-corridor-dump TRACE --keys PY.jsonl -o RS.jsonl [--lo L --hi H]
//!
//! Replays every request of a `tools/corridor_dump.py` output and writes the
//! same `{"fam", "req", "out"}` JSON shape.

use btf_core::corridor::chord::{self, ChordLayout};
use btf_core::corridor::*;
use btf_core::BtfTrace;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};

#[derive(Deserialize)]
struct Line {
    fam: String,
    req: Value,
}

// ---------------------------------------------------------------------------
// JSON shapes (Python dict keys)
// ---------------------------------------------------------------------------

fn task_json(t: &CorridorTask) -> Value {
    json!({
        "mk": t.mk, "label": t.label, "task_id": t.task_id, "count": t.count,
        "bounces": t.bounces, "bounce_pct": t.bounce_pct, "share_pct": t.share_pct,
        "bins": t.bins, "bounce_bins": t.bounce_bins,
        "ping_pong": t.ping_pong, "dwells": t.dwells, "short_dwells": t.short_dwells,
    })
}

fn opt_task_json(t: Option<&CorridorTask>) -> Value {
    t.map(task_json).unwrap_or(Value::Null)
}

fn corridor_json(c: &Corridor) -> Value {
    json!({
        "from_core": c.from_core, "to_core": c.to_core, "label": c.label,
        "count": c.count, "bounces": c.bounces, "bounce_pct": c.bounce_pct,
        "handoff_count": c.handoff_count, "handoff_pct": c.handoff_pct,
        "ping_pong": c.ping_pong, "ping_pong_pct": c.ping_pong_pct,
        "median_dwell_ns": c.median_dwell_ns, "short_dwell_share": c.short_dwell_share,
        "avg_gap_ns": c.avg_gap_ns, "rate_per_s": c.rate_per_s, "net": c.net,
        "rev_count": c.rev_count, "bins": c.bins, "bounce_bins": c.bounce_bins,
        "tasks": c.tasks.iter().map(task_json).collect::<Vec<_>>(),
        "primary_task": opt_task_json(c.primary_task()),
        "peak_bin": c.peak_bin, "peak_count": c.peak_count,
    })
}

fn indices(rows: &[Corridor], src: &[Corridor]) -> Value {
    let im: HashMap<(&str, &str), usize> = src
        .iter()
        .enumerate()
        .map(|(i, c)| ((c.from_core.as_str(), c.to_core.as_str()), i))
        .collect();
    Value::from(
        rows.iter()
            .map(|c| im[&(c.from_core.as_str(), c.to_core.as_str())])
            .collect::<Vec<_>>(),
    )
}

fn group_json(g: &CorridorGroup, src: &[Corridor]) -> Value {
    json!({"source": g.source, "label": g.label, "count": g.count, "corridors": indices(&g.corridors, src)})
}

fn model_json(m: &InspectorModel, full: bool) -> Value {
    let all = if full {
        Value::from(
            m.all_corridors
                .iter()
                .map(corridor_json)
                .collect::<Vec<_>>(),
        )
    } else {
        Value::from(
            m.all_corridors
                .iter()
                .map(|c| json!([c.from_core, c.to_core]))
                .collect::<Vec<_>>(),
        )
    };
    let core_stats: Vec<Value> = m
        .core_stats
        .iter()
        .map(|s| {
            json!({
                "core": s.core, "out": s.out, "in": s.inn, "net": s.net,
                "top_tasks": s.top_tasks.iter().map(|(mk, l, n)| json!({"mk": mk, "label": l, "count": n})).collect::<Vec<_>>(),
            })
        })
        .collect();
    let hotspot = m.hotspot.as_ref().map(|h| {
        json!({
            "score": h.score, "from_core": h.from_core, "to_core": h.to_core, "label": h.label,
            "count": h.count, "bounces": h.bounces, "bounce_pct": h.bounce_pct, "peak_bin": h.peak_bin,
            "task": opt_task_json(h.task.as_ref()), "summary": h.summary,
        })
    });
    json!({
        "cores": m.cores,
        "corridors": indices(&m.corridors, &m.all_corridors),
        "all_corridors": all,
        "groups": m.groups.iter().map(|g| group_json(g, &m.corridors)).collect::<Vec<_>>(),
        "group_by_source": m.group_by_source,
        "top_pct": m.top_pct,
        "time_bins": m.time_bins,
        "t_min": m.t_min,
        "t_max": m.t_max,
        "bin_w": m.bin_w,
        "max_bin": m.max_bin,
        "matrix": {"cores": m.cores, "grid": m.grid},
        "filtered_matrix": {"cores": m.cores, "grid": m.filtered_grid},
        "core_stats": core_stats,
        "hotspot": hotspot,
        "has_data": m.has_data,
    })
}

fn scope_json(s: &AnalysisScope) -> Value {
    json!({
        "mode": s.mode, "lo": s.lo, "hi": s.hi, "n_cursors": s.n_cursors, "can_cursor": s.can_cursor,
        "cursor_disabled_reason": s.cursor_disabled_reason, "label": s.label, "detail": s.detail,
        "unit": s.unit, "scoped": s.scoped,
    })
}

fn concern_json(c: &Concern) -> Value {
    json!({"id": c.id, "label": c.label, "detail": c.detail})
}

fn overview_json(o: &Overview) -> Value {
    json!({
        "scope_label": o.scope_label, "load_balance": o.load_balance, "migrations": o.migrations,
        "migration_rate_label": o.migration_rate_label,
        "most_affected_task": o.most_affected_task.as_ref().map(|(mk, l, n)| json!({"mk": mk, "label": l, "count": n})),
        "most_affected_share": o.most_affected_share, "hottest_path": o.hottest_path,
        "main_concern": o.main_concern, "main_concern_detail": o.main_concern_detail,
        "headline": o.headline, "evaluated": o.evaluated,
    })
}

fn evidence_json(e: Option<&Evidence>) -> Value {
    let Some(e) = e else { return Value::Null };
    json!({
        "title": e.title,
        "lines": e.lines.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
        "assessment": e.assessment,
        "evidence_quality": {"direct": e.direct, "correlated": e.correlated, "limitation": e.limitation},
        "task": opt_task_json(e.task.as_ref()),
        "concern": concern_json(&e.concern),
    })
}

fn lb_json(l: &LoadBalanceStatus) -> Value {
    json!({"label": l.label, "zone": l.zone, "score": l.score})
}

fn ticks_json(t: &[Vec<(usize, f64)>]) -> Value {
    Value::from(
        t.iter()
            .map(|row| row.iter().map(|(j, a)| json!([j, a])).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    )
}

fn chord_json(cores: &[String], grid: &[Vec<f64>]) -> Value {
    let lay: ChordLayout = chord::build_chord_layout(cores, grid);
    let n = cores.len();
    let probe: Vec<usize> = if n <= 12 {
        (0..=n).collect()
    } else {
        let mut v = vec![0, 1, 2, n / 3, n / 2, n - 2, n - 1, n];
        v.sort_unstable();
        v.dedup();
        v
    };
    let mx = grid
        .iter()
        .filter(|r| !r.is_empty())
        .map(|r| r.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))))
        .unwrap_or(0.0);
    let (mut tick, mut eg, mut ing, mut rib) = (vec![], vec![], vec![], vec![]);
    for &i in &probe {
        for &j in &probe {
            tick.push(lay.tick_angle(i, j));
            eg.push(lay.egress_tick_angle(i, j));
            ing.push(lay.ingress_tick_angle(i, j));
            for m in [mx, 0.0, 3.5] {
                let (a, b) = lay.ribbon_half_widths(i, j, m);
                rib.push(json!([a, b]));
            }
        }
    }
    json!({
        "arcs": lay.arcs.iter().map(|a| json!({
            "core": a.core, "index": a.index, "start_angle": a.start_angle, "end_angle": a.end_angle,
            "total": a.total, "out_total": a.out_total, "in_total": a.in_total,
        })).collect::<Vec<_>>(),
        "tick_angles": ticks_json(&lay.tick_angles),
        "egress_ticks": ticks_json(&lay.egress_ticks),
        "ingress_ticks": ticks_json(&lay.ingress_ticks),
        "grid": lay.grid,
        "probe": probe,
        "tick": tick, "egress": eg, "ingress": ing, "ribbon": rib,
    })
}

/// Keys of `nc` whose value differs from `src` (Python `cdiff`).
fn cdiff(src: &Corridor, nc: &Corridor) -> Value {
    let (Value::Object(a), Value::Object(b)) = (corridor_json(src), corridor_json(nc)) else {
        unreachable!()
    };
    let mut out = Map::new();
    for (k, v) in b {
        if a.get(&k) != Some(&v) {
            out.insert(k, v);
        }
    }
    Value::Object(out)
}

// ---------------------------------------------------------------------------
// Request helpers
// ---------------------------------------------------------------------------

fn opt_i64(v: &Value) -> Option<i64> {
    v.as_i64()
}
fn opt_usize(v: &Value) -> Option<usize> {
    v.as_u64().map(|x| x as usize)
}
fn opt_str(v: &Value) -> Option<&str> {
    v.as_str()
}
fn i64s(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_default()
}

struct Ctx<'a> {
    t: &'a BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
    /// The default model (`bounce_only=False, top_pct=None, time_bins=32`).
    m0: InspectorModel,
    models: HashMap<(bool, Option<i64>, usize), InspectorModel>,
}

fn get_model<'m>(
    models: &'m mut HashMap<(bool, Option<i64>, usize), InspectorModel>,
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
    key: (bool, Option<i64>, usize),
) -> &'m InspectorModel {
    models
        .entry(key)
        .or_insert_with(|| build_inspector_model(t, lo, hi, key.0, key.1, key.2))
}

fn scope_of(t: &BtfTrace, req: &Value) -> Option<AnalysisScope> {
    if req.is_null() {
        return None;
    }
    let vp = req["viewport"]
        .as_array()
        .map(|a| (a[0].as_i64().unwrap(), a[1].as_i64().unwrap()));
    let ts = req
        .get("ts")
        .and_then(|v| v.as_str())
        .unwrap_or(&t.time_scale);
    Some(analysis_scope(
        req["mode"].as_str().unwrap_or(""),
        &i64s(&req["cursors"]),
        t.time_min,
        t.time_max,
        ts,
        vp,
        req["fit"].as_bool().unwrap_or(false),
    ))
}

fn distinct_tasks(m: &InspectorModel) -> Vec<CorridorTask> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for c in &m.all_corridors {
        for t in &c.tasks {
            if seen.insert(t.mk.clone()) {
                out.push(t.clone());
            }
        }
    }
    out
}

fn src_rows<'m>(m0: &'m InspectorModel, src: &str) -> &'m [Corridor] {
    if src == "all" {
        &m0.all_corridors
    } else {
        &m0.corridors
    }
}

fn bins_json(t_min: i64, t_hi: i64, nb: usize) -> Value {
    let span = (t_hi - t_min).max(1);
    let bin_w = span as f64 / nb as f64;
    let ranges: Vec<(i64, i64)> = (0..=nb)
        .map(|b| heatmap_bin_range(t_min, bin_w, nb, t_hi, b))
        .collect();
    let mut probes: Vec<i64> = vec![t_min - 10, t_min - 1, t_hi, t_hi + 1, t_hi + 10];
    for (a, b) in &ranges {
        for d in [-1, 0, 1] {
            probes.push(a + d);
            probes.push(b + d);
        }
    }
    probes.sort_unstable();
    probes.dedup();
    let idx: Vec<Value> = probes
        .iter()
        .map(|&ns| json!([ns, heatmap_bin_index_for_ns(t_min, bin_w, nb, t_hi, ns)]))
        .collect();
    let mut inbin = vec![];
    for (b, r) in ranges.iter().take(nb).enumerate() {
        for ns in [r.0 - 1, r.0, r.1 - 1, r.1] {
            inbin.push(json!([ns, b, migration_ns_in_bin(ns, r.0, r.1, b, nb)]));
        }
    }
    json!({"bin_w": bin_w, "ranges": ranges.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(), "idx": idx, "in_bin": inbin})
}

fn handle(cx: &mut Ctx, fam: &str, req: &Value) -> Value {
    let Ctx {
        t,
        lo,
        hi,
        m0,
        models,
    } = cx;
    let (t, lo, hi): (&BtfTrace, Option<i64>, Option<i64>) = (t, *lo, *hi);
    let m0: &InspectorModel = m0;
    let ts = t.time_scale.clone();
    match fam {
        "model" => {
            let m = get_model(
                models,
                t,
                lo,
                hi,
                (
                    req["bounce_only"].as_bool().unwrap(),
                    opt_i64(&req["top_pct"]),
                    opt_usize(&req["time_bins"]).unwrap(),
                ),
            );
            model_json(m, req["full"].as_bool().unwrap())
        }
        "overview" => {
            let sc = scope_of(t, &req["scope"]);
            let mr = &req["model"];
            let m = get_model(
                models,
                t,
                lo,
                hi,
                (
                    mr["bounce_only"].as_bool().unwrap(),
                    opt_i64(&mr["top_pct"]),
                    32,
                ),
            );
            overview_json(&build_overview(t, m, sc.as_ref()))
        }
        "concern" => {
            if req.get("none").is_some() {
                return concern_json(&classify_concern(None));
            }
            let (s, e) = (
                opt_usize(&req["start"]).unwrap(),
                opt_usize(&req["end"]).unwrap(),
            );
            Value::from(
                m0.all_corridors[s..e]
                    .iter()
                    .map(|c| concern_json(&classify_concern(Some(c))))
                    .collect::<Vec<_>>(),
            )
        }
        "evidence" => {
            if req.get("none").is_some() {
                return evidence_json(build_evidence(None, &ts, None, None, None).as_ref());
            }
            let (s, e) = (
                opt_usize(&req["start"]).unwrap(),
                opt_usize(&req["end"]).unwrap(),
            );
            let vs = req["variants"].as_array().unwrap();
            let mut out = vec![];
            for c in &m0.all_corridors[s..e] {
                let mut row = vec![];
                for v in vs {
                    let task = opt_usize(&v[0]).map(|ti| &c.tasks[ti]);
                    let bin = v[1].as_bool().unwrap().then(|| {
                        heatmap_bin_range(m0.t_min, m0.bin_w, m0.time_bins, m0.t_max, c.peak_bin)
                    });
                    let ev =
                        build_evidence(Some(c), v[3].as_str().unwrap(), task, bin, opt_str(&v[2]));
                    row.push(evidence_json(ev.as_ref()));
                }
                out.push(Value::from(row));
            }
            Value::from(out)
        }
        "ai_context" => {
            let sc = scope_of(t, &req["scope"]);
            let c = opt_usize(&req["ci"]).map(|i| &m0.all_corridors[i]);
            let task = opt_usize(&req["ti"]).and_then(|ti| c.map(|c| &c.tasks[ti]));
            let ov = req["overview"]
                .as_bool()
                .unwrap()
                .then(|| build_overview(t, m0, sc.as_ref()));
            Value::from(build_ai_context(
                sc.as_ref(),
                c,
                task,
                opt_str(&req["bin_label"]),
                ov.as_ref(),
                opt_str(&req["filters"]),
                opt_str(&req["ts"]),
            ))
        }
        "tree" => {
            let mut keys: Vec<&str> = TREE_COLS.iter().map(|(k, _)| *k).collect();
            keys.push("bogus");
            let cells = |f: &dyn Fn(&str) -> String| -> Value {
                let mut o = Map::new();
                for k in &keys {
                    o.insert(k.to_string(), Value::from(f(k)));
                }
                Value::Object(o)
            };
            if let Some(src) = opt_str(&req["groups"]) {
                let rows = src_rows(m0, src);
                return Value::from(
                    groups_by_source(rows)
                        .iter()
                        .map(|g| cells(&|k| tree_cell_group(g, k)))
                        .collect::<Vec<_>>(),
                );
            }
            let (s, e) = (
                opt_usize(&req["start"]).unwrap(),
                opt_usize(&req["end"]).unwrap(),
            );
            Value::from(
                m0.all_corridors[s..e]
                    .iter()
                    .map(|c| {
                        json!({
                            "c": cells(&|k| tree_cell_corridor(c, k)),
                            "t": c.tasks.iter().map(|tk| cells(&|k| tree_cell_task(tk, k))).collect::<Vec<_>>(),
                        })
                    })
                    .collect::<Vec<_>>(),
            )
        }
        "sort" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            indices(
                &sort_corridors(rows, req["key"].as_str().unwrap(), req["desc"].as_bool()),
                rows,
            )
        }
        "top_n" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            indices(&filter_by_top_n(rows, opt_i64(&req["n"]).unwrap()), rows)
        }
        "top_pct" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            indices(
                &filter_by_top_pct(rows, opt_i64(&req["pct"]).unwrap()),
                rows,
            )
        }
        "groups" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            Value::from(
                groups_by_source(rows)
                    .iter()
                    .map(|g| group_json(g, rows))
                    .collect::<Vec<_>>(),
            )
        }
        "direction" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            let sel = opt_usize(&req["sel"]).map(|i| &m0.all_corridors[i]);
            indices(
                &filter_by_direction(rows, req["mode"].as_str().unwrap(), sel),
                rows,
            )
        }
        "task_query" => {
            let rows = src_rows(m0, req["src"].as_str().unwrap());
            let im: HashMap<(&str, &str), usize> = rows
                .iter()
                .enumerate()
                .map(|(i, c)| ((c.from_core.as_str(), c.to_core.as_str()), i))
                .collect();
            let res = filter_by_task_query(rows, req["q"].as_str().unwrap());
            Value::from(
                res.iter()
                    .map(|c| {
                        let i = im[&(c.from_core.as_str(), c.to_core.as_str())];
                        json!({"ci": i, "diff": cdiff(&rows[i], c)})
                    })
                    .collect::<Vec<_>>(),
            )
        }
        "pipeline" => {
            let mp = get_model(models, t, lo, hi, (false, Some(100), 32));
            let q = req["q"]
                .as_str()
                .unwrap_or("")
                .trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c));
            let src: &[Corridor] = if !q.is_empty() {
                if !mp.all_corridors.is_empty() {
                    &mp.all_corridors
                } else {
                    &mp.corridors
                }
            } else {
                &mp.corridors
            };
            let mut vis = filter_by_task_query(src, q);
            if q.is_empty() {
                vis = filter_by_top_n(&vis, opt_i64(&req["top_n"]).unwrap());
            }
            let selected = opt_usize(&req["sel"]).and_then(|i| vis.get(i)).cloned();
            let vis = filter_by_direction(&vis, req["mode"].as_str().unwrap(), selected.as_ref());
            let vis = sort_corridors(&vis, req["key"].as_str().unwrap(), req["desc"].as_bool());
            let groups = if mp.group_by_source {
                groups_by_source(&vis)
            } else {
                vec![]
            };
            let mut keys: Vec<&str> = TREE_COLS.iter().map(|(k, _)| *k).collect();
            keys.push("bogus");
            json!({
                "n": vis.len(),
                "rows": vis.iter().take(300).map(|c| json!([
                    c.from_core, c.to_core, c.count, c.bounces, c.handoff_pct, c.bounce_pct, c.net, c.rev_count,
                    keys.iter().map(|k| tree_cell_corridor(c, k)).collect::<Vec<_>>(),
                ])).collect::<Vec<_>>(),
                "groups": groups.iter().take(50).map(|g| json!([g.source, g.label, g.count, g.corridors.len()])).collect::<Vec<_>>(),
            })
        }
        "ids_name" => {
            if let Some(synth) = req["synth"].as_array() {
                let qs: Vec<&str> = req["queries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|q| q.as_str().unwrap())
                    .collect();
                return Value::from(
                    synth
                        .iter()
                        .map(|s| {
                            let tk = CorridorTask {
                                task_id: s[0].as_i64(),
                                mk: s[1].as_str().unwrap().into(),
                                label: s[2].as_str().unwrap().into(),
                                ..Default::default()
                            };
                            let (ids, nm) = task_ids_and_name(&tk);
                            json!([
                                ids,
                                nm,
                                qs.iter()
                                    .map(|q| task_query_hit(&tk, q))
                                    .collect::<Vec<_>>()
                            ])
                        })
                        .collect::<Vec<_>>(),
                );
            }
            let tasks = distinct_tasks(m0);
            let (s, e) = (
                opt_usize(&req["start"]).unwrap(),
                opt_usize(&req["end"]).unwrap(),
            );
            Value::from(
                tasks[s..e]
                    .iter()
                    .map(|tk| {
                        let (ids, nm) = task_ids_and_name(tk);
                        json!([ids, nm])
                    })
                    .collect::<Vec<_>>(),
            )
        }
        "canon" => Value::from(
            req["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tok| Value::from(canon_numeric_id(tok.as_str().unwrap())))
                .collect::<Vec<_>>(),
        ),
        "restricted" => {
            let c = &m0.all_corridors[opt_usize(&req["ci"]).unwrap()];
            let sub: Vec<CorridorTask> = req["sub"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| c.tasks[k.as_u64().unwrap() as usize].clone())
                .collect();
            corridor_json(&restricted_to_tasks(c, &sub))
        }
        "nets" => {
            let sl = i64s(&req["slice"]);
            let (a, b, st) = (
                sl[0] as usize,
                (sl[1] as usize).min(m0.all_corridors.len()),
                sl[2] as usize,
            );
            let rows: Vec<Corridor> = if a < b {
                m0.all_corridors[a..b].iter().step_by(st).cloned().collect()
            } else {
                vec![]
            };
            Value::from(
                recompute_nets(&rows)
                    .iter()
                    .map(|c| json!([c.net, c.rev_count]))
                    .collect::<Vec<_>>(),
            )
        }
        "chord" => {
            let to_f = |g: &[Vec<i64>]| -> Vec<Vec<f64>> {
                g.iter()
                    .map(|r| r.iter().map(|v| *v as f64).collect())
                    .collect()
            };
            let n = m0.cores.len();
            match req["grid"].as_str().unwrap() {
                "grid" => chord_json(&m0.cores, &to_f(&m0.grid)),
                "filtered" => chord_json(&m0.cores, &to_f(&m0.filtered_grid)),
                "bounce" => {
                    let g = to_f(&get_model(models, t, lo, hi, (true, None, 32)).grid);
                    chord_json(&m0.cores, &g)
                }
                "zero" => chord_json(&m0.cores, &vec![vec![0.0; n]; n]),
                "empty" => chord_json(&[], &[]),
                _ => chord_json(
                    &["A".into(), "B".into(), "C".into()],
                    &[vec![0.0, 2.0], vec![1.0]],
                ),
            }
        }
        "scope" => scope_json(&scope_of(t, req).unwrap()),
        "viewport_full" => {
            let (tmin, tmax) = (t.time_min, t.time_max);
            let span = (tmax - tmin).max(0);
            let mut out = vec![];
            for (lo, hi, fit) in [
                (None, None, false),
                (Some(tmin), None, false),
                (Some(tmin), Some(tmax), false),
                (Some(tmin), Some(tmin + span * 92 / 100), false),
                (Some(tmin), Some(tmin + span * 91 / 100), false),
                (Some(tmin), Some(tmin + span / 2), true),
                (Some(tmax), Some(tmin), false),
                (Some(0), Some(0), false),
            ] {
                out.push(json!([
                    lo,
                    hi,
                    fit,
                    viewport_is_full(lo, hi, tmin, tmax, fit)
                ]));
            }
            out.push(json!([
                0,
                92,
                false,
                viewport_is_full(Some(0), Some(92), 0, 100, false)
            ]));
            out.push(json!([
                5,
                5,
                false,
                viewport_is_full(Some(5), Some(5), 7, 7, false)
            ]));
            Value::from(out)
        }
        "label_step" => {
            let (mp, sp) = (
                req["min_px"].as_f64().unwrap(),
                req["span_px"].as_f64().unwrap(),
            );
            Value::from(
                req["ns"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| chord::label_step(n.as_u64().unwrap() as usize, mp, sp))
                    .collect::<Vec<_>>(),
            )
        }
        "nice_step" => Value::from(
            req["raws"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| chord::label_nice_step(r.as_i64().unwrap()))
                .collect::<Vec<_>>(),
        ),
        "label_visible" => Value::from(
            req["cases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| {
                    let extra: Vec<usize> = c[2]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_u64().unwrap() as usize)
                        .collect();
                    chord::label_visible(
                        c[0].as_u64().unwrap() as usize,
                        c[1].as_u64().unwrap() as usize,
                        &extra,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        "ring" => {
            let r = req["radius"].as_f64().unwrap();
            let (a, b, c) = chord::ring_geometry(r);
            json!({
                "geom": [a, b, c],
                "hits": req["dists"].as_array().unwrap().iter().map(|d| chord::hit_ring(d.as_f64().unwrap(), r)).collect::<Vec<_>>(),
            })
        }
        "bins" => bins_json(
            req["t_min"].as_i64().unwrap(),
            req["t_hi"].as_i64().unwrap(),
            opt_usize(&req["time_bins"]).unwrap(),
        ),
        "defaults" => {
            let counts: Vec<usize> = (0..20).chain([64, 128]).collect();
            let span = (t.time_max - t.time_min).max(0);
            let vp50 = (t.time_min + span / 4, t.time_min + span * 3 / 4);
            let mut lbs = vec![lb_json(&load_balance_status(t, None, None))];
            if let (Some(a), Some(b)) = (lo, hi) {
                lbs.push(lb_json(&load_balance_status(t, Some(a), Some(b))));
            }
            lbs.push(lb_json(&load_balance_status(t, Some(vp50.0), Some(vp50.1))));
            lbs.push(lb_json(&load_balance_status(
                t,
                Some(t.time_min),
                Some(t.time_min),
            )));
            let mut splits = vec![];
            type SplitCase<'c> = (Option<&'c [i64]>, i64, Option<&'c [i64]>);
            let cases: [SplitCase; 6] = [
                (None, 900, None),
                (Some(&[1, 2, 1]), 400, None),
                (Some(&[3, 3, 3]), 1000, Some(&[10, 10, 10])),
                (Some(&[0, -5, 7]), 777, None),
                (Some(&[1, 2]), 900, None),
                (Some(&[10, 20, 30]), 50, Some(&[5, 5, 5])),
            ];
            for (sizes, total, mins) in cases {
                splits.push(json!([
                    sizes,
                    total,
                    mins,
                    scale_split_sizes(sizes, total, mins)
                ]));
            }
            let short_th: Vec<i64> = ["ns", "us", "ms", "s", "", "xx"]
                .iter()
                .map(|x| short_dwell_threshold(x))
                .collect();
            json!({
                "top_n": counts.iter().map(|k| default_top_n(*k)).collect::<Vec<_>>(),
                "top_pct": counts.iter().map(|k| default_top_pct(*k)).collect::<Vec<_>>(),
                "bounce_holds": has_core_bounce_holds(t),
                "lb": lbs,
                "short_th": short_th,
                "tree_col_defaults": tree_col_defaults(),
                "split": splits,
            })
        }
        other => json!({"unknown_family": other}),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (mut trace, mut keys, mut out, mut lo, mut hi) = (None, None, None, None, None);
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--keys" => {
                keys = args.get(i + 1).cloned();
                i += 1;
            }
            "-o" => {
                out = args.get(i + 1).cloned();
                i += 1;
            }
            "--lo" => {
                lo = args.get(i + 1).and_then(|s| s.parse::<i64>().ok());
                i += 1;
            }
            "--hi" => {
                hi = args.get(i + 1).and_then(|s| s.parse::<i64>().ok());
                i += 1;
            }
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    let (Some(trace), Some(keys), Some(out)) = (trace, keys, out) else {
        eprintln!("usage: btf-corridor-dump TRACE --keys PY.jsonl -o RS.jsonl [--lo L --hi H]");
        std::process::exit(2);
    };
    let t = btf_core::parse_btf(&trace, None).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(1)
    });
    let m0 = build_inspector_model(&t, lo, hi, false, None, 32);
    let mut cx = Ctx {
        t: &t,
        lo,
        hi,
        m0,
        models: HashMap::new(),
    };
    let mut w = std::io::BufWriter::new(std::fs::File::create(&out).expect("create output"));
    let f = std::io::BufReader::new(std::fs::File::open(&keys).expect("open keys"));
    for line in f.lines() {
        let line = line.expect("read keys");
        let rec: Line = serde_json::from_str(&line).expect("parse keys line");
        let res = handle(&mut cx, &rec.fam, &rec.req);
        let o = json!({"fam": rec.fam, "req": rec.req, "out": res});
        writeln!(w, "{}", serde_json::to_string(&o).unwrap()).unwrap();
    }
}
