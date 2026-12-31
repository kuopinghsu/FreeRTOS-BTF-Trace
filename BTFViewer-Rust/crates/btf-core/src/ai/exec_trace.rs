//! Trace-reading Balanced tools (`query_raw_metric`, `search_timeline_hits`).
//!
//! Ported from BTFViewer/btf_viewer_pkg/ai_tools.py (`query_raw_metric`,
//! `search_timeline_hits`, `resolve_task_key`, `task_lookup_keys`, …) and the
//! Find engine they call (`mvvm/find_logic.py::recompute_find_hits`,
//! `parser.py::_matching_tag_channels`). Results are the Python
//! `tool_result_payload(ok, message, data=…)` dicts with the same key order
//! and int-vs-float typing; checked by tools/ai_exec_trace_parity.sh.
//!
//! Regex Find runs Python `re` patterns on the `regex` crate through
//! [`PyRegex`], which applies Python's parse rules; constructs `regex` cannot
//! express (look-around, back-references, possessive / atomic, `x` / `a`
//! flags, `\N{..}`) report "Regex error" where Python would search.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::{Regex, RegexBuilder};
use serde_json::{json, Map, Value};

use super::tools::{js_quote, normalize_raw_metric, tool_result_payload};
use crate::compare::pyfmt::{lower, strip};
use crate::model::{BtfTrace, PriorityEpisode};
use crate::names::{task_display_name, task_merge_key};
use crate::plot::misc::{tag_channel_label, tag_chart_preferences, tag_plain_label};
use crate::stats::common::{int_mean, nearest_rank_index, py_fsum, py_round};
use crate::stats::triage::round_to;

/// `_MAX_RAW_METRIC_ROWS`
pub(crate) const MAX_RAW_METRIC_ROWS: usize = 40;
/// `_MAX_SEARCH_HITS`
pub(crate) const MAX_SEARCH_HITS: usize = 40;
/// `config._MAX_FIND_REGEX_LEN`
const MAX_FIND_REGEX_LEN: usize = 200;

static TASK_ID_SUFFIX_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(\d+)\]\s*$").unwrap());
static BRACKET_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A\[\d+\]\z").unwrap());
static TASK_EMBEDDED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"([A-Za-z_][\w]*\[\d+\])").unwrap());
static CORE_SUFFIX_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\s*\((?:core\s*)?\d+\)\s*$").unwrap());
static TASK_LIFE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(create|delete|suspend|resume)\b").unwrap());
/// Python `str.isdigit()` beyond ASCII: decimal digits plus the
/// superscript / subscript digits (Numeric_Type=Digit).
static PY_DIGIT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[\p{Nd}\u{00B2}\u{00B3}\u{00B9}\u{2070}\u{2074}-\u{2079}\u{2080}-\u{2089}]+$").unwrap());

// ---------------------------------------------------------------------------
// Small Python-semantics helpers
// ---------------------------------------------------------------------------

/// `tool_result_payload(ok, message, data=data)`.
fn payload(ok: bool, message: &str, data: Map<String, Value>) -> Value {
    let mut out = tool_result_payload(ok, message);
    out["data"] = Value::Object(data);
    out
}

/// Python `str.isdigit()`.
fn py_isdigit(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    s.bytes().all(|b| b.is_ascii_digit()) || PY_DIGIT_RE.is_match(s)
}

/// `float(int)` as Python stores it: the nearest double, integral for every
/// |v| >= 2**53, so the exact value fits an i128.
fn as_float_int(v: i64) -> i128 {
    (v as f64) as i128
}

/// `_in_time_range(t, lo, hi)`: `lo <= float(t) <= hi` (Python compares a
/// float with an int exactly).
pub(crate) fn in_time_range(t: i64, lo: Option<i64>, hi: Option<i64>) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => {
            let v = as_float_int(t);
            lo as i128 <= v && v <= hi as i128
        }
        _ => true,
    }
}

/// `_overlaps_range(start, stop, lo, hi)`: `float(stop) > lo and float(start) < hi`.
pub(crate) fn overlaps_range(start: i64, stop: i64, lo: Option<i64>, hi: Option<i64>) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => as_float_int(stop) > lo as i128 && as_float_int(start) < hi as i128,
        _ => true,
    }
}

fn scope_value(lo: Option<i64>, hi: Option<i64>) -> Value {
    match (lo, hi) {
        (Some(lo), Some(hi)) => json!({"lo": lo, "hi": hi}),
        _ => Value::Null,
    }
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !v.contains(&s) {
        v.push(s);
    }
}

// ---------------------------------------------------------------------------
// Task resolution (`resolve_task_key`, `task_lookup_keys`)
// ---------------------------------------------------------------------------

/// `normalize_task_lookup_query`: `Low[266] (Core 0)` → `Low[266]`.
pub fn normalize_task_lookup_query(task_name_or_id: &str) -> String {
    let text = strip(task_name_or_id);
    if text.is_empty() {
        return String::new();
    }
    let subbed = CORE_SUFFIX_RE.replace_all(text, "");
    let s = strip(&subbed);
    let stripped = if s.is_empty() { text } else { s };
    match TASK_EMBEDDED_RE.captures(stripped) {
        Some(c) => c[1].to_string(),
        None => stripped.to_string(),
    }
}

/// `_task_match_aliases`: display name / id / merge-key spellings of *raw*.
fn task_match_aliases(raw: &str) -> Vec<String> {
    let text = strip(raw);
    if text.is_empty() {
        return vec![];
    }
    let mut aliases: Vec<String> = vec![text.to_string()];
    if let Some(rest) = text.strip_prefix('\0') {
        if let Some(p) = rest.find('\0') {
            let (tid, name) = (&rest[..p], &rest[p + 1..]);
            if !name.is_empty() && name != "TICK" {
                aliases.push(format!("{name}[{tid}]"));
                aliases.push(name.to_string());
                aliases.push(tid.to_string());
            } else if !name.is_empty() {
                aliases.push(name.to_string());
            }
        }
        aliases.retain(|a| !a.is_empty());
        return aliases;
    }
    if let Some(c) = TASK_ID_SUFFIX_RE.captures(text) {
        let tid = &c[1];
        if !tid.is_empty() {
            aliases.push(tid.to_string());
        }
        let start = c.get(0).unwrap().start();
        let prefix = strip(&text[..start]);
        if !prefix.is_empty() {
            aliases.push(prefix.to_string());
        }
    }
    if py_isdigit(text) {
        aliases.push(format!("[{text}]"));
    }
    aliases.retain(|a| !a.is_empty());
    aliases
}

/// `task_lookup_keys`: candidate keys for a highlight target (each alias and
/// its lowercase form, first occurrence kept).
pub fn task_lookup_keys(task_name_or_id: &str) -> Vec<String> {
    let raw = strip(task_name_or_id);
    if raw.is_empty() {
        return vec![];
    }
    let mut keys = vec![];
    for alias in task_match_aliases(raw) {
        let low = lower(&alias);
        push_unique(&mut keys, alias);
        push_unique(&mut keys, low);
    }
    keys
}

