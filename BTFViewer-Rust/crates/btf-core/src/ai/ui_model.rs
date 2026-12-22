//! AI panel chrome logic, UI-agnostic: cost meter, auth / privacy chips,
//! template ranking (MRU + usage), investigation plan, tool-usage roll-up and
//! the completed-query collapse (`ai_case.py`, `ai_assistant.py`,
//! `ai_tool_usage.py`, `ai_response_flow.py`, `ai_investigation.py`).
use super::pyjson::{self, py_str};
use super::settings::{self, ActiveSettings};
use super::{get_str, templates, truthy};
use crate::compare::pyfmt::{lower, strip};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

static UI_SPEC: Lazy<Value> =
    Lazy::new(|| serde_json::from_str(include_str!("assets/ai_ui_spec.json")).expect("ai_ui_spec.json"));

pub fn ui_spec() -> &'static Value {
    &UI_SPEC
}

fn ui_list(key: &str) -> Vec<&'static str> {
    UI_SPEC[key].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub fn ui_str(key: &str) -> &'static str {
    UI_SPEC[key].as_str().unwrap_or("")
}

// ---- labels ---------------------------------------------------------------

/// `normalize_response_language`: reply-language setting → label-table key.
pub fn normalize_response_language(lang: &str) -> String {
    let want = strip(lang);
    let keys: Vec<&String> = UI_SPEC["evidence_panel_labels"].as_object().map(|m| m.keys().collect()).unwrap_or_default();
    if keys.iter().any(|k| k.as_str() == want) {
        return want.into();
    }
    let low = lower(want);
    for k in &keys {
        let kl = lower(k);
        if kl == low || kl.contains(&low) || low.contains(&kl) {
            return (*k).clone();
        }
    }
    if want.contains("简体") || low.contains("simplified") {
        return "Simplified Chinese (简体中文)".into();
    }
    if want.contains("繁體") || want.contains("繁体") || low.contains("traditional") {
        return "Traditional Chinese (繁體中文)".into();
    }
    if want.contains("日本") || low.contains("japanese") {
        return "Japanese (日本語)".into();
    }
    if want.contains("한국") || low.contains("korean") {
        return "Korean (한국어)".into();
    }
    "English".into()
}

/// `evidence_panel_labels(language)`.
pub fn evidence_labels(language: &str) -> &'static Value {
    let m = &UI_SPEC["evidence_panel_labels"];
    m.get(normalize_response_language(language)).unwrap_or(&m["English"])
}

fn label<'a>(labels: &'a Value, key: &str) -> &'a str {
    labels.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `ai_role_label`.
pub fn role_label(role: &str, language: &str) -> String {
    match role {
        "user" => ui_str("role_label_user").into(),
        "evidence" => label(evidence_labels(language), "role").into(),
        _ => ui_str("role_label_assistant").into(),
    }
}

/// `status_cue_text`: severity glyph prefix (info lines stay quiet).
pub fn status_cue_text(msg: &str, severity: &str) -> String {
    let cue = UI_SPEC["status_cues"].get(severity).and_then(Value::as_str).unwrap_or("");
    if msg.is_empty() || cue.is_empty() || msg.starts_with(cue) {
        msg.to_string()
    } else {
        format!("{cue} {msg}")
    }
}

// ---- cost meter -------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostMeter {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub tool_calls: i64,
    pub trace_queries: i64,
    pub model_time_s: f64,
    pub estimated_usd: f64,
}

fn round_to(x: f64, nd: i32) -> f64 {
    let p = 10f64.powi(nd);
    let v = x * p;
    let r = v.round();
    // Python round(): half-to-even
    let r = if (v - v.trunc()).abs() == 0.5 { 2.0 * (v / 2.0).round() } else { r };
    r / p
}

impl CostMeter {
    /// `accumulate_cost`.
    pub fn accumulate(&mut self, prompt: i64, completion: i64, tool_calls: i64, trace_queries: i64, model_time_s: f64) {
        let (pt, ct) = (prompt.max(0), completion.max(0));
        self.prompt_tokens += pt;
        self.completion_tokens += ct;
        self.total_tokens = self.prompt_tokens + self.completion_tokens;
        self.tool_calls += tool_calls.max(0);
        self.trace_queries += trace_queries.max(0);
        self.model_time_s = round_to(self.model_time_s + model_time_s.max(0.0), 3);
    }

    /// `format_cost_meter` (usage-bar tooltip).
    pub fn tooltip(&self) -> String {
        let usd = if self.estimated_usd != 0.0 { format!("${:.3}", self.estimated_usd) } else { "—".into() };
        let t = if self.model_time_s == 0.0 { "0".to_string() } else { pyjson::float_repr(self.model_time_s) };
        format!(
            "Context {} tokens · Tool calls {} · Trace queries {} · Model time {t}s · Est. {usd}",
            self.total_tokens, self.tool_calls, self.trace_queries
        )
    }
}

