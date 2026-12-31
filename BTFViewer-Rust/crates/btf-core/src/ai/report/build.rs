//! The report builders of `ai_tools.py` / `ai_investigation.py`:
//! `build_ai_report_csv`, `build_ai_report_html`, and the JSON investigation
//! package (`build_investigation_package` over `build_investigation_replay`).
use super::pyx::{py_float, slice, word_boundary, WS};
use crate::ai::evidence::{conclusion_status, evidence_duration};
use crate::ai::evidence::pyv::{dicts, pystr, splitlines};
use crate::ai::investigation::findings::{default_investigation_plan, tool_steps};
use crate::ai::pyjson;
use crate::ai::truthy;
use crate::compare::export::{btf_html_report_document, html_section_slug, html_toc_nav, replace_report_cards, TOC_SCRIPT};
use crate::compare::pyfmt::{fixed, g, lower, strip, upper};
use crate::stats::csv::sanitize;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

fn re(p: String) -> Regex {
    Regex::new(&p).expect("report regex")
}

/// `_TASK_FINDING_RE` without its leading `\b` (see [`search_bounded`]).
static TASK_FINDING_RE: Lazy<Regex> = Lazy::new(|| re(r"([A-Za-z][A-Za-z0-9_.-]*\[\d+\])".into()));
/// `_CORE_FINDING_RE` without its `\b`s.
static CORE_FINDING_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)(?:core(?:{WS}|[_-])?(\d+)|c(\d+))")));
/// `_FINDING_TITLE_RE`: "1. [WARNING] id=blocking Title".
static FINDING_TITLE_RE: Lazy<Regex> = Lazy::new(|| re(r"^\d+\. \[([A-Za-z]+)\](?: id=\S+)? ?(.*)".into()));
static H2_RE: Lazy<Regex> = Lazy::new(|| re(r"(?s)<h2[^>]*>.*?</h2>".into()));
static TAG_RE: Lazy<Regex> = Lazy::new(|| re(r"<[^>]+>".into()));
static ID_ATTR_RE: Lazy<Regex> = Lazy::new(|| re(r#"\bid="([^"]*)""#.into()));
static ID_STRIP_RE: Lazy<Regex> = Lazy::new(|| re(format!(r#"{WS}*\bid="[^"]*""#)));

/// `re.search` of a pattern that starts (and with `end`, also ends) with
/// Python's `\b`: the first match of `re` whose edges are word boundaries.
fn search_bounded<'a>(re: &Regex, s: &'a str, end: bool) -> Option<regex::Captures<'a>> {
    let mut at = 0;
    while at <= s.len() {
        let m = re.captures_at(s, at)?;
        let all = m.get(0)?;
        if word_boundary(s, all.start()) && (!end || word_boundary(s, all.end())) {
            return Some(m);
        }
        at = all.start() + s[all.start()..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// `d.get(k) or …`.
fn tget<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| truthy(x))
}

/// `str(d.get(k) or default)`.
fn sget(v: &Value, k: &str, default: &str) -> String {
    tget(v, k).map_or_else(|| default.to_string(), pystr)
}

/// `d.get(k) if isinstance(d.get(k), dict) else {}`.
fn dict_of<'a>(v: &'a Value, k: &str) -> Option<&'a Map<String, Value>> {
    v.get(k).and_then(Value::as_object)
}

/// `d.get(k) is not None`.
fn present<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| !x.is_null())
}

/// `f"{x:.0f}"` (`nan` as Python spells it).
fn fixed0(x: f64) -> String {
    if x.is_nan() {
        "nan".into()
    } else {
        fixed(x, 0)
    }
}

// ---- CSV ----------------------------------------------------------------------------

/// One `csv.writer(lineterminator="\n")` row (the "excel" dialect).
fn csv_row(out: &mut String, cells: &[&str]) {
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let cell = sanitize(cell);
        if cell.contains([',', '"', '\n', '\r']) {
            out.push('"');
            out.push_str(&cell.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(&cell);
        }
    }
    out.push('\n');
}

