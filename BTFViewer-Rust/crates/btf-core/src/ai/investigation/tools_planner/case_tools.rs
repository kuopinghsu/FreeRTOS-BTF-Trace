//! `ai_case.py` engines of the planner tools (`explain_finding_payload`,
//! `set_hypothesis_status`, `experiment_percents_from_compare`,
//! `validate_experiment`) and `ai_investigation.normalize_compare_payload`.
use super::pyx::{check_iterable, dict_items};
use crate::ai::evidence::pyv::{has, obj, py_float, raw, s, s_or, safe_int};
use crate::ai::investigation::case::enrich_hypotheses;
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip, upper};
use serde_json::{json, Map, Value};

type Dict = Map<String, Value>;

fn dict(pairs: Vec<(&str, Value)>) -> Dict {
    match obj(pairs) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

/// `explain_finding_payload(finding, level=, hypotheses=)`.
pub(super) fn explain_finding_payload(finding: Option<&Value>, level: &str, hypotheses: &[Value]) -> Dict {
    let lv = {
        let l = lower(strip(if level.is_empty() { "technical" } else { level }));
        if matches!(l.as_str(), "quick" | "technical" | "deep") { l } else { "technical".to_string() }
    };
    let Some(f) = finding.filter(|f| f.is_object()) else {
        return dict(vec![("ok", json!(false)), ("message", json!("No finding selected")), ("level", json!(lv))]);
    };
    let title = s_or(f, &["title", "id"], "Finding");
    let text = s(f, "text");
    let sev = s_or(f, &["severity"], "info");
    let task = s(f, "task");
    let evidence: Vec<Value> = match f.get("evidence") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let hyps = enrich_hypotheses(hypotheses, &evidence, &[]);
    let quick = format!("{}: {title}.{}", upper(&sev), if task.is_empty() { String::new() } else { format!(" Focus task {task}.") });
    let technical = strip(&format!(
        "{title} ({sev}). {text} Confirm the named Statistics section, then click Max / a scatter point to seek the timeline."
    ))
    .to_string();
    let deep = if hyps.is_empty() {
        technical.clone()
    } else {
        let names: Vec<String> = hyps.iter().take(4).map(|h| format!("{} [{}]", s(h, "hypothesis"), s(h, "status"))).collect();
        format!(
            "{technical} Leading hypotheses: {}. Call investigate → correlate_events → find_critical_path → \
             build_task_dependency_graph → analyze_temporal_causality → rank_root_causes → challenge_conclusion, \
             then verify jump:TIME inside the cursor window.",
            names.join("; ")
        )
    };
    let body = match lv.as_str() {
        "quick" => &quick,
        "deep" => &deep,
        _ => &technical,
    };
    let subject = match f.get("id").filter(|v| truthy(v)) {
        Some(id) => crate::ai::evidence::pyv::pystr(id),
        None => title.clone(),
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{lv} explanation of {subject}"))),
        ("level", json!(lv)),
        (
            "finding",
            obj(vec![
                ("id", raw(f, "id")),
                ("severity", json!(sev)),
                ("title", json!(title)),
                ("text", json!(text)),
                ("task", json!(task)),
                ("evidence", Value::Array(evidence)),
            ]),
        ),
        ("hypotheses", Value::Array(hyps)),
        ("explanation", json!(body)),
        ("levels", obj(vec![("quick", json!(quick)), ("technical", json!(technical)), ("deep", json!(deep))])),
    ])
}

/// `_is_hypothesis(item, index, hypothesis_id)`: whether `want` (in lower
/// case) names it by id, by its text or by its 1-based number.
fn is_hypothesis(h: &Value, i: usize, want: &str) -> bool {
    lower(&s_or(h, &["id"], &format!("h{}", i + 1))) == want
        || lower(strip(&s(h, "hypothesis"))) == want
        || (i + 1).to_string() == want
}

/// `has_hypothesis(hypotheses, hypothesis_id)`: whether one of them is the
/// one [`set_hypothesis_status`] would change.
pub(super) fn has_hypothesis(hypotheses: &[Value], hypothesis_id: &str) -> bool {
    let want = lower(strip(hypothesis_id));
    hypotheses.iter().enumerate().any(|(i, h)| h.is_object() && is_hypothesis(h, i, &want))
}

