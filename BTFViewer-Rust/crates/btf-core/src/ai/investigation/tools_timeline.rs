//! AI query tools, group "timeline": `correlate_events`,
//! `find_critical_path`, `detect_priority_inversion`, `compare_tasks`.
//!
//! Ported from `mainwindow.py::_ai_dispatch_one` (the four branches),
//! `ai_tools.py` (`_events_from_metric_payload`, `correlate_task_events`,
//! `find_critical_path_task`, `_gather_priority_episodes`,
//! `detect_priority_inversion_host`, `compare_tasks_host`) and
//! `ai_investigation.py` (`build_correlation_timeline`,
//! `build_critical_path`, `_pi_context_from_findings`,
//! `detect_priority_inversion`, `compare_tasks_metrics`).
//!
//! The engines work on the `query_raw_metric` / `search_timeline_hits`
//! payloads as Python does (dict rows in, dict rows out), so key order and
//! int / float typing follow the Python code line by line;
//! `tools/ai_query_tools_parity.sh` (`ONLY=timeline`) checks every answer.
use crate::names::NumOrd;
use super::host::{arg_f64_or, arg_str, ToolHost};
use super::py::{self, obj};
use crate::ai::exec_trace::{
    medium_labels, overlaps_range, query_raw_metric, query_raw_metric_rows, resolve_task_key, search_timeline_hits_max,
    task_candidates_from_trace, MAX_RAW_METRIC_ROWS, MAX_SEARCH_HITS,
};
use crate::ai::pyjson::py_str;
use crate::ai::tools::{normalize_raw_metric, tool_result_payload};
use crate::ai::{first_truthy_str, truthy};
use crate::compare::pyfmt::{lower, strip, take_chars};
use crate::names::{task_display_name, task_merge_key};
use crate::stats::triage::round_to;
use crate::timefmt::from_ns;
use crate::BtfTrace;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::cmp::Ordering;

/// The metrics `correlate_task_events` queries, in its order.
const CORRELATE_METRICS: [&str; 5] = ["blocking", "execution", "migrations", "sync", "priority_inheritance"];
/// `_COMPARE_TASKS_METRICS` (the keys of `_COMPARE_TASK_METRIC_FIELDS`, same order).
const COMPARE_TASKS_METRICS: [&str; 4] = ["execution", "blocking", "migrations", "priority_inheritance"];
/// `build_correlation_timeline(limit=40)` after its clamp to 1..=80.
const CORRELATION_LIMIT: usize = 40;
/// `build_critical_path(limit=20)` after its clamp to 1..=40.
const CRITICAL_PATH_LIMIT: usize = 20;

/// `_MUTEX_ADDR_RE`.
static MUTEX_ADDR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)mutex\D{0,12}(0x[0-9a-fA-F]+)").unwrap());
/// The task tokens `_pi_context_from_findings` scans for.
static TASK_TOKEN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b[A-Za-z_][\w]*\[[0-9]+\]").unwrap());

pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    let (lo, hi) = (h.stats_range.map(|r| r.0), h.stats_range.map(|r| r.1));
    Some(Ok(match name {
        "correlate_events" => correlate_task_events(
            h.trace,
            &arg_str(a, "task"),
            &py::raw(a, "around_time"),
            arg_f64_or(a, "window", 0.0),
            h.stats_range,
            &h.annotations,
        ),
        "find_critical_path" => find_critical_path_task(
            h.trace,
            &arg_str(a, "task"),
            &py::raw(a, "timestamp"),
            arg_f64_or(a, "window", 2000.0),
            h.stats_range,
            &h.annotations,
        ),
        "detect_priority_inversion" => {
            detect_priority_inversion_host(h.trace, h.findings, &arg_str(a, "task"), &py::raw(a, "window"), lo, hi)
        }
        "compare_tasks" => compare_tasks_host(
            h.trace,
            &arg_str(a, "task_a"),
            &arg_str(a, "task_b"),
            &py::raw(a, "metrics"),
            lo,
            hi,
            h.findings_text,
        ),
        _ => return None,
    }))
}

// ------------------------------------------------------------ small helpers

/// `d.get(k) or []` when it is a list.
fn list<'a>(d: &'a Value, k: &str) -> &'a [Value] {
    match d.get(k) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// `d.get(k) or ""` (the value itself when truthy).
fn or_empty(d: &Value, k: &str) -> Value {
    py::truthy_get(d, k).cloned().unwrap_or_else(|| json!(""))
}

/// `d.get(k, d.get(k2))`: the first key decides when it is present, even
/// with a `None` value.
fn get_or_key(d: &Value, k: &str, k2: &str) -> Value {
    match d.get(k) {
        Some(v) => v.clone(),
        None => py::raw(d, k2),
    }
}

/// `stop` when set; else `float(t) + float(dur)`, `None` when `dur` is
/// `None` or either is not a number.
fn stop_or_sum(stop: &Value, t: &Value, dur: &Value) -> Value {
    if !stop.is_null() || dur.is_null() {
        return stop.clone();
    }
    match (py::py_float(t), py::py_float(dur)) {
        (Some(a), Some(b)) => json!(a + b),
        _ => Value::Null,
    }
}

