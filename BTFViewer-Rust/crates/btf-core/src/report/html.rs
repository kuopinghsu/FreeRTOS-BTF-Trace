//! `stats_html.py`: the HTML fragments of the Statistics report (cards, KPI
//! grids, bar lists, heat matrices, inline SVG charts). Every function keeps
//! its Python name without the `html_` prefix; text is escaped with plain
//! `html.escape` (`_esc` of stats_html.py), like in Python.

use crate::ai::evidence::pyv::pystr;
use crate::ai::truthy;
use crate::compare::pyfmt::{fixed, html_escape as esc, int_commas, py_float_repr, strip, take_chars};
use crate::plot::misc::{format_tag_value, tag_axis_bounds, tag_inverse, tag_transform, TagPrefs};
use crate::stats::triage::{int_div, ResponseRow, TaskHealthRow, HEALTH_BAND_KEYS};
use crate::timefmt::format_time_trim;
use serde_json::Value;
use std::collections::HashSet;

/// `html_metric_definitions_card()`.
pub(super) const METRIC_DEFINITIONS_CARD: &str = include_str!("assets/metric_definitions.html");
const GLOSSARY: &str = include_str!("assets/glossary.html");
const GLOSSARY_NOTE: &str = "<li>@@RANGE_NOTE@@</li>";

/// One `html_diagnostic_kpi_grid` item (`hint` / `kind` empty = absent).
pub(super) struct Kpi {
    label: String,
    value: String,
    hint: String,
    kind: &'static str,
}

impl Kpi {
    pub(super) fn new(label: &str, value: impl Into<String>) -> Self {
        Kpi { label: label.into(), value: value.into(), hint: String::new(), kind: "" }
    }
    pub(super) fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
    pub(super) fn kind(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
}

/// `html_kpi` + `html_diagnostic_kpi_grid`.
pub(super) fn kpi_grid(kpis: &[Kpi]) -> String {
    if kpis.is_empty() {
        return String::new();
    }
    let mut out = String::from("<div class=\"kpi-grid\">");
    for k in kpis {
        let cls = if k.kind.is_empty() { "kpi".to_string() } else { format!("kpi {}", k.kind) };
        let value = if k.value.is_empty() { "—" } else { &k.value };
        out += &format!("<article class=\"{cls}\"><div class=\"k\">{}</div><div class=\"v\">{}</div>", esc(&k.label), esc(value));
        if !k.hint.is_empty() {
            out += &format!("<div class=\"s\">{}</div>", esc(&k.hint));
        }
        out += "</article>";
    }
    out + "</div>"
}

fn meta_rows(rows: &[(String, String)]) -> String {
    rows.iter().map(|(k, v)| format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v))).collect()
}

/// `html_scope_identity_card` arguments.
pub(super) struct ScopeIdentity<'a> {
    pub filename: &'a str,
    pub scope_type: &'a str,
    pub start: &'a str,
    pub end: &'a str,
    pub duration: &'a str,
    pub cores: usize,
    pub filters: &'a str,
    pub timestamp_mode: &'a str,
    pub task_count: usize,
    pub sample_note: &'a str,
}

pub(super) fn scope_identity_card(a: &ScopeIdentity) -> String {
    let or = |s: &str, d: &str| if s.is_empty() { d.to_string() } else { s.to_string() };
    let rows = [
        ("Trace file".to_string(), or(a.filename, "—")),
        ("Scope".into(), a.scope_type.into()),
        ("Start".into(), a.start.into()),
        ("End".into(), a.end.into()),
        ("Duration".into(), a.duration.into()),
        ("Cores".into(), a.cores.to_string()),
        ("Tasks in scope".into(), int_commas(a.task_count as i64)),
        ("Filters".into(), or(a.filters, "None")),
        ("Timestamps".into(), a.timestamp_mode.into()),
    ];
    let note = if a.sample_note.is_empty() {
        String::new()
    } else {
        format!("<p class=\"detail-note\">{}</p>", esc(a.sample_note))
    };
    format!(
        "<section class=\"report-card\" id=\"sec-analysis-scope\"><h2>Analysis Scope</h2>\
<table class=\"meta-table scope-table\"><tbody>{}</tbody></table>{note}</section>",
        meta_rows(&rows)
    )
}

/// `str(d.get(key) or "")`.
fn s(d: &Value, key: &str) -> String {
    match d.get(key) {
        Some(v) if truthy(v) => pystr(v),
        _ => String::new(),
    }
}

/// `str(d.get(key) or "").strip()`.
fn st(d: &Value, key: &str) -> String {
    strip(&s(d, key)).to_string()
}

fn or(v: String, default: &str) -> String {
    if v.is_empty() {
        default.to_string()
    } else {
        v
    }
}

/// `d.get(key) or []`.
fn items<'a>(d: &'a Value, key: &str) -> &'a [Value] {
    d.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// `int(float(raw))` for one evidence time (`None` when Python skips it).
fn evidence_time(raw: &Value) -> Option<i64> {
    let f = match raw {
        Value::Number(n) => n.as_i64().map(|i| i as f64).or_else(|| n.as_f64())?,
        Value::Bool(b) => *b as i64 as f64,
        Value::String(t) => strip(t).parse::<f64>().ok()?,
        _ => return None,
    };
    f.is_finite().then_some(f as i64)
}

