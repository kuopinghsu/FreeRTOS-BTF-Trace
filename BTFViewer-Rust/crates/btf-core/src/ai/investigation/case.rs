//! `ai_case.py`: hypothesis enrichment, the evidence graph, Evidence
//! Quality / Coverage, falsification checks, historical knowledge and the
//! Investigation Case envelope.
use super::findings::{colon_kinds, untested_count};
use super::py::{float_str, has, int_of_float_str, obj, py_float, raw, str_or, truthy_get};
use crate::ai::pyjson::py_str;
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip, take_chars};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const HYPOTHESIS_STATUSES: [&str; 4] = ["supported", "possible", "rejected", "need_evidence"];

static MERMAID_STRIP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"["\[\]{}()|]"#).unwrap());
/// Python `\s` (Unicode whitespace plus U+001C..U+001F).
static WS_RUN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\x1c-\x1f]+").unwrap());

/// Python `round(x)` → int (half-to-even).
fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// `_mermaid_safe_label(text, limit)` (ai_case flavour, fallback "Node").
pub(crate) fn mermaid_safe_label(text: &str, limit: usize) -> String {
    let replaced = text.replace('\n', " ");
    let cleaned = MERMAID_STRIP_RE.replace_all(&replaced, "");
    let cleaned = WS_RUN_RE.replace_all(&cleaned, " ");
    let cleaned = strip(&cleaned);
    take_chars(if cleaned.is_empty() { "Node" } else { cleaned }, limit).to_string()
}

/// `mermaid_label_with_time(text, time)`.
pub(crate) fn mermaid_label_with_time(text: &str, time: Option<&Value>) -> String {
    let lab = strip(text);
    let mut lab = if lab.is_empty() { "Node".to_string() } else { lab.to_string() };
    let tok = match time.and_then(py_float) {
        Some(tn) if tn.is_finite() && tn.fract() == 0.0 => int_of_float_str(tn),
        Some(tn) => float_str(tn),
        None => String::new(),
    };
    if !tok.is_empty() && !lab.contains(&format!("jump:{tok}")) {
        lab = format!("{lab} jump:{tok}");
    }
    mermaid_safe_label(&lab, 96)
}

