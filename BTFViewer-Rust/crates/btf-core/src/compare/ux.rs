//! Ports of the `ux_explore.compare_*` helpers: Δ-cell parsing, Notable
//! Changes / verdict, the summary strip, chart rows, the Core Migrations
//! view filter and the HTML chart components used by the export.

use crate::names::NumOrd;
use super::pyfmt::{fixed, fixed_commas, fixed_plus, html_escape, int_commas, strip, take_chars};
use super::{
    Cards, Cell, ChartRow, CompareTables, Identity, InvestigateTarget, MigView, Notable, NotableBullet,
    NotableRow, PairItem, Rows, Strip,
};
use crate::stats::common::py_round;
use once_cell::sync::Lazy;
use regex::Regex;

static DELTA_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([+\-−])?\s*([\d.]+)\s*(?:(ns|µs|us|μs|ms|s|/s|%|pp)(/s)?)?$").unwrap()
});
static VALUE_PAREN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\([^)]*\)\s*$").unwrap());
static TASK_PAREN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\(([^)]+)\)\s*$").unwrap());
static MIG_FAMILY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^([A-Za-z_][\w.-]*)").unwrap());

const NOTABLE_REL: f64 = 0.05;
const NOTABLE_TIME_NS: f64 = 50_000.0;
const NOTABLE_COUNT: f64 = 2.0;
const NOTABLE_COUNT_ABS: f64 = 50.0;
const NOTABLE_PP: f64 = 1.0;

const SUMMARY_STRIP_LABELS: [&str; 12] = [
    "Span",
    "Span (cursor range)",
    "Context switches",
    "Context switches /s",
    "Migrations (total)",
    "Migrations /s",
    "Missed ticks (est.)",
    "Response P99 (worst task)",
    "Mutex blocking (total)",
    "Mutex blocking /s",
    "Blocking time /s",
    "Deadline misses",
];

// ---------------------------------------------------------------------------
// Δ cells
// ---------------------------------------------------------------------------

fn unit_ns(unit: &str) -> Option<f64> {
    Some(match unit {
        "ns" => 1.0,
        "us" | "µs" | "μs" => 1000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => return None,
    })
}

/// `_VALUE_PAREN_RE.sub("", s.strip().replace("−","-").replace(",","")).strip()`
fn delta_prep(text: &str) -> String {
    let s = strip(text).replace('−', "-").replace(',', "");
    let s = VALUE_PAREN_RE.replace_all(&s, "");
    strip(&s).to_string()
}

/// `parse_signed_delta(text)` on `str(text or "")` → `(signed, kind)`.
pub fn parse_signed_delta(text: &str) -> Option<(f64, &'static str)> {
    let s = delta_prep(text);
    if s.is_empty() || s == "—" || s == "–" || s == "-" {
        return None;
    }
    let m = DELTA_RE.captures(&s)?;
    let sign = if m.get(1).map(|g| g.as_str()) == Some("-") { -1.0 } else { 1.0 };
    let val: f64 = m.get(2)?.as_str().parse().ok()?;
    let unit = m.get(3).map(|g| g.as_str().to_lowercase()).unwrap_or_default();
    let per_s = m.get(4).is_some_and(|g| !g.as_str().is_empty());
    if let Some(mult) = unit_ns(&unit) {
        return Some((sign * val * mult, if per_s { "rate" } else { "time" }));
    }
    if unit == "%" || unit == "pp" {
        return Some((sign * val, "pct"));
    }
    if unit == "/s" {
        return Some((sign * val, "rate"));
    }
    Some((sign * val, "count"))
}

/// `compare_delta_scale_family(text)`.
pub fn compare_delta_scale_family(text: &str) -> &'static str {
    let s = delta_prep(text);
    let Some(m) = (if s.is_empty() { None } else { DELTA_RE.captures(&s) }) else {
        return "count";
    };
    let unit = m.get(3).map(|g| g.as_str().to_lowercase()).unwrap_or_default();
    if unit_ns(&unit).is_some() {
        "time_ns"
    } else if unit == "/s" {
        "per_s"
    } else if unit == "%" || unit == "pp" {
        "pct"
    } else {
        "count"
    }
}

/// `_cell_magnitude(value)`.
pub fn cell_magnitude(c: &Cell) -> Option<f64> {
    parse_signed_delta(&c.truthy_text()).map(|p| p.0.abs())
}

/// `_cell_magnitude(number)` for a chart value (int or float in Python).
pub fn num_magnitude(v: f64) -> Option<f64> {
    let c = if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        Cell::Int(v as i64)
    } else {
        Cell::Float(v)
    };
    cell_magnitude(&c)
}

/// `_flip_delta_text(text)`.
pub fn flip_delta_text(text: &str) -> String {
    let s = strip(text);
    if s.is_empty() || s == "—" || s == "–" || s == "0" || s == "0.0" {
        return s.to_string();
    }
    let mut it = s.chars();
    let first = it.next().unwrap();
    let rest = it.as_str();
    match first {
        '+' => format!("−{rest}"),
        '-' | '−' => format!("+{rest}"),
        _ => format!("+{s}"),
    }
}

