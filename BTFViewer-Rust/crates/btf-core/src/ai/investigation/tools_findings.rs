//! The five findings tools ported first (`investigate`, `detect_anomalies`,
//! `suggest_scope`, `challenge_conclusion`,
//! `summarize_investigation_context`) as `_ai_dispatch_one` calls them.
use super::host::{arg_int_or, arg_str, arg_str_list, ToolHost};
use serde_json::Value;

pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    let cursor = |h: &ToolHost| (h.cursor_range.map(|r| r.0), h.cursor_range.map(|r| r.1));
    Some(Ok(match name {
        "investigate" => super::investigate_finding(h.findings, &arg_str(a, "finding_id"), arg_int_or(a, "depth", 2)),
        "detect_anomalies" => super::detect_anomalies_finding(h.findings, arg_int_or(a, "limit", 10)),
        "suggest_scope" => {
            let (lo, hi) = cursor(h);
            super::suggest_scope_tool(&arg_str(a, "question"), h.findings, lo, hi)
        }
        "challenge_conclusion" => super::challenge_conclusion_tool(&arg_str(a, "conclusion"), h.findings),
        "summarize_investigation_context" => {
            super::summarize_investigation_context_tool(h.findings, &arg_str_list(a, "tools_run"), &arg_str(a, "conclusion"))
        }
        _ => return None,
    }))
}