/// `enrich_hypotheses(hypotheses, evidence=, alternatives=)`.
pub fn enrich_hypotheses(hypotheses: &[Value], evidence: &[Value], alternatives: &[Value]) -> Vec<Value> {
    let ev: Vec<&Value> = evidence.iter().filter(|e| e.is_object()).collect();
    let timed = ev.iter().filter(|e| has(e, "time")).count() as i64;
    let mut kinds: Vec<String> = Vec::new();
    for e in &ev {
        let label = {
            let l = str_or(e, "label", "");
            if !l.is_empty() { l } else { str_or(e, "kind", "") }
        };
        let kind = match label.split_once(':') {
            Some((head, _)) => lower(strip(head)),
            None => lower(&label),
        };
        if !kind.is_empty() && !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let mut alt_status: HashMap<String, String> = HashMap::new();
    for a in alternatives.iter().filter(|a| a.is_object()) {
        alt_status.insert(lower(strip(&str_or(a, "hypothesis", ""))), lower(&str_or(a, "status", "")));
    }
    let mut out = Vec::new();
    for (i, h) in hypotheses.iter().enumerate() {
        if !h.is_object() {
            continue;
        }
        let hyp = strip(&str_or(h, "hypothesis", "")).to_string();
        if hyp.is_empty() {
            continue;
        }
        let why = strip(&str_or(h, "why", "")).to_string();
        let mut status = lower(strip(&str_or(h, "status", "")));
        let i = i as i64;
        if !HYPOTHESIS_STATUSES.contains(&status.as_str()) {
            let hl = lower(&hyp);
            let mapped = alt_status.get(&hl).map(String::as_str).unwrap_or("");
            status = if mapped == "rejected" {
                "rejected"
            } else if mapped == "confirmed" || (i == 0 && timed > 0) {
                "supported"
            } else if i == 0 {
                "possible"
            } else if timed > 0 && kinds.iter().any(|k| hl.contains(k.as_str())) {
                "possible"
            } else {
                "need_evidence"
            }
            .to_string();
        }
        let conf = match status.as_str() {
            "supported" => 70 + (8 * timed).min(25) - 4 * i,
            "possible" => 40 + (5 * timed).min(20) - 6 * i,
            "rejected" => (18 - 4 * i).max(5),
            _ => 22 - 4 * i,
        };
        let id = match truthy_get(h, "id") {
            Some(v) => py_str(v),
            None => format!("h{}", i + 1),
        };
        let evidence_count = if status == "supported" || status == "possible" { timed } else { 0 };
        out.push(obj(vec![
            ("id", json!(id)),
            ("hypothesis", json!(hyp)),
            ("why", json!(why)),
            ("status", json!(status)),
            ("confidence", json!(conf.clamp(0, 100))),
            ("evidence_count", json!(evidence_count)),
        ]));
    }
    out
}

/// `build_evidence_graph(finding, evidence=, hypotheses=, chain=)`.
pub fn build_evidence_graph(finding: Option<&Value>, evidence: &[Value], hypotheses: &[Value], chain: &[Value]) -> Value {
    let mut nodes: Vec<Value> = Vec::new();
    let mut edges: Vec<Value> = Vec::new();
    let fid = "F";
    let has_f = matches!(finding, Some(Value::Object(_)));
    if let Some(f) = finding.filter(|f| f.is_object()) {
        let title = {
            let t = str_or(f, "title", "");
            if !t.is_empty() { t } else { str_or(f, "id", "Finding") }
        };
        nodes.push(json!({"id": fid, "kind": "finding", "label": title, "time": null}));
    }
    let ev_items: Vec<&Value> = evidence.iter().filter(|e| e.is_object()).collect();
    for (i, ev) in ev_items.iter().take(12).enumerate() {
        let nid = format!("E{i}");
        let text = {
            let l = str_or(ev, "label", "");
            if !l.is_empty() { l } else { str_or(ev, "kind", "evidence") }
        };
        nodes.push(json!({
            "id": nid, "kind": "evidence",
            "label": mermaid_label_with_time(&text, ev.get("time")),
            "time": raw(ev, "time"),
        }));
        if has_f {
            edges.push(json!({"from": fid, "to": nid, "rel": "observed"}));
        }
    }
    for (i, step) in chain.iter().take(8).enumerate() {
        if !step.is_object() {
            continue;
        }
        let nid = format!("C{i}");
        let text = {
            let l = str_or(step, "label", "");
            if !l.is_empty() { l } else { format!("Step {}", i + 1) }
        };
        nodes.push(json!({
            "id": nid,
            "kind": str_or(step, "kind", "step"),
            "label": mermaid_label_with_time(&text, step.get("time")),
            "time": raw(step, "time"),
        }));
        if i == 0 && has_f {
            edges.push(json!({"from": fid, "to": nid, "rel": "chain"}));
        } else if i > 0 {
            edges.push(json!({"from": format!("C{}", i - 1), "to": nid, "rel": "chain"}));
        }
    }
    for (j, h) in hypotheses.iter().take(8).enumerate() {
        if !h.is_object() {
            continue;
        }
        let nid = format!("H{j}");
        let status = str_or(h, "status", "possible");
        let rel = match status.as_str() {
            "supported" => "supports",
            "rejected" => "contradicts",
            _ => "hypothesizes",
        };
        nodes.push(json!({
            "id": nid, "kind": "hypothesis",
            "label": str_or(h, "hypothesis", &format!("Hypothesis {}", j + 1)),
            "status": status, "time": null,
        }));
        if has_f {
            edges.push(json!({"from": fid, "to": nid, "rel": rel}));
        }
    }
    let mermaid = evidence_graph_mermaid(&nodes, &edges);
    json!({"nodes": nodes, "edges": edges, "mermaid": mermaid})
}

/// `evidence_graph_mermaid(nodes, edges)`.
pub(crate) fn evidence_graph_mermaid(nodes: &[Value], edges: &[Value]) -> String {
    let items: Vec<&Value> = nodes.iter().filter(|n| n.is_object() && truthy_get(n, "id").is_some()).collect();
    if items.is_empty() {
        return String::new();
    }
    let mut lines = vec!["graph TD".to_string()];
    for n in items {
        let nid = py_str(&raw(n, "id"));
        let label = mermaid_safe_label(&str_or(n, "label", &nid), 96);
        match str_or(n, "kind", "").as_str() {
            "hypothesis" => lines.push(format!("{nid}({label})")),
            "evidence" => lines.push(format!("{nid}{{{{{label}}}}}")),
            _ => lines.push(format!("{nid}[{label}]")),
        }
    }
    for e in edges.iter().filter(|e| e.is_object()) {
        let (src, dst) = (str_or(e, "from", ""), str_or(e, "to", ""));
        if src.is_empty() || dst.is_empty() {
            continue;
        }
        let rel = strip(&str_or(e, "rel", "")).to_string();
        if !rel.is_empty() && rel != "observed" && rel != "chain" {
            lines.push(format!("{src} -- {rel} --> {dst}"));
        } else {
            lines.push(format!("{src} --> {dst}"));
        }
    }
    lines.join("\n")
}

/// `evidence_quality_band(score)`.
pub(crate) fn evidence_quality_band(score: i64) -> &'static str {
    let n = score.clamp(0, 100);
    if n >= 80 {
        "strong"
    } else if n >= 65 {
        "medium-high"
    } else if n >= 45 {
        "medium"
    } else if n >= 25 {
        "weak"
    } else {
        "insufficient"
    }
}

