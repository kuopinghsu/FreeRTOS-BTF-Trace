//! Statistics sections: Task Health, Timeline Anomalies, Worst Events,
//! Critical Path, Recurring Patterns, Period / Jitter, Response Time and
//! Unified Jitter.
//!
//! Ports of `ux_explore.py` (`health_inputs_from_events`,
//! `task_health_scores`, `detect_timeline_anomalies`, `collect_worst_events`,
//! `critical_path_rows`, `recurring_patterns`, `analyze_task_periods`,
//! `analyze_response_times`, `unified_jitter`, `harvest_mutex_holds`,
//! `pair_mutex_waits`, `sparkline` and their private helpers) plus the CSV
//! blocks of `_StatsPanel.write_statistics_csv_report`.
//!
//! Every `pub fn <name>(events, …)` mirrors the Python function of the same
//! name and returns typed rows carrying raw trace-unit values, merge keys and
//! the click-to-jump [`Episode`]s the panel's `_populate_<id>` code uses; the
//! `pub fn <section>(cx)` wrappers feed them exactly the inputs the Statistics
//! panel / CSV writer pass, and `csv_<id>` only formats.
//!
//! Numeric parity notes: Python ≥ 3.12 `sum()` over floats is
//! Neumaier-compensated ([`py_fsum`]); `int / int` is correctly rounded
//! ([`int_div`]); `round(x, n)` on a float rounds the exact binary value
//! half-to-even (Rust `{:.n}` does the same, see [`round_to`]).

use crate::names::NumOrd;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;

use super::common::{commas, ft, is_background_name, py_round, repr, us};
use super::csv::{py_float_repr, Csv};
use super::sched::deadline_limit_ns;
use super::ux::{kind_section, UxEvent};
use super::StatsCtx;
use crate::model::BtfTrace;
use crate::names::{task_display_name, task_merge_key};
use crate::timefmt::{format_time, from_ns};

// ---------------------------------------------------------------------------
// Constants (ux_explore.py)
// ---------------------------------------------------------------------------

pub const PERIOD_MISS_RATIO: f64 = 1.5;
pub const PERIOD_EXTRA_RATIO: f64 = 0.5;
pub const PERIOD_BURST_RATIO: f64 = 0.25;
pub const BURST_WINDOW_NS: i64 = 1_000_000;
pub const CORE_TIME_BINS: usize = 16;

/// Task Health band keys, in column order (`Exec … CPU`).
pub const HEALTH_BAND_KEYS: [&str; 6] = [
    "execution",
    "blocking",
    "period",
    "migration",
    "deadline",
    "cpu",
];

/// Unified Jitter metric keys, in column order.
pub const JITTER_KEYS: [&str; 6] = ["exec", "block", "inter", "response", "dispatch", "wakeup"];

static ISR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)(isr|irq|interrupt)").unwrap());
static LIFECYCLE_NOTE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(create|delete|suspend|resume)\b").unwrap());
const SPARK_BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// `KIND_LABEL.get(kind)`.
pub fn kind_label(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "exec" => "execution",
        "block" => "blocking",
        "inter" => "inter-arrival",
        "migration" => "migration",
        "response" => "response",
        "preempt" => "preemption",
        "isr" => "ISR",
        "idle" => "idle",
        "cpu" => "CPU",
        "deadline" => "deadline",
        "crit_path" => "critical path",
        "pattern" => "pattern",
        "jitter" => "jitter",
        "mutex_block" => "mutex blocking",
        _ => return None,
    })
}

/// `KIND_LABEL.get(kind, kind)`.
pub fn kind_label_or(kind: &str) -> &str {
    kind_label(kind).unwrap_or(kind)
}

/// `HEALTH_MARK[band]`.
pub fn health_mark(band: &str) -> &'static str {
    match band {
        "ok" => "✓",
        "warn" => "⚠",
        "fail" => "❌",
        _ => "",
    }
}

/// `HEALTH_BAND_SECTION[band_key]` (section a Task Health cell opens).
pub fn health_band_section(band_key: &str) -> &'static str {
    match band_key {
        "execution" => "exec",
        "blocking" => "block",
        "period" => "period",
        "migration" => "migrations",
        "deadline" => "deadline",
        "cpu" => "tasks",
        _ => "task_health",
    }
}

// ---------------------------------------------------------------------------
// Numeric helpers (Python semantics)
// ---------------------------------------------------------------------------

/// Python `sum(floats)` — CPython ≥ 3.12 uses Neumaier compensation.
pub fn py_fsum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let mut it = it.into_iter();
    let Some(first) = it.next() else { return 0.0 };
    let mut s = 0.0 + first;
    let mut c = 0.0f64;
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

/// Python `a / b` on ints (correctly rounded true division).
pub fn int_div(a: i128, b: i128) -> f64 {
    if b == 0 {
        return f64::NAN;
    }
    let neg = (a < 0) != (b < 0);
    let (ua, ub) = (a.unsigned_abs(), b.unsigned_abs());
    const LIM: u128 = 1 << 53;
    let r = if ua <= LIM && ub <= LIM {
        ua as f64 / ub as f64
    } else {
        div_round_u128(ua, ub)
    };
    if neg {
        -r
    } else {
        r
    }
}

fn div_round_u128(a: u128, b: u128) -> f64 {
    if a == 0 {
        return 0.0;
    }
    let la = 128 - a.leading_zeros() as i32;
    let lb = 128 - b.leading_zeros() as i32;
    // Scale so the integer quotient carries 55..=56 significant bits.
    let s = 55 - (la - lb);
    let (q, rem) = if s >= 0 {
        if la + s > 127 {
            // Out of range for this helper; fall back (never hit for stats sums).
            return a as f64 / b as f64;
        }
        let n = a << s;
        (n / b, n % b)
    } else {
        let sh = -s;
        if lb + sh > 127 {
            return a as f64 / b as f64;
        }
        let d = b << sh;
        (a / d, a % d)
    };
    let qb = 128 - q.leading_zeros() as i32;
    let extra = qb - 53;
    let mut m = q >> extra;
    let low = q & ((1u128 << extra) - 1);
    let half = 1u128 << (extra - 1);
    if low > half || (low == half && (rem != 0 || m & 1 == 1)) {
        m += 1;
    }
    (m as f64) * 2f64.powi(extra - s)
}

/// Python `round(x, nd)` on a float (exact value, ties to even).
pub fn round_to(x: f64, nd: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.nd$}").parse().unwrap_or(x)
}

/// `percentile_index(n, p)` (nearest rank).
pub fn percentile_index(n: usize, p: f64) -> usize {
    if n == 0 {
        return 0;
    }
    let pp = p.clamp(0.0, 1.0);
    let k = ((n as f64) * pp).ceil() as i64 - 1;
    (k.max(0) as usize).min(n - 1)
}

fn int_sum(v: &[i64]) -> i128 {
    v.iter().map(|&x| x as i128).sum()
}

/// (mean, population sigma, p99) of float samples the way
/// `detect_timeline_anomalies` computes them (sorted, compensated sums).
fn tail_stats(durs: &[f64]) -> (f64, f64, f64) {
    let mut vals = durs.to_vec();
    vals.sort_by(|a, b| a.num_cmp(b));
    let n = vals.len() as f64;
    let mean = py_fsum(vals.iter().copied()) / n;
    let var = py_fsum(vals.iter().map(|v| (v - mean) * (v - mean))) / n;
    (mean, var.sqrt(), vals[percentile_index(vals.len(), 0.99)])
}