/// `sorted({...})` of the kinds met.
fn sorted_kinds<'a>(kinds: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in kinds {
        if !v.contains(k) {
            v.push(k.clone());
        }
    }
    v.sort();
    v
}

/// `x or default` for the text a `str(a or b or …)` chain gave.
fn or_default(s: String, default: &str) -> String {
    if s.is_empty() {
        default.to_string()
    } else {
        s
    }
}

/// `str(v or "")`.
fn str_or_empty(v: &Value) -> String {
    if truthy(v) {
        py_str(v)
    } else {
        String::new()
    }
}

// -------------------------------------------------- correlate_events (host)

/// `_events_from_metric_payload(payload, metric, task)`: one event dict per
/// row of a `query_raw_metric` answer.
fn events_from_metric_payload(payload: &Value, metric: &str, task: &str) -> Vec<Value> {
    let Some(data) = payload.get("data").filter(|d| d.is_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match metric {
        "priority_inheritance" => {
            for ep in list(data, "episodes") {
                let t = py::raw(ep, "start");
                if t.is_null() {
                    continue;
                }
                let mut detail =
                    format!("PI base={} peak={}", py_str(&py::raw(ep, "base_pri")), py_str(&py::raw(ep, "peak_pri")));
                if ep.get("inversion_suspect").map_or(false, truthy) {
                    detail.push_str(" inversion_suspect");
                }
                let dur = py::raw(ep, "duration");
                let stop = stop_or_sum(&py::raw(ep, "stop"), &t, &dur);
                out.push(obj(vec![
                    ("time", t.clone()),
                    ("kind", json!("priority")),
                    ("detail", json!(detail)),
                    ("task", json!(task)),
                    ("start", t),
                    ("stop", stop),
                    ("duration", dur),
                ]));
            }
        }
        "execution" => {
            for sl in list(data, "slices") {
                let t = py::raw(sl, "start");
                if t.is_null() {
                    continue;
                }
                let dur = py::raw(sl, "duration");
                let stop = stop_or_sum(&py::raw(sl, "stop"), &t, &dur);
                let detail = format!("dur={} core={}", py_str(&dur), py_str(&py::raw(sl, "core")));
                out.push(obj(vec![
                    ("time", t.clone()),
                    ("kind", json!("execution")),
                    ("detail", json!(detail)),
                    ("task", json!(task)),
                    ("core", or_empty(sl, "core")),
                    ("start", t),
                    ("stop", stop),
                    ("duration", dur),
                ]));
            }
        }
        "migrations" => {
            // `data.get("events") or data.get("migrations") or []`
            let rows = match list(data, "events") {
                [] => list(data, "migrations"),
                r => r,
            };
            for row in rows {
                let t = py::raw(row, "time");
                if t.is_null() {
                    continue;
                }
                let detail = format!("{}→{}", py_str(&py::raw(row, "from")), py_str(&py::raw(row, "to")));
                out.push(obj(vec![
                    ("time", t),
                    ("kind", json!("migration")),
                    ("detail", json!(detail)),
                    ("task", json!(task)),
                    ("core", or_empty(row, "to")),
                ]));
            }
        }
        "blocking" => {
            for row in list(data, "gaps") {
                // The gap starts where the task stopped; `time` is where it ran again.
                let t = match py::raw(row, "start") {
                    Value::Null => py::raw(row, "time"),
                    start => start,
                };
                if t.is_null() {
                    continue;
                }
                let gap = get_or_key(row, "duration", "gap");
                let stop = stop_or_sum(&Value::Null, &t, &gap);
                let detail = if gap.is_null() { "block".to_string() } else { py_str(&gap) };
                out.push(obj(vec![
                    ("time", t.clone()),
                    ("kind", json!("blocking")),
                    ("detail", json!(detail)),
                    ("task", json!(task)),
                    ("start", t),
                    ("stop", stop),
                    ("duration", gap),
                ]));
            }
        }
        "sync" => {
            for row in list(data, "events") {
                let t = py::raw(row, "time");
                if t.is_null() {
                    continue;
                }
                let detail = format!(
                    "{} {} {}",
                    py_str(&py::raw(row, "event")),
                    py_str(&py::raw(row, "target")),
                    py_str(&py::raw(row, "note"))
                );
                out.push(obj(vec![
                    ("time", t),
                    ("kind", json!("sync")),
                    ("detail", json!(strip(&detail))),
                    ("task", json!(task)),
                    ("core", or_empty(row, "core")),
                ]));
            }
        }
        _ => {}
    }
    out
}

/// The events `correlate_task_events` hands to `build_correlation_timeline`:
/// the rows of the five metrics, then the Find hits for the task text. *whole*:
/// all of them, because around a time the first rows of the trace are not the
/// ones to look at.
fn gather_task_events(
    t: &BtfTrace,
    task: &str,
    whole: bool,
    range: Option<(i64, i64)>,
    annotations: &[(i64, String)],
) -> Vec<Value> {
    let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
    let (max_rows, max_hits) = if whole { (usize::MAX, usize::MAX) } else { (MAX_RAW_METRIC_ROWS, MAX_SEARCH_HITS) };
    let mut events = Vec::new();
    for metric in CORRELATE_METRICS {
        let payload = query_raw_metric_rows(t, task, metric, lo, hi, "", max_rows);
        if payload.get("ok").map_or(false, truthy) {
            let mut found = events_from_metric_payload(&payload, metric, task);
            if let (Some(lo), "blocking") = (lo, metric) {
                // The gap may begin before the first cursor; its place in the list may not.
                for ev in &mut found {
                    if ev["time"].as_i64().is_some_and(|at| at < lo) {
                        ev["time"] = json!(lo);
                    }
                }
            }
            events.extend(found);
        }
    }
    let search = search_timeline_hits_max(t, task, "contains", annotations, range, max_hits);
    if search.get("ok").map_or(false, truthy) {
        for hit in list(&search["data"], "times") {
            if let Some(x) = py::py_float(hit) {
                events.push(obj(vec![
                    ("time", json!(x)),
                    ("kind", json!("search")),
                    ("detail", json!(task)),
                    ("task", json!(task)),
                ]));
            }
        }
    }
    events
}

/// `data["scope"]` of an answer that is limited to the cursors.
fn put_scope(m: &mut Map<String, Value>, range: Option<(i64, i64)>) {
    if let Some((lo, hi)) = range {
        m.insert("scope".into(), json!({"lo": lo, "hi": hi}));
    }
}

/// `ai_tools.correlate_task_events(trace, task, around_time=, window=, lo=,
/// hi=, annotations=)`. `around_time` is the validated argument (`null` or a
/// number) and is echoed as given.
pub(crate) fn correlate_task_events(
    t: &BtfTrace,
    task: &str,
    around_time: &Value,
    window: f64,
    range: Option<(i64, i64)>,
    annotations: &[(i64, String)],
) -> Value {
    let task = strip(task);
    if task.is_empty() {
        return tool_result_payload(false, "task is required");
    }
    let events = gather_task_events(t, task, !around_time.is_null(), range, annotations);
    let mut ctx = build_correlation_timeline(&events, task, around_time, window);
    put_scope(&mut ctx, range);
    super::wrap(ctx)
}

/// One row of `build_correlation_timeline` / `build_critical_path`.
struct Row {
    time: f64,
    kind: String,
    detail: String,
    task: String,
    core: Value,
    start: Value,
    stop: Value,
    duration: Value,
}

impl Row {
    /// The fields both engines read off an event the same way; `kind`,
    /// `detail` and `core` are theirs. `None`: not a dict, or no usable time.
    fn from_event(ev: &Value, task: &str, kind: String, detail: String, core: Value) -> Option<Row> {
        if !ev.is_object() {
            return None;
        }
        let time = py::py_float(ev.get("time")?)?;
        let duration = get_or_key(ev, "duration", "gap");
        Some(Row {
            time,
            kind,
            detail,
            task: or_default(py::str_or(ev, "task", ""), task),
            core,
            start: ev.get("start").cloned().unwrap_or_else(|| json!(time)),
            stop: stop_or_sum(&py::raw(ev, "stop"), &json!(time), &duration),
            duration,
        })
    }

    /// `_event_distance`: how far *at* is from the event; 0 inside its interval.
    fn distance(&self, at: f64) -> f64 {
        let stop = py::py_float(&self.stop).map_or(self.time, |s| s.max(self.time));
        (self.time - at).max(at - stop).max(0.0)
    }

    fn to_value(&self) -> Value {
        obj(vec![
            ("time", json!(self.time)),
            ("kind", json!(self.kind)),
            ("detail", json!(self.detail)),
            ("task", json!(self.task)),
            ("core", self.core.clone()),
            ("start", self.start.clone()),
            ("stop", self.stop.clone()),
            ("duration", self.duration.clone()),
        ])
    }
}

fn by_time(a: &Row, b: &Row) -> Ordering {
    a.time.num_cmp(&b.time)
}

/// `build_correlation_timeline(events, task=, around_time=, window=)` with
/// the default `limit` (40).
pub(crate) fn build_correlation_timeline(
    events: &[Value],
    task: &str,
    around_time: &Value,
    window: f64,
) -> Map<String, Value> {
    let mut rows: Vec<Row> = events
        .iter()
        .filter_map(|ev| {
            Row::from_event(
                ev,
                task,
                or_default(first_truthy_str(ev, &["kind", "metric"]), "event"),
                first_truthy_str(ev, &["detail", "note", "event"]),
                or_empty(ev, "core"),
            )
        })
        .collect();
    rows.sort_by(by_time);
    let at = py::py_float(around_time);
    // `if around_time is not None and window and window > 0`
    if let Some(at) = at.filter(|_| window > 0.0) {
        rows.retain(|r| r.distance(at) <= window);
    }
    let truncated = rows.len() > CORRELATION_LIMIT;
    if let Some(at) = at.filter(|_| truncated) {
        // The nearest events are the ones that were asked for.
        rows.sort_by(|a, b| a.distance(at).num_cmp(&b.distance(at)).then(by_time(a, b)));
        rows.truncate(CORRELATION_LIMIT);
        rows.sort_by(by_time);
    }
    rows.truncate(CORRELATION_LIMIT);
    let kinds = sorted_kinds(rows.iter().map(|r| &r.kind));
    let score = if rows.is_empty() {
        0.0
    } else {
        let extra = kinds.len().saturating_sub(1) as f64;
        (0.35 + 0.12 * extra + 0.01 * rows.len().min(40) as f64).min(0.99)
    };
    let mut suggested: Vec<Value> = Vec::new();
    if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
        let (t0, t1) = (first.time, last.time);
        let stamps = if t1 != t0 { json!([t0, t1]) } else { json!([t0]) };
        suggested.push(json!({
            "name": "set_cursors",
            "arguments": {"timestamps": stamps},
            "reason": "Bracket correlated window",
        }));
        if t1 > t0 {
            let pad = ((t1 - t0) * 0.05).max(1.0);
            suggested.push(json!({
                "name": "zoom_to_range",
                "arguments": {"start_time": t0 - pad, "end_time": t1 + pad},
                "reason": "Focus correlated range",
            }));
        }
        if !task.is_empty() {
            suggested.push(json!({
                "name": "highlight_task",
                "arguments": {"task_name_or_id": task},
                "reason": "Highlight focus task",
            }));
        }
    }
    let message = format!(
        "{} correlated event(s) for {}{}",
        rows.len(),
        if task.is_empty() { "scope" } else { task },
        if truncated { " (truncated)" } else { "" }
    );
    let mut m = Map::new();
    m.insert("ok".into(), json!(true));
    m.insert("message".into(), json!(message));
    m.insert("task".into(), json!(task));
    m.insert("around_time".into(), around_time.clone());
    m.insert("window".into(), json!(window));
    m.insert("events".into(), Value::Array(rows.iter().map(Row::to_value).collect()));
    m.insert("correlation".into(), json!(round_to(score, 2)));
    m.insert("kinds".into(), json!(kinds));
    m.insert("truncated".into(), json!(truncated));
    m.insert("suggested_tools".into(), Value::Array(suggested));
    m
}

