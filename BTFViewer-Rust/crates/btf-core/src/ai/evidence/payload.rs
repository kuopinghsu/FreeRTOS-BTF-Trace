//! `ai_investigation.py` payload side: `extract_evidence_panel_payload`,
//! `merge_evidence_panel_payload`, `refresh_evidence_panel_scores`,
//! `refresh_evidence_panel_next_steps`, `_normalize_evidence_item` and
//! `compute_evidence_score`.
use super::case::{
    build_investigation_case, compute_evidence_coverage, compute_next_steps, format_confidence_evolution,
    format_experiment_verdict, normalize_next_steps, record_tool_usage, seed_tool_usage, tool_names,
};
use super::pyv::*;
use crate::ai::investigation::case as icase;
use crate::ai::investigation::findings::{colon_kinds, untested_count};
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip};
use serde_json::{json, Value};

const PLANNER_TOOLS: [&str; 22] = [
    "plan_investigation",
    "suggest_scope",
    "detect_contradictions",
    "assess_evidence_sufficiency",
    "cluster_findings",
    "generate_fingerprint",
    "find_similar_investigations",
    "regression_localize",
    "build_causal_chain",
    "generate_experiment_plan",
    "record_experiment_outcome",
    "score_investigation",
    "analyze_temporal_causality",
    "build_task_dependency_graph",
    "decompose_response_time",
    "rank_root_causes",
    "investigation_memory",
    "cluster_incidents",
    "close_investigation",
    "analyze_distribution",
    "analyze_periodicity",
    "summarize_investigation_context",
];

const NEGATIVE_VERDICTS: [&str; 9] =
    ["inconclusive", "rejected", "refuted", "contradicted", "unverified", "fail", "failed", "not_verified", "unproven"];

/// `_failed_verdict(verification)`.
pub(crate) fn failed_verdict(verification: Option<&Value>) -> bool {
    verification
        .filter(|v| v.is_object())
        .is_some_and(|v| NEGATIVE_VERDICTS.contains(&lower(strip(&s(v, "verdict"))).as_str()))
}

/// `evidence_score_bar(score)`.
fn evidence_score_bar(score: i64) -> String {
    let pct = score.clamp(0, 100);
    let filled = ((10 * pct) as f64 / 100.0).round_ties_even().clamp(0.0, 10.0) as usize;
    format!("{}{} {pct}%", "█".repeat(filled), "░".repeat(10 - filled))
}

/// `compute_evidence_score(evidence, alternatives=, evidence_chain=, checks=)`
/// → `(score, breakdown, bar)`.
pub(crate) fn compute_evidence_score(
    evidence: Option<&Value>,
    alternatives: Option<&Value>,
    evidence_chain: &str,
    checks: Option<&Value>,
) -> (i64, Vec<Value>, String) {
    let ev = dicts(evidence.filter(|v| truthy(v)));
    let alts = dicts(alternatives.filter(|v| truthy(v)));
    let chain_text = strip(evidence_chain);
    let mut breakdown: Vec<Value> = Vec::new();
    let mut score: i64 = 0;
    if ev.iter().any(|e| has(e, "time")) {
        score += 40;
        breakdown.push(json!({"label": "Direct evidence times (jump:TIME)", "delta": 40}));
    }
    if colon_kinds(&ev).len() >= 2 || !chain_text.is_empty() {
        score += 25;
        breakdown.push(json!({"label": "Timeline correlation", "delta": 25}));
    }
    if icase::has_supporting_checks(&py_list(checks)) {
        score += 15;
        breakdown.push(json!({"label": "Metric correlation", "delta": 15}));
    }
    let untested = untested_count(&alts);
    if untested > 0 {
        let penalty = (5 * untested as i64).min(15);
        score -= penalty;
        breakdown.push(json!({"label": format!("{untested} alternative(s) untested"), "delta": -penalty}));
    }
    if ev.is_empty() && chain_text.is_empty() {
        score -= 10;
        breakdown.push(json!({"label": "Missing direct evidence", "delta": -10}));
    }
    let score = score.clamp(0, 100);
    (score, breakdown, evidence_score_bar(score))
}

