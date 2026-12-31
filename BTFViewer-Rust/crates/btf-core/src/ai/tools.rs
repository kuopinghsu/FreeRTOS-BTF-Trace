//! Tool-call plumbing (`ai_tools.py`): name canonicalisation, argument
//! validation, card labels, extraction from native / legacy / text forms, and
//! the assistant / tool message shapes sent back to the model.
use super::pyjson::{self, py_str, Opts};
use super::{get_str, spec, spec_list, spec_map_str, truthy};
use crate::compare::pyfmt::{lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

const MAX_CURSORS_TOOL: usize = 8;
const MAX_ANNOTATION_NOTE: usize = 240;

// ---- names ---------------------------------------------------------------

pub fn viewer_tool_names() -> Vec<&'static str> {
    spec_list("viewer_tool_names")
}

pub fn is_viewer_tool(name: &str) -> bool {
    viewer_tool_names().contains(&name)
}

/// `looks_like_nextstep_pseudo_tool`.
pub fn looks_like_nextstep_pseudo_tool(name: &str) -> bool {
    let n = lower(strip(name)).replace(' ', "");
    spec_list("tool_nextstep_prefixes").iter().any(|p| n.starts_with(p))
}

static SNAKE_SEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\-]+").unwrap());

/// `canonical_tool_name`.
pub fn canonical_tool_name(name: &str) -> String {
    let mut n = strip(name).to_string();
    if n.is_empty() {
        return String::new();
    }
    let low = lower(&n);
    let mut from_nextstep = false;
    let nextstep = spec_list("tool_nextstep_prefixes");
    for pre in spec_list("tool_name_prefix_junk") {
        if low.starts_with(pre) {
            from_nextstep = nextstep.contains(&pre);
            let rest: String = n.chars().skip(pre.chars().count()).collect();
            let rest = strip(&rest).trim_start_matches([':', '.', '_', '-', '/', ' ']).to_string();
            n = strip(&rest).to_string();
            break;
        }
    }
    n = SNAKE_SEP_RE.replace_all(&n, "_").trim_matches('_').to_string();
    let low = lower(&n);
    let names = viewer_tool_names();
    if names.contains(&n.as_str()) {
        return n;
    }
    if names.contains(&low.as_str()) {
        return low;
    }
    if let Some(a) = spec_map_str("tool_name_aliases", &low) {
        return a.to_string();
    }
    if !low.is_empty() && !from_nextstep {
        let matches: Vec<&str> = names
            .iter()
            .copied()
            .filter(|t| *t == low || t.starts_with(low.as_str()) || low.starts_with(t))
            .collect();
        let mut uniq = matches.clone();
        uniq.sort();
        uniq.dedup();
        if uniq.len() == 1 {
            return uniq[0].to_string();
        }
    }
    n
}

pub fn is_query_tool(name: &str) -> bool {
    const Q: &[&str] = &[
        "query_raw_metric", "search_timeline", "trigger_compare", "investigate", "detect_anomalies",
        "correlate_events", "find_critical_path", "compare_performance", "generate_report", "check_budget",
        "optimize", "regression_explain", "what_if", "optimize_experiment", "analyze_traces", "baseline_score",
        "recommend_experiments", "detect_priority_inversion", "find_related_findings", "compare_tasks",
        "explain_finding", "interpret_query", "validate_experiment", "manage_hypotheses", "plan_investigation",
        "suggest_scope", "detect_contradictions", "assess_evidence_sufficiency", "cluster_findings",
        "generate_fingerprint", "find_similar_investigations", "regression_localize", "build_causal_chain",
        "generate_experiment_plan", "record_experiment_outcome", "analyze_temporal_causality",
        "build_task_dependency_graph", "decompose_response_time", "rank_root_causes", "verify_claim",
        "challenge_conclusion", "investigation_memory", "cluster_incidents", "close_investigation",
        "analyze_distribution", "analyze_periodicity", "summarize_investigation_context",
    ];
    Q.contains(&name)
}

pub fn is_export_tool(name: &str) -> bool {
    name == "export_report" || name == "export_investigation"
}

/// `tool_mutates_gui`.
pub fn tool_mutates_gui(name: &str) -> bool {
    matches!(
        name,
        "set_cursors" | "zoom_to_range" | "highlight_task" | "set_view_mode" | "open_corridor_inspector"
            | "open_statistics_section" | "add_annotation" | "bookmark_finding" | "clear_marks" | "reset_view"
    )
}

pub fn is_navigation_tool(name: &str) -> bool {
    matches!(name, "set_cursors" | "zoom_to_range" | "highlight_task")
}

/// `classify_viewer_tool` (Apply-card class).
pub fn classify_viewer_tool(name: &str) -> &'static str {
    if is_navigation_tool(name)
        || matches!(
            name,
            "set_view_mode" | "open_corridor_inspector" | "open_statistics_section" | "reset_view"
                | "search_timeline" | "trigger_compare"
        )
    {
        return "Navigation";
    }
    if name == "suggest_scope" {
        return "Scope";
    }
    if matches!(name, "add_annotation" | "bookmark_finding" | "clear_marks") {
        return "Annotation";
    }
    if is_export_tool(name) {
        return "Export";
    }
    "Calculation"
}

/// `ai_tool_capability`.
pub fn tool_capability(name: &str) -> &'static str {
    spec_map_str("tool_capabilities", strip(name)).unwrap_or("read_only")
}

// ---- Statistics sections ------------------------------------------------

pub fn stats_section_title(sid: &str) -> String {
    for s in spec()["stats_sections"].as_array().into_iter().flatten() {
        if s[0].as_str() == Some(sid) {
            return s[1].as_str().unwrap_or(sid).to_string();
        }
    }
    sid.to_string()
}

static NON_ALNUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z0-9]+").unwrap());

/// `resolve_stats_section_id` (config.py).
pub fn resolve_stats_section_id(raw: &str) -> String {
    let mut s = strip(raw).to_string();
    if s.is_empty() {
        return String::new();
    }
    let mut low = lower(&s);
    for pre in spec_list("stats_section_ref_prefixes") {
        if low.starts_with(pre) {
            let rest: String = s.chars().skip(pre.chars().count()).collect();
            s = strip(&rest).trim_matches('/').to_string();
            low = lower(&s);
            break;
        }
    }
    let sections: Vec<(&str, &str)> = spec()["stats_sections"]
        .as_array()
        .map(|a| a.iter().map(|r| (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""))).collect())
        .unwrap_or_default();
    if sections.iter().any(|(id, _)| *id == s) {
        return s;
    }
    if sections.iter().any(|(id, _)| *id == low) {
        return low;
    }
    let snake = NON_ALNUM_RE.replace_all(&low, "_").trim_matches('_').to_string();
    if sections.iter().any(|(id, _)| *id == snake) {
        return snake;
    }
    if let Some(m) = spec()["stats_section_titles"].as_object() {
        for (sid, title) in m {
            if lower(title.as_str().unwrap_or("")) == low {
                return sid.clone();
            }
        }
    }
    let q = lower(strip(&s));
    if !q.is_empty() {
        for (sid, title) in &sections {
            if lower(title).contains(&q) || lower(sid).contains(&q) {
                return sid.to_string();
            }
        }
    }
    String::new()
}

// ---- argument coercion (JS semantics) ------------------------------------

/// JS `String(x)` for the JSON shapes a model sends (`_js_string`).
pub fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => if *b { "true".into() } else { "false".into() },
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|_| !n.is_i64() && !n.is_u64()) {
                if f.fract() == 0.0 && f.abs() < 1e21 {
                    return format!("{}", f as i128);
                }
            }
            py_str(v)
        }
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
        Value::String(s) => s.clone(),
    }
}

/// `_js_quote`: `json.dumps(value, ensure_ascii=False)`.
pub fn js_quote(s: &str) -> String {
    pyjson::dumps(&json!(s), Opts::DEFAULT_UTF8)
}

/// Python `float(str)` for the common forms.
fn py_float(s: &str) -> Option<f64> {
    // Any Unicode decimal digit counts (`float("١٢")` is 12.0).
    let mapped;
    let s = if s.is_ascii() {
        s
    } else {
        mapped = crate::ai::report::pyx::ascii_decimal_digits(s);
        &mapped
    };
    let t = strip(s);
    if t.is_empty() {
        return None;
    }
    let l = lower(t);
    let body = l.trim_start_matches(['+', '-']);
    if matches!(body, "inf" | "infinity") {
        return Some(if l.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    if body == "nan" {
        return Some(f64::NAN);
    }
    if !body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '+' | '-' | '_')) {
        return None;
    }
    // An underscore only between two digits (`1_000`, not `1__0`, `_1`, `1_`).
    let b = body.as_bytes();
    if (0..b.len()).any(|i| b[i] == b'_' && !(i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())) {
        return None;
    }
    t.replace('_', "").parse::<f64>().ok()
}

