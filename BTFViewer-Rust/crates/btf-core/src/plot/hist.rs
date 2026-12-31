//! Histogram model (`_hist_build_model` and helpers) and the scatter plot's
//! reference statistics. Geometry is in the model's own 820×240 reference
//! frame, exactly as Python computes it; the widget rescales it.
//!
//! Numeric parity notes (checked by `btf-hist-check` against
//! `tools/plot_dump.py`):
//! - Python `int(x)` truncates toward zero (`as i64`), `round()` is
//!   half-to-even ([`py_round`]), float `sum()` is Neumaier-compensated
//!   ([`py_fsum`]).
//! - `a ** b` on floats is CPython `float_pow`, i.e. the platform `pow()`;
//!   [`py_pow`] hides its operands from LLVM so `pow(10, x)` is not rewritten
//!   into `exp10(x)` (which can differ by an ulp).

use crate::names::NumOrd;
use crate::stats::common::{py_fsum, py_round};
use crate::stats::triage::percentile_index;
use crate::timefmt::format_time;
use serde::Serialize;
use std::hint::black_box;

/// `_hist_summarize`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct HistSummary {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub stddev: f64,
    pub p5: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
}

/// One bar: `(bx, by, bw, bh, kind, count, edge_lo, edge_hi)`.
#[derive(Clone, Debug, Serialize)]
pub struct HistBar {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    /// `"regular"`, `"underflow"` or `"overflow"`.
    pub kind: &'static str,
    pub count: i64,
    pub edge_lo: f64,
    pub edge_hi: f64,
}

/// `_hist_build_model`'s dict.
#[derive(Clone, Debug, Serialize)]
pub struct HistModel {
    pub summary: HistSummary,
    /// `"linear"`, `"percentile"` or `"log"`.
    pub effective_mode: &'static str,
    pub caption: String,
    pub margin_left: i64,
    pub margin_right: i64,
    pub margin_top: i64,
    pub margin_bottom: i64,
    pub plot_w: i64,
    pub plot_h: i64,
    pub n: usize,
    pub bars: Vec<HistBar>,
    /// `(x, label)`.
    pub x_ticks: Vec<(i64, String)>,
    /// `(y, label)`.
    pub y_ticks: Vec<(i64, String)>,
    pub cdf_points: Vec<(i64, i64)>,
    pub cdf_ticks: Vec<(i64, String)>,
    /// `(x, label, 0xRRGGBB)`.
    pub ref_lines: Vec<(i64, &'static str, u32)>,
    pub sigma_band: Option<(i64, i64)>,
    pub log_y: bool,
    pub max_count: i64,
    #[serde(skip)]
    pub zoom: ZoomAxis,
    /// The decimals of the bins of a view.
    #[serde(skip)]
    pub bin_decimals: Option<usize>,
}

/// A part `(lo, hi)` of the axis, in the unit of the values.
pub type View = (f64, f64);

/// The horizontal axis of a chart, as far as a zoom along it needs it.
#[derive(Clone, Copy, Debug)]
pub struct ZoomAxis {
    /// The part that is shown; `None`: the usual view.
    pub view: Option<View>,
    pub limits: Limits,
    pub axis: Axis,
    /// Where the plot is in the model's frame.
    left: i64,
    width: f64,
    /// The usual view has bars for what is outside of it.
    beside: bool,
    /// A view of everything is not the usual view.
    apart: bool,
}

/// `_hist_limits`: the widest view there is, the width of the narrowest one,
/// and whether all values are whole numbers. A whole number `v` fills its
/// unit `[v, v + 1)`.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub lo: f64,
    pub hi: f64,
    pub narrowest: f64,
    pub whole: bool,
}

/// The value axis in the model's frame.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub left: i64,
    pub width: f64,
    pub lo: f64,
    pub hi: f64,
    pub log: bool,
}

impl Axis {
    /// `_hist_axis_maps`: to the axis's own, even units, and back.
    fn to(&self, v: f64) -> f64 {
        if self.log {
            v.log10()
        } else {
            v
        }
    }
    fn back(&self, u: f64) -> f64 {
        if self.log {
            py_pow(10.0, u)
        } else {
            u
        }
    }
}

// ---------------------------------------------------------------------------
// Python numeric helpers
// ---------------------------------------------------------------------------

/// CPython `float_pow(base, exp)`: its special cases, then the platform
/// `pow()`. The operands go through `black_box` so LLVM cannot replace the
/// libm call (e.g. `pow(10.0, x)` → `exp10(x)`).
pub fn py_pow(base: f64, exp: f64) -> f64 {
    if exp == 0.0 {
        return 1.0;
    }
    if base.is_nan() {
        return base;
    }
    if exp.is_nan() {
        return if base == 1.0 { 1.0 } else { exp };
    }
    let (mut iv, mut negate) = (base, false);
    if iv < 0.0 && iv.is_finite() && exp.is_finite() && exp == exp.floor() {
        // Python: |base| ** exp, negated for odd integer exponents.
        iv = -iv;
        negate = (exp % 2.0).abs() == 1.0;
    }
    if iv == 1.0 {
        return if negate { -1.0 } else { 1.0 };
    }
    let r = black_box(iv).powf(black_box(exp));
    if negate {
        -r
    } else {
        r
    }
}

/// Python `sorted()` on floats: stable, `<`-ordered (equal keys keep their
/// order, so `-0.0` / `0.0` are not reordered as `total_cmp` would).
fn py_sorted(values: &[f64]) -> Vec<f64> {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.num_cmp(b));
    v
}

/// Python `max(a, b)`: `a` unless `b > a`.
fn py_max(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

/// Python `min(a, b)`: `a` unless `b < a`.
fn py_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// Python `int / int` (true division): the exact quotient, correctly rounded
/// (`b > 0`). Plain f64 division when both operands are exact doubles.
fn int_true_div(a: i128, b: i128) -> f64 {
    const EXACT: u128 = 1 << 53;
    let neg = a < 0;
    let (a, b) = (a.unsigned_abs(), b.unsigned_abs());
    let r = if a <= EXACT && b <= EXACT {
        a as f64 / b as f64
    } else {
        // Scale so the integer quotient has ≥ 56 bits, then round it with a
        // sticky bit for the remainder: `2q + sticky` can never sit on a
        // rounding midpoint, so one correctly-rounded conversion suffices.
        let bits = |x: u128| 128 - x.leading_zeros() as i32;
        let k = (57 + bits(b) - bits(a)).max(0);
        let num = a << k;
        let (q, rem) = (num / b, num % b);
        let x = ((q << 1) | u128::from(rem != 0)) as f64;
        x * f64::from_bits(((1023 - (k + 1)) as u64) << 52)
    };
    if neg {
        -r
    } else {
        r
    }
}

/// `sum(values) / len(values)`. Time metrics are Python ints, summed exactly
/// and divided with int true division; anything else is a float `sum()`.
/// The two only differ once the sum passes 2⁵³.
fn py_mean(values: &[f64], ints: bool) -> f64 {
    const LIM: f64 = 9.2e18;
    if ints && values.iter().all(|v| v.fract() == 0.0 && v.abs() < LIM) {
        let s: i128 = values.iter().map(|v| *v as i64 as i128).sum();
        return int_true_div(s, values.len() as i128);
    }
    py_fsum(values.iter().copied()) / values.len() as f64
}

/// Population σ around `avg`: `math.sqrt(sum((v - avg) ** 2 for v in vals) / n)`.
fn pop_stddev(vals: &[f64], avg: f64) -> f64 {
    let n = vals.len() as f64;
    (py_fsum(vals.iter().map(|v| py_pow(v - avg, 2.0))) / n).sqrt()
}

// ---------------------------------------------------------------------------
// Histogram helpers (stats.py `_hist_*`)
// ---------------------------------------------------------------------------

const MARGIN_LEFT: i64 = 56;
const MARGIN_RIGHT: i64 = 44;
const MARGIN_TOP: i64 = 28;
const MARGIN_BOTTOM: i64 = 36;
const MODEL_W: i64 = 820;
const MODEL_H: i64 = 240;

pub const REF_AVG_COLOR: u32 = 0xCE93D8;
pub const REF_P5_COLOR: u32 = 0x29B6F6;
pub const REF_P50_COLOR: u32 = 0x4CAF50;
pub const REF_P95_COLOR: u32 = 0xFF9800;

/// `_hist_percentile(sorted_vals, p)`: nearest rank, as in the tables.
pub fn hist_percentile(sorted_vals: &[f64], p: f64) -> f64 {
    if sorted_vals.is_empty() {
        return 0.0;
    }
    sorted_vals[percentile_index(sorted_vals.len(), p)]
}

/// `_hist_summarize(values)`; `None` for no values (Python `{}`).
/// `int_values`: the values are Python ints (time metrics) — see [`py_mean`].
pub fn hist_summarize(values: &[f64], int_values: bool) -> Option<HistSummary> {
    let vals = py_sorted(values);
    let n = vals.len();
    if n == 0 {
        return None;
    }
    let avg = py_mean(&vals, int_values);
    Some(HistSummary {
        min: vals[0],
        max: vals[n - 1],
        avg,
        stddev: pop_stddev(&vals, avg),
        p5: hist_percentile(&vals, 0.05),
        p50: hist_percentile(&vals, 0.50),
        p95: hist_percentile(&vals, 0.95),
        p99: hist_percentile(&vals, 0.99),
    })
}

/// `_hist_detect_scale_mode(values, summary)`.
pub fn hist_detect_scale_mode(n: usize, s: &HistSummary) -> &'static str {
    if n < 4 {
        return "linear";
    }
    let span = py_max(1.0, s.max - s.min);
    let core_span = py_max(1.0, s.p95 - s.p5);
    let tail_ratio = s.max / py_max(s.p95, 1.0);
    let crowded = core_span / span < 0.55;
    if s.min > 0.0 {
        let range_ratio = s.max / py_max(s.min, 1.0);
        if range_ratio >= 40.0 || (tail_ratio >= 4.0 && crowded) {
            return "log";
        }
    }
    if tail_ratio >= 2.0 || crowded {
        return "percentile";
    }
    "linear"
}