/// `set_hypothesis_status(hypotheses, hypothesis_id, status, reason=)`.
pub(super) fn set_hypothesis_status(hypotheses: &[Value], hypothesis_id: &str, status: &str, reason: &str) -> Vec<Value> {
    let want = lower(strip(hypothesis_id));
    let st = {
        let x = lower(strip(status));
        if matches!(x.as_str(), "supported" | "possible" | "rejected" | "need_evidence") { x } else { "need_evidence".to_string() }
    };
    let mut out = Vec::new();
    for (i, h) in hypotheses.iter().enumerate() {
        let Value::Object(m) = h else { continue };
        let mut item = m.clone();
        if is_hypothesis(h, i, &want) {
            item.insert("status".into(), json!(st));
            if !reason.is_empty() {
                item.insert("why".into(), json!(strip(reason)));
            }
            let conf = |default: i64| safe_int(&raw(h, "confidence"), default);
            match st.as_str() {
                "supported" => {
                    item.insert("confidence".into(), json!(conf(70).max(70)));
                }
                "rejected" => {
                    item.insert("confidence".into(), json!(conf(18).min(25)));
                }
                _ => {}
            }
        }
        out.push(Value::Object(item));
    }
    out
}

/// `experiment_percents_from_compare(compare)`: metric → signed percent, in
/// the order Python's dict gets its keys. `Err`: the `TypeError` of looping
/// over a `checks` / `rows` that is a number.
pub(super) fn experiment_percents_from_compare(compare: Option<&Value>) -> Result<Vec<(String, f64)>, String> {
    let empty = json!({});
    let mut data = compare.filter(|c| c.is_object()).unwrap_or(&empty);
    if let Some(inner @ Value::Object(_)) = data.get("data") {
        if !data.get("checks").is_some_and(truthy) {
            data = inner;
        }
    }
    let mut out: Vec<(String, f64)> = Vec::new();
    // `_store(raw_key, pct)` once `float(pct)` worked.
    let mut store = |raw_key: &str, value: f64| {
        let key = lower(strip(raw_key)).replace(' ', "_");
        if key.is_empty() {
            return;
        }
        match out.iter_mut().find(|(name, _)| *name == key) {
            Some(slot) => slot.1 = value,
            None => out.push((key, value)),
        }
    };
    for c in dict_items(data.get("checks"))? {
        let mut mid = strip(&s_or(c, &["id", "metric"], "")).to_string();
        let label = lower(&s(c, "label"));
        if mid.is_empty() {
            mid = if label.contains("migrat") {
                "migrations"
            } else if label.contains("block") {
                "blocking"
            } else if label.contains("execut") {
                "execution"
            } else {
                ""
            }
            .to_string();
        }
        if !has(c, "delta") {
            continue;
        }
        if s(c, "detail").contains('%') {
            if let Some(delta) = c.get("delta").and_then(py_float) {
                store(&mid, delta);
            }
            continue;
        }
        let (Some(cand), Some(base)) = (c.get("candidate").and_then(py_float), c.get("baseline").and_then(py_float)) else {
            continue;
        };
        if base != 0.0 {
            store(&mid, 100.0 * (cand - base) / base.abs());
        }
    }
    for r in dict_items(data.get("rows"))? {
        if !has(r, "delta_pct") {
            continue;
        }
        let field = s(r, "field");
        if !field.is_empty() && field != "count" && field != "total" {
            continue;
        }
        if let Some(pct) = r.get("delta_pct").and_then(py_float) {
            store(&s(r, "metric"), pct);
        }
    }
    Ok(out)
}

/// `float(v) if v is not None else None`, `None` too when `float()` raises.
fn opt_float(v: Option<&Value>) -> Option<f64> {
    v.and_then(py_float)
}

