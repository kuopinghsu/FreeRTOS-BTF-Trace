//! `btf-html-report TRACE [-o OUT.html] [--lo L --hi H] [--anonymize] [--stamp S]`
//! `btf-html-report --cases DIR`
//!
//! Writes the Statistics HTML report like
//! `python -m btf_viewer_pkg report TRACE --html OUT.html`. The second form
//! renders every case of `DIR/cases.json` (written by
//! tools/html_report_dump.py) to `DIR/CASE.rs.html`; see
//! tools/html_report_parity.sh.

use btf_core::report::{statistics_html, ReportInput};
use btf_core::BtfTrace;
use serde_json::Value;
use std::path::Path;

fn load(path: &str) -> BtfTrace {
    btf_core::parse_btf(path, None).unwrap_or_else(|e| {
        eprintln!("error: failed to parse trace: {e}");
        std::process::exit(1);
    })
}

fn base_name(path: &str) -> String {
    Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "trace".into())
}

fn run_cases(dir: &str) {
    let dir = Path::new(dir);
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("cases.json")).expect("read cases.json")).expect("cases.json");
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let path = text(&meta["trace"]);
    let trace = load(&path);
    for (name, case) in meta["cases"].as_object().expect("cases") {
        let mut cursors: Vec<i64> = case["cursors"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        cursors.sort_unstable();
        btf_core::plot::misc::load_tag_settings(&trace, &case["tags"].to_string());
        let input = ReportInput {
            stats_range: match cursors[..] {
                [lo, .., hi] if hi > lo => Some((lo, hi, cursors.len())),
                _ => None,
            },
            cpu_budget_pct: case["cpu_budget_pct"].as_f64().unwrap_or(0.0),
            task_deadlines_ns: case["task_deadlines_ns"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), v.as_i64()?)))
                .collect(),
            investigation: Some(&case["investigation"]).filter(|v| !v.is_null()),
            anonymize: case["anonymize"].as_bool().unwrap_or(false),
            filter_label: text(&case["filter_label"]),
            sans_font_family: text(&meta["sans"]),
            mono_font_family: text(&meta["mono"]),
            ..ReportInput::new(&trace, base_name(&path), text(&meta["stamp"]))
        };
        std::fs::write(dir.join(format!("{name}.rs.html")), statistics_html(&input)).expect("write html");
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut trace, mut out, mut stamp) = (None, None, String::new());
    let (mut lo, mut hi, mut anonymize) = (None, None, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--cases" => return run_cases(&args.next().unwrap_or_default()),
            "-o" => out = args.next(),
            "--lo" => lo = args.next().and_then(|s| s.parse::<i64>().ok()),
            "--hi" => hi = args.next().and_then(|s| s.parse::<i64>().ok()),
            "--stamp" => stamp = args.next().unwrap_or_default(),
            "--anonymize" => anonymize = true,
            _ => trace = Some(a),
        }
    }
    let Some(path) = trace else {
        eprintln!(
            "usage: btf-html-report TRACE [-o OUT.html] [--lo L --hi H] [--anonymize] [--stamp S]\n       btf-html-report --cases DIR"
        );
        std::process::exit(2);
    };
    let t = load(&path);
    let mut input = ReportInput::new(&t, base_name(&path), stamp);
    input.stats_range = lo.zip(hi).filter(|(a, b)| b > a).map(|(a, b)| (a, b, 2));
    input.anonymize = anonymize;
    let html = statistics_html(&input);
    match out {
        Some(p) => std::fs::write(&p, html).expect("write html"),
        None => print!("{html}"),
    }
}
