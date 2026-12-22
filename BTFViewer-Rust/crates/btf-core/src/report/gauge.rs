//! `stats._load_balance_gauge_html`: the Load Balance Score + σ half-dials
//! above the Core Utilization bars, as theme-aware inline SVG.

use crate::compare::pyfmt::py_float_repr;
use crate::stats::common::py_round;
use crate::stats::overview::LoadBalance;

const SIGMA_SCALE: f64 = 60.0;
const SIGMA_WARN: f64 = 30.0;
const SIGMA_RED: f64 = 50.0;
/// Dial radius, needle length and centre line of `_lb_gauge_svg_body`.
const R: f64 = 48.0;
const NEEDLE: f64 = 32.0;
const CY: f64 = 88.0;

/// `_lb_polar(cx, cy, r, deg)`.
fn polar(cx: f64, r: f64, deg: f64) -> (f64, f64) {
    let rad = deg.to_radians();
    (cx + rad.cos() * r, CY - rad.sin() * r)
}

struct Dial<'a> {
    uid: String,
    cx: f64,
    value: f64,
    max_v: f64,
    zone: &'a str,
    title: &'a str,
    value_label: String,
    legend: &'a str,
}

/// `_lb_gauge_svg_body(...)`.
fn dial_svg(d: &Dial, sans: &str) -> String {
    let (end_color, grad0, grad1) = match d.zone {
        "red" => ("#E53935", "#EF5350", "#E53935"),
        "amber" => ("#E0A020", "#3B82F6", "#14B8A6"),
        _ => ("#22C55E", "#3B82F6", "#14B8A6"),
    };
    let value_cls = match d.zone {
        "red" => "lb-value-red",
        "amber" => "lb-value-amber",
        _ => "lb-value-ok",
    };
    let r = py_float_repr(R);
    let (sx, sy) = polar(d.cx, R, 180.0);
    let (ex, ey) = polar(d.cx, R, 0.0);
    let track = format!("M {sx:.2} {sy:.2} A {r} {r} 0 0 1 {ex:.2} {ey:.2}");
    let end_deg = 180.0 - (d.value.min(d.max_v).max(0.0) / d.max_v.max(1e-9)) * 180.0;
    let fill = if 180.0 - end_deg < 0.5 {
        format!("M {sx:.2} {sy:.2}")
    } else {
        let (ex, ey) = polar(d.cx, R, end_deg);
        format!("M {sx:.2} {sy:.2} A {r} {r} 0 0 1 {ex:.2} {ey:.2}")
    };
    let (tip_x, tip_y) = polar(d.cx, NEEDLE, end_deg);
    let value_y = CY - py_round(R * 0.28) as f64;
    let (cx, cy, uid) = (py_float_repr(d.cx), py_float_repr(CY), &d.uid);
    let Dial { title, value_label, legend, .. } = d;
    format!(
        "<defs><linearGradient id=\"{uid}\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"0%\">\
<stop offset=\"0%\" stop-color=\"{grad0}\"/>\
<stop offset=\"55%\" stop-color=\"{grad1}\"/>\
<stop offset=\"100%\" stop-color=\"{end_color}\"/></linearGradient></defs>\
<text x=\"{cx}\" y=\"18\" text-anchor=\"middle\" class=\"lb-title\" font-family=\"{sans}\" font-size=\"10\" font-weight=\"600\">{title}</text>\
<path d=\"{track}\" fill=\"none\" class=\"lb-track\" stroke-width=\"8\" stroke-linecap=\"round\"/>\
<path d=\"{fill}\" fill=\"none\" class=\"lb-value-arc\" pathLength=\"100\" stroke=\"url(#{uid})\" stroke-width=\"8\" stroke-linecap=\"round\"/>\
<line x1=\"{cx}\" y1=\"{cy}\" x2=\"{tip_x:.2}\" y2=\"{tip_y:.2}\" class=\"lb-needle\" style=\"transform-origin:{cx}px {cy}px\" stroke-width=\"2\" stroke-linecap=\"round\"/>\
<circle cx=\"{cx}\" cy=\"{cy}\" r=\"3.5\" class=\"lb-hub\" stroke-width=\"1.75\"/>\
<text x=\"{cx}\" y=\"{value_y:.0}\" text-anchor=\"middle\" class=\"{value_cls}\" font-family=\"{sans}\" font-size=\"12\" font-weight=\"700\">{value_label}</text>\
<text x=\"{cx}\" y=\"{:.0}\" text-anchor=\"middle\" class=\"lb-muted\" font-family=\"{sans}\" font-size=\"9\">{legend}</text>",
        CY + 16.0
    )
}

