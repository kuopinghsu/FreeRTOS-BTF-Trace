//! Investigation Findings (`investigation_findings.py`): the structured model,
//! rule catalog, dedup and ranking over the loose Analysis-finding dicts.
//!
//! Works on `serde_json::Value` dicts exactly like the Python module (original
//! keys kept, canonical keys set after them). Only the callers' path is
//! ported: `triage_state` is always `None` (the evidence package and CLI).
use crate::names::NumOrd;
use crate::ai::evidence::pyv::{py_float, pystr};
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip};
use crate::stats::triage::round_to;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::BTreeSet;

pub use crate::stats::findings::NO_FINDINGS_UNDER_RULES;

pub const FINDING_STATUS_NEW: &str = "new";
pub const FINDING_STATUSES: [&str; 4] = ["new", "reviewed", "bookmarked", "dismissed"];

const W_SEVERITY: f64 = 0.50;
const W_MAGNITUDE: f64 = 0.25;
const W_DURATION: f64 = 0.15;
const W_EVIDENCE: f64 = 0.10;
const DURATION_FULL_FRACTION: f64 = 0.25;

/// One `RULE_CATALOG` entry.
#[derive(Clone, Copy, Debug)]
pub struct RuleSpec {
    pub rule_id: &'static str,
    pub severity: &'static str,
    pub category: &'static str,
    pub observation_kind: &'static str,
    pub comparison_basis: &'static str,
    pub metric: &'static str,
}

const fn spec(
    rule_id: &'static str,
    severity: &'static str,
    category: &'static str,
    observation_kind: &'static str,
    comparison_basis: &'static str,
    metric: &'static str,
) -> RuleSpec {
    RuleSpec { rule_id, severity, category, observation_kind, comparison_basis, metric }
}

const GINI: &str = "Gini of per-core utilization vs even distribution";
const CORE_UTIL: &str = "Core Utilization (excl. IDLE/TICK)";

/// `RULE_CATALOG` (insertion order = `RULE_IDS`).
pub const RULE_CATALOG: &[RuleSpec] = &[
    spec("load_imbalance", "warning", "load", "load_spike", GINI, CORE_UTIL),
    spec("load_balance_ok", "info", "load", "load_spike", GINI, CORE_UTIL),
    spec("load_balance_moderate", "info", "load", "load_spike", GINI, CORE_UTIL),
    spec("top_cpu", "info", "execution", "execution_time_high", "share of active CPU time in scope", "Top Tasks by CPU (excl. IDLE/TICK)"),
    spec("exec_max", "info", "execution", "execution_time_high", "observed slice maxima (not proven WCET)", "Execution Time Per Slice"),
    spec("wcet_anomaly", "warning", "execution", "execution_time_high", "slice Max vs the entity's own average", "Execution Time Per Slice"),
    spec("exec_p95_exceeded", "warning", "execution", "execution_time_high", "slice duration vs the entity's p95", "Execution Time Per Slice"),
    spec("blocking", "info", "blocking", "latency_outlier", "off-CPU gap count and Max vs peers", "Off-CPU Gap"),
    spec("wakeup_latency_outlier", "warning", "dispatch", "latency_outlier", "ready-to-run delay vs the entity's p95", "Dispatch / Scheduling Latency"),
    spec("priority_inversion", "warning", "blocking", "latency_outlier", "L/M/H priority pattern around a held mutex", "Priority Inheritance"),
    spec("thrashing", "warning", "migration", "migration_frequent", "migration rate / dwell / ping-pong vs heuristic thresholds", "Core Migrations"),
    spec("hot_pairs", "warning", "migration", "migration_frequent", "directed core-pair traffic and lock-bounce share", "Core-Pair Migration Summary"),
    spec("migration_burst_anomaly", "warning", "migration", "load_spike", "migration rate in a window vs the trace mean", "Core Migrations"),
    spec("period_instability", "warning", "jitter", "period_instability", "inter-arrival CV and missed/extra activations vs nominal period", "Period / Jitter"),
    spec("deadlines", "error", "deadline", "execution_time_high", "measured slice / CPU budget vs the configured limit", "Deadlines / CPU budget"),
    spec("tick_health", "warning", "health", "period_instability", "TICK interval CV and large gaps vs the nominal period", "Trace Health (TICK)"),
    spec("irq_latency", "warning", "latency", "latency_outlier", "observed interrupt deadline-to-handler p99/max vs a heuristic tail", "Interrupt Latency"),
    spec("missed_ticks", "warning", "health", "long_gap", "large TICK gaps vs the nominal period", "Trace Health (TICK)"),
    spec("long_gap", "info", "general", "long_gap", "longest unscheduled interval vs the analysed span", "Scheduling Load Over Time"),
    spec("sync_bounce", "warning", "sync", "migration_frequent", "sync-object core bounces vs zero", "Mutex / Semaphore"),
    spec("sync_issues", "warning", "sync", "missing_evidence", "unpaired take/give STI events vs zero", "Mutex / Semaphore"),
    spec("baseline_regression", "warning", "general", "regression", "current metric vs the saved baseline value", "Trace Compare"),
    spec("missing_evidence", "info", "general", "missing_evidence", "event types required by the metric vs what the trace contains", "Trace Health Check"),
    spec("none", "info", "general", "missing_evidence", "no rule produced a finding in scope", "Analysis Findings"),
];

