//! Statistics sections: cores health core_breakdown concurrency
//! switch_overhead switch_reason sched_load idle tasks.
//!
//! Ports of `_core_util_pct_rows`, `_gini_coefficient`, `_core_util_stddev`,
//! `_load_balance_metrics`, `_tick_health_report`, `_core_time_breakdown`,
//! `_concurrent_core_active_rows`, `_switch_overhead_rows`,
//! `_switch_overhead_aggregate`, `_classify_offcpu_gaps`,
//! `_switch_reason_rows`, `ux_explore.core_util_over_time`,
//! `_sched_load_over_time_rows`, `_idle_analysis_rows` and
//! `_StatsPanel._task_cpu_rows`, plus the matching blocks of
//! `write_statistics_csv_report` (stats.py 15957–16123).
//!
//! Each `*_rows` function returns typed rows carrying the raw values the
//! Statistics panel needs (ns, merge key / core for click-to-jump); the
//! `csv_*` functions only format them.

use crate::names::NumOrd;
use super::common::{
    core_segs_in_range, ft, nearest_rank_index, py_round, seg_overlap_ns, task_segs_in_range, us,
};
use super::csv::{Cell, Csv};
use super::ux::UxEvent;
use super::StatsCtx;
use crate::model::{BtfTrace, TaskSegment};
use crate::names::{
    is_idle_task_name, parse_task_name, task_display_name, task_merge_key, try_parse_btf_int,
};
use crate::timefmt::to_ns;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Private helpers
// ---------------------------------------------------------------------------

/// Python `sum(floats)` (CPython ≥ 3.12 uses Neumaier compensated summation).
fn py_fsum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let mut s = 0.0f64;
    let mut c = 0.0f64;
    let mut first = true;
    for x in it {
        if first {
            s = x;
            first = false;
            continue;
        }
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    if c != 0.0 && c.is_finite() {
        s += c;
    }
    s
}

/// Python `round(x, nd)` for a float (correctly rounded, ties to even).
fn py_round_nd(x: f64, nd: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.nd$}").parse().unwrap_or(x)
}

/// Classification of a raw task name (`_parse_task_name(raw)[2]`), cached.
#[derive(Clone, Copy)]
struct NameClass {
    idle: bool,
    /// `tname == "TICK"`
    tick: bool,
    /// `tname.upper() == "TICK"`
    tick_ci: bool,
}

#[derive(Default)]
struct NameCache<'a> {
    m: HashMap<&'a str, NameClass>,
}

impl<'a> NameCache<'a> {
    fn get(&mut self, raw: &'a str) -> NameClass {
        *self.m.entry(raw).or_insert_with(|| {
            let n = parse_task_name(raw).2;
            NameClass {
                idle: is_idle_task_name(&n),
                tick: n == "TICK",
                tick_ci: n.to_uppercase() == "TICK",
            }
        })
    }
}

fn fmt_ns(v: i64, ts: &str) -> String {
    us(&ft(v as f64, ts))
}

// ---------------------------------------------------------------------------
// Core Utilization (excl. IDLE/TICK) + load balance
// ---------------------------------------------------------------------------

/// One row of Core Utilization: core name and CPU % excluding IDLE/TICK.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreUtilRow {
    pub core: String,
    pub pct: f64,
}

/// `_core_util_pct_rows(trace, lo, hi)` (= `_StatsPanel._core_util_rows`).
pub fn core_util_rows(cx: &StatsCtx) -> Vec<CoreUtilRow> {
    core_util_pct_rows(cx.t, cx.lo, cx.hi)
}

/// `_core_util_pct_rows` on an explicit scope.
pub fn core_util_pct_rows(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<CoreUtilRow> {
    if lo.is_none() && hi.is_none() && !t.core_util_pct.is_empty() {
        return t
            .core_names
            .iter()
            .map(|c| CoreUtilRow {
                core: c.clone(),
                pct: t.core_util_pct.get(c).copied().unwrap_or(0.0),
            })
            .collect();
    }
    let total_ns = match (lo, hi) {
        (Some(a), Some(b)) => b - a,
        _ => t.time_max - t.time_min,
    };
    if total_ns <= 0 {
        return vec![];
    }
    let mut nc = NameCache::default();
    let mut rows = vec![];
    for core in &t.core_names {
        let segs = core_segs_in_range(t, core, lo, hi);
        let mut active: i64 = 0;
        for s in segs {
            let k = nc.get(&s.task);
            if k.tick || k.idle {
                continue;
            }
            active += match (lo, hi) {
                (Some(a), Some(b)) => seg_overlap_ns(s, a, b),
                _ => s.end - s.start,
            };
        }
        rows.push(CoreUtilRow {
            core: core.clone(),
            pct: 100.0 * active as f64 / total_ns as f64,
        });
    }
    rows
}

/// `_gini_coefficient` (0 = equality, 1 = max inequality).
pub fn gini_coefficient(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 2 {
        return 0.0;
    }
    let total = py_fsum(values.iter().copied());
    if total == 0.0 {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.num_cmp(b));
    let mut cumsum = 0.0f64;
    let mut num = 0.0f64;
    for x in v {
        cumsum += x;
        num += cumsum;
    }
    let nf = n as f64;
    let g = (nf + 1.0) / nf - (2.0 * num) / (nf * total);
    0.0f64.max(1.0f64.min(g))
}

/// `_core_util_stddev` (population σ of core utilisation %).
pub fn core_util_stddev(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 2 {
        return 0.0;
    }
    let mean = py_fsum(values.iter().copied()) / n as f64;
    (py_fsum(values.iter().map(|v| (v - mean) * (v - mean))) / n as f64).sqrt()
}

/// `_load_balance_metrics` result (panel gauge).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadBalance {
    pub score: f64,
    pub gini: f64,
    pub stddev: f64,
    /// `"ok"`, `"amber"` or `"red"`.
    pub zone: &'static str,
    pub amber: bool,
    pub red: bool,
}

/// `_load_balance_metrics(pcts)`: `None` for < 2 cores or all-zero load.
pub fn load_balance_metrics(pcts: &[f64]) -> Option<LoadBalance> {
    if pcts.len() < 2 || py_fsum(pcts.iter().copied()) <= 0.0 {
        return None;
    }
    let gini = gini_coefficient(pcts);
    let stddev = core_util_stddev(pcts);
    let score = 0.0f64.max(100.0 * (1.0 - gini));
    let zone = if score < 70.0 {
        "red"
    } else if stddev > 30.0 {
        "amber"
    } else {
        "ok"
    };
    Some(LoadBalance {
        score,
        gini,
        stddev,
        zone,
        amber: zone != "ok",
        red: zone == "red",
    })
}