/// Text cut to `n` characters, or whole while task names are still to be
/// replaced in it (`clip=False`): a cut name would not match and would leak.
fn clipped(s: &str, n: usize, clip: bool) -> &str {
    if clip {
        take_chars(s, n)
    } else {
        s
    }
}

/// `evidence_refs_from_findings(findings, format_ns=…, clip=…)`: `(label, time_text)`.
pub(super) fn evidence_refs_from_findings(findings: &[Value], format_ns: &dyn Fn(i64) -> String, clip: bool) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for f in findings.iter().filter(|f| f.is_object()) {
        let label = or(strip(&or(s(f, "title"), "Finding")).to_string(), "Finding");
        let mut times = Vec::new();
        for ev in items(f, "evidence").iter().filter(|e| e.is_object()) {
            let time = ["time", "start", "stop", "ns"]
                .iter()
                .filter_map(|k| ev.get(*k).filter(|v| !v.is_null()))
                .find_map(evidence_time);
            times.extend(time);
        }
        let mut text = times.iter().take(3).map(|t| format_ns(*t)).collect::<Vec<_>>().join(", ");
        if text.is_empty() {
            text = clipped(&st(f, "evidence_text"), 160, clip).to_string();
        }
        if text.is_empty() {
            continue;
        }
        out.push((label, text));
        if out.len() >= 12 {
            break;
        }
    }
    out
}

pub(super) fn evidence_refs_card(refs: &[(String, String)]) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let body: String = refs.iter().map(|(l, t)| format!("<tr><td>{}</td><td>{}</td></tr>", esc(l), esc(t))).collect();
    format!(
        "<section class=\"report-card\" id=\"sec-evidence-refs\"><h2>Evidence Refs</h2>\
<p class=\"detail-note\">Timestamps and measured evidence from Analysis Findings \
(export context; does not jump back into BTFViewer).</p>\
<table class=\"meta-table\"><thead><tr><th>Finding</th><th>Evidence / Time</th>\
</tr></thead><tbody>{body}</tbody></table></section>"
    )
}

/// `html_trace_metadata_card(...)` (`core_gap` = formatted avg / max).
pub(super) fn trace_metadata_card(
    span: &str,
    tasks: usize,
    segments: usize,
    sti_events: usize,
    context_switches: i64,
    core_gap: Option<(String, String)>,
    scope_title: &str,
) -> String {
    let mut rows = vec![
        (format!("Span{scope_title}"), span.to_string()),
        ("Tasks".into(), int_commas(tasks as i64)),
        ("Segments".into(), int_commas(segments as i64)),
        ("STI events".into(), int_commas(sti_events as i64)),
        (format!("Context switches{scope_title}"), int_commas(context_switches)),
    ];
    if let Some((avg, max)) = core_gap {
        rows.push((format!("Core gap avg{scope_title}"), avg));
        rows.push((format!("Core gap max{scope_title}"), max));
    }
    format!(
        "<section class=\"report-card\"><h2>Trace Metadata</h2>\
<p class=\"detail-note\">Trace-size counts. Diagnostic KPIs above summarise health.</p>\
<table class=\"meta-table\"><tbody>{}</tbody></table></section>",
        meta_rows(&rows)
    )
}

/// `html_rank_bars([(label, value, display), …], fill_kind="accent")`.
pub(super) fn rank_bars(items: &[(String, f64, String)]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let peak = items.iter().map(|i| i.1).fold(f64::NEG_INFINITY, f64::max).max(1.0);
    let mut out = String::from("<div class=\"rank-bars\">");
    for (i, (label, value, display)) in items.iter().enumerate() {
        let pct = (100.0 * value / peak).clamp(0.0, 100.0);
        let (label, display) = (esc(label), esc(display));
        out += &format!(
            "<div class=\"rank-bar\" title=\"{label}: {display}\"><span class=\"rank-bar-num\">{}</span>\
<span class=\"rank-bar-label\">{label}</span>\
<span class=\"rank-bar-track\"><span class=\"rank-bar-fill accent\" style=\"width:{pct:.1}%\"></span></span>\
<span class=\"rank-bar-value\">{display}</span></div>",
            i + 1
        );
    }
    out + "</div>"
}

/// `html_util_bar_row(label, pct, kind)`; `core` = the core style, else task.
pub(super) fn util_bar_row(label: &str, pct: f64, core: bool) -> String {
    let pct = pct.clamp(0.0, 100.0);
    let lab = esc(label);
    let kind = if core { "core" } else { "task" };
    format!(
        "<div class=\"util-row util-row-{kind}\" title=\"{lab}: {pct:.1}%\"><span class=\"util-label\">{lab}</span>\
<div class=\"util-bar\"><div class=\"util-bar-fill\" style=\"width:{pct:.1}%\"></div></div>\
<span class=\"util-pct util-pct-{kind}\">{pct:.1}%</span></div>"
    )
}

/// `html_util_section(title, rows, kind, lead_html=…)`.
pub(super) fn util_section(title: &str, rows: &[(&str, f64)], core: bool, lead_html: &str) -> String {
    let body = if rows.is_empty() {
        "<p class=\"empty\">No data</p>".to_string()
    } else {
        let items: String = rows.iter().map(|(l, p)| util_bar_row(l, *p, core)).collect();
        format!("<div class=\"util-list{}\">{items}</div>", if core { " util-list-core" } else { "" })
    };
    format!("<section class=\"report-card\"><h2>{}</h2>{lead_html}{body}</section>", esc(title))
}