/// `rule_spec(rule_id)` / `RULE_CATALOG.get(rule_id)`.
pub fn rule_spec(rule_id: &str) -> Option<&'static RuleSpec> {
    let id = strip(rule_id);
    if id.is_empty() {
        return None;
    }
    RULE_CATALOG.iter().find(|r| r.rule_id == id)
}

/// `RULE_IDS`.
pub fn rule_ids() -> Vec<&'static str> {
    RULE_CATALOG.iter().map(|r| r.rule_id).collect()
}

// ---------------------------------------------------------------------------
// Python value helpers
// ---------------------------------------------------------------------------
static NULL: Value = Value::Null;

fn g<'a>(d: &'a Value, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&NULL)
}

/// `str(d.get(k) or default)`.
fn s_or(d: &Value, k: &str, default: &str) -> String {
    let v = g(d, k);
    if truthy(v) {
        pystr(v)
    } else {
        default.to_string()
    }
}

/// `d.get(k1) or d.get(k2) or ...` — the first truthy value.
fn first_truthy<'a>(d: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().map(|k| g(d, k)).find(|v| truthy(v))
}

/// A Python list/tuple (JSON array).
fn seq(v: &Value) -> Option<&Vec<Value>> {
    v.as_array()
}

/// `int(x)`; `None` where Python raises TypeError / ValueError.
pub(crate) fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|x| x.is_finite()).map(|x| x.trunc() as i64)),
        Value::Bool(b) => Some(*b as i64),
        Value::String(s) => {
            let t = strip(s);
            let (neg, body) = match t.as_bytes().first() {
                Some(b'-') => (true, &t[1..]),
                Some(b'+') => (false, &t[1..]),
                _ => (false, t),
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
        _ => None,
    }
}

/// `int(float(x))` (an infinite value raises OverflowError in Python, which
/// these callers do not catch; it is treated as unconvertible here).
fn int_of_float(v: &Value) -> Option<i64> {
    py_float(v).filter(|x| x.is_finite()).map(|x| x.trunc() as i64)
}

/// A float result as Python would hold it (`float`), for JSON output.
fn fnum(x: f64) -> Value {
    serde_json::Number::from_f64(x).map(Value::Number).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------
// findings_triage helpers
// ---------------------------------------------------------------------------
/// `finding_category(finding)` (findings_triage.py).
pub fn finding_category(f: &Value) -> &'static str {
    if g(f, "id").as_str() == Some("irq_latency") {
        return "general";
    }
    let blob = lower(&format!("{} {}", s_or(f, "title", ""), s_or(f, "text", "")));
    let has = |xs: &[&str]| xs.iter().any(|x| blob.contains(x));
    if has(&["migrat", "thrash", "bounce"]) {
        "migration"
    } else if has(&["block", "mutex", "wait"]) {
        "blocking"
    } else if has(&["deadline", "budget"]) {
        "deadline"
    } else if has(&["load", "balance", "gini"]) {
        "load"
    } else if has(&["jitter", "period"]) {
        "jitter"
    } else if has(&["wcet", "execution", "cpu"]) {
        "execution"
    } else if has(&["dispatch", "latency"]) {
        "dispatch"
    } else {
        "general"
    }
}