fn format_token_count(n: i64) -> String {
    if n >= 1000 {
        let s = format!("{:.1}", n as f64 / 1000.0);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        format!("{s}k")
    } else {
        n.to_string()
    }
}

/// `format_context_usage_status`: `Context: Compact · 1.3k tok · 2 calls · 1.5s`.
pub fn context_usage_status(m: &CostMeter, mode: &str) -> String {
    let lab = super::prompt::context_mode_label(mode);
    if m.total_tokens <= 0 && m.tool_calls <= 0 && m.model_time_s <= 0.0 {
        return format!("Context: {lab}");
    }
    let t = if m.model_time_s != 0.0 { format!("{}s", crate::compare::pyfmt::g(m.model_time_s)) } else { "0s".into() };
    format!("Context: {lab} · {} tok · {} calls · {t}", format_token_count(m.total_tokens), m.tool_calls)
}

// ---- auth / privacy -----------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct AuthStatus {
    pub mode: String,
    pub label: String,
    pub needs_auth: bool,
    pub source: &'static str,
    pub env_name: String,
    pub env_available: bool,
}

/// `ai_auth_status`.
pub fn auth_status(a: &ActiveSettings) -> AuthStatus {
    let mode = settings::normalize_auth_mode(&a.auth_mode, &a.preset, &a.base_url).to_string();
    let (source, env_name, env_available) = settings::credential_source(&a.api_key, &a.preset, &a.api_key_env);
    let has_key = source != "none";
    let (label, needs) = match (mode.as_str(), has_key) {
        ("none", _) => ("Local", false),
        ("browser", true) => ("Signed in", false),
        (_, true) => ("Key saved", false),
        ("browser", false) => ("Needs sign-in", true),
        _ => ("Needs API key", true),
    };
    AuthStatus { mode, label: label.into(), needs_auth: needs, source, env_name, env_available }
}

