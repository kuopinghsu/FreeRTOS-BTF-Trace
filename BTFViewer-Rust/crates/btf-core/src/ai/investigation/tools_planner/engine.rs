//! `ai_planner.py`: hypothesis scores, the investigation plan,
//! contradictions, evidence sufficiency, incident clusters, the fingerprint
//! and its history match, regression localisation, the causal chain,
//! experiment plans / outcomes and the investigation scores.
//!
//! Each engine returns the Python dict (`ok` / `message` included); the
//! caller wraps it like `ai_tools._planner_payload`. An `Err` is the text of
//! the Python exception that reaches `_ai_execute_tools`.
use crate::names::NumOrd;
use super::pyx::{dict_items, py_max, py_min, round_half_even};
use crate::ai::evidence::pyv::{head, pystr, s, s_or};
use crate::ai::investigation::planner::{self, items, patterns, task_of, PATTERN_KEYS};
use crate::ai::investigation::py::{has, obj, py_float, raw};
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip, upper};
use crate::stats::triage::{py_fsum, round_to};
use serde_json::{json, Map, Value};

type Dict = Map<String, Value>;

fn dict(pairs: Vec<(&str, Value)>) -> Dict {
    match obj(pairs) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

/// `_blob(finding)` (lowered, as ai_planner's).
fn blob(f: &Value) -> String {
    lower(&planner::blob(f))
}

/// `_band(count)`.
fn band(count: i64) -> &'static str {
    if count >= 3 {
        "HIGH"
    } else if count >= 1 {
        "MEDIUM"
    } else {
        "LOW"
    }
}

/// `str(f.get("title") or f.get("id") or "")`.
fn title_or_id(f: &Value) -> String {
    s_or(f, &["title", "id"], "")
}

/// The raw `time` of every dict in `finding["evidence"]` that has one.
fn evidence_times(f: &Value) -> Result<Vec<Value>, String> {
    Ok(dict_items(f.get("evidence"))?.into_iter().filter(|ev| has(ev, "time")).map(|ev| raw(ev, "time")).collect())
}

/// `score_hypotheses(hypotheses, findings=items)` (no contradictions, as
/// `plan_investigation` calls it).
pub(super) fn score_hypotheses(hypotheses: &[Value], findings: &[&Value]) -> Vec<Value> {
    let mut pool: Vec<&str> = Vec::new();
    for f in findings {
        pool.extend(patterns(&blob(f)));
    }
    let mut out: Vec<(f64, Dict)> = Vec::new();
    for (i, h) in hypotheses.iter().filter(|h| h.is_object()).enumerate() {
        let hyp = strip(&s_or(h, &["hypothesis", "description"], "")).to_string();
        let hid = s_or(h, &["id"], &format!("H{}", i + 1));
        let prior = if i == 0 {
            0.55
        } else {
            let p = 0.35 / i as f64;
            if p > 0.08 { p } else { 0.08 }
        };
        let pats = patterns(&format!("{hyp} {}", s(h, "why")));
        let overlap = pats.iter().filter(|p| pool.contains(p)).count();
        let mut ev_w = {
            let w = 0.12 * overlap as f64;
            if w < 0.35 { w } else { 0.35 }
        };
        match lower(&s(h, "status")).as_str() {
            "supported" => ev_w += 0.2,
            "rejected" => ev_w -= 0.35,
            "need_evidence" => ev_w -= 0.05,
            _ => {}
        }
        let sum = prior + ev_w;
        let capped = if sum < 0.97 { sum } else { 0.97 };
        let score = if capped > 0.02 { capped } else { 0.02 };
        let mut row = h.as_object().cloned().unwrap_or_default();
        row.insert("id".into(), json!(hid));
        row.insert("hypothesis".into(), json!(if hyp.is_empty() { hid.clone() } else { hyp }));
        row.insert("prior".into(), json!(round_to(prior, 3)));
        out.push((round_to(score, 3), row));
    }
    let total = {
        let t = py_fsum(out.iter().map(|(sc, _)| *sc));
        if t != 0.0 { t } else { 1.0 }
    };
    for (sc, row) in &mut out {
        *sc = round_to(*sc / total, 3);
        row.insert("score".into(), json!(*sc));
    }
    // `out.sort(key=lambda r: -float(r.get("score") or 0))` (stable).
    out.sort_by(|a, b| (-a.0).num_cmp(&(-b.0)));
    out.into_iter().map(|(_, row)| Value::Object(row)).collect()
}

