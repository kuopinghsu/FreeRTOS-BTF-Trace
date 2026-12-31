//! Statistics sections: migrations core_pairs affinity task_core core_time
//! lifecycle deadline.
//!
//! Ports of `parser.py` `_migration_rows` (+ ping-pong / dwell / rate / tick
//! helpers), `_core_pair_rows`, `_task_core_affinity_rows`,
//! `_task_lifecycle_rows`, `_deadline_violations`, of `ux_explore.py`
//! `task_core_matrix` / `core_util_over_time`, and of the matching blocks of
//! `_StatsPanel.write_statistics_csv_report` (stats.py). The panel-only
//! extras shown by `_populate_<id>` (migration summary strip, baseline /
//! affinity / suspend notes, core-pair drill-down, deadline click note) are
//! ported too so the egui panel can be built from the same functions.

use crate::names::NumOrd;
use super::common::*;
use super::csv::Csv;
use super::ux::UxEvent;
use super::StatsCtx;
use crate::csv_row;
use crate::model::{BtfTrace, MigrationEvent, TaskSegment};
use crate::names::{
    core_sort_key, is_idle_task_name, parse_task_name, safe_int, task_display_name, task_merge_key,
};
use crate::timefmt::{from_ns, to_ns};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

/// `_MIGRATION_PING_PONG_WINDOW` (trace units).
pub const MIGRATION_PING_PONG_WINDOW: i64 = 1000;
/// `_MIGRATION_STI_WINDOW` (trace units).
pub const MIGRATION_STI_WINDOW: i64 = 500;
/// `ux_explore.CORE_TIME_BINS`.
pub const CORE_TIME_BINS: usize = 16;
/// Default row limit of `task_core_matrix`.
pub const TASK_CORE_LIMIT: usize = 40;

static AFFINITY_NOTE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^affinity_set\s+(.+?)\s+(0x[0-9a-fA-F]+|\d+)\s*$").unwrap());
static LIFECYCLE_NOTE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(create|delete|suspend|resume)\b").unwrap());

// ---------------------------------------------------------------------------
// Small private helpers
// ---------------------------------------------------------------------------

fn scope(lo: Option<i64>, hi: Option<i64>) -> Option<(i64, i64)> {
    match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    }
}

/// `bisect_left(v, x, lo)`.
fn bisect_left_from(v: &[i64], x: i64, lo: usize) -> usize {
    lo + v[lo..].partition_point(|e| *e < x)
}

/// `bisect_right(v, x, lo)`.
fn bisect_right_from(v: &[i64], x: i64, lo: usize) -> usize {
    lo + v[lo..].partition_point(|e| *e <= x)
}

/// Python `round(x, 1)` (correctly rounded, ties-to-even on the exact value).
fn py_round1(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.1}").parse().unwrap_or(x)
}

/// Exact `int(round(sum(v) / len(v)))` (`_avg_int`).
fn avg_int_exact(v: &[i64]) -> i64 {
    if v.is_empty() {
        0
    } else {
        py_round(int_mean(v))
    }
}

/// `sorted(cores, key=_core_sort_key_tuple)`.
fn sorted_cores<'a>(cores: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut v: Vec<&str> = cores.into_iter().collect();
    v.sort_by_cached_key(|c| core_sort_key(c));
    v
}

/// `_task_cores_used`.
fn task_cores_used<'a>(t: &'a BtfTrace, mk: &str) -> HashSet<&'a str> {
    t.seg_map_by_merge_key
        .get(mk)
        .map(|segs| segs.iter().map(|s| &*s.core).collect())
        .unwrap_or_default()
}

/// `_is_migrated_task`.
pub fn is_migrated_task(t: &BtfTrace, mk: &str) -> bool {
    if !t.migrated_mks.is_empty() {
        return t.migrated_mks.contains(mk);
    }
    if !t.migrations_by_mk.is_empty() {
        return t.migrations_by_mk.contains_key(mk);
    }
    task_cores_used(t, mk).len() >= 2
}

/// `_migrations_in_range` (inclusive `[lo, hi]` on `m.ns`).
pub fn migrations_in_range(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<&MigrationEvent> {
    let migs = &t.migrations;
    if migs.is_empty() || (lo.is_none() && hi.is_none()) {
        return migs.iter().collect();
    }
    let times = &t.migration_times;
    if times.is_empty() || times.len() != migs.len() {
        return migs
            .iter()
            .filter(|m| lo.is_none_or(|l| m.ns >= l) && hi.is_none_or(|h| m.ns <= h))
            .collect();
    }
    let i0 = lo.map(|l| bisect_left(times, &l)).unwrap_or(0);
    let i1 = hi.map(|h| bisect_right(times, &h)).unwrap_or(migs.len());
    migs[i0..i1.max(i0)].iter().collect()
}

/// `_count_ping_pong`: A→B→A bounces, a migration undone by the next one
/// within the window (the Corridor Inspector counts the same way).
fn count_ping_pong(migs: &[&MigrationEvent]) -> usize {
    migs.windows(2)
        .filter(|w| {
            let (a, b) = (w[0], w[1]);
            b.ns - a.ns <= MIGRATION_PING_PONG_WINDOW && a.to_core == b.from_core && a.from_core == b.to_core
        })
        .count()
}

/// `_migration_sti_near_count`.
fn migration_sti_near_count(sti_times: &[i64], migs: &[&MigrationEvent]) -> usize {
    if migs.is_empty() || sti_times.is_empty() {
        return 0;
    }
    migs.iter()
        .filter(|m| {
            let i0 = bisect_left(sti_times, &(m.ns - MIGRATION_STI_WINDOW));
            let i1 = bisect_right(sti_times, &(m.ns + MIGRATION_STI_WINDOW));
            i1 > i0
        })
        .count()
}

/// `_cores_in_scope`: cores with on-CPU slices (or, failing that, migrations) in scope.
fn cores_in_scope<'a>(
    segs: &'a [TaskSegment],
    migs: &[&'a MigrationEvent],
    lo: Option<i64>,
    hi: Option<i64>,
) -> HashSet<&'a str> {
    let sc = scope(lo, hi);
    let mut cores: HashSet<&str> = HashSet::new();
    for s in segs {
        if let Some((lo, hi)) = sc {
            if !seg_overlaps_range(s, lo, hi) {
                continue;
            }
        }
        cores.insert(&s.core);
    }
    if cores.is_empty() {
        for m in migs {
            cores.insert(&m.from_core);
            cores.insert(&m.to_core);
        }
    }
    cores
}

/// Slice overlap with the scope (`(ov_lo, ov_hi)`), `None` when out of scope.
fn clip(s: &TaskSegment, sc: Option<(i64, i64)>) -> Option<(i64, i64)> {
    match sc {
        Some((lo, hi)) => {
            if !seg_overlaps_range(s, lo, hi) {
                None
            } else {
                Some((s.start.max(lo), s.end.min(hi)))
            }
        }
        None => Some((s.start, s.end)),
    }
}

