//! `btf-compare-dump TRACE [TRACE] OUT.jsonl [--lo-a L --hi-a H] [--lo-b L --hi-b H]`
//! `btf-compare-dump TRACE [TRACE] --print-ranges A B`
//!
//! Writes the same JSON-lines records as tools/compare_dump.py (see there
//! for the record list) from the Rust Trace Compare port. `--print-ranges`
//! prints `LO_A HI_A LO_B HI_B` for the span fractions A..B of each trace
//! (the parity script's cursor scope) and exits.

use btf_core::compare::cli::{load_trace, resolve_compare_traces};
use btf_core::compare::{
    build_trace_compare_rows, compare_core_util_chart_rows, compare_migration_heatmap_rows, compare_notable_changes,
    compare_p99_delta_chart_rows, compare_summary_change_bar_rows, compare_summary_strip, current_trend_rows,
    filter_compare_migration_rows, format_evidence_cell, paired_bar_items, Cell, ChartRow, CompareTables, MigView,
    Notable, NotableRow, Rows, SortKey, Strip, COMPARE_EVIDENCE,
};
use btf_core::compare::pyfmt::py_float_repr;
use btf_core::compare::ux::compare_migration_families;
use btf_core::io::trace_display_name;
use indexmap::IndexMap;
use serde_json::{json, Value};
use std::io::Write;

const PAIRED: [(&str, usize, bool); 6] = [
    ("top", 12, false),
    ("execution", 10, true),
    ("blocking", 10, true),
    ("inter_arrival", 10, true),
    ("mutex_block", 10, false),
    ("core_util", 16, false),
];

fn fl(v: f64) -> Value {
    Value::String(py_float_repr(v))
}

fn cell(c: &Cell) -> Value {
    match c {
        Cell::None => json!({"t": "n"}),
        Cell::Bool(b) => json!({"t": "b", "v": b}),
        Cell::Int(i) => json!({"t": "i", "v": i}),
        Cell::Float(f) => json!({"t": "f", "v": py_float_repr(*f)}),
        Cell::Str(s) => json!({"t": "s", "v": s}),
        Cell::List(v) => json!({"t": "l", "v": v}),
    }
}

fn skey(c: &Cell) -> Value {
    match c.sort_key() {
        SortKey::Num(f) => json!(["n", py_float_repr(f)]),
        SortKey::Str(s) => json!(["s", s]),
    }
}

fn table_rows(rows: &Rows) -> Value {
    Value::Array(
        rows.iter()
            .map(|r| Value::Array(r.iter().map(|c| json!([cell(c), c.text(), skey(c)])).collect()))
            .collect(),
    )
}

fn lt_checks(rows: &Rows) -> Value {
    let ncol = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    for c in 0..ncol {
        let mut bits = String::new();
        for w in rows.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if c >= a.len() || c >= b.len() {
                bits.push_str("--");
                continue;
            }
            let (ka, kb) = (a[c].sort_key(), b[c].sort_key());
            bits.push(if ka.lt(&kb) { '1' } else { '0' });
            bits.push(if kb.lt(&ka) { '1' } else { '0' });
        }
        out.push(Value::String(bits));
    }
    Value::Array(out)
}

fn chart_row(r: &ChartRow) -> Value {
    json!({
        "label": r.label,
        "a": fl(r.a),
        "b": fl(r.b),
        "cand": r.cand.map(fl).unwrap_or(Value::Null),
        "delta": fl(r.delta),
        "change": r.change,
        "status": r.status,
    })
}

fn chart_rows(rows: &[ChartRow]) -> Value {
    Value::Array(rows.iter().map(chart_row).collect())
}

fn notable_row(r: &NotableRow) -> Value {
    json!({
        "status": r.status, "label": r.label, "metric": r.metric, "a": r.a, "b": r.b,
        "delta": r.delta, "change": r.change, "signed": fl(r.signed), "kind": r.kind,
        "section": r.section, "task": r.task,
    })
}