/// `_hist_positive_span(lo, hi, value_as_time=…)`. Times that are all the same
/// get one unit of the trace; those that are not may be less than a unit apart
/// (interrupt latencies).
pub fn hist_positive_span(lo: f64, hi: f64, value_as_time: bool) -> f64 {
    let span = hi - lo;
    if value_as_time {
        // Less than this is only the rounding of equal fractions.
        return if span >= 1.0 || span > hi.abs() * 1e-12 { span } else { 1.0 };
    }
    if span > 0.0 {
        return span;
    }
    let a = hi.abs() * 1e-6;
    if a != 0.0 {
        a
    } else {
        1e-9
    }
}

/// `_hist_fd_bin_count(values, min_val, max_val, value_as_time=…)`
/// (Freedman–Diaconis, clamped to 12..=80); `values` sorted.
pub fn hist_fd_bin_count(values: &[f64], min_val: f64, max_val: f64, value_as_time: bool) -> usize {
    let n = values.len();
    if n < 2 {
        return 40;
    }
    let p25 = hist_percentile(values, 0.25);
    let p75 = hist_percentile(values, 0.75);
    let iqr = hist_positive_span(p25, p75, value_as_time);
    let bin_w = (2.0 * iqr) / py_pow(n as f64, 1.0 / 3.0);
    let span = hist_positive_span(min_val, max_val, value_as_time);
    py_round(span / bin_w).clamp(12, 80) as usize
}

/// `_hist_should_use_log_y(counts)`.
pub fn hist_should_use_log_y(counts: &[i64]) -> bool {
    let mut positive: Vec<i64> = counts.iter().copied().filter(|c| *c > 0).collect();
    if positive.len() < 2 {
        return false;
    }
    let max_count = *positive.iter().max().unwrap();
    positive.sort_unstable();
    let median = positive[positive.len() / 2];
    max_count >= 12 && median > 0 && max_count as f64 / median as f64 >= 8.0
}

/// The `(lo, hi)` a log axis spans: `display_min` (or 1.0) and a strictly
/// larger `hi`.
fn log_bounds(min_val: f64, max_val: f64) -> (f64, f64) {
    let lo = if min_val > 0.0 { min_val } else { 1.0 };
    let hi = if max_val > lo {
        max_val
    } else {
        lo * (1.0 + 1e-6) + 1e-300
    };
    (lo, hi)
}

/// `_hist_log_spaced_edges(min_val, max_val, bin_count)`.
pub fn hist_log_spaced_edges(min_val: f64, max_val: f64, bin_count: usize) -> Vec<f64> {
    let (lo, hi) = log_bounds(min_val, max_val);
    let (log_lo, log_hi) = (lo.log10(), hi.log10());
    (0..=bin_count)
        .map(|i| {
            py_pow(
                10.0,
                log_lo + (log_hi - log_lo) * i as f64 / bin_count as f64,
            )
        })
        .collect()
}

/// `_hist_bin_index_for_value(value, edges)`.
pub fn hist_bin_index_for_value(value: f64, edges: &[f64]) -> usize {
    let last = edges.len().saturating_sub(2);
    if value <= edges[0] {
        return 0;
    }
    if value >= edges[last + 1] {
        return last;
    }
    for i in 0..=last {
        if value < edges[i + 1] {
            return i;
        }
    }
    last
}

/// `_hist_build_bins`'s dict.
#[derive(Clone, Debug)]
struct BinSpec {
    counts: Vec<i64>,
    edges: Vec<f64>,
    display_min: f64,
    display_max: f64,
    overflow: i64,
    underflow: i64,
    has_overflow_bin: bool,
    has_underflow_bin: bool,
    /// `x_scale == "log"`.
    x_log: bool,
    /// Of a view: the first of the sorted samples in it, and the first after.
    seen: Option<(usize, usize)>,
}

fn linear_edges(lo: f64, step: f64, bins: usize) -> Vec<f64> {
    (0..=bins).map(|i| lo + step * i as f64).collect()
}

/// `_hist_build_bins(values, scale_mode, summary, value_as_time=…)`; `values` sorted.
fn hist_build_bins(
    values: &[f64],
    scale_mode: &str,
    s: &HistSummary,
    value_as_time: bool,
) -> BinSpec {
    if scale_mode == "percentile" {
        let lo = py_min(s.p5, s.p95);
        let hi = lo + hist_positive_span(lo, py_max(s.p5, s.p95), value_as_time);
        let regular_bins = hist_fd_bin_count(values, lo, hi, value_as_time);
        let step = (hi - lo) / regular_bins as f64;
        let edges = linear_edges(lo, step, regular_bins);
        let mut counts = vec![0i64; regular_bins];
        let (mut overflow, mut underflow) = (0i64, 0i64);
        for &v in values {
            if v < lo {
                underflow += 1;
            } else if v > hi {
                overflow += 1;
            } else {
                counts[hist_bin_index_for_value(v, &edges)] += 1;
            }
        }
        return BinSpec {
            counts,
            edges,
            display_min: lo,
            display_max: hi,
            overflow,
            underflow,
            has_overflow_bin: overflow > 0,
            has_underflow_bin: underflow > 0,
            x_log: false,
            seen: None,
        };
    }
    if scale_mode == "log" && s.min > 0.0 {
        let bin_count = 40;
        let edges = hist_log_spaced_edges(s.min, s.max, bin_count);
        let mut counts = vec![0i64; bin_count];
        for &v in values {
            counts[hist_bin_index_for_value(v, &edges)] += 1;
        }
        return BinSpec {
            counts,
            edges,
            display_min: s.min,
            display_max: s.max,
            overflow: 0,
            underflow: 0,
            has_overflow_bin: false,
            has_underflow_bin: false,
            x_log: true,
            seen: None,
        };
    }
    let lo = s.min;
    let span = hist_positive_span(s.min, s.max, value_as_time);
    let hi = lo + span;
    let bin_count = hist_fd_bin_count(values, lo, hi, value_as_time);
    let step = span / bin_count as f64;
    let edges = linear_edges(lo, step, bin_count);
    let mut counts = vec![0i64; bin_count];
    for &v in values {
        counts[hist_bin_index_for_value(v, &edges)] += 1;
    }
    BinSpec {
        counts,
        edges,
        display_min: lo,
        display_max: hi,
        overflow: 0,
        underflow: 0,
        has_overflow_bin: false,
        has_underflow_bin: false,
        x_log: false,
        seen: None,
    }
}

// ---------------------------------------------------------------------------
// Zoom along the value axis (stats.py `_hist_view_*`)
// ---------------------------------------------------------------------------

