//! `ai_case.py` / `ai_tool_usage.py` pieces of the evidence layer: next-step
//! computation, claim extraction and response validation, query
//! interpretation, the general Investigation Case builder and its per-tool
//! update, Evidence Coverage with claims, confidence evolution, experiments,
//! historical knowledge with current metrics, the context summary and the
//! tool-usage record.
use super::pyv::*;
use super::spec;
use crate::ai::investigation::case as icase;
use crate::ai::truthy;
use crate::ai::ui_model;
use crate::compare::pyfmt::{lower, strip, upper};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

pub(crate) static TASK_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b([A-Za-z][A-Za-z0-9_.-]*\[\d+\])").unwrap());
static JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)jump:([0-9]+(?:\.[0-9]+)?)").unwrap());
static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\x1c-\x1f]+").unwrap());
static LEAD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[.►▶\-\s\x1c-\x1f]+").unwrap());
static FOLLOWUP_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(tell me more|more details?|go on|continue|keep going|elaborate|explain more|what else|and then\??|please continue)\.?$",
    )
    .unwrap()
});

fn spec_strs(key: &str) -> Vec<&'static str> {
    spec()[key].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// Python `a == b` for JSON scalars (numbers compare by value, `True == 1`).
pub(crate) fn py_eq(a: &Value, b: &Value) -> bool {
    let num = |v: &Value| match v {
        Value::Bool(x) => Some(*x as i64 as f64),
        Value::Number(n) => n.as_f64(),
        _ => None,
    };
    match (a, b) {
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Null, Value::Null) => true,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| py_eq(p, q)),
        (Value::Object(_), Value::Object(_)) => a == b,
        _ => match (num(a), num(b)) {
            (Some(x), Some(y)) => {
                if let (Some(i), Some(j)) = (a.as_i64(), b.as_i64()) {
                    i == j
                } else {
                    x == y
                }
            }
            _ => false,
        },
    }
}

// ---- next steps -------------------------------------------------------------

/// `_next_step_limit(raw)` (`None` → the default).
fn next_step_limit(raw: Option<&Value>) -> i64 {
    let default = spec()["next_step_limit_default"].as_i64().unwrap_or(3);
    let max = spec()["next_step_limit_max"].as_i64().unwrap_or(3);
    let n = match raw {
        None | Some(Value::Null) => default,
        Some(v) => py_int(v).unwrap_or(default),
    };
    n.clamp(0, max)
}

fn kind_ok(kind: &str) -> bool {
    spec_strs("next_step_kinds").contains(&kind)
}

/// `_short_next_label(text, fallback)`.
pub(crate) fn short_next_label(text: &str, fallback: &str) -> String {
    let src = WS_RE.replace_all(strip(text), " ").to_string();
    if src.is_empty() {
        return fallback.to_string();
    }
    let src = LEAD_RE.replace(&src, "").to_string();
    if clen(&src) <= 48 {
        return src.trim_end_matches('.').to_string();
    }
    let mut cut = head(&src, 48);
    let chars: Vec<char> = cut.chars().collect();
    if let Some(sp) = chars.iter().rposition(|c| *c == ' ') {
        if sp >= 20 {
            cut = chars[..sp].iter().collect();
        }
    }
    format!("{}…", cut.trim_end_matches(['.', ',', ';', ':']))
}

/// `_looks_like_stats_check(text)`.
pub(crate) fn looks_like_stats_check(text: &str) -> bool {
    let blob = lower(text);
    spec_strs("stats_next_hints").iter().any(|h| blob.contains(h))
}

