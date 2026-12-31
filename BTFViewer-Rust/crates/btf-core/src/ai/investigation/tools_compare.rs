//! AI query tools, group "compare": `trigger_compare`, `compare_performance`,
//! `regression_explain`, `analyze_traces` — the tools that read more than
//! one tab.
//!
//! Ported from `MainWindow._ai_trigger_compare`, `_ai_compare_performance`,
//! `_ai_regression_explain`, `_ai_analyze_traces`, `_ai_resolve_tab_ref`,
//! `_ai_update_baseline_from_trace` (mainwindow.py), the `ai_tools.py`
//! wrappers `compare_performance_tabs`, `regression_explain_from_compare`,
//! `analyze_traces_snapshots`, and `ai_investigation.py`
//! (`snapshot_from_summary`, `evaluate_regression`,
//! `compare_performance_metrics`, `classify_regression*`,
//! `format_regression_report`, `explain_regression`, `analyze_multi_traces`,
//! `update_baseline_profile`).
use crate::names::{task_merge_key, NumOrd};
use super::findings::{build_root_cause_chain, detect_anomalies};
use super::host::{arg_str, AiSettings, Effect, ToolHost};
use super::py::{self, obj};
use super::wrap;
use crate::ai::pyjson::{self, py_str};
use crate::ai::tools::tool_result_payload;
use crate::ai::truthy;
use crate::compare::pyfmt::{g, lower, str_repr, strip};
use crate::BtfTrace;
use serde_json::{json, Map, Value};

pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    Some(match name {
        "trigger_compare" => trigger_compare(h, &arg_str(a, "tab_a"), &arg_str(a, "tab_b")),
        "compare_performance" => compare_performance(h, &arg_str(a, "tab_a"), &arg_str(a, "tab_b")).map(|p| {
            h.stores.last_compare = Some(p.clone());
            p
        }),
        "regression_explain" => regression_explain(h, &arg_str(a, "tab_a"), &arg_str(a, "tab_b")),
        "analyze_traces" => analyze_traces(h),
        _ => return None,
    })
}

// ---------------------------------------------------------------- the window

/// Python `int(token)` for a stripped `str`: sign, digits, single
/// underscores between digits.
fn py_int(token: &str) -> Option<i64> {
    let body = token.strip_prefix(['+', '-']).unwrap_or(token);
    let b = body.as_bytes();
    if b.is_empty() || !b[0].is_ascii_digit() || !b[b.len() - 1].is_ascii_digit() {
        return None;
    }
    if !b.iter().all(|c| c.is_ascii_digit() || *c == b'_') || body.contains("__") {
        return None;
    }
    let n: i64 = body.replace('_', "").parse().ok()?;
    Some(if token.starts_with('-') { -n } else { n })
}

/// `_ai_resolve_tab_ref(ref, default)`; every tab here has a trace.
fn resolve_tab_ref(h: &ToolHost, r: &str, default: usize) -> Result<usize, String> {
    let n = h.tabs.len();
    if n < 2 {
        return Err("Open at least two trace tabs to compare".into());
    }
    let token = strip(r);
    if token.is_empty() {
        return Ok(default.min(n - 1));
    }
    if let Some(idx) = py_int(token) {
        if idx >= 0 && (idx as usize) < n {
            return Ok(idx as usize);
        }
    }
    let want = lower(token);
    let names: Vec<String> = h.tabs.iter().map(|tab| lower(&tab.name)).collect();
    // "trace.btf" is also a part of "new_trace.btf".
    names
        .iter()
        .position(|name| *name == want)
        .or_else(|| names.iter().position(|name| name.contains(&want)))
        .ok_or_else(|| format!("No loaded tab matching {}", str_repr(token)))
}

fn two_tabs(h: &ToolHost, tab_a: &str, tab_b: &str) -> Result<(usize, usize), String> {
    let (ia, ib) = (resolve_tab_ref(h, tab_a, 0)?, resolve_tab_ref(h, tab_b, 1)?);
    if ia == ib {
        return Err("tab_a and tab_b must name different traces".into());
    }
    Ok((ia, ib))
}

/// `_ai_trigger_compare`.
fn trigger_compare(h: &mut ToolHost, tab_a: &str, tab_b: &str) -> Result<Value, String> {
    let (ia, ib) = two_tabs(h, tab_a, tab_b)?;
    let (ta, tb) = (&h.tabs[ia], &h.tabs[ib]);
    let ctx = crate::ai::prompt::trace_compare_context(
        ta.trace,
        tb.trace,
        ta.cursor_range,
        tb.cursor_range,
        &ta.name,
        &tb.name,
        h.task_deadlines_ns,
        "",
    );
    h.stores.last_compare =
        Some(compare_payload((ta.trace, ta.cursor_range, ta.name.as_str()), (tb.trace, tb.cursor_range, tb.name.as_str())));
    h.effects.push(Effect::OpenCompare(ia, ib));
    let scope = if ctx.scope.is_empty() { "Trace Compare" } else { ctx.scope.as_str() };
    let mut out = tool_result_payload(true, scope);
    out["data"] = json!({"csv": ctx.findings_text});
    Ok(out)
}

