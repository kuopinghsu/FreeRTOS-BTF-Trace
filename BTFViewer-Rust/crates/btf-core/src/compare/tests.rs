//! Formatting / sort-key edge cases checked against CPython behaviour.

use super::ux::{
    compare_delta_scale_family, compare_section_for_metric, compare_task_for_row, flip_delta_text, num_magnitude,
    parse_signed_delta,
};
use super::*;

fn s(v: &str) -> Cell {
    Cell::s(v)
}

#[test]
fn cell_text_is_python_str() {
    assert_eq!(Cell::None.text(), "None");
    assert_eq!(Cell::Bool(true).text(), "True");
    assert_eq!(Cell::Int(-3).text(), "-3");
    assert_eq!(Cell::Float(1.0).text(), "1.0");
    assert_eq!(Cell::Float(-0.0).text(), "-0.0");
    assert_eq!(Cell::Float(0.1 + 0.2).text(), "0.30000000000000004");
    assert_eq!(Cell::Float(1e16).text(), "1e+16");
    assert_eq!(Cell::Float(1.5e-5).text(), "1.5e-05");
    assert_eq!(Cell::Float(f64::NAN).text(), "nan");
    assert_eq!(Cell::List(vec!["Core_0".into(), "Core_1".into()]).text(), "['Core_0', 'Core_1']");
    assert_eq!(Cell::List(vec![]).text(), "[]");
    assert_eq!(Cell::List(vec!["it's".into()]).text(), "[\"it's\"]");
}

#[test]
fn sort_keys_follow_compare_cell_sort_key() {
    let ninf = SortKey::Num(f64::NEG_INFINITY);
    assert_eq!(Cell::Bool(true).sort_key(), SortKey::Str("true".into()));
    assert_eq!(Cell::Int(7).sort_key(), SortKey::Num(7.0));
    assert_eq!(Cell::Float(f64::INFINITY).sort_key(), ninf);
    assert_eq!(Cell::None.sort_key(), ninf);
    assert_eq!(s("").sort_key(), ninf);
    assert_eq!(s(" — ").sort_key(), ninf);
    assert_eq!(s("-").sort_key(), ninf);
    assert_eq!(s("+1.5 ms").sort_key(), SortKey::Num(1_500_000.0));
    assert_eq!(s("−2 µs").sort_key(), SortKey::Num(-2000.0));
    assert_eq!(s("3.25/s").sort_key(), SortKey::Num(3.25));
    assert_eq!(s("1,234").sort_key(), SortKey::Num(1234.0));
    assert_eq!(s("12.0 (Task_A)").sort_key(), SortKey::Num(12.0));
    assert_eq!(s("Task_B").sort_key(), SortKey::Str("task_b".into()));
    assert_eq!(Cell::List(vec![]).sort_key(), ninf);
    assert_eq!(Cell::List(vec!["Core_1".into()]).sort_key(), SortKey::Str("['core_1']".into()));
}

#[test]
fn sort_key_lt_mixes_like_stats_sort_item() {
    let n = |v: f64| SortKey::Num(v);
    let st = |v: &str| SortKey::Str(v.into());
    assert!(n(1.0).lt(&n(2.0)));
    assert!(!n(2.0).lt(&n(2.0)));
    // numeric vs string compares str(float).lower(): "-inf" < "a"
    assert!(n(f64::NEG_INFINITY).lt(&st("a")));
    // "10.0" < "9.0" as strings
    assert!(n(10.0).lt(&st("9.0")));
    assert!(st("abc").lt(&st("abd")));
    assert!(!st("b").lt(&n(1.0)));
}

#[test]
fn delta_parsing() {
    assert_eq!(parse_signed_delta("+12.5 ms"), Some((12_500_000.0, "time")));
    assert_eq!(parse_signed_delta("−3"), Some((-3.0, "count")));
    assert_eq!(parse_signed_delta("+1.5 µs/s"), Some((1500.0, "rate")));
    assert_eq!(parse_signed_delta("0.0 pp"), Some((0.0, "pct")));
    assert_eq!(parse_signed_delta("12.3%"), Some((12.3, "pct")));
    assert_eq!(parse_signed_delta("+0.25/s"), Some((0.25, "rate")));
    assert_eq!(parse_signed_delta("1 MS"), Some((1_000_000.0, "time")));
    assert_eq!(parse_signed_delta("—"), None);
    assert_eq!(parse_signed_delta("TICKLESS"), None);
    assert_eq!(parse_signed_delta("1e-05"), None);
    assert_eq!(parse_signed_delta("4.2 ms (Task_A)"), Some((4_200_000.0, "time")));
    assert_eq!(compare_delta_scale_family("+3 ms/s"), "time_ns");
    assert_eq!(compare_delta_scale_family("+3/s"), "per_s");
    assert_eq!(compare_delta_scale_family("x"), "count");
    assert_eq!(flip_delta_text("+3 ms"), "−3 ms");
    assert_eq!(flip_delta_text("−3"), "+3");
    assert_eq!(flip_delta_text("0.0"), "0.0");
    assert_eq!(flip_delta_text("5"), "+5");
    assert_eq!(num_magnitude(0.0), None);
    assert_eq!(num_magnitude(50.0), Some(50.0));
    assert_eq!(num_magnitude(1.5e-5), None);
    assert_eq!(num_magnitude(-2.5), Some(2.5));
}

