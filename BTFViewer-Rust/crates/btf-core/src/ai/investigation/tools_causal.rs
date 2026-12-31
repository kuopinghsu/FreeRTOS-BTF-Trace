//! AI query tools, group "causal": `analyze_temporal_causality`,
//! `build_task_dependency_graph`, `decompose_response_time`,
//! `rank_root_causes`, `verify_claim`, `investigation_memory`,
//! `cluster_incidents`, `close_investigation`, `analyze_distribution` and
//! `analyze_periodicity`.
//!
//! This file is the host side: the `if name == AI_TOOL_…` branches of
//! `MainWindow._ai_dispatch_one` and the trace readers of `ai_tools.py`
//! (`dependency_trace_context`, `distribution_trace_context`,
//! `periodicity_trace_context`). The engines (`ai_causal.py`) are in
//! [`engine`]; every `…_tool` wrapper of `ai_tools.py` is `_planner_payload`,
//! which is `super::wrap`.
pub(crate) mod engine;
pub(crate) mod pytext;

use super::host::{arg_f64_or, arg_int_or, arg_list, arg_str, arg_str_or, ToolHost};
use super::wrap;
use crate::ai::exec_trace::{in_time_range, overlaps_range, resolve_task_key, task_candidates_from_trace};
use crate::ai::tools::{normalize_distribution_metric, tool_result_payload};
use crate::compare::pyfmt::strip;
use crate::model::{BtfTrace, PriorityEpisode, TaskSegment};
use crate::names::{task_display_name, task_merge_key};
use crate::stats::common::repr;
use crate::stats::sched::migrations_in_range;
use crate::stats::syncs::for_each_preemption_event;
use crate::timefmt::from_ns;
use engine::{DependencyContext, EpisodeRec, HoldRec, MigrationRec, PeriodicityInput, PreemptRec};
use indexmap::IndexMap;
use pytext::cmp_int;
use serde_json::{json, Value};
use std::cmp::Ordering;

/// `_DIST_MAX_SAMPLES`.
const DIST_MAX_SAMPLES: usize = 8000;

pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    let cursors = h.cursor_range;
    Some(match name {
        "analyze_temporal_causality" => engine::analyze_temporal_causality(h.findings, &arg_str(a, "task")).map(wrap),
        "build_task_dependency_graph" => {
            let ctx = dependency_trace_context(h.trace, cursors);
            Ok(wrap(engine::build_task_dependency_graph(h.findings, &ctx, &arg_str(a, "task"))))
        }
        "decompose_response_time" => Ok(wrap(engine::decompose_response_time(h.findings, &arg_str(a, "task")))),
        "rank_root_causes" => Ok(wrap(engine::rank_root_causes(h.findings, &arg_list(a, "hypotheses")))),
        "verify_claim" => Ok(wrap(engine::verify_claim(
            &arg_str(a, "claim"),
            &arg_str_or(a, "claim_type", "causal"),
            &arg_str(a, "subject"),
            &arg_str(a, "object"),
            &arg_list(a, "evidence"),
            h.findings,
            cursors,
        ))),
        "investigation_memory" => Ok(investigation_memory(a, h)),
        "cluster_incidents" => {
            let window_ns = arg_f64_or(a, "window_ns", 1e6);
            // The evidence times are in the unit of the trace.
            let mut out = engine::cluster_incidents(h.findings, from_ns(window_ns, &h.trace.time_scale));
            out.insert("window_ns".into(), json!(window_ns));
            Ok(wrap(out))
        }
        "close_investigation" => {
            Ok(wrap(engine::close_investigation(&arg_str(a, "conclusion"), h.findings, &arg_str(a, "confidence"))))
        }
        "analyze_distribution" => analyze_distribution(a, h),
        "analyze_periodicity" => {
            let (task, releases) = release_times(h.trace, &arg_str(a, "task"));
            let input = PeriodicityInput {
                tick_times: &h.trace.tick_sti_times,
                sti_events: &h.trace.sti_events,
                release_times: &releases,
                task: &task,
                lo: cursors.map(|r| r.0),
                hi: cursors.map(|r| r.1),
            };
            engine::analyze_periodicity(
                &arg_list(a, "times"),
                h.findings,
                a.get("expected").and_then(Value::as_f64),
                &arg_str_or(a, "source", "auto"),
                &arg_list(a, "durations"),
                &input,
            )
            .map(wrap)
        }
        _ => return None,
    })
}