/// `_task_from_cell(text)`.
pub fn task_from_cell(text: &str) -> String {
    TASK_PAREN_RE
        .captures(text)
        .and_then(|m| m.get(1))
        .map(|g| strip(g.as_str()).to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Candidates / notable changes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Candidate {
    label: String,
    metric: String,
    delta: String,
    signed: f64,
    kind: &'static str,
    a: Option<Cell>,
    b: Option<Cell>,
}

/// `_row_cells(row, …, name_idx, delta_idx, a_idx, b_idx)` on a list row.
fn row_cells(row: &[Cell], name_idx: usize, delta_idx: usize, a_idx: usize, b_idx: usize) -> (String, Option<Cell>, Option<Cell>, Option<Cell>) {
    let (label, delta) = if row.len() > name_idx.max(delta_idx) {
        (row[name_idx].truthy_text(), Some(row[delta_idx].clone()))
    } else {
        (String::new(), None)
    };
    (label, delta, row.get(a_idx).cloned(), row.get(b_idx).cloned())
}

fn delta_text(d: &Option<Cell>) -> String {
    d.as_ref().map(|c| c.truthy_text()).unwrap_or_default()
}

fn delta_str(d: &Option<Cell>) -> String {
    // str(delta) (None → "None")
    d.as_ref().map(|c| c.text()).unwrap_or_else(|| "None".into())
}

fn skip_summary_label(label: &str) -> bool {
    let low = label.to_lowercase();
    low.contains("load balance") || low.contains("tick health") || low.contains("tick mode")
}

fn candidates_from_tables(t: &CompareTables) -> Vec<Candidate> {
    let mut out = Vec::new();
    for row in &t.summary {
        let (label, delta, a, b) = row_cells(row, 0, 3, 1, 2);
        if label.is_empty() || skip_summary_label(&label) {
            continue;
        }
        let Some((signed, kind)) = parse_signed_delta(&delta_text(&delta)) else { continue };
        out.push(Candidate { label, metric: "summary".into(), delta: delta_str(&delta), signed, kind, a, b });
    }
    let specs: [(&Rows, &str, usize, usize, usize, usize); 5] = [
        (&t.execution, "exec max", 0, 7, 5, 6),
        (&t.blocking, "block avg", 0, 7, 3, 4),
        (&t.inter_arrival, "inter avg", 0, 7, 3, 4),
        (&t.response, "response p99", 0, 3, 1, 2),
        (&t.mutex_block, "mutex block", 0, 3, 1, 2),
    ];
    for (rows, metric, ni, di, ai, bi) in specs {
        for row in rows {
            let (name, delta, a, b) = row_cells(row, ni, di, ai, bi);
            if name.is_empty() {
                continue;
            }
            let Some((signed, kind)) = parse_signed_delta(&delta_text(&delta)) else { continue };
            out.push(Candidate {
                label: format!("{name} {metric}"),
                metric: metric.into(),
                delta: delta_str(&delta),
                signed,
                kind,
                a,
                b,
            });
        }
    }
    out
}

fn extra_summary_candidates(t: &CompareTables) -> Vec<Candidate> {
    let mut out = Vec::new();
    for row in &t.summary {
        let (label, delta, a, b) = row_cells(row, 0, 3, 1, 2);
        let low = label.to_lowercase();
        if !low.contains("load balance score") && !(low.contains("load balance") && (label.contains('σ') || low.contains("sigma"))) {
            continue;
        }
        let Some((signed, kind)) = parse_signed_delta(&delta_text(&delta)) else { continue };
        out.push(Candidate { label, metric: "summary".into(), delta: delta_str(&delta), signed, kind, a, b });
    }
    out
}

fn change_is_significant(signed: f64, kind: &str, a_mag: Option<f64>, b_mag: Option<f64>) -> bool {
    let mag = signed.abs();
    if mag <= 0.0 {
        return false;
    }
    let mut base = a_mag.unwrap_or(0.0);
    let bm = b_mag.unwrap_or(0.0);
    if bm > base {
        base = bm;
    }
    if 1e-12 > base {
        base = 1e-12;
    }
    let rel = mag / base;
    match kind {
        "time" => mag >= NOTABLE_TIME_NS || rel >= NOTABLE_REL,
        "pct" => mag >= NOTABLE_PP,
        "count" => mag >= NOTABLE_COUNT_ABS || (mag >= NOTABLE_COUNT && rel >= NOTABLE_REL),
        _ => rel >= NOTABLE_REL,
    }
}

fn metric_polarity(label: &str, metric: &str) -> Option<&'static str> {
    let blob = format!("{label} {metric}").to_lowercase();
    if blob.contains("tick health") || blob.contains("tick mode") {
        return None;
    }
    if blob.contains("load balance score") {
        return Some("better");
    }
    const WORSE: [&str; 16] = [
        "response", "mutex", "deadline", "block", "migrat", "core gap", "context switch", "missed tick", "preempt",
        "ping", "σ", "sigma", "bounce", "affinity", "issues", "exec max",
    ];
    if WORSE.iter().any(|k| blob.contains(k)) {
        return Some("worse");
    }
    if blob.contains("inter") {
        return Some("worse");
    }
    None
}

fn compare_status(polarity: Option<&str>, signed: f64) -> &'static str {
    match polarity {
        Some("worse") => {
            if signed < 0.0 {
                return "Regressed";
            }
            if signed > 0.0 {
                return "Improved";
            }
        }
        Some("better") => {
            if signed > 0.0 {
                return "Regressed";
            }
            if signed < 0.0 {
                return "Improved";
            }
        }
        _ => {}
    }
    "Changed"
}

/// `compare_row_delta_status(label, delta, metric)`.
pub fn compare_row_delta_status(label: &str, delta: &str, metric: &str) -> Option<&'static str> {
    let (signed, _) = parse_signed_delta(delta)?;
    if signed == 0.0 {
        return None;
    }
    let mut pol = metric_polarity(label, metric);
    if pol.is_none() && !metric.is_empty() {
        pol = metric_polarity(metric, "");
    }
    match pol {
        None => Some("Changed"),
        Some(p) => Some(compare_status(Some(p), signed)),
    }
}

/// `COMPARE_SECTION_LABELS`.
pub fn compare_section_label(sid: &str) -> String {
    match sid {
        "response" => "Response Time",
        "exec" => "Execution Time",
        "block" => "Off-CPU Gap",
        "inter" => "Inter-Arrival Time",
        "mutex_block" => "Mutex Blocking",
        "deadline" => "Deadlines / CPU budget",
        "migrations" => "Core Migrations",
        "cores" => "Core Utilization",
        "health" => "Trace Health (TICK)",
        "preempt_matrix" => "Preemption Chain",
        "switch_overhead" => "Switch Overhead",
        "sync" => "Sync",
        other => return other.to_string(),
    }
    .to_string()
}

/// `compare_section_for_metric(label, metric)`.
pub fn compare_section_for_metric(label: &str, metric: &str) -> String {
    let met = strip(metric).to_lowercase();
    let direct = match met.as_str() {
        "response p99" => "response",
        "exec max" => "exec",
        "block avg" => "block",
        "inter avg" => "inter",
        "mutex block" => "mutex_block",
        "deadline misses" => "deadline",
        _ => "",
    };
    if !direct.is_empty() {
        return direct.into();
    }
    let blob = format!("{label} {metric}").to_lowercase();
    let has = |k: &str| blob.contains(k);
    let sid = if has("response") {
        "response"
    } else if has("exec") {
        "exec"
    } else if has("mutex") {
        "mutex_block"
    } else if has("deadline") || has("budget") {
        "deadline"
    } else if has("block") {
        "block"
    } else if has("inter") {
        "inter"
    } else if has("migrat") || has("ping") || has("dwell") {
        "migrations"
    } else if has("load balance") || has("core util") || has("utilisation") || has("utilization") {
        "cores"
    } else if has("tick") || has("missed") {
        "health"
    } else if has("preempt") {
        "preempt_matrix"
    } else if has("context switch") || has("switch") {
        "switch_overhead"
    } else if has("sync") || has("bounce") {
        "sync"
    } else {
        "response"
    };
    sid.into()
}