// ---------------------------------------------------- find_critical_path

/// `_CRITICAL_PATH_KIND_ORDER.get(kind, 9)`.
fn kind_order(kind: &str) -> i64 {
    match kind {
        "blocking" => 0,
        "sync" => 1,
        "priority" => 2,
        "execution" => 3,
        "migration" => 4,
        "search" => 5,
        _ => 9,
    }
}

/// `kind_labels.get(kind, kind)` of `build_critical_path`.
fn kind_label(kind: &str) -> &str {
    match kind {
        "blocking" => "Blocked / off-CPU",
        "sync" => "Sync / mutex",
        "priority" => "Priority inheritance",
        "execution" => "On-CPU execution",
        "migration" => "Core migration",
        "search" => "Timeline match",
        other => other,
    }
}

/// The node label of the critical-path mermaid graph: delimiters become
/// `'`, cut at 80 characters.
fn critical_path_label(label: &str) -> String {
    let safe: String =
        label.chars().map(|c| if matches!(c, '"' | '[' | ']' | '{' | '}' | '(' | ')') { '\'' } else { c }).collect();
    take_chars(&safe, 80).to_string()
}

/// `build_critical_path(events, task=, timestamp=)` with the default
/// `limit` (20). `timestamp` is `null` or a number and is echoed as given.
pub(crate) fn build_critical_path(events: &[Value], task: &str, timestamp: &Value) -> Map<String, Value> {
    let mut rows: Vec<Row> = events
        .iter()
        .filter_map(|ev| {
            Row::from_event(
                ev,
                task,
                py::str_or(ev, "kind", "event"),
                first_truthy_str(ev, &["detail", "note"]),
                json!(py::str_or(ev, "core", "")),
            )
        })
        .collect();
    let mut m = Map::new();
    if rows.is_empty() {
        m.insert("ok".into(), json!(false));
        m.insert("message".into(), json!("No events in scope for critical path"));
        m.insert("task".into(), json!(task));
        m.insert("path".into(), json!([]));
        m.insert("confidence".into(), json!("Low"));
        m.insert("mermaid".into(), json!(""));
        m.insert("graph_nodes".into(), json!([]));
        m.insert("blocking_steps".into(), json!([]));
        m.insert("preemption_steps".into(), json!([]));
        return m;
    }
    let by_kind = |a: &Row, b: &Row| kind_order(&a.kind).cmp(&kind_order(&b.kind));
    if let Some(ts) = py::py_float(timestamp) {
        // Keep the nearest events; the path itself runs in time order.
        rows.sort_by(|a, b| a.distance(ts).num_cmp(&b.distance(ts)).then(by_kind(a, b)).then(by_time(a, b)));
        rows.truncate(CRITICAL_PATH_LIMIT);
    }
    rows.sort_by(|a, b| by_time(a, b).then(by_kind(a, b)));
    rows.truncate(CRITICAL_PATH_LIMIT);
    let mut path: Vec<Value> = Vec::with_capacity(rows.len());
    for (i, ev) in rows.iter().enumerate() {
        let label = kind_label(&ev.kind);
        // `float(stop) > float(start)`; a `None` or a non-number is no interval.
        let has_interval = match (py::py_float(&ev.start), py::py_float(&ev.stop)) {
            (Some(a), Some(b)) => b > a,
            _ => false,
        };
        let (start, stop) = if has_interval {
            (ev.start.clone(), ev.stop.clone())
        } else {
            // The next row closes the step.
            let next = rows.get(i + 1).map(|r| r.time).filter(|&nt| nt > ev.time);
            (json!(ev.time), json!(next.unwrap_or(ev.time)))
        };
        let detail = if ev.detail.is_empty() { label.to_string() } else { format!("{label}: {}", ev.detail) };
        path.push(obj(vec![
            ("step", json!(i + 1)),
            ("time", json!(ev.time)),
            ("start", start),
            ("stop", stop),
            ("detail", json!(detail)),
            ("kind", json!(ev.kind)),
            ("task", json!(ev.task)),
            ("core", ev.core.clone()),
        ]));
    }
    let kinds = sorted_kinds(rows.iter().map(|r| &r.kind));
    let confidence = if kinds.len() >= 3 && rows.len() >= 4 {
        "High"
    } else if rows.len() >= 2 {
        "Medium"
    } else {
        "Low"
    };
    let steps_of = |want: &[&str]| -> Vec<Value> {
        path.iter().filter(|p| want.contains(&p["kind"].as_str().unwrap_or(""))).cloned().collect()
    };
    let blocking_steps = steps_of(&["blocking"]);
    let preemption_steps = steps_of(&["priority", "migration"]);
    let graph_nodes: Vec<Value> = path
        .iter()
        .map(|p| {
            obj(vec![
                ("id", json!(format!("S{}", py_str(&p["step"])))),
                ("label", p["detail"].clone()),
                ("kind", p["kind"].clone()),
                ("time", p["time"].clone()),
            ])
        })
        .collect();
    let mut mermaid = String::new();
    if graph_nodes.len() >= 2 {
        let mut lines = vec!["graph LR".to_string()];
        for node in &graph_nodes {
            lines.push(format!("  {}[\"{}\"]", py_str(&node["id"]), critical_path_label(&py_str(&node["label"]))));
        }
        for pair in graph_nodes.windows(2) {
            lines.push(format!("  {} --> {}", py_str(&pair[0]["id"]), py_str(&pair[1]["id"])));
        }
        mermaid = lines.join("\n");
    }
    m.insert("ok".into(), json!(true));
    m.insert(
        "message".into(),
        json!(format!("{} step critical path for {}", path.len(), if task.is_empty() { "task" } else { task })),
    );
    m.insert("task".into(), json!(task));
    m.insert("timestamp".into(), timestamp.clone());
    m.insert("path".into(), Value::Array(path));
    m.insert("confidence".into(), json!(confidence));
    m.insert("mermaid".into(), json!(mermaid));
    m.insert("graph_nodes".into(), Value::Array(graph_nodes));
    m.insert("blocking_steps".into(), Value::Array(blocking_steps));
    m.insert("preemption_steps".into(), Value::Array(preemption_steps));
    m
}

