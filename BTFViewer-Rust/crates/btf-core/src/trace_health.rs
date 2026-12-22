//! Deterministic structural trace-health checks (`trace_health.py`), plus
//! `collect_trace_quality_warnings` (`trace_quality.py`) which one check uses.
//!
//! This is distinct from *Trace Health (TICK)*: it verifies that the parsed
//! event model is consistent enough to trust the derived statistics, and
//! records which metrics become limited when it is not. The result is the
//! Python dict as a `serde_json::Value` (same keys, same insertion order).
use crate::compare::pyfmt::{lower, strip};
use crate::model::{BtfTrace, TaskSegment};
use crate::stats::common::commas;
use crate::stats::timing::{irq_latency_rejected_count, irq_latency_rows_for};
use crate::timefmt::round_half_up;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};

pub const STATUS_PASS: &str = "pass";
pub const STATUS_CAUTION: &str = "caution";
pub const STATUS_INSUFFICIENT: &str = "insufficient";

pub const CHECK_EMPTY_TRACE: &str = "empty_trace";
pub const CHECK_TIMESTAMP_UNITS: &str = "timestamp_units";
pub const CHECK_TIMESTAMP_SKIPS: &str = "timestamp_skips";
pub const CHECK_CORE_INTERVAL_OVERLAP: &str = "core_interval_overlap";
pub const CHECK_UNKNOWN_CORE: &str = "unknown_core";
pub const CHECK_MISSING_TASK_IDENTITY: &str = "missing_task_identity";
pub const CHECK_UNMATCHED_INTERVALS: &str = "unmatched_intervals";
pub const CHECK_SYNC_PAIRING: &str = "sync_pairing_issues";
pub const CHECK_CAPTURE_TRUNCATION: &str = "capture_truncation";
pub const CHECK_LONG_GAP: &str = "long_data_gap";
pub const CHECK_METRIC_PREREQUISITES: &str = "metric_prerequisites";

pub const AVAILABILITY_AVAILABLE: &str = "available";
pub const AVAILABILITY_LIMITED: &str = "limited";
pub const AVAILABILITY_UNAVAILABLE: &str = "unavailable";

const KNOWN_TIME_SCALES: [&str; 6] = ["ps", "ns", "us", "µs", "ms", "s"];
const LONG_GAP_SPAN_FRACTION: f64 = 0.20;
const OVERLAP_ERROR_RATIO: f64 = 0.02;
const EVIDENCE_CAP: usize = 4;

static VALID_CORE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(?:Core_|CPU|C)(\d{1,2})$").unwrap());
static PLACEHOLDER_TASK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[[^\]]*\]\s*$").unwrap());
/// `^(suspend|resume)\s+(?!/)\S` (re.I) without the lookahead: the prefix,
/// whitespace, then a first non-space character that is not `/`.
static LIFECYCLE_PREFIX_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(suspend|resume)\s+(\S)").unwrap());
static AFFINITY_SET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^affinity_set\s").unwrap());

/// `ns → text` formatter for evidence / summaries (`format_ns`).
pub type FormatNs<'a> = Option<&'a dyn Fn(i64) -> String>;

/// `trace_health_status_label(status)`.
pub fn trace_health_status_label(status: &str) -> &'static str {
    match status {
        STATUS_PASS => "Pass",
        STATUS_CAUTION => "Caution",
        STATUS_INSUFFICIENT => "Insufficient data",
        _ => "Unknown",
    }
}

fn fmt(format_ns: FormatNs, v: i64) -> String {
    match format_ns {
        Some(f) => f(v),
        None => v.to_string(),
    }
}

fn severity_rank(s: &str) -> i32 {
    match s {
        "warning" => 1,
        "error" => 2,
        _ => 0,
    }
}