/// `quality_bar(band)`.
pub(crate) fn quality_bar(band: &str) -> String {
    let width: i64 = 10;
    let w = width as f64;
    let filled = match band {
        "strong" => width,
        "medium-high" => py_round(w * 0.8).max(1),
        "medium" => py_round(w * 0.55).max(1),
        "weak" => py_round(w * 0.3).max(1),
        _ => 0,
    };
    let label = match band {
        "strong" => "Strong",
        "medium-high" => "Medium-High",
        "medium" => "Medium",
        "weak" => "Weak",
        _ => "Insufficient",
    };
    format!("{}{} {label}", "█".repeat(filled as usize), "░".repeat((width - filled) as usize))
}

/// Whether `supporting_checks` finds any: none back a conclusion if a verified
/// claim failed one.
pub(crate) fn has_supporting_checks(checks: &[Value]) -> bool {
    let mut found = checks.iter().filter(|c| c.is_object()).peekable();
    found.peek().is_some() && found.all(|c| lower(strip(&str_or(c, "status", ""))) != "not observed")
}

/// `compute_evidence_quality(score=, breakdown=, evidence=, alternatives=,
/// checks=, evidence_chain=)` for an int score.
pub fn compute_evidence_quality(
    score: i64,
    breakdown: &[Value],
    evidence: &[Value],
    alternatives: &[Value],
    checks: &[Value],
    evidence_chain: &str,
) -> Value {
    let ev: Vec<Value> = evidence.iter().filter(|e| e.is_object()).cloned().collect();
    let alts: Vec<&Value> = alternatives.iter().filter(|a| a.is_object()).collect();
    let has_direct = ev.iter().any(|e| has(e, "time"));
    let kinds = colon_kinds(&ev);
    let has_timeline = kinds.len() >= 2 || !strip(evidence_chain).is_empty();
    let has_metric = has_supporting_checks(checks);
    let untested = untested_count(alternatives);
    let alt_mark = if !alts.is_empty() && untested == 0 {
        "yes"
    } else if !alts.is_empty() {
        "partial"
    } else {
        "no"
    };
    let band = evidence_quality_band(score);
    let confidence_label = match band {
        "strong" => "High",
        "medium-high" => "Medium-High",
        "medium" => "Medium",
        _ => "Low",
    };
    json!({
        "band": band,
        "bar": quality_bar(band),
        "score": score.clamp(0, 100),
        "label": "Evidence Quality",
        "flags": {
            "direct_evidence": has_direct,
            "timeline_correlation": has_timeline,
            "metric_correlation": has_metric,
            "alternative_tested": alt_mark,
        },
        "breakdown": breakdown,
        "confidence_label": confidence_label,
    })
}