/// Header chip: `Ollama · Local`.
pub fn auth_chip_text(a: &ActiveSettings) -> String {
    let (_, label, _, _) = settings::preset_info(&a.preset);
    format!("{label} · {}", auth_status(a).label)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Privacy {
    pub level: &'static str,
    pub note: &'static str,
}

/// `classify_trace_privacy`.
pub fn classify_privacy(endpoint_is_local: bool, redact_task_names: bool, sensitive: bool) -> Privacy {
    if sensitive {
        Privacy { level: "sensitive", note: "Cloud AI disabled — treat this trace as confidential" }
    } else if endpoint_is_local {
        Privacy { level: "local", note: "Raw trace and Findings stay on this machine" }
    } else if redact_task_names {
        Privacy { level: "cloud_safe", note: "Task names anonymized; Findings still leave the machine" }
    } else {
        Privacy { level: "cloud_safe", note: "Findings / metrics are sent to the configured cloud endpoint" }
    }
}

/// `format_privacy_chip`.
pub fn privacy_chip(p: &Privacy) -> String {
    match p.level {
        "local" => "🟢 Local".into(),
        "cloud_safe" => "🟡 Cloud".into(),
        "sensitive" => "🔴 Sensitive".into(),
        other => other.replace('_', " "),
    }
}

static TASK_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b([A-Za-z][A-Za-z0-9_.-]*\[\d+\])").unwrap());
static ANNOTATION_LINE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?im)^(?:annotation|note|mark)\s*[:=]\s*.+$").unwrap());
static ANNOTATION_INLINE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)\b(?:annotation|note)\s*(?:[:=]\s*|"\s*)"[^"]*""#).unwrap());

/// `sanitize_annotations_text`.
pub fn sanitize_annotations_text(text: &str) -> String {
    let out = ANNOTATION_LINE_RE.replace_all(text, "[annotation]");
    ANNOTATION_INLINE_RE.replace_all(&out, "[annotation]").into_owned()
}

fn extract_task_names(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = vec![];
    for c in TASK_NAME_RE.captures_iter(text) {
        let m = c[1].to_string();
        if !seen.contains(&m) {
            seen.push(m);
        }
    }
    seen
}

fn anonymize_text(text: &str, names: &[String], mapping: &mut IndexMap<String, String>) -> String {
    let mut uniq: Vec<String> = vec![];
    for n in names {
        if !uniq.contains(n) {
            uniq.push(n.clone());
        }
    }
    uniq.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    let mut out = text.to_string();
    for name in uniq {
        if name.is_empty() {
            continue;
        }
        let alias = match mapping.get(&name) {
            Some(a) => a.clone(),
            None => {
                let a = format!("Task-{}", mapping.len() + 1);
                mapping.insert(name.clone(), a.clone());
                a
            }
        };
        if out.contains(&name) {
            out = out.replace(&name, &alias);
        }
    }
    out
}

/// `apply_cloud_privacy` result.
pub struct CloudPrivacy {
    pub blocked: bool,
    pub findings_text: String,
    pub query: String,
    pub note: String,
}

/// `apply_cloud_privacy`: block cloud sends of sensitive traces; strip
/// annotation notes and optionally anonymize task names for cloud endpoints.
pub fn apply_cloud_privacy(findings_text: &str, query: &str, endpoint_is_local: bool, redact: bool, sensitive: bool) -> CloudPrivacy {
    let p = classify_privacy(endpoint_is_local, redact, sensitive);
    let blocked = sensitive && !endpoint_is_local;
    let mut text = findings_text.to_string();
    let mut q = query.to_string();
    if !endpoint_is_local && !blocked {
        text = sanitize_annotations_text(&text);
        q = sanitize_annotations_text(&q);
    }
    if redact && !endpoint_is_local && !blocked {
        let names = extract_task_names(&format!("{text}\n{q}"));
        let mut mapping = IndexMap::new();
        text = anonymize_text(&text, &names, &mut mapping);
        q = anonymize_text(&q, &names, &mut mapping);
    }
    CloudPrivacy {
        blocked,
        findings_text: text,
        query: q,
        note: if blocked { "Cloud AI disabled — treat this trace as confidential".into() } else { p.note.into() },
    }
}

// ---- template ranking ---------------------------------------------------------

fn known_template_id(tid: &str) -> Option<&'static str> {
    let want = strip(tid);
    templates().into_iter().find(|t| t.id == want).map(|t| t.id)
}

fn mru_max() -> usize {
    UI_SPEC["template_mru_max"].as_u64().unwrap_or(3) as usize
}

/// `sanitize_recent_ai_templates`.
pub fn sanitize_recent(items: &[String]) -> Vec<String> {
    let start = ui_str("start_investigation_id");
    let mut out: Vec<String> = vec![];
    for raw in items {
        if out.len() >= mru_max() {
            break;
        }
        if let Some(t) = known_template_id(raw) {
            if t != start && !out.iter().any(|o| o == t) {
                out.push(t.into());
            }
        }
    }
    out
}

/// `sanitize_ai_template_usage`.
pub fn sanitize_usage(counts: &IndexMap<String, i64>) -> IndexMap<String, i64> {
    counts
        .iter()
        .filter_map(|(k, v)| known_template_id(k).filter(|_| *v > 0).map(|t| (t.to_string(), *v)))
        .collect()
}

/// `record_ai_template_use`.
pub fn record_template_use(tid: &str, recent: &[String], usage: &IndexMap<String, i64>) -> (Vec<String>, IndexMap<String, i64>) {
    let clean_recent = sanitize_recent(recent);
    let mut clean_usage = sanitize_usage(usage);
    let Some(t) = known_template_id(tid).filter(|t| *t != ui_str("start_investigation_id")) else {
        return (clean_recent, clean_usage);
    };
    let mut nxt = vec![t.to_string()];
    nxt.extend(clean_recent.into_iter().filter(|x| x != t));
    *clean_usage.entry(t.into()).or_insert(0) += 1;
    nxt.truncate(mru_max());
    (nxt, clean_usage)
}

/// `dump_recent_ai_templates`.
pub fn dump_recent(items: &[String]) -> String {
    pyjson::compact(&json!({"version": 1, "items": sanitize_recent(items)}))
}

/// `dump_ai_template_usage`.
pub fn dump_usage(counts: &IndexMap<String, i64>) -> String {
    let m: serde_json::Map<String, Value> = sanitize_usage(counts).into_iter().map(|(k, v)| (k, json!(v))).collect();
    pyjson::compact(&json!({"version": 1, "counts": m}))
}

/// `parse_recent_ai_templates`.
pub fn parse_recent(raw: &str) -> Vec<String> {
    let list = |v: &Value| -> Vec<String> { v.as_array().map(|a| a.iter().map(py_str).collect()).unwrap_or_default() };
    match serde_json::from_str::<Value>(strip(raw)) {
        Ok(v @ Value::Array(_)) => sanitize_recent(&list(&v)),
        Ok(v @ Value::Object(_)) => sanitize_recent(&list(&v["items"])),
        _ => vec![],
    }
}

/// `parse_ai_template_usage`.
pub fn parse_usage(raw: &str) -> IndexMap<String, i64> {
    let Ok(Value::Object(m)) = serde_json::from_str::<Value>(strip(raw)) else { return IndexMap::new() };
    let src = match m.get("counts") {
        Some(Value::Object(c)) => c.clone(),
        Some(_) => serde_json::Map::new(),
        None => m,
    };
    let counts: IndexMap<String, i64> = src
        .iter()
        .filter_map(|(k, v)| {
            let n = match v {
                Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
                Value::String(s) => s.trim().parse().ok(),
                Value::Bool(b) => Some(*b as i64),
                _ => None,
            }?;
            Some((k.clone(), n))
        })
        .collect();
    sanitize_usage(&counts)
}

/// `most_used_template_ids`.
pub fn most_used(usage: &IndexMap<String, i64>, recent: &[String]) -> Vec<String> {
    let counts = sanitize_usage(usage);
    let order = sanitize_recent(recent);
    let rank = |t: &str| order.iter().position(|o| o == t).unwrap_or(order.len() + 1);
    let mut ids: Vec<String> = counts.keys().cloned().collect();
    ids.sort_by(|a, b| (-counts[a], rank(a), a.as_str()).cmp(&(-counts[b], rank(b), b.as_str())));
    ids
}

/// `visible_ai_templates`: up to 3 applicable ids, recent → most used →
/// default order, with *promote* pulled to the front.
pub fn visible_templates(
    recent: &[String],
    usage: &IndexMap<String, i64>,
    is_applicable: &dyn Fn(&str) -> bool,
    promote: &str,
) -> Vec<String> {
    let start = ui_str("start_investigation_id");
    let usable = |t: &str| !t.is_empty() && t != start && is_applicable(t);
    let mut out: Vec<String> = vec![];
    let append = |ids: Vec<String>, out: &mut Vec<String>| {
        for raw in ids {
            if out.len() >= mru_max() {
                return;
            }
            let Some(t) = known_template_id(&raw) else { continue };
            if out.iter().any(|o| o == t) || !usable(t) {
                continue;
            }
            out.push(t.into());
        }
    };
    append(sanitize_recent(recent), &mut out);
    append(most_used(usage, recent), &mut out);
    append(ui_list("default_template_order").into_iter().map(String::from).collect(), &mut out);
    if let Some(p) = known_template_id(promote) {
        if !out.iter().any(|o| o == p) && usable(p) {
            out.insert(0, p.into());
        }
    }
    out.truncate(mru_max());
    out
}

/// `suggest_primary_ai_template`: the question that fits what is open.
pub fn suggest_primary_template(has_finding: bool, stage: &str) -> &'static str {
    match (has_finding, stage) {
        (_, "verify") | (true, "") => "verify",
        (true, "triage") | (false, _) => "investigate",
        (true, _) => "explain_finding",
    }
}

