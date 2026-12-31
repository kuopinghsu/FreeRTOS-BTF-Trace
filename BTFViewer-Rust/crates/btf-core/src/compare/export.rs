//! `parser._build_compare_csv` / `parser._build_compare_html` plus the
//! `html_report` chrome they use (`btf_html_report_document`,
//! `html_apply_collapsible_toc`). The static CSS/JS/icon text is generated
//! into `assets/` by `tools/gen_compare_assets.py`.

use super::pyfmt::{html_escape, strip, take_chars};
use super::ux::{
    compare_notable_changes, compare_p99_delta_chart_rows, compare_summary_change_bar_rows, filter_compare_migration_rows,
    migration_delta_html, p99_delta_chart_svg, paired_bars_html, summary_decision_html,
};
use super::{
    format_evidence_cell, Cell, CompareTables, SharedPattern, COMPARE_DELTA_FORMULA, COMPARE_EVIDENCE,
    COMPARE_METRIC_GLOSSARY, COMPARE_NOTE_MIGRATION, COMPARE_NOTE_P99, COMPARE_NOTE_SIGMA, COMPARE_NOTE_STI,
};
use crate::stats::common::trim_time_pad;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

pub const REPORT_CSS: &str = include_str!("assets/report.css");
pub const COMPARE_EXTRA_CSS: &str = include_str!("assets/compare_extra.css");
pub const TOC_SCRIPT: &str = include_str!("assets/toc_script.html");
pub const INTERACTIVE_SCRIPT: &str = include_str!("assets/interactive_script.html");
pub const THEME_TOGGLE_JS: &str = include_str!("assets/theme_toggle.js");
pub const APP_ICON_48: &str = include_str!("assets/app_icon_48.svg");
pub const PRODUCT_NAME: &str = include_str!("assets/product_name.txt");
pub const PRODUCT_TAGLINE: &str = include_str!("assets/product_tagline.txt");
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

/// `_compare_csv_cell(v)` on a raw cell.
fn csv_cell(c: &Cell) -> String {
    let s = match c {
        Cell::Str(s) => super::super::stats::csv::sanitize(s),
        other => other.text(),
    };
    quote(&trim_time_pad(&s))
}

/// `_compare_csv_cell(str)`.
fn csv_str(s: &str) -> String {
    csv_cell(&Cell::s(s))
}