pub fn csv_cores(cx: &StatsCtx, w: &mut Csv) {
    let rows = core_util_rows(cx);
    w.blank();
    w.title(format!(
        "Core Utilization (excl. IDLE/TICK){}",
        cx.scope_suffix
    ));
    w.row(["Core", "CPU %"]);
    if rows.is_empty() {
        w.row(["No data", ""]);
        return;
    }
    for r in &rows {
        w.row([r.core.clone(), format!("{:.1}%", r.pct)]);
    }
    if rows.len() >= 2 {
        let pcts: Vec<f64> = rows.iter().map(|r| r.pct).collect();
        let gini = gini_coefficient(&pcts);
        let sd = core_util_stddev(&pcts);
        w.row([
            "Load Balance Score".to_string(),
            format!("{:.0}%", 0.0f64.max(100.0 * (1.0 - gini))),
        ]);
        w.row([
            "Core Utilization Std Dev (σ)".to_string(),
            format!("{sd:.1}%"),
        ]);
        w.row(["Gini Coefficient (G)".to_string(), format!("{gini:.4}")]);
    }
}

// ---------------------------------------------------------------------------
// Trace Health (TICK)
// ---------------------------------------------------------------------------

const TICK_HEALTH_DEFAULT_HZ: f64 = 1000.0;
const TICK_RATE_META_KEYS: [&str; 7] = [
    "tickrate",
    "tick_rate",
    "tickratehz",
    "tick_rate_hz",
    "configtick_rate_hz",
    "tickhz",
    "tick_hz",
];
const TICK_HEALTH_GAP_FACTOR: f64 = 2.0;
const TICK_HEALTH_TICKLESS_CV: f64 = 0.05;

/// `_tick_expected_period(trace)` → (period in native units, `"metadata"` | `"default"`).
pub fn tick_expected_period(t: &BtfTrace) -> (f64, &'static str) {
    let ts = if t.time_scale.is_empty() {
        "ns".to_string()
    } else {
        t.time_scale.to_lowercase()
    };
    let per_s = match ts.as_str() {
        "ps" => 1e12,
        "ns" => 1e9,
        "us" => 1e6,
        "ms" => 1e3,
        "s" => 1.0,
        _ => 1e9,
    };
    for (key, value) in &t.meta {
        if !TICK_RATE_META_KEYS.contains(&key.to_lowercase().as_str()) {
            continue;
        }
        let v = value.trim().to_lowercase();
        let v = v.strip_suffix("hz").unwrap_or(&v).trim().to_string();
        if let Some(hz) = try_parse_btf_int(&v) {
            if hz > 0 {
                return (per_s / hz as f64, "metadata");
            }
        }
    }
    (per_s / TICK_HEALTH_DEFAULT_HZ, "default")
}

/// One "Large TICK gaps" row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickGap {
    pub start: i64,
    pub end: i64,
    pub gap: i64,
    pub missed: i64,
}

/// `_tick_health_report` result.
#[derive(Clone, Debug, PartialEq)]
pub struct TickHealth {
    pub expected_period: f64,
    pub expected_period_source: &'static str,
    pub tick_count: usize,
    /// `int(round(avg_period))`
    pub avg_period: i64,
    pub max_gap: i64,
    pub large_gaps: Vec<TickGap>,
    pub missed_estimate: i64,
    /// `"good"`, `"warning"`, `"critical"` or `"unknown"` (no ticks).
    pub health: &'static str,
    pub is_tickless: bool,
    pub tick_deltas: Vec<i64>,
    pub tick_cv: f64,
}

/// `_tick_health_report(trace, lo, hi)` for the context scope.
pub fn tick_health_rows(cx: &StatsCtx) -> TickHealth {
    tick_health_report(cx.t, cx.lo, cx.hi)
}

/// `_tick_health_report(trace, lo, hi)`.
pub fn tick_health_report(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> TickHealth {
    let mut times: Vec<i64> = t.tick_sti_times.clone();
    let mut counts: Vec<Option<i64>> = t.tick_sti_counts.clone();
    if let (Some(lo), Some(hi)) = (lo, hi) {
        let mut nt = vec![];
        let mut nc = vec![];
        for (i, &tm) in times.iter().enumerate() {
            if lo <= tm && tm <= hi {
                nt.push(tm);
                nc.push(counts.get(i).copied().flatten());
            }
        }
        times = nt;
        counts = nc;
    }
    let (period, source) = tick_expected_period(t);
    if times.is_empty() {
        return TickHealth {
            expected_period: period,
            expected_period_source: source,
            tick_count: 0,
            avg_period: 0,
            max_gap: 0,
            large_gaps: vec![],
            missed_estimate: 0,
            health: "unknown",
            is_tickless: false,
            tick_deltas: vec![],
            tick_cv: 0.0,
        };
    }
    let threshold = period * TICK_HEALTH_GAP_FACTOR;
    let mut large_gaps = vec![];
    let mut deltas: Vec<i64> = vec![];
    let mut sum_delta: i128 = 0;
    let mut max_gap: i64 = 0;
    let mut missed_total: i64 = 0;
    for i in 1..times.len() {
        let prev = counts.get(i - 1).copied().flatten();
        let cur = counts.get(i).copied().flatten();
        if let (Some(p), Some(c)) = (prev, cur) {
            if p == c {
                continue;
            }
        }
        let delta = times[i] - times[i - 1];
        deltas.push(delta);
        sum_delta += delta as i128;
        if delta > max_gap {
            max_gap = delta;
        }
        if (delta as f64) > threshold {
            let missed = 0i64.max(py_round(delta as f64 / period) - 1);
            missed_total += missed;
            large_gaps.push(TickGap {
                start: times[i - 1],
                end: times[i],
                gap: delta,
                missed,
            });
        }
    }
    let n = deltas.len();
    let avg_period = if n > 0 {
        sum_delta as f64 / n as f64
    } else {
        period
    };
    let mut cv = 0.0;
    if n > 1 && avg_period > 0.0 {
        let var = py_fsum(deltas.iter().map(|&d| {
            let x = d as f64 - avg_period;
            x * x
        })) / n as f64;
        cv = var.powf(0.5) / avg_period;
    }
    let is_tickless = cv > TICK_HEALTH_TICKLESS_CV;
    let health = if large_gaps.is_empty() {
        "good"
    } else if max_gap as f64 / period > 10.0 {
        "critical"
    } else {
        "warning"
    };
    TickHealth {
        expected_period: period,
        expected_period_source: source,
        tick_count: times.len(),
        avg_period: py_round(avg_period),
        max_gap,
        large_gaps,
        missed_estimate: missed_total,
        health,
        is_tickless,
        tick_deltas: deltas,
        tick_cv: cv,
    }
}

/// `_tick_health_severity`: `ok` / `warning` / `error`. Tickless idle leaves
/// long gaps, so these alone are no error in that mode.
pub fn tick_health_severity(tick: &TickHealth) -> &'static str {
    match tick.health {
        _ if tick.tick_count == 0 => "ok",
        "" | "good" => "ok",
        "critical" if !tick.is_tickless => "error",
        _ => "warning",
    }
}

