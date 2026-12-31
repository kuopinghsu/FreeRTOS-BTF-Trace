//! The AI context the main window hands the panel (`MainWindow._ai_build_context`):
//! Analysis Findings (text + dicts), span, cores, scope, cursors.
use super::prompt::AiContext;
use crate::stats::findings::{analysis_findings, Finding, NO_FINDINGS_UNDER_RULES};
use crate::stats::StatsCtx;
use crate::timefmt::format_time;
use crate::BtfTrace;
use serde_json::{json, Map, Value};

/// A number the way Python stored it: int when integral and `as_int`, else float.
fn num(x: f64, as_int: bool) -> Value {
    if as_int && x.is_finite() && x.fract() == 0.0 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

/// One finding as the Python dict (`_finding(...)` key order after
/// `enrich_findings_with_ids`; the anomaly rules build bare dicts).
pub fn finding_value(f: &Finding) -> Value {
    let evidence: Vec<Value> = f
        .evidence
        .iter()
        .map(|e| json!({"label": e.label, "time": num(e.time, true)}))
        .collect();
    if f.rule_id.is_empty() && (f.id == "wcet_anomaly" || f.id == "migration_burst_anomaly") {
        return json!({
            "id": f.id, "severity": f.severity.as_str(), "title": f.title, "text": f.text,
            "evidence": evidence,
        });
    }
    let mvs: Vec<Value> = f
        .measured_values
        .iter()
        .map(|m| {
            let mut o = Map::new();
            o.insert("name".into(), json!(m.name));
            o.insert("value".into(), num(m.value, matches!(m.name, "missed" | "samples" | "rejected")));
            o.insert("unit".into(), json!(m.unit));
            if let Some(t) = m.threshold {
                o.insert("threshold".into(), json!(t));
            }
            if let Some(n) = m.sample_count {
                o.insert("sample_count".into(), json!(n));
            }
            Value::Object(o)
        })
        .collect();
    json!({
        "severity": f.severity.as_str(),
        "title": f.title,
        "text": f.text,
        "id": f.id,
        "rule_id": f.rule_id,
        "task": f.task,
        "evidence": evidence,
        "impact": f.impact,
        "inspect": f.inspect,
        "inspect_href": f.inspect_href,
        "confidence": f.confidence,
        "evidence_text": f.evidence_text,
        "comparison_basis": f.comparison_basis,
        "measured_values": mvs,
        "limitations": f.limitations,
    })
}

/// `_format_analysis_findings_text(findings, scope_title)` (stats.py).
pub fn format_analysis_findings_text(findings: &[Finding], scope_title: &str) -> String {
    let mut lines: Vec<String> = vec![format!("Analysis Findings{scope_title}").trim_end().to_string(), String::new()];
    lines.push(
        "Heuristic summary of load balance, WCET, blocking, thrashing, deadlines, tick health, and sync.".into(),
    );
    lines.push(String::new());
    if findings.is_empty() {
        lines.push(NO_FINDINGS_UNDER_RULES.into());
    } else {
        for (i, f) in findings.iter().enumerate() {
            let id_bit = if f.id.trim().is_empty() { String::new() } else { format!(" id={}", f.id.trim()) };
            lines.push(format!("{}. [{}]{id_bit} {}", i + 1, f.severity.upper(), f.title));
            lines.push(format!("   {}", f.text));
            for ev in &f.evidence {
                let label = if ev.label.is_empty() { "event" } else { &ev.label };
                lines.push(format!("   evidence: {label} jump:{}", ev.time_text()));
            }
            lines.push(String::new());
        }
    }
    format!("{}\n", lines.join("\n").trim_end())
}

/// What the viewer knows beyond the trace: cursors, filters, selection.
#[derive(Clone, Debug, Default)]
pub struct ViewerState {
    /// Placed cursor times (native units), unsorted like `cursor_times()`.
    pub cursors: Vec<i64>,
    /// Statistics cursor scope `(lo, hi, n_cursors)` (`_stats_range()`).
    pub stats_range: Option<(i64, i64, usize)>,
    pub filters: Vec<String>,
    pub selection: Option<String>,
    pub selected_finding: String,
    pub cpu_budget_pct: f64,
    pub task_deadlines_ns: indexmap::IndexMap<String, i64>,
}

/// `_ai_build_context` + `normalize_ai_context`.
pub fn build_context(trace: Option<&BtfTrace>, vs: &ViewerState) -> AiContext {
    let Some(t) = trace else {
        return AiContext {
            findings_text: "No trace loaded.".into(),
            ..Default::default()
        };
    };
    let (scope, scope_title) = match vs.stats_range {
        Some((lo, hi, n)) => (Some((lo, hi)), format!(" (C1–C{n})")),
        None => (None, String::new()),
    };
    let mut cx = StatsCtx::new(t, scope, vs.stats_range.map(|r| r.2).unwrap_or(0));
    cx.cpu_budget_pct = vs.cpu_budget_pct;
    cx.task_deadlines_ns = vs.task_deadlines_ns.clone();
    let findings = analysis_findings(&cx);
    let text = format_analysis_findings_text(&findings, &scope_title);
    AiContext {
        findings_text: text,
        findings: findings.iter().map(finding_value).collect(),
        span: format_time((t.time_max - t.time_min) as f64, &t.time_scale, 3),
        cores: Some(t.core_names.len() as i64),
        scope: if scope_title.is_empty() { "full trace".into() } else { scope_title },
        metrics: None,
        cursors: vs.cursors.iter().map(|&c| c as f64).collect(),
        filters: vs.filters.clone(),
        trace_time_unit: t.time_scale.clone(),
        selection: vs.selection.clone(),
        selected_finding: vs.selected_finding.trim().to_string(),
        workflow_stage: String::new(),
        tasks: super::task_alias::trace_task_names(t),
    }
}