/// How much a click on a zoom button zooms. A notch of the wheel is 1.15.
pub const ZOOM_CLICK: f64 = 1.5;

/// `_hist_limits(values, value_as_time=…)`; `values` sorted.
fn hist_limits(values: &[f64], value_as_time: bool) -> Limits {
    let (lo, hi) = (values[0], values[values.len() - 1]);
    if lo.abs().max(hi.abs()) < 9_007_199_254_740_992.0 && values.iter().all(|v| v.fract() == 0.0) {
        return Limits { lo, hi: hi + 1.0, narrowest: 10.0, whole: true };
    }
    let hi = lo + hist_positive_span(lo, hi, value_as_time);
    Limits { lo, hi, narrowest: (hi - lo) * 1e-4, whole: false }
}

/// `_hist_nice_step`: 1, 2, 5 or 10 times a power of ten, near `raw`.
fn nice_step(raw: f64) -> f64 {
    let power = py_pow(10.0, raw.log10().floor());
    let part = raw / power;
    let of = match part {
        p if p < 1.5 => 1.0,
        p if p < 3.5 => 2.0,
        p if p < 7.5 => 5.0,
        _ => 10.0,
    };
    of * power
}

/// The multiples of `step` from its `first` to its `last`.
fn multiples(first: f64, last: f64, step: f64) -> impl Iterator<Item = f64> {
    (first as i64..=last as i64).map(move |k| k as f64 * step)
}

/// `_hist_view_bins`: about `bin_count` bins for a view. Their edges are at
/// multiples of a round step, so that they keep their samples while the view
/// moves.
fn hist_view_bins(values: &[f64], (lo, hi): View, log: bool, bin_count: usize, whole: bool) -> BinSpec {
    let mut edges: Vec<f64>;
    if log {
        let (u_lo, u_hi) = (lo.log10(), hi.log10());
        let step = nice_step((u_hi - u_lo) / bin_count as f64);
        edges = multiples((u_lo / step).floor(), (u_hi / step).ceil(), step).map(|u| py_pow(10.0, u)).collect();
        if whole {
            edges.iter_mut().for_each(|e| *e = (*e + 0.5).floor());
            edges.dedup();
            if edges[edges.len() - 1] <= hi.floor() {
                edges.push(hi.floor() + 1.0);
            }
        }
    } else {
        let step = nice_step((hi - lo) / bin_count as f64);
        let step = if whole { py_max(1.0, step) } else { step };
        edges = multiples((lo / step).floor(), (hi / step).ceil(), step).collect();
    }
    let below = |e: f64| values.partition_point(|v| *v < e);
    let up_to = |e: f64| values.partition_point(|v| *v <= e);
    let mut at: Vec<usize> = edges.iter().map(|e| below(*e)).collect();
    if !whole {
        *at.last_mut().unwrap() = up_to(edges[edges.len() - 1]);
    }
    BinSpec {
        counts: at.windows(2).map(|w| (w[1] - w[0]) as i64).collect(),
        edges,
        display_min: lo,
        display_max: hi,
        overflow: 0,
        underflow: 0,
        has_overflow_bin: false,
        has_underflow_bin: false,
        x_log: log,
        seen: Some((below(lo), if whole { below(hi) } else { up_to(hi) })),
    }
}

/// `_hist_view_ticks`: the round values to name on the axis of a view.
fn hist_view_ticks((lo, hi): View, log: bool, whole: bool) -> Vec<f64> {
    if log {
        let (first, last) = (lo.log10().floor() as i64, hi.log10().ceil() as i64);
        for marks in [&[1.0, 2.0, 5.0][..], &[1.0]] {
            let ticks: Vec<f64> = (first..=last)
                .flat_map(|d| marks.iter().map(move |m| m * py_pow(10.0, d as f64)))
                .filter(|v| lo <= *v && *v <= hi)
                .collect();
            if ticks.len() < 3 {
                break;
            }
            if ticks.len() <= 7 || marks.len() == 1 {
                return ticks.iter().copied().step_by(ticks.len().div_ceil(7)).collect();
            }
        }
    }
    let step = nice_step((hi - lo) / 5.0);
    let step = if whole { py_max(1.0, step) } else { step };
    multiples((lo / step).ceil(), (hi / step).floor(), step).collect()
}

/// `_hist_view_decimals`: so many decimals tell the times in `values` from
/// each other.
fn hist_view_decimals(values: &[f64], time_scale: &str) -> usize {
    (1..9)
        .find(|&d| {
            let names: Vec<String> = values.iter().map(|v| format_time(*v, time_scale, d)).collect();
            names.windows(2).all(|w| w[0] != w[1])
        })
        .unwrap_or(9)
}

impl ZoomAxis {
    /// Whether the view has `v`.
    pub fn shows(&self, v: f64) -> bool {
        self.axis.lo <= v && v <= self.axis.hi
    }

    /// `_hist_clamp_view`: the view moved, and if need be cut, to where there
    /// are values.
    fn clamp_view(&self, (lo, hi): View) -> View {
        let (ax, lim) = (&self.axis, &self.limits);
        let (mut a, mut b, first, last) = (ax.to(lo), ax.to(hi), ax.to(lim.lo), ax.to(lim.hi));
        if a < first {
            b += first - a;
            a = first;
        }
        if b > last {
            a -= b - last;
            b = last;
        }
        let near = (b - a) * 1e-9; // what is left of a zoom in and out again
        (if a <= first + near { lim.lo } else { ax.back(a) }, if b >= last - near { lim.hi } else { ax.back(b) })
    }

    /// `_hist_can_zoom`: which way there is to zoom, in and out.
    pub fn can_zoom(&self) -> (bool, bool) {
        let (lo, hi) = self.view.unwrap_or((self.axis.lo, self.axis.hi));
        let wider = match self.view {
            Some(v) => v != (self.limits.lo, self.limits.hi),
            None => self.beside,
        };
        (hi - lo > self.limits.narrowest * (1.0 + 1e-9), wider)
    }

    /// `_hist_zoom_view`: the view after a zoom by `factor` that keeps the
    /// value at the share `at` of the plot's width in its place.
    pub fn zoomed(&self, at: f64, factor: f64) -> Option<View> {
        let (can_in, can_out) = self.can_zoom();
        if factor == 1.0 || !(if factor > 1.0 { can_in } else { can_out }) {
            return self.view;
        }
        let ax = &self.axis;
        let share = |part: f64| part.clamp(0.0, 1.0);
        let x = self.left as f64 + at * self.width;
        let (first, last) = (ax.to(ax.lo), ax.to(ax.hi));
        let value = ax.back(first + share((x - ax.left as f64) / ax.width) * (last - first));
        // Beside the bars for what is below p5 and above p95 the axis has less
        // than all of the width.
        let part = share((x - self.left as f64) / self.width);
        let (lo, hi) = self.view.unwrap_or((ax.lo, ax.hi));
        let span = (ax.to(hi) - ax.to(lo)) / factor;
        let start = ax.to(value) - part * span;
        let (mut lo, mut hi) = (ax.back(start), ax.back(start + span));
        let narrowest = self.limits.narrowest;
        if hi - lo < narrowest {
            lo = py_max(self.limits.lo, value - part * narrowest);
            hi = lo + narrowest;
        }
        let view = self.clamp_view((lo, hi));
        // The usual view ends at the largest value, not at the end of its unit.
        let end = self.limits.hi - f64::from(u8::from(self.limits.whole)) - (hi - lo) * 1e-9;
        if factor < 1.0 && view.0 == self.limits.lo && view.1 >= end {
            return self.apart.then_some((self.limits.lo, self.limits.hi));
        }
        Some(view)
    }

    /// `_hist_pan_view`: `view` moved by `part` of its width.
    pub fn panned(&self, view: View, part: f64) -> View {
        let ax = &self.axis;
        let (a, b) = (ax.to(view.0), ax.to(view.1));
        let by = (part * (b - a)).max(ax.to(self.limits.lo) - a).min(ax.to(self.limits.hi) - b);
        if by == 0.0 {
            return view;
        }
        self.clamp_view((ax.back(a + by), ax.back(b + by)))
    }
}

