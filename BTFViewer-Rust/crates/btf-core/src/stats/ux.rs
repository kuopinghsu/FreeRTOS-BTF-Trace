//! Port of `ux_explore.harvest_ux_events` (+ the load-time cache filter):
//! exec / block / inter / migration episodes shared by the Triage, Timing
//! and Sync sections.

use super::common::{is_background_name, seg_open_at_end};
use crate::model::BtfTrace;
use crate::names::task_display_name;

/// One harvested episode (Python dict with keys kind, task, mk, start, stop,
/// duration, jump_ns, core, section, reason).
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
                out.push(ev(
                    "block", &name, mk, p.end, n.start, gap, n.start, &n.core,
                ));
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

/// `_filter_cached_ux_events`
pub fn filter_scope(events: &[UxEvent], lo: i64, hi: i64) -> Vec<UxEvent> {
    events
        .iter()
        .filter(|e| match e.kind {
            "migration" => lo <= e.start && e.start <= hi,
            "inter" => e.start >= lo && lo <= e.jump_ns && e.jump_ns <= hi,
            _ => e.start >= lo && e.stop <= hi,
        })
        .cloned()
        .collect()
}

/// `harvest_ux_events(trace, lo, hi)` as the app runs it (cache, then filter).
pub fn harvest(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<UxEvent> {
    let full = harvest_full(t);
    match (lo, hi) {
        (Some(lo), Some(hi)) => filter_scope(&full, lo, hi),
        _ => full,
    }
}
