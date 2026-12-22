//! `analyze` and `verify`: checks for scripts, by exit code.
use super::verify::{format_report, parse_rules, run as check_rules, snapshot_in_ns, EXIT_INPUT};
use super::*;
use crate::ai::investigation::tools_compare::{compare_performance_metrics, evaluate_regression, explain_regression, format_regression_report};
use crate::ai::prompt::{build_chat_messages, AiContext};
use crate::ai::{client, settings, spec_str};
use crate::trace_health::build_trace_health_result;

/// `snapshot_from_summary`
fn baseline(t: &BtfTrace, range: Range, path: &str) -> Value {
    let s = trace_summary_json(t, range.0, range.1);
    let metrics: serde_json::Map<String, Value> = [
        "span_ns", "tasks", "segments", "migrations", "migrated_tasks", "load_balance_score",
        "load_balance_sigma", "missed_ticks", "tick_health", "context_switches",
    ]
    .iter()
    .map(|k| (k.to_string(), s[*k].clone()))
    .collect();
    json!({"version": 1, "name": trace_display_name(path), "metrics": metrics})
}

/// `load_baseline_json`
fn load_baseline(path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("error: {}", os_error(&e, path)))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("error: {e}"))?;
    if v.get("metrics").is_none() {
        return Err("error: baseline JSON must contain a metrics object".into());
    }
    Ok(v)
}

pub(super) fn analyze(a: &Args, host: &dyn Host, io: &mut Io) -> Run {
    let range = pair(a, "lo", "hi", "range")?;
    let range_b = pair(a, "lo_b", "hi_b", "baseline range")?;
    let path = abspath(a.str("trace"));
    let base = a.get("baseline").filter(|s| !s.is_empty()).map(abspath);
    let is_json = |p: &str| p.to_lowercase().ends_with(".json");
    let (t, t_base) = match &base {
        Some(b) if !is_json(b) => load_two(&path, b).map(|(a, b)| (a, Some(b)))?,
        _ => (load_trace(&path)?, None),
    };
    let candidate = baseline(&t, range, &path);
    let (gate, ai) = (a.flag("fail_on_regression"), a.flag("ai"));
    if let Some(p) = a.get("save_baseline").filter(|s| !s.is_empty()) {
        write_file(p, json_text(&candidate) + "\n")?;
        io.say(p);
        if base.is_none() && !gate && !ai {
            return Ok(0);
        }
    }
    let Some(base) = base else {
        return Err(Fail(1, "error: --baseline PATH is required unless only --save-baseline".into()));
    };
    let baseline = match &t_base {
        Some(t) => baseline(t, range_b, &base),
        None => load_baseline(&base)?,
    };
    let name = |v: &Value, fallback: &str| {
        v.get("name").filter(|n| crate::ai::truthy(n)).map_or(fallback.to_string(), crate::ai::pyjson::py_str)
    };
    let (failed, checks) = evaluate_regression(&candidate, &baseline);
    let title = format!("{} vs {}", name(&candidate, "A"), name(&baseline, "B"));
    let report = format_regression_report(failed, &checks, &title, false);
    io.raw(&report);

    if ai {
        // Baseline A first, candidate B second, as in Trace Compare.
        let c = compare_performance_metrics(&baseline, &candidate, &name(&baseline, "baseline"), &name(&candidate, "candidate"));
        let explained = explain_regression(&Value::Object(c), &[]);
        io.raw(explained["markdown"].as_str().unwrap_or_default());
        match narrative(host, &report) {
            Ok(text) if text.is_empty() => {}
            Ok(text) => {
                io.say(format!("\n--- AI narrative ---\n{text}\n"));
            }
            Err(e) => {
                io.warn(format!("(AI narrative skipped: {e})"));
            }
        }
    }
    Ok((gate && failed) as i32)
}

fn narrative(host: &dyn Host, report: &str) -> Result<String, String> {
    let cfg = host.ai_settings();
    let get = |k: &str| cfg.get(k).cloned().unwrap_or_default();
    let query = format!(
        "Summarise this CI regression gate for an engineer. Classify each check as Regression / Improvement / Neutral with confidence. Keep it under 12 lines.\n\n{report}"
    );
    let language = Some(get("response_language")).filter(|s| !s.is_empty()).unwrap_or_else(|| spec_str("default_language").into());
    let req = client::ChatRequest {
        messages: build_chat_messages(&query, &AiContext::default(), &language, &[], "", ""),
        response_language: language,
        log_mcp: settings::parse_flag(&get("mcp_log")),
        ..client::ChatRequest::from_settings(&settings::resolve_settings(&cfg, None))
    };
    client::chat_completion(&req, None).map(|t| crate::compare::pyfmt::strip(&t.content).to_string()).map_err(|e| e.message())
}

pub(super) fn verify(a: &Args, io: &mut Io) -> Run {
    let bad = |e: String| Fail(EXIT_INPUT, e);
    let (lo, hi) = pair(a, "lo", "hi", "range").map_err(bad)?;
    let rules = abspath(a.str("rules"));
    let rules = std::fs::read_to_string(&rules)
        .map_err(|e| format!("cannot read rule file: {}", os_error(&e, &rules)))
        .and_then(|text| parse_rules(&text))
        .map_err(|e| bad(format!("error: {e}")))?;
    let path = abspath(a.str("trace"));
    let t = load_trace(&path).map_err(bad)?;
    let summary = snapshot_in_ns(&trace_summary_json(&t, lo, hi), &t.time_scale);
    let health = build_trace_health_result(Some(&t), lo, hi, None);
    let result = check_rules(&summary, &health, &rules, a.flag("strict"));
    if a.flag("json") {
        io.say(json_text(&result));
    } else {
        io.raw(&format_report(&result, &trace_display_name(&path)));
    }
    Ok(result["exit_code"].as_i64().unwrap_or(3) as i32)
}