/// `_hist_slot_layout` → `(slot_count, slot_w, leading, regular_slots, regular_w)`.
fn hist_slot_layout(b: &BinSpec, plot_w: i64) -> (i64, f64, i64, i64, f64) {
    let leading = i64::from(b.has_underflow_bin);
    let regular_slots = b.counts.len() as i64;
    let slot_count = leading + regular_slots + i64::from(b.has_overflow_bin);
    let slot_w = plot_w as f64 / slot_count.max(1) as f64;
    let regular_w = regular_slots as f64 * slot_w;
    (slot_count, slot_w, leading, regular_slots, regular_w)
}

/// `_hist_value_to_x(value, bin_spec, plot_w, margin_left, value_as_time=…)`.
fn hist_value_to_x(
    value: f64,
    b: &BinSpec,
    plot_w: i64,
    margin_left: i64,
    value_as_time: bool,
) -> i64 {
    let (_slot_count, slot_w, leading, regular_slots, regular_w) = hist_slot_layout(b, plot_w);
    let region_left = margin_left + (leading as f64 * slot_w) as i64;
    if b.has_underflow_bin && value < b.display_min {
        return margin_left + (slot_w * 0.5) as i64;
    }
    if b.has_overflow_bin && value > b.display_max {
        let slot = leading + regular_slots;
        return margin_left + (slot as f64 * slot_w + slot_w * 0.5) as i64;
    }
    if b.x_log {
        let (lo, hi) = log_bounds(b.display_min, b.display_max);
        let (log_lo, log_hi) = (lo.log10(), hi.log10());
        let t = (py_max(value, lo).log10() - log_lo) / py_max(1e-9, log_hi - log_lo);
        return region_left + (t * regular_w) as i64;
    }
    let span = if b.seen.is_some() {
        b.display_max - b.display_min
    } else {
        hist_positive_span(b.display_min, b.display_max, value_as_time)
    };
    let t = (value - b.display_min) / span;
    region_left + (t * regular_w) as i64
}

/// `_hist_build_bar_layout` → `(bars, max_count)`.
fn hist_build_bar_layout(
    b: &BinSpec,
    plot_w: i64,
    plot_h: i64,
    margin_left: i64,
    margin_top: i64,
    log_y: bool,
    s: &HistSummary,
) -> (Vec<HistBar>, i64) {
    let slot_count =
        b.counts.len() as i64 + i64::from(b.has_overflow_bin) + i64::from(b.has_underflow_bin);
    let slot_w = plot_w as f64 / slot_count.max(1) as f64;
    let max_count = b
        .counts
        .iter()
        .copied()
        .chain([1, b.overflow, b.underflow])
        .max()
        .unwrap_or(1);
    let count_height = |count: i64| -> i64 {
        if count <= 0 {
            0
        } else if !log_y {
            (count as f64 / max_count as f64 * plot_h as f64) as i64
        } else {
            (((count + 1) as f64).log10() / ((max_count + 1) as f64).log10() * plot_h as f64) as i64
        }
    };
    if b.seen.is_some() {
        let x = |e: f64| hist_value_to_x(py_min(b.display_max, py_max(b.display_min, e)), b, plot_w, margin_left, true);
        let bars = b.counts.iter().zip(b.edges.windows(2)).filter(|(_, e)| e[0] < b.display_max && e[1] > b.display_min).map(|(&count, e)| {
            let (x0, x1) = (x(e[0]), x(e[1]));
            let h = count_height(count);
            HistBar {
                // One that is cut to nothing still shows that it is there.
                x: x0.min(margin_left + plot_w - 1),
                y: margin_top + plot_h - h,
                w: (x1 - x0 - 1).max(1),
                h,
                kind: "regular",
                count,
                edge_lo: e[0],
                edge_hi: e[1],
            }
        });
        return (bars.collect(), max_count);
    }
    let bar_w = ((slot_w as i64) - 1).max(1);
    let mut bars = Vec::with_capacity(slot_count as usize);
    let mut slot = 0i64;
    let mut push = |slot: i64, kind: &'static str, count: i64, lo: f64, hi: f64| {
        let h = count_height(count);
        bars.push(HistBar {
            x: margin_left + (slot as f64 * slot_w) as i64,
            y: margin_top + plot_h - h,
            w: bar_w,
            h,
            kind,
            count,
            edge_lo: lo,
            edge_hi: hi,
        });
    };
    if b.has_underflow_bin {
        push(slot, "underflow", b.underflow, s.min, b.display_min);
        slot += 1;
    }
    for (i, &cnt) in b.counts.iter().enumerate() {
        push(slot, "regular", cnt, b.edges[i], b.edges[i + 1]);
        slot += 1;
    }
    if b.has_overflow_bin {
        push(slot, "overflow", b.overflow, b.display_max, s.max);
    }
    (bars, max_count)
}

/// `_hist_bar_tip_lines(kind, count, edge_lo, edge_hi, n, time_scale,
/// value_as_time=…, decimals=…)`.
pub fn bar_tip_lines(
    bar: &HistBar,
    n: usize,
    time_scale: &str,
    value_as_time: bool,
    decimals: Option<usize>,
) -> (String, String) {
    let line1 = match bar.kind {
        "underflow" => "< p5".to_string(),
        "overflow" => "> p95".to_string(),
        _ => format!(
            "{}–{}",
            format_view_value(bar.edge_lo, time_scale, value_as_time, decimals),
            format_view_value(bar.edge_hi, time_scale, value_as_time, decimals)
        ),
    };
    let pct = if n > 0 {
        py_round(100.0 * bar.count as f64 / n as f64)
    } else {
        0
    };
    (line1, format!("{} of {} ({}%)", bar.count, n, pct))
}

/// `_hist_build_caption(scale_mode, summary, bin_spec, log_y, time_scale,
/// value_as_time=…, decimals=…, samples=…)`.
#[allow(clippy::too_many_arguments)]
fn hist_build_caption(
    scale_mode: &str,
    s: &HistSummary,
    b: &BinSpec,
    log_y: bool,
    time_scale: &str,
    value_as_time: bool,
    decimals: Option<usize>,
    samples: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some((first, end)) = b.seen {
        let fmt = |v: f64| format_view_value(v, time_scale, value_as_time, decimals);
        parts.push(format!("zoomed to {}–{}", fmt(b.display_min), fmt(b.display_max)));
        parts.push(format!("{} of {samples} samples", end - first));
    }
    match scale_mode {
        "percentile" if b.seen.is_none() => {
            parts.push("p5–p95 view".into());
            if b.overflow > 0 {
                parts.push(format!("{} above p95", b.overflow));
            }
            if b.underflow > 0 {
                parts.push(format!("{} below p5", b.underflow));
            }
        }
        "log" => parts.push(
            if value_as_time {
                "log-scaled duration axis"
            } else {
                "log-scaled value axis"
            }
            .into(),
        ),
        _ => parts.push("linear scale".into()),
    }
    if log_y {
        parts.push("log-scaled counts".into());
    }
    let fmt = |v: f64| format_axis_value(v, time_scale, value_as_time);
    parts.push(format!("full range {}–{}", fmt(s.min), fmt(s.max)));
    parts.join(" · ")
}

