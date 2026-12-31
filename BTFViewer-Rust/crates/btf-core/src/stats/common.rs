//! Helpers shared by every Statistics section (ports of small `parser.py`
//! utilities). Section modules may add private helpers of their own.

use crate::model::{BtfTrace, TaskSegment};
use crate::names::{is_idle_task_name, parse_task_name};
use crate::timefmt::format_time;

/// Python `round(x)` → int (banker's rounding, ties to even).
pub fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        let t = x.trunc();
        if (t as i64) % 2 == 0 {
            t as i64
        } else {
            r as i64
        }
    } else {
        r as i64
    }
}

/// `_format_time(v, ts)` with the default 3 decimals.
pub fn ft(v: impl Into<f64>, ts: &str) -> String {
    format_time(v.into(), ts, 3)
}

/// `_format_time(v, ts, decimals)`.
pub fn ftd(v: impl Into<f64>, ts: &str, decimals: usize) -> String {
    format_time(v.into(), ts, decimals)
}

/// The CSV writer's `_us()` normaliser: µs→us and drop fixed-decimal padding
/// (`945.000 us` → `945 us`, `0.000 ns` → `0 ns`).
pub fn us(v: &str) -> String {
    let s = v.replace("µs", "us").replace("μs", "us");
    // re.fullmatch(r"(-?\d+)\.(\d+)\s+(us|ns|ms|s)", s)
    let bytes = s.as_bytes();
    let mut i = 0;
    if bytes.first() == Some(&b'-') {
        i = 1;
    }
    let int_start = 0;
    let d0 = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == d0 || i >= bytes.len() || bytes[i] != b'.' {
        return s;
    }
    let int_end = i;
    i += 1;
    let f0 = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == f0 {
        return s;
    }
    let frac_end = i;
    let w0 = i;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    if i == w0 {
        return s;
    }
    let unit = &s[i..];
    if !matches!(unit, "us" | "ns" | "ms" | "s") {
        return s;
    }
    let frac = s[f0..frac_end].trim_end_matches('0');
    let whole = &s[int_start..int_end];
    if frac.is_empty() {
        format!("{whole} {unit}")
    } else {
        format!("{whole}.{frac} {unit}")
    }
}

/// `_trim_time_pad`: like `us` but keeps the unit spelling (µs stays µs).
pub fn trim_time_pad(v: &str) -> String {
    let Some((num, unit)) = v.rsplit_once(' ') else {
        return v.to_string();
    };
    if !matches!(unit, "ns" | "us" | "µs" | "μs" | "ms" | "s") {
        return v.to_string();
    }
    let Some((whole, frac)) = num.split_once('.') else {
        return v.to_string();
    };
    let w = whole.strip_prefix('-').unwrap_or(whole);
    if w.is_empty()
        || !w.bytes().all(|b| b.is_ascii_digit())
        || frac.is_empty()
        || !frac.bytes().all(|b| b.is_ascii_digit())
    {
        return v.to_string();
    }
    let f = frac.trim_end_matches('0');
    if f.is_empty() {
        format!("{whole} {unit}")
    } else {
        format!("{whole}.{f} {unit}")
    }
}

pub fn seg_overlap_ns(s: &TaskSegment, lo: i64, hi: i64) -> i64 {
    if s.end <= lo || s.start >= hi {
        0
    } else {
        s.end.min(hi) - s.start.max(lo)
    }
}

/// `_segs_cpu_ns`: on-CPU time; a slice cut by the range counts with the part inside.
pub fn segs_cpu_ns(segs: &[TaskSegment], lo: Option<i64>, hi: Option<i64>) -> i64 {
    match (lo, hi) {
        (Some(lo), Some(hi)) => segs.iter().map(|s| seg_overlap_ns(s, lo, hi)).sum(),
        _ => segs.iter().map(|s| (s.end - s.start).max(0)).sum(),
    }
}

pub fn seg_fully_in_range(s: &TaskSegment, lo: i64, hi: i64) -> bool {
    s.start >= lo && s.end <= hi
}

pub fn seg_overlaps_range(s: &TaskSegment, lo: i64, hi: i64) -> bool {
    s.end > lo && s.start < hi
}

/// Python `bisect_left` on a sorted slice.
pub fn bisect_left<T: PartialOrd>(v: &[T], x: &T) -> usize {
    v.partition_point(|e| e < x)
}