/// `_clip_segments_for_scope`.
fn clip_segments_for_scope(
    segs: &[TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<(i64, i64)> {
    let sc = scope(lo, hi);
    let mut out: Vec<(i64, i64)> = segs
        .iter()
        .filter_map(|s| clip(s, sc))
        .filter(|(a, b)| a <= b)
        .collect();
    out.sort_by_key(|x| x.0);
    out
}

/// `_tick_count_for_task`: TICK events in scope while the task was on-CPU.
fn tick_count_for_task(
    segs: &[TaskSegment],
    tick_times: &[i64],
    lo: Option<i64>,
    hi: Option<i64>,
) -> usize {
    let clipped = clip_segments_for_scope(segs, lo, hi);
    if clipped.is_empty() || tick_times.is_empty() {
        return 0;
    }
    let (mut count, mut idx) = (0usize, 0usize);
    for (i, &(a, b)) in clipped.iter().enumerate() {
        let first = bisect_left_from(tick_times, a, idx);
        idx = if i + 1 < clipped.len() && clipped[i + 1].0 <= b {
            // At a shared boundary or overlap, the latest-starting slice wins.
            bisect_left_from(tick_times, clipped[i + 1].0, first)
        } else {
            bisect_right_from(tick_times, b, first)
        };
        count += idx - first;
    }
    count
}

/// `_core_dwell_samples`: per on-core run duration (clipped to scope).
fn core_dwell_samples(segs: &[TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    let sc = scope(lo, hi);
    segs.iter()
        .filter_map(|s| clip(s, sc))
        .map(|(a, b)| (b - a).max(0))
        .filter(|d| *d > 0)
        .collect()
}

/// `_blocking_time_samples`: off-CPU gaps between consecutive slices.
fn blocking_time_samples(segs: &[TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    if segs.len() < 2 {
        return vec![];
    }
    let sc = scope(lo, hi);
    let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
    ordered.sort_by_key(|s| s.start);
    let mut out = vec![];
    for w in ordered.windows(2) {
        let (p, n) = (w[0], w[1]);
        if let Some((lo, hi)) = sc {
            if !(seg_fully_in_range(p, lo, hi) && seg_fully_in_range(n, lo, hi)) {
                continue;
            }
        }
        let gap = n.start - p.end;
        if gap > 0 {
            out.push(gap);
        }
    }
    out
}

/// `_format_migration_rate` → (label, migrations per second of active time).
fn format_migration_rate(
    n_mig: usize,
    task_active: i64,
    tick_count: usize,
    ts: &str,
) -> (String, f64) {
    if n_mig == 0 {
        return ("-".into(), -1.0);
    }
    let mut per_s = -1.0;
    let mut per_s_label: Option<String> = None;
    if task_active > 0 {
        let active_s = to_ns(task_active as f64, ts) / 1_000_000_000.0;
        if active_s > 0.0 {
            per_s = n_mig as f64 / active_s;
            per_s_label = Some(format!("{per_s:.2}/s"));
        }
    }
    if tick_count > 0 {
        let per_tick = n_mig as f64 / tick_count as f64;
        let tick_label = format!("{per_tick:.3}/tick");
        return match per_s_label {
            Some(l) => (format!("{l} · {tick_label}"), per_s),
            None => (tick_label, per_s),
        };
    }
    match per_s_label {
        Some(l) => (l, per_s),
        None => ("-".into(), -1.0),
    }
}

// ---------------------------------------------------------------------------
// Core Migrations
// ---------------------------------------------------------------------------

/// One Core Migrations row (the 15-tuple of `_migration_rows`).
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationRow {
    /// Merge key (row click → `_open_plot(trace, mk, "mig_dwell")`).
    pub mk: String,
    /// Display name (`_task_display_name`).
    pub name: String,
    /// Migrations in scope.
    pub n_mig: usize,
    /// Distinct cores used in scope (falls back to all cores used).
    pub n_cores: usize,
    /// `", "`-joined core list, core-sort order.
    pub cores: String,
    /// Core with the most on-CPU time in scope (`"-"` if none).
    pub primary: String,
    /// Share of the task's scoped on-CPU time on `primary`, in %.
    pub primary_pct: f64,
    /// A→B→A hops within `_MIGRATION_PING_PONG_WINDOW`.
    pub ping_pong: usize,
    /// Migrations with an STI event within `_MIGRATION_STI_WINDOW`.
    pub sti_near: usize,
    /// Avg gap after a migration (`_format_time`), `"-"` when none.
    pub avg_gap_after: String,
    /// Avg off-CPU gap across all slices, `"-"` when none.
    pub avg_gap_other: String,
    /// Raw `int(avg_after)` / `int(avg_other)` in trace units (0 = none).
    pub avg_gap_after_tu: i64,
    pub avg_gap_other_tu: i64,
    /// Rate label (`"12.34/s · 0.123/tick"`, `"-"`).
    pub migr_rate: String,
    /// Migrations per second of active time (sort key, -1 = n/a).
    pub rate_per_s: f64,
    /// Avg dwell label, `"-"` when 0.
    pub avg_dwell: String,
    /// Avg dwell in trace units.
    pub avg_dwell_tu: i64,
}

/// `_migration_rows(trace, lo, hi)`, sorted by (-migrations, name.lower()).
pub fn migration_rows(cx: &StatsCtx) -> Vec<MigrationRow> {
    migration_rows_in(cx.t, cx.lo, cx.hi)
}

/// `_migration_rows` for an explicit scope.
pub fn migration_rows_in(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<MigrationRow> {
    let ts = t.time_scale.as_str();
    let sc = scope(lo, hi);
    let mut rows: Vec<MigrationRow> = Vec::new();
    for mk in &t.tasks {
        if !is_migrated_task(t, mk) {
            continue;
        }
        let segs = task_segs_in_range(t, mk, lo, hi);
        let all_migs = t
            .migrations_by_mk
            .get(mk)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let migs: Vec<&MigrationEvent> = match sc {
            Some((lo, hi)) => all_migs
                .iter()
                .filter(|m| lo <= m.ns && m.ns <= hi)
                .collect(),
            None => all_migs.iter().collect(),
        };
        if let Some((lo, hi)) = sc {
            if migs.is_empty() && !segs.iter().any(|s| seg_overlaps_range(s, lo, hi)) {
                continue;
            }
        }
        let cores = task_cores_used(t, mk);
        let cis = cores_in_scope(segs, &migs, lo, hi);
        let n_cores = if !cis.is_empty() {
            cis.len()
        } else {
            cores.len()
        };
        // defaultdict(int) in slice order (keys inserted even for 0 ns).
        let mut core_time: Vec<(&str, i64)> = Vec::new();
        for s in segs {
            let Some((a, b)) = clip(s, sc) else { continue };
            let d = (b - a).max(0);
            match core_time.iter_mut().find(|(c, _)| *c == &*s.core) {
                Some(e) => e.1 += d,
                None => core_time.push((&s.core, d)),
            }
        }
        let total: i64 = core_time.iter().map(|x| x.1).sum();
        if total <= 0 && migs.is_empty() {
            continue;
        }
        let (primary, primary_pct) = if total > 0 {
            let mut best = 0;
            for i in 1..core_time.len() {
                if core_time[i].1 > core_time[best].1 {
                    best = i;
                }
            }
            (
                core_time[best].0.to_string(),
                100.0 * core_time[best].1 as f64 / total as f64,
            )
        } else {
            let p = sorted_cores(cores.iter().copied())
                .first()
                .map(|s| s.to_string())
                .unwrap_or_else(|| "-".into());
            (p, 0.0)
        };
        let tick_count = tick_count_for_task(segs, &t.tick_sti_times, lo, hi);
        let ping = count_ping_pong(&migs);
        let sti_near = migration_sti_near_count(&t.sti_event_times, &migs);
        let gaps_after: Vec<i64> = migs.iter().map(|m| m.gap_ns).filter(|g| *g > 0).collect();
        let all_gaps = blocking_time_samples(segs, lo, hi);
        let avg_after = if gaps_after.is_empty() {
            0.0
        } else {
            int_mean(&gaps_after)
        };
        let avg_other = if all_gaps.is_empty() {
            0.0
        } else {
            int_mean(&all_gaps)
        };
        let dwell = core_dwell_samples(segs, lo, hi);
        let avg_dwell_tu = avg_int_exact(&dwell);
        let (migr_rate, rate_per_s) = format_migration_rate(migs.len(), total, tick_count, ts);
        let avg_dwell = if avg_dwell_tu != 0 {
            ft(avg_dwell_tu as f64, ts)
        } else {
            "-".into()
        };
        let name = task_display_name(repr(t, mk));
        let shown = if !cis.is_empty() { &cis } else { &cores };
        let cores_str = sorted_cores(shown.iter().copied()).join(", ");
        let after_tu = avg_after as i64;
        let other_tu = avg_other as i64;
        rows.push(MigrationRow {
            mk: mk.clone(),
            name,
            n_mig: migs.len(),
            n_cores,
            cores: cores_str,
            primary,
            primary_pct,
            ping_pong: ping,
            sti_near,
            avg_gap_after: if avg_after != 0.0 {
                ft(after_tu as f64, ts)
            } else {
                "-".into()
            },
            avg_gap_other: if avg_other != 0.0 {
                ft(other_tu as f64, ts)
            } else {
                "-".into()
            },
            avg_gap_after_tu: if avg_after != 0.0 { after_tu } else { 0 },
            avg_gap_other_tu: if avg_other != 0.0 { other_tu } else { 0 },
            migr_rate,
            rate_per_s,
            avg_dwell,
            avg_dwell_tu,
        });
    }
    // rows.sort(key=lambda r: (-r[2], r[1].lower())) — stable.
    rows.sort_by_cached_key(|r| (std::cmp::Reverse(r.n_mig), r.name.to_lowercase()));
    rows
}

/// Migration summary strip shown above the Core Migrations table
/// (`_migration_summary`).
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationSummary {
    pub total: usize,
    pub rate: f64,
    /// `"12.34/s"` or `"—"`.
    pub rate_label: String,
    /// Most migrated task: (mk, name, count).
    pub top_task: Option<(String, String, usize)>,
    /// Hottest pair: (from, to, count, bounces).
    pub top_pair: Option<(String, String, usize, usize)>,
    pub median_dwell_ns: i64,
    /// `_format_time(median)` or `"—"`.
    pub median_dwell: String,
    pub thrash_hint: String,
    pub has_data: bool,
}

/// `_migration_summary(trace, lo, hi)`.
pub fn migration_summary(cx: &StatsCtx) -> MigrationSummary {
    let rows = migration_rows(cx);
    let pairs = core_pair_rows(cx);
    migration_summary_from(cx, &rows, &pairs)
}

/// `_migration_summary` from already computed Core Migrations / Core-Pair rows.
pub fn migration_summary_from(
    cx: &StatsCtx,
    rows: &[MigrationRow],
    pairs: &[CorePairRow],
) -> MigrationSummary {
    let t = cx.t;
    let ts = cx.ts();
    let total = migrations_in_range(t, cx.lo, cx.hi).len();
    let span = match scope(cx.lo, cx.hi) {
        Some((lo, hi)) => (hi - lo).max(0),
        None => (t.time_max - t.time_min).max(0),
    };
    let span_s = if span > 0 {
        to_ns(span as f64, ts) / 1_000_000_000.0
    } else {
        0.0
    };
    let rate = if span_s > 0.0 {
        total as f64 / span_s
    } else {
        0.0
    };
    let rate_label = if span_s > 0.0 && total > 0 {
        format!("{rate:.2}/s")
    } else {
        "—".into()
    };
    let top_task = rows
        .first()
        .map(|r| (r.mk.clone(), r.name.clone(), r.n_mig));
    let top_pair = pairs
        .first()
        .map(|p| (p.from_core.clone(), p.to_core.clone(), p.count, p.bounces));
    let mut dwell: Vec<i64> = Vec::new();
    for r in rows {
        let segs = task_segs_in_range(t, &r.mk, cx.lo, cx.hi);
        dwell.extend(core_dwell_samples(segs, cx.lo, cx.hi));
    }
    let mut median_dwell_ns = 0;
    if !dwell.is_empty() {
        dwell.sort();
        median_dwell_ns = dwell[dwell.len() / 2];
    }
    let median_dwell = if median_dwell_ns != 0 {
        ft(median_dwell_ns as f64, ts)
    } else {
        "—".into()
    };
    let ping_total: usize = rows.iter().map(|r| r.ping_pong).sum();
    let mut thrash_hint = String::new();
    if ping_total > 0 {
        thrash_hint = format!("{ping_total} ping-pong migration(s) in scope");
    } else if let Some((f, to, cnt, bnc)) = &top_pair {
        if *cnt > 0 {
            let bounce_pct = 100.0 * *bnc as f64 / *cnt as f64;
            if bounce_pct >= 30.0 {
                thrash_hint = format!("Hot pair {f}→{to} bounce {bounce_pct:.0}%");
            }
        }
    }
    MigrationSummary {
        total,
        rate,
        rate_label,
        top_task,
        top_pair,
        median_dwell_ns,
        median_dwell,
        thrash_hint,
        has_data: total > 0 || !rows.is_empty(),
    }
}

/// `_same_core_gap_samples`: off-CPU gaps where a task resumed on the core it left.
fn same_core_gap_samples(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    let sc = scope(lo, hi);
    let mut out = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 || is_background_task(t, mk) {
            continue;
        }
        let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
        ordered.sort_by_key(|s| s.start);
        for w in ordered.windows(2) {
            let (p, n) = (w[0], w[1]);
            if p.core != n.core {
                continue;
            }
            if let Some((lo, hi)) = sc {
                if !(seg_fully_in_range(p, lo, hi) && seg_fully_in_range(n, lo, hi)) {
                    continue;
                }
            }
            let gap = n.start - p.end;
            if gap >= 0 {
                out.push(gap);
            }
        }
    }
    out
}

/// Note under the Core Migrations table (`_migration_gap_baseline_note`), `""` if none.
pub fn migration_gap_baseline_note(cx: &StatsCtx) -> String {
    let mut vals = same_core_gap_samples(cx.t, cx.lo, cx.hi);
    if vals.is_empty() {
        return String::new();
    }
    vals.sort();
    let ts = cx.ts();
    format!(
        "Same-core baseline (task resumed on the core it left): avg {}, p95 {} over {} gap(s). \
         Compare with the Gap columns to see what a migration adds.",
        ft(avg_int_exact(&vals) as f64, ts),
        ft(nearest_rank(&vals, 0.95) as f64, ts),
        commas(vals.len() as i64)
    )
}

pub fn csv_migrations(cx: &StatsCtx, w: &mut Csv) {
    let rows = migration_rows(cx);
    w.blank();
    w.title(format!("Core Migrations{}", cx.scope_suffix));
    w.row([
        "Task",
        "Migrations",
        "Migr rate",
        "Avg dwell",
        "Core count",
        "Primary core",
        "Primary %",
        "Ping-pong",
        "STI near",
        "Avg gap after",
        "Avg gap other",
    ]);
    if rows.is_empty() {
        w.row(["No data", "", "", "", "", "", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        csv_row!(w;
            &r.name, r.n_mig, &r.migr_rate, &r.avg_dwell, r.n_cores, &r.primary,
            format!("{:.1}", r.primary_pct), r.ping_pong, r.sti_near, &r.avg_gap_after, &r.avg_gap_other);
    }
}

// ---------------------------------------------------------------------------
// Core-Pair Migration Summary
// ---------------------------------------------------------------------------

/// One directed core pair (`_core_pair_rows` tuple).
#[derive(Clone, Debug, PartialEq)]
pub struct CorePairRow {
    pub from_core: String,
    pub to_core: String,
    pub count: usize,
    /// Migrations in `trace.lock_bounce_migration_ns`.
    pub bounces: usize,
    /// `gap_sum // count` (trace units).
    pub avg_gap: i64,
}

impl CorePairRow {
    /// `100.0 * bounces / count` (0 when count is 0).
    pub fn bounce_pct(&self) -> f64 {
        if self.count > 0 {
            100.0 * self.bounces as f64 / self.count as f64
        } else {
            0.0
        }
    }
}

/// `_core_pair_rows(trace, lo, hi)`, sorted by count descending (stable).
pub fn core_pair_rows(cx: &StatsCtx) -> Vec<CorePairRow> {
    let t = cx.t;
    let mut pairs: IndexMap<(&str, &str), (usize, usize, i64)> = IndexMap::new();
    for m in migrations_in_range(t, cx.lo, cx.hi) {
        let d = pairs
            .entry((m.from_core.as_str(), m.to_core.as_str()))
            .or_insert((0, 0, 0));
        d.0 += 1;
        if t.is_lock_bounce(&m.merge_key, m.ns) {
            d.1 += 1;
        }
        d.2 += m.gap_ns;
    }
    let mut rows: Vec<CorePairRow> = pairs
        .into_iter()
        .map(|((fc, tc), (cnt, bnc, gap_sum))| CorePairRow {
            from_core: fc.to_string(),
            to_core: tc.to_string(),
            count: cnt,
            bounces: bnc,
            avg_gap: gap_sum.div_euclid(cnt.max(1) as i64),
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.count));
    rows
}

/// `_pair_migrations`: directed From→To migrations in scope, time-sorted
/// (Core-Pair "Show Events" / "Filter Timeline").
pub fn pair_migrations<'a>(
    cx: &StatsCtx<'a>,
    from_core: &str,
    to_core: &str,
) -> Vec<&'a MigrationEvent> {
    let mut out: Vec<&MigrationEvent> = migrations_in_range(cx.t, cx.lo, cx.hi)
        .into_iter()
        .filter(|m| m.from_core == from_core && m.to_core == to_core)
        .collect();
    out.sort_by_key(|m| m.ns);
    out
}

pub fn csv_core_pairs(cx: &StatsCtx, w: &mut Csv) {
    let rows = core_pair_rows(cx);
    w.blank();
    w.title(format!("Core-Pair Migration Summary{}", cx.scope_suffix));
    w.row(["From", "To", "Count", "Bounces", "Bounce %", "Avg Gap"]);
    if rows.is_empty() {
        w.row(["No migrations in scope", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        csv_row!(w;
            &r.from_core, &r.to_core, r.count, r.bounces,
            format!("{:.1}%", r.bounce_pct()), us(&ft(r.avg_gap as f64, cx.ts())));
    }
}

// ---------------------------------------------------------------------------
// Core Affinity
// ---------------------------------------------------------------------------

/// `_parse_int_token(mask)` widened to u128 (Python ints are unbounded; a
/// 24-character token fits in 96 bits). Invalid → 0.
fn parse_mask(tok: &str) -> u128 {
    let raw = tok.trim();
    if raw.is_empty() || raw.chars().count() > crate::names::MAX_SAFE_INT_DIGITS {
        return 0;
    }
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        return u128::from_str_radix(hex, 16).unwrap_or(0);
    }
    raw.parse::<u128>().unwrap_or(0)
}

/// Time-ordered `(timestamp, mask)` history per merge key from
/// `affinity_set <task> <mask>` STI notes (first-seen merge-key order).
fn affinity_histories(t: &BtfTrace) -> IndexMap<String, Vec<(i64, u128)>> {
    let mut h: IndexMap<String, Vec<(i64, u128)>> = IndexMap::new();
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let note = ev.note.trim();
        let Some(m) = AFFINITY_NOTE_RE.captures(note) else {
            continue;
        };
        let label = m.get(1).unwrap().as_str().trim();
        let mask = parse_mask(m.get(2).unwrap().as_str());
        h.entry(task_merge_key(label))
            .or_default()
            .push((ev.time, mask));
    }
    for hist in h.values_mut() {
        hist.sort_by_key(|x| x.0);
    }
    h
}

/// `_affinity_mask_at_time`: mask in effect at `t` (`None` before the first set).
fn affinity_mask_at_time(history: &[(i64, u128)], t: i64) -> Option<u128> {
    let mut active = None;
    for &(ts, mask) in history {
        if ts > t {
            break;
        }
        active = Some(mask);
    }
    active
}

/// `_cores_allowed_by_mask` (Core_N → bit N).
fn cores_allowed_by_mask(mask: u128, core_names: &[String]) -> HashSet<&str> {
    core_names
        .iter()
        .filter(|c| {
            let idx = safe_int(c.rsplit('_').next().unwrap_or(""), -1);
            (0..4096).contains(&idx) && idx < 128 && (mask >> idx) & 1 == 1
        })
        .map(|c| c.as_str())
        .collect()
}

/// `_format_affinity_mask_history`: `0x1` or `0x1 → 0x8`.
fn format_affinity_mask_history(history: &[(i64, u128)]) -> String {
    let mut parts: Vec<String> = vec![];
    for &(_, mask) in history {
        let hx = format!("0x{mask:X}");
        if parts.last() != Some(&hx) {
            parts.push(hx);
        }
    }
    parts.join(" \u{2192} ")
}

/// One Core Affinity row (`_task_core_affinity_rows(..., include_merge_key=True)`).
#[derive(Clone, Debug, PartialEq)]
pub struct AffinityRow {
    /// Merge key (row click → highlight task).
    pub mk: String,
    pub label: String,
    /// Mask history, e.g. `0x1 → 0x8`.
    pub mask_hex: String,
    /// `", "`-joined observed cores (plain string sort).
    pub observed: String,
    /// `", "`-joined violating cores, `"—"` when none.
    pub violations: String,
    pub observed_cores: Vec<String>,
    pub violation_cores: Vec<String>,
}

/// `_task_core_affinity_rows(trace, lo, hi)`, merge-key order.
pub fn affinity_rows(cx: &StatsCtx) -> Vec<AffinityRow> {
    let t = cx.t;
    let mut histories: Vec<(String, Vec<(i64, u128)>)> =
        affinity_histories(t).into_iter().collect();
    if histories.is_empty() {
        return vec![];
    }
    histories.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rows = vec![];
    for (mk, history) in &histories {
        let label = task_display_name(repr(t, mk));
        let mut obs: HashSet<&str> = HashSet::new();
        let mut viol: HashSet<&str> = HashSet::new();
        for seg in t
            .seg_map_by_merge_key
            .get(mk)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            if cx.lo.is_some_and(|lo| seg.end < lo) {
                continue;
            }
            if cx.hi.is_some_and(|hi| seg.start > hi) {
                continue;
            }
            obs.insert(&seg.core);
            let Some(mask) = affinity_mask_at_time(history, seg.start) else {
                continue;
            };
            let allowed = cores_allowed_by_mask(mask, &t.core_names);
            if !allowed.is_empty() && !allowed.contains(&*seg.core) {
                viol.insert(&seg.core);
            }
        }
        if obs.is_empty() {
            continue;
        }
        let mut observed_cores: Vec<String> = obs.into_iter().map(String::from).collect();
        observed_cores.sort();
        let mut violation_cores: Vec<String> = viol.into_iter().map(String::from).collect();
        violation_cores.sort();
        rows.push(AffinityRow {
            mk: mk.clone(),
            label,
            mask_hex: format_affinity_mask_history(history),
            observed: observed_cores.join(", "),
            violations: if violation_cores.is_empty() {
                "\u{2014}".into()
            } else {
                violation_cores.join(", ")
            },
            observed_cores,
            violation_cores,
        });
    }
    rows
}

/// `_affinity_change_to_run_samples` → ([(change_ns, latency, mk)], no_run_count).
pub fn affinity_change_to_run_samples(cx: &StatsCtx) -> (Vec<(i64, i64, String)>, usize) {
    let t = cx.t;
    let sc = scope(cx.lo, cx.hi);
    let mut samples = vec![];
    let mut no_run = 0;
    for (mk, hist) in affinity_histories(t) {
        let mut segs: Vec<&TaskSegment> = t
            .seg_map_by_merge_key
            .get(&mk)
            .map(|v| v.iter().collect())
            .unwrap_or_default();
        segs.sort_by_key(|s| s.start);
        for (i, &(tm, mask)) in hist.iter().enumerate() {
            if let Some((lo, hi)) = sc {
                if !(lo <= tm && tm <= hi) {
                    continue;
                }
            }
            let allowed = cores_allowed_by_mask(mask, &t.core_names);
            if allowed.is_empty() {
                continue;
            }
            let t_next = hist.get(i + 1).map(|x| x.0);
            let mut lat: Option<i64> = None;
            for seg in &segs {
                if seg.end <= tm {
                    continue;
                }
                if t_next.is_some_and(|n| seg.start >= n) {
                    break;
                }
                if allowed.contains(&*seg.core) {
                    lat = Some((seg.start - tm).max(0));
                    break;
                }
            }
            let Some(lat) = lat else {
                no_run += 1;
                continue;
            };
            if let Some((_, hi)) = sc {
                if tm + lat > hi {
                    continue;
                }
            }
            samples.push((tm, lat, mk.clone()));
        }
    }
    (samples, no_run)
}

/// Note under the Core Affinity table (`_affinity_change_note`), `""` if none.
pub fn affinity_change_note(cx: &StatsCtx) -> String {
    let (samples, no_run) = affinity_change_to_run_samples(cx);
    if samples.is_empty() && no_run == 0 {
        return String::new();
    }
    let ts = cx.ts();
    let mut bits = vec![];
    if !samples.is_empty() {
        let mut vals: Vec<i64> = samples.iter().map(|s| s.1).collect();
        vals.sort();
        bits.push(format!(
            "Affinity change → first run on an allowed core: avg {}, max {} over {} change(s)",
            ft(avg_int_exact(&vals) as f64, ts),
            ft(*vals.last().unwrap() as f64, ts),
            commas(vals.len() as i64)
        ));
    }
    if no_run > 0 {
        bits.push(format!(
            "{} change(s) with no run on an allowed core before the next change or trace end",
            commas(no_run as i64)
        ));
    }
    bits.join("; ") + "."
}

pub fn csv_affinity(cx: &StatsCtx, w: &mut Csv) {
    let rows = affinity_rows(cx);
    w.blank();
    w.title(format!("Core Affinity{}", cx.scope_suffix));
    w.row(["Task", "Mask", "Observed Cores", "Violations"]);
    if rows.is_empty() {
        w.row(["No affinity_set events", "", "", ""]);
        return;
    }
    for r in &rows {
        w.row([&r.label, &r.mask_hex, &r.observed, &r.violations]);
    }
}

// ---------------------------------------------------------------------------
// Task × Core
// ---------------------------------------------------------------------------

/// One Task × Core cell (time on one core).
#[derive(Clone, Debug, PartialEq)]
pub struct TaskCoreCell {
    pub core: String,
    /// On-CPU time on this core (trace units); 0 = empty cell ("—").
    pub ns: i64,
    /// `100 * ns / span`.
    pub pct_span: f64,
    /// `100 * ns / task total`.
    pub pct_task: f64,
    /// First exec slice of the task on this core (click-to-jump), 0 if none.
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
}

/// One Task × Core row.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskCoreRow {
    pub task: String,
    pub mk: String,
    pub total_ns: i64,
    /// One cell per `TaskCoreMatrix::cores` entry, same order.
    pub cells: Vec<TaskCoreCell>,
}

/// `task_core_matrix` result.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskCoreMatrix {
    pub cores: Vec<String>,
    pub rows: Vec<TaskCoreRow>,
    pub span_ns: i64,
}

/// `ux_explore.task_core_matrix(events, cores, span_ns, limit)`.
pub fn task_core_matrix(
    events: &[UxEvent],
    cores: &[String],
    span_ns: i64,
    limit: usize,
) -> TaskCoreMatrix {
    let mut core_list: Vec<String> = cores.iter().filter(|c| !c.is_empty()).cloned().collect();
    // mk → (task, per-core ns in first-seen order, first event per core)
    struct Rec<'e> {
        task: String,
        ns: Vec<(String, i64)>,
        first: Vec<(String, &'e UxEvent)>,
    }
    let mut by_mk: IndexMap<String, Rec> = IndexMap::new();
    for ev in events {
        if ev.kind != "exec" {
            continue;
        }
        let mk = if !ev.mk.is_empty() {
            ev.mk.clone()
        } else {
            ev.task.clone()
        };
        let core = &ev.core;
        let dur = ev.duration;
        if mk.is_empty() || core.is_empty() || dur <= 0 {
            continue;
        }
        if !core_list.iter().any(|c| c == core) {
            core_list.push(core.clone());
        }
        let rec = by_mk.entry(mk.clone()).or_insert_with(|| Rec {
            task: if !ev.task.is_empty() {
                ev.task.clone()
            } else {
                mk.clone()
            },
            ns: vec![],
            first: vec![],
        });
        match rec.ns.iter_mut().find(|(c, _)| c == core) {
            Some(e) => e.1 += dur,
            None => rec.ns.push((core.clone(), dur)),
        }
        if !rec.first.iter().any(|(c, _)| c == core) {
            rec.first.push((core.clone(), ev));
        }
    }
    let span = span_ns.max(1);
    // max(1, min(80, int(limit or 40)))
    let lim = (if limit == 0 { TASK_CORE_LIMIT } else { limit }).clamp(1, 80);
    let mut rows: Vec<TaskCoreRow> = Vec::new();
    for (mk, rec) in by_mk {
        let total: i64 = rec.ns.iter().map(|x| x.1).sum();
        if total <= 0 {
            continue;
        }
        let cells = core_list
            .iter()
            .map(|c| {
                let ns = rec
                    .ns
                    .iter()
                    .find(|(k, _)| k == c)
                    .map(|x| x.1)
                    .unwrap_or(0);
                let ev = rec.first.iter().find(|(k, _)| k == c).map(|x| x.1);
                TaskCoreCell {
                    core: c.clone(),
                    ns,
                    pct_span: 100.0 * ns as f64 / span as f64,
                    pct_task: 100.0 * ns as f64 / total as f64,
                    start: ev.map(|e| e.start).unwrap_or(0),
                    stop: ev.map(|e| e.stop).unwrap_or(0),
                    jump_ns: ev
                        .map(|e| if e.jump_ns != 0 { e.jump_ns } else { e.start })
                        .unwrap_or(0),
                }
            })
            .collect();
        rows.push(TaskCoreRow {
            task: rec.task,
            mk,
            total_ns: total,
            cells,
        });
    }
    rows.sort_by(|a, b| {
        b.total_ns
            .cmp(&a.total_ns)
            .then_with(|| a.task.cmp(&b.task))
    });
    rows.truncate(lim);
    TaskCoreMatrix {
        cores: core_list,
        rows,
        span_ns: span,
    }
}

/// Task × Core for the context scope (`task_core_matrix(cpu_slices, core_names, span)`).
pub fn task_core_rows(cx: &StatsCtx) -> TaskCoreMatrix {
    task_core_matrix(
        cx.cpu_slices(),
        &cx.t.core_names,
        cx.total_ns().max(1),
        TASK_CORE_LIMIT,
    )
}

pub fn csv_task_core(cx: &StatsCtx, w: &mut Csv) {
    let m = task_core_rows(cx);
    w.blank();
    w.title(format!("Task × Core{}", cx.scope_suffix));
    w.row(std::iter::once("Task".to_string()).chain(m.cores.iter().cloned()));
    if m.rows.is_empty() {
        w.row(
            std::iter::once("No on-CPU slices".to_string())
                .chain(m.cores.iter().map(|_| String::new())),
        );
        return;
    }
    for r in &m.rows {
        w.row(
            std::iter::once(r.task.clone()).chain(r.cells.iter().map(|c| {
                if c.ns != 0 {
                    format!("{:.1}%", c.pct_span)
                } else {
                    String::new()
                }
            })),
        );
    }
}

// ---------------------------------------------------------------------------
// Core Utilization Over Time
// ---------------------------------------------------------------------------

/// One core's busy time in one bin.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreTimeCell {
    pub core: String,
    /// `int(busy)` (trace units).
    pub ns: i64,
    /// `round(100 * busy / width, 1)`.
    pub pct: f64,
}

