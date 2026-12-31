//! Statistics: ports of the Statistics panel computations
//! (`parser.py` helpers, `ux_explore.py`, `_StatsPanel` row builders) and of
//! `_StatsPanel.write_statistics_csv_report`, which is the parity oracle:
//! `statistics_csv` must produce byte-identical output to the Python CLI
//! `python -m btf_viewer_pkg report TRACE -o out.csv [--lo L --hi H]`.
//!
//! Module ownership (one section group per file):
//! - `overview`: cores, health, core_breakdown, concurrency, switch_overhead,
//!   switch_reason, sched_load, idle, tasks
//! - `sched`: migrations, core_pairs, affinity, task_core, core_time,
//!   lifecycle, deadline
//! - `triage`: task_health, anomalies, worst, crit_path, patterns, period,
//!   response, jitter
//! - `timing`: exec, block, dispatch, irq_latency, inter, activation, ready_gap
//! - `syncs`: preemption, preempt_matrix, priority, sync, wait_owner,
//!   mutex_block, queue, sync_level, intervals, tags
//! - `findings`: Analysis Findings

pub mod common;
pub mod csv;
pub mod findings;
pub mod overview;
pub mod sched;
pub mod syncs;
pub mod timing;
pub mod triage;
pub mod ux;

use crate::model::BtfTrace;
use crate::names::is_tag_sti_channel;
use common::*;
use csv::Csv;
use std::cell::OnceCell;

/// Everything a section needs: the trace, the scope and lazily shared data.
pub struct StatsCtx<'a> {
    pub t: &'a BtfTrace,
    /// Cursor scope `(lo, hi)` in native trace units, `None` = full trace.
    pub lo: Option<i64>,
    pub hi: Option<i64>,
    /// Number of cursors defining the scope (CLI `--lo/--hi` → 2).
    pub n_cur: usize,
    /// `" (C1–C{n})"` when scoped, else `""` (CSV `scope_suffix`).
    pub scope_suffix: String,
    /// Analysis settings (Settings → Analysis): CPU budget % (0 = off) and
    /// per-task deadlines (task name → ns). The CLI uses 0 / empty.
    pub cpu_budget_pct: f64,
    pub task_deadlines_ns: indexmap::IndexMap<String, i64>,
    /// Display name for the "Trace file" row.
    pub trace_name: String,
    ux_cache: OnceCell<Vec<ux::UxEvent>>,
    cpu_cache: OnceCell<Vec<ux::UxEvent>>,
}

impl<'a> StatsCtx<'a> {
    pub fn new(t: &'a BtfTrace, scope: Option<(i64, i64)>, n_cur: usize) -> Self {
        let scope = scope.filter(|(a, b)| b > a);
        let (lo, hi) = match scope {
            Some((a, b)) => (Some(a), Some(b)),
            None => (None, None),
        };
        let n = if scope.is_some() { n_cur.max(2) } else { 0 };
        Self {
            t,
            lo,
            hi,
            n_cur: n,
            scope_suffix: if scope.is_some() {
                format!(" (C1–C{n})")
            } else {
                String::new()
            },
            cpu_budget_pct: 0.0,
            task_deadlines_ns: Default::default(),
            trace_name: crate::io::trace_display_name(&t.path),
            ux_cache: OnceCell::new(),
            cpu_cache: OnceCell::new(),
        }
    }

    pub fn ts(&self) -> &str {
        &self.t.time_scale
    }

    pub fn scoped(&self) -> bool {
        self.lo.is_some()
    }

    /// `hi - lo` when scoped, else `time_max - time_min`.
    pub fn total_ns(&self) -> i64 {
        match (self.lo, self.hi) {
            (Some(a), Some(b)) => b - a,
            _ => self.t.time_max - self.t.time_min,
        }
    }

    /// `self._ux_events(trace, lo, hi)` (cached per context).
    pub fn ux_events(&self) -> &[ux::UxEvent] {
        self.ux_cache
            .get_or_init(|| ux::harvest(self.t, self.lo, self.hi))
    }

    /// `self._cpu_slices(trace, lo, hi)` (cached per context).
    pub fn cpu_slices(&self) -> &[ux::UxEvent] {
        self.cpu_cache
            .get_or_init(|| ux::harvest_cpu_slices(self.t, self.lo, self.hi, self.ux_events()))
    }
}

/// Summary counts shown at the top of the panel and the CSV.
pub struct SummaryCounts {
    pub span_str: String,
    pub task_count: usize,
    pub seg_count: usize,
    pub sti_count: usize,
}

