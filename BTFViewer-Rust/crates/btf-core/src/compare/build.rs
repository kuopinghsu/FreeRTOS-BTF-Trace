//! `parser._build_trace_compare_rows` and every helper it calls
//! (`_trace_summary_snapshot`, `_top_tasks_cpu_by_name`, …) plus
//! `ux_explore.compare_analysis_tables` / `recurring_patterns_across` and
//! `compare_evidence.build_comparison_evidence`.

use crate::names::NumOrd;
use super::pyfmt::{fixed, strip};
use super::{Cell, CompareTables, PairItem, Rows, Shape, SharedPattern, COMPARE_EVIDENCE};
use crate::model::BtfTrace;
use crate::names::{core_sort_key, is_idle_task_name, is_tag_sti_channel, parse_task_name, task_display_name};
use crate::stats::common::{exec_slice_samples, inter_arrival_samples, py_round, repr};
use crate::stats::overview::{core_util_pct_rows, load_balance_metrics, tick_health_report};
use crate::stats::sched::{is_migrated_task, migration_rows_in, migrations_in_range, MigrationRow};
use crate::stats::syncs::{collect_preemption_events, mutex_blocking_table, sync_object_rows};
use crate::stats::timing::blocking_time_samples;
use crate::stats::triage::{
    analyze_response_times, deadline_misses, detect_timeline_anomalies, harvest_mutex_holds, int_div, kind_label_or,
    pair_mutex_waits, Episode, MutexWait,
};
use crate::stats::{ux, StatsCtx};
use crate::timefmt::{format_time, format_time_trim};
use indexmap::{IndexMap, IndexSet};
use std::collections::{BTreeMap, HashMap};


fn s(v: impl Into<String>) -> Cell {
    Cell::Str(v.into())
}

fn ft(v: i64, ts: &str) -> String {
    format_time(v as f64, ts, 3)
}

fn ftt(v: i64, ts: &str) -> String {
    format_time_trim(v as f64, ts)
}

/// `IDLE` / `TICK` test on `trace.task_repr.get(mk, mk)`.
fn is_system(t: &BtfTrace, mk: &str) -> bool {
    let n = parse_task_name(repr(t, mk)).2;
    is_idle_task_name(&n) || n == "TICK"
}

fn label(t: &BtfTrace, mk: &str) -> String {
    task_display_name(repr(t, mk))
}

// ---------------------------------------------------------------------------
// _trace_summary_snapshot
// ---------------------------------------------------------------------------

/// `_trace_summary_snapshot(trace, lo, hi)`.
#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    pub span_ns: i64,
    pub tasks: i64,
    pub segments: i64,
    pub sti_events: i64,
    pub context_switches: i64,
    pub gap_avg_ns: i64,
    pub gap_max_ns: i64,
    pub migrations: i64,
    pub migrated_tasks: i64,
    pub load_balance_score: Option<f64>,
    pub load_balance_sigma: Option<f64>,
    pub tick_health: String,
    pub tick_mode: String,
    pub tick_count: i64,
    pub missed_ticks: i64,
}