/// `compute_evidence_coverage(evidence=ev)` (no claims / known names).
pub fn compute_evidence_coverage(evidence: &[Value]) -> Value {
    let ev: Vec<&Value> = evidence.iter().filter(|e| e.is_object()).collect();
    let (mut observed, mut total, mut timeline) = (0usize, 0usize, 0usize);
    let mut pct: i64 = if ev.is_empty() { 0 } else { 100 };
    if !ev.is_empty() {
        observed = ev.len();
        total = ev.len().max(7);
        timeline = ev.iter().filter(|e| has(e, "time")).count();
        pct = py_round(100.0 * (observed as f64 / total.max(1) as f64).min(1.0));
    }
    let p = pct.clamp(0, 100);
    let filled = py_round((10 * p) as f64 / 100.0).clamp(0, 10) as usize;
    let denom = if total != 0 { total } else { observed };
    json!({
        "percent": p,
        "bar": format!("{}{} {p}%", "█".repeat(filled), "░".repeat(10 - filled)),
        "directly_observed": format!("{observed}/{denom}"),
        "timeline_verified": timeline,
        "metric_verified": 0,
        "unverified_assumptions": 0,
        "claims": total,
    })
}

/// `_finding_blob(finding)`.
fn finding_blob(finding: Option<&Value>) -> String {
    match finding {
        Some(f) if f.is_object() => format!("{} {}", str_or(f, "title", ""), str_or(f, "text", "")),
        _ => String::new(),
    }
}

/// `falsification_checks(finding)`.
pub fn falsification_checks(finding: Option<&Value>) -> Value {
    let blob = lower(&finding_blob(finding));
    let has = |k: &str| blob.contains(k);
    let title = match finding {
        Some(f) if truthy(f) => {
            let w = if f.is_object() { f.clone() } else { json!({}) };
            str_or(&w, "title", "this finding")
        }
        _ => "the conclusion".to_string(),
    };
    let mut next_check = "Inspect the strongest jump:TIME on the timeline";
    let checks: Vec<&str> = if has("migrat") || has("thrash") || has("bounc") {
        next_check = "Open Core Migrations / Heatmap around the cited jump:TIME";
        vec![
            "No core-to-core hops in the cursor window for the named task",
            "Ping-pong / bounce count is near zero in the scoped Statistics",
            "Another task accounts for the majority of migrations",
        ]
    } else if has("block") || has("latency") || has("mutex") || has("contention") {
        next_check = "Inspect mutex hold / Blocking Max around the cited jump:TIME";
        vec![
            "No corresponding mutex hold episode in the window",
            "Latency spike occurs while the task is runnable (on-CPU)",
            "Another task causes the majority of blocking",
        ]
    } else if has("inversion") || has("inherit") {
        next_check = "Open Priority Inheritance around the cited jump:TIME";
        vec![
            "No L/M/H geometry or inherit episode in the window",
            "The waiter is not blocked on the suspected mutex",
            "Priority boost duration does not overlap the latency spike",
        ]
    } else if has("wcet") || has("execution") || has("spike") {
        next_check = "Jump to Execution Max and confirm the task row";
        vec![
            "Max execution slice is in-family with typical (no Max≫Avg)",
            "The long slice is an ISR / TICK, not the named task",
            "Preemption, not payload, stretches the slice",
        ]
    } else if has("tick") || has("missed") {
        next_check = "Open Trace Health (TICK) for the scoped window";
        vec![
            "Tick CV is below the 5% threshold in this scope",
            "Large gaps are idle (tickless), not missed ticks under load",
        ]
    } else if has("load") || has("imbalance") || has("balance") {
        next_check = "Open Core Utilization / Load Balance Score";
        vec![
            "Load Balance Score is in the green zone for this window",
            "Concurrent-active distribution is even across cores",
        ]
    } else {
        vec![
            "Cited jump:TIME is outside the cursor region",
            "Named task does not appear in scoped Statistics",
            "The metric named in the conclusion is not present",
        ]
    };
    json!({
        "conclusion": title,
        "would_disprove": checks,
        "disprove": checks,
        "supporting": [],
        "next_check": next_check,
    })
}

