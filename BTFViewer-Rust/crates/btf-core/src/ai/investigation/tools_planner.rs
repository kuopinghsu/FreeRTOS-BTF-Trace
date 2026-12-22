//! AI query tools, group "planner": explaining a finding, interpreting the
//! question, hypotheses, the investigation plan and its checks
//! (contradictions, evidence sufficiency, clusters, fingerprint, similar
//! investigations, regression localisation, causal chain), experiment plans
//! / outcomes / validation and the investigation scores.
//!
//! [`dispatch`] is the `if name == AI_TOOL_…` branches of
//! `MainWindow._ai_dispatch_one` with the `ai_tools.py` wrapper of each;
//! the engines are in [`engine`] (`ai_planner.py`) and [`case_tools`]
//! (`ai_case.py`, `ai_investigation.normalize_compare_payload`).
//!
//! State: `record_experiment_outcome` and `find_similar_investigations`
//! first replace the in-memory outcomes (`ai_planner._OUTCOMES`, here
//! `host.stores.experiment_outcomes`) with the `[ai] experiment_outcomes`
//! setting (see [`load_experiment_outcomes`]); recording then appends to
//! them and writes the whole list back.
//! `validate_experiment` and `regression_localize` read the last
//! compare_performance payload (`host.stores.last_compare`).
mod case_tools;
mod engine;
mod pyx;

use super::findings::{build_investigate_context, enrich_findings_with_ids, hypotheses_for_finding, resolve_finding};
use super::host::{arg_int_or, arg_list, arg_str, arg_str_or, ToolHost};
use super::wrap;
use crate::ai::evidence::interpret_investigation_query;
use crate::ai::evidence::pyv::s;
use crate::ai::tools::tool_result_payload;
use crate::ai::truthy;
use serde_json::{json, Map, Value};

pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    let f = h.findings;
    Some(match name {
        "explain_finding" => Ok(explain_finding_tool(f, &arg_str(a, "finding_id"), &arg_str_or(a, "level", "technical"))),
        "interpret_query" => Ok(interpret_query_tool(&arg_str(a, "question"), f, h.cursor_range)),
        "validate_experiment" => validate_experiment_tool(a, h.stores.last_compare.as_ref()),
        "manage_hypotheses" => Ok(manage_hypotheses_tool(
            f,
            &arg_str(a, "hypothesis_id"),
            &arg_str(a, "status"),
            &arg_str(a, "reason"),
            &arg_str(a, "finding_id"),
        )),
        "plan_investigation" => engine::plan_investigation(f, &arg_str(a, "question"), &arg_str(a, "finding_id")).map(wrap),
        "detect_contradictions" => {
            Ok(wrap(engine::detect_contradictions(f, &arg_str(a, "hypothesis"), a.get("metrics").unwrap_or(&Value::Null))))
        }
        "assess_evidence_sufficiency" => Ok(wrap(engine::assess_evidence_sufficiency(f, &arg_list(a, "tools_run")))),
        "cluster_findings" => Ok(wrap(engine::cluster_findings(f))),
        "generate_fingerprint" => Ok(wrap(engine::generate_fingerprint(f))),
        "find_similar_investigations" => Ok(find_similar_investigations_tool(h, arg_int_or(a, "limit", 5))),
        "regression_localize" => regression_localize_tool(a, h),
        "build_causal_chain" => Ok(wrap(engine::build_causal_chain(f))),
        "generate_experiment_plan" => {
            Ok(wrap(engine::generate_experiment_plan(f, &arg_str(a, "task"), arg_int_or(a, "limit", 3))))
        }
        "record_experiment_outcome" => Ok(record_experiment_outcome_tool(a, h)),
        "score_investigation" => Ok(score_investigation_tool(a, f)),
        _ => return None,
    })
}

/// `explain_finding_tool(findings, finding_id, level=)`.
fn explain_finding_tool(findings: &[Value], finding_id: &str, level: &str) -> Value {
    let items = enrich_findings_with_ids(findings);
    let focus = if items.is_empty() { None } else { resolve_finding(&items, finding_id) };
    let hyps = match &focus {
        Some(f) => hypotheses_for_finding(&s(f, "title"), &s(f, "text")),
        None => Vec::new(),
    };
    wrap(case_tools::explain_finding_payload(focus.as_ref(), level, &hyps))
}