/// `resolve_task_key`: the best matching task / merge key from *candidates*.
pub fn resolve_task_key(task_name_or_id: &str, candidates: &[String]) -> Option<String> {
    let raw = strip(task_name_or_id);
    if raw.is_empty() {
        return None;
    }
    let names: Vec<&str> = candidates.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect();
    if names.is_empty() {
        return None;
    }
    let mut queries = vec![raw.to_string()];
    let norm = normalize_task_lookup_query(raw);
    if !norm.is_empty() && !queries.contains(&norm) {
        queries.push(norm);
    }
    let exact: HashSet<&str> = names.iter().copied().collect();
    // `{n.lower(): n}`: the last candidate wins a shared lowercase key.
    let mut by_lower: HashMap<String, &str> = HashMap::new();
    for n in &names {
        by_lower.insert(lower(n), n);
    }
    let mut by_alias: IndexMap<String, Vec<&str>> = IndexMap::new();
    for name in &names {
        for alias in task_match_aliases(name) {
            let bucket = by_alias.entry(lower(&alias)).or_default();
            if !bucket.contains(name) {
                bucket.push(name);
            }
        }
    }
    // A trace lists a task under several spellings (merge key, display name).
    let only_task = |hits: &[&str]| -> Option<String> {
        let mk = task_merge_key(hits.first()?);
        if hits.iter().any(|h| task_merge_key(h) != mk) {
            return None;
        }
        Some(hits.iter().find(|h| !h.starts_with('\0')).unwrap_or(&hits[0]).to_string())
    };
    for want in &queries {
        if exact.contains(want.as_str()) {
            return Some(want.clone());
        }
        let want_l = lower(want);
        if let Some(n) = by_lower.get(&want_l) {
            return Some(n.to_string());
        }
        if let Some(hits) = by_alias.get(&want_l) {
            if let Some(only) = only_task(hits) {
                return Some(only);
            }
            if py_isdigit(want) {
                return Some(hits[0].to_string());
            }
        }
        if super::tools::CORE_NUM_RE.is_match(want) || super::tools::CORE_SHORT_RE.is_match(want) {
            continue; // an id or a core, not a part of some task's name
        }
        let mut prefix: Vec<&str> = vec![];
        let mut contains: Vec<&str> = vec![];
        for (alias, origs) in &by_alias {
            if alias.starts_with(&want_l) {
                prefix.extend(origs);
            }
            if alias.contains(&want_l) {
                contains.extend(origs);
            }
        }
        if let Some(only) = only_task(&prefix).or_else(|| only_task(&contains)) {
            return Some(only);
        }
    }
    None
}

/// `_task_mention_re`: matches text that mentions a task by label, name or
/// `tid:<id>`. The bare id is no mention: it is also a part of pointers and
/// other numbers. `None`: nothing to look for.
fn task_mention_re(labels: &[&str]) -> Option<Regex> {
    let mut parts: Vec<String> = vec![];
    for alias in labels.iter().flat_map(|l| task_match_aliases(l)) {
        if py_isdigit(&alias) {
            let Ok(id) = alias.parse::<u128>() else { continue };
            push_unique(&mut parts, format!(r"\btid:(?:0*{alias}|0x0*{id:x})(?:[^0-9a-z]|$)"));
        } else if !alias.starts_with('\0') && !BRACKET_ID_RE.is_match(&alias) {
            // CS is not a mention of CS[4] in "CS[14]".
            let after = r"(?:[^A-Za-z0-9_\[]|$|\[(?:\D|$|\d+(?:[^\d\]]|$)))";
            push_unique(&mut parts, format!("(?:^|[^A-Za-z0-9_]){}{after}", regex::escape(&alias)));
        }
    }
    if parts.is_empty() {
        return None;
    }
    Regex::new(&format!("(?i){}", parts.join("|"))).ok()
}

/// `_task_candidates_from_trace`: task list, segment-map keys, then the
/// task_repr values and keys.
pub(crate) fn task_candidates_from_trace(t: &BtfTrace) -> Vec<String> {
    let mut names: Vec<String> = t.tasks.clone();
    names.extend(t.seg_map_by_merge_key.keys().cloned());
    names.extend(t.task_repr.values().filter(|v| !v.is_empty()).cloned());
    names.extend(t.task_repr.keys().cloned());
    names
}

/// `_medium_labels(ep)`.
pub(crate) fn medium_labels(ep: &PriorityEpisode) -> Vec<Value> {
    ep.medium_tasks
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| json!(s))
        .collect()
}

// ---------------------------------------------------------------------------
// query_raw_metric
// ---------------------------------------------------------------------------

fn irq_latency_metric(t: &BtfTrace, metric_id: &str, lo: Option<i64>, hi: Option<i64>) -> Value {
    use crate::stats::timing::{
        format_irq_latency_rejected, irq_latency_rejected_count, irq_latency_rows_for,
        irq_latency_summary,
    };
    let rows = irq_latency_rows_for(t, lo, hi);
    let summary = irq_latency_summary(&rows);
    let rejected = irq_latency_rejected_count(t, lo, hi);
    let rejected_note = format_irq_latency_rejected(rejected);
    let groups: Vec<Value> = rows
        .iter()
        .take(MAX_RAW_METRIC_ROWS)
        .map(|r| {
            json!({
                "core": r.core,
                "irq": r.irq,
                "count": r.count,
                "min_ns": r.min_ns,
                "avg_ns": r.avg_ns,
                "p50_ns": r.p50_ns,
                "p95_ns": r.p95_ns,
                "p99_ns": r.p99_ns,
                "max_ns": r.max_ns,
                "jitter_ns": r.jitter_ns,
                "worst_time": r.worst_time,
                "hz": r.hz,
            })
        })
        .collect();
    let summary_v = match &summary {
        Some(s) => json!({
            "groups": s.groups,
            "samples": s.samples,
            "worst_core": s.worst_core,
            "worst_irq": s.worst_irq,
            "worst_max_ns": s.worst_max_ns,
            "worst_p99_ns": s.worst_p99_ns,
            "worst_jitter_ns": s.worst_jitter_ns,
            "worst_time": s.worst_time,
            "min_ns": s.min_ns,
        }),
        None => Value::Null,
    };
    let mut note = "Durations are nanoseconds from STI note ticks/Hz. \
                    Marker time is the later trace write, not interrupt entry. \
                    Max is an observed maximum, not a guaranteed bound."
        .to_string();
    if !rejected_note.is_empty() {
        note.push(' ');
        note.push_str(&rejected_note);
    }
    let mut data = Map::new();
    data.insert("metric".into(), json!(metric_id));
    data.insert("scope".into(), scope_value(lo, hi));
    data.insert("aggregate".into(), json!(true));
    data.insert("count".into(), json!(summary.as_ref().map(|s| s.samples).unwrap_or(0)));
    data.insert("rejected".into(), json!(rejected));
    data.insert("groups".into(), Value::Array(groups));
    data.insert("summary".into(), summary_v);
    data.insert("truncated".into(), json!(rows.len() > MAX_RAW_METRIC_ROWS));
    data.insert("note".into(), json!(note));
    let mut message = match &summary {
        None => "no interrupt_latency samples in scope".to_string(),
        Some(s) => format!(
            "{} interrupt latency sample(s); worst {} IRQ {}",
            s.samples, s.worst_core, s.worst_irq
        ),
    };
    if !rejected_note.is_empty() {
        message = format!("{message}. {rejected_note}");
    }
    payload(true, &message, data)
}

/// Rows / count / truncated tail shared by the list-shaped metrics.
fn put_rows(data: &mut Map<String, Value>, key: &str, rows: Vec<Value>, max_rows: usize) -> usize {
    let n = rows.len();
    data.insert(key.into(), Value::Array(rows.into_iter().take(max_rows).collect()));
    data.insert("count".into(), json!(n));
    data.insert("truncated".into(), json!(n > max_rows));
    n
}

/// `query_raw_metric(trace, task, metric, lo=, hi=, findings_text=)`: per-task
/// samples for *metric* as a tool-result payload.
pub fn query_raw_metric(
    t: &BtfTrace,
    task: &str,
    metric: &str,
    lo: Option<i64>,
    hi: Option<i64>,
    findings_text: &str,
) -> Value {
    query_raw_metric_rows(t, task, metric, lo, hi, findings_text, MAX_RAW_METRIC_ROWS)
}