/// `html_report_verdict(kind, body_html)`.
pub(super) fn report_verdict(kind: &str, body_html: &str) -> String {
    format!("<p class=\"report-verdict {kind}\"><strong>Verdict:</strong> {body_html}</p>")
}

/// `html_response_p99_chart(rows)`: top 8 by P99.
pub(super) fn response_p99_chart(rows: &[ResponseRow], ts: &str) -> String {
    let mut items: Vec<&ResponseRow> = rows.iter().collect();
    items.sort_by(|a, b| b.stats.p99_ns.cmp(&a.stats.p99_ns));
    items.truncate(8);
    if items.is_empty() {
        return String::new();
    }
    let bars: Vec<(String, f64, String)> = items
        .iter()
        .map(|r| (r.task.clone(), r.stats.p99_ns as f64, format_time_trim(r.stats.p99_ns as f64, ts)))
        .collect();
    format!(
        "<div class=\"metric-chart p99-chart\"><div class=\"metric-chart-head\"><div>\
<div class=\"metric-chart-title\">Highest response P99</div>\
<div class=\"metric-chart-subtitle\">Top observed tasks by P99 response time. \
Full percentile data remains in the table below.</div></div></div>{}</div>",
        rank_bars(&bars)
    )
}

/// `html_scheduling_balance_chart([(time, score, sigma), …])`.
pub(super) fn scheduling_balance_chart(samples: &[(String, Option<f64>, f64)]) -> String {
    let pts: Vec<(&str, f64, f64)> = samples
        .iter()
        .filter_map(|(t, score, sigma)| score.filter(|s| !s.is_nan()).map(|s| (t.as_str(), s.clamp(0.0, 100.0), *sigma)))
        .collect();
    if pts.is_empty() {
        return String::new();
    }
    let (width, height, pad_l, pad_r, pad_t, pad_b) = (760i64, 230i64, 52i64, 20i64, 24i64, 38i64);
    let plot_w = width - pad_l - pad_r;
    let plot_h = (height - pad_t - pad_b) as f64;
    let n = pts.len();
    let x = |i: usize| -> f64 {
        if n == 1 {
            pad_l as f64
        } else {
            pad_l as f64 + (plot_w * i as i64) as f64 / (n - 1) as f64
        }
    };
    let y = |score: f64| pad_t as f64 + plot_h * (1.0 - score / 100.0);
    let mut low_i = 0;
    for (i, p) in pts.iter().enumerate() {
        if p.1 < pts[low_i].1 {
            low_i = i;
        }
    }
    let mut svg = String::new();
    for mark in [0, 25, 50, 75, 100] {
        let gy = y(mark as f64);
        svg += &format!(
            "<line class=\"chart-gridline\" x1=\"{pad_l}\" x2=\"{}\" y1=\"{gy:.1}\" y2=\"{gy:.1}\"/>\
<text class=\"chart-axis-label\" text-anchor=\"end\" x=\"{}\" y=\"{:.1}\">{mark}</text>",
            width - pad_r,
            pad_l - 9,
            gy + 4.0
        );
    }
    let mut seen = HashSet::new();
    for i in [0, n / 2, n - 1] {
        if seen.insert(i) {
            svg += &format!(
                "<text class=\"chart-axis-label\" text-anchor=\"middle\" x=\"{:.1}\" y=\"{}\">{}</text>",
                x(i),
                height - 12,
                esc(pts[i].0)
            );
        }
    }
    let poly: Vec<String> = pts.iter().enumerate().map(|(i, p)| format!("{:.1},{:.1}", x(i), y(p.1))).collect();
    let mut dots = String::new();
    for (i, (time, score, sigma)) in pts.iter().enumerate() {
        dots += &format!(
            "<circle class=\"chart-point chart-point-{}\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\"><title>{} · Load balance {score:.0} · Util σ {sigma:.1}%</title></circle>",
            if i == low_i { "low" } else { "normal" },
            x(i),
            y(*score),
            esc(time)
        );
    }
    let (low_time, low_score, _) = pts[low_i];
    format!(
        "<div class=\"metric-chart scheduling-chart\"><div class=\"metric-chart-head\"><div>\
<div class=\"metric-chart-title\">Load balance over time</div>\
<div class=\"metric-chart-subtitle\">Lower scores indicate more uneven \
core utilization during that sample window.</div></div>\
<div class=\"chart-callout\"><span class=\"chart-callout-label\">Lowest</span><strong>{low_score:.0}</strong>\
<span class=\"chart-callout-note\">at {}</span></div></div>\
<svg class=\"trend-svg\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" role=\"img\" \
aria-label=\"Load balance score over time\">{svg}<polyline class=\"chart-line\" fill=\"none\" points=\"{}\"/>{dots}</svg></div>",
        esc(low_time),
        poly.join(" ")
    )
}

/// `_format_measured_values(values)`.
fn format_measured_values(values: &[Value]) -> String {
    let mut parts = Vec::new();
    for mv in values {
        let (Some(name), Some(value)) = (mv.get("name"), mv.get("value")) else { continue };
        let chunk = format!("{} {}{}", pystr(name), pystr(value), s(mv, "unit"));
        let mut chunk = chunk.trim_end_matches(crate::compare::pyfmt::py_isspace).to_string();
        if let Some(n) = mv.get("sample_count").filter(|v| !v.is_null()) {
            chunk += &format!(" (n={})", pystr(n));
        }
        parts.push(chunk);
    }
    parts.join("; ")
}