/// `compute_evidence_quality(score=, breakdown=, evidence=, alternatives=,
/// checks=, evidence_chain=)` over payload values.
fn quality_of(score: i64, breakdown: &[Value], evidence: Option<&Value>, alternatives: Option<&Value>, checks: Option<&Value>, chain: &str) -> Value {
    icase::compute_evidence_quality(
        score,
        breakdown,
        &py_list(evidence),
        &py_list(alternatives),
        &py_list(checks),
        chain,
    )
}

/// `_normalize_evidence_item(ev, default_task=, label=)`.
pub(crate) fn normalize_evidence_item(ev: &Value, default_task: &str, label: Option<&str>) -> Option<Value> {
    if !ev.is_object() {
        return None;
    }
    let out_label = match label {
        Some(l) => strip(l).to_string(),
        None => strip(&s_or(ev, &["label", "text"], "evidence")).to_string(),
    };
    let out_label = if out_label.is_empty() { "evidence".to_string() } else { out_label };
    let task = strip(&match truthy_get(ev, "task") {
        Some(v) => pystr(v),
        None => default_task.to_string(),
    })
    .to_string();
    let core = strip(&s(ev, "core")).to_string();
    let time = raw(ev, "time");
    let mut start = raw(ev, "start");
    let mut stop = raw(ev, "stop");
    let duration = if contains(ev, "duration") { raw(ev, "duration") } else { raw(ev, "gap") };
    if start.is_null() && !time.is_null() {
        start = time.clone();
    }
    if stop.is_null() && !start.is_null() && !duration.is_null() {
        stop = match (py_float(&start), py_float(&duration)) {
            (Some(a), Some(b)) => json!(a + b),
            _ => Value::Null,
        };
    }
    let mut item = obj(vec![("label", json!(out_label)), ("time", time)]);
    if !task.is_empty() {
        set(&mut item, "task", json!(task));
    }
    if !core.is_empty() {
        set(&mut item, "core", json!(core));
    }
    if !start.is_null() {
        set(&mut item, "start", start);
    }
    if !stop.is_null() {
        set(&mut item, "stop", stop);
    }
    if !duration.is_null() {
        set(&mut item, "duration", duration);
    }
    Some(item)
}

/// `[x for x in seq]` where `seq` is `data.get(k) or []` (a list; other
/// iterables yield no dicts).
fn arr(data: &Value, k: &str) -> Vec<Value> {
    match data.get(k) {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    }
}

const RESULT_KEYS: [&str; 12] = [
    "finding",
    "hypotheses",
    "alternatives",
    "evidence_chain",
    "events",
    "path",
    "checks",
    "confidence",
    "task",
    "correlation",
    "root_cause_chain",
    "historical_knowledge",
];

/// The tool result as later readers see it once
/// `extract_evidence_panel_payload` has run: when `result["data"]` is a dict
/// it was updated in place with the top-level keys it lacked.
pub(crate) fn result_after_extract(result: &Value) -> Value {
    let mut out = result.clone();
    if !result.get("data").map_or(false, Value::is_object) {
        return out;
    }
    let mut data = raw(result, "data");
    for key in RESULT_KEYS {
        if !contains(&data, key) && contains(result, key) {
            set(&mut data, key, raw(result, key));
        }
    }
    set(&mut out, "data", data);
    out
}