#[test]
fn evidence_cell_formatting() {
    assert_eq!(format_evidence_cell("relative_changes", &Cell::None, 4), "new");
    assert_eq!(format_evidence_cell("relative_changes", &Cell::None, 3), "—");
    assert_eq!(format_evidence_cell("relative_changes", &Cell::Float(12.345), 4), "12.3");
    assert_eq!(format_evidence_cell("relative_changes", &Cell::Int(1234567), 1), "1.23457e+06");
    assert_eq!(format_evidence_cell("relative_changes", &Cell::Int(-250), 3), "-250");
    assert_eq!(format_evidence_cell("task_presence", &Cell::Bool(false), 2), "No");
    assert_eq!(format_evidence_cell("task_presence", &Cell::Int(0), 3), "0.0");
    assert_eq!(format_evidence_cell("core_distribution", &Cell::List(vec![]), 1), "—");
    assert_eq!(
        format_evidence_cell("core_distribution", &Cell::List(vec!["Core_0".into(), "Core_2".into()]), 1),
        "Core_0, Core_2"
    );
    assert_eq!(format_evidence_cell("migration_concentration", &Cell::Float(-0.0), 5), "-0.0");
}

#[test]
fn section_and_task_mapping() {
    assert_eq!(compare_section_for_metric("Migrations /s", "summary"), "migrations");
    assert_eq!(compare_section_for_metric("Tick count", "summary"), "health");
    assert_eq!(compare_section_for_metric("x", "exec max"), "exec");
    assert_eq!(compare_section_for_metric("Context switches", "summary"), "switch_overhead");
    assert_eq!(compare_task_for_row("Task_A exec max", "exec max", "1 ms", "2 ms"), "Task_A");
    assert_eq!(compare_task_for_row("Response P99 (worst task)", "summary", "4 ms (T1)", "—"), "T1");
    assert_eq!(compare_task_for_row("Span", "summary", "1 s", "2 s"), "");
}

#[test]
fn migration_filter_and_heatmap() {
    let row = |name: &str, a: i64, b: i64| -> Vec<Cell> {
        let mut r = vec![s(name), Cell::Int(a), Cell::Int(b), Cell::Int(a - b)];
        for _ in 4..16 {
            r.push(s("—"));
        }
        r
    };
    let rows: Rows = vec![row("beta", 5, 1), row("Alpha", 1, 5), row("gamma_1", 3, 3), row("gamma_2", 0, 9)];
    let v = filter_compare_migration_rows(&rows, "count", "top", "", 2, "abs");
    assert_eq!(v.shown, 2);
    assert_eq!(v.total, 4);
    assert_eq!(v.rows[0][0], s("gamma_2"));
    assert_eq!(v.rows[1][0], s("Alpha"));
    assert_eq!(v.families, vec!["Alpha".to_string(), "beta".into(), "gamma_1".into(), "gamma_2".into()]);
    let r = filter_compare_migration_rows(&rows, "count", "regressed", "", 10, "rel");
    assert_eq!(r.rows.len(), 2);
    assert_eq!(r.rows[0][0], s("gamma_2"));
    let h = compare_migration_heatmap_rows(&rows, 12);
    assert_eq!(h.len(), 3);
    assert_eq!(h[0].status, "Regressed");
    assert_eq!(h[0].delta, -9.0);
}

#[test]
fn paired_items_sort_and_limit() {
    let items = vec![
        PairItem { label: "b".into(), a: 1.0, b: 5.0 },
        PairItem { label: "a".into(), a: 5.0, b: 1.0 },
        PairItem { label: "z".into(), a: 0.0, b: 0.0 },
        PairItem { label: "".into(), a: 9.0, b: 9.0 },
    ];
    let r = paired_bar_items(&items, 10, false);
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].label, "a");
    let d = paired_bar_items(&items, 1, true);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].label, "a");
}