pub fn csv_health(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    let tick = tick_health_rows(cx);
    w.blank();
    w.title(format!("Trace Health (TICK){}", cx.scope_suffix));
    if tick.tick_count == 0 {
        w.row(["No STI TICK events", ""]);
        return;
    }
    w.row(["Status".to_string(), tick.health.to_uppercase()]);
    w.row(["Mode", if tick.is_tickless { "TICKLESS" } else { "TICK" }]);
    w.row([
        "Interval CV".to_string(),
        format!("{:.2}%", tick.tick_cv * 100.0),
    ]);
    crate::csv_row!(w; "Ticks", tick.tick_count);
    w.row(["Avg period".to_string(), fmt_ns(tick.avg_period, ts)]);
    w.row(["Max gap".to_string(), fmt_ns(tick.max_gap, ts)]);
    crate::csv_row!(w; "Missed ticks (est.)", tick.missed_estimate);
    w.blank();
    w.title("Large TICK gaps");
    w.row(["Start", "End", "Gap", "Missed"]);
    if tick.large_gaps.is_empty() {
        w.row(["No large gaps", "", "", ""]);
    } else {
        for g in &tick.large_gaps {
            crate::csv_row!(w; fmt_ns(g.start, ts), fmt_ns(g.end, ts), fmt_ns(g.gap, ts), g.missed);
        }
    }
}

// ---------------------------------------------------------------------------
// Core Time Breakdown
// ---------------------------------------------------------------------------

/// `_core_time_breakdown` row: per-core active / idle / tick / gap time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreBreakdownRow {
    pub core: String,
    pub active_ns: i64,
    pub idle_ns: i64,
    pub tick_ns: i64,
    pub gap_ns: i64,
    pub span_ns: i64,
}

impl CoreBreakdownRow {
    fn pct(&self, v: i64) -> f64 {
        100.0 * v as f64 / self.span_ns.max(1) as f64
    }
    pub fn active_pct(&self) -> f64 {
        self.pct(self.active_ns)
    }
    pub fn idle_pct(&self) -> f64 {
        self.pct(self.idle_ns)
    }
    pub fn tick_pct(&self) -> f64 {
        self.pct(self.tick_ns)
    }
    pub fn gap_pct(&self) -> f64 {
        self.pct(self.gap_ns)
    }
}

/// `_core_time_breakdown(trace, lo, hi)`.
pub fn core_breakdown_rows(cx: &StatsCtx) -> Vec<CoreBreakdownRow> {
    let t = cx.t;
    let eff_lo = cx.lo.unwrap_or(t.time_min);
    let eff_hi = cx.hi.unwrap_or(t.time_max);
    let span = (eff_hi - eff_lo).max(1);
    let mut nc = NameCache::default();
    let mut out = vec![];
    for core in &t.core_names {
        let (mut a, mut i, mut k, mut tot) = (0i64, 0i64, 0i64, 0i64);
        for s in t.core_segs.get(core).map(|v| v.as_slice()).unwrap_or(&[]) {
            let slo = s.start.max(eff_lo);
            let shi = s.end.min(eff_hi);
            if slo >= shi {
                continue;
            }
            let d = shi - slo;
            let c = nc.get(&s.task);
            if c.idle {
                i += d;
            } else if c.tick_ci {
                k += d;
            } else {
                a += d;
            }
            tot += d;
        }
        out.push(CoreBreakdownRow {
            core: core.clone(),
            active_ns: a,
            idle_ns: i,
            tick_ns: k,
            gap_ns: 0i64.max(span - tot),
            span_ns: span,
        });
    }
    out
}

pub fn csv_core_breakdown(cx: &StatsCtx, w: &mut Csv) {
    let rows = core_breakdown_rows(cx);
    w.blank();
    w.title(format!("Core Time Breakdown{}", cx.scope_suffix));
    w.row(["Core", "Active %", "Idle %", "Tick %", "Gap %"]);
    if rows.is_empty() {
        w.row(["No core data", "", "", "", ""]);
        return;
    }
    for r in &rows {
        w.row([
            r.core.clone(),
            format!("{:.1}%", r.active_pct()),
            format!("{:.1}%", r.idle_pct()),
            format!("{:.1}%", r.tick_pct()),
            format!("{:.1}%", r.gap_pct()),
        ]);
    }
}

// ---------------------------------------------------------------------------
// Concurrent Core Active Distribution
// ---------------------------------------------------------------------------

/// `_concurrent_core_active_rows` row: time with exactly `n_active` cores busy.
#[derive(Clone, Debug, PartialEq)]
pub struct ConcurrencyRow {
    /// Number of concurrently active cores (also the plot key).
    pub n_active: usize,
    pub dur_ns: i64,
    pub pct: f64,
}

/// `_concurrent_core_active_rows(trace, lo, hi)`.
pub fn concurrency_rows(cx: &StatsCtx) -> Vec<ConcurrencyRow> {
    let t = cx.t;
    let t0 = cx.lo.unwrap_or(t.time_min);
    let t1 = cx.hi.unwrap_or(t.time_max);
    let span = (t1 - t0).max(1);
    let n_cores = t.core_names.len();
    if n_cores == 0 || t1 <= t0 {
        return vec![];
    }
    let mut nc = NameCache::default();
    let mut events: Vec<(i64, i64)> = vec![];
    for core in &t.core_names {
        for s in t.core_segs.get(core).map(|v| v.as_slice()).unwrap_or(&[]) {
            let c = nc.get(&s.task);
            if c.idle || c.tick {
                continue;
            }
            let (mut a, mut b) = (s.start, s.end);
            if b <= t0 || a >= t1 {
                continue;
            }
            a = a.max(t0);
            b = b.min(t1);
            if b <= a {
                continue;
            }
            events.push((a, 1));
            events.push((b, -1));
        }
    }
    events.sort();
    let mut dur = vec![0i64; n_cores + 1];
    let mut active: i64 = 0;
    let mut prev = t0;
    let level = |a: i64| a.clamp(0, n_cores as i64) as usize;
    for (tm, d) in events {
        if tm > prev {
            dur[level(active)] += tm - prev;
            prev = tm;
        }
        active += d;
    }
    if t1 > prev {
        dur[level(active)] += t1 - prev;
    }
    dur.iter()
        .enumerate()
        .filter(|(_, d)| **d > 0)
        .map(|(n, &d)| ConcurrencyRow {
            n_active: n,
            dur_ns: d,
            pct: 100.0 * d as f64 / span as f64,
        })
        .collect()
}

