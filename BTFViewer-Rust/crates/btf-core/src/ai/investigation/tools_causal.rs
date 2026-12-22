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
use crate::stats::syncs::collect_preemption_events;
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
        "cluster_incidents" => Ok(wrap(engine::cluster_incidents(h.findings, arg_f64_or(a, "window_ns", 1e6)))),
        "close_investigation" => {
            Ok(wrap(engine::close_investigation(&arg_str(a, "conclusion"), h.findings, &arg_str(a, "confidence"))))
        }
        "analyze_distribution" => analyze_distribution(a, h),
        "analyze_periodicity" => {
            let releases = release_times(h.trace, &arg_str(a, "task"));
            let input = PeriodicityInput {
                tick_times: &h.trace.tick_sti_times,
                sti_events: &h.trace.sti_events,
                release_times: &releases,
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
    let mut agg: IndexMap<(String, String), i64> = IndexMap::new();
    for ev in collect_preemption_events(t, lo, hi) {
        let victim = task_display_name(repr(t, &ev.victim_mk));
        *agg.entry((ev.preemptor, victim)).or_insert(0) += ev.duration_ns;
    }
    let mut preemptions: Vec<PreemptRec> =
        agg.into_iter().map(|((preemptor, victim), weight)| PreemptRec { preemptor, victim, weight }).collect();
    preemptions.sort_by(|a, b| b.weight.cmp(&a.weight));
    let migrations = migrations_in_range(t, lo, hi)
        .into_iter()
        .map(|m| MigrationRec { task: task_display_name(repr(t, &m.merge_key)), to_core: m.to_core.clone() })
        .collect();
    DependencyContext { sync_holds, preemptions, migrations, priority_episodes: gather_priority_episodes(t, lo, hi) }
}

/// `_gather_priority_episodes(trace, lo=lo, hi=hi)` (no task filter). The
/// label is the raw `task_repr` text, as Python has it.
fn gather_priority_episodes(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<EpisodeRec> {
    t.priority_episodes
        .iter()
        .filter(|ep| overlaps_range(ep.start_ns, ep.stop_ns, lo, hi))
        .map(|ep| EpisodeRec {
            task: t.task_repr.get(&ep.mk).filter(|s| !s.is_empty()).unwrap_or(&ep.mk).clone(),
            inherited: ep.inherited,
            inversion_suspect: ep.inversion_suspect,
            medium_tasks: ep.medium_tasks.iter().filter(|s| !s.is_empty()).cloned().collect(),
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

/// The `release_times` of `periodicity_trace_context(trace, task)`: the slice
/// starts of the task, when it resolves (the tick and STI lists are read
/// from the trace directly).
fn release_times(t: &BtfTrace, task: &str) -> Vec<i64> {
    let want = strip(task);
    if want.is_empty() {
        return Vec::new();
    }
    let Some(resolved) = resolve_task_key(want, &task_candidates_from_trace(t)).filter(|r| !r.is_empty()) else {
        return Vec::new();
    };
    segs_for(t, &task_merge_key(&resolved), &resolved).iter().map(|s| s.start).collect()
}