/// `_hist_build_model(values, time_scale, scale_mode, value_as_time=…,
/// show_variability=…, view=…)`; `scale_mode` is `"auto"`, `"linear"`,
/// `"percentile"` or `"log"` (anything else behaves as `"linear"`).
pub fn build_model(
    values: &[f64],
    time_scale: &str,
    scale_mode: &str,
    value_as_time: bool,
    show_variability: bool,
    view: Option<View>,
) -> Option<HistModel> {
    if values.is_empty() {
        return None;
    }
    let sorted_vals = py_sorted(values);
    let summary = hist_summarize(&sorted_vals, value_as_time)?;
    let n = sorted_vals.len();
    let resolved: &'static str = match scale_mode {
        "auto" => hist_detect_scale_mode(n, &summary),
        "percentile" => "percentile",
        "log" => "log",
        _ => "linear",
    };
    let effective = if resolved == "log" && summary.min <= 0.0 {
        "percentile"
    } else {
        resolved
    };
    let limits = hist_limits(&sorted_vals, value_as_time);
    let b = match view {
        None => hist_build_bins(&sorted_vals, effective, &summary, value_as_time),
        Some(v) => {
            // As many bins as the usual view has.
            let bin_count = match effective {
                "log" => 40,
                "percentile" => hist_fd_bin_count(&sorted_vals, summary.p5, summary.p95, value_as_time),
                _ => hist_fd_bin_count(&sorted_vals, summary.min, summary.max, value_as_time),
            };
            hist_view_bins(&sorted_vals, v, effective == "log", bin_count, limits.whole)
        }
    };
    let bin_decimals = (view.is_some() && value_as_time).then(|| hist_view_decimals(&b.edges, time_scale));
    let (margin_left, margin_right, margin_top, margin_bottom) =
        (MARGIN_LEFT, MARGIN_RIGHT, MARGIN_TOP, MARGIN_BOTTOM);
    let plot_w = MODEL_W - margin_left - margin_right;
    let plot_h = MODEL_H - margin_top - margin_bottom;
    let log_y = {
        let mut c = b.counts.clone();
        c.push(b.overflow);
        c.push(b.underflow);
        hist_should_use_log_y(&c)
    };
    let (bars, max_count) =
        hist_build_bar_layout(&b, plot_w, plot_h, margin_left, margin_top, log_y, &summary);
    let (_sc, sw, leading, regular_slots, regular_w) = hist_slot_layout(&b, plot_w);
    let region_left = margin_left + (leading as f64 * sw) as i64;
    let scale_x = |v: f64| hist_value_to_x(v, &b, plot_w, margin_left, value_as_time);

    let mut x_ticks: Vec<(i64, String)> = Vec::new();
    let ends = (b.display_min, b.display_max);
    let rounds = view.is_some() || (b.x_log && ends.0 < ends.1);
    let ticks = if rounds { hist_view_ticks(view.unwrap_or(ends), b.x_log, limits.whole) } else { vec![] };
    if view.is_some() || ticks.len() > 1 {
        let decimals = value_as_time.then(|| hist_view_decimals(&ticks, time_scale));
        let name = |v: f64| format_view_value(v, time_scale, value_as_time, decimals);
        x_ticks.extend(ticks.iter().map(|&v| (scale_x(v), name(v))));
    } else {
        let vals = [0.0, 1.0, 2.0].map(|fi| {
            if b.x_log {
                let (lo, hi) = (ends.0.log10(), ends.1.log10());
                py_pow(10.0, lo + (hi - lo) * fi / 2.0)
            } else {
                ends.0 + (ends.1 - ends.0) * fi / 2.0
            }
        });
        let apart = value_as_time && vals[0] < vals[1] && vals[1] < vals[2];
        let decimals = apart.then(|| hist_view_decimals(&vals, time_scale));
        for (fi, &val) in vals.iter().enumerate() {
            let part = fi as f64 / 2.0;
            let name = format_view_value(val, time_scale, value_as_time, decimals);
            x_ticks.push((region_left + (part * regular_w) as i64, name));
        }
        if b.has_overflow_bin {
            x_ticks.push((
                margin_left + (((leading + regular_slots) as f64 + 0.5) * sw) as i64,
                ">p95".into(),
            ));
        }
    }

    let mut y_ticks = Vec::with_capacity(5);
    for fi in 0..5 {
        let ratio = 1.0 - fi as f64 / 4.0;
        let (cnt, bar_h) = if log_y {
            let l = ((max_count + 1) as f64).log10();
            let cnt = py_round(py_pow(10.0, l * ratio) - 1.0);
            (cnt, (((cnt + 1) as f64).log10() / l * plot_h as f64) as i64)
        } else {
            let cnt = py_round(max_count as f64 * ratio);
            (
                cnt,
                (cnt as f64 / max_count.max(1) as f64 * plot_h as f64) as i64,
            )
        };
        y_ticks.push((margin_top + plot_h - bar_h, cnt.to_string()));
    }

    let mut cdf_points: Vec<(i64, i64)> = Vec::new();
    if n >= 2 {
        let height = |count: usize| margin_top + plot_h - (count as f64 / n as f64 * plot_h as f64) as i64;
        let sample = |i: usize| (scale_x(sorted_vals[i]), height(i + 1));
        let raw: Vec<(i64, i64)> = match b.seen {
            None => (0..n).map(sample).collect(),
            // From edge to edge; of many samples as many as there is width for.
            Some((first, end)) => {
                let step = (end - first).div_ceil(plot_w as usize).max(1);
                let last = (end > first && (end - 1 - first) % step != 0).then(|| end - 1);
                std::iter::once((margin_left, height(first)))
                    .chain((first..end).step_by(step).chain(last).map(sample))
                    .chain([(margin_left + plot_w, height(end))])
                    .collect()
            }
        };
        for (gx, gy) in raw {
            match cdf_points.last_mut() {
                Some(last) if (last.0 - gx).abs() < 1 => *last = (gx, gy),
                Some(last) if gx < last.0 - 1 => {}
                _ => cdf_points.push((gx, gy)),
            }
        }
        if cdf_points.len() > 90 {
            let step = ((cdf_points.len() as f64 / 80.0).ceil() as usize).max(1);
            let mut sampled: Vec<(i64, i64)> = cdf_points.iter().step_by(step).copied().collect();
            let last = *cdf_points.last().unwrap();
            if *sampled.last().unwrap() != last {
                sampled.push(last);
            }
            cdf_points = sampled;
        }
    }
    let cdf_ticks = [0i64, 50, 100]
        .iter()
        .map(|&p| {
            (
                margin_top + plot_h - (p as f64 / 100.0 * plot_h as f64) as i64,
                format!("{p}%"),
            )
        })
        .collect();

    let refs = [
        (summary.avg, "avg", REF_AVG_COLOR),
        (summary.p5, "p5", REF_P5_COLOR),
        (summary.p50, "p50", REF_P50_COLOR),
        (summary.p95, "p95", REF_P95_COLOR),
    ];
    let ref_lines = refs
        .iter()
        .filter(|r| view.is_none_or(|v| v.0 <= r.0 && r.0 <= v.1))
        .filter_map(|&(val, lbl, color)| {
            let gx = scale_x(val);
            (margin_left <= gx && gx <= margin_left + plot_w).then_some((gx, lbl, color))
        })
        .collect();

    let mut sigma_band = None;
    if show_variability {
        let sigma_lo = py_max(summary.min, summary.avg - summary.stddev);
        let sigma_hi = py_min(summary.max, summary.avg + summary.stddev);
        let x0 = scale_x(sigma_lo);
        let x1 = scale_x(sigma_hi);
        let plot_right = margin_left + plot_w;
        let beside = view.is_some_and(|v| sigma_hi < v.0 || sigma_lo > v.1);
        if x1 >= margin_left && x0 <= plot_right && !beside {
            sigma_band = Some((margin_left.max(x0.min(x1)), plot_right.min(x0.max(x1))));
        }
    }

    let caption = hist_build_caption(effective, &summary, &b, log_y, time_scale, value_as_time, bin_decimals, n);
    Some(HistModel {
        summary,
        effective_mode: effective,
        caption,
        margin_left,
        margin_right,
        margin_top,
        margin_bottom,
        plot_w,
        plot_h,
        n,
        bars,
        x_ticks,
        y_ticks,
        cdf_points,
        cdf_ticks,
        ref_lines,
        sigma_band,
        log_y,
        max_count,
        zoom: ZoomAxis {
            view,
            limits,
            axis: Axis { left: region_left, width: regular_w, lo: b.display_min, hi: b.display_max, log: b.x_log },
            left: margin_left,
            width: plot_w as f64,
            beside: b.has_underflow_bin || b.has_overflow_bin,
            apart: effective == "percentile",
        },
        bin_decimals,
    })
}

// ---------------------------------------------------------------------------
// Scatter plot reference values (`_ScatterWidget.paintEvent`)
// ---------------------------------------------------------------------------

/// The scatter's reference lines (`_ScatterWidget.paintEvent`): nearest-rank
/// p5 / p50 / p95 (`ceil(n·p) − 1`), mean and population σ.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ScatterStats {
    pub p5: f64,
    pub p50: f64,
    pub avg: f64,
    pub stddev: f64,
    pub p95: f64,
}

/// `vals[min(n - 1, math.ceil(n * p) - 1)]`.
fn scatter_rank(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    let k = ((n as f64 * p).ceil() as i64 - 1).max(0) as usize;
    sorted[k.min(n - 1)]
}