/// `_js_number`: JS `Number(x)`, `None` for NaN / ±Infinity.
pub fn js_number(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Null => return Some(0.0),
        Value::Bool(b) => return Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64()?,
        Value::Array(a) => {
            if a.is_empty() {
                return Some(0.0);
            }
            if a.len() > 1 {
                return None;
            }
            return js_number(&Value::String(js_string(v)));
        }
        Value::String(s) => {
            let t = strip(s);
            if t.is_empty() {
                return Some(0.0);
            }
            let l = lower(t);
            if t.contains('_') || matches!(l.as_str(), "nan" | "inf" | "+inf" | "-inf" | "infinity" | "+infinity" | "-infinity") {
                return None;
            }
            if let Some(hex) = l.strip_prefix("0x") {
                i64::from_str_radix(hex, 16).ok()? as f64
            } else {
                py_float(t)?
            }
        }
        Value::Object(_) => return None,
    };
    n.is_finite().then_some(n)
}

fn js_int_arg(v: Option<&Value>, default: i64) -> Option<i64> {
    let n = match v {
        None | Some(Value::Null) => js_number(&json!(default))?,
        Some(x) => js_number(x)?,
    };
    Some(n.trunc() as i64)
}

fn js_float_arg(v: &Value) -> Option<f64> {
    js_number(v)
}

static LEADING_INT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*([+-]?\d+)").unwrap());

fn js_parse_int_arg(v: Option<&Value>, default: i64) -> Option<i64> {
    match v {
        None | Some(Value::Null) => Some(default),
        Some(x) => LEADING_INT_RE.captures(&js_string(x)).and_then(|c| py_int(&c[1])),
    }
}

/// Python `int(text)` of a `[+-]?\d+` match: any Unicode decimal digit
/// counts ("٣" is 3), and a value beyond i64 saturates (Python's has no
/// limit; every caller clamps it).
fn py_int(text: &str) -> Option<i64> {
    static DIGIT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d$").unwrap());
    let is_digit = |c: char| DIGIT_RE.is_match(c.encode_utf8(&mut [0; 4]));
    let negative = text.starts_with('-');
    let mut n: i64 = 0;
    for c in text.trim_start_matches(['+', '-']).chars() {
        let d = match c.to_digit(10) {
            Some(d) => d,
            None if is_digit(c) => {
                // Decimal digits are encoded in runs of ten, zero first.
                let mut zero = c as u32;
                while char::from_u32(zero - 1).map_or(false, is_digit) {
                    zero -= 1;
                }
                (c as u32 - zero) % 10
            }
            None => return None,
        };
        n = n.saturating_mul(10).saturating_add(d as i64);
    }
    Some(if negative { -n } else { n })
}

/// `_as_scalar_float`.
pub fn as_scalar_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| !x.is_nan()),
        Value::Array(a) if a.len() == 1 => as_scalar_float(&a[0]),
        Value::String(s) => py_float(s).filter(|x| !x.is_nan()),
        _ => None,
    }
}

fn as_float_list(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(as_scalar_float).collect()).unwrap_or_default()
}

/// `_fmt_trace_num`.
pub(crate) fn fmt_trace_num(v: &Value) -> String {
    match as_scalar_float(v) {
        None => py_str(v),
        Some(n) => fmt_trace_f64(n),
    }
}

/// `_fmt_trace_num` of a float: `str(int(n))` is exact past the i64 range,
/// and `inf` / `nan` print as Python prints them.
fn fmt_trace_f64(n: f64) -> String {
    if n.is_nan() {
        "nan".into()
    } else if n.is_infinite() {
        (if n > 0.0 { "inf" } else { "-inf" }).into()
    } else if n.fract() == 0.0 {
        crate::ai::investigation::py::int_of_float_str(n)
    } else {
        pyjson::float_repr(n)
    }
}

/// `_normalize_confidence_band`.
fn normalize_confidence_band(v: Option<&Value>) -> String {
    let raw = lower(strip(&v.map(|x| if truthy(x) { py_str(x) } else { String::new() }).unwrap_or_default()))
        .replace(['-', '_'], " ");
    if raw.is_empty() {
        return String::new();
    }
    match raw.as_str() {
        "high" | "h" => return "high".into(),
        "medium" | "med" | "m" | "mid" => return "medium".into(),
        "low" | "l" => return "low".into(),
        _ => {}
    }
    if raw.contains("high") {
        "high".into()
    } else if raw.contains("medium") || raw.contains("med") {
        "medium".into()
    } else if raw.contains("low") {
        "low".into()
    } else {
        String::new()
    }
}

/// `coerce_claim_text`.
pub fn coerce_claim_text(a: &Value) -> String {
    for key in [
        "claim", "statement", "hypothesis", "conclusion", "text", "assertion", "finding", "summary", "message",
        "query", "description",
    ] {
        let v = strip(&get_str(a, key)).to_string();
        if !v.is_empty() {
            return v;
        }
    }
    let subject = strip(&get_str(a, "subject")).to_string();
    let obj = strip(&first_str(a, &["object", "target"])).to_string();
    match (subject.is_empty(), obj.is_empty()) {
        (false, false) => format!("{subject} causes {obj}"),
        (false, true) => subject,
        (true, false) => obj,
        _ => String::new(),
    }
}

/// Python `[-\s]`: its `\s` also takes the separators U+001C..U+001F.
static METRIC_SEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[-\s\x1c-\x1f]").unwrap());

/// `normalize_raw_metric`.
pub fn normalize_raw_metric(name: &str) -> String {
    let want = METRIC_SEP_RE.replace_all(&lower(strip(name)), "_").to_string();
    spec_map_str("raw_metric_aliases", &want).unwrap_or("").to_string()
}

/// `normalize_distribution_metric`.
pub fn normalize_distribution_metric(metric: &str, task: &str) -> String {
    let raw = METRIC_SEP_RE.replace_all(&lower(strip(metric)), "_").to_string();
    let dflt = if strip(task).is_empty() { "tick" } else { "execution" };
    if raw.is_empty() || raw == "auto" {
        return dflt.into();
    }
    if spec_list("dist_unsupported_metrics").contains(&raw.as_str()) {
        return String::new();
    }
    spec_map_str("dist_metric_aliases", &raw).unwrap_or(dflt).to_string()
}

/// `str(a.get(k1) or a.get(k2) or "")`.
fn first_str(a: &Value, keys: &[&str]) -> String {
    keys.iter().map(|k| get_str(a, k)).find(|s| !s.is_empty()).unwrap_or_default()
}

fn s_strip(a: &Value, key: &str) -> String {
    strip(&get_str(a, key)).to_string()
}

/// `str(a.get(k) if a.get(k) is not None else "").strip()`.
fn s_not_none(a: &Value, key: &str) -> String {
    match a.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(v) => strip(&py_str(v)).to_string(),
    }
}

/// `str(a.get(k) or default).strip().lower()`.
fn s_or(a: &Value, key: &str, default: &str) -> String {
    let s = get_str(a, key);
    lower(strip(if s.is_empty() { default } else { &s }))
}

fn present_nonblank(a: &Value, key: &str) -> bool {
    a.get(key).map_or(false, |v| !v.is_null() && !strip(&py_str(v)).is_empty())
}

fn present_nonblank_js(a: &Value, key: &str) -> bool {
    a.get(key).map_or(false, |v| !v.is_null() && !strip(&js_string(v)).is_empty())
}

fn str_list(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter(|x| truthy(x)).map(|x| json!(py_str(x))).collect())
        .unwrap_or_default()
}

fn truncate_note(note: String) -> String {
    if note.chars().count() > MAX_ANNOTATION_NOTE {
        note.chars().take(MAX_ANNOTATION_NOTE).collect::<String>().trim_end().to_string()
    } else {
        note
    }
}

fn is_list_or_none(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null) | Some(Value::Array(_)))
}

fn tabs(a: &Value) -> Value {
    json!({"tab_a": s_not_none(a, "tab_a"), "tab_b": s_not_none(a, "tab_b")})
}

fn opt_window(a: &Value, key: &str, out: &mut Map<String, Value>) -> Result<(), String> {
    if present_nonblank(a, key) {
        let w = as_scalar_float(&a[key]).ok_or_else(|| format!("{key} must be a number"))?;
        out.insert(key.into(), json!(w.max(0.0)));
    }
    Ok(())
}