/// Python `f"{x:g}"`.
fn py_g(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let e = format!("{x:.5e}");
    let (m, ex) = e.split_once('e').unwrap();
    let exp: i32 = ex.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        let dec = (5 - exp).max(0) as usize;
        strip(&format!("{x:.dec$}"))
    } else {
        format!(
            "{}e{}{:02}",
            strip(m),
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

/// `format_burst_window_ns`.
pub fn format_burst_window_ns(window_ns: i64) -> String {
    let ns = window_ns;
    if ns <= 0 {
        return "0 ns".into();
    }
    if ns % 1_000_000_000 == 0 {
        return format!("{} s", ns / 1_000_000_000);
    }
    if ns % 1_000_000 == 0 {
        return format!("{} ms", ns / 1_000_000);
    }
    if ns % 1_000 == 0 {
        return format!("{} µs", ns / 1_000);
    }
    if ns >= 1_000_000 {
        return format!("{} ms", py_g(ns as f64 / 1_000_000.0));
    }
    if ns >= 1_000 {
        return format!("{} µs", py_g(ns as f64 / 1_000.0));
    }
    format!("{ns} ns")
}

/// `format_burst_reason`.
pub fn format_burst_reason(count: usize, label: &str, window_ns: i64) -> String {
    let stem = label.replace(" burst", "");
    let stem = stem.trim();
    let stem = if stem.is_empty() { "event" } else { stem };
    format!(
        "{} {stem}s within {}",
        commas(count as i64),
        format_burst_window_ns(window_ns)
    )
}

/// `sparkline(values, width)` — compact unicode bars for a chronological series.
pub fn sparkline(values: &[i64], width: usize) -> String {
    let mut vals: Vec<i64> = values.iter().copied().filter(|&v| v >= 0).collect();
    if vals.is_empty() {
        return String::new();
    }
    let width = if width == 0 { 16 } else { width }.clamp(4, 24);
    if vals.len() > width {
        let step = int_div(vals.len() as i128, width as i128);
        let mut buckets = Vec::with_capacity(width);
        for i in 0..width {
            let lo = (i as f64 * step) as usize;
            let hi = (lo + 1).max(((i + 1) as f64 * step) as usize);
            let chunk = &vals[lo.min(vals.len())..hi.min(vals.len())];
            buckets.push(if chunk.is_empty() {
                0
            } else {
                int_div(int_sum(chunk), chunk.len() as i128) as i64
            });
        }
        vals = buckets;
    }
    let lo_v = *vals.iter().min().unwrap();
    let hi_v = *vals.iter().max().unwrap();
    let span = hi_v - lo_v;
    if span <= 0 {
        return SPARK_BARS[0].to_string().repeat(vals.len());
    }
    vals.iter()
        .map(|&v| {
            SPARK_BARS[(int_div((v - lo_v) as i128 * 7, span as i128) as i64).min(7) as usize]
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Episodes
// ---------------------------------------------------------------------------

/// A heuristic mutex wait (`pair_mutex_waits` dict): the next distinct
/// acquirer of a mutex waited out the previous hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MutexWait {
    pub waiter: String,
    pub waiter_mk: String,
    pub owner: String,
    pub owner_mk: String,
    pub object: String,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
    pub jump_ns: i64,
}

/// One mutex hold (`harvest_mutex_holds` dict).
#[derive(Clone, Debug, PartialEq)]
pub struct MutexHold {
    pub object: String,
    pub holder: String,
    pub holder_mk: String,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
}

/// A timeline episode row (the Python event dict, possibly enriched):
/// harvested exec / block / inter / migration episodes, heuristic
/// `response` windows, and synthetic anomaly items (`isr`, `cpu`, `idle`,
/// `mutex_block`, `deadline`). `start`/`stop`/`jump_ns` are trace-native
/// units; the panel navigates with `_navigate_ux_event` semantics
/// (zoom to `start..max(stop, start+1)`, jump to `jump_ns or start`, open
/// `section`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Episode {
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
    /// `response` windows: on-CPU part and off-CPU wait part.
    pub exec_ns: Option<i64>,
    pub wait_ns: Option<i64>,
    /// `mutex_block` anomalies: the underlying wait (owner, object…).
    pub mutex: Option<Box<MutexWait>>,
}

impl From<&UxEvent> for Episode {
    fn from(e: &UxEvent) -> Self {
        Episode {
            kind: e.kind,
            task: e.task.clone(),
            mk: e.mk.clone(),
            start: e.start,
            stop: e.stop,
            duration: e.duration,
            jump_ns: e.jump_ns,
            core: e.core.clone(),
            section: e.section,
            reason: e.reason.clone(),
            ..Default::default()
        }
    }
}

/// `str(ev.get("mk") or ev.get("task") or "")`
fn mk_or_task(e: &UxEvent) -> &str {
    if !e.mk.is_empty() {
        &e.mk
    } else {
        &e.task
    }
}

/// `str(ev.get("task") or ev.get("mk") or "")`
fn task_or_mk(e: &UxEvent) -> &str {
    if !e.task.is_empty() {
        &e.task
    } else {
        &e.mk
    }
}

/// Internal heuristic response window (borrowing the exec slice's strings).
#[derive(Clone, Copy, Debug)]
struct Resp<'a> {
    task: &'a str,
    mk: &'a str,
    core: &'a str,
    start: i64,
    stop: i64,
    duration: i64,
    exec_ns: i64,
    wait_ns: i64,
}

impl Resp<'_> {
    fn episode(&self) -> Episode {
        Episode {
            kind: "response",
            task: self.task.to_string(),
            mk: self.mk.to_string(),
            start: self.start,
            stop: self.stop,
            duration: self.duration,
            jump_ns: self.start,
            core: self.core.to_string(),
            section: "response",
            reason: String::new(),
            exec_ns: Some(self.exec_ns),
            wait_ns: Some(self.wait_ns),
            mutex: None,
        }
    }
}

/// Borrowed view over either a harvested episode or a response window.
#[derive(Clone, Copy)]
enum Ev<'r> {
    U(&'r UxEvent),
    R(&'r Resp<'r>),
}

impl<'r> Ev<'r> {
    fn kind(&self) -> &'static str {
        match self {
            Ev::U(e) => e.kind,
            Ev::R(_) => "response",
        }
    }
    fn start(&self) -> i64 {
        match self {
            Ev::U(e) => e.start,
            Ev::R(r) => r.start,
        }
    }
    fn duration(&self) -> i64 {
        match self {
            Ev::U(e) => e.duration,
            Ev::R(r) => r.duration,
        }
    }
    fn task_or_mk(&self) -> &'r str {
        match self {
            Ev::U(e) => task_or_mk(e),
            Ev::R(r) => {
                if !r.task.is_empty() {
                    r.task
                } else {
                    r.mk
                }
            }
        }
    }
    fn episode(&self) -> Episode {
        match self {
            Ev::U(e) => Episode::from(*e),
            Ev::R(r) => r.episode(),
        }
    }
}

type SeenKey = (&'static str, i64, String);

/// `_add` of `detect_timeline_anomalies`: dedupe on (kind, start, task|mk),
/// stamp reason + `KIND_SECTION[kind]`.
#[derive(Default)]
struct Flagger {
    flagged: Vec<Episode>,
    seen: HashSet<SeenKey>,
}

impl Flagger {
    fn add_ev(&mut self, ev: Ev, reason: String) {
        if self
            .seen
            .insert((ev.kind(), ev.start(), ev.task_or_mk().to_string()))
        {
            let mut item = ev.episode();
            item.reason = reason;
            item.section = kind_section(item.kind);
            self.flagged.push(item);
        }
    }
    fn add_ep(&mut self, mut item: Episode, reason: String) {
        let who = if item.task.is_empty() {
            item.mk.clone()
        } else {
            item.task.clone()
        };
        if self.seen.insert((item.kind, item.start, who)) {
            item.reason = reason;
            item.section = kind_section(item.kind);
            self.flagged.push(item);
        }
    }
}

// ---------------------------------------------------------------------------
// Response times
// ---------------------------------------------------------------------------

struct RespImpl<'a> {
    events: Vec<Resp<'a>>,
    /// (mk, task, range into `events`) per task, in first-seen order.
    groups: Vec<(&'a str, &'a str, usize, usize)>,
}

fn response_impl(events: &[UxEvent]) -> RespImpl<'_> {
    let mut by_mk: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    for e in events {
        if e.kind != "exec" {
            continue;
        }
        let mk = mk_or_task(e);
        if !mk.is_empty() {
            by_mk.entry(mk).or_default().push(e);
        }
    }
    let mut out = RespImpl {
        events: Vec::new(),
        groups: Vec::new(),
    };
    for (mk, mut group) in by_mk {
        group.sort_by_key(|e| e.start);
        let task: &str = if !group[0].task.is_empty() {
            &group[0].task
        } else {
            mk
        };
        let from = out.events.len();
        for i in 0..group.len() {
            let ev = group[i];
            let ready = if i == 0 {
                ev.start
            } else {
                let p = group[i - 1];
                if p.stop != 0 {
                    p.stop
                } else {
                    p.start
                }
            };
            let complete = if ev.stop != 0 { ev.stop } else { ev.start };
            let dur = (complete - ready).max(0);
            if dur <= 0 {
                continue;
            }
            out.events.push(Resp {
                task,
                mk,
                core: &ev.core,
                start: ready,
                stop: complete,
                duration: dur,
                exec_ns: ev.duration,
                wait_ns: (dur - ev.duration).max(0),
            });
        }
        out.groups.push((mk, task, from, out.events.len()));
    }
    out
}

/// `_duration_stats` summary (trace-native units; `cv` already rounded to 4).
#[derive(Clone, Debug, PartialEq)]
pub struct DurationStats {
    pub n: usize,
    pub min_ns: i64,
    pub avg_ns: i64,
    pub max_ns: i64,
    pub p50_ns: i64,
    pub p90_ns: i64,
    pub p95_ns: i64,
    pub p99_ns: i64,
    pub p999_ns: i64,
    pub jitter_ns: i64,
    pub std_ns: i64,
    pub cv: f64,
}

/// `_duration_stats(samples)` (positive samples only; `None` when empty).
pub fn duration_stats(samples: &[i64]) -> Option<DurationStats> {
    let mut v: Vec<i64> = samples.iter().copied().filter(|&s| s > 0).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    let n = v.len();
    let mean = int_div(int_sum(&v), n as i128);
    let var = py_fsum(v.iter().map(|&x| {
        let d = x as f64 - mean;
        d * d
    })) / n as f64;
    let std = var.sqrt();
    let p = |q: f64| v[percentile_index(n, q)];
    Some(DurationStats {
        n,
        min_ns: v[0],
        avg_ns: py_round(mean),
        max_ns: v[n - 1],
        p50_ns: p(0.50),
        p90_ns: p(0.90),
        p95_ns: p(0.95),
        p99_ns: p(0.99),
        p999_ns: p(0.999),
        jitter_ns: v[n - 1] - v[0],
        std_ns: py_round(std),
        cv: round_to(if mean != 0.0 { std / mean } else { 0.0 }, 4),
    })
}

/// One Response Time row (`analyze_response_times(...)["rows"]` item).
/// The `*_ev` episodes are the click targets of the panel columns
/// (Min → `min_ev`, Max → `max_ev`, p50 … p99.9, others → `worst_ev`).
#[derive(Clone, Debug, PartialEq)]
pub struct ResponseRow {
    pub task: String,
    pub mk: String,
    pub stats: DurationStats,
    pub worst_ev: Episode,
    pub min_ev: Episode,
    pub max_ev: Episode,
    pub p50_ev: Episode,
    pub p90_ev: Episode,
    pub p95_ev: Episode,
    pub p99_ev: Episode,
    pub p999_ev: Episode,
}

/// `analyze_response_times(events)` result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResponseAnalysis {
    /// Per-task rows sorted by (p99 desc, task).
    pub rows: Vec<ResponseRow>,
    /// Every heuristic response window (kind `response`), task by task.
    pub events: Vec<Episode>,
}

/// `analyze_response_times(events)`: heuristic ready→completion windows
/// (previous slice end → this slice end; first slice = its own duration).
pub fn analyze_response_times(events: &[UxEvent]) -> ResponseAnalysis {
    let ri = response_impl(events);
    let mut rows = Vec::new();
    for &(mk, task, from, to) in &ri.groups {
        let slice = &ri.events[from..to];
        let samples: Vec<i64> = slice.iter().map(|r| r.duration).collect();
        let Some(stats) = duration_stats(&samples) else {
            continue;
        };
        let mut worst = &slice[0];
        for r in slice {
            if r.duration > worst.duration {
                worst = r;
            }
        }
        let ev_for = |target: i64| -> Episode {
            slice
                .iter()
                .find(|r| r.duration == target)
                .unwrap_or(worst)
                .episode()
        };
        rows.push(ResponseRow {
            task: task.to_string(),
            mk: mk.to_string(),
            worst_ev: worst.episode(),
            min_ev: ev_for(stats.min_ns),
            max_ev: ev_for(stats.max_ns),
            p50_ev: ev_for(stats.p50_ns),
            p90_ev: ev_for(stats.p90_ns),
            p95_ev: ev_for(stats.p95_ns),
            p99_ev: ev_for(stats.p99_ns),
            p999_ev: ev_for(stats.p999_ns),
            stats,
        });
    }
    rows.sort_by(|a, b| {
        b.stats
            .p99_ns
            .cmp(&a.stats.p99_ns)
            .then_with(|| a.task.cmp(&b.task))
    });
    ResponseAnalysis {
        rows,
        events: ri.events.iter().map(|r| r.episode()).collect(),
    }
}

// ---------------------------------------------------------------------------
// Mutex holds / waits
// ---------------------------------------------------------------------------

