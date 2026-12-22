//! `verify_rules.py`: a trace checked against a JSON rule file.
use crate::ai::benchmark::pyerr::json_loads;
use crate::ai::investigation::py::py_float;
use crate::ai::pyjson::py_str;
use crate::ai::truthy;
use crate::compare::pyfmt::{fixed, lower, str_repr, strip};
use crate::timefmt::to_ns;
use serde_json::{json, Map, Value};

pub const EXIT_FAIL: i32 = 1;
pub const EXIT_INPUT: i32 = 2;
const SCHEMA_VERSION: i64 = 1;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Time,
    Status,
}

const TRACE_METRICS: [(&str, Kind); 14] = [
    ("span_ns", Kind::Time),
    ("tasks", Kind::Number),
    ("segments", Kind::Number),
    ("sti_events", Kind::Number),
    ("context_switches", Kind::Number),
    ("gap_avg_ns", Kind::Time),
    ("gap_max_ns", Kind::Time),
    ("migrations", Kind::Number),
    ("migrated_tasks", Kind::Number),
    ("load_balance_score", Kind::Number),
    ("load_balance_sigma", Kind::Number),
    ("tick_health", Kind::Status),
    ("tick_count", Kind::Number),
    ("missed_ticks", Kind::Number),
];
const DERIVED_METRICS: [&str; 2] = ["trace_health", "migration_rate_per_s"];
const HEALTH_RANKS: [&str; 3] = ["pass", "caution", "insufficient"];
const UNITS: [(&str, f64); 4] = [("ns", 1.0), ("us", 1e3), ("ms", 1e6), ("s", 1e9)];

pub fn supported_metrics() -> Vec<&'static str> {
    let mut all: Vec<&str> = TRACE_METRICS.iter().map(|m| m.0).chain(DERIVED_METRICS).collect();
    all.sort_unstable();
    all
}

pub struct Rule {
    metric: String,
    entity: String,
    severity: &'static str,
    label: String,
    /// The limit and, for `minimum_us` and the like, its unit in ns.
    min: Option<(f64, Option<f64>)>,
    max: Option<(f64, Option<f64>)>,
    expect: Option<Vec<String>>,
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).filter(|v| truthy(v)).map(|v| strip(&py_str(v)).to_string()).unwrap_or_default()
}

/// `f"{v!r}"`
fn repr(v: &Value) -> String {
    match v {
        Value::String(s) => str_repr(s),
        other => py_str(other),
    }
}

pub fn parse_rules(raw: &str) -> Result<Vec<Rule>, String> {
    let obj: Value = json_loads(raw).map_err(|e| format!("rule file is not valid JSON: {e}"))?;
    if !obj.is_object() {
        return Err("rule file must be a JSON object".into());
    }
    if let Some(v) = obj.get("schema_version") {
        if v.as_f64() != Some(SCHEMA_VERSION as f64) {
            return Err(format!("unsupported rule schema_version {} (expected {SCHEMA_VERSION})", repr(v)));
        }
    }
    match obj.get("rules").and_then(Value::as_array) {
        Some(rules) if !rules.is_empty() => rules.iter().enumerate().map(|(i, r)| normalize_rule(r, i + 1)).collect(),
        _ => Err("rule file has no 'rules' array".into()),
    }
}

fn normalize_rule(r: &Value, n: usize) -> Result<Rule, String> {
    if !r.is_object() {
        return Err(format!("rule #{n} is not an object"));
    }
    let metric = text(r, "metric");
    if metric.is_empty() {
        return Err(format!("rule #{n} has no 'metric'"));
    }
    let limit = |short: &str, long: &str| -> Result<Option<(f64, Option<f64>)>, String> {
        let plain = r.get(short).or_else(|| r.get(long)).map(|v| (v, None));
        let with_unit = UNITS.iter().filter_map(|(u, k)| Some((r.get(format!("{long}_{u}"))?, Some(*k)))).next_back();
        match with_unit.or(plain).filter(|(v, _)| !v.is_null()) {
            None => Ok(None),
            Some((v, k)) => match py_float(v) {
                Some(x) => Ok(Some((x, k))),
                None => Err(format!("rule #{n} ({metric}): {short} is not a number: {}", repr(v))),
            },
        }
    };
    let expect = match (r.get("expect").filter(|v| !v.is_null()), r.get("expect_one_of").and_then(Value::as_array)) {
        (Some(v), _) => Some(vec![py_str(v)]),
        (None, Some(all)) if !all.is_empty() => Some(all.iter().map(py_str).collect()),
        _ => None,
    };
    let (min, max) = (limit("min", "minimum")?, limit("max", "maximum")?);
    if expect.is_none() && min.is_none() && max.is_none() {
        return Err(format!("rule #{n} ({metric}) has no threshold (min / max / minimum_us / maximum_us / expect / expect_one_of)"));
    }
    Ok(Rule {
        entity: text(r, "entity"),
        severity: match lower(&text(r, "severity")).as_str() {
            "info" => "info",
            "warning" => "warning",
            _ => "error",
        },
        label: text(r, "label"),
        min,
        max,
        expect,
        metric,
    })
}