/// One time bin (row) of Core Utilization Over Time.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreTimeBin {
    pub index: usize,
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    /// One cell per `CoreTimeGrid::cores` entry, same order.
    pub cells: Vec<CoreTimeCell>,
    /// `round(peak, 1)` and its core (`""` when every core is 0 %).
    pub peak_pct: f64,
    pub peak_core: String,
}

/// `core_util_over_time` result.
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
    let n = (if bins == 0 { CORE_TIME_BINS } else { bins }).clamp(4, 32);
    // width = max(1, (t1 - t0) / n)  (true division → float)
    let raw_w = (t1 - t0) as f64 / n as f64;
    let width = if raw_w > 1.0 { raw_w } else { 1.0 };
    let t0f = t0 as f64;
    let mut core_list: Vec<String> = cores.iter().filter(|c| !c.is_empty()).cloned().collect();
    let mut busy: IndexMap<String, Vec<f64>> = IndexMap::new();
    for ev in &execs {
        let core = &ev.core;
        if core.is_empty() {
            continue;
        }
        if !core_list.iter().any(|c| c == core) {
            core_list.push(core.clone());
        }
        let row = busy.entry(core.clone()).or_insert_with(|| vec![0.0; n]);
        let a = ev.start;
        let b = if ev.stop != 0 { ev.stop } else { a };
        if b <= t0 || a >= t1 {
            continue;
        }
        let a = a.max(t0);
        let b = b.min(t1);
        let i0 = (((a - t0) as f64 / width) as i64).max(0).min(n as i64 - 1) as usize;
        let i1 = (((b - 1 - t0) as f64 / width) as i64)
            .max(0)
            .min(n as i64 - 1) as usize;
        for (i, slot) in row.iter_mut().enumerate().take(i1 + 1).skip(i0) {
            let blo = t0f + i as f64 * width;
            let bhi = t0f + (i + 1) as f64 * width;
            let hi_v = (b as f64).min(bhi);
            let lo_v = (a as f64).max(blo);
            let d = hi_v - lo_v;
            *slot += if d > 0.0 { d } else { 0.0 };
        }
    }
    let mut rows = Vec::with_capacity(n);
    for i in 0..n {
        let start = (t0f + i as f64 * width) as i64;
        let stop = (t0f + (i + 1) as f64 * width) as i64;
        let mut cells = Vec::with_capacity(core_list.len());
        let mut peak = 0.0f64;
        let mut peak_core = String::new();
        for c in &core_list {
            let ns = busy.get(c).map(|v| v[i]).unwrap_or(0.0);
            let pct = 100.0 * ns / width;
            cells.push(CoreTimeCell {
                core: c.clone(),
                ns: ns as i64,
                pct: py_round1(pct),
            });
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
            peak_pct: py_round1(peak),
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

/// Core Utilization Over Time for the context scope.
pub fn core_time_rows(cx: &StatsCtx) -> CoreTimeGrid {
    core_util_over_time(
        cx.cpu_slices(),
        &cx.t.core_names,
        cx.lo,
        cx.hi,
        CORE_TIME_BINS,
    )
}

pub fn csv_core_time(cx: &StatsCtx, w: &mut Csv) {
    let g = core_time_rows(cx);
    w.blank();
    w.title(format!("Core Utilization Over Time{}", cx.scope_suffix));
    w.row(std::iter::once("Time".to_string()).chain(g.cores.iter().cloned()));
    if g.bins.is_empty() {
        w.row(
            std::iter::once("No on-CPU slices".to_string())
                .chain(g.cores.iter().map(|_| String::new())),
        );
        return;
    }
    for b in &g.bins {
        w.row(
            std::iter::once(us(&ft(b.start as f64, cx.ts())))
                .chain(b.cells.iter().map(|c| format!("{:.1}%", c.pct))),
        );
    }
}

// ---------------------------------------------------------------------------
// Task Lifecycle
// ---------------------------------------------------------------------------

/// One Task Lifecycle row (`_task_lifecycle_rows` tuple).
#[derive(Clone, Debug, PartialEq)]
pub struct LifecycleRow {
    /// Merge key (row click → jump to `create_ns` and highlight).
    pub mk: String,
    pub label: String,
    pub create_ns: Option<i64>,
    pub delete_ns: Option<i64>,
    pub suspend_count: usize,
    pub resume_count: usize,
    /// `delete - create` when both are known.
    pub alive_ns: Option<i64>,
    pub event_count: usize,
    /// Slices (dispatches) in scope.
    pub run_count: usize,
}

/// `_unscheduled_task_reprs`: raw names of the tasks that never ran, so that
/// `task_repr` lacks them. They were only created, or named by an STI `task`
/// note, but still show up in the lifecycle table and the raw trace.
pub fn unscheduled_task_reprs(t: &BtfTrace) -> Vec<String> {
    let mut out: IndexMap<String, String> = t
        .task_create_repr
        .iter()
        .filter(|(mk, _)| !t.task_repr.contains_key(*mk))
        .map(|(mk, raw)| (mk.clone(), raw.clone()))
        .collect();
    for ev in t.sti_events.iter().filter(|ev| &*ev.target == "task") {
        let note = ev.note.trim();
        let Some(m) = LIFECYCLE_NOTE_RE.find(note) else { continue };
        let label = note[m.end()..].trim();
        if label.is_empty() || label.starts_with('/') {
            continue;
        }
        let mk = task_merge_key(label);
        if !t.task_repr.contains_key(&mk) {
            out.entry(mk).or_insert_with(|| label.to_string());
        }
    }
    out.into_values().collect()
}

/// `_task_lifecycle_rows(trace, lo, hi)`, sorted by label (stable).
pub fn lifecycle_rows(cx: &StatsCtx) -> Vec<LifecycleRow> {
    let t = cx.t;
    let sc = scope(cx.lo, cx.hi);
    let in_scope = |tm: i64| sc.is_none_or(|(lo, hi)| lo <= tm && tm <= hi);
    let mut by_mk: IndexMap<String, LifecycleRow> = IndexMap::new();
    fn row<'m>(
        t: &BtfTrace,
        by_mk: &'m mut IndexMap<String, LifecycleRow>,
        mk: &str,
        hint: &str,
    ) -> &'m mut LifecycleRow {
        if !by_mk.contains_key(mk) {
            let raw = t
                .task_repr
                .get(mk)
                .filter(|s| !s.is_empty())
                .or_else(|| t.task_create_repr.get(mk).filter(|s| !s.is_empty()))
                .map(|s| s.as_str())
                .unwrap_or(hint);
            by_mk.insert(
                mk.to_string(),
                LifecycleRow {
                    mk: mk.to_string(),
                    label: task_display_name(raw),
                    create_ns: None,
                    delete_ns: None,
                    suspend_count: 0,
                    resume_count: 0,
                    alive_ns: None,
                    event_count: 0,
                    run_count: 0,
                },
            );
        }
        by_mk.get_mut(mk).unwrap()
    }
    for (mk, &ct) in &t.task_create_times {
        if !in_scope(ct) {
            continue;
        }
        let r = row(t, &mut by_mk, mk, mk);
        r.create_ns = Some(ct);
        r.event_count += 1;
    }
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let note = ev.note.trim();
        let Some(m) = LIFECYCLE_NOTE_RE.captures(note) else {
            continue;
        };
        if !in_scope(ev.time) {
            continue;
        }
        let action = m.get(1).unwrap().as_str().to_lowercase();
        let label = note[m.get(0).unwrap().end()..].trim();
        // Bare `resume` / `resume/isr` carries no task name.
        if label.is_empty() || label.starts_with('/') {
            continue;
        }
        let mk = task_merge_key(label);
        let r = row(t, &mut by_mk, &mk, label);
        r.event_count += 1;
        match action.as_str() {
            "create" => {
                if r.create_ns.is_none() {
                    r.create_ns = Some(ev.time);
                }
            }
            "delete" => r.delete_ns = Some(ev.time),
            "suspend" => r.suspend_count += 1,
            "resume" => r.resume_count += 1,
            _ => {}
        }
    }
    let mut rows: Vec<LifecycleRow> = by_mk.into_values().collect();
    rows.sort_by(|a, b| a.label.cmp(&b.label));
    for r in &mut rows {
        if let (Some(c), Some(d)) = (r.create_ns, r.delete_ns) {
            r.alive_ns = Some(d - c);
        }
        let segs = t
            .seg_map_by_merge_key
            .get(&r.mk)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        r.run_count = match sc {
            Some((lo, hi)) => segs
                .iter()
                .filter(|s| seg_overlaps_range(s, lo, hi))
                .count(),
            None => segs.len(),
        };
    }
    rows
}

