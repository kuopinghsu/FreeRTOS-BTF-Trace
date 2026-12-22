//! `btf-ai-investigation-dump --spec PY.json [TRACE [--lo L --hi H]] -o OUT.json`
//!
//! Rust side of tools/ai_investigation_parity.sh: reads the case matrix
//! written by tools/ai_investigation_dump.py and runs every case through
//! `btf_core::ai::investigation`. Trace groups rebuild the Analysis Findings
//! from TRACE (`ai::context::build_context`) and use those, so the findings
//! themselves are checked too; synthetic groups use the spec's findings.
use btf_core::ai::{self, context, investigation as inv};
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut trace, mut spec, mut out) = (None, None, None);
    let (mut lo, mut hi) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => { spec = next; i += 1; }
            "-o" => { out = next; i += 1; }
            "--lo" => { lo = next.and_then(|s| s.parse::<i64>().ok()); i += 1; }
            "--hi" => { hi = next.and_then(|s| s.parse::<i64>().ok()); i += 1; }
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    let (Some(spec), Some(out)) = (spec, out) else {
        eprintln!("usage: btf-ai-investigation-dump --spec PY.json [TRACE [--lo L --hi H]] -o OUT.json");
        std::process::exit(2);
    };
    let py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let trace_findings: Option<Vec<Value>> = trace.as_ref().map(|path| {
        let t = btf_core::parse_btf(path, None).unwrap_or_else(|e| {
            eprintln!("error: failed to parse trace: {e}");
            std::process::exit(1)
        });
        let mut vs = context::ViewerState::default();
        if let (Some(a), Some(b)) = (lo, hi) {
            vs.cursors = vec![a, b];
            if b > a {
                vs.stats_range = Some((a, b, 2));
            }
        }
        context::build_context(Some(&t), &vs).findings
    });
    let mut groups = vec![];
    for g in py["groups"].as_array().cloned().unwrap_or_default() {
        let findings: Vec<Value> = if g["source"] == "trace" {
            trace_findings.clone().unwrap_or_else(|| {
                eprintln!("error: spec has a trace group but no TRACE was given");
                std::process::exit(2)
            })
        } else {
            g["findings"].as_array().cloned().unwrap_or_default()
        };
        let mut cases = vec![];
        for c in g["cases"].as_array().cloned().unwrap_or_default() {
            let a = &c["args"];
            let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
            let n = |k: &str| a[k].as_i64();
            let result = match c["tool"].as_str().unwrap_or("") {
                "investigate" => inv::investigate_finding(&findings, &s("finding_id"), n("depth").unwrap_or(0)),
                "detect_anomalies" => inv::detect_anomalies_finding(&findings, n("limit").unwrap_or(0)),
                "suggest_scope" => inv::suggest_scope_tool(&s("question"), &findings, n("cursor_lo"), n("cursor_hi")),
                "challenge_conclusion" => inv::challenge_conclusion_tool(&s("conclusion"), &findings),
                "summarize_investigation_context" => {
                    let tools_run: Vec<String> = a["tools_run"]
                        .as_array()
                        .map(|v| v.iter().map(ai::pyjson::py_str).collect())
                        .unwrap_or_default();
                    inv::summarize_investigation_context_tool(&findings, &tools_run, &s("conclusion"))
                }
                other => json!({"error": format!("unknown tool {other}")}),
            };
            cases.push(json!({"tool": c["tool"], "args": c["args"], "result": result}));
        }
        groups.push(json!({"name": g["name"], "source": g["source"], "findings": findings, "cases": cases}));
    }
    let doc = json!({"trace": trace, "lo": lo, "hi": hi, "groups": groups});
    std::fs::write(&out, ai::pyjson::dumps(&doc, ai::pyjson::Opts::INDENT2_UTF8)).expect("write");
}