pub fn csv_concurrency(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!(
        "Concurrent Core Active Distribution{}",
        cx.scope_suffix
    ));
    w.row(["Active Cores", "Duration", "% of Span"]);
    let rows = concurrency_rows(cx);
    if rows.is_empty() {
        w.row(["No data", "", ""]);
        return;
    }
    for r in &rows {
        crate::csv_row!(w; r.n_active, fmt_ns(r.dur_ns, ts), format!("{:.1}%", r.pct));
    }
}

// ---------------------------------------------------------------------------
// Kernel Switch Overhead
// ---------------------------------------------------------------------------

/// `_switch_overhead_rows` row (gaps between consecutive slices on a core).
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchOverheadRow {
    pub core: String,
    pub switches: usize,
    pub min_ns: i64,
    pub avg_ns: i64,
    pub max_ns: i64,
    pub total_ns: i64,
    /// % of the scope span.
    pub pct: f64,
}

/// `_switch_overhead_aggregate` ("All cores" row).
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchOverheadAggregate {
    pub cores: usize,
    pub switches: usize,
    pub overhead_ns: i64,
    pub mean_pct: f64,
}

/// `_switch_overhead_rows(trace, lo, hi)`.
pub fn switch_overhead_rows(cx: &StatsCtx) -> Vec<SwitchOverheadRow> {
    let t = cx.t;
    let span = match (cx.lo, cx.hi) {
        (Some(a), Some(b)) => (b - a).max(1),
        _ => (t.time_max - t.time_min).max(1),
    };
    let mut rows = vec![];
    for core in &t.core_names {
        let segs = t.core_segs.get(core).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut samples: Vec<i64> = vec![];
        for i in 1..segs.len() {
            let (prev, cur) = (&segs[i - 1], &segs[i]);
            if let (Some(lo), Some(hi)) = (cx.lo, cx.hi) {
                if !(lo <= cur.start && cur.start <= hi) {
                    continue;
                }
            }
            let gap = cur.start - prev.end;
            samples.push(if gap > 0 { gap } else { 0 });
        }
        if samples.is_empty() {
            continue;
        }
        let total: i64 = samples.iter().sum();
        rows.push(SwitchOverheadRow {
            core: core.clone(),
            switches: samples.len(),
            min_ns: *samples.iter().min().unwrap(),
            avg_ns: py_round(total as f64 / samples.len() as f64),
            max_ns: *samples.iter().max().unwrap(),
            total_ns: total,
            pct: 100.0 * total as f64 / span as f64,
        });
    }
    rows
}

/// `_switch_overhead_aggregate(rows)`.
pub fn switch_overhead_aggregate(rows: &[SwitchOverheadRow]) -> SwitchOverheadAggregate {
    let n = rows.len();
    SwitchOverheadAggregate {
        cores: n,
        switches: rows.iter().map(|r| r.switches).sum(),
        overhead_ns: rows.iter().map(|r| r.total_ns).sum(),
        mean_pct: if n > 0 {
            py_fsum(rows.iter().map(|r| r.pct)) / n as f64
        } else {
            0.0
        },
    }
}

pub fn csv_switch_overhead(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Kernel Switch Overhead{}", cx.scope_suffix));
    w.row([
        "Core",
        "Switches",
        "Min",
        "Avg",
        "Max",
        "Total Overhead",
        "% of Core",
    ]);
    let rows = switch_overhead_rows(cx);
    if rows.is_empty() {
        w.row(["No data", "", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        crate::csv_row!(w;
            r.core.clone(), r.switches,
            fmt_ns(r.min_ns, ts), fmt_ns(r.avg_ns, ts), fmt_ns(r.max_ns, ts), fmt_ns(r.total_ns, ts),
            format!("{:.2}%", r.pct));
    }
    let agg = switch_overhead_aggregate(&rows);
    crate::csv_row!(w;
        "All cores", agg.switches, "", "", "",
        fmt_ns(agg.overhead_ns, ts), format!("{:.2}%", agg.mean_pct));
}

// ---------------------------------------------------------------------------
// Switch Reason Breakdown (off-CPU gap classification)
// ---------------------------------------------------------------------------

/// STI take/give/suspend within this many native units of a slice end is
/// treated as the cause of the following off-CPU gap (`_OFFCPU_STI_WINDOW`).
const OFFCPU_STI_WINDOW: i64 = 50;

/// `_OFFCPU_GAP_KINDS`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OffCpuKind {
    Preempted,
    Blocked,
    Suspended,
    PeriodWait,
    Unknown,
}

impl OffCpuKind {
    /// Python kind string (`"preempted"`, `"blocked"`, `"suspended"`, `"period_wait"`, `"unknown"`).
    pub fn as_str(self) -> &'static str {
        match self {
            OffCpuKind::Preempted => "preempted",
            OffCpuKind::Blocked => "blocked",
            OffCpuKind::Suspended => "suspended",
            OffCpuKind::PeriodWait => "period_wait",
            OffCpuKind::Unknown => "unknown",
        }
    }
}

/// One off-CPU gap between consecutive slices of a task: `(gap_ns, kind, at_ns)`
/// where `at_ns` is the resume time (next slice start).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffCpuGap {
    pub gap_ns: i64,
    pub kind: OffCpuKind,
    pub at_ns: i64,
}

static SUSPEND_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^suspend\s+(.+)$").unwrap());

fn has_time_near(sorted: &[i64], t: i64, window: i64) -> bool {
    let i = sorted.partition_point(|&x| x < t - window);
    i < sorted.len() && sorted[i] <= t + window
}

fn has_sync_cause(times: &[i64], pairs: &[(i64, &str)], t: i64, core: &str, window: i64) -> bool {
    let mut i = times.partition_point(|&x| x < t - window);
    while i < times.len() && times[i] <= t + window {
        if pairs[i].1 == core {
            return true;
        }
        i += 1;
    }
    false
}