/// Python `str.title()`.
pub(crate) fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_cased = false;
    for c in text.chars() {
        if prev_cased {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        prev_cased = c.is_alphabetic();
    }
    out
}

fn meta(label: &str, text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("<div class=\"finding-meta\"><strong>{label}:</strong> {}</div>", esc(text))
    }
}

/// `html_finding_cards(findings, scope_title)`.
pub(super) fn finding_cards(findings: &[Value], scope_title: &str) -> String {
    if findings.is_empty() {
        return String::new();
    }
    let mut cards = String::new();
    for f in findings {
        let sev = or(s(f, "severity"), "info");
        let cls = match sev.as_str() {
            _ if f.get("id").and_then(Value::as_str) == Some("load_balance_ok") => "finding-ok",
            "error" => "sev-error",
            "warning" => "sev-warning",
            _ => "finding-info",
        };
        let inspect = st(f, "inspect");
        let mut href = st(f, "inspect_href");
        if !inspect.is_empty() && href.is_empty() {
            href = format!("#sec-{}", crate::compare::export::html_section_slug(&inspect));
        }
        let inspect_html = if inspect.is_empty() {
            String::new()
        } else {
            format!("<div class=\"finding-meta\"><strong>Inspect:</strong> <a href=\"{}\">{}</a></div>", esc(&href), esc(&inspect))
        };
        let mut evidence = st(f, "evidence_text");
        if evidence.is_empty() {
            evidence = match f.get("evidence") {
                Some(Value::Array(a)) => a.iter().filter(|x| truthy(x)).map(pystr).collect::<Vec<_>>().join("; "),
                Some(v) if truthy(v) => pystr(v),
                _ => String::new(),
            };
        }
        cards += &format!(
            "<article class=\"finding-card {cls}\"><h3>{} · {}</h3><p>{}</p>{}{}{}{}{inspect_html}{}</article>",
            esc(&title_case(&sev)),
            esc(&or(s(f, "title"), "Finding")),
            esc(&s(f, "text")),
            meta("Impact", &st(f, "impact")),
            meta("Measured", &format_measured_values(items(f, "measured_values"))),
            meta("Basis", &st(f, "comparison_basis")),
            meta("Evidence", &evidence),
            meta("Confidence", &st(f, "confidence")),
        );
    }
    format!(
        "<section class=\"report-card notes analysis-findings\"><h2>Analysis Findings{}</h2>\
<p class=\"detail-note\">Heuristic summary of load balance, CPU consumers, \
off-CPU gaps, thrashing, deadlines, tick health, and sync. \
Exported links open the matching report section; they do not jump back into BTFViewer.</p>\
<div class=\"finding-cards\">{cards}</div></section>",
        esc(scope_title)
    )
}

/// Non-empty `str(x)` of a list field.
fn strs(d: &Value, key: &str) -> Vec<String> {
    items(d, key).iter().map(pystr).filter(|x| !x.is_empty()).collect()
}

/// `html_trace_health_card(result, format_ns=…, scope_title=…)`.
pub(super) fn trace_health_card(result: &Value, format_ns: &dyn Fn(i64) -> String, scope_title: &str) -> String {
    let status = or(s(result, "status"), "pass");
    let (cls, label) = match status.as_str() {
        "pass" => ("finding-ok", "Pass".to_string()),
        "caution" => ("sev-warning", "Caution".into()),
        "insufficient" => ("sev-error", "Insufficient data".into()),
        other => ("finding-info", title_case(other)),
    };
    let checks = items(result, "checks");
    let n = result.get("issue_count").and_then(Value::as_i64).unwrap_or(0);
    let fmt = |v: Option<&Value>| match v {
        Some(v) => v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).map(format_ns).unwrap_or_else(|| pystr(v)),
        None => "None".into(),
    };
    let mut detail = String::new();
    for c in checks {
        let sev = or(s(c, "severity"), "info");
        let sev_cls = match sev.as_str() {
            "error" => "sev-error",
            "warning" => "sev-warning",
            _ => "finding-info",
        };
        let mut bits = Vec::new();
        if let Some(rng) = c.get("affected_range").filter(|r| r.get("start").is_some_and(|v| !v.is_null())) {
            bits.push(format!("<strong>Range:</strong> {} – {}", esc(&fmt(rng.get("start"))), esc(&fmt(rng.get("end")))));
        }
        let mut ents = strs(c, "affected_entities");
        if !ents.is_empty() {
            ents.truncate(12);
            bits.push(format!("<strong>Affected:</strong> {}", esc(&ents.join(", "))));
        }
        let refs = strs(c, "evidence_refs");
        if !refs.is_empty() {
            bits.push(format!("<strong>Evidence:</strong> {}", esc(&refs.join("; "))));
        }
        let lims = strs(c, "metric_limitations");
        if !lims.is_empty() {
            bits.push(format!("<strong>Limited:</strong> {}", esc(&lims.join(", "))));
        }
        let meta: String = bits.iter().map(|b| format!("<div class=\"finding-meta\">{b}</div>")).collect();
        detail += &format!(
            "<details class=\"trace-health-check {sev_cls}\"><summary>{} · {}</summary>{meta}</details>",
            esc(&title_case(&sev)),
            esc(&s(c, "summary"))
        );
    }
    if checks.is_empty() {
        detail = "<p class=\"detail-note\">No structural inconsistencies found in the \
parsed event model under the current checks.</p>"
            .into();
    }
    let mut lim_html = String::new();
    let limitations = strs(result, "metric_limitations");
    if !limitations.is_empty() {
        let lis: String = limitations.iter().map(|m| format!("<li>{}</li>", esc(m))).collect();
        lim_html = format!(
            "<h3 class=\"sub\">Limited metrics</h3>\
<p class=\"detail-note\">These sections may show <em>Insufficient data</em> \
or a limitation notice instead of a value.</p><ul>{lis}</ul>"
        );
    }
    let lis: String = items(result, "metric_availability")
        .iter()
        .filter(|a| a.get("state").and_then(Value::as_str) != Some("available"))
        .map(|a| {
            let reason = s(a, "reason");
            format!(
                "<li><strong>{}</strong>: {}{}</li>",
                esc(&a.get("metric").map(pystr).unwrap_or_else(|| "None".into())),
                esc(&a.get("state").map(pystr).unwrap_or_else(|| "None".into())),
                if reason.is_empty() { String::new() } else { format!(" — {}", esc(&reason)) }
            )
        })
        .collect();
    if !lis.is_empty() {
        lim_html += &format!(
            "<h3 class=\"sub\">Metric availability</h3>\
<p class=\"detail-note\">Metrics this trace cannot measure fully, and why.</p><ul>{lis}</ul>"
        );
    }
    format!(
        "<section class=\"report-card notes trace-health\"><h2>Trace Health Check{}</h2>\
<p class=\"detail-note\">Deterministic structural checks on the parsed \
event model. Independent of AI and of <em>Trace Health (TICK)</em>, \
which only measures tick regularity.</p>\
<p class=\"trace-health-status\"><span class=\"{cls}\">Status: {}</span> &middot; {n} issue(s)</p>{detail}{lim_html}</section>",
        esc(scope_title),
        esc(&label)
    )
}