/// `plan_investigation(findings, question=, finding_id=)`.
pub(super) fn plan_investigation(findings: &[Value], question: &str, finding_id: &str) -> Result<Dict, String> {
    let items = items(findings);
    let empty = json!({});
    let mut focus: &Value = items.first().copied().unwrap_or(&empty);
    if !finding_id.is_empty() {
        let want = lower(finding_id);
        if let Some(f) = items.iter().find(|f| lower(&s(f, "id")).contains(&want) || lower(&s(f, "title")).contains(&want)) {
            focus = f;
        }
    }
    let task = task_of(focus);
    let pats = patterns(&format!("{} {question}", blob(focus)));
    let label = |p: &str| match p {
        "migration" => "Migration thrashing",
        "mutex" => "Mutex contention",
        "inversion" => "Priority inversion",
        "deadline" => "Deadline miss from execution inflation",
        "load" => "Load imbalance",
        "blocking" => "Blocking / wait",
        "preemption" => "Preemption burst",
        "wcet" => "WCET pressure",
        other => other,
    }
    .to_string();
    let from: Vec<&str> = if pats.is_empty() { vec!["migration"] } else { pats.clone() };
    let hyps: Vec<Value> = from
        .iter()
        .enumerate()
        .map(|(n, p)| obj(vec![("id", json!(format!("H{}", n + 1))), ("hypothesis", json!(label(p))), ("why", json!(p))]))
        .collect();
    let scored = score_hypotheses(&hyps, &items);
    let has_pat = |p: &str| pats.contains(&p);
    let mut steps = vec!["cluster_findings", "detect_anomalies"];
    if has_pat("migration") {
        steps.extend(["query_raw_metric:migrations", "correlate_events"]);
    }
    if has_pat("mutex") || has_pat("blocking") {
        steps.extend(["query_raw_metric:blocking", "detect_priority_inversion"]);
    }
    if has_pat("deadline") || has_pat("wcet") {
        steps.extend(["query_raw_metric:execution", "find_critical_path"]);
    }
    steps.extend(["detect_contradictions", "assess_evidence_sufficiency"]);
    let mut uniq: Vec<&str> = Vec::new();
    for st in steps {
        if !uniq.contains(&st) {
            uniq.push(st);
        }
    }
    let times = evidence_times(focus)?;
    let time: Vec<Value> = if times.len() >= 2 {
        vec![times[0].clone(), times[times.len() - 1].clone()]
    } else {
        times.iter().take(1).cloned().collect()
    };
    let fid = match focus.get("id").filter(|v| truthy(v)) {
        Some(v) => v.clone(),
        None => json!(finding_id),
    };
    let scope = obj(vec![
        ("tasks", if task.is_empty() { json!([]) } else { json!([task]) }),
        ("time", Value::Array(time)),
        ("patterns", json!(pats)),
        ("finding_id", fid),
    ]);
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("Plan with {} hypotheses, {} steps", scored.len(), uniq.len()))),
        ("scope", scope),
        ("hypotheses", Value::Array(scored)),
        ("steps", json!(uniq)),
        ("question", json!(question)),
    ]))
}