/// `_suspended_spans` → ([(suspend_ns, resume_ns, mk)], still_suspended).
pub fn suspended_spans(cx: &StatsCtx) -> (Vec<(i64, i64, String)>, usize) {
    let sc = scope(cx.lo, cx.hi);
    let mut task_evs: Vec<&crate::model::StiEvent> =
        cx.t.sti_events
            .iter()
            .filter(|e| &*e.target == "task")
            .collect();
    task_evs.sort_by_key(|e| e.time);
    let mut open_by_mk: IndexMap<String, i64> = IndexMap::new();
    let mut spans = vec![];
    for ev in task_evs {
        let note = ev.note.trim();
        let Some(m) = LIFECYCLE_NOTE_RE.captures(note) else {
            continue;
        };
        let label = note[m.get(0).unwrap().end()..].trim();
        if label.is_empty() || label.starts_with('/') {
            continue;
        }
        let action = m.get(1).unwrap().as_str().to_lowercase();
        let mk = task_merge_key(label);
        match action.as_str() {
            "suspend" => {
                open_by_mk.entry(mk).or_insert(ev.time);
            }
            "resume" => {
                let Some(t0) = open_by_mk.shift_remove(&mk) else {
                    continue;
                };
                if let Some((lo, hi)) = sc {
                    if !(lo <= t0 && ev.time <= hi) {
                        continue;
                    }
                }
                spans.push((t0, ev.time, mk));
            }
            "delete" => {
                open_by_mk.shift_remove(&mk);
            }
            _ => {}
        }
    }
    (spans, open_by_mk.len())
}