/// `format_investigation_issue_card(investigation_issue_card(payload))`.
pub fn issue_card(payload: Option<&Value>) -> String {
    let part = |k: &str| payload.and_then(|p| p.get(k)).filter(|v| v.is_object()).unwrap_or(&Value::Null);
    let (finding, quality, interpreted) = (part("finding"), part("evidence_quality"), part("interpreted"));
    let data = payload.unwrap_or(&Value::Null);
    let first = |of: &[(&Value, &str)]| of.iter().map(|(v, k)| get_str(v, k)).find(|s| !s.is_empty()).unwrap_or_default();
    let title = first(&[(finding, "title"), (data, "conclusion"), (data, "subtitle")]);
    let task = ["task", "task_name", "primary_task"]
        .iter()
        .map(|k| strip(&first(&[(finding, k), (interpreted, k)])).to_string())
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let band = crate::report::title_case(&get_str(quality, "band").replace('-', " "));
    let scope = first(&[(interpreted, "scope"), (data, "scope")]);
    let (title, band, scope) = (strip(&title), strip(&band), strip(&scope));
    if matches!(title, "" | "Investigation") && task.is_empty() && band.is_empty() {
        return String::new();
    }
    let mut bits = vec![if title.is_empty() { "Investigation".to_string() } else { title.to_string() }];
    if !task.is_empty() {
        bits.push(task);
    }
    if !band.is_empty() {
        bits.push(format!("Evidence {band}"));
    }
    if !scope.is_empty() {
        bits.push(scope.to_string());
    }
    format!("CURRENT ISSUE\n{}", bits.join(" · "))
}

// ---- investigation plan -------------------------------------------------------