/// `build_ai_report_csv(meta=, gui=, findings=, annotations=, conversation=)`:
/// the tabular report (`section,key,value`).
pub fn build_ai_report_csv(meta: &Value, gui: &Value, findings: &str, annotations: &[Value], conversation: &str) -> String {
    let mut out = String::new();
    csv_row(&mut out, &["section", "key", "value"]);
    for (key, val) in meta.as_object().into_iter().flatten() {
        csv_row(&mut out, &["meta", key, &pystr(val)]);
    }
    if let Some(cursors) = present(gui, "cursors") {
        let text = match cursors {
            Value::Array(a) => a
                .iter()
                .map(crate::ai::tools::fmt_trace_num)
                .collect::<Vec<_>>()
                .join(";"),
            other => pystr(other),
        };
        csv_row(&mut out, &["gui", "cursors", &text]);
    }
    for (key, val) in gui.as_object().into_iter().flatten() {
        if key == "annotations" || key == "cursors" {
            continue;
        }
        csv_row(&mut out, &["gui", key, &pystr(val)]);
    }
    let from_gui: &[Value] = gui.get("annotations").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let ann_list = if annotations.is_empty() && gui.is_object() { from_gui } else { annotations };
    for ann in ann_list.iter().filter(|a| a.is_object()) {
        let cell = |k: &str| ann.get(k).map_or_else(String::new, pystr);
        csv_row(&mut out, &["annotation", &cell("time"), &cell("note")]);
    }
    for (i, line) in splitlines(findings, false).iter().enumerate() {
        if !strip(line).is_empty() {
            csv_row(&mut out, &["finding", &(i + 1).to_string(), line]);
        }
    }
    for (i, line) in splitlines(conversation, false).iter().enumerate() {
        csv_row(&mut out, &["conversation", &(i + 1).to_string(), line]);
    }
    out
}

// ---- HTML ---------------------------------------------------------------------------

/// `_html_escape(text)`: `str(text or "")` with `& < > "` escaped.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `_html_escape(value)` of any value: a falsy one (`0`, `False`, `""`,
/// `None`, `[]`) is written as nothing.
fn esc_v(v: Option<&Value>) -> String {
    v.filter(|x| truthy(x)).map_or_else(String::new, |x| esc(&pystr(x)))
}

/// `_fmt_report_time(float)`.
fn fmt_time_f(v: f64) -> String {
    if v.abs() >= 1000.0 {
        fixed0(v)
    } else {
        g(v)
    }
}

/// `_fmt_report_time(t)`.
fn fmt_report_time(t: Option<&Value>) -> String {
    match t.and_then(py_float) {
        Some(v) => fmt_time_f(v),
        None => t.filter(|x| truthy(x)).map_or_else(String::new, pystr),
    }
}

/// `_cursor_bounds_from_gui(gui)`.
fn cursor_bounds(gui: &Value) -> Option<(f64, f64)> {
    let cursors = gui.get("cursors")?.as_array()?;
    if cursors.len() < 2 {
        return None;
    }
    let vals: Vec<f64> = cursors.iter().map(py_float).collect::<Option<_>>()?;
    // Python's min() / max(): the first value wins unless a later one compares below / above it.
    let (mut lo, mut hi) = (vals[0], vals[0]);
    for &x in &vals[1..] {
        if x < lo {
            lo = x;
        }
        if x > hi {
            hi = x;
        }
    }
    Some((lo, hi))
}

/// `_evidence_in_scope(ev, lo, hi)`.
fn evidence_in_scope(ev: &Value, bounds: Option<(f64, f64)>) -> bool {
    let Some((lo, hi)) = bounds else { return true };
    if let (Some(start), Some(stop)) = (present(ev, "start"), present(ev, "stop")) {
        return match (py_float(start), py_float(stop)) {
            // A point: the cursors themselves are in scope.
            (Some(a), Some(b)) if a == b => lo <= a && a <= hi,
            (Some(a), Some(b)) => b > lo && a < hi,
            _ => false,
        };
    }
    match present(ev, "time") {
        Some(t) => py_float(t).is_some_and(|v| lo <= v && v <= hi),
        None => true,
    }
}

/// `_status_label_for_report(key)`.
fn status_label(key: &str) -> &'static str {
    match key {
        "confirmed" => "Confirmed",
        "correlated" => "Correlated",
        "not_observed" => "Not observed",
        "insufficient" => "Insufficient data",
        _ => "Suspected",
    }
}

/// `_ranked_findings_from_text(findings)`: `[severity, finding, task, scope,
/// confidence]` of the findings in the findings text, most severe first.  A
/// finding is its numbered title and the indented lines under it; headings
/// are not findings, and the evidence lines only hold raw times.
fn ranked_findings(findings: &str) -> Vec<[String; 5]> {
    let mut rows: Vec<[String; 5]> = Vec::new();
    let mut in_finding = false;
    for line in splitlines(findings, false) {
        if let Some(m) = FINDING_TITLE_RE.captures(&line) {
            in_finding = true;
            let sev = match upper(&m[1]).as_str() {
                "CRITICAL" | "ERROR" | "HIGH" => "High",
                "WARNING" | "WARN" | "MEDIUM" => "Medium",
                _ => "Info",
            };
            rows.push([sev.into(), strip(&m[2]).into(), "—".into(), "Current scope".into(), "Suspected".into()]);
        } else if !line.chars().next().is_some_and(|c| strip(c.encode_utf8(&mut [0; 4])).is_empty()) {
            in_finding = false;
        } else if in_finding {
            let text = strip(&line);
            if !text.is_empty() && !text.starts_with("evidence:") {
                let row = rows.last_mut().expect("in a finding");
                row[1].push_str(&format!(" — {text}"));
            }
        }
    }
    for row in &mut rows {
        if let Some(m) = search_bounded(&TASK_FINDING_RE, &row[1], false) {
            row[2] = m[1].to_string();
        }
    }
    rows.sort_by_key(|r| ["High", "Medium", "Info"].iter().position(|s| *s == r[0]));
    rows
}

