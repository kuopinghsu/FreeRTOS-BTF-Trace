//! `btf-ai-exec-dump TRACE --spec PY.json -o OUT.json`
//!
//! Rust side of tools/ai_exec_trace_parity.sh: reads the case list written by
//! tools/ai_exec_trace_dump.py and replaces each case's "result" with
//! `btf_core::ai::exec_trace::{query_raw_metric, search_timeline_hits}`.
use btf_core::ai::exec_trace::{query_raw_metric, search_timeline_hits};
use serde_json::Value;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut trace, mut spec, mut out) = (None, None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => {
                spec = next;
                i += 1;
            }
            "-o" => {
                out = next;
                i += 1;
            }
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    let (Some(path), Some(spec), Some(out)) = (trace, spec, out) else {
        eprintln!("usage: btf-ai-exec-dump TRACE --spec PY.json -o OUT.json");
        std::process::exit(2);
    };
    let t = btf_core::parse_btf(&path, None).unwrap_or_else(|e| {
        eprintln!("error: failed to parse trace: {e}");
        std::process::exit(1)
    });
    let mut py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let ftext = py["findings_text"].as_str().unwrap_or("").to_string();
    if let Some(cases) = py["raw_metric"].as_array_mut() {
        for c in cases {
            let res = query_raw_metric(
                &t,
                c["task"].as_str().unwrap_or(""),
                c["metric"].as_str().unwrap_or(""),
                c["lo"].as_i64(),
                c["hi"].as_i64(),
                &ftext,
            );
            c["result"] = res;
        }
    }
    if let Some(cases) = py["search"].as_array_mut() {
        for c in cases {
            let anns: Vec<(i64, String)> = c["annotations"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| (p[0].as_i64().unwrap_or(0), p[1].as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let res = search_timeline_hits(
                &t,
                c["query"].as_str().unwrap_or(""),
                c["mode"].as_str().unwrap_or(""),
                &anns,
            );
            c["result"] = res;
        }
    }
    std::fs::write(&out, serde_json::to_string_pretty(&py).expect("json")).expect("write");
}