/// [`query_raw_metric`] with the lists cut to *max_rows* (Python's `max_rows=`):
/// `usize::MAX` is for callers that calculate with them.
pub(crate) fn query_raw_metric_rows(
    t: &BtfTrace,
    task: &str,
    metric: &str,
    lo: Option<i64>,
    hi: Option<i64>,
    findings_text: &str,
    max_rows: usize,
) -> Value {
    let metric_id = normalize_raw_metric(metric);
    if metric_id.is_empty() {
        return tool_result_payload(
            false,
            &format!("metric must be one of: {}", super::spec_list("raw_metric_names").join(", ")),
        );
    }
    if metric_id == "interrupt_latency" {
        return irq_latency_metric(t, &metric_id, lo, hi);
    }
    if metric_id == "findings" && strip(task) == "*" {
        // Suggested for a finding that names no task.
        let lines: Vec<Value> = super::prompt::py_splitlines(findings_text)
            .into_iter()
            .filter(|line| !strip(line).is_empty())
            .map(|line| json!(line))
            .collect();
        let mut data = Map::new();
        data.insert("task".into(), json!("*"));
        data.insert("metric".into(), json!(metric_id));
        data.insert("scope".into(), scope_value(lo, hi));
        let n = put_rows(&mut data, "rows", lines, MAX_RAW_METRIC_ROWS);
        return payload(true, &format!("{n} finding line(s)"), data);
    }
    let Some(resolved) = resolve_task_key(strip(task), &task_candidates_from_trace(t)) else {
        return tool_result_payload(false, &format!("Unknown task {}", js_quote(task)));
    };
    let mk = task_merge_key(&resolved);
    let label = t
        .task_repr
        .get(&mk)
        .filter(|s| !s.is_empty())
        .or_else(|| t.task_repr.get(&resolved).filter(|s| !s.is_empty()))
        .cloned()
        .unwrap_or_else(|| resolved.clone());
    let mut data = Map::new();
    data.insert("task".into(), json!(label));
    data.insert("task_key".into(), json!(mk));
    data.insert("metric".into(), json!(metric_id));
    data.insert("scope".into(), scope_value(lo, hi));

    match metric_id.as_str() {
        "findings" => {
            let mention = task_mention_re(&[&label, &resolved, &task_display_name(&label)]);
            let hits: Vec<Value> = super::prompt::py_splitlines(findings_text)
                .into_iter()
                .filter(|line| mention.as_ref().is_some_and(|m| m.is_match(line)))
                .map(|line| json!(line))
                .collect();
            let n = put_rows(&mut data, "rows", hits, MAX_RAW_METRIC_ROWS);
            payload(true, &format!("{n} finding line(s) mentioning {label}"), data)
        }
        "priority_inheritance" => {
            let mut eps: Vec<&PriorityEpisode> = t
                .priority_episodes_by_mk
                .get(&mk)
                .map(|v| v.iter().collect())
                .unwrap_or_default();
            if eps.is_empty() {
                eps = t.priority_episodes.iter().filter(|ep| ep.mk == mk).collect();
            }
            let rows: Vec<Value> = eps
                .into_iter()
                .filter(|ep| overlaps_range(ep.start_ns, ep.stop_ns, lo, hi))
                .map(|ep| {
                    json!({
                        "start": ep.start_ns,
                        "stop": ep.stop_ns,
                        "duration": ep.stop_ns - ep.start_ns,
                        "base_pri": ep.base_pri,
                        "peak_pri": ep.peak_pri,
                        "inherited": ep.inherited,
                        "inversion_suspect": ep.inversion_suspect,
                        "medium_tasks": medium_labels(ep),
                        "pattern": ep.pattern,
                    })
                })
                .collect();
            let n = put_rows(&mut data, "episodes", rows, max_rows);
            payload(true, &format!("{n} priority inheritance episode(s) for {label}"), data)
        }
        "execution" => {
            let segs = t.seg_map_by_merge_key.get(&mk).map(|v| v.as_slice()).unwrap_or(&[]);
            let mut samples: Vec<Value> = vec![];
            let (mut total, mut max_dur) = (0i64, 0i64);
            let mut max_at: Option<i64> = None;
            for seg in segs {
                if !overlaps_range(seg.start, seg.end, lo, hi) {
                    continue;
                }
                let dur = match (lo, hi) {
                    (Some(l), Some(h)) => (seg.end.min(h) - seg.start.max(l)).max(0),
                    _ => seg.end - seg.start,
                };
                total += dur;
                if dur >= max_dur {
                    max_dur = dur;
                    max_at = Some(seg.start);
                }
                samples.push(json!({
                    "start": seg.start, "stop": seg.end, "duration": dur, "core": &*seg.core,
                }));
            }
            let n = samples.len();
            data.insert("count".into(), json!(n));
            data.insert("total".into(), json!(total));
            data.insert("max".into(), json!(max_dur));
            data.insert("max_at".into(), json!(max_at));
            data.insert(
                "mean".into(),
                if n > 0 { json!(total as f64 / n as f64) } else { json!(0) },
            );
            data.insert("slices".into(), Value::Array(samples.into_iter().take(max_rows).collect()));
            data.insert("truncated".into(), json!(n > max_rows));
            payload(true, &format!("{n} execution slice(s) for {label}"), data)
        }
        "migrations" => {
            let mut migs: Vec<&crate::model::MigrationEvent> = t
                .migrations_by_mk
                .get(&mk)
                .map(|v| v.iter().collect())
                .unwrap_or_default();
            if migs.is_empty() {
                migs = t.migrations.iter().filter(|m| m.merge_key == mk).collect();
            }
            let rows: Vec<Value> = migs
                .into_iter()
                .filter(|m| in_time_range(m.ns, lo, hi))
                .map(|m| json!({"time": m.ns, "from": m.from_core, "to": m.to_core}))
                .collect();
            let n = put_rows(&mut data, "events", rows, max_rows);
            payload(true, &format!("{n} migration(s) for {label}"), data)
        }
        "blocking" => {
            let mut segs: Vec<&crate::model::TaskSegment> = t
                .seg_map_by_merge_key
                .get(&mk)
                .map(|v| v.iter().collect())
                .unwrap_or_default();
            segs.sort_by_key(|s| s.start);
            let mut gaps: Vec<(i64, i64)> = vec![];
            for w in segs.windows(2) {
                let gap = w[1].start - w[0].end;
                if gap <= 0 || !in_time_range(w[1].start, lo, hi) {
                    continue;
                }
                gaps.push((w[1].start, gap));
            }
            let n = gaps.len();
            data.insert("count".into(), json!(n));
            data.insert("max".into(), json!(gaps.iter().map(|g| g.1).max().unwrap_or(0)));
            data.insert("total".into(), json!(gaps.iter().map(|g| g.1).sum::<i64>()));
            data.insert(
                "gaps".into(),
                Value::Array(
                    gaps.iter()
                        .take(max_rows)
                        .map(|(at, gap)| json!({"time": at, "start": at - gap, "gap": gap}))
                        .collect(),
                ),
            );
            data.insert("truncated".into(), json!(n > max_rows));
            payload(true, &format!("{n} off-CPU gap(s) for {label}"), data)
        }
        "activation" => activation_metric(t, &mk, &label, lo, hi, data),
        "ready_gap" => {
            use crate::stats::timing::{classify_offcpu_gaps, ready_gap_rows_from};
            let rows = ready_gap_rows_from(t, &classify_offcpu_gaps(t, lo, hi));
            match rows.into_iter().find(|r| r.mk == mk) {
                None => {
                    data.insert("count".into(), json!(0));
                    data.insert("aggregate".into(), json!(true));
                    payload(true, &format!("no ready-gap for {label} in scope"), data)
                }
                Some(r) => {
                    data.insert("aggregate".into(), json!(true));
                    data.insert("count".into(), json!(r.n));
                    data.insert("longest".into(), json!(r.longest));
                    data.insert("total".into(), json!(r.total));
                    data.insert("avg".into(), json!(r.avg));
                    data.insert("p95".into(), json!(r.p95));
                    data.insert("preempt_pct".into(), json!(round_to(r.preempt_pct, 1)));
                    payload(true, &format!("{} ready-gap(s) for {label}", r.n), data)
                }
            }
        }
        "switch_reason" => switch_reason_metric(t, &mk, &label, lo, hi, data),
        _ => sync_sti_metric(t, &resolved, &label, lo, hi, data, max_rows),
    }
}