/// `validate_tool_call`: `Ok(normalised_args)` or `Err(message)`.
pub fn validate_tool_call(name: &str, args: &Value) -> Result<Value, String> {
    let empty = json!({});
    let a = if args.is_object() { args } else { &empty };
    match name {
        "set_cursors" => {
            let mut times = as_float_list(a.get("timestamps"));
            if times.is_empty() {
                return Err("timestamps must be a non-empty number array".into());
            }
            times.truncate(MAX_CURSORS_TOOL);
            Ok(json!({"timestamps": times}))
        }
        "zoom_to_range" => {
            let lo = a.get("start_time").and_then(as_scalar_float);
            let hi = a.get("end_time").and_then(as_scalar_float);
            let (Some(mut lo), Some(mut hi)) = (lo, hi) else {
                return Err("start_time and end_time must be numbers".into());
            };
            if hi == lo {
                return Err("start_time and end_time must differ".into());
            }
            if hi < lo {
                std::mem::swap(&mut lo, &mut hi);
            }
            Ok(json!({"start_time": lo, "end_time": hi}))
        }
        "highlight_task" => Ok(json!({"task_name_or_id": s_strip(a, "task_name_or_id")})),
        "set_view_mode" => {
            let mode = lower(&s_strip(a, "mode"));
            if mode != "task" && mode != "core" {
                return Err("mode must be \"task\" or \"core\"".into());
            }
            let mut out = Map::new();
            out.insert("mode".into(), json!(mode));
            match a.get("orientation") {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) if s.is_empty() => {}
                Some(v) => {
                    let mut ori = lower(strip(&py_str(v)));
                    if ori == "h" || ori == "horiz" {
                        ori = "horizontal".into();
                    }
                    if ori == "v" || ori == "vert" {
                        ori = "vertical".into();
                    }
                    if ori != "horizontal" && ori != "vertical" {
                        return Err("orientation must be \"horizontal\" or \"vertical\"".into());
                    }
                    out.insert("orientation".into(), json!(ori));
                }
            }
            Ok(Value::Object(out))
        }
        "open_corridor_inspector" => Ok(json!({"core_from": s_strip(a, "core_from"), "core_to": s_strip(a, "core_to")})),
        "open_statistics_section" => {
            let mut section = s_strip(a, "section");
            if section.is_empty() {
                section = s_strip(a, "section_id");
            }
            if section.is_empty() {
                return Err("section must be a non-empty Statistics section id or title".into());
            }
            let r = resolve_stats_section_id(&section);
            Ok(json!({"section": if r.is_empty() { section } else { r }}))
        }
        "add_annotation" => {
            let t = a.get("time").and_then(as_scalar_float).ok_or("time must be a number")?;
            let note = s_strip(a, "note");
            if note.is_empty() {
                return Err("note must be a non-empty string".into());
            }
            Ok(json!({"time": t, "note": truncate_note(note)}))
        }
        "query_raw_metric" => {
            let mut task = s_strip(a, "task");
            let metric = normalize_raw_metric(&get_str(a, "metric"));
            if metric.is_empty() {
                return Err(format!("metric must be one of: {}", spec_list("raw_metric_names").join(", ")));
            }
            if task.is_empty() && metric == "interrupt_latency" {
                task = "*".into();
            }
            if task.is_empty() {
                return Err("task must be a non-empty string".into());
            }
            Ok(json!({"task": task, "metric": metric}))
        }
        "export_report" => {
            let fmt = s_or(a, "format", "html");
            let fmt = match fmt.as_str() {
                "htm" | "html" => "html",
                "csv" => "csv",
                "json" => "json",
                _ => return Err("format must be \"html\", \"csv\", or \"json\"".into()),
            };
            let m = get_str(a, "mode");
            let m = if m.is_empty() { get_str(a, "report_mode") } else { m };
            let mut mode = lower(strip(if m.is_empty() { "summary" } else { &m }));
            if !matches!(mode.as_str(), "summary" | "technical" | "full") {
                mode = "summary".into();
            }
            Ok(json!({"format": fmt, "mode": mode}))
        }
        "clear_marks" => {
            let mut what = s_or(a, "what", "all");
            what = match what.as_str() {
                "annotation" => "annotations".into(),
                "cursor" => "cursors".into(),
                "bookmark" => "bookmarks".into(),
                "marks" | "both" => "all".into(),
                _ => what,
            };
            let targets = spec_list("clear_marks_targets");
            if !targets.contains(&what.as_str()) {
                return Err(format!("what must be one of: {}", targets.join(", ")));
            }
            Ok(json!({"what": what}))
        }
        "reset_view" | "analyze_traces" | "cluster_findings" | "generate_fingerprint" | "build_causal_chain"
        | "rank_root_causes" => Ok(json!({})),
        "search_timeline" => {
            let query = s_strip(a, "query");
            if query.is_empty() {
                return Err("query must be a non-empty string".into());
            }
            let mut mode = s_or(a, "mode", "contains");
            if mode == "tag" {
                mode = "tags".into();
            }
            let modes = spec_list("find_modes");
            if !modes.contains(&mode.as_str()) {
                return Err(format!("mode must be one of: {}", modes.join(", ")));
            }
            Ok(json!({"query": query, "mode": mode}))
        }
        "trigger_compare" | "compare_performance" | "regression_explain" => Ok(tabs(a)),
        "investigate" => {
            let depth = js_int_arg(a.get("depth"), 2).ok_or("depth must be an integer 1–5")?;
            Ok(json!({"finding_id": s_strip(a, "finding_id"), "depth": depth.clamp(1, 5)}))
        }
        "detect_anomalies" => {
            let limit = js_int_arg(a.get("limit"), 10).ok_or("limit must be an integer 1–40")?;
            Ok(json!({"limit": limit.clamp(1, 40)}))
        }
        "correlate_events" => {
            let task = s_strip(a, "task");
            if task.is_empty() {
                return Err("task must be a non-empty string".into());
            }
            let mut out = Map::new();
            out.insert("task".into(), json!(task));
            out.insert("around_time".into(), Value::Null);
            out.insert("window".into(), json!(0.0));
            if present_nonblank(a, "around_time") {
                let t = as_scalar_float(&a["around_time"]).ok_or("around_time must be a number")?;
                out.insert("around_time".into(), json!(t));
            }
            opt_window(a, "window", &mut out)?;
            Ok(Value::Object(out))
        }
        "find_critical_path" => {
            let task = s_strip(a, "task");
            if task.is_empty() {
                return Err("task must be a non-empty string".into());
            }
            let mut out = Map::new();
            out.insert("task".into(), json!(task));
            out.insert("timestamp".into(), Value::Null);
            out.insert("window".into(), json!(2000.0));
            if present_nonblank(a, "timestamp") {
                let t = as_scalar_float(&a["timestamp"]).ok_or("timestamp must be a number")?;
                out.insert("timestamp".into(), json!(t));
            }
            opt_window(a, "window", &mut out)?;
            Ok(Value::Object(out))
        }
        "generate_report" => {
            let rt = s_or(a, "report_type", "performance");
            Ok(json!({"report_type": if rt.is_empty() { "performance".into() } else { rt }, "finding_id": s_strip(a, "finding_id")}))
        }
        "check_budget" => {
            let budgets = a.get("budgets").filter(|v| !v.is_null());
            if budgets.map_or(false, |b| !b.is_object()) {
                return Err("budgets must be an object".into());
            }
            let tasks = a.get("tasks").filter(|v| !v.is_null());
            if tasks.map_or(false, |t| !t.is_array()) {
                return Err("tasks must be an array".into());
            }
            let mut out = Map::new();
            if let Some(b) = budgets {
                out.insert("budgets".into(), b.clone());
            }
            if let Some(t) = tasks.and_then(Value::as_array) {
                out.insert("tasks".into(), Value::Array(t.iter().filter(|x| x.is_object()).cloned().collect()));
            }
            Ok(Value::Object(out))
        }
        "optimize" => {
            let limit = js_int_arg(a.get("limit"), 5).ok_or("limit must be an integer 1–20")?;
            Ok(json!({"limit": limit.clamp(1, 20)}))
        }
        "bookmark_finding" => {
            let t = a.get("time").and_then(as_scalar_float).ok_or("time must be a number")?;
            let mut kind = lower(&s_strip(a, "kind")).replace(['-', ' '], "_");
            if matches!(kind.as_str(), "root" | "cause" | "rca") {
                kind = "root_cause".into();
            }
            if matches!(kind.as_str(), "corr" | "related") {
                kind = "correlated".into();
            }
            if matches!(kind.as_str(), "ok" | "normal" | "ref") {
                kind = "reference".into();
            }
            let kinds = spec_list("bookmark_kinds");
            if !kinds.contains(&kind.as_str()) {
                return Err(format!("kind must be one of: {}", kinds.join(", ")));
            }
            Ok(json!({"time": t, "kind": kind, "note": truncate_note(s_strip(a, "note"))}))
        }
        "investigation_replay" | "export_investigation" => {
            let tools_run = a.get("tools_run").filter(|v| truthy(v));
            if tools_run.map_or(false, |v| !v.is_array()) {
                return Err("tools_run must be an array of strings".into());
            }
            let ev = a.get("evidence_times").filter(|v| truthy(v));
            if ev.map_or(false, |v| !v.is_array()) {
                return Err("evidence_times must be an array of numbers".into());
            }
            Ok(json!({
                "finding_id": s_strip(a, "finding_id"),
                "conclusion": s_strip(a, "conclusion"),
                "tools_run": str_list(tools_run),
                "evidence_times": as_float_list(ev),
            }))
        }
        "what_if" => {
            let mut change = s_strip(a, "change");
            let mut task = get_str(a, "task");
            if task.is_empty() {
                task = get_str(a, "task_id");
            }
            if task.is_empty() {
                task = get_str(a, "task_name_or_id");
            }
            let task = strip(&task).to_string();
            if change.is_empty() && !task.is_empty() {
                change = format!("pin {task} to preferred core");
            }
            if change.is_empty() {
                return Err(
                    "change must describe the experiment (e.g. pin CS[9] to Core_0), or pass task for a default pin".into(),
                );
            }
            Ok(json!({"change": change, "task": task}))
        }
        "optimize_experiment" => {
            let limit = js_int_arg(a.get("limit"), 5).ok_or("limit must be an integer 1–12")?;
            Ok(json!({"task": s_strip(a, "task"), "limit": limit.clamp(1, 12)}))
        }
        "baseline_score" => {
            let baseline = a.get("baseline").filter(|v| !v.is_null());
            if baseline.map_or(false, |b| !b.is_object()) {
                return Err("baseline must be an object".into());
            }
            let snapshot = a.get("snapshot").filter(|v| !v.is_null());
            if snapshot.map_or(false, |b| !b.is_object()) {
                return Err("snapshot must be an object".into());
            }
            let mut out = Map::new();
            out.insert("task".into(), json!(s_strip(a, "task")));
            if let Some(b) = baseline {
                out.insert("baseline".into(), b.clone());
            }
            if let Some(s) = snapshot {
                out.insert("snapshot".into(), s.clone());
            }
            Ok(Value::Object(out))
        }
        "recommend_experiments" => {
            let limit = js_int_arg(a.get("limit"), 5).ok_or("limit must be an integer 1–20")?;
            Ok(json!({"finding_id": s_strip(a, "finding_id"), "task": s_strip(a, "task"), "limit": limit.clamp(1, 20)}))
        }
        "detect_priority_inversion" => {
            let mut out = Map::new();
            out.insert("task".into(), json!(s_strip(a, "task")));
            out.insert("window".into(), Value::Null);
            if present_nonblank_js(a, "window") {
                let w = js_float_arg(&a["window"]).ok_or("window must be a number")?;
                out.insert("window".into(), json!(w.max(0.0)));
            }
            Ok(Value::Object(out))
        }
        "find_related_findings" => {
            let limit = js_int_arg(a.get("limit"), 10).ok_or("limit must be an integer 1–40")?;
            let mut out = Map::new();
            out.insert("finding_id".into(), json!(s_strip(a, "finding_id")));
            out.insert("task".into(), json!(s_strip(a, "task")));
            out.insert("metric".into(), json!(lower(&s_strip(a, "metric"))));
            out.insert("window".into(), Value::Null);
            out.insert("limit".into(), json!(limit.clamp(1, 40)));
            if present_nonblank_js(a, "window") {
                let w = js_float_arg(&a["window"]).ok_or("window must be a number")?;
                out.insert("window".into(), json!(w.max(0.0)));
            }
            Ok(Value::Object(out))
        }
        "compare_tasks" => {
            let (ta, tb) = (s_strip(a, "task_a"), s_strip(a, "task_b"));
            if ta.is_empty() || tb.is_empty() {
                return Err("task_a and task_b must be non-empty strings".into());
            }
            let metrics = a.get("metrics").filter(|v| !v.is_null());
            if metrics.map_or(false, |m| !m.is_array()) {
                return Err("metrics must be an array".into());
            }
            let mut out = Map::new();
            out.insert("task_a".into(), json!(ta));
            out.insert("task_b".into(), json!(tb));
            if let Some(m) = metrics.and_then(Value::as_array) {
                let v: Vec<Value> = m
                    .iter()
                    .filter(|x| truthy(x) && !strip(&py_str(x)).is_empty())
                    .map(|x| json!(lower(strip(&py_str(x)))))
                    .collect();
                out.insert("metrics".into(), Value::Array(v));
            }
            Ok(Value::Object(out))
        }
        "explain_finding" => {
            let level = s_or(a, "level", "technical");
            let level = if level.is_empty() { "technical".to_string() } else { level };
            if !matches!(level.as_str(), "quick" | "technical" | "deep") {
                return Err("level must be \"quick\", \"technical\", or \"deep\"".into());
            }
            Ok(json!({"finding_id": s_strip(a, "finding_id"), "level": level}))
        }
        "interpret_query" => {
            let q = s_strip(a, "question");
            if q.is_empty() {
                return Err("question must be a non-empty string".into());
            }
            Ok(json!({"question": q}))
        }
        "validate_experiment" => {
            let e = a.get("expected").filter(|v| v.is_object()).cloned().unwrap_or(json!({}));
            let x = a.get("actual").filter(|v| v.is_object()).cloned().unwrap_or(json!({}));
            Ok(json!({"expected": e, "actual": x}))
        }
        "manage_hypotheses" => {
            let hid = s_strip(a, "hypothesis_id");
            if hid.is_empty() {
                return Err("hypothesis_id must be a non-empty string".into());
            }
            let status = lower(&s_strip(a, "status"));
            if !matches!(status.as_str(), "supported" | "possible" | "rejected" | "need_evidence") {
                return Err("status must be supported|possible|rejected|need_evidence".into());
            }
            Ok(json!({"hypothesis_id": hid, "status": status, "reason": s_strip(a, "reason"), "finding_id": s_strip(a, "finding_id")}))
        }
        "plan_investigation" => Ok(json!({"question": s_strip(a, "question"), "finding_id": s_strip(a, "finding_id")})),
        "suggest_scope" => Ok(json!({"question": s_strip(a, "question")})),
        "detect_contradictions" => {
            let m = a.get("metrics").filter(|v| v.is_object()).cloned().unwrap_or(json!({}));
            Ok(json!({"hypothesis": s_strip(a, "hypothesis"), "metrics": m}))
        }
        "assess_evidence_sufficiency" => {
            if !is_list_or_none(a.get("tools_run")) {
                return Err("tools_run must be an array".into());
            }
            Ok(json!({"tools_run": all_str_list(a.get("tools_run"))}))
        }
        "find_similar_investigations" => {
            let limit = js_parse_int_arg(a.get("limit"), 5).ok_or("limit must be an integer")?;
            Ok(json!({"limit": limit}))
        }
        "regression_localize" => {
            let la = s_or_keep(a, "label_a", "A");
            let lb = s_or_keep(a, "label_b", "B");
            Ok(json!({"label_a": la, "label_b": lb}))
        }
        "generate_experiment_plan" => {
            let limit = js_parse_int_arg(a.get("limit"), 3).unwrap_or(3);
            Ok(json!({"task": s_strip(a, "task"), "limit": limit}))
        }
        "record_experiment_outcome" => Ok(json!({
            "change": s_strip(a, "change"), "predicted": s_strip(a, "predicted"),
            "actual": s_strip(a, "actual"), "quality": s_strip(a, "quality"),
        })),
        "score_investigation" => {
            if !is_list_or_none(a.get("tools_run")) {
                return Err("tools_run must be an array".into());
            }
            let elapsed = match a.get("elapsed_s") {
                None | Some(Value::Null) => Value::Null,
                Some(Value::String(s)) if s.is_empty() => Value::Null,
                Some(v) => match as_py_float(v).ok_or("elapsed_s must be a number")? {
                    x if x.is_finite() => json!(x),
                    // A JSON value cannot hold them: kept as the text that
                    // the dispatch's `float(elapsed)` reads back.
                    x if x.is_nan() => json!("nan"),
                    x => json!(if x > 0.0 { "inf" } else { "-inf" }),
                },
            };
            Ok(json!({
                "tools_run": all_str_list(a.get("tools_run")),
                "conclusion": s_strip(a, "conclusion"),
                "confidence": normalize_confidence_band(a.get("confidence")),
                "elapsed_s": elapsed,
            }))
        }
        "analyze_temporal_causality" | "build_task_dependency_graph" | "decompose_response_time" => {
            Ok(json!({"task": s_strip(a, "task")}))
        }
        "verify_claim" => {
            let claim = coerce_claim_text(a);
            if claim.is_empty() {
                return Err("claim must be a non-empty string".into());
            }
            let ev = a.get("evidence").filter(|v| !v.is_null());
            if ev.map_or(false, |v| !v.is_array()) {
                return Err("evidence must be an array".into());
            }
            let ct = s_strip(a, "claim_type");
            Ok(json!({
                "claim": claim,
                "claim_type": if ct.is_empty() { "causal".into() } else { ct },
                "subject": s_strip(a, "subject"),
                "object": s_strip(a, "object"),
                "evidence": ev.cloned().unwrap_or(json!([])),
            }))
        }
        "challenge_conclusion" => {
            let c = coerce_claim_text(a);
            Ok(json!({"conclusion": if c.is_empty() { s_strip(a, "conclusion") } else { c }}))
        }
        "investigation_memory" => {
            let rec = a.get("record").filter(|v| v.is_object()).cloned().unwrap_or(Value::Null);
            let limit = js_parse_int_arg(a.get("limit"), 5).ok_or("limit must be an integer")?;
            let action = s_strip(a, "action");
            Ok(json!({"action": if action.is_empty() { "recall".into() } else { action }, "record": rec, "limit": limit}))
        }
        "cluster_incidents" => {
            let win = match a.get("window_ns") {
                None => 1e6,
                Some(v) => as_py_float(v).ok_or("window_ns must be a number")?,
            };
            Ok(json!({"window_ns": win}))
        }
        "close_investigation" => Ok(json!({
            "conclusion": s_strip(a, "conclusion"),
            "confidence": normalize_confidence_band(a.get("confidence")),
        })),
        "analyze_distribution" => {
            if !is_list_or_none(a.get("values")) {
                return Err("values must be an array".into());
            }
            let metric = s_strip(a, "metric");
            if !metric.is_empty() && normalize_distribution_metric(&metric, &get_str(a, "task")).is_empty() {
                return Err("analyze_distribution does not support interrupt latency; use query_raw_metric with \
                            interrupt_latency, or blocking for off-CPU wait"
                    .into());
            }
            Ok(json!({
                "values": a.get("values").and_then(Value::as_array).cloned().unwrap_or_default(),
                "metric": metric,
                "task": s_strip(a, "task"),
            }))
        }
        "analyze_periodicity" => {
            if !is_list_or_none(a.get("times")) {
                return Err("times must be an array".into());
            }
            if !is_list_or_none(a.get("durations")) {
                return Err("durations must be an array".into());
            }
            let expected = match a.get("expected") {
                None | Some(Value::Null) => Value::Null,
                Some(Value::String(s)) if s.is_empty() => Value::Null,
                Some(v) => json!(js_float_arg(v).ok_or("expected must be a number")?),
            };
            let src = s_or(a, "source", "auto");
            let src = if src.is_empty() { "auto".to_string() } else { src };
            if !matches!(src.as_str(), "auto" | "tick" | "sti" | "isr" | "timer" | "release") {
                return Err("source must be auto|tick|sti|isr|timer|release".into());
            }
            Ok(json!({
                "times": a.get("times").and_then(Value::as_array).cloned().unwrap_or_default(),
                "expected": expected,
                "source": src,
                "task": s_strip(a, "task"),
                "durations": a.get("durations").and_then(Value::as_array).cloned().unwrap_or_default(),
            }))
        }
        "summarize_investigation_context" => {
            if !is_list_or_none(a.get("tools_run")) {
                return Err("tools_run must be an array".into());
            }
            Ok(json!({"conclusion": s_strip(a, "conclusion"), "tools_run": all_str_list(a.get("tools_run"))}))
        }
        _ => Err(format!("unknown tool {}", js_quote(name))),
    }
}