/// `extract_evidence_panel_payload(tool_name, result)`.
pub(crate) fn extract_evidence_panel_payload(tool_name: &str, result: &Value) -> Option<Value> {
    if !result.is_object() || !result.get("ok").map_or(false, truthy) {
        return None;
    }
    let mut data = obj_or_empty(result, "data");
    for key in RESULT_KEYS {
        if !contains(&data, key) && contains(result, key) {
            set(&mut data, key, raw(result, key));
        }
    }
    let name = tool_name;
    let mut payload = new_obj();
    let dget = |k: &str| data.get(k).map_or(false, truthy);

    if name == "investigate" || dget("finding") || dget("hypotheses") {
        let finding = obj_or_empty(&data, "finding");
        set(&mut payload, "conclusion", json!(first_of(&[(&finding, "title"), (&data, "conclusion")]).map(pystr).unwrap_or_default()));
        set(&mut payload, "subtitle", json!(s(&finding, "text")));
        let focus_task = strip(&first_of(&[(&finding, "task"), (&data, "task")]).map(pystr).unwrap_or_default()).to_string();
        let ev_items: Vec<Value> =
            arr(&finding, "evidence").iter().filter_map(|ev| normalize_evidence_item(ev, &focus_task, None)).collect();
        if !ev_items.is_empty() {
            set(&mut payload, "evidence", Value::Array(ev_items));
        }
        if dget("evidence_chain") {
            set(&mut payload, "evidence_chain", json!(s(&data, "evidence_chain")));
        }
        set(&mut payload, "alternatives", Value::Array(py_list(data.get("alternatives"))));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
        if dget("hypotheses") {
            set(&mut payload, "hypotheses", Value::Array(py_list(data.get("hypotheses"))));
        }
        if dget("root_cause_chain") {
            set(&mut payload, "root_cause_chain", Value::Array(py_list(data.get("root_cause_chain"))));
        }
        for extra in [
            "evidence_quality",
            "evidence_coverage",
            "evidence_graph",
            "falsification",
            "investigation_case",
            "confidence_history",
            "historical_knowledge",
        ] {
            if dget(extra) {
                set(&mut payload, extra, raw(&data, extra));
            }
        }
        if dget("explanation") && !t(&payload, "subtitle") {
            set(&mut payload, "subtitle", json!(s(&data, "explanation")));
        }
    } else if name == "find_critical_path" || dget("path") {
        let task = s(&data, "task");
        set(&mut payload, "conclusion", json!(if task.is_empty() { "Critical path".to_string() } else { format!("Critical path: {task}") }));
        let ev: Vec<Value> = arr(&data, "path")
            .iter()
            .filter(|p| p.is_object())
            .filter_map(|p| normalize_evidence_item(p, &task, Some(&s(p, "detail"))))
            .collect();
        set(&mut payload, "evidence", Value::Array(ev));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
        if dget("mermaid") {
            set(&mut payload, "graph_mermaid", json!(s(&data, "mermaid")));
        }
    } else if name == "correlate_events" || dget("events") {
        let task = s(&data, "task");
        set(&mut payload, "conclusion", json!(if task.is_empty() { "Correlated events".to_string() } else { format!("Correlated events: {task}") }));
        let ev: Vec<Value> = arr(&data, "events")
            .iter()
            .take(15)
            .filter(|e| e.is_object())
            .filter_map(|e| {
                let label = format!("{}: {}", get_pystr(e, "kind"), get_pystr(e, "detail"));
                normalize_evidence_item(e, &task, Some(&label))
            })
            .collect();
        set(&mut payload, "evidence", Value::Array(ev));
        let corr = raw(&data, "correlation");
        set(&mut payload, "confidence", json!(if corr.is_null() { "Medium".to_string() } else { format!("Correlation {}", pystr(&corr)) }));
    } else if name == "search_timeline" || data.get("times").map_or(false, |v| !v.is_null()) {
        let src = first_of(&[(&data, "times"), (result, "times")]).cloned();
        let times: Vec<f64> = py_list(src.as_ref()).iter().filter_map(py_float).collect();
        let query = strip(&first_of(&[(&data, "query"), (result, "query")]).map(pystr).unwrap_or_default()).to_string();
        let conclusion = match first_of(&[(result, "message"), (&data, "message")]) {
            Some(m) => pystr(m),
            None => {
                if times.is_empty() {
                    "No timeline hits".to_string()
                } else {
                    format!("{} timeline hit(s)", times.len())
                }
            }
        };
        set(&mut payload, "conclusion", json!(conclusion));
        let focus_task = strip(&s(&data, "task")).to_string();
        let ev: Vec<Value> = times
            .iter()
            .take(20)
            .map(|tv| {
                let mut item = obj(vec![
                    ("label", json!(if query.is_empty() { "timeline hit".to_string() } else { format!("timeline: {query}") })),
                    ("time", if tv.is_finite() && tv.fract() == 0.0 { icase_int(*tv) } else { json!(tv) }),
                ]);
                if !focus_task.is_empty() {
                    set(&mut item, "task", json!(focus_task));
                }
                item
            })
            .collect();
        set(&mut payload, "evidence", Value::Array(ev));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
    } else if name == "detect_priority_inversion" || data.get("inversions").map_or(false, |v| !v.is_null()) {
        let inversions = dicts(data.get("inversions"));
        let task = s(&data, "task");
        let conclusion = match first_of(&[(result, "message"), (&data, "message")]) {
            Some(m) => pystr(m),
            None => {
                if inversions.is_empty() {
                    "No priority inversion suspects".to_string()
                } else {
                    format!("{} priority inversion(s)", inversions.len())
                }
            }
        };
        set(&mut payload, "conclusion", json!(conclusion));
        let mut ev: Vec<Value> = Vec::new();
        for inv in inversions.iter().take(15) {
            let pattern = {
                let p = strip(&s(inv, "pattern")).to_string();
                if p.is_empty() { "L/M/H inversion".to_string() } else { p }
            };
            let mut label = format!("priority: {pattern}");
            if t(inv, "low") {
                label.push_str(&format!(" low={}", get_pystr(inv, "low")));
            }
            if t(inv, "medium") {
                label.push_str(&format!(" med={}", get_pystr(inv, "medium")));
            }
            if t(inv, "high") {
                label.push_str(&format!(" high={}", get_pystr(inv, "high")));
            }
            let time = raw(inv, "time");
            let dur = raw(inv, "duration");
            let stop = if !time.is_null() && !dur.is_null() {
                let a = if truthy(&time) { time.clone() } else { json!(0) };
                let b = if truthy(&dur) { dur.clone() } else { json!(0) };
                py_add(&a, &b)
            } else {
                time.clone()
            };
            let inv_task = if t(inv, "task") { raw(inv, "task") } else { json!(task) };
            let core = if t(inv, "core") { raw(inv, "core") } else { json!("") };
            let item = obj(vec![
                ("label", json!(label)),
                ("time", time.clone()),
                ("start", time.clone()),
                ("stop", stop),
                ("duration", dur),
                ("task", inv_task),
                ("core", core),
            ]);
            if let Some(it) = normalize_evidence_item(&item, &task, None) {
                ev.push(it);
            }
        }
        set(&mut payload, "evidence", Value::Array(ev));
        if !inversions.is_empty() {
            let suffix = if task.is_empty() { String::new() } else { format!(" involving {task}") };
            set(&mut payload, "evidence_chain", json!(format!("{} priority-inversion episode(s){suffix}", inversions.len())));
        }
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
    } else if name == "verify_claim" || name == "challenge_conclusion" {
        // Structured verification is authoritative: a negative verdict goes into
        // payload["validation"], so it cannot be displayed as Confirmed.
        let text = |keys: &[&str]| s_or(&data, keys, "");
        let mut verdict = lower(strip(&text(&["verdict", "status"])));
        if verdict.is_empty() && name == "verify_claim" {
            verdict = lower(strip(&s(result, "message")));
            if verdict.is_empty() {
                verdict = "inconclusive".into();
            }
        }
        let checks: Vec<Value> = py_list(data.get("checks")).into_iter().filter(Value::is_object).collect();
        let mut misses = checks.iter().filter(|c| c.get("ok") == Some(&Value::Bool(false)));
        let mut reason = text(&["reason", "detail", "summary"]);
        if reason.is_empty() {
            // A contradiction, the last check, is what rejects a claim.
            let miss = if verdict == "rejected" { misses.last() } else { misses.next() };
            reason = miss.map(|c| s(c, "detail")).unwrap_or_default();
        }
        let reason = strip(&reason).to_string();
        let claim = strip(&text(&["claim"])).to_string();
        let conclusion = if !claim.is_empty() && !verdict.is_empty() {
            let first = verdict.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            let rest: String = verdict.chars().skip(1).collect();
            format!("{first}{rest}: {claim}")
        } else {
            match first_of(&[(result, "message"), (&data, "message")]) {
                Some(m) => pystr(m),
                None if reason.is_empty() => name.to_string(),
                None => reason.clone(),
            }
        };
        set(&mut payload, "conclusion", json!(conclusion));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
        if !checks.is_empty() {
            let rows = checks.iter().map(|c| {
                let label = if c.get("check") == Some(&json!("contradiction")) {
                    "agrees with findings".to_string()
                } else {
                    s_or(c, &["label", "check"], "check").replace('_', " ")
                };
                let status = s_or(c, &["status"], if t(c, "ok") { "Observed" } else { "Not observed" });
                json!({"label": label, "status": status, "detail": s(c, "detail")})
            });
            set(&mut payload, "checks", Value::Array(rows.collect()));
        }
        if !verdict.is_empty() {
            let verification = json!({"tool": name, "verdict": verdict, "reason": reason});
            let validation = if failed_verdict(Some(&verification)) {
                let detail = if reason.is_empty() { format!("{name} was {verdict}") } else { reason };
                json!({"ok": false, "unverified": 1, "issues": [{"kind": "verification", "detail": detail}]})
            } else {
                // Replaces what an earlier check of another claim said.
                json!({"ok": true, "unverified": 0, "issues": []})
            };
            set(&mut payload, "verification", verification);
            set(&mut payload, "validation", validation);
        }
    } else if name == "compare_performance" || dget("checks") {
        // Without a regression this is the first check that passed.
        let conclusion = match get_obj(&data, "primary_regression") {
            Some(p) if s(p, "status") == "fail" => s_or(p, &["label"], "Performance comparison"),
            _ => "Performance comparison".to_string(),
        };
        set(&mut payload, "conclusion", json!(conclusion));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
        set(&mut payload, "checks", Value::Array(py_list(data.get("checks"))));
    } else if name == "interpret_query" || dget("interpreted_question") {
        let conclusion = s(&data, "interpreted_question");
        set(&mut payload, "conclusion", json!(conclusion));
        let scopes: Vec<String> = py_list(data.get("scope")).iter().filter(|x| truthy(x)).map(pystr).collect();
        let mode = s_or(&data, &["mode", "kind"], "");
        if !scopes.is_empty() {
            let sub = if mode.is_empty() { scopes.join(", ") } else { format!("{mode}: {}", scopes.join(", ")) };
            set(&mut payload, "subtitle", json!(sub));
        } else if !mode.is_empty() {
            set(&mut payload, "subtitle", json!(mode));
        }
        set(&mut payload, "confidence", json!("Medium"));
        let kind = if dget("kind") { raw(&data, "kind") } else { json!(mode) };
        set(
            &mut payload,
            "interpreted",
            obj(vec![
                ("interpreted_question", json!(conclusion)),
                ("kind", kind),
                ("mode", json!(mode)),
                ("scope", json!(scopes)),
                ("finding_id", json!(s(&data, "finding_id"))),
                ("task", json!(s(&data, "task"))),
            ]),
        );
    } else if name == "validate_experiment"
        || is_one_of(data.get("result"), &["VALIDATED", "PARTIALLY VALIDATED", "DISPROVED", "INCONCLUSIVE"])
    {
        let result_label = s_or(&data, &["result"], "INCONCLUSIVE");
        set(&mut payload, "conclusion", json!(result_label));
        set(
            &mut payload,
            "experiment",
            obj(vec![
                ("result", json!(result_label)),
                ("verdict", json!(format_experiment_verdict(&json!(result_label)))),
                ("rows", Value::Array(py_list(data.get("rows")))),
            ]),
        );
        let checks: Vec<Value> = arr(&data, "rows")
            .iter()
            .filter(|r| r.is_object())
            .map(|row| {
                json!({
                    "label": s_or(row, &["metric"], "metric"),
                    "status": s(row, "status"),
                    "detail": format!("expected {} actual {}", get_pystr(row, "expected"), get_pystr(row, "actual")),
                })
            })
            .collect();
        set(&mut payload, "checks", Value::Array(checks));
        let conf = match result_label.as_str() {
            "VALIDATED" => "High",
            "DISPROVED" => "Low",
            _ => "Medium",
        };
        set(&mut payload, "confidence", json!(conf));
    } else if PLANNER_TOOLS.contains(&name) || dget("steps") || dget("verdict") || dget("pattern") {
        let conclusion = match first_of(&[(result, "message"), (&data, "message")]) {
            Some(m) => pystr(m),
            None => name.to_string(),
        };
        set(&mut payload, "conclusion", json!(conclusion));
        set(&mut payload, "confidence", json!(s_or(&data, &["confidence"], "Medium")));
        if dget("mermaid") {
            set(&mut payload, "evidence_chain", json!(s(&data, "mermaid")));
        }
    }

    if let Some(Value::Array(steps)) = data.get("steps") {
        if let Some(first) = steps.first().filter(|f| f.is_object()) {
            if contains(first, "prompt") || contains(first, "kind") {
                let limit = if dget("limit") { raw(&data, "limit") } else { json!(3) };
                let ns = normalize_next_steps(data.get("steps"), Some(&limit));
                set(&mut payload, "next_steps", Value::Array(ns));
                let stop = strip(&s(&data, "stop_reason")).to_string();
                set(&mut payload, "stop_reason", if stop.is_empty() { Value::Null } else { json!(stop) });
                pop(&mut payload, "conclusion");
            }
        }
    }

    let next_set = payload.get("next_steps").map_or(false, |v| !v.is_null());
    if !(t(&payload, "conclusion")
        || t(&payload, "evidence")
        || t(&payload, "evidence_chain")
        || t(&payload, "alternatives")
        || t(&payload, "checks")
        || next_set
        || t(&payload, "stop_reason"))
    {
        return None;
    }
    let chain = s(&payload, "evidence_chain");
    let (score, breakdown, bar) =
        compute_evidence_score(payload.get("evidence"), payload.get("alternatives"), &chain, payload.get("checks"));
    set(&mut payload, "evidence_score", json!(score));
    set(&mut payload, "evidence_score_breakdown", json!(breakdown));
    set(&mut payload, "evidence_score_bar", json!(bar));
    let quality = quality_of(score, &breakdown, payload.get("evidence"), payload.get("alternatives"), payload.get("checks"), &chain);
    let qbar = raw(&quality, "bar");
    set(&mut payload, "evidence_quality", quality);
    set(&mut payload, "evidence_quality_bar", qbar);
    let finding = match get_obj(&data, "finding") {
        Some(f) => Some(f.clone()),
        None => {
            if t(&payload, "conclusion") {
                Some(obj(vec![
                    ("title", raw(&payload, "conclusion")),
                    ("text", if t(&payload, "subtitle") { raw(&payload, "subtitle") } else { json!("") }),
                    ("evidence", if t(&payload, "evidence") { raw(&payload, "evidence") } else { json!([]) }),
                ]))
            } else {
                None
            }
        }
    };
    let or_list = |v: &Value, k: &str| if t(v, k) { raw(v, k) } else { json!([]) };
    // Only what ran: the tools that the result suggests are still to do.
    let mut ran = py_list(data.get("tools_executed").filter(|v| truthy(v)));
    ran.retain(|t| t.as_str() != Some(name));
    let usage = record_tool_usage(Some(&seed_tool_usage(&tool_names(&ran))), name, result);
    ran.push(json!(name));
    let ctx = obj(vec![
        ("finding", finding.filter(|f| truthy(f)).unwrap_or_else(new_obj)),
        ("hypotheses", or_list(&payload, "hypotheses")),
        ("alternatives", or_list(&payload, "alternatives")),
        ("evidence", or_list(&payload, "evidence")),
        ("root_cause_chain", or_list(&payload, "root_cause_chain")),
        ("plan", raw(&data, "plan")),
        ("suggested_tools", or_list(&data, "suggested_tools")),
        ("checks", or_list(&payload, "checks")),
        ("evidence_score", json!(score)),
        ("evidence_score_breakdown", json!(breakdown)),
        ("evidence_chain", if t(&payload, "evidence_chain") { raw(&payload, "evidence_chain") } else { json!("") }),
        ("message", if t(&payload, "conclusion") { raw(&payload, "conclusion") } else { json!("") }),
        ("tool_usage", usage),
    ]);
    let case = build_investigation_case(&ctx, score, &breakdown, Some(&Value::Array(ran)));
    let coverage = first_of(&[(&case, "evidence_coverage"), (&case, "coverage")]).cloned().unwrap_or_else(|| raw(&case, "coverage"));
    let falsify = first_of(&[(&case, "falsification"), (&case, "falsify")]).cloned().unwrap_or_else(|| raw(&case, "falsify"));
    let graph = first_of(&[(&case, "evidence_graph")]).cloned().unwrap_or_else(new_obj);
    let mermaid = match first_of(&[(&payload, "graph_mermaid"), (&case, "graph_mermaid")]) {
        Some(m) => m.clone(),
        None => json!(icase::evidence_graph_mermaid(&py_list(graph.get("nodes")), &py_list(graph.get("edges")))),
    };
    let hyps_managed = if name == "manage_hypotheses" && t(&payload, "hypotheses") {
        // Already complete; the case would rate them by this call's evidence only.
        raw(&payload, "hypotheses")
    } else {
        raw(&case, "hypotheses")
    };
    let reasons = if t(&case, "tool_reasons") { raw(&case, "tool_reasons") } else { json!([]) };
    let evo = format_confidence_evolution(case.get("confidence_history"));
    set(&mut payload, "investigation_case", case);
    set(&mut payload, "coverage", coverage);
    set(&mut payload, "falsify", falsify);
    set(&mut payload, "graph_mermaid", mermaid);
    set(&mut payload, "hypotheses_managed", hyps_managed);
    set(&mut payload, "tool_reasons", reasons);
    set(&mut payload, "confidence_evolution", json!(evo));
    if let Some(hk) = first_of(&[(&data, "historical_knowledge"), (&payload, "historical_knowledge")]).cloned() {
        set(&mut payload, "historical_knowledge", hk);
    }
    Some(payload)
}

