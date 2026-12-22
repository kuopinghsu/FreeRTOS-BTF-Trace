//! `_StatsPanel.write_statistics_json_report`: the numbers most useful to
//! compare from run to run.
use super::{Anonymizer, ReportInput};
use crate::ai::context::finding_value;
use crate::ai::pyjson::{dumps, Opts};
use crate::ai::truthy;
use crate::compare::export::APP_VERSION;
use crate::evidence_package::trace_summary_json;
use crate::investigation_findings::{build_investigation_findings, investigation_finding_export};
use crate::notebook::py::sort_keys_deep;
use crate::notebook::{conclusion_evidence_chains, detect_broken_references, load_investigation, trace_identity};
use crate::stats::common::ft;
use crate::stats::triage::round_to;
use crate::stats::{findings, overview, sched, syncs, timing};
use serde_json::{json, Value};

/// A formatted time (`12.345 µs`) in ns: rows are ranked by the text shown.
fn text_ns(s: &str) -> f64 {
    let Some((n, unit)) = s.split_once(' ') else { return 0.0 };
    let k = match unit {
        "ns" => 1.0,
        "us" | "µs" | "μs" => 1e3,
        "ms" => 1e6,
        "s" => 1e9,
        _ => 0.0,
    };
    n.parse::<f64>().map_or(0.0, |n| n * k)
}

/// The ten rows with the longest `max`, rows of equal text in their old order.
fn top_by_max<T>(rows: Vec<T>, max: impl Fn(&T) -> String) -> Vec<(T, String)> {
    let mut rows: Vec<(T, String)> = rows.into_iter().map(|r| { let m = max(&r); (r, m) }).collect();
    rows.sort_by(|a, b| text_ns(&b.1).total_cmp(&text_ns(&a.1)));
    rows.truncate(10);
    rows
}

/// The whole file; `generated` is the time of writing
/// (`2026-01-02T03:04:05+00:00`).
pub fn statistics_json(input: &ReportInput, generated: &str) -> String {
    let t = input.trace;
    let cx = input.stats_ctx();
    let anon = input.anonymize.then(|| Anonymizer::new(t));
    let hide = |s: &str| anon.as_ref().map_or_else(|| s.to_string(), |a| a.apply(s));
    let hide_v = |v: &Value| json!(hide(&if truthy(v) { crate::ai::pyjson::py_str(v) } else { String::new() }));

    let raw: Vec<Value> = findings::analysis_findings(&cx).iter().map(finding_value).collect();
    let found = build_investigation_findings(&raw, Some(cx.total_ns()).filter(|n| *n > 0), true);
    let shown_findings: Vec<Value> = raw
        .iter()
        .map(|f| {
            let id = &f["id"];
            json!({
                "severity": f["severity"], "id": id,
                "rule_id": f.get("rule_id").filter(|v| truthy(v)).unwrap_or(id),
                "title": hide_v(&f["title"]), "text": hide_v(&f["text"]),
            })
        })
        .collect();
    let shown_found: Vec<Value> = found
        .iter()
        .map(|f| {
            let mut g = investigation_finding_export(f);
            g["observation"] = hide_v(&g["observation"]);
            for e in g.get_mut("entities").and_then(Value::as_array_mut).into_iter().flatten() {
                *e = hide_v(e);
            }
            for r in g.get_mut("evidence_refs").and_then(Value::as_array_mut).into_iter().flatten() {
                r["label"] = hide_v(&r["label"]);
            }
            g
        })
        .collect();
    let max = |st: &timing::SampleStats| ft(st.max as f64, cx.ts());
    let tick = overview::tick_health_rows(&cx);
    let mut payload = json!({
        "schema": "btf-viewer-stats/2",
        "generator": format!("BTFViewer {APP_VERSION}"),
        "generated": generated,
        "trace_file": input.trace_name,
        "time_scale": t.time_scale,
        "scope": {
            "type": if cx.scoped() { format!("C1-C{}", cx.n_cur) } else { "full".into() },
            "lo": cx.lo,
            "hi": cx.hi,
        },
        "summary": trace_summary_json(t, cx.lo, cx.hi),
        "tick_health": {
            "status": tick.health,
            "mode": if tick.is_tickless { "tickless" } else { "tick" },
            "cv": tick.tick_cv,
            "avg_period_ns": tick.avg_period,
            "max_gap_ns": tick.max_gap,
            "missed_estimate": tick.missed_estimate,
            "tick_count": tick.tick_count,
        },
        "findings": shown_findings,
        "investigation_findings": shown_found,
        "core_utilisation": overview::core_util_rows(&cx).iter()
            .map(|r| json!({"core": r.core, "pct": round_to(r.pct, 2)})).collect::<Vec<_>>(),
        "top_tasks_cpu": overview::task_cpu_rows(&cx).iter()
            .map(|r| json!({"task": hide(&r.name), "pct": round_to(r.pct, 2)})).collect::<Vec<_>>(),
        "exec_slice_max": top_by_max(timing::exec_rows(&cx), |r| max(&r.stats)).iter()
            .map(|(r, m)| json!({"task": hide(&r.name), "runs": r.runs, "max": m})).collect::<Vec<_>>(),
        "blocking_max": top_by_max(timing::block_rows(&cx), |r| max(&r.stats)).iter()
            .map(|(r, m)| json!({"task": hide(&r.name), "gaps": r.gaps, "max": m})).collect::<Vec<_>>(),
        "migrations_top": sched::migration_rows(&cx).iter().take(10)
            .map(|r| json!({"task": hide(&r.name), "migrations": r.n_mig, "dwell": r.avg_dwell})).collect::<Vec<_>>(),
        "sync_objects": syncs::sync_object_rows(&cx, None).iter()
            .map(|r| json!({
                "object": r.label, "kind": r.kind, "span": r.span_summary, "holds": r.holds, "issues": r.issues,
                "bounces": r.bounces, "bounce_pct": r.bounce_pct, "p95_hold": r.p95, "p99_hold": r.p99,
                "overlap": r.waiters, "max_nest": r.max_nest, "status": r.status,
            }))
            .collect::<Vec<_>>(),
    });
    let set = |v: &Value, k: &str| v.get(k).is_some_and(truthy);
    if let Some(inv) = input.investigation.filter(|v| set(v, "bookmarks") || set(v, "conclusion")) {
        let notes = |v: &Value| anon.as_ref().map_or_else(|| v.clone(), |a| a.notebook.json(v));
        let inv = load_investigation(inv);
        let rules: Vec<String> = found.iter().filter_map(|f| Some(f.get("rule_id")?.as_str()?.to_string())).collect();
        let ident = trace_identity(Some(t), &input.trace_name);
        let broken = notes(&detect_broken_references(&inv, Some(t), Some(&rules), None, Some(&ident)));
        let mut inv = notes(&inv);
        inv["chains"] = conclusion_evidence_chains(&inv);
        inv["broken_references"] = broken;
        payload["investigation"] = inv;
    }
    let mut out = dumps(&sort_keys_deep(&payload), Opts { indent: Some(2), ..Opts::DEFAULT });
    out.push('\n');
    out
}