/// `_classify_offcpu_gaps(trace, lo, hi)`: merge key → off-CPU gaps (insertion
/// order of `seg_map_by_merge_key`; tasks without gaps are omitted).
pub fn classify_offcpu_gaps(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> IndexMap<String, Vec<OffCpuGap>> {
    let core_starts: HashMap<&str, Vec<i64>> = t
        .core_segs
        .iter()
        .map(|(c, segs)| (c.as_str(), segs.iter().map(|s| s.start).collect()))
        .collect();
    let mut sync_ev: Vec<(i64, &str)> = vec![];
    for tgt in ["mutex", "sem", "queue"] {
        for ev in t
            .sti_events_by_target
            .get(tgt)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            let note: &str = &ev.note;
            if note.starts_with("take") || note.starts_with("recv") {
                sync_ev.push((ev.time, &ev.core));
            }
        }
    }
    sync_ev.sort();
    let sync_times: Vec<i64> = sync_ev.iter().map(|p| p.0).collect();
    let mut suspend_by_mk: HashMap<String, Vec<i64>> = HashMap::new();
    for ev in t
        .sti_events_by_target
        .get("task")
        .map(|v| v.as_slice())
        .unwrap_or(&[])
    {
        let note: &str = &ev.note;
        if !note.starts_with("suspend") {
            continue;
        }
        let Some(m) = SUSPEND_RE.captures(note) else {
            continue;
        };
        let smk = task_merge_key(m[1].trim());
        suspend_by_mk.entry(smk).or_default().push(ev.time);
    }
    for v in suspend_by_mk.values_mut() {
        v.sort();
    }
    // cs.task → (merge key, is idle, is TICK) of the task occupying the core.
    let mut occ: HashMap<&str, (String, bool, bool)> = HashMap::new();
    let empty: Vec<i64> = vec![];
    let mut out = IndexMap::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 {
            continue;
        }
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        let tn = parse_task_name(raw).2;
        if is_idle_task_name(&tn) || tn == "TICK" {
            continue;
        }
        let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
        ordered.sort_by_key(|s| s.start);
        let susp = suspend_by_mk.get(mk).unwrap_or(&empty);
        let mut gaps = vec![];
        for i in 1..ordered.len() {
            let (prev, nxt) = (ordered[i - 1], ordered[i]);
            let (g0, g1) = (prev.end, nxt.start);
            if g1 <= g0 {
                continue;
            }
            if let (Some(lo), Some(hi)) = (lo, hi) {
                let fully = |s: &TaskSegment| s.start >= lo && s.end <= hi;
                if !(fully(prev) && fully(nxt)) {
                    continue;
                }
            }
            let gap = g1 - g0;
            let core: &str = &prev.core;
            let cslist = t.core_segs.get(core).map(|v| v.as_slice()).unwrap_or(&[]);
            let cstarts = core_starts.get(core).unwrap_or(&empty);
            let mut non_idle: i64 = 0;
            let mut idle: i64 = 0;
            // From the slice that runs when the gap begins: bisect_right(cstarts, g0) - 1
            let mut j = cstarts.partition_point(|&x| x <= g0).saturating_sub(1);
            while j < cslist.len() {
                let cs = &cslist[j];
                j += 1;
                if cs.start >= g1 {
                    break;
                }
                if cs.end <= g0 {
                    continue;
                }
                let ov = cs.end.min(g1) - cs.start.max(g0);
                if ov <= 0 {
                    continue;
                }
                let e = occ.entry(&*cs.task).or_insert_with(|| {
                    let cmk = task_merge_key(&cs.task);
                    let r = t
                        .task_repr
                        .get(&cmk)
                        .map(|s| s.as_str())
                        .unwrap_or(&cs.task);
                    let cn = parse_task_name(r).2;
                    let (i, k) = (is_idle_task_name(&cn), cn == "TICK");
                    (cmk, i, k)
                });
                if e.0 == *mk {
                    continue;
                }
                if e.1 {
                    idle += ov;
                } else if !e.2 {
                    non_idle += ov;
                }
            }
            let kind = if non_idle > 0 {
                OffCpuKind::Preempted
            } else if !susp.is_empty() && has_time_near(susp, g0, OFFCPU_STI_WINDOW) {
                OffCpuKind::Suspended
            } else if has_sync_cause(&sync_times, &sync_ev, g0, core, OFFCPU_STI_WINDOW) {
                OffCpuKind::Blocked
            } else if idle as f64 >= 0.8 * gap as f64 {
                OffCpuKind::PeriodWait
            } else {
                OffCpuKind::Unknown
            };
            gaps.push(OffCpuGap {
                gap_ns: gap,
                kind,
                at_ns: g1,
            });
        }
        if !gaps.is_empty() {
            out.insert(mk.clone(), gaps);
        }
    }
    out
}

/// `_switch_reason_rows` row: off-CPU switch-reason counts for one task.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchReasonRow {
    /// Merge key (click → highlight task).
    pub mk: String,
    pub name: String,
    pub preempted: usize,
    pub blocked: usize,
    pub suspended: usize,
    pub period_wait: usize,
    pub unknown: usize,
    pub total: usize,
    /// Involuntary (preempted) switches per second.
    pub preempt_rate_per_s: f64,
}

/// `_switch_reason_rows(trace, lo, hi)` (most-preempted first).
pub fn switch_reason_rows(cx: &StatsCtx) -> Vec<SwitchReasonRow> {
    let t = cx.t;
    let span = match (cx.lo, cx.hi) {
        (Some(a), Some(b)) => (b - a).max(1),
        _ => (t.time_max - t.time_min).max(1),
    };
    let span_s = to_ns(span as f64, cx.ts()) / 1_000_000_000.0;
    let by_mk = classify_offcpu_gaps(t, cx.lo, cx.hi);
    let mut rows = vec![];
    for (mk, gaps) in &by_mk {
        let mut c = [0usize; 5];
        for g in gaps {
            c[match g.kind {
                OffCpuKind::Preempted => 0,
                OffCpuKind::Blocked => 1,
                OffCpuKind::Suspended => 2,
                OffCpuKind::PeriodWait => 3,
                OffCpuKind::Unknown => 4,
            }] += 1;
        }
        let name = task_display_name(t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk));
        let rate = if span_s > 0.0 {
            c[0] as f64 / span_s
        } else {
            0.0
        };
        rows.push(SwitchReasonRow {
            mk: mk.clone(),
            name,
            preempted: c[0],
            blocked: c[1],
            suspended: c[2],
            period_wait: c[3],
            unknown: c[4],
            total: gaps.len(),
            preempt_rate_per_s: rate,
        });
    }
    let keyed: Vec<String> = rows.iter().map(|r| r.name.to_lowercase()).collect();
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        rows[b]
            .preempted
            .cmp(&rows[a].preempted)
            .then(rows[b].total.cmp(&rows[a].total))
            .then(keyed[a].cmp(&keyed[b]))
    });
    let mut slots: Vec<Option<SwitchReasonRow>> = rows.into_iter().map(Some).collect();
    idx.into_iter().map(|i| slots[i].take().unwrap()).collect()
}