/// `ys` in plot (time) order: the mean and σ sum them in that order. An
/// all-integral `ys` is taken as Python ints (time metrics) for the mean —
/// it only matters once the sum passes 2⁵³ (see [`py_mean`]).
pub fn scatter_stats(ys: &[f64]) -> ScatterStats {
    if ys.is_empty() {
        return ScatterStats::default();
    }
    let vals = py_sorted(ys);
    let avg = py_mean(ys, true);
    ScatterStats {
        p5: scatter_rank(&vals, 0.05),
        p50: scatter_rank(&vals, 0.50),
        avg,
        stddev: pop_stddev(ys, avg),
        p95: scatter_rank(&vals, 0.95),
    }
}

/// The scatter's axes (`_ScatterWidget.paintEvent`): Y bounds (`0..max` for
/// time, `_tag_axis_bounds` otherwise), 5 Y labels bottom→top and 3 X labels.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ScatterAxis {
    pub y0: f64,
    pub y1: f64,
    pub ylabels: Vec<String>,
    pub xlabels: Vec<String>,
}

/// `tag_prefs` is `Some` for `tag` plots (`y_as_time == false`); `None`
/// there means the default preferences (`_tag_preferences(None)`).
pub fn scatter_axis(
    xs: &[i64],
    ys: &[f64],
    time_scale: &str,
    y_as_time: bool,
    tag_prefs: Option<&super::misc::TagPrefs>,
) -> ScatterAxis {
    use super::misc::{format_tag_value, tag_axis_bounds, tag_inverse, tag_transform, TagPrefs};
    if xs.is_empty() || ys.is_empty() {
        return ScatterAxis::default();
    }
    let default_prefs;
    let prefs = match tag_prefs {
        Some(p) => p,
        None => {
            default_prefs = TagPrefs::default();
            &default_prefs
        }
    };
    // `_y_axis_bounds`.
    let (y0, y1) = if y_as_time {
        let m = ys[1..].iter().fold(ys[0], |a, &b| py_max(a, b));
        (0.0, if m > 0.0 { m } else { 1.0 })
    } else {
        tag_axis_bounds(ys, prefs)
    };
    let chart = |v: f64| {
        if y_as_time {
            v
        } else {
            tag_transform(v, prefs)
        }
    };
    let inv = |v: f64| if y_as_time { v } else { tag_inverse(v, prefs) };
    let ylabels = (0..5)
        .map(|fi| {
            let val = inv(chart(y0) + (chart(y1) - chart(y0)) * fi as f64 / 4.0);
            if y_as_time {
                format_time(val, time_scale, 1)
            } else {
                format_tag_value(val)
            }
        })
        .collect();
    let x0 = *xs.iter().min().unwrap();
    let x1 = *xs.iter().max().unwrap();
    let xspan = (x1 - x0).max(1);
    // `x0 + span * i / 2`: int product, true division, float add.
    let xticks = [0, 1, 2].map(|fi| x0 as f64 + (xspan * fi) as f64 / 2.0);
    // All samples at one time: there is nothing to tell apart.
    let decimals = if x1 > x0 { hist_view_decimals(&xticks, time_scale) } else { 1 };
    let xlabels = xticks.iter().map(|v| format_time(*v, time_scale, decimals)).collect();
    ScatterAxis {
        y0,
        y1,
        ylabels,
        xlabels,
    }
}

/// The time axis of a view of `_ScatterWidget`.
pub struct TimeAxis {
    pub zoom: ZoomAxis,
    /// The times to name; none in the usual view, which has those of
    /// [`ScatterAxis`].
    pub ticks: Vec<(f64, String)>,
    /// `_ScatterWidget.caption`.
    pub caption: String,
}

/// `_ScatterWidget._model`, `_x_ticks` and `caption` for samples at `xs`.
pub fn time_axis(xs: impl Iterator<Item = i64> + Clone, time_scale: &str, view: Option<View>) -> Option<TimeAxis> {
    let lo = xs.clone().min()? as f64;
    let hi = (xs.clone().max()? as f64).max(lo + 1.0);
    let (a, b) = view.unwrap_or((lo, hi));
    let zoom = ZoomAxis {
        view,
        limits: Limits { lo, hi, narrowest: 10.0, whole: false },
        axis: Axis { left: 0, width: 1.0, lo: a, hi: b, log: false },
        left: 0,
        width: 1.0,
        beside: false,
        apart: false,
    };
    let Some(v) = view else {
        return Some(TimeAxis { zoom, ticks: vec![], caption: "Samples over time".into() });
    };
    let ticks = hist_view_ticks(v, false, true);
    let decimals = hist_view_decimals(&ticks, time_scale);
    let edge = hist_view_decimals(&[a, a + (b - a) / 100.0], time_scale);
    let seen = xs.clone().filter(|x| zoom.shows(*x as f64)).count();
    let caption = format!(
        "zoomed to {}–{} · {seen} of {} samples",
        format_time(a, time_scale, edge),
        format_time(b, time_scale, edge),
        xs.count()
    );
    Some(TimeAxis { zoom, ticks: ticks.iter().map(|t| (*t, format_time(*t, time_scale, decimals))).collect(), caption })
}

/// `_hist_format_axis_value` with the `decimals` of a view.
fn format_view_value(v: f64, time_scale: &str, value_as_time: bool, decimals: Option<usize>) -> String {
    match decimals {
        Some(d) if value_as_time => format_time(v, time_scale, d),
        _ => format_axis_value(v, time_scale, value_as_time),
    }
}

/// `_hist_format_axis_value`: `_format_time(…, decimals=1)` for time axes, or
/// `_format_tag_value` otherwise.
pub fn format_axis_value(v: f64, time_scale: &str, value_as_time: bool) -> String {
    if value_as_time {
        format_time(v, time_scale, 1)
    } else {
        super::misc::format_tag_value(v)
    }
}

#[cfg(test)]
mod tests {
    //! Expected values come from Python (`_hist_build_model`,
    //! `_hist_bar_tip_lines`, `tools/plot_dump.py::scatter_dump`).
    use super::*;