/// `default_investigation_plan`.
pub fn default_plan(goal: &str) -> Value {
    let goal = strip(goal);
    let steps: Vec<Value> = UI_SPEC["plan_steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| json!({"id": r[0], "label": r[1], "status": "pending"}))
        .collect();
    json!({"goal": if goal.is_empty() { "Investigate the main performance problem" } else { goal }, "steps": steps})
}

/// `mark_plan_steps_from_tools`.
pub fn mark_plan_steps(plan: &mut Value, tool_names: &[String]) {
    let map = &UI_SPEC["tool_step_map"];
    let mut done: Vec<String> = vec![];
    for n in tool_names {
        for sid in map.get(n).and_then(Value::as_array).into_iter().flatten() {
            done.push(py_str(sid));
        }
    }
    let Some(steps) = plan.get_mut("steps").and_then(Value::as_array_mut) else { return };
    for s in steps.iter_mut() {
        if done.contains(&get_str(s, "id")) {
            s["status"] = json!("done");
        }
    }
    let mut activated = false;
    for s in steps.iter_mut() {
        if get_str(s, "status") == "done" {
            continue;
        }
        s["status"] = json!(if activated { "pending" } else { "active" });
        activated = true;
    }
}

/// `complete_investigation_plan`.
pub fn complete_plan(plan: &mut Value) {
    if let Some(steps) = plan.get_mut("steps").and_then(Value::as_array_mut) {
        for s in steps.iter_mut().filter(|s| s.is_object()) {
            s["status"] = json!("done");
        }
    }
}

/// `investigation_guide_stage` (stepper stage that picks the tool catalog).
pub fn guide_stage(payload: Option<&Value>, plan: Option<&Value>, has_cursors: bool, has_two_traces: bool) -> String {
    let mut names: Vec<String> = vec![];
    if let Some(p) = payload.filter(|p| p.is_object()) {
        let case = p.get("investigation_case").filter(|c| truthy(c)).cloned().unwrap_or(json!({}));
        let executed = case.get("tools_executed").filter(|v| truthy(v)).or_else(|| p.get("tools_executed"));
        for t in executed.and_then(Value::as_array).into_iter().flatten() {
            names.push(strip(&py_str(t)).into());
        }
        for t in p.get("suggested_tools").and_then(Value::as_array).into_iter().flatten() {
            names.push(strip(&if t.is_object() { get_str(t, "name") } else { py_str(t) }).into());
        }
    }
    if let Some(pl) = plan.filter(|p| p.is_object()) {
        for s in pl.get("steps").and_then(Value::as_array).into_iter().flatten() {
            let n = if s.is_object() { super::first_truthy_str(s, &["id", "label"]) } else { py_str(s) };
            names.push(strip(&n).into());
        }
    }
    let tools = lower(&names.into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" "));
    let has_payload = payload.map_or(false, |p| p.is_object() && truthy(p));
    let has_plan = plan.map_or(false, |p| p.is_object() && (truthy(&p["steps"]) || truthy(&p["goal"])));
    if !has_payload && !has_plan {
        return "idle".into();
    }
    if tools.contains("generate_report") || tools.contains("export_report") {
        return "report".into();
    }
    let quality = payload
        .and_then(|p| p.get("evidence_quality"))
        .filter(|q| q.is_object())
        .map(|q| lower(&get_str(q, "band")))
        .unwrap_or_default();
    let has = |ks: &[&str]| ks.iter().any(|k| tools.contains(k));
    let verified = has(&["verify_claim", "detect_contradictions", "assess_evidence_sufficiency", "challenge_conclusion"])
        || quality == "strong"
        || quality == "medium-high";
    if has_two_traces && has(&["validate_experiment", "compare_performance", "analyze_traces"]) {
        return "compare".into();
    }
    if has(&["what_if", "optimize_experiment"]) {
        return if verified { "experiment" } else { "verify" }.into();
    }
    if verified {
        return "verify".into();
    }
    let p_ev = payload.map_or(false, |p| truthy(p.get("evidence").unwrap_or(&Value::Null)) || truthy(p.get("root_cause_chain").unwrap_or(&Value::Null)));
    if has(&["investigate", "correlate_events", "find_critical_path", "rank_root_causes"]) || (has_payload && p_ev) {
        return "investigate".into();
    }
    if has_cursors { "scope".into() } else { "triage".into() }
}

// ---- tool usage ---------------------------------------------------------------

/// `ai_tool_usage_category`.
pub fn tool_usage_category(name: &str) -> &'static str {
    let n = strip(name);
    if ui_list("tool_usage_evidence").contains(&n) {
        "Evidence"
    } else if ui_list("tool_usage_verification").contains(&n) {
        "Verification"
    } else if ui_list("tool_usage_viewer").contains(&n) {
        "Viewer"
    } else {
        "Analysis"
    }
}

pub fn is_trace_query_tool(name: &str) -> bool {
    tool_usage_category(name) == "Evidence"
}

fn result_ok(result: &Value) -> bool {
    if !result.is_object() {
        return true;
    }
    if result.get("ok") == Some(&Value::Bool(false)) {
        return false;
    }
    match result.get("error") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if s.is_empty() => {}
        Some(_) => return false,
    }
    !matches!(lower(&get_str(result, "status")).as_str(), "error" | "failed" | "failure")
}

static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());

fn first_sentence(text: &str, max_len: usize) -> String {
    let s = strip(&WS_RE.replace_all(text, " ")).to_string();
    if s.is_empty() {
        return s;
    }
    // re.split(r"(?<=[.!?])\s", s, maxsplit=1)[0]
    let chars: Vec<char> = s.chars().collect();
    let mut cut_at = chars.len();
    for i in 1..chars.len() {
        if chars[i].is_whitespace() && matches!(chars[i - 1], '.' | '!' | '?') {
            cut_at = i;
            break;
        }
    }
    let cut: String = chars[..cut_at].iter().collect();
    let cut = if cut.is_empty() { s } else { cut };
    if cut.chars().count() > max_len {
        let head: String = cut.chars().take(max_len - 1).collect();
        format!("{}…", head.trim_end())
    } else {
        cut
    }
}