/// `finding_evidence_strength(finding)` (findings_triage.py).
pub fn finding_evidence_strength(f: &Value) -> &'static str {
    let ev = g(f, "evidence");
    let items: Vec<&Value> = match ev {
        Value::Array(a) => a.iter().collect(),
        _ => vec![],
    };
    if items.iter().any(|e| e.is_object() && !g(e, "time").is_null()) {
        "direct"
    } else if truthy(ev) {
        "derived"
    } else {
        "estimated"
    }
}

// ---------------------------------------------------------------------------
// Measured-value extraction
// ---------------------------------------------------------------------------
const UNIT: &str = r"(?P<unit>%|ns|µs|us|μs|ms|s)?";

static MEASURE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"(?:(?P<n1>[A-Za-zµσ][\w./%-]{{0,23}})\s*[=:]\s*(?P<v1>-?\d+(?:\.\d+)?)\s*{UNIT})|(?:\b(?P<n2>Max|Min|Avg|Mean|Median|CV|G|σ|n|p50|p95|p99|Count|Migr|Rate|Score|Dwell|Ping|missed|Gap)\s+(?P<v2>-?\d+(?:\.\d+)?)\s*{})",
        UNIT.replace("unit", "unit2")
    ))
    .unwrap()
});
static CORE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bCore[_ ]?\d+\b").unwrap());

fn canon_unit(u: &str) -> String {
    match u {
        "us" | "μs" | "µs" => "µs".into(),
        other => other.into(),
    }
}

/// `str.strip(" .:=-")`.
fn strip_chars<'a>(s: &'a str, set: &str) -> &'a str {
    s.trim_matches(|c| set.contains(c))
}

/// A parsed number: `float(raw)`, then `int` when integral.
fn parsed_value(raw: &str) -> Option<Value> {
    let x: f64 = raw.parse().ok()?;
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.2e18 {
        Some(json!(x as i64))
    } else {
        Some(fnum(x))
    }
}

/// Python `==` between two parsed numbers (int / float).
fn num_eq(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => match (a.as_i64(), b.as_i64()) {
            (Some(i), Some(j)) => i == j,
            _ => x == y,
        },
        _ => false,
    }
}

/// `parse_measured_values(text)`.
pub fn parse_measured_values(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    let mut seen: Vec<(String, Value, String)> = vec![];
    for m in MEASURE_RE.captures_iter(text) {
        let raw_name = m.name("n1").or_else(|| m.name("n2")).map(|x| x.as_str()).unwrap_or("");
        let name = strip_chars(raw_name, " .:=-");
        let name = if name.is_empty() { "value" } else { name }.to_string();
        let Some(raw) = m.name("v1").or_else(|| m.name("v2")) else { continue };
        let unit = canon_unit(m.name("unit").or_else(|| m.name("unit2")).map(|x| x.as_str()).unwrap_or(""));
        let Some(value) = parsed_value(raw.as_str()) else { continue };
        let key_name = lower(&name);
        if seen.iter().any(|(n, v, u)| *n == key_name && num_eq(v, &value) && *u == unit) {
            continue;
        }
        seen.push((key_name, value.clone(), unit.clone()));
        out.push(json!({"name": name, "value": value, "unit": unit}));
        if out.len() >= 8 {
            break;
        }
    }
    out
}

fn normalize_measured_values(raw: &Value, fallback_text: &str) -> Vec<Value> {
    let mut items: Vec<Value> = vec![];
    if let Some(a) = seq(raw) {
        for mv in a {
            let Some(m) = mv.as_object() else { continue };
            if !m.contains_key("name") || !m.contains_key("value") {
                continue;
            }
            let mut item = Map::new();
            item.insert("name".into(), json!(pystr(&m["name"])));
            item.insert("value".into(), m["value"].clone());
            item.insert("unit".into(), json!(canon_unit(&s_or(mv, "unit", ""))));
            if let Some(sc) = m.get("sample_count").filter(|v| !v.is_null()) {
                if let Some(n) = py_int(sc) {
                    item.insert("sample_count".into(), json!(n));
                }
            }
            if let Some(th) = m.get("threshold").filter(|v| !v.is_null()) {
                item.insert("threshold".into(), th.clone());
            }
            items.push(Value::Object(item));
        }
    }
    if !items.is_empty() {
        return items;
    }
    parse_measured_values(fallback_text)
}