    type Bar = (i64, i64, i64, i64, &'static str, i64, f64, f64);

    fn bar(m: &HistModel, i: usize) -> Bar {
        let b = &m.bars[i];
        (b.x, b.y, b.w, b.h, b.kind, b.count, b.edge_lo, b.edge_hi)
    }

    fn ticks(v: &[(i64, &str)]) -> Vec<(i64, String)> {
        v.iter().map(|(x, s)| (*x, s.to_string())).collect()
    }

    fn refs(m: &HistModel) -> Vec<(i64, &'static str)> {
        m.ref_lines.iter().map(|(x, l, _)| (*x, *l)).collect()
    }

    #[test]
    fn empty_is_none() {
        assert!(build_model(&[], "ns", "auto", true, true, None).is_none());
    }

    #[test]
    fn single_value() {
        let m = build_model(&[5.0], "ns", "auto", true, true, None).unwrap();
        assert_eq!(m.effective_mode, "linear");
        assert_eq!(m.caption, "linear scale · full range 5.0 ns–5.0 ns");
        assert_eq!(
            (m.n, m.plot_w, m.plot_h, m.max_count, m.log_y),
            (1, 720, 176, 1, false)
        );
        assert_eq!(m.bars.len(), 40);
        assert_eq!(bar(&m, 0), (56, 28, 17, 176, "regular", 1, 5.0, 5.025));
        assert_eq!(bar(&m, 39), (758, 204, 17, 0, "regular", 0, 5.975, 6.0));
        assert_eq!(
            m.x_ticks,
            ticks(&[(56, "5.0 ns"), (416, "5.5 ns"), (776, "6.0 ns")])
        );
        assert_eq!(
            m.y_ticks,
            ticks(&[(28, "1"), (28, "1"), (204, "0"), (204, "0"), (204, "0")])
        );
        assert!(m.cdf_points.is_empty());
        assert_eq!(
            m.cdf_ticks,
            ticks(&[(204, "0%"), (116, "50%"), (28, "100%")])
        );
        assert_eq!(
            refs(&m),
            vec![(56, "avg"), (56, "p5"), (56, "p50"), (56, "p95")]
        );
        assert_eq!(m.ref_lines[0].2, 0xCE93D8);
        assert_eq!(m.sigma_band, Some((56, 56)));
    }

    #[test]
    fn all_equal_values() {
        let m = build_model(&[3.0; 6], "us", "auto", true, true, None).unwrap();
        assert_eq!(m.effective_mode, "linear");
        assert_eq!(m.caption, "linear scale · full range 3.0 µs–3.0 µs");
        assert_eq!(m.bars.len(), 12);
        assert_eq!(
            bar(&m, 0),
            (56, 28, 59, 176, "regular", 6, 3.0, 3.0833333333333335)
        );
        assert_eq!(bar(&m, 6).6, 3.5);
        assert_eq!(bar(&m, 7).6, 3.583333333333333);
        assert_eq!(
            m.x_ticks,
            ticks(&[(56, "3.0 µs"), (416, "3.5 µs"), (776, "4.0 µs")])
        );
        assert_eq!(
            m.y_ticks,
            ticks(&[(28, "6"), (87, "4"), (116, "3"), (146, "2"), (204, "0")])
        );
        assert_eq!(m.cdf_points, vec![(56, 28)]);
        assert_eq!((m.summary.avg, m.summary.stddev), (3.0, 0.0));
    }

    #[test]
    fn all_zeros() {
        let m = build_model(&[0.0; 5], "ns", "auto", true, true, None).unwrap();
        assert_eq!(m.effective_mode, "linear");
        assert_eq!(m.caption, "linear scale · full range 0.0 ns–0.0 ns");
        assert_eq!(m.bars.len(), 12);
        assert_eq!(
            bar(&m, 0),
            (56, 28, 59, 176, "regular", 5, 0.0, 0.08333333333333333)
        );
        assert_eq!(bar(&m, 4).7, 0.41666666666666663);
        assert_eq!(
            m.y_ticks,
            ticks(&[(28, "5"), (64, "4"), (134, "2"), (169, "1"), (204, "0")])
        );
        assert_eq!(m.sigma_band, Some((56, 56)));
        // A zero minimum can't be log-scaled: falls back to the p5–p95 view.
        let l = build_model(&[0.0; 5], "ns", "log", true, true, None).unwrap();
        assert_eq!(l.effective_mode, "percentile");
    }

    #[test]
    fn negative_free_form_values() {
        // From 20 samples on there is something above the 95th percentile.
        let mut vals = [-5.0, -3.5, -1.0, 0.0, 2.0].repeat(4);
        vals.push(7.25);
        for mode in ["auto", "log", "percentile"] {
            let m = build_model(&vals, "ns", mode, false, false, None).unwrap();
            assert_eq!(m.effective_mode, "percentile", "{mode}");
            assert_eq!(m.caption, "p5–p95 view · 1 above p95 · full range -5–7.25");
            assert_eq!(
                (m.summary.avg, m.summary.stddev),
                (-1.0833333333333333, 3.062186167917315)
            );
            assert_eq!(
                (m.summary.p5, m.summary.p50, m.summary.p95),
                (-5.0, -1.0, 2.0)
            );
            assert_eq!(m.bars.len(), 13);
            assert_eq!(
                bar(&m, 6),
                (388, 28, 54, 176, "regular", 4, -1.5, -0.9166666666666661)
            );
            assert_eq!(bar(&m, 12), (720, 160, 54, 44, "overflow", 1, 2.0, 7.25));
            assert_eq!(
                m.x_ticks,
                ticks(&[(56, "-5"), (388, "-1.5"), (720, "2"), (748, ">p95")])
            );
            assert_eq!(
                m.cdf_points,
                vec![
                    (56, 171),
                    (198, 137),
                    (435, 104),
                    (530, 70),
                    (720, 37),
                    (748, 28)
                ]
            );
            assert_eq!(
                refs(&m),
                vec![(427, "avg"), (56, "p5"), (435, "p50"), (720, "p95")]
            );
            assert_eq!(m.sigma_band, None);
        }
    }

    #[test]
    fn log_mode_with_zero_minimum_falls_back_to_percentile() {
        let mut vals = [0.0, 0.0, 0.0, 1.0, 2.0, 500.0].repeat(4);
        vals.push(1000.0);
        let m = build_model(&vals, "us", "log", true, true, None).unwrap();
        assert_eq!(m.effective_mode, "percentile");
        assert_eq!(
            m.caption,
            "p5–p95 view · 1 above p95 · full range 0.0 ns–1.0 ms"
        );
        assert_eq!(m.summary.avg, 120.48);
        assert_eq!(m.summary.stddev, 255.90109339352185);
        assert_eq!(m.bars.len(), 81);
        assert_eq!(bar(&m, 0), (56, 28, 7, 176, "regular", 20, 0.0, 6.25));
        assert_eq!(bar(&m, 80), (767, 196, 7, 8, "overflow", 1, 500.0, 1000.0));
        assert_eq!(
            m.x_ticks,
            ticks(&[
                (56, "0.0 ns"),
                (411, "250.0 µs"),
                (767, "500.0 µs"),
                (771, ">p95")
            ])
        );
        assert_eq!(
            m.cdf_points,
            vec![(56, 120), (57, 92), (58, 64), (767, 36), (771, 28)]
        );
        assert_eq!(
            refs(&m),
            vec![(227, "avg"), (56, "p5"), (57, "p50"), (767, "p95")]
        );
        assert_eq!(m.sigma_band, Some((56, 591)));
    }

    #[test]
    fn log_mode() {
        let vals = [
            10.0, 20.0, 40.0, 80.0, 160.0, 320.0, 640.0, 1280.0, 5000.0, 20000.0,
        ];
        let m = build_model(&vals, "ns", "log", true, false, None).unwrap();
        assert_eq!(m.effective_mode, "log");
        assert_eq!(
            m.caption,
            "log-scaled duration axis · full range 10.0 ns–20.0 µs"
        );
        assert_eq!(m.bars.len(), 40);
        assert_eq!(bar(&m, 1).6, 12.092768804359743);
        assert_eq!(bar(&m, 20).6, 447.213595499958);
        assert_eq!(bar(&m, 39).7, 20000.000000000004);
        assert_eq!(
            m.x_ticks,
            ticks(&[
                (56, "10.0 ns"),
                (274, "100.0 ns"),
                (492, "1.0 µs"),
                (710, "10.0 µs")
            ])
        );
        assert_eq!(
            m.cdf_points,
            vec![
                (56, 187),
                (121, 169),
                (187, 152),
                (252, 134),
                (318, 116),
                (384, 99),
                (449, 81),
                (515, 64),
                (644, 46),
                (776, 28)
            ]
        );
        assert_eq!(
            refs(&m),
            vec![(588, "avg"), (56, "p5"), (318, "p50"), (776, "p95")]
        );
    }

    #[test]
    fn tip_lines() {
        let mk = |kind, count, lo, hi| HistBar {
            x: 0,
            y: 0,
            w: 1,
            h: 0,
            kind,
            count,
            edge_lo: lo,
            edge_hi: hi,
        };
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            bar_tip_lines(&mk("regular", 3, 1.5, 12.7), 7, "us", true, None),
            s("1.5 µs–12.7 µs", "3 of 7 (43%)")
        );
        // 12.5 % and 62.5 % round half to even.
        assert_eq!(
            bar_tip_lines(&mk("underflow", 1, 0.0, 1.0), 8, "us", true, None),
            s("< p5", "1 of 8 (12%)")
        );
        assert_eq!(
            bar_tip_lines(&mk("overflow", 5, 0.0, 1.0), 8, "us", true, None),
            s("> p95", "5 of 8 (62%)")
        );
        assert_eq!(
            bar_tip_lines(&mk("regular", 0, 0.0, 1.0), 0, "ns", true, None),
            s("0.0 ns–1.0 ns", "0 of 0 (0%)")
        );
    }

    #[test]
    fn axis_values() {
        assert_eq!(format_axis_value(12.7, "us", true), "12.7 µs");
        assert_eq!(format_axis_value(9.5, "us", true), "9.5 µs");
        assert_eq!(format_axis_value(-0.25, "ns", true), "-0.3 ns");
    }

    fn names(m: &HistModel) -> Vec<&str> {
        m.x_ticks.iter().map(|t| t.1.as_str()).collect()
    }