/// `_trace_summary_snapshot(trace, lo, hi)` → `snapshot_from_summary(…, name=)`.
fn snapshot_for(trace: &BtfTrace, range: Option<(i64, i64)>, name: &str) -> Value {
    let s = crate::compare::trace_summary_snapshot(trace, range.map(|r| r.0), range.map(|r| r.1));
    json!({
        "version": 1,
        "name": name,
        "metrics": {
            "span_ns": s.span_ns,
            "tasks": s.tasks,
            "segments": s.segments,
            "migrations": s.migrations,
            "migrated_tasks": s.migrated_tasks,
            "load_balance_score": s.load_balance_score,
            "load_balance_sigma": s.load_balance_sigma,
            "missed_ticks": s.missed_ticks,
            "tick_health": s.tick_health,
            "context_switches": s.context_switches,
        },
    })
}

/// `_remember_trace_compare(ta, tb, …)`: what `validate_experiment` reads as
/// the last compare ([`super::host::Stores::last_compare`]). A side is its
/// trace, its cursor range and its name.
pub fn compare_payload(a: (&BtfTrace, Option<(i64, i64)>, &str), b: (&BtfTrace, Option<(i64, i64)>, &str)) -> Value {
    let (snap_a, snap_b) = (snapshot_for(a.0, a.1, a.2), snapshot_for(b.0, b.1, b.2));
    wrap(compare_performance_metrics(&snap_a, &snap_b, a.2, b.2))
}

/// `_ai_compare_performance`.
fn compare_performance(h: &mut ToolHost, tab_a: &str, tab_b: &str) -> Result<Value, String> {
    let (ia, ib) = two_tabs(h, tab_a, tab_b)?;
    let (ta, tb) = (&h.tabs[ia], &h.tabs[ib]);
    let out = compare_payload((ta.trace, ta.cursor_range, ta.name.as_str()), (tb.trace, tb.cursor_range, tb.name.as_str()));
    add_to_baseline(ta.trace, h.findings, h.settings);
    add_to_baseline(tb.trace, h.findings, h.settings);
    Ok(out)
}

/// `_ai_regression_explain`.
fn regression_explain(h: &mut ToolHost, tab_a: &str, tab_b: &str) -> Result<Value, String> {
    let payload = compare_performance(h, tab_a, tab_b)?;
    let mut compare = payload["data"].as_object().cloned().unwrap_or_default();
    if !compare.contains_key("message") {
        compare.insert("message".into(), payload["message"].clone());
    }
    // Those of the candidate, not of the trace in front.
    let candidate = &h.tabs[two_tabs(h, tab_a, tab_b)?.1];
    let findings = h.findings_of(candidate.trace, candidate.cursor_range);
    Ok(wrap(explain_regression(&Value::Object(compare), &findings)))
}

/// `_ai_analyze_traces`.
fn analyze_traces(h: &mut ToolHost) -> Result<Value, String> {
    let mut snaps = vec![];
    for i in 0..h.tabs.len() {
        let name = h.tabs[i].name.clone();
        snaps.push(snapshot_for(h.tabs[i].trace, h.tabs[i].cursor_range, &name));
        add_to_baseline(h.tabs[i].trace, h.findings, h.settings);
    }
    if snaps.is_empty() {
        return Err("No loaded traces".into());
    }
    Ok(wrap(analyze_multi_traces(&snaps)))
}

// ---------------------------------------------------------------- baseline profile

/// `_ai_update_baseline_from_trace(trace)`: merge the tab's per-task metrics
/// into `[ai] baseline_profile`; any error leaves the setting alone.
/// `findings` are the current Statistics panel's, whichever trace is added.
pub fn add_to_baseline(trace: &BtfTrace, findings: &[Value], settings: &mut dyn AiSettings) {
    let snapshot = super::tools_advice::current_task_metrics_snapshot(trace, findings, "");
    if !truthy(&snapshot["tasks"]) {
        return;
    }
    // `_ai_load_baseline_profile`: {} unless the setting is a JSON object.
    let profile = match serde_json::from_str::<Value>(&settings.get("baseline_profile")) {
        Ok(v @ Value::Object(_)) => v,
        _ => json!({}),
    };
    if let Some(out) = update_baseline_profile(&profile, &snapshot) {
        settings.set("baseline_profile", &pyjson::dumps(&out, pyjson::Opts::DEFAULT));
    }
}