/// `builtin_historical_catalog()` → `(keywords, issue, fix)` (build is
/// always "typical").
const HISTORICAL_CATALOG: [(&[&str], &str, &str); 5] = [
    (&["thrash", "migration", "bounc"], "Migration thrashing", "Pin the task / set core affinity"),
    (&["mutex", "contention", "blocking"], "Mutex contention", "Shorten the critical section or enable priority inheritance"),
    (&["inversion", "inherit"], "Priority inversion", "Priority inheritance or priority ceiling on the mutex"),
    (&["imbalance", "load balance"], "Load imbalance", "Rebalance placement or pin heavy tasks"),
    (&["deadline", "budget"], "Deadline miss", "Trim WCET or raise the budget / period"),
];

/// `historical_knowledge_for_finding(finding)` with no user catalog, no
/// baseline history and no current metrics (how `build_investigate_context`
/// calls it — no module-level state is involved).
pub fn historical_knowledge_for_finding(finding: &Value) -> Value {
    let f = if finding.is_object() { finding.clone() } else { json!({}) };
    let task = str_or(&f, "task", "");
    let blob = lower(&format!("{} {} {task}", str_or(&f, "title", ""), str_or(&f, "text", "")));
    for (keywords, issue, fix) in HISTORICAL_CATALOG {
        if keywords.iter().any(|k| blob.contains(k)) {
            return json!({
                "ok": true,
                "task": task,
                "previous_issue": issue,
                "known_fix": fix,
                "last_occurrence": "typical",
                "flags": [],
                "resembles_previous": true,
                "source": "catalog",
                "message": format!("This resembles the {issue} issue — known fix: {fix}"),
            });
        }
    }
    // match_historical_knowledge(task, current={}, history=None)
    json!({
        "ok": true,
        "task": strip(&task),
        "previous_issue": "",
        "known_fix": "",
        "last_occurrence": "",
        "flags": [],
        "typical": {},
        "current": {},
        "resembles_previous": false,
        "message": "No historical match",
    })
}

