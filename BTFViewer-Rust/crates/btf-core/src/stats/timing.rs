//! Statistics sections: exec block dispatch irq_latency inter activation ready_gap
//!
//! Ports of the timing-table row builders and their CSV blocks in
//! `_StatsPanel.write_statistics_csv_report`:
//!
//! | CSV title                       | rows fn              | Python source |
//! |---------------------------------|----------------------|---------------|
//! | Execution Time Per Slice        | [`exec_rows`]        | `_StatsPanel._exec_slice_rows[_export]` |
//! | Off-CPU Gap                     | [`block_rows`]       | `_StatsPanel._blocking_time_rows[_export]` |
//! | Dispatch / Scheduling Latency   | [`dispatch_rows`]    | `_dispatch_latency_by_mk` + `_StatsPanel._dispatch_latency_rows` |
//! | Interrupt Latency               | [`irq_latency_rows`] | `interrupt_latency_rows` (+ rejected count) |
//! | Inter-Arrival Time              | [`inter_rows`]       | `_StatsPanel._inter_arrival_rows[_export]` |
//! | Fitted Periodic Deviation       | [`activation_rows`]  | `_activation_latency_rows` |
//! | Ready-Gap (Starvation)          | [`ready_gap_rows`]   | `_ready_gap_rows` / `_classify_offcpu_gaps` |
//!
//! The panel (`_summarize_samples`, with p99) and the CSV
//! (`_summarize_samples_export`, with the 5 % trimmed mean) only differ in
//! which summary columns they show; both are derived from one raw
//! [`SampleStats`], so a single row builder serves both. Rows keep the merge
//! key and raw native-unit values; the `find_*_segment` helpers resolve the
//! click-to-jump targets (WCET/BCET/min/max/percentile slices).

use crate::names::NumOrd;
use super::common::*;
use super::csv::{Cell, Csv};
use super::StatsCtx;
use crate::model::{BtfTrace, Sym, TaskSegment};
use crate::names::{is_idle_task_name, parse_task_name, task_display_name, task_merge_key};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// Python-semantics helpers
// ---------------------------------------------------------------------------