/// `_scoped_segments` (both bounds or neither, as every caller passes).
fn scoped_segments(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<&TaskSegment> {
    if lo.is_none() && hi.is_none() {
        return t.segments.iter().collect();
    }
    t.segments
        .iter()
        .filter(|s| lo.is_none_or(|l| s.end > l) && hi.is_none_or(|h| s.start < h))
        .collect()
}

fn scoped_times(times: &[i64], lo: Option<i64>, hi: Option<i64>) -> Vec<i64> {
    if lo.is_none() && hi.is_none() {
        return times.to_vec();
    }
    times
        .iter()
        .copied()
        .filter(|&x| lo.is_none_or(|l| l <= x) && hi.is_none_or(|h| x <= h))
        .collect()
}

fn strs(v: &[&str]) -> Value {
    Value::Array(v.iter().map(|s| json!(s)).collect())
}

/// `_check(cid, severity, summary, ...)`.
#[derive(Default)]
struct Check {
    affected_range: Option<(i64, i64)>,
    affected_entities: Vec<String>,
    evidence_refs: Vec<String>,
    metric_limitations: Vec<&'static str>,
}

fn check(cid: &str, severity: &str, summary: String, c: Check) -> Value {
    json!({
        "id": cid,
        "severity": severity,
        "summary": summary,
        "affected_range": c.affected_range.map(|(a, b)| json!({"start": a, "end": b})),
        "affected_entities": c.affected_entities,
        "evidence_refs": c.evidence_refs,
        "metric_limitations": strs(&c.metric_limitations),
    })
}

fn lim(v: &[&'static str]) -> Check {
    Check { metric_limitations: v.to_vec(), ..Default::default() }
}

fn check_empty(segs: &[&TaskSegment], sti: &[i64]) -> Option<Value> {
    if !segs.is_empty() || !sti.is_empty() {
        return None;
    }
    Some(check(
        CHECK_EMPTY_TRACE,
        "error",
        "No task slices or STI events in the analysed range.".into(),
        lim(&["All statistics"]),
    ))
}

fn check_units(t: &BtfTrace) -> Option<Value> {
    let scale = lower(strip(&t.time_scale));
    if scale.is_empty() || KNOWN_TIME_SCALES.contains(&scale.as_str()) {
        return None;
    }
    Some(check(
        CHECK_TIMESTAMP_UNITS,
        "error",
        format!(
            "Unrecognised timestamp unit '{scale}'. Tick/cycle-to-time conversion \
             cannot be verified, so every time-based value is unreliable."
        ),
        lim(&["All time-based statistics"]),
    ))
}

/// Python `int(s)` for a meta string (surrounding whitespace, `_` digit
/// separators and a sign allowed); `None` where Python raises.
fn py_int_str(s: &str) -> Option<i64> {
    let s = strip(s);
    let (neg, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
        return None;
    }
    if !body.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    let n: i64 = body.replace('_', "").parse().ok()?;
    Some(if neg { -n } else { n })
}

fn meta_or<'a>(t: &'a BtfTrace, keys: &[&str]) -> Option<&'a str> {
    keys.iter().filter_map(|k| t.meta.get(*k)).map(String::as_str).find(|v| !v.is_empty())
}

fn check_skips(t: &BtfTrace) -> Option<Value> {
    let n = meta_or(t, &["_skipped_lines", "skippedLines"]).and_then(py_int_str).unwrap_or(0);
    if n <= 0 {
        return None;
    }
    Some(check(
        CHECK_TIMESTAMP_SKIPS,
        "warning",
        format!("{} trace line(s) had an unparseable timestamp and were dropped before analysis.", commas(n)),
        lim(&["Event counts", "Timeline coverage"]),
    ))
}

fn check_core_overlap(segs: &[&TaskSegment], format_ns: FormatNs) -> Option<Value> {
    let mut by_core: indexmap::IndexMap<&str, Vec<&TaskSegment>> = indexmap::IndexMap::new();
    for s in segs {
        by_core.entry(&*s.core).or_default().push(s);
    }
    let mut overlaps = 0usize;
    let mut total = 0usize;
    let mut ev: Vec<String> = vec![];
    let mut cores: Vec<String> = vec![];
    let mut rng: Option<(i64, i64)> = None;
    for (core, cs) in &by_core {
        let mut sorted = cs.clone();
        sorted.sort_by_key(|s| (s.start, s.end));
        total += sorted.len();
        let mut prev_end: Option<i64> = None;
        let mut hit = false;
        for s in sorted {
            if let Some(pe) = prev_end {
                if s.start < pe {
                    overlaps += 1;
                    hit = true;
                    let (lo, hi) = (s.start, pe.min(s.end));
                    rng = Some(match rng {
                        None => (lo, hi),
                        Some((a, b)) => (a.min(lo), b.max(hi)),
                    });
                    if ev.len() < EVIDENCE_CAP {
                        ev.push(format!("{core} @ {}", fmt(format_ns, s.start)));
                    }
                }
            }
            if prev_end.is_none_or(|pe| s.end > pe) {
                prev_end = Some(s.end);
            }
        }
        if hit {
            cores.push(core.to_string());
        }
    }
    if overlaps == 0 {
        return None;
    }
    let ratio = overlaps as f64 / total.max(1) as f64;
    let severity = if ratio > OVERLAP_ERROR_RATIO { "error" } else { "warning" };
    let n_cores = cores.len();
    cores.sort();
    Some(check(
        CHECK_CORE_INTERVAL_OVERLAP,
        severity,
        format!(
            "{} task slice(s) overlap in time on the same core ({}% of slices on {n_cores} core(s)). Two tasks \
             cannot run at once on one core, so the reconstructed schedule is inconsistent here.",
            commas(overlaps as i64),
            round_half_up(ratio * 100.0, 1),
        ),
        Check {
            affected_range: rng,
            affected_entities: cores,
            evidence_refs: ev,
            metric_limitations: vec![
                "Core Utilization",
                "Core Time Breakdown",
                "Preemption Chain Analysis",
                "Response Time",
            ],
        },
    ))
}

