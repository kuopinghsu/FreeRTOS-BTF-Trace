//! Edge cases for the corridor port (expected values from Python).

use super::chord::*;
use super::*;
use crate::{parse_btf_text, BtfTrace};

fn parse(text: &str) -> BtfTrace {
    let mut noop = |_: u8, _: &str| {};
    parse_btf_text(text, &mut noop).unwrap()
}

const PP: &str = "#version 2.2.0\n#timeScale ns\n\
100,Core_0,0,T,PP[1],0,resume,\n300,Core_0,0,T,PP[1],0,preempt,\n\
400,Core_1,0,T,PP[1],0,resume,\n600,Core_1,0,T,PP[1],0,preempt,\n\
700,Core_0,0,T,PP[1],0,resume,\n900,Core_0,0,T,PP[1],0,preempt,\n\
1000,Core_1,0,T,PP[1],0,resume,\n1200,Core_1,0,T,PP[1],0,preempt,\n\
1300,Core_0,0,T,PP[1],0,resume,\n1500,Core_0,0,T,PP[1],0,preempt,\n\
1600,Core_1,0,T,PP[1],0,resume,\n1800,Core_1,0,T,PP[1],0,preempt,\n\
100,Core_1,0,T,B[2],0,resume,\n1000,Core_1,0,T,B[2],0,preempt,\n\
1100,Core_0,0,T,B[2],0,resume,\n1150,Core_0,0,T,B[2],0,preempt,\n";

#[test]
fn empty_trace() {
    let t = parse("#version 2.2.0\n#timeScale us\n");
    let m = build_inspector_model(&t, None, None, false, None, 32);
    assert!(m.cores.is_empty() && m.all_corridors.is_empty() && m.hotspot.is_none());
    assert!(!m.has_data);
    assert_eq!((m.t_min, m.t_max, m.bin_w, m.top_pct), (0, 0, 0.03125, 100));
    let ov = build_overview(&t, &m, None);
    assert_eq!(ov.load_balance, "Not evaluated");
    assert_eq!(ov.migration_rate_label, "—");
    assert_eq!(ov.hottest_path, "—");
    assert_eq!(
        ov.headline,
        "Scope: Full Trace · Load balance: Not evaluated · 0 migrations"
    );
    assert!(!ov.evaluated && ov.most_affected_task.is_none());
    // Zero span: the viewport falls back to [t_min, t_max] and is not "full".
    let sc = analysis_scope(
        "auto",
        &[],
        t.time_min,
        t.time_max,
        &t.time_scale,
        None,
        false,
    );
    assert_eq!(
        (sc.mode.as_str(), sc.lo, sc.hi, sc.scoped),
        ("viewport", Some(0), Some(0), true)
    );
    assert_eq!(sc.detail, "0.000 ns … 0.000 ns (0.000 ns) · trace unit: us");
    assert!(build_chord_layout(&m.cores, &[]).arcs.is_empty());
    assert!(build_evidence(None, "us", None, None, None).is_none());
    assert_eq!(classify_concern(None).id, "none");
}

#[test]
fn single_core_and_zero_span() {
    let t = parse(
        "#version 2.2.0\n#timeScale us\n10,Core_0,0,T,A[1],0,resume,\n20,Core_0,0,T,A[1],0,preempt,\n\
         30,Core_0,0,T,A[1],0,resume,\n40,Core_0,0,T,A[1],0,preempt,\n",
    );
    let m = build_inspector_model(&t, None, None, false, None, 32);
    assert_eq!(m.cores, vec!["Core_0".to_string()]);
    assert_eq!(m.grid, vec![vec![0]]);
    assert_eq!(m.bin_w, 0.9375);
    assert!(!m.has_data && m.all_corridors.is_empty());
    assert_eq!(load_balance_status(&t, None, None).label, "Not evaluated");
    let sc = analysis_scope(
        "auto",
        &[],
        t.time_min,
        t.time_max,
        &t.time_scale,
        None,
        false,
    );
    assert_eq!(sc.mode, "full");
    assert_eq!(
        sc.detail,
        "10.000 µs … 40.000 µs (30.000 µs) · trace unit: us"
    );
    let lay = build_chord_layout(&m.cores, &[vec![0.0]]);
    assert_eq!(lay.arcs[0].start_angle, -std::f64::consts::FRAC_PI_2);
    assert_eq!(lay.arcs[0].end_angle, 4.682388980384689);

    let z = parse("#version 2.2.0\n#timeScale us\n10,Core_0,0,T,A[1],0,resume,\n10,Core_0,0,T,A[1],0,preempt,\n");
    let mz = build_inspector_model(&z, None, None, false, None, 32);
    assert_eq!((mz.t_min, mz.t_max, mz.bin_w), (10, 10, 0.03125));
    assert!(!mz.has_data);
    // time_bins = 0 raises in Python; Rust returns an empty-binned model.
    let m0 = build_inspector_model(&z, None, None, false, None, 0);
    assert!(m0.all_corridors.is_empty());
    assert_eq!(heatmap_bin_index_for_ns(0, 1.0, 0, 10, 5), 0);
}