// ---------------------------------------------------------------------------
// Entities / range / evidence
// ---------------------------------------------------------------------------
fn entities(raw: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if let Some(a) = seq(g(raw, "entities")) {
        out = a.iter().map(|e| strip(&pystr(e)).to_string()).filter(|e| !e.is_empty()).collect();
    }
    if out.is_empty() {
        let task = strip(&s_or(raw, "task", "")).to_string();
        if !task.is_empty() {
            out.push(task);
        }
    }
    if out.is_empty() {
        let blob = format!("{} {} {}", s_or(raw, "title", ""), s_or(raw, "text", ""), s_or(raw, "evidence_text", ""));
        for m in CORE_RE.find_iter(&blob) {
            let tok = m.as_str().replace(' ', "_");
            if !out.contains(&tok) {
                out.push(tok);
            }
        }
    }
    let mut uniq: Vec<String> = vec![];
    for e in out {
        if !uniq.contains(&e) {
            uniq.push(e);
        }
    }
    uniq
}

fn evidence_refs(raw: &Value) -> Vec<Value> {
    let mut refs = vec![];
    let ev = g(raw, "evidence");
    if !truthy(ev) {
        return refs;
    }
    let items: Vec<Value> = match ev {
        Value::Array(a) => a.clone(),
        // `for ev in <str>` iterates characters; a dict iterates its keys.
        Value::String(s) => s.chars().map(|c| json!(c.to_string())).collect(),
        Value::Object(m) => m.keys().map(|k| json!(k)).collect(),
        _ => vec![],
    };
    for e in &items {
        if e.is_object() {
            let label = first_truthy(e, &["label", "text"]).map(pystr).unwrap_or_else(|| "evidence".into());
            let mut t = g(e, "time").clone();
            if t.is_null() {
                for k in ["start", "ns", "stop"] {
                    if !g(e, k).is_null() {
                        t = g(e, k).clone();
                        break;
                    }
                }
            }
            let mut r = Map::new();
            r.insert("label".into(), json!(label));
            if !t.is_null() {
                if let Some(n) = int_of_float(&t) {
                    r.insert("time".into(), json!(n));
                }
            }
            refs.push(Value::Object(r));
        } else if truthy(e) {
            refs.push(json!({"label": pystr(e)}));
        }
    }
    refs
}

fn range_of(v: &Value) -> Option<(i64, i64)> {
    Some((g(v, "start").as_i64()?, g(v, "end").as_i64()?))
}

fn affected_range(raw: &Value, refs: &[Value]) -> Value {
    let rng = g(raw, "affected_range");
    if rng.is_object() && !g(rng, "start").is_null() && !g(rng, "end").is_null() {
        if let (Some(a), Some(b)) = (py_int(g(rng, "start")), py_int(g(rng, "end"))) {
            return json!({"start": a, "end": b});
        }
    }
    let mut times: Vec<i64> = refs.iter().filter_map(|r| r.get("time").and_then(Value::as_i64)).collect();
    if times.is_empty() {
        return Value::Null;
    }
    times.sort();
    json!({"start": times[0], "end": times[times.len() - 1]})
}

fn limitations(raw: &Value) -> Vec<String> {
    if let Some(a) = seq(g(raw, "limitations")) {
        let out: Vec<String> = a.iter().map(|x| strip(&pystr(x)).to_string()).filter(|x| !x.is_empty()).collect();
        if !out.is_empty() {
            return out;
        }
    }
    let conf = strip(&s_or(raw, "confidence", "")).to_string();
    let low = lower(&conf);
    if low.starts_with("low") || low.starts_with("medium") || low.contains("heuristic") || low.contains("estimate") {
        return if conf.is_empty() { vec!["Heuristic — verify on the timeline.".into()] } else { vec![format!("Confidence: {conf}")] };
    }
    vec![]
}

fn status(raw: &Value) -> String {
    let st = lower(strip(&s_or(raw, "status", "")));
    if FINDING_STATUSES.contains(&st.as_str()) {
        st
    } else {
        FINDING_STATUS_NEW.into()
    }
}

/// `re.sub(r"-\d+$", "", rule_id)`.
fn fold_suffix(id: &str) -> &str {
    if let Some(p) = id.rfind('-') {
        let tail = &id[p + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return &id[..p];
        }
    }
    id
}