/// `compare_task_for_row(label, metric, a, b)` (a/b as their `str()` text).
pub fn compare_task_for_row(label: &str, metric: &str, a: &str, b: &str) -> String {
    for cell in [a, b] {
        let t = task_from_cell(cell);
        if !t.is_empty() {
            return t;
        }
    }
    let lab = strip(label);
    let met = strip(metric);
    if !lab.is_empty() && !met.is_empty() && met.to_lowercase() != "summary" {
        let suffix = format!(" {met}");
        if lab.to_lowercase().ends_with(&suffix.to_lowercase()) {
            let n_lab = lab.chars().count();
            let n_suf = suffix.chars().count();
            let cut = n_lab.saturating_sub(n_suf);
            let name = strip(take_chars(lab, cut));
            if !name.is_empty() {
                return name.to_string();
            }
        }
    }
    task_from_cell(lab)
}

/// `compare_investigate_target({"rows": rows})`.
pub fn compare_investigate_target(rows: &[NotableRow]) -> InvestigateTarget {
    let pick = rows
        .iter()
        .find(|r| r.status == "Regressed")
        .or_else(|| rows.iter().find(|r| r.status == "Improved"));
    let Some(p) = pick else {
        let sid = "response".to_string();
        return InvestigateTarget {
            section_label: compare_section_label(&sid),
            section_id: sid,
            task: String::new(),
            label: String::new(),
        };
    };
    let sid = if !strip(&p.section).is_empty() {
        strip(&p.section).to_string()
    } else {
        compare_section_for_metric(&p.label, &p.metric)
    };
    let task = if !strip(&p.task).is_empty() {
        strip(&p.task).to_string()
    } else {
        compare_task_for_row(&p.label, &p.metric, &p.a, &p.b)
    };
    InvestigateTarget { section_label: compare_section_label(&sid), section_id: sid, task, label: p.label.clone() }
}

/// `_compare_summary_pair(tables, prefix)`.
fn summary_pair(t: &CompareTables, prefix: &str) -> (String, String) {
    for row in &t.summary {
        let (label, _d, a, b) = row_cells(row, 0, 3, 1, 2);
        if label == prefix || (prefix == "Span" && label.starts_with("Span")) {
            let f = |c: Option<Cell>| match c {
                None | Some(Cell::None) => "—".to_string(),
                Some(c) => c.text(),
            };
            return (f(a), f(b));
        }
    }
    ("—".into(), "—".into())
}

/// `compare_tick_mode_warnings(name_a, name_b, mode_a, mode_b)`.
pub fn compare_tick_mode_warnings(name_a: &str, name_b: &str, mode_a: &str, mode_b: &str) -> Vec<String> {
    let mut w = Vec::new();
    let ma = strip(mode_a).to_uppercase();
    let mb = strip(mode_b).to_uppercase();
    let skip = |m: &str| matches!(m, "" | "—" | "-" | "UNKNOWN");
    if !skip(&ma) && !skip(&mb) && ma != mb {
        w.push(format!("Tick mode differs: Baseline A is {ma}, Candidate B is {mb}."));
    }
    for (name, mode, side) in [(name_a, &ma, "Baseline A"), (name_b, &mb, "Candidate B")] {
        let low = name.to_lowercase();
        if low.contains("tickful") && mode == "TICKLESS" {
            w.push(format!("{side} filename suggests tickful, but detection is {mode}."));
        }
        if low.contains("tickless") && mode == "TICK" {
            w.push(format!("{side} filename suggests tickless, but detection is {mode}."));
        }
    }
    w
}

/// `compare_trace_shape_warnings(...)`.
pub fn compare_trace_shape_warnings(s: &super::Shape) -> Vec<String> {
    let mut out = Vec::new();
    let (n_ca, n_cb) = (s.cores_a, s.cores_b);
    if n_ca != 0 && n_cb != 0 && n_ca != n_cb {
        out.push(format!(
            "Core count differs — Baseline A ran on {n_ca} core(s), Candidate B on {n_cb}. Per-core, migration and load-balance metrics are not directly comparable."
        ));
    }
    let set_a: std::collections::BTreeSet<&String> = s.task_names_a.iter().filter(|t| !t.is_empty()).collect();
    let set_b: std::collections::BTreeSet<&String> = s.task_names_b.iter().filter(|t| !t.is_empty()).collect();
    if !set_a.is_empty() && !set_b.is_empty() {
        let inter = set_a.intersection(&set_b).count();
        let union = set_a.union(&set_b).count();
        let jaccard = if union > 0 { inter as f64 / union as f64 } else { 1.0 };
        if jaccard < 0.6 {
            let mut bits = Vec::new();
            let only_a: Vec<&str> = set_a.difference(&set_b).take(3).map(|s| s.as_str()).collect();
            let only_b: Vec<&str> = set_b.difference(&set_a).take(3).map(|s| s.as_str()).collect();
            if !only_a.is_empty() {
                bits.push(format!("only in A: {}", only_a.join(", ")));
            }
            if !only_b.is_empty() {
                bits.push(format!("only in B: {}", only_b.join(", ")));
            }
            let tail = if bits.is_empty() { String::new() } else { format!(" {}.", bits.join("; ")) };
            out.push(format!(
                "Task sets differ substantially — {inter}/{union} task names in common ({}%).{tail}",
                fixed(jaccard * 100.0, 0)
            ));
        }
    }
    let (sa, sb) = (s.span_a_ns as f64, s.span_b_ns as f64);
    let (hi, lo) = (if sb > sa { sb } else { sa }, if sb < sa { sb } else { sa });
    if lo > 0.0 && hi / lo > 4.0 {
        out.push(format!(
            "Trace durations differ by {}× — rates and totals across such different spans may be misleading.",
            fixed(hi / lo, 1)
        ));
    }
    out
}