/// `_html_table(headers, rows)`.
fn html_table<R: AsRef<[String]>>(headers: &[&str], rows: &[R]) -> String {
    let head: String = headers.iter().map(|h| format!("<th>{}</th>", esc(h))).collect();
    let body: String = rows
        .iter()
        .map(|row| format!("<tr>{}</tr>", row.as_ref().iter().map(|c| format!("<td>{}</td>", esc(c))).collect::<String>()))
        .collect();
    format!("<table class=\"ai-md-table\"><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>")
}

/// `_details_block(title, inner_html, open_=)`.
fn details_block(title: &str, inner_html: &str, open: bool) -> String {
    format!(
        "<details class=\"report-appendix\"{}><summary>{}</summary><div class=\"appendix-body\">{inner_html}</div></details>",
        if open { " open" } else { "" },
        esc(title)
    )
}

/// `html_apply_collapsible_toc(doc, default_expanded=prefixes)`: every
/// report card becomes a `<details>` (open when its title starts with one
/// of `default_expanded`) and the table of contents replaces `<!--TOC-->`.
fn apply_collapsible_toc(doc_html: &str, default_expanded: &[&str]) -> String {
    let mut toc: Vec<(String, String)> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let new_doc = replace_report_cards(doc_html, |classes, attrs, inner| {
        let (title_html, title_text, rest) = match H2_RE.find(inner) {
            Some(h) => (h.as_str().to_string(), TAG_RE.replace_all(h.as_str(), "").into_owned(), &inner[h.end()..]),
            None => ("<h2>Section</h2>".to_string(), "Section".to_string(), inner),
        };
        let existing = ID_ATTR_RE.captures(attrs).map(|c| c[1].to_string()).unwrap_or_default();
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
        let open_attr = if default_expanded.iter().any(|p| title_text.starts_with(p)) { " open" } else { "" };
        toc.push((sec_id.clone(), title_text));
        let extra = ID_STRIP_RE.replace_all(attrs, "");
        let extra = strip(&extra);
        let extra_attr = if extra.is_empty() { String::new() } else { format!(" {extra}") };
        format!("<details class=\"{classes}\" id=\"{sec_id}\"{extra_attr}{open_attr}><summary>{title_html}</summary>{rest}</details>")
    });
    if toc.is_empty() {
        return new_doc;
    }
    let nav = html_toc_nav(&toc, &[]);
    if new_doc.contains("<!--TOC-->") {
        new_doc.replacen("<!--TOC-->", &nav, 1)
    } else {
        new_doc.replacen("</header>", &format!("</header>\n{nav}"), 1)
    }
}

/// What [`build_ai_report_html`] is given (Python's keyword arguments).
#[derive(Clone, Copy, Debug)]
pub struct HtmlReport<'a> {
    /// `{"file", "span", "cores", "scope"}`.
    pub meta: &'a Value,
    /// The GUI state left after `findings` and the meta keys are taken out.
    pub gui: &'a Value,
    pub findings: &'a str,
    pub annotations: &'a [Value],
    pub conversation_html: &'a str,
    /// The panel's `_evidence_payload`.
    pub evidence_payload: Option<&'a Value>,
    pub analysis_complete: bool,
    /// `summary` (default) | `technical` | `full`.
    pub report_mode: &'a str,
    /// `datetime.now().strftime("%Y-%m-%d %H:%M:%S")`.
    pub saved_stamp: &'a str,
}