/// `str(a.get(k) or d).strip() or d`.
fn s_or_keep(a: &Value, key: &str, d: &str) -> String {
    let s = get_str(a, key);
    let s = strip(if s.is_empty() { d } else { &s }).to_string();
    if s.is_empty() { d.to_string() } else { s }
}

/// `[str(t) for t in (v or [])]` (keeps falsy items, unlike `str_list`).
fn all_str_list(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| json!(py_str(x))).collect()).unwrap_or_default()
}

/// Python `float(x)` for a JSON value.
fn as_py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(*b as i64 as f64),
        Value::String(s) => py_float(s),
        _ => None,
    }
}

/// `summarise_tool_call`: one-line label for a tool card.
pub fn summarise_tool_call(name: &str, args: &Value) -> String {
    let empty = json!({});
    let a = if args.is_object() { args } else { &empty };
    let g = |k: &str| strip(&get_str(a, k)).to_string();
    let or = |k: &str, d: &str| {
        let s = g(k);
        if s.is_empty() { d.to_string() } else { s }
    };
    let short = |s: &str| if s.chars().count() <= 40 { s.to_string() } else { format!("{}…", s.chars().take(37).collect::<String>()) };
    let pyval = |k: &str, d: &str| a.get(k).map(py_str).unwrap_or_else(|| d.to_string());
    match name {
        "set_cursors" => {
            let times = as_float_list(a.get("timestamps"));
            if times.is_empty() {
                return "Set cursors".into();
            }
            let shown: Vec<String> = times.iter().take(MAX_CURSORS_TOOL).map(|t| fmt_trace_f64(*t)).collect();
            format!("Set cursors at [{}]", shown.join(", "))
        }
        "zoom_to_range" => match (a.get("start_time").and_then(as_py_float), a.get("end_time").and_then(as_py_float)) {
            (Some(lo), Some(hi)) => format!("Zoom to range {}–{}", fmt_trace_f64(lo), fmt_trace_f64(hi)),
            _ => "Zoom to range".into(),
        },
        "highlight_task" => {
            let k = g("task_name_or_id");
            if k.is_empty() { "Clear task highlight".into() } else { format!("Highlight task {k}") }
        }
        "set_view_mode" => {
            // `str(a.get("mode") or "?").strip()`: a blank mode stays blank.
            let mode = a.get("mode").filter(|v| truthy(v)).map_or_else(|| "?".to_string(), |v| strip(&py_str(v)).to_string());
            let mut label = format!("Set view mode {mode}");
            let ori = g("orientation");
            if !ori.is_empty() {
                label.push_str(&format!(", {ori}"));
            }
            label
        }
        "open_corridor_inspector" => {
            let (s, d) = (g("core_from"), g("core_to"));
            if !s.is_empty() && !d.is_empty() { format!("Open corridor inspector {s} → {d}") } else { "Open corridor inspector".into() }
        }
        "open_statistics_section" => {
            let mut sec = g("section");
            if sec.is_empty() {
                sec = g("section_id");
            }
            if sec.is_empty() {
                sec = "section".into();
            }
            let sid = resolve_stats_section_id(&sec);
            format!("Open Statistics: {}", if sid.is_empty() { sec } else { stats_section_title(&sid) })
        }
        "add_annotation" => {
            let note = or("note", "annotation");
            match a.get("time").and_then(as_py_float) {
                Some(t) => format!("Add annotation at {}: {note}", fmt_trace_f64(t)),
                None => format!("Add annotation: {note}"),
            }
        }
        "query_raw_metric" => {
            let m = normalize_raw_metric(&get_str(a, "metric"));
            let m = if m.is_empty() { { let s = get_str(a, "metric"); if s.is_empty() { "?".into() } else { s } } } else { m };
            format!("Query {m} for {}", or("task", "?"))
        }
        "export_report" => format!("Export {} report", lower(&or("format", "html"))),
        "clear_marks" => format!("Clear marks ({})", or("what", "all")),
        "reset_view" => "Reset view".into(),
        "search_timeline" => format!("Search timeline [{}] {}", or("mode", "contains"), js_quote(&short(&g("query")))),
        "trigger_compare" => format!("Compare tabs {} vs {}", or("tab_a", "0"), or("tab_b", "1")),
        "investigate" => format!("Investigate {} (depth {})", or("finding_id", "top finding"), pyval("depth", "2")),
        "detect_anomalies" => format!("Detect anomalies (limit {})", pyval("limit", "10")),
        "correlate_events" => format!("Correlate events for {}", or("task", "?")),
        "find_critical_path" => {
            let task = or("task", "?");
            match a.get("timestamp").filter(|v| !v.is_null()) {
                Some(ts) => format!("Find critical path for {task} @ {}", fmt_trace_num(ts)),
                None => format!("Find critical path for {task}"),
            }
        }
        "compare_performance" => "Compare performance (A vs B)".into(),
        "generate_report" => format!("Generate {} report", { let s = get_str(a, "report_type"); if s.is_empty() { "performance".into() } else { s } }),
        "check_budget" => {
            let n = a.get("tasks").and_then(Value::as_array).map_or(0, |t| t.len());
            if n > 0 { format!("Check budget ({n} task row(s))") } else { "Check budget".into() }
        }
        "optimize" => format!("Optimize (limit {})", pyval("limit", "5")),
        "regression_explain" => "Explain regression (A vs B)".into(),
        "bookmark_finding" => {
            let kind = or("kind", "evidence");
            match a.get("time").and_then(as_py_float) {
                Some(t) => format!("Bookmark {kind} at {}", fmt_trace_f64(t)),
                None => format!("Bookmark {kind}"),
            }
        }
        "investigation_replay" => format!("Investigation replay ({})", or("finding_id", "top finding")),
        "what_if" => {
            let s = short(&g("change"));
            if s.is_empty() { "What-if".into() } else { format!("What-if: {s}") }
        }
        "optimize_experiment" => format!("Optimize experiment ({}, limit {})", or("task", "auto"), pyval("limit", "5")),
        "analyze_traces" => "Analyze loaded traces".into(),
        "baseline_score" => format!("Baseline score ({})", or("task", "all tasks")),
        "recommend_experiments" => {
            let (f, t) = (g("finding_id"), g("task"));
            format!("Recommend experiments ({})", if !f.is_empty() { f } else if !t.is_empty() { t } else { "top finding".into() })
        }
        "export_investigation" => "Export investigation (JSON)".into(),
        "detect_priority_inversion" => format!("Detect priority inversion ({})", or("task", "all tasks")),
        "find_related_findings" => {
            let l = [g("finding_id"), g("task"), g("metric")].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| "top finding".into());
            format!("Find related findings ({l})")
        }
        "compare_tasks" => format!("Compare tasks {} vs {}", or("task_a", "?"), or("task_b", "?")),
        "explain_finding" => format!("Explain finding {} ({})", or("finding_id", "top finding"), or("level", "technical")),
        "interpret_query" => {
            let s = short(&g("question"));
            if s.is_empty() { "Interpret query".into() } else { format!("Interpret query {}", js_quote(&s)) }
        }
        "validate_experiment" => "Validate experiment (expected vs actual)".into(),
        "manage_hypotheses" => format!("Hypothesis {} → {}", or("hypothesis_id", "hypothesis"), or("status", "status")),
        "plan_investigation" => "Plan investigation".into(),
        "suggest_scope" => "Suggest investigation scope".into(),
        "detect_contradictions" => "Detect contradictions".into(),
        "assess_evidence_sufficiency" => "Assess evidence sufficiency".into(),
        "cluster_findings" => "Cluster findings".into(),
        "generate_fingerprint" => "Generate trace fingerprint".into(),
        "find_similar_investigations" => "Find similar investigations".into(),
        "regression_localize" => "Localize regression".into(),
        "build_causal_chain" => "Build causal chain".into(),
        "generate_experiment_plan" => "Generate experiment plan".into(),
        "record_experiment_outcome" => "Record experiment outcome".into(),
        "score_investigation" => "Score investigation".into(),
        "analyze_temporal_causality" => "Analyze temporal causality".into(),
        "build_task_dependency_graph" => "Build task dependency graph".into(),
        "decompose_response_time" => "Decompose response time".into(),
        "rank_root_causes" => "Rank root causes".into(),
        "verify_claim" => "Verify claim".into(),
        "challenge_conclusion" => "Challenge conclusion".into(),
        "investigation_memory" => "Investigation memory".into(),
        "cluster_incidents" => "Cluster incidents".into(),
        "close_investigation" => "Close investigation".into(),
        "analyze_distribution" => "Analyze distribution".into(),
        "analyze_periodicity" => "Analyze periodicity".into(),
        "summarize_investigation_context" => "Summarize investigation context".into(),
        _ => name.replace('_', " "),
    }
}