/// `compare_notable_changes(tables, limit, name_a, name_b)`.
pub fn compare_notable_changes(t: &CompareTables, limit: usize, name_a: &str, name_b: &str) -> Notable {
    let lim = if limit == 0 { 8 } else { limit }.clamp(1, 16);
    let mut cands = candidates_from_tables(t);
    cands.extend(extra_summary_candidates(t));
    let mut classified: Vec<NotableRow> = Vec::new();
    let mut small_omitted = 0usize;
    for c in &cands {
        let signed = c.signed;
        let kind = c.kind;
        let a_mag = c.a.as_ref().and_then(cell_magnitude);
        let b_mag = c.b.as_ref().and_then(cell_magnitude);
        if signed.abs() <= 0.0 {
            continue;
        }
        if !change_is_significant(signed, kind, a_mag, b_mag) {
            small_omitted += 1;
            continue;
        }
        let pol = metric_polarity(&c.label, &c.metric);
        let status = compare_status(pol, signed);
        let txt = |v: &Option<Cell>| match v {
            None | Some(Cell::None) => "—".to_string(),
            Some(c) => c.text(),
        };
        let a_txt = txt(&c.a);
        let b_txt = txt(&c.b);
        let delta_txt = c.delta.clone();
        let change = match a_mag {
            Some(m) if m > 0.0 => {
                let rel = 100.0 * (-signed) / m;
                format!("{} / {}%", flip_delta_text(&delta_txt), fixed_plus(rel, 1))
            }
            _ => flip_delta_text(&delta_txt),
        };
        classified.push(NotableRow {
            status: status.into(),
            section: compare_section_for_metric(&c.label, &c.metric),
            task: compare_task_for_row(&c.label, &c.metric, &a_txt, &b_txt),
            label: c.label.clone(),
            metric: c.metric.clone(),
            a: a_txt,
            b: b_txt,
            delta: delta_txt,
            change,
            signed,
            kind: kind.into(),
        });
    }
    classified.sort_by(|x, y| y.signed.abs().num_cmp(&x.signed.abs()));
    let (ma, mb) = summary_pair(t, "Tick mode");
    let mut warnings = compare_tick_mode_warnings(name_a, name_b, &ma, &mb);
    let (p99_a, p99_b) = summary_pair(t, "Response P99 (worst task)");
    let task_a = task_from_cell(&p99_a);
    let task_b = task_from_cell(&p99_b);
    if !task_a.is_empty() && !task_b.is_empty() && task_a != task_b {
        warnings.push(format!(
            "Worst response P99 compares different tasks (Baseline A: {task_a}, Candidate B: {task_b})."
        ));
    }
    let n_reg = classified.iter().filter(|r| r.status == "Regressed").count();
    let n_imp = classified.iter().filter(|r| r.status == "Improved").count();
    let rows: Vec<NotableRow> = classified.iter().take(lim).cloned().collect();
    let of = |status: &str| -> Vec<NotableRow> {
        classified.iter().filter(|r| r.status == status).take(lim).cloned().collect()
    };
    let (regressions, improvements) = (of("Regressed"), of("Improved"));
    let tick_note = if warnings.iter().any(|w| w.to_lowercase().contains("tick")) {
        " Tick-mode detection requires verification."
    } else {
        ""
    };
    const NEXT_INVESTIGATE: &str = "Next: Investigate on Candidate for the largest regression, then verify on Timeline Evidence";
    const NEXT_SPOT: &str = "Next: Spot-check Response P99 and Migration rate if you still expect a change";
    let mut next = String::new();
    let verdict;
    if n_reg > 0 && n_imp > 0 {
        verdict = format!(
            "Overall: Mixed — Candidate B has {n_reg} regression(s) and {n_imp} improvement(s) above threshold.{tick_note}"
        );
        next = NEXT_INVESTIGATE.into();
    } else if n_reg > 0 {
        let top = classified.iter().find(|r| r.status == "Regressed").unwrap();
        verdict = format!("Overall: Candidate B regressed on {} ({}).{tick_note}", top.label, top.change);
        if !warnings.is_empty() {
            next = NEXT_INVESTIGATE.into();
        }
    } else if n_imp > 0 {
        let top = classified.iter().find(|r| r.status == "Improved").unwrap();
        verdict = format!("Overall: Candidate B improved on {} ({}).{tick_note}", top.label, top.change);
        if !warnings.is_empty() {
            next = NEXT_SPOT.into();
        }
    } else if !warnings.is_empty() {
        verdict = format!("Overall: Mostly similar. {}", warnings[0]);
        next = NEXT_SPOT.into();
    } else {
        verdict = "Overall: Mostly similar; no significant improvements or regressions above the compare threshold.".into();
        next = NEXT_SPOT.into();
    }
    let (span_a, span_b) = summary_pair(t, "Span");
    let (mode_a, mode_b) = summary_pair(t, "Tick mode");
    let verdict_label = if n_reg > 0 && n_imp > 0 {
        "MIXED"
    } else if n_reg > 0 {
        "REGRESSED"
    } else if n_imp > 0 {
        "IMPROVED"
    } else {
        "SIMILAR"
    };
    let verdict_tone = match verdict_label {
        "MIXED" => "mixed",
        "REGRESSED" => "regressed",
        "IMPROVED" => "improved",
        _ => "neutral",
    };
    let verdict_bullets = classified
        .iter()
        .take(3)
        .map(|r| NotableBullet { label: r.label.clone(), change: r.change.clone(), status: r.status.clone() })
        .collect();
    let comparability_warnings = if shape_is_set(&t.shape) { compare_trace_shape_warnings(&t.shape) } else { Vec::new() };
    let cards = Cards {
        regressions: n_reg,
        improvements: n_imp,
        significant: classified.len(),
        warnings: warnings.len(),
        comparability: comparability_warnings.len(),
    };
    let investigate = compare_investigate_target(if regressions.is_empty() { &improvements } else { &regressions });
    Notable {
        verdict: strip(&verdict).to_string(),
        verdict_label: verdict_label.into(),
        verdict_tone: verdict_tone.into(),
        verdict_bullets,
        comparable: comparability_warnings.is_empty(),
        comparability_warnings,
        identity_a: Identity {
            file: if name_a.is_empty() { "Trace A".into() } else { name_a.into() },
            span: span_a,
            tick_mode: mode_a,
        },
        identity_b: Identity {
            file: if name_b.is_empty() { "Trace B".into() } else { name_b.into() },
            span: span_b,
            tick_mode: mode_b,
        },
        cards,
        rows,
        regressions,
        improvements,
        warnings,
        next_investigation: next,
        small_omitted_count: small_omitted,
        investigate,
    }
}

/// `tables.get("shape")` is always a non-empty dict from the builder.
fn shape_is_set(_s: &super::Shape) -> bool {
    true
}

/// `compare_why({"regressions": regs, "shared_patterns": shared})`.
pub fn compare_why(regs: &[NotableRow], t: &CompareTables) -> String {
    let shared = &t.shared_patterns;
    if regs.is_empty() && shared.is_empty() {
        return "No positive regressions in the compared tables.".into();
    }
    let labels: Vec<&str> = regs.iter().map(|r| r.label.as_str()).collect();
    let blob = labels.join(" ").to_lowercase();
    let mut why = if !regs.is_empty() {
        let parts: Vec<String> = regs.iter().take(4).map(|r| format!("{} {}", r.label, r.delta)).collect();
        format!("Largest regressions: {}.", parts.join("; "))
    } else {
        "No positive regressions in the compared tables.".into()
    };
    let has = |k: &str| blob.contains(k);
    why.push_str(if has("deadline") {
        " Open Deadlines / CPU budget and Timeline Anomalies."
    } else if has("response") && (has("mutex") || has("block")) {
        " Response P99 moved with blocking — check Mutex Blocking and Critical Path."
    } else if has("response") {
        " Open Response Time and click p99."
    } else if has("mutex") {
        " Open Mutex Blocking and Waiter × Owner."
    } else if has("block") && (has("exec") || has("max")) {
        " Blocking and execution tails moved together — check Waiter × Owner and Worst Events."
    } else if has("migrat") {
        " Open Task × Core and Timeline Anomalies for migration bursts."
    } else if has("block") {
        " Open Waiter × Owner and Blocking p95/p99."
    } else {
        " Open the matching Statistics table and click p95/p99."
    });
    if let Some(top) = shared.first() {
        let get = |k: &str| top.fields.get(k).map(|c| c.truthy_text()).unwrap_or_default();
        let mut reason = get("reason");
        if reason.is_empty() {
            reason = get("kind");
        }
        if reason.is_empty() {
            reason = "anomaly".into();
        }
        why.push_str(&format!(" Shared pattern: {reason}."));
    }
    why
}