/// `query_raw_metric` activation branch: release latency vs the fitted ideal
/// periodic grid (Fitted Periodic Deviation, raw ns).
fn activation_metric(
    t: &BtfTrace,
    mk: &str,
    label: &str,
    lo: Option<i64>,
    hi: Option<i64>,
    mut data: Map<String, Value>,
) -> Value {
    let evs = crate::stats::ux::harvest(t, lo, hi);
    let period = crate::stats::triage::analyze_task_periods(&evs, 3)
        .into_iter()
        .find(|p| p.mk == mk)
        .map(|p| p.expected_ns)
        .unwrap_or(0);
    let mut starts: Vec<i64> = evs
        .iter()
        .filter(|e| e.kind == "inter")
        .filter(|e| (if e.mk.is_empty() { &e.task } else { &e.mk }) == mk)
        .filter(|e| match (lo, hi) {
            (Some(l), Some(h)) => l <= e.start && e.start <= h,
            _ => true,
        })
        .map(|e| e.start)
        .collect();
    starts.sort_unstable();
    if period <= 0 || starts.len() < 3 {
        data.insert("count".into(), json!(starts.len()));
        data.insert("aggregate".into(), json!(true));
        data.insert("note".into(), json!("needs >= 3 activations and a detected period"));
        return payload(true, &format!("no periodic activation grid for {label}"), data);
    }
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
    // _sample_variability(errs)
    let mean = int_mean(&errs);
    let sigma = (py_fsum(errs.iter().map(|&v| {
        let d = v as f64 - mean;
        d * d
    })) / n as f64)
        .sqrt();
    data.insert("aggregate".into(), json!(true));
    data.insert("count".into(), json!(n));
    data.insert("min".into(), json!(errs[0]));
    data.insert("avg".into(), json!(py_round(mean)));
    data.insert("max".into(), json!(errs[n - 1]));
    data.insert("jitter".into(), json!(errs[n - 1] - errs[0]));
    data.insert("sigma".into(), json!(py_round(sigma)));
    data.insert("p50".into(), json!(errs[nearest_rank_index(n, 0.50)]));
    data.insert("p95".into(), json!(errs[nearest_rank_index(n, 0.95)]));
    data.insert("p99".into(), json!(errs[nearest_rank_index(n, 0.99)]));
    payload(true, &format!("activation latency grid for {label} ({n} activations)"), data)
}

/// `query_raw_metric` switch_reason branch: this task's `_switch_reason_rows` row.
fn switch_reason_metric(
    t: &BtfTrace,
    mk: &str,
    label: &str,
    lo: Option<i64>,
    hi: Option<i64>,
    mut data: Map<String, Value>,
) -> Value {
    use crate::stats::overview::{classify_offcpu_gaps, OffCpuKind};
    let gaps = classify_offcpu_gaps(t, lo, hi);
    let Some(gaps) = gaps.get(mk) else {
        data.insert("total".into(), json!(0));
        data.insert("aggregate".into(), json!(true));
        return payload(true, &format!("no off-CPU switches for {label} in scope"), data);
    };
    let span = match (lo, hi) {
        (Some(a), Some(b)) => (b - a).max(1),
        _ => (t.time_max - t.time_min).max(1),
    };
    let span_s = crate::timefmt::to_ns(span as f64, &t.time_scale) / 1_000_000_000.0;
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
    let total = gaps.len();
    let rate = if span_s > 0.0 { c[0] as f64 / span_s } else { 0.0 };
    data.insert("aggregate".into(), json!(true));
    data.insert("preempted".into(), json!(c[0]));
    data.insert("blocked".into(), json!(c[1]));
    data.insert("suspended".into(), json!(c[2]));
    data.insert("period_wait".into(), json!(c[3]));
    data.insert("unknown".into(), json!(c[4]));
    data.insert("total".into(), json!(total));
    data.insert("preempt_rate_per_s".into(), json!(round_to(rate, 3)));
    payload(true, &format!("{total} off-CPU switch(es) for {label}"), data)
}

/// `query_raw_metric` default branch: sync STI events whose note / target /
/// event mentions the task.
fn sync_sti_metric(
    t: &BtfTrace,
    resolved: &str,
    label: &str,
    lo: Option<i64>,
    hi: Option<i64>,
    mut data: Map<String, Value>,
    max_rows: usize,
) -> Value {
    let mention = task_mention_re(&[label, resolved, &task_display_name(label)]);
    let mut rows: Vec<Value> = vec![];
    for ev in &t.sti_events {
        if !in_time_range(ev.time, lo, hi) {
            continue;
        }
        let blob = format!("{} {} {}", ev.note, ev.target, ev.event);
        if !mention.as_ref().is_some_and(|m| m.is_match(&blob)) {
            continue;
        }
        rows.push(json!({
            "time": ev.time,
            "core": &*ev.core,
            "target": &*ev.target,
            "event": &*ev.event,
            "note": &*ev.note,
        }));
    }
    let n = put_rows(&mut data, "events", rows, max_rows);
    payload(true, &format!("{n} sync STI event(s) for {label}"), data)
}

// ---------------------------------------------------------------------------
// Find engine (mvvm/find_logic.py)
// ---------------------------------------------------------------------------

const FIND_MODES: [&str; 8] = [
    "contains", "exact", "regex", "migrations", "sti", "intervals", "lifecycle", "pointers",
];

/// `normalize_find_mode`: a combo label or key onto one of `_FIND_MODES`.
pub fn normalize_find_mode(mode: &str) -> &'static str {
    let key = lower(strip(mode));
    let key = match key.as_str() {
        "sti events" | "sti event" | "tags" | "tag" => "sti",
        k => k,
    };
    FIND_MODES.iter().copied().find(|m| *m == key).unwrap_or("contains")
}

/// Why a Python pattern did not compile.
#[derive(Debug, PartialEq)]
enum PyReError {
    /// `re.error` (or a construct the `regex` crate cannot express).
    Error,
    /// A non-`re.error` exception from `re.compile` (its `str(exc)`).
    Exception(&'static str),
}

/// Python `re._parser.MAXREPEAT`.
const PY_MAXREPEAT: u128 = 4_294_967_295;

#[derive(Clone, Copy, PartialEq)]
enum PyItem {
    /// Nothing yet in this alternative.
    None,
    /// An `AT` code (`^ $ \A \Z \b \B`): not repeatable.
    At,
    /// A repeat (`* + ? {m,n}`): repeating it is "multiple repeat".
    Repeat,
    Item,
}

/// Python `re` pattern → `regex`-crate pattern, following
/// `re/_parser.py`: the same patterns are rejected, and the syntax the two
/// dialects spell differently is rewritten (literal `{`, `{,n}`, `\Z`,
/// `$` before a final newline, `\s` incl. U+001C..U+001F, `\uXXXX`, octal
/// escapes, Python's flat character classes). Look-around, back-references,
/// conditionals, atomic groups, possessive repeats and the `x` / `a` flags
/// have no `regex` equivalent and are reported as errors.
struct PyRegex {
    c: Vec<char>,
    i: usize,
    out: String,
    multiline: bool,
    names: HashSet<String>,
}

impl PyRegex {
    fn translate(p: &str) -> Result<String, PyReError> {
        let mut tr = PyRegex { c: p.chars().collect(), i: 0, out: String::new(), multiline: false, names: HashSet::new() };
        tr.parse_sub(0)?;
        if tr.i < tr.c.len() {
            return Err(PyReError::Error); // unbalanced parenthesis
        }
        Ok(tr.out)
    }

    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek();
        if ch.is_some() {
            self.i += 1;
        }
        ch
    }