#[test]
fn ping_pong_trace() {
    let t = parse(PP);
    let m = build_inspector_model(&t, None, None, false, None, 32);
    assert_eq!(
        (m.t_min, m.t_max, m.bin_w, m.max_bin),
        (100, 1800, 53.125, 1)
    );
    assert_eq!(m.grid, vec![vec![0, 3], vec![3, 0]]);
    assert_eq!(
        m.hotspot.as_ref().unwrap().summary,
        "Hotspot: PP[1] on c0→c1 (3 mig, 67% ping-pong)"
    );
    let c = &m.all_corridors[0];
    assert_eq!(
        (
            c.label.as_str(),
            c.count,
            c.ping_pong,
            c.median_dwell_ns,
            c.avg_gap_ns,
            c.net
        ),
        ("c0→c1", 3, 2, 300, 100, 0)
    );
    assert_eq!(c.ping_pong_pct, 66.66666666666667);
    assert_eq!(c.rate_per_s, 1764705.8823529412);
    assert_eq!((c.peak_bin, c.peak_count), (3, 1));
    let c1 = &m.all_corridors[1];
    assert_eq!(
        c1.tasks
            .iter()
            .map(|t| (t.label.as_str(), t.task_id))
            .collect::<Vec<_>>(),
        vec![("PP[1]", Some(1)), ("B[2]", Some(2))]
    );
    assert_eq!(c1.tasks[1].share_pct, 33.333333333333336);
    let cc = classify_concern(Some(c));
    assert_eq!(
        (cc.id.as_str(), cc.detail.as_str()),
        ("dwell", "PP[1] leaves Core_1 after a short dwell")
    );
    let ov = build_overview(&t, &m, None);
    assert_eq!(ov.migration_rate_label, "3529411.8/s");
    assert_eq!(ov.most_affected_share, 83.33333333333333);
    assert_eq!(ov.load_balance, "Balanced");

    // Task query narrows c1→c0 to B[2]; net/rev recomputed over the result.
    let q = filter_by_task_query(&m.all_corridors, " 2 ");
    assert_eq!(q.len(), 1);
    assert_eq!(
        (q[0].count, q[0].tasks.len(), q[0].rev_count, q[0].net),
        (1, 1, 0, -1)
    );
    assert_eq!(q[0].tasks[0].share_pct, 100.0);
    // The path metrics are those of the task: B[2] moves once and never back.
    let path = |c: &Corridor| (c.ping_pong, c.ping_pong_pct, c.median_dwell_ns, c.short_dwell_share, c.handoff_count, c.handoff_pct);
    let whole = m.all_corridors.iter().find(|c| c.label == q[0].label).unwrap();
    assert_eq!((whole.count, whole.ping_pong, whole.median_dwell_ns), (3, 2, 300));
    assert_eq!(path(&q[0]), (0, 0.0, 0, 0.0, q[0].bounces, q[0].bounce_pct));
    let pp = filter_by_task_query(&m.all_corridors, "pp");
    assert_eq!(path(&pp[1]), (2, 100.0, 300, 100.0, pp[1].bounces, pp[1].bounce_pct));
    assert_eq!(
        pp.iter()
            .map(|c| (c.count, c.tasks.len(), c.rev_count, c.net))
            .collect::<Vec<_>>(),
        vec![(3, 1, 2, -1), (2, 1, 3, 1)]
    );
    assert_eq!(filter_by_task_query(&m.all_corridors, "1").len(), 2);
    // `0x1` is not a pure decimal query → substring only; `\0`-keys never match.
    assert!(filter_by_task_query(&m.all_corridors, "0x1").is_empty());
    assert!(filter_by_task_query(&m.all_corridors, "12").is_empty());
}

#[test]
fn small_helpers() {
    assert_eq!(canon_numeric_id(" 0011 "), Some("11".into()));
    assert_eq!(canon_numeric_id("0xB"), Some("11".into()));
    assert_eq!(canon_numeric_id("0x_b"), Some("11".into()));
    assert_eq!(canon_numeric_id("0x__b"), None);
    assert_eq!(canon_numeric_id("0x"), None);
    assert_eq!(canon_numeric_id("-5"), None);
    assert_eq!(canon_numeric_id(&"0".repeat(4301)), None);
    assert_eq!(heatmap_bin_range(0, 10.0 / 3.0, 3, 10, 1), (3, 6));
    assert_eq!(heatmap_bin_range(0, 10.0 / 3.0, 3, 10, 2), (6, 10));
    assert_eq!(heatmap_bin_index_for_ns(0, 10.0 / 3.0, 3, 10, 6), 2);
    assert_eq!(heatmap_bin_index_for_ns(0, 10.0 / 3.0, 3, 10, 10), 2);
    assert_eq!(label_step(16, 0.0, 0.0), 1);
    assert_eq!(label_step(128, 16.0, 628.25), 8);
    assert_eq!(label_step(200, 16.0, 628.25), 10);
    assert_eq!(label_step(40, 16.0, 251.5), 5);
    assert_eq!(label_step(20, 16.0, 100.0), 5);
    assert_eq!(label_nice_step(11), 20);
    assert!(label_visible(7, 5, &[7]) && !label_visible(7, 5, &[]));
    assert_eq!(hit_ring(100.0, 100.0), Some("egress"));
    assert_eq!(hit_ring(86.0, 100.0), Some("ingress"));
    assert_eq!(hit_ring(50.0, 100.0), None);
    assert_eq!(default_top_n(9), 10);
    assert_eq!(default_top_pct(8), 100);
    assert_eq!(short_dwell_threshold("us"), 1000);
    assert_eq!(scale_split_sizes(None, 900, None), [225, 450, 225]);
}