/// `compare_summary_strip(tables, limit, name_a, name_b)`.
pub fn compare_summary_strip(t: &CompareTables, limit: usize, name_a: &str, name_b: &str) -> Strip {
    let mut headline = Vec::new();
    for row in &t.summary {
        let (label, delta, _, _) = row_cells(row, 0, 3, 1, 2);
        if SUMMARY_STRIP_LABELS.contains(&label.as_str()) {
            headline.push((label.replace(" (cursor range)", ""), delta_str(&delta)));
        }
    }
    let notable = compare_notable_changes(t, limit, name_a, name_b);
    // Not from notable.rows: larger changes the other way can fill those.
    let regs = notable.regressions.clone();
    let imps = notable.improvements.clone();
    let mut why = strip(&notable.verdict).to_string();
    let hint = compare_why(&regs, t);
    if !hint.is_empty() && !hint.starts_with("No positive") {
        why = strip(&format!("{why} {hint}")).to_string();
    }
    let warnings = notable.warnings.clone();
    Strip {
        headline,
        regressions: regs,
        improvements: imps,
        notable,
        warnings,
        why: if why.is_empty() { hint } else { why },
    }
}

// ---------------------------------------------------------------------------
// Chart rows
// ---------------------------------------------------------------------------

/// `compare_core_util_chart_rows(tables)`.
pub fn compare_core_util_chart_rows(t: &CompareTables) -> Vec<ChartRow> {
    let mut out = Vec::new();
    for row in &t.core_util {
        if row.len() < 3 {
            continue;
        }
        let label = row[0].truthy_text();
        if label.is_empty() {
            continue;
        }
        out.push(ChartRow {
            label,
            a: nz(cell_magnitude(&row[1])),
            b: nz(cell_magnitude(&row[2])),
            ..Default::default()
        });
    }
    out
}

/// `x or 0.0` on an optional magnitude.
fn nz(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x != 0.0 => x,
        _ => 0.0,
    }
}

/// `compare_p99_delta_chart_rows(tables, limit)`.
pub fn compare_p99_delta_chart_rows(t: &CompareTables, limit: usize) -> Vec<ChartRow> {
    let lim = if limit == 0 { 12 } else { limit }.clamp(1, 24);
    let mut out: Vec<ChartRow> = Vec::new();
    for row in &t.response {
        if row.len() < 4 {
            continue;
        }
        let label = row[0].truthy_text();
        let Some((signed, _)) = parse_signed_delta(&row[3].truthy_text()) else { continue };
        if label.is_empty() {
            continue;
        }
        let cand = -signed;
        if cand == 0.0 {
            continue;
        }
        out.push(ChartRow {
            label,
            cand: Some(cand),
            status: if cand > 0.0 { "Regressed" } else { "Improved" }.into(),
            change: flip_delta_text(&row[3].truthy_text()),
            ..Default::default()
        });
    }
    out.sort_by(|x, y| {
        let (a, b) = (x.cand.unwrap_or(0.0).abs(), y.cand.unwrap_or(0.0).abs());
        b.num_cmp(&a)
    });
    out.truncate(lim);
    out
}

/// `compare_summary_change_bar_rows(tables, limit)`.
pub fn compare_summary_change_bar_rows(t: &CompareTables, limit: usize) -> Vec<ChartRow> {
    let lim = if limit == 0 { 8 } else { limit }.clamp(1, 16);
    let mut out: Vec<ChartRow> = Vec::new();
    for row in &t.summary {
        if row.len() < 4 {
            continue;
        }
        let label = row[0].truthy_text();
        let low = label.to_lowercase();
        if low.starts_with("tick ") || low == "tasks" || low == "segments" || low == "sti events" {
            continue;
        }
        let delta = row[3].truthy_text();
        let Some((signed, _kind)) = parse_signed_delta(&delta) else { continue };
        if signed == 0.0 {
            continue;
        }
        let a_mag = cell_magnitude(&row[1]).unwrap_or(0.0).abs();
        let b_mag = cell_magnitude(&row[2]).unwrap_or(0.0).abs();
        // signed is not 0 here, and a rate can be far below 1.
        let mut base = a_mag;
        for v in [b_mag, signed.abs()] {
            if v > base {
                base = v;
            }
        }
        let cand = -signed / base;
        let rel_pct = 100.0 * cand;
        let status = compare_row_delta_status(&label, &delta, "").unwrap_or("Changed");
        let abs_txt = flip_delta_text(&delta);
        out.push(ChartRow {
            label,
            cand: Some(cand),
            status: status.into(),
            change: format!("{abs_txt} / {}%", fixed_plus(rel_pct, 1)),
            ..Default::default()
        });
    }
    out.sort_by(|x, y| {
        let (a, b) = (x.cand.unwrap_or(0.0).abs(), y.cand.unwrap_or(0.0).abs());
        b.num_cmp(&a)
    });
    out.truncate(lim);
    out
}

/// Python `float(x)` on a cell, falling back like `_mig_delta_num`.
fn py_float(c: &Cell) -> Option<f64> {
    match c {
        Cell::None => Some(0.0),
        Cell::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Cell::Int(i) => Some(*i as f64),
        Cell::Float(f) => Some(*f),
        Cell::Str(s) => {
            if s.is_empty() {
                return Some(0.0);
            }
            let t = strip(s).replace('_', "");
            t.parse::<f64>().ok()
        }
        Cell::List(v) => {
            if v.is_empty() {
                Some(0.0)
            } else {
                None
            }
        }
    }
}

fn mig_name(row: &[Cell]) -> String {
    row.first().map(|c| c.truthy_text()).unwrap_or_default()
}

fn mig_family(name: &str) -> String {
    let n = strip(name);
    MIG_FAMILY_RE.captures(n).and_then(|m| m.get(1)).map(|g| g.as_str().to_string()).unwrap_or_else(|| n.to_string())
}