/// `build_ai_report_html(…)`: the standalone diagnostic report (summary
/// first, the transcript in the appendix).
pub fn build_ai_report_html(r: &HtmlReport) -> String {
    let mode = lower(strip(if r.report_mode.is_empty() { "summary" } else { r.report_mode }));
    let mode = if matches!(mode.as_str(), "summary" | "technical" | "full") { mode.as_str() } else { "summary" };
    let (meta, gui, findings) = (r.meta, r.gui, r.findings);
    let empty = json!({});
    let payload = r.evidence_payload.filter(|p| p.is_object()).unwrap_or(&empty);
    let bounds = cursor_bounds(gui);
    let mut ranked = ranked_findings(findings);

    let status_key = if truthy(payload) {
        conclusion_status(payload)
    } else if ranked.is_empty() {
        "insufficient"
    } else {
        "suspected"
    };
    let label = status_label(status_key);
    let completeness = if r.analysis_complete { "Complete" } else { "Analysis incomplete" };
    let overall = if matches!(status_key, "confirmed" | "correlated" | "not_observed") { "OK" } else { "Warning" };

    // --- Header / executive summary ---
    let conclusion = sget(payload, "conclusion", "");
    let conclusion = strip(&conclusion);
    let meta_bit = |k: &str, default: &str| esc(&sget(meta, k, default));
    let mut subtitle_bits = vec![
        format!("Scope: {}", meta_bit("scope", "full trace")),
        format!("Span: {}", meta_bit("span", "—")),
        format!("Cores: {}", meta_bit("cores", "—")),
        format!("Analysis: {}", esc(completeness)),
    ];
    if let Some((lo, hi)) = bounds {
        subtitle_bits.insert(0, format!("Cursor: {}–{}", esc(&fmt_time_f(lo)), esc(&fmt_time_f(hi))));
    }
    let mut exec = format!(
        "<p class=\"status-row\"><span class=\"badge\">{}</span> <span class=\"badge badge-status\">{}</span> <span class=\"badge badge-{}\">{}</span></p><p class=\"report-scope\">{}</p>",
        esc(overall),
        esc(label),
        if r.analysis_complete { "ok" } else { "warn" },
        esc(completeness),
        subtitle_bits.join(" · ")
    );
    if !r.analysis_complete {
        exec.push_str("<p class=\"warn-banner\"><strong>Analysis incomplete.</strong> Export again after the investigation finishes for a consistent snapshot.</p>");
    }
    if !conclusion.is_empty() {
        exec.push_str(&format!("<p>{}</p>", esc(conclusion)));
    } else if let Some(top) = ranked.first() {
        exec.push_str(&format!("<p>{}</p>", esc(&top[1])));
    } else {
        exec.push_str("<p>No consolidated finding yet.</p>");
    }

    // --- Coverage ---
    let mut cov_rows: Vec<[String; 3]> = Vec::new();
    let checks = dicts(payload.get("checks"));
    let qflags = dict_of(payload, "evidence_quality").and_then(|q| q.get("flags")).and_then(Value::as_object);
    if !checks.is_empty() {
        for c in checks.iter().take(12) {
            let name = tget(c, "label").or_else(|| tget(c, "metric")).map_or_else(|| "check".to_string(), pystr);
            let detail = sget(c, "detail", "—");
            cov_rows.push([name, sget(c, "status", "Not evaluated"), slice(&detail, 0, Some(120)).to_string()]);
        }
    } else if let Some(flags) = qflags.filter(|f| !f.is_empty()) {
        for (key, title) in [
            ("direct_evidence", "Direct evidence"),
            ("timeline_correlation", "Timeline correlation"),
            ("metric_correlation", "Metric correlation"),
        ] {
            let cell = match flags.get(key) {
                Some(Value::Bool(true)) => "Observed".to_string(),
                Some(Value::Bool(false)) => "Not observed".to_string(),
                None | Some(Value::Null) => "Not evaluated".to_string(),
                Some(other) => pystr(other),
            };
            cov_rows.push([title.to_string(), cell, "—".to_string()]);
        }
    }
    let coverage_html = if cov_rows.is_empty() {
        "<p>No coverage checklist recorded for this session.</p>".to_string()
    } else {
        html_table(&["Category", "Result", "Strongest evidence"], &cov_rows)
    };

    // --- Ranked findings ---
    if ranked.is_empty() && !conclusion.is_empty() {
        ranked.push([
            "Medium".into(),
            slice(conclusion, 0, Some(160)).to_string(),
            "—".into(),
            "Current scope".into(),
            label.to_string(),
        ]);
    }
    let ranked_html = if ranked.is_empty() {
        "<p>No ranked findings.</p>".to_string()
    } else {
        html_table(&["Severity", "Finding", "Task", "Scope", "Confidence"], &ranked)
    };

    // --- Evidence table (in scope) + rejected ---
    let evidence = dicts(payload.get("evidence"));
    let (kept, rejected): (Vec<&Value>, Vec<&Value>) = evidence.iter().partition(|ev| evidence_in_scope(ev, bounds));
    // `ev.get("time", ev.get("start", ""))`
    let time_of = |ev: &Value| fmt_report_time(ev.get("time").or_else(|| ev.get("start")));
    let mut ev_rows: Vec<[String; 6]> = Vec::new();
    let time_unit = sget(payload, "trace_time_unit", "");
    for ev in kept.iter().take(40) {
        let label = sget(ev, "label", "event");
        let task = match tget(ev, "task") {
            Some(t) => pystr(t),
            None => search_bounded(&TASK_FINDING_RE, &label, false).map_or_else(|| "—".to_string(), |m| m[1].to_string()),
        };
        let core = sget(ev, "core", "");
        let mut core = strip(&core).to_string();
        if core.is_empty() {
            core = match search_bounded(&CORE_FINDING_RE, &label, true) {
                Some(m) => format!("Core {}", m.get(1).or_else(|| m.get(2)).map_or("", |x| x.as_str())),
                None => "—".to_string(),
            };
        }
        let dur = evidence_duration(ev, &label, &time_unit);
        ev_rows.push([time_of(ev), label, task, core, dur.unwrap_or_else(|| "—".to_string()), "In scope".to_string()]);
    }
    let evidence_html = if ev_rows.is_empty() {
        "<p>No in-scope evidence rows.</p>".to_string()
    } else {
        html_table(&["Time", "Event", "Task", "Core", "Duration", "Scope"], &ev_rows)
    };
    let rejected_rows: Vec<[String; 3]> =
        rejected.iter().take(40).map(|ev| [time_of(ev), sget(ev, "label", "event"), "Excluded".to_string()]).collect();
    let rejected_html =
        if rejected_rows.is_empty() { "<p>None.</p>".to_string() } else { html_table(&["Time", "Event", "Scope"], &rejected_rows) };

    // --- Next action ---
    let nxt = dict_of(payload, "falsify").and_then(|f| f.get("next_check")).filter(|x| truthy(x)).map(pystr).unwrap_or_default();
    let nxt = strip(&nxt);
    let next_html = if nxt.is_empty() { "<p>No next action recorded.</p>".to_string() } else { format!("<p>{}</p>", esc(nxt)) };

    // --- Finding detail (observation vs interpretation) ---
    let chain = sget(payload, "evidence_chain", "");
    let chain = strip(&chain);
    let detail_html = if conclusion.is_empty() && chain.is_empty() {
        "<p>See ranked findings and evidence table.</p>".to_string()
    } else {
        format!(
            "<p><strong>Observation</strong> — {}</p><p><strong>Interpretation</strong> — {}</p><p><strong>Confidence</strong> — {} (derived from evidence status; not a free-form model claim).</p>",
            esc(if conclusion.is_empty() { "See evidence table." } else { conclusion }),
            esc(if chain.is_empty() { "Cause not confirmed from direct events alone." } else { chain }),
            esc(label)
        )
    };

    // --- Appendix pieces ---
    let row = |k: &str, v: String| format!("<tr><th>{}</th><td>{v}</td></tr>", esc(k));
    let meta_rows: String = meta.as_object().into_iter().flatten().map(|(k, v)| row(k, esc_v(Some(v)))).collect();
    let mut gui_rows = String::new();
    for (key, val) in gui.as_object().into_iter().flatten() {
        if key == "annotations" {
            continue;
        }
        let cell = match val {
            // Cursors keep their precision (no scientific notation for integers).
            Value::Array(a) if key == "cursors" => {
                let bits: Vec<String> = a.iter().map(|c| py_float(c).map_or_else(|| pystr(c), fmt_time_f)).collect();
                esc(&bits.join(", "))
            }
            other => esc_v(Some(other)),
        };
        gui_rows.push_str(&row(key, cell));
    }
    let from_gui: &[Value] = gui.get("annotations").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let anns = if r.annotations.is_empty() { from_gui } else { r.annotations };
    let mut ann_rows: String = anns
        .iter()
        .filter(|a| a.is_object())
        .map(|a| {
            // Not esc_v: the time 0 is a time.
            let time = present(a, "time").map_or_else(String::new, |t| esc(&pystr(t)));
            format!("<tr><td>{time}</td><td>{}</td></tr>", esc_v(a.get("note")))
        })
        .collect();
    if ann_rows.is_empty() {
        ann_rows = "<tr><td colspan=\"2\">None</td></tr>".into();
    }
    let findings_body = if strip(findings).is_empty() {
        "<p>No findings for the current scope.</p>".to_string()
    } else {
        format!("<pre>{}</pre>", esc(findings))
    };
    let conv = strip(r.conversation_html);
    let conv = if conv.is_empty() { "<p>No conversation.</p>" } else { conv };
    let none_row = |rows: &str| if rows.is_empty() { "<tr><td>None</td></tr>".to_string() } else { rows.to_string() };

    let appendix = [
        details_block("Rejected evidence (out of cursor window)", &rejected_html, false),
        details_block("Raw Analysis Findings", &findings_body, false),
        details_block("GUI state", &format!("<table class=\"gui-table\">{}</table>", none_row(&gui_rows)), false),
        details_block(
            "Annotations",
            &format!("<table class=\"ann-table\"><tr><th>Time</th><th>Note</th></tr>{ann_rows}</table>"),
            false,
        ),
        details_block("Report metadata", &format!("<table class=\"meta-table\">{}</table>", none_row(&meta_rows)), false),
        details_block("Conversation export", conv, mode == "full"),
    ]
    .concat();
    let note = "<p class=\"export-note\">Standalone export: <code>btfjump:</code> / <code>jump:</code> links require BTFViewer. Timestamps above are readable forms of the raw cursor values.</p>";

    let card = |title: &str, inner: &str| format!("<section class=\"report-card\">\n<h2>{title}</h2>\n{inner}\n</section>\n");
    let body = [
        "<!--TOC-->\n".to_string(),
        card("Executive summary", &exec),
        card("Coverage summary", &coverage_html),
        card("Ranked findings", &ranked_html),
        card("Finding details", &detail_html),
        card("Evidence", &evidence_html),
        card("Next action", &next_html),
        card("Appendix", &format!("{appendix}\n{note}")),
        format!("{TOC_SCRIPT}\n"),
    ]
    .concat();
    let report = btf_html_report_document(
        "AI Diagnostic Report",
        &body,
        &format!("Saved {} · mode={mode}", r.saved_stamp),
        include_str!("assets/toc.css"),
        "BTFViewer — AI Report",
        "",
    );
    apply_collapsible_toc(&report, &["Executive summary"])
}

