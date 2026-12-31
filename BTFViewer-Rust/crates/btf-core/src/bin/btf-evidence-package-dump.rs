//! `btf-evidence-package-dump --input PY.json -o OUT.json`
//!
//! Rust side of tools/evidence_package_parity.sh: replays every case that
//! tools/evidence_package_dump.py recorded through `btf_core::trace_health`,
//! `btf_core::investigation_findings` and `btf_core::evidence_package`, and
//! writes the same output strings (`json.dumps(x, ensure_ascii=False,
//! sort_keys=True)`, the saved file text, token count, preview).
//!
//! A case with a trace and Analysis Findings is run twice: `out` from this
//! port's own findings (`ai::context::build_context`, as the viewer does) and
//! `out_fed` from the Python findings recorded in the case, so a mismatch
//! shows whether the findings or the pipeline differ.
use std::collections::HashMap;

use btf_core::ai::context::{build_context, ViewerState};
use btf_core::ai::pyjson::{dumps, Opts};
use btf_core::evidence_package::{self as ep, PackageInput};
use btf_core::investigation_findings as inf;
use btf_core::trace_health as th;
use btf_core::BtfTrace;
use serde_json::{json, Map, Value};

fn sort_keys(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sort_keys(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

/// `json.dumps(x, ensure_ascii=False, sort_keys=True)`.
fn j(v: &Value) -> Value {
    json!(dumps(&sort_keys(v), Opts::DEFAULT_UTF8))
}

fn opt_i64(v: &Value) -> Option<i64> {
    v.as_i64()
}

fn range_of(v: &Value) -> Option<(i64, i64)> {
    let a = v.as_array()?;
    Some((a.first()?.as_i64()?, a.get(1)?.as_i64()?))
}

struct Traces(HashMap<String, BtfTrace>);

impl Traces {
    fn get(&mut self, path: &str) -> &BtfTrace {
        self.0.entry(path.to_string()).or_insert_with(|| btf_core::parse_btf(path, None).expect("parse trace"))
    }
}

/// `ai_dump.build_context(trace, lo, hi)["findings"]` (Statistics scope).
fn own_findings(t: &BtfTrace, scope: Option<(i64, i64)>) -> Vec<Value> {
    let mut vs = ViewerState::default();
    if let Some((lo, hi)) = scope {
        vs.cursors = vec![lo, hi];
        if hi > lo {
            vs.stats_range = Some((lo, hi, 2));
        }
    }
    build_context(Some(t), &vs).findings
}

fn health_outputs(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>, formatted: bool) -> Value {
    let f = |v: i64| format!("<{v}ns>");
    let fmt: th::FormatNs = if formatted { Some(&f) } else { None };
    let res = th::build_trace_health_result(Some(t), lo, hi, fmt);
    json!({
        "result": j(&res),
        "summary": th::trace_health_summary(Some(&res)),
        "lines": j(&json!(th::metric_availability_lines(&res))),
        "quality": j(&json!(th::collect_trace_quality_warnings(t))),
    })
}

fn findings_outputs(raw: &[Value], span: Option<i64>, dedupe: bool) -> Value {
    let built = inf::build_investigation_findings(raw, span, dedupe);
    let normalized: Vec<Value> = raw.iter().filter(|f| f.is_object()).map(|f| inf::normalize_investigation_finding(f, span)).collect();
    let export: Vec<Value> = built.iter().map(inf::investigation_finding_export).collect();
    json!({
        "normalized": j(&Value::Array(normalized)),
        "built": j(&Value::Array(built)),
        "export": j(&Value::Array(export)),
    })
}

fn package_outputs(pkg: &Value) -> Value {
    json!({
        "package": j(pkg),
        "file": ep::file_json(pkg),
        "tokens": ep::estimate_tokens(pkg),
        "size": j(&ep::evidence_package_size(pkg)),
        "preview": ep::format_evidence_package_preview(pkg),
    })
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// A recorded `build_evidence_package(**kw)` (analysis_range as `[lo, hi]`).
fn package_from_kwargs(kw: &Value) -> Value {
    let s = |k: &str| kw.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (question, scope, trace_name) = (s("question"), s("scope"), s("trace_name"));
    let findings = arr(&kw["findings"]);
    let entities = strs(&kw["entities"]);
    let cores = strs(&kw["cores"]);
    let statistics = arr(&kw["statistics"]);
    let event_context = arr(&kw["event_context"]);
    let present = |k: &str| kw.get(k).filter(|v| !v.is_null());
    ep::build_evidence_package(&PackageInput {
        question: &question,
        scope: &scope,
        analysis_range: range_of(&kw["analysis_range"]),
        trace_name: &trace_name,
        trace_summary: present("trace_summary"),
        health: present("health"),
        findings: &findings,
        investigation: present("investigation"),
        entities: &entities,
        cores: &cores,
        statistics: &statistics,
        event_context: &event_context,
        redact_names: kw.get("redact_names").and_then(Value::as_bool).unwrap_or(false),
        task_names: &strs(&kw["task_names"]),
    })
}

/// `MainWindow._notebook_evidence_package` for one recorded combination.
fn notebook_package(t: &BtfTrace, path: &str, c: &Value, raw: &[Value]) -> Value {
    let mut cursors: Vec<i64> = c["cursors"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let n = cursors.len();
    cursors.sort();
    let rng = if n >= 2 { Some((cursors[0], cursors[n - 1])) } else { None };
    let pkg = ep::notebook_evidence_package(&ep::NotebookPackageArgs {
        trace: t,
        trace_path: path,
        cursor_range: rng,
        n_cursors: n,
        raw_findings: raw,
        investigation: c.get("investigation").filter(|v| !v.is_null()),
        question: c["question"].as_str().unwrap_or(""),
        redact_names: c["redact"].as_bool().unwrap_or(false),
    });
    package_outputs(&pkg)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let (Some(input), Some(out_path)) = (arg("--input"), arg("-o")) else {
        eprintln!("usage: btf-evidence-package-dump --input PY.json -o OUT.json");
        std::process::exit(2);
    };
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&input).expect("read input")).expect("parse input");
    let mut traces = Traces(HashMap::new());
    let mut out_cases: Vec<Value> = vec![];
    for c in doc["cases"].as_array().into_iter().flatten() {
        let kind = c["kind"].as_str().unwrap_or("");
        let mut rec = Map::new();
        rec.insert("label".into(), c["label"].clone());
        rec.insert("kind".into(), json!(kind));
        match kind {
            "health" => {
                let t = traces.get(c["trace"].as_str().unwrap());
                rec.insert("out".into(), health_outputs(t, opt_i64(&c["lo"]), opt_i64(&c["hi"]), c["formatted"].as_bool().unwrap_or(false)));
            }
            "health_none" => {
                let res = th::build_trace_health_result(None, None, None, None);
                rec.insert("out".into(), json!({"result": j(&res), "summary": th::trace_health_summary(Some(&res))}));
            }
            "summary" => {
                let t = traces.get(c["trace"].as_str().unwrap());
                let s = ep::trace_summary_json(t, opt_i64(&c["lo"]), opt_i64(&c["hi"]));
                rec.insert("out".into(), json!({"summary": j(&s)}));
            }
            "findings" => {
                let span = opt_i64(&c["total_span_ns"]);
                let dedupe = c["dedupe"].as_bool().unwrap_or(true);
                let raw = arr(&c["raw"]);
                rec.insert("out_fed".into(), findings_outputs(&raw, span, dedupe));
                if let Some(path) = c.get("trace").and_then(Value::as_str) {
                    let t = traces.get(path);
                    let own = own_findings(t, range_of(&c["scope"]));
                    rec.insert("out".into(), findings_outputs(&own, span, dedupe));
                } else {
                    rec.insert("out".into(), findings_outputs(&raw, span, dedupe));
                }
            }
            "measured" => {
                let vals = inf::parse_measured_values(c["text"].as_str().unwrap_or(""));
                rec.insert("out".into(), json!({"values": j(&Value::Array(vals))}));
            }
            "package" => {
                let pkg = package_from_kwargs(&c["input"]);
                rec.insert("out".into(), package_outputs(&pkg));
            }
            "notebook" => {
                let path = c["trace"].as_str().unwrap().to_string();
                let t = traces.get(&path);
                let own = own_findings(t, range_of(&c["stats_scope"]));
                rec.insert("out".into(), notebook_package(t, &path, c, &own));
                rec.insert("out_fed".into(), notebook_package(t, &path, c, &arr(&c["raw"])));
            }
            other => {
                eprintln!("unknown case kind {other}");
                std::process::exit(2);
            }
        }
        out_cases.push(Value::Object(rec));
    }
    std::fs::write(&out_path, serde_json::to_string(&json!({"cases": out_cases})).unwrap()).expect("write output");
}