/// `normalize_next_steps(raw, limit=limit)` (`limit` `None` → default).
pub(crate) fn normalize_next_steps(raw: Option<&Value>, limit: Option<&Value>) -> Vec<Value> {
    let cap = next_step_limit(limit);
    if cap <= 0 {
        return Vec::new();
    }
    let src: &[Value] = match raw {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for item in src {
        if out.len() as i64 >= cap {
            break;
        }
        if !item.is_object() {
            continue;
        }
        let prompt = strip(&s(item, "prompt")).to_string();
        if prompt.is_empty() {
            continue;
        }
        let key = casefold(&prompt);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let mut kind = lower(strip(&s_or(item, &["kind"], "follow_up"))).replace('-', "_");
        if !kind_ok(&kind) {
            kind = "follow_up".into();
        }
        let label = {
            let l = strip(&s(item, "label")).to_string();
            if l.is_empty() { short_next_label(&prompt, "Next check") } else { l }
        };
        let reason = strip(&s(item, "reason")).to_string();
        out.push(json!({"label": head(&label, 80), "prompt": prompt, "reason": reason, "kind": kind}));
    }
    out
}

/// `_completed_tool_names(payload)`.
fn completed_tool_names(data: &Value) -> Vec<String> {
    let case = obj_or_empty(data, "investigation_case");
    let mut names: Vec<String> = Vec::new();
    for src in [case.get("tools_executed"), data.get("tools_executed"), data.get("tools_used"), data.get("tools_run")] {
        let Some(Value::Array(items)) = src else { continue };
        for item in items {
            let name = if item.is_object() {
                strip(&s_or(item, &["name", "tool"], "")).to_string()
            } else {
                strip(&if truthy(item) { pystr(item) } else { String::new() }).to_string()
            };
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// `_coverage_percent(payload)`.
fn coverage_percent(data: &Value) -> i64 {
    let cov = get_obj(data, "coverage").or_else(|| get_obj(data, "evidence_coverage")).cloned().unwrap_or_else(new_obj);
    match cov.get("percent").filter(|v| truthy(v)) {
        None => 0,
        Some(v) => py_int(v).map(|n| n.clamp(0, 100)).unwrap_or(0),
    }
}

/// The falsification dict (`falsification`, else `falsify`, else `{}`).
fn falsify_of(data: &Value) -> Value {
    get_obj(data, "falsification").or_else(|| get_obj(data, "falsify")).cloned().unwrap_or_else(new_obj)
}

/// `_missing_evidence_items(payload)`.
fn missing_evidence_items(data: &Value) -> Vec<String> {
    let falsify = falsify_of(data);
    let mut out: Vec<String> = Vec::new();
    for src in [falsify.get("would_disprove"), falsify.get("disprove"), data.get("missing_evidence")] {
        let Some(Value::Array(items)) = src else { continue };
        for item in items {
            let text = strip(&if truthy(item) { pystr(item) } else { String::new() }).to_string();
            if !text.is_empty() && !out.contains(&text) {
                out.push(text);
            }
        }
    }
    out
}

/// `_prose_next_check(payload)`.
fn prose_next_check(data: &Value) -> String {
    let falsify = falsify_of(data);
    let v = truthy_get(&falsify, "next_check").or_else(|| truthy_get(data, "recommended_action"));
    strip(&v.map(pystr).unwrap_or_default()).to_string()
}

/// `_finding_dicts(raw)`.
fn finding_dicts(raw: Option<&Value>) -> Vec<Value> {
    match raw {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|f| f.is_object() && (!strip(&s(f, "id")).is_empty() || !strip(&s(f, "title")).is_empty()))
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

/// `_primary_finding_keys(payload)`.
fn primary_finding_keys(data: &Value) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    let a = obj_or_empty(data, "finding");
    let b = match get_obj(data, "investigation_case") {
        Some(c) => c.get("finding").cloned().unwrap_or_else(new_obj),
        None => new_obj(),
    };
    for src in [a, b] {
        if !src.is_object() {
            continue;
        }
        for k in ["id", "title"] {
            let v = lower(strip(&s(&src, k)));
            if !v.is_empty() && !keys.contains(&v) {
                keys.push(v);
            }
        }
    }
    keys
}

/// `remaining_analysis_findings(payload, findings)`.
pub(crate) fn remaining_analysis_findings(data: &Value, findings: Option<&Value>) -> Vec<Value> {
    let mut items = finding_dicts(findings);
    if items.is_empty() {
        items = finding_dicts(data.get("analysis_findings"));
    }
    if items.is_empty() {
        items = finding_dicts(data.get("findings"));
    }
    let skip = primary_finding_keys(data);
    let material = spec_strs("material_finding_sev");
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for f in items {
        let fid = strip(&s(&f, "id")).to_string();
        let title = strip(&s(&f, "title")).to_string();
        let key = lower(if fid.is_empty() { &title } else { &fid });
        if key.is_empty() || seen.contains(&key) || skip.contains(&key) {
            continue;
        }
        if skip.contains(&lower(&title)) {
            continue;
        }
        let sev = lower(strip(&s(&f, "severity")));
        if !sev.is_empty() && !material.contains(&sev.as_str()) {
            continue;
        }
        seen.push(key);
        out.push(f);
    }
    out
}

/// `_finding_follow_up_step(finding)` → `(kind, label, prompt, reason)`.
fn finding_follow_up_step(f: &Value) -> (String, String, String, String) {
    let fid = strip(&s(f, "id")).to_string();
    let title = strip(&s_or(f, &["title"], if fid.is_empty() { "this finding" } else { &fid })).to_string();
    let task = strip(&s(f, "task")).to_string();
    let nxt = strip(&s(&icase::falsification_checks(Some(f)), "next_check")).to_string();
    let focus = if task.is_empty() { String::new() } else { format!(" for {task}") };
    let id_bit = if fid.is_empty() { String::new() } else { format!(" (id={fid})") };
    let mut prompt = format!("Investigate remaining finding {title}{id_bit}{focus}. ");
    if !nxt.is_empty() {
        prompt.push_str(&format!("{nxt} "));
    }
    if !fid.is_empty() {
        prompt.push_str(&format!("Call investigate(finding_id={fid}) if more evidence is needed. "));
    }
    prompt.push_str("Preserve the current Investigation Case, Context, and Scope.");
    let kind = if looks_like_stats_check(&nxt) { "statistics" } else { "investigate" };
    let label = head(&if title.is_empty() { short_next_label(&nxt, "Next check") } else { title.clone() }, 80);
    let reason = if !nxt.is_empty() {
        nxt.clone()
    } else {
        format!("Remaining finding {}", if fid.is_empty() { &title } else { &fid })
    };
    (kind.into(), label, strip(&prompt).to_string(), reason)
}

/// `compute_next_steps(payload, limit=, loaded_tab_count=, findings=)` →
/// `(steps, stop_reason)` (`stop_reason` is a string or `null`).
pub(crate) fn compute_next_steps(
    data: &Value,
    limit: Option<&Value>,
    loaded_tab_count: i64,
    findings: Option<&Value>,
) -> (Vec<Value>, Value) {
    let cap = next_step_limit(limit);
    let empty = new_obj();
    let data = if data.is_object() { data } else { &empty };
    let tabs = loaded_tab_count;
    let completed: Vec<String> = completed_tool_names(data).iter().map(|n| lower(n)).collect();
    let cov = coverage_percent(data);
    let missing = missing_evidence_items(data);
    let nxt = prose_next_check(data);
    let conf = lower(strip(&s(data, "confidence")));
    let finding = obj_or_empty(data, "finding");
    let case = obj_or_empty(data, "investigation_case");
    let title = strip(&match truthy_get(data, "conclusion").or_else(|| truthy_get(&finding, "title")).or_else(|| truthy_get(&case, "goal")) {
        Some(v) => pystr(v),
        None => String::new(),
    })
    .to_string();
    let task = strip(&match truthy_get(&finding, "task").or_else(|| truthy_get(data, "task")).or_else(|| truthy_get(&case, "task")) {
        Some(v) => pystr(v),
        None => String::new(),
    })
    .to_string();
    let focus = if task.is_empty() { String::new() } else { format!(" for {task}") };
    let subject = if title.is_empty() { "the current finding".to_string() } else { title.clone() };
    let remaining = remaining_analysis_findings(data, findings);

    if cap <= 0 {
        return (Vec::new(), json!("No further check requested."));
    }
    let conf_hm = conf == "high" || conf == "medium";
    let case_complete = cov >= 80 && missing.is_empty() && conf_hm;
    if case_complete && remaining.is_empty() {
        return (Vec::new(), json!("Evidence is sufficient; no further check is required."));
    }
    let mut steps: Vec<Value> = Vec::new();
    let add = |steps: &mut Vec<Value>, kind: &str, label: &str, prompt: &str, reason: &str| {
        if steps.len() as i64 >= cap {
            return;
        }
        let blob = casefold(prompt);
        if steps.iter().any(|st| blob == casefold(&s(st, "prompt"))) {
            return;
        }
        steps.push(json!({
            "label": head(label, 80),
            "prompt": prompt,
            "reason": reason,
            "kind": if kind_ok(kind) { kind } else { "follow_up" },
        }));
    };
    let done = |n: &str| completed.iter().any(|c| c == n);
    if !case_complete && !missing.is_empty() && !done("verify_claim") {
        let gap = &missing[0];
        add(
            &mut steps,
            "verify",
            "Verify missing evidence",
            &format!(
                "Verify the leading explanation{focus}. Missing evidence: {gap}. \
                 Stay in the current Investigation Case, Context, and Scope. \
                 Call verify_claim and collect query_raw_metric / correlate_events \
                 only if another result could change the verdict."
            ),
            gap,
        );
    } else if !missing.is_empty() {
        let gap = &missing[0];
        add(
            &mut steps,
            "investigate",
            "Collect missing evidence",
            &format!(
                "Collect evidence for {subject}{focus}. Missing: {gap}. \
                 Preserve the current Scope. Call correlate_events or \
                 query_raw_metric for any missing jump:TIME values."
            ),
            gap,
        );
    }
    if !case_complete && !nxt.is_empty() {
        let kind = if looks_like_stats_check(&nxt) { "statistics" } else { "follow_up" };
        add(
            &mut steps,
            kind,
            &short_next_label(&nxt, "Next check"),
            &format!("{nxt} Preserve the current Investigation Case, Context, and Scope."),
            "Recommended next check from the current case.",
        );
    }
    if !case_complete && cov < 40 && !done("investigate") {
        add(
            &mut steps,
            "investigate",
            "Collect scoped evidence",
            &format!(
                "Investigate {subject}{focus} in the current scope. \
                 Call investigate, then correlate_events / query_raw_metric \
                 for missing jump:TIME values. Do not change Scope."
            ),
            "Evidence coverage is still missing.",
        );
    }
    if !case_complete && tabs >= 2 && !done("compare_performance") {
        add(
            &mut steps,
            "compare",
            "Compare traces",
            "Compare Trace A vs Trace B in the current compare scope. \
             Call compare_performance. Preserve direction A − B. \
             Do not switch to Full Trace unless the user asks.",
            "A second trace is loaded and comparison has not been run.",
        );
    }
    let experiment_done = spec_strs("experiment_tools").iter().any(|t| done(t));
    if !case_complete && cov >= 40 && conf_hm && !experiment_done && missing.is_empty() {
        add(
            &mut steps,
            "experiment",
            "Validate with a what-if",
            "If the leading explanation is supported, call what_if or \
             recommend_experiments for one validation experiment. \
             Preserve the current Scope.",
            "Evidence is sufficient to consider a validation experiment.",
        );
    }
    for extra in &remaining {
        let (kind, label, prompt, reason) = finding_follow_up_step(extra);
        add(&mut steps, if kind.is_empty() { "investigate" } else { &kind }, &label, &prompt, &reason);
    }
    if steps.is_empty() && !nxt.is_empty() {
        add(&mut steps, "follow_up", &short_next_label(&nxt, "Next check"), &nxt, "");
    }
    if steps.is_empty() && !title.is_empty() {
        add(
            &mut steps,
            "follow_up",
            "Inspect cited evidence",
            "Inspect the strongest jump:TIME on the timeline in the current \
             scope and report whether it supports the leading explanation. \
             Preserve the current Investigation Case and Scope.",
            "No unused structured check remained.",
        );
    }
    if steps.is_empty() {
        return (Vec::new(), json!("No unused follow-up check remains."));
    }
    let arr = Value::Array(steps);
    (normalize_next_steps(Some(&arr), Some(&json!(cap))), Value::Null)
}

// ---- claims / validation -------------------------------------------------------

pub(crate) fn known_metrics() -> Vec<String> {
    spec_strs("known_metrics").iter().map(|m| lower(strip(m))).collect()
}

/// `sorted(_KNOWN_METRICS)` with their `\bmetric\b` patterns.
static METRIC_RES: Lazy<Vec<(String, Regex)>> = Lazy::new(|| {
    let mut metrics = known_metrics();
    metrics.retain(|m| !m.is_empty());
    metrics.sort();
    metrics.dedup();
    metrics.into_iter().map(|m| {
        let re = Regex::new(&format!(r"\b{}\b", regex::escape(&m))).unwrap();
        (m, re)
    }).collect()
});

/// `extract_claims(text, known_tasks=, cursor_lo=, cursor_hi=)` (default metrics).
fn extract_claims(src: &str, known_tasks: &[String], cursor_lo: Option<f64>, cursor_hi: Option<f64>) -> Vec<Value> {
    let mut tasks_l: Vec<String> = Vec::new();
    for tk in known_tasks {
        let tt = strip(tk);
        if !tt.is_empty() {
            tasks_l.push(lower(tt));
        }
    }
    let mut claims: Vec<Value> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut add = |claims: &mut Vec<Value>, kind: &str, value: Value, ok: bool, detail: &str| {
        let key = (kind.to_string(), pystr(&value));
        if seen.contains(&key) {
            return;
        }
        seen.push(key);
        claims.push(json!({"kind": kind, "value": value, "ok": ok, "detail": detail}));
    };
    for c in JUMP_RE.captures_iter(src) {
        let Ok(tv) = c[1].parse::<f64>() else { continue };
        let mut in_scope = true;
        let mut detail = "";
        if let Some(lo) = cursor_lo {
            if tv < lo {
                in_scope = false;
                detail = "timestamp before cursor window";
            }
        }
        if let Some(hi) = cursor_hi {
            if tv > hi {
                in_scope = false;
                detail = "timestamp after cursor window";
            }
        }
        add(&mut claims, "jump", json!(tv), in_scope, detail);
    }
    for c in TASK_NAME_RE.captures_iter(src) {
        let name = c[1].to_string();
        if !tasks_l.is_empty() {
            let ok = tasks_l.contains(&lower(&name));
            add(&mut claims, "task", json!(name), ok, if ok { "" } else { "task not in trace/findings" });
        } else {
            add(&mut claims, "task", json!(name), true, "no known-task list; accepted");
        }
    }
    let low = lower(src);
    for (metric, re) in METRIC_RES.iter() {
        if re.is_match(&low) {
            add(&mut claims, "metric", json!(metric), true, "");
        }
    }
    claims
}

/// `validate_ai_response(text, known_tasks=, known_times=, cursor_lo=, cursor_hi=)`.
pub(crate) fn validate_ai_response(
    text: &str,
    known_tasks: &[String],
    known_times: &[f64],
    cursor_lo: Option<f64>,
    cursor_hi: Option<f64>,
) -> Value {
    let claims = extract_claims(text, known_tasks, cursor_lo, cursor_hi);
    let times: Vec<f64> = known_times.to_vec();
    let mut flags: Vec<Value> = Vec::new();
    let mut unverified = 0i64;
    for c in &claims {
        let kind = s(c, "kind");
        let ok = c.get("ok").map_or(false, truthy);
        if kind == "jump" && !times.is_empty() {
            let Some(val) = c.get("value").and_then(py_float) else { continue };
            if !times.iter().any(|tt| *tt == val) && !times.iter().any(|tt| (val - tt).abs() < 1e-6) && !ok {
                unverified += 1;
                flags.push(json!(format!("jump:{} outside cursor window", int_or_float_str(val))));
            }
        } else if kind == "task" && !ok {
            unverified += 1;
            flags.push(json!(format!("unknown task {}", get_pystr(c, "value"))));
        } else if !ok {
            unverified += 1;
            flags.push(json!(match truthy_get(c, "detail") {
                Some(d) => pystr(d),
                None => get_pystr(c, "kind"),
            }));
        }
    }
    let ok = unverified == 0;
    json!({
        "ok": ok,
        "claims": claims,
        "unverified": unverified,
        "flags": flags,
        "message": if ok {
            "All extracted claims match trace scope".to_string()
        } else {
            format!("{unverified} claim(s) could not be verified against trace data")
        },
    })
}

/// `build_validation_catalog(findings_text=, evidence=, cursor_lo=, cursor_hi=)`
/// → `(tasks, times)` (the cursor bounds pass through).
pub(crate) fn build_validation_catalog(findings_text: &str, evidence: Option<&Value>) -> (Vec<String>, Vec<f64>) {
    let mut tasks: Vec<String> = Vec::new();
    for c in TASK_NAME_RE.captures_iter(findings_text) {
        let tok = c[1].to_string();
        if !tasks.contains(&tok) {
            tasks.push(tok);
        }
    }
    let mut times = Vec::new();
    if let Some(Value::Array(ev)) = evidence {
        for e in ev {
            if e.is_object() && has(e, "time") {
                if let Some(x) = py_float(&raw(e, "time")) {
                    times.push(x);
                }
            }
        }
    }
    (tasks, times)
}

// ---- interpret / scope ----------------------------------------------------------

/// `looks_like_followup_ask(query)`.
pub(crate) fn looks_like_followup_ask(query: &str) -> bool {
    FOLLOWUP_RE.is_match(strip(query))
}

/// `should_confirm_interpreted_query(query, already_interpreted=, has_conversation=)`.
pub fn should_confirm_interpreted_query(query: &str, already_interpreted: bool, has_conversation: bool) -> bool {
    if already_interpreted || has_conversation {
        return false;
    }
    let q = strip(query);
    if q.is_empty() {
        return false;
    }
    if q.contains("Investigation scope:") && q.contains("Interpreted as ") {
        return false;
    }
    !looks_like_followup_ask(q)
}

/// `investigation_mode_plan(mode)`.
pub(crate) fn investigation_mode_plan(mode: &str) -> Value {
    let want = lower(strip(if mode.is_empty() { "diagnose" } else { mode }));
    let plans = &spec()["investigation_mode_plans"];
    plans.get(&want).cloned().unwrap_or_else(|| plans["diagnose"].clone())
}

/// A pattern of Python with `re.ASCII | re.DOTALL`.
fn ascii_re(pattern: &str) -> Regex {
    let p = pattern.replace(r"\b", r"(?-u:\b)").replace(r"\s", r"[\t\n\x0b\x0c\r ]").replace(r"\w", "[A-Za-z0-9_]");
    Regex::new(&format!("(?s){p}")).unwrap()
}

/// "before" / "after" alone is mostly about a moment in the trace ("after
/// boot"). "fix" and "patch" are mostly verbs: only "after the fix" is about a
/// version.
static COMPARE_QUERY_RE: Lazy<Regex> = Lazy::new(|| {
    let version = r"\b(?:builds?|versions?|firmware|commits?|upgrade|baseline|traces|recordings)\b";
    ascii_re(&format!(
        r"compar|regress|\b(?:vs|versus)\b|\bbefore\s*(?:/|&|and|or)\s*after\b|\b(?:before|after)\s+(?:(?:the|my|our|this|that|a)\s+(?:\w+\s+){{0,2}})?(?:fix|patch)\b|\b(?:before|after)\b.*{version}|{version}.*\b(?:before|after)\b"
    ))
});
static OPTIMIZE_QUERY_RE: Lazy<Regex> =
    Lazy::new(|| ascii_re(r"optimi|faster|improve|what[- ]if|\b(?:un)?pin(?:s|ned|ning)?\b"));
static REPORT_QUERY_RE: Lazy<Regex> = Lazy::new(|| ascii_re(r"\breports?\b|write-up|summary for"));
static WHY_QUERY_RE: Lazy<Regex> = Lazy::new(|| ascii_re(r"\bwhy\b"));

/// `interpret_investigation_query(question, findings=, cursor_lo=, cursor_hi=)`
/// — the returned dict (`ok` first).
pub fn interpret_investigation_query(query: &str, findings: &[Value], cursor_lo: Option<f64>, cursor_hi: Option<f64>) -> Value {
    let q = strip(query).to_string();
    let blob = lower(&q);
    let items: Vec<&Value> = findings.iter().filter(|f| f.is_object()).collect();
    // A task name such as Compare[1] says nothing about the kind of question.
    let words = lower(strip(&TASK_NAME_RE.replace_all(&q, " ")));
    let any = |ws: &[&str]| ws.iter().any(|w| words.contains(w));
    let (mut kind, mut scopes): (&str, Vec<&str>) = ("diagnose", vec!["execution", "blocking"]);
    if COMPARE_QUERY_RE.is_match(&words) {
        kind = "compare";
        scopes = vec!["execution", "blocking", "migrations", "tick"];
    } else if OPTIMIZE_QUERY_RE.is_match(&words) && !WHY_QUERY_RE.is_match(&words) {
        kind = "optimize";
        scopes = vec!["migrations", "blocking", "execution"];
    } else if REPORT_QUERY_RE.is_match(&words) && WHY_QUERY_RE.find(&words).map_or(true, |m| m.start() > 0) {
        kind = "report";
        scopes = vec!["findings"];
    } else if any(&["why", "cause", "root", "investigat", "slow"]) {
        kind = "diagnose";
        scopes = vec!["execution", "blocking", "migrations", "priority inheritance"];
    } else if any(&["what", "explain", "triage"]) {
        kind = "quick";
        scopes = vec!["findings"];
    }
    if (blob.contains("migrat") || blob.contains("thrash")) && !scopes.contains(&"migrations") {
        scopes.push("migrations");
    }
    if (blob.contains("mutex") || blob.contains("lock") || blob.contains("invert")) && !scopes.contains(&"priority inheritance") {
        scopes.push("priority inheritance");
    }
    let mut focus: Option<&Value> = items.first().copied();
    for f in &items {
        let title = lower(&s(f, "title"));
        let task = lower(&s(f, "task"));
        if !title.is_empty() && blob.contains(&title) {
            focus = Some(f);
            break;
        }
        if !task.is_empty() && blob.contains(&task) {
            focus = Some(f);
            break;
        }
    }
    let window = match (cursor_lo, cursor_hi) {
        (Some(lo), Some(hi)) => json!({"lo": lo, "hi": hi}),
        _ => Value::Null,
    };
    let mode = if spec_strs("investigation_modes").contains(&kind) { kind } else { "diagnose" };
    let fv = focus.cloned().unwrap_or_else(new_obj);
    let tools = {
        let p = investigation_mode_plan(mode);
        if truthy(&raw(&p, "tools")) { raw(&p, "tools") } else { json!([]) }
    };
    json!({
        "ok": true,
        "interpreted_question": if q.is_empty() { "Investigate the main performance problem".to_string() } else { q.clone() },
        "kind": kind,
        "mode": mode,
        "scope": scopes,
        "finding_id": s(&fv, "id"),
        "task": s(&fv, "task"),
        "cursor_window": window,
        "suggested_tools": tools,
        "message": format!("Interpreted as {kind} investigation"),
    })
}

/// `interpreted_run_prompt(interpreted)`.
pub fn interpreted_run_prompt(interpreted: &Value) -> String {
    let empty = new_obj();
    let data = if interpreted.is_object() { interpreted } else { &empty };
    let question = {
        let qv = strip(&s_or(data, &["interpreted_question", "question"], "")).to_string();
        if qv.is_empty() { "Investigate the main performance problem".to_string() } else { qv }
    };
    let mode = s_or(data, &["mode", "kind"], "diagnose");
    let scopes: Vec<String> = py_list(data.get("scope")).iter().filter(|x| truthy(x)).map(pystr).collect();
    let scope_bit = if scopes.is_empty() { "execution, blocking".to_string() } else { scopes.join(", ") };
    let fid = strip(&s(data, "finding_id")).to_string();
    let extra = if fid.is_empty() { String::new() } else { format!(" finding_id={fid}.") };
    format!(
        "{question}\n\nInterpreted as {mode}. Investigation scope: {scope_bit}.{extra} \
         Call interpret_query only if the question is still ambiguous, \
         then investigate and verify jump:TIME evidence."
    )
}

// ---- confidence / experiments ---------------------------------------------------

/// `record_confidence_step(history, tool_name=, score=, band=, note=)`.
pub(crate) fn record_confidence_step(history: Option<&Value>, tool: &str, score: Option<&Value>, band: &str, note: &str) -> Vec<Value> {
    let mut out = dicts(history);
    let mut entry = obj(vec![("tool", json!(strip(tool))), ("note", json!(strip(note)))]);
    match score {
        Some(sc) if !sc.is_null() => {
            set(&mut entry, "score", json!(safe_int(sc, 0).clamp(0, 100)));
            let b = if band.is_empty() { icase::evidence_quality_band(safe_int(sc, 0)).to_string() } else { band.to_string() };
            set(&mut entry, "band", json!(b));
        }
        _ => {
            if !band.is_empty() {
                set(&mut entry, "band", json!(band));
            }
        }
    }
    out.push(entry);
    out
}

/// `format_confidence_evolution(history)`.
pub(crate) fn format_confidence_evolution(history: Option<&Value>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let items = py_list(history);
    for (i, step) in items.iter().enumerate() {
        if !step.is_object() {
            continue;
        }
        let tool = s_or(step, &["tool"], &format!("step {}", i + 1));
        let prefix = if i == 0 { "Initial".to_string() } else { format!("After {tool}") };
        let band = s(step, "band");
        let extra = match step.get("score") {
            Some(v) if !v.is_null() => format!(" {}%", pystr(v)),
            _ => String::new(),
        };
        let note = s(step, "note");
        let mut label = strip(&format!("{prefix}: {band}{extra}")).to_string();
        if !note.is_empty() {
            label.push_str(&format!(" — {note}"));
        }
        lines.push(label);
    }
    lines.join("\n")
}

/// `format_experiment_verdict(result)`.
pub(crate) fn format_experiment_verdict(result: &Value) -> String {
    let rawv = if result.is_object() { truthy_get(result, "result").or_else(|| truthy_get(result, "verdict")).cloned().unwrap_or(json!("")) } else { result.clone() };
    let key = upper(strip(&if truthy(&rawv) { pystr(&rawv) } else { String::new() }));
    match key.as_str() {
        "VALIDATED" => "Hypothesis validated",
        "DISPROVED" => "Hypothesis disproved",
        "PARTIALLY VALIDATED" => "Hypothesis partially validated",
        _ => "Inconclusive",
    }
    .to_string()
}

/// `apply_experiment_to_hypotheses(hypotheses, result)`.
pub(crate) fn apply_experiment_to_hypotheses(hyps: &[Value], result: &Value) -> Vec<Value> {
    let rawv = if result.is_object() { raw(result, "result") } else { result.clone() };
    let key = upper(strip(&if truthy(&rawv) { pystr(&rawv) } else { String::new() }));
    let status = match key.as_str() {
        "VALIDATED" => "supported",
        "DISPROVED" => "rejected",
        _ => "",
    };
    let mut out = Vec::new();
    for h in hyps {
        if !h.is_object() {
            continue;
        }
        let mut item = h.clone();
        let cur = lower(&s(&item, "status"));
        if !status.is_empty() && matches!(cur.as_str(), "" | "possible" | "need_evidence" | "needs_evidence" | "untested") {
            set(&mut item, "status", json!(status));
        }
        out.push(item);
    }
    out
}

// ---- tool usage -----------------------------------------------------------------

fn result_ok(result: &Value) -> bool {
    if !result.is_object() {
        return true;
    }
    if result.get("ok") == Some(&Value::Bool(false)) {
        return false;
    }
    match result.get("error") {
        None | Some(Value::Null) => {}
        Some(Value::String(e)) if e.is_empty() => {}
        Some(_) => return false,
    }
    !matches!(lower(&s(result, "status")).as_str(), "error" | "failed" | "failure")
}

/// `record_tool_usage(usage, name=, result=)`.
pub(crate) fn record_tool_usage(usage: Option<&Value>, name: &str, result: &Value) -> Value {
    let mut prev: Vec<Value> = match usage.filter(|u| u.is_object()).and_then(|u| u.get("calls")) {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let n = strip(name);
    if n.is_empty() {
        return json!({"calls": prev});
    }
    let category = ui_model::tool_usage_category(n);
    prev.push(json!({
        "name": n,
        "category": category,
        "ok": result_ok(result),
        "trace_query": category == "Evidence",
        "brief": ui_model::tool_brief_result(n, result),
    }));
    json!({"calls": prev})
}

/// The names in a list of tools, each a name or a dict with one.
pub(crate) fn tool_names(tools: &[Value]) -> Vec<String> {
    let name = |tv: &Value| if tv.is_object() { s(tv, "name") } else if truthy(tv) { pystr(tv) } else { String::new() };
    tools.iter().map(|tv| strip(&name(tv)).to_string()).filter(|n| !n.is_empty()).collect()
}

/// `seed_tool_usage(names)`.
pub(crate) fn seed_tool_usage(names: &[String]) -> Value {
    let mut out = json!({"calls": []});
    for nm in names {
        if !strip(nm).is_empty() {
            out = record_tool_usage(Some(&out), nm, &Value::Null);
        }
    }
    out
}

/// One `summarize_tool_usage` group.
pub(crate) struct UsageGroup {
    pub name: String,
    pub category: String,
    pub count: i64,
    pub failed: i64,
    pub brief: String,
}

/// `summarize_tool_usage(usage)`.
pub(crate) struct UsageSummary {
    pub total: usize,
    pub unique: usize,
    pub ok: i64,
    pub failed: i64,
    pub trace_queries: i64,
    pub by_category: Vec<(String, i64)>,
    pub groups: Vec<UsageGroup>,
}

pub(crate) fn tool_usage_categories() -> Vec<&'static str> {
    ui_model::ui_spec()["tool_usage_categories"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub(crate) fn summarize_tool_usage(usage: Option<&Value>) -> UsageSummary {
    let calls: Vec<Value> = match usage.filter(|u| u.is_object()).and_then(|u| u.get("calls")) {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let cats = tool_usage_categories();
    let mut by_category: Vec<(String, i64)> = cats.iter().map(|c| (c.to_string(), 0)).collect();
    let mut groups: Vec<UsageGroup> = Vec::new();
    let (mut ok, mut failed, mut tq) = (0, 0, 0);
    for c in &calls {
        if !c.is_object() {
            continue;
        }
        let name = strip(&s(c, "name")).to_string();
        if name.is_empty() {
            continue;
        }
        let category = match c.get("category") {
            Some(Value::String(x)) if cats.contains(&x.as_str()) => x.clone(),
            _ => ui_model::tool_usage_category(&name).to_string(),
        };
        let call_ok = c.get("ok") != Some(&Value::Bool(false));
        if call_ok {
            ok += 1;
        } else {
            failed += 1;
        }
        if let Some(e) = by_category.iter_mut().find(|(k, _)| *k == category) {
            e.1 += 1;
        }
        if c.get("trace_query").map_or(false, truthy) || category == "Evidence" {
            tq += 1;
        }
        let gi = match groups.iter().position(|g| g.name == name) {
            Some(i) => i,
            None => {
                groups.push(UsageGroup { name: name.clone(), category: category.clone(), count: 0, failed: 0, brief: String::new() });
                groups.len() - 1
            }
        };
        let g = &mut groups[gi];
        g.count += 1;
        if !call_ok {
            g.failed += 1;
        }
        let brief = strip(&s(c, "brief")).to_string();
        if !brief.is_empty() {
            g.brief = brief;
        }
    }
    UsageSummary { total: calls.len(), unique: groups.len(), ok, failed, trace_queries: tq, by_category, groups }
}

// ---- Investigation Case -------------------------------------------------------------

/// `tool_call_reason(tool_name, finding)`.
pub(crate) fn tool_call_reason(name: &str, finding: Option<&Value>) -> String {
    let n = strip(name);
    let base = match spec()["tool_reasons"].get(n).and_then(Value::as_str) {
        Some(r) => r.to_string(),
        None => format!("Run {n} as part of the investigation plan"),
    };
    if let Some(f) = finding.filter(|f| f.is_object()) {
        let title = strip(&s(f, "title")).to_string();
        if !title.is_empty() {
            return format!("{base}. Finding: {title}.");
        }
    }
    base
}

/// `empty_investigation_case()`.
pub(crate) fn empty_investigation_case() -> Value {
    json!({
        "schema": spec()["case_schema"],
        "version": spec()["case_version"],
        "question": "",
        "scope": {"trace": "", "cursor_lo": null, "cursor_hi": null, "tasks": [], "cores": []},
        "suspected_findings": [],
        "hypotheses": [],
        "evidence": [],
        "tools_executed": [],
        "tool_reasons": [],
        "tool_usage": {"calls": []},
        "evidence_timeline": [],
        "evidence_graph": {},
        "evidence_quality": {},
        "evidence_coverage": {},
        "falsification": {},
        "confidence": "Medium",
        "confidence_history": [],
        "conclusion": "",
        "alternatives_rejected": [],
        "recommended_action": "",
        "validation": {},
        "mode": "diagnose",
    })
}

/// `build_investigation_case(ctx, score_data=, tools_run=)` as
/// `extract_evidence_panel_payload` calls it (general `tools_run`).
pub(crate) fn build_investigation_case(ctx: &Value, score: i64, breakdown: &[Value], tools_run: Option<&Value>) -> Value {
    let finding_obj = obj_or_empty(ctx, "finding");
    let has_f = truthy(&finding_obj);
    let ev: Vec<Value> = {
        let fe = truthy_get(&finding_obj, "evidence").or_else(|| truthy_get(ctx, "evidence"));
        py_list(fe)
    };
    let alternatives = py_list(ctx.get("alternatives"));
    let hyps = icase::enrich_hypotheses(&py_list(ctx.get("hypotheses")), &ev, &alternatives);
    let f_opt = if has_f { Some(&finding_obj) } else { None };
    let chain = py_list(ctx.get("root_cause_chain"));
    let graph = icase::build_evidence_graph(f_opt, &ev, &hyps, &chain);
    let breakdown: Vec<Value> = if !breakdown.is_empty() { breakdown.to_vec() } else { py_list(ctx.get("evidence_score_breakdown")) };
    let quality = icase::compute_evidence_quality(
        score,
        &breakdown,
        &ev,
        &alternatives,
        &py_list(ctx.get("checks")),
        &s(ctx, "evidence_chain"),
    );
    let coverage = icase::compute_evidence_coverage(&ev);
    let mut falsify = icase::falsification_checks(f_opt);
    if !ev.is_empty() {
        let supporting: Vec<Value> = ev
            .iter()
            .take(8)
            .filter(|e| e.is_object())
            .map(|e| {
                let mut st = s_or(e, &["label"], "evidence");
                if has(e, "time") {
                    st.push_str(&format!(" jump:{}", get_pystr(e, "time")));
                }
                json!(st)
            })
            .collect();
        set(&mut falsify, "supporting", Value::Array(supporting));
    }
    let tool_names = tool_names(&py_list(tools_run.filter(|v| truthy(v)).or_else(|| ctx.get("tools_executed"))));
    let reasons: Vec<Value> = tool_names.iter().map(|n| json!({"tool": n, "reason": tool_call_reason(n, f_opt)})).collect();
    let tool_usage = match get_obj(ctx, "tool_usage") {
        Some(u) if truthy(&raw(u, "calls")) => json!({"calls": py_list(u.get("calls"))}),
        _ => seed_tool_usage(&tool_names),
    };
    let question = strip(&s_or(ctx, &["message", "question"], "")).to_string();
    let tasks: Vec<Value> = if truthy(&raw(&finding_obj, "task")) {
        let tk = s(&finding_obj, "task");
        if strip(&tk).is_empty() { vec![] } else { vec![json!(tk)] }
    } else {
        vec![]
    };
    let suspected = if has_f { vec![finding_obj.clone()] } else { py_list(ctx.get("related_findings")) };
    let timeline: Vec<Value> = ev
        .iter()
        .filter(|e| e.is_object() && has(e, "time"))
        .map(|e| json!({"time": raw(e, "time"), "label": raw(e, "label")}))
        .collect();
    let confidence = s_or(&quality, &["confidence_label"], "Medium");
    let history = record_confidence_step(
        None,
        "investigate",
        quality.get("score"),
        &s(&quality, "band"),
        "Initial investigation context",
    );
    let rejected: Vec<Value> = alternatives
        .iter()
        .filter(|a| a.is_object() && lower(&s(a, "status")) == "rejected")
        .cloned()
        .collect();
    let mermaid = s(&graph, "mermaid");
    let recommended = s(&falsify, "next_check");
    let mut case = empty_investigation_case();
    set(&mut case, "question", json!(question));
    set(&mut case["scope"], "tasks", Value::Array(tasks));
    for (k, v) in [
        ("suspected_findings", Value::Array(suspected)),
        ("hypotheses", Value::Array(hyps)),
        ("evidence", Value::Array(ev.clone())),
        ("tools_executed", json!(tool_names)),
        ("tool_reasons", Value::Array(reasons)),
        ("tool_usage", tool_usage),
        ("evidence_timeline", Value::Array(timeline)),
        ("evidence_graph", graph),
        ("evidence_quality", quality),
        ("evidence_coverage", coverage.clone()),
        ("coverage", coverage),
        ("falsification", falsify.clone()),
        ("falsify", falsify),
        ("graph_mermaid", json!(mermaid)),
        ("confidence", json!(confidence)),
        ("confidence_history", Value::Array(history)),
        ("conclusion", json!(s(&finding_obj, "title"))),
        ("alternatives_rejected", Value::Array(rejected)),
        ("recommended_action", json!(recommended)),
        ("mode", json!("diagnose")),
        ("plan", raw(ctx, "plan")),
    ] {
        set(&mut case, k, v);
    }
    case
}

/// `update_case_from_tool(case, tool_name, result)`.
pub(crate) fn update_case_from_tool(case: &Value, tool_name: &str, result: &Value) -> Value {
    let mut out = if truthy(case) { case.clone() } else { empty_investigation_case() };
    let name = strip(tool_name).to_string();
    let mut tools = py_list(out.get("tools_executed"));
    if !name.is_empty() && !tools.iter().any(|x| x.as_str() == Some(name.as_str())) {
        tools.push(json!(name));
    }
    set(&mut out, "tools_executed", Value::Array(tools));
    let mut reasons = py_list(out.get("tool_reasons"));
    let suspected = py_list(out.get("suspected_findings"));
    let finding = suspected.first().filter(|f| f.is_object()).cloned();
    reasons.push(json!({"tool": name, "reason": tool_call_reason(&name, finding.as_ref())}));
    set(&mut out, "tool_reasons", Value::Array(reasons));
    let usage = record_tool_usage(out.get("tool_usage"), &name, result);
    set(&mut out, "tool_usage", usage);
    let data = if result.is_object() { get_obj(result, "data").cloned().unwrap_or_else(|| result.clone()) } else { new_obj() };
    let mut ev = py_list(out.get("evidence"));
    for key in ["evidence", "events", "path"] {
        for item in py_list(data.get(key)) {
            if item.is_object() {
                ev.push(json!({
                    "label": s_or(&item, &["label", "detail", "kind"], "evidence"),
                    "time": raw(&item, "time"),
                }));
            }
        }
    }
    set(&mut out, "evidence", Value::Array(ev));
    let score = match data.get("evidence_score") {
        Some(v @ Value::Number(_)) | Some(v @ Value::Bool(_)) => Some(v.clone()),
        _ => None,
    };
    let note = head(&s(result, "message"), 160);
    let hist = record_confidence_step(out.get("confidence_history"), &name, score.as_ref(), "", &note);
    set(&mut out, "confidence_history", Value::Array(hist));
    out
}

/// `add_finding_to_case(case, finding)`.
pub(crate) fn add_finding_to_case(case: &Value, finding: &Value) -> Value {
    let mut out = if case.is_object() { case.clone() } else { empty_investigation_case() };
    if !finding.is_object() {
        return out;
    }
    let fid = strip(&s(finding, "id")).to_string();
    let mut items = dicts(out.get("suspected_findings"));
    if !fid.is_empty() {
        items.retain(|x| strip(&s(x, "id")) != fid);
    }
    items.push(finding.clone());
    set(&mut out, "suspected_findings", Value::Array(items));
    let title = strip(&s_or(finding, &["title", "observation"], &fid)).to_string();
    for k in ["goal", "conclusion", "question"] {
        if !title.is_empty() && strip(&s(&out, k)).is_empty() {
            set(&mut out, k, json!(title));
        }
    }
    let task = strip(&s(finding, "task")).to_string();
    if !task.is_empty() {
        let mut scope = match out.get("scope") {
            Some(v) if v.is_object() => v.clone(),
            _ => new_obj(),
        };
        let mut tasks: Vec<Value> = py_list(scope.get("tasks"))
            .iter()
            .filter(|x| !strip(&pystr(x)).is_empty())
            .map(|x| json!(pystr(x)))
            .collect();
        if !tasks.iter().any(|x| x.as_str() == Some(task.as_str())) {
            tasks.push(json!(task));
        }
        set(&mut scope, "tasks", Value::Array(tasks));
        set(&mut out, "scope", scope);
    }
    out
}

// ---- coverage / quality lines -----------------------------------------------------------

/// `compute_evidence_coverage(claims=, evidence=)` (default metrics, no
/// known tasks).
pub(crate) fn compute_evidence_coverage(claims: Option<&[Value]>, evidence: Option<&Value>) -> Value {
    let claim_items: Vec<&Value> = claims.unwrap_or(&[]).iter().filter(|c| c.is_object()).collect();
    let ev = dicts(evidence);
    let metrics = known_metrics();
    let timed: Vec<Value> = ev.iter().filter(|e| has(e, "time")).map(|e| raw(e, "time")).collect();
    let mut total = claim_items.len() as i64;
    let (mut observed, mut timeline, mut metric_ok, mut unverified) = (0i64, 0i64, 0i64, 0i64);
    for c in &claim_items {
        let kind = s(c, "kind");
        let ok = c.get("ok").map_or(false, truthy);
        match kind.as_str() {
            "timestamp" | "jump" => {
                let v = raw(c, "value");
                if ok || timed.iter().any(|tt| py_eq(&v, tt)) {
                    timeline += 1;
                    observed += 1;
                } else {
                    unverified += 1;
                }
            }
            "task" => {
                if ok {
                    observed += 1;
                } else {
                    unverified += 1;
                }
            }
            "metric" => {
                let name = lower(strip(&s(c, "value")));
                if ok || metrics.contains(&name) {
                    metric_ok += 1;
                    observed += 1;
                } else {
                    unverified += 1;
                }
            }
            _ => {
                if ok {
                    observed += 1;
                } else {
                    unverified += 1;
                }
            }
        }
    }
    let mut pct: i64 = if total != 0 {
        (100.0 * observed as f64 / total as f64).round_ties_even() as i64
    } else if !ev.is_empty() {
        100
    } else {
        0
    };
    if !ev.is_empty() && (claim_items.is_empty() || observed == 0) {
        observed = ev.len() as i64;
        total = (ev.len() as i64).max(7);
        timeline = timed.len() as i64;
        pct = (100.0 * (observed as f64 / total.max(1) as f64).min(1.0)).round_ties_even() as i64;
    }
    let p = pct.clamp(0, 100);
    let filled = ((10 * p) as f64 / 100.0).round_ties_even().clamp(0.0, 10.0) as usize;
    json!({
        "percent": p,
        "bar": format!("{}{} {p}%", "█".repeat(filled), "░".repeat(10 - filled)),
        "directly_observed": format!("{observed}/{}", if total != 0 { total } else { observed }),
        "timeline_verified": timeline,
        "metric_verified": metric_ok,
        "unverified_assumptions": unverified,
        "claims": total,
    })
}

fn quality_flag_mark(v: Option<&Value>) -> &'static str {
    let st = lower(&v.map(pystr).unwrap_or_else(|| "None".into()));
    if v == Some(&Value::Bool(true)) || matches!(st.as_str(), "yes" | "true" | "1") {
        "✓"
    } else if matches!(st.as_str(), "partial" | "triangle" | "maybe") {
        "△"
    } else {
        "○"
    }
}

/// `format_quality_flag_lines(quality, labels)`.
pub(crate) fn format_quality_flag_lines(quality: &Value, labels: &Value) -> Vec<String> {
    let flags = obj_or_empty(quality, "flags");
    [
        ("direct_evidence", "quality_direct", "Direct evidence"),
        ("timeline_correlation", "quality_timeline", "Timeline correlation"),
        ("metric_correlation", "quality_metric", "Metric correlation"),
        ("alternative_tested", "quality_alternative", "Alternative tested"),
    ]
    .iter()
    .map(|(fk, lk, fb)| format!("- {} {}", super::lab(labels, lk, fb), quality_flag_mark(flags.get(*fk))))
    .collect()
}

/// `format_coverage_count_lines(coverage, labels)`.
pub(crate) fn format_coverage_count_lines(cov: &Value, labels: &Value) -> Vec<String> {
    let g = |k: &str| cov.get(k).cloned().unwrap_or(Value::Null);
    let (claims, observed, timeline, metric, unverified) =
        (g("claims"), g("directly_observed"), g("timeline_verified"), g("metric_verified"), g("unverified_assumptions"));
    if observed.is_null() && claims.is_null() {
        return Vec::new();
    }
    let denom = if claims.is_null() || claims.as_str() == Some("") { String::new() } else { format!("/{}", pystr(&claims)) };
    let with_denom = |v: &Value| {
        let st = pystr(v);
        if st.contains('/') { st } else { format!("{st}{denom}") }
    };
    vec![
        format!("- {} {}", super::lab(labels, "coverage_observed", "Directly observed"), pystr(&observed)),
        format!("- {} {}", super::lab(labels, "coverage_timeline", "Timeline verified"), with_denom(&timeline)),
        format!("- {} {}", super::lab(labels, "coverage_metric", "Metric verified"), with_denom(&metric)),
        format!("- {} {}", super::lab(labels, "coverage_unverified", "Unverified assumptions"), pystr(&unverified)),
    ]
}

// ---- historical knowledge ----------------------------------------------------------------

/// `_metrics_from_mapping(src)`.
pub(crate) fn metrics_from_mapping(src: &Value) -> Value {
    let mut out = new_obj();
    for key in spec_strs("historical_metric_keys") {
        match src.get(key) {
            None | Some(Value::Null) => continue,
            Some(v) => {
                if let Some(x) = py_float(v) {
                    set(&mut out, key, json!(x));
                }
            }
        }
    }
    out
}

/// `historical_knowledge_for_finding(finding, current=finding)` when none of
/// the user's own entries match
/// (the panel passes the finding itself as the current metrics; no baseline
/// history).
pub(crate) fn historical_knowledge_current(finding: &Value) -> Value {
    let mut hk = icase::historical_knowledge_for_finding(finding);
    if contains(&hk, "current") {
        let f = if finding.is_object() { finding.clone() } else { new_obj() };
        set(&mut hk, "current", metrics_from_mapping(&f));
    }
    hk
}

// ---- context summary ------------------------------------------------------------------------

/// `investigation_context_summary(payload)`.
pub fn investigation_context_summary(payload: Option<&Value>) -> String {
    let Some(payload) = payload.filter(|p| p.is_object() && truthy(p)) else { return String::new() };
    let case = obj_or_empty(payload, "investigation_case");
    let finding = obj_or_empty(payload, "finding");
    let mut parts: Vec<String> = Vec::new();
    let title = strip(&first_of(&[(&case, "goal"), (&finding, "title"), (&finding, "id")]).map(pystr).unwrap_or_default()).to_string();
    if !title.is_empty() {
        parts.push(format!("Focus: {title}"));
    }
    let jump_tokens = |src: Option<&Value>, out: &mut Vec<String>| {
        for ev in py_list(src) {
            if !ev.is_object() || !has(&ev, "time") {
                continue;
            }
            let token = strip(&get_pystr(&ev, "time")).to_string();
            if token.is_empty() {
                continue;
            }
            let label = {
                let l = strip(&s_or(&ev, &["label"], "event")).to_string();
                if l.is_empty() { "event".to_string() } else { l }
            };
            out.push(format!("{label} jump:{token}"));
            if out.len() >= 4 {
                break;
            }
        }
    };
    let mut jumps: Vec<String> = Vec::new();
    jump_tokens(truthy_get(&finding, "evidence"), &mut jumps);
    if jumps.is_empty() {
        jump_tokens(truthy_get(payload, "evidence"), &mut jumps);
    }
    if !jumps.is_empty() {
        parts.push(format!("Evidence: {}", jumps.join("; ")));
    }
    let chain = strip(&s(payload, "evidence_chain")).to_string();
    if !chain.is_empty() {
        parts.push(format!("Chain: {}", head(&chain, 180)));
    }
    if let Some(q) = get_obj(payload, "evidence_quality") {
        let band = strip(&s(q, "band")).to_string();
        if !band.is_empty() {
            parts.push(format!("Evidence quality: {band}"));
        }
    }
    let hyps = truthy_get(&case, "hypotheses").or_else(|| truthy_get(payload, "hypotheses"));
    for hyp in py_list(hyps) {
        if !hyp.is_object() {
            continue;
        }
        let text = strip(&s_or(&hyp, &["hypothesis", "id"], "")).to_string();
        if text.is_empty() {
            continue;
        }
        let status = strip(&s(&hyp, "status")).to_string();
        let st = if status.is_empty() { String::new() } else { format!("{status}: ") };
        parts.push(format!("- {st}{text}"));
        if parts.len() >= 10 {
            break;
        }
    }
    let tools = truthy_get(&case, "tools_executed").or_else(|| truthy_get(payload, "tools_executed"));
    let labels: Vec<String> = py_list(tools).iter().map(|x| strip(&pystr(x)).to_string()).filter(|x| !x.is_empty()).collect();
    if !labels.is_empty() {
        parts.push(format!("Tools: {}", labels.iter().take(12).cloned().collect::<Vec<_>>().join(", ")));
    }
    strip(&parts.join("\n")).to_string()
}