/// `format_tool_action_label`.
pub fn format_tool_action_label(name: &str, args: &Value) -> String {
    format!("[{}] {}", classify_viewer_tool(name), summarise_tool_call(name, args))
}

// ---- results / messages --------------------------------------------------

/// `tool_result_payload(ok, message, **extra)`.
pub fn tool_result_payload(ok: bool, message: &str) -> Value {
    json!({"ok": ok, "message": message})
}

/// `format_tool_result_content`: compact UTF-8 JSON.
pub fn format_tool_result_content(result: &Value) -> String {
    pyjson::compact(result)
}

/// `parse_tool_arguments`.
pub fn parse_tool_arguments(raw: Option<&Value>) -> Value {
    match raw {
        None | Some(Value::Null) => json!({}),
        Some(Value::Object(m)) => Value::Object(m.clone()),
        Some(v) => {
            let text = match v {
                Value::String(s) => strip(s).to_string(),
                other => strip(&py_str(other)).to_string(),
            };
            if text.is_empty() {
                return json!({});
            }
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(m)) => Value::Object(m),
                _ => json!({}),
            }
        }
    }
}

/// `message_content_text`.
pub fn message_content_text(content: &Value) -> String {
    match content {
        Value::Null => String::new(),
        Value::String(s) => strip(s).to_string(),
        Value::Array(a) => {
            let mut parts: Vec<String> = vec![];
            for item in a {
                match item {
                    Value::String(s) => parts.push(s.clone()),
                    Value::Object(m) => {
                        let ty = m.get("type");
                        let ok_ty = match ty {
                            None | Some(Value::Null) => true,
                            Some(Value::String(t)) => t == "text" || t == "output_text",
                            _ => false,
                        };
                        if ok_ty || m.contains_key("text") {
                            let t = get_str(item, "text");
                            parts.push(if t.is_empty() { get_str(item, "content") } else { t });
                        }
                    }
                    _ => {}
                }
            }
            strip(&parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n")).to_string()
        }
        other => strip(&py_str(other)).to_string(),
    }
}

/// `assistant_message_text`.
pub fn assistant_message_text(msg: &Value, choice: &Value) -> String {
    let null = Value::Null;
    for src in [
        msg.get("content"),
        msg.get("refusal"),
        msg.get("reasoning_content"),
        msg.get("reasoning"),
        choice.get("text"),
        choice.get("content"),
    ] {
        let t = message_content_text(src.unwrap_or(&null));
        if !t.is_empty() {
            return t;
        }
    }
    String::new()
}

fn sig_in(obj: &Value) -> String {
    for k in ["thought_signature", "thoughtSignature"] {
        if let Some(s) = obj.get(k).and_then(Value::as_str) {
            if !strip(s).is_empty() {
                return strip(s).to_string();
            }
        }
    }
    String::new()
}

/// `thought_signature_from_obj`.
pub fn thought_signature_from_obj(obj: &Value) -> String {
    if !obj.is_object() {
        return String::new();
    }
    let s = sig_in(obj);
    if !s.is_empty() {
        return s;
    }
    if let Some(extra) = obj.get("extra_content").filter(|e| e.is_object()) {
        let google = extra.get("google").filter(|g| g.is_object()).cloned().unwrap_or(json!({}));
        for src in [&google, extra] {
            let s = sig_in(src);
            if !s.is_empty() {
                return s;
            }
        }
    }
    if let Some(f) = obj.get("function").filter(|f| f.is_object()) {
        let s = sig_in(f);
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

fn attach_thought_signature(call: &mut Value, sig: &str) {
    let sig = strip(sig);
    if sig.is_empty() {
        return;
    }
    let mut extra = call.get("extra_content").filter(|e| e.is_object()).cloned().unwrap_or(json!({}));
    let mut google = extra.get("google").filter(|g| g.is_object()).cloned().unwrap_or(json!({}));
    google["thought_signature"] = json!(sig);
    extra["google"] = google;
    call["extra_content"] = extra;
}

/// `needs_gemini_thought_signatures`.
pub fn needs_gemini_thought_signatures(base_url: &str, preset: &str) -> bool {
    let blob = lower(&format!("{base_url} {preset}"));
    blob.contains("generativelanguage") || blob.contains("gemini")
}

/// `ensure_gemini_thought_signatures`.
pub fn ensure_gemini_thought_signatures(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .filter(|m| m.is_object())
        .map(|m| {
            if get_str(m, "role") != "assistant" {
                return m.clone();
            }
            let Some(calls) = m.get("tool_calls").and_then(Value::as_array).filter(|c| !c.is_empty()) else {
                return m.clone();
            };
            let mut copied = m.clone();
            let new_calls: Vec<Value> = calls
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    if !c.is_object() {
                        return c.clone();
                    }
                    let mut c = c.clone();
                    let mut sig = thought_signature_from_obj(&c);
                    if i == 0 && sig.is_empty() {
                        sig = "skip_thought_signature_validator".into();
                    }
                    if !sig.is_empty() {
                        attach_thought_signature(&mut c, &sig);
                    }
                    c
                })
                .collect();
            copied["tool_calls"] = Value::Array(new_calls);
            copied
        })
        .collect()
}

fn raw_tool_call_name(obj: &Value) -> String {
    if !obj.is_object() {
        return String::new();
    }
    let f = obj.get("function").filter(|f| f.is_object()).cloned().unwrap_or(json!({}));
    for v in [get_str(&f, "name"), get_str(obj, "name"), get_str(obj, "tool")] {
        if !v.is_empty() {
            return strip(&v).to_string();
        }
    }
    for k in ["function_call", "functionCall"] {
        if let Some(n) = obj.get(k).filter(|n| n.is_object()) {
            let s = strip(&get_str(n, "name")).to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    if let Some(extra) = obj.get("extra_content").filter(|e| e.is_object()) {
        let google = extra.get("google").filter(|g| g.is_object()).cloned().unwrap_or(json!({}));
        for src in [&google, extra] {
            for k in ["function_call", "functionCall"] {
                if let Some(n) = src.get(k).filter(|n| n.is_object()) {
                    let s = strip(&get_str(n, "name")).to_string();
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
            let s = strip(&get_str(src, "name")).to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    String::new()
}

fn tool_call_id(obj: &Value, index: usize) -> String {
    let c = strip(&get_str(obj, "id")).to_string();
    if c.is_empty() { format!("call_{index}") } else { c }
}

fn extracted(cid: String, name: String, arguments: Value, sig: String) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(cid));
    m.insert("name".into(), json!(name));
    m.insert("arguments".into(), arguments);
    if !sig.is_empty() {
        m.insert("thought_signature".into(), json!(sig));
    }
    Value::Object(m)
}

/// First present key (`a.get(k1, a.get(k2, ...))`).
fn first_of<'a>(o: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| o.get(*k))
}

/// `extract_tool_calls`: `[{"id","name","arguments"(,"thought_signature")}]`.
pub fn extract_tool_calls(message: &Value) -> Vec<Value> {
    if !message.is_object() {
        return vec![];
    }
    let mut out: Vec<Value> = vec![];
    let mut calls = message.get("tool_calls").cloned().unwrap_or(Value::Null);
    if let Value::String(s) = &calls {
        calls = serde_json::from_str(s).unwrap_or(json!([]));
    }
    if let Value::Array(a) = &calls {
        for (i, call) in a.iter().enumerate() {
            if !call.is_object() {
                continue;
            }
            let f = call.get("function").filter(|f| f.is_object()).cloned().unwrap_or(json!({}));
            let raw = raw_tool_call_name(call);
            let name = canonical_tool_name(&raw);
            if name.is_empty() || (!is_viewer_tool(&name) && looks_like_nextstep_pseudo_tool(&raw)) {
                continue;
            }
            let args_src = f.get("arguments").or_else(|| first_of(call, &["arguments", "args", "input"]));
            out.push(extracted(tool_call_id(call, i), name, parse_tool_arguments(args_src), thought_signature_from_obj(call)));
        }
    }
    if let Some(legacy) = message.get("function_call").filter(|l| l.is_object() && truthy(&l["name"])) {
        let raw = strip(&py_str(&legacy["name"])).to_string();
        let name = canonical_tool_name(&raw);
        if !name.is_empty() && !(!is_viewer_tool(&name) && looks_like_nextstep_pseudo_tool(&raw)) {
            let cid = { let c = get_str(legacy, "id"); if c.is_empty() { "call_0".into() } else { c } };
            out.push(extracted(cid, name, parse_tool_arguments(legacy.get("arguments")), thought_signature_from_obj(legacy)));
        }
    }
    if let Some(Value::Array(parts)) = message.get("content") {
        for (i, part) in parts.iter().enumerate() {
            if !part.is_object() {
                continue;
            }
            let ptype = get_str(part, "type");
            let nested = part
                .get("functionCall")
                .filter(|n| n.is_object())
                .or_else(|| part.get("function_call").filter(|n| n.is_object()));
            let nested_named = nested.map_or(false, |n| truthy(n.get("name").unwrap_or(&Value::Null)));
            if !matches!(ptype.as_str(), "tool_use" | "function_call" | "tool_call" | "functionCall") && !nested_named {
                continue;
            }
            let raw = raw_tool_call_name(part);
            let name = canonical_tool_name(&raw);
            if name.is_empty() || (!is_viewer_tool(&name) && looks_like_nextstep_pseudo_tool(&raw)) {
                continue;
            }
            let empty = json!({});
            let n = nested.unwrap_or(&empty);
            let src = first_of(part, &["input", "arguments", "args"]).or_else(|| first_of(n, &["args", "arguments"]));
            let cid = { let c = strip(&get_str(part, "id")).to_string(); if c.is_empty() { format!("part_{i}") } else { c } };
            out.push(extracted(cid, name, parse_tool_arguments(src), thought_signature_from_obj(part)));
        }
    }
    if !out.is_empty() && strip(&get_str(&out[0], "thought_signature")).is_empty() {
        let mut fb = thought_signature_from_obj(message);
        if fb.is_empty() {
            if let Some(Value::Array(parts)) = message.get("content") {
                for p in parts {
                    fb = thought_signature_from_obj(p);
                    if !fb.is_empty() {
                        break;
                    }
                }
            }
        }
        if !fb.is_empty() {
            out[0]["thought_signature"] = json!(fb);
        }
    }
    out
}

static BTFTOOL_FENCE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)```(?:btftool|tool_call|tool-call)\s*\n(.*?)```").unwrap());
static XML_TOOL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?is)<tool_call>\s*(.*?)\s*</tool_call>").unwrap());
static NL3_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());

/// `_loads_json_values`: one value, or several concatenated / NDJSON values.
fn loads_json_values(body: &str) -> Vec<Value> {
    let src = strip(body);
    if src.is_empty() {
        return vec![];
    }
    if let Ok(v) = serde_json::from_str::<Value>(src) {
        return vec![v];
    }
    let mut out = vec![];
    let stream = serde_json::Deserializer::from_str(src).into_iter::<Value>();
    for v in stream {
        match v {
            Ok(v) => out.push(v),
            Err(_) => break,
        }
    }
    out
}

/// Sorted-key canonical JSON (the `json.dumps(sort_keys=True)` dedupe key).
fn sorted_key(v: &Value) -> String {
    fn sort(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|k| (k.clone(), sort(&m[k]))).collect())
            }
            Value::Array(a) => Value::Array(a.iter().map(sort).collect()),
            o => o.clone(),
        }
    }
    pyjson::dumps(&sort(v), Opts::DEFAULT)
}