pub(crate) fn trace_summary_snapshot(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Snapshot {
    let full_span = t.time_max - t.time_min;
    let scoped = match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let span = match scoped {
        Some((a, b)) => (b - a).max(0),
        None => full_span,
    };
    let sti = t
        .sti_events
        .iter()
        .filter(|ev| {
            !is_tag_sti_channel(&ev.target)
                && match scoped {
                    Some((a, b)) => a <= ev.time && ev.time <= b,
                    None => true,
                }
        })
        .count() as i64;
    let (ctx, gaps) = crate::parser::scheduling_stats(t, lo, hi);
    let gap_avg = if gaps.is_empty() {
        0
    } else {
        py_round(int_div(gaps.iter().map(|&g| g as i128).sum(), gaps.len() as i128))
    };
    let gap_max = gaps.iter().copied().max().unwrap_or(0);
    let (migrations, mig_tasks, segments) = match scoped {
        Some((a, b)) => (
            migrations_in_range(t, lo, hi).len() as i64,
            migration_rows_in(t, lo, hi).len() as i64,
            t.segments.iter().filter(|s| s.end > a && s.start < b).count() as i64,
        ),
        None => (
            t.migrations.len() as i64,
            t.tasks.iter().filter(|mk| is_migrated_task(t, mk)).count() as i64,
            t.segments.len() as i64,
        ),
    };
    let pcts: Vec<f64> = core_util_pct_rows(t, lo, hi).into_iter().map(|r| r.pct).collect();
    let lb = load_balance_metrics(&pcts);
    let tick = tick_health_report(t, lo, hi);
    let tick_count = tick.tick_count as i64;
    let tick_mode = if tick_count != 0 {
        if tick.is_tickless { "TICKLESS" } else { "TICK" }
    } else {
        "—"
    };
    Snapshot {
        span_ns: span,
        tasks: t.tasks.len() as i64,
        segments,
        sti_events: sti,
        context_switches: ctx,
        gap_avg_ns: gap_avg,
        gap_max_ns: gap_max,
        migrations,
        migrated_tasks: mig_tasks,
        load_balance_score: lb.as_ref().map(|l| l.score),
        load_balance_sigma: lb.as_ref().map(|l| l.stddev),
        tick_health: tick.health.to_string(),
        tick_mode: tick_mode.to_string(),
        tick_count,
        missed_ticks: tick.missed_estimate,
    }
}

impl Snapshot {
    /// The same with its times multiplied by `k`.
    fn scaled(self, k: i64) -> Snapshot {
        Snapshot {
            span_ns: self.span_ns * k,
            gap_avg_ns: self.gap_avg_ns * k,
            gap_max_ns: self.gap_max_ns * k,
            ..self
        }
    }
}

/// `_compare_trend_table_rows(cross_trace_trends([{name, snap}, ...]))`.
pub(crate) fn trend_rows(items: &[(String, Snapshot)]) -> Rows {
    items
        .iter()
        .map(|(name, s)| {
            let lb = match s.load_balance_score {
                None => "—".to_string(),
                Some(v) => format!("{}%", py_round(v)),
            };
            let health = if s.tick_health.is_empty() { "—".to_string() } else { s.tick_health.clone() };
            vec![
                Cell::Str(strip(name).to_string()),
                Cell::Int(s.tasks),
                Cell::Int(s.migrations),
                Cell::Str(lb),
                Cell::Str(health),
                Cell::Int(s.span_ns),
            ]
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Small formatters
// ---------------------------------------------------------------------------

fn fmt_signed_time_delta(delta: i64, ts: &str) -> String {
    if delta == 0 {
        return "0".into();
    }
    let sign = if delta >= 0 { "+" } else { "−" };
    format!("{sign}{}", ftt(delta.abs(), ts))
}

fn fmt_signed_int_delta(delta: i64) -> String {
    if delta == 0 {
        "0".into()
    } else if delta > 0 {
        format!("+{delta}")
    } else {
        format!("−{}", delta.unsigned_abs())
    }
}

fn fmt_signed_pct_delta(delta: f64) -> String {
    if delta.abs() < 0.05 {
        return "0.0 pp".into();
    }
    let sign = if delta >= 0.0 { "+" } else { "−" };
    format!("{sign}{} pp", fixed(delta.abs(), 1))
}

fn fmt_signed_rate_delta(a: f64, b: f64) -> String {
    if a < 0.0 || b < 0.0 {
        return "—".into();
    }
    let d = a - b;
    if d.abs() < 0.005 {
        return "0".into();
    }
    let sign = if d >= 0.0 { "+" } else { "−" };
    format!("{sign}{}/s", fixed(d.abs(), 2))
}

fn fmt_signed_dwell_delta(a: i64, b: i64, ts: &str) -> String {
    if a < 0 || b < 0 {
        return "—".into();
    }
    let d = a - b;
    if d == 0 {
        return "0".into();
    }
    let sign = if d > 0 { "+" } else { "−" };
    format!("{sign}{}", ftt(d.abs(), ts))
}

fn fmt_p99_with_task(ns: i64, task: &str, ts: &str) -> String {
    let text = ftt(ns, ts);
    let name = strip(task);
    if name.is_empty() {
        text
    } else {
        format!("{text} ({name})")
    }
}

/// `_per_second`: count / span (in `ts` units) as a rate per second.
fn per_second(count: f64, span: i64, ts: &str) -> Option<f64> {
    if span <= 0 {
        None
    } else {
        Some(count / (crate::timefmt::to_ns(span as f64, ts) / 1_000_000_000.0))
    }
}

fn fmt_rate_per_s(rate: Option<f64>) -> String {
    match rate {
        None => "—".into(),
        Some(r) if r.abs() < 0.005 => "0/s".into(),
        Some(r) => format!("{}/s", fixed(r, 2)),
    }
}

fn per_s_int(block_ns: i64, span_ns: i64, ts: &str) -> i64 {
    py_round(per_second(block_ns as f64, span_ns, ts).unwrap_or(0.0))
}

fn fmt_blocking_per_s(block_ns: i64, span_ns: i64, ts: &str) -> String {
    if span_ns <= 0 {
        return "—".into();
    }
    format!("{}/s", ftt(per_s_int(block_ns, span_ns, ts), ts))
}

fn fmt_blocking_per_s_delta(ba: i64, bb: i64, sa: i64, sb: i64, ts: &str) -> String {
    if sa <= 0 || sb <= 0 {
        return "—".into();
    }
    let d = per_s_int(ba, sa, ts) - per_s_int(bb, sb, ts);
    if d != 0 {
        format!("{}/s", fmt_signed_time_delta(d, ts))
    } else {
        "0".into()
    }
}

/// `_take_compare_limit(items, limit)`.
fn take_limit<T>(mut v: Vec<T>, limit: Option<usize>) -> Vec<T> {
    if let Some(n) = limit {
        if n > 0 {
            v.truncate(n);
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Per-task helpers
// ---------------------------------------------------------------------------

/// `_blocking_total_ns(trace, lo, hi)`.
fn blocking_total_ns(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> i64 {
    let mut total = 0i64;
    for (mk, segs) in &t.seg_map_by_merge_key {
        if is_system(t, mk) {
            continue;
        }
        total += blocking_time_samples(segs, lo, hi).iter().sum::<i64>();
    }
    total
}

/// `_top_tasks_cpu_by_name(trace, limit, lo, hi, include_system)`.
fn top_tasks_cpu_by_name(
    t: &BtfTrace,
    limit: Option<usize>,
    lo: Option<i64>,
    hi: Option<i64>,
    include_system: bool,
) -> IndexMap<String, f64> {
    let total_ns = match (lo, hi) {
        (Some(a), Some(b)) => (b - a).max(1),
        _ => t.time_max - t.time_min,
    };
    if total_ns <= 0 {
        return IndexMap::new();
    }
    let mut task_times: Vec<(&str, i64)> = Vec::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if !include_system && is_system(t, mk) {
            continue;
        }
        let mut t_ns = 0i64;
        for s in segs {
            match (lo, hi) {
                (Some(a), Some(b)) => {
                    if s.end <= a || s.start >= b {
                        continue;
                    }
                    t_ns += s.end.min(b) - s.start.max(a);
                }
                _ => t_ns += s.end - s.start,
            }
        }
        if t_ns > 0 {
            task_times.push((mk.as_str(), t_ns));
        }
    }
    task_times.sort_by(|a, b| b.1.cmp(&a.1));
    let mut out = IndexMap::new();
    for (mk, t_ns) in take_limit(task_times, limit) {
        out.insert(label(t, mk), 100.0 * t_ns as f64 / total_ns as f64);
    }
    out
}

/// `_summarize_time_samples` (the fields the compare tables read).
#[derive(Clone, Debug)]
struct TimeSummary {
    count: i64,
    avg_ns: i64,
    max_ns: i64,
    avg: String,
    max: String,
}

fn summarize_time_samples(samples: &[i64], ts: &str) -> Option<TimeSummary> {
    if samples.is_empty() {
        return None;
    }
    let n = samples.len();
    let avg_ns = py_round(int_div(samples.iter().map(|&x| x as i128).sum(), n as i128));
    let max_ns = *samples.iter().max().unwrap();
    Some(TimeSummary {
        count: n as i64,
        avg_ns,
        max_ns,
        avg: ft(avg_ns, ts),
        max: ft(max_ns, ts),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum SampleKind {
    Exec,
    Inter,
    Block,
}

fn samples_of(t: &BtfTrace, kind: SampleKind, segs: &[crate::model::TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    match kind {
        SampleKind::Exec => exec_slice_samples(segs, lo, hi, Some(t)),
        SampleKind::Inter => inter_arrival_samples(segs, lo, hi),
        SampleKind::Block => blocking_time_samples(segs, lo, hi),
    }
}

/// `_task_metric_compare_by_name` / `_blocking_compare_by_name`.
///
/// The numbers are multiplied by `k`; the texts are of the trace's own unit.
fn task_metric_by_name(
    t: &BtfTrace,
    kind: SampleKind,
    lo: Option<i64>,
    hi: Option<i64>,
    include_system: bool,
    k: i64,
) -> IndexMap<String, TimeSummary> {
    let ts = t.time_scale.as_str();
    let mut out = IndexMap::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if !include_system && is_system(t, mk) {
            continue;
        }
        let samples = samples_of(t, kind, segs, lo, hi);
        if let Some(s) = summarize_time_samples(&samples, ts) {
            out.insert(label(t, mk), TimeSummary { avg_ns: s.avg_ns * k, max_ns: s.max_ns * k, ..s });
        }
    }
    out
}

/// `_task_samples_by_name` (IDLE/TICK excluded), multiplied by `k`.
fn task_samples_by_name(t: &BtfTrace, kind: SampleKind, lo: Option<i64>, hi: Option<i64>, k: i64) -> HashMap<String, Vec<i64>> {
    let mut out = HashMap::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if is_system(t, mk) {
            continue;
        }
        out.insert(label(t, mk), samples_of(t, kind, segs, lo, hi).into_iter().map(|v| v * k).collect());
    }
    out
}

/// `_ks_statistic(a, b)`.
fn ks_statistic(a: &[i64], b: &[i64]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut sa = a.to_vec();
    let mut sb = b.to_vec();
    sa.sort_unstable();
    sb.sort_unstable();
    let (na, nb) = (sa.len(), sb.len());
    let (mut ia, mut ib) = (0usize, 0usize);
    let mut d = 0.0f64;
    while ia < na && ib < nb {
        let (va, vb) = (sa[ia], sb[ib]);
        if va <= vb {
            ia += 1;
        }
        if vb <= va {
            ib += 1;
        }
        let gap = (ia as f64 / na as f64 - ib as f64 / nb as f64).abs();
        if gap > d {
            d = gap;
        }
    }
    d
}

/// `_fmt_ks(a, b)`.
fn fmt_ks(a: Option<&Vec<i64>>, b: Option<&Vec<i64>>) -> String {
    match (a, b) {
        (Some(a), Some(b)) if a.len() >= 3 && b.len() >= 3 => fixed(ks_statistic(a, b), 2),
        _ => "—".into(),
    }
}

/// `_preemption_totals_by_victim` → name → (count, total_ns).
fn preemption_totals_by_victim(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> IndexMap<String, (i64, i64)> {
    let mut out: IndexMap<String, (i64, i64)> = IndexMap::new();
    for ev in collect_preemption_events(t, lo, hi) {
        let e = out.entry(label(t, &ev.victim_mk)).or_insert((0, 0));
        e.0 += 1;
        e.1 += ev.duration_ns;
    }
    out
}

#[derive(Default)]
struct SyncSummary {
    objects: i64,
    holds: i64,
    issues: i64,
    queue: i64,
    mutex: i64,
    sem: i64,
    bounces: i64,
    lock_bounce_migrations: i64,
}

/// `_sync_compare_summary(trace, lo, hi)`.
fn sync_compare_summary(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> SyncSummary {
    if !t.has_sync_object_instrumentation {
        return SyncSummary::default();
    }
    let scope = match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let mut cx = StatsCtx::new(t, scope, 2);
    // Two cursors on one instant still scope the tab (`_cursor_range_for_tab`);
    // `StatsCtx::new` drops such a range as the Statistics panel does.
    (cx.lo, cx.hi) = (lo.filter(|_| scope.is_some()), hi.filter(|_| scope.is_some()));
    let rows = sync_object_rows(&cx, None);
    let mut out = SyncSummary { objects: rows.len() as i64, ..Default::default() };
    for r in &rows {
        out.holds += r.holds as i64;
        out.issues += r.issues as i64;
        out.bounces += r.bounces as i64;
        match r.kind.as_str() {
            "queue" => out.queue += 1,
            "mutex" => out.mutex += 1,
            "sem" => out.sem += 1,
            _ => {}
        }
    }
    out.lock_bounce_migrations = match scope {
        Some((a, b)) => t.lock_bounce_migration_ns.iter().filter(|&&ns| a <= ns && ns <= b).count() as i64,
        None => t.lock_bounce_migration_ns.len() as i64,
    };
    out
}

// ---------------------------------------------------------------------------
// compare_analysis_tables
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) struct RespRow {
    pub name: String,
    pub p99_a: i64,
    pub p99_b: i64,
    pub delta_ns: i64,
}

#[derive(Clone, Debug)]
pub(crate) struct MutexRow {
    pub name: String,
    pub total_a: i64,
    pub total_b: i64,
    pub delta_ns: i64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Metrics {
    pub response_p99_a: i64,
    pub response_p99_b: i64,
    pub response_p99_task_a: String,
    pub response_p99_task_b: String,
    pub mutex_ns_a: i64,
    pub mutex_ns_b: i64,
    pub deadline_misses_a: i64,
    pub deadline_misses_b: i64,
}

/// `compare_analysis_tables(...)` with every row (`row_limit=None`).
pub(crate) struct Extras {
    pub response: Vec<RespRow>,
    pub mutex_block: Vec<MutexRow>,
    pub metrics: Metrics,
    pub shared: Vec<SharedPattern>,
}

fn to_syncs_wait(w: &MutexWait) -> crate::stats::syncs::MutexWait {
    crate::stats::syncs::MutexWait {
        waiter: w.waiter.clone(),
        waiter_mk: w.waiter_mk.clone(),
        owner: w.owner.clone(),
        owner_mk: w.owner_mk.clone(),
        object: w.object.clone(),
        start: w.start,
        stop: w.stop,
        duration: w.duration,
        jump_ns: w.jump_ns,
    }
}

/// `str(r.get("task") or r.get("mk"))`
fn task_or_mk_key(task: &str, mk: &str) -> String {
    if !task.is_empty() {
        task.to_string()
    } else if !mk.is_empty() {
        mk.to_string()
    } else {
        "None".to_string()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compare_analysis_tables(
    a: &BtfTrace,
    b: &BtfTrace,
    lo_a: Option<i64>,
    hi_a: Option<i64>,
    lo_b: Option<i64>,
    hi_b: Option<i64>,
    deadlines: &IndexMap<String, i64>,
) -> Extras {
    let evs_a = ux::harvest(a, lo_a, hi_a);
    let evs_b = ux::harvest(b, lo_b, hi_b);
    let waits_a = pair_mutex_waits(&harvest_mutex_holds(a, lo_a, hi_a), crate::stats::syncs::mutex_handoff_slack(a));
    let waits_b = pair_mutex_waits(&harvest_mutex_holds(b, lo_b, hi_b), crate::stats::syncs::mutex_handoff_slack(b));
    let resp_a = analyze_response_times(&evs_a);
    let resp_b = analyze_response_times(&evs_b);
    let mut by_a: IndexMap<String, i64> = IndexMap::new();
    for r in &resp_a.rows {
        by_a.insert(task_or_mk_key(&r.task, &r.mk), r.stats.p99_ns);
    }
    let mut by_b: IndexMap<String, i64> = IndexMap::new();
    for r in &resp_b.rows {
        by_b.insert(task_or_mk_key(&r.task, &r.mk), r.stats.p99_ns);
    }
    let names: Vec<String> = {
        let mut s: Vec<String> = by_a.keys().chain(by_b.keys()).cloned().collect::<IndexSet<_>>().into_iter().collect();
        s.sort();
        s
    };
    let mut m = Metrics::default();
    let mut response = Vec::new();
    // The times of both sides are in the finer of the two units.
    let (_, ka, kb) = crate::timefmt::common_time_scale(&a.time_scale, &b.time_scale);
    for name in &names {
        let pa = by_a.get(name).copied().unwrap_or(0) * ka;
        let pb = by_b.get(name).copied().unwrap_or(0) * kb;
        if pa > m.response_p99_a {
            m.response_p99_a = pa;
            m.response_p99_task_a = name.clone();
        }
        if pb > m.response_p99_b {
            m.response_p99_b = pb;
            m.response_p99_task_b = name.clone();
        }
        if pa != 0 || pb != 0 {
            response.push(RespRow { name: name.clone(), p99_a: pa, p99_b: pb, delta_ns: pa - pb });
        }
    }
    response.sort_by_key(|r| std::cmp::Reverse(r.delta_ns.unsigned_abs()));

    let sw_a: Vec<_> = waits_a.iter().map(to_syncs_wait).collect();
    let sw_b: Vec<_> = waits_b.iter().map(to_syncs_wait).collect();
    let mut mutex_a: IndexMap<String, i64> = IndexMap::new();
    for r in mutex_blocking_table(&sw_a, 24) {
        mutex_a.insert(task_or_mk_key(&r.task, &r.mk), r.total_ns);
    }
    let mut mutex_b: IndexMap<String, i64> = IndexMap::new();
    for r in mutex_blocking_table(&sw_b, 24) {
        mutex_b.insert(task_or_mk_key(&r.task, &r.mk), r.total_ns);
    }
    let mut mnames: Vec<String> = mutex_a.keys().chain(mutex_b.keys()).cloned().collect::<IndexSet<_>>().into_iter().collect();
    mnames.sort();
    let mut mutex_block = Vec::new();
    for name in mnames {
        let ta = mutex_a.get(&name).copied().unwrap_or(0) * ka;
        let tb = mutex_b.get(&name).copied().unwrap_or(0) * kb;
        m.mutex_ns_a += ta;
        m.mutex_ns_b += tb;
        mutex_block.push(MutexRow { name, total_a: ta, total_b: tb, delta_ns: ta - tb });
    }
    mutex_block.sort_by_key(|r| std::cmp::Reverse(r.delta_ns.unsigned_abs()));

    let misses = |events: &[Episode], time_scale: &str| -> i64 {
        deadline_misses(events.iter().map(|ev| (ev.mk.as_str(), ev.task.as_str(), ev.duration)), deadlines, time_scale).len() as i64
    };
    m.deadline_misses_a = misses(&resp_a.events, &a.time_scale);
    m.deadline_misses_b = misses(&resp_b.events, &b.time_scale);
    let anoms_a = detect_timeline_anomalies(&evs_a, 12, &waits_a, deadlines, &a.time_scale);
    let anoms_b = detect_timeline_anomalies(&evs_b, 12, &waits_b, deadlines, &b.time_scale);
    let shared = recurring_patterns_across(&anoms_a, &anoms_b);
    Extras { response, mutex_block, metrics: m, shared }
}

/// `recurring_patterns_across(anomalies_a, anomalies_b, min_count=1)`.
///
/// Python iterates `set(a) & set(b)` (hash order) before a stable sort on
/// `(-(count_a + count_b), -duration)`; ties keep `a`'s first-seen order here.
fn recurring_patterns_across(a: &[Episode], b: &[Episode]) -> Vec<SharedPattern> {
    struct Rec<'a> {
        count: i64,
        worst: &'a Episode,
    }
    fn index(anoms: &[Episode]) -> IndexMap<(String, String), Rec<'_>> {
        let mut by: IndexMap<(String, String), Rec<'_>> = IndexMap::new();
        for ev in anoms {
            let task = if !ev.task.is_empty() { ev.task.clone() } else { ev.mk.clone() };
            let kind = ev.kind.to_string();
            if task.is_empty() || kind.is_empty() {
                continue;
            }
            let rec = by.entry((task, kind)).or_insert(Rec { count: 0, worst: ev });
            rec.count += 1;
            if ev.duration > rec.worst.duration {
                rec.worst = ev;
            }
        }
        by
    }
    let ia = index(a);
    let ib = index(b);
    let mut rows: Vec<(i64, i64, SharedPattern)> = Vec::new();
    for (key, ra) in &ia {
        let Some(rb) = ib.get(key) else { continue };
        if ra.count < 1 || rb.count < 1 {
            continue;
        }
        let (task, kind) = key;
        let worst = if ra.worst.duration >= rb.worst.duration { ra.worst } else { rb.worst };
        let mut f: IndexMap<String, Cell> = IndexMap::new();
        f.insert("task".into(), Cell::s(task.clone()));
        f.insert("mk".into(), Cell::s(if worst.mk.is_empty() { task.clone() } else { worst.mk.clone() }));
        f.insert("kind".into(), Cell::s(kind.clone()));
        f.insert("count_a".into(), Cell::Int(ra.count));
        f.insert("count_b".into(), Cell::Int(rb.count));
        f.insert("start".into(), Cell::Int(worst.start));
        f.insert("stop".into(), Cell::Int(worst.stop));
        f.insert("jump_ns".into(), Cell::Int(if worst.jump_ns != 0 { worst.jump_ns } else { worst.start }));
        f.insert("duration".into(), Cell::Int(worst.duration));
        f.insert("section".into(), Cell::s("patterns"));
        f.insert(
            "reason".into(),
            Cell::s(format!("{}× / {}× {} for {}", ra.count, rb.count, kind_label_or(kind), task)),
        );
        rows.push((ra.count + rb.count, worst.duration, SharedPattern { fields: f }));
    }
    rows.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| y.1.cmp(&x.1)));
    rows.into_iter().map(|r| r.2).collect()
}

// ---------------------------------------------------------------------------
// Evidence (evidence_side + compare_evidence.build_comparison_evidence)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct EvSide {
    /// `cpu.get(name, 0)`: `None` → the int 0.
    cpu: Option<f64>,
    runs: i64,
    execution: i64,
    blocking: i64,
    response: i64,
    cores: Vec<String>,
    primary: Option<String>,
    migrations: i64,
}

#[allow(clippy::too_many_arguments)]
fn evidence_side(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
    blocking: &IndexMap<String, TimeSummary>,
    response: &[RespRow],
    side_a: bool,
    k: i64,
) -> IndexMap<String, EvSide> {
    let cpu = top_tasks_cpu_by_name(t, None, lo, hi, true);
    let execution = task_metric_by_name(t, SampleKind::Exec, lo, hi, true, k);
    let mut resp: HashMap<&str, i64> = HashMap::new();
    for r in response {
        resp.insert(&r.name, if side_a { r.p99_a } else { r.p99_b });
    }
    let mut out: IndexMap<String, EvSide> = IndexMap::new();
    let empty: Vec<crate::model::TaskSegment> = Vec::new();
    for mk in &t.tasks {
        let name = label(t, mk);
        let mut times: BTreeMap<&str, i64> = BTreeMap::new();
        for seg in t.seg_map_by_merge_key.get(mk).unwrap_or(&empty) {
            let hi_v = hi.unwrap_or(seg.end);
            let lo_v = lo.unwrap_or(seg.start);
            let d = (seg.end.min(hi_v) - seg.start.max(lo_v)).max(0);
            if d != 0 {
                *times.entry(&seg.core).or_insert(0) += d;
            }
        }
        let cores: Vec<String> = times.keys().map(|c| c.to_string()).collect();
        let primary = {
            let mut best: Option<(&str, i64)> = None;
            for (c, v) in &times {
                // sorted(cores, key=lambda c: (-times[c], c))[0]
                match best {
                    None => best = Some((c, *v)),
                    Some((_, bv)) if *v > bv => best = Some((c, *v)),
                    _ => {}
                }
            }
            best.map(|(c, _)| c.to_string())
        };
        let migrations = t
            .migrations_by_mk
            .get(mk)
            .map(|v| {
                v.iter()
                    .filter(|m| lo.is_none_or(|l| m.ns >= l) && hi.is_none_or(|h| m.ns <= h))
                    .count() as i64
            })
            .unwrap_or(0);
        let ev = EvSide {
            cpu: cpu.get(&name).copied(),
            runs: execution.get(&name).map(|e| e.count).unwrap_or(0),
            execution: execution.get(&name).map(|e| e.max_ns).unwrap_or(0),
            blocking: blocking.get(&name).map(|e| e.max_ns).unwrap_or(0),
            response: resp.get(name.as_str()).copied().unwrap_or(0),
            cores,
            primary,
            migrations,
        };
        out.insert(name, ev);
    }
    out
}

fn cpu_cell(v: Option<f64>) -> Cell {
    match v {
        Some(f) => Cell::Float(f),
        None => Cell::Int(0),
    }
}

/// `describe_core_distribution(a, b)`.
fn describe_core_distribution(a: &EvSide, b: &EvSide) -> &'static str {
    let ca: std::collections::BTreeSet<&String> = a.cores.iter().collect();
    let cb: std::collections::BTreeSet<&String> = b.cores.iter().collect();
    if ca == cb {
        return if a.primary == b.primary { "Stable" } else { "Primary changed" };
    }
    if ca.is_subset(&cb) {
        return "Expanded";
    }
    if cb.is_subset(&ca) {
        return "Reduced";
    }
    "Core set changed"
}

/// A Python number that is either an `int` or a `float`.
#[derive(Clone, Copy, Debug)]
enum Num {
    I(i64),
    F(f64),
}

impl Num {
    fn f(self) -> f64 {
        match self {
            Num::I(i) => i as f64,
            Num::F(f) => f,
        }
    }
    fn cell(self) -> Cell {
        match self {
            Num::I(i) => Cell::Int(i),
            Num::F(f) => Cell::Float(f),
        }
    }
    fn sub(self, o: Num) -> Num {
        match (self, o) {
            (Num::I(a), Num::I(b)) => Num::I(a - b),
            _ => Num::F(self.f() - o.f()),
        }
    }
}

/// Total order used by the evidence sorts (`-x` keys on numbers).
fn cmp_f64(a: f64, b: f64) -> std::cmp::Ordering {
    a.num_cmp(&b)
}

fn build_comparison_evidence(
    a: &IndexMap<String, EvSide>,
    b: &IndexMap<String, EvSide>,
    metadata: &[(&str, i64, i64)],
) -> IndexMap<String, Rows> {
    let mut out: IndexMap<String, Rows> = IndexMap::new();
    for spec in COMPARE_EVIDENCE.iter() {
        out.insert(spec.key.to_string(), Vec::new());
    }
    let empty = EvSide::default();
    let ta: i64 = a.values().map(|r| r.migrations).sum();
    let tb: i64 = b.values().map(|r| r.migrations).sum();
    let mut names: Vec<&String> = a.keys().chain(b.keys()).collect::<IndexSet<_>>().into_iter().collect();
    names.sort();
    let mut presence = Vec::new();
    let mut relative: Vec<(Option<f64>, Vec<Cell>)> = Vec::new();
    let mut core_dist = Vec::new();
    let mut mig_conc: Vec<(f64, Vec<Cell>)> = Vec::new();
    let mut timing: Vec<(f64, f64, Vec<Cell>)> = Vec::new();
    for name in names {
        let in_a = a.contains_key(name);
        let in_b = b.contains_key(name);
        let x = a.get(name).unwrap_or(&empty);
        let y = b.get(name).unwrap_or(&empty);
        if !in_a || !in_b {
            presence.push(vec![
                Cell::s(name.clone()),
                Cell::Bool(in_a),
                Cell::Bool(in_b),
                cpu_cell(x.cpu),
                cpu_cell(y.cpu),
                Cell::Int(x.runs),
                Cell::Int(y.runs),
                Cell::s(if in_a { "Missing in Candidate" } else { "New in Candidate" }),
            ]);
        }
        let cores_cell = |e: &EvSide| Cell::List(e.cores.clone());
        let primary_cell = |e: &EvSide| match &e.primary {
            Some(p) => Cell::s(p.clone()),
            None => Cell::None,
        };
        core_dist.push(vec![
            Cell::s(name.clone()),
            cores_cell(x),
            cores_cell(y),
            primary_cell(x),
            primary_cell(y),
            Cell::s(describe_core_distribution(x, y)),
        ]);
        let sa = if ta != 0 { Num::F(x.migrations as f64 / ta as f64 * 100.0) } else { Num::I(0) };
        let sb = if tb != 0 { Num::F(y.migrations as f64 / tb as f64 * 100.0) } else { Num::I(0) };
        if x.migrations != 0 || y.migrations != 0 {
            // max(r[3:5]) keeps the first of equal values.
            let mx = if sb.f() > sa.f() { sb.f() } else { sa.f() };
            mig_conc.push((
                mx,
                vec![
                    Cell::s(name.clone()),
                    Cell::Int(x.migrations),
                    Cell::Int(y.migrations),
                    sa.cell(),
                    sb.cell(),
                    sb.sub(sa).cell(),
                ],
            ));
        }
        let mut reasons: Vec<String> = Vec::new();
        let mut deltas: Vec<i64> = Vec::new();
        for (key, lab) in [
            ("execution", "Execution Max"),
            ("blocking", "Blocking Max"),
            ("response", "Response P99"),
            ("migrations", "Migrations"),
        ] {
            let (av, bv) = match key {
                "execution" => (x.execution, y.execution),
                "blocking" => (x.blocking, y.blocking),
                "response" => (x.response, y.response),
                _ => (x.migrations, y.migrations),
            };
            let d = bv - av;
            deltas.push(if key == "migrations" { -d } else { d });
            if d != 0 {
                let reason = if key == "execution" {
                    format!("Execution max {}", if d > 0 { "increased" } else { "decreased" })
                } else if key == "migrations" {
                    "Migration activity changed".to_string()
                } else {
                    format!("{lab} changed")
                };
                reasons.push(reason);
                let rel = if av != 0 { Some(d as f64 / av as f64 * 100.0) } else { None };
                relative.push((
                    rel,
                    vec![
                        Cell::s(format!("{lab} / {name}")),
                        Cell::Int(av),
                        Cell::Int(bv),
                        Cell::Int(d),
                        match rel {
                            Some(r) => Cell::Float(r),
                            None => Cell::None,
                        },
                        Cell::s(if d > 0 { "Increased" } else { "Decreased" }),
                    ],
                ));
            }
        }
        if !reasons.is_empty() {
            let reason = if reasons.len() > 1 { "Multiple timing metrics changed".to_string() } else { reasons[0].clone() };
            let m3 = deltas[..3].iter().map(|d| d.unsigned_abs()).max().unwrap_or(0) as f64;
            let m4 = deltas[3].unsigned_abs() as f64;
            let mut row = vec![Cell::s(name.clone())];
            row.extend(deltas.iter().map(|&d| Cell::Int(d)));
            row.push(Cell::s(reason));
            timing.push((m3, m4, row));
        }
    }
    // relative: key (-abs(rel or inf), label)
    relative.sort_by(|x, y| {
        let kx = -(x.0.map(f64::abs).unwrap_or(f64::INFINITY));
        let ky = -(y.0.map(f64::abs).unwrap_or(f64::INFINITY));
        cmp_f64(kx, ky).then_with(|| x.1[0].text().cmp(&y.1[0].text()))
    });
    mig_conc.sort_by(|x, y| cmp_f64(-x.0, -y.0).then_with(|| x.1[0].text().cmp(&y.1[0].text())));
    timing.sort_by(|x, y| {
        cmp_f64(-x.0, -y.0)
            .then_with(|| cmp_f64(-x.1, -y.1))
            .then_with(|| x.2[0].text().cmp(&y.2[0].text()))
    });
    out.insert("task_presence".into(), presence);
    out.insert("relative_changes".into(), relative.into_iter().map(|r| r.1).collect());
    out.insert("core_distribution".into(), core_dist);
    out.insert("migration_concentration".into(), mig_conc.into_iter().map(|r| r.1).collect());
    out.insert("timing_change_candidates".into(), timing.into_iter().map(|r| r.2).collect());
    out.insert(
        "trace_comparability".into(),
        metadata
            .iter()
            .map(|(item, av, bv)| {
                let same = av == bv;
                vec![
                    Cell::s(*item),
                    Cell::Int(*av),
                    Cell::Int(*bv),
                    Cell::s(if same { "Same" } else { "Different" }),
                    Cell::s(if same { "No structural difference" } else { "Review difference; workload equivalence unknown" }),
                ]
            })
            .collect(),
    );
    out
}

// ---------------------------------------------------------------------------
// _build_trace_compare_rows
// ---------------------------------------------------------------------------

fn union_names<'a, V1, V2>(a: &'a IndexMap<String, V1>, b: &'a IndexMap<String, V2>) -> Vec<&'a String> {
    a.keys().chain(b.keys()).collect::<IndexSet<_>>().into_iter().collect()
}

/// Sort names by `(-max(count_a, count_b), name.lower())`.
fn sort_by_count_then_lower(names: &mut [&String], count: impl Fn(&str) -> i64) {
    names.sort_by_cached_key(|n| (std::cmp::Reverse(count(n)), n.to_lowercase()));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build(
    ta: &BtfTrace,
    tb: &BtfTrace,
    lo_a: Option<i64>,
    hi_a: Option<i64>,
    lo_b: Option<i64>,
    hi_b: Option<i64>,
    deadlines: &IndexMap<String, i64>,
    row_limit: Option<usize>,
    top_limit: Option<usize>,
) -> CompareTables {
    // Every time below is in one unit, also when those of the traces differ.
    let (ts, ka, kb) = crate::timefmt::common_time_scale(&ta.time_scale, &tb.time_scale);
    let a = trace_summary_snapshot(ta, lo_a, hi_a).scaled(ka);
    let b = trace_summary_snapshot(tb, lo_b, hi_b).scaled(kb);
    let lb_text = |v: Option<f64>| match v {
        Some(x) => format!("{}%", fixed(x, 1)),
        None => "—".into(),
    };
    let tick_label = |v: &str| {
        if v == "unknown" {
            "unknown".to_string()
        } else if v.is_empty() {
            "UNKNOWN".to_string()
        } else {
            v.to_uppercase()
        }
    };
    let cs_rate_a = per_second(a.context_switches as f64, a.span_ns, ts);
    let cs_rate_b = per_second(b.context_switches as f64, b.span_ns, ts);
    let mig_rate_a = per_second(a.migrations as f64, a.span_ns, ts);
    let mig_rate_b = per_second(b.migrations as f64, b.span_ns, ts);
    let block_a = blocking_total_ns(ta, lo_a, hi_a) * ka;
    let block_b = blocking_total_ns(tb, lo_b, hi_b) * kb;
    let int_row = |lab: &str, x: i64, y: i64| vec![s(lab), Cell::Int(x), Cell::Int(y), s(fmt_signed_int_delta(x - y))];
    let time_row = |lab: &str, x: i64, y: i64| {
        vec![s(lab), s(ftt(x, ts)), s(ftt(y, ts)), s(fmt_signed_time_delta(x - y, ts))]
    };
    let pct_delta = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => fmt_signed_pct_delta(x - y),
        _ => "—".into(),
    };
    let mut summary: Rows = vec![
        time_row("Span", a.span_ns, b.span_ns),
        int_row("Tasks", a.tasks, b.tasks),
        int_row("Segments", a.segments, b.segments),
        int_row("STI events", a.sti_events, b.sti_events),
        int_row("Context switches", a.context_switches, b.context_switches),
        vec![
            s("Context switches /s"),
            s(fmt_rate_per_s(cs_rate_a)),
            s(fmt_rate_per_s(cs_rate_b)),
            s(fmt_signed_rate_delta(cs_rate_a.unwrap_or(-1.0), cs_rate_b.unwrap_or(-1.0))),
        ],
        time_row("Core gap avg", a.gap_avg_ns, b.gap_avg_ns),
        time_row("Core gap max", a.gap_max_ns, b.gap_max_ns),
        int_row("Migrations (total)", a.migrations, b.migrations),
        vec![
            s("Migrations /s"),
            s(fmt_rate_per_s(mig_rate_a)),
            s(fmt_rate_per_s(mig_rate_b)),
            s(fmt_signed_rate_delta(mig_rate_a.unwrap_or(-1.0), mig_rate_b.unwrap_or(-1.0))),
        ],
        int_row("Migrated tasks", a.migrated_tasks, b.migrated_tasks),
        vec![
            s("Blocking time /s"),
            s(fmt_blocking_per_s(block_a, a.span_ns, ts)),
            s(fmt_blocking_per_s(block_b, b.span_ns, ts)),
            s(fmt_blocking_per_s_delta(block_a, block_b, a.span_ns, b.span_ns, ts)),
        ],
        vec![
            s("Load Balance Score"),
            s(lb_text(a.load_balance_score)),
            s(lb_text(b.load_balance_score)),
            s(pct_delta(a.load_balance_score, b.load_balance_score)),
        ],
        vec![
            s("Load Balance σ"),
            s(lb_text(a.load_balance_sigma)),
            s(lb_text(b.load_balance_sigma)),
            s(pct_delta(a.load_balance_sigma, b.load_balance_sigma)),
        ],
        vec![s("Tick health"), s(tick_label(&a.tick_health)), s(tick_label(&b.tick_health)), s("—")],
        vec![s("Tick mode"), s(a.tick_mode.clone()), s(b.tick_mode.clone()), s("—")],
        int_row("Tick count", a.tick_count, b.tick_count),
        int_row("Missed ticks (est.)", a.missed_ticks, b.missed_ticks),
    ];

    // Top tasks
    let map_rank_a = top_tasks_cpu_by_name(ta, top_limit, lo_a, hi_a, false);
    let map_rank_b = top_tasks_cpu_by_name(tb, top_limit, lo_b, hi_b, false);
    let (map_a, map_b) = if top_limit.is_none_or(|n| n == 0) {
        (map_rank_a.clone(), map_rank_b.clone())
    } else {
        (
            top_tasks_cpu_by_name(ta, None, lo_a, hi_a, false),
            top_tasks_cpu_by_name(tb, None, lo_b, hi_b, false),
        )
    };
    let mut names = union_names(&map_rank_a, &map_rank_b);
    names.sort_by(|x, y| {
        let kx = -map_a.get(*x).copied().unwrap_or(0.0).max(map_b.get(*x).copied().unwrap_or(0.0));
        let ky = -map_a.get(*y).copied().unwrap_or(0.0).max(map_b.get(*y).copied().unwrap_or(0.0));
        cmp_f64(kx, ky).then_with(|| x.to_lowercase().cmp(&y.to_lowercase()))
    });
    let pct_txt = |v: Option<f64>| match v {
        Some(x) => fixed(x, 1),
        None => "—".into(),
    };
    let top: Rows = names
        .iter()
        .map(|n| {
            let pa = map_a.get(*n).copied();
            let pb = map_b.get(*n).copied();
            vec![
                s((*n).clone()),
                s(pct_txt(pa)),
                s(pct_txt(pb)),
                s(fmt_signed_pct_delta(pa.unwrap_or(0.0) - pb.unwrap_or(0.0))),
            ]
        })
        .collect();

    // Core utilization
    let util_a: IndexMap<String, f64> = core_util_pct_rows(ta, lo_a, hi_a).into_iter().map(|r| (r.core, r.pct)).collect();
    let util_b: IndexMap<String, f64> = core_util_pct_rows(tb, lo_b, hi_b).into_iter().map(|r| (r.core, r.pct)).collect();
    let mut core_names: Vec<String> = union_names(&util_a, &util_b).into_iter().cloned().collect();
    core_names.sort_by_cached_key(|c| core_sort_key(c));
    let core_util: Rows = core_names
        .iter()
        .map(|c| {
            let pa = util_a.get(c).copied();
            let pb = util_b.get(c).copied();
            vec![
                s(c.clone()),
                s(pct_txt(pa)),
                s(pct_txt(pb)),
                s(fmt_signed_pct_delta(pa.unwrap_or(0.0) - pb.unwrap_or(0.0))),
            ]
        })
        .collect();

    // Migrations
    let mut rows_a: IndexMap<String, MigrationRow> = IndexMap::new();
    for r in migration_rows_in(ta, lo_a, hi_a) {
        rows_a.insert(r.mk.clone(), r);
    }
    let mut rows_b: IndexMap<String, MigrationRow> = IndexMap::new();
    for r in migration_rows_in(tb, lo_b, hi_b) {
        rows_b.insert(r.mk.clone(), r);
    }
    let mut keys = union_names(&rows_a, &rows_b);
    keys.sort_by_cached_key(|k| rows_a.get(*k).or_else(|| rows_b.get(*k)).map(|r| r.name.to_lowercase()).unwrap_or_default());
    let migrations: Rows = keys
        .iter()
        .map(|k| {
            let ra = rows_a.get(*k);
            let rb = rows_b.get(*k);
            let name = ra.or(rb).map(|r| r.name.clone()).unwrap_or_default();
            let ma = ra.map(|r| r.n_mig as i64).unwrap_or(0);
            let mb = rb.map(|r| r.n_mig as i64).unwrap_or(0);
            let rate = |r: Option<&MigrationRow>| r.map(|r| r.migr_rate.clone()).unwrap_or_else(|| "—".into());
            let dwell = |r: Option<&MigrationRow>| r.map(|r| r.avg_dwell.clone()).unwrap_or_else(|| "—".into());
            let rps = |r: Option<&MigrationRow>| r.map(|r| r.rate_per_s).unwrap_or(-1.0);
            let dtu = |r: Option<&MigrationRow>| r.map(|r| r.avg_dwell_tu).unwrap_or(-1);
            let ping = |r: Option<&MigrationRow>| r.map(|r| r.ping_pong as i64).unwrap_or(0);
            let cores = |r: Option<&MigrationRow>| match r {
                Some(r) => Cell::Int(r.n_cores as i64),
                None => s("—"),
            };
            let primary = |r: Option<&MigrationRow>| match r {
                Some(r) => format!("{} {}%", r.primary, fixed(r.primary_pct, 0)),
                None => "—".into(),
            };
            vec![
                s(name),
                Cell::Int(ma),
                Cell::Int(mb),
                Cell::Int(ma - mb),
                s(rate(ra)),
                s(rate(rb)),
                s(fmt_signed_rate_delta(rps(ra), rps(rb))),
                s(dwell(ra)),
                s(dwell(rb)),
                // -1 (no dwell) stays below zero.
                s(fmt_signed_dwell_delta(dtu(ra) * ka, dtu(rb) * kb, ts)),
                Cell::Int(ping(ra)),
                Cell::Int(ping(rb)),
                cores(ra),
                cores(rb),
                s(primary(ra)),
                s(primary(rb)),
            ]
        })
        .collect();

    // Execution / blocking / inter-arrival
    let exec_a = task_metric_by_name(ta, SampleKind::Exec, lo_a, hi_a, false, ka);
    let exec_b = task_metric_by_name(tb, SampleKind::Exec, lo_b, hi_b, false, kb);
    let block_ma = task_metric_by_name(ta, SampleKind::Block, lo_a, hi_a, false, ka);
    let block_mb = task_metric_by_name(tb, SampleKind::Block, lo_b, hi_b, false, kb);
    let ia_a = task_metric_by_name(ta, SampleKind::Inter, lo_a, hi_a, false, ka);
    let ia_b = task_metric_by_name(tb, SampleKind::Inter, lo_b, hi_b, false, kb);
    let metric_rows = |ma: &IndexMap<String, TimeSummary>,
                       mb: &IndexMap<String, TimeSummary>,
                       kind: SampleKind,
                       samp_a: &HashMap<String, Vec<i64>>,
                       samp_b: &HashMap<String, Vec<i64>>|
     -> Rows {
        let mut names = union_names(ma, mb);
        sort_by_count_then_lower(&mut names, |n| {
            ma.get(n).map(|e| e.count).unwrap_or(0).max(mb.get(n).map(|e| e.count).unwrap_or(0))
        });
        take_limit(names, row_limit)
            .into_iter()
            .map(|n| {
                let x = ma.get(n);
                let y = mb.get(n);
                let delta = if kind == SampleKind::Exec {
                    x.map(|e| e.max_ns).unwrap_or(0) - y.map(|e| e.max_ns).unwrap_or(0)
                } else {
                    x.map(|e| e.avg_ns).unwrap_or(0) - y.map(|e| e.avg_ns).unwrap_or(0)
                };
                let txt = |e: Option<&TimeSummary>, f: fn(&TimeSummary) -> &String| e.map(|e| f(e).clone()).unwrap_or_else(|| "—".into());
                vec![
                    s(n.clone()),
                    Cell::Int(x.map(|e| e.count).unwrap_or(0)),
                    Cell::Int(y.map(|e| e.count).unwrap_or(0)),
                    s(txt(x, |e| &e.avg)),
                    s(txt(y, |e| &e.avg)),
                    s(txt(x, |e| &e.max)),
                    s(txt(y, |e| &e.max)),
                    s(fmt_signed_time_delta(delta, ts)),
                    s(fmt_ks(samp_a.get(n.as_str()), samp_b.get(n.as_str()))),
                ]
            })
            .collect()
    };
    let execution = metric_rows(
        &exec_a,
        &exec_b,
        SampleKind::Exec,
        &task_samples_by_name(ta, SampleKind::Exec, lo_a, hi_a, ka),
        &task_samples_by_name(tb, SampleKind::Exec, lo_b, hi_b, kb),
    );
    let blocking = metric_rows(
        &block_ma,
        &block_mb,
        SampleKind::Block,
        &task_samples_by_name(ta, SampleKind::Block, lo_a, hi_a, ka),
        &task_samples_by_name(tb, SampleKind::Block, lo_b, hi_b, kb),
    );
    let inter_arrival = metric_rows(
        &ia_a,
        &ia_b,
        SampleKind::Inter,
        &task_samples_by_name(ta, SampleKind::Inter, lo_a, hi_a, ka),
        &task_samples_by_name(tb, SampleKind::Inter, lo_b, hi_b, kb),
    );

    // Preemption
    let pre_a = preemption_totals_by_victim(ta, lo_a, hi_a);
    let pre_b = preemption_totals_by_victim(tb, lo_b, hi_b);
    let mut pre_names = union_names(&pre_a, &pre_b);
    sort_by_count_then_lower(&mut pre_names, |n| {
        pre_a.get(n).map(|e| e.0).unwrap_or(0).max(pre_b.get(n).map(|e| e.0).unwrap_or(0))
    });
    let preemption: Rows = take_limit(pre_names, row_limit)
        .into_iter()
        .map(|n| {
            let x = pre_a.get(n);
            let y = pre_b.get(n);
            let ca = x.map(|e| e.0).unwrap_or(0);
            let cb = y.map(|e| e.0).unwrap_or(0);
            vec![
                s(n.clone()),
                Cell::Int(ca),
                Cell::Int(cb),
                s(fmt_signed_int_delta(ca - cb)),
                s(x.map(|e| ft(e.1 * ka, ts)).unwrap_or_else(|| "—".into())),
                s(y.map(|e| ft(e.1 * kb, ts)).unwrap_or_else(|| "—".into())),
            ]
        })
        .collect();

    // Sync
    let sa = sync_compare_summary(ta, lo_a, hi_a);
    let sb = sync_compare_summary(tb, lo_b, hi_b);
    let sync: Rows = vec![
        int_row("Sync objects", sa.objects, sb.objects),
        int_row("Holds (paired)", sa.holds, sb.holds),
        int_row("Issues", sa.issues, sb.issues),
        int_row("Lock-bounce migrations", sa.lock_bounce_migrations, sb.lock_bounce_migrations),
        int_row("Core Affinity Violations (bounce)", sa.bounces, sb.bounces),
        int_row("Mutex objects", sa.mutex, sb.mutex),
        int_row("Semaphore objects", sa.sem, sb.sem),
        int_row("Queue objects", sa.queue, sb.queue),
    ];

    // compare_analysis_tables
    let full = compare_analysis_tables(ta, tb, lo_a, hi_a, lo_b, hi_b, deadlines);
    let m = &full.metrics;
    summary.push(vec![
        s("Response P99 (worst task)"),
        s(fmt_p99_with_task(m.response_p99_a, &m.response_p99_task_a, ts)),
        s(fmt_p99_with_task(m.response_p99_b, &m.response_p99_task_b, ts)),
        s(fmt_signed_time_delta(m.response_p99_a - m.response_p99_b, ts)),
    ]);
    summary.push(vec![
        s("Mutex blocking (total)"),
        s(ftt(m.mutex_ns_a, ts)),
        s(ftt(m.mutex_ns_b, ts)),
        s(fmt_signed_time_delta(m.mutex_ns_a - m.mutex_ns_b, ts)),
    ]);
    summary.push(vec![
        s("Mutex blocking /s"),
        s(fmt_blocking_per_s(m.mutex_ns_a, a.span_ns, ts)),
        s(fmt_blocking_per_s(m.mutex_ns_b, b.span_ns, ts)),
        s(fmt_blocking_per_s_delta(m.mutex_ns_a, m.mutex_ns_b, a.span_ns, b.span_ns, ts)),
    ]);
    summary.push(int_row("Deadline misses", m.deadline_misses_a, m.deadline_misses_b));

    let (n_lim, unlimited) = match row_limit {
        None | Some(0) => (15, true),
        Some(n) => (n, false),
    };
    let (resp_out, mutex_out, shared_out): (Vec<&RespRow>, Vec<&MutexRow>, Vec<SharedPattern>) = if unlimited {
        (full.response.iter().collect(), full.mutex_block.iter().collect(), full.shared.clone())
    } else {
        let sh = if n_lim == 15 { 6 } else { n_lim };
        (
            full.response.iter().take(n_lim).collect(),
            full.mutex_block.iter().take(n_lim).collect(),
            full.shared.iter().take(sh).cloned().collect(),
        )
    };
    let response: Rows = resp_out
        .iter()
        .map(|r| vec![s(r.name.clone()), s(ft(r.p99_a, ts)), s(ft(r.p99_b, ts)), s(fmt_signed_time_delta(r.delta_ns, ts))])
        .collect();
    let mutex_block: Rows = mutex_out
        .iter()
        .map(|r| vec![s(r.name.clone()), s(ft(r.total_a, ts)), s(ft(r.total_b, ts)), s(fmt_signed_time_delta(r.delta_ns, ts))])
        .collect();
    let trends = trend_rows(&[("Trace A".to_string(), a.clone()), ("Trace B".to_string(), b.clone())]);

    // Evidence
    let ev_a = evidence_side(ta, lo_a, hi_a, &block_ma, &full.response, true, ka);
    let ev_b = evidence_side(tb, lo_b, hi_b, &block_mb, &full.response, false, kb);
    let evidence = build_comparison_evidence(
        &ev_a,
        &ev_b,
        &[
            (&format!("Trace span ({ts})"), a.span_ns, b.span_ns),
            ("Task count", ev_a.len() as i64, ev_b.len() as i64),
            ("Core count", ta.core_names.len() as i64, tb.core_names.len() as i64),
        ],
    );

    // Charts
    let sorted_union = |x: Vec<&String>| {
        let mut v: Vec<String> = x.into_iter().cloned().collect();
        v.sort();
        v
    };
    let mut charts: IndexMap<String, Vec<PairItem>> = IndexMap::new();
    charts.insert(
        "top".into(),
        sorted_union(union_names(&map_a, &map_b))
            .into_iter()
            .map(|n| PairItem {
                a: map_a.get(&n).copied().unwrap_or(0.0),
                b: map_b.get(&n).copied().unwrap_or(0.0),
                label: n,
            })
            .collect(),
    );
    charts.insert(
        "core_util".into(),
        core_names
            .iter()
            .map(|n| PairItem {
                label: n.clone(),
                a: util_a.get(n).copied().unwrap_or(0.0),
                b: util_b.get(n).copied().unwrap_or(0.0),
            })
            .collect(),
    );
    let metric_pairs = |ma: &IndexMap<String, TimeSummary>, mb: &IndexMap<String, TimeSummary>, max: bool| -> Vec<PairItem> {
        let f = |e: Option<&TimeSummary>| e.map(|e| if max { e.max_ns } else { e.avg_ns }).unwrap_or(0) as f64;
        sorted_union(union_names(ma, mb))
            .into_iter()
            .map(|n| PairItem { a: f(ma.get(&n)), b: f(mb.get(&n)), label: n })
            .collect()
    };
    charts.insert("execution".into(), metric_pairs(&exec_a, &exec_b, true));
    charts.insert("blocking".into(), metric_pairs(&block_ma, &block_mb, true));
    charts.insert("inter_arrival".into(), metric_pairs(&ia_a, &ia_b, false));
    charts.insert(
        "mutex_block".into(),
        full.mutex_block
            .iter()
            .map(|r| PairItem { label: r.name.clone(), a: r.total_a as f64, b: r.total_b as f64 })
            .collect(),
    );

    let names_of = |t: &BtfTrace| -> Vec<String> {
        let set: std::collections::BTreeSet<String> = t.tasks.iter().map(|mk| label(t, mk)).collect();
        set.into_iter().collect()
    };
    let shape = Shape {
        cores_a: ta.core_names.len(),
        cores_b: tb.core_names.len(),
        task_names_a: names_of(ta),
        task_names_b: names_of(tb),
        span_a_ns: a.span_ns,
        span_b_ns: b.span_ns,
    };
    CompareTables {
        summary,
        top,
        core_util,
        migrations,
        execution,
        blocking,
        inter_arrival,
        preemption,
        sync,
        response,
        mutex_block,
        shared_patterns: shared_out,
        trends,
        evidence,
        charts,
        shape,
    }
}

/// `_current_trend_rows`: one row per open tab, the spans in the finest unit
/// of all.
pub(crate) fn current_trend_rows(tabs: &[(String, &BtfTrace, Option<i64>, Option<i64>)]) -> Rows {
    let mult = |t: &BtfTrace| crate::timefmt::ns_multiplier(&t.time_scale);
    let low = tabs.iter().map(|x| mult(x.1)).fold(f64::INFINITY, f64::min);
    let items: Vec<(String, Snapshot)> = tabs
        .iter()
        .map(|(name, t, lo, hi)| {
            (name.clone(), trace_summary_snapshot(t, *lo, *hi).scaled((mult(t) / low).round() as i64))
        })
        .collect();
    trend_rows(&items)
}