fn check_unknown_cores(t: &BtfTrace) -> Option<Value> {
    let bad: Vec<String> = t
        .core_names
        .iter()
        .filter(|name| match VALID_CORE_RE.captures(strip(name)) {
            Some(c) => !c[1].parse::<u32>().is_ok_and(|n| n <= 31),
            None => true,
        })
        .cloned()
        .collect();
    if bad.is_empty() {
        return None;
    }
    let head: Vec<&str> = bad.iter().take(8).map(String::as_str).collect();
    Some(check(
        CHECK_UNKNOWN_CORE,
        "warning",
        format!(
            "Core identifier(s) outside the valid 0-31 range or in an unexpected format: {}.",
            head.join(", ")
        ),
        Check {
            affected_entities: bad,
            metric_limitations: vec!["Core Migrations", "Core Affinity", "Task × Core"],
            ..Default::default()
        },
    ))
}

/// `v is True or v == 1 or str(v).strip().lower() in ("1", "true", "yes")`
/// for a meta string (`None` reads as `"None"`).
fn meta_flag(v: Option<&String>) -> bool {
    v.is_some_and(|s| matches!(lower(strip(s)).as_str(), "1" | "true" | "yes"))
}

fn check_task_identity(t: &BtfTrace) -> Option<Value> {
    let overflow = ["taskTableOverflow", "task_table_overflow"].iter().any(|k| meta_flag(t.meta.get(*k)));
    let names: Vec<&String> = if t.task_repr.is_empty() { t.tasks.iter().collect() } else { t.task_repr.values().collect() };
    let placeholders = names
        .iter()
        .filter(|n| {
            let text = strip(n);
            text.is_empty() || PLACEHOLDER_TASK_RE.is_match(text)
        })
        .count();
    if !overflow && placeholders == 0 {
        return None;
    }
    let mut bits: Vec<String> = vec![];
    if overflow {
        bits.push("task-table overflow was flagged during capture".into());
    }
    if placeholders > 0 {
        bits.push(format!("{placeholders} task(s) have no readable name"));
    }
    let summary = bits.join("; ");
    let mut cs = summary.chars();
    let summary = match cs.next() {
        Some(c) => c.to_uppercase().collect::<String>() + cs.as_str(),
        None => String::new(),
    };
    Some(check(
        CHECK_MISSING_TASK_IDENTITY,
        "warning",
        format!("{summary}. Per-task attribution for those slices is unreliable."),
        lim(&["Top Tasks by CPU", "Task × Core", "Task Health"]),
    ))
}

fn check_unmatched_intervals(t: &BtfTrace) -> Option<Value> {
    let (n, n_stop) = (t.interval_unmatched_starts, t.interval_unmatched_stops);
    if n == 0 && n_stop == 0 {
        return None;
    }
    let mut bits: Vec<String> = vec![];
    if n > 0 {
        bits.push(format!("{} interval_start event(s) never received a matching interval_stop", commas(n as i64)));
    }
    if n_stop > 0 {
        bits.push(format!("{} interval_stop event(s) had no open interval_start", commas(n_stop as i64)));
    }
    Some(check(
        CHECK_UNMATCHED_INTERVALS,
        "warning",
        format!("{}. Those spans are dropped from interval statistics.", bits.join("; ")),
        lim(&["Interval Analysis", "Period / Jitter"]),
    ))
}