pub(crate) fn quote(s: &str) -> String {
    if s.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// `_shared_pattern_table_row(row)`.
fn shared_row(p: &SharedPattern) -> Vec<Cell> {
    let get = |k: &str| p.fields.get(k);
    let truthy = |k: &str| get(k).filter(|c| c.truthy()).cloned();
    vec![
        truthy("task").or_else(|| truthy("name")).unwrap_or_else(|| Cell::s("")),
        truthy("kind").unwrap_or_else(|| Cell::s("")),
        get("count_a").cloned().unwrap_or_else(|| Cell::s("")),
        get("count_b").cloned().unwrap_or_else(|| Cell::s("")),
        truthy("reason").unwrap_or_else(|| Cell::s("")),
    ]
}

/// Shared-pattern evidence refs `(task, reason[:120])` (at most 4).
fn evidence_refs(t: &CompareTables) -> Vec<(String, String)> {
    let mut refs = Vec::new();
    for p in &t.shared_patterns {
        let get = |k: &str| p.fields.get(k).map(|c| c.truthy_text()).unwrap_or_default();
        let reason = get("reason");
        let mut task = get("task");
        if task.is_empty() {
            task = get("name");
        }
        if task.is_empty() {
            task = "pattern".into();
        }
        let low = reason.to_lowercase();
        if [" ms", " µs", " us", " ns", "jump:"].iter().any(|u| low.contains(u)) {
            refs.push((task, take_chars(&reason, 120).to_string()));
        }
        if refs.len() >= 4 {
            break;
        }
    }
    refs
}

fn evidence_rows(t: &CompareTables, key: &str) -> Vec<Vec<String>> {
    t.evidence
        .get(key)
        .map(|rows| {
            rows.iter()
                .map(|row| row.iter().enumerate().map(|(i, v)| format_evidence_cell(key, v, i)).collect())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn build_compare_csv(name_a: &str, name_b: &str, scope_enabled: bool, t: &CompareTables, list_limit: Option<usize>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let notable = compare_notable_changes(t, 8, name_a, name_b);
    let or = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };
    lines.push(format!("Baseline A (Trace A),{}", csv_str(&or(&notable.identity_a.file, name_a))));
    lines.push(format!("Candidate B (Trace B),{}", csv_str(&or(&notable.identity_b.file, name_b))));
    lines.push(format!("Delta formula,{}", csv_str(COMPARE_DELTA_FORMULA)));
    lines.push(format!("Metric glossary,{}", csv_str(COMPARE_METRIC_GLOSSARY)));
    lines.push(format!("Cursor scope per tab,{}", if scope_enabled { "yes" } else { "no" }));
    lines.push(String::new());
    lines.push("Overview".into());
    lines.push(format!("Verdict,{}", csv_str(&or(&notable.verdict_label, "SIMILAR"))));
    for b in &notable.verdict_bullets {
        lines.push(format!("Verdict change,{},{},{}", csv_str(&b.status), csv_str(&b.label), csv_str(&b.change)));
    }
    lines.push(format!("Comparability,{}", if notable.comparable { "ok" } else { "WARNING" }));
    for w in &notable.comparability_warnings {
        lines.push(format!("Comparability warning,{}", csv_str(w)));
    }
    let nxt = strip(&notable.next_investigation);
    if !nxt.is_empty() {
        lines.push(format!("Next investigation,{}", csv_str(nxt)));
    }
    if notable.small_omitted_count != 0 || notable.cards.significant != 0 {
        lines.push("Significance note,Showing engineering-significant deltas only (small changes omitted)".into());
    }
    let c = &notable.cards;
    lines.push(format!(
        "Status cards,regressions {},improvements {},significant {},warnings {}",
        c.regressions, c.improvements, c.significant, c.warnings
    ));
    for w in &notable.warnings {
        lines.push(format!("Warning,{}", csv_str(w)));
    }
    lines.push("Status,Metric,Baseline A,Candidate B,Change".into());
    for r in &notable.rows {
        lines.push([&r.status, &r.label, &r.a, &r.b, &r.change].iter().map(|s| csv_str(s)).collect::<Vec<_>>().join(","));
    }
    let refs = evidence_refs(t);
    if !refs.is_empty() {
        lines.push(String::new());
        lines.push("Evidence refs".into());
        lines.push("Finding,Evidence / Time".into());
        for (lab, txt) in &refs {
            lines.push(format!("{},{}", csv_str(lab), csv_str(txt)));
        }
    }
    lines.push(String::new());

    fn section_of(lines: &mut Vec<String>, title: &str, header: &str, rows: &[Vec<Cell>], ncols: usize, limit: Option<usize>) {
        let shown = limit.map_or(rows.len(), |n| n.min(rows.len()));
        lines.push(title.into());
        lines.push(header.into());
        for row in &rows[..shown] {
            if row.len() >= ncols {
                lines.push(row[..ncols].iter().map(csv_cell).collect::<Vec<_>>().join(","));
            }
        }
        if rows.len() > shown {
            lines.push(format!("… {} more row(s) not listed", rows.len() - shown));
        }
        lines.push(String::new());
    }
    let section = |lines: &mut Vec<String>, title: &str, header: &str, rows: &[Vec<Cell>], ncols: usize| {
        section_of(lines, title, header, rows, ncols, None)
    };
    let long_section = |lines: &mut Vec<String>, title: &str, header: &str, rows: &[Vec<Cell>], ncols: usize| {
        section_of(lines, title, header, rows, ncols, list_limit)
    };
    section(&mut lines, "Summary", "Metric,Baseline A,Candidate B,Δ", &t.summary, 4);
    long_section(&mut lines, "Top Tasks", "Task,CPU A (%),CPU B (%),Δ (pp)", &t.top, 4);
    section(&mut lines, "Core Utilization", "Core,Util A (%),Util B (%),Δ (pp)", &t.core_util, 4);
    section(
        &mut lines,
        "Core Migrations",
        "Task,Migrations A,Migrations B,Δ,Rate A,Rate B,Rate Δ,Dwell A,Dwell B,Dwell Δ,Ping-pong A,Ping-pong B,Cores A,Cores B,Primary A,Primary B",
        &t.migrations,
        16,
    );
    long_section(&mut lines, "Execution Time", "Task,Runs A,Runs B,Avg A,Avg B,Max A,Max B,Δ max,Shape Δ", &t.execution, 9);
    long_section(&mut lines, "Off-CPU Gap", "Task,Gaps A,Gaps B,Avg A,Avg B,Max A,Max B,Δ avg,Shape Δ", &t.blocking, 9);
    long_section(&mut lines, "Inter-Arrival Time", "Task,Runs A,Runs B,Avg A,Avg B,Max A,Max B,Δ avg,Shape Δ", &t.inter_arrival, 9);
    long_section(&mut lines, "Preemption Chains", "Victim,Count A,Count B,Δ,Total A,Total B", &t.preemption, 6);
    section(&mut lines, "Sync Objects", "Metric,Baseline A,Candidate B,Δ", &t.sync, 4);
    long_section(&mut lines, "Response P99", "Task,P99 A,P99 B,Δ", &t.response, 4);
    long_section(&mut lines, "Mutex Blocking", "Task,Total A,Total B,Δ", &t.mutex_block, 4);
    let shared: Vec<Vec<Cell>> = t.shared_patterns.iter().map(shared_row).collect();
    long_section(&mut lines, "Shared Patterns", "Task,Kind,Count A,Count B,Description", &shared, 5);
    section(&mut lines, "Trends", "Trace,Tasks,Migrations,Load balance,Tick health,Span", &t.trends, 6);
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    for spec in COMPARE_EVIDENCE.iter() {
        let rows: Vec<Vec<Cell>> = evidence_rows(t, spec.key).into_iter().map(|r| r.into_iter().map(Cell::Str).collect()).collect();
        section(&mut lines, spec.title, &spec.headers.join(","), &rows, spec.headers.len());
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// HTML report chrome (html_report.py)
// ---------------------------------------------------------------------------

/// `btf_html_report_document(title, body_html, subtitle=…, extra_css=…, doc_title=…, report_class=…)`.
pub(crate) fn btf_html_report_document(
    title: &str,
    body_html: &str,
    subtitle: &str,
    extra_css: &str,
    doc_title: &str,
    report_class: &str,
) -> String {
    let page_title = if doc_title.is_empty() { format!("{PRODUCT_NAME} — {title}") } else { doc_title.to_string() };
    let sub = strip(subtitle);
    let sub = if sub.is_empty() {
        format!("{PRODUCT_TAGLINE} · v{APP_VERSION}")
    } else {
        format!("{} · {PRODUCT_TAGLINE} · v{APP_VERSION}", html_escape(sub))
    };
    let css = if extra_css.is_empty() { REPORT_CSS.to_string() } else { format!("{REPORT_CSS}\n{extra_css}") };
    let extra_cls = strip(report_class);
    let cls = if extra_cls.is_empty() { "report".to_string() } else { format!("report {}", html_escape(extra_cls)) };
    let mut s = String::with_capacity(css.len() + body_html.len() + 4096);
    s.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    s.push_str(&format!(
        "<meta name=\"generator\" content=\"{} {}\">\n",
        html_escape(PRODUCT_NAME),
        html_escape(APP_VERSION)
    ));
    s.push_str(&format!("<title>{}</title>\n", html_escape(&page_title)));
    s.push_str(&format!("<style>\n{css}\n</style>\n"));
    s.push_str(
        "<script>(function(){try{var t=localStorage.getItem('btfviewer-report-theme');\
if(t==='light'||t==='dark'){document.documentElement.setAttribute('data-theme',t);}\
}catch(e){}})();</script>\n",
    );
    s.push_str("</head>\n<body>\n");
    s.push_str(&format!("<div class=\"{cls}\">\n"));
    s.push_str("<header class=\"report-head\">\n");
    s.push_str(&format!("<div class=\"brand-icon\" aria-hidden=\"true\">{APP_ICON_48}</div>\n"));
    s.push_str("<div class=\"brand-text\">\n");
    s.push_str(&format!("<div class=\"product\">{}</div>\n", html_escape(PRODUCT_NAME)));
    s.push_str(&format!("<h1>{}</h1>\n", html_escape(title)));
    s.push_str(&format!("<div class=\"sub\">{sub}</div>\n"));
    s.push_str("</div>\n");
    s.push_str(
        "<button class=\"theme-toggle\" type=\"button\" aria-label=\"Toggle report theme\" onclick=\"btfToggleReportTheme()\">☾ Dark</button>\n",
    );
    s.push_str("</header>\n");
    s.push_str(body_html);
    s.push('\n');
    s.push_str("<footer class=\"report-foot\">\n");
    s.push_str(&format!(
        "Generated by {} {} — {}\n",
        html_escape(PRODUCT_NAME),
        html_escape(APP_VERSION),
        html_escape(PRODUCT_TAGLINE)
    ));
    s.push_str("</footer>\n</div>\n");
    s.push_str(&format!("<script>\n{THEME_TOGGLE_JS}\n</script>\n"));
    s.push_str("</body>\n</html>\n");
    s
}

static REPORT_CARD_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"<section class="(report-card[^"]*)"([^>]*)>"#).unwrap());
static SECTION_TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<section\b[^>]*>|</section>").unwrap());
static H2_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)<h2[^>]*>.*?</h2>").unwrap());
static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
static SCOPE_SUFFIX_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s*\(cursor range[^)]*\)\s*$").unwrap());
static NON_SLUG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
static ID_ATTR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"\bid="([^"]*)""#).unwrap());
static ID_STRIP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"\s*\bid="[^"]*""#).unwrap());

/// `html_section_slug(title)`.
pub(crate) fn html_section_slug(title: &str) -> String {
    let text = SCOPE_SUFFIX_RE.replace_all(title, "");
    let text = strip(&text).to_lowercase();
    let slug = NON_SLUG_RE.replace_all(&text, "-");
    let slug = slug.trim_matches('-');
    let slug = take_chars(slug, 72);
    if slug.is_empty() {
        "section".into()
    } else {
        slug.to_string()
    }
}

/// `html_toc_nav(entries, groups)`.
pub(crate) fn html_toc_nav(entries: &[(String, String)], groups: &[(&str, &[&str])]) -> String {
    let n = entries.len();
    let count_label = if n == 1 { format!("{n} section") } else { format!("{n} sections") };
    let li = |(id, title): &(String, String)| format!("<li><a href=\"#{id}\">{}</a></li>", html_escape(title));
    let grouped = if !groups.is_empty() {
        let mut remaining: Vec<(String, String)> = entries.to_vec();
        let mut blocks = Vec::new();
        for (gtitle, prefixes) in groups {
            let (chosen, keep): (Vec<_>, Vec<_>) = remaining
                .into_iter()
                .partition(|(_, title)| !prefixes.is_empty() && prefixes.iter().any(|p| title.starts_with(p)));
            remaining = keep;
            if chosen.is_empty() {
                continue;
            }
            let lis: String = chosen.iter().map(li).collect();
            blocks.push(format!("<div class=\"toc-group\"><h3>{}</h3><ul>{lis}</ul></div>", html_escape(gtitle)));
        }
        if !remaining.is_empty() {
            let lis: String = remaining.iter().map(li).collect();
            blocks.push(format!("<div class=\"toc-group\"><h3>Other</h3><ul>{lis}</ul></div>"));
        }
        format!("<div class=\"toc-groups\">{}</div>", blocks.concat())
    } else {
        format!("<ul>{}</ul>", entries.iter().map(li).collect::<String>())
    };
    format!(
        "<nav class=\"report-toc\" aria-label=\"Table of Contents\"><div class=\"report-toc-head\"><div class=\"report-toc-title\"><h2>Table of Contents</h2><span class=\"toc-count\">{}</span></div><div class=\"report-toc-actions\"><button type=\"button\" class=\"toc-btn\" data-toc=\"expand\">Expand all</button><button type=\"button\" class=\"toc-btn\" data-toc=\"collapse\">Collapse all</button></div></div><p class=\"report-toc-lead\">Jump to a section below. Expand all opens every card; Collapse all closes them.</p>{grouped}</nav>",
        html_escape(&count_label)
    )
}

/// `_replace_report_cards(doc_html, wrap)`: every report card becomes
/// `wrap(classes, attrs, inner_html)`.  A card can hold `<section>` elements
/// of its own (every chat message in an AI report is one), so it ends at its
/// own closing tag, not the first.
pub(crate) fn replace_report_cards(doc_html: &str, mut wrap: impl FnMut(&str, &str, &str) -> String) -> String {
    let mut out = String::with_capacity(doc_html.len());
    let mut pos = 0;
    while let Some(card) = REPORT_CARD_RE.captures_at(doc_html, pos) {
        let open = card.get(0).expect("whole match");
        let mut depth = 1;
        let end = SECTION_TAG_RE.find_iter(&doc_html[open.end()..]).find(|tag| {
            depth += if tag.as_str().starts_with("</") { -1 } else { 1 };
            depth == 0
        });
        let Some(end) = end else { break };
        let inner = &doc_html[open.end()..open.end() + end.start()];
        out.push_str(&doc_html[pos..open.start()]);
        out.push_str(&wrap(&card[1], &card[2], inner));
        pos = open.end() + end.end();
    }
    out.push_str(&doc_html[pos..]);
    out
}

/// `html_apply_collapsible_toc(doc, default_expanded=True, toc_groups=…)`.
pub(crate) fn html_apply_collapsible_toc(doc_html: &str, groups: &[(&str, &[&str])]) -> String {
    let mut toc: Vec<(String, String)> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let new_doc = replace_report_cards(doc_html, |classes, attrs, inner| {
        let (title_html, title_text, rest) = match H2_RE.find(inner) {
            Some(h) => (h.as_str().to_string(), TAG_RE.replace_all(h.as_str(), "").to_string(), &inner[h.end()..]),
            None => ("<h2>Section</h2>".to_string(), "Section".to_string(), inner),
        };
        let existing = ID_ATTR_RE.captures(attrs).and_then(|c| c.get(1)).map(|g| g.as_str().to_string()).unwrap_or_default();
        let sec_id = if !existing.is_empty() {
            existing
        } else {
            let slug = html_section_slug(&title_text);
            let mut id = format!("sec-{slug}");
            let mut n = 2;
            while used.contains(&id) {
                id = format!("sec-{slug}-{n}");
                n += 1;
            }
            id
        };
        used.insert(sec_id.clone());
        toc.push((sec_id.clone(), title_text));
        let extra = ID_STRIP_RE.replace_all(attrs, "");
        let extra = strip(&extra);
        let extra_attr = if extra.is_empty() { String::new() } else { format!(" {extra}") };
        format!("<details class=\"{classes}\" id=\"{sec_id}\"{extra_attr} open><summary>{title_html}</summary>{rest}</details>")
    });
    if toc.is_empty() {
        return new_doc;
    }
    let nav = html_toc_nav(&toc, groups);
    if new_doc.contains("<!--TOC-->") {
        new_doc.replacen("<!--TOC-->", &nav, 1)
    } else {
        new_doc.replacen("</header>", &format!("</header>\n{nav}"), 1)
    }
}

const COMPARE_TOC_GROUPS: [(&str, &[&str]); 5] = [
    (
        "Overview",
        &["Summary", "Overview", "Trace Quality / Comparability", "New / Missing Tasks", "Largest Relative Changes"],
    ),
    (
        "CPU & Cores",
        &["Top Tasks", "Core Utilization", "Core Migrations", "Core Distribution Change", "Migration Concentration"],
    ),
    ("Timing", &["Execution Time", "Off-CPU Gap", "Inter-Arrival Time", "Response P99", "Timing Change Candidates"]),
    ("Contention", &["Preemption Chains", "Sync Objects", "Mutex Blocking"]),
    ("Cross-trace", &["Shared Patterns", "Trends"]),
];

// ---------------------------------------------------------------------------
// _build_compare_html
// ---------------------------------------------------------------------------

/// `_esc(v)` = `html.escape(_trim_time_pad(v), quote=True)`.
fn esc(s: &str) -> String {
    html_escape(&trim_time_pad(s))
}

fn rows_html(rows: &[Vec<String>], cols: usize, empty: &str) -> String {
    if rows.is_empty() {
        return format!("<tr><td colspan=\"{cols}\" class=\"empty\">{}</td></tr>", esc(empty));
    }
    let mut out = String::new();
    for row in rows {
        out.push_str("<tr>");
        for c in row.iter().take(cols) {
            out.push_str("<td>");
            out.push_str(&esc(c));
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out
}

fn text_rows(rows: &[Vec<Cell>]) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| c.text()).collect()).collect()
}

fn card(title: &str, headers: &[&str], rows: &[Vec<String>], empty: &str, lead_html: &str, note: &str) -> String {
    let th: String = headers.iter().map(|h| format!("<th>{}</th>", esc(h))).collect();
    let note_html = if note.is_empty() { String::new() } else { format!("<p class=\"detail-note\">{}</p>", esc(note)) };
    format!(
        "<section class=\"report-card\"><h2>{}</h2>{note_html}{lead_html}<table><thead><tr>{th}</tr></thead><tbody>{}</tbody></table></section>",
        esc(title),
        rows_html(rows, headers.len(), empty)
    )
}

fn evidence_cards(t: &CompareTables, page: &str, keys: Option<&[&str]>) -> String {
    let mut specs: Vec<&super::EvidenceSpec> = COMPARE_EVIDENCE.iter().collect();
    if let Some(keys) = keys {
        if !keys.is_empty() {
            specs.sort_by_key(|s| keys.iter().position(|k| *k == s.key).unwrap_or(keys.len()));
        }
    }
    let unit = if t.shape.time_scale.is_empty() { "in the time unit of the trace" } else { &t.shape.time_scale };
    let note = format!(
        "Timing values are {unit}. Relative and timing Δ = B − A; migration count Δ = A − B. Direction is quantitative, not a verdict."
    );
    specs
        .into_iter()
        .filter(|s| s.page == page && keys.is_none_or(|k| k.contains(&s.key)))
        .map(|s| card(s.title, s.headers, &evidence_rows(t, s.key), "No differences to show", "", &note))
        .collect()
}

pub(crate) fn build_compare_html(name_a: &str, name_b: &str, scope_enabled: bool, t: &CompareTables) -> String {
    let scope_note = if scope_enabled {
        "Each side uses its own tab cursor range (C1–Cn) when 2+ cursors are placed."
    } else {
        "Full trace span on each side."
    };
    let notable = compare_notable_changes(t, 8, name_a, name_b);
    let or = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };

    let overview_card = {
        let (a, b) = (&notable.identity_a, &notable.identity_b);
        let rows = vec![
            vec!["File".to_string(), or(&a.file, name_a), or(&b.file, name_b)],
            vec!["Range".to_string(), or(&a.span, "—"), or(&b.span, "—")],
            vec!["Tick mode".to_string(), or(&a.tick_mode, "—"), or(&b.tick_mode, "—")],
        ];
        let mut parts = vec![format!(
            "<section class=\"report-card\"><h2>Overview</h2><p class=\"detail-note\">Trace identity, scope, and comparability. Use this context when interpreting the Summary results.</p><h3 class=\"overview-sub\">Comparison identity</h3><div class=\"table-scroll\"><table><thead><tr><th>Item</th><th class=\"col-baseline\">Baseline A</th><th class=\"col-candidate\">Candidate B</th></tr></thead><tbody>{}</tbody></table></div>",
            rows_html(&rows, 3, "No identity")
        )];
        if !notable.comparability_warnings.is_empty() {
            let lis: String = notable.comparability_warnings.iter().map(|w| format!("<li>{}</li>", esc(w))).collect();
            parts.push(format!(
                "<div class=\"compare-comparability-warn\"><div class=\"compare-comparability-head\">⚠ Traces may not be directly comparable</div><ul>{lis}</ul></div>"
            ));
        }
        for w in &notable.warnings {
            parts.push(format!("<p class=\"warn-banner\">{}</p>", esc(w)));
        }
        parts.concat() + "</section>"
    };

    let notable_evidence = {
        let mut rows = String::new();
        for r in &notable.rows {
            let cls = match r.status.as_str() {
                "Regressed" => "badge-regressed",
                "Improved" => "badge-ok",
                _ => "badge-changed",
            };
            rows.push_str(&format!("<tr><td><span class=\"badge {cls}\">{}</span></td>", esc(&r.status)));
            for v in [&r.label, &r.a, &r.b, &r.change] {
                rows.push_str(&format!("<td>{}</td>", esc(v)));
            }
            rows.push_str("</tr>");
        }
        if rows.is_empty() {
            rows = "<tr><td colspan=\"5\" class=\"empty\">No significant improvements or regressions above threshold</td></tr>".into();
        }
        let mut parts = vec![format!(
            "<h3 class=\"overview-sub\">Notable Changes</h3><div class=\"table-scroll\"><table><thead><tr><th>Status</th><th>Metric</th><th class=\"col-baseline\">Baseline A</th><th class=\"col-candidate\">Candidate B</th><th>Change</th></tr></thead><tbody>{rows}</tbody></table></div>"
        )];
        let refs: Vec<Vec<String>> = evidence_refs(t).into_iter().map(|(a, b)| vec![a, b]).collect();
        if !refs.is_empty() {
            parts.push(format!(
                "<h3 class=\"overview-sub\">Evidence refs</h3><div class=\"table-scroll\"><table><thead><tr><th>Finding</th><th>Evidence / Time</th></tr></thead><tbody>{}</tbody></table></div>",
                rows_html(&refs, 2, "No evidence refs")
            ));
        }
        parts.concat()
    };

    let shared_rows: Vec<Vec<String>> = t.shared_patterns.iter().map(|p| shared_row(p).iter().map(|c| c.text()).collect()).collect();
    let trend_rows = text_rows(&t.trends);

    let p99_svg = p99_delta_chart_svg(
        &compare_p99_delta_chart_rows(t, 12),
        "Response P99 change",
        ("Improved", "Regressed"),
        true,
        "Candidate B − Baseline A",
        88,
    );
    let sum_svg = p99_delta_chart_svg(
        &compare_summary_change_bar_rows(t, 8),
        "Summary changes",
        ("B lower", "B higher"),
        false,
        "Candidate B − Baseline A · bar = % of max(A, B)",
        132,
    );
    let decision_html = summary_decision_html(t, name_a, name_b, false);
    let chart = |k: &str| t.charts.get(k).map(|v| v.as_slice()).unwrap_or(&[]);
    let paired = |key: &str, title: &str, sub: &str, limit: usize, by_delta: bool| paired_bars_html(chart(key), title, sub, limit, by_delta);
    let util_lead = paired("core_util", "Core utilization", "Per-core busy share for Baseline A and Candidate B on one scale.", 16, false);
    let top_lead = paired(
        "top",
        "Top CPU consumers",
        "Largest CPU users, shown with the same scale for Baseline A and Candidate B.",
        12,
        false,
    );
    let exec_lead = paired(
        "execution",
        "Largest execution-time changes",
        "Tasks with the largest absolute change in maximum execution time.",
        10,
        true,
    );
    let block_lead = paired(
        "blocking",
        "Largest blocking-time changes",
        "Tasks with the largest absolute change in maximum off-CPU gap.",
        10,
        true,
    );
    let inter_lead = paired(
        "inter_arrival",
        "Largest inter-arrival changes",
        "Tasks with the largest absolute change in average activation spacing.",
        10,
        true,
    );
    let mutex_lead = paired("mutex_block", "Largest mutex-blocking totals", "Tasks with the most mutex-attributed blocking time.", 10, false);
    let p99_lead = if p99_svg.is_empty() { String::new() } else { format!("<div class=\"compare-chart\">{p99_svg}</div>") };
    let sum_lead = format!(
        "{decision_html}{}{notable_evidence}<h3 class=\"overview-sub\">All summary metrics</h3>",
        if sum_svg.is_empty() { String::new() } else { format!("<div class=\"compare-chart\">{sum_svg}</div>") }
    );
    let mut mig_lead = migration_delta_html(&t.migrations, 12);
    let mig_top = filter_compare_migration_rows(&t.migrations, "count", "top", "", 10, "abs");
    if !mig_top.rows.is_empty() {
        let mig_th: String = mig_top.headers.iter().map(|h| format!("<th>{}</th>", esc(h))).collect();
        let mig_body = rows_html(&text_rows(&mig_top.rows), mig_top.headers.len(), "No migration count changes");
        mig_lead.push_str(&format!(
            "<h3 class=\"overview-sub\">Largest changes (count &amp; rate)</h3><p class=\"overview-formula\">{} of {} migrated tasks</p><div class=\"table-scroll\"><table><thead><tr>{mig_th}</tr></thead><tbody>{mig_body}</tbody></table></div><h3 class=\"overview-sub\">All columns</h3>",
            mig_top.shown, mig_top.total
        ));
    }

    let sections: Vec<String> = vec![
        card(
            "Summary",
            &["Metric", "Baseline A", "Candidate B", "Δ"],
            &text_rows(&t.summary),
            "No data",
            &sum_lead,
            &format!("KPI-style totals and rates. Δ = Baseline A − Candidate B (positive means A is numerically larger). {COMPARE_NOTE_SIGMA}"),
        ),
        overview_card,
        evidence_cards(t, "summary", Some(&["trace_comparability", "task_presence"])),
        evidence_cards(t, "summary", Some(&["relative_changes"])),
        card(
            "Top Tasks",
            &["Task", "CPU A (%)", "CPU B (%)", "Δ (pp)"],
            &text_rows(&t.top),
            "No user tasks in either trace",
            &top_lead,
            "Highest CPU consumers excluding IDLE/TICK. Δ is percentage points (pp).",
        ),
        card(
            "Core Utilization",
            &["Core", "Util A (%)", "Util B (%)", "Δ (pp)"],
            &text_rows(&t.core_util),
            "No core util data",
            &util_lead,
            "Per-core active util % excluding IDLE/TICK over each side's scoped wall-clock span.",
        ),
        card(
            "Core Migrations",
            &[
                "Task", "Migr A", "Migr B", "Δ", "Rate A", "Rate B", "Rate Δ", "Dwell A", "Dwell B", "Dwell Δ", "Ping A", "Ping B",
                "Cores A", "Cores B", "Primary A", "Primary B",
            ],
            &text_rows(&t.migrations),
            "No migrated tasks in either trace",
            &mig_lead,
            &format!(
                "Migration count, rate, dwell, ping-pong, and primary-core affinity for tasks that ran on more than one core. {COMPARE_NOTE_MIGRATION}"
            ),
        ),
        evidence_cards(t, "migrations", None),
        card(
            "Execution Time",
            &["Task", "Runs A", "Runs B", "Avg A", "Avg B", "Max A", "Max B", "Δ max", "Shape Δ"],
            &text_rows(&t.execution),
            "No execution samples in either trace",
            &exec_lead,
            "Per-slice run durations between consecutive context switches. Shape Δ is the two-sample KS statistic (0 = same distribution).",
        ),
        card(
            "Off-CPU Gap",
            &["Task", "Gaps A", "Gaps B", "Avg A", "Avg B", "Max A", "Max B", "Δ avg", "Shape Δ"],
            &text_rows(&t.blocking),
            "No blocking samples in either trace",
            &block_lead,
            "Off-CPU gaps between consecutive slices of the same task (preemption, wait, or scheduling delay). Shape Δ is the two-sample KS statistic (0 = same distribution).",
        ),
        card(
            "Inter-Arrival Time",
            &["Task", "Runs A", "Runs B", "Avg A", "Avg B", "Max A", "Max B", "Δ avg", "Shape Δ"],
            &text_rows(&t.inter_arrival),
            "No inter-arrival samples in either trace",
            &inter_lead,
            "Time between consecutive activations of the same task (slice start to next slice start). Shape Δ is the two-sample KS statistic (0 = same distribution).",
        ),
        card(
            "Preemption Chains",
            &["Victim", "Count A", "Count B", "Δ", "Total A", "Total B"],
            &text_rows(&t.preemption),
            "No preemption chains in either trace",
            "",
            "Victim/preemptor pairs for off-CPU gaps on the same core.",
        ),
        card(
            "Sync Objects",
            &["Metric", "Baseline A", "Candidate B", "Δ"],
            &text_rows(&t.sync),
            "No sync instrumentation in either trace",
            "",
            &format!("Mutex, semaphore, and queue STI instrumentation totals. {COMPARE_NOTE_STI}"),
        ),
        card(
            "Response P99",
            &["Task", "P99 A", "P99 B", "Δ"],
            &text_rows(&t.response),
            "No response samples in either trace",
            &p99_lead,
            &format!(
                "Heuristic ready→completion P99 from adjacent slices (not an explicit BTF release/completion pair). {COMPARE_NOTE_P99}"
            ),
        ),
        evidence_cards(t, "response", None),
        card(
            "Mutex Blocking",
            &["Task", "Total A", "Total B", "Δ"],
            &text_rows(&t.mutex_block),
            "No mutex blocking in either trace",
            &mutex_lead,
            "Total mutex-attributed blocking time per task.",
        ),
        card(
            "Shared Patterns",
            &["Task", "Kind", "Count A", "Count B", "Description"],
            &shared_rows,
            "No shared anomaly patterns",
            "",
            "Anomaly kinds present on both sides with counts and a short reason.",
        ),
        card(
            "Trends",
            &["Trace", "Tasks", "Migrations", "Load balance", "Tick health", "Span"],
            &trend_rows,
            "Open 2+ traces to trend summaries",
            "",
            "Multi-trace summary when two or more traces are open.",
        ),
    ];
    let body = format!("<!--TOC-->\n{}\n{TOC_SCRIPT}\n{INTERACTIVE_SCRIPT}", sections.join("\n"));
    let report = btf_html_report_document(
        "Trace Compare",
        &body,
        &format!("Baseline A: {name_a} vs Candidate B: {name_b} · {scope_note}"),
        COMPARE_EXTRA_CSS,
        "BTFViewer — Trace Compare",
        "report-compare",
    );
    html_apply_collapsible_toc(&report, &COMPARE_TOC_GROUPS)
}