// ---------------------------------------------------------------------------
// Normalisation
// ---------------------------------------------------------------------------
/// `normalize_investigation_finding(raw, total_span_ns=...)`.
pub fn normalize_investigation_finding(raw: &Value, total_span_ns: Option<i64>) -> Value {
    let raw = if raw.is_object() { raw.clone() } else { json!({}) };
    let fid = strip(&s_or(&raw, "id", "")).to_string();
    let mut rule_id = match first_truthy(&raw, &["rule_id", "fid"]) {
        Some(v) => strip(&pystr(v)).to_string(),
        None => fid.clone(),
    };
    if !rule_id.is_empty() && rule_spec(&rule_id).is_none() {
        let base = fold_suffix(&rule_id);
        if rule_spec(base).is_some() {
            rule_id = base.to_string();
        }
    }
    let spec = rule_spec(&rule_id);
    let severity = lower(&s_or(&raw, "severity", spec.map_or("info", |s| s.severity)));
    let observation = match first_truthy(&raw, &["observation", "text", "title"]) {
        Some(v) => strip(&pystr(v)).to_string(),
        None => String::new(),
    };
    let fallback_text = format!("{} {}", s_or(&raw, "evidence_text", ""), s_or(&raw, "text", ""));
    let refs = evidence_refs(&raw);
    let rng = affected_range(&raw, &refs);
    let ev_strength = lower(&match first_truthy(&raw, &["evidence_strength"]) {
        Some(v) => pystr(v),
        None => finding_evidence_strength(&raw).to_string(),
    });

    let mut out = raw.as_object().cloned().unwrap_or_default();
    let mut put = |k: &str, v: Value| {
        out.insert(k.into(), v);
    };
    put("id", json!(if fid.is_empty() { rule_id.clone() } else { fid.clone() }));
    put("rule_id", json!(if rule_id.is_empty() { "general".to_string() } else { rule_id.clone() }));
    put("severity", json!(severity));
    put("observation", json!(observation));
    put("affected_range", rng);
    put("entities", json!(entities(&raw)));
    put("measured_values", Value::Array(normalize_measured_values(g(&raw, "measured_values"), &fallback_text)));
    put("comparison_basis", json!(s_or(&raw, "comparison_basis", spec.map_or("", |s| s.comparison_basis))));
    put("evidence_refs", Value::Array(refs));
    put("limitations", json!(limitations(&raw)));
    put("status", json!(status(&raw)));
    let category = match first_truthy(&raw, &["category"]) {
        Some(v) => pystr(v),
        None => spec.map_or_else(|| finding_category(&raw).to_string(), |s| s.category.to_string()),
    };
    put("category", json!(category));
    put("observation_kind", json!(s_or(&raw, "observation_kind", spec.map_or("general", |s| s.observation_kind))));
    put("evidence_strength", json!(ev_strength));
    let mut out = Value::Object(out);
    let score = rank_score(&out, total_span_ns);
    out["rank_score"] = fnum(score);
    out
}

// ---------------------------------------------------------------------------
// Ranking
// ---------------------------------------------------------------------------
fn severity_weight(s: &str) -> f64 {
    match s {
        "error" => 1.0,
        "warning" => 0.66,
        "info" => 0.33,
        "ask" => 0.15,
        _ => 0.33,
    }
}

fn magnitude_by_severity(s: &str) -> f64 {
    match s {
        "error" => 0.85,
        "warning" => 0.55,
        "info" => 0.25,
        "ask" => 0.15,
        _ => 0.25,
    }
}

fn evidence_quality(s: &str) -> f64 {
    match s {
        "direct" => 1.0,
        "derived" | "configured" => 0.6,
        "estimated" => 0.3,
        _ => 0.3,
    }
}

fn clamp01(x: f64) -> f64 {
    // `max(0.0, min(1.0, x))` (a NaN falls through `min` as 1.0).
    let m = if x < 1.0 { x } else { 1.0 };
    if 0.0 < m {
        m
    } else {
        0.0
    }
}

fn magnitude(f: &Value) -> f64 {
    let base = magnitude_by_severity(&s_or(f, "severity", "info"));
    for mv in seq(g(f, "measured_values")).into_iter().flatten() {
        let name = lower(&s_or(mv, "name", ""));
        if matches!(name.as_str(), "ratio" | "excess" | "ratio_over_avg" | "over") {
            if let Some(v) = mv.get("value").and_then(py_float) {
                return clamp01(v / 10.0);
            }
        }
        let th = g(mv, "threshold");
        let th_zero = th.is_null() || th.as_f64() == Some(0.0) || th.as_bool() == Some(false);
        if !th_zero {
            if let (Some(v), Some(t)) = (mv.get("value").and_then(py_float), py_float(th)) {
                if t != 0.0 {
                    // `max(0.5 * base, min(1.0, r - 1.0))` (Python's min/max
                    // keep the first argument unless the second compares past it).
                    let r = (v / t).abs();
                    let inner = if r - 1.0 < 1.0 { r - 1.0 } else { 1.0 };
                    let half = 0.5 * base;
                    return if inner > half { inner } else { half };
                }
            }
        }
    }
    let n_ev = seq(g(f, "evidence_refs")).map_or(0, Vec::len) as f64;
    (base + (0.02 * n_ev).min(0.10)).min(1.0)
}

