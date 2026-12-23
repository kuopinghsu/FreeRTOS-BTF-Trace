//! Statistics section bodies — port of the `_populate_<id>` closures in
//! `stats._StatsPanel.rebuild`. Each group module turns the typed rows from
//! `btf_core::stats::<group>` into panel `Block`s.

use crate::stats_panel::Block;
use btf_core::stats::StatsCtx;

pub(crate) mod common;
pub mod overview;
pub mod sched;
pub mod syncs;
pub mod timing;
pub mod triage;

/// Whether the section is mounted for this trace (Python adds some sections
/// only when the trace carries the data, e.g. cores / sync / intervals).
pub fn section_applies(sid: &str, cx: &StatsCtx) -> bool {
    overview::applies(sid, cx)
        .or_else(|| sched::applies(sid, cx))
        .or_else(|| triage::applies(sid, cx))
        .or_else(|| timing::applies(sid, cx))
        .or_else(|| syncs::applies(sid, cx))
        .unwrap_or(true)
}

pub use sched::pair_action;

/// Header title (the panel shows the scope as a chip, so no suffix).
pub fn section_title(sid: &str, _cx: &StatsCtx) -> String {
    let t = crate::stats_catalog::title(sid);
    if t.is_empty() {
        sid.to_string()
    } else {
        t.to_string()
    }
}

pub fn build_section(sid: &str, cx: &StatsCtx, dark: bool) -> Vec<Block> {
    overview::build(sid, cx)
        .or_else(|| sched::build(sid, cx, dark))
        .or_else(|| triage::build(sid, cx, dark))
        .or_else(|| timing::build(sid, cx, dark))
        .or_else(|| syncs::build(sid, cx, dark))
        .unwrap_or_else(|| {
            vec![Block::Note(
                "This section is not available in the Rust port yet.".into(),
            )]
        })
}

#[cfg(test)]
mod tests {
    /// Every section body builds without panicking on every sample trace,
    /// full trace and a 20–45 % cursor scope (`cargo test --release -p btf-viewer`).
    #[test]
    fn all_sections_build_on_sample_traces() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata");
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                let n = p.to_string_lossy();
                n.ends_with(".btf") || n.ends_with(".btf.gz") || n.ends_with(".zip")
            })
            .collect();
        paths.sort();
        for p in paths {
            let t = btf_core::parse_btf(&p.to_string_lossy(), None).expect("parse");
            let span = (t.time_max - t.time_min) as f64;
            let scoped = (
                t.time_min + (span * 0.2) as i64,
                t.time_min + (span * 0.45) as i64,
            );
            for scope in [None, Some(scoped)] {
                let cx = btf_core::stats::StatsCtx::new(&t, scope, 2);
                for sid in crate::stats_catalog::SECTIONS {
                    if super::section_applies(sid, &cx) {
                        let _ = super::build_section(sid, &cx, true);
                    }
                }
            }
        }
    }
}