// ---- investigation package ----------------------------------------------------------

/// What [`build_investigation_package`] is given (Python's keyword
/// arguments; `queries`, `evidence`, `confidence` and `alternatives` are
/// never passed by the export and stay empty).
#[derive(Clone, Copy, Debug)]
pub struct PackageInput<'a> {
    /// `meta["file"]` / `meta["scope"]` (any value; written with `str()`).
    pub trace_name: &'a Value,
    pub scope: &'a Value,
    /// `{"id", "title"}`, or `None`.
    pub finding: Option<&'a Value>,
    /// The panel's `_investigation_plan` (`None` / falsy: the default plan).
    pub plan: Option<&'a Value>,
    pub tools_run: &'a [String],
    pub conclusion: &'a str,
    pub evidence_times: &'a [f64],
    /// `datetime.now().isoformat()`.
    pub timestamp: &'a str,
}

/// `mark_plan_steps_from_tools(plan, tool_names)` as Python does it: a step
/// id listed twice is marked on its last step only. Steps that are not
/// dicts (Python raises) are left alone.
fn mark_plan_steps(plan: &mut Value, tool_names: &[String]) {
    if !plan.is_object() {
        // `plan if isinstance(plan, dict) else default_investigation_plan()`
        *plan = default_investigation_plan("");
    }
    if !plan.get("steps").is_some_and(truthy) {
        // `out["steps"] = list(out.get("steps") or [])`
        plan["steps"] = json!([]);
    }
    let Some(steps) = plan.get_mut("steps").and_then(Value::as_array_mut) else { return };
    for name in tool_names {
        for sid in tool_steps(name) {
            let last = steps.iter().rposition(|s| s.is_object() && s.get("id").map_or_else(|| "None".to_string(), pystr) == *sid);
            if let Some(i) = last {
                steps[i]["status"] = json!("done");
            }
        }
    }
    let mut activated = false;
    for s in steps.iter_mut().filter(|s| s.is_object()) {
        if s.get("status").and_then(Value::as_str) == Some("done") {
            continue;
        }
        s["status"] = json!(if activated { "pending" } else { "active" });
        activated = true;
    }
}