/// `harvest_mutex_holds(trace, lo, hi)`.
pub fn harvest_mutex_holds(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<MutexHold> {
    let mut out = Vec::new();
    for obj in t.sync_objects.values() {
        if obj.kind.to_lowercase() != "mutex" {
            continue;
        }
        for h in &obj.holds {
            let (start, stop) = (h.start_ns, h.stop_ns);
            if stop <= start {
                continue;
            }
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if stop < lo || start > hi {
                    continue;
                }
            }
            out.push(MutexHold {
                object: obj.key.clone(),
                holder: h.holder_label.clone(),
                holder_mk: h.holder_mk.clone().unwrap_or_default(),
                start,
                stop,
                duration: stop - start,
            });
        }
    }
    out
}

/// `pair_mutex_waits(holds, slack_ns)`.
pub fn pair_mutex_waits(holds: &[MutexHold], slack: i64) -> Vec<MutexWait> {
    let mut by_obj: IndexMap<&str, Vec<&MutexHold>> = IndexMap::new();
    for h in holds {
        by_obj.entry(h.object.as_str()).or_default().push(h);
    }
    let slack = slack.max(0);
    let mut waits = Vec::new();
    for (obj, mut group) in by_obj {
        group.sort_by_key(|h| h.start);
        for i in 1..group.len() {
            let (prev, nxt) = (group[i - 1], group[i]);
            let (o_mk, w_mk) = (&prev.holder_mk, &nxt.holder_mk);
            if o_mk.is_empty() || w_mk.is_empty() || o_mk == w_mk {
                continue;
            }
            let gap = nxt.start - prev.stop;
            if gap < -1 || gap > slack {
                continue;
            }
            waits.push(MutexWait {
                waiter: if nxt.holder.is_empty() {
                    w_mk.clone()
                } else {
                    nxt.holder.clone()
                },
                waiter_mk: w_mk.clone(),
                owner: if prev.holder.is_empty() {
                    o_mk.clone()
                } else {
                    prev.holder.clone()
                },
                owner_mk: o_mk.clone(),
                object: obj.to_string(),
                start: prev.start,
                stop: prev.stop,
                duration: (prev.stop - prev.start).max(1),
                jump_ns: prev.start,
            });
        }
    }
    waits
}

// ---------------------------------------------------------------------------
// Timeline anomalies
// ---------------------------------------------------------------------------