/// `ai_tools.find_critical_path_task(trace, task, timestamp=, window=, lo=,
/// hi=, annotations=)`.
pub(crate) fn find_critical_path_task(
    t: &BtfTrace,
    task: &str,
    timestamp: &Value,
    window: f64,
    range: Option<(i64, i64)>,
    annotations: &[(i64, String)],
) -> Value {
    let task = strip(task);
    if task.is_empty() {
        return tool_result_payload(false, "task is required");
    }
    // `float(window or 2000.0)`
    let window = if window == 0.0 { 2000.0 } else { window };
    let events = gather_task_events(t, task, !timestamp.is_null(), range, annotations);
    let corr = build_correlation_timeline(&events, task, timestamp, window);
    let corr_events = corr.get("events").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut ctx = build_critical_path(corr_events, task, timestamp);
    ctx.insert("correlation".into(), corr.get("correlation").cloned().unwrap_or(Value::Null));
    put_scope(&mut ctx, range);
    super::wrap(ctx)
}

// ---------------------------------------------- detect_priority_inversion

/// `_task_label_in_trace(trace, key)` of a merge key: the name that the app shows.
fn label_in_trace(t: &BtfTrace, mk: &str) -> String {
    task_display_name(t.task_repr.get(mk).filter(|s| !s.is_empty()).map_or(mk, |s| s.as_str()))
}