/// `detect_contradictions(findings, hypothesis=, metrics=)`.
pub(super) fn detect_contradictions(findings: &[Value], hypothesis: &str, metrics: &Value) -> Dict {
    let items = items(findings);
    let hyp = {
        let h = strip(hypothesis).to_string();
        if !h.is_empty() {
            h
        } else {
            items.first().map(|f| s(f, "title")).unwrap_or_default()
        }
    };
    let blob_h = lower(&hyp);
    let empty = json!({});
    let metrics = if metrics.is_object() { metrics } else { &empty };
    // `_num(key)`: `float(metrics[key])`, None when missing or not a number.
    let num = |key: &str| metrics.get(key).and_then(py_float);
    // `_num(a, b)`: the first that is a number; 0 is a measured value.
    let either = |a: &str, b: &str| num(a).or_else(|| num(b));
    let blocking = either("blocking", "blocking_pct");
    let execution = either("execution", "execution_pct");
    let mutex = either("mutex_hold", "hold");
    let migrations = num("migrations");
    let mut reasons: Vec<&str> = Vec::new();
    let mut verdict = "INSUFFICIENT";
    if blob_h.contains("mutex") || blob_h.contains("contention") || blob_h.contains("block") {
        if let (Some(e), Some(b)) = (execution, blocking) {
            if e > b * 3.0 {
                verdict = "CONTRADICTED";
                reasons.push("Dominant regression is execution, not synchronization.");
            }
        }
        if mutex.is_some_and(|m| m.abs() < 1e-6) {
            verdict = "CONTRADICTED";
            reasons.push("Mutex hold time unchanged.");
        }
    }
    if (blob_h.contains("migrat") || blob_h.contains("thrash")) && migrations.is_some_and(|m| m < 1.0) {
        verdict = "CONTRADICTED";
        reasons.push("Migration count is not elevated.");
    }
    let titles = items.iter().map(|f| blob(f)).collect::<Vec<_>>().join(" ");
    if blob_h.contains("mutex") && titles.contains("migrat") && !titles.contains("mutex") {
        verdict = "CONTRADICTED";
        reasons.push("Findings emphasise migration, not mutex.");
    }
    if reasons.is_empty() && !items.is_empty() {
        // The pattern *names* are looked up in the finding text.
        if patterns(&blob_h).iter().any(|p| titles.contains(p)) {
            verdict = "SUPPORTED";
            reasons.push("Finding text overlaps the hypothesis.");
        } else {
            verdict = "INSUFFICIENT";
        }
    }
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(verdict)),
        ("hypothesis", json!(hyp)),
        ("verdict", json!(verdict)),
        ("reasons", json!(reasons)),
        ("metrics", metrics.clone()),
    ])
}

/// `assess_evidence_sufficiency(findings, tools_run=)` (no contradictions
/// and no coverage dict, as the tool calls it).
pub(super) fn assess_evidence_sufficiency(findings: &[Value], tools_run: &[Value]) -> Dict {
    let items = items(findings);
    let tools: Vec<String> = tools_run.iter().map(pystr).collect();
    let pct = (20 + 15 * items.len().min(4) + 8 * tools.len().min(6)).min(95) as i64;
    let has_alt = items.iter().any(|f| {
        let b = blob(f);
        b.contains("mutex") || b.contains("migrat")
    });
    let stop = pct >= 80 && tools.len() >= 2;
    let rec = if stop { "STOP INVESTIGATION" } else { "CONTINUE" };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(rec)),
        ("coverage_percent", json!(pct)),
        ("recommendation", json!(rec)),
        ("stop", json!(stop)),
        ("supporting", json!(items.iter().take(6).map(|f| title_or_id(f)).collect::<Vec<_>>())),
        ("tools_run", json!(tools)),
        ("contradicted", json!(false)),
        ("alternative_seen", json!(has_alt)),
    ])
}

/// `cluster_findings(findings)`.
pub(super) fn cluster_findings(findings: &[Value]) -> Dict {
    let n = items(findings).len();
    let incidents: Vec<Value> = planner::cluster_findings(findings)
        .into_iter()
        .map(|inc| {
            let count = inc.findings.len();
            obj(vec![
                ("id", json!(inc.id)),
                ("root_suspect", json!(inc.root_suspect)),
                ("patterns", json!(inc.patterns)),
                ("findings", json!(inc.findings)),
                ("finding_ids", json!(inc.finding_ids)),
                ("count", json!(count)),
            ])
        })
        .collect();
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} incident cluster(s) from {n} findings", incidents.len()))),
        ("incidents", Value::Array(incidents)),
    ])
}