/// Python `int(x)` of a JSON value (`None`: it raises).
fn py_int_value(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::Bool(b) => Some(*b as i64),
        Value::String(s) => py_int(strip(s)),
        _ => None,
    }
}

/// `_BASELINE_PROFILE_VERSION`.
const BASELINE_PROFILE_VERSION: i64 = 2;

/// `upgrade_baseline_profile(profile)`: drop the durations of a profile stored
/// by an older version. Up to version 1 those of a trace timed in µs were
/// stored 1000 times too small, and a mean does not tell which traces it came
/// from.
pub(crate) fn upgrade_baseline_profile(profile: &Value) -> Value {
    let version = match profile.get("version") {
        Some(v) if truthy(v) => py_int_value(v).unwrap_or(1),
        _ => 1,
    };
    if version >= BASELINE_PROFILE_VERSION {
        return profile.clone();
    }
    let mut tasks = Map::new();
    for (t, m) in profile.get("tasks").and_then(Value::as_object).into_iter().flatten() {
        let Value::Object(m) = m else { continue };
        let kept: Map<String, Value> = m
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "wcet_us" | "blocking_us"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        tasks.insert(t.clone(), Value::Object(kept));
    }
    let mut out = profile.as_object().cloned().unwrap_or_default();
    out.insert("version".into(), json!(BASELINE_PROFILE_VERSION));
    out.insert("tasks".into(), Value::Object(tasks));
    Value::Object(out)
}

/// `_baseline_task_key(task, names)`: the one of the names in *tasks* that is
/// *task*, maybe spelled `[core/id]name` (profiles stored by older versions).
pub(crate) fn baseline_task_key(task: &str, tasks: &Map<String, Value>) -> Option<String> {
    if tasks.contains_key(task) {
        return Some(task.to_string());
    }
    let want = task_merge_key(task);
    tasks.keys().find(|n| task_merge_key(n) == want).cloned()
}

/// `update_baseline_profile(profile, snapshot)` (Welford running mean / m2).
/// `None` where Python raises (odd types in a hand-edited profile).
pub(crate) fn update_baseline_profile(profile: &Value, snapshot: &Value) -> Option<Value> {
    let profile = &upgrade_baseline_profile(profile);
    let or_int = |v: Option<&Value>, default: i64| match v {
        Some(x) if truthy(x) => py_int_value(x),
        _ => Some(default),
    };
    let mut tasks = Map::new();
    match profile.get("tasks") {
        Some(Value::Object(m)) => {
            for (t, metrics) in m {
                let Value::Object(metrics) = metrics else { continue };
                let kept: Map<String, Value> = metrics.iter().filter(|(_, v)| v.is_object()).map(|(k, v)| (k.clone(), v.clone())).collect();
                tasks.insert(t.clone(), Value::Object(kept));
            }
        }
        Some(x) if truthy(x) => return None,
        _ => {}
    }
    let version = or_int(profile.get("version"), 1)?;
    let mut samples = or_int(profile.get("samples"), 0)?;
    let done = |tasks: Map<String, Value>, samples: i64| Some(json!({"version": version, "samples": samples, "tasks": tasks}));
    let Some(tasks_in) = snapshot.get("tasks").and_then(Value::as_object).filter(|m| !m.is_empty()) else {
        return done(tasks, samples);
    };
    for (task, metrics) in tasks_in {
        let Value::Object(metrics) = metrics else { continue };
        let task = strip(task);
        if task.is_empty() {
            continue;
        }
        let key = baseline_task_key(task, &tasks).unwrap_or_else(|| task.to_string());
        let bucket = tasks.entry(key).or_insert_with(|| json!({}));
        let bucket = bucket.as_object_mut()?;
        for key in ["wcet_us", "blocking_us", "migrations", "response_us"] {
            let Some(x) = metrics.get(key).filter(|v| !v.is_null()).and_then(py::py_float) else { continue };
            let stat = bucket.entry(key).or_insert_with(|| json!({"n": 0, "mean": 0.0, "m2": 0.0}));
            let stat = stat.as_object_mut()?;
            let n = py_int_value(stat.get("n").unwrap_or(&json!(0)))? + 1;
            let mut mean = py::py_float(stat.get("mean").unwrap_or(&json!(0.0)))?;
            let mut m2 = py::py_float(stat.get("m2").unwrap_or(&json!(0.0)))?;
            let delta = x - mean;
            mean += delta / n as f64;
            m2 += delta * (x - mean);
            stat.insert("n".into(), json!(n));
            stat.insert("mean".into(), json!(mean));
            stat.insert("m2".into(), json!(m2));
        }
    }
    samples += 1;
    done(tasks, samples)
}