/// The `AI_TOOL_INVESTIGATION_MEMORY` branch: the `[ai] investigation_memory`
/// setting replaces the in-memory list when it is a JSON list (an empty or
/// unreadable setting counts as `[]`; any other JSON value leaves the list
/// alone), and the list is written back after the call.
fn investigation_memory(a: &Value, h: &mut ToolHost) -> Value {
    const KEY: &str = "investigation_memory";
    let raw = h.settings.get(KEY);
    let hist = if raw.is_empty() {
        Some(Vec::new())
    } else {
        match serde_json::from_str::<Value>(&raw) {
            Ok(Value::Array(rows)) => Some(rows),
            Ok(_) => None,
            Err(_) => Some(Vec::new()),
        }
    };
    if let Some(rows) = hist {
        // `set_investigation_memory`: dict rows only.
        h.stores.investigation_memory = rows.into_iter().filter(Value::is_object).collect();
    }
    let payload = wrap(engine::investigation_memory(
        &arg_str_or(a, "action", "recall"),
        a.get("record").and_then(Value::as_object),
        h.findings,
        arg_int_or(a, "limit", 5),
        &mut h.stores.investigation_memory,
    ));
    let store = Value::Array(h.stores.investigation_memory.clone());
    h.settings_put(KEY, &store);
    payload
}

/// The `AI_TOOL_ANALYZE_DISTRIBUTION` branch: caller values, else samples
/// harvested from the trace, else (in the engine) finding magnitudes.
fn analyze_distribution(a: &Value, h: &mut ToolHost) -> Result<Value, String> {
    let mut values = arg_list(a, "values");
    let mut metric = arg_str(a, "metric");
    let mut task = arg_str(a, "task");
    let (mut source, mut truncated) = ("", false);
    if values.is_empty() {
        let ctx = match distribution_trace_context(h.trace, &task, &metric, h.cursor_range) {
            Ok(ctx) => ctx,
            Err(error) => return Ok(tool_result_payload(false, &error)),
        };
        if !ctx.values.is_empty() {
            values = ctx.values.iter().map(|v| json!(v)).collect();
            if !ctx.metric.is_empty() {
                metric = ctx.metric;
            }
            source = "btf";
            truncated = ctx.truncated;
            if task.is_empty() {
                task = ctx.task;
            }
        }
    }
    engine::analyze_distribution(&values, h.findings, &metric, source, &task, truncated).map(wrap)
}

// ---------------------------------------------------------------- trace readers

/// `dependency_trace_context(trace, lo, hi)`: compact sync / preemption /
/// migration / priority-inheritance records for the cursor range.
fn dependency_trace_context(t: &BtfTrace, range: Option<(i64, i64)>) -> DependencyContext {
    let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
    let mut sync_holds = Vec::new();
    for obj in t.sync_objects.values() {
        let key = if obj.key.is_empty() { format!("{}:{}", obj.kind, obj.ptr) } else { obj.key.clone() };
        for hold in &obj.holds {
            if !overlaps_range(hold.start_ns, hold.stop_ns, lo, hi) {
                continue;
            }
            sync_holds.push(HoldRec {
                kind: obj.kind.clone(),
                key: key.clone(),
                holder: hold.holder_label.clone(),
                start_ns: hold.start_ns,
                duration_ns: hold.duration_ns,
                signal: hold.signal,
            });
        }
    }
    // Every (preemptor, victim) pair, the largest summed duration first.
    let mut agg: IndexMap<(String, String), (i64, i64)> = IndexMap::new();
    for_each_preemption_event(t, lo, hi, |ev| {
        let victim = task_display_name(repr(t, ev.victim_mk));
        let (count, weight) = agg.entry((ev.preemptor.to_string(), victim)).or_insert((0, 0));
        *count += 1;
        *weight += ev.duration_ns;
    });
    let mut preemptions: Vec<PreemptRec> = agg
        .into_iter()
        .map(|((preemptor, victim), (count, weight))| PreemptRec { preemptor, victim, count, weight })
        .collect();
    preemptions.sort_by(|a, b| b.weight.cmp(&a.weight));
    let migrations = migrations_in_range(t, lo, hi)
        .into_iter()
        .map(|m| MigrationRec { task: task_display_name(repr(t, &m.merge_key)), to_core: m.to_core.clone() })
        .collect();
    DependencyContext { sync_holds, preemptions, migrations, priority_episodes: gather_priority_episodes(t, lo, hi) }
}