/// An integral float as the JSON int Python's `int(t)` gives.
fn icase_int(x: f64) -> Value {
    if x.abs() < 9.2e18 {
        json!(x as i64)
    } else if x > 0.0 && x < 1.8e19 {
        json!(x as u64)
    } else {
        json!(x)
    }
}

/// `_evidence_items_have_times(evidence)`.
fn evidence_items_have_times(ev: Option<&Value>) -> bool {
    match ev {
        Some(Value::Array(a)) => a.iter().any(|e| e.is_object() && has(e, "time")),
        _ => false,
    }
}

/// `_claims_for_coverage(payload)`.
fn claims_for_coverage(payload: &Value) -> Option<Vec<Value>> {
    if let Some(Value::Array(a)) = payload.get("claims") {
        if !a.is_empty() {
            return Some(a.iter().filter(|c| c.is_object()).cloned().collect());
        }
    }
    if let Some(v) = get_obj(payload, "validation") {
        if let Some(Value::Array(a)) = v.get("claims") {
            if !a.is_empty() {
                return Some(a.iter().filter(|c| c.is_object()).cloned().collect());
            }
        }
    }
    None
}

/// `refresh_evidence_panel_scores(payload)`.
pub(crate) fn refresh_evidence_panel_scores(payload: &Value) -> Value {
    let mut out = if payload.is_object() { payload.clone() } else { new_obj() };
    let chain = s(&out, "evidence_chain");
    let (score, breakdown, bar) = compute_evidence_score(out.get("evidence"), out.get("alternatives"), &chain, out.get("checks"));
    set(&mut out, "evidence_score", json!(score));
    set(&mut out, "evidence_score_breakdown", json!(breakdown));
    set(&mut out, "evidence_score_bar", json!(bar));
    let quality = quality_of(score, &breakdown, out.get("evidence"), out.get("alternatives"), out.get("checks"), &chain);
    let qbar = raw(&quality, "bar");
    set(&mut out, "evidence_quality", quality);
    set(&mut out, "evidence_quality_bar", qbar);
    let claims = claims_for_coverage(&out);
    let coverage = compute_evidence_coverage(claims.as_deref(), out.get("evidence").filter(|v| truthy(v)));
    set(&mut out, "coverage", coverage.clone());
    set(&mut out, "evidence_coverage", coverage.clone());
    if let Some(case) = get_obj(&out, "investigation_case").cloned() {
        let mut case = case;
        set(&mut case, "evidence_coverage", coverage.clone());
        set(&mut case, "coverage", coverage);
        set(&mut out, "investigation_case", case);
    }
    out
}