/// The package, the plan as the export leaves it, and the evidence times
/// (which a `Value` cannot hold when one is not finite).
fn package_parts(p: &PackageInput) -> (Map<String, Value>, Option<Value>, Vec<f64>) {
    let tools_run: Vec<String> = p.tools_run.iter().filter(|t| !t.is_empty()).cloned().collect();
    let finding = p.finding.filter(|f| truthy(f));
    let field = |k: &str| finding.and_then(|f| f.get(k)).cloned().unwrap_or(Value::Null);
    let given = p.plan.filter(|x| truthy(x));
    let mut plan = match given {
        Some(x) => x.clone(),
        None => {
            let title = finding.and_then(|f| tget(f, "title")).map_or_else(|| "finding".to_string(), pystr);
            default_investigation_plan(&format!("Investigate: {title}"))
        }
    };
    if !tools_run.is_empty() {
        mark_plan_steps(&mut plan, &tools_run);
    }
    let steps: Vec<Value> = plan
        .get("steps")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|s| s.is_object())
                .map(|s| json!({"id": s.get("id"), "label": s.get("label"), "status": s.get("status")}))
                .collect()
        })
        .unwrap_or_default();
    let times: Vec<f64> = p.evidence_times.to_vec();
    let num = |x: &f64| serde_json::Number::from_f64(*x).map_or(Value::Null, Value::Number);
    let mut suggested: Vec<Value> = Vec::new();
    if !times.is_empty() {
        suggested.push(json!({
            "name": "set_cursors",
            "arguments": {"timestamps": times.iter().take(8).map(num).collect::<Vec<_>>()},
            "reason": "Replay evidence cursors",
        }));
    }
    suggested.push(json!({"name": "generate_report", "arguments": {"report_type": "root_cause"}, "reason": "Save structured RCA"}));
    let text = |v: &Value| if truthy(v) { pystr(v) } else { String::new() };
    let mut m = Map::new();
    m.insert("ok".into(), json!(true));
    m.insert("message".into(), json!("Investigation replay"));
    m.insert("trace_name".into(), json!(text(p.trace_name)));
    m.insert("scope".into(), json!(text(p.scope)));
    m.insert(
        "finding".into(),
        if finding.is_some() { json!({"id": field("id"), "title": field("title"), "severity": field("severity")}) } else { Value::Null },
    );
    m.insert("steps".into(), Value::Array(steps));
    m.insert("tools_run".into(), json!(tools_run));
    m.insert("queries".into(), json!([]));
    m.insert("evidence".into(), json!([]));
    m.insert("conclusion".into(), json!(strip(p.conclusion)));
    m.insert("confidence".into(), json!(""));
    m.insert("alternatives".into(), json!([]));
    m.insert("evidence_times".into(), Value::Array(times.iter().take(20).map(num).collect()));
    m.insert("timestamp".into(), json!(strip(p.timestamp)));
    m.insert("suggested_tools".into(), Value::Array(suggested));
    m.insert("schema".into(), json!("btf-investigation-package"));
    m.insert("version".into(), json!(1));
    // Python marks the steps of the caller's own plan (in place).
    let plan_after =
        (given.is_some_and(Value::is_object) && !tools_run.is_empty()).then_some(plan).filter(|p| Some(p) != given);
    (m, plan_after, times)
}

