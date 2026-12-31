//! `ai_investigation.py`: finding ids, the evidence chain, `detect_anomalies`,
//! heuristic hypotheses / suggested tools / root-cause chain, the evidence
//! score and `build_investigate_context`.
use super::case;
use super::planner::tasks_in_finding_text;
use super::py::{dict_list, has, int_if_integral, obj, raw, str_or, truthy_get};
use crate::ai::evidence::pyv::pyrepr;
use crate::ai::pyjson::py_str;
use crate::compare::pyfmt::{lower, strip, take_chars, upper};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

const PLAN_STEPS: [(&str, &str); 7] = [
    ("findings", "Read Analysis Findings"),
    ("hypotheses", "Rank hypotheses"),
    ("metrics", "Query metrics / timeline"),
    ("narrow", "Narrow cursors / zoom"),
    ("related", "Inspect related tasks / sync"),
    ("validate", "Validate root cause"),
    ("recommend", "Recommend mitigation"),
];

static FINDING_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,47}$").unwrap());
static SLUG_SEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
static JUMP_IN_TEXT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)jump:([0-9]+(?:\.[0-9]+)?)").unwrap());
static BRACKETED_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(?:0[xX][0-9A-Fa-f]+|[0-9]+)\]$").unwrap());
static PROSE_TASK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[A-Za-z_][\p{L}\p{N}_.-]*\[[^\]]+\]").unwrap());

const ANOMALY_ID_BOOST: [&str; 11] = [
    "wcet_anomaly", "migration_burst_anomaly", "thrashing", "blocking", "priority_inversion", "deadlines",
    "missed_ticks", "tick_health", "irq_latency", "sync_bounce", "hot_pairs",
];

/// `default_investigation_plan(goal)`.
pub fn default_investigation_plan(goal: &str) -> Value {
    let g = if goal.is_empty() { "Investigate the main performance problem" } else { goal };
    let steps: Vec<Value> = PLAN_STEPS
        .iter()
        .map(|(id, label)| json!({"id": id, "label": label, "status": "pending"}))
        .collect();
    json!({"goal": strip(g), "steps": steps})
}

/// `_TOOL_STEP_MAP[name]`.
pub(crate) fn tool_steps(name: &str) -> &'static [&'static str] {
    match name {
        "investigate" => &["findings", "hypotheses"],
        "detect_anomalies" => &["findings"],
        "query_raw_metric" | "search_timeline" => &["metrics"],
        "correlate_events" | "trigger_compare" => &["metrics", "related"],
        "find_critical_path" | "compare_performance" | "check_budget" | "analyze_traces"
        | "regression_localize" | "decompose_response_time" => &["metrics", "validate"],
        "set_cursors" | "zoom_to_range" => &["narrow"],
        "highlight_task" | "open_corridor_inspector" | "open_statistics_section" => &["related"],
        "add_annotation" | "bookmark_finding" | "investigation_replay" | "detect_contradictions"
        | "assess_evidence_sufficiency" | "build_causal_chain" | "score_investigation"
        | "analyze_temporal_causality" | "build_task_dependency_graph" | "verify_claim"
        | "challenge_conclusion" | "summarize_investigation_context" => &["validate"],
        "optimize" | "what_if" | "optimize_experiment" | "generate_report" | "export_report"
        | "find_similar_investigations" | "generate_experiment_plan" | "investigation_memory" => &["recommend"],
        "regression_explain" | "validate_experiment" | "record_experiment_outcome" | "close_investigation" => {
            &["validate", "recommend"]
        }
        "explain_finding" | "plan_investigation" => &["findings", "hypotheses"],
        "interpret_query" | "cluster_findings" | "generate_fingerprint" | "cluster_incidents" => &["findings"],
        "manage_hypotheses" | "rank_root_causes" => &["hypotheses", "validate"],
        "suggest_scope" => &["findings", "narrow"],
        "analyze_distribution" | "analyze_periodicity" => &["metrics"],
        _ => &[],
    }
}