/// `_canonical_metric`: the summary's key, its kind and the unit the rule's
/// name asks for (`gap_max_us`).
fn canonical(name: &str) -> Option<(&'static str, Kind, f64)> {
    let find = |n: &str| TRACE_METRICS.iter().find(|m| m.0 == n).copied();
    if let Some((k, kind)) = find(name) {
        return Some((k, kind, 1.0));
    }
    let (base, unit) = if let Some(b) = name.strip_suffix("_us") {
        (b, 1e3)
    } else if let Some(b) = name.strip_suffix("_ms") {
        (b, 1e6)
    } else {
        (name, 1.0)
    };
    find(base).or_else(|| find(&format!("{base}_ns"))).map(|(k, kind)| (k, kind, unit))
}

/// `snapshot_in_ns`: the summary with its times in ns.
pub fn snapshot_in_ns(snapshot: &Value, time_scale: &str) -> Value {
    let mut out = snapshot.clone();
    for (key, kind) in TRACE_METRICS {
        if kind == Kind::Time {
            if let Some(v) = out.get(key).and_then(Value::as_f64) {
                out[key] = json!(to_ns(v, time_scale));
            }
        }
    }
    out
}

fn num(v: f64) -> String {
    if v == v.trunc() {
        return format!("{:.0}", v + 0.0); // no "-0"
    }
    fixed(v, 3).trim_end_matches('0').trim_end_matches('.').to_string()
}

struct Outcome {
    status: &'static str,
    value: Value,
    message: String,
}

fn check(rule: &Rule, snapshot: &Value, health: &Value) -> Outcome {
    let out = |status, value, message: String| Outcome { status, value, message };
    let canon = canonical(&rule.metric);
    if !rule.entity.is_empty() && canon.is_none() && !DERIVED_METRICS.contains(&rule.metric.as_str()) {
        let message = format!("per-entity metric '{}' for '{}' is not supported by verify yet", rule.metric, rule.entity);
        return out("error", Value::Null, message);
    }
    if rule.metric == "tick_health" {
        let actual = text(snapshot, "tick_health");
        let want = rule.expect.clone().unwrap_or_default();
        let (status, message) = if want.is_empty() {
            ("error", format!("metric '{}' needs expect / expect_one_of", rule.metric))
        } else if actual.is_empty() {
            ("error", "insufficient data for this metric".into())
        } else if !want.contains(&actual) {
            ("fail", format!("{} not in {}", str_repr(&actual), py_str(&json!(want))))
        } else {
            ("pass", String::new())
        };
        return out(status, json!(actual), message);
    }
    if rule.metric == "trace_health" {
        let status = lower(&text(health, "status"));
        let value = if status.is_empty() { Value::Null } else { json!(status) };
        let Some(rank) = HEALTH_RANKS.iter().position(|s| *s == status) else {
            return out("error", value, "trace health was not computed".into());
        };
        if let Some(want) = &rule.expect {
            let want: Vec<String> = want.iter().map(|s| lower(s)).collect();
            return if want.contains(&status) {
                out("pass", value, String::new())
            } else {
                out("fail", value, format!("structural health {} not in {}", str_repr(&status), py_str(&json!(want))))
            };
        }
        let limit = rule.max.map_or(1, |(x, _)| x as i64);
        return if rank as i64 > limit {
            out("fail", value, format!("structural health {} worse than the allowed rank {limit}", str_repr(&status)))
        } else {
            out("pass", value, String::new())
        };
    }
    let mut unit = None;
    let value = if rule.metric == "migration_rate_per_s" {
        let get = |k: &str| snapshot.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        if get("span_ns") <= 0.0 {
            return out("error", Value::Null, "trace span is zero".into());
        }
        get("migrations") / (get("span_ns") / 1e9)
    } else {
        let Some((key, kind, k)) = canon else {
            return out("error", Value::Null, format!("unknown metric '{}'", rule.metric));
        };
        match snapshot.get(key) {
            None | Some(Value::Null) => return out("error", Value::Null, "insufficient data for this metric".into()),
            Some(_) if kind == Kind::Status => return out("error", Value::Null, "metric could not be resolved".into()),
            Some(v) => {
                let v = v.as_f64().unwrap_or(0.0);
                if kind == Kind::Time {
                    unit = Some(k);
                    v / k
                } else {
                    v
                }
            }
        }
    };
    // A `maximum_us` limit in the unit the metric's own name says.
    let limit = |l: Option<(f64, Option<f64>)>| {
        l.map(|(x, u)| match (u, unit) {
            (Some(u), Some(own)) => x * u / own,
            _ => x,
        })
    };
    match (limit(rule.min), limit(rule.max)) {
        (Some(lo), _) if value < lo => out("fail", json!(value), format!("{} < min {}", num(value), num(lo))),
        (_, Some(hi)) if value > hi => out("fail", json!(value), format!("{} > max {}", num(value), num(hi))),
        _ => out("pass", json!(value), String::new()),
    }
}