/// Python `bisect_right` on a sorted slice.
pub fn bisect_right<T: PartialOrd>(v: &[T], x: &T) -> usize {
    v.partition_point(|e| e <= x)
}

/// `_task_segs_in_range` (bisect slice; whole list when unscoped).
pub fn task_segs_in_range<'a>(
    t: &'a BtfTrace,
    mk: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> &'a [TaskSegment] {
    let Some(segs) = t.seg_map_by_merge_key.get(mk) else {
        return &[];
    };
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return segs;
    };
    if segs.is_empty() {
        return segs;
    }
    let starts: Vec<i64>;
    let st: &[i64] = match t.seg_start_by_merge_key.get(mk) {
        Some(s) if s.len() == segs.len() => s,
        _ => {
            starts = segs.iter().map(|s| s.start).collect();
            &starts
        }
    };
    let i0 = bisect_left(st, &lo).saturating_sub(1);
    let i1 = bisect_right(st, &hi);
    &segs[i0..i1.max(i0)]
}

/// `_core_segs_in_range` (bisect slice; whole list when unscoped).
pub fn core_segs_in_range<'a>(
    t: &'a BtfTrace,
    core: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> &'a [TaskSegment] {
    let Some(segs) = t.core_segs.get(core) else {
        return &[];
    };
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return segs;
    };
    if segs.is_empty() {
        return segs;
    }
    let starts: Vec<i64>;
    let st: &[i64] = match t.core_seg_starts.get(core) {
        Some(s) if s.len() == segs.len() => s,
        _ => {
            starts = segs.iter().map(|s| s.start).collect();
            &starts
        }
    };
    let i0 = bisect_left(st, &lo).saturating_sub(1);
    let i1 = bisect_right(st, &hi);
    &segs[i0..i1.max(i0)]
}

/// `_nearest_rank_index(n, p)`.
pub fn nearest_rank_index(n: usize, p: f64) -> usize {
    if n == 0 {
        return 0;
    }
    let k = (p * n as f64).ceil() as i64 - 1;
    (k.max(0) as usize).min(n - 1)
}

/// `_nearest_rank(sorted, p)` — note Python computes `ceil(n * p)` here.
pub fn nearest_rank(sorted: &[i64], p: f64) -> i64 {
    let n = sorted.len();
    let k = ((n as f64) * p).ceil() as i64 - 1;
    sorted[(k.max(0) as usize).min(n - 1)]
}

/// `_avg_int`.
pub fn avg_int(v: &[i64]) -> i64 {
    if v.is_empty() {
        0
    } else {
        py_round(int_mean(v))
    }
}

/// Python 3.12+ `sum()` over floats: Neumaier-compensated summation.
pub fn py_fsum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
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

/// Task name part of a raw task / merge key (`_parse_task_name(raw)[2]`).
pub fn tname(raw: &str) -> String {
    parse_task_name(raw).2
}

/// IDLE or TICK (`_is_background_task` on a raw name).
pub fn is_background_name(raw: &str) -> bool {
    let n = tname(raw);
    n == "TICK" || is_idle_task_name(&n)
}

/// `_is_background_task(trace, mk)`.
pub fn is_background_task(t: &BtfTrace, mk: &str) -> bool {
    let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
    is_background_name(raw)
}

/// `trace.task_repr.get(mk, mk)`.
pub fn repr<'a>(t: &'a BtfTrace, mk: &'a str) -> &'a str {
    t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk)
}

/// `_seg_open_at_end`.
pub fn seg_open_at_end(s: &TaskSegment, t: Option<&BtfTrace>) -> bool {
    match t {
        Some(t) => {
            !t.open_at_end_tasks.is_empty()
                && s.end == t.time_max
                && t.open_at_end_tasks.contains(&*s.task)
        }
        None => false,
    }
}

/// `_exec_slice_samples`.
pub fn exec_slice_samples(
    segs: &[TaskSegment],
    lo: Option<i64>,
    hi: Option<i64>,
    t: Option<&BtfTrace>,
) -> Vec<i64> {
    match (lo, hi) {
        (Some(lo), Some(hi)) => segs
            .iter()
            .filter(|s| {
                s.end - s.start > 0 && seg_fully_in_range(s, lo, hi) && !seg_open_at_end(s, t)
            })
            .map(|s| s.end - s.start)
            .collect(),
        _ => segs
            .iter()
            .filter(|s| s.end - s.start > 0 && !seg_open_at_end(s, t))
            .map(|s| s.end - s.start)
            .collect(),
    }
}