/// `mark_plan_steps_from_tools(plan, tool_names)` (mutates the plan's steps).
pub fn mark_plan_steps_from_tools(plan: &mut Value, tool_names: &[&str]) {
    let Some(steps) = plan.get_mut("steps").and_then(Value::as_array_mut) else { return };
    for name in tool_names {
        for sid in tool_steps(name) {
            for s in steps.iter_mut() {
                if s.get("id").map(py_str).as_deref() == Some(sid) {
                    s["status"] = json!("done");
                }
            }
        }
    }
    let mut activated = false;
    for s in steps.iter_mut() {
        if s.get("status").and_then(Value::as_str) == Some("done") {
            continue;
        }
        s["status"] = json!(if activated { "pending" } else { "active" });
        activated = true;
    }
}

/// `slug_finding_id(title, used)`.
fn slug_finding_id(title: &str, used: &mut HashSet<String>) -> String {
    let low = lower(title);
    let sub = SLUG_SEP_RE.replace_all(&low, "_");
    let trimmed = sub.trim_matches('_');
    let mut base = take_chars(if trimmed.is_empty() { "finding" } else { trimmed }, 40).to_string();
    if !FINDING_ID_RE.is_match(&base) {
        base = "finding".into();
    }
    let mut cand = base.clone();
    let mut n = 2;
    while used.contains(&cand) {
        cand = format!("{base}_{n}");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

/// `_promote_jump_times_from_text(item)`.
fn promote_jump_times_from_text(item: &mut Map<String, Value>) {
    let wrapped = Value::Object(std::mem::take(item));
    let mut evidence = dict_list(&wrapped, "evidence");
    if !evidence.iter().any(|e| has(e, "time")) {
        let blob = format!("{} {}", str_or(&wrapped, "title", ""), str_or(&wrapped, "text", ""));
        if let Some(m) = JUMP_IN_TEXT_RE.captures(&blob) {
            if let Ok(x) = m[1].parse::<f64>() {
                evidence.push(json!({"label": "finding text", "time": int_if_integral(x)}));
            }
        }
    }
    let Value::Object(m) = wrapped else { unreachable!() };
    *item = m;
    item.insert("evidence".into(), Value::Array(evidence));
}

/// `enrich_findings_with_ids(findings)`.
///
/// Python runs `dict(f or {})`: a non-dict finding is only valid when falsy
/// (it becomes `{}`); other non-dicts would raise there and are treated as
/// `{}` here.
pub fn enrich_findings_with_ids(findings: &[Value]) -> Vec<Value> {
    let mut used: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(findings.len());
    for f in findings {
        let mut item = match f {
            Value::Object(m) => m.clone(),
            _ => Map::new(),
        };
        let w = Value::Object(item.clone());
        let fid = strip(&str_or(&w, "id", "")).to_string();
        let fid = if fid.is_empty() || !FINDING_ID_RE.is_match(&fid) || used.contains(&fid) {
            slug_finding_id(&str_or(&w, "title", "finding"), &mut used)
        } else {
            used.insert(fid.clone());
            fid
        };
        item.insert("id".into(), json!(fid));
        promote_jump_times_from_text(&mut item);
        out.push(Value::Object(item));
    }
    out
}

/// `format_findings_evidence_chain(findings)`.
pub fn format_findings_evidence_chain(findings: &[Value]) -> String {
    let mut lines: Vec<String> = vec!["## Evidence".into(), String::new()];
    if findings.is_empty() {
        lines.push("_No findings in scope._".into());
        return lines.join("\n");
    }
    for f in findings {
        let sev = upper(&match f.get("severity") {
            None => "info".to_string(),
            Some(v) => py_str(v),
        });
        let fid = str_or(f, "id", "");
        let title = str_or(f, "title", "Finding");
        let text = str_or(f, "text", "");
        lines.push(format!("- **[{sev}] {title}** (`id={fid}`)"));
        lines.push(format!("  - {text}"));
        let evidence = match truthy_get(f, "evidence") {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        for ev in &evidence {
            if ev.is_object() {
                let label = {
                    let l = str_or(ev, "label", "");
                    if !l.is_empty() { l } else { str_or(ev, "text", "evidence") }
                };
                match ev.get("time") {
                    Some(t) if !t.is_null() => lines.push(format!("  - {label}: jump:{}", py_str(t))),
                    _ => lines.push(format!("  - {label}")),
                }
            } else {
                lines.push(format!("  - {}", py_str(ev)));
            }
        }
    }
    lines.join("\n")
}

/// `resolve_finding(findings, finding_id)` (by id, 1-based index, or title
/// substring).
pub fn resolve_finding(findings: &[Value], finding_id: &str) -> Option<Value> {
    let items = enrich_findings_with_ids(findings);
    let want = strip(finding_id);
    if want.is_empty() {
        for f in &items {
            if matches!(f.get("severity").and_then(Value::as_str), Some("warning" | "error")) {
                return Some(f.clone());
            }
        }
        return items.first().cloned();
    }
    let low = lower(want);
    for f in &items {
        if lower(&str_or(f, "id", "")) == low {
            return Some(f.clone());
        }
    }
    if want.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = want.parse::<i64>() {
            let idx = n - 1;
            if idx >= 0 && (idx as usize) < items.len() {
                return Some(items[idx as usize].clone());
            }
        }
    }
    for f in &items {
        if lower(&str_or(f, "title", "")).contains(&low) {
            return Some(f.clone());
        }
    }
    None
}

/// `_first_task_name(names)`: the first `Name[id]` that is not a core, else
/// the first of all.
fn first_task_name(mut names: Vec<String>) -> String {
    names.retain(|n| BRACKETED_ID_RE.is_match(n));
    let i = names.iter().position(|n| !lower(n).starts_with("core")).unwrap_or(0);
    names.into_iter().nth(i).unwrap_or_default()
}

/// `_guess_task_name(text)`: best-effort task token from finding text (e.g.
/// CS[28], Tmr Svc[3]).
pub fn guess_task_name(text: &str) -> String {
    first_task_name(tasks_in_finding_text(text))
}

/// `_guess_task_in_prose(text)`: task token of a sentence somebody wrote:
/// "First, pin CS[28]." names CS[28].
pub(crate) fn guess_task_in_prose(text: &str) -> String {
    first_task_name(PROSE_TASK_RE.find_iter(text).map(|m| m.as_str().to_string()).collect())
}

/// `_SEV_RANK.get(sev, 3)`.
fn sev_rank(sev: &str) -> i64 {
    match sev {
        "error" => 0,
        "warning" => 1,
        "info" => 2,
        _ => 3,
    }
}

/// `f.get("task") or _guess_task_name(str(f.get("text") or ""))`.
fn task_or_guess(f: &Value) -> Value {
    match truthy_get(f, "task") {
        Some(t) => t.clone(),
        None => json!(guess_task_name(&str_or(f, "text", ""))),
    }
}

/// `detect_anomalies(findings, limit=limit)` (the full context dict,
/// including `ok` / `message`).
pub fn detect_anomalies(findings: &[Value], limit: i64) -> Map<String, Value> {
    let limit = if limit == 0 { 10 } else { limit }.clamp(1, 40) as usize;
    let items = enrich_findings_with_ids(findings);
    let mut ranked: Vec<(i64, i64, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let sev = lower(&str_or(f, "severity", "info"));
            let fid = str_or(f, "id", "");
            let boost = if ANOMALY_ID_BOOST.contains(&fid.as_str()) { 0 } else { 1 };
            (sev_rank(&sev), boost, i)
        })
        .collect();
    ranked.sort();
    let mut anomalies: Vec<Value> = Vec::new();
    let (mut critical, mut warning, mut info) = (0i64, 0i64, 0i64);
    for (rank_i, &(_, _, i)) in ranked.iter().take(limit).enumerate() {
        let f = &items[i];
        let sev = lower(&str_or(f, "severity", "info"));
        let band = match sev.as_str() {
            "error" => "critical",
            "warning" => "warning",
            _ => "info",
        };
        match band {
            "critical" => critical += 1,
            "warning" => warning += 1,
            _ => info += 1,
        }
        let evidence = match truthy_get(f, "evidence") {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        anomalies.push(obj(vec![
            ("rank", json!(rank_i + 1)),
            ("band", json!(band)),
            ("severity", json!(sev)),
            ("id", raw(f, "id")),
            ("title", raw(f, "title")),
            ("text", raw(f, "text")),
            ("task", task_or_guess(f)),
            ("evidence", Value::Array(evidence)),
        ]));
    }
    let n = anomalies.len();
    let msg = format!(
        "{n} ranked anomal{} (critical={critical}, warning={warning}, info={info})",
        if n == 1 { "y" } else { "ies" }
    );
    let Value::Object(m) = obj(vec![
        ("ok", json!(true)),
        ("message", json!(msg)),
        ("anomalies", Value::Array(anomalies)),
        ("counts", json!({"critical": critical, "warning": warning, "info": info})),
        ("total_findings", json!(items.len())),
    ]) else {
        unreachable!()
    };
    m
}

/// `_hypotheses_for_finding(title, text)`.
pub fn hypotheses_for_finding(title: &str, text: &str) -> Vec<Value> {
    let blob = lower(&format!("{title} {text}"));
    let has = |k: &str| blob.contains(k);
    let mut hyps: Vec<Value> = Vec::new();
    let mut add = |h: &str, why: &str| hyps.push(json!({"hypothesis": h, "why": why}));
    if has("thrash") || has("migration") || has("bounc") {
        add("Core thrashing / lock bounce", "High migration or bounce metrics");
        add("Missing affinity pin", "Equal-priority fan-out across cores");
    }
    if has("block") || has("latency") || has("dispatch") {
        add("Off-CPU blocking / mutex wait", "Blocking gaps dominate latency");
        add("Preemption chain interference", "Higher-priority work stretches wait");
    }
    if has("inversion") || has("l/m/h") || has("inherit") {
        add("Priority inversion on shared mutex", "L/M/H geometry in findings");
    }
    if has("wcet") || has("cpu") || has("execution") || has("spike") {
        add("Long execution slices / max-slice spike", "Max vs typical execution diverge");
        add("Interrupt or critical-section stretch", "Unexplained Max growth");
    }
    if has("load") || has("imbalance") || has("balance") {
        add("Uneven core placement", "Load Balance Score / σ warning");
    }
    if has("tick") || has("missed") {
        add("Tick health / tickless idle gaps", "TICK CV or missed ticks");
    }
    if has("deadline") || has("budget") {
        add("Deadline or CPU-budget breach", "Configured thresholds exceeded");
    }
    if hyps.is_empty() {
        hyps.push(json!({"hypothesis": "Primary finding needs metric drill-down", "why": "No specialised heuristic match"}));
    }
    hyps
}

/// `_alternatives_from_hypotheses(hypotheses)`.
pub fn alternatives_from_hypotheses(hypotheses: &[Value]) -> Vec<Value> {
    let mut alts = Vec::new();
    for (i, h) in hypotheses.iter().enumerate() {
        if !h.is_object() {
            continue;
        }
        let hyp = strip(&str_or(h, "hypothesis", "")).to_string();
        if hyp.is_empty() {
            continue;
        }
        let why = strip(&str_or(h, "why", "")).to_string();
        let status = if i == 0 { "plausible" } else { "untested" };
        alts.push(json!({"hypothesis": hyp, "status": status, "why": why}));
    }
    alts
}

/// `_suggested_tools_for_finding(title, text, depth)`.
fn suggested_tools_for_finding(title: &str, text: &str, depth: i64) -> Vec<Value> {
    let blob = lower(&format!("{title} {text}"));
    let has = |k: &str| blob.contains(k);
    let task = guess_task_name(text);
    let mut tools: Vec<Value> = Vec::new();
    let mut add = |name: &str, arguments: Value, reason: &str| {
        tools.push(json!({"name": name, "arguments": arguments, "reason": reason}));
    };
    if !task.is_empty() {
        if has("block") || has("inversion") || has("latency") {
            add("query_raw_metric", json!({"task": task, "metric": "blocking"}), "Inspect off-CPU gaps");
            add("query_raw_metric", json!({"task": task, "metric": "priority_inheritance"}), "Check inherit episodes");
        }
        if has("wcet") || has("cpu") || has("execution") || has("spike") {
            add("query_raw_metric", json!({"task": task, "metric": "execution"}), "Inspect execution slices");
        }
        if has("migrat") || has("thrash") || has("bounc") {
            add("query_raw_metric", json!({"task": task, "metric": "migrations"}), "Inspect migrations");
            add("open_corridor_inspector", json!({}), "Open migration inspector");
        }
        add("highlight_task", json!({"task_name_or_id": task}), "Highlight victim task");
        add("search_timeline", json!({"query": task, "mode": "contains"}), "Locate task on timeline");
    } else {
        add("query_raw_metric", json!({"task": "*", "metric": "findings"}), "Re-read findings lines");
        add("search_timeline", json!({"query": "mutex", "mode": "sti"}), "Search sync activity");
    }
    if depth >= 2 {
        add("detect_anomalies", json!({"limit": 8}), "Rank Critical/Warning anomalies");
    }
    if !task.is_empty() && depth >= 2 {
        add("correlate_events", json!({"task": task}), "Cross-task event correlation");
    }
    if depth >= 3 {
        add("trigger_compare", json!({}), "Compare two open tabs if available");
        add("compare_performance", json!({}), "Structured A vs B performance deltas");
    }
    if depth >= 4 {
        add("generate_report", json!({"report_type": "root_cause"}), "Structured RCA report");
        add("export_report", json!({"format": "html"}), "Save diagnostic report");
    }
    tools.truncate((depth * 2).max(3) as usize);
    tools
}

/// `build_root_cause_chain(finding)`.
pub fn build_root_cause_chain(finding: &Value) -> Vec<Value> {
    if !crate::ai::truthy(finding) {
        return Vec::new();
    }
    let title = str_or(finding, "title", "");
    let text = str_or(finding, "text", "");
    let blob = lower(&format!("{title} {text}"));
    let has = |k: &str| blob.contains(k);
    let task = {
        let t = str_or(finding, "task", "");
        if t.is_empty() { guess_task_name(&text) } else { t }
    };
    let mut steps: Vec<Value> = Vec::new();
    let mut add = |label: String, detail: &str, kind: &str| {
        steps.push(json!({"kind": kind, "label": label, "detail": detail, "task": task}));
    };
    let head = if !title.is_empty() { title.clone() } else { str_or(finding, "id", "unknown") };
    add(format!("Finding: {head}"), take_chars(&text, 240), "finding");
    if !task.is_empty() {
        add(format!("Focus task {task}"), "Extracted from finding text", "task");
    }
    if has("block") || has("latency") || has("dispatch") {
        add("Off-CPU gap".into(), "Inspect Off-CPU Gap + STI wait", "step");
        add("Synchronization hold".into(), "Check mutex/semaphore owner", "step");
    }
    if has("inversion") || has("l/m/h") || has("inherit") {
        add("Priority relationship".into(), "L/M/H or inherit episode", "step");
        add("Likely priority inversion".into(), "High confidence if PI episodes align", "cause");
    }
    if has("migrat") || has("thrash") || has("bounc") {
        add("Core migration / thrash".into(), "Corridor + migration rate", "step");
        add("Likely affinity / lock bounce".into(), "", "cause");
    }
    if has("wcet") || has("spike") || has("execution") || has("cpu") {
        add("Execution / max-slice spike".into(), "Jump to Max slice", "step");
        add("Likely long critical section or preemption stretch".into(), "", "cause");
    }
    if has("deadline") || has("budget") {
        add("Deadline / budget breach".into(), "", "cause");
    }
    if has("tick") || has("missed") {
        add("Tick health / missed ticks".into(), "", "cause");
    }
    let any_cause = steps.iter().any(|s| s.get("kind").and_then(Value::as_str) == Some("cause"));
    let mut add2 = |label: &str, detail: &str, kind: &str| {
        steps.push(json!({"kind": kind, "label": label, "detail": detail, "task": task}));
    };
    if !any_cause {
        add2("Needs metric drill-down", "Call correlate_events / query_raw_metric", "cause");
    }
    add2("Verify on timeline", "set_cursors + zoom_to_range + highlight_task", "ui");
    steps
}

/// `str(e.get("label") or "")` kinds (`"kind: detail"` labels).
pub(crate) fn colon_kinds(ev: &[Value]) -> HashSet<String> {
    let mut kinds = HashSet::new();
    for e in ev {
        let label = str_or(e, "label", "");
        if let Some((head, _)) = label.split_once(':') {
            let kind = lower(strip(head));
            if !kind.is_empty() {
                kinds.insert(kind);
            }
        }
    }
    kinds
}

/// Alternatives whose status is untested / needs evidence / empty.
pub(crate) fn untested_count(alts: &[Value]) -> usize {
    alts.iter()
        .filter(|a| a.is_object())
        .filter(|a| {
            matches!(
                lower(&str_or(a, "status", "")).as_str(),
                "untested" | "need_evidence" | "needs_evidence" | ""
            )
        })
        .count()
}

/// `compute_evidence_score(...)` → `(score, breakdown)` (the other keys are
/// not read by `build_investigate_context`).
fn compute_evidence_score(evidence: &[Value], alternatives: &[Value], evidence_chain: &str) -> (i64, Vec<Value>) {
    let ev: Vec<Value> = evidence.iter().filter(|e| e.is_object()).cloned().collect();
    let chain_text = strip(evidence_chain);
    let mut breakdown: Vec<Value> = Vec::new();
    let mut score: i64 = 0;
    if ev.iter().any(|e| has(e, "time")) {
        score += 40;
        breakdown.push(json!({"label": "Direct evidence times (jump:TIME)", "delta": 40}));
    }
    let kinds = colon_kinds(&ev);
    if kinds.len() >= 2 || !chain_text.is_empty() {
        score += 25;
        breakdown.push(json!({"label": "Timeline correlation", "delta": 25}));
    }
    let untested = untested_count(alternatives);
    if untested > 0 {
        let penalty = (5 * untested as i64).min(15);
        score -= penalty;
        breakdown.push(json!({"label": format!("{untested} alternative(s) untested"), "delta": -penalty}));
    }
    if ev.is_empty() && chain_text.is_empty() {
        score -= 10;
        breakdown.push(json!({"label": "Missing direct evidence", "delta": -10}));
    }
    (score.clamp(0, 100), breakdown)
}

/// `build_investigate_context(findings, finding_id, depth=depth)` — the
/// full context dict (with `ok` / `message`).
pub fn build_investigate_context(findings: &[Value], finding_id: &str, depth: i64) -> Map<String, Value> {
    let depth = if depth == 0 { 2 } else { depth }.clamp(1, 5);
    let items = enrich_findings_with_ids(findings);
    let Some(focus) = resolve_finding(&items, finding_id) else {
        let known: Vec<Value> = items
            .iter()
            .map(|f| obj(vec![("id", raw(f, "id")), ("severity", raw(f, "severity")), ("title", raw(f, "title"))]))
            .collect();
        let message = if known.is_empty() {
            "No Analysis Findings in scope".to_string()
        } else {
            let ids: Vec<String> = known.iter().map(|f| py_str(&f["id"])).collect();
            format!("No finding matching {} (known: {})", pyrepr(&json!(strip(finding_id))), ids.join(", "))
        };
        let Value::Object(m) = obj(vec![
            ("ok", json!(false)),
            ("message", json!(message)),
            ("findings", Value::Array(known)),
            ("focus", Value::Null),
            ("hypotheses", json!([])),
            ("alternatives", json!([])),
            ("suggested_tools", json!([])),
            ("plan", default_investigation_plan("")),
            ("evidence_chain", json!(format_findings_evidence_chain(&[]))),
        ]) else {
            unreachable!()
        };
        return m;
    };
    let title = str_or(&focus, "title", "");
    let text = str_or(&focus, "text", "");
    let sev = str_or(&focus, "severity", "info");
    let hypotheses = hypotheses_for_finding(&title, &text);
    let alternatives = alternatives_from_hypotheses(&hypotheses);
    let suggested = suggested_tools_for_finding(&title, &text, depth);
    let focus_id = raw(&focus, "id");
    let related: Vec<Value> = items
        .iter()
        .filter(|f| raw(f, "id") != focus_id)
        .take(8)
        .map(|f| obj(vec![("id", raw(f, "id")), ("severity", raw(f, "severity")), ("title", raw(f, "title"))]))
        .collect();
    let mut plan = default_investigation_plan(&format!("Investigate: {title}"));
    mark_plan_steps_from_tools(&mut plan, &["investigate"]);
    let chain = build_root_cause_chain(&focus);
    let anomalies = detect_anomalies(&items, (depth + 2).max(3));
    let evidence = match truthy_get(&focus, "evidence") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let finding = obj(vec![
        ("id", raw(&focus, "id")),
        ("severity", json!(sev)),
        ("title", json!(title)),
        ("text", json!(text)),
        ("evidence", Value::Array(evidence.clone())),
        ("task", task_or_guess(&focus)),
    ]);
    let keep = (depth + 1).max(1) as usize;
    let alts_cut: Vec<Value> = alternatives.iter().take(keep).cloned().collect();
    let hyps_cut: Vec<Value> = hypotheses.iter().take(keep).cloned().collect();
    let hyps = case::enrich_hypotheses(&hyps_cut, &evidence, &alts_cut);
    let evidence_chain = format_findings_evidence_chain(std::slice::from_ref(&focus));
    let ranked: Vec<Value> = anomalies
        .get("anomalies")
        .and_then(Value::as_array)
        .map(|a| a.iter().take(depth.max(3) as usize).cloned().collect())
        .unwrap_or_default();
    let mut graph = Map::new();
    graph.insert("finding".into(), finding.clone());
    graph.insert("related_findings".into(), Value::Array(related));
    graph.insert("hypotheses".into(), Value::Array(hyps.clone()));
    graph.insert("alternatives".into(), Value::Array(alts_cut.clone()));
    graph.insert("suggested_tools".into(), Value::Array(suggested.clone()));
    graph.insert("depth".into(), json!(depth));
    graph.insert("evidence_chain".into(), json!(evidence_chain));
    graph.insert("root_cause_chain".into(), Value::Array(chain.clone()));
    graph.insert("ranked_anomalies".into(), Value::Array(ranked));
    graph.insert("plan".into(), plan);
    let (score, breakdown) = compute_evidence_score(&evidence, &alts_cut, &evidence_chain);
    graph.insert("evidence_score".into(), json!(score));
    graph.insert("evidence_score_breakdown".into(), Value::Array(breakdown.clone()));
    graph.insert(
        "evidence_quality".into(),
        case::compute_evidence_quality(score, &breakdown, &evidence, &alts_cut, &[], &evidence_chain),
    );
    graph.insert("evidence_coverage".into(), case::compute_evidence_coverage(&evidence));
    graph.insert("evidence_graph".into(), case::build_evidence_graph(Some(&finding), &evidence, &hyps, &chain));
    graph.insert("falsification".into(), case::falsification_checks(Some(&finding)));
    graph.insert("historical_knowledge".into(), case::historical_knowledge_for_finding(&finding));
    let inv_case = case::build_investigation_case(&graph, score, &breakdown);
    graph.insert("investigation_case".into(), inv_case);
    let msg = format!(
        "Investigation context for {} ({} hypotheses, {} suggested tools)",
        py_str(&focus_id),
        hypotheses.len(),
        suggested.len()
    );
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("message".into(), json!(msg));
    out.extend(graph);
    out
}