/// `_heat_bin(value, max_v)`: fixed `heat-0` … `heat-5` class index.
fn heat_bin(value: f64, max_v: f64) -> i64 {
    if value <= 0.0 {
        return 0;
    }
    ((value / max_v.max(1.0) * 5.0).ceil() as i64).clamp(1, 5)
}

/// Options of [`matrix_heatmap`] (`html_matrix_heatmap` keyword arguments).
#[derive(Default)]
pub(super) struct Heat<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    /// Cells and the extra column print a `%` sign.
    pub percent: bool,
    pub diagonal_dash: bool,
    /// Colour-scale maximum (used when > 0).
    pub max_value: f64,
    /// One trailing plain column: (label, value per row), always in %.
    pub extra: Option<(&'a str, &'a [f64])>,
    /// `clip=False`: keep row labels whole (see [`clipped`]).
    pub full_labels: bool,
}

/// `html_matrix_heatmap(rows, cols, cells, …)`: `None` = dashed no-data cell.
pub(super) fn matrix_heatmap(rows: &[String], cols: &[String], cells: &[Vec<Option<f64>>], o: &Heat) -> String {
    if rows.is_empty() || cols.is_empty() {
        return String::new();
    }
    let mut max_v = cells.iter().flatten().flatten().fold(0.0f64, |m, v| m.max(*v));
    max_v = if o.max_value > 0.0 { o.max_value } else { max_v.max(1.0) };
    let mut out = format!("<div class=\"heat-wrap\"><div class=\"heat-matrix-head\"><div class=\"heat-matrix-title\">{}</div>", esc(o.title));
    if !o.subtitle.is_empty() {
        out += &format!("<div class=\"heat-matrix-subtitle\">{}</div>", esc(o.subtitle));
    }
    let col_count = cols.len() + o.extra.is_some() as usize;
    let mut grid_style = format!("--col-count:{col_count}");
    // Core names stay whole (a cut "Core_10" reads "Core_1"), so the columns
    // must be wide enough for them; the wrapper scrolls if they need more room.
    let label_len = cols.iter().map(|c| c.chars().count()).max().unwrap_or(0).min(24);
    if label_len > 6 {
        grid_style += &format!(
            ";grid-template-columns:minmax(90px, 130px) repeat({col_count}, minmax(calc({label_len}ch + 16px), 1fr))"
        );
    }
    out += &format!("</div><div class=\"heat-grid\" style=\"{grid_style}\"><div class=\"heat-grid-corner\"></div>");
    for c in cols {
        out += &format!("<div class=\"heat-grid-collabel\" title=\"{0}\">{0}</div>", esc(c));
    }
    if let Some((label, _)) = o.extra {
        out += &format!("<div class=\"heat-grid-collabel\" title=\"{}\">{}</div>", esc(label), esc(take_chars(label, 8)));
    }
    let suffix = if o.percent { "%" } else { "" };
    let col_esc: Vec<String> = cols.iter().map(|c| esc(c)).collect();
    for (i, row) in rows.iter().enumerate() {
        let re = esc(row);
        out += &format!("<div class=\"heat-grid-rowlabel\" title=\"{re}\">{}</div>", esc(clipped(row, 16, !o.full_labels)));
        for (j, col) in cols.iter().enumerate() {
            if o.diagonal_dash && row == col {
                out += &format!("<div class=\"heat-grid-cell heat-grid-diagonal\" title=\"{re}\">—</div>");
                continue;
            }
            match cells.get(i).and_then(|l| l.get(j)).copied().flatten() {
                None => out += "<div class=\"heat-grid-cell heat-grid-nodata\" title=\"No data\">—</div>",
                Some(v) => {
                    let label = format!("{v:.0}{suffix}");
                    out += &format!(
                        "<div class=\"heat-grid-cell heat-{}\" title=\"{re} → {}: {label}\">{label}</div>",
                        heat_bin(v, max_v),
                        col_esc[j]
                    );
                }
            }
        }
        if let Some((label, values)) = o.extra {
            match values.get(i) {
                None => out += "<div class=\"heat-grid-cell heat-grid-nodata\" title=\"No data\">—</div>",
                Some(v) => {
                    out += &format!(
                        "<div class=\"heat-grid-cell heat-grid-extra\" title=\"{re}: {} {v:.0}%\">{v:.0}%</div>",
                        esc(label)
                    )
                }
            }
        }
    }
    out + "</div></div>"
}