/// `_load_balance_gauge_html(metrics, width=600)`. `sans` / `mono` are the
/// installed UI font families the host resolved (see `ReportInput`).
pub(super) fn load_balance_gauge(lb: &LoadBalance, sans: &str, mono: &str) -> String {
    let score = lb.score.clamp(0.0, 100.0);
    let (gini, stddev) = (lb.gini, lb.stddev);
    let sigma_zone = if stddev > SIGMA_RED {
        "red"
    } else if stddev > SIGMA_WARN {
        "amber"
    } else {
        "ok"
    };
    let uid = format!("lb{}", ((score * 17.0 + stddev * 13.0) as i64).abs());
    let bg_cls = match lb.zone {
        "red" => "lb-bg lb-bg-red",
        "amber" => "lb-bg lb-bg-amber",
        _ => "lb-bg",
    };
    let left = dial_svg(
        &Dial {
            uid: format!("{uid}S"),
            cx: 70.0,
            value: score,
            max_v: 100.0,
            zone: if score < 70.0 { "red" } else { "ok" },
            title: "Load Balance Score",
            value_label: format!("{score:.0}%"),
            legend: "100 = evenly distributed · 0 = highly uneven",
        },
        sans,
    );
    let right = dial_svg(
        &Dial {
            uid: format!("{uid}D"),
            cx: 230.0,
            value: stddev.min(SIGMA_SCALE),
            max_v: SIGMA_SCALE,
            zone: sigma_zone,
            title: "Std Deviation (σ)",
            value_label: format!("{stddev:.1}%"),
            legend: "0–60% · warn &gt; 30%",
        },
        sans,
    );
    let chip = match lb.zone {
        "red" => format!(
            "<rect x=\"210\" y=\"8\" width=\"80\" height=\"18\" rx=\"5\" class=\"lb-chip-red\"/>\
<text x=\"250\" y=\"21\" text-anchor=\"middle\" class=\"lb-chip-text-red\" font-family=\"{sans}\" font-size=\"10\" font-weight=\"700\">Unbalanced</text>"
        ),
        "amber" => format!(
            "<rect x=\"228\" y=\"8\" width=\"62\" height=\"18\" rx=\"5\" class=\"lb-chip-amber\"/>\
<text x=\"259\" y=\"21\" text-anchor=\"middle\" class=\"lb-chip-text-amber\" font-family=\"{sans}\" font-size=\"10\" font-weight=\"700\">σ &gt; 30%</text>"
        ),
        _ => String::new(),
    };
    format!(
        "<div class=\"lb-gauge-embed\"><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 300 150\" \
width=\"600\" height=\"300\" role=\"img\" class=\"lb-gauge-svg theme-aware-svg\" \
aria-label=\"Load Balance Score {score:.0} percent, sigma {stddev:.1} percent\">\
<rect width=\"300\" height=\"150\" rx=\"8\" class=\"{bg_cls}\"/>{left}{right}\
<text x=\"150.0\" y=\"142\" text-anchor=\"middle\" class=\"lb-muted\" font-family=\"{mono}\" font-size=\"9\">\
G={gini:.3} · Score=100×(1−Gini)</text>{chip}</svg></div>"
    )
}
