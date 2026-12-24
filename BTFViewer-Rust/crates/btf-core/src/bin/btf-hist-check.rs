//! Histogram / scatter-axis parity check against `tools/plot_dump.py`.
//!
//!   btf-hist-check TRACE PY.jsonl [PY2.jsonl ...] [--ts SCALE] [--tags] [--show N]
//!
//! For every record with points, recomputes `plot::hist::build_model(ys, …, None)`
//! in the four scale modes and `scatter_stats` / `scatter_axis` from the
//! Python `xs` / `ys`, and compares them field by field with the Python
//! `hist` / `scatter` values (numbers as f64 equality — Python ints compare
//! as floats; strings exactly). The time scale is read from TRACE (parsed with
//! `btf_core::parse_btf`) unless `--ts` is given (then TRACE may be omitted).
//!
//! `tag` plots go through the `misc` tag helpers (`format_tag_value`,
//! `tag_axis_bounds` / `tag_transform` / `tag_inverse`). Unless `--tags` is
//! given, their `scatter_axis` and the histogram's tag-value label strings
//! (caption, x-tick labels) are skipped — their numbers are still compared.
//! With `--tags` everything is compared; `scatter_axis` then uses
//! `misc::tag_chart_preferences(trace, mk)` (defaults with `--ts`).
//!
//! JSON numbers are read with Rust's exact `f64` parser (not serde_json's
//! default, which can be an ulp off): every number token is rewritten into a
//! tagged string before parsing. `NaN` / `Infinity` are accepted too.
//!
//! Exit status: 0 = no mismatch, 1 = mismatches, 2 = usage / IO error.

use btf_core::plot::{self, hist, misc};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::BufRead;

/// Marker prefix of a number token turned into a JSON string (a private-use
/// character pair: merge keys already contain NULs).
const NUM: &str = "\u{E000}\u{E001}";

/// Rewrite every bare number token (and `NaN` / `Infinity`) outside strings
/// into `"<NUM><token>"` so serde_json keeps its exact text.
fn quote_numbers(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len() + line.len() / 4);
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            let start = i;
            i += 1;
            while i < b.len() {
                match b[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push_str(&line[start..i.min(b.len())]);
        } else if c == b'-' || c.is_ascii_digit() || c == b'N' || c == b'I' {
            let start = i;
            while i < b.len()
                && !matches!(
                    b[i],
                    b',' | b']' | b'}' | b':' | b' ' | b'\t' | b'\r' | b'\n'
                )
            {
                i += 1;
            }
            out.push('"');
            out.push_str(NUM);
            out.push_str(&line[start..i]);
            out.push('"');
        } else {
            out.push(c as char);
            i += 1;
            // Multi-byte UTF-8 only occurs inside strings, handled above.
        }
    }
    out
}

fn parse_num(tok: &str) -> Option<f64> {
    match tok {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => tok.parse::<f64>().ok(),
    }
}

/// Python value (numbers as tagged strings) → number, if it is one.
fn py_num(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) if s.starts_with(NUM) => parse_num(&s[NUM.len()..]),
        _ => None,
    }
}

fn py_str(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) if !s.starts_with(NUM) => Some(s.as_str()),
        _ => None,
    }
}

fn same_f64(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn short(v: &Value) -> String {
    let s = match v {
        Value::String(s) if s.starts_with(NUM) => s[NUM.len()..].to_string(),
        other => other.to_string().replace(NUM, ""),
    };
    if s.len() > 160 {
        format!(
            "{}…",
            &s[..s
                .char_indices()
                .take_while(|(i, _)| *i < 160)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(0)]
        )
    } else {
        s
    }
}

/// Field-by-field comparison: `py` is the Python value (tagged numbers), `rs`
/// the Rust value as serde_json (plain numbers). Pushes `path: py != rs`.
fn compare(path: &str, py: &Value, rs: &Value, skip: &dyn Fn(&str) -> bool, out: &mut Vec<String>) {
    if skip(path) {
        return;
    }
    if let Some(a) = py_num(py) {
        match rs.as_f64() {
            Some(b) if same_f64(a, b) => {}
            _ => out.push(format!("{path}: py={} rs={}", short(py), short(rs))),
        }
        return;
    }
    match (py, rs) {
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: len py={} rs={}", a.len(), b.len()));
            }
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                compare(&format!("{path}[{i}]"), x, y, skip, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in a {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                match b.get(k) {
                    Some(y) => compare(&p, x, y, skip, out),
                    None => out.push(format!("{p}: missing in rs")),
                }
            }
        }
        (Value::String(_), Value::String(y)) => {
            if py_str(py) != Some(y.as_str()) {
                out.push(format!("{path}: py={} rs={}", short(py), short(rs)));
            }
        }
        (Value::Bool(x), Value::Bool(y)) if x == y => {}
        (Value::Null, Value::Null) => {}
        _ => out.push(format!("{path}: py={} rs={}", short(py), short(rs))),
    }
}

fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

fn model_json(m: &hist::HistModel) -> Value {
    json!({
        "summary": m.summary,
        "effective_mode": m.effective_mode,
        "caption": m.caption,
        "plot_w": m.plot_w,
        "plot_h": m.plot_h,
        "n": m.n,
        "bars": m.bars.iter().map(|b| json!([b.x, b.y, b.w, b.h, b.kind, b.count, b.edge_lo, b.edge_hi])).collect::<Vec<_>>(),
        "x_ticks": m.x_ticks,
        "y_ticks": m.y_ticks,
        "cdf_points": m.cdf_points,
        "cdf_ticks": m.cdf_ticks,
        "ref_lines": m.ref_lines.iter().map(|(x, l, c)| json!([x, l, hex(*c)])).collect::<Vec<_>>(),
        "sigma_band": m.sigma_band,
        "log_y": m.log_y,
        "max_count": m.max_count,
    })
}

#[derive(Default)]
struct KindTally {
    records: usize,
    failed: usize,
}

fn usage() -> ! {
    eprintln!(
        "usage: btf-hist-check TRACE PY.jsonl [PY2.jsonl ...] [--ts SCALE] [--tags] [--show N]"
    );
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut ts, mut tags, mut show) = (None::<String>, false, 8usize);
    let mut pos = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--ts" => {
                ts = Some(args.get(i + 1).cloned().unwrap_or_else(|| usage()));
                i += 1;
            }
            "--tags" | "--tag-labels" => tags = true,
            "--show" => {
                show = args
                    .get(i + 1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| usage());
                i += 1;
            }
            "-h" | "--help" => usage(),
            s => pos.push(s.to_string()),
        }
        i += 1;
    }
    let mut trace = None;
    let jsonls: Vec<String> = if ts.is_some() {
        // TRACE is optional with --ts: keep only the .jsonl files.
        pos.iter()
            .filter(|p| p.ends_with(".jsonl"))
            .cloned()
            .collect()
    } else {
        if pos.len() < 2 {
            usage();
        }
        let t = btf_core::parse_btf(&pos[0], None).unwrap_or_else(|e| {
            eprintln!("error: {}: {e}", pos[0]);
            std::process::exit(2)
        });
        ts = Some(t.time_scale.clone());
        trace = Some(t);
        pos[1..].to_vec()
    };
    if jsonls.is_empty() {
        usage();
    }
    let ts = ts.unwrap();

    let mut tally: BTreeMap<String, KindTally> = BTreeMap::new();
    let mut printed = 0usize;
    let mut total_records = 0usize;
    let mut total_bad = 0usize;
    for path in &jsonls {
        let f = std::fs::File::open(path).unwrap_or_else(|e| {
            eprintln!("error: {path}: {e}");
            std::process::exit(2)
        });
        for (lineno, line) in std::io::BufReader::new(f).lines().enumerate() {
            let line = line.unwrap_or_else(|e| {
                eprintln!("error: {path}: {e}");
                std::process::exit(2)
            });
            if line.trim().is_empty() {
                continue;
            }
            let py: Value = serde_json::from_str(&quote_numbers(&line)).unwrap_or_else(|e| {
                eprintln!("error: {path}:{}: bad JSON: {e}", lineno + 1);
                std::process::exit(2)
            });
            let ys_py = match py.get("ys").and_then(Value::as_array) {
                Some(a) if !a.is_empty() => a,
                _ => continue,
            };
            let kind = py.get("kind").and_then(py_str).unwrap_or("").to_string();
            let raw_mk = py.get("mk").and_then(py_str).unwrap_or("").to_string();
            let mk = raw_mk.replace('\0', "·");
            let ys: Vec<f64> = ys_py
                .iter()
                .map(|v| py_num(v).unwrap_or(f64::NAN))
                .collect();
            let xs: Vec<i64> = py
                .get("xs")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|v| py_num(v).unwrap_or(0.0) as i64).collect())
                .unwrap_or_default();
            let is_tag = kind == "tag";
            let vat = plot::y_as_time(&kind);
            let show_var = plot::show_variability(&kind);

            let mut errs: Vec<String> = Vec::new();
            let skip_tag_label = |p: &str| -> bool {
                is_tag
                    && !tags
                    && (p.ends_with(".caption") || (p.contains(".x_ticks[") && p.ends_with("][1]")))
            };

            // Histogram, four modes.
            let hist_py = py.get("hist").and_then(Value::as_object);
            for mode in ["auto", "linear", "percentile", "log"] {
                let want = hist_py
                    .and_then(|h| h.get(mode))
                    .cloned()
                    .unwrap_or(Value::Null);
                let got = hist::build_model(&ys, &ts, mode, vat, show_var, None)
                    .map(|m| model_json(&m))
                    .unwrap_or(Value::Null);
                compare(
                    &format!("hist.{mode}"),
                    &want,
                    &got,
                    &skip_tag_label,
                    &mut errs,
                );
            }

            // Scatter reference values and axis labels.
            if let Some(sc) = py.get("scatter").and_then(Value::as_object) {
                let st = hist::scatter_stats(&ys);
                let mut rs = json!({"p5": st.p5, "p50": st.p50, "avg": st.avg, "stddev": st.stddev, "p95": st.p95});
                let mut want = serde_json::Map::new();
                for k in ["p5", "p50", "avg", "stddev", "p95"] {
                    if let Some(v) = sc.get(k) {
                        want.insert(k.into(), v.clone());
                    }
                }
                if !is_tag || tags {
                    let prefs = match (&trace, is_tag) {
                        (Some(t), true) => Some(misc::tag_chart_preferences(t, &raw_mk)),
                        (None, true) => Some(misc::TagPrefs::default()),
                        _ => None,
                    };
                    let ax = hist::scatter_axis(&xs, &ys, &ts, vat, prefs.as_ref());
                    let o = rs.as_object_mut().unwrap();
                    o.insert("y0".into(), json!(ax.y0));
                    o.insert("y1".into(), json!(ax.y1));
                    o.insert("ylabels".into(), json!(ax.ylabels));
                    o.insert("xlabels".into(), json!(ax.xlabels));
                    for k in ["y0", "y1", "ylabels", "xlabels"] {
                        if let Some(v) = sc.get(k) {
                            want.insert(k.into(), v.clone());
                        }
                    }
                }
                compare("scatter", &Value::Object(want), &rs, &|_| false, &mut errs);
            }

            total_records += 1;
            let t = tally.entry(kind.clone()).or_default();
            t.records += 1;
            if !errs.is_empty() {
                t.failed += 1;
                total_bad += 1;
                if printed < show {
                    printed += 1;
                    println!(
                        "MISMATCH {path}:{} kind={kind} mk={mk} n={} ({} fields)",
                        lineno + 1,
                        ys.len(),
                        errs.len()
                    );
                    for e in errs.iter().take(12) {
                        println!("    {e}");
                    }
                    if errs.len() > 12 {
                        println!("    … {} more", errs.len() - 12);
                    }
                }
            }
        }
    }

    let label = jsonls
        .iter()
        .map(|p| p.rsplit('/').next().unwrap_or(p))
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "== {label} (time_scale {ts}){}",
        if tags {
            ""
        } else {
            " — tag labels / tag scatter axis skipped (--tags)"
        }
    );
    for (kind, t) in &tally {
        let status = if t.failed == 0 { "OK  " } else { "FAIL" };
        println!(
            "  {status} {kind:<16} {:>5} records{}",
            t.records,
            if t.failed > 0 {
                format!(", {} mismatching", t.failed)
            } else {
                String::new()
            }
        );
    }
    println!("  total: {total_records} records, {total_bad} mismatching");
    std::process::exit(if total_bad == 0 { 0 } else { 1 });
}