// ---------------------------------------------------------------- regression gate

/// `DEFAULT_REGRESSION_RULES`: (id, label, metric, worse_when, threshold).
const RULES: [(&str, &str, &str, &str, f64); 4] = [
    ("migrations", "Migrations (total)", "migrations", "increase_pct", 20.0),
    ("load_balance", "Load Balance Score", "load_balance_score", "decrease_abs", 10.0),
    ("missed_ticks", "Missed ticks (est.)", "missed_ticks", "increase_abs", 1.0),
    ("migrated_tasks", "Migrated tasks", "migrated_tasks", "increase_pct", 25.0),
];

/// `{x:.1f}` / `{x:+.1f}`.
fn f1(x: f64, plus: bool) -> String {
    if plus { format!("{x:+.1}") } else { format!("{x:.1}") }
}

fn metrics_of(snap: &Value) -> Map<String, Value> {
    let m = if snap.get("metrics").is_some() { &snap["metrics"] } else { snap };
    m.as_object().cloned().unwrap_or_default()
}

/// `evaluate_regression(candidate, baseline)` with the default rules.
pub(crate) fn evaluate_regression(candidate: &Value, baseline: &Value) -> (bool, Vec<Value>) {
    let (cand, base) = (metrics_of(candidate), metrics_of(baseline));
    let mut checks = vec![];
    let mut failed = false;
    for (id, label, metric, mode, thr) in RULES {
        let a = cand.get(metric).cloned().unwrap_or(Value::Null);
        let b = base.get(metric).cloned().unwrap_or(Value::Null);
        let (mut status, mut detail, mut delta) = ("skip", "missing metric".to_string(), None);
        if !a.is_null() && !b.is_null() {
            match (py::py_float(&a), py::py_float(&b)) {
                (Some(av), Some(bv)) => {
                    let (d, fail_text, pass_text) = match mode {
                        "increase_pct" => {
                            let d = if bv == 0.0 {
                                if av > 0.0 { 100.0 } else { 0.0 }
                            } else {
                                100.0 * (av - bv) / bv.abs()
                            };
                            (d, format!("+{}% (threshold {}%)", f1(d, false), g(thr)), format!("{}% (threshold {}%)", f1(d, true), g(thr)))
                        }
                        "decrease_abs" => {
                            // positive when the candidate is worse (lower score)
                            let d = bv - av;
                            (d, format!("dropped {} (threshold {})", f1(d, false), g(thr)), format!("Δ score {} (threshold −{})", f1(av - bv, true), g(thr)))
                        }
                        _ => {
                            let d = av - bv;
                            (d, format!("+{} (threshold {})", f1(d, false), g(thr)), format!("{} (threshold {})", f1(d, true), g(thr)))
                        }
                    };
                    delta = Some(d);
                    if d >= thr {
                        status = "fail";
                        failed = true;
                        detail = fail_text;
                    } else {
                        status = "pass";
                        detail = pass_text;
                    }
                }
                _ => detail = "non-numeric".into(),
            }
        }
        checks.push(obj(vec![
            ("id", json!(id)),
            ("label", json!(label)),
            ("status", json!(status)),
            ("detail", json!(detail)),
            ("candidate", a),
            ("baseline", b),
            ("delta", json!(delta)),
        ]));
    }
    (failed, checks)
}

fn summary(failed: bool) -> &'static str {
    if failed { "REGRESSION DETECTED" } else { "No regression vs baseline" }
}

fn mark(status: &Value) -> &'static str {
    match status.as_str() {
        Some("pass") => "✓",
        Some("fail") => "✗",
        Some("skip") => "·",
        _ => "?",
    }
}

/// `format_regression_report(result, title=, a_role=)`. Columns A and B are the
/// candidate and the baseline for the command line, and the other way round
/// (`a_is_baseline`) as in Trace Compare.
pub(crate) fn format_regression_report(failed: bool, checks: &[Value], title: &str, a_is_baseline: bool) -> String {
    let (a, b) = if a_is_baseline { ("baseline", "candidate") } else { ("candidate", "baseline") };
    let mut lines = vec![
        format!("BTF AI / CI Analysis{}", if title.is_empty() { String::new() } else { format!(" — {title}") }),
        String::new(),
        format!("{}{}", if failed { "❌ " } else { "✅ " }, summary(failed)),
        String::new(),
    ];
    for c in checks {
        lines.push(format!(
            "{} {}: {} (A={}, B={})",
            mark(&c["status"]),
            py_str(&c["label"]),
            py_str(&c["detail"]),
            py_str(&c[a]),
            py_str(&c[b])
        ));
    }
    lines.push(String::new());
    lines.push(format!("CI status: {}", if failed { "FAILED" } else { "PASSED" }));
    lines.join("\n") + "\n"
}

