//! `btf-stats-csv TRACE [-o OUT.csv] [--lo L --hi H] [--range-frac A B]`
//!
//! Writes the Statistics CSV report exactly like
//! `python -m btf_viewer_pkg report TRACE -o OUT.csv [--lo L --hi H]`.
//! `--range-frac A B` only prints the native-unit `lo hi` for fractions of
//! the trace span (used by tools/stats_parity.sh) and exits.

use btf_core::stats::{statistics_csv, StatsCtx};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut trace = None;
    let mut out = None;
    let (mut lo, mut hi) = (None, None);
    let mut frac: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                out = args.get(i + 1).cloned();
                i += 1;
            }
            "--lo" => {
                lo = args.get(i + 1).and_then(|s| s.parse::<i64>().ok());
                i += 1;
            }
            "--hi" => {
                hi = args.get(i + 1).and_then(|s| s.parse::<i64>().ok());
                i += 1;
            }
            "--range-frac" => {
                let a = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0.2);
                let b = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(0.45);
                frac = Some((a, b));
                i += 2;
            }
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    let Some(path) = trace else {
        eprintln!("usage: btf-stats-csv TRACE [-o OUT.csv] [--lo L --hi H] [--range-frac A B]");
        std::process::exit(2);
    };
    let abs = std::fs::canonicalize(btf_core::io::split_zip_member_path(&path).0)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or(path.clone());
    let t = match btf_core::parse_btf(&path, None) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: failed to parse trace: {e}");
            std::process::exit(1);
        }
    };
    if let Some((a, b)) = frac {
        let span = (t.time_max - t.time_min) as f64;
        println!(
            "{} {}",
            t.time_min + (span * a) as i64,
            t.time_min + (span * b) as i64
        );
        return;
    }
    let scope = match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let mut cx = StatsCtx::new(&t, scope, 2);
    cx.trace_name = std::path::Path::new(&abs)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let csv = statistics_csv(&cx);
    match out {
        Some(p) => std::fs::write(&p, csv).expect("write csv"),
        None => print!("{csv}"),
    }
}