fn mig_delta_num(row: &[Cell]) -> f64 {
    let Some(raw) = row.get(3) else { return 0.0 };
    match py_float(raw) {
        Some(v) => v,
        None => parse_signed_delta(&raw.truthy_text()).map(|p| p.0).unwrap_or(0.0),
    }
}

/// `compare_migration_families(rows)`.
pub fn compare_migration_families(rows: &Rows) -> Vec<String> {
    let set: std::collections::BTreeSet<String> = rows
        .iter()
        .filter(|r| !mig_name(r).is_empty())
        .map(|r| mig_family(&mig_name(r)))
        .filter(|f| !f.is_empty())
        .collect();
    set.into_iter().collect()
}

/// `compare_migration_heatmap_rows(rows, limit)`.
pub fn compare_migration_heatmap_rows(rows: &Rows, limit: usize) -> Vec<ChartRow> {
    let lim = if limit == 0 { 16 } else { limit }.clamp(1, 40);
    let mut items: Vec<(f64, String, &Vec<Cell>)> = rows
        .iter()
        .filter(|r| mig_delta_num(r) != 0.0)
        .map(|r| (mig_delta_num(r), mig_name(r).to_lowercase(), r))
        .collect();
    items.sort_by(|x, y| {
        (-x.0.abs()).num_cmp(&(-y.0.abs())).then_with(|| x.1.cmp(&y.1))
    });
    items
        .into_iter()
        .take(lim)
        .map(|(d, _, r)| {
            let f = |i: usize| r.get(i).map(|c| if c.truthy() { py_float(c).unwrap_or(0.0) } else { 0.0 }).unwrap_or(0.0);
            ChartRow {
                label: mig_name(r),
                a: f(1),
                b: f(2),
                delta: d,
                status: if d < 0.0 {
                    "Regressed"
                } else if d > 0.0 {
                    "Improved"
                } else {
                    "Changed"
                }
                .into(),
                ..Default::default()
            }
        })
        .collect()
}

/// `_paired_bar_items(items, limit=…, sort_by_delta=…)` on `{label, a, b}` dicts.
pub fn paired_bar_items(items: &[PairItem], limit: usize, sort_by_delta: bool) -> Vec<ChartRow> {
    let mut out: Vec<ChartRow> = Vec::new();
    for it in items {
        if it.label.is_empty() {
            continue;
        }
        let a = num_magnitude(it.a);
        let b = num_magnitude(it.b);
        if a.is_none() && b.is_none() {
            continue;
        }
        out.push(ChartRow { label: it.label.clone(), a: nz(a), b: nz(b), ..Default::default() });
    }
    out.sort_by(|x, y| {
        let k = |r: &ChartRow| -(if sort_by_delta { (r.b - r.a).abs() } else if r.b > r.a { r.b } else { r.a });
        k(x).num_cmp(&k(y)).then_with(|| x.label.cmp(&y.label))
    });
    out.truncate(if limit == 0 { 10 } else { limit }.max(1));
    out
}

const MIG_FILTERS: [&str; 4] = ["top", "changed", "regressed", "all"];

fn mig_view_spec(view: &str) -> (&'static [&'static str], &'static [usize]) {
    match view {
        "dwell" => (&["Task", "Dwell A", "Dwell B", "Dwell Δ", "Ping A", "Ping B"], &[0, 7, 8, 9, 10, 11]),
        "cores" => (&["Task", "Cores A", "Cores B", "Primary A", "Primary B"], &[0, 12, 13, 14, 15]),
        _ => (&["Task", "Migr A", "Migr B", "Δ", "Rate A", "Rate B", "Rate Δ"], &[0, 1, 2, 3, 4, 5, 6]),
    }
}

/// `filter_compare_migration_rows(rows, view, filt, family, limit, sort_by)`.
pub fn filter_compare_migration_rows(rows: &Rows, view: &str, filt: &str, family: &str, limit: usize, sort_by: &str) -> MigView {
    let view = if matches!(view, "count" | "dwell" | "cores") { view } else { "count" };
    let filt = if MIG_FILTERS.contains(&filt) { filt } else { "top" };
    let rel = sort_by == "rel";
    let (headers, idx) = mig_view_spec(view);
    let mut items: Vec<&Vec<Cell>> = rows.iter().collect();
    let fam = strip(family);
    if !fam.is_empty() {
        items.retain(|r| mig_family(&mig_name(r)) == fam);
    }
    match filt {
        "changed" | "top" => items.retain(|r| mig_delta_num(r) != 0.0),
        "regressed" => items.retain(|r| mig_delta_num(r) < 0.0),
        _ => {}
    }
    let key = |r: &Vec<Cell>| -> (f64, String) {
        let d = mig_delta_num(r).abs();
        if rel {
            let base = if r.len() > 2 {
                let fa = if r[1].truthy() { py_float(&r[1]) } else { Some(0.0) };
                let fb = if r[2].truthy() { py_float(&r[2]) } else { Some(0.0) };
                match (fa, fb) {
                    (Some(a), Some(b)) => {
                        let mut m = a.abs();
                        if b.abs() > m {
                            m = b.abs();
                        }
                        if 1.0 > m {
                            m = 1.0;
                        }
                        m
                    }
                    _ => 1.0,
                }
            } else {
                1.0
            };
            (-d / base, mig_name(r).to_lowercase())
        } else {
            (-d, mig_name(r).to_lowercase())
        }
    };
    let mut keyed: Vec<((f64, String), &Vec<Cell>)> = items.into_iter().map(|r| (key(r), r)).collect();
    keyed.sort_by(|x, y| x.0 .0.num_cmp(&y.0 .0).then_with(|| x.0 .1.cmp(&y.0 .1)));
    let mut items: Vec<&Vec<Cell>> = keyed.into_iter().map(|k| k.1).collect();
    if filt == "top" {
        items.truncate(if limit == 0 { 10 } else { limit }.max(1));
    }
    let projected: Rows = items
        .iter()
        .map(|r| idx.iter().map(|&i| r.get(i).cloned().unwrap_or_else(|| Cell::s(""))).collect())
        .collect();
    MigView {
        headers: headers.iter().map(|s| s.to_string()).collect(),
        shown: projected.len(),
        rows: projected,
        families: compare_migration_families(rows),
        total: rows.len(),
    }
}

// ---------------------------------------------------------------------------
// HTML chart components (export)
// ---------------------------------------------------------------------------

/// Longest row label of a compare chart: "Response P99 (worst task)" has 25.
const COMPARE_CHART_LABEL_CHARS: usize = 26;

