//! `btf-export` — headless exports, and the Rust side of tools/export_parity.sh.
//!
//!   btf-export perfetto TRACE -o out.json [--lo T --hi T] [--anonymize]
//!   btf-export slice TRACE -o out.btf --lo T --hi T [--anonymize] [--reconstruct]
use btf_core::export::anonymize::AliasMap;
use btf_core::export::{perfetto, slice};

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let flag = |n: &str| args.iter().any(|a| a == n);
    let int = |n: &str| opt(n).map(|v| v.parse::<i64>().unwrap_or_else(|_| fail(&format!("{n}: not an integer"))));
    if args.len() < 2 {
        fail("usage: btf-export perfetto|slice TRACE -o OUT [--lo T --hi T] [--anonymize]");
    }
    let out = opt("-o").unwrap_or_else(|| fail("-o OUT is required"));
    let window = match (int("--lo"), int("--hi")) {
        (Some(a), Some(b)) => Some((a, b)),
        (None, None) => None,
        _ => fail("--lo and --hi must be given together"),
    };
    let trace = btf_core::parse_btf(&args[1], None).unwrap_or_else(|e| fail(&e.to_string()));
    let alias = flag("--anonymize").then(|| AliasMap::for_trace(&trace));
    match args[0].as_str() {
        "perfetto" => {
            let s = perfetto::perfetto_json(&trace, window, alias.as_ref()).unwrap_or_else(|e| fail(&e));
            std::fs::write(&out, s).unwrap_or_else(|e| fail(&e.to_string()));
        }
        "slice" => {
            let (lo, hi) = window.unwrap_or_else(|| fail("--lo and --hi are required"));
            let (mut text, kept) = if flag("--reconstruct") {
                slice::reconstruct(&trace, lo, hi)
            } else {
                slice::filter_file(&args[1], lo, hi, Some(&trace)).unwrap_or_else(|_| slice::reconstruct(&trace, lo, hi))
            };
            if let Some(a) = &alias {
                text = a.btf(&text);
            }
            slice::write_text(&text, out.as_ref()).unwrap_or_else(|e| fail(&e.to_string()));
            println!("{kept}");
        }
        other => fail(&format!("unknown export {other:?}")),
    }
}
