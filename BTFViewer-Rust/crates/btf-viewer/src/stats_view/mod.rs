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
    use crate::stats_panel::{Block, STable, StatsAction};
    use btf_core::plot::Payload;
    use btf_core::stats::StatsCtx;
    use btf_core::BtfTrace;

    fn sample() -> BtfTrace {
        btf_core::parse_btf(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example-2cores.btf.gz"), None).unwrap()
    }

    fn table(t: &BtfTrace, sid: &str, first_header: &str) -> STable {
        let blocks = super::build_section(sid, &StatsCtx::new(t, None, 0), true);
        let found = blocks.into_iter().find_map(|b| match b {
            Block::Table(tb) if tb.headers[0] == first_header => Some(tb),
            _ => None,
        });
        found.unwrap_or_else(|| panic!("no table {first_header} in {sid}"))
    }

    /// `test_dispatch_percentile_jumps_to_its_sample` in Python, and the other
    /// tables with such links.
    #[test]
    fn links_of_the_timing_tables_go_to_their_slice() {
        let t = sample();
        for (sid, words) in [
            ("exec", ["min observed slice", "max observed slice", "p50 execution", "p95 execution", "p99 execution"]),
            ("block", ["min off-CPU gap", "max off-CPU gap", "p50 blocking", "p95 blocking", "p99 blocking"]),
            ("inter", ["min inter-arrival", "max inter-arrival", "p50 inter-arrival", "p95 inter-arrival", "p99 inter-arrival"]),
            ("dispatch", ["min dispatch latency", "max dispatch latency", "p50 dispatch latency", "p95 dispatch latency", "p99 dispatch latency"]),
        ] {
            let tb = table(&t, sid, "Task");
            assert!(!tb.rows.is_empty(), "{sid}");
            for row in &tb.rows {
                for (head, words) in ["Min", "Max", "p50", "p95", "p99"].iter().zip(words) {
                    let cell = &row[tb.headers.iter().position(|h| h == head).unwrap()];
                    let Some(StatsAction::Point { payload: Payload::Segment { start, .. }, ns, note }) = &cell.action else {
                        panic!("{sid} {head} of {} goes nowhere", row[0].text)
                    };
                    assert_eq!(start, ns);
                    // The annotation has the value that was clicked.
                    let value = cell.text.trim_end_matches([' ', '\u{2197}']);
                    assert!(note.starts_with(&row[0].text) && note.contains(words) && note.contains(value), "{note} / {}", cell.text);
                }
            }
        }
    }

    /// As the tests of the same matter in `test_stats_scope_and_clicks.py`.
    #[test]
    fn clicks_on_the_preemption_matrix() {
        let t = sample();
        let ranking = table(&t, "preempt_matrix", "Victim");
        for (row, action) in ranking.rows.iter().zip(&ranking.row_actions) {
            let Some(StatsAction::Explore { mk, note, .. }) = action else { panic!("no action") };
            assert_eq!(note, &format!("{} — preempt", row[0].text));
            assert!(t.seg_map_by_merge_key.contains_key(mk), "{mk}");
        }
        let cx = StatsCtx::new(&t, None, 0);
        let pairs = btf_core::stats::syncs::PreemptionPairs::new(cx.ux_events());
        let matrix = table(&t, "preempt_matrix", "Victim \\ Preemptor");
        let mut cells = 0;
        for row in &matrix.rows {
            for (cell, preemptor) in row.iter().zip(&matrix.headers).skip(1) {
                let Some(StatsAction::Explore { lo, hi, .. }) = cell.action else { continue };
                let of = pairs.iter().filter(|p| p.victim == row[0].text && p.preemptor == preemptor);
                let longest = of.map(|p| p.duration).max().unwrap();
                assert_eq!(hi - lo, longest.max(1), "{} x {preemptor}", row[0].text);
                cells += 1;
            }
        }
        assert!(cells > 0);
    }

    /// `test_stats_health_and_lifecycle.py`
    #[test]
    fn tick_gaps_jump_and_the_lifecycle_sorts_by_value() {
        let mut rows: Vec<(i64, String)> = vec![];
        let ms = 1_000_000;
        for at in (2990..=3000).chain([3003]).chain(3004..=3100).chain(3130..3140) {
            rows.push((at * ms, "Core_0,0,STI,TICK,0,trigger,".into()));
        }
        for (i, (name, runs)) in [("Two", 2), ("Ten", 10), ("Hundred", 100)].into_iter().enumerate() {
            let i = i as i64 + 1;
            for k in 0..runs {
                let at = 2990 * ms + (k * 3 + i) * 100_000;
                rows.push((at, format!("Core_0,0,T,[0/{i}]{name},0,resume,")));
                rows.push((at + 90_000, format!("Core_0,0,T,[0/{i}]{name},0,preempt,")));
            }
            rows.push((2990 * ms + (8 + i) * 100_000, format!("Core_0,0,STI,task,0,trigger,delete {name}[{i}]")));
        }
        rows.sort();
        let text: String = rows.iter().map(|(at, r)| format!("{at},{r}\n")).collect();
        let t = btf_core::parser::parse_btf_text(&format!("#version 1.0.0\n#timeScale ns\n{text}"), &mut |_, _| {}).unwrap();

        let gaps = table(&t, "health", "Start");
        let jumps: Vec<_> = gaps.row_actions.iter().map(|a| if let Some(StatsAction::JumpNs(ns)) = a { *ns } else { -1 }).collect();
        assert_eq!(jumps, [3000 * ms, 3100 * ms]);

        let tb = table(&t, "lifecycle", "Task");
        let col = |head: &str| tb.headers.iter().position(|h| h == head).unwrap();
        for head in ["Created", "Deleted", "Susp/Res", "Alive", "Events", "Runs"] {
            let c = col(head);
            assert!(tb.rows.iter().all(|r| matches!(r[c].sort, crate::stats_panel::SortKey::Num(_))), "{head}");
        }
        let runs = |up| tb.sorted(Some((col("Runs"), up))).into_iter().map(|r| tb.rows[r][col("Runs")].text.as_str()).collect::<Vec<_>>();
        assert_eq!(runs(true), ["2", "10", "100"]);
        assert_eq!(runs(false), ["100", "10", "2"]);
    }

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