/// `tool_brief_result`.
pub fn tool_brief_result(name: &str, result: &Value) -> String {
    if !result.is_object() {
        return String::new();
    }
    let n = strip(name);
    let data = result.get("data").filter(|d| d.is_object()).unwrap_or(result);
    if n == "verify_claim" || n == "challenge_conclusion" {
        let raw = lower(strip(&super::first_truthy_str(data, &["verdict", "status"]).or_else_msg(result)));
        let verdict = match raw.as_str() {
            "confirmed" => "Confirmed".to_string(),
            "rejected" | "refuted" => "Refuted".to_string(),
            "inconclusive" => "Inconclusive".to_string(),
            "" => String::new(),
            r => {
                let mut c = r.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        };
        let mut reason = super::first_truthy_str(data, &["reason", "detail", "summary"]);
        if reason.is_empty() {
            for c in data.get("checks").and_then(Value::as_array).into_iter().flatten() {
                if c.get("ok") == Some(&Value::Bool(false)) {
                    reason = get_str(c, "detail");
                    break;
                }
            }
        }
        let reason = strip(&reason).to_string();
        return match (verdict.is_empty(), reason.is_empty()) {
            (false, false) => format!("{verdict} — {}", first_sentence(&reason, 120)),
            (false, true) => verdict,
            _ => String::new(),
        };
    }
    if n == "query_raw_metric" {
        let metric = strip(&super::first_truthy_str(data, &["metric", "name"])).to_string();
        let id_part = match data.get("id") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) if s.is_empty() => String::new(),
            Some(v) => format!("[{}]", py_str(v)),
        };
        let stat = strip(&super::first_truthy_str(data, &["stat", "aggregate"])).to_string();
        let val = data.get("value").filter(|v| !v.is_null()).or_else(|| data.get("result")).filter(|v| !v.is_null());
        let mut unit = strip(&super::first_truthy_str(data, &["unit", "units"])).to_string();
        if unit.chars().next().map_or(false, |c| c.is_alphabetic()) {
            unit = format!(" {unit}");
        }
        if let (false, Some(v)) = (metric.is_empty(), val) {
            let stat_txt = if stat.is_empty() { String::new() } else { format!("{stat} = ") };
            let out = format!("Found {metric}{id_part} {stat_txt}{}{unit}", py_str(v));
            return strip(&WS_RE.replace_all(&out, " ")).to_string();
        }
    }
    for key in ["evidence", "events", "path", "rows"] {
        if let Some(arr) = data.get(key).and_then(Value::as_array).filter(|a| !a.is_empty()) {
            let label = arr
                .iter()
                .find(|x| x.is_object())
                .map(|f| strip(&super::first_truthy_str(f, &["label", "detail", "kind"])).to_string())
                .unwrap_or_default();
            let noun = match key {
                "rows" => "rows",
                "path" => "path steps",
                "events" => "events",
                _ => "evidence rows",
            };
            return if label.is_empty() {
                format!("{} {noun}", arr.len())
            } else {
                format!("{} {noun} · {}", arr.len(), first_sentence(&label, 80))
            };
        }
    }
    let summary = data
        .get("summary")
        .filter(|v| truthy(v))
        .or_else(|| data.get("message").filter(|v| truthy(v)))
        .or_else(|| result.get("message"));
    if let Some(Value::String(s)) = summary {
        if !strip(s).is_empty() && lower(strip(s)) != "ok" {
            return first_sentence(s, 120);
        }
    }
    String::new()
}

trait OrElseMsg {
    fn or_else_msg(self, result: &Value) -> String;
}

impl OrElseMsg for String {
    fn or_else_msg(self, result: &Value) -> String {
        if self.is_empty() { get_str(result, "message") } else { self }
    }
}