/// `compare_p99_delta_chart_svg(rows, ...)` (rows carry `label`, `cand`, `change`).
pub(crate) fn p99_delta_chart_svg(
    rows: &[ChartRow],
    title: &str,
    axis: (&str, &str),
    tint_axis: bool,
    subtitle: &str,
    change_w: i64,
) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let w: i64 = 640;
    let pad: i64 = 12;
    let labels: Vec<String> = rows
        .iter()
        .map(|r| {
            if r.label.chars().count() <= COMPARE_CHART_LABEL_CHARS {
                r.label.clone()
            } else {
                format!("{}…", take_chars(&r.label, COMPARE_CHART_LABEL_CHARS - 1))
            }
        })
        .collect();
    let longest = labels.iter().map(|s| s.chars().count()).max().unwrap_or(0) as i64;
    let label_w: i64 = 96.max(pad + 6 * longest + 4);
    let row_h: i64 = 22;
    let header: i64 = 44;
    let change_w = change_w.max(48);
    let h = header + rows.len() as i64 * row_h + 16;
    let mut max_v = 0.0f64;
    for r in rows {
        let v = r.cand.unwrap_or(0.0).abs();
        if v > max_v {
            max_v = v;
        }
    }
    if max_v == 0.0 {
        max_v = 1.0;
    }
    let plot_w = ((w - label_w - pad - change_w) as f64).max(80.0);
    let mid = label_w as f64 + plot_w / 2.0;
    let half = plot_w / 2.0;
    let axis_y = 34;
    let left_cls = if tint_axis { "cmp-chart-improved" } else { "cmp-chart-sub" };
    let right_cls = if tint_axis { "cmp-chart-regressed" } else { "cmp-chart-sub" };
    let mut parts: Vec<String> = vec![
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" role=\"img\" aria-label=\"{} Candidate B minus Baseline A\">",
            html_escape(title)
        ),
        format!(
            "<text class=\"cmp-chart-title\" x=\"{pad}\" y=\"16\" font-size=\"12\" font-weight=\"600\">{}</text>",
            html_escape(title)
        ),
        format!(
            "<text class=\"cmp-chart-sub\" x=\"{}\" y=\"16\" text-anchor=\"end\" font-size=\"11\">{}</text>",
            w - pad,
            html_escape(subtitle)
        ),
        format!(
            "<text class=\"{left_cls}\" x=\"{}\" y=\"{axis_y}\" font-size=\"9\">{}</text>",
            fixed(label_w as f64, 1),
            html_escape(axis.0)
        ),
        format!(
            "<text class=\"{right_cls}\" x=\"{}\" y=\"{axis_y}\" text-anchor=\"end\" font-size=\"9\">{}</text>",
            fixed(label_w as f64 + plot_w, 1),
            html_escape(axis.1)
        ),
        format!(
            "<line class=\"cmp-chart-axis\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke-width=\"1\"/>",
            fixed(mid, 1),
            header - 2,
            fixed(mid, 1),
            h - 10
        ),
    ];
    for (i, r) in rows.iter().enumerate() {
        let y = header + i as i64 * row_h;
        let lab = html_escape(&labels[i]);
        let cand = r.cand.unwrap_or(0.0);
        let bar_w = cand.abs() / max_v * half;
        let tone = if cand >= 0.0 { "plus" } else { "minus" };
        let x = if cand >= 0.0 { mid } else { mid - bar_w };
        parts.push(format!("<text class=\"cmp-chart-label\" x=\"{pad}\" y=\"{}\" font-size=\"11\">{lab}</text>", y + 14));
        parts.push(format!(
            "<rect class=\"cmp-chart-bar {tone}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"10\" rx=\"5\"/>",
            fixed(x, 1),
            y + 4,
            fixed(bar_w.max(0.8), 1)
        ));
        parts.push(format!(
            "<text class=\"cmp-chart-value\" x=\"{}\" y=\"{}\" font-size=\"10\">{}</text>",
            fixed(mid + half + 8.0, 1),
            y + 14,
            html_escape(&r.change)
        ));
    }
    parts.push("</svg>".into());
    parts.concat()
}

/// `compare_paired_bars_html(rows, title=…, subtitle=…, digits=1, **opts)`.
pub(crate) fn paired_bars_html(items: &[PairItem], title: &str, subtitle: &str, limit: usize, sort_by_delta: bool) -> String {
    let rows = paired_bar_items(items, limit, sort_by_delta);
    if rows.is_empty() {
        return String::new();
    }
    let mut peak = 1e-9f64;
    for r in &rows {
        let m = if r.b > r.a { r.b } else { r.a };
        if m > peak {
            peak = m;
        }
    }
    let mut parts = vec![
        "<div class=\"compare-visual\"><div class=\"compare-visual-head\"><div>".to_string(),
        format!("<div class=\"compare-visual-title\">{}</div>", html_escape(title)),
    ];
    if !subtitle.is_empty() {
        parts.push(format!("<div class=\"compare-visual-sub\">{}</div>", html_escape(subtitle)));
    }
    parts.push(
        "</div><div class=\"compare-legend\"><span class=\"compare-legend-item\"><i class=\"legend-swatch a\"></i>Baseline A</span><span class=\"compare-legend-item\"><i class=\"legend-swatch b\"></i>Candidate B</span></div></div><div class=\"paired-bars\">"
            .to_string(),
    );
    for r in &rows {
        let lab = html_escape(&r.label);
        let tip = format!("{lab}: A {} \u{b7} B {}", fixed_commas(r.a, 1), fixed_commas(r.b, 1));
        parts.push(format!(
            "<div class=\"paired-row\" title=\"{tip}\"><div class=\"paired-label\">{lab}</div><div class=\"paired-pair\">"
        ));
        for (tag, val) in [("a", r.a), ("b", r.b)] {
            let pct = (100.0 * val / peak).min(100.0).max(0.0);
            parts.push(format!(
                "<div class=\"paired-line\"><span class=\"paired-tag {tag}\">{}</span><span class=\"paired-track\"><span class=\"paired-fill {tag}\" style=\"--w:{}%\"></span></span><span class=\"paired-value\">{}</span></div>",
                tag.to_uppercase(),
                fixed(pct, 1),
                fixed_commas(val, 1)
            ));
        }
        parts.push("</div></div>".into());
    }
    parts.push("</div></div>".into());
    parts.concat()
}

