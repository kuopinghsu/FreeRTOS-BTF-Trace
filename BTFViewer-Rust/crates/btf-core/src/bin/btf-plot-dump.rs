//! Rust side of the metrics-plot parity check (`tools/plot_parity.sh`).
//!
//!   btf-plot-dump TRACE --keys PY.jsonl -o RS.jsonl [--lo L --hi H] [--tags JSON]
//!
//! Replays every request of a `tools/plot_dump.py` output and writes the
//! same JSON shape.

use btf_core::plot::{self, hist, misc, PlotColor, PlotRequest};
use btf_core::stats::StatsCtx;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const NOTE_SAMPLES: usize = 300;

fn sample_indexes(n: usize) -> Vec<usize> {
    if n <= NOTE_SAMPLES {
        return (0..n).collect();
    }
    let mut v: Vec<usize> = (0..NOTE_SAMPLES)
        .map(|i| i * (n - 1) / (NOTE_SAMPLES - 1))
        .collect();
    v.dedup();
    v
}

fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

fn hist_json(m: &hist::HistModel) -> Value {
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

/// `ZOOM_STEPS` and `zoom_dump` of tools/plot_dump.py.
fn zoom_json(build: impl Fn(Option<hist::View>) -> hist::HistModel, ts: &str, y_as_time: bool) -> Value {
    let steps = [
        (true, 0.5, 1.15),
        (true, 0.3, 4.0),
        (false, 0.25, 0.0),
        (true, 0.8, 40.0),
        (false, -0.4, 0.0),
        (true, 0.1, 1e6),
        (true, 0.5, 1.0 / 1.5),
        (false, 30.0, 0.0),
        (true, 0.6, 1e-2),
        (true, 0.5, 1e-9),
    ];
    let mut view = None;
    let after = steps.map(|(zoom, at, factor)| {
        let m = build(view);
        view = match view {
            _ if zoom => m.zoom.zoomed(at, factor),
            Some(v) => Some(m.zoom.panned(v, at)),
            None => None,
        };
        let m = build(view);
        let tip = m.bars.first().map(|b| hist::bar_tip_lines(b, m.n, ts, y_as_time, m.bin_decimals));
        json!([view, m.zoom.can_zoom(), tip, hist_json(&m)])
    });
    json!(after)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (mut trace, mut keys, mut out, mut lo, mut hi, mut tags) = (None, None, None, None, None, None);
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--keys" => {
                keys = args.get(i + 1).cloned();
                i += 1;
            }
            "-o" => {
                out = args.get(i + 1).cloned();
                i += 1;
            }
            "--tags" => {
                tags = args.get(i + 1).and_then(|s| serde_json::from_str::<Value>(s).ok());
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
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    let (Some(trace), Some(keys), Some(out)) = (trace, keys, out) else {
        eprintln!("usage: btf-plot-dump TRACE --keys PY.jsonl -o RS.jsonl [--lo L --hi H]");
        std::process::exit(2);
    };
    let t = btf_core::parse_btf(&trace, None).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(1)
    });
    if let Some(v) = tags {
        let all: serde_json::Map<_, _> = t.tag_channels.iter().map(|ch| (ch.clone(), v.clone())).collect();
        misc::load_tag_settings(&t, &Value::Object(all).to_string());
    }
    let scope = match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let cx = StatsCtx::new(&t, scope, 2);
    let ts = t.time_scale.clone();
    let mut w = std::io::BufWriter::new(std::fs::File::create(&out).expect("create output"));
    let f = std::io::BufReader::new(std::fs::File::open(&keys).expect("open keys"));
    for line in f.lines() {
        let line = line.expect("read keys");
        let py: Value = serde_json::from_str(&line).expect("parse keys line");
        let s = |k: &str| py.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let req = PlotRequest {
            kind: s("kind").unwrap_or_default(),
            mk: s("mk").unwrap_or_default(),
            preemptor: s("preemptor"),
            interval_id: s("interval_id"),
            mutex_object: s("mutex_object"),
        };
        let mut rec = serde_json::Map::new();
        for k in ["kind", "mk", "preemptor", "interval_id", "mutex_object"] {
            if let Some(v) = py.get(k) {
                rec.insert(k.into(), v.clone());
            }
        }
        let Some(d) = plot::build(&cx, &req) else {
            rec.insert("none".into(), json!(true));
            writeln!(w, "{}", Value::Object(rec)).unwrap();
            continue;
        };
        let kind = req.kind.as_str();
        rec.insert("title".into(), json!(d.title));
        rec.insert(
            "color".into(),
            match &d.color {
                PlotColor::Hex(c) => json!(hex(*c)),
                other => json!(format!("{other:?}")),
            },
        );
        rec.insert(
            "preemptor_resolved".into(),
            if kind == "preempt" {
                json!(d.preemptor)
            } else {
                Value::Null
            },
        );
        rec.insert(
            "xs".into(),
            json!(d.points.iter().map(|p| p.x).collect::<Vec<_>>()),
        );
        rec.insert(
            "ys".into(),
            json!(d.points.iter().map(|p| p.y).collect::<Vec<_>>()),
        );
        let samples: Vec<Value> = sample_indexes(d.points.len())
            .into_iter()
            .map(|i| {
                let p = &d.points[i];
                json!([
                    i,
                    plot::mark_ns(p),
                    plot::point_note(&t, kind, &req.mk, d.preemptor.as_deref(), p),
                    plot::payload_class(&p.payload),
                    plot::endpoints(p).map(|(a, b)| vec![a, b]),
                    p.color.map(hex),
                ])
            })
            .collect();
        rec.insert("samples".into(), json!(samples));
        if !d.points.is_empty() {
            let y_as_time = plot::y_as_time(kind);
            let show_var = plot::show_variability(kind);
            let xs: Vec<i64> = d.points.iter().map(|p| p.x).collect();
            let ys: Vec<f64> = d.points.iter().map(|p| p.y).collect();
            let prefs = (kind == "tag").then(|| misc::tag_chart_preferences(&t, &req.mk));
            let st = hist::scatter_stats(&ys);
            let ax = hist::scatter_axis(&xs, &ys, &ts, y_as_time, prefs.as_ref());
            rec.insert(
                "scatter".into(),
                json!({"p5": st.p5, "p50": st.p50, "avg": st.avg, "stddev": st.stddev, "p95": st.p95,
                       "y0": ax.y0, "y1": ax.y1, "ylabels": ax.ylabels, "xlabels": ax.xlabels}),
            );
            let build = |mode: &str, view| hist::build_model(&ys, &ts, mode, y_as_time, show_var, view);
            let mut hm = serde_json::Map::new();
            for mode in ["auto", "linear", "percentile", "log"] {
                hm.insert(mode.into(), build(mode, None).map_or(Value::Null, |m| hist_json(&m)));
            }
            rec.insert("hist".into(), Value::Object(hm));
            let mut zoom = serde_json::Map::new();
            for mode in ["linear", "percentile", "log"] {
                zoom.insert(mode.into(), zoom_json(|view| build(mode, view).unwrap(), &ts, y_as_time));
            }
            rec.insert("zoom".into(), Value::Object(zoom));
        }
        writeln!(w, "{}", Value::Object(rec)).unwrap();
    }
}