/// `_gather_priority_episodes(trace, lo=lo, hi=hi)`.
fn gather_priority_episodes(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<EpisodeRec> {
    t.priority_episodes
        .iter()
        .filter(|ep| overlaps_range(ep.start_ns, ep.stop_ns, lo, hi))
        .map(|ep| EpisodeRec {
            task: task_display_name(t.task_repr.get(&ep.mk).filter(|s| !s.is_empty()).unwrap_or(&ep.mk)),
            inherited: ep.inherited,
            start_ns: ep.start_ns,
        })
        .collect()
}

/// `_segs_for_mk(trace, mk) or _segs_for_mk(trace, resolved)`.
fn segs_for<'a>(t: &'a BtfTrace, mk: &str, resolved: &str) -> &'a [TaskSegment] {
    match t.seg_map_by_merge_key.get(mk) {
        Some(segs) if !segs.is_empty() => segs,
        _ => t.seg_map_by_merge_key.get(resolved).map_or(&[], |v| v.as_slice()),
    }
}

/// What `distribution_trace_context` returns without an `error`.
struct DistributionContext {
    values: Vec<f64>,
    metric: String,
    truncated: bool,
    task: String,
}

/// `distribution_trace_context(trace, task, metric, lo, hi)`: BTF samples for
/// `analyze_distribution` (at most 8000); `Err` is its `error` text.
fn distribution_trace_context(
    t: &BtfTrace,
    task: &str,
    metric: &str,
    range: Option<(i64, i64)>,
) -> Result<DistributionContext, String> {
    let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
    let kind = normalize_distribution_metric(metric, task);
    let mut values: Vec<f64> = Vec::new();
    if kind.is_empty() {
        return Err("analyze_distribution does not support interrupt latency; use query_raw_metric with \
                    interrupt_latency, or blocking for off-CPU wait"
            .to_string());
    }
    let full = |values: &Vec<f64>| values.len() >= DIST_MAX_SAMPLES;
    if kind == "tick" {
        let mut prev: Option<f64> = None;
        for &raw in &t.tick_sti_times {
            let tick = raw as f64;
            if lo.is_some_and(|lo| cmp_int(tick, lo) == Some(Ordering::Less))
                || hi.is_some_and(|hi| cmp_int(tick, hi) == Some(Ordering::Greater))
            {
                continue;
            }
            if let Some(p) = prev.filter(|p| tick > *p) {
                values.push(tick - p);
                if full(&values) {
                    break;
                }
            }
            prev = Some(tick);
        }
        let truncated = full(&values);
        return Ok(DistributionContext { values, metric: kind, truncated, task: String::new() });
    }
    let want = strip(task);
    let resolved = if want.is_empty() { None } else { resolve_task_key(want, &task_candidates_from_trace(t)) };
    let Some(resolved) = resolved.filter(|r| !r.is_empty()) else {
        return Ok(DistributionContext { values, metric: kind, truncated: false, task: want.to_string() });
    };
    let mk = task_merge_key(&resolved);
    let segs = segs_for(t, &mk, &resolved);
    match kind.as_str() {
        "execution" => {
            for seg in segs {
                if !overlaps_range(seg.start, seg.end, lo, hi) {
                    continue;
                }
                let dur = match (lo, hi) {
                    (Some(lo), Some(hi)) => (seg.end.min(hi) - seg.start.max(lo)).max(0),
                    _ => seg.end - seg.start,
                };
                if dur > 0 {
                    values.push(dur as f64);
                }
                if full(&values) {
                    break;
                }
            }
        }
        "blocking" => {
            let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
            ordered.sort_by_key(|s| s.start);
            for pair in ordered.windows(2) {
                let gap = pair[1].start - pair[0].end;
                if gap <= 0 || !in_time_range(pair[1].start, lo, hi) {
                    continue;
                }
                values.push(gap as f64);
                if full(&values) {
                    break;
                }
            }
        }
        "priority_inheritance" => {
            let mut eps: Vec<&PriorityEpisode> =
                t.priority_episodes_by_mk.get(&mk).map(|v| v.iter().collect()).unwrap_or_default();
            if eps.is_empty() {
                eps = t.priority_episodes.iter().filter(|ep| ep.mk == mk).collect();
            }
            for ep in eps {
                if !overlaps_range(ep.start_ns, ep.stop_ns, lo, hi) {
                    continue;
                }
                let dur = ep.stop_ns - ep.start_ns;
                if dur > 0 {
                    values.push(dur as f64);
                }
                if full(&values) {
                    break;
                }
            }
        }
        _ => {}
    }
    let truncated = full(&values);
    Ok(DistributionContext { values, metric: kind, truncated, task: resolved })
}