/// `generate_fingerprint(findings)` (no metrics).
pub(super) fn generate_fingerprint(findings: &[Value]) -> Dict {
    let mut counts = [0i64; 9];
    for f in items(findings) {
        for p in patterns(&blob(f)) {
            if let Some(i) = PATTERN_KEYS.iter().position(|k| k.0 == p) {
                counts[i] += 1;
            }
        }
    }
    let count = |name: &str| PATTERN_KEYS.iter().position(|k| k.0 == name).map_or(0, |i| counts[i]);
    let groups: [(&str, Vec<(&str, &str)>); 3] = [
        ("scheduling", vec![("migration", "migration"), ("load_balance", "load"), ("preemption", "preemption")]),
        ("synchronization", vec![("blocking", "blocking"), ("mutex_contention", "mutex"), ("pi", "inversion")]),
        ("timing", vec![("wcet_pressure", "wcet"), ("deadline_miss", "deadline")]),
    ];
    let mut hot: Vec<&str> = Vec::new();
    let mut blocks: Vec<(&str, Value)> = Vec::new();
    for (group, keys) in &groups {
        let mut m = Map::new();
        for (key, pat) in keys {
            let b = band(count(pat));
            if b == "HIGH" {
                hot.push(key);
            }
            m.insert(key.to_string(), json!(b));
        }
        blocks.push((group, Value::Object(m)));
    }
    let pattern = if hot.is_empty() { "nominal".to_string() } else { hot.join(" + ") };
    let mut counts_map = Map::new();
    for (i, (name, _)) in PATTERN_KEYS.iter().enumerate() {
        counts_map.insert(name.to_string(), json!(counts[i]));
    }
    let mut pairs = vec![("ok", json!(true)), ("message", json!(format!("Pattern: {pattern}")))];
    pairs.extend(blocks);
    pairs.push(("pattern", json!(pattern)));
    pairs.push(("counts", Value::Object(counts_map)));
    dict(pairs)
}

/// `_fp_tags(fp)` (a set: only sizes of unions / intersections are used).
fn fp_tags(fp: &Value) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut add = |t: String| {
        if !tags.contains(&t) {
            tags.push(t);
        }
    };
    for group in ["scheduling", "synchronization", "timing"] {
        if let Some(Value::Object(block)) = fp.get(group) {
            for (k, v) in block {
                if matches!(upper(&pystr(v)).as_str(), "HIGH" | "MEDIUM") {
                    add(k.clone());
                }
            }
        }
    }
    let pat = s(fp, "pattern");
    if !pat.is_empty() {
        add(lower(&pat));
    }
    tags
}

/// `row.get(k1) or row.get(k2) or ""` (the value itself, whatever its type).
fn first_truthy(pairs: &[(&Value, &str)]) -> Value {
    pairs.iter().find_map(|(d, k)| d.get(*k).filter(|v| truthy(v))).cloned().unwrap_or_else(|| json!(""))
}

/// `find_similar_investigations(findings, limit=)`; `outcomes` is the
/// module-level `_OUTCOMES`.
pub(super) fn find_similar_investigations(findings: &[Value], outcomes: &[Value], limit: i64) -> Dict {
    let current = generate_fingerprint(findings);
    let tags = fp_tags(&Value::Object(current.clone()));
    let mut scored: Vec<(i64, Value)> = Vec::new();
    for (i, row) in outcomes.iter().enumerate() {
        let fp = match row.get("fingerprint") {
            Some(f @ Value::Object(_)) => f,
            _ => row,
        };
        let other = fp_tags(fp);
        let sim = if tags.is_empty() && other.is_empty() {
            0
        } else {
            let inter = tags.iter().filter(|t| other.contains(t)).count();
            let union = tags.len() + other.len() - inter;
            round_half_even(100.0 * inter as f64 / union.max(1) as f64)
        };
        if sim <= 0 {
            continue;
        }
        let id = match row.get("id").filter(|v| truthy(v)) {
            Some(v) => v.clone(),
            None => json!(format!("#{}", i + 1)),
        };
        scored.push((
            sim,
            obj(vec![
                ("id", id),
                ("similarity", json!(sim)),
                ("solution", first_truthy(&[(row, "solution"), (row, "change")])),
                ("result", first_truthy(&[(row, "result"), (row, "actual")])),
                ("pattern", first_truthy(&[(fp, "pattern"), (row, "pattern")])),
            ]),
        ));
    }
    scored.sort_by_key(|(sim, _)| -sim);
    let keep = (if limit != 0 { limit } else { 5 }).min(20).max(1) as usize;
    let matches: Vec<Value> = scored.into_iter().take(keep).map(|(_, row)| row).collect();
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} similar investigation(s)", matches.len()))),
        ("current", Value::Object(current)),
        ("matches", Value::Array(matches)),
    ])
}