/// `run_verification`
pub fn run(snapshot: &Value, health: &Value, rules: &[Rule], strict: bool) -> Value {
    let (mut passed, mut failed, mut errored, mut blocking) = (0, 0, 0, 0);
    let mut results = vec![];
    for r in rules {
        let o = check(r, snapshot, health);
        match o.status {
            "pass" => passed += 1,
            "fail" => {
                failed += 1;
                blocking += (r.severity == "error" || (strict && r.severity == "warning")) as i64;
            }
            _ => errored += 1,
        }
        results.push(json!({
            "metric": r.metric,
            "entity": r.entity,
            "severity": r.severity,
            "label": if r.label.is_empty() { &r.metric } else { &r.label },
            "status": o.status,
            "value": o.value,
            "message": o.message,
        }));
    }
    let exit = if errored > 0 { EXIT_INPUT } else if blocking > 0 { EXIT_FAIL } else { 0 };
    json!({
        "results": results, "passed": passed, "failed": failed, "errored": errored,
        "blocking": blocking, "exit_code": exit, "strict": strict,
    })
}

/// `format_verification_report`
pub fn format_report(result: &Value, title: &str) -> String {
    let mut lines = vec![];
    if !title.is_empty() {
        lines.push(format!("Verify: {title}"));
    }
    let s = |r: &Map<String, Value>, k: &str| r[k].as_str().unwrap_or_default().to_string();
    for r in result["results"].as_array().into_iter().flatten().filter_map(Value::as_object) {
        let tag = match r["status"].as_str() {
            Some("pass") => "PASS",
            Some("fail") => "FAIL",
            _ => "DATA",
        };
        let value = match &r["value"] {
            Value::Null => "—".into(),
            Value::String(v) => v.clone(),
            v => num(v.as_f64().unwrap_or(0.0)),
        };
        let around = |open: &str, text: String, close: &str| if text.is_empty() { text } else { format!("{open}{text}{close}") };
        lines.push(format!(
            "  {tag}  {}{} = {value}  ({}){}",
            s(r, "label"),
            around(" [", s(r, "entity"), "]"),
            s(r, "severity"),
            around("  ", s(r, "message"), "")
        ));
    }
    lines.push(format!(
        "  {} passed, {} failed, {} data error(s) → exit {}\n",
        result["passed"], result["failed"], result["errored"], result["exit_code"]
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(rule: Value, snapshot: Value) -> Value {
        let rules = parse_rules(&json!({"rules": [rule]}).to_string()).unwrap();
        run(&snapshot, &json!({"status": "caution"}), &rules, false)["results"][0].clone()
    }

    #[test]
    fn units() {
        let snap = snapshot_in_ns(&json!({"gap_max_ns": 17, "span_ns": 700_000, "migrations": 7}), "us");
        let status = |rule: Value| one(rule, snap.clone())["status"].as_str().unwrap().to_string();
        assert_eq!(one(json!({"metric": "gap_max_us", "max": 50}), snap.clone())["value"], json!(17.0));
        assert_eq!(status(json!({"metric": "gap_max_us", "maximum_ms": 0.01})), "fail");
        assert_eq!(status(json!({"metric": "span_ns", "minimum_ms": 100, "maximum_s": 1})), "pass");
        assert_eq!(one(json!({"metric": "migration_rate_per_s", "max": 9}), snap.clone())["message"], "10 > max 9");
    }

    #[test]
    fn bad_rules() {
        let err = |v: Value| parse_rules(&v.to_string()).err().unwrap();
        assert!(err(json!([])).contains("must be a JSON object"));
        assert!(err(json!({"rules": []})).contains("no 'rules' array"));
        assert!(err(json!({"rules": [{"metric": "tasks"}]})).contains("has no threshold"));
        assert!(err(json!({"rules": [{"metric": "tasks", "max": "high"}]})).contains("max is not a number: 'high'"));
        assert!(err(json!({"schema_version": 2, "rules": [1]})).contains("schema_version 2"));
    }

    #[test]
    fn numbers() {
        assert_eq!([num(12.0), num(12.3456), num(0.5), num(-3.0)], ["12", "12.346", "0.5", "-3"]);
    }
}