/// Python ≥ 3.12 `sum()` over floats (Neumaier compensated summation).
fn py_fsum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in it {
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

/// Population σ exactly as Python computes it:
/// `math.sqrt(sum((v - mean) ** 2 for v in vals) / n)`.
fn py_pop_sigma(vals: &[i64], mean: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    (py_fsum(vals.iter().map(|v| {
        let d = *v as f64 - mean;
        d * d
    })) / vals.len() as f64)
        .sqrt()
}

/// Python `str.isspace()` (Rust `White_Space` plus U+001C..U+001F).
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()`.
fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// Python `str.lower()` (sort keys).
fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Python `bisect.bisect_left` (same probing, so also defined on unsorted input).
fn py_bisect_left(a: &[i64], x: i64) -> usize {
    let (mut lo, mut hi) = (0usize, a.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if a[mid] < x {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Python `bisect.bisect_right`.
fn py_bisect_right(a: &[i64], x: i64) -> usize {
    let (mut lo, mut hi) = (0usize, a.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if x < a[mid] {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// Segments ordered by start (`sorted(segs, key=lambda s: s.start)`, stable).
fn ordered_by_start(segs: &[TaskSegment]) -> Vec<&TaskSegment> {
    let mut v: Vec<&TaskSegment> = segs.iter().collect();
    if v.windows(2).any(|w| w[1].start < w[0].start) {
        v.sort_by_key(|s| s.start);
    }
    v
}

fn scope(lo: Option<i64>, hi: Option<i64>) -> Option<(i64, i64)> {
    match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    }
}

/// `_task_display_name(trace.task_repr.get(mk, mk))`.
fn label(t: &BtfTrace, mk: &str) -> String {
    task_display_name(repr(t, mk))
}

fn s(v: impl Into<String>) -> Cell {
    Cell::S(v.into())
}

/// `["No data"] + [""] * n`
fn no_data(w: &mut Csv, n: usize) {
    let mut row = vec![s("No data")];
    row.extend((0..n).map(|_| s("")));
    w.row(row);
}

// ---------------------------------------------------------------------------
// Sample summary (`_summarize_samples` / `_summarize_samples_export`)
// ---------------------------------------------------------------------------

/// Raw (native trace unit) summary of one sample set: every number behind
/// `_StatsPanel._summarize_samples` (panel: min, avg, max, jitter, stddev,
/// p50, p95, p99) and `_summarize_samples_export` (CSV: min, avg,
/// trim_avg, max, jitter, stddev, p50, p95). Percentiles are nearest-rank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleStats {
    pub n: usize,
    pub min: i64,
    /// `int(round(mean))`
    pub avg: i64,
    /// 5 % trimmed mean (`TrimMean(5%)`, CSV only).
    pub trim_avg: i64,
    pub max: i64,
    /// `max - min`
    pub jitter: i64,
    /// Population standard deviation, rounded.
    pub stddev: i64,
    pub p50: i64,
    pub p95: i64,
    pub p99: i64,
}

impl SampleStats {
    /// `None` for an empty sample list (the Python summaries return `None`).
    pub fn from_samples(samples: &[i64]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut v = samples.to_vec();
        v.sort_unstable();
        let n = v.len();
        let mean = int_mean(&v);
        let trim_n = ((n as f64) * 0.05).floor() as usize;
        let trim = if 2 * trim_n < n {
            &v[trim_n..n - trim_n]
        } else {
            &v[..]
        };
        Some(Self {
            n,
            min: v[0],
            avg: py_round(mean),
            trim_avg: py_round(int_mean(trim)),
            max: v[n - 1],
            jitter: v[n - 1] - v[0],
            stddev: py_round(py_pop_sigma(&v, mean)),
            p50: v[nearest_rank_index(n, 0.50)],
            p95: v[nearest_rank_index(n, 0.95)],
            p99: v[nearest_rank_index(n, 0.99)],
        })
    }

    /// `_summarize_samples` strings: (min, avg, max, jitter, stddev, p50, p95, p99).
    pub fn panel_strings(&self, ts: &str) -> [String; 8] {
        [
            self.min,
            self.avg,
            self.max,
            self.jitter,
            self.stddev,
            self.p50,
            self.p95,
            self.p99,
        ]
        .map(|x| ft(x as f64, ts))
    }

    /// `_summarize_samples_export` strings: (min, avg, trim_avg, max, jitter, stddev, p50, p95).
    pub fn export_strings(&self, ts: &str) -> [String; 8] {
        [
            self.min,
            self.avg,
            self.trim_avg,
            self.max,
            self.jitter,
            self.stddev,
            self.p50,
            self.p95,
        ]
        .map(|x| ft(x as f64, ts))
    }
}

fn write_export_stats(row: &mut Vec<Cell>, st: &SampleStats, ts: &str) {
    row.extend(st.export_strings(ts).iter().map(|x| s(us(x))));
}

// ---------------------------------------------------------------------------
// Sample extractors and click-to-jump segment finders (parser.py)
// ---------------------------------------------------------------------------

/// `_blocking_time_samples`: off-CPU gaps between consecutive slices of a task.
pub fn blocking_time_samples(segs: &[TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    if segs.len() < 2 {
        return vec![];
    }
    let ordered = ordered_by_start(segs);
    let mut out = vec![];
    for w in ordered.windows(2) {
        let (prev, nxt) = (w[0], w[1]);
        if let Some((lo, hi)) = scope(lo, hi) {
            if !(seg_fully_in_range(prev, lo, hi) && seg_fully_in_range(nxt, lo, hi)) {
                continue;
            }
        }
        let gap = nxt.start - prev.end;
        if gap > 0 {
            out.push(gap);
        }
    }
    out
}

/// `_find_wcet_segment`: longest slice (first on ties) in scope.
pub fn find_wcet_segment<'a>(
    segs: &'a [TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
    t: Option<&BtfTrace>,
) -> Option<&'a TaskSegment> {
    let mut best: Option<&TaskSegment> = None;
    let mut best_d = 0;
    for sg in segs {
        let d = sg.end - sg.start;
        if d <= 0
            || scope(lo, hi).is_some_and(|(a, b)| !seg_fully_in_range(sg, a, b))
            || seg_open_at_end(sg, t)
        {
            continue;
        }
        if d > best_d {
            best_d = d;
            best = Some(sg);
        }
    }
    best
}

/// `_find_bcet_segment`: shortest slice (first on ties) in scope.
pub fn find_bcet_segment<'a>(
    segs: &'a [TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
    t: Option<&BtfTrace>,
) -> Option<&'a TaskSegment> {
    let mut best: Option<(&TaskSegment, i64)> = None;
    for sg in segs {
        let d = sg.end - sg.start;
        if d <= 0
            || scope(lo, hi).is_some_and(|(a, b)| !seg_fully_in_range(sg, a, b))
            || seg_open_at_end(sg, t)
        {
            continue;
        }
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((sg, d));
        }
    }
    best.map(|b| b.0)
}

/// `_find_extreme_blocking_segment`: resume slice of the min/max off-CPU gap.
pub fn find_extreme_blocking_segment(
    segs: &[TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
    find_max: bool,
) -> Option<&TaskSegment> {
    if segs.len() < 2 {
        return None;
    }
    let ordered = ordered_by_start(segs);
    let mut best: Option<(&TaskSegment, i64)> = None;
    for w in ordered.windows(2) {
        let (prev, nxt) = (w[0], w[1]);
        if scope(lo, hi).is_some_and(|(a, b)| {
            !(seg_fully_in_range(prev, a, b) && seg_fully_in_range(nxt, a, b))
        }) {
            continue;
        }
        let gap = nxt.start - prev.end;
        if gap <= 0 {
            continue;
        }
        if best.is_none_or(|(_, bg)| if find_max { gap > bg } else { gap < bg }) {
            best = Some((nxt, gap));
        }
    }
    best.map(|b| b.0)
}

/// `_find_extreme_inter_arrival_segment`: activation slice of the min/max gap.
pub fn find_extreme_inter_arrival_segment(
    segs: &[TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
    find_max: bool,
) -> Option<&TaskSegment> {
    if segs.len() < 2 {
        return None;
    }
    let ordered = ordered_by_start(segs);
    let mut best: Option<(&TaskSegment, i64)> = None;
    for w in ordered.windows(2) {
        let (prev, nxt) = (w[0], w[1]);
        let gap = nxt.start - prev.start;
        if gap <= 0 || scope(lo, hi).is_some_and(|(a, b)| nxt.start < a || nxt.start > b) {
            continue;
        }
        if best.is_none_or(|(_, bg)| if find_max { gap > bg } else { gap < bg }) {
            best = Some((nxt, gap));
        }
    }
    best.map(|b| b.0)
}

fn pick_percentile(mut samples: Vec<(i64, &TaskSegment)>, p: f64) -> Option<&TaskSegment> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_by_key(|kv| kv.0); // stable, like list.sort(key=...)
    let n = samples.len();
    Some(samples[nearest_rank_index(n, p)].1)
}

/// `_find_percentile_exec_segment`: slice at duration percentile `p`.
pub fn find_percentile_exec_segment<'a>(
    segs: &'a [TaskSegment],
    p: f64,
    lo: Option<i64>,
    hi: Option<i64>,
    t: Option<&BtfTrace>,
) -> Option<&'a TaskSegment> {
    let samples = segs
        .iter()
        .filter(|sg| {
            sg.end - sg.start > 0
                && !scope(lo, hi).is_some_and(|(a, b)| !seg_fully_in_range(sg, a, b))
                && !seg_open_at_end(sg, t)
        })
        .map(|sg| (sg.end - sg.start, sg))
        .collect();
    pick_percentile(samples, p)
}

/// `_find_percentile_blocking_segment`: resume slice at off-CPU-gap percentile `p`.
pub fn find_percentile_blocking_segment(
    segs: &[TaskSegment],
    p: f64,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Option<&TaskSegment> {
    if segs.len() < 2 {
        return None;
    }
    let ordered = ordered_by_start(segs);
    let mut samples = vec![];
    for w in ordered.windows(2) {
        let (prev, nxt) = (w[0], w[1]);
        if scope(lo, hi).is_some_and(|(a, b)| {
            !(seg_fully_in_range(prev, a, b) && seg_fully_in_range(nxt, a, b))
        }) {
            continue;
        }
        let gap = nxt.start - prev.end;
        if gap > 0 {
            samples.push((gap, nxt));
        }
    }
    pick_percentile(samples, p)
}

/// `_find_percentile_inter_arrival_segment`: activation slice at inter-arrival percentile `p`.
pub fn find_percentile_inter_arrival_segment(
    segs: &[TaskSegment],
    p: f64,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Option<&TaskSegment> {
    if segs.len() < 2 {
        return None;
    }
    let ordered = ordered_by_start(segs);
    let mut samples = vec![];
    for w in ordered.windows(2) {
        let (prev, nxt) = (w[0], w[1]);
        let gap = nxt.start - prev.start;
        if gap <= 0 || scope(lo, hi).is_some_and(|(a, b)| nxt.start < a || nxt.start > b) {
            continue;
        }
        samples.push((gap, nxt));
    }
    pick_percentile(samples, p)
}

/// `_gap_before_segment(segs, seg, kind)`
fn gap_before_segment(segs: &[TaskSegment], seg: &TaskSegment, kind: &str) -> Option<i64> {
    let ordered = ordered_by_start(segs);
    let i = ordered.iter().position(|s| s.start == seg.start && s.end == seg.end)?;
    let prev = ordered[i.checked_sub(1)?];
    Some(seg.start - if kind == "inter" { prev.start } else { prev.end })
}

/// Annotation of a click on the `which` ("min", "max", "p50", …) of a task in
/// the table `kind` ("exec", "block" or "inter"): `_format_extreme_segment_note`
/// and the note of `_on_percentile_click`.
pub fn segment_note(t: &BtfTrace, mk: &str, kind: &str, seg: &TaskSegment, which: &str) -> String {
    let ts = t.time_scale.as_str();
    let (name, at) = (label(t, mk), ft(seg.start as f64, ts));
    let extreme = matches!(which, "min" | "max");
    if kind == "exec" {
        let what = if extreme { "observed slice" } else { "execution" };
        return format!("{name} {which} {what}: {} at {at}", ft((seg.end - seg.start) as f64, ts));
    }
    let segs = t.seg_map_by_merge_key.get(mk).map_or(&[][..], |v| v.as_slice());
    let gap = gap_before_segment(segs, seg, kind).map_or("?".into(), |g| ft(g as f64, ts));
    match (kind, extreme) {
        ("block", true) => format!("{name} {which} off-CPU gap: {gap} before {at}"),
        ("block", false) => format!("{name} {which} blocking: {gap} at {at}"),
        _ => format!("{name} {which} inter-arrival: {gap} at {at}"),
    }
}

/// The same for Dispatch Latency (`_on_dispatch_extreme_click`).
pub fn dispatch_note(t: &BtfTrace, mk: &str, latency: i64, which: &str) -> String {
    format!("{} — {which} dispatch latency ({} ready→run)", label(t, mk), ft(latency as f64, &t.time_scale))
}

impl DispatchData {
    /// The latency at percentile `p` and the segment that was switched in.
    pub fn at_percentile(&self, p: f64) -> Option<(i64, &TaskSegment)> {
        let mut ranked: Vec<_> = self.points.iter().map(|(_, lat, seg)| (*lat, seg)).collect();
        ranked.sort_by_key(|r| r.0);
        ranked.get(nearest_rank_index(ranked.len(), p)).copied()
    }
}

// ---------------------------------------------------------------------------
// Resolution caveat (`_nominal_resolution` / `_all_timing_samples` / `_resolution_note`)
// ---------------------------------------------------------------------------

/// Which timing table a resolution caveat is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingKind {
    /// On-CPU slice durations.
    Exec,
    /// Off-CPU gaps.
    Block,
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `_nominal_resolution`: GCD of up to 4000 segments' boundaries, floored at 1.
pub fn nominal_resolution(t: &BtfTrace) -> i64 {
    let mut g: u64 = 0;
    let mut n = 0usize;
    'outer: for segs in t.seg_map_by_merge_key.values() {
        for sg in segs {
            for v in [sg.start, sg.end] {
                if v != 0 {
                    g = gcd(g, v.unsigned_abs());
                }
            }
            n += 1;
            if n >= 4000 || g == 1 {
                break 'outer;
            }
        }
    }
    (g as i64).max(1)
}

/// `_all_timing_samples`: every sample feeding the exec / block table, tasks
/// pooled, IDLE/TICK excluded.
pub fn all_timing_samples(
    t: &BtfTrace,
    kind: TimingKind,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<i64> {
    let mut out = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        if is_background_task(t, mk) {
            continue;
        }
        match kind {
            TimingKind::Block => out.extend(blocking_time_samples(segs, lo, hi)),
            TimingKind::Exec => out.extend(exec_slice_samples(segs, lo, hi, Some(t))),
        }
    }
    out
}

/// `_resolution_note`: one-line quantisation caveat, or `""`.
pub fn resolution_note(t: &BtfTrace, samples: &[i64]) -> String {
    if samples.is_empty() {
        return String::new();
    }
    let res = nominal_resolution(t);
    if res <= 1 {
        return String::new();
    }
    let n_low = samples.iter().filter(|v| **v <= res).count();
    let pct = 100.0 * n_low as f64 / samples.len() as f64;
    if pct < 15.0 {
        return String::new();
    }
    format!(
        "{pct:.0}% of samples are at or below the ~{} timestamp grid; tail percentiles near that value may be quantisation artefacts.",
        ft(res as f64, &t.time_scale)
    )
}

/// The resolution caveat the exec / block section shows under its table.
pub fn timing_resolution_note(cx: &StatsCtx, kind: TimingKind) -> String {
    resolution_note(cx.t, &all_timing_samples(cx.t, kind, cx.lo, cx.hi))
}

// ---------------------------------------------------------------------------
// Execution Time Per Slice
// ---------------------------------------------------------------------------

/// One row of "Execution Time Per Slice" (`_exec_slice_rows[_export]`).
#[derive(Clone, Debug)]
pub struct ExecRow {
    pub mk: String,
    pub name: String,
    /// Slice samples (open-at-end slices excluded).
    pub runs: usize,
    /// On-CPU share of the scope span (open-at-end slices and the parts of
    /// slices cut by the scope included).
    pub cpu_pct: f64,
    pub stats: SampleStats,
}

/// `_StatsPanel._exec_slice_rows` / `_exec_slice_rows_export` (same rows and
/// order): CPU % desc, runs desc, name.
pub fn exec_rows(cx: &StatsCtx) -> Vec<ExecRow> {
    let t = cx.t;
    let total_ns = cx.total_ns();
    let mut rows = vec![];
    if total_ns <= 0 {
        return rows;
    }
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.is_empty() || is_background_task(t, mk) {
            continue;
        }
        let samples = exec_slice_samples(segs, cx.lo, cx.hi, Some(t));
        let Some(stats) = SampleStats::from_samples(&samples) else {
            continue;
        };
        let busy = segs_cpu_ns(segs, cx.lo, cx.hi);
        rows.push(ExecRow {
            mk: mk.clone(),
            name: label(t, mk),
            runs: samples.len(),
            cpu_pct: 100.0 * busy as f64 / total_ns as f64,
            stats,
        });
    }
    let keys: Vec<String> = rows.iter().map(|r| lower(&r.name)).collect();
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a], &rows[b]);
        rb.cpu_pct
            .num_cmp(&ra.cpu_pct)
            .then(rb.runs.cmp(&ra.runs))
            .then_with(|| keys[a].cmp(&keys[b]))
    });
    reorder(rows, idx)
}

fn reorder<T>(rows: Vec<T>, idx: Vec<usize>) -> Vec<T> {
    let mut slots: Vec<Option<T>> = rows.into_iter().map(Some).collect();
    idx.into_iter().map(|i| slots[i].take().unwrap()).collect()
}

/// Stable sort by (count desc, name.lower()).
fn sort_count_name<T>(
    rows: Vec<T>,
    count: impl Fn(&T) -> usize,
    name: impl Fn(&T) -> &str,
) -> Vec<T> {
    let keys: Vec<(usize, String)> = rows.iter().map(|r| (count(r), lower(name(r)))).collect();
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        keys[b]
            .0
            .cmp(&keys[a].0)
            .then_with(|| keys[a].1.cmp(&keys[b].1))
    });
    reorder(rows, idx)
}

pub fn csv_exec(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Execution Time Per Slice{}", cx.scope_suffix));
    w.row([
        "Task",
        "Runs",
        "CPU%",
        "Min",
        "Avg",
        "TrimMean(5%)",
        "Max",
        "Jitter",
        "StdDev (population)",
        "p50",
        "p95",
    ]);
    let rows = exec_rows(cx);
    if rows.is_empty() {
        no_data(w, 10);
        return;
    }
    for r in &rows {
        let mut row = vec![
            s(&r.name),
            Cell::from(r.runs),
            s(format!("{:.1}%", r.cpu_pct)),
        ];
        write_export_stats(&mut row, &r.stats, ts);
        w.row(row);
    }
    let res = timing_resolution_note(cx, TimingKind::Exec);
    if !res.is_empty() {
        w.row(["Resolution note".to_string(), res]);
    }
}

// ---------------------------------------------------------------------------
// Off-CPU Gap
// ---------------------------------------------------------------------------

/// One row of "Off-CPU Gap" (`_blocking_time_rows[_export]`).
#[derive(Clone, Debug)]
pub struct BlockRow {
    pub mk: String,
    pub name: String,
    /// Number of gap samples.
    pub gaps: usize,
    pub stats: SampleStats,
}

/// `_StatsPanel._blocking_time_rows` / `_blocking_time_rows_export`: gaps desc, name.
pub fn block_rows(cx: &StatsCtx) -> Vec<BlockRow> {
    let t = cx.t;
    let mut rows = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 || is_background_task(t, mk) {
            continue;
        }
        let samples = blocking_time_samples(segs, cx.lo, cx.hi);
        let Some(stats) = SampleStats::from_samples(&samples) else {
            continue;
        };
        rows.push(BlockRow {
            mk: mk.clone(),
            name: label(t, mk),
            gaps: samples.len(),
            stats,
        });
    }
    sort_count_name(rows, |r| r.gaps, |r| &r.name)
}

pub fn csv_block(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Off-CPU Gap{}", cx.scope_suffix));
    w.row([
        "Task",
        "Gaps",
        "Min",
        "Avg",
        "TrimMean(5%)",
        "Max",
        "Jitter",
        "StdDev (population)",
        "p50",
        "p95",
    ]);
    let rows = block_rows(cx);
    if rows.is_empty() {
        no_data(w, 9);
        return;
    }
    for r in &rows {
        let mut row = vec![s(&r.name), Cell::from(r.gaps)];
        write_export_stats(&mut row, &r.stats, ts);
        w.row(row);
    }
    let res = timing_resolution_note(cx, TimingKind::Block);
    if !res.is_empty() {
        w.row(["Resolution note".to_string(), res]);
    }
}

// ---------------------------------------------------------------------------
// Dispatch / Scheduling Latency
// ---------------------------------------------------------------------------

/// Where a dispatch sample's ready point came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReadySource {
    /// Task create time (`trace.task_create_times`).
    Create,
    /// STI `resume Name[id]` (vTaskResume).
    Resume,
}

impl ReadySource {
    pub fn as_str(self) -> &'static str {
        match self {
            ReadySource::Create => "create",
            ReadySource::Resume => "resume",
        }
    }
}

/// Per-task record of `_dispatch_latency_by_mk`.
#[derive(Clone, Debug, Default)]
pub struct DispatchData {
    /// Ready → next switch-in latencies (native units), in ready-event order.
    pub samples: Vec<i64>,
    /// `(dispatch_time, latency, switched-in segment)`, parallel to `samples`.
    pub points: Vec<(i64, i64, TaskSegment)>,
    /// Ready source per sample, parallel to `samples`.
    pub sources: Vec<ReadySource>,
    /// Ready events merged into an earlier one before the same switch-in.
    pub duplicates: usize,
    /// Segment of the first minimum / maximum latency (jump targets).
    pub min_seg: Option<TaskSegment>,
    pub max_seg: Option<TaskSegment>,
    pub min_ns: Option<i64>,
    pub max_ns: Option<i64>,
}

/// `_LIFECYCLE_NOTE_RE.match(note)` restricted to `resume` (the only verb
/// used here): returns the byte offset after the verb.
fn match_resume_verb(note: &str) -> Option<usize> {
    let b = note.as_bytes();
    if b.len() < 6 || !b[..6].eq_ignore_ascii_case(b"resume") {
        return None;
    }
    // `\b`: the next char must not be a word char.
    match note[6..].chars().next() {
        Some(c) if c.is_alphanumeric() || c == '_' => None,
        _ => Some(6),
    }
}

/// `_dispatch_latency_by_mk`: merge key → dispatch record (insertion order
/// = ready-map order: create times first, then STI resume targets).
pub fn dispatch_latency_by_mk(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> IndexMap<String, DispatchData> {
    let sc = scope(lo, hi);
    let mut ready: IndexMap<String, Vec<(i64, ReadySource)>> = IndexMap::new();
    for (mk, ct) in &t.task_create_times {
        ready
            .entry(mk.clone())
            .or_default()
            .push((*ct, ReadySource::Create));
    }
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let note = py_strip(&ev.note);
        let Some(end) = match_resume_verb(note) else {
            continue;
        };
        let label = py_strip(&note[end..]);
        if label.is_empty() || label.starts_with('/') {
            continue;
        }
        ready
            .entry(task_merge_key(label))
            .or_default()
            .push((ev.time, ReadySource::Resume));
    }

    let mut by_mk: IndexMap<String, DispatchData> = IndexMap::new();
    for (mk, events) in ready.iter_mut() {
        let Some(segs) = t.seg_map_by_merge_key.get(mk) else {
            continue;
        };
        if segs.is_empty() {
            continue;
        }
        events.sort();
        let sorted = segs.windows(2).all(|w| w[0].start <= w[1].start);
        let mut used: HashSet<(i64, Sym)> = HashSet::new();
        for &(ready_ns, source) in events.iter() {
            if let Some((a, b)) = sc {
                if !(a <= ready_ns && ready_ns <= b) {
                    continue;
                }
            }
            // First segment with the smallest start >= ready_ns (in scope).
            let best: Option<&TaskSegment> = if sorted {
                let i = segs.partition_point(|sg| sg.start < ready_ns);
                segs.get(i)
                    .filter(|sg| sc.is_none_or(|(a, b)| a <= sg.start && sg.start <= b))
            } else {
                let mut best: Option<&TaskSegment> = None;
                for sg in segs {
                    if sg.start < ready_ns
                        || sc.is_some_and(|(a, b)| !(a <= sg.start && sg.start <= b))
                    {
                        continue;
                    }
                    if best.is_none_or(|bs| sg.start < bs.start) {
                        best = Some(sg);
                    }
                }
                best
            };
            let Some(best) = best else { continue };
            let lat = best.start - ready_ns;
            if lat < 0 {
                continue;
            }
            let e = by_mk.entry(mk.clone()).or_default();
            if !used.insert((best.start, best.core.clone())) {
                e.duplicates += 1;
                continue;
            }
            e.samples.push(lat);
            e.sources.push(source);
            e.points.push((best.start, lat, best.clone()));
            if e.min_ns.is_none_or(|m| lat < m) {
                e.min_ns = Some(lat);
                e.min_seg = Some(best.clone());
            }
            if e.max_ns.is_none_or(|m| lat > m) {
                e.max_ns = Some(lat);
                e.max_seg = Some(best.clone());
            }
        }
    }
    by_mk
}

/// `_StatsPanel._dispatch_sample_map`: merge key → positive latencies (all tasks).
pub fn dispatch_sample_map(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> IndexMap<String, Vec<i64>> {
    dispatch_latency_by_mk(t, lo, hi)
        .into_iter()
        .filter_map(|(mk, d)| {
            let v: Vec<i64> = d.samples.into_iter().filter(|x| *x > 0).collect();
            (!v.is_empty()).then_some((mk, v))
        })
        .collect()
}

/// One row of "Dispatch / Scheduling Latency" (`_dispatch_latency_rows`).
#[derive(Clone, Debug)]
pub struct DispatchRow {
    pub mk: String,
    pub name: String,
    pub activations: usize,
    pub stats: SampleStats,
    /// Jump targets for the Min / Max cells (`_on_dispatch_extreme_click`).
    pub min_seg: Option<TaskSegment>,
    pub max_seg: Option<TaskSegment>,
    pub min_ns: Option<i64>,
    pub max_ns: Option<i64>,
}

/// Dispatch rows from a precomputed `dispatch_latency_by_mk` map:
/// IDLE/TICK dropped, activations desc, name.
pub fn dispatch_rows_from(
    t: &BtfTrace,
    by_mk: &IndexMap<String, DispatchData>,
) -> Vec<DispatchRow> {
    let mut rows = vec![];
    for (mk, d) in by_mk {
        if is_background_task(t, mk) {
            continue;
        }
        let Some(stats) = SampleStats::from_samples(&d.samples) else {
            continue;
        };
        rows.push(DispatchRow {
            mk: mk.clone(),
            name: label(t, mk),
            activations: d.samples.len(),
            stats,
            min_seg: d.min_seg.clone(),
            max_seg: d.max_seg.clone(),
            min_ns: d.min_ns,
            max_ns: d.max_ns,
        });
    }
    sort_count_name(rows, |r| r.activations, |r| &r.name)
}

/// `_StatsPanel._dispatch_latency_rows` (same rows/order as the CSV block).
pub fn dispatch_rows(cx: &StatsCtx) -> Vec<DispatchRow> {
    dispatch_rows_from(cx.t, &dispatch_latency_by_mk(cx.t, cx.lo, cx.hi))
}

/// `_dispatch_source_note`: create vs resume split shown under the panel table, or `""`.
pub fn dispatch_source_note(t: &BtfTrace, by_mk: &IndexMap<String, DispatchData>) -> String {
    let (mut create, mut resume) = (vec![], vec![]);
    let mut dups = 0usize;
    for (mk, d) in by_mk {
        if is_background_task(t, mk) {
            continue;
        }
        dups += d.duplicates;
        for (lat, src) in d.samples.iter().zip(&d.sources) {
            if *src == ReadySource::Create {
                create.push(*lat)
            } else {
                resume.push(*lat)
            }
        }
    }
    if create.is_empty() && resume.is_empty() {
        return String::new();
    }
    let ts = &t.time_scale;
    let mut bits = vec![];
    // `_format_time_web` is `_format_time` (3 decimals) in the Python app.
    if !create.is_empty() {
        bits.push(format!(
            "create→first run avg {} (n={})",
            ft(avg_int(&create) as f64, ts),
            commas(create.len() as i64)
        ));
    }
    if !resume.is_empty() {
        bits.push(format!(
            "resume→run avg {} (n={})",
            ft(avg_int(&resume) as f64, ts),
            commas(resume.len() as i64)
        ));
    }
    let mut note = format!("Ready source: {}.", bits.join("; "));
    if dups > 0 {
        note += &format!(
            " {} repeated ready event(s) before the same switch-in were merged into the earliest.",
            commas(dups as i64)
        );
    }
    note
}

pub fn csv_dispatch(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Dispatch / Scheduling Latency{}", cx.scope_suffix));
    w.row([
        "Task",
        "Activations",
        "Min",
        "Avg",
        "Max",
        "Jitter",
        "StdDev (population)",
        "p50",
        "p95",
        "p99",
    ]);
    let rows = dispatch_rows(cx);
    if rows.is_empty() {
        no_data(w, 8);
        return;
    }
    for r in &rows {
        let mut row = vec![s(&r.name), Cell::from(r.activations)];
        row.extend(r.stats.panel_strings(ts).iter().map(|x| s(us(x))));
        w.row(row);
    }
}

// ---------------------------------------------------------------------------
// Interrupt Latency
// ---------------------------------------------------------------------------

/// One parsed `interrupt_latency` STI sample (`_parse_interrupt_latency_sample`).
#[derive(Clone, Debug, PartialEq)]
pub struct IrqLatencySample {
    /// STI marker time (the later trace write), native units.
    pub time: i64,
    pub core: String,
    pub irq: u64,
    pub ticks: u64,
    pub hz: u64,
    /// `ticks * 1e9 / hz`
    pub ns: f64,
}

/// One row of "Interrupt Latency" (`interrupt_latency_rows`), values in ns.
#[derive(Clone, Debug, PartialEq)]
pub struct IrqLatencyRow {
    pub core: String,
    pub irq: u64,
    pub count: usize,
    pub min_ns: f64,
    pub avg_ns: f64,
    pub p50_ns: f64,
    pub p95_ns: f64,
    pub p99_ns: f64,
    pub max_ns: f64,
    pub jitter_ns: f64,
    /// Marker time of the worst (largest, then latest) sample.
    pub worst_time: i64,
    pub hz: u64,
}

const U32_MAX: u64 = u32::MAX as u64;

fn ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `int(digits)` saturating (all callers only compare against small bounds).
fn parse_digits(s: &str) -> u128 {
    s.parse::<u128>().unwrap_or(u128::MAX)
}

/// `_IRQ_LATENCY_CORE_RE.fullmatch(core)` → core id.
fn irq_core_id(core: &str) -> Option<u128> {
    let d = core.strip_prefix("Core_")?;
    ascii_digits(d).then(|| parse_digits(d))
}

/// `_IRQ_LATENCY_NOTE_RE.fullmatch(note)` → (irq, ticks, hz).
fn irq_note_fields(note: &str) -> Option<(u128, u128, u128)> {
    let rest = note.strip_prefix("irq:")?;
    let (irq, rest) = rest.split_once(" ticks:")?;
    let (ticks, hz) = rest.split_once(" hz:")?;
    if !(ascii_digits(irq) && ascii_digits(ticks) && ascii_digits(hz)) {
        return None;
    }
    Some((parse_digits(irq), parse_digits(ticks), parse_digits(hz)))
}

/// `_parse_interrupt_latency_sample`
pub fn parse_irq_latency_sample(ev: &crate::model::StiEvent) -> Option<IrqLatencySample> {
    let event = py_strip(&ev.event);
    if !event.is_empty() && event != "trigger" {
        return None;
    }
    let core_id = irq_core_id(&ev.core)?;
    if core_id > 127 {
        return None;
    }
    let (irq, ticks, hz) = irq_note_fields(py_strip(&ev.note))?;
    let u = U32_MAX as u128;
    if !(irq <= u && ticks <= u && 0 < hz && hz <= u) {
        return None;
    }
    let (irq, ticks, hz) = (irq as u64, ticks as u64, hz as u64);
    Some(IrqLatencySample {
        time: ev.time,
        core: ev.core.to_string(),
        irq,
        ticks,
        hz,
        ns: ticks as f64 * 1_000_000_000.0 / hz as f64,
    })
}

/// `_interrupt_latency_events` (by-target index, else a scan of all STI events).
fn irq_latency_events(t: &BtfTrace) -> Vec<&crate::model::StiEvent> {
    match t.sti_events_by_target.get("interrupt_latency") {
        Some(v) => v.iter().collect(),
        None => t
            .sti_events
            .iter()
            .filter(|e| &*e.target == "interrupt_latency")
            .collect(),
    }
}

fn irq_in_scope(time: i64, lo: Option<i64>, hi: Option<i64>) -> bool {
    !(lo.is_some_and(|l| time < l) || hi.is_some_and(|h| time > h))
}

/// `interrupt_latency_rejected_count`: in-scope samples with unusable notes.
pub fn irq_latency_rejected_count(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> usize {
    irq_latency_events(t)
        .into_iter()
        .filter(|e| irq_in_scope(e.time, lo, hi) && parse_irq_latency_sample(e).is_none())
        .count()
}

/// `format_interrupt_latency_rejected`: warning line, or `""`.
pub fn format_irq_latency_rejected(rejected: usize) -> String {
    match rejected {
        0 => String::new(),
        1 => "Warning: 1 malformed interrupt latency row excluded.".into(),
        n => format!("Warning: {n} malformed interrupt latency rows excluded."),
    }
}

/// `format_interrupt_latency_ns`: panel cell text (`12 ns`, `1.23 us`, `1.234 ms`).
pub fn format_irq_latency_ns(ns: f64) -> String {
    if !ns.is_finite() {
        return "—".into();
    }
    if ns < 1000.0 {
        return format!("{:.0} ns", (ns + 0.5).floor());
    }
    if ns < 1_000_000.0 {
        return format!("{} us", crate::timefmt::round_half_up(ns / 1000.0, 2));
    }
    format!("{} ms", crate::timefmt::round_half_up(ns / 1_000_000.0, 3))
}

/// Parsed in-scope samples (for the histogram plot / jump list).
pub fn irq_latency_samples(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<IrqLatencySample> {
    irq_latency_events(t)
        .into_iter()
        .filter_map(parse_irq_latency_sample)
        .filter(|smp| irq_in_scope(smp.time, lo, hi))
        .collect()
}

/// `interrupt_latency_rows(trace, lo, hi)`: one row per (core, IRQ), sorted
/// by core number, core, IRQ.
pub fn irq_latency_rows_for(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<IrqLatencyRow> {
    let mut groups: IndexMap<(String, u64), Vec<IrqLatencySample>> = IndexMap::new();
    for smp in irq_latency_samples(t, lo, hi) {
        groups
            .entry((smp.core.clone(), smp.irq))
            .or_default()
            .push(smp);
    }
    let mut keyed: Vec<((u128, String, u64), Vec<IrqLatencySample>)> = groups
        .into_iter()
        .map(|((core, irq), v)| ((irq_core_id(&core).unwrap_or(1_000_000_000), core, irq), v))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed
        .into_iter()
        .map(|((_, core, irq), samples)| {
            let mut values: Vec<f64> = samples.iter().map(|x| x.ns).collect();
            values.sort_by(|a, b| a.num_cmp(b));
            let n = values.len();
            let mut worst = &samples[0];
            for smp in &samples[1..] {
                if (smp.ns, smp.time) > (worst.ns, worst.time) {
                    worst = smp;
                }
            }
            IrqLatencyRow {
                core,
                irq,
                count: n,
                min_ns: values[0],
                avg_ns: py_fsum(values.iter().copied()) / n as f64,
                p50_ns: values[nearest_rank_index(n, 0.50)],
                p95_ns: values[nearest_rank_index(n, 0.95)],
                p99_ns: values[nearest_rank_index(n, 0.99)],
                max_ns: values[n - 1],
                jitter_ns: values[n - 1] - values[0],
                worst_time: worst.time,
                hz: samples[0].hz,
            }
        })
        .collect()
}

/// "Interrupt Latency" rows for the context scope.
pub fn irq_latency_rows(cx: &StatsCtx) -> Vec<IrqLatencyRow> {
    irq_latency_rows_for(cx.t, cx.lo, cx.hi)
}

/// `interrupt_latency_summary`: worst-core summary for findings / AI.
#[derive(Clone, Debug, PartialEq)]
pub struct IrqLatencySummary {
    pub groups: usize,
    pub samples: usize,
    pub worst_core: String,
    pub worst_irq: u64,
    pub worst_max_ns: f64,
    pub worst_p99_ns: f64,
    pub worst_jitter_ns: f64,
    pub worst_time: i64,
    pub min_ns: f64,
}

pub fn irq_latency_summary(rows: &[IrqLatencyRow]) -> Option<IrqLatencySummary> {
    let mut worst = rows.first()?;
    for r in &rows[1..] {
        if (r.max_ns, r.p99_ns, r.count) > (worst.max_ns, worst.p99_ns, worst.count) {
            worst = r;
        }
    }
    let mut min_ns = rows[0].min_ns;
    for r in &rows[1..] {
        if r.min_ns < min_ns {
            min_ns = r.min_ns;
        }
    }
    Some(IrqLatencySummary {
        groups: rows.len(),
        samples: rows.iter().map(|r| r.count).sum(),
        worst_core: worst.core.clone(),
        worst_irq: worst.irq,
        worst_max_ns: worst.max_ns,
        worst_p99_ns: worst.p99_ns,
        worst_jitter_ns: worst.jitter_ns,
        worst_time: worst.worst_time,
        min_ns,
    })
}

pub fn csv_irq_latency(cx: &StatsCtx, w: &mut Csv) {
    w.blank();
    w.title(format!("Interrupt Latency{}", cx.scope_suffix));
    w.row([
        "Core",
        "IRQ",
        "Count",
        "Min (ns)",
        "Avg (ns)",
        "p50 (ns)",
        "p95 (ns)",
        "p99 (ns)",
        "Max (ns)",
        "Jitter (ns)",
    ]);
    let rows = irq_latency_rows(cx);
    let rejected = format_irq_latency_rejected(irq_latency_rejected_count(cx.t, cx.lo, cx.hi));
    if rows.is_empty() {
        no_data(w, 9);
    }
    for r in &rows {
        let mut row = vec![s(&r.core), Cell::from(r.irq), Cell::from(r.count)];
        for v in [
            r.min_ns,
            r.avg_ns,
            r.p50_ns,
            r.p95_ns,
            r.p99_ns,
            r.max_ns,
            r.jitter_ns,
        ] {
            row.push(s(format!("{v:.1}")));
        }
        w.row(row);
    }
    if !rejected.is_empty() {
        w.row([rejected]);
    }
}

// ---------------------------------------------------------------------------
// Inter-Arrival Time
// ---------------------------------------------------------------------------

/// One row of "Inter-Arrival Time" (`_inter_arrival_rows[_export]`).
#[derive(Clone, Debug)]
pub struct InterRow {
    pub mk: String,
    pub name: String,
    /// Slices starting in scope (all slices when unscoped).
    pub runs: usize,
    pub stats: SampleStats,
}

/// `_StatsPanel._inter_arrival_rows` / `_inter_arrival_rows_export`: runs desc, name.
pub fn inter_rows(cx: &StatsCtx) -> Vec<InterRow> {
    let t = cx.t;
    let mut rows = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 || is_background_task(t, mk) {
            continue;
        }
        let samples = inter_arrival_samples(segs, cx.lo, cx.hi);
        let Some(stats) = SampleStats::from_samples(&samples) else {
            continue;
        };
        let runs = match scope(cx.lo, cx.hi) {
            Some((a, b)) => segs
                .iter()
                .filter(|sg| a <= sg.start && sg.start <= b)
                .count(),
            None => segs.len(),
        };
        rows.push(InterRow {
            mk: mk.clone(),
            name: label(t, mk),
            runs,
            stats,
        });
    }
    sort_count_name(rows, |r| r.runs, |r| &r.name)
}

pub fn csv_inter(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Inter-Arrival Time{}", cx.scope_suffix));
    w.row([
        "Task",
        "Runs",
        "Min",
        "Avg",
        "TrimMean(5%)",
        "Max",
        "Jitter",
        "StdDev (population)",
        "p50",
        "p95",
    ]);
    let rows = inter_rows(cx);
    if rows.is_empty() {
        no_data(w, 9);
        return;
    }
    for r in &rows {
        let mut row = vec![s(&r.name), Cell::from(r.runs)];
        write_export_stats(&mut row, &r.stats, ts);
        w.row(row);
    }
}

// ---------------------------------------------------------------------------
// Fitted Periodic Deviation
// ---------------------------------------------------------------------------

/// One row of "Fitted Periodic Deviation" (`_activation_latency_rows`): how far
/// each activation lands from the fitted grid `anchor + k*T` (T = p50
/// inter-arrival). Raw native-unit values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivationRow {
    pub mk: String,
    pub name: String,
    pub n: usize,
    /// Fitted period `T` (p50 inter-arrival gap).
    pub period: i64,
    pub min: i64,
    pub avg: i64,
    pub max: i64,
    pub jitter: i64,
    pub sigma: i64,
    pub p50: i64,
    pub p95: i64,
    pub p99: i64,
}

impl ActivationRow {
    /// Formatted (min, avg, max, jitter, sigma, p50, p95, p99).
    pub fn strings(&self, ts: &str) -> [String; 8] {
        [
            self.min,
            self.avg,
            self.max,
            self.jitter,
            self.sigma,
            self.p50,
            self.p95,
            self.p99,
        ]
        .map(|x| ft(x as f64, ts))
    }
}

fn ux_mk(e: &super::ux::UxEvent) -> &str {
    if e.mk.is_empty() {
        &e.task
    } else {
        &e.mk
    }
}

/// `{mk: expected_ns}` of `analyze_task_periods(events, 3)` (p50 of the
/// positive inter-arrival gaps, tasks with >= 3 gaps).
fn period_by_mk(events: &[super::ux::UxEvent]) -> HashMap<String, i64> {
    let mut gaps_by_mk: IndexMap<&str, Vec<i64>> = IndexMap::new();
    for e in events {
        if e.kind != "inter" {
            continue;
        }
        let mk = ux_mk(e);
        if mk.is_empty() {
            continue;
        }
        gaps_by_mk.entry(mk).or_default().push(e.duration);
    }
    let mut out = HashMap::new();
    for (mk, gaps) in gaps_by_mk {
        let mut g: Vec<i64> = gaps.into_iter().filter(|d| *d > 0).collect();
        if g.len() < 3 {
            continue;
        }
        g.sort_unstable();
        let n = g.len();
        let mut expected = g[nearest_rank_index(n, 0.50)];
        if expected <= 0 {
            expected = py_round(int_mean(&g));
            if expected == 0 {
                expected = 1;
            }
        }
        if expected > 0 {
            out.insert(mk.to_string(), expected);
        }
    }
    out
}

/// `_activation_latency_rows` from harvested ux events: largest max first.
pub fn activation_rows_from(
    t: &BtfTrace,
    events: &[super::ux::UxEvent],
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<ActivationRow> {
    let periods = period_by_mk(events);
    let mut starts_by_mk: IndexMap<&str, Vec<i64>> = IndexMap::new();
    for e in events {
        if e.kind != "inter" {
            continue;
        }
        let mk = ux_mk(e);
        if !periods.contains_key(mk) {
            continue;
        }
        if scope(lo, hi).is_some_and(|(a, b)| !(a <= e.start && e.start <= b)) {
            continue;
        }
        starts_by_mk.entry(mk).or_default().push(e.start);
    }
    let mut rows = vec![];
    for (mk, mut starts) in starts_by_mk {
        if starts.len() < 3 {
            continue;
        }
        starts.sort_unstable();
        let period = periods[mk];
        let anchor = starts[0];
        let mut errs: Vec<i64> = starts
            .iter()
            .map(|&x| {
                let k = py_round((x - anchor) as f64 / period as f64);
                (x - (anchor + k * period)).abs()
            })
            .collect();
        errs.sort_unstable();
        let n = errs.len();
        let mean = int_mean(&errs);
        rows.push(ActivationRow {
            mk: mk.to_string(),
            name: label(t, mk),
            n,
            period,
            min: errs[0],
            avg: py_round(mean),
            max: errs[n - 1],
            jitter: errs[n - 1] - errs[0],
            sigma: py_round(py_pop_sigma(&errs, mean)),
            p50: errs[nearest_rank_index(n, 0.50)],
            p95: errs[nearest_rank_index(n, 0.95)],
            p99: errs[nearest_rank_index(n, 0.99)],
        });
    }
    let keys: Vec<String> = rows.iter().map(|r| lower(&r.name)).collect();
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a], &rows[b]);
        rb.max
            .cmp(&ra.max)
            .then(rb.avg.cmp(&ra.avg))
            .then_with(|| keys[a].cmp(&keys[b]))
    });
    reorder(rows, idx)
}

/// "Fitted Periodic Deviation" rows for the context scope.
pub fn activation_rows(cx: &StatsCtx) -> Vec<ActivationRow> {
    activation_rows_from(cx.t, cx.ux_events(), cx.lo, cx.hi)
}

pub fn csv_activation(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Fitted Periodic Deviation{}", cx.scope_suffix));
    w.row([
        "Task",
        "Activations",
        "Min",
        "Avg",
        "Max",
        "Jitter",
        "StdDev (population)",
        "p50",
        "p95",
        "p99",
    ]);
    let rows = activation_rows(cx);
    if rows.is_empty() {
        no_data(w, 9);
        return;
    }
    for r in &rows {
        let mut row = vec![s(&r.name), Cell::from(r.n)];
        row.extend(r.strings(ts).iter().map(|x| s(us(x))));
        w.row(row);
    }
}

// ---------------------------------------------------------------------------
// Ready-Gap (Starvation)
// ---------------------------------------------------------------------------

/// `_OFFCPU_GAP_KINDS`: why a task was off-CPU between two of its slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GapKind {
    /// Another non-IDLE task ran on the victim's core during the gap.
    Preempted,
    /// An STI take/recv on that core ends the slice.
    Blocked,
    /// An STI suspend for this task ends the slice.
    Suspended,
    /// Mostly IDLE on the core for the gap.
    PeriodWait,
    Unknown,
}

impl GapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GapKind::Preempted => "preempted",
            GapKind::Blocked => "blocked",
            GapKind::Suspended => "suspended",
            GapKind::PeriodWait => "period_wait",
            GapKind::Unknown => "unknown",
        }
    }

    /// `_READY_GAP_KINDS` membership.
    pub fn is_ready(self) -> bool {
        matches!(
            self,
            GapKind::Preempted | GapKind::Blocked | GapKind::Unknown
        )
    }
}

/// `_OFFCPU_STI_WINDOW` (native units).
const OFFCPU_STI_WINDOW: i64 = 50;

static SUSPEND_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^suspend\s+(.+)$").unwrap());

/// `re.match(r"^suspend\s+(.+)$", note)` (Python `$` also matches before a
/// trailing newline).
fn suspend_target(note: &str) -> Option<&str> {
    let body = note.strip_suffix('\n').unwrap_or(note);
    SUSPEND_RE
        .captures(body)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

fn has_time_near(sorted: &[i64], t: i64, window: i64) -> bool {
    let i = py_bisect_left(sorted, t - window);
    i < sorted.len() && sorted[i] <= t + window
}

fn has_sync_cause(times: &[i64], pairs: &[(i64, Sym)], t: i64, core: &str, window: i64) -> bool {
    let mut i = py_bisect_left(times, t - window);
    while i < times.len() && times[i] <= t + window {
        if &*pairs[i].1 == core {
            return true;
        }
        i += 1;
    }
    false
}

/// `_classify_offcpu_gaps`: merge key → `(gap, kind, resume_time)` for every
/// off-CPU gap between consecutive slices (IDLE/TICK tasks skipped).
pub fn classify_offcpu_gaps(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> IndexMap<String, Vec<(i64, GapKind, i64)>> {
    let core_starts: HashMap<&str, Vec<i64>> = t
        .core_segs
        .iter()
        .map(|(c, segs)| (c.as_str(), segs.iter().map(|sg| sg.start).collect()))
        .collect();
    let mut sync_ev: Vec<(i64, Sym)> = vec![];
    for tgt in ["mutex", "sem", "queue"] {
        for ev in t
            .sti_events_by_target
            .get(tgt)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            if ev.note.starts_with("take") || ev.note.starts_with("recv") {
                sync_ev.push((ev.time, ev.core.clone()));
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
        if !ev.note.starts_with("suspend") {
            continue;
        }
        let Some(target) = suspend_target(&ev.note) else {
            continue;
        };
        suspend_by_mk
            .entry(task_merge_key(py_strip(target)))
            .or_default()
            .push(ev.time);
    }
    for v in suspend_by_mk.values_mut() {
        v.sort_unstable();
    }
    // task string → (merge key, IDLE?, TICK?) for the overlapping core slices.
    let mut name_cache: HashMap<Sym, (String, bool, bool)> = HashMap::new();
    let empty_segs: Vec<TaskSegment> = vec![];
    let empty_starts: Vec<i64> = vec![];

    let mut out = IndexMap::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 || is_background_task(t, mk) {
            continue;
        }
        let ordered = ordered_by_start(segs);
        let susp = suspend_by_mk.get(mk).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut gaps = vec![];
        for w in ordered.windows(2) {
            let (prev, nxt) = (w[0], w[1]);
            let (g0, g1) = (prev.end, nxt.start);
            if g1 <= g0 {
                continue;
            }
            if scope(lo, hi).is_some_and(|(a, b)| {
                !(seg_fully_in_range(prev, a, b) && seg_fully_in_range(nxt, a, b))
            }) {
                continue;
            }
            let gap = g1 - g0;
            let core: &str = &prev.core;
            let cslist = t.core_segs.get(core).unwrap_or(&empty_segs);
            let cstarts = core_starts.get(core).unwrap_or(&empty_starts);
            let (mut non_idle, mut idle) = (0i64, 0i64);
            let mut j = py_bisect_right(cstarts, g0).saturating_sub(1);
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
                let (cmk, c_idle, c_tick) = name_cache
                    .entry(cs.task.clone())
                    .or_insert_with(|| {
                        let cmk = task_merge_key(&cs.task);
                        let cn = parse_task_name(
                            t.task_repr
                                .get(&cmk)
                                .map(|x| x.as_str())
                                .unwrap_or(&cs.task),
                        )
                        .2;
                        (cmk, is_idle_task_name(&cn), cn == "TICK")
                    })
                    .clone();
                if &cmk == mk {
                    continue;
                }
                if c_idle {
                    idle += ov;
                } else if !c_tick {
                    non_idle += ov;
                }
            }
            let kind = if non_idle > 0 {
                GapKind::Preempted
            } else if !susp.is_empty() && has_time_near(susp, g0, OFFCPU_STI_WINDOW) {
                GapKind::Suspended
            } else if has_sync_cause(&sync_times, &sync_ev, g0, core, OFFCPU_STI_WINDOW) {
                GapKind::Blocked
            } else if idle as f64 >= 0.8 * gap as f64 {
                GapKind::PeriodWait
            } else {
                GapKind::Unknown
            };
            gaps.push((gap, kind, g1));
        }
        if !gaps.is_empty() {
            out.insert(mk.clone(), gaps);
        }
    }
    out
}

/// One row of "Ready-Gap (Starvation)" (`_ready_gap_rows`), raw native units.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadyGapRow {
    pub mk: String,
    pub name: String,
    /// Ready gaps (preempted / blocked / unknown).
    pub n: usize,
    pub longest: i64,
    pub total: i64,
    pub avg: i64,
    pub p95: i64,
    /// Share of the ready-gap total that was preempted.
    pub preempt_pct: f64,
}

/// `_ready_gap_rows` from a classified gap map: longest desc, total desc, name.
pub fn ready_gap_rows_from(
    t: &BtfTrace,
    by_mk: &IndexMap<String, Vec<(i64, GapKind, i64)>>,
) -> Vec<ReadyGapRow> {
    let mut rows = vec![];
    for (mk, gaps) in by_mk {
        let mut ready: Vec<i64> = gaps
            .iter()
            .filter(|g| g.1.is_ready())
            .map(|g| g.0)
            .collect();
        if ready.is_empty() {
            continue;
        }
        ready.sort_unstable();
        let preempt: i64 = gaps
            .iter()
            .filter(|g| g.1 == GapKind::Preempted)
            .map(|g| g.0)
            .sum();
        let n = ready.len();
        let total: i64 = ready.iter().sum();
        rows.push(ReadyGapRow {
            mk: mk.clone(),
            name: label(t, mk),
            n,
            longest: ready[n - 1],
            total,
            avg: py_round(int_mean(&ready)),
            p95: ready[nearest_rank_index(n, 0.95)],
            preempt_pct: if total > 0 {
                100.0 * preempt as f64 / total as f64
            } else {
                0.0
            },
        });
    }
    let keys: Vec<String> = rows.iter().map(|r| lower(&r.name)).collect();
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a], &rows[b]);
        rb.longest
            .cmp(&ra.longest)
            .then(rb.total.cmp(&ra.total))
            .then_with(|| keys[a].cmp(&keys[b]))
    });
    reorder(rows, idx)
}

/// "Ready-Gap (Starvation)" rows for the context scope.
pub fn ready_gap_rows(cx: &StatsCtx) -> Vec<ReadyGapRow> {
    ready_gap_rows_from(cx.t, &classify_offcpu_gaps(cx.t, cx.lo, cx.hi))
}

pub fn csv_ready_gap(cx: &StatsCtx, w: &mut Csv) {
    let ts = cx.ts();
    w.blank();
    w.title(format!("Ready-Gap (Starvation){}", cx.scope_suffix));
    w.row([
        "Task",
        "Gaps",
        "Longest",
        "Total",
        "Avg",
        "p95",
        "% preempt",
    ]);
    let rows = ready_gap_rows(cx);
    if rows.is_empty() {
        no_data(w, 6);
        return;
    }
    for r in &rows {
        let mut row = vec![s(&r.name), Cell::from(r.n)];
        for v in [r.longest, r.total, r.avg, r.p95] {
            row.push(s(us(&ft(v as f64, ts))));
        }
        row.push(s(format!("{:.0}%", r.preempt_pct)));
        w.row(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A[1] runs 0-600 and 700-750, B[2] 600-700; the scope cuts the first slice.
    #[test]
    fn cpu_share_counts_slices_cut_by_the_range() {
        let text = "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n600,Core_0,0,T,A[1],0,preempt,\n\
                    600,Core_0,0,T,B[2],0,resume,\n700,Core_0,0,T,B[2],0,preempt,\n\
                    700,Core_0,0,T,A[1],0,resume,\n750,Core_0,0,T,A[1],0,preempt,\n\
                    800,Core_0,0,T,B[2],0,resume,\n900,Core_0,0,T,B[2],0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let share = |scope| -> Vec<(String, usize, f64)> {
            exec_rows(&StatsCtx::new(&t, scope, 2)).into_iter().map(|r| (r.name, r.runs, r.cpu_pct)).collect()
        };
        assert_eq!(share(Some((300, 800))), [("A[1]".to_string(), 1, 70.0), ("B[2]".to_string(), 1, 20.0)]);
        let whole = share(None);
        assert_eq!((whole[0].1, whole[1].1), (2, 2));
        assert!((whole[0].2 - 100.0 * 650.0 / 900.0).abs() < 1e-9 && (whole[1].2 - 100.0 * 200.0 / 900.0).abs() < 1e-9);
    }

    #[test]
    fn fsum_is_compensated_like_python() {
        // Python 3.12+: sum([0.1] * 10) == 1.0
        assert_eq!(py_fsum(std::iter::repeat_n(0.1, 10)), 1.0);
        assert_eq!(py_fsum([1e16, 1.0, -1e16]), 1.0);
    }

    #[test]
    fn resume_verb_and_suspend_target() {
        assert_eq!(match_resume_verb("Resume Foo[3]"), Some(6));
        assert_eq!(match_resume_verb("resume"), Some(6));
        assert_eq!(match_resume_verb("resumed Foo"), None);
        assert_eq!(match_resume_verb("suspend Foo"), None);
        assert_eq!(suspend_target("suspend  Foo[1]"), Some("Foo[1]"));
        assert_eq!(suspend_target("suspend  "), Some(" "));
        assert_eq!(suspend_target("suspend Foo\n"), Some("Foo"));
        assert_eq!(suspend_target("suspendFoo"), None);
    }

    #[test]
    fn irq_note_parsing() {
        assert_eq!(
            irq_note_fields("irq:3 ticks:120 hz:1000000"),
            Some((3, 120, 1_000_000))
        );
        assert_eq!(irq_note_fields("irq:3 ticks:-1 hz:1"), None);
        assert_eq!(irq_core_id("Core_12"), Some(12));
        assert_eq!(irq_core_id("Core_"), None);
        assert_eq!(format_irq_latency_ns(999.4), "999 ns");
        assert_eq!(format_irq_latency_ns(1234.5), "1.23 us");
        assert_eq!(
            format_irq_latency_rejected(2),
            "Warning: 2 malformed interrupt latency rows excluded."
        );
    }

    #[test]
    fn sample_stats_match_python_summaries() {
        let st = SampleStats::from_samples(&[5, 1, 3, 2, 4]).unwrap();
        assert_eq!(
            (st.min, st.avg, st.max, st.jitter, st.p50, st.p95, st.p99),
            (1, 3, 5, 4, 3, 5, 5)
        );
        assert_eq!(st.stddev, 1); // sqrt(2) -> 1
        assert_eq!(st.trim_avg, 3);
        assert!(SampleStats::from_samples(&[]).is_none());
    }

    /// One core: (task, start, end).
    fn one_core(runs: &[(&str, i64, i64)]) -> BtfTrace {
        let mut text = String::from("#timeScale us\n");
        for (task, start, end) in runs {
            text += &format!("{start},Core_0,0,T,{task},0,resume,\n{end},Core_0,0,T,{task},0,preempt,\n");
        }
        crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap()
    }

    #[test]
    fn every_task_of_a_gap_preempts() {
        let events_of = |t: &BtfTrace| {
            let mut out = Vec::new();
            crate::stats::syncs::for_each_preemption_event(t, None, None, |e| {
                out.push((e.preemptor.to_string(), e.time_ns, e.duration_ns));
            });
            out
        };
        let v = task_merge_key("V[1]");
        let t = one_core(&[("V[1]", 0, 100), ("A[2]", 100, 200), ("B[3]", 200, 300), ("IDLE0[4]", 300, 1400), ("V[1]", 1400, 1500)]);
        assert_eq!(events_of(&t), [("A[2]".to_string(), 100, 100), ("B[3]".to_string(), 200, 100)]);
        assert!(matches!(classify_offcpu_gaps(&t, None, None)[&v][..], [(1300, GapKind::Preempted, 1400)]));

        let t = one_core(&[("A[2]", 0, 100), ("V[1]", 100, 200), ("IDLE0[4]", 200, 900), ("V[1]", 900, 1000)]);
        assert!(events_of(&t).is_empty());
        assert!(matches!(classify_offcpu_gaps(&t, None, None)[&v][..], [(700, GapKind::PeriodWait, 900)]));
    }
}