/// `regression_localize(candidate, baseline, findings=, label_a=, label_b=)`.
pub(super) fn regression_localize(
    candidate: &Value,
    baseline: &Value,
    findings: &[Value],
    label_a: &str,
    label_b: &str,
) -> Result<Dict, String> {
    // `x.get("metrics") if isinstance(x.get("metrics"), dict) else x`.
    let metrics_of = |v: &Value| -> Value {
        match v.get("metrics") {
            Some(m @ Value::Object(_)) => m.clone(),
            _ if v.is_object() => v.clone(),
            _ => json!({}),
        }
    };
    let (cm, bm) = (metrics_of(candidate), metrics_of(baseline));
    let mut deltas = Map::new();
    for key in ["execution", "migrations", "preemptions", "blocking", "load_balance_score"] {
        if let (Some(a), Some(b)) = (cm.get(key).and_then(py_float), bm.get(key).and_then(py_float)) {
            deltas.insert(key.to_string(), json!(round_to(a - b, 3)));
        }
    }
    let items = items(findings);
    let task = items.first().map(|f| task_of(f)).unwrap_or_default();
    let mut times: Vec<Value> = Vec::new();
    for f in &items {
        times.extend(evidence_times(f)?);
    }
    let region = if times.is_empty() { Vec::new() } else { vec![py_min(&times)?, py_max(&times)?] };
    let up = |k: &str| deltas.get(k).and_then(Value::as_f64).is_some_and(|d| d > 0.0);
    let mut mech: Vec<&str> = Vec::new();
    if up("migrations") {
        mech.push("migration");
    }
    if up("preemptions") {
        mech.push("preemption");
    }
    if up("execution") {
        mech.push("execution inflation");
    }
    let mechanism = if mech.is_empty() { "unspecified".to_string() } else { mech.join(" → ") };
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("Localized {label_a} vs {label_b}"))),
        ("overall", Value::Object(deltas.clone())),
        ("task", json!(task)),
        ("region", Value::Array(region)),
        ("likely_mechanism", json!(mechanism)),
        ("primary_change", Value::Object(deltas)),
    ]))
}

/// `build_causal_chain(findings)` (no events).
pub(super) fn build_causal_chain(findings: &[Value]) -> Dict {
    let items = items(findings);
    let mut pats: Vec<&str> = Vec::new();
    for f in &items {
        for p in patterns(&blob(f)) {
            if !pats.contains(&p) {
                pats.push(p);
            }
        }
    }
    let mut nodes: Vec<&str> =
        ["migration", "preemption", "wcet", "blocking", "deadline"].into_iter().filter(|p| pats.contains(p)).collect();
    if nodes.is_empty() {
        nodes = pats.iter().take(4).copied().collect();
        if nodes.is_empty() {
            nodes.push("finding");
        }
    }
    let evidence: Vec<String> = items.iter().take(3).map(|f| s(f, "title")).collect();
    let edges: Vec<Value> = nodes
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let rel = if a == "migration" && (b == "preemption" || b == "wcet") {
                "causal"
            } else if a == "migration" || a == "preemption" {
                "temporal"
            } else {
                "correlated"
            };
            obj(vec![
                ("from", json!(a)),
                ("to", json!(b)),
                ("relationship", json!(rel)),
                ("confidence", json!(if rel != "causal" { "Medium" } else { "Low" })),
                ("evidence", json!(evidence)),
            ])
        })
        .collect();
    let mut lines = vec!["graph TD".to_string()];
    lines.extend(nodes.iter().enumerate().map(|(i, n)| format!("N{i}[{n}]")));
    lines.extend((1..nodes.len()).map(|i| format!("N{} --> N{i}", i - 1)));
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{}-step causal chain", nodes.len()))),
        ("nodes", json!(nodes)),
        ("edges", Value::Array(edges)),
        ("mermaid", json!(lines.join("\n"))),
        ("event_count", json!(0)),
        ("disclaimer", json!("correlation should never silently become causation")),
    ])
}