fn tool_call_from_obj(obj: &Value, idx: usize) -> Option<Value> {
    if !obj.is_object() {
        return None;
    }
    let mut name = strip(&first_str(obj, &["name", "tool"])).to_string();
    let f = obj.get("function").filter(|f| f.is_object() && truthy(f));
    let args = if let Some(f) = f {
        if name.is_empty() {
            name = strip(&get_str(f, "name")).to_string();
        }
        parse_tool_arguments(f.get("arguments").or_else(|| obj.get("arguments")))
    } else {
        let raw = [obj.get("arguments"), obj.get("parameters"), obj.get("args")]
            .into_iter()
            .flatten()
            .find(|v| truthy(v))
            .cloned()
            .unwrap_or(Value::Null);
        let mut args = if raw.is_object() { raw } else { parse_tool_arguments(Some(&raw)) };
        if !truthy(&args) {
            args = Value::Object(
                obj.as_object()
                    .unwrap()
                    .iter()
                    .filter(|(k, _)| !matches!(k.as_str(), "name" | "tool" | "function" | "id" | "type"))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            );
        }
        args
    };
    let name = canonical_tool_name(&name);
    if !is_viewer_tool(&name) {
        return None;
    }
    let ok = validate_tool_call(&name, &args).ok()?;
    Some(json!({"id": format!("text_{idx}"), "name": name, "arguments": if truthy(&ok) || !ok.is_object() { ok } else { args }}))
}