/// `html_heat_legend()`.
pub(super) const HEAT_LEGEND: &str = "<div class=\"heat-legend\"><div class=\"heat-legend-grid\">\
<span>0%</span><div class=\"heat-legend-bar\"></div><span>100%</span>\
<span>Lower</span><span></span><span>Higher</span></div></div>";

/// `html_percentile_bars(rows, title="Response P50–P99")`: first 12 rows.
pub(super) fn percentile_bars(rows: &[ResponseRow], clip: bool) -> String {
    const TITLE: &str = "Response P50–P99";
    let items = &rows[..rows.len().min(12)];
    if items.is_empty() {
        return String::new();
    }
    let mut max_v = 1.0f64;
    for r in items {
        let v = if r.stats.p99_ns != 0 { r.stats.p99_ns } else { r.stats.max_ns };
        max_v = max_v.max(v as f64);
    }
    let (width, label_w, pad, row_h, header) = (640i64, 110i64, 12i64, 22i64, 28i64);
    let h = header + items.len() as i64 * row_h + 10;
    let plot_w = 80.0f64.max((width - label_w - pad - 80) as f64);
    let label_f = label_w as f64;
    let mut out = format!(
        "<div class=\"heat-wrap\"><svg class=\"pctile-svg\" xmlns=\"http://www.w3.org/2000/svg\" \
viewBox=\"0 0 {width} {h}\" width=\"{width}\" height=\"{h}\" role=\"img\" aria-label=\"{TITLE}\">\
<text class=\"pctile-title\" x=\"{pad}\" y=\"16\" font-size=\"12\" font-weight=\"600\">{TITLE}</text>\
<text class=\"pctile-sub\" x=\"{}\" y=\"16\" text-anchor=\"end\" font-size=\"11\">interval = P50–P99</text>",
        width - pad
    );
    for (i, r) in items.iter().enumerate() {
        let y = header + i as i64 * row_h;
        let (p50, p95, p99) = (r.stats.p50_ns as f64, r.stats.p95_ns as f64, r.stats.p99_ns as f64);
        let x0 = label_f + plot_w * p50 / max_v;
        let x1 = label_f + plot_w * p99.max(p50) / max_v;
        let x95 = label_f + plot_w * p95 / max_v;
        out += &format!(
            "<text class=\"pctile-label\" x=\"8\" y=\"{}\" font-size=\"11\">{}</text>\
<rect class=\"pctile-bar\" x=\"{x0:.1}\" y=\"{}\" width=\"{:.1}\" height=\"8\" rx=\"3\"/>\
<line class=\"pctile-marker\" x1=\"{x95:.1}\" y1=\"{}\" x2=\"{x95:.1}\" y2=\"{}\" stroke-width=\"2\"/>",
            y + 14,
            esc(clipped(&r.task, 16, clip)),
            y + 6,
            (x1 - x0).max(2.0),
            y + 4,
            y + 16
        );
    }
    out + "</svg></div>"
}

/// `html_health_bars(rows)`: the 16 lowest scores.
pub(super) fn health_bars(rows: &[TaskHealthRow], clip: bool) -> String {
    let mut items: Vec<&TaskHealthRow> = rows.iter().collect();
    items.sort_by_key(|r| r.score);
    items.truncate(16);
    if items.is_empty() {
        return String::new();
    }
    let mut out = String::from("<div class=\"health-bars\">");
    for r in items {
        // Python keeps every band whose *mark* is a non-empty string, and the
        // `ok` mark is "✓": all six bands are always listed.
        let reasons: Vec<&str> =
            HEALTH_BAND_KEYS.iter().zip(r.marks()).filter(|(_, m)| !m.is_empty()).map(|(k, _)| *k).collect();
        let reason = if reasons.is_empty() { "no deductions".to_string() } else { reasons.join(", ") };
        let score = r.score.clamp(0, 100);
        out += &format!(
            "<div class=\"pct-bar\" title=\"{}: score {score}/100 · {reason}\"><span class=\"lab\">{}</span>\
<div class=\"track\"><div class=\"fill\" style=\"width:{score}%\"></div></div><span>{score} · {reason}</span></div>",
            esc(&r.task),
            esc(clipped(&r.task, 18, clip))
        );
    }
    out + "</div>"
}