/// `_gather_priority_episodes(trace, lo=, hi=)`: every priority-inheritance
/// episode as a raw dict row.
fn gather_priority_episodes(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<Value> {
    let mut out = Vec::new();
    for ep in &t.priority_episodes {
        if !overlaps_range(ep.start_ns, ep.stop_ns, lo, hi) {
            continue;
        }
        out.push(json!({
            // As the medium tasks of an episode and the holders of a mutex.
            "task": label_in_trace(t, &ep.mk),
            "start": ep.start_ns,
            "stop": ep.stop_ns,
            "duration": ep.stop_ns - ep.start_ns,
            "base_pri": ep.base_pri,
            "peak_pri": ep.peak_pri,
            "inherited": ep.inherited,
            "inversion_suspect": ep.inversion_suspect,
            "medium_tasks": medium_labels(ep),
            "pattern": ep.pattern,
        }));
    }
    out
}

/// `_pi_context_from_findings(findings, low, mediums)`: `(mutex, high)` from
/// the first finding that mentions `low` and names either.
fn pi_context_from_findings(findings: &[Value], low: &str, mediums: &[String]) -> (String, String) {
    let low_l = lower(low);
    let mut exclude: Vec<String> = vec![low_l.clone()];
    exclude.extend(mediums.iter().map(|m| lower(m)));
    for f in findings {
        let blob = format!("{} {}", py::str_or(f, "title", ""), py::str_or(f, "text", ""));
        if !lower(&blob).contains(&low_l) {
            continue;
        }
        let mutex = MUTEX_ADDR_RE.captures(&blob).map(|c| c[1].to_string()).unwrap_or_default();
        let high = TASK_TOKEN_RE
            .find_iter(&blob)
            .map(|m| m.as_str())
            .find(|tok| !exclude.contains(&lower(tok)))
            .unwrap_or("")
            .to_string();
        if !mutex.is_empty() || !high.is_empty() {
            return (mutex, high);
        }
    }
    (String::new(), String::new())
}

/// The label of one `medium_tasks` entry (`m.get("label")` for a dict).
fn medium_label(m: &Value) -> Value {
    if m.is_object() {
        py::raw(m, "label")
    } else {
        m.clone()
    }
}

/// `_duration(e)` of `detect_priority_inversion`.
fn episode_duration(e: &Value) -> Option<f64> {
    let dur = py::raw(e, "duration");
    if !dur.is_null() {
        return py::py_float(&dur);
    }
    let (start, stop) = (py::raw(e, "start"), py::raw(e, "stop"));
    if start.is_null() || stop.is_null() {
        return None;
    }
    Some(py::py_float(&stop)? - py::py_float(&start)?)
}

/// Python `int(x)` for the JSON values an episode row may hold.
fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::Bool(b) => Some(*b as i64),
        Value::String(s) => strip(s).parse::<i64>().ok(),
        _ => None,
    }
}