fn duration_norm(f: &Value, total_span_ns: Option<i64>) -> f64 {
    let rng = g(f, "affected_range");
    let Some(total) = total_span_ns.filter(|&t| t > 0) else { return 0.0 };
    if !rng.is_object() {
        return 0.0;
    }
    let (Some(a), Some(b)) = (py_int(g(rng, "start")), py_int(g(rng, "end"))) else { return 0.0 };
    let frac = (b - a).max(0) as f64 / total as f64;
    clamp01(frac / DURATION_FULL_FRACTION)
}

fn rank_score(f: &Value, total_span_ns: Option<i64>) -> f64 {
    let sev = severity_weight(&s_or(f, "severity", "info"));
    let mag = magnitude(f);
    let dur = duration_norm(f, total_span_ns);
    let evq = evidence_quality(&s_or(f, "evidence_strength", "estimated"));
    round_to(W_SEVERITY * sev + W_MAGNITUDE * mag + W_DURATION * dur + W_EVIDENCE * evq, 6)
}

fn score_of(f: &Value) -> f64 {
    let v = g(f, "rank_score");
    if truthy(v) {
        py_float(v).unwrap_or(0.0)
    } else {
        0.0
    }
}

/// `rank_investigation_findings(findings, total_span_ns=...)`.
pub fn rank_investigation_findings(findings: &[Value], total_span_ns: Option<i64>) -> Vec<Value> {
    let mut items: Vec<Value> = findings
        .iter()
        .filter(|f| f.is_object())
        .map(|f| {
            let mut g2 = f.clone();
            let s = rank_score(&g2, total_span_ns);
            g2["rank_score"] = fnum(s);
            g2
        })
        .collect();
    items.sort_by(|a, b| {
        (-score_of(a))
            .num_cmp(&-score_of(b))
            .then_with(|| s_or(a, "id", "").cmp(&s_or(b, "id", "")))
    });
    items
}

// ---------------------------------------------------------------------------
// Deduplication
// ---------------------------------------------------------------------------
fn sev_rank(s: &str) -> i32 {
    match s {
        "error" => 3,
        "warning" => 2,
        "info" => 1,
        "ask" => 0,
        _ => 1,
    }
}

fn str_list(v: &Value) -> Vec<String> {
    seq(v).map(|a| a.iter().map(pystr).collect()).unwrap_or_default()
}

fn ranges_overlap(a: &Value, b: &Value) -> bool {
    if a.is_null() || b.is_null() {
        return true;
    }
    match (range_of(a), range_of(b)) {
        (Some((a0, a1)), Some((b0, b1))) => a0 <= b1 && b0 <= a1,
        _ => true,
    }
}

fn entities_intersect(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return a.is_empty() && b.is_empty();
    }
    a.iter().any(|x| b.contains(x))
}

fn merged_count(f: &Value) -> i64 {
    let v = g(f, "merged_count");
    if truthy(v) {
        py_int(v).unwrap_or(1)
    } else {
        1
    }
}

fn merge_pair(keep: &Value, drop: &Value) -> Value {
    let mut out = keep.clone();
    let ents: BTreeSet<String> = str_list(g(keep, "entities")).into_iter().chain(str_list(g(drop, "entities"))).collect();
    out["entities"] = json!(ents.into_iter().collect::<Vec<_>>());
    let (a, b) = (g(keep, "affected_range"), g(drop, "affected_range"));
    if truthy(a) && truthy(b) {
        if let (Some((a0, a1)), Some((b0, b1))) = (range_of(a), range_of(b)) {
            out["affected_range"] = json!({"start": a0.min(b0), "end": a1.max(b1)});
        }
    } else if truthy(b) && !truthy(a) {
        out["affected_range"] = b.clone();
    }
    let key = |r: &Value| (g(r, "label").clone(), g(r, "time").clone());
    let mut merged: Vec<Value> = seq(g(keep, "evidence_refs")).cloned().unwrap_or_default();
    let mut seen: Vec<(Value, Value)> = merged.iter().map(key).collect();
    for r in seq(g(drop, "evidence_refs")).into_iter().flatten() {
        let k = key(r);
        if !seen.contains(&k) {
            seen.push(k);
            merged.push(r.clone());
        }
    }
    out["evidence_refs"] = Value::Array(merged);
    out["merged_count"] = json!(merged_count(keep) + merged_count(drop));
    out
}