/// `parse_tool_calls_from_text`: ```btftool fences and <tool_call> blobs.
pub fn parse_tool_calls_from_text(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    let mut seen: Vec<(String, String)> = vec![];
    let mut add = |obj: &Value, out: &mut Vec<Value>| {
        if let Some(call) = tool_call_from_obj(obj, out.len()) {
            let key = (get_str(&call, "name"), sorted_key(&call["arguments"]));
            if !seen.contains(&key) {
                seen.push(key);
                out.push(call);
            }
        }
    };
    for m in BTFTOOL_FENCE_RE.captures_iter(text) {
        for data in loads_json_values(m.get(1).map_or("", |g| g.as_str())) {
            match &data {
                Value::Array(items) => items.iter().for_each(|it| add(it, &mut out)),
                other => add(other, &mut out),
            }
        }
    }
    for m in XML_TOOL_RE.captures_iter(text) {
        let body = strip(m.get(1).map_or("", |g| g.as_str())).to_string();
        if let Ok(v) = serde_json::from_str::<Value>(&body) {
            add(&v, &mut out);
            continue;
        }
        if let Some((first, rest)) = body.split_once('\n') {
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                add(&json!({"name": strip(first), "arguments": v}), &mut out);
            }
        }
    }
    out
}

/// `merge_tool_calls`: native calls first, then unique text-parsed calls.
pub fn merge_tool_calls(structured: &[Value], from_text: &[Value]) -> Vec<Value> {
    let mut out = vec![];
    let mut seen: Vec<(String, String)> = vec![];
    for call in structured.iter().chain(from_text) {
        if !call.is_object() || !truthy(call.get("name").unwrap_or(&Value::Null)) {
            continue;
        }
        let args = call.get("arguments").filter(|a| truthy(a)).cloned().unwrap_or(json!({}));
        let key = (py_str(&call["name"]), sorted_key(&args));
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(call.clone());
    }
    out
}

/// `strip_parsed_tool_markup`.
pub fn strip_parsed_tool_markup(text: &str) -> String {
    let out = BTFTOOL_FENCE_RE.replace_all(text, "");
    let out = XML_TOOL_RE.replace_all(&out, "");
    strip(&NL3_RE.replace_all(&out, "\n\n")).to_string()
}

/// `canonical_assistant_tool_message`.
pub fn canonical_assistant_tool_message(content: &Value, calls: &[Value]) -> Value {
    let mut calls_out: Vec<Value> = vec![];
    for (i, call) in calls.iter().enumerate() {
        if !call.is_object() {
            continue;
        }
        let name = strip(&get_str(call, "name")).to_string();
        if name.is_empty() {
            continue;
        }
        let arg_s = match call.get("arguments") {
            Some(Value::String(s)) => s.clone(),
            Some(v @ Value::Object(_)) => pyjson::dumps(v, Opts::DEFAULT),
            _ => "{}".into(),
        };
        let mut entry = json!({"id": tool_call_id(call, i), "type": "function", "function": {"name": name, "arguments": arg_s}});
        let mut sig = strip(&get_str(call, "thought_signature")).to_string();
        if sig.is_empty() {
            sig = thought_signature_from_obj(call);
        }
        if !sig.is_empty() {
            attach_thought_signature(&mut entry, &sig);
        }
        calls_out.push(entry);
    }
    let text = message_content_text(content);
    let mut msg = Map::new();
    msg.insert("role".into(), json!("assistant"));
    msg.insert("content".into(), if text.is_empty() { Value::Null } else { json!(text) });
    if !calls_out.is_empty() {
        msg.insert("tool_calls".into(), Value::Array(calls_out));
    }
    Value::Object(msg)
}