/// `interpret_query_tool(question, findings, cursor_lo=, cursor_hi=)`; the
/// cursor window is the timeline's (integer) cursor times.
fn interpret_query_tool(question: &str, findings: &[Value], cursors: Option<(i64, i64)>) -> Value {
    let mut payload = interpret_investigation_query(question, findings, None, None);
    if let Some((lo, hi)) = cursors {
        payload["cursor_window"] = json!({"lo": lo, "hi": hi});
    }
    match payload {
        Value::Object(m) => wrap(m),
        other => other,
    }
}

/// The `validate_experiment` branch: with no `actual` percents the host
/// takes them from the last compare.
fn validate_experiment_tool(a: &Value, last_compare: Option<&Value>) -> Result<Value, String> {
    let expected = case_tools::percents_of_args(a.get("expected"));
    let actual = match a.get("actual").filter(|v| truthy(v)) {
        Some(given) => case_tools::percents_of_args(Some(given)),
        None => case_tools::experiment_percents_from_compare(last_compare)?
            .into_iter()
            .map(|(k, v)| (k, Some(v)))
            .collect(),
    };
    Ok(wrap(case_tools::validate_experiment(&expected, &actual)))
}

/// `manage_hypotheses_tool(findings, hypothesis_id, status, reason=,
/// finding_id=)`: the hypotheses of the finding's investigation context
/// with one of them re-marked (nothing is stored).
fn manage_hypotheses_tool(findings: &[Value], hypothesis_id: &str, status: &str, reason: &str, finding_id: &str) -> Value {
    let ctx = build_investigate_context(findings, finding_id, 2);
    let hyps = match ctx.get("hypotheses") {
        Some(Value::Array(v)) => v.clone(),
        _ => Vec::new(),
    };
    let updated = case_tools::set_hypothesis_status(&hyps, hypothesis_id, status, reason);
    let mut data = Map::new();
    data.insert("hypotheses".into(), Value::Array(updated));
    data.insert("finding".into(), ctx.get("finding").cloned().unwrap_or(Value::Null));
    let mut out = tool_result_payload(true, &format!("Updated hypothesis {hypothesis_id} → {status}"));
    out["data"] = Value::Object(data);
    out
}

/// `load_experiment_outcomes(raw)`: makes the saved outcomes the current
/// ones. An empty or unreadable setting empties them; one that is JSON but
/// not a list leaves them alone.
fn load_experiment_outcomes(h: &mut ToolHost) {
    let raw = h.settings.get("experiment_outcomes");
    let rows = match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Array(rows)) => rows,
        Ok(_) => return,
        Err(_) => Vec::new(),
    };
    h.stores.experiment_outcomes = rows.into_iter().filter(Value::is_object).collect();
}

/// The `find_similar_investigations` branch.
fn find_similar_investigations_tool(h: &mut ToolHost, limit: i64) -> Value {
    load_experiment_outcomes(h);
    wrap(engine::find_similar_investigations(h.findings, &h.stores.experiment_outcomes, limit))
}

/// The `regression_localize` branch: A / B metrics of the last compare.
fn regression_localize_tool(a: &Value, h: &ToolHost) -> Result<Value, String> {
    let norm = case_tools::normalize_compare_payload(h.stores.last_compare.as_ref())?;
    let label = |key: &str, from_compare: &str| arg_str_or(a, key, from_compare);
    engine::regression_localize(
        &norm.candidate_b,
        &norm.baseline_a,
        h.findings,
        &label("label_a", &norm.label_a),
        &label("label_b", &norm.label_b),
    )
    .map(wrap)
}

/// The `record_experiment_outcome` branch. The list is saved as a whole, so
/// the saved outcomes are loaded first or the new one would replace them.
fn record_experiment_outcome_tool(a: &Value, h: &mut ToolHost) -> Value {
    load_experiment_outcomes(h);
    let payload = engine::record_experiment_outcome(
        &mut h.stores.experiment_outcomes,
        &arg_str(a, "change"),
        &arg_str(a, "predicted"),
        &arg_str(a, "actual"),
        &arg_str(a, "quality"),
        h.findings,
    );
    let rows = Value::Array(h.stores.experiment_outcomes.clone());
    h.settings_put("experiment_outcomes", &rows);
    wrap(payload)
}

/// The `score_investigation` branch.
fn score_investigation_tool(a: &Value, findings: &[Value]) -> Value {
    // `float(elapsed) if elapsed not in (None, "") else None`.
    let elapsed = match a.get("elapsed_s") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if t.is_empty() => None,
        Some(v) => super::py::py_float(v),
    };
    wrap(engine::score_investigation(findings, &arg_list(a, "tools_run"), elapsed, &arg_str(a, "conclusion")))
}