    /// The same as in BTFViewer/tests/test_histogram_zoom.py.
    #[test]
    fn times_less_than_a_unit_apart_fill_the_axis() {
        let values: Vec<f64> = (0..201).map(|i| 0.3 + f64::from(i) / 400.0).collect(); // interrupt latencies
        for (scale, last) in [("us", "800.0 ns"), ("ms", "800.0 µs")] {
            for mode in ["auto", "linear", "percentile"] {
                let m = build_model(&values, scale, mode, true, false, None).unwrap();
                assert!(m.bars.iter().all(|b| b.count > 0), "{scale} {mode} {:?}", m.bars);
                if mode != "percentile" {
                    assert_eq!(names(&m).last(), Some(&last));
                }
            }
        }
        // Equal ones still get a unit, also when they differ by rounding only.
        for same in [&[0.3; 5][..], &[0.3, 0.30000000000000004]] {
            let m = build_model(same, "us", "linear", true, false, None).unwrap();
            assert_eq!(names(&m), ["300.0 ns", "800.0 ns", "1.3 µs"]);
        }
        assert_eq!(hist_positive_span(5.0, 5.0, true), 1.0);
        assert_eq!(hist_positive_span(5.0, 7.0, true), 2.0);
    }

    #[test]
    fn names_on_the_axis_are_not_cut_to_whole_units() {
        let model = |values: &[f64], scale| build_model(values, scale, "linear", true, false, None).unwrap();
        assert_eq!(names(&model(&[27.0; 3], "ms")), ["27.0 ms", "27.5 ms", "28.0 ms"]);
        assert_eq!(names(&model(&[0.0, 99.0], "us")), ["0.0 ns", "49.5 µs", "99.0 µs"]);
        // As many decimals as tell them apart.
        assert_eq!(names(&model(&[1e6, 1e6 + 100.0], "ns")), ["1.00000 ms", "1.00005 ms", "1.00010 ms"]);
        let caption = model(&[0.3, 19.96], "us").caption;
        assert!(caption.contains("full range 300.0 ns–20.0 µs"), "{caption}");
        let ax = scatter_axis(&[1_613_033, 1_622_905], &[99.0, 5.0], "us", true, None);
        assert_eq!(ax.ylabels, ["0.0 ns", "24.8 µs", "49.5 µs", "74.3 µs", "99.0 µs"]);
        assert_eq!(ax.xlabels, ["1.613 s", "1.618 s", "1.623 s"]);
        assert_eq!(scatter_axis(&[1_613_033], &[5.0], "us", true, None).xlabels, ["1.6 s"; 3]);
    }

    #[test]
    fn exact_int_division() {
        assert_eq!(int_true_div((1i128 << 60) + 1, 3), 3.843071682022823e17);
        assert_eq!(int_true_div(-(1i128 << 55) - 7, 11), -3275345183542179.5);
        assert_eq!(int_true_div((1i128 << 53) + 1, 1), 9007199254740992.0);
        assert_eq!(int_true_div(7, 2), 3.5);
    }

    #[test]
    fn scatter() {
        let xs = [100, 200, 350, 351, 352];
        let ys = [5.0, 1.0, 3.0, 2.0, 4.0];
        let st = scatter_stats(&ys);
        assert_eq!(
            (st.p5, st.p50, st.p95, st.avg, st.stddev),
            (1.0, 3.0, 5.0, 3.0, 1.4142135623730951)
        );
        let ax = scatter_axis(&xs, &ys, "ns", true, None);
        assert_eq!((ax.y0, ax.y1), (0.0, 5.0));
        assert_eq!(
            ax.ylabels,
            ["0.0 ns", "1.3 ns", "2.5 ns", "3.8 ns", "5.0 ns"]
        );
        assert_eq!(ax.xlabels, ["100.0 ns", "226.0 ns", "352.0 ns"]);
        // All-zero durations: y1 = 1.
        let ax = scatter_axis(&[-1, 0], &[0.0, 0.0], "us", true, None);
        assert_eq!((ax.y0, ax.y1), (0.0, 1.0));
        assert_eq!(
            ax.ylabels,
            ["0.0 ns", "250.0 ns", "500.0 ns", "750.0 ns", "1.0 µs"]
        );
        assert_eq!(ax.xlabels, ["-1000.0 ns", "-500.0 ns", "0.0 ns"]);
    }

    /// What the Python and the web viewer show, too:
    /// BTFViewer/tests/test_histogram_zoom.py.
    #[test]
    fn a_zoom_shows_what_the_other_viewers_do() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../BTFViewer/tests/fixtures/histogram-zoom-golden.json");
        let golden: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut seen = 0;
        for case in golden["cases"].as_array().unwrap() {
            let mode = case["mode"].as_str().unwrap();
            let mut values: Vec<f64> = case["values"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            values.sort_by(f64::total_cmp);
            let build = |view| build_model(&values, "ns", mode, false, false, view).unwrap();
            let mut view = None;
            for (step, want) in golden["steps"].as_array().unwrap().iter().zip(case["after"].as_array().unwrap()) {
                let m = build(view);
                let at = step[1].as_f64().unwrap();
                view = match view {
                    _ if step[0] == "zoom" => m.zoom.zoomed(at, step[2].as_f64().unwrap()),
                    Some(v) => Some(m.zoom.panned(v, at)),
                    None => None,
                };
                let m = build(view);
                let what = format!("{} {mode} {step}", case["name"]);
                let edges = |v: &serde_json::Value| v.as_array().map(|v| (v[0].as_f64().unwrap(), v[1].as_f64().unwrap()));
                assert_eq!(view, edges(&want["view"]), "{what}");
                assert_eq!(serde_json::json!(m.zoom.can_zoom()), want["can"], "{what}");
                assert_eq!(serde_json::json!(m.bars.iter().map(|b| b.count).collect::<Vec<_>>()), want["counts"], "{what}");
                assert_eq!(Some(m.bars[0].edge_lo), want["from"].as_f64(), "{what}");
                assert_eq!(Some(m.bars.last().unwrap().edge_hi), want["to"].as_f64(), "{what}");
                seen += 1;
            }
        }
        assert_eq!(seen, 120);
    }

    #[test]
    fn names_on_the_axis_of_a_view_differ() {
        // Times around one second that are some nanoseconds apart.
        let values: Vec<f64> = (0..200).map(|i| 1e9 + f64::from(i) * 7.0).collect();
        let m = build_model(&values, "ns", "linear", true, false, Some((1e9 + 300.0, 1e9 + 420.0))).unwrap();
        let names: Vec<&str> = m.x_ticks.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(names, ["1.00000030 s", "1.00000032 s", "1.00000034 s", "1.00000036 s", "1.00000038 s", "1.00000040 s", "1.00000042 s"]);
        assert!(m.caption.starts_with("zoomed to 1.00000030"), "{}", m.caption);
    }

    /// The same as in BTFViewer/tests/test_histogram_zoom.py and
    /// web/tests/plotTimeAxis.test.js.
    #[test]
    fn samples_over_time_zoom() {
        let xs: Vec<i64> = (0..101).map(|i| 1_000_000_000 + i * 1_000_000).collect();
        let all = time_axis(xs.iter().copied(), "ns", None).unwrap();
        assert_eq!((all.caption.as_str(), all.ticks.len()), ("Samples over time", 0));
        assert_eq!(all.zoom.can_zoom(), (true, false));
        let view = all.zoom.zoomed(0.25, 5.0);
        assert_eq!(view, Some((1_020_000_000.0, 1_040_000_000.0)));
        let part = time_axis(xs.iter().copied(), "ns", view).unwrap();
        assert_eq!(part.caption, "zoomed to 1.0200 s–1.0400 s · 21 of 101 samples");
        let names: Vec<&str> = part.ticks.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(names, ["1.020 s", "1.025 s", "1.030 s", "1.035 s", "1.040 s"]);
        assert_eq!(part.zoom.zoomed(0.25, 0.2), None);
        assert!(time_axis([].into_iter(), "ns", None).is_none());
        // One sample only: nothing to zoom.
        assert_eq!(time_axis([5].into_iter(), "ns", None).unwrap().zoom.can_zoom(), (false, false));
    }

    #[test]
    fn a_zoom_in_and_out_again_ends_the_view() {
        let values = [20.0, 400.0, 90_000.0];
        let build = |view| build_model(&values, "ns", "linear", true, false, view).unwrap();
        let view = build(None).zoom.zoomed(0.5, ZOOM_CLICK);
        assert!(view.is_some_and(|v| (v.1 - v.0 - 89_980.0 / ZOOM_CLICK).abs() < 1e-6));
        assert_eq!(build(view).zoom.zoomed(0.5, 1.0 / ZOOM_CLICK), None);
    }
}