/// One tool card of a chat entry (`{"id","name","arguments","error","status","result"}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolCard {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    pub error: String,
    pub status: String,
    pub result: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageGroup {
    pub name: String,
    pub category: &'static str,
    pub count: usize,
    pub ok: usize,
    pub failed: usize,
    pub brief: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageSummary {
    pub total: usize,
    pub unique: usize,
    pub ok: usize,
    pub failed: usize,
    pub trace_queries: usize,
    pub groups: Vec<UsageGroup>,
}

/// `tool_usage_from_chat_tools` (record + summarize over the chat tool list).
pub fn tool_usage_from_cards(tools: &[ToolCard]) -> UsageSummary {
    let mut s = UsageSummary::default();
    for t in tools.iter().filter(|t| !t.name.is_empty()) {
        let failed = t.status == "failed";
        let result = json!({
            "ok": !failed,
            "message": if t.result.is_empty() { Value::Null } else { json!(t.result) },
            "error": if failed { json!(if t.result.is_empty() { "failed".to_string() } else { t.result.clone() }) } else { Value::Null },
        });
        let name = strip(&t.name).to_string();
        let category = tool_usage_category(&name);
        let ok = result_ok(&result);
        let brief = tool_brief_result(&name, &result);
        s.total += 1;
        if ok { s.ok += 1 } else { s.failed += 1 }
        if category == "Evidence" {
            s.trace_queries += 1;
        }
        let g = match s.groups.iter_mut().position(|g| g.name == name) {
            Some(i) => &mut s.groups[i],
            None => {
                s.groups.push(UsageGroup { name: name.clone(), category, ..Default::default() });
                s.groups.last_mut().unwrap()
            }
        };
        g.count += 1;
        if ok { g.ok += 1 } else { g.failed += 1 }
        if !strip(&brief).is_empty() {
            g.brief = strip(&brief).into();
        }
    }
    s.unique = s.groups.len();
    s
}

/// `format_tool_usage_summary_line`: `Tool usage · 5 calls / 5 tools`.
pub fn tool_usage_summary_line(tools: &[ToolCard], language: &str) -> String {
    let lab = evidence_labels(language);
    let s = tool_usage_from_cards(tools);
    let or = |k: &str, d: &'static str| -> String {
        let v = label(lab, k);
        if v.is_empty() { d.into() } else { v.into() }
    };
    let mut out = format!(
        "{} · {} {} / {} {}",
        or("tool_usage", "Tool usage"),
        s.total,
        or("calls", "calls"),
        s.unique,
        or("uniq_tools", "tools")
    );
    if s.failed > 0 {
        out.push_str(&format!(" · {} {}", s.failed, or("failed_word", "failed")));
    }
    out
}

/// `ask_ai_selection_can_ask`: is the highlighted text a phrase (not empty
/// or a single word)?
pub fn ask_ai_selection_can_ask(selected: &str) -> bool {
    let cjk = |c: char| {
        matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
    };
    selected.split_whitespace().nth(1).is_some() || selected.chars().filter(|&c| cjk(c)).count() >= 4
}

/// `ask_ai_selection_menu_label`: `Ask AI (the start of it...)`.
pub fn ask_ai_selection_menu_label(selected: &str) -> String {
    if !ask_ai_selection_can_ask(selected) {
        return "Ask AI…".into();
    }
    let text = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(28) {
        Some((at, _)) => format!("Ask AI ({}...)", &text[..at]),
        None => format!("Ask AI ({text})"),
    }
}

/// `format_elapsed_seconds`: one decimal place.
pub fn format_elapsed_seconds(s: f64) -> String {
    let n = s.max(0.0);
    format!("{:.1}", (n * 10.0).round_ties_even() / 10.0)
}

/// `format_analysis_status`: `Analysis completed · 28.3 s`.
pub fn analysis_status(elapsed_s: f64, language: &str) -> String {
    let lab = evidence_labels(language);
    let done = { let v = label(lab, "analysis_completed"); if v.is_empty() { "Analysis completed" } else { v } };
    let tw = label(lab, "time_used");
    let time_word = if tw.is_empty() { String::new() } else { format!("{tw} ") };
    let unit = { let v = label(lab, "seconds_unit"); if v.is_empty() { "s" } else { v } };
    let out = format!("{done} · {time_word}{} {unit}", format_elapsed_seconds(elapsed_s));
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One chat-log entry (`self._entries` item).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub role: String,
    pub text: String,
    pub tools: Vec<ToolCard>,
    pub batch_id: String,
    pub turn_complete: bool,
    pub analysis_elapsed_s: f64,
    pub request_context: Option<Value>,
}

impl Entry {
    pub fn new(role: &str, text: &str) -> Self {
        Entry { role: role.into(), text: text.into(), ..Default::default() }
    }
}

/// Meta for the entry that carries the completed-query header.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockMeta {
    pub elapsed_s: f64,
    pub tools: Vec<ToolCard>,
    pub batch_ids: Vec<String>,
}