/// Note under the Task Lifecycle table (`_suspended_duration_note`), `""` if none.
pub fn suspended_duration_note(cx: &StatsCtx) -> String {
    let (spans, still) = suspended_spans(cx);
    if spans.is_empty() && still == 0 {
        return String::new();
    }
    let ts = cx.ts();
    let mut bits = vec![];
    if !spans.is_empty() {
        let mut vals: Vec<i64> = spans.iter().map(|(a, b, _)| b - a).collect();
        vals.sort();
        bits.push(format!(
            "Suspended (suspend → resume of the same task): avg {}, max {} over {} span(s)",
            ft(avg_int_exact(&vals) as f64, ts),
            ft(*vals.last().unwrap() as f64, ts),
            commas(vals.len() as i64)
        ));
    }
    if still > 0 {
        bits.push(format!(
            "{} task(s) still suspended at trace end",
            commas(still as i64)
        ));
    }
    bits.join("; ") + "."
}

pub fn csv_lifecycle(cx: &StatsCtx, w: &mut Csv) {
    let rows = lifecycle_rows(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Task Lifecycle{}", cx.scope_suffix));
    w.row([
        "Task",
        "Created",
        "Deleted",
        "Susp/Res",
        "Alive span",
        "Events",
        "Runs",
    ]);
    if rows.is_empty() {
        w.row(["No lifecycle events", "", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        let fmt = |v: Option<i64>| v.map(|x| us(&ft(x as f64, ts))).unwrap_or_default();
        let alive = match r.alive_ns {
            Some(a) if a != 0 => us(&ft(a as f64, ts)),
            _ => String::new(),
        };
        csv_row!(w;
            &r.label, fmt(r.create_ns), fmt(r.delete_ns),
            format!("{}/{}", r.suspend_count, r.resume_count), alive, r.event_count, r.run_count);
    }
}

// ---------------------------------------------------------------------------
// Deadlines / CPU budget
// ---------------------------------------------------------------------------

/// A slice longer than its task's deadline.
#[derive(Clone, Debug, PartialEq)]
pub struct SliceViolation {
    pub label: String,
    /// `_format_time` of duration / limit / excess.
    pub duration: String,
    pub limit: String,
    pub over_by: String,
    pub mk: String,
    pub start_ns: i64,
    pub seg: TaskSegment,
    /// Duration (trace units) and limit (trace units, float as Python).
    pub dur_tu: i64,
    pub limit_tu: f64,
}

/// A task whose CPU share exceeds the budget.
#[derive(Clone, Debug, PartialEq)]
pub struct CpuViolation {
    pub label: String,
    /// `"12.3%"`.
    pub cpu_pct: String,
    /// `"10.0%"`.
    pub budget: String,
    pub mk: String,
    pub pct_raw: f64,
    pub budget_pct: f64,
}

/// `_deadline_violations` result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeadlineViolations {
    /// Sorted by duration descending (stable).
    pub slice_violations: Vec<SliceViolation>,
    /// Sorted by CPU % descending (stable).
    pub cpu_violations: Vec<CpuViolation>,
}

/// `_parse_task_deadlines_text`: one `TaskName=nanoseconds` per line. Empty
/// lines, `#` comments and lines without a positive whole number are skipped.
pub fn parse_task_deadlines_text(text: &str) -> IndexMap<String, i64> {
    use crate::ai::evidence::pyv::{py_int_str, splitlines};
    use crate::compare::pyfmt::strip;
    let mut out = IndexMap::new();
    for line in splitlines(text, false) {
        let line = strip(&line);
        if line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else { continue };
        let (key, val) = (strip(key), strip(val));
        // Python's integers have no limit; a longer one is never exceeded either way.
        let too_long = || (!val.is_empty() && val.bytes().all(|b| b.is_ascii_digit())).then_some(i64::MAX);
        if let Some(ns) = py_int_str(val).or_else(too_long).filter(|ns| *ns > 0 && !key.is_empty()) {
            out.insert(key.to_string(), ns);
        }
    }
    out
}

/// Settings → Analysis has a CPU budget or per-task deadlines.
pub fn deadline_configured(cx: &StatsCtx) -> bool {
    cx.cpu_budget_pct > 0.0 || !cx.task_deadlines_ns.is_empty()
}

/// `_deadline_violations(trace, cpu_budget_pct, task_deadlines_ns, lo, hi)`.
pub fn deadline_rows(cx: &StatsCtx) -> DeadlineViolations {
    deadline_violations(cx.t, cx.cpu_budget_pct, &cx.task_deadlines_ns, cx.lo, cx.hi)
}

/// `_deadline_limit_ns`: the deadline set for the task shown as `name`.
/// `Name[id]=…` is for one task; `Name=…` for every task of that name
/// without a line of its own.
pub fn deadline_limit_ns(deadlines: &IndexMap<String, i64>, mk: &str, name: &str) -> Option<i64> {
    let get = |key: &str| deadlines.get(key).copied().filter(|l| *l > 0);
    get(mk).or_else(|| get(name)).or_else(|| get(&parse_task_name(name).2))
}

/// `_deadline_violations` with explicit settings.
pub fn deadline_violations(
    t: &BtfTrace,
    cpu_budget_pct: f64,
    task_deadlines_ns: &IndexMap<String, i64>,
    lo: Option<i64>,
    hi: Option<i64>,
) -> DeadlineViolations {
    let mut out = DeadlineViolations::default();
    if t.seg_map_by_merge_key.is_empty() {
        return out;
    }
    let ts = t.time_scale.as_str();
    let sc = scope(lo, hi);
    let span = match sc {
        Some((lo, hi)) => hi - lo,
        None => t.time_max - t.time_min,
    }
    .max(1);
    for (mk, segs) in &t.seg_map_by_merge_key {
        let raw = repr(t, mk);
        let (_, _, tname) = parse_task_name(raw);
        if is_idle_task_name(&tname) || tname == "TICK" {
            continue;
        }
        let disp = task_display_name(raw);
        if let Some(limit_ns) = deadline_limit_ns(task_deadlines_ns, mk, &disp) {
            // Settings store true nanoseconds; segment times are trace-native.
            let limit_tu = from_ns(limit_ns as f64, ts);
            for seg in segs {
                if let Some((lo, hi)) = sc {
                    if seg.end <= lo || seg.start >= hi {
                        continue;
                    }
                }
                let dur = seg.end - seg.start;
                if (dur as f64) > limit_tu {
                    out.slice_violations.push(SliceViolation {
                        label: disp.clone(),
                        duration: ft(dur as f64, ts),
                        limit: ft(limit_tu, ts),
                        over_by: ft(dur as f64 - limit_tu, ts),
                        mk: mk.clone(),
                        start_ns: seg.start,
                        seg: seg.clone(),
                        dur_tu: dur,
                        limit_tu,
                    });
                }
            }
        }
        if cpu_budget_pct > 0.0 {
            let mut active: i64 = 0;
            for seg in segs {
                match sc {
                    Some((lo, hi)) => {
                        if seg.end <= lo || seg.start >= hi {
                            continue;
                        }
                        active += seg.end.min(hi) - seg.start.max(lo);
                    }
                    None => active += seg.end - seg.start,
                }
            }
            let pct = 100.0 * active as f64 / span as f64;
            if pct > cpu_budget_pct {
                out.cpu_violations.push(CpuViolation {
                    label: disp.clone(),
                    cpu_pct: format!("{pct:.1}%"),
                    budget: format!("{cpu_budget_pct:.1}%"),
                    mk: mk.clone(),
                    pct_raw: pct,
                    budget_pct: cpu_budget_pct,
                });
            }
        }
    }
    out.slice_violations
        .sort_by_key(|r| std::cmp::Reverse(r.dur_tu));
    // sort(key=lambda r: -pct) — stable, descending.
    out.cpu_violations.sort_by(|a, b| {
        b.pct_raw
            .num_cmp(&a.pct_raw)
    });
    out
}

/// Annotation note for a Slice-over-deadline row click (`_format_deadline_slice_note`).
pub fn deadline_slice_note(t: &BtfTrace, mk: &str, seg: &TaskSegment, limit_label: &str) -> String {
    let name = task_display_name(repr(t, mk));
    let ts = t.time_scale.as_str();
    format!(
        "{name} over deadline: {} > {limit_label} at {}",
        ft((seg.end - seg.start) as f64, ts),
        ft(seg.start as f64, ts)
    )
}

pub fn csv_deadline(cx: &StatsCtx, w: &mut Csv) {
    if !deadline_configured(cx) {
        return;
    }
    let v = deadline_rows(cx);
    w.blank();
    w.title(format!("Deadlines / CPU budget{}", cx.scope_suffix));
    w.title("Slice Violations");
    w.row(["Task", "Duration", "Limit", "Over by"]);
    if v.slice_violations.is_empty() {
        w.row(["No slice violations", "", "", ""]);
    }
    for r in &v.slice_violations {
        w.row([&r.label, &r.duration, &r.limit, &r.over_by]);
    }
    w.blank();
    w.title("CPU Budget Violations");
    w.row(["Task", "CPU %", "Budget"]);
    if v.cpu_violations.is_empty() {
        w.row(["No CPU budget violations", "", ""]);
    }
    for r in &v.cpu_violations {
        w.row([&r.label, &r.cpu_pct, &r.budget]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A and B change cores at the same tick while A holds the mutex. A taker
    /// that is not known (no task running at the take) makes no bounce at all.
    #[test]
    fn only_migrations_of_the_mutex_holder_are_bounces() {
        for (take, bounces) in [(50, 1), (105, 0)] {
            let text = format!(
                "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n0,Core_1,0,T,B[2],0,resume,\n\
                 {take},Core_0,0,STI,mutex,0,trigger,take 0x10\n\
                 100,Core_0,0,T,A[1],0,preempt,\n100,Core_1,0,T,B[2],0,preempt,\n\
                 110,Core_1,0,T,A[1],0,resume,\n110,Core_0,0,T,B[2],0,resume,\n\
                 150,Core_1,0,STI,mutex,0,trigger,give 0x10\n\
                 210,Core_1,0,T,A[1],0,preempt,\n210,Core_0,0,T,B[2],0,preempt,\n"
            );
            let t = crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap();
            let cx = StatsCtx::new(&t, None, 0);
            let pairs: IndexMap<(String, String), usize> =
                core_pair_rows(&cx).into_iter().map(|r| ((r.from_core, r.to_core), r.bounces)).collect();
            let pair = |a: &str, b: &str| pairs[&(a.to_string(), b.to_string())];
            assert_eq!((pair("Core_0", "Core_1"), pair("Core_1", "Core_0")), (bounces, 0), "take at {take}");
            assert!(!t.is_lock_bounce(&crate::names::task_merge_key("B[2]"), 110));
            let model = crate::corridor::build_inspector_model(&t, None, None, true, None, 32);
            assert_eq!(model.corridors.len(), bounces);
        }
    }

    /// The same cases as BTFViewer/tests/test_deadline_ns_scale.py.
    #[test]
    fn a_deadline_by_id_goes_before_one_by_name() {
        let limits = parse_task_deadlines_text("Runner=50\nRunner[1]=20\nHex[0x8]=7\nPlain=9");
        let limit = |raw: &str| deadline_limit_ns(&limits, &crate::names::task_merge_key(raw), &task_display_name(raw));
        let cases = [("[0/1]Runner", 20), ("Runner[2]", 50), ("Runner", 50), ("[1/0x8]Hex", 7), ("Plain(3)", 9), ("Runner2[1]", 0), ("Hex[9]", 0)];
        for (raw, want) in cases {
            assert_eq!(limit(raw).unwrap_or(0), want, "{raw}");
        }
    }

    /// What Python's `_parse_task_deadlines_text` makes of the same text.
    #[test]
    fn task_deadlines_from_text() {
        let text = "Runner1=1000000\n  Worker = 500000 \n# note=5\n\nNoValue\n=7\nZero=0\nMinus=-3\nPlus=+4\nFloat=1.5\nSci=1e6\n\
                    Groups=1_000_000\nBad=1__0\nUnit=5us\nA[1]=20\nRunner1=3\r\nTwo=1=2\rCR=8\nVT=9\u{b}X=10\n\
                    Huge=99999999999999999999\n  #Hash=4\nNbsp\u{a0}=\u{a0}6\nT,x;y=11";
        let got: Vec<(String, i64)> = parse_task_deadlines_text(text).into_iter().collect();
        let want = [
            ("Runner1", 3), ("Worker", 500_000), ("Plus", 4), ("Groups", 1_000_000), ("A[1]", 20), ("CR", 8), ("VT", 9),
            ("X", 10), ("Huge", i64::MAX), ("Nbsp", 6), ("T,x;y", 11),
        ];
        assert_eq!(got, want.map(|(k, v)| (k.to_string(), v)));
        assert!(parse_task_deadlines_text("").is_empty());
    }

    /// The same cases as BTFViewer/tests/test_core_migrations_ping.py.
    #[test]
    fn ping_counts_there_and_back() {
        type Hop = (i64, u8, u8);
        let cases: [(&str, &[Hop], usize); 8] = [
            ("there and back", &[(300, 0, 1), (600, 1, 0)], 1),
            ("back and forth", &[(300, 0, 1), (600, 1, 0), (900, 0, 1)], 2),
            ("a loop through three cores", &[(300, 0, 1), (600, 1, 2), (900, 2, 0)], 0),
            ("a bounce inside a longer way", &[(100, 0, 1), (200, 1, 2), (300, 2, 1), (400, 1, 0)], 1),
            ("just inside the window", &[(0, 0, 1), (1000, 1, 0)], 1),
            ("just outside the window", &[(0, 0, 1), (1001, 1, 0)], 0),
            ("one way only", &[(300, 0, 1)], 0),
            ("no migration", &[], 0),
        ];
        for (name, hops, want) in cases {
            let migs: Vec<MigrationEvent> = hops
                .iter()
                .map(|&(ns, a, b)| MigrationEvent {
                    ns,
                    merge_key: "T".into(),
                    from_core: format!("Core_{a}"),
                    to_core: format!("Core_{b}"),
                    gap_ns: 0,
                })
                .collect();
            assert_eq!(count_ping_pong(&migs.iter().collect::<Vec<_>>()), want, "{name}");
        }
    }

    #[test]
    fn helpers_match_python() {
        assert_eq!(py_round1(0.25), 0.2);
        assert_eq!(py_round1(0.35), 0.3);
        assert_eq!(py_round1(99.96), 100.0);
        assert_eq!(bisect_left_from(&[1, 2, 2, 3], 2, 0), 1);
        assert_eq!(bisect_left_from(&[1, 2, 2, 3], 0, 2), 2);
        assert_eq!(bisect_right_from(&[1, 2, 2, 3], 2, 1), 3);
        assert_eq!(parse_mask("0x1F"), 31);
        assert_eq!(parse_mask("12"), 12);
        assert_eq!(parse_mask("0xFFFFFFFFFFFFFFFFFFFF"), (1u128 << 80) - 1);
        assert_eq!(
            format_affinity_mask_history(&[(1, 1), (2, 1), (3, 8)]),
            "0x1 \u{2192} 0x8"
        );
        assert_eq!(
            format_migration_rate(0, 10, 1, "us"),
            ("-".to_string(), -1.0)
        );
        assert_eq!(format_migration_rate(3, 1_000_000, 0, "us").0, "3.00/s");
        assert_eq!(
            format_migration_rate(3, 1_000_000, 4, "us").0,
            "3.00/s · 0.750/tick"
        );
        assert_eq!(format_migration_rate(3, 0, 4, "us").0, "0.750/tick");
    }

    fn seg(s: i64, e: i64) -> TaskSegment {
        TaskSegment {
            task: "T".into(),
            start: s,
            end: e,
            core: "Core_0".into(),
        }
    }

    #[test]
    fn tick_count_shared_boundary() {
        // Ticks at 10 and 20; slices [0,10] and [10,20] share the boundary at 10.
        let segs = [seg(0, 10), seg(10, 20)];
        assert_eq!(tick_count_for_task(&segs, &[10, 20], None, None), 2);
        assert_eq!(tick_count_for_task(&segs, &[5], Some(6), Some(20)), 0);
    }

    #[test]
    fn core_time_grid_bins() {
        let ev = UxEvent {
            kind: "exec",
            task: "A".into(),
            mk: "A".into(),
            start: 0,
            stop: 8,
            duration: 8,
            jump_ns: 0,
            core: "Core_0".into(),
            prev_core: String::new(),
            section: "exec",
            reason: String::new(),
        };
        let g = core_util_over_time(
            &[ev],
            &["Core_0".into(), "Core_1".into()],
            Some(0),
            Some(16),
            16,
        );
        assert_eq!(g.bins.len(), 16);
        assert_eq!(g.bins[0].cells[0].pct, 100.0);
        assert_eq!(g.bins[8].cells[0].pct, 0.0);
        assert_eq!(g.bins[0].peak_core, "Core_0");
        assert_eq!(g.bins[9].peak_core, "");
    }
}