/// One `_tag_sample_detail_rows` item.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TagSampleRow {
    pub channel: String,
    pub label: String,
    pub time_ns: i64,
    /// `_format_time(time_ns)`
    pub time: String,
    /// `_format_tag_value(value_num)`
    pub value: String,
    pub value_num: f64,
    pub prefs: TagPrefs,
    pub core: String,
}

/// `html_tag_overview(samples, time_fmt=…)`: samples arrive highest value
/// first; the first 8 channels get a series chart and their extreme samples.
pub(super) fn tag_overview(samples: Vec<TagSampleRow>) -> String {
    const EMPTY: &str = "<p class=\"empty\">No tag samples in scope</p>";
    let mut by_label: indexmap::IndexMap<String, Vec<TagSampleRow>> = Default::default();
    for smp in samples {
        let key = if smp.channel.is_empty() { smp.label.clone() } else { smp.channel.clone() };
        by_label.entry(key).or_default().push(smp);
    }
    let mut out = String::new();
    for (channel, mut group) in by_label.into_iter().take(8) {
        let lab = or(group[0].label.clone(), &channel);
        group.sort_by_key(|s| s.time_ns);
        let vals: Vec<f64> = group.iter().map(|s| s.value_num).collect();
        let (mut transitions, mut plateau, mut run) = (0usize, 1usize, 1usize);
        for w in vals.windows(2) {
            if w[1] != w[0] {
                transitions += 1;
                plateau = plateau.max(run);
                run = 1;
            } else {
                run += 1;
            }
        }
        plateau = plateau.max(run);
        let unique = vals.iter().map(|v| (v + 0.0).to_bits()).collect::<HashSet<_>>().len();
        let mn = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let mx = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let times: Vec<i64> = group.iter().map(|s| s.time_ns).collect();
        // Sorted on the printed value, first / last of a stable sort.
        let printed = |s: &TagSampleRow| s.value.replace(',', "").parse::<f64>().unwrap_or(0.0);
        let (mut lo_i, mut hi_i) = (0, 0);
        let keys: Vec<f64> = group.iter().map(printed).collect();
        for (i, k) in keys.iter().enumerate() {
            if *k < keys[lo_i] {
                lo_i = i;
            }
            if *k >= keys[hi_i] {
                hi_i = i;
            }
        }
        let mut shown = vec![&group[lo_i]];
        if hi_i != lo_i {
            shown.push(&group[hi_i]);
        }
        let (first, last) = (&group[0], &group[group.len() - 1]);
        if !shown.contains(&first) {
            shown.push(first);
        }
        if !shown.contains(&last) {
            shown.push(last);
        }
        let rows: String = shown
            .iter()
            .map(|s| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(&s.time),
                    esc(&s.value),
                    esc(if s.core.is_empty() { "—" } else { &s.core })
                )
            })
            .collect();
        out += &format!(
            "<h3 class=\"sub\">{}</h3><p class=\"detail-note\">{} samples · {unique} distinct values · \
{transitions} transitions · longest plateau {plateau} · min {} / max {}</p>{}\
<table><thead><tr><th>Time</th><th>Value</th><th>Core</th></tr></thead><tbody>{rows}</tbody></table>",
            esc(&lab),
            group.len(),
            esc(&format_tag_value(mn)),
            esc(&format_tag_value(mx)),
            // `time_ns` is in the unit of the trace, so the axis takes the formatted times.
            tag_series_svg(&vals, &times, (&first.time, &last.time), &first.prefs)
        );
    }
    if out.is_empty() {
        EMPTY.into()
    } else {
        out
    }
}

/// `_sparkline(vals, preferences=…, times=…, time_labels=…)`.
fn tag_series_svg(vals: &[f64], times: &[i64], time_labels: (&str, &str), prefs: &TagPrefs) -> String {
    if vals.is_empty() {
        return String::new();
    }
    let (width, height) = (640i64, 180i64);
    let (lo, hi) = tag_axis_bounds(vals, prefs);
    let low = tag_transform(lo, prefs);
    let span = tag_transform(hi, prefs) - low;
    let (left, right, top, bottom) = (100i64, width - 16, 16i64, height - 30);
    let (t0, t1) = (times[0], times[times.len() - 1]);
    let dt = if t1 == t0 { 1 } else { t1 - t0 };
    let plot_h = (bottom - top) as f64;
    let pts: Vec<String> = times
        .iter()
        .zip(vals)
        .map(|(t, v)| {
            let x = left as f64 + int_div((right - left) as i128 * (t - t0) as i128, dt as i128);
            let y = bottom as f64 - plot_h * (tag_transform(*v, prefs) - low) / span;
            format!("{x:.2},{y:.2}")
        })
        .collect();
    let mut ticks = String::new();
    for i in 0..5 {
        let y = bottom as f64 - plot_h * i as f64 / 4.0;
        let label = format_tag_value(tag_inverse(low + span * i as f64 / 4.0, prefs));
        ticks += &format!(
            "<path d=\"M{left} {}H{right}\" stroke=\"#94a3b8\" opacity=\".3\"/>\
<text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"currentColor\" font-size=\"11\">{}</text>",
            py_float_repr(y),
            left - 6,
            py_float_repr(y + 4.0),
            esc(&label)
        );
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" role=\"img\" \
aria-label=\"Tag time series, value versus time\" style=\"width:100%;max-width:{width}px\">{ticks}\
<path d=\"M{left} {top}V{bottom}H{right}\" fill=\"none\" stroke=\"currentColor\"/>\
<polyline class=\"sparkline-line\" fill=\"none\" stroke-width=\"1.5\" points=\"{}\"/>\
<text x=\"{left}\" y=\"{y}\" fill=\"currentColor\" font-size=\"11\">{}</text>\
<text x=\"{right}\" y=\"{y}\" text-anchor=\"end\" fill=\"currentColor\" font-size=\"11\">{}</text></svg>",
        pts.join(" "),
        esc(time_labels.0),
        esc(time_labels.1),
        y = height - 8
    )
}