/// `classify_regression_type(checks, primary)`.
fn classify_regression_type(checks: &[Value], primary: &Value) -> String {
    const BY_METRIC: [(&str, &str); 11] = [
        ("migrations", "migration"),
        ("migrated_tasks", "migration"),
        ("load_balance_score", "load_balance"),
        ("load_balance_sigma", "load_balance"),
        ("missed_ticks", "scheduling"),
        ("tick_health", "scheduling"),
        ("context_switches", "scheduling"),
        ("blocking_max_us", "synchronization"),
        ("response_us", "synchronization"),
        ("wcet_us", "execution"),
        ("exec_max_us", "execution"),
    ];
    const KEYWORDS: [(&str, &str); 12] = [
        ("migrat", "migration"),
        ("load_balance", "load_balance"),
        ("load balance", "load_balance"),
        ("tick", "scheduling"),
        ("context_switch", "scheduling"),
        ("mutex", "synchronization"),
        ("block", "synchronization"),
        ("inversion", "synchronization"),
        ("inherit", "synchronization"),
        ("wcet", "execution"),
        ("exec", "execution"),
        ("cpu", "execution"),
    ];
    let type_for = |check: &Value| -> &'static str {
        if !check.is_object() {
            return "";
        }
        let mid = lower(strip(&py::str_or(check, "id", "")));
        if let Some((_, t)) = BY_METRIC.iter().find(|(k, _)| *k == mid) {
            return t;
        }
        let blob = lower(&format!("{} {}", py::str_or(check, "id", ""), py::str_or(check, "label", "")));
        KEYWORDS.iter().find(|(kw, _)| blob.contains(kw)).map(|(_, t)| *t).unwrap_or("")
    };
    let t = type_for(primary);
    if !t.is_empty() {
        return t.into();
    }
    checks
        .iter()
        .filter(|c| c.is_object() && c["status"] == "fail")
        .map(type_for)
        .find(|t| !t.is_empty())
        .unwrap_or("unknown")
        .into()
}

fn tool(name: &str, reason: &str) -> Value {
    json!({"name": name, "arguments": {}, "reason": reason})
}

/// `compare_performance_metrics(baseline_a, candidate_b, label_a=, label_b=)`.
pub(crate) fn compare_performance_metrics(baseline_a: &Value, candidate_b: &Value, label_a: &str, label_b: &str) -> Map<String, Value> {
    let (failed, checks) = evaluate_regression(candidate_b, baseline_a);
    let primary = checks
        .iter()
        .find(|c| c["status"] == "fail")
        .or_else(|| checks.iter().find(|c| c["status"] == "pass"))
        .cloned()
        .unwrap_or(Value::Null);
    let confidence = match primary["status"].as_str() {
        Some("fail") => "High",
        Some(_) => "Medium",
        None => "Low",
    };
    let regression_type = classify_regression_type(&checks, &primary);
    let report = format_regression_report(failed, &checks, &format!("{label_a} vs {label_b}"), true);
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("message".into(), json!(summary(failed)));
    out.insert("label_a".into(), json!(label_a));
    out.insert("label_b".into(), json!(label_b));
    out.insert("baseline_a".into(), Value::Object(metrics_of(baseline_a)));
    out.insert("candidate_b".into(), Value::Object(metrics_of(candidate_b)));
    out.insert("failed".into(), json!(failed));
    out.insert("checks".into(), json!(checks));
    out.insert("evidence_quality".into(), json!(if primary.is_null() { "Insufficient evidence" } else { "Directly observed" }));
    out.insert("primary_regression".into(), primary);
    out.insert("confidence".into(), json!(confidence));
    out.insert("regression_type".into(), json!(regression_type));
    // Python's key order: … primary_regression, confidence, regression_type, evidence_quality, …
    let eq = out.shift_remove("evidence_quality").unwrap();
    out.insert("evidence_quality".into(), eq);
    out.insert("suggested_tools".into(), json!([tool("investigate", "Drill into top finding"), tool("correlate_events", "Timeline correlation")]));
    out.insert("report".into(), json!(report));
    out
}