fn notable_out(n: &Notable) -> Value {
    json!({
        "verdict": n.verdict,
        "verdict_label": n.verdict_label,
        "verdict_tone": n.verdict_tone,
        "verdict_bullets": n.verdict_bullets.iter().map(|b| json!({"label": b.label, "change": b.change, "status": b.status})).collect::<Vec<_>>(),
        "comparable": n.comparable,
        "comparability_warnings": n.comparability_warnings,
        "identity_a": {"file": n.identity_a.file, "span": n.identity_a.span, "tick_mode": n.identity_a.tick_mode},
        "identity_b": {"file": n.identity_b.file, "span": n.identity_b.span, "tick_mode": n.identity_b.tick_mode},
        "cards": {
            "regressions": n.cards.regressions, "improvements": n.cards.improvements,
            "significant": n.cards.significant, "warnings": n.cards.warnings,
            "comparability": n.cards.comparability,
        },
        "rows": n.rows.iter().map(notable_row).collect::<Vec<_>>(),
        "warnings": n.warnings,
        "next_investigation": n.next_investigation,
        "small_omitted_count": n.small_omitted_count,
        "investigate": {
            "section_id": n.investigate.section_id, "task": n.investigate.task,
            "label": n.investigate.label, "section_label": n.investigate.section_label,
        },
    })
}

fn strip_out(s: &Strip) -> Value {
    json!({
        "headline": s.headline.iter().map(|(l, d)| json!([l, d])).collect::<Vec<_>>(),
        "regressions": s.regressions.iter().map(notable_row).collect::<Vec<_>>(),
        "improvements": s.improvements.iter().map(notable_row).collect::<Vec<_>>(),
        "notable": notable_out(&s.notable),
        "warnings": s.warnings,
        "why": s.why,
    })
}