    fn eat(&mut self, ch: char) -> bool {
        if self.peek() == Some(ch) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn lit(c: char) -> String {
        if c.is_ascii_alphanumeric() || c == '_' {
            c.to_string()
        } else {
            format!("\\x{{{:X}}}", c as u32)
        }
    }

    /// `_parse_sub`: alternatives separated by `|`.
    fn parse_sub(&mut self, nested: usize) -> Result<(), PyReError> {
        let mut first_alt = true;
        loop {
            self.parse_seq(nested == 0 && first_alt)?;
            if !self.eat('|') {
                return Ok(());
            }
            self.out.push('|');
            first_alt = false;
        }
    }

    /// `_parse`: one alternative.
    fn parse_seq(&mut self, first: bool) -> Result<(), PyReError> {
        let mut last = PyItem::None;
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            self.i += 1;
            match ch {
                '\\' => {
                    let (s, kind) = self.escape()?;
                    self.out.push_str(&s);
                    last = kind;
                }
                '[' => {
                    let s = self.class()?;
                    self.out.push_str(&s);
                    last = PyItem::Item;
                }
                '*' | '+' | '?' | '{' => {
                    let here = self.i;
                    let q = if ch == '{' {
                        if self.peek() == Some('}') {
                            self.out.push_str(&Self::lit('{'));
                            last = PyItem::Item;
                            continue;
                        }
                        let mut lo = String::new();
                        while let Some(d) = self.peek().filter(|d| d.is_ascii_digit()) {
                            lo.push(d);
                            self.i += 1;
                        }
                        let hi = if self.eat(',') {
                            let mut hi = String::new();
                            while let Some(d) = self.peek().filter(|d| d.is_ascii_digit()) {
                                hi.push(d);
                                self.i += 1;
                            }
                            Some(hi)
                        } else {
                            None
                        };
                        if !self.eat('}') {
                            self.out.push_str(&Self::lit('{'));
                            self.i = here;
                            last = PyItem::Item;
                            continue;
                        }
                        let num = |s: &str| s.parse::<u128>().unwrap_or(u128::MAX);
                        let min = if lo.is_empty() { 0 } else { num(&lo) };
                        if min >= PY_MAXREPEAT {
                            return Err(PyReError::Exception("the repetition number is too large"));
                        }
                        let max = match &hi {
                            None => Some(min),
                            Some(h) if h.is_empty() => None,
                            Some(h) => Some(num(h)),
                        };
                        if let Some(m) = max {
                            if m >= PY_MAXREPEAT {
                                return Err(PyReError::Exception("the repetition number is too large"));
                            }
                            if m < min {
                                return Err(PyReError::Error);
                            }
                        }
                        match max {
                            Some(m) => format!("{{{min},{m}}}"),
                            None => format!("{{{min},}}"),
                        }
                    } else {
                        ch.to_string()
                    };
                    match last {
                        PyItem::None | PyItem::At => return Err(PyReError::Error), // nothing to repeat
                        PyItem::Repeat => return Err(PyReError::Error),            // multiple repeat
                        PyItem::Item => {}
                    }
                    self.out.push_str(&q);
                    if self.eat('?') {
                        self.out.push('?');
                    } else if self.peek() == Some('+') {
                        return Err(PyReError::Error); // possessive repeat: no `regex` equivalent
                    }
                    last = PyItem::Repeat;
                }
                '.' => {
                    self.out.push('.');
                    last = PyItem::Item;
                }
                '(' => {
                    if self.group(first && last == PyItem::None)? {
                        last = PyItem::Item;
                    }
                }
                '^' => {
                    self.out.push('^');
                    last = PyItem::At;
                }
                '$' => {
                    self.out.push_str(if self.multiline { "$" } else { "(?:\\n?\\z)" });
                    last = PyItem::At;
                }
                c => {
                    self.out.push_str(&Self::lit(c));
                    last = PyItem::Item;
                }
            }
        }
        Ok(())
    }

    /// `(...)` after the `(`; `Ok(true)` when an item was appended
    /// (`false` for global flags and comments).
    fn group(&mut self, at_start: bool) -> Result<bool, PyReError> {
        let saved_ml = self.multiline;
        if self.eat('?') {
            let Some(ch) = self.next() else { return Err(PyReError::Error) };
            match ch {
                'P' => {
                    if self.eat('<') {
                        let mut name = String::new();
                        loop {
                            match self.next() {
                                None => return Err(PyReError::Error),
                                Some('>') => break,
                                Some(c) => name.push(c),
                            }
                        }
                        let mut cs = name.chars();
                        let ident = cs.next().is_some_and(|c| c.is_alphabetic() || c == '_')
                            && cs.all(|c| c.is_alphanumeric() || c == '_');
                        if !ident || !self.names.insert(name) {
                            return Err(PyReError::Error);
                        }
                        self.out.push('(');
                    } else {
                        // (?P=name) back-reference, or an unknown extension
                        return Err(PyReError::Error);
                    }
                }
                ':' => self.out.push_str("(?:"),
                '#' => loop {
                    match self.next() {
                        None => return Err(PyReError::Error),
                        Some(')') => return Ok(false),
                        Some(_) => {}
                    }
                },
                // look-around, conditional, atomic group: unsupported / errors
                '=' | '!' | '<' | '(' | '>' => return Err(PyReError::Error),
                c if "iLmsxau-".contains(c) => {
                    let (add, del, global) = self.flags(c)?;
                    if global {
                        if !at_start {
                            return Err(PyReError::Error); // global flags not at the start
                        }
                        if add.contains('m') {
                            self.multiline = true;
                        }
                        let rust: String = add.chars().filter(|f| "ms".contains(*f)).collect();
                        if !rust.is_empty() {
                            self.out.push_str(&format!("(?{rust})"));
                        }
                        return Ok(false);
                    }
                    if add.contains('m') {
                        self.multiline = true;
                    }
                    if del.contains('m') {
                        self.multiline = false;
                    }
                    let a: String = add.chars().filter(|f| "ims".contains(*f)).collect();
                    let d: String = del.chars().filter(|f| "ims".contains(*f)).collect();
                    if d.is_empty() {
                        self.out.push_str(&format!("(?{a}:"));
                    } else {
                        self.out.push_str(&format!("(?{a}-{d}:"));
                    }
                }
                _ => return Err(PyReError::Error), // unknown extension
            }
        } else {
            self.out.push('(');
        }
        self.parse_sub(1)?;
        if !self.eat(')') {
            return Err(PyReError::Error); // missing ), unterminated subpattern
        }
        self.out.push(')');
        self.multiline = saved_ml;
        Ok(true)
    }

    /// `_parse_flags` → (added, removed, is_global). The `x` (verbose) and
    /// `a` (ASCII) flags are not supported.
    fn flags(&mut self, first: char) -> Result<(String, String, bool), PyReError> {
        let is_flag = |c: char| "iLmsxau".contains(c);
        let (mut add, mut del) = (String::new(), String::new());
        let mut ch = first;
        if ch != '-' {
            loop {
                if ch == 'L' || ch == 'x' || ch == 'a' {
                    return Err(PyReError::Error);
                }
                add.push(ch);
                match self.next() {
                    None => return Err(PyReError::Error),
                    Some(c) if ")-:".contains(c) => {
                        ch = c;
                        break;
                    }
                    Some(c) if is_flag(c) => ch = c,
                    Some(_) => return Err(PyReError::Error),
                }
            }
        }
        if ch == ')' {
            return Ok((add, del, true));
        }
        if ch == '-' {
            match self.next() {
                Some(c) if is_flag(c) => ch = c,
                _ => return Err(PyReError::Error),
            }
            loop {
                if ch == 'L' || ch == 'a' || ch == 'u' {
                    return Err(PyReError::Error); // cannot turn off a / u / L
                }
                if ch == 'x' {
                    return Err(PyReError::Error);
                }
                del.push(ch);
                match self.next() {
                    None => return Err(PyReError::Error),
                    Some(':') => break,
                    Some(c) if is_flag(c) => ch = c,
                    Some(_) => return Err(PyReError::Error),
                }
            }
        }
        if add.chars().any(|f| del.contains(f)) {
            return Err(PyReError::Error); // flag turned on and off
        }
        Ok((add, del, false))
    }

    fn hex_digits(&mut self, n: usize) -> Option<u32> {
        let mut s = String::new();
        for _ in 0..n {
            match self.peek() {
                Some(c) if c.is_ascii_hexdigit() => {
                    s.push(c);
                    self.i += 1;
                }
                _ => break,
            }
        }
        if s.len() == n {
            u32::from_str_radix(&s, 16).ok()
        } else {
            None
        }
    }

