//! Port of `ux_explore.harvest_ux_events` (+ the load-time cache filter):
//! exec / block / inter / migration episodes shared by the Triage, Timing
//! and Sync sections.

use super::common::{is_background_name, seg_open_at_end};
use crate::model::BtfTrace;
use crate::names::task_display_name;
use std::collections::HashSet;

/// One harvested episode (Python dict with keys kind, task, mk, start, stop,
/// duration, jump_ns, core, prev_core, section, reason).
#[derive(Clone, Debug, PartialEq)]
pub struct UxEvent {
    pub kind: &'static str,
    pub task: String,
    pub mk: String,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
    pub jump_ns: i64,
    pub core: String,
    /// Off-CPU gaps: the core the task left (`core` is where it resumed).
    pub prev_core: String,
    pub section: &'static str,
    pub reason: String,
}

/// `KIND_SECTION`
pub fn kind_section(kind: &str) -> &'static str {
    match kind {
        "exec" => "exec",
        "block" => "block",
        "inter" => "inter",
        "migration" => "migrations",
        "period" => "period",
        "task_core" => "task_core",
        "wait_owner" => "wait_owner",
        "task_health" => "task_health",
        "response" => "response",
        "preempt" => "preempt_matrix",
        "isr" => "anomalies",
        "idle" => "cores",
        "cpu" => "cores",
        "deadline" => "deadline",
        "pattern" => "patterns",
        "crit_path" => "crit_path",
        "jitter" => "jitter",
        "mutex_block" => "mutex_block",
        "core_time" => "core_time",
        "distrib" => "distrib",
        _ => "exec",
    }
}

fn ev(
    kind: &'static str,
    task: &str,
    mk: &str,
    start: i64,
    stop: i64,
    duration: i64,
    jump_ns: i64,
    core: &str,
) -> UxEvent {
    UxEvent {
        kind,
        task: task.to_string(),
        mk: mk.to_string(),
        start,
        stop,
        duration,
        jump_ns,
        core: core.to_string(),
        prev_core: String::new(),
        section: kind_section(kind),
        reason: String::new(),
    }
}

/// `_harvest_ux_events_from_segments(trace, None, None)` — the full-trace walk
/// stored as `trace.ux_events_full` at first use.
pub fn harvest_full(t: &BtfTrace) -> Vec<UxEvent> {
    let mut out = Vec::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        if is_background_name(raw) {
            continue;
        }
        let name = task_display_name(raw);
        if segs.is_empty() {
            continue;
        }
        let mut ordered: Vec<&crate::model::TaskSegment> = segs.iter().collect();
        if ordered.windows(2).any(|w| w[1].start < w[0].start) {
            ordered.sort_by_key(|s| s.start); // stable, like list.sort
        }
        for s in &ordered {
            let dur = s.end - s.start;
            if dur <= 0 {
                continue;
            }
            if seg_open_at_end(s, Some(t)) {
                continue;
            }
            out.push(ev("exec", &name, mk, s.start, s.end, dur, s.start, &s.core));
        }
        for i in 1..ordered.len() {
            let (p, n) = (ordered[i - 1], ordered[i]);
            let gap = n.start - p.end;
            if gap > 0 {
                out.push(UxEvent {
                    prev_core: p.core.to_string(),
                    ..ev("block", &name, mk, p.end, n.start, gap, n.start, &n.core)
                });
            }
            let arr = n.start - p.start;
            if arr > 0 {
                out.push(ev(
                    "inter", &name, mk, p.start, n.start, arr, n.start, &n.core,
                ));
            }
        }
    }
    for m in &t.migrations {
        let raw = t
            .task_repr
            .get(&m.merge_key)
            .map(|s| s.as_str())
            .unwrap_or(&m.merge_key);
        if is_background_name(raw) {
            continue;
        }
        let g = m.gap_ns.max(1);
        out.push(ev(
            "migration",
            &task_display_name(raw),
            &m.merge_key,
            m.ns,
            m.ns + g,
            g,
            m.ns,
            "",
        ));
    }
    out
}

/// `_filter_cached_ux_events`: an off-CPU gap counts if the slices before and
/// after it are complete, as in Off-CPU Gap and Preemption Chain.
pub fn filter_scope(t: &BtfTrace, events: &[UxEvent], lo: i64, hi: i64) -> Vec<UxEvent> {
    let mut cut_ends: HashSet<(&str, i64)> = HashSet::new();
    let mut cut_starts: HashSet<(&str, i64)> = HashSet::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        for s in segs {
            if s.start < lo && lo <= s.end {
                cut_ends.insert((mk, s.end));
            }
            if s.start <= hi && hi < s.end {
                cut_starts.insert((mk, s.start));
            }
        }
    }
    events
        .iter()
        .filter(|e| match e.kind {
            "migration" => lo <= e.start && e.start <= hi,
            "inter" => e.start >= lo && lo <= e.jump_ns && e.jump_ns <= hi,
            "block" => {
                e.start >= lo
                    && e.stop <= hi
                    && !cut_ends.contains(&(e.mk.as_str(), e.start))
                    && !cut_starts.contains(&(e.mk.as_str(), e.stop))
            }
            _ => e.start >= lo && e.stop <= hi,
        })
        .cloned()
        .collect()
}