/// `_kind_bursts` / `_migration_bursts` window scan over a start-sorted group.
fn bursts_in(group: &[&UxEvent], min_count: usize, label: &str, time_scale: &str) -> Vec<Episode> {
    let mut out = Vec::new();
    if group.len() < min_count {
        return out;
    }
    let n = group.len();
    let w = from_ns(BURST_WINDOW_NS as f64, time_scale);
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && (group[j + 1].start as f64 - group[i].start as f64) <= w {
            j += 1;
        }
        let count = j - i + 1;
        if count >= min_count {
            let (first, last) = (group[i], group[j]);
            let mut item = Episode::from(last);
            item.start = first.start;
            item.stop = if last.stop != 0 {
                last.stop
            } else {
                last.start
            };
            item.duration = (item.stop - item.start).max(count as i64);
            item.reason = format_burst_reason(count, label, BURST_WINDOW_NS);
            out.push(item);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn kind_bursts(
    events: &[&UxEvent],
    kind: &str,
    min_count: usize,
    label: &str,
    time_scale: &str,
) -> Vec<Episode> {
    let mut group: Vec<&UxEvent> = events.iter().copied().filter(|e| e.kind == kind).collect();
    group.sort_by_key(|e| e.start);
    bursts_in(&group, min_count, label, time_scale)
}

fn migration_bursts(events: &[UxEvent], time_scale: &str) -> Vec<Episode> {
    let mut by_mk: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    for e in events {
        if e.kind == "migration" {
            by_mk.entry(mk_or_task(e)).or_default().push(e);
        }
    }
    let mut out = Vec::new();
    for (_, mut group) in by_mk {
        group.sort_by_key(|e| e.start);
        if group.len() < 3 {
            continue;
        }
        out.extend(bursts_in(&group, 3, "migration", time_scale));
    }
    out
}

/// `core_busy_anomalies(cpu_slices, lo, hi)` over `core_util_over_time(cpu_slices, bins=16)`.
fn core_busy_anomalies(events: &[UxEvent], range: Option<(i64, i64)>) -> Vec<Episode> {
    let execs: Vec<&UxEvent> = events.iter().filter(|e| e.kind == "exec").collect();
    if execs.is_empty() {
        return Vec::new();
    }
    let (t0, mut t1) = range
        .unwrap_or_else(|| (execs.iter().map(|e| e.start).min().unwrap(), execs.iter().map(|e| e.stop).max().unwrap()));
    if t1 <= t0 {
        t1 = t0 + 1;
    }
    let n = CORE_TIME_BINS.clamp(4, 32);
    let width = int_div((t1 - t0) as i128, n as i128).max(1.0);
    let t0f = t0 as f64;
    let mut busy: IndexMap<&str, Vec<f64>> = IndexMap::new();
    for e in &execs {
        let core = e.core.as_str();
        if core.is_empty() {
            continue;
        }
        let cells = busy.entry(core).or_insert_with(|| vec![0.0; n]);
        let mut a = e.start;
        let mut b = if e.stop != 0 { e.stop } else { a };
        if b <= t0 || a >= t1 {
            continue;
        }
        a = a.max(t0);
        b = b.min(t1);
        let i0 = (((a - t0) as f64 / width) as i64).max(0).min(n as i64 - 1) as usize;
        let i1 = (((b - 1 - t0) as f64 / width) as i64)
            .max(0)
            .min(n as i64 - 1) as usize;
        for (i, cell) in cells.iter_mut().enumerate().take(i1 + 1).skip(i0) {
            let blo = t0f + i as f64 * width;
            let bhi = t0f + (i + 1) as f64 * width;
            let v = (b as f64).min(bhi) - (a as f64).max(blo);
            *cell += v.max(0.0);
        }
    }
    let mut out = Vec::new();
    for i in 0..n {
        let start = (t0f + i as f64 * width) as i64;
        let stop = (t0f + (i + 1) as f64 * width) as i64;
        let mut peak = 0.0f64;
        let mut peak_core = "";
        for (c, cells) in &busy {
            let pct = 100.0 * cells[i] / width;
            if pct > peak {
                peak = pct;
                peak_core = c;
            }
        }
        let peak_pct = round_to(peak, 1);
        if peak_pct < 90.0 {
            continue;
        }
        out.push(Episode {
            kind: "cpu",
            task: if peak_core.is_empty() {
                "CPU".into()
            } else {
                peak_core.to_string()
            },
            mk: peak_core.to_string(),
            start,
            stop,
            duration: stop - start,
            jump_ns: start,
            core: peak_core.to_string(),
            section: "cores",
            reason: format!(
                "CPU {peak_core} utilization spike {}%",
                py_float_repr(peak_pct)
            ),
            ..Default::default()
        });
    }
    out
}

/// `idle_gap_anomalies(events)`.
fn idle_gap_anomalies(events: &[UxEvent]) -> Vec<Episode> {
    let mut by_core: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    for e in events {
        if e.kind == "exec" && !e.core.is_empty() {
            by_core.entry(e.core.as_str()).or_default().push(e);
        }
    }
    let mut out = Vec::new();
    for (core, mut group) in by_core {
        group.sort_by_key(|e| e.start);
        let mut gaps: Vec<(i64, i64, i64)> = Vec::new();
        for i in 1..group.len() {
            let gap = group[i].start - group[i - 1].stop;
            if gap > 0 {
                gaps.push((gap, group[i - 1].stop, group[i].start));
            }
        }
        if gaps.len() < 4 {
            continue;
        }
        let vals: Vec<i64> = gaps.iter().map(|g| g.0).collect();
        let mean = int_div(int_sum(&vals), vals.len() as i128);
        let var = py_fsum(vals.iter().map(|&v| {
            let d = v as f64 - mean;
            d * d
        })) / vals.len() as f64;
        let sigma = var.sqrt();
        let thresh = if sigma > 0.0 {
            mean + 3.0 * sigma
        } else {
            *vals.iter().max().unwrap() as f64
        };
        for &(gap, start, stop) in &gaps {
            if gap as f64 > thresh && gap as f64 >= mean {
                out.push(Episode {
                    kind: "idle",
                    task: core.to_string(),
                    mk: core.to_string(),
                    start,
                    stop,
                    duration: gap,
                    jump_ns: start,
                    core: core.to_string(),
                    section: "cores",
                    reason: format!("unusual idle on {core}"),
                    ..Default::default()
                });
            }
        }
    }
    out
}

fn mutex_item(w: &MutexWait, reason_obj: &str) -> (Episode, String) {
    let item = Episode {
        kind: "mutex_block",
        task: w.waiter.clone(),
        mk: w.waiter_mk.clone(),
        start: w.start,
        stop: w.stop,
        duration: w.duration,
        jump_ns: w.jump_ns,
        core: String::new(),
        section: "wait_owner",
        reason: String::new(),
        mutex: Some(Box::new(w.clone())),
        ..Default::default()
    };
    let obj = if reason_obj.is_empty() {
        "mutex"
    } else {
        reason_obj
    };
    (item, format!("mutex wait spike on {obj}"))
}

/// `_deadline_misses`: the responses (merge key, task, duration) over their
/// task's deadline, as (index, limit). Settings store deadlines in
/// nanoseconds; durations and the limits given here are in trace units.
pub fn deadline_misses<'a>(
    responses: impl Iterator<Item = (&'a str, &'a str, i64)>,
    deadlines: &IndexMap<String, i64>,
    time_scale: &str,
) -> Vec<(usize, f64)> {
    let mut out = vec![];
    if deadlines.is_empty() {
        return out;
    }
    let mut limits: HashMap<&str, Option<f64>> = HashMap::new();
    for (i, (mk, task, duration)) in responses.enumerate() {
        let limit = limits.entry(mk).or_insert_with(|| deadline_limit_ns(deadlines, mk, task).map(|ns| from_ns(ns as f64, time_scale)));
        if let Some(limit) = limit.filter(|l| duration as f64 > *l) {
            out.push((i, limit));
        }
    }
    out
}

/// `detect_timeline_anomalies(events, limit, mutex_waits, deadlines, time_scale)`:
/// long tails (mean+3σ or ≥ p99 per kind × task), longest exec/block,
/// migration / preemption / wakeup / ISR bursts, response tails, mutex
/// wait spikes, deadline misses (`deadlines`: mk or task → limit in ns;
/// `time_scale` is the unit of the event times), CPU utilization spikes
/// and unusual idle gaps — sorted by (duration desc, start). The first `limit`
/// are returned (40 at most), with `None` all of them.
/// `cpu_slices` (`ux::harvest_cpu_slices`) and `range` are for the CPU spikes.
pub fn detect_timeline_anomalies(
    events: &[UxEvent],
    limit: Option<usize>,
    mutex_waits: &[MutexWait],
    deadlines: &IndexMap<String, i64>,
    time_scale: &str,
    cpu_slices: &[UxEvent],
    range: Option<(i64, i64)>,
) -> Vec<Episode> {
    let mut fl = Flagger::default();

    let mut by_group: IndexMap<(&'static str, &str), Vec<&UxEvent>> = IndexMap::new();
    for e in events {
        if matches!(e.kind, "exec" | "block" | "inter") {
            by_group.entry((e.kind, task_or_mk(e))).or_default().push(e);
        }
    }
    for ((kind, task), group) in &by_group {
        if group.len() < 4 {
            continue;
        }
        let durs: Vec<f64> = group.iter().map(|e| e.duration as f64).collect();
        let (mean, sigma, p99) = tail_stats(&durs);
        let thresh = if sigma > 0.0 { mean + 3.0 * sigma } else { p99 };
        let label = kind_label_or(kind);
        let who = if task.is_empty() { "task" } else { task };
        for e in group {
            let dur = e.duration as f64;
            if dur <= 0.0 {
                continue;
            }
            if sigma > 0.0 && dur > thresh {
                fl.add_ev(Ev::U(e), format!("{label} > mean+3σ for {who}"));
            } else if dur >= p99 && dur >= mean {
                fl.add_ev(Ev::U(e), format!("{label} ≥ p99 for {who}"));
            }
        }
    }

    for kind in ["exec", "block"] {
        let mut best: Option<&UxEvent> = None;
        for e in events.iter().filter(|e| e.kind == kind) {
            if best.is_none_or(|b| e.duration > b.duration) {
                best = Some(e);
            }
        }
        if let Some(b) = best {
            if b.duration > 0 {
                fl.add_ev(
                    Ev::U(b),
                    format!("longest {} in scope", kind_label_or(kind)),
                );
            }
        }
    }

    for ev in migration_bursts(events, time_scale) {
        let r = if ev.reason.is_empty() {
            "migration burst".to_string()
        } else {
            ev.reason.clone()
        };
        fl.add_ep(ev, r);
    }
    let all: Vec<&UxEvent> = events.iter().collect();
    for ev in kind_bursts(&all, "block", 4, "preemption burst", time_scale) {
        let r = ev.reason.clone();
        fl.add_ep(ev, r);
    }
    for ev in kind_bursts(&all, "inter", 4, "wakeup burst", time_scale) {
        let r = ev.reason.clone();
        fl.add_ep(ev, r);
    }
    let isr_rows: Vec<&UxEvent> = events
        .iter()
        .filter(|e| e.kind == "exec" && ISR_RE.is_match(&e.task))
        .collect();
    for mut ev in kind_bursts(&isr_rows, "exec", 3, "ISR burst", time_scale) {
        ev.kind = "isr";
        let r = ev.reason.clone();
        fl.add_ep(ev, r);
    }

    let ri = response_impl(events);
    let resp = &ri.events;
    if resp.len() >= 4 {
        let durs: Vec<f64> = resp.iter().map(|r| r.duration as f64).collect();
        let (mean, sigma, p99) = tail_stats(&durs);
        let thresh = if sigma > 0.0 { mean + 3.0 * sigma } else { p99 };
        for r in resp {
            let dur = r.duration as f64;
            if dur <= 0.0 {
                continue;
            }
            let who = if r.task.is_empty() { "task" } else { r.task };
            if sigma > 0.0 && dur > thresh {
                fl.add_ev(Ev::R(r), format!("response > mean+3σ for {who}"));
            } else if dur >= p99 && dur >= mean {
                fl.add_ev(Ev::R(r), format!("response ≥ p99 for {who}"));
            }
        }
    }
    if !resp.is_empty() {
        let mut best = &resp[0];
        for r in resp {
            if r.duration > best.duration {
                best = r;
            }
        }
        if best.duration > 0 {
            fl.add_ev(Ev::R(best), "longest response in scope".into());
        }
    }

    let waits = mutex_waits;
    if waits.len() >= 4 {
        let durs: Vec<f64> = waits.iter().map(|w| w.duration as f64).collect();
        let mut vals = durs.clone();
        vals.sort_by(|a, b| a.num_cmp(b));
        let n = vals.len();
        let mean = py_fsum(vals.iter().copied()) / n as f64;
        let p99 = vals[percentile_index(n, 0.99)];
        for w in waits {
            let dur = w.duration as f64;
            if dur <= 0.0 || dur < p99 || dur < mean {
                continue;
            }
            let (item, reason) = mutex_item(w, &w.object);
            fl.add_ep(item, reason);
        }
    } else if !waits.is_empty() {
        let mut best = &waits[0];
        for w in waits {
            if w.duration > best.duration {
                best = w;
            }
        }
        if best.duration > 0 {
            let (item, reason) = mutex_item(best, &best.object);
            fl.add_ep(item, reason);
        }
    }

    for (i, limit) in deadline_misses(resp.iter().map(|r| (r.mk, r.task, r.duration)), deadlines, time_scale) {
        let mut item = resp[i].episode();
        item.kind = "deadline";
        let t = |v| format_time(v, time_scale, 3);
        fl.add_ep(item, format!("deadline miss ({} > {})", t(resp[i].duration as f64), t(limit)));
    }
    for ev in core_busy_anomalies(cpu_slices, range) {
        let r = ev.reason.clone();
        fl.add_ep(ev, r);
    }
    for ev in idle_gap_anomalies(events) {
        let r = ev.reason.clone();
        fl.add_ep(ev, r);
    }

    let mut flagged = fl.flagged;
    flagged.sort_by(|a, b| {
        b.duration
            .cmp(&a.duration)
            .then_with(|| a.start.cmp(&b.start))
    });
    if let Some(n) = limit {
        flagged.truncate(if n == 0 { 12 } else { n.min(40) });
    }
    flagged
}

/// `collect_worst_events(events, limit)`: top-N longest exec / block /
/// inter / heuristic-response episodes, deduped on (kind, start, task|mk).
pub fn collect_worst_events(events: &[UxEvent], limit: usize) -> Vec<Episode> {
    let lim = if limit == 0 { 12 } else { limit }.clamp(1, 40);
    let has_resp = events.iter().any(|e| e.kind == "response");
    let ri = if has_resp {
        RespImpl {
            events: Vec::new(),
            groups: Vec::new(),
        }
    } else {
        response_impl(events)
    };
    let mut rows: Vec<Ev> = events
        .iter()
        .filter(|e| matches!(e.kind, "exec" | "block" | "inter" | "response"))
        .map(Ev::U)
        .collect();
    rows.extend(ri.events.iter().map(Ev::R));
    rows.sort_by(|a, b| {
        b.duration()
            .cmp(&a.duration())
            .then_with(|| a.start().cmp(&b.start()))
    });
    let mut seen: HashSet<SeenKey> = HashSet::new();
    let mut ranked = Vec::new();
    for ev in rows {
        if !seen.insert((ev.kind(), ev.start(), ev.task_or_mk().to_string())) {
            continue;
        }
        ranked.push(ev.episode());
        if ranked.len() >= lim {
            break;
        }
    }
    ranked
}

// ---------------------------------------------------------------------------
// Critical path
// ---------------------------------------------------------------------------

/// One Critical Path row (`critical_path_rows` item): the worst response
/// windows decomposed. Panel cell clicks: Exec → `exec_ev`, Preempt →
/// `preempt_ev`, Wait → `wait_ev`, Mig → `mig_ev`, Other → `other_ev`
/// (falling back to the window itself = [`CritPathRow::window`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CritPathRow {
    pub task: String,
    pub mk: String,
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    pub duration: i64,
    pub exec_ns: i64,
    pub preempt_ns: i64,
    pub wait_ns: i64,
    pub migration_ns: i64,
    pub other_ns: i64,
    pub exec_ev: Episode,
    pub preempt_ev: Option<Episode>,
    pub wait_ev: Option<Episode>,
    pub mig_ev: Option<Episode>,
    pub other_ev: Episode,
    pub reason: String,
}

impl CritPathRow {
    /// The row itself as an episode (kind/section `crit_path`).
    pub fn window(&self) -> Episode {
        Episode {
            kind: "crit_path",
            task: self.task.clone(),
            mk: self.mk.clone(),
            start: self.start,
            stop: self.stop,
            duration: self.duration,
            jump_ns: self.jump_ns,
            section: "crit_path",
            reason: self.reason.clone(),
            ..Default::default()
        }
    }
}

/// `critical_path_rows(events, limit)`: decompose the worst response
/// windows into exec / preempt / wait / migration / other.
pub fn critical_path_rows(events: &[UxEvent], limit: usize) -> Vec<CritPathRow> {
    let ri = response_impl(events);
    if ri.events.is_empty() {
        return Vec::new();
    }
    let k = limit.clamp(1, 20);
    let mut worst: Vec<&Resp> = ri.events.iter().collect();
    worst.sort_by_key(|r| std::cmp::Reverse(r.duration));
    worst.truncate(k);

    // _index_execs
    let mut by_core: IndexMap<&str, (Vec<&UxEvent>, Vec<i64>)> = IndexMap::new();
    for e in events {
        if e.kind == "exec" && !e.core.is_empty() {
            by_core.entry(e.core.as_str()).or_default().0.push(e);
        }
    }
    for (rows, starts) in by_core.values_mut() {
        rows.sort_by_key(|e| e.start);
        *starts = rows.iter().map(|e| e.start).collect();
    }
    let mut migs_by_mk: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    let mut blocks_by_mk: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    for m in events {
        if m.mk.is_empty() {
            continue;
        }
        if m.kind == "migration" {
            migs_by_mk.entry(m.mk.as_str()).or_default().push(m);
        } else if m.kind == "block" {
            blocks_by_mk.entry(m.mk.as_str()).or_default().push(m);
        }
    }

    let mut out = Vec::new();
    for ev in worst {
        let lo = ev.start;
        let hi = if ev.stop != 0 { ev.stop } else { lo };
        let mk = ev.mk;
        let core = ev.core;
        let mut exec_ns = 0i64;
        let mut preempt_ns = 0i64;
        let mut exec_ev: Option<Episode> = None;
        let mut preempt_ev: Option<Episode> = None;
        let pools: Vec<&(Vec<&UxEvent>, Vec<i64>)> = match by_core.get(core) {
            Some(p) if !core.is_empty() => vec![p],
            _ => by_core.values().collect(),
        };
        for (rows, starts) in pools {
            if rows.is_empty() || hi <= lo {
                continue;
            }
            let mut i = starts.partition_point(|&s| s <= lo).saturating_sub(1);
            while i < rows.len() {
                let other = rows[i];
                i += 1;
                let a = other.start;
                if a >= hi {
                    break;
                }
                let b = if other.stop != 0 { other.stop } else { a };
                if b <= lo {
                    continue;
                }
                let overlap = b.min(hi) - a.max(lo);
                if overlap <= 0 {
                    continue;
                }
                if other.mk == mk {
                    exec_ns += overlap;
                    if exec_ev.as_ref().is_none_or(|x| overlap > x.duration) {
                        let mut x = Episode::from(other);
                        x.duration = overlap;
                        exec_ev = Some(x);
                    }
                } else {
                    preempt_ns += overlap;
                    if preempt_ev.as_ref().is_none_or(|x| overlap > x.duration) {
                        let mut x = Episode::from(other);
                        x.start = a.max(lo);
                        x.stop = b.min(hi);
                        x.duration = overlap;
                        x.jump_ns = a.max(lo);
                        x.section = "preempt_matrix";
                        preempt_ev = Some(x);
                    }
                }
            }
        }
        let mut wait_ns = 0i64;
        let mut wait_ev: Option<Episode> = None;
        for blk in blocks_by_mk.get(mk).map(|v| v.as_slice()).unwrap_or(&[]) {
            let a = blk.start;
            let b = if blk.stop != 0 { blk.stop } else { a };
            let overlap = b.min(hi) - a.max(lo);
            if overlap <= 0 {
                continue;
            }
            wait_ns += overlap;
            if wait_ev.as_ref().is_none_or(|x| overlap > x.duration) {
                let mut x = Episode::from(*blk);
                x.start = a.max(lo);
                x.stop = b.min(hi);
                x.duration = overlap;
                x.jump_ns = a.max(lo);
                wait_ev = Some(x);
            }
        }
        let mut mig_ns = 0i64;
        let mut mig_ev: Option<&UxEvent> = None;
        for m in migs_by_mk.get(mk).map(|v| v.as_slice()).unwrap_or(&[]) {
            let t = m.start;
            if lo <= t && t <= hi {
                let dur = if m.duration != 0 { m.duration } else { 1 };
                mig_ns += dur;
                if mig_ev.is_none_or(|x| dur > x.duration) {
                    mig_ev = Some(m);
                }
            }
        }
        let total = ev.duration.max(1);
        let other_ns = (total - exec_ns - preempt_ns - wait_ns - mig_ns).max(0);
        out.push(CritPathRow {
            task: ev.task.to_string(),
            mk: mk.to_string(),
            start: lo,
            stop: hi,
            jump_ns: lo,
            duration: total,
            exec_ns,
            preempt_ns,
            wait_ns,
            migration_ns: mig_ns,
            other_ns,
            exec_ev: exec_ev.unwrap_or_else(|| ev.episode()),
            preempt_ev,
            wait_ev,
            mig_ev: mig_ev.map(Episode::from),
            other_ev: ev.episode(),
            reason: format!("exec {exec_ns} · preempt {preempt_ns} · wait {wait_ns} · mig {mig_ns} · other {other_ns}"),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Recurring patterns
// ---------------------------------------------------------------------------

/// One Recurring Patterns row (`recurring_patterns` item); click → `worst`.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternRow {
    pub task: String,
    pub mk: String,
    pub kind: &'static str,
    pub count: usize,
    pub worst: Episode,
    pub start: i64,
    pub stop: i64,
    /// `worst.jump_ns or worst.start`
    pub jump_ns: i64,
    pub duration: i64,
    pub reason: String,
}

/// `recurring_patterns(anomalies, min_count)`: anomaly kinds repeating for
/// the same task, sorted by (count desc, worst duration desc).
pub fn recurring_patterns(anomalies: &[Episode], min_count: usize) -> Vec<PatternRow> {
    let mut by_key: IndexMap<(&str, &'static str), (usize, &Episode, &str)> = IndexMap::new();
    for ev in anomalies {
        let task: &str = if !ev.task.is_empty() {
            &ev.task
        } else {
            &ev.mk
        };
        if task.is_empty() || ev.kind.is_empty() {
            continue;
        }
        let mk: &str = if !ev.mk.is_empty() { &ev.mk } else { task };
        let rec = by_key.entry((task, ev.kind)).or_insert((0, ev, mk));
        rec.0 += 1;
        if ev.duration > rec.1.duration {
            rec.1 = ev;
        }
    }
    let mut rows: Vec<PatternRow> = by_key
        .into_iter()
        .filter(|(_, r)| r.0 >= min_count)
        .map(|((task, kind), (count, worst, mk))| PatternRow {
            task: task.to_string(),
            mk: mk.to_string(),
            kind,
            count,
            worst: worst.clone(),
            start: worst.start,
            stop: worst.stop,
            jump_ns: if worst.jump_ns != 0 {
                worst.jump_ns
            } else {
                worst.start
            },
            duration: worst.duration,
            reason: format!("{count}× {} for {task}", kind_label_or(kind)),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.duration.cmp(&a.duration))
    });
    rows
}

// ---------------------------------------------------------------------------
// Period / jitter
// ---------------------------------------------------------------------------

/// One Period / Jitter row (`analyze_task_periods` item). Panel clicks:
/// Task/Expected/Avg → `p50_ev`, Min → `min_ev`, Max → `max_ev`, p95 →
/// `p95_ev`, p99 → `p99_ev`, Missed → `miss_ev`.
#[derive(Clone, Debug, PartialEq)]
pub struct PeriodRow {
    pub task: String,
    pub mk: String,
    pub n: usize,
    pub expected_ns: i64,
    pub min_ns: i64,
    pub avg_ns: i64,
    pub max_ns: i64,
    pub p50_ns: i64,
    pub p95_ns: i64,
    pub p99_ns: i64,
    pub jitter_ns: i64,
    pub rms_ns: i64,
    /// Coefficient of variation, rounded to 4 decimals.
    pub cv: f64,
    pub missed: usize,
    pub extra: usize,
    pub burst: usize,
    pub min_ev: Episode,
    pub max_ev: Episode,
    pub p50_ev: Episode,
    pub p95_ev: Episode,
    pub p99_ev: Episode,
    pub worst_ev: Episode,
    pub miss_ev: Episode,
    /// Chronological inter-arrival gaps.
    pub samples: Vec<i64>,
    pub spark: String,
}

/// `analyze_task_periods(events, min_gaps)`: per-task period / jitter from
/// inter-arrival episodes (p50 = expected period).
pub fn analyze_task_periods(events: &[UxEvent], min_gaps: usize) -> Vec<PeriodRow> {
    let need = if min_gaps == 0 { 3 } else { min_gaps }.max(2);
    let mut by_mk: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
    for e in events {
        if e.kind != "inter" {
            continue;
        }
        let mk = mk_or_task(e);
        if !mk.is_empty() {
            by_mk.entry(mk).or_default().push(e);
        }
    }
    let mut rows = Vec::new();
    for (mk, mut group) in by_mk {
        group.sort_by_key(|e| e.start);
        let gaps: Vec<i64> = group
            .iter()
            .map(|e| e.duration)
            .filter(|&d| d > 0)
            .collect();
        if gaps.len() < need {
            continue;
        }
        let mut ordered = gaps.clone();
        ordered.sort_unstable();
        let n = ordered.len();
        let mean = int_div(int_sum(&ordered), n as i128);
        let mut expected = ordered[percentile_index(n, 0.50)];
        if expected <= 0 {
            expected = py_round(mean);
            if expected == 0 {
                expected = 1;
            }
        }
        let p95 = ordered[percentile_index(n, 0.95)];
        let p99 = ordered[percentile_index(n, 0.99)];
        let (min_g, max_g) = (ordered[0], ordered[n - 1]);
        let var = py_fsum(ordered.iter().map(|&g| {
            let d = g as f64 - mean;
            d * d
        })) / n as f64;
        let std = var.sqrt();
        let cv = if mean != 0.0 { std / mean } else { 0.0 };
        let sq: i128 = ordered
            .iter()
            .map(|&g| (g as i128 - expected as i128) * (g as i128 - expected as i128))
            .sum();
        let rms = int_div(sq, n as i128).sqrt();
        let ef = expected as f64;
        let missed = ordered
            .iter()
            .filter(|&&g| g as f64 > ef * PERIOD_MISS_RATIO)
            .count();
        let extra = ordered
            .iter()
            .filter(|&&g| (g as f64) < ef * PERIOD_EXTRA_RATIO)
            .count();
        let burst = ordered
            .iter()
            .filter(|&&g| (g as f64) < ef * PERIOD_BURST_RATIO)
            .count();
        let ev_for = |target: i64| -> Episode {
            Episode::from(
                *group
                    .iter()
                    .find(|e| e.duration == target)
                    .unwrap_or(&group[0]),
            )
        };
        let mut worst = group[0];
        for e in &group {
            if e.duration > worst.duration {
                worst = e;
            }
        }
        let mut miss_ev: Option<&UxEvent> = None;
        for e in &group {
            if e.duration as f64 > ef * PERIOD_MISS_RATIO
                && miss_ev.is_none_or(|m| e.duration > m.duration)
            {
                miss_ev = Some(e);
            }
        }
        rows.push(PeriodRow {
            task: if group[0].task.is_empty() {
                mk.to_string()
            } else {
                group[0].task.clone()
            },
            mk: mk.to_string(),
            n,
            expected_ns: expected,
            min_ns: min_g,
            avg_ns: py_round(mean),
            max_ns: max_g,
            p50_ns: expected,
            p95_ns: p95,
            p99_ns: p99,
            jitter_ns: max_g - min_g,
            rms_ns: py_round(rms),
            cv: round_to(cv, 4),
            missed,
            extra,
            burst,
            min_ev: ev_for(min_g),
            max_ev: ev_for(max_g),
            p50_ev: ev_for(expected),
            p95_ev: ev_for(p95),
            p99_ev: ev_for(p99),
            worst_ev: Episode::from(worst),
            miss_ev: Episode::from(miss_ev.unwrap_or(worst)),
            spark: sparkline(&gaps, 16),
            samples: gaps,
        });
    }
    rows.sort_by(|a, b| {
        b.missed
            .cmp(&a.missed)
            .then_with(|| b.cv.num_cmp(&a.cv))
            .then_with(|| a.task.cmp(&b.task))
    });
    rows
}

// ---------------------------------------------------------------------------
// Task health
// ---------------------------------------------------------------------------

/// `health_inputs_from_events` item.
#[derive(Clone, Debug, PartialEq)]
pub struct HealthInput {
    pub task: String,
    pub mk: String,
    pub exec_cv: f64,
    pub exec_max_avg: f64,
    pub exec_n: usize,
    pub block_cv: f64,
    pub block_max_avg: f64,
    pub period_cv: f64,
    pub missed: usize,
    pub mig_count: usize,
    pub mig_ratio: f64,
    pub cpu_pct: f64,
    pub deadline_miss: bool,
}

/// `_sample_cv_ratio` → (cv, max/avg, n).
fn sample_cv_ratio(samples: &[i64]) -> (f64, f64, usize) {
    let vals: Vec<i64> = samples.iter().copied().filter(|&v| v > 0).collect();
    if vals.is_empty() {
        return (0.0, 0.0, 0);
    }
    let n = vals.len();
    let mean = int_div(int_sum(&vals), n as i128);
    let var = py_fsum(vals.iter().map(|&v| {
        let d = v as f64 - mean;
        d * d
    })) / n as f64;
    let cv = if mean != 0.0 { var.sqrt() / mean } else { 0.0 };
    let ratio = if mean != 0.0 {
        *vals.iter().max().unwrap() as f64 / mean
    } else {
        0.0
    };
    (cv, ratio, n)
}

/// `health_inputs_from_events(events, span_ns, deadline_mks, cpu_slices)`:
/// `cpu_slices` (`ux::harvest_cpu_slices`) are for the CPU share.
pub fn health_inputs_from_events(
    events: &[UxEvent],
    span_ns: i64,
    deadline_mks: &[String],
    cpu_slices: &[UxEvent],
) -> Vec<HealthInput> {
    #[derive(Default)]
    struct Rec<'a> {
        task: &'a str,
        exec: Vec<i64>,
        block: Vec<i64>,
        inter: Vec<i64>,
        mig: usize,
        cpu_ns: i64,
    }
    let mut by_mk: IndexMap<&str, Rec> = IndexMap::new();
    for e in events {
        let mk = mk_or_task(e);
        if mk.is_empty() {
            continue;
        }
        let rec = by_mk.entry(mk).or_insert_with(|| Rec {
            task: if e.task.is_empty() { mk } else { &e.task },
            ..Default::default()
        });
        let dur = e.duration;
        match e.kind {
            "exec" if dur > 0 => rec.exec.push(dur),
            "block" if dur > 0 => rec.block.push(dur),
            "inter" if dur > 0 => rec.inter.push(dur),
            "migration" => rec.mig += 1,
            _ => {}
        }
    }
    for e in cpu_slices {
        let mk = mk_or_task(e);
        if !mk.is_empty() {
            let task = if e.task.is_empty() { mk } else { &e.task };
            by_mk.entry(mk).or_insert_with(|| Rec { task, ..Default::default() }).cpu_ns += e.duration;
        }
    }
    let span = span_ns.max(1);
    let dead: HashSet<&str> = deadline_mks
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.as_str())
        .collect();
    let mut out = Vec::new();
    for (mk, rec) in by_mk {
        if rec.exec.is_empty() && rec.cpu_ns == 0 {
            continue;
        }
        let (e_cv, e_ratio, e_n) = sample_cv_ratio(&rec.exec);
        let (b_cv, b_ratio, _) = sample_cv_ratio(&rec.block);
        let (p_cv, _, _) = sample_cv_ratio(&rec.inter);
        let mut missed = 0;
        if !rec.inter.is_empty() {
            let mut ordered = rec.inter.clone();
            ordered.sort_unstable();
            let expected = ordered[percentile_index(ordered.len(), 0.50)];
            if expected > 0 {
                missed = ordered
                    .iter()
                    .filter(|&&g| g as f64 > expected as f64 * PERIOD_MISS_RATIO)
                    .count();
            }
        }
        out.push(HealthInput {
            task: rec.task.to_string(),
            mk: mk.to_string(),
            exec_cv: e_cv,
            exec_max_avg: e_ratio,
            exec_n: e_n,
            block_cv: b_cv,
            block_max_avg: b_ratio,
            period_cv: p_cv,
            missed,
            mig_count: rec.mig,
            mig_ratio: int_div(rec.mig as i128, e_n.max(1) as i128),
            cpu_pct: 100.0 * rec.cpu_ns as f64 / span as f64,
            deadline_miss: dead.contains(mk) || dead.contains(rec.task),
        });
    }
    out
}

/// One Task Health row (`task_health_scores` item). `bands` follow
/// [`HEALTH_BAND_KEYS`] and hold `ok` / `warn` / `fail`.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskHealthRow {
    pub task: String,
    pub mk: String,
    /// Heuristic 0–100 score (not an AI probability).
    pub score: i64,
    pub bands: [&'static str; 6],
}

impl TaskHealthRow {
    /// `HEALTH_MARK` glyphs per band (CSV / panel cell text).
    pub fn marks(&self) -> [&'static str; 6] {
        self.bands.map(health_mark)
    }
}

fn dim(
    value: f64,
    warn_at: f64,
    fail_at: f64,
    warn_pen: i64,
    fail_pen: i64,
) -> (&'static str, i64) {
    if value >= fail_at {
        ("fail", fail_pen)
    } else if value >= warn_at {
        ("warn", warn_pen)
    } else {
        ("ok", 0)
    }
}

fn worse_band(a: (&'static str, i64), b: (&'static str, i64)) -> (&'static str, i64) {
    let rank = |s: &str| match s {
        "warn" => 1,
        "fail" => 2,
        _ => 0,
    };
    let pick = if rank(a.0) >= rank(b.0) { a } else { b };
    (pick.0, a.1.max(b.1))
}

/// `task_health_scores(inputs)`: heuristic 0–100 score per task, sorted by
/// (score, task).
pub fn task_health_scores(inputs: &[HealthInput]) -> Vec<TaskHealthRow> {
    let mut rows = Vec::new();
    for inp in inputs {
        let mut pen = 0i64;
        let (e_band, e_pen) = worse_band(
            dim(inp.exec_cv, 0.5, 1.0, 10, 20),
            dim(inp.exec_max_avg, 3.0, 8.0, 10, 20),
        );
        pen += e_pen;
        let (b_band, b_pen) = worse_band(
            dim(inp.block_cv, 0.6, 1.2, 10, 20),
            dim(inp.block_max_avg, 4.0, 10.0, 10, 20),
        );
        pen += b_pen;
        let (mut p_band, mut p_pen) = dim(inp.period_cv, 0.15, 0.40, 8, 16);
        if inp.missed >= 3 {
            p_band = "fail";
            p_pen = p_pen.max(16);
        } else if inp.missed > 0 && p_band == "ok" {
            p_band = "warn";
            p_pen = p_pen.max(8);
        }
        pen += p_pen;
        let (m_band, m_pen) = dim(inp.mig_ratio, 0.3, 0.7, 8, 16);
        pen += m_pen;
        let d_band = if inp.deadline_miss {
            pen += 30;
            "fail"
        } else {
            "ok"
        };
        let (c_band, c_pen) = dim(inp.cpu_pct, 80.0, 95.0, 8, 16);
        pen += c_pen;
        rows.push(TaskHealthRow {
            task: inp.task.clone(),
            mk: inp.mk.clone(),
            score: (100 - pen).clamp(0, 100),
            bands: [e_band, b_band, p_band, m_band, d_band, c_band],
        });
    }
    rows.sort_by(|a, b| a.score.cmp(&b.score).then_with(|| a.task.cmp(&b.task)));
    rows
}

/// Merge keys with a slice-deadline or CPU-budget violation
/// (`_deadline_violations(...)` slice item[4] / cpu item[3]).
fn deadline_violation_mks(cx: &StatsCtx) -> Vec<String> {
    let t = cx.t;
    let mut out = Vec::new();
    if !(cx.cpu_budget_pct > 0.0 || !cx.task_deadlines_ns.is_empty())
        || t.seg_map_by_merge_key.is_empty()
    {
        return out;
    }
    let (lo, hi) = (cx.lo, cx.hi);
    let span = match (lo, hi) {
        (Some(a), Some(b)) => b - a,
        _ => t.time_max - t.time_min,
    }
    .max(1);
    for (mk, segs) in &t.seg_map_by_merge_key {
        let raw = repr(t, mk);
        if is_background_name(raw) {
            continue;
        }
        let limit = deadline_limit_ns(&cx.task_deadlines_ns, mk, &task_display_name(raw));
        let in_scope = |s: &crate::model::TaskSegment| match (lo, hi) {
            (Some(a), Some(b)) => !(s.end <= a || s.start >= b),
            _ => true,
        };
        if let Some(l) = limit {
            let limit_tu = from_ns(l as f64, cx.ts());
            if segs
                .iter()
                .any(|s| in_scope(s) && ((s.end - s.start) as f64) > limit_tu)
            {
                out.push(mk.clone());
            }
        }
        if cx.cpu_budget_pct > 0.0 {
            let active: i64 = segs
                .iter()
                .filter(|s| in_scope(s))
                .map(|s| match (lo, hi) {
                    (Some(a), Some(b)) => s.end.min(b) - s.start.max(a),
                    _ => s.end - s.start,
                })
                .sum();
            if 100.0 * active as f64 / span as f64 > cx.cpu_budget_pct {
                out.push(mk.clone());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Unified jitter
// ---------------------------------------------------------------------------

/// One Unified Jitter row: per metric of [`JITTER_KEYS`] the jitter
/// (max − min, trace units) and CV (rounded to 4); 0 when no samples.
/// Panel clicks open the per-task plot of the column's metric.
#[derive(Clone, Debug, PartialEq)]
pub struct JitterRow {
    pub task: String,
    pub mk: String,
    pub jitter_ns: [i64; 6],
    pub cv: [f64; 6],
}

/// `_StatsPanel._dispatch_sample_map(trace, lo, hi)` over a private port of
/// `_dispatch_latency_by_mk`: merge key → positive dispatch latencies
/// (ready = task create / STI `resume Name[id]` → next switch-in).
pub fn dispatch_sample_map(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
) -> IndexMap<String, Vec<i64>> {
    let mut ready: IndexMap<String, Vec<(i64, u8, &'static str)>> = IndexMap::new();
    for (mk, &create_ns) in &t.task_create_times {
        ready
            .entry(mk.clone())
            .or_default()
            .push((create_ns, 0, "create"));
    }
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let note = ev.note.trim();
        let Some(m) = LIFECYCLE_NOTE_RE.captures(note) else {
            continue;
        };
        if m[1].to_lowercase() != "resume" {
            continue;
        }
        let label = note[m.get(0).unwrap().end()..].trim();
        if label.is_empty() || label.starts_with('/') {
            continue;
        }
        ready
            .entry(task_merge_key(label))
            .or_default()
            .push((ev.time, 1, "resume"));
    }
    let scoped = |x: i64| match (lo, hi) {
        (Some(a), Some(b)) => a <= x && x <= b,
        _ => true,
    };
    let mut out: IndexMap<String, Vec<i64>> = IndexMap::new();
    for (mk, mut evs) in ready {
        let Some(segs) = t.seg_map_by_merge_key.get(&mk) else {
            continue;
        };
        if segs.is_empty() {
            continue;
        }
        let sorted = segs.windows(2).all(|w| w[0].start <= w[1].start);
        evs.sort();
        let mut used: HashSet<(i64, &str)> = HashSet::new();
        let mut samples = Vec::new();
        for &(ready_ns, _, _) in &evs {
            if !scoped(ready_ns) {
                continue;
            }
            let best = if sorted {
                let i = segs.partition_point(|s| s.start < ready_ns);
                segs.get(i).filter(|s| scoped(s.start))
            } else {
                let mut best: Option<&crate::model::TaskSegment> = None;
                for s in segs {
                    if s.start < ready_ns || !scoped(s.start) {
                        continue;
                    }
                    if best.is_none_or(|b| s.start < b.start) {
                        best = Some(s);
                    }
                }
                best
            };
            let Some(best) = best else { continue };
            let lat = best.start - ready_ns;
            if lat < 0 {
                continue;
            }
            if !used.insert((best.start, &best.core)) {
                continue;
            }
            samples.push(lat);
        }
        samples.retain(|&s| s > 0);
        if !samples.is_empty() {
            out.insert(mk, samples);
        }
    }
    out
}

/// `unified_jitter(events, dispatch_by_mk, task_repr)`: exec / block / inter /
/// response / dispatch / wakeup jitter per task, sorted by
/// (max(response, exec, dispatch jitter) desc, task). `task_repr` names the
/// tasks that have only dispatch samples.
pub fn unified_jitter(
    events: &[UxEvent],
    dispatch_by_mk: &IndexMap<String, Vec<i64>>,
    task_repr: &IndexMap<String, String>,
) -> Vec<JitterRow> {
    struct Rec<'a> {
        task: Cow<'a, str>,
        s: [Vec<i64>; 6],
    }
    let ri = response_impl(events);
    let mut by_mk: IndexMap<&str, Rec> = IndexMap::new();
    for e in events {
        let mk = mk_or_task(e);
        let idx = match e.kind {
            "exec" => 0,
            "block" => 1,
            "inter" => 2,
            _ => continue,
        };
        if mk.is_empty() {
            continue;
        }
        let rec = by_mk.entry(mk).or_insert_with(|| Rec {
            task: if e.task.is_empty() { mk } else { &e.task }.into(),
            s: Default::default(),
        });
        if e.duration > 0 {
            rec.s[idx].push(e.duration);
        }
    }
    for r in &ri.events {
        let mk = if r.mk.is_empty() { r.task } else { r.mk };
        if mk.is_empty() {
            continue;
        }
        let rec = by_mk.entry(mk).or_insert_with(|| Rec {
            task: if r.task.is_empty() { mk } else { r.task }.into(),
            s: Default::default(),
        });
        if r.duration > 0 {
            rec.s[3].push(r.duration);
        }
        if r.wait_ns > 0 {
            rec.s[5].push(r.wait_ns);
        }
    }
    for (mk, samples) in dispatch_by_mk {
        let rec = by_mk.entry(mk.as_str()).or_insert_with(|| Rec {
            task: task_display_name(task_repr.get(mk).unwrap_or(mk)).into(),
            s: Default::default(),
        });
        rec.s[4].extend(samples.iter().copied().filter(|&s| s > 0));
    }
    let mut rows = Vec::new();
    for (mk, rec) in by_mk {
        let mut row = JitterRow {
            task: rec.task.to_string(),
            mk: mk.to_string(),
            jitter_ns: [0; 6],
            cv: [0.0; 6],
        };
        let mut empty = true;
        for k in 0..6 {
            if let Some(st) = duration_stats(&rec.s[k]) {
                row.jitter_ns[k] = st.jitter_ns;
                row.cv[k] = st.cv;
                empty = false;
            }
        }
        if !empty {
            rows.push(row);
        }
    }
    let key = |r: &JitterRow| r.jitter_ns[3].max(r.jitter_ns[0]).max(r.jitter_ns[4]);
    rows.sort_by(|a, b| key(b).cmp(&key(a)).then_with(|| a.task.cmp(&b.task)));
    rows
}

// ---------------------------------------------------------------------------
// Section inputs exactly as the Statistics panel / CSV writer pass them
// ---------------------------------------------------------------------------

/// Task Health rows (span = scope or trace span, deadline/CPU-budget misses
/// from the analysis settings).
pub fn task_health(cx: &StatsCtx) -> Vec<TaskHealthRow> {
    let dead = deadline_violation_mks(cx);
    task_health_scores(&health_inputs_from_events(
        cx.ux_events(),
        cx.total_ns().max(1),
        &dead,
        cx.cpu_slices(),
    ))
}

/// The mutex waits cut to a range, or of the whole trace (`mutex_waits_in_range`,
/// as in `stats::syncs`): paired first, then cut.
pub fn mutex_waits(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<MutexWait> {
    let mut waits = pair_mutex_waits(&harvest_mutex_holds(t, None, None), crate::stats::syncs::mutex_handoff_slack(t));
    if let (Some(lo), Some(hi)) = (lo, hi) {
        waits.retain_mut(|w| {
            (w.start, w.stop) = (w.start.max(lo), w.stop.min(hi));
            (w.duration, w.jump_ns) = (w.stop - w.start, w.start);
            w.duration > 0
        });
    }
    waits
}

/// Timeline Anomalies rows (limit 12, scoped mutex waits, task deadlines).
pub fn timeline_anomalies(cx: &StatsCtx) -> Vec<Episode> {
    anomalies_up_to(cx, Some(12))
}

fn anomalies_up_to(cx: &StatsCtx, limit: Option<usize>) -> Vec<Episode> {
    let waits = mutex_waits(cx.t, cx.lo, cx.hi);
    let range = cx.lo.zip(cx.hi);
    detect_timeline_anomalies(cx.ux_events(), limit, &waits, &cx.task_deadlines_ns, &cx.t.time_scale, cx.cpu_slices(), range)
}

/// Worst Events rows (limit 12).
pub fn worst_events(cx: &StatsCtx) -> Vec<Episode> {
    collect_worst_events(cx.ux_events(), 12)
}

/// Critical Path rows (limit 8).
pub fn critical_path(cx: &StatsCtx) -> Vec<CritPathRow> {
    critical_path_rows(cx.ux_events(), 8)
}

/// Recurring Patterns rows (over all timeline anomalies, min count 2).
pub fn patterns(cx: &StatsCtx) -> Vec<PatternRow> {
    recurring_patterns(&anomalies_up_to(cx, None), 2)
}

/// Period / Jitter rows (≥ 3 inter-arrival gaps).
pub fn periods(cx: &StatsCtx) -> Vec<PeriodRow> {
    analyze_task_periods(cx.ux_events(), 3)
}

/// Response Time rows.
pub fn response_times(cx: &StatsCtx) -> Vec<ResponseRow> {
    analyze_response_times(cx.ux_events()).rows
}

/// Unified Jitter rows (with scoped dispatch-latency samples).
pub fn jitter(cx: &StatsCtx) -> Vec<JitterRow> {
    unified_jitter(cx.ux_events(), &dispatch_sample_map(cx.t, cx.lo, cx.hi), &cx.t.task_repr)
}

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

/// `_us(_format_time(int(v), ts))`
fn tu(v: i64, ts: &str) -> String {
    us(&ft(v as f64, ts))
}

/// `f"{float(cv) * 100:.1f}%"`
fn pct1(cv: f64) -> String {
    format!("{:.1}%", cv * 100.0)
}

fn blanks(first: &str, n: usize) -> Vec<String> {
    let mut v = vec![first.to_string()];
    v.extend(std::iter::repeat_n(String::new(), n));
    v
}

pub fn csv_task_health(cx: &StatsCtx, w: &mut Csv) {
    let rows = task_health(cx);
    w.blank();
    w.title(format!("Task Health{}", cx.scope_suffix));
    w.row([
        "Task", "Score", "Exec", "Block", "Period", "Mig", "Deadline", "CPU",
    ]);
    if rows.is_empty() {
        w.row(blanks("No task slices", 7));
        return;
    }
    for r in &rows {
        let m = r.marks();
        crate::csv_row!(w; r.task.as_str(), r.score, m[0], m[1], m[2], m[3], m[4], m[5]);
    }
}

fn csv_episode_rows(cx: &StatsCtx, w: &mut Csv, rows: &[Episode], worst: bool) {
    let ts = cx.ts();
    for r in rows {
        let reason = if r.reason.is_empty() && worst {
            kind_label(r.kind).unwrap_or("").to_string()
        } else {
            r.reason.clone()
        };
        w.row([
            tu(r.start, ts),
            kind_label_or(r.kind).to_string(),
            r.task.clone(),
            tu(r.duration, ts),
            reason,
        ]);
    }
}

pub fn csv_anomalies(cx: &StatsCtx, w: &mut Csv) {
    let rows = timeline_anomalies(cx);
    w.blank();
    w.title(format!("Timeline Anomalies{}", cx.scope_suffix));
    w.row(["Time", "Kind", "Task", "Duration", "Why"]);
    if rows.is_empty() {
        w.row(blanks("No timeline anomalies in this scope", 4));
    } else {
        csv_episode_rows(cx, w, &rows, false);
    }
}

pub fn csv_worst(cx: &StatsCtx, w: &mut Csv) {
    let rows = worst_events(cx);
    w.blank();
    w.title(format!("Worst Events{}", cx.scope_suffix));
    w.row(["Time", "Kind", "Task", "Duration", "Why"]);
    if rows.is_empty() {
        w.row(blanks("No episodes in this scope", 4));
    } else {
        csv_episode_rows(cx, w, &rows, true);
    }
}

pub fn csv_crit_path(cx: &StatsCtx, w: &mut Csv) {
    let rows = critical_path(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Critical Path{}", cx.scope_suffix));
    w.row(["Note", "Preempt, Wait and Migration overlap (Wait includes preemption gaps); these columns do not sum to Duration."]);
    w.row([
        "Task", "Duration", "Exec", "Preempt", "Wait", "Mig", "Other",
    ]);
    if rows.is_empty() {
        w.row(blanks("Need at least one on-CPU slice", 5));
        return;
    }
    for r in &rows {
        w.row([
            r.task.clone(),
            tu(r.duration, ts),
            tu(r.exec_ns, ts),
            tu(r.preempt_ns, ts),
            tu(r.wait_ns, ts),
            tu(r.migration_ns, ts),
            tu(r.other_ns, ts),
        ]);
    }
}

pub fn csv_patterns(cx: &StatsCtx, w: &mut Csv) {
    let rows = patterns(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Recurring Patterns{}", cx.scope_suffix));
    w.row(["Task", "Kind", "Count", "Worst", "Why"]);
    if rows.is_empty() {
        w.row(blanks("No repeating anomaly kinds in this scope", 4));
        return;
    }
    for r in &rows {
        crate::csv_row!(w; r.task.as_str(), kind_label_or(r.kind), r.count, tu(r.duration, ts), r.reason.as_str());
    }
}

pub fn csv_period(cx: &StatsCtx, w: &mut Csv) {
    let rows = periods(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Period / Jitter{}", cx.scope_suffix));
    w.row([
        "Task", "N", "Expected", "Min", "Avg", "Max", "p95", "p99", "RMS", "CV", "Missed", "Extra",
        "Burst", "Spark",
    ]);
    if rows.is_empty() {
        w.row(blanks("Need at least 3 inter-arrival gaps per task", 13));
        return;
    }
    for r in &rows {
        crate::csv_row!(w;
            r.task.as_str(), r.n,
            tu(r.expected_ns, ts), tu(r.min_ns, ts), tu(r.avg_ns, ts), tu(r.max_ns, ts),
            tu(r.p95_ns, ts), tu(r.p99_ns, ts), tu(r.rms_ns, ts),
            pct1(r.cv), r.missed, r.extra, r.burst, r.spark.as_str(),
        );
    }
}

pub fn csv_response(cx: &StatsCtx, w: &mut Csv) {
    let rows = response_times(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Response Time{}", cx.scope_suffix));
    w.row([
        "Task", "N", "Min", "Avg", "Max", "p50", "p90", "p95", "p99", "p99.9", "Jitter", "CV",
    ]);
    if rows.is_empty() {
        w.row(blanks("Need at least one on-CPU slice", 11));
        return;
    }
    for r in &rows {
        let s = &r.stats;
        crate::csv_row!(w;
            r.task.as_str(), s.n,
            tu(s.min_ns, ts), tu(s.avg_ns, ts), tu(s.max_ns, ts), tu(s.p50_ns, ts),
            tu(s.p90_ns, ts), tu(s.p95_ns, ts), tu(s.p99_ns, ts), tu(s.p999_ns, ts),
            tu(s.jitter_ns, ts), pct1(s.cv),
        );
    }
}

pub fn csv_jitter(cx: &StatsCtx, w: &mut Csv) {
    let rows = jitter(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Unified Jitter{}", cx.scope_suffix));
    w.row([
        "Task", "Exec", "Exec CV", "Block", "Block CV", "Inter", "Inter CV", "Response", "Resp CV",
        "Dispatch", "Disp CV", "Wake", "Wake CV",
    ]);
    if rows.is_empty() {
        w.row(blanks("No timing samples in this scope", 12));
        return;
    }
    for r in &rows {
        let mut cells = vec![r.task.clone()];
        for k in 0..6 {
            cells.push(tu(r.jitter_ns[k], ts));
            cells.push(pct1(r.cv[k]));
        }
        w.row(cells);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_numerics() {
        assert_eq!(py_fsum([1e16, 1.0, -1e16]), 1.0);
        assert_eq!(py_fsum([0.1, 0.2, 0.3]), 0.6);
        assert_eq!(int_div(1, 3), 1.0 / 3.0);
        // > 2^53 numerator: correctly rounded, not double-rounded.
        assert_eq!(int_div(17408817028246803530, 393), 4.4297244346683976e+16);
        assert_eq!(round_to(0.12345, 4), 0.1235);
        assert_eq!(round_to(0.25, 1), 0.2);
        assert_eq!(percentile_index(10, 0.99), 9);
        assert_eq!(percentile_index(1, 0.5), 0);
        assert_eq!(format_burst_window_ns(1000), "1 µs");
        assert_eq!(format_burst_window_ns(1_500_000), "1500 µs");
        assert_eq!(format_burst_window_ns(1_500_001), "1.5 ms");
        assert_eq!(
            format_burst_reason(1234, "ISR burst", BURST_WINDOW_NS),
            "1,234 ISRs within 1 ms"
        );
    }

    /// The same case as tests/test_ux_explore.py.
    #[test]
    fn anomaly_limits_are_the_same_time_in_every_trace_unit() {
        let deadlines = IndexMap::from([("A[1]".to_string(), 20_000_000)]);
        let mut want = None;
        for (scale, unit) in [("ns", 1), ("us", 1000)] {
            // Four gaps, wakeups, core hops and ISR slices are 0.2 ms apart;
            // four more are 2 ms apart.
            let ev = |kind: &'static str, task: String, start: i64, duration: i64| UxEvent {
                kind,
                mk: task.clone(),
                task,
                start: start / unit,
                stop: (start + duration) / unit,
                duration: duration / unit,
                jump_ns: start / unit,
                core: String::new(),
                prev_core: String::new(),
                section: "",
                reason: String::new(),
            };
            let mut evs = vec![];
            for (kind, name) in [("block", "B{}[2]"), ("inter", "I{}[3]"), ("migration", "M[4]"), ("exec", "uart_isr[5]")] {
                for i in 0..4 {
                    for (base, step) in [(0, 200_000), (100_000_000, 2_000_000)] {
                        evs.push(ev(kind, name.replace("{}", &i.to_string()), base + i * step, 50_000));
                    }
                }
            }
            evs.extend([200, 210, 260].map(|ms| ev("exec", "A[1]".into(), ms * 1_000_000, 1_000_000)));
            let got: Vec<(&str, String, i64, String)> = detect_timeline_anomalies(&evs, Some(40), &[], &deadlines, scale, &evs, None)
                .into_iter()
                .map(|e| (e.kind, e.task, e.start * unit, e.reason))
                .collect();
            let mut bursts: Vec<(&str, i64)> = got.iter().filter(|g| g.3.contains("within")).map(|g| (g.3.as_str(), g.2)).collect();
            bursts.sort();
            let of = |what| (what, 0);
            assert_eq!(
                bursts,
                ["4 ISRs within 1 ms", "4 migrations within 1 ms", "4 preemptions within 1 ms", "4 wakeups within 1 ms"].map(of),
                "{scale}"
            );
            let misses: Vec<_> = got.iter().filter(|g| g.0 == "deadline").map(|g| (g.2, g.3.as_str())).collect();
            assert_eq!(misses, [(211_000_000, "deadline miss (50.000 ms > 20.000 ms)")], "{scale}");
            // A plain name stands for every task of that name.
            let plain = IndexMap::from([("A".to_string(), 20_000_000)]);
            let by_name: Vec<_> = detect_timeline_anomalies(&evs, Some(40), &[], &plain, scale, &evs, None).into_iter().map(|e| e.reason).collect();
            assert_eq!(by_name, got.iter().map(|g| g.3.clone()).collect::<Vec<_>>());
            assert_eq!(&got, want.get_or_insert(got.clone()));
        }
    }

    /// Not only those among the 12 longest of a trace, as in
    /// test_shared_patterns_count_every_anomaly of tests/test_ux_explore.py.
    #[test]
    fn patterns_count_every_anomaly() {
        let mut slices: Vec<(String, i64)> = Vec::new();
        for t in 0..20 {
            slices.extend((0..30).map(|_| (format!("Long{t}[{t}]"), 10)));
            slices.push((format!("Long{t}[{t}]"), 5000 + t));
        }
        slices.extend((0..200).map(|_| ("Short[99]".to_string(), 1)));
        slices.extend((0..3).map(|_| ("Short[99]".to_string(), 50)));
        let mut text = String::from("#version 2.2.0\n#timeScale us\n");
        let mut at = 0;
        for (task, dur) in slices {
            text += &format!("{at},Core_0,0,T,{task},0,resume,\n{},Core_0,0,T,{task},0,preempt,\n", at + dur);
            at += dur + 100;
        }
        let t = crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap();
        let cx = StatsCtx::new(&t, None, 0);
        assert_eq!(timeline_anomalies(&cx).len(), 12);
        let rows = patterns(&cx);
        let short = rows.iter().find(|r| (r.task.as_str(), r.kind) == ("Short[99]", "exec")).unwrap();
        assert_eq!(short.count, 3);
        let html = crate::report::statistics_html(&crate::report::ReportInput::new(&t, "t.btf", ""));
        assert!(html.contains(&short.reason), "{}", short.reason);
        let tables = crate::compare::build_trace_compare_rows(&t, &t, None, None, None, None, &IndexMap::new(), None, None);
        let field = |p: &crate::compare::SharedPattern, k: &str| p.fields[k].text();
        let row = tables.shared_patterns.iter().find(|p| (field(p, "task").as_str(), field(p, "kind").as_str()) == ("Short[99]", "exec")).unwrap();
        assert_eq!((field(row, "count_a"), field(row, "count_b")), ("3".into(), "3".into()));
    }

    /// The cases of JitterNameTests in BTFViewer/tests/test_ux_range_accounting.py.
    #[test]
    fn jitter_names_a_task_with_only_dispatch_samples() {
        let mk = "\0\x37\0Worker".to_string();
        let samples = IndexMap::from([(mk.clone(), vec![5, 50])]);
        assert_eq!(unified_jitter(&[], &samples, &IndexMap::new())[0].task, "Worker[7]");
        let names = IndexMap::from([(mk, "[0/0x7]Worker".to_string())]);
        assert_eq!(unified_jitter(&[], &samples, &names)[0].task, "Worker[0x7]");

        // In 0-1000 Worker is dispatched, but its slice ends later.
        let text = "#version 2.2.0\n#timeScale us\n0,Core_0,0,T,Main[1],0,resume,\n\
                    100,Core_0,0,T,Worker[0x7],0,preempt,create pri:3\n200,Core_0,0,T,Main[1],0,preempt,\n\
                    210,Core_0,0,T,Worker[0x7],0,resume,\n5000,Core_0,0,T,Worker[0x7],0,preempt,\n\
                    5010,Core_0,0,T,Main[1],0,resume,\n5100,Core_0,0,T,Main[1],0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let rows = jitter(&StatsCtx::new(&t, Some((0, 1000)), 2));
        assert!(rows.iter().any(|r| r.task == "Worker[0x7]"), "{rows:?}");
        let mut input = crate::report::ReportInput::new(&t, "t.btf", "");
        input.stats_range = Some((0, 1000, 2));
        assert!(!crate::report::statistics_html(&input).contains('\0'));
        input.anonymize = true;
        let anon = crate::report::statistics_html(&input);
        assert!(!anon.contains('\0') && !anon.contains("Worker"));
    }

    #[test]
    fn sparkline_matches_python() {
        // python: sparkline([1, 5, 3, 9, 2]) == '▁▄▂█▁'
        assert_eq!(sparkline(&[1, 5, 3, 9, 2], 16), "▁▄▂█▁");
        assert_eq!(sparkline(&[4, 4, 4], 16), "▁▁▁");
        let v: Vec<i64> = (0..40).collect();
        assert_eq!(sparkline(&v, 16), "▁▁▁▂▂▃▃▄▄▅▅▆▆▇▇█");
    }
}