fn check_sync_pairing(t: &BtfTrace, format_ns: FormatNs) -> Option<Value> {
    if t.sync_issues.is_empty() {
        return None;
    }
    let ev: Vec<String> = t
        .sync_issues
        .iter()
        .take(EVIDENCE_CAP)
        .map(|i| {
            let kind = if !i.kind.is_empty() {
                i.kind.as_str()
            } else if !i.detail.is_empty() {
                i.detail.as_str()
            } else {
                "issue"
            };
            format!("{kind} @ {}", fmt(format_ns, i.time_ns))
        })
        .collect();
    Some(check(
        CHECK_SYNC_PAIRING,
        "warning",
        format!(
            "{} mutex/semaphore pairing issue(s) (orphan give, unmatched take, or lock held across a migration).",
            commas(t.sync_issues.len() as i64)
        ),
        Check {
            evidence_refs: ev,
            metric_limitations: vec!["Mutex / Semaphore", "Mutex Blocking", "Waiter × Owner", "Priority Inheritance"],
            ..Default::default()
        },
    ))
}

/// `collect_trace_quality_warnings(trace)` (trace_quality.py). Parsed meta
/// values are always strings, so the `traceQuality` dict branch never runs.
pub fn collect_trace_quality_warnings(t: &BtfTrace) -> Vec<String> {
    const RING: &str = "Trace ring buffer overflow — oldest events may be missing.";
    const TABLE: &str = "Task table overflow — tracing was disabled for new tasks.";
    const TRUNC: &str = "Trace was truncated before normal stop.";
    let mut out: Vec<String> = vec![];
    for key in ["_version_warning", "_versionWarning", "_trace_quality_warning", "_traceQualityWarning"] {
        if let Some(m) = t.meta.get(key).filter(|m| !m.is_empty()) {
            out.push(strip(m).to_string());
        }
    }
    if let Some(flags) = meta_or(t, &["traceQuality", "trace_quality"]) {
        let f = strip(flags);
        if !f.is_empty() {
            out.push(f.to_string());
        }
    }
    for (key, msg) in [("ringOverflow", RING), ("taskTableOverflow", TABLE), ("truncated", TRUNC)] {
        if meta_flag(t.meta.get(key)) {
            out.push(msg.to_string());
        }
    }
    if let Some(comment) = t.meta.get("comment").filter(|c| !c.is_empty()) {
        let c = lower(comment);
        if c.contains("overflow") || c.contains("truncat") {
            let line = strip(comment).to_string();
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    out.into_iter().filter(|l| !l.is_empty() && seen.insert(l.clone())).collect()
}

/// One kind of capture problem and what it puts in doubt.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityGroup {
    pub title: String,
    pub lines: Vec<String>,
    pub affected: &'static [&'static str],
}