/// The `task` and `release_times` of `periodicity_trace_context(trace, task)`:
/// its name in the trace and its slice starts; as asked and none when it does
/// not resolve (the tick and STI lists are read from the trace directly).
fn release_times(t: &BtfTrace, task: &str) -> (String, Vec<i64>) {
    let want = strip(task);
    let resolved = if want.is_empty() { None } else { resolve_task_key(want, &task_candidates_from_trace(t)) };
    let Some(resolved) = resolved.filter(|r| !r.is_empty()) else {
        return (want.to_string(), Vec::new());
    };
    let starts = segs_for(t, &task_merge_key(&resolved), &resolved).iter().map(|s| s.start).collect();
    (resolved, starts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_trace_inherits_from_the_waiting_task() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example.btf.gz");
        let t = crate::parser::parse_btf(path, None).unwrap();
        let edges = engine::collect_dependency_edges(&dependency_trace_context(&t, None));
        let mut from: Vec<(&str, &str, i64)> = edges
            .iter()
            .filter(|e| e.kind == "inherits-priority-from")
            .map(|e| (e.from.as_str(), e.to.as_str(), e.count))
            .collect();
        from.sort_unstable();
        assert_eq!(from, [("Low[63]", "High[65]", 3), ("Med[64]", "Low[63]", 3)]);
        let hits = edges.iter().find(|e| e.kind == "preempts" && e.from == "Med[64]" && e.to == "Low[63]");
        assert_eq!(hits.unwrap().count, 228);
    }

    /// The case of tests/test_ai_causal.py.
    #[test]
    fn the_period_of_a_task_is_not_that_of_the_tick() {
        const MK: &str = "\u{0}22\u{0}CS";
        let segs = [0, 300, 600, 900].map(|start| TaskSegment { task: "[0/22]CS".into(), start, end: start + 1, core: "Core_0".into() });
        let t = BtfTrace {
            time_scale: "ns".into(),
            tasks: vec![MK.into()],
            task_repr: [(MK.to_string(), "[0/22]CS".to_string())].into_iter().collect(),
            seg_map_by_merge_key: [(MK.to_string(), segs.to_vec())].into_iter().collect(),
            tick_sti_times: vec![0, 1000, 2000, 3000],
            ..Default::default()
        };
        let run = |task: &str, source: &str, lo: Option<i64>| {
            let (task, releases) = release_times(&t, task);
            let input =
                PeriodicityInput { tick_times: &t.tick_sti_times, sti_events: &[], release_times: &releases, task: &task, lo, hi: None };
            engine::analyze_periodicity(&[], &[], None, source, &[], &input).unwrap()
        };
        for (task, source, want) in [
            ("CS[22]", "auto", (300.0, "release", "CS[22]")),
            ("CS[22]", "tick", (1000.0, "tick", "")),
            ("", "auto", (1000.0, "tick", "")),
        ] {
            let out = run(task, source, None);
            let got = (out["p50"].as_f64().unwrap(), out["source"].as_str().unwrap(), task_display_name(out["task"].as_str().unwrap()));
            assert_eq!(got, (want.0, want.1, want.2.to_string()), "{task} {source}");
        }
        // Too few releases in the window, or an unknown task: no answer, not the tick's.
        assert_eq!(run("CS[22]", "auto", Some(500))["ok"], json!(false));
        let out = run("Nope[9]", "auto", None);
        assert_eq!(out["message"], json!("No releases of Nope[9] in the trace; use source tick for the tick"));
    }
}