    fn octal_digits(&mut self, mut s: String, max_more: usize) -> u32 {
        for _ in 0..max_more {
            match self.peek() {
                Some(c @ '0'..='7') => {
                    s.push(c);
                    self.i += 1;
                }
                _ => break,
            }
        }
        u32::from_str_radix(&s, 8).unwrap_or(0)
    }

    fn char_lit(v: u32) -> Result<String, PyReError> {
        char::from_u32(v).map(Self::lit).ok_or(PyReError::Error)
    }

    /// `\x \u \U \N` and the single-character escapes shared by
    /// `_escape` / `_class_escape`.
    fn common_escape(&mut self, c: char) -> Result<Option<String>, PyReError> {
        let v = match c {
            'a' => 0x07,
            'f' => 0x0C,
            'n' => 0x0A,
            'r' => 0x0D,
            't' => 0x09,
            'v' => 0x0B,
            '\\' => '\\' as u32,
            'x' => self.hex_digits(2).ok_or(PyReError::Error)?,
            'u' => self.hex_digits(4).ok_or(PyReError::Error)?,
            'U' => self.hex_digits(8).ok_or(PyReError::Error)?,
            'N' => return Err(PyReError::Error), // \N{name}: not supported
            _ => return Ok(None),
        };
        Self::char_lit(v).map(Some)
    }

    /// `_escape` (outside a class), after the backslash.
    fn escape(&mut self) -> Result<(String, PyItem), PyReError> {
        let Some(c) = self.next() else { return Err(PyReError::Error) };
        let cat = |s: &str| Ok((s.to_string(), PyItem::Item));
        match c {
            'A' => return Ok(("\\A".into(), PyItem::At)),
            'b' => return Ok(("\\b".into(), PyItem::At)),
            'B' => return Ok(("\\B".into(), PyItem::At)),
            'z' | 'Z' => return Ok(("\\z".into(), PyItem::At)),
            'd' => return cat("\\d"),
            'D' => return cat("\\D"),
            'w' => return cat("\\w"),
            'W' => return cat("\\W"),
            's' => return cat("[\\s\\x{1C}-\\x{1F}]"),
            'S' => return cat("[^\\s\\x{1C}-\\x{1F}]"),
            _ => {}
        }
        if let Some(s) = self.common_escape(c)? {
            return Ok((s, PyItem::Item));
        }
        if c == '0' {
            let v = self.octal_digits("0".into(), 2);
            return Ok((Self::char_lit(v)?, PyItem::Item));
        }
        if c.is_ascii_digit() {
            // three octal digits are an octal escape; anything else is a
            // group reference (unsupported or invalid: an error either way)
            if let Some(d2) = self.peek().filter(|d| d.is_ascii_digit()) {
                self.i += 1;
                if c <= '7' && d2 <= '7' {
                    if let Some(d3 @ '0'..='7') = self.peek() {
                        self.i += 1;
                        let v = u32::from_str_radix(&format!("{c}{d2}{d3}"), 8).unwrap_or(0);
                        if v > 0o377 {
                            return Err(PyReError::Error);
                        }
                        return Ok((Self::char_lit(v)?, PyItem::Item));
                    }
                }
            }
            return Err(PyReError::Error);
        }
        if c.is_ascii_alphabetic() {
            return Err(PyReError::Error); // bad escape
        }
        Ok((Self::lit(c), PyItem::Item))
    }

    /// `_class_escape`, after the backslash: `Ok(Ok(char))` for a literal,
    /// `Ok(Err(class))` for a category.
    fn class_escape(&mut self) -> Result<Result<u32, String>, PyReError> {
        let Some(c) = self.next() else { return Err(PyReError::Error) };
        if c == 'b' {
            return Ok(Ok(0x08));
        }
        let cat = |s: &str| Ok(Err(s.to_string()));
        match c {
            'd' => return cat("\\d"),
            'D' => return cat("\\D"),
            'w' => return cat("\\w"),
            'W' => return cat("\\W"),
            's' => return cat("\\s\\x{1C}-\\x{1F}"),
            'S' => return cat("[^\\s\\x{1C}-\\x{1F}]"),
            _ => {}
        }
        let v = match c {
            'a' => 0x07,
            'f' => 0x0C,
            'n' => 0x0A,
            'r' => 0x0D,
            't' => 0x09,
            'v' => 0x0B,
            '\\' => '\\' as u32,
            'x' => self.hex_digits(2).ok_or(PyReError::Error)?,
            'u' => self.hex_digits(4).ok_or(PyReError::Error)?,
            'U' => self.hex_digits(8).ok_or(PyReError::Error)?,
            '0'..='7' => {
                let v = self.octal_digits(c.to_string(), 2);
                if v > 0o377 {
                    return Err(PyReError::Error);
                }
                v
            }
            c if c.is_ascii_alphanumeric() => return Err(PyReError::Error), // bad escape
            c => c as u32,
        };
        char::from_u32(v).ok_or(PyReError::Error)?;
        Ok(Ok(v))
    }

    /// A character set, after the `[`.
    fn class(&mut self) -> Result<String, PyReError> {
        let negate = self.eat('^');
        let mut items = String::new();
        let mut n = 0usize;
        let render = |code: &Result<u32, String>| -> String {
            match code {
                Ok(v) => format!("\\x{{{v:X}}}"),
                Err(cls) => cls.clone(),
            }
        };
        loop {
            let Some(this) = self.next() else { return Err(PyReError::Error) };
            if this == ']' && n > 0 {
                break;
            }
            let code1 = if this == '\\' { self.class_escape()? } else { Ok(this as u32) };
            if self.eat('-') {
                let Some(that) = self.next() else { return Err(PyReError::Error) };
                if that == ']' {
                    items.push_str(&render(&code1));
                    items.push_str("\\x{2D}");
                    break;
                }
                let code2 = if that == '\\' { self.class_escape()? } else { Ok(that as u32) };
                match (code1, code2) {
                    (Ok(a), Ok(b)) if b >= a => items.push_str(&format!("\\x{{{a:X}}}-\\x{{{b:X}}}")),
                    _ => return Err(PyReError::Error), // bad character range
                }
            } else {
                items.push_str(&render(&code1));
            }
            n += 1;
        }
        Ok(format!("[{}{items}]", if negate { "^" } else { "" }))
    }
}

/// Python `re.compile(q, re.IGNORECASE)` (see [`PyRegex`]).
fn compile_ci(q: &str) -> Result<Regex, PyReError> {
    let pat = PyRegex::translate(q)?;
    RegexBuilder::new(&pat)
        .case_insensitive(true)
        .build()
        .map_err(|_| PyReError::Error)
}

/// `_haystack_matches(query, mode, haystack, regex_obj)`.
fn haystack_matches(q_lower: &str, mode: &str, hay: &str, re: Option<&Regex>) -> bool {
    match mode {
        "contains" => lower(hay).contains(q_lower),
        "exact" => lower(hay) == q_lower,
        _ => re.is_some_and(|r| r.is_match(hay)),
    }
}

/// `parser._matching_tag_channels(trace, query, mode)`: tag channels whose
/// name, `Tag N` label or user's name matches.
pub fn matching_tag_channels(t: &BtfTrace, query: &str, mode: &str) -> Vec<String> {
    let q = strip(query);
    if q.is_empty() {
        return vec![];
    }
    let re = if mode == "regex" {
        if q.chars().count() > 1024 {
            return vec![];
        }
        match compile_ci(q) {
            Ok(r) => Some(r),
            Err(_) => return vec![],
        }
    } else {
        None
    };
    let ql = lower(q);
    let matches = |name: &str| -> bool {
        if name.is_empty() {
            return false;
        }
        if let Some(r) = &re {
            return r.is_match(name);
        }
        if mode == "exact" {
            lower(name) == ql
        } else {
            lower(name).contains(&ql)
        }
    };
    t.tag_channels
        .iter()
        .filter(|ch| matches(ch) || matches(&tag_plain_label(ch)) || matches(&tag_chart_preferences(t, ch).alias))
        .cloned()
        .collect()
}

fn sorted_unique(mut hits: Vec<i64>) -> Vec<i64> {
    hits.sort_unstable();
    hits.dedup();
    hits
}