fn mig_out(v: &MigView) -> Value {
    json!({
        "headers": v.headers,
        "rows": v.rows.iter().map(|r| r.iter().map(|c| json!([cell(c), c.text()])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "families": v.families,
        "shown": v.shown,
        "total": v.total,
    })
}

fn dump_tables(emit: &mut dyn FnMut(&str, Value), tag: &str, t: &CompareTables, name_a: &str, name_b: &str) {
    let tables: [(&str, &Rows); 12] = [
        ("summary", &t.summary),
        ("top", &t.top),
        ("core_util", &t.core_util),
        ("migrations", &t.migrations),
        ("execution", &t.execution),
        ("blocking", &t.blocking),
        ("inter_arrival", &t.inter_arrival),
        ("preemption", &t.preemption),
        ("sync", &t.sync),
        ("response", &t.response),
        ("mutex_block", &t.mutex_block),
        ("trends", &t.trends),
    ];
    for (name, rows) in tables {
        emit(&format!("{tag}.table.{name}"), table_rows(rows));
        emit(&format!("{tag}.lt.{name}"), lt_checks(rows));
    }
    emit(
        &format!("{tag}.shared"),
        Value::Array(
            t.shared_patterns
                .iter()
                .map(|p| Value::Object(p.fields.iter().map(|(k, v)| (k.clone(), cell(v))).collect()))
                .collect(),
        ),
    );
    for spec in COMPARE_EVIDENCE.iter() {
        let rows = t.evidence.get(spec.key).cloned().unwrap_or_default();
        let v: Vec<Value> = rows
            .iter()
            .map(|row| {
                Value::Array(
                    row.iter().enumerate().map(|(i, c)| json!([cell(c), format_evidence_cell(spec.key, c, i)])).collect(),
                )
            })
            .collect();
        emit(&format!("{tag}.evidence.{}", spec.key), Value::Array(v));
    }
    emit(&format!("{tag}.charts.keys"), json!(t.charts.keys().collect::<Vec<_>>()));
    for (key, items) in &t.charts {
        emit(
            &format!("{tag}.charts.{key}"),
            Value::Array(items.iter().map(|it| json!([it.label, fl(it.a), fl(it.b)])).collect()),
        );
    }
    let sh = &t.shape;
    emit(
        &format!("{tag}.shape"),
        json!({
            "cores_a": sh.cores_a, "cores_b": sh.cores_b,
            "task_names_a": sh.task_names_a, "task_names_b": sh.task_names_b,
            "span_a_ns": sh.span_a_ns, "span_b_ns": sh.span_b_ns,
        }),
    );
    emit(&format!("{tag}.notable"), notable_out(&compare_notable_changes(t, 8, name_a, name_b)));
    emit(&format!("{tag}.strip"), strip_out(&compare_summary_strip(t, 4, name_a, name_b)));
    emit(&format!("{tag}.chart.core_util"), chart_rows(&compare_core_util_chart_rows(t)));
    emit(&format!("{tag}.chart.p99"), chart_rows(&compare_p99_delta_chart_rows(t, 12)));
    emit(&format!("{tag}.chart.summary"), chart_rows(&compare_summary_change_bar_rows(t, 8)));
    emit(&format!("{tag}.chart.mig_heatmap"), chart_rows(&compare_migration_heatmap_rows(&t.migrations, 12)));
    for (key, limit, by_delta) in PAIRED {
        let items = t.charts.get(key).cloned().unwrap_or_default();
        emit(&format!("{tag}.paired.{key}"), chart_rows(&paired_bar_items(&items, limit, by_delta)));
    }
    let fams = compare_migration_families(&t.migrations);
    let mut fam_list = vec![String::new()];
    fam_list.extend(fams.into_iter().take(1));
    for view in ["count", "dwell", "cores"] {
        for filt in ["top", "changed", "regressed", "all"] {
            for sort_by in ["abs", "rel"] {
                for fam in &fam_list {
                    let r = filter_compare_migration_rows(&t.migrations, view, filt, fam, 10, sort_by);
                    let fam_key = if fam.is_empty() { "-" } else { fam.as_str() };
                    emit(&format!("{tag}.mig.{view}.{filt}.{sort_by}.{fam_key}"), mig_out(&r));
                }
            }
        }
    }
}

fn basename(p: &str) -> String {
    p.rsplit('/').next().unwrap_or(p).to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut paths = Vec::new();
    let mut ranges: [Option<i64>; 4] = [None; 4];
    let mut frac: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let idx = match a {
            "--lo-a" => Some(0),
            "--hi-a" => Some(1),
            "--lo-b" => Some(2),
            "--hi-b" => Some(3),
            _ => None,
        };
        if let Some(k) = idx {
            ranges[k] = args.get(i + 1).and_then(|s| s.parse().ok());
            i += 2;
            continue;
        }
        if a == "--print-ranges" {
            let x = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0.2);
            let y = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(0.45);
            frac = Some((x, y));
            i += 3;
            continue;
        }
        paths.push(args[i].clone());
        i += 1;
    }
    let out_path = if frac.is_none() { paths.pop() } else { None };
    if paths.is_empty() || (frac.is_none() && out_path.is_none()) {
        eprintln!("usage: btf-compare-dump TRACE [TRACE] OUT.jsonl [--lo-a L --hi-a H --lo-b L --hi-b H] | --print-ranges A B");
        std::process::exit(2);
    }
    let (path_a, path_b) = resolve_compare_traces(&paths).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let load = |p: &str| {
        load_trace(p).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        })
    };
    let ta = load(&path_a);
    let tb = load(&path_b);
    if let Some((x, y)) = frac {
        let r = |t: &btf_core::model::BtfTrace| {
            let span = (t.time_max - t.time_min) as f64;
            (t.time_min + (span * x) as i64, t.time_min + (span * y) as i64)
        };
        let (la, ha) = r(&ta);
        let (lb, hb) = r(&tb);
        println!("{la} {ha} {lb} {hb}");
        return;
    }
    let name_a = trace_display_name(&path_a);
    let name_b = trace_display_name(&path_b);
    let [lo_a, hi_a, lo_b, hi_b] = ranges;
    let mut fh = std::io::BufWriter::new(std::fs::File::create(out_path.unwrap()).expect("create output"));
    let mut emit = |k: &str, v: Value| {
        let line = serde_json::to_string(&json!({"k": k, "v": v})).unwrap();
        writeln!(fh, "{line}").expect("write");
    };
    let none = IndexMap::new();
    let full = build_trace_compare_rows(&ta, &tb, lo_a, hi_a, lo_b, hi_b, &none, None, None);
    dump_tables(&mut emit, "full", &full, &name_a, &name_b);
    let default = build_trace_compare_rows(&ta, &tb, lo_a, hi_a, lo_b, hi_b, &none, Some(15), Some(10));
    dump_tables(&mut emit, "default", &default, &name_a, &name_b);
    let mut dl: IndexMap<String, i64> = IndexMap::new();
    // The first by its plain name, which stands for every task of that name.
    for (i, row) in full.response.iter().take(3).enumerate() {
        let name = row[0].text();
        dl.insert(if i == 0 { btf_core::names::parse_task_name(&name).2 } else { name }, 1_000_000);
    }
    emit("deadlines", json!(dl));
    let dlt = build_trace_compare_rows(&ta, &tb, lo_a, hi_a, lo_b, hi_b, &dl, Some(15), Some(10));
    dump_tables(&mut emit, "deadline", &dlt, &name_a, &name_b);
    let trends = current_trend_rows(&[(basename(&path_a), &ta, lo_a, hi_a), (basename(&path_b), &tb, lo_b, hi_b)]);
    emit("trends.current", table_rows(&trends));
}