/// `html_glossary(range_note=…)` (`range_note` = `<li>…</li>` or empty).
pub(super) fn glossary(range_note: &str) -> String {
    GLOSSARY.replacen(GLOSSARY_NOTE, range_note, 1)
}

/// `f"{x:.Nf}%"`.
pub(super) fn pct(x: f64, n: usize) -> String {
    format!("{}%", fixed(x, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tag_overview_shows_times_and_values_as_the_table_does() {
        // Timestamps of a trace in µs, the highest value first.
        let sample = |time_ns: i64, value_num: f64| TagSampleRow {
            channel: "t".into(),
            label: "t".into(),
            time_ns,
            time: format_time_trim(time_ns as f64, "us"),
            value: format_tag_value(value_num),
            value_num,
            prefs: TagPrefs::default(),
            core: String::new(),
        };
        let (first, last) = (sample(1100, 1234567.0), sample(1300, 2000000.0));
        let html = tag_overview(vec![last.clone(), first.clone()]);
        assert!(html.contains(&format!(">{}</text>", first.time)) && html.contains(&format!(">{}</text>", last.time)), "{html}");
        assert!(first.time.ends_with(" ms") && !html.contains(" ns</text>"), "{html}");
        assert!(html.contains("min 1,234,567 / max 2,000,000"), "{html}");
        // Each sample is listed once.
        assert_eq!(html.matches("<tr><td>").count(), 2, "{html}");
    }

    #[test]
    fn title_case_matches_python() {
        assert_eq!(title_case("warning"), "Warning");
        assert_eq!(title_case("LOW priority it's"), "Low Priority It'S");
    }

    #[test]
    fn heat_matrix_keeps_core_names_apart() {
        let cores: Vec<String> = (0..12).map(|i| format!("Core_{i}")).collect();
        let matrix = |cores: &[String]| {
            let heat = Heat { title: "T", ..Default::default() };
            matrix_heatmap(&["0 ns".to_string()], cores, &[vec![Some(1.0); cores.len()]], &heat)
        };
        let html = matrix(&cores);
        for core in &cores {
            assert!(html.contains(&format!("title=\"{core}\">{core}</div>")), "{html}");
        }
        // The columns are wide enough for "Core_10".
        assert!(html.contains("repeat(12, minmax(calc(7ch + 16px), 1fr))"), "{html}");
        assert!(matrix(&cores[..8]).contains("class=\"heat-grid\" style=\"--col-count:8\""));
    }

    #[test]
    fn heat_bins() {
        assert_eq!(heat_bin(0.0, 100.0), 0);
        assert_eq!(heat_bin(0.1, 100.0), 1);
        assert_eq!(heat_bin(20.0, 100.0), 1);
        assert_eq!(heat_bin(20.1, 100.0), 2);
        assert_eq!(heat_bin(250.0, 100.0), 5);
        assert_eq!(heat_bin(0.5, 0.2), 3); // the scale never drops below 1.0
    }

    #[test]
    fn measured_values_text() {
        let v = json!([{"name": "Max", "value": 12.5, "unit": " µs", "sample_count": 4}, {"name": "x"}, {"name": "n", "value": 3, "unit": ""}]);
        assert_eq!(format_measured_values(v.as_array().unwrap()), "Max 12.5 µs (n=4); n 3");
    }

    #[test]
    fn evidence_refs_prefer_times_over_text() {
        let f = json!([
            {"title": "A", "evidence": [{"label": "x", "time": 1000.0}, {"start": 5}], "evidence_text": "text"},
            {"title": " ", "evidence": [], "evidence_text": " tail "},
            {"title": "C", "evidence": []},
        ]);
        let refs = evidence_refs_from_findings(f.as_array().unwrap(), &|t| format!("{t}!"), true);
        assert_eq!(refs, vec![("A".into(), "1000!, 5!".into()), ("Finding".into(), "tail".into())]);
    }

    #[test]
    fn glossary_note_slot() {
        assert!(GLOSSARY.contains(GLOSSARY_NOTE));
        assert!(!glossary("").contains("RANGE_NOTE"));
        assert!(glossary("<li>hi</li>").contains("<ul><li>hi</li><li><strong>"));
    }

    #[test]
    fn heatmap_dashes() {
        let l = vec!["a".to_string(), "b".to_string()];
        let h = matrix_heatmap(&l, &l, &[vec![Some(0.0), None], vec![Some(3.0), Some(1.0)]], &Heat { title: "t", diagonal_dash: true, ..Default::default() });
        assert_eq!(h.matches("heat-grid-diagonal").count(), 2);
        assert_eq!(h.matches("heat-grid-nodata").count(), 1);
        assert!(h.contains("title=\"b → a: 3\">3</div>"));
    }
}