/// `trace_quality_report(trace)`: (summary, groups); both empty when all is well.
pub fn trace_quality_report(t: &BtfTrace) -> (String, Vec<QualityGroup>) {
    type Kind = (&'static str, &'static [&'static str], &'static [&'static str]);
    const KINDS: [Kind; 5] = [
        ("Incomplete Capture", &["ringoverflow", "tasktableoverflow", "truncated", "overflow", "truncat"], &["Timeline Anomalies", "Worst Events", "Response Time", "AI conclusions"]),
        ("Missing Event Type", &["sti", "instrument", "missing event"], &["Off-CPU Gap", "Mutex Blocking", "Waiter × Owner", "Dispatch latency"]),
        ("Invalid Pairing", &["pair", "unmatched", "interval"], &["Period / Jitter", "Recurring Patterns", "Intervals"]),
        ("Timestamp Order", &["order", "timestamp", "version"], &["All time-ordered statistics", "Critical Path"]),
        ("Unsupported Measurement", &["unsupported", "not instrumented"], &["Response Time", "Task Health", "Priority Inheritance"]),
    ];
    let warnings = collect_trace_quality_warnings(t);
    let mut groups: Vec<QualityGroup> = vec![];
    for line in &warnings {
        let low = lower(line);
        let k = KINDS.iter().find(|k| k.1.iter().any(|n| low.contains(n))).unwrap_or(&KINDS[0]);
        match groups.iter_mut().find(|g| g.title == k.0) {
            Some(g) => g.lines.push(line.clone()),
            None => groups.push(QualityGroup { title: k.0.into(), lines: vec![line.clone()], affected: k.2 }),
        }
    }
    (warnings.join(" · "), groups)
}

fn check_truncation(t: &BtfTrace) -> Option<Value> {
    let w = collect_trace_quality_warnings(t);
    if w.is_empty() {
        return None;
    }
    Some(check(
        CHECK_CAPTURE_TRUNCATION,
        "warning",
        w.join(" "),
        lim(&["Timeline Anomalies", "Worst Events", "Response Time", "Execution Time Per Slice"]),
    ))
}

fn check_long_gap(segs: &[&TaskSegment], lo: Option<i64>, hi: Option<i64>, t: &BtfTrace, format_ns: FormatNs) -> Option<Value> {
    if segs.len() < 2 {
        return None;
    }
    let span_lo = lo.unwrap_or(t.time_min);
    let span_hi = hi.unwrap_or(t.time_max);
    if span_hi <= span_lo {
        return None;
    }
    let span = span_hi - span_lo;
    let mut ordered: Vec<&TaskSegment> = segs.to_vec();
    ordered.sort_by_key(|s| s.start);
    let (mut gap, mut gap_lo, mut gap_hi) = (0i64, 0i64, 0i64);
    let mut covered = ordered[0].end;
    for s in &ordered[1..] {
        if s.start > covered {
            let g = s.start - covered;
            if g > gap {
                (gap, gap_lo, gap_hi) = (g, covered, s.start);
            }
        }
        if s.end > covered {
            covered = s.end;
        }
    }
    if gap as f64 <= span as f64 * LONG_GAP_SPAN_FRACTION {
        return None;
    }
    let pct = (gap as f64 / span as f64 * 100.0 + 0.5).floor() as i64;
    Some(check(
        CHECK_LONG_GAP,
        "info",
        format!(
            "No task was scheduled for {} ({pct}% of the analysed span). This may be genuine \
             idle time or a gap in the capture; rates and utilization include it in the denominator.",
            fmt(format_ns, gap)
        ),
        Check {
            affected_range: Some((gap_lo, gap_hi)),
            metric_limitations: vec!["Scheduling Load Over Time", "Core Utilization"],
            ..Default::default()
        },
    ))
}

fn channels_lower(t: &BtfTrace) -> HashSet<String> {
    t.sti_channels.iter().map(|c| lower(c)).collect()
}

fn has_sync_channels(ch: &HashSet<String>) -> bool {
    ["mutex", "sem", "queue"].iter().any(|c| ch.contains(*c))
}

/// `{s.core for s in segs} or set(trace.core_names)` (only its size is used).
fn scope_core_count(t: &BtfTrace, segs: &[&TaskSegment]) -> usize {
    let cores: HashSet<&str> = segs.iter().map(|s| &*s.core).collect();
    if cores.is_empty() {
        t.core_names.iter().collect::<HashSet<_>>().len()
    } else {
        cores.len()
    }
}

fn check_prerequisites(t: &BtfTrace, segs: &[&TaskSegment], lo: Option<i64>, hi: Option<i64>) -> Option<Value> {
    let ch = channels_lower(t);
    let ticks = scoped_times(&t.tick_sti_times, lo, hi);
    let mut missing: Vec<&str> = vec![];
    let mut limits: Vec<&'static str> = vec![];
    if ticks.is_empty() {
        missing.push("no TICK events");
        limits.push("Trace Health (TICK)");
    }
    if !t.has_sync_object_instrumentation && !has_sync_channels(&ch) {
        missing.push("no mutex/semaphore/queue STI events");
        limits.extend(["Mutex / Semaphore", "Mutex Blocking", "Waiter × Owner"]);
    }
    if t.interval_ids.is_empty() && !ch.contains("interval_start") {
        missing.push("no interval_start/stop events");
        limits.push("Interval Analysis");
    }
    if !t.has_priority_instrumentation {
        missing.push("no priority (create pri:/set_priority) events");
        limits.push("Priority Inheritance");
    }
    if scope_core_count(t, segs) < 2 {
        missing.push("single core in scope");
        limits.extend(["Core Migrations", "Core Affinity", "Load Balance Score"]);
    }
    if missing.is_empty() {
        return None;
    }
    Some(check(
        CHECK_METRIC_PREREQUISITES,
        "info",
        format!("Some metrics need event types this trace does not contain: {}.", missing.join("; ")),
        lim(&limits),
    ))
}

/// `_metric_availability(trace, segs, lo, hi, checks)`.
fn metric_availability(t: &BtfTrace, segs: &[&TaskSegment], lo: Option<i64>, hi: Option<i64>, ids: &HashSet<String>) -> Vec<Value> {
    let ch = channels_lower(t);
    let n_cores = scope_core_count(t, segs);
    let (mut has_resume, mut has_suspend, mut has_affinity) = (false, false, false);
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let note = strip(&ev.note);
        let lifecycle = LIFECYCLE_PREFIX_RE.captures(note).filter(|c| &c[2] != "/");
        if let Some(c) = lifecycle {
            if lower(&c[1]) == "resume" {
                has_resume = true;
            } else {
                has_suspend = true;
            }
        } else if AFFINITY_SET_RE.is_match(note) {
            has_affinity = true;
        }
    }
    let mut out: Vec<Value> = vec![];
    let mut add = |metric: &str, state: &str, reason: String| {
        out.push(json!({"metric": metric, "state": state, "reason": reason}));
    };
    let (av, li, un) = (AVAILABILITY_AVAILABLE, AVAILABILITY_LIMITED, AVAILABILITY_UNAVAILABLE);
    let s = |x: &str| x.to_string();

    const EXEC: &str = "Execution Time / Off-CPU Gap";
    if segs.is_empty() {
        add(EXEC, un, s("no task slices in scope"));
    } else if !t.open_at_end_tasks.is_empty() || ids.contains(CHECK_CAPTURE_TRUNCATION) {
        add(EXEC, li, s("slices still open at trace end are left out of slice samples"));
    } else {
        add(EXEC, av, String::new());
    }
    const DISPATCH: &str = "Dispatch / Scheduling Latency";
    if t.task_create_times.is_empty() && !has_resume {
        add(DISPATCH, un, s("no task create or named resume events"));
    } else if !has_resume {
        add(DISPATCH, li, s("create→first run only; no named resume events"));
    } else {
        add(DISPATCH, av, String::new());
    }
    const IRQ: &str = "Interrupt Latency";
    let irq_rows = irq_latency_rows_for(t, lo, hi);
    let irq_rejected = irq_latency_rejected_count(t, lo, hi);
    if irq_rows.is_empty() && irq_rejected == 0 {
        add(IRQ, un, s("no interrupt_latency STI samples"));
    } else if irq_rows.is_empty() {
        add(IRQ, un, s("interrupt_latency STI notes are malformed"));
    } else if irq_rejected > 0 {
        add(IRQ, li, format!("{irq_rejected} malformed interrupt_latency note(s) excluded"));
    } else {
        add(IRQ, av, String::new());
    }
    if n_cores < 2 {
        add("Core Migrations", un, s("single core in scope"));
    } else {
        add("Core Migrations", av, String::new());
    }
    if !has_affinity {
        add("Core Affinity", un, s("no affinity_set events"));
    } else {
        add("Core Affinity", av, String::new());
    }
    if !t.has_priority_instrumentation {
        add("Priority Inheritance", un, s("no create pri:/set_priority events"));
    } else {
        add("Priority Inheritance", av, String::new());
    }
    const SYNC: &str = "Mutex / Semaphore / Queue";
    if !t.has_sync_object_instrumentation && !has_sync_channels(&ch) {
        add(SYNC, un, s("no mutex/semaphore/queue events"));
    } else if ids.contains(CHECK_SYNC_PAIRING) {
        add(SYNC, li, s("pairing issues leave some spans unpaired"));
    } else {
        add(SYNC, av, String::new());
    }
    if t.interval_ids.is_empty() && !ch.contains("interval_start") {
        add("Interval Analysis", un, s("no interval_start/stop events"));
    } else if ids.contains(CHECK_UNMATCHED_INTERVALS) {
        add("Interval Analysis", li, s("unmatched interval start/stop events"));
    } else {
        add("Interval Analysis", av, String::new());
    }
    if !has_suspend {
        add("Suspended time", un, s("no named suspend events"));
    } else {
        add("Suspended time", av, String::new());
    }
    if scoped_times(&t.tick_sti_times, lo, hi).is_empty() {
        add("Trace Health (TICK)", un, s("no TICK events"));
    } else {
        add("Trace Health (TICK)", av, String::new());
    }
    out
}

/// `metric_availability_lines(result)`.
pub fn metric_availability_lines(result: &Value) -> Vec<String> {
    let mut lines = vec![];
    for a in result.get("metric_availability").and_then(Value::as_array).into_iter().flatten() {
        if a.get("state").and_then(Value::as_str) == Some(AVAILABILITY_AVAILABLE) {
            continue;
        }
        let gs = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let reason = if gs("reason").is_empty() { String::new() } else { format!(" — {}", gs("reason")) };
        lines.push(format!("{}: {}{reason}", gs("metric"), gs("state")));
    }
    lines
}

/// `build_trace_health_result(trace, lo, hi, format_ns=...)`.
pub fn build_trace_health_result(t: Option<&BtfTrace>, lo: Option<i64>, hi: Option<i64>, format_ns: FormatNs) -> Value {
    let Some(t) = t else {
        return json!({
            "status": STATUS_INSUFFICIENT,
            "checks": [check(CHECK_EMPTY_TRACE, "error", "No trace is loaded.".into(), lim(&["All statistics"]))],
            "issue_count": 1,
            "metric_limitations": ["All statistics"],
            "metric_availability": [],
            "scoped": false,
        });
    };
    let segs = scoped_segments(t, lo, hi);
    let sti_times: Vec<i64> = t.sti_events.iter().map(|e| e.time).collect();
    let sti = scoped_times(&sti_times, lo, hi);

    let mut checks: Vec<Value> = vec![];
    if let Some(e) = check_empty(&segs, &sti) {
        checks.push(e);
    } else {
        let candidates = [
            check_units(t),
            check_skips(t),
            check_core_overlap(&segs, format_ns),
            check_unknown_cores(t),
            check_task_identity(t),
            check_unmatched_intervals(t),
            check_sync_pairing(t, format_ns),
            check_truncation(t),
            check_long_gap(&segs, lo, hi, t, format_ns),
            check_prerequisites(t, &segs, lo, hi),
        ];
        checks.extend(candidates.into_iter().flatten());
    }
    let sev = |c: &Value| c["severity"].as_str().unwrap_or("").to_string();
    let cid = |c: &Value| c["id"].as_str().unwrap_or("").to_string();
    checks.sort_by(|a, b| (-severity_rank(&sev(a)), cid(a)).cmp(&(-severity_rank(&sev(b)), cid(b))));

    let sevs: BTreeSet<String> = checks.iter().map(sev).collect();
    let status = if sevs.contains("error") {
        STATUS_INSUFFICIENT
    } else if sevs.contains("warning") {
        STATUS_CAUTION
    } else {
        STATUS_PASS
    };
    let mut limitations: Vec<Value> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    for c in &checks {
        for m in c["metric_limitations"].as_array().into_iter().flatten() {
            let m = m.as_str().unwrap_or("").to_string();
            if seen.insert(m.clone()) {
                limitations.push(json!(m));
            }
        }
    }
    let issue_count = checks.iter().filter(|c| matches!(sev(c).as_str(), "warning" | "error")).count();
    let ids: HashSet<String> = checks.iter().map(cid).collect();
    let availability = metric_availability(t, &segs, lo, hi, &ids);
    let mut out = Map::new();
    out.insert("status".into(), json!(status));
    out.insert("checks".into(), Value::Array(checks));
    out.insert("issue_count".into(), json!(issue_count));
    out.insert("metric_limitations".into(), Value::Array(limitations));
    out.insert("metric_availability".into(), Value::Array(availability));
    out.insert("scoped".into(), json!(lo.is_some() || hi.is_some()));
    Value::Object(out)
}

/// `trace_health_summary(result)`.
pub fn trace_health_summary(result: Option<&Value>) -> String {
    let Some(r) = result.filter(|r| crate::ai::truthy(r)) else { return "Trace health: unknown".into() };
    let status = trace_health_status_label(r.get("status").and_then(Value::as_str).unwrap_or(""));
    let n = r.get("issue_count").and_then(Value::as_i64).unwrap_or(0);
    if n == 0 {
        format!("Trace health: {status}")
    } else {
        format!("Trace health: {status} · {n} issue(s)")
    }
}