/// `plan_query_blocks`: which entries to hide once a query has completed and
/// which entry carries "Analysis completed" + the Tool usage fold.
pub fn plan_query_blocks(entries: &[Entry]) -> (std::collections::HashSet<usize>, std::collections::HashMap<usize, BlockMeta>) {
    let mut hidden = std::collections::HashSet::new();
    let mut meta = std::collections::HashMap::new();
    let n = entries.len();
    let mut i = 0;
    while i < n {
        if entries[i].role != "user" {
            i += 1;
            continue;
        }
        let user = &entries[i];
        let mut j = i + 1;
        let mut rest = vec![];
        while j < n && entries[j].role != "user" {
            rest.push(j);
            j += 1;
        }
        let tool_idxs: Vec<usize> = rest.iter().copied().filter(|&k| entries[k].role == "assistant" && !entries[k].tools.is_empty()).collect();
        let prose_idxs: Vec<usize> = rest.iter().copied().filter(|&k| entries[k].role == "assistant" && !strip(&entries[k].text).is_empty()).collect();
        let all_tools: Vec<ToolCard> = tool_idxs.iter().flat_map(|&k| entries[k].tools.clone()).collect();
        let any_pending = all_tools.iter().any(|t| t.status.is_empty() || t.status == "pending");
        let complete = user.turn_complete && !any_pending;
        for &k in &tool_idxs {
            if strip(&entries[k].text).is_empty() {
                hidden.insert(k);
            }
        }
        if complete && (!tool_idxs.is_empty() || !prose_idxs.is_empty()) {
            let host = prose_idxs.last().copied().or_else(|| tool_idxs.last().copied());
            if let Some(h) = host {
                let batch_ids = tool_idxs.iter().map(|&k| entries[k].batch_id.clone()).filter(|b| !b.is_empty()).collect();
                meta.insert(h, BlockMeta { elapsed_s: user.analysis_elapsed_s, tools: all_tools, batch_ids });
                hidden.remove(&h);
                for &k in &rest {
                    if k != h && entries[k].role == "assistant" {
                        hidden.insert(k);
                    }
                }
            }
        }
        i = j;
    }
    (hidden, meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_status() {
        let mut m = CostMeter::default();
        assert_eq!(context_usage_status(&m, "balanced"), "Context: Balanced");
        m.accumulate(1200, 100, 2, 1, 1.5);
        assert_eq!(context_usage_status(&m, "balanced"), "Context: Balanced · 1.3k tok · 2 calls · 1.5s");
        assert_eq!(analysis_status(28.26, "English"), "Analysis completed · 28.3 s");
    }

    #[test]
    fn one_question_is_suggested() {
        for (finding, stage, want) in [
            (false, "", "investigate"),
            (true, "", "verify"),
            (true, "triage", "investigate"),
            (true, "investigate", "explain_finding"),
            (true, "experiment", "explain_finding"),
            (true, "idle", "explain_finding"),
            (false, "verify", "verify"),
            (false, "idle", "investigate"),
        ] {
            assert_eq!(suggest_primary_template(finding, stage), want, "{finding} {stage:?}");
        }
        // It comes first and takes the place of the last one.
        let all = visible_templates(&[], &IndexMap::new(), &|_| true, "");
        let other = "triage";
        let with = visible_templates(&[], &IndexMap::new(), &|_| true, other);
        assert!(all.len() == mru_max() && with.len() == mru_max() && !all.iter().any(|t| t == other), "{all:?} {with:?}");
        assert!(with[0] == other && with[1..] == all[..all.len() - 1]);
        assert_eq!(visible_templates(&[], &IndexMap::new(), &|t| t != other, other), all, "not when it cannot be asked");
        assert_eq!(visible_templates(&[], &IndexMap::new(), &|_| true, &all[1]), all, "one that is there stays where it is");
    }

    #[test]
    fn issue_cards() {
        use serde_json::json;
        assert_eq!(issue_card(None), "");
        for (payload, want) in [
            (json!({}), ""),
            (json!({"conclusion": "Investigation"}), ""),
            (
                json!({"finding": {"title": "Late task", "task_name": " CS[7] "}, "evidence_quality": {"band": "well-supported"}, "interpreted": {"scope": "C1–C2"}}),
                "CURRENT ISSUE\nLate task · CS[7] · Evidence Well Supported · C1–C2",
            ),
            (json!({"subtitle": "Short", "interpreted": {"primary_task": "MX[2]"}}), "CURRENT ISSUE\nShort · MX[2]"),
            (json!({"evidence_quality": {"band": "weak"}}), "CURRENT ISSUE\nInvestigation · Evidence Weak"),
        ] {
            assert_eq!(issue_card(Some(&payload)), want);
        }
    }

    #[test]
    fn ask_about_a_selection() {
        for (text, label) in [
            ("", "Ask AI…"),
            (" SM[46]\n", "Ask AI…"),
            ("two  words", "Ask AI (two words)"),
            ("blocked by SM[47] while it holds the mutex", "Ask AI (blocked by SM[47] while it h...)"),
            ("互斥鎖", "Ask AI…"),
            ("互斥鎖等", "Ask AI (互斥鎖等)"),
        ] {
            assert_eq!(ask_ai_selection_menu_label(text), label);
        }
    }

    #[test]
    fn mru() {
        let (r, u) = record_template_use("verify", &[], &IndexMap::new());
        assert_eq!(r, vec!["verify"]);
        assert_eq!(dump_usage(&u), "{\"version\":1,\"counts\":{\"verify\":1}}");
        let v = visible_templates(&r, &u, &|_| true, "");
        assert_eq!(v, vec!["verify", "investigate", "explain_finding"]);
    }
}