/// `explain_regression(compare, findings=)`.
pub(crate) fn explain_regression(compare: &Value, findings: &[Value]) -> Map<String, Value> {
    let primary = match compare.get("primary_regression") {
        Some(p) if truthy(p) => p.clone(),
        _ => json!({}),
    };
    let has_primary = truthy(&primary);
    let failed = compare.get("failed").map(truthy).unwrap_or(false);
    let label_a = py::str_or(compare, "label_a", "A");
    let label_b = py::str_or(compare, "label_b", "B");
    let classification = if failed && has_primary {
        match py::str_or(&primary, "id", "").as_str() {
            "migrations" | "migrated_tasks" => "thrashing",
            "load_balance" => "load_imbalance",
            "missed_ticks" => "tick_health",
            _ => "unclassified",
        }
    } else {
        "none"
    };
    let regression_type = match compare.get("regression_type") {
        Some(t) if truthy(t) => py_str(t),
        _ => classify_regression_type(compare["checks"].as_array().map(Vec::as_slice).unwrap_or(&[]), &primary),
    };
    let get = |k: &str| py_str(primary.get(k).unwrap_or(&Value::Null));
    let causal_chain = if has_primary {
        build_root_cause_chain(&obj(vec![
            ("id", json!("regression_primary")),
            ("title", json!(format!("Regression: {}", get("label")))),
            ("text", json!(format!("{} changed — {}", get("label"), get("detail")))),
            ("severity", json!(if failed { "error" } else { "info" })),
        ]))
    } else {
        vec![]
    };
    let mut lines = vec![
        format!("# Regression explanation — {label_a} vs {label_b}"),
        String::new(),
        py::str_or(compare, "message", if failed { "REGRESSION DETECTED" } else { "No regression" }),
        String::new(),
    ];
    if has_primary {
        lines.push("## Primary change".into());
        lines.push(format!("**{}**: {}", get("label"), get("detail")));
        lines.push(format!("Candidate={}, Baseline={}", get("candidate"), get("baseline")));
        lines.push(String::new());
    }
    lines.push("## Supporting checks".into());
    for c in compare["checks"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let f = |k: &str| py_str(c.get(k).unwrap_or(&Value::Null));
        lines.push(format!("- {} {}: {}", mark(c.get("status").unwrap_or(&Value::Null)), f("label"), f("detail")));
    }
    lines.push(String::new());
    lines.push("## Classification".into());
    lines.push(
        match classification {
            "thrashing" => "Core thrashing / migration regression",
            "load_imbalance" => "Load balance regression",
            "tick_health" => "Tick health regression",
            "none" => "No regression",
            _ => "Unclassified regression",
        }
        .into(),
    );
    lines.push(String::new());
    if !causal_chain.is_empty() {
        lines.push("## Causal chain".into());
        for step in &causal_chain {
            let label = py_str(step.get("label").unwrap_or(&Value::Null));
            let line = format!("- **{label}**: {}", py::str_or(step, "detail", ""));
            lines.push(line.trim_end_matches(crate::compare::pyfmt::py_isspace).to_string());
        }
        lines.push(String::new());
    }
    if !findings.is_empty() {
        let anomalies = detect_anomalies(findings, 5);
        let list = anomalies.get("anomalies").and_then(Value::as_array).cloned().unwrap_or_default();
        if !list.is_empty() {
            lines.push("## Related findings on candidate".into());
            for a in list.iter().take(5) {
                let f = |k: &str| py_str(a.get(k).unwrap_or(&Value::Null));
                lines.push(format!("- [{}] {} (`{}`)", f("band"), f("title"), f("id")));
            }
            lines.push(String::new());
        }
    }
    let conf = py::str_or(compare, "confidence", if failed { "High" } else { "Medium" });
    lines.push("## Confidence".into());
    lines.push(format!("{conf} — {}", py::str_or(compare, "evidence_quality", "Directly observed metric deltas")));
    lines.push(String::new());
    let mut suggested = vec![tool("correlate_events", "Timeline for worst metric"), tool("investigate", "Root-cause chain")];
    match classification {
        "thrashing" => suggested.push(tool("optimize_experiment", "Rank pin / affinity candidates for the thrashing task")),
        "load_imbalance" => suggested.push(tool("analyze_traces", "Rank all loaded traces by scheduling behavior")),
        "tick_health" => suggested.push(tool("check_budget", "Verify WCET/response/deadline budgets after tick regressions")),
        _ => {}
    }
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("message".into(), json!(if failed { "Regression explained" } else { "No regression to explain" }));
    out.insert("failed".into(), json!(failed));
    out.insert("markdown".into(), json!(lines.join("\n")));
    out.insert("primary_regression".into(), primary);
    out.insert("classification".into(), json!(classification));
    out.insert("regression_type".into(), json!(regression_type));
    out.insert("causal_chain".into(), json!(causal_chain));
    out.insert("confidence".into(), json!(conf));
    out.insert("suggested_tools".into(), json!(suggested));
    out
}