/// `_fmt_rate_per_s`
pub fn fmt_rate_per_s(rate: Option<f64>) -> String {
    match rate {
        None => "—".into(),
        Some(r) if r.abs() < 0.005 => "0/s".into(),
        Some(r) => format!("{r:.2}/s"),
    }
}

pub fn csv_switch_reason(cx: &StatsCtx, w: &mut Csv) {
    w.blank();
    w.title(format!("Switch Reason Breakdown{}", cx.scope_suffix));
    w.row([
        "Task",
        "Preempted",
        "Blocked",
        "Suspended",
        "Period",
        "Other",
        "Total",
        "Preempt/s",
    ]);
    let rows = switch_reason_rows(cx);
    if rows.is_empty() {
        w.row(["No data", "", "", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        crate::csv_row!(w;
            r.name.clone(), r.preempted, r.blocked, r.suspended, r.period_wait, r.unknown, r.total,
            fmt_rate_per_s(Some(r.preempt_rate_per_s)));
    }
}

// ---------------------------------------------------------------------------
// Scheduling Load Over Time (core_util_over_time grid)
// ---------------------------------------------------------------------------

/// `ux_explore.CORE_TIME_BINS`
pub const CORE_TIME_BINS: usize = 16;

/// One core cell of a `core_util_over_time` bin.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreTimeCell {
    /// `int(busy_ns)`
    pub ns: i64,
    /// `round(pct, 1)`
    pub pct: f64,
}

/// One time bin of `core_util_over_time`.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreTimeBin {
    pub index: usize,
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    /// Per core (grid `cores` order).
    pub cells: IndexMap<String, CoreTimeCell>,
    pub peak_pct: f64,
    pub peak_core: String,
}

/// `ux_explore.core_util_over_time` result.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreTimeGrid {
    pub cores: Vec<String>,
    pub bins: Vec<CoreTimeBin>,
    pub bin_ns: i64,
    pub lo: i64,
    pub hi: i64,
}

/// `ux_explore.core_util_over_time(events, cores, lo, hi, bins)`.
pub fn core_util_over_time(
    events: &[UxEvent],
    cores: &[String],
    lo: Option<i64>,
    hi: Option<i64>,
    bins: usize,
) -> CoreTimeGrid {
    let execs: Vec<&UxEvent> = events.iter().filter(|e| e.kind == "exec").collect();
    if execs.is_empty() {
        return CoreTimeGrid {
            cores: cores.to_vec(),
            bins: vec![],
            bin_ns: 0,
            lo: 0,
            hi: 0,
        };
    }
    let t0 = lo.unwrap_or_else(|| execs.iter().map(|e| e.start).min().unwrap());
    let mut t1 = hi.unwrap_or_else(|| execs.iter().map(|e| e.stop).max().unwrap());
    if t1 <= t0 {
        t1 = t0 + 1;
    }
    let n = 4usize.max(32usize.min(if bins == 0 { CORE_TIME_BINS } else { bins }));
    let width = 1.0f64.max((t1 - t0) as f64 / n as f64);
    let mut core_list: Vec<String> = cores.iter().filter(|c| !c.is_empty()).cloned().collect();
    let mut busy: HashMap<String, Vec<f64>> = HashMap::new();
    let t0f = t0 as f64;
    for ev in execs {
        let core = &ev.core;
        if core.is_empty() {
            continue;
        }
        if !core_list.contains(core) {
            core_list.push(core.clone());
        }
        let row = busy.entry(core.clone()).or_insert_with(|| vec![0.0; n]);
        let a = ev.start;
        let b = if ev.stop == 0 { a } else { ev.stop };
        if b <= t0 || a >= t1 {
            continue;
        }
        let a = a.max(t0);
        let b = b.min(t1);
        let i0 = ((((a - t0) as f64) / width) as i64)
            .max(0)
            .min(n as i64 - 1) as usize;
        let i1 = ((((b - 1 - t0) as f64) / width) as i64)
            .max(0)
            .min(n as i64 - 1) as usize;
        for (i, cell) in row.iter_mut().enumerate().take(i1 + 1).skip(i0) {
            let blo = t0f + i as f64 * width;
            let bhi = t0f + (i + 1) as f64 * width;
            let hi_v = if bhi < b as f64 { bhi } else { b as f64 };
            let lo_v = if blo > a as f64 { blo } else { a as f64 };
            let v = hi_v - lo_v;
            *cell += if v > 0.0 { v } else { 0.0 };
        }
    }
    let mut rows = vec![];
    for i in 0..n {
        let start = (t0f + i as f64 * width) as i64;
        let stop = (t0f + (i + 1) as f64 * width) as i64;
        let mut cells = IndexMap::new();
        let mut peak = 0.0f64;
        let mut peak_core = String::new();
        for c in &core_list {
            let ns = busy.get(c).map(|v| v[i]).unwrap_or(0.0);
            let pct = 100.0 * ns / width;
            cells.insert(
                c.clone(),
                CoreTimeCell {
                    ns: ns as i64,
                    pct: py_round_nd(pct, 1),
                },
            );
            if pct > peak {
                peak = pct;
                peak_core = c.clone();
            }
        }
        rows.push(CoreTimeBin {
            index: i,
            start,
            stop,
            jump_ns: start,
            cells,
            peak_pct: py_round_nd(peak, 1),
            peak_core,
        });
    }
    CoreTimeGrid {
        cores: core_list,
        bins: rows,
        bin_ns: width as i64,
        lo: t0,
        hi: t1,
    }
}

/// `_sched_load_over_time_rows` row: per-time-bin scheduling load.
#[derive(Clone, Debug, PartialEq)]
pub struct SchedLoadRow {
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    /// Slice starts (context switches) in the bin, all cores.
    pub ctx: usize,
    pub ctx_per_s: f64,
    /// Population σ of the per-core util % in the bin.
    pub sigma_pct: f64,
    /// Load-balance score; `None` for < 2 cores or an all-idle bin.
    pub lb_score: Option<f64>,
    /// Busiest core (`""` when nothing ran).
    pub busiest_core: String,
    pub peak_pct: f64,
}