/// `detect_priority_inversion(episodes, findings, task=, window=)`.
/// `findings` are read for their `title` / `text` only, so Python's
/// `enrich_findings_with_ids` pass over them changes nothing here.
pub(crate) fn detect_priority_inversion(
    episodes: &[Value],
    findings: &[Value],
    task: &str,
    window: &Value,
) -> Map<String, Value> {
    let task = strip(task);
    let task_l = lower(task);
    let mut rows: Vec<&Value> = episodes.iter().filter(|e| e.is_object()).collect();
    if !task.is_empty() {
        let is_task = |v: &Value| lower(strip(&str_or_empty(v))) == task_l;
        rows.retain(|e| is_task(&py::raw(e, "task")) || list(e, "medium_tasks").iter().any(|m| is_task(&medium_label(m))));
    }
    // `if win and win > 0`
    if let Some(win) = py::py_float(window).filter(|w| *w > 0.0) {
        rows.retain(|e| episode_duration(e).map_or(true, |d| d >= win));
    }
    let mut inversions: Vec<Value> = Vec::new();
    for e in rows.iter().filter(|e| e.get("inversion_suspect").map_or(false, truthy)) {
        let own = py::str_or(e, "task", "");
        let low_label = or_default(strip(if own.is_empty() { task } else { &own }).to_string(), "?");
        let mediums: Vec<String> = list(e, "medium_tasks")
            .iter()
            .map(|m| strip(&py_str(&medium_label(m))).to_string())
            .filter(|m| !m.is_empty())
            .collect();
        let (mutex, high) = pi_context_from_findings(findings, &low_label, &mediums);
        let (start, stop) = (py::raw(e, "start"), py::raw(e, "stop"));
        let mut duration = py::raw(e, "duration");
        if duration.is_null() && !start.is_null() && !stop.is_null() {
            duration = match (py_int(&stop), py_int(&start)) {
                (Some(b), Some(a)) => json!(b - a),
                _ => Value::Null,
            };
        }
        inversions.push(obj(vec![
            ("high", json!(high)),
            ("medium", json!(mediums.first().cloned().unwrap_or_default())),
            ("medium_tasks", json!(mediums)),
            ("low", json!(low_label)),
            ("mutex", json!(mutex)),
            ("time", start),
            ("duration", duration),
            ("base_pri", py::raw(e, "base_pri")),
            ("peak_pri", py::raw(e, "peak_pri")),
            ("pattern", or_empty(e, "pattern")),
        ]));
    }
    // `sort(key=lambda r: (r.get("time") is None, r.get("time")))`
    inversions.sort_by(|a, b| {
        let (ta, tb) = (&a["time"], &b["time"]);
        ta.is_null().cmp(&tb.is_null()).then_with(|| match (py::py_float(ta), py::py_float(tb)) {
            (Some(x), Some(y)) => x.num_cmp(&y),
            _ => Ordering::Equal,
        })
    });
    let named = |inv: &Value, k: &str| inv.get(k).map_or(false, truthy);
    let confidence = if rows.is_empty() {
        "Low"
    } else if inversions.iter().any(|inv| named(inv, "high") && named(inv, "mutex")) {
        "High"
    } else if !inversions.is_empty() {
        "Medium"
    } else {
        "Low"
    };
    let focus_task = if !task.is_empty() {
        task.to_string()
    } else {
        inversions.first().map(|inv| py_str(&inv["low"])).unwrap_or_default()
    };
    let message = if inversions.is_empty() {
        "No priority inversion suspects in scope".to_string()
    } else {
        format!("{} priority inversion(s) detected", inversions.len())
    };
    let suggested = if focus_task.is_empty() {
        json!([])
    } else {
        json!([
            {
                "name": "query_raw_metric",
                "arguments": {"task": focus_task, "metric": "priority_inheritance"},
                "reason": "Inspect raw PI boost episodes",
            },
            {
                "name": "correlate_events",
                "arguments": {"task": focus_task},
                "reason": "Cross-task timeline around the inversion",
            },
        ])
    };
    let count = inversions.len();
    let mut m = Map::new();
    m.insert("ok".into(), json!(true));
    m.insert("message".into(), json!(message));
    m.insert("task".into(), json!(task));
    m.insert("inversions".into(), Value::Array(inversions));
    m.insert("count".into(), json!(count));
    m.insert("confidence".into(), json!(confidence));
    m.insert("suggested_tools".into(), suggested);
    m
}