/// `_prefer(a, b)` sort key: the finding that should survive sorts first.
fn prefer_cmp(a: &Value, b: &Value) -> Ordering {
    let key = |f: &Value| {
        (
            -sev_rank(&s_or(f, "severity", "info")),
            -score_of(f),
            -(seq(g(f, "evidence_refs")).map_or(0, Vec::len) as i64),
            s_or(f, "id", ""),
        )
    };
    let (ka, kb) = (key(a), key(b));
    ka.0.cmp(&kb.0)
        .then(ka.1.num_cmp(&kb.1))
        .then(ka.2.cmp(&kb.2))
        .then(ka.3.cmp(&kb.3))
}

/// `dedupe_investigation_findings(findings)`.
pub fn dedupe_investigation_findings(findings: &[Value]) -> Vec<Value> {
    let mut items: Vec<Value> = findings.iter().filter(|f| f.is_object()).cloned().collect();
    items.sort_by(|a, b| (s_or(a, "rule_id", ""), s_or(a, "id", "")).cmp(&(s_or(b, "rule_id", ""), s_or(b, "id", ""))));
    let mut survivors: Vec<Value> = vec![];
    for f in items {
        let rid = s_or(&f, "rule_id", "");
        let mut merged = false;
        for s in survivors.iter_mut() {
            if s_or(s, "rule_id", "") != rid {
                continue;
            }
            if !entities_intersect(&str_list(g(&f, "entities")), &str_list(g(s, "entities"))) {
                continue;
            }
            if !ranges_overlap(g(s, "affected_range"), g(&f, "affected_range")) {
                continue;
            }
            let next = if prefer_cmp(s, &f) != Ordering::Greater { merge_pair(s, &f) } else { merge_pair(&f, s) };
            *s = next;
            merged = true;
            break;
        }
        if !merged {
            let mut g2 = f.clone();
            g2["merged_count"] = json!(merged_count(&f));
            survivors.push(g2);
        }
    }
    survivors
}

// ---------------------------------------------------------------------------
// Pipeline
// ---------------------------------------------------------------------------
/// `build_investigation_findings(raw_findings, total_span_ns=..., dedupe=...)`.
pub fn build_investigation_findings(raw: &[Value], total_span_ns: Option<i64>, dedupe: bool) -> Vec<Value> {
    let mut norm: Vec<Value> = raw.iter().filter(|f| f.is_object()).map(|f| normalize_investigation_finding(f, total_span_ns)).collect();
    if dedupe {
        norm = dedupe_investigation_findings(&norm);
    }
    rank_investigation_findings(&norm, total_span_ns)
}

/// `investigation_finding_export(finding)`.
pub fn investigation_finding_export(f: &Value) -> Value {
    let or_val = |k: &str, d: Value| {
        let v = g(f, k);
        if truthy(v) {
            v.clone()
        } else {
            d
        }
    };
    let list = |k: &str| {
        let v = g(f, k);
        match v {
            Value::Array(_) => v.clone(),
            _ if !truthy(v) => json!([]),
            Value::String(s) => Value::Array(s.chars().map(|c| json!(c.to_string())).collect()),
            Value::Object(m) => Value::Array(m.keys().map(|k| json!(k)).collect()),
            _ => json!([]),
        }
    };
    json!({
        "id": or_val("id", json!("")),
        "rule_id": or_val("rule_id", json!("general")),
        "severity": or_val("severity", json!("info")),
        "status": or_val("status", json!(FINDING_STATUS_NEW)),
        "observation": or_val("observation", json!("")),
        "category": or_val("category", json!("general")),
        "comparison_basis": or_val("comparison_basis", json!("")),
        "affected_range": g(f, "affected_range").clone(),
        "entities": list("entities"),
        "measured_values": list("measured_values"),
        "evidence_refs": list("evidence_refs"),
        "limitations": list("limitations"),
        "rank_score": g(f, "rank_score").clone(),
    })
}