/// `_sched_load_over_time_rows(trace, cpu_slices, lo, hi)`.
pub fn sched_load_rows(cx: &StatsCtx) -> Vec<SchedLoadRow> {
    let t = cx.t;
    let grid = core_util_over_time(cx.cpu_slices(), &t.core_names, cx.lo, cx.hi, CORE_TIME_BINS);
    if grid.bins.is_empty() {
        return vec![];
    }
    let cores: Vec<String> = if grid.cores.is_empty() {
        t.core_names.clone()
    } else {
        grid.cores.clone()
    };
    let starts: Vec<Vec<i64>> = cores
        .iter()
        .map(|c| {
            let mut v: Vec<i64> = t
                .core_segs
                .get(c)
                .map(|s| s.iter().map(|x| x.start).collect())
                .unwrap_or_default();
            v.sort();
            v
        })
        .collect();
    let mut out = vec![];
    for b in &grid.bins {
        let b0 = b.start;
        let b1 = if b.stop == 0 { b0 + 1 } else { b.stop };
        let mut ctx = 0usize;
        for st in &starts {
            let i1 = st.partition_point(|&x| x < b1);
            let i0 = st.partition_point(|&x| x < b0);
            ctx += i1 - i0;
        }
        let pcts: Vec<f64> = cores
            .iter()
            .map(|c| b.cells.get(c).map(|x| x.pct).unwrap_or(0.0))
            .collect();
        let sigma = if pcts.len() >= 2 {
            core_util_stddev(&pcts)
        } else {
            0.0
        };
        let lb_score = if pcts.len() >= 2 && py_fsum(pcts.iter().copied()) > 0.0 {
            Some(0.0f64.max(100.0 * (1.0 - gini_coefficient(&pcts))))
        } else {
            None
        };
        let span_s = to_ns((b1 - b0).max(1) as f64, cx.ts()) / 1_000_000_000.0;
        out.push(SchedLoadRow {
            start: b0,
            stop: b1,
            jump_ns: b0,
            ctx,
            ctx_per_s: if span_s > 0.0 {
                ctx as f64 / span_s
            } else {
                0.0
            },
            sigma_pct: sigma,
            lb_score,
            busiest_core: b.peak_core.clone(),
            peak_pct: b.peak_pct,
        });
    }
    out
}

pub fn csv_sched_load(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Scheduling Load Over Time{}", cx.scope_suffix));
    w.row([
        "Time",
        "Ctx sw",
        "Ctx sw/s",
        "Busiest core",
        "Util sigma",
        "LB score",
    ]);
    let rows = sched_load_rows(cx);
    if rows.is_empty() {
        w.row(["No data", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        crate::csv_row!(w;
            fmt_ns(r.start, ts), r.ctx, format!("{:.0}", r.ctx_per_s), r.busiest_core.clone(),
            format!("{:.1}%", r.sigma_pct),
            r.lb_score.map(|v| format!("{v:.0}")).unwrap_or_default());
    }
}

// ---------------------------------------------------------------------------
// Idle Analysis
// ---------------------------------------------------------------------------

/// `_idle_analysis_rows` per-core row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdleRow {
    pub core: String,
    pub total_ns: i64,
    pub longest_ns: i64,
    pub longest_start_ns: i64,
    pub frags: usize,
    pub p95_ns: i64,
}

/// `_idle_analysis_rows` result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdleAnalysis {
    /// Most-idle core first.
    pub rows: Vec<IdleRow>,
    /// Longest stretch where every core was IDLE (0 = never).
    pub all_idle_span_ns: i64,
    pub all_idle_start_ns: i64,
}

/// `_idle_analysis_rows(trace, lo, hi)`.
pub fn idle_rows(cx: &StatsCtx) -> IdleAnalysis {
    let t = cx.t;
    let eff_lo = cx.lo.unwrap_or(t.time_min);
    let eff_hi = cx.hi.unwrap_or(t.time_max);
    let mut nc = NameCache::default();
    let mut idle_by_core: Vec<Vec<(i64, i64)>> = vec![];
    let mut rows = vec![];
    for core in &t.core_names {
        let mut spans: Vec<(i64, i64)> = vec![];
        for s in t.core_segs.get(core).map(|v| v.as_slice()).unwrap_or(&[]) {
            let slo = s.start.max(eff_lo);
            let shi = s.end.min(eff_hi);
            if slo >= shi {
                continue;
            }
            if nc.get(&s.task).idle {
                spans.push((slo, shi));
            }
        }
        if !spans.is_empty() {
            let mut durs: Vec<i64> = spans.iter().map(|(a, b)| b - a).collect();
            durs.sort();
            let mut longest = spans[0];
            for &p in &spans[1..] {
                if p.1 - p.0 > longest.1 - longest.0 {
                    longest = p;
                }
            }
            let p95 = durs[nearest_rank_index(durs.len(), 0.95)];
            rows.push(IdleRow {
                core: core.clone(),
                total_ns: durs.iter().sum(),
                longest_ns: longest.1 - longest.0,
                longest_start_ns: longest.0,
                frags: spans.len(),
                p95_ns: p95,
            });
        }
        idle_by_core.push(spans);
    }
    rows.sort_by(|a, b| {
        b.total_ns
            .cmp(&a.total_ns)
            .then_with(|| a.core.cmp(&b.core))
    });
    let (mut all_span, mut all_start) = (0i64, eff_lo);
    let n = t.core_names.len();
    if n > 0 && idle_by_core.iter().all(|v| !v.is_empty()) {
        let mut evts: Vec<(i64, i64)> = vec![];
        for spans in &idle_by_core {
            // One idle task directly after another keeps the core idle.
            let mut joined: Vec<(i64, i64)> = vec![];
            for &(a, b) in spans {
                match joined.last_mut() {
                    Some(last) if a <= last.1 => last.1 = last.1.max(b),
                    _ => joined.push((a, b)),
                }
            }
            for (a, b) in joined {
                evts.push((a, 1));
                evts.push((b, -1));
            }
        }
        evts.sort();
        let mut active: i64 = 0;
        let mut seg_start: Option<i64> = None;
        for (tm, d) in evts {
            if let Some(ss) = seg_start {
                if active == n as i64 && tm > ss && tm - ss > all_span {
                    all_span = tm - ss;
                    all_start = ss;
                }
            }
            active += d;
            seg_start = if active == n as i64 { Some(tm) } else { None };
        }
    }
    IdleAnalysis {
        rows,
        all_idle_span_ns: all_span,
        all_idle_start_ns: all_start,
    }
}