/// `build_investigation_case(graph, score_data=score_data)` as called at the
/// end of `build_investigate_context`.
pub fn build_investigation_case(ctx: &Map<String, Value>, score: i64, breakdown: &[Value]) -> Value {
    let ctxv = Value::Object(ctx.clone());
    let finding_obj = match ctx.get("finding") {
        Some(f @ Value::Object(_)) => f.clone(),
        _ => json!({}),
    };
    let ev: Vec<Value> = {
        let fe = match truthy_get(&finding_obj, "evidence") {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        if !fe.is_empty() {
            fe
        } else {
            match truthy_get(&ctxv, "evidence") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            }
        }
    };
    let ctx_list = |k: &str| -> Vec<Value> {
        match truthy_get(&ctxv, k) {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        }
    };
    let alternatives = ctx_list("alternatives");
    let hyps = enrich_hypotheses(&ctx_list("hypotheses"), &ev, &alternatives);
    let f_opt = if truthy(&finding_obj) { Some(&finding_obj) } else { None };
    let graph = build_evidence_graph(f_opt, &ev, &hyps, &ctx_list("root_cause_chain"));
    let breakdown: Vec<Value> = if !breakdown.is_empty() { breakdown.to_vec() } else { ctx_list("evidence_score_breakdown") };
    let quality = compute_evidence_quality(
        score,
        &breakdown,
        &ev,
        &alternatives,
        &ctx_list("checks"),
        &str_or(&ctxv, "evidence_chain", ""),
    );
    let coverage = compute_evidence_coverage(&ev);
    let mut falsify = falsification_checks(f_opt);
    if !ev.is_empty() {
        let supporting: Vec<Value> = ev
            .iter()
            .take(8)
            .filter(|e| e.is_object())
            .map(|e| {
                let mut s = str_or(e, "label", "evidence");
                if has(e, "time") {
                    s.push_str(&format!(" jump:{}", py_str(&raw(e, "time"))));
                }
                json!(s)
            })
            .collect();
        falsify["supporting"] = Value::Array(supporting);
    }
    let question = {
        let m = str_or(&ctxv, "message", "");
        strip(&if !m.is_empty() { m } else { str_or(&ctxv, "question", "") }).to_string()
    };
    let tasks: Vec<Value> = match truthy_get(&finding_obj, "task") {
        Some(t) => {
            let s = py_str(t);
            if strip(&s).is_empty() { vec![] } else { vec![json!(s)] }
        }
        None => vec![],
    };
    let suspected = if truthy(&finding_obj) { vec![finding_obj.clone()] } else { ctx_list("related_findings") };
    let timeline: Vec<Value> = ev
        .iter()
        .filter(|e| e.is_object() && has(e, "time"))
        .map(|e| json!({"time": raw(e, "time"), "label": raw(e, "label")}))
        .collect();
    let q_band = quality.get("band").cloned().unwrap_or(Value::Null);
    let q_score = quality.get("score").and_then(Value::as_i64).unwrap_or(0);
    let confidence = {
        let c = str_or(&quality, "confidence_label", "");
        if c.is_empty() { "Medium".to_string() } else { c }
    };
    let rejected: Vec<Value> = alternatives
        .iter()
        .filter(|a| a.is_object() && lower(&str_or(a, "status", "")) == "rejected")
        .cloned()
        .collect();
    let mermaid = str_or(&graph, "mermaid", "");
    let recommended = str_or(&falsify, "next_check", "");
    obj(vec![
        ("schema", json!("btf-investigation-case")),
        ("version", json!(1)),
        ("question", json!(question)),
        (
            "scope",
            json!({"trace": "", "cursor_lo": null, "cursor_hi": null, "tasks": tasks, "cores": []}),
        ),
        ("suspected_findings", Value::Array(suspected)),
        ("hypotheses", Value::Array(hyps)),
        ("evidence", Value::Array(ev.clone())),
        ("tools_executed", json!([])),
        ("tool_reasons", json!([])),
        ("tool_usage", json!({"calls": []})),
        ("evidence_timeline", Value::Array(timeline)),
        ("evidence_graph", graph),
        ("evidence_quality", quality),
        ("evidence_coverage", coverage.clone()),
        ("falsification", falsify.clone()),
        ("confidence", json!(confidence)),
        (
            "confidence_history",
            json!([{
                "tool": "investigate", "note": "Initial investigation context",
                "score": q_score.clamp(0, 100), "band": q_band,
            }]),
        ),
        ("conclusion", json!(str_or(&finding_obj, "title", ""))),
        ("alternatives_rejected", Value::Array(rejected)),
        ("recommended_action", json!(recommended)),
        ("validation", json!({})),
        ("mode", json!("diagnose")),
        ("coverage", coverage),
        ("falsify", falsify),
        ("graph_mermaid", json!(mermaid)),
        ("plan", raw(&ctxv, "plan")),
    ])
}