fn find_migrations(t: &BtfTrace, q: &str) -> Vec<i64> {
    let ql = lower(q);
    let mut hits = vec![];
    for m in &t.migrations {
        let raw = t.task_repr.get(&m.merge_key).map(|s| s.as_str()).unwrap_or(&m.merge_key);
        let disp = task_display_name(raw);
        let hay = format!("{} {} {} {} {}", m.merge_key, raw, disp, m.from_core, m.to_core);
        if ql.is_empty()
            || lower(&hay).contains(&ql)
            || lower(&m.from_core).contains(&ql)
            || lower(&m.to_core).contains(&ql)
        {
            hits.push(m.ns);
        }
    }
    sorted_unique(hits)
}

fn find_sti_hits(t: &BtfTrace, q: &str) -> Vec<i64> {
    let ql = lower(q);
    let mut labels: HashMap<&str, String> = HashMap::new();
    let mut hits = vec![];
    for ev in &t.sti_events {
        let label = labels
            .entry(&*ev.target)
            .or_insert_with(|| tag_channel_label(&ev.target, t));
        let hay = format!("{} {} {} {} {}", ev.target, label, ev.event, ev.note, ev.core);
        let hl = lower(&hay);
        // contains, else (no regex in this mode) whole-string equality
        if hl.contains(&ql) || ql == hl {
            hits.push(ev.time);
        }
    }
    hits
}

fn find_interval_hits(t: &BtfTrace, q: &str) -> Vec<i64> {
    let ql = lower(q);
    let mut hits = vec![];
    for inst in &t.interval_instances {
        let hay = format!(
            "{} {} {} {}",
            inst.id,
            inst.task_id.as_deref().unwrap_or(""),
            inst.start_ns,
            inst.stop_ns
        );
        if lower(&hay).contains(&ql) {
            hits.push(inst.start_ns);
            hits.push(inst.stop_ns);
        }
    }
    for ev in &t.sti_events {
        if !ev.target.starts_with("interval_") {
            continue;
        }
        if lower(&format!("{} {}", ev.target, ev.note)).contains(&ql) {
            hits.push(ev.time);
        }
    }
    hits
}

/// `_parse_task_lifecycle_note` → (action, label).
fn parse_task_lifecycle_note(note: &str) -> Option<(String, String)> {
    let raw = strip(note);
    if raw.is_empty() {
        return None;
    }
    let m = TASK_LIFE_RE.captures(raw)?;
    let end = m.get(0).unwrap().end();
    let rest = strip(&raw[end..]);
    let label = if rest.is_empty() { raw } else { rest };
    Some((lower(&m[1]), label.to_string()))
}

fn find_lifecycle_hits(t: &BtfTrace, q: &str) -> Vec<i64> {
    let ql = lower(q);
    let mut hits = vec![];
    for ev in &t.sti_events {
        if &*ev.target != "task" {
            continue;
        }
        let Some((action, label)) = parse_task_lifecycle_note(&ev.note) else {
            continue;
        };
        if lower(&format!("{action} {label} {}", ev.note)).contains(&ql) {
            hits.push(ev.time);
        }
    }
    hits
}

fn find_pointer_hits(t: &BtfTrace, q: &str) -> Vec<i64> {
    let ql = lower(strip(q));
    let mut hits = vec![];
    for ev in &t.sti_events {
        let ptr = crate::parser::parse_sync_object_note(&ev.note)
            .map(|p| p.1)
            .unwrap_or_default();
        let hay = format!("{} {} {}", ev.target, ev.note, ptr);
        if ql == lower(&ptr) || ql == lower(&ev.note) || lower(&hay).contains(&ql) {
            hits.push(ev.time);
        }
    }
    hits
}

/// `recompute_find_hits(trace, query, mode, annotations)`: sorted unique hit
/// timestamps and the status text (`"N matches"`, `"Regex error"`, …).
/// `Err` carries the text of an exception Python's `re.compile` raises
/// outside `re.error` (an oversized repeat count).
pub fn recompute_find_hits(
    t: &BtfTrace,
    query: &str,
    mode: &str,
    annotations: &[(i64, String)],
) -> Result<(Vec<i64>, String), String> {
    let q = strip(query);
    if q.is_empty() {
        return Ok((vec![], "0 matches".into()));
    }
    let mode_key = normalize_find_mode(mode);
    if mode_key == "migrations" {
        let hits = find_migrations(t, q);
        let n = hits.len();
        return Ok((hits, format!("{n} migration matches")));
    }
    let mut re: Option<Regex> = None;
    if mode_key == "regex" {
        if q.chars().count() > MAX_FIND_REGEX_LEN {
            return Ok((vec![], "Regex too long".into()));
        }
        match compile_ci(q) {
            Ok(r) => re = Some(r),
            Err(PyReError::Error) => return Ok((vec![], "Regex error".into())),
            Err(PyReError::Exception(msg)) => return Err(msg.to_string()),
        }
    }
    let special = match mode_key {
        "sti" => Some(find_sti_hits(t, q)),
        "intervals" => Some(find_interval_hits(t, q)),
        "lifecycle" => Some(find_lifecycle_hits(t, q)),
        "pointers" => Some(find_pointer_hits(t, q)),
        _ => None,
    };
    if let Some(hits) = special {
        let unique = sorted_unique(hits);
        let n = unique.len();
        return Ok((unique, format!("{n} matches")));
    }
    let ql = lower(q);
    let channels: HashSet<String> = matching_tag_channels(t, q, mode_key).into_iter().collect();
    let mut hits: Vec<i64> = t
        .sti_events
        .iter()
        .filter(|ev| channels.contains(&*ev.target))
        .map(|ev| ev.time)
        .collect();
    for (mk, segs) in &t.seg_map_by_merge_key {
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        let disp = task_display_name(raw);
        let matched = if mode_key == "exact" {
            ql == lower(mk) || ql == lower(raw) || ql == lower(&disp)
        } else if let Some(re) = &re {
            // One name at a time, so that ^ and $ mean its start and end.
            let name = mk.rsplit('\0').next().unwrap_or("");
            [raw, disp.as_str(), name].iter().any(|n| re.is_match(n))
        } else {
            haystack_matches(&ql, mode_key, &format!("{mk} {raw} {disp}"), re.as_ref())
        };
        if matched {
            hits.extend(segs.iter().map(|s| s.start));
        }
    }
    for (ns, note) in annotations {
        if haystack_matches(&ql, mode_key, note, re.as_ref()) {
            hits.push(*ns);
        }
    }
    let unique = sorted_unique(hits);
    let n = unique.len();
    Ok((unique, format!("{n} matches")))
}

// ---------------------------------------------------------------------------
// search_timeline_hits
// ---------------------------------------------------------------------------

/// `search_timeline_hits(trace, query, mode, annotations)`: Find-panel search
/// for the AI `search_timeline` tool (annotations are `(ns, note)` pairs).
pub fn search_timeline_hits(t: &BtfTrace, query: &str, mode: &str, annotations: &[(i64, String)]) -> Value {
    search_timeline_hits_max(t, query, mode, annotations, None, MAX_SEARCH_HITS)
}