/// `refresh_evidence_panel_next_steps(payload, loaded_tab_count=, findings=)`.
pub(crate) fn refresh_evidence_panel_next_steps(payload: &mut Value, loaded_tab_count: i64, findings: Option<&Value>) {
    if !payload.is_object() {
        return;
    }
    let f = match findings {
        Some(f) => Some(f.clone()),
        None => payload.get("analysis_findings").cloned(),
    };
    let (steps, stop) = compute_next_steps(payload, None, loaded_tab_count, f.as_ref());
    set(payload, "next_steps", Value::Array(steps));
    set(payload, "stop_reason", stop);
}

/// `_attach_next_steps(payload)`.
fn attach_next_steps(mut payload: Value) -> Value {
    if !contains(&payload, "next_steps") {
        refresh_evidence_panel_next_steps(&mut payload, 1, None);
    }
    payload
}

/// `merge_evidence_panel_payload(prev, new)`.
pub(crate) fn merge_evidence_panel_payload(prev: &Value, new: &Value) -> Value {
    if !new.is_object() || !truthy(new) {
        return if prev.is_object() && truthy(prev) { prev.clone() } else { new.clone() };
    }
    if !prev.is_object() || !truthy(prev) {
        return attach_next_steps(refresh_evidence_panel_scores(new));
    }
    let mut out = new.clone();
    if !evidence_items_have_times(out.get("evidence")) && evidence_items_have_times(prev.get("evidence")) {
        set(&mut out, "evidence", Value::Array(py_list(prev.get("evidence"))));
        if t(prev, "trace_time_unit") {
            set(&mut out, "trace_time_unit", raw(prev, "trace_time_unit"));
        }
        // The verdict on this evidence stays with it.
        if t(prev, "verification") && !t(&out, "verification") {
            set(&mut out, "verification", raw(prev, "verification"));
        }
    }
    if strip(&s(&out, "evidence_chain")).is_empty() && !strip(&s(prev, "evidence_chain")).is_empty() {
        set(&mut out, "evidence_chain", raw(prev, "evidence_chain"));
    }
    if !t(&out, "checks") && t(prev, "checks") {
        set(&mut out, "checks", Value::Array(py_list(prev.get("checks"))));
    }
    for key in [
        "alternatives",
        "hypotheses",
        "hypotheses_managed",
        "root_cause_chain",
        "finding",
        "subtitle",
        "conclusion",
        "confidence",
        "coverage",
        "evidence_coverage",
        "evidence_quality",
        "falsification",
        "investigation_case",
        "graph_mermaid",
        "tool_usage",
        "prose_nextsteps",
    ] {
        if !t(&out, key) && t(prev, key) {
            set(&mut out, key, raw(prev, key));
        }
    }
    if contains(new, "next_steps") {
        set(&mut out, "next_steps", raw(new, "next_steps"));
        if contains(new, "stop_reason") {
            set(&mut out, "stop_reason", raw(new, "stop_reason"));
        }
    } else {
        let f = out.get("analysis_findings").cloned();
        let (steps, stop) = compute_next_steps(&out, None, 1, f.as_ref());
        set(&mut out, "next_steps", Value::Array(steps));
        set(&mut out, "stop_reason", stop);
    }
    attach_next_steps(refresh_evidence_panel_scores(&out))
}
