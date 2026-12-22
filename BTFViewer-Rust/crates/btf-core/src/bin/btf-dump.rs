//! `btf-dump <trace>`: print the parity JSON summary for a trace.
fn main() {
    let path = std::env::args().nth(1).expect("usage: btf-dump <trace>");
    match btf_core::parse_btf(&path, None) {
        Ok(t) => println!(
            "{}",
            serde_json::to_string_pretty(&btf_core::summary::trace_summary(&t)).unwrap()
        ),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