pub fn csv_idle(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Idle Analysis{}", cx.scope_suffix));
    let ia = idle_rows(cx);
    if ia.all_idle_span_ns > 0 {
        w.row([
            "Longest all-cores-idle window".to_string(),
            fmt_ns(ia.all_idle_span_ns, ts),
            "at".to_string(),
            fmt_ns(ia.all_idle_start_ns, ts),
        ]);
    }
    w.row(["Core", "Idle total", "Longest", "Frags", "p95"]);
    if ia.rows.is_empty() {
        w.row(["No data", "", "", "", ""]);
        return;
    }
    for r in &ia.rows {
        crate::csv_row!(w; r.core.clone(), fmt_ns(r.total_ns, ts), fmt_ns(r.longest_ns, ts), r.frags, fmt_ns(r.p95_ns, ts));
    }
}

// ---------------------------------------------------------------------------
// Top Tasks by CPU (excl. IDLE/TICK)
// ---------------------------------------------------------------------------

/// `_StatsPanel._task_cpu_rows` row.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskCpuRow {
    /// Merge key (click → highlight task).
    pub mk: String,
    pub name: String,
    pub cpu_ns: i64,
    pub pct: f64,
}

/// `_StatsPanel._task_cpu_rows(trace, limit=10, lo, hi)`.
pub fn task_cpu_rows(cx: &StatsCtx) -> Vec<TaskCpuRow> {
    task_cpu_rows_limit(cx, 10)
}

/// `_StatsPanel._task_cpu_rows` with an explicit `limit`.
pub fn task_cpu_rows_limit(cx: &StatsCtx, limit: usize) -> Vec<TaskCpuRow> {
    let t = cx.t;
    let total_ns = cx.total_ns();
    if total_ns <= 0 {
        return vec![];
    }
    let mut times: Vec<(&str, i64)> = vec![];
    if !cx.scoped() && !t.task_cpu_ns.is_empty() {
        times.extend(t.task_cpu_ns.iter().map(|(k, v)| (k.as_str(), *v)));
    } else {
        for (mk, segs) in &t.seg_map_by_merge_key {
            let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
            let tn = parse_task_name(raw).2;
            if is_idle_task_name(&tn) || tn == "TICK" {
                continue;
            }
            let v: i64 = match (cx.lo, cx.hi) {
                (Some(lo), Some(hi)) => task_segs_in_range(t, mk, cx.lo, cx.hi)
                    .iter()
                    .map(|s| seg_overlap_ns(s, lo, hi))
                    .sum(),
                _ => segs.iter().map(|s| s.end - s.start).sum(),
            };
            times.push((mk.as_str(), v));
        }
    }
    times.sort_by_key(|p| std::cmp::Reverse(p.1)); // stable, like sorted(..., reverse=True)
    times
        .into_iter()
        .take(limit)
        .filter(|(_, v)| *v > 0)
        .map(|(mk, v)| TaskCpuRow {
            mk: mk.to_string(),
            name: task_display_name(t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk)),
            cpu_ns: v,
            pct: 100.0 * v as f64 / total_ns as f64,
        })
        .collect()
}

pub fn csv_tasks(cx: &StatsCtx, w: &mut Csv) {
    let rows = task_cpu_rows(cx);
    w.blank();
    w.title(format!(
        "Top Tasks by CPU (excl. IDLE/TICK){}",
        cx.scope_suffix
    ));
    w.row(["Task", "CPU %"]);
    if rows.is_empty() {
        w.row(["No data", ""]);
        return;
    }
    for r in &rows {
        w.row([Cell::S(r.name.clone()), Cell::S(format!("{:.1}%", r.pct))]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One slice per (core, task, start, end).
    fn trace(runs: &[(&str, &str, i64, i64)]) -> BtfTrace {
        let mut text = String::from("#timeScale us\n");
        for (core, task, start, end) in runs {
            text += &format!("{start},{core},0,T,{task},0,resume,\n{end},{core},0,T,{task},0,preempt,\n");
        }
        crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap()
    }

    /// The same gaps as every_task_of_a_gap_preempts in timing.rs.
    #[test]
    fn switch_reason_sees_every_slice_of_a_gap() {
        let c = "Core_0";
        for (runs, preempted, period_wait) in [
            (vec![(c, "V[1]", 0, 100), (c, "A[2]", 100, 200), (c, "IDLE0[4]", 200, 1300), (c, "V[1]", 1300, 1400)], 1, 0),
            (vec![(c, "A[2]", 0, 100), (c, "V[1]", 100, 200), (c, "IDLE0[4]", 200, 900), (c, "V[1]", 900, 1000)], 0, 1),
        ] {
            let t = trace(&runs);
            let rows = switch_reason_rows(&StatsCtx::new(&t, None, 0));
            let v = rows.iter().find(|r| r.name == "V[1]").unwrap();
            assert_eq!((v.preempted, v.period_wait, v.total), (preempted, period_wait, 1));
        }
    }

    /// The case of test_idle_all_cores_window in BTFViewer/tests/test_stats_new_metrics.py.
    #[test]
    fn all_cores_idle_window_spans_two_idle_tasks() {
        let t = trace(&[
            ("Core_0", "W[1]", 0, 30),
            ("Core_1", "W[2]", 0, 20),
            ("Core_1", "IDLE1[4]", 20, 80),
            ("Core_0", "IDLE0[3]", 30, 50),
            ("Core_0", "IDLE2[5]", 50, 70),
            ("Core_0", "W[1]", 70, 100),
            ("Core_1", "W[2]", 80, 100),
        ]);
        let ia = idle_rows(&StatsCtx::new(&t, None, 0));
        assert_eq!((ia.all_idle_span_ns, ia.all_idle_start_ns), (40, 30));
        let frags: Vec<(&str, usize)> = ia.rows.iter().map(|r| (r.core.as_str(), r.frags)).collect();
        assert_eq!(frags, [("Core_1", 1), ("Core_0", 2)]);
    }

    #[test]
    fn critical_tick_is_an_error_unless_tickless() {
        let mut tick = tick_health_report(&trace(&[("Core_0", "A[1]", 0, 10)]), None, None);
        assert_eq!(tick_health_severity(&tick), "ok");
        tick.tick_count = 9;
        for (health, is_tickless, want) in
            [("good", false, "ok"), ("warning", false, "warning"), ("critical", false, "error"), ("critical", true, "warning")]
        {
            (tick.health, tick.is_tickless) = (health, is_tickless);
            assert_eq!(tick_health_severity(&tick), want, "{health} {is_tickless}");
        }
    }
}