#[test]
fn cli_output_paths_match_python() {
    use super::cli::{output_paths, splitext};
    let p = |o: &str, f: Option<&str>| {
        let p = output_paths(o, f);
        [p.html, p.csv, p.json].into_iter().flatten().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(p("out", None), "out.html");
    assert_eq!(p("out.CSV", None), "out.CSV");
    assert_eq!(p("out.htm", Some("html")), "out.htm");
    assert_eq!(p("r/out.csv", Some("both")), "r/out.html r/out.csv");
    assert_eq!(p("r.d/out", Some("both")), "r.d/out.html r.d/out.csv");
    assert_eq!(p("out.txt", Some("all")), "out.txt.html out.txt.csv out.txt.json");
    assert_eq!(p("x.json", None), "x.json");
    assert_eq!(splitext("a/.hidden"), ("a/.hidden", ""));
    assert_eq!(splitext("a/..x.csv"), ("a/..x", ".csv"));
}

#[test]
fn trend_and_pair_members() {
    use super::cli::pair_members;
    let m = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(pair_members(&m(&["a.btf", "b.btf"])), Some(m(&["a.btf", "b.btf"])));
    assert_eq!(pair_members(&m(&["a.btf", "b.btf", "d/c.btf"])), Some(m(&["a.btf", "b.btf"])));
    assert_eq!(pair_members(&m(&["a.btf", "b.btf", "c.btf"])), None);
}

/// One second: A runs, is preempted by B, and moves to the other core.
fn one_second(unit: &str, per_ms: i64) -> BtfTrace {
    let mut text = format!("#version 2.2.0\n#timeScale {unit}\n");
    for (at, core, task, event) in [
        (0, 0, "A[1]", "resume"),
        (10, 0, "A[1]", "preempt"),
        (10, 0, "B[2]", "resume"),
        (20, 0, "B[2]", "preempt"),
        (20, 0, "A[1]", "resume"),
        (30, 0, "A[1]", "preempt"),
        (50, 1, "A[1]", "resume"),
        (60, 1, "A[1]", "preempt"),
        (60, 1, "IDLE1[3]", "resume"),
        (1000, 1, "IDLE1[3]", "preempt"),
    ] {
        text += &format!("{},Core_{core},0,T,{task},0,{event},\n", at * per_ms);
    }
    crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap()
}

fn all_tables(a: &BtfTrace, b: &BtfTrace) -> CompareTables {
    build_trace_compare_rows(a, b, None, None, None, None, &IndexMap::new(), None, None)
}

#[test]
fn rates_are_per_second() {
    for (unit, per_ms) in [("ms", 1), ("us", 1000), ("ns", 1_000_000)] {
        let t = one_second(unit, per_ms);
        let rows = all_tables(&t, &t).summary;
        let cell = |label: &str| rows.iter().find(|r| r[0] == s(label)).unwrap()[1].text();
        assert_eq!(cell("Span"), "1 s");
        assert_eq!(cell("Context switches /s"), format!("{}.00/s", cell("Context switches")));
        assert_eq!(cell("Migrations /s"), "1.00/s");
        // B for 10 ms, and 20 ms until A runs on the other core.
        assert_eq!(cell("Blocking time /s"), "30 ms/s");
    }
}

#[test]
fn traces_of_two_units_as_one() {
    let (us, ms) = (one_second("us", 1000), one_second("ms", 1));
    let want = all_tables(&us, &us);
    for (a, b) in [(&us, &ms), (&ms, &us)] {
        let got = all_tables(a, b);
        assert_eq!(got.summary, want.summary);
        assert_eq!(got.execution, want.execution);
        assert_eq!(got.blocking, want.blocking);
        assert_eq!(got.inter_arrival, want.inter_arrival);
        assert_eq!(got.preemption, want.preemption);
        assert_eq!(got.response, want.response);
        assert_eq!(got.mutex_block, want.mutex_block);
        assert_eq!(got.trends, want.trends);
        assert_eq!(got.evidence, want.evidence);
        assert_eq!(got.shape.span_a_ns, got.shape.span_b_ns);
        let tabs = [("a".to_string(), a, None, None), ("b".to_string(), b, None, None)];
        let spans: Vec<Cell> = current_trend_rows(&tabs).iter().map(|r| r[5].clone()).collect();
        assert_eq!(spans, [Cell::Int(1_000_000), Cell::Int(1_000_000)]);
    }
}