/// `ai_tools.detect_priority_inversion_host(trace, findings, task=, window=,
/// lo=, hi=)`; `lo` / `hi` are the Statistics range, `window` is in ns.
pub(crate) fn detect_priority_inversion_host(
    t: &BtfTrace,
    findings: &[Value],
    task: &str,
    window: &Value,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Value {
    let mut episodes = gather_priority_episodes(t, lo, hi);
    let mut task = strip(task).to_string();
    if !task.is_empty() {
        match resolve_task_key(&task, &task_candidates_from_trace(t)) {
            Some(resolved) => task = label_in_trace(t, &task_merge_key(&resolved)),
            None => episodes.clear(),
        }
    }
    // The episodes are in the unit of the trace.
    let window = json!(py::py_float(window).map(|ns| from_ns(ns, &t.time_scale)));
    super::wrap(detect_priority_inversion(&episodes, findings, &task, &window))
}

// ------------------------------------------------------------ compare_tasks

/// `_COMPARE_TASK_METRIC_FIELDS[metric]`.
fn compare_fields(metric: &str) -> &'static [&'static str] {
    match metric {
        "execution" => &["count", "total", "max", "mean"],
        "blocking" => &["count", "total", "max"],
        "migrations" | "priority_inheritance" => &["count"],
        _ => &[],
    }
}

/// A JSON number as Python holds it (`int` or `float`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    /// `isinstance(v, (int, float))` (a bool is an int).
    fn of(v: &Value) -> Option<Num> {
        match v {
            Value::Bool(b) => Some(Num::Int(*b as i64)),
            Value::Number(n) => match n.as_i64() {
                Some(i) => Some(Num::Int(i)),
                None => n.as_f64().map(Num::Float),
            },
            _ => None,
        }
    }

    fn f(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(x) => x,
        }
    }

    fn sub(self, other: Num) -> Num {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a.checked_sub(b).map_or(Num::Float(a as f64 - b as f64), Num::Int),
            _ => Num::Float(self.f() - other.f()),
        }
    }

    fn value(self) -> Value {
        match self {
            Num::Int(i) => json!(i),
            Num::Float(x) => json!(x),
        }
    }
}

/// `(delta, delta_pct)` of one compared field: `va - vb` and its share of
/// `vb` in percent, one decimal (100 / 0 against a zero `vb`).
fn field_delta(a: Num, b: Num) -> (Num, f64) {
    let d = a.sub(b);
    let pct = if b.f() != 0.0 {
        100.0 * d.f() / b.f()
    } else if a.f() != 0.0 {
        100.0
    } else {
        0.0
    };
    (d, round_to(pct, 1))
}