/// `harvest_cpu_slices(trace, lo, hi, events)`: exec slices for time
/// accounting, clipped to the range. `events` (of [`harvest`]) hold complete
/// slices only, as duration samples need it; CPU time also counts the slices
/// that the range cuts and the ones still running at trace end.
pub fn harvest_cpu_slices(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>, events: &[UxEvent]) -> Vec<UxEvent> {
    let range = lo.zip(hi);
    let whole = events.iter().filter(|e| e.kind == "exec").cloned();
    if range.is_none() && t.open_at_end_tasks.is_empty() {
        return whole.collect();
    }
    let mut out = Vec::new();
    let mut last = Vec::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        if is_background_name(raw) {
            continue;
        }
        let name = task_display_name(raw);
        for s in segs {
            let (lo, hi) = range.unwrap_or((s.start, s.end));
            if s.end <= s.start || s.end <= lo || s.start >= hi {
                continue;
            }
            if s.start >= lo && s.end <= hi && !seg_open_at_end(s, Some(t)) {
                continue; // one of the events
            }
            let (a, b) = (s.start.max(lo), s.end.min(hi));
            let cut = ev("exec", &name, mk, a, b, b - a, a, &s.core);
            let part = if a > s.start { &mut out } else { &mut last };
            part.push(cut);
        }
    }
    out.extend(whole);
    out.append(&mut last);
    out
}

/// `harvest_ux_events(trace, lo, hi)` as the app runs it (cache, then filter).
pub fn harvest(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<UxEvent> {
    let full = harvest_full(t);
    match (lo, hi) {
        (Some(lo), Some(hi)) => filter_scope(t, &full, lo, hi),
        _ => full,
    }
}

/// The cases of BTFViewer/tests/test_ux_range_accounting.py.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{overview, sched, triage, StatsCtx};

    /// Long runs 10-20000 on Core_0 and 21000 to the end; Short has whole slices.
    fn cut_trace() -> BtfTrace {
        let text = "#timeScale us\n10,Core_0,0,T,Long[1],0,resume,\n\
                    6000,Core_1,0,T,Short[2],0,resume,\n7000,Core_1,0,T,Short[2],0,preempt,\n\
                    20000,Core_0,0,T,Long[1],0,preempt,\n21000,Core_0,0,T,Long[1],0,resume,\n\
                    22000,Core_1,0,T,Short[2],0,resume,\n23000,Core_1,0,T,Short[2],0,preempt,\n\
                    30000,Core_1,0,STI,tick,0,trigger,end\n";
        crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap()
    }

    #[test]
    fn slices_cut_by_the_range_count_as_cpu_time() {
        let t = cut_trace();
        let cx = StatsCtx::new(&t, Some((5000, 19000)), 2);
        let cpu: Vec<_> = cx.cpu_slices().iter().map(|e| (e.task.as_str(), e.start, e.stop)).collect();
        assert_eq!(cpu, [("Long[1]", 5000, 19000), ("Short[2]", 6000, 7000)]);
        let grid = sched::core_time_rows(&cx);
        assert_eq!(grid.bins.len(), 16);
        assert!(grid.bins.iter().all(|b| b.cells[0].pct == 100.0));
        assert!(overview::sched_load_rows(&cx).iter().all(|r| r.busiest_core == "Core_0"));
        let matrix = sched::task_core_rows(&cx);
        assert_eq!((matrix.rows[0].task.as_str(), matrix.rows[0].cells[0].pct_span), ("Long[1]", 100.0));
        // Durations stay samples of whole slices.
        let exec: Vec<_> = cx.ux_events().iter().filter(|e| e.kind == "exec").map(|e| e.task.as_str()).collect();
        assert_eq!(exec, ["Short[2]"]);
        let health = triage::health_inputs_from_events(cx.ux_events(), 14000, &[], cx.cpu_slices());
        let of = |name: &str| health.iter().find(|h| h.task == name).map(|h| (h.cpu_pct, h.exec_n)).unwrap();
        assert_eq!(of("Long[1]"), (100.0, 0));
        assert_eq!(of("Short[2]").1, 1);
        // A core that one long slice keeps busy is a finding of its own.
        let busy: Vec<_> = triage::timeline_anomalies(&cx).into_iter().filter(|e| e.kind == "cpu").collect();
        assert!(busy.iter().any(|e| e.start == 5000) && busy.iter().all(|e| e.task == "Core_0"), "{busy:?}");
    }

    #[test]
    fn slice_open_at_trace_end_counts_as_cpu_time() {
        let t = cut_trace();
        assert!(!t.open_at_end_tasks.is_empty());
        let cx = StatsCtx::new(&t, None, 0);
        let total = |name: &str| cx.cpu_slices().iter().filter(|e| e.task == name).map(|e| e.duration).sum::<i64>();
        assert_eq!((total("Long[1]"), total("Short[2]")), (19990 + t.time_max - 21000, 2000));
    }

    #[test]
    fn report_of_a_range_inside_one_slice() {
        let t = cut_trace();
        let csv = crate::stats::statistics_csv(&StatsCtx::new(&t, Some((8000, 18000)), 2));
        let section = |title: &str| -> Vec<&str> {
            let at = csv.find(&format!("\n{title}")).unwrap_or_else(|| panic!("no {title}")) + 1;
            csv[at..].lines().skip(1).take_while(|l| !l.trim().is_empty()).collect()
        };
        assert!(section("Core Utilization Over Time")[1..].iter().all(|l| l.split(',').nth(1) == Some("100.0%")));
        assert!(section("Task × Core")[1].starts_with("Long[1],100.0%"));
        assert!(section("Task Health")[1].starts_with("Long[1],"));
        assert_eq!(section("Scheduling Load Over Time")[1].split(',').nth(3), Some("Core_0"));
    }
}