/// `generate_experiment_plan(findings, task=, limit=)`.
pub(super) fn generate_experiment_plan(findings: &[Value], task: &str, limit: i64) -> Dict {
    let items = items(findings);
    let t = {
        let given = strip(task).to_string();
        if !given.is_empty() {
            given
        } else {
            // An unnamed first finding gives "" here, not "the hot task".
            items.first().map(|f| task_of(f)).unwrap_or_else(|| "the hot task".to_string())
        }
    };
    let all = items.iter().map(|f| blob(f)).collect::<Vec<_>>().join(" ");
    let has = |k: &str| all.contains(k);
    let plan = |title: String, change: String, expected: &str, risk: &str| {
        obj(vec![("title", json!(title)), ("change", json!(change)), ("expected", json!(expected)), ("risk", json!(risk))])
    };
    let mut plans: Vec<Value> = Vec::new();
    if has("migrat") || has("thrash") || all.is_empty() {
        plans.push(plan(format!("Pin {t} to Core_0"), format!("pin {t} to Core_0"), "migrations -40~60%", "load imbalance"));
    }
    if has("mutex") || has("block") {
        plans.push(plan(
            "Reduce mutex hold time 30%".to_string(),
            format!("reduce mutex contention 30% for {t}"),
            "blocking -25~35%",
            "throughput on holder",
        ));
    }
    if has("invert") || has("priorit") {
        plans.push(plan(
            format!("Raise waiter priority / shorten inherit for {t}"),
            format!("raise priority of waiter of {t}"),
            "PI duration -20%",
            "starve lower tasks",
        ));
    }
    if has("deadline") || has("wcet") {
        plans.push(plan(format!("Trim WCET of {t}"), format!("reduce execution of {t} 20%"), "deadline misses down", "feature cut"));
    }
    plans.truncate((if limit != 0 { limit } else { 3 }).min(8).max(1) as usize);
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} experiment plan(s)", plans.len()))),
        ("task", json!(t)),
        ("experiments", Value::Array(plans)),
        ("actions", json!(["what_if", "optimize_experiment", "validate_experiment"])),
    ])
}

/// `record_experiment_outcome(change=, predicted=, actual=, quality=,
/// findings=)`: appends the row to `outcomes` (the module-level `_OUTCOMES`).
pub(super) fn record_experiment_outcome(
    outcomes: &mut Vec<Value>,
    change: &str,
    predicted: &str,
    actual: &str,
    quality: &str,
    findings: &[Value],
) -> Dict {
    let mut q = upper(strip(quality));
    if q.is_empty() {
        q = if !predicted.is_empty() && !actual.is_empty() && head(predicted, 8) == head(actual, 8) {
            "GOOD"
        } else if !actual.is_empty() {
            "PARTIAL"
        } else {
            "UNKNOWN"
        }
        .to_string();
    }
    let delta: i64 = match q.as_str() {
        "GOOD" => 1,
        "BAD" => -1,
        _ => 0,
    };
    let id = format!("E{}", outcomes.len() + 1);
    let row = obj(vec![
        ("id", json!(id)),
        ("change", json!(change)),
        ("predicted", json!(predicted)),
        ("actual", json!(actual)),
        ("quality", json!(q)),
        ("fingerprint", Value::Object(generate_fingerprint(findings))),
        ("solution", json!(change)),
        ("result", json!(actual)),
        ("confidence_delta", json!(delta)),
    ]);
    outcomes.push(row.clone());
    let trend = match delta {
        1 => "up",
        -1 => "down",
        _ => "unchanged",
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("Recorded outcome {id} ({q})"))),
        ("outcome", row),
        ("history_size", json!(outcomes.len())),
        ("future_recommendation_confidence", json!(trend)),
    ])
}