/// `validate_experiment(expected, actual)` over `(metric, value)` pairs:
/// expected deltas against measured ones, metric by metric.
pub(super) fn validate_experiment(expected: &[(String, Option<f64>)], actual: &[(String, Option<f64>)]) -> Dict {
    let mut keys: Vec<&String> = expected.iter().chain(actual).map(|(k, _)| k).collect();
    keys.sort();
    keys.dedup();
    let lookup = |pairs: &[(String, Option<f64>)], key: &str| pairs.iter().find(|(k, _)| k == key).and_then(|(_, v)| *v);
    let num = |x: Option<f64>| x.map_or(Value::Null, |f| json!(f));
    let mut rows: Vec<Value> = Vec::new();
    let (mut matched, mut disagreed) = (0i64, 0i64);
    for key in keys {
        let (e_n, a_n) = (lookup(expected, key), lookup(actual, key));
        let status = match (e_n, a_n) {
            (None, None) => "missing",
            (None, Some(_)) => "unspecified",
            (Some(_), None) => "unmeasured",
            (Some(e), Some(a)) => {
                let same_dir = (e == 0.0 && a.abs() < 5.0) || (e * a > 0.0) || (e.abs() < 5.0 && a.abs() < 8.0);
                let tol = {
                    let half = e.abs() * 0.5;
                    if half > 10.0 { half } else { 10.0 }
                };
                let close = (a - e).abs() <= tol;
                if same_dir {
                    matched += 1;
                    if close { "validated" } else { "partial" }
                } else {
                    disagreed += 1;
                    "disproved"
                }
            }
        };
        rows.push(obj(vec![("metric", json!(key)), ("expected", num(e_n)), ("actual", num(a_n)), ("status", json!(status))]));
    }
    let result = if rows.is_empty() {
        "INCONCLUSIVE"
    } else if disagreed != 0 && matched != 0 {
        "PARTIALLY VALIDATED"
    } else if disagreed != 0 {
        "DISPROVED"
    } else if matched != 0 {
        "VALIDATED"
    } else {
        "INCONCLUSIVE"
    };
    dict(vec![
        ("ok", json!(true)),
        ("result", json!(result)),
        ("rows", Value::Array(rows)),
        ("matched", json!(matched)),
        ("disagreed", json!(disagreed)),
        ("message", json!(format!("Experiment {result}"))),
    ])
}

/// A metric → percent dict of the tool arguments as `validate_experiment`
/// reads it.
pub(super) fn percents_of_args(v: Option<&Value>) -> Vec<(String, Option<f64>)> {
    match v {
        Some(Value::Object(m)) => m.iter().map(|(k, x)| (k.clone(), opt_float(Some(x)))).collect(),
        _ => Vec::new(),
    }
}

/// What `regression_localize` reads of `normalize_compare_payload(payload)`.
pub(super) struct ComparePayload {
    pub baseline_a: Value,
    pub candidate_b: Value,
    pub label_a: String,
    pub label_b: String,
}