/// `_inter_arrival_samples`.
pub fn inter_arrival_samples(segs: &[TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    let mut starts: Vec<i64> = segs.iter().map(|s| s.start).collect();
    starts.sort();
    let mut out = vec![];
    for i in 1..starts.len() {
        let gap = starts[i] - starts[i - 1];
        if gap <= 0 {
            continue;
        }
        if let (Some(lo), Some(hi)) = (lo, hi) {
            if starts[i] < lo || starts[i] > hi {
                continue;
            }
        }
        out.push(gap);
    }
    out
}

/// Population mean / stddev.
pub fn mean_std(v: &[f64]) -> (f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    let n = v.len() as f64;
    let m = py_fsum(v.iter().copied()) / n;
    (m, (py_fsum(v.iter().map(|x| (x - m) * (x - m))) / n).sqrt())
}

/// Python `sum(list_of_ints) / n` as f64 (exact integer sum first).
pub fn int_mean(v: &[i64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().map(|x| *x as i128).sum::<i128>() as f64 / v.len() as f64
    }
}

/// `_StatsPanel._summarize_samples` → (min, avg, max, jitter, stddev, p50, p95, p99) strings.
pub fn summarize_samples(samples: &[i64], ts: &str) -> Option<[String; 8]> {
    if samples.is_empty() {
        return None;
    }
    let mut v = samples.to_vec();
    v.sort();
    let n = v.len();
    let idx = |p: f64| {
        (((n as f64) * p).ceil() as i64 - 1)
            .max(0)
            .min(n as i64 - 1) as usize
    };
    let mean = int_mean(&v);
    let avg = py_round(mean);
    let jitter = v[n - 1] - v[0];
    let sd = py_round(
        (py_fsum(v.iter().map(|x| (*x as f64 - mean) * (*x as f64 - mean))) / n as f64).sqrt(),
    );
    Some([
        ft(v[0] as f64, ts),
        ft(avg as f64, ts),
        ft(v[n - 1] as f64, ts),
        ft(jitter as f64, ts),
        ft(sd as f64, ts),
        ft(v[idx(0.50)] as f64, ts),
        ft(v[idx(0.95)] as f64, ts),
        ft(v[idx(0.99)] as f64, ts),
    ])
}

/// `_StatsPanel._summarize_samples_export` → (min, avg, trim_avg, max, jitter, stddev, p50, p95).
pub fn summarize_samples_export(samples: &[i64], ts: &str) -> Option<[String; 8]> {
    if samples.is_empty() {
        return None;
    }
    let mut v = samples.to_vec();
    v.sort();
    let n = v.len();
    let idx = |p: f64| {
        (((n as f64) * p).ceil() as i64 - 1)
            .max(0)
            .min(n as i64 - 1) as usize
    };
    let mean = int_mean(&v);
    let avg = py_round(mean);
    let trim_n = ((n as f64) * 0.05).floor() as usize;
    let trim = if 2 * trim_n < n {
        &v[trim_n..n - trim_n]
    } else {
        &v[..]
    };
    let trim_avg = py_round(int_mean(trim));
    let jitter = v[n - 1] - v[0];
    let sd = py_round(
        (py_fsum(v.iter().map(|x| (*x as f64 - mean) * (*x as f64 - mean))) / n as f64).sqrt(),
    );
    Some([
        ft(v[0] as f64, ts),
        ft(avg as f64, ts),
        ft(trim_avg as f64, ts),
        ft(v[n - 1] as f64, ts),
        ft(jitter as f64, ts),
        ft(sd as f64, ts),
        ft(v[idx(0.50)] as f64, ts),
        ft(v[idx(0.95)] as f64, ts),
    ])
}

/// Python `f"{x:.Nf}"`.
pub fn fx(x: f64, n: usize) -> String {
    format!("{x:.n$}")
}

/// Python `f"{n:,}"`.
pub fn commas(n: i64) -> String {
    crate::io::fmt_thousands(n)
}
