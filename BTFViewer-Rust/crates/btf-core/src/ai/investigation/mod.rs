//! Findings-based Balanced tools (`investigate`, `detect_anomalies`,
//! `suggest_scope`, `challenge_conclusion`, `summarize_investigation_context`).
//!
//! Ported from `ai_investigation.py` (`build_investigate_context`,
//! `detect_anomalies` and their helpers), `ai_case.py` (hypotheses, evidence
//! graph / quality / coverage, falsification, historical knowledge, the
//! Investigation Case), `ai_planner.suggest_scope` and `ai_causal`
//! (`challenge_conclusion`, `summarize_investigation_context`). Each public
//! function returns the `tool_result_payload` dict the matching `ai_tools.py`
//! wrapper builds (`{"ok", "message", "data": {...}}`), key order and
//! int / float typing included; `tools/ai_investigation_parity.sh` checks it.
//!
//! Findings are the dicts `MainWindow._ai_dispatch_one` passes in
//! (`panel.build_analysis_findings()`, reproduced by
//! [`crate::ai::context::finding_value`]).
//!
//! Module-level state: none of these tools read Python's process-global
//! stores. `historical_knowledge_for_finding` is called without a user
//! catalog or baseline history (only the builtin keyword catalog applies),
//! the Investigation Case is seeded with no tools run, and
//! `challenge_conclusion` / `summarize_investigation_context` get
//! `hypotheses=None` — so a fresh process and a long-running one give the
//! same result.
pub(crate) mod case;
pub(crate) mod findings;
pub mod host;
pub(crate) mod planner;
pub(crate) mod py;
mod tools_advice;
mod tools_causal;
pub(crate) mod tools_compare;
mod tools_findings;
mod tools_planner;
mod tools_timeline;

use super::pyjson::py_str;
use super::tools::tool_result_payload;
use super::truthy;
use serde_json::{Map, Value};

pub use tools_advice::baseline_score_message;
pub use tools_compare::add_to_baseline;
pub use planner::{cluster_findings, format_analysis_story, Incident};
pub use findings::{enrich_findings_with_ids, guess_task_name, resolve_finding};

/// The `ai_tools.py` wrapper: `ok`, `message` (or "ok"/"failed") and every
/// other key under `data`.
fn wrap(ctx: Map<String, Value>) -> Value {
    let ok = ctx.get("ok").map(truthy).unwrap_or(false);
    let msg = match ctx.get("message") {
        Some(m) if truthy(m) => py_str(m),
        _ => (if ok { "ok" } else { "failed" }).to_string(),
    };
    let data: Map<String, Value> = ctx.into_iter().filter(|(k, _)| k != "ok" && k != "message").collect();
    let mut out = tool_result_payload(ok, &msg);
    out["data"] = Value::Object(data);
    out
}

/// `ai_tools.investigate_finding(findings, finding_id, depth=depth)`.
/// `depth` 0 means the default (2); it is clamped to 1..=5.
pub fn investigate_finding(findings: &[Value], finding_id: &str, depth: i64) -> Value {
    wrap(findings::build_investigate_context(findings, finding_id, depth))
}

/// `ai_tools.detect_anomalies_finding(findings, limit=limit)`.
/// `limit` 0 means the default (10); it is clamped to 1..=40.
pub fn detect_anomalies_finding(findings: &[Value], limit: i64) -> Value {
    wrap(findings::detect_anomalies(findings, limit))
}

/// `ai_tools.suggest_scope_tool(question, findings, cursor_lo=, cursor_hi=)`
/// (cursor times as the timeline's ints; both must be set to be used).
pub fn suggest_scope_tool(question: &str, findings: &[Value], cursor_lo: Option<i64>, cursor_hi: Option<i64>) -> Value {
    wrap(planner::suggest_scope(question, findings, cursor_lo, cursor_hi))
}

/// `ai_tools.challenge_conclusion_tool(conclusion, findings=findings)`.
pub fn challenge_conclusion_tool(conclusion: &str, findings: &[Value]) -> Value {
    wrap(planner::challenge_conclusion(conclusion, findings))
}

/// `ai_tools.summarize_investigation_context_tool(findings, tools_run=,
/// conclusion=)`.
pub fn summarize_investigation_context_tool(findings: &[Value], tools_run: &[String], conclusion: &str) -> Value {
    wrap(planner::summarize_investigation_context(findings, tools_run, conclusion))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_findings_payload() {
        let r = investigate_finding(&[], "", 2);
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["message"], json!("No Analysis Findings in scope"));
        let keys: Vec<&str> = r["data"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["findings", "focus", "hypotheses", "alternatives", "suggested_tools", "plan", "evidence_chain"]);
        assert_eq!(r["data"]["evidence_chain"], json!("## Evidence\n\n_No findings in scope._"));
    }

    #[test]
    fn task_guessing_matches_python() {
        assert_eq!(guess_task_name("CS[28] blocked by High[268]"), "CS[28]");
        assert_eq!(guess_task_name("Core[1]x load"), "Core[1]");
        assert_eq!(guess_task_name("Core[0] load only"), "Core[0]");
        assert_eq!(guess_task_name("no tasks here"), "");
    }

    #[test]
    fn jump_text_promotes_evidence_and_scope() {
        let f = vec![json!({"severity": "warning", "title": "WCET spike", "text": "see jump:1205000 then JUMP:7.5"})];
        let e = enrich_findings_with_ids(&f);
        assert_eq!(e[0]["id"], json!("wcet_spike"));
        assert_eq!(e[0]["evidence"], json!([{"label": "finding text", "time": 1205000}]));
        let r = detect_anomalies_finding(&f, 0);
        assert_eq!(r["message"], json!("1 ranked anomaly (critical=0, warning=1, info=0)"));
        let s = suggest_scope_tool("", &e, None, None);
        assert_eq!(s["data"]["time_lo"], json!(1205000.0));
        let c = challenge_conclusion_tool("", &f);
        assert_eq!(c["data"]["leading"], json!("execution"));
        assert_eq!(c["data"]["missing_evidence"], json!([]));
    }
}