/// `compare_migration_delta_html(rows, limit)`.
pub(crate) fn migration_delta_html(rows: &Rows, limit: usize) -> String {
    let items = compare_migration_heatmap_rows(rows, limit);
    if items.is_empty() {
        return String::new();
    }
    let minus = "\u{2212}";
    let mut peak = 1.0f64;
    for r in &items {
        if r.delta.abs() > peak {
            peak = r.delta.abs();
        }
    }
    let mut parts = vec![format!(
        "<div class=\"compare-visual migration-delta-unified\"><div class=\"compare-visual-head\"><div><div class=\"compare-visual-title\">Migration \u{394} heatmap</div><div class=\"compare-visual-sub\">\u{394} = A {minus} B. Negative and positive deltas use the same quantitative blue family as the rest of the report.</div></div><div class=\"compare-legend migration-delta-legend\"><span class=\"compare-legend-item\"><i class=\"legend-swatch delta-minus\"></i>Negative \u{394}</span><span class=\"compare-legend-item\"><i class=\"legend-swatch delta-plus\"></i>Positive \u{394}</span></div></div><div class=\"delta-bars\">"
    )];
    let placeholder = "<span class=\"delta-track-placeholder\"></span>";
    for r in &items {
        let lab = html_escape(&r.label);
        let d = r.delta;
        let pct = (100.0 * d.abs() / peak).min(100.0).max(0.0);
        let visual = if d < 0.0 {
            format!(
                "<span class=\"delta-track left\"><span class=\"delta-fill minus\" style=\"--w:{}%\"></span></span>{placeholder}",
                fixed(pct, 1)
            )
        } else if d > 0.0 {
            format!(
                "{placeholder}<span class=\"delta-track right\"><span class=\"delta-fill plus\" style=\"--w:{}%\"></span></span>",
                fixed(pct, 1)
            )
        } else {
            format!("{placeholder}{placeholder}")
        };
        let sign = if d < 0.0 { minus } else { "" };
        let num = int_commas(py_round(d).abs());
        parts.push(format!(
            "<div class=\"delta-row\" title=\"{lab}: \u{394} {sign}{num}\"><div class=\"delta-label\">{lab}</div><div class=\"delta-visual\"><span class=\"delta-zero\"></span>{visual}</div><div class=\"delta-value\">{sign}{num}</div></div>"
        ));
    }
    parts.push("</div></div>".into());
    parts.concat()
}

/// `compare_summary_decision_html(tables, name_a, name_b, include_context=…)`.
pub(crate) fn summary_decision_html(t: &CompareTables, name_a: &str, name_b: &str, include_context: bool) -> String {
    let data = compare_summary_strip(t, 4, name_a, name_b);
    let notable = &data.notable;
    let cards = &notable.cards;
    let regs = &data.regressions;
    let or_len = |n: usize, l: usize| if n != 0 { n } else { l };
    let n_reg = or_len(cards.regressions, regs.len());
    let n_imp = or_len(cards.improvements, data.improvements.len());
    let n_warn = or_len(cards.warnings, data.warnings.len());
    let top = regs.first();
    let nxt = strip(&notable.next_investigation).to_string();
    let omitted = notable.small_omitted_count;
    let sig_note = if cards.significant != 0 || omitted != 0 {
        "Showing engineering-significant deltas only (small changes omitted)"
    } else {
        ""
    };
    let label = if notable.verdict_label.is_empty() { "SIMILAR" } else { &notable.verdict_label };
    let tone = if notable.verdict_tone.is_empty() { "neutral" } else { &notable.verdict_tone };
    let sentence = {
        static OVERALL: Lazy<Regex> = Lazy::new(|| Regex::new(r"^Overall:\s*").unwrap());
        strip(&OVERALL.replace(&notable.verdict, "")).to_string()
    };
    let comp_warnings = &notable.comparability_warnings;
    let visible = n_reg != 0
        || n_imp != 0
        || n_warn != 0
        || top.is_some()
        || !nxt.is_empty()
        || !comp_warnings.is_empty()
        || !notable.verdict.is_empty();
    if !visible {
        return String::new();
    }
    let span_or = |s: &str| if s.is_empty() { "Full Trace".to_string() } else { s.to_string() };
    let ident = format!(
        "Baseline: {} · Scope {}    |    Candidate: {} · Scope {}",
        if name_a.is_empty() { "Baseline" } else { name_a },
        span_or(&notable.identity_a.span),
        if name_b.is_empty() { "Candidate" } else { name_b },
        span_or(&notable.identity_b.span)
    );
    let mover = top.or_else(|| data.improvements.first());
    let mover_text = match mover {
        Some(m) => format!("{}: {}", m.label, m.change),
        None => "—".into(),
    };
    let glyph = match tone {
        "regressed" => "▲",
        "improved" => "▼",
        "mixed" => "◆",
        _ => "●",
    };
    let mut parts = vec!["<div class=\"compare-decision\">".to_string()];
    parts.push(format!(
        "<div class=\"compare-cards\"><div class=\"compare-card tone-regressed\"><span class=\"compare-card-k\">Regressions</span><span class=\"compare-card-v\">{n_reg}</span></div><div class=\"compare-card tone-improved\"><span class=\"compare-card-k\">Improvements</span><span class=\"compare-card-v\">{n_imp}</span></div><div class=\"compare-card tone-warn\"><span class=\"compare-card-k\">Warnings</span><span class=\"compare-card-v\">{n_warn}</span></div><div class=\"compare-card compare-card-mover\"><span class=\"compare-card-k\">Biggest mover</span><span class=\"compare-card-v\">{}</span></div></div>",
        html_escape(&mover_text)
    ));
    if include_context && !comp_warnings.is_empty() {
        parts.push("<div class=\"compare-comparability-warn\">".into());
        parts.push("<div class=\"compare-comparability-head\">⚠ Traces may not be directly comparable</div><ul>".into());
        for w in comp_warnings {
            parts.push(format!("<li>{}</li>", html_escape(w)));
        }
        parts.push("</ul></div>".into());
    }
    parts.push(format!(
        "<div class=\"compare-verdict-banner tone-{}\"><span class=\"compare-verdict-glyph\">{glyph}</span><span class=\"compare-verdict-main\"><span class=\"compare-verdict-label\">{}</span>{}</span></div>",
        html_escape(tone),
        html_escape(label),
        if sentence.is_empty() {
            String::new()
        } else {
            format!("<span class=\"compare-verdict-sentence\">{}</span>", html_escape(&sentence))
        }
    ));
    if include_context {
        parts.push(format!("<div class=\"compare-decision-identity\">{}</div>", html_escape(&ident)));
    }
    if !nxt.is_empty() {
        let body = match nxt.strip_prefix("Next:") {
            Some(rest) => strip(rest).to_string(),
            None => strip(&nxt).to_string(),
        };
        parts.push(format!("<div class=\"compare-next\"><strong>Next</strong><span>{}</span></div>", html_escape(&body)));
    }
    if !sig_note.is_empty() {
        parts.push(format!("<div class=\"compare-decision-sig\">{}</div>", html_escape(sig_note)));
    }
    parts.push("</div>".into());
    parts.concat()
}