/// `analyze_multi_traces(snapshots)`: best scheduling behaviour first.
fn analyze_multi_traces(snapshots: &[Value]) -> Map<String, Value> {
    let mut rows: Vec<((f64, f64, f64), Value)> = vec![];
    for snap in snapshots.iter().filter(|s| s.is_object()) {
        let name = match (snap.get("name"), snap.get("label")) {
            (Some(n), _) if truthy(n) => py_str(n),
            (_, Some(l)) if truthy(l) => py_str(l),
            _ => format!("trace{}", rows.len()),
        };
        let metrics = if snap.get("metrics").map(Value::is_object).unwrap_or(false) { &snap["metrics"] } else { snap };
        let num = |k: &str| metrics.get(k).filter(|v| !v.is_null()).and_then(py::py_float).unwrap_or(0.0);
        let key = (-num("load_balance_score"), num("migrations"), num("missed_ticks"));
        rows.push((
            key,
            json!({
                "name": name,
                "metrics": {
                    "migrations": py::raw(metrics, "migrations"),
                    "load_balance_score": py::raw(metrics, "load_balance_score"),
                    "missed_ticks": py::raw(metrics, "missed_ticks"),
                    "migrated_tasks": py::raw(metrics, "migrated_tasks"),
                    "context_switches": py::raw(metrics, "context_switches"),
                },
            }),
        ));
    }
    rows.sort_by(|a, b| a.0.num_cmp(&b.0));
    let ranking: Vec<Value> = rows
        .into_iter()
        .enumerate()
        .map(|(i, (_, mut r))| {
            r["rank"] = json!(i + 1);
            r
        })
        .collect();
    let best = ranking.first().map(|r| r["name"].clone()).unwrap_or(Value::Null);
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert(
        "message".into(),
        json!(if ranking.is_empty() { "No traces".to_string() } else { format!("Ranked {} trace(s); best≈{}", ranking.len(), py_str(&best)) }),
    );
    out.insert("ranking".into(), json!(ranking));
    out.insert("best".into(), best);
    out.insert(
        "suggested_tools".into(),
        json!([tool("compare_performance", "Pairwise A vs B deltas"), tool("regression_explain", "Explain primary regression")]),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_gate_matches_python() {
        let base = json!({"metrics": {"migrations": 10, "load_balance_score": 80.0, "missed_ticks": 0, "migrated_tasks": 4}});
        let cand = json!({"metrics": {"migrations": 13, "load_balance_score": 75.5, "missed_ticks": 0, "migrated_tasks": 4}});
        let (failed, checks) = evaluate_regression(&cand, &base);
        assert!(failed);
        assert_eq!(checks[0]["detail"], json!("+30.0% (threshold 20%)"));
        assert_eq!(checks[1]["detail"], json!("Δ score -4.5 (threshold −10)"));
        assert_eq!(checks[2]["detail"], json!("+0.0 (threshold 1)"));
        assert_eq!(checks[3]["detail"], json!("+0.0% (threshold 25%)"));
        let r = compare_performance_metrics(&base, &cand, "A", "B");
        assert_eq!(r["primary_regression"]["id"], json!("migrations"));
        assert_eq!(r["regression_type"], json!("migration"));
        let keys: Vec<&str> = r.keys().map(String::as_str).collect();
        assert_eq!(&keys[7..12], ["checks", "primary_regression", "confidence", "regression_type", "evidence_quality"]);
    }

    #[test]
    fn missing_metrics_are_skipped() {
        let (failed, checks) = evaluate_regression(&json!({"migrations": "x"}), &json!({"migrations": 3}));
        assert!(!failed);
        assert_eq!(checks[0]["detail"], json!("non-numeric"));
        assert_eq!(checks[1]["detail"], json!("missing metric"));
        assert_eq!(classify_regression_type(&checks, &Value::Null), "unknown");
    }

    #[test]
    fn baseline_profile_is_a_running_mean() {
        let snap = json!({"tasks": {" T[1] ": {"wcet_us": 2.0, "migrations": 4.0}}});
        let p1 = update_baseline_profile(&json!({}), &snap).unwrap();
        assert_eq!(p1, json!({"version": 2, "samples": 1, "tasks": {"T[1]": {"wcet_us": {"n": 1, "mean": 2.0, "m2": 0.0}, "migrations": {"n": 1, "mean": 4.0, "m2": 0.0}}}}));
        let p2 = update_baseline_profile(&p1, &json!({"tasks": {"T[1]": {"wcet_us": 4.0}}})).unwrap();
        assert_eq!(p2["tasks"]["T[1]"]["wcet_us"], json!({"n": 2, "mean": 3.0, "m2": 2.0}));
        assert_eq!(p2["samples"], json!(2));
        assert!(update_baseline_profile(&json!({"version": 2, "tasks": [1]}), &snap).is_none());
        assert_eq!(update_baseline_profile(&json!({"version": "x", "tasks": [1]}), &snap), Some(p1));
    }

    /// They were 1000 times too small for traces timed in microseconds.
    #[test]
    fn durations_of_an_old_baseline_profile_are_dropped() {
        let stat = json!({"n": 3, "mean": 0.3, "m2": 0.0});
        let old = json!({"version": 1, "samples": 3, "tasks": {
            "CS[28]": {"wcet_us": stat, "blocking_us": stat, "migrations": stat}}});
        let snap = json!({"tasks": {"CS[28]": {"wcet_us": 300.0}}});
        let new = update_baseline_profile(&old, &snap).unwrap();
        assert_eq!((&new["version"], &new["samples"]), (&json!(2), &json!(4)));
        assert_eq!(new["tasks"]["CS[28]"], json!({"migrations": stat, "wcet_us": {"n": 1, "mean": 300.0, "m2": 0.0}}));
        // And kept from then on.
        let again = update_baseline_profile(&new, &snap).unwrap();
        assert_eq!(again["tasks"]["CS[28]"]["wcet_us"]["n"], json!(2));
    }

    /// Older versions stored `[core/id]name`.
    #[test]
    fn a_baseline_stored_under_the_raw_name_is_continued() {
        let old = json!({"version": 2, "samples": 2, "tasks": {"[0/14]CS": {"wcet_us": {"n": 2, "mean": 10.0, "m2": 2.0}}}});
        let new = update_baseline_profile(&old, &json!({"tasks": {"CS[14]": {"wcet_us": 100.0}}})).unwrap();
        assert_eq!(new["tasks"].as_object().unwrap().keys().collect::<Vec<_>>(), ["[0/14]CS"]);
        assert_eq!(new["tasks"]["[0/14]CS"]["wcet_us"]["n"], json!(3));
    }

    #[test]
    fn regression_lists_the_findings_of_the_candidate() {
        struct NoSettings;
        impl AiSettings for NoSettings {
            fn get(&self, _: &str) -> String {
                String::new()
            }
            fn set(&mut self, _: &str, _: &str) {}
        }
        let small = "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n9,Core_0,0,T,A[1],0,preempt,\n";
        let small = crate::parse_btf_text(small, &mut |_, _| {}).unwrap();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example.btf.gz");
        let example = crate::parser::parse_btf(path, None).unwrap();
        // The trace in front is the baseline.
        let front = [json!({"title": "Front problem", "severity": "warning", "text": "t"})];
        let (deadlines, mut stores, mut settings) = (Default::default(), Default::default(), NoSettings);
        let tab = |name: &str, trace| super::super::host::TabRef { name: name.into(), trace, cursor_range: None };
        let mut h = ToolHost {
            trace: &small,
            findings: &front,
            findings_text: "",
            stats_range: None,
            cursor_range: None,
            annotations: vec![],
            tabs: vec![tab("a", &small), tab("b", &example)],
            task_deadlines_ns: &deadlines,
            cpu_budget_pct: 0.0,
            settings: &mut settings,
            stores: &mut stores,
            effects: vec![],
        };
        let of_example = detect_anomalies(&h.findings_of(&example, None), 1);
        let title = py_str(&of_example["anomalies"][0]["title"]);
        let mut explain = |a: &str, b: &str| {
            py_str(&regression_explain(&mut h, a, b).unwrap()["data"]["markdown"])
        };
        let text = explain("", "");
        assert!(text.contains("## Related findings on candidate") && text.contains(&title), "{text}");
        assert!(!text.contains("Front problem"), "{text}");
        assert!(!explain("1", "0").contains(&title));

        // The whole name wins over a part of the name of an earlier tab.
        (h.tabs[0].name, h.tabs[1].name) = ("new_trace.btf".into(), "Trace.btf".into());
        let find = |r: &str, default| resolve_tab_ref(&h, r, default);
        assert_eq!((find("trace.BTF", 0), find("new_trace.btf", 1), find("new_", 1), find("", 1)), (Ok(1), Ok(0), Ok(0), Ok(1)));
        assert_eq!(find("other", 0), Err("No loaded tab matching 'other'".into()));

        // The compare of `trigger_compare` is the one that experiments are held against.
        assert!(h.stores.last_compare.is_none());
        trigger_compare(&mut h, "0", "1").unwrap();
        let last = h.stores.last_compare.take().unwrap();
        assert_eq!((&last["data"]["label_a"], &last["data"]["label_b"]), (&json!("new_trace.btf"), &json!("Trace.btf")));
        assert_eq!(last, compare_performance(&mut h, "0", "1").unwrap());
    }

    #[test]
    fn python_int_parsing() {
        assert_eq!(py_int("1_0"), Some(10));
        assert_eq!(py_int("-3"), Some(-3));
        assert_eq!(py_int("1__0"), None);
        assert_eq!(py_int("tab"), None);
        assert_eq!(py_int(""), None);
    }
}