/// `score_investigation_tool(findings, tools_run=, elapsed_s=, conclusion=,
/// confidence=)` with `score_investigation_metrics` inlined (the run counts
/// as passed, so `false_confidence` is always 100).
pub(super) fn score_investigation(findings: &[Value], tools_run: &[Value], elapsed_s: Option<f64>, conclusion: &str) -> Dict {
    let items = items(findings);
    let tools: Vec<String> = tools_run.iter().map(pystr).collect();
    let n = tools.len() as i64;
    let n_tools = n.max(1);
    let fs = (20 * items.len() as i64).min(100);
    let evidence_efficiency = {
        let x = fs as f64 / n_tools as f64 * if n_tools <= 3 { 3.0 } else { 1.0 };
        if x < 100.0 { round_half_even(x) } else { 100 }
    };
    let lat = elapsed_s.unwrap_or(0.0);
    // `int(max(0, min(100, 100 - 4 * n - min(40, lat))))` with Python's
    // min / max (a NaN latency compares false and leaves the 40).
    let investigation_cost = {
        let base = (100 - 4 * n) as f64;
        let v = if lat < 40.0 { base - lat } else { base - 40.0 };
        let v = if v < 100.0 { v } else { 100.0 };
        let v = if v > 0.0 { v } else { 0.0 };
        v.trunc() as i64
    };
    let ran = |name: &str| tools.iter().any(|t| t == name);
    let falsification_quality = if ran("detect_contradictions") || ran("manage_hypotheses") || ran("assess_evidence_sufficiency") {
        100
    } else if ran("investigate") {
        60
    } else {
        30
    };
    let want_tasks: Vec<String> = items.iter().map(|f| task_of(f)).filter(|t| !t.is_empty()).map(|t| lower(&t)).collect();
    let conc = lower(conclusion);
    let scope_accuracy = if want_tasks.is_empty() {
        100
    } else {
        let hits = want_tasks.iter().filter(|t| conc.contains(t.as_str())).count();
        round_half_even(100.0 * hits as f64 / want_tasks.len() as f64)
    };
    let stop_efficiency = if ran("assess_evidence_sufficiency") {
        100
    } else if n <= 6 {
        80
    } else {
        (80 - 8 * (n - 6)).max(20)
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!("Investigation scores")),
        ("evidence_efficiency", json!(evidence_efficiency)),
        ("investigation_cost", json!(investigation_cost)),
        ("false_confidence", json!(100)),
        ("falsification_quality", json!(falsification_quality)),
        ("scope_accuracy", json!(scope_accuracy)),
        ("stop_efficiency", json!(stop_efficiency)),
        ("tools_run", Value::Array(tools_run.to_vec())),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn findings() -> Vec<Value> {
        let mut out = vec![json!({"title": "Migration thrash", "text": "bounce"}); 3];
        out.push(json!({"title": "wcet", "text": "runtime"}));
        out.push(json!("x"));
        out
    }

    #[test]
    fn a_measured_zero_is_a_value() {
        let findings = [json!({"title": "Mutex contention"})];
        let hit = detect_contradictions(&findings, "mutex contention", &json!({"mutex_hold": 0, "execution": 50, "blocking": 0}));
        assert_eq!(hit["verdict"], "CONTRADICTED");
        assert_eq!(hit["reasons"].as_array().unwrap().len(), 2);
        // A missing value still falls back to the other key.
        let hit = detect_contradictions(&[], "mutex contention", &json!({"mutex_hold": null, "hold": 0}));
        assert_eq!(hit["verdict"], "CONTRADICTED");
    }

    #[test]
    fn pattern_families_and_bands() {
        assert_eq!(patterns("Mutex LOCK and a Ping-Pong; deadline late"), ["migration", "mutex", "deadline"]);
        assert!(patterns("nothing here").is_empty());
        // Not found inside other words.
        for (text, want) in [
            ("missed≈5. Investigate large TICK gaps", &["tick"][..]),
            ("why is latency high", &[]),
            ("p99 above the threshold", &[]),
            ("Largest blocking of CS[1]", &["blocking"]),
            ("clock drift", &[]),
            ("This is deadline-to-handler lateness, including interrupt masking.", &["preemption"]),
            ("Spinlock held, holding mutex", &["mutex", "blocking"]),
            ("Deadlock, unlock missing", &["mutex"]),
            ("CS[22] missed its deadline", &["deadline"]),
            ("why does CS[22] run late?", &["deadline"]),
        ] {
            assert_eq!(patterns(text), want, "{text}");
        }
        assert_eq!([0, 1, 2, 3, 9].map(band), ["LOW", "MEDIUM", "MEDIUM", "HIGH", "HIGH"]);
    }

    #[test]
    fn fingerprint_counts_and_tags() {
        let fp = Value::Object(generate_fingerprint(&findings()));
        assert_eq!(
            fp.to_string(),
            concat!(
                r#"{"ok":true,"message":"Pattern: migration","#,
                r#""scheduling":{"migration":"HIGH","load_balance":"LOW","preemption":"LOW"},"#,
                r#""synchronization":{"blocking":"LOW","mutex_contention":"LOW","pi":"LOW"},"#,
                r#""timing":{"wcet_pressure":"MEDIUM","deadline_miss":"LOW"},"pattern":"migration","#,
                r#""counts":{"migration":3,"mutex":0,"blocking":0,"deadline":0,"load":0,"inversion":0,"#,
                r#""preemption":0,"wcet":1,"tick":0}}"#
            )
        );
        let mut tags = fp_tags(&fp);
        tags.sort();
        assert_eq!(tags, ["migration", "wcet_pressure"]);
        assert_eq!(generate_fingerprint(&[])["pattern"], json!("nominal"));
    }

    #[test]
    fn causal_chain_order_and_relationships() {
        let chain = build_causal_chain(&[json!({"title": "deadline"}), json!({"title": "preempt"}), json!({"title": "migrat"})]);
        assert_eq!(chain["nodes"], json!(["migration", "preemption", "deadline"]));
        assert_eq!(chain["edges"][0]["relationship"], json!("causal"));
        assert_eq!(chain["edges"][0]["confidence"], json!("Low"));
        assert_eq!(chain["edges"][1]["relationship"], json!("temporal"));
        assert_eq!(chain["mermaid"], json!("graph TD\nN0[migration]\nN1[preemption]\nN2[deadline]\nN0 --> N1\nN1 --> N2"));
        let none = build_causal_chain(&[]);
        assert_eq!(none["message"], json!("1-step causal chain"));
        assert_eq!(none["nodes"], json!(["finding"]));
    }

    #[test]
    fn hypothesis_scores_are_normalised_and_sorted() {
        let all = findings();
        let dicts: Vec<&Value> = all.iter().filter(|f| f.is_object()).collect();
        let hyps = [
            json!({"id": "H1", "hypothesis": "Migration thrashing", "why": "migration"}),
            json!({"id": "H2", "hypothesis": "Mutex contention", "why": "mutex"}),
            json!({"hypothesis": "", "description": "WCET pressure", "status": "rejected"}),
            json!("skip"),
        ];
        assert_eq!(
            Value::Array(score_hypotheses(&hyps, &dicts)).to_string(),
            concat!(
                r#"[{"id":"H1","hypothesis":"Migration thrashing","why":"migration","prior":0.55,"score":0.644},"#,
                r#"{"id":"H2","hypothesis":"Mutex contention","why":"mutex","prior":0.35,"score":0.337},"#,
                r#"{"hypothesis":"WCET pressure","description":"WCET pressure","status":"rejected","id":"H3","#,
                r#""prior":0.175,"score":0.019}]"#
            )
        );
    }

    #[test]
    fn investigation_scores() {
        let tools = [json!("a"), json!("b")];
        let sc = score_investigation(&[], &tools, Some(12.5), "");
        assert_eq!(sc["evidence_efficiency"], json!(0));
        assert_eq!(sc["investigation_cost"], json!(79));
        assert_eq!(score_investigation(&[], &tools, Some(f64::NAN), "")["investigation_cost"], json!(52));
        assert_eq!(score_investigation(&[], &tools, Some(f64::NEG_INFINITY), "")["investigation_cost"], json!(100));
    }
}