/// `build_investigation_package(trace_name=, scope=, finding=, plan=,
/// tools_run=, conclusion=, evidence_times=, timestamp=)`: the replay card
/// with its `schema` / `version` envelope. An evidence time that is not
/// finite (Python writes `Infinity`) is `null` here;
/// [`investigation_package_json`] writes it as Python does.
pub fn build_investigation_package(p: &PackageInput) -> Value {
    Value::Object(package_parts(p).0)
}

/// `json.dumps(build_investigation_package(…), ensure_ascii=True, indent=2)`
/// and the plan as Python leaves it: with tools run, the steps of the plan
/// that was passed in are marked in place (`None`: unchanged).
pub fn investigation_package_json(p: &PackageInput) -> (String, Option<Value>) {
    let (mut m, plan_after, times) = package_parts(p);
    let opts = pyjson::Opts { compact: false, indent: Some(2), ensure_ascii: true };
    if times.iter().all(|t| t.is_finite()) {
        return (pyjson::dumps(&Value::Object(m), opts), plan_after);
    }
    // `Infinity` / `NaN` cannot be JSON values: write a marker no other text
    // of the package holds and replace it afterwards.
    let plain = pyjson::dumps(&Value::Object(m.clone()), opts);
    let mut marker = "@@BTF-NONFINITE".to_string();
    while plain.contains(&marker) {
        marker.push('@');
    }
    let mark = |x: &f64| match serde_json::Number::from_f64(*x) {
        Some(n) => Value::Number(n),
        None => json!(format!("{marker}{}", if x.is_nan() { "NaN" } else if *x > 0.0 { "Infinity" } else { "-Infinity" })),
    };
    m.insert("evidence_times".into(), Value::Array(times.iter().take(20).map(mark).collect()));
    if let Some(first) = m.get_mut("suggested_tools").and_then(|s| s.get_mut(0)) {
        first["arguments"]["timestamps"] = Value::Array(times.iter().take(8).map(mark).collect());
    }
    let mut text = pyjson::dumps(&Value::Object(m), opts);
    for word in ["NaN", "Infinity", "-Infinity"] {
        text = text.replace(&format!("\"{marker}{word}\""), word);
    }
    (text, plan_after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_like_python() {
        let csv = build_ai_report_csv(
            &json!({"file": "a,b.btf", "cores": 4}),
            &json!({"cursors": [1200, 1.5, "x"], "view_mode": "task", "annotations": [{"time": 5, "note": "say \"hi\""}]}),
            "first\n\nthird",
            &[],
            "line\n=1+1",
        );
        assert_eq!(
            csv,
            "section,key,value\nmeta,file,\"a,b.btf\"\nmeta,cores,4\ngui,cursors,1200;1.5;x\ngui,view_mode,task\nannotation,5,\"say \"\"hi\"\"\"\nfinding,1,first\nfinding,3,third\nconversation,1,line\nconversation,2,'=1+1\n"
        );
    }

    #[test]
    fn csv_and_labels_keep_all_digits() {
        let csv = build_ai_report_csv(&json!({}), &json!({"cursors": [3087194, 3133007.0, 3133007.5]}), "", &[], "");
        assert!(csv.contains("gui,cursors,3087194;3133007;3133007.5"), "{csv}");
        let label = crate::ai::tools::summarise_tool_call("set_cursors", &json!({"timestamps": [3087194.5]}));
        assert!(label.contains("3087194.5"), "{label}");
    }

    #[test]
    fn html_points_at_the_cursors_and_time_zero() {
        let point = |t: i64| json!({"label": format!("point{t}"), "time": t, "start": t, "stop": t});
        let payload = json!({"conclusion": "x", "evidence": [point(999), point(1000), point(1500), point(2000)]});
        let html = build_ai_report_html(&HtmlReport {
            meta: &json!({}),
            gui: &json!({"cursors": [1000, 2000]}),
            findings: "",
            annotations: &[json!({"time": 0, "note": "begin"}), json!({"note": "no time"})],
            conversation_html: "",
            evidence_payload: Some(&payload),
            analysis_complete: true,
            report_mode: "",
            saved_stamp: "",
        });
        assert!(html.contains("<tr><td>0</td><td>begin</td></tr>"));
        assert!(html.contains("<tr><td></td><td>no time</td></tr>"));
        assert_eq!(html.matches("Excluded").count(), 1);
    }

    #[test]
    fn times_and_durations() {
        assert_eq!(fmt_report_time(Some(&json!(1234.56))), "1235");
        assert_eq!(fmt_report_time(Some(&json!(12.5))), "12.5");
        assert_eq!(fmt_report_time(Some(&json!("abc"))), "abc");
        assert_eq!(fmt_report_time(None), "");
        assert_eq!(cursor_bounds(&json!({"cursors": [30, "10", 20.5]})), Some((10.0, 30.0)));
        assert_eq!(cursor_bounds(&json!({"cursors": [30]})), None);
    }

    #[test]
    fn each_finding_has_one_row() {
        let rows = ranked_findings(
            "Analysis Findings (full trace)\n\
             \n\
             Heuristic summary of load balance and high load.\n\
             \n\
             1. [INFO] id=top_cpu Highest CPU consumers\n\
             \x20  High CPU share: Med[151] (13.8%).\n\
             \n\
             2. [WARNING] id=pi Priority inversion suspected\n\
             \x20  Low[150] is slow; High[268] waits.\n\
             \x20  evidence: boost jump:1234\n\
             \n\
             3. [ERROR] Deadline miss\n\
             \n\
             Dismissed:\n\
             \x20 - Tick jitter (id=tick): known",
        );
        let rows: Vec<[&str; 3]> = rows.iter().map(|r| [r[0].as_str(), r[1].as_str(), r[2].as_str()]).collect();
        assert_eq!(rows, [
            ["High", "Deadline miss", "—"],
            ["Medium", "Priority inversion suspected — Low[150] is slow; High[268] waits.", "Low[150]"],
            ["Info", "Highest CPU consumers — High CPU share: Med[151] (13.8%).", "Med[151]"],
        ]);
        assert!(ranked_findings("Analysis Findings\n\nHeuristic summary.\n\nNo findings under the current rules\n").is_empty());
    }

    #[test]
    fn a_card_ends_at_its_own_closing_tag() {
        let chat: String = (0..3).map(|i| format!("<section class=\"msg user\">m{i}</section>")).collect();
        let html = apply_collapsible_toc(
            &format!(
                "<!--TOC--><section class=\"report-card\"><h2>Appendix</h2>{chat}<p>note</p></section>\
                 <section class=\"report-card\"><h2>Last</h2><p>z</p></section>"
            ),
            &[],
        );
        assert!(html.contains(&format!(
            "<summary><h2>Appendix</h2></summary>{chat}<p>note</p></details><details class=\"report-card\" id=\"sec-last\">"
        )), "{html}");
        assert!(html.contains("2 sections"));
        let broken = "<section class=\"report-card\"><h2>A</h2><section>x</section>";
        assert_eq!(apply_collapsible_toc(broken, &[]), broken);
    }

    #[test]
    fn word_bounded_searches() {
        assert_eq!(search_bounded(&CORE_FINDING_RE, "on Core_2 and c7", true).map(|m| m[1].to_string()).as_deref(), Some("2"));
        assert!(search_bounded(&CORE_FINDING_RE, "score2 abc3 Core 5x", true).is_none());
        assert_eq!(search_bounded(&CORE_FINDING_RE, "xc1 C12.", true).map(|m| m[2].to_string()).as_deref(), Some("12"));
    }

    #[test]
    fn package() {
        let none = Value::Null;
        let tools = vec!["set_cursors".to_string()];
        let p = PackageInput {
            trace_name: &json!("t.btf"),
            scope: &none,
            finding: None,
            plan: None,
            tools_run: &tools,
            conclusion: " done ",
            evidence_times: &[5.0, f64::INFINITY],
            timestamp: "2026-01-02T03:04:05",
        };
        let v = build_investigation_package(&p);
        assert_eq!(v["trace_name"], "t.btf");
        assert_eq!(v["conclusion"], "done");
        assert_eq!(v["evidence_times"], json!([5.0, null]));
        assert_eq!(v["version"], 1);
        let (text, plan) = investigation_package_json(&p);
        assert!(text.contains("\"evidence_times\": [\n    5.0,\n    Infinity\n  ]"), "{text}");
        assert!(plan.is_none());
    }
}