/// [`search_timeline_hits`] with only the hits in *range* (Python's `lo=`,
/// `hi=`; the tool itself searches the whole trace, like the Find panel), cut
/// to *max_hits* (`max_hits=`); `usize::MAX` returns all of them.
pub(crate) fn search_timeline_hits_max(
    t: &BtfTrace,
    query: &str,
    mode: &str,
    annotations: &[(i64, String)],
    range: Option<(i64, i64)>,
    max_hits: usize,
) -> Value {
    let q = strip(query);
    if q.is_empty() {
        return tool_result_payload(false, "query must be a non-empty string");
    }
    let find_mode: String = if matches!(lower(mode).as_str(), "tags" | "tag" | "sti") {
        "sti".into()
    } else if mode.is_empty() {
        "contains".into()
    } else {
        mode.to_string()
    };
    let (mut hits, status) = match recompute_find_hits(t, q, &find_mode, annotations) {
        Ok(r) => r,
        Err(exc) => return tool_result_payload(false, &format!("Find engine error: {exc}")),
    };
    if status == "Regex error" || status == "Regex too long" {
        return tool_result_payload(false, &status);
    }
    hits.retain(|&at| in_time_range(at, range.map(|r| r.0), range.map(|r| r.1)));
    let mut tag_channels: Vec<Value> = vec![];
    if matches!(find_mode.as_str(), "contains" | "exact" | "regex" | "sti") {
        let cx = crate::stats::StatsCtx::new(t, None, 0);
        let stats: HashMap<String, crate::stats::syncs::TagStatsRow> = crate::stats::syncs::tag_rows(&cx)
            .into_iter()
            .map(|r| (r.channel.clone(), r))
            .collect();
        for ch in matching_tag_channels(t, q, &find_mode) {
            let mut entry = Map::new();
            entry.insert("channel".into(), json!(ch));
            entry.insert("label".into(), json!(tag_channel_label(&ch, t)));
            if let Some(r) = stats.get(&ch) {
                entry.insert("count".into(), json!(r.count));
                entry.insert("min".into(), json!(r.min));
                entry.insert("avg".into(), json!(r.avg));
                entry.insert("max".into(), json!(r.max));
                entry.insert("jitter".into(), json!(r.jitter));
                entry.insert("sigma".into(), json!(r.sigma));
                entry.insert("p50".into(), json!(r.p50));
                entry.insert("p95".into(), json!(r.p95));
                entry.insert("p99".into(), json!(r.p99));
            }
            tag_channels.push(Value::Object(entry));
        }
    }
    let n = hits.len();
    let mut data = Map::new();
    data.insert("tag_channels".into(), Value::Array(tag_channels));
    data.insert("times".into(), json!(hits.iter().take(max_hits).collect::<Vec<_>>()));
    data.insert("count".into(), json!(n));
    data.insert("mode".into(), json!(find_mode));
    data.insert("truncated".into(), json!(n > max_hits));
    payload(true, &format!("{n} match(es) for {} ({find_mode})", js_quote(q)), data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn py_regex_translation() {
        let tr = |p: &str| PyRegex::translate(p);
        assert_eq!(tr("a{,3}").unwrap(), "a{0,3}");
        assert_eq!(tr("{x}").unwrap(), "\\x{7B}x\\x{7D}");
        assert_eq!(tr("Runner\\Z").unwrap(), "Runner\\z");
        assert_eq!(tr("x$").unwrap(), "x(?:\\n?\\z)");
        assert_eq!(tr("(?m)x$").unwrap(), "(?m)x$");
        assert_eq!(tr("[]a]").unwrap(), "[\\x{5D}\\x{61}]");
        assert_eq!(tr("(?P<n>a)").unwrap(), "(a)");
        for bad in ["a**", "^*", "x(?i)y", "(?<n>a)", "\\p{L}", "[z-a]", "(", "a)", "(?=a)", "(a)\\1", "a*+"] {
            assert_eq!(tr(bad), Err(PyReError::Error), "{bad}");
        }
        assert!(matches!(tr("x{4294967295}"), Err(PyReError::Exception(_))));
    }

    /// What `investigate` suggests for a finding that names no task.
    #[test]
    fn findings_of_every_task() {
        let t = BtfTrace::default();
        let text = format!("Findings\n\n1. [INFO] Load\n{}", "x\n".repeat(50));
        let r = query_raw_metric(&t, "*", "findings", None, None, &text);
        assert_eq!(r["message"], json!("52 finding line(s)"));
        let rows = r["data"]["rows"].as_array().unwrap();
        assert_eq!((rows.len(), &rows[0], &rows[1]), (40, &json!("Findings"), &json!("1. [INFO] Load")));
        assert_eq!((&r["data"]["count"], &r["data"]["truncated"]), (&json!(52), &json!(true)));
        assert_eq!(query_raw_metric(&t, "*", "execution", None, None, &text)["ok"], json!(false));
    }

    /// Runner[1] and CS[14] with these sync events (time, note, event).
    fn two_tasks(events: &[(i64, &str, &str)]) -> BtfTrace {
        let mut t = BtfTrace::default();
        for (mk, name) in [("\u{0}1\u{0}Runner".to_string(), "Runner[1]"), ("\u{0}14\u{0}CS".to_string(), "CS[14]")] {
            let seg = crate::model::TaskSegment { task: name.into(), start: 5, end: 9, core: "Core_0".into() };
            t.tasks.push(mk.clone());
            t.task_repr.insert(mk.clone(), name.to_string());
            t.seg_map_by_merge_key.insert(mk, vec![seg]);
        }
        t.sti_events = events
            .iter()
            .map(|&(time, note, event)| crate::model::StiEvent {
                time,
                core: "Core_0".into(),
                target: "x".into(),
                event: event.into(),
                note: note.into(),
                runner: Default::default(),
            })
            .collect();
        t
    }

    #[test]
    fn sync_events_and_findings_of_a_small_id() {
        let t = two_tasks(&[
            (1, "create 0x800148b1", "trigger"),
            (2, "7 tid:1", "interval_start"),
            (3, "7 tid:11", "interval_start"),
            (4, "suspend Runner[1]", "task"),
            (5, "delete CS[14]", "task"),
            (6, "7 tid:0x1", "interval_stop"),
        ]);
        let times = |task: &str| {
            let r = query_raw_metric(&t, task, "sync", None, None, "");
            r["data"]["events"].as_array().unwrap().iter().map(|e| e["time"].as_i64().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!((times("Runner[1]"), times("Runner"), times("14")), (vec![2, 4, 6], vec![2, 4, 6], vec![5]));
        let lines = ["Runner[1] is slow", "took 1100 us", "CS[14] fine", "jump:1013290", "task runner waits", "Runner[12] too"];
        let r = query_raw_metric(&t, "Runner[1]", "findings", None, None, &lines.join("\n"));
        assert_eq!(r["data"]["rows"], json!([lines[0], lines[4]]));
    }

    #[test]
    fn regex_anchors_mean_the_name() {
        let t = two_tasks(&[]);
        for (q, n) in [("^Runner", 1), (r"^Runner\[1\]$", 1), ("^runner$", 1), ("^1", 0), ("^CS", 1), ("Runner", 1), ("^unner", 0)] {
            assert_eq!(recompute_find_hits(&t, q, "regex", &[]).unwrap().1, format!("{n} matches"), "{q}");
        }
    }

    #[test]
    fn bare_name_of_a_unique_task() {
        let mut c: Vec<String> = ["\u{0}1\u{0}Runner", "\u{0}10\u{0}Sync0", "Runner[1]", "Sync0[10]"].map(String::from).to_vec();
        assert_eq!(resolve_task_key("Runner", &c).as_deref(), Some("Runner[1]"));
        assert_eq!(resolve_task_key("runn", &c).as_deref(), Some("Runner[1]"));
        // A core or an id is not looked for inside the names of tasks.
        for want in ["C0", "Core_0", "0"] {
            assert_eq!(resolve_task_key(want, &c), None, "{want}");
        }
        c.extend(["CS[4]".to_string(), "CS[14]".into()]);
        assert_eq!(resolve_task_key("CS", &c), None);
    }

    #[test]
    fn task_resolution() {
        let c: Vec<String> = ["\u{0}7\u{0}CS", "\u{0}8\u{0}CS", "CS[7]", "CS[8]", "\u{0}1\u{0}Runner", "Runner[1]"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(resolve_task_key("Runner[1]", &c).as_deref(), Some("Runner[1]"));
        assert_eq!(resolve_task_key("runner[1] (Core 0)", &c).as_deref(), Some("Runner[1]"));
        assert_eq!(resolve_task_key("8", &c).as_deref(), Some("CS[8]"));
        assert_eq!(resolve_task_key("CS", &c), None);
        assert_eq!(normalize_task_lookup_query("Low[266] (Core 0)"), "Low[266]");
        assert_eq!(task_lookup_keys("Low[266]"), ["Low[266]", "low[266]", "266", "Low", "low"]);
    }
}