/// `tool_result_message`.
pub fn tool_result_message(tool_call_id: &str, name: &str, content: &Value) -> Value {
    let cid = { let c = strip(tool_call_id); if c.is_empty() { "call_0" } else { c } };
    let body = match content {
        Value::String(s) => s.clone(),
        v @ Value::Object(_) => format_tool_result_content(v),
        other => format_tool_result_content(&json!({"ok": false, "message": if truthy(other) { py_str(other) } else { String::new() }})),
    };
    let mut m = Map::new();
    m.insert("role".into(), json!("tool"));
    m.insert("tool_call_id".into(), json!(cid));
    m.insert("content".into(), json!(body));
    let f = strip(name);
    if !f.is_empty() {
        m.insert("name".into(), json!(f));
    }
    Value::Object(m)
}

/// `normalize_tool_chat_messages`: fill tool follow-up names (Gemini).
pub fn normalize_tool_chat_messages(messages: &[Value]) -> Vec<Value> {
    let mut out = vec![];
    let mut unused: Vec<(String, String)> = vec![];
    for msg in messages.iter().filter(|m| m.is_object()) {
        let role = get_str(msg, "role");
        if role == "assistant" {
            let ex = extract_tool_calls(msg);
            if !ex.is_empty() {
                let canon = canonical_assistant_tool_message(msg.get("content").unwrap_or(&Value::Null), &ex);
                unused = extract_tool_calls(&canon)
                    .iter()
                    .map(|c| (get_str(c, "id"), strip(&get_str(c, "name")).to_string()))
                    .filter(|(i, n)| !i.is_empty() && !n.is_empty())
                    .collect();
                out.push(canon);
            } else {
                out.push(msg.clone());
                unused.clear();
            }
            continue;
        }
        if role == "tool" {
            let mut copied = msg.clone();
            let mut cid = strip(&first_str(&copied, &["tool_call_id", "id"])).to_string();
            let mut name = strip(&get_str(&copied, "name")).to_string();
            if name.is_empty() {
                name = canonical_tool_name(&raw_tool_call_name(&copied));
            }
            if name.is_empty() && !cid.is_empty() {
                if let Some(i) = unused.iter().position(|(u, _)| *u == cid) {
                    name = unused.remove(i).1;
                }
            }
            if name.is_empty() && !unused.is_empty() {
                let (uid, uname) = unused.remove(0);
                name = uname;
                if cid.is_empty() {
                    cid = uid;
                }
            } else if !name.is_empty() && !cid.is_empty() {
                unused.retain(|(i, _)| *i != cid);
            }
            if !cid.is_empty() {
                copied["tool_call_id"] = json!(cid);
            }
            if !name.is_empty() {
                copied["name"] = json!(name);
            }
            out.push(copied);
            continue;
        }
        out.push(msg.clone());
    }
    out
}

// ---- chat body helpers ----------------------------------------------------

fn choice0(body: &Value) -> Value {
    body.get("choices").and_then(Value::as_array).and_then(|a| a.first()).filter(|c| c.is_object()).cloned().unwrap_or(json!({}))
}

fn finish_reason(choice: &Value) -> String {
    for k in ["finish_reason", "finishReason"] {
        if let Some(v) = choice.get(k).filter(|v| !v.is_null()) {
            let s = strip(&py_str(v)).to_string();
            if !s.is_empty() {
                return lower(&s);
            }
        }
    }
    String::new()
}

/// `is_malformed_function_call_finish`.
pub fn is_malformed_function_call_finish(body: &Value) -> bool {
    let c = finish_reason(&choice0(body)).replace(['_', '-', ' '], "");
    c.contains("malformedfunction") || c.contains("functioncallfilter")
}

fn usage_completion_tokens(body: &Value) -> i64 {
    let Some(u) = body.get("usage").filter(|u| u.is_object()) else { return -1 };
    for k in ["completion_tokens", "completionTokens", "output_tokens"] {
        if let Some(v) = u.get(k) {
            if let Some(n) = v.as_i64() {
                return n;
            }
        }
    }
    -1
}

/// `empty_chat_completion_error`.
pub fn empty_chat_completion_error(body: &Value, had_tools: bool) -> String {
    let reason = { let r = finish_reason(&choice0(body)); if r.is_empty() { "unknown".into() } else { r } };
    let tokens = usage_completion_tokens(body);
    let model = strip(&get_str(body, "model")).to_string();
    let model_bit = if model.is_empty() { String::new() } else { format!(" model={model}") };
    let token_bit = if tokens >= 0 { format!(" completion tokens={tokens}") } else { String::new() };
    if reason == "content_filter" || reason == "safety" {
        return format!("The provider blocked the reply (safety / content filter).{model_bit}");
    }
    let mut tips = vec![
        format!("The model returned an empty assistant message (finish reason={reason}{token_bit}{model_bit})."),
        "This is a known Gemini OpenAI-compat quirk with large prompts or tool calls.".into(),
        "Retry, switch to a fuller model (for example gemini-2.5-flash), or narrow the Statistics scope.".into(),
    ];
    if had_tools {
        tips.push("Agent templates send tools; a plain Ask without tools may work when a lite model stalls.".into());
    }
    tips.join(" ")
}

/// `chat_usage_from_response`: `(prompt_tokens, completion_tokens, total_tokens)`.
pub fn chat_usage_from_response(body: &Value) -> (i64, i64, i64) {
    let Some(u) = body.get("usage").filter(|u| u.is_object()) else { return (0, 0, 0) };
    let int = |v: Option<&Value>| -> i64 {
        match v {
            Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
            Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    };
    let first = |keys: &[&str]| keys.iter().find_map(|k| u.get(*k).filter(|v| truthy(v)));
    let pt = int(first(&["prompt_tokens", "prompt_token_count"]));
    let ct = int(first(&["completion_tokens", "completion_token_count", "candidates_token_count"]));
    let tot = match u.get("total_tokens").filter(|v| truthy(v)) {
        Some(v) => int(Some(v)),
        None => pt + ct,
    };
    (pt, ct, tot)
}

pub(super) static CORE_NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(?:core[\s_-]*)?(\d+)$").unwrap());
pub(super) static CORE_SHORT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^c(\d+)$").unwrap());
static CORE_SEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s_-]+").unwrap());

/// `_core_match_aliases`: Core_0 / Core 0 / 0 / c0 spellings.
fn core_match_aliases(raw: &str) -> Vec<String> {
    let text = raw.trim();
    if text.is_empty() {
        return vec![];
    }
    let mut out: Vec<String> = vec![text.to_string()];
    let push = |s: String, out: &mut Vec<String>| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    push(CORE_SEP_RE.replace_all(text, "_").into_owned(), &mut out);
    push(text.replace('_', " "), &mut out);
    if let Some(c) = CORE_NUM_RE.captures(text).or_else(|| CORE_SHORT_RE.captures(text)) {
        let digits = c[1].trim_start_matches('0');
        let n = if digits.is_empty() { "0".to_string() } else { digits.to_string() };
        for a in [n.clone(), format!("Core_{n}"), format!("core_{n}"), format!("Core {n}"), format!("c{n}"), format!("C{n}")] {
            push(a, &mut out);
        }
    }
    out
}

/// `resolve_core_key`: best matching core name (e.g. `Core_0`).
pub fn resolve_core_key(core_name_or_id: &str, candidates: &[String]) -> Option<String> {
    let want = core_name_or_id.trim();
    if want.is_empty() {
        return None;
    }
    let names: Vec<&String> = candidates.iter().filter(|c| !c.is_empty()).collect();
    if names.is_empty() {
        return None;
    }
    if let Some(n) = names.iter().find(|n| n.as_str() == want) {
        return Some((*n).clone());
    }
    // dict comprehension: last name wins for a duplicate lower key
    if let Some(n) = names.iter().rev().find(|n| n.to_lowercase() == want.to_lowercase()) {
        return Some((*n).clone());
    }
    let mut by_alias: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
    for name in &names {
        for alias in core_match_aliases(name) {
            let b = by_alias.entry(alias.to_lowercase()).or_default();
            if !b.contains(name) {
                b.push((*name).clone());
            }
        }
    }
    for alias in core_match_aliases(want) {
        if let Some(v) = by_alias.get(&alias.to_lowercase()) {
            if let Some(first) = v.first() {
                return Some(first.clone());
            }
        }
    }
    None
}