/// `normalize_compare_payload(payload)`: the metric dicts of Baseline A and
/// Candidate B from a compare_performance payload or an older shape of it.
/// `Err`: the `TypeError` of `list(checks)` on a number.
pub(super) fn normalize_compare_payload(payload: Option<&Value>) -> Result<ComparePayload, String> {
    let empty = json!({});
    let mut d = payload.filter(|p| p.is_object()).unwrap_or(&empty);
    if let Some(inner @ Value::Object(_)) = d.get("data") {
        if !["checks", "baseline_a", "candidate_b"].iter().any(|k| d.get(*k).is_some_and(truthy)) {
            d = inner;
        }
    }
    // `_metrics(v)`.
    let metrics = |v: Option<&Value>| -> Value {
        let Some(Value::Object(m)) = v else { return json!({}) };
        match m.get("metrics") {
            Some(inner @ Value::Object(_)) => inner.clone(),
            _ => Value::Object(m.iter().filter(|(k, _)| *k != "metrics").map(|(k, x)| (k.clone(), x.clone())).collect()),
        }
    };
    // `d.get(k1)`, else the first of the older names that is not None.
    let pick = |keys: [&str; 3]| -> Option<&Value> {
        let present = |k: &str| d.get(k).filter(|v| !v.is_null());
        present(keys[0]).or_else(|| present(keys[1])).or_else(|| d.get(keys[2]))
    };
    let baseline_a = metrics(pick(["baseline_a", "baseline", "a"]));
    let candidate_b = metrics(pick(["candidate_b", "candidate", "b"]));
    check_iterable(d.get("checks"))?;
    Ok(ComparePayload {
        baseline_a,
        candidate_b,
        label_a: s_or(d, &["label_a"], "A"),
        label_b: s_or(d, &["label_b"], "B"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(v: Value) -> Vec<(String, Option<f64>)> {
        percents_of_args(Some(&v))
    }

    #[test]
    fn experiment_verdicts() {
        let r = validate_experiment(&pairs(json!({"migrations": -50, "blocking": "-30"})), &pairs(json!({"migrations": -42.5, "blocking": 12})));
        assert_eq!(r["result"], json!("PARTIALLY VALIDATED"));
        assert_eq!(
            r["rows"],
            json!([
                {"metric": "blocking", "expected": -30.0, "actual": 12.0, "status": "disproved"},
                {"metric": "migrations", "expected": -50.0, "actual": -42.5, "status": "validated"},
            ])
        );
        let r = validate_experiment(&pairs(json!({"x": [1], "y": null, "z": 3})), &pairs(json!({"y": 2})));
        assert_eq!(r["result"], json!("INCONCLUSIVE"));
        let st: Vec<&str> = r["rows"].as_array().unwrap().iter().map(|x| x["status"].as_str().unwrap()).collect();
        assert_eq!(st, ["missing", "unspecified", "unmeasured"]);
        assert_eq!(validate_experiment(&[], &[])["message"], json!("Experiment INCONCLUSIVE"));
    }

    #[test]
    fn percents_from_compare_shapes() {
        let cmp = json!({"ok": true, "data": {"checks": [
            {"id": "migrations", "detail": "-85.8% (threshold 20%)", "candidate": 610, "baseline": 4282, "delta": -85.75},
            {"id": "load_balance", "detail": "Δ score -7.2", "candidate": 86.0, "baseline": 93.0, "delta": 7.0},
            {"id": "migrated_tasks", "detail": "-41.9%", "delta": "-41.9"},
            {"label": "Blocking total", "detail": "", "candidate": "3", "baseline": 4, "delta": 1},
            {"id": "zero", "candidate": 1, "baseline": 0, "delta": 1},
            {"id": "none", "detail": "5%"},
        ], "rows": [
            {"metric": "Execution", "field": "avg", "delta_pct": 9},
            {"metric": "Mutex Hold", "field": "total", "delta_pct": 2.5},
        ]}});
        let got = experiment_percents_from_compare(Some(&cmp)).unwrap();
        let names: Vec<&str> = got.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["migrations", "load_balance", "migrated_tasks", "blocking", "mutex_hold"]);
        // Fewer migrated tasks are not fewer migrations.
        assert_eq!((got[0].1, got[2].1), (-85.75, -41.9));
        assert_eq!(got[3].1, -25.0);
        assert!(experiment_percents_from_compare(None).unwrap().is_empty());
        assert_eq!(experiment_percents_from_compare(Some(&json!({"checks": 3}))).unwrap_err(), "'int' object is not iterable");
    }

    #[test]
    fn compare_payload_shapes() {
        let n = normalize_compare_payload(Some(&json!({"data": {"baseline_a": {"migrations": 1}, "candidate_b": {"metrics": {"migrations": 4}, "x": 1}}}))).unwrap();
        assert_eq!(n.baseline_a, json!({"migrations": 1}));
        assert_eq!(n.candidate_b, json!({"migrations": 4}));
        let n = normalize_compare_payload(Some(&json!({"baseline": {"metrics": 5, "m": 2}, "b": {"m": 3}, "label_b": "new"}))).unwrap();
        assert_eq!(n.baseline_a, json!({"m": 2}));
        assert_eq!(n.candidate_b, json!({"m": 3}));
        assert_eq!((n.label_a.as_str(), n.label_b.as_str()), ("A", "new"));
        let n = normalize_compare_payload(None).unwrap();
        assert_eq!(n.baseline_a, json!({}));
        assert!(normalize_compare_payload(Some(&json!({"checks": 1.5}))).is_err());
    }

    #[test]
    fn hypothesis_status_by_id_name_or_number() {
        let hyps = vec![
            json!({"id": "h1", "hypothesis": "Core thrashing", "why": "w", "status": "possible", "confidence": 40}),
            json!({"id": "h2", "hypothesis": "Missing pin", "why": "w2", "status": "need_evidence", "confidence": 18}),
        ];
        let r = set_hypothesis_status(&hyps, " H1 ", "supported", "");
        assert_eq!(r[0]["status"], json!("supported"));
        assert_eq!(r[0]["confidence"], json!(70));
        assert_eq!(r[0]["why"], json!("w"));
        let r = set_hypothesis_status(&hyps, "missing PIN", "rejected", " seen pinned ");
        assert_eq!(r[1], json!({"id": "h2", "hypothesis": "Missing pin", "why": "seen pinned", "status": "rejected", "confidence": 18}));
        let r = set_hypothesis_status(&hyps, "2", "bogus", "");
        assert_eq!(r[1]["status"], json!("need_evidence"));
        assert_eq!(set_hypothesis_status(&hyps, "h9", "possible", ""), hyps);
    }

    #[test]
    fn explanation_without_a_finding() {
        let r = explain_finding_payload(None, "DEEP ", &[]);
        assert_eq!(Value::Object(r), json!({"ok": false, "message": "No finding selected", "level": "deep"}));
    }
}