pub fn summary_counts(cx: &StatsCtx) -> SummaryCounts {
    let t = cx.t;
    let span_str = ft(cx.total_ns() as f64, cx.ts());
    match (cx.lo, cx.hi) {
        (Some(lo), Some(hi)) => SummaryCounts {
            span_str,
            sti_count: t
                .sti_events
                .iter()
                .filter(|e| !is_tag_sti_channel(&e.target) && lo <= e.time && e.time <= hi)
                .count(),
            task_count: t
                .seg_map_by_merge_key
                .values()
                .filter(|segs| segs.iter().any(|s| seg_overlaps_range(s, lo, hi)))
                .count(),
            seg_count: t
                .segments
                .iter()
                .filter(|s| seg_overlaps_range(s, lo, hi))
                .count(),
        },
        _ => SummaryCounts {
            span_str,
            sti_count: t
                .sti_events
                .iter()
                .filter(|e| !is_tag_sti_channel(&e.target))
                .count(),
            task_count: t.tasks.len(),
            seg_count: t.segments.len(),
        },
    }
}

fn csv_summary(cx: &StatsCtx, w: &mut Csv) {
    let sc = summary_counts(cx);
    let span = sc.span_str.replace('µ', "u").replace('μ', "u");
    let scope_type = if cx.scoped() {
        format!("C1–C{} · {}", cx.n_cur, span)
    } else {
        "Full Trace".into()
    };
    let sfx = &cx.scope_suffix;
    w.title("Summary");
    w.row(["Metric", "Value"]);
    w.row(["Trace file", &cx.trace_name]);
    w.row(["Scope".to_string(), scope_type]);
    w.row(["Filters", "None"]);
    w.row([format!("Span{sfx}"), us(&span)]);
    crate::csv_row!(w; "Tasks", sc.task_count);
    crate::csv_row!(w; "Segments", sc.seg_count);
    crate::csv_row!(w; "STI Events", sc.sti_count);
    let (ctx, gaps) = crate::parser::scheduling_stats(cx.t, cx.lo, cx.hi);
    crate::csv_row!(w; format!("Context switches{sfx}"), ctx);
    if !gaps.is_empty() {
        let avg = py_round(int_mean(&gaps));
        w.row([format!("Core gap avg{sfx}"), us(&ft(avg as f64, cx.ts()))]);
        w.row([
            format!("Core gap max{sfx}"),
            us(&ft(*gaps.iter().max().unwrap() as f64, cx.ts())),
        ]);
    }
}

/// Full Statistics CSV report (UTF-8 with BOM, `\r\n` line ends), section
/// order exactly as `write_statistics_csv_report`.
pub fn statistics_csv(cx: &StatsCtx) -> String {
    statistics_csv_with(cx, Csv::new())
}

pub fn statistics_csv_with(cx: &StatsCtx, mut w: Csv) -> String {
    csv_summary(cx, &mut w);
    findings::csv_findings(cx, &mut w);
    overview::csv_cores(cx, &mut w);
    overview::csv_health(cx, &mut w);
    overview::csv_core_breakdown(cx, &mut w);
    overview::csv_concurrency(cx, &mut w);
    overview::csv_switch_overhead(cx, &mut w);
    overview::csv_switch_reason(cx, &mut w);
    overview::csv_sched_load(cx, &mut w);
    overview::csv_idle(cx, &mut w);
    overview::csv_tasks(cx, &mut w);
    sched::csv_migrations(cx, &mut w);
    sched::csv_core_pairs(cx, &mut w);
    sched::csv_affinity(cx, &mut w);
    sched::csv_task_core(cx, &mut w);
    sched::csv_core_time(cx, &mut w);
    sched::csv_lifecycle(cx, &mut w);
    sched::csv_deadline(cx, &mut w);
    triage::csv_task_health(cx, &mut w);
    triage::csv_anomalies(cx, &mut w);
    triage::csv_worst(cx, &mut w);
    triage::csv_crit_path(cx, &mut w);
    triage::csv_patterns(cx, &mut w);
    timing::csv_exec(cx, &mut w);
    timing::csv_block(cx, &mut w);
    timing::csv_dispatch(cx, &mut w);
    timing::csv_irq_latency(cx, &mut w);
    timing::csv_inter(cx, &mut w);
    timing::csv_activation(cx, &mut w);
    timing::csv_ready_gap(cx, &mut w);
    triage::csv_period(cx, &mut w);
    triage::csv_response(cx, &mut w);
    triage::csv_jitter(cx, &mut w);
    syncs::csv_preemption(cx, &mut w);
    syncs::csv_preempt_matrix(cx, &mut w);
    syncs::csv_priority(cx, &mut w);
    syncs::csv_sync(cx, &mut w);
    syncs::csv_wait_owner(cx, &mut w);
    syncs::csv_mutex_block(cx, &mut w);
    syncs::csv_queue(cx, &mut w);
    syncs::csv_sync_level(cx, &mut w);
    syncs::csv_intervals(cx, &mut w);
    syncs::csv_tags(cx, &mut w);
    format!("\u{feff}{}", w.out)
}