/// `compare_tasks_metrics(task_a, task_b, data_a, data_b, metrics=wanted)`.
/// `data_*` map a metric to the `data` of its `query_raw_metric` answer;
/// `wanted` holds compare metrics only (the host filtered it).
pub(crate) fn compare_tasks_metrics(
    task_a: &str,
    task_b: &str,
    data_a: &Map<String, Value>,
    data_b: &Map<String, Value>,
    wanted: &[String],
) -> Map<String, Value> {
    let side = |data: &Map<String, Value>, metric: &str| -> Value {
        data.get(metric).filter(|d| d.is_object()).cloned().unwrap_or_else(|| json!({}))
    };
    let mut rows: Vec<Value> = Vec::new();
    for metric in wanted {
        let (da, db) = (side(data_a, metric), side(data_b, metric));
        if !truthy(&da) && !truthy(&db) {
            continue;
        }
        for field in compare_fields(metric) {
            let (va, vb) = (py::raw(&da, field), py::raw(&db, field));
            let (delta, pct) = match (Num::of(&va), Num::of(&vb)) {
                (Some(a), Some(b)) => {
                    let (d, p) = field_delta(a, b);
                    (d.value(), json!(p))
                }
                _ => (Value::Null, Value::Null),
            };
            rows.push(obj(vec![
                ("metric", json!(metric)),
                ("field", json!(field)),
                ("a", va),
                ("b", vb),
                ("delta", delta),
                ("delta_pct", pct),
            ]));
        }
    }
    // `sorted(..., key=lambda r: -abs(r["delta_pct"]))[0]`: the first row
    // with the largest |delta_pct|.
    let mut primary: Option<&Value> = None;
    let mut best = f64::NEG_INFINITY;
    for r in &rows {
        if let Some(p) = r["delta_pct"].as_f64() {
            if p.abs() > best {
                best = p.abs();
                primary = Some(r);
            }
        }
    }
    let confidence = match primary {
        Some(_) if best >= 25.0 => "High",
        Some(_) => "Medium",
        None => "Low",
    };
    let primary = primary.cloned().unwrap_or(Value::Null);
    let timeline = |task: &str| {
        json!({"name": "correlate_events", "arguments": {"task": task}, "reason": format!("Timeline for {task}")})
    };
    let mut m = Map::new();
    m.insert("ok".into(), json!(true));
    m.insert(
        "message".into(),
        json!(format!("Compared {task_a} vs {task_b} across {} metric group(s)", wanted.len())),
    );
    m.insert("task_a".into(), json!(task_a));
    m.insert("task_b".into(), json!(task_b));
    m.insert("rows".into(), Value::Array(rows));
    m.insert("primary_difference".into(), primary);
    m.insert("confidence".into(), json!(confidence));
    m.insert("suggested_tools".into(), json!([timeline(task_a), timeline(task_b)]));
    m
}

/// `ai_tools.compare_tasks_host(trace, task_a, task_b, metrics=, lo=, hi=,
/// findings_text=)`. `metrics` is the validated argument (`null` or a list).
pub(crate) fn compare_tasks_host(
    t: &BtfTrace,
    task_a: &str,
    task_b: &str,
    metrics: &Value,
    lo: Option<i64>,
    hi: Option<i64>,
    findings_text: &str,
) -> Value {
    let (task_a, task_b) = (strip(task_a), strip(task_b));
    if task_a.is_empty() || task_b.is_empty() {
        return tool_result_payload(false, "task_a and task_b must be non-empty strings");
    }
    let mut wanted: Vec<String> = metrics
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|x| normalize_raw_metric(&str_or_empty(x)))
        .filter(|m| COMPARE_TASKS_METRICS.contains(&m.as_str()))
        .collect();
    if wanted.is_empty() {
        wanted = COMPARE_TASKS_METRICS.iter().map(|m| m.to_string()).collect();
    }
    let (mut label_a, mut label_b) = (task_a.to_string(), task_b.to_string());
    let (mut data_a, mut data_b) = (Map::new(), Map::new());
    let query = |task: &str, metric: &str, data: &mut Map<String, Value>, label: &mut String| {
        let res = query_raw_metric(t, task, metric, lo, hi, findings_text);
        if res.get("ok").map_or(false, truthy) {
            let d = res.get("data").filter(|d| d.is_object()).cloned().unwrap_or_else(|| json!({}));
            let named = py::str_or(&d, "task", label);
            *label = named;
            data.insert(metric.to_string(), d);
        }
    };
    for metric in &wanted {
        query(task_a, metric, &mut data_a, &mut label_a);
        query(task_b, metric, &mut data_b, &mut label_b);
    }
    super::wrap(compare_tasks_metrics(&label_a, &label_b, &data_a, &data_b, &wanted))
}

#[cfg(test)]
mod tests;
