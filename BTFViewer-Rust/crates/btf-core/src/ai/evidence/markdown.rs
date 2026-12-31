//! `format_evidence_panel_markdown` (ai_investigation.py) and its helpers:
//! token localization, the direct-evidence table, checks, hypotheses, the
//! Tool Usage fold, next action, investigation details, `ai-ev-fold`
//! parsing / ids, and the sns wrap-up.
use super::case::{
    compute_next_steps, format_coverage_count_lines, format_experiment_verdict, format_quality_flag_lines,
    normalize_next_steps, summarize_tool_usage, tool_usage_categories, TASK_NAME_RE,
};
use super::pyv::*;
use super::sha1::sha1_hex;
use super::{lab, spec};
use crate::ai::investigation::case as icase;
use crate::ai::truthy;
use crate::ai::ui_model;
use crate::compare::pyfmt::{fixed, g, lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

static CORE_IN_LABEL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b(?:Core[_\s\x1c-\x1f-]?(\d+)|C(\d+))\b").unwrap());
static DUR_IN_LABEL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\bdur(?:ation)?[\s\x1c-\x1f]*=[\s\x1c-\x1f]*([0-9]+(?:\.[0-9]+)?)").unwrap());
static NON_ACT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z_]").unwrap());
static NON_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^A-Za-z0-9_.-]").unwrap());
static NON_SCOPE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^A-Za-z0-9_. -]").unwrap());
static MERMAID_STRIP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"["\[\]{}()|]"#).unwrap());
static WS_RUN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\x1c-\x1f]+").unwrap());
static LINE_BREAK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\x1c-\x1f]*[\r\n]+[\s\x1c-\x1f]*").unwrap());
static DETAILS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^<details\b").unwrap());
static OPEN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bopen\b").unwrap());
static END_DETAILS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^</details>[\s\x1c-\x1f]*$").unwrap());
static SUMMARY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^<summary>").unwrap());
static END_SUMMARY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)</summary>[\s\x1c-\x1f]*$").unwrap());

/// `_evidence_table_cell(text)`: text of a trace for one Markdown table cell;
/// a note may hold "|".
fn table_cell(text: &str) -> String {
    LINE_BREAK_RE.replace_all(text, " ").replace('|', "\\|")
}

/// All label tables in `EVIDENCE_PANEL_LABELS` order.
fn all_labels() -> Vec<&'static Value> {
    ui_model::ui_spec()["evidence_panel_labels"].as_object().map(|m| m.values().collect()).unwrap_or_default()
}

fn spec_strs(key: &str) -> Vec<&'static str> {
    spec()[key].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// `labels[key]` (KeyError in Python → `""` here).
fn li(labels: &Value, key: &str) -> String {
    labels.get(key).map(pystr).unwrap_or_default()
}

// ---- localization -------------------------------------------------------------

/// `_canonical_evidence_status(text)`.
fn canonical_evidence_status(text: &str) -> Option<&'static str> {
    let tt = strip(text);
    if tt.is_empty() {
        return None;
    }
    let low = lower(tt);
    let keys = spec_strs("evidence_status_keys");
    if let Some(k) = keys.iter().find(|k| **k == low) {
        return Some(k);
    }
    for labels in all_labels() {
        for k in &keys {
            if labels.get(*k).and_then(Value::as_str) == Some(tt) {
                return Some(k);
            }
        }
    }
    None
}

/// `str.strip(" :")`.
fn strip_sp_colon(st: &str) -> &str {
    st.trim_matches(|c| c == ' ' || c == ':')
}

/// `_localize_evidence_token(text, labels)`.
pub(crate) fn localize(text: &str, labels: &Value) -> String {
    let tt = strip(text).to_string();
    if tt.is_empty() {
        return tt;
    }
    if let Some(canon) = canonical_evidence_status(&tt) {
        return li(labels, canon);
    }
    for ll in all_labels() {
        let corr = strip(&s(ll, "correlation")).to_string();
        if !corr.is_empty() && (tt.starts_with(&format!("{corr} ")) || tt == corr) {
            let rest = strip(&tt[corr.len()..]).to_string();
            return strip(&format!("{} {rest}", li(labels, "correlation"))).to_string();
        }
    }
    if let Some(rest) = tt.strip_prefix("Correlation ") {
        return format!("{} {}", li(labels, "correlation"), strip(rest));
    }
    for lk in spec_strs("evidence_prefix_keys") {
        let mut candidates: Vec<String> = match lk {
            "critical_path" => vec!["Critical path:".into(), "Critical path".into()],
            "correlated_events" => vec!["Correlated events:".into(), "Correlated events".into()],
            "performance_comparison" => vec!["Performance comparison:".into(), "Performance comparison".into()],
            _ => vec![],
        };
        for ll in all_labels() {
            let localized = strip(&s(ll, lk)).to_string();
            if !localized.is_empty() {
                candidates.push(format!("{localized}:"));
                candidates.push(localized);
            }
        }
        for prefix in &candidates {
            if tt == prefix.trim_end_matches(':') {
                return li(labels, lk);
            }
            if let Some(rest) = tt.strip_prefix(prefix.as_str()) {
                let rest = strip_sp_colon(rest);
                if !rest.is_empty() {
                    return format!("{}: {rest}", li(labels, lk));
                }
                return li(labels, lk);
            }
        }
    }
    tt
}

// ---- hrefs ----------------------------------------------------------------------

fn act_of(action: &str, default: &str) -> String {
    let a = NON_ACT_RE.replace_all(&lower(action), "").to_string();
    if a.is_empty() { default.to_string() } else { a }
}

/// `btf_hyp_href(action, hyp_id)`.
fn btf_hyp_href(action: &str, hyp_id: &str) -> String {
    let hid = NON_ID_RE.replace_all(if hyp_id.is_empty() { "all" } else { hyp_id }, "").to_string();
    format!("btfhyp:{}/{}", act_of(action, "test"), if hid.is_empty() { "all" } else { &hid })
}

/// `btf_scope_href(action, key)`.
fn btf_scope_href(action: &str, key: &str) -> String {
    let kid = NON_SCOPE_RE.replace_all(if key.is_empty() { "all" } else { key }, "").to_string();
    let kid = strip(&kid).to_string();
    let kid = if kid.is_empty() { "all".to_string() } else { kid }.replace(' ', "_");
    format!("btfscope:{}/{kid}", act_of(action, "run"))
}

/// `btf_exp_href(action, key)`.
fn btf_exp_href(action: &str, key: &str) -> String {
    let kid = NON_ID_RE.replace_all(if key.is_empty() { "all" } else { key }, "").to_string();
    format!("btfexp:{}/{}", act_of(action, "save"), if kid.is_empty() { "all" } else { &kid })
}

/// `btf_next_href(action, key)`.
pub(crate) fn btf_next_href(action: &str, key: &str) -> String {
    let kid = NON_ID_RE.replace_all(if key.is_empty() { "0" } else { key }, "").to_string();
    format!("btfnext:{}/{}", act_of(action, "run"), if kid.is_empty() { "0" } else { &kid })
}

/// `format_hypothesis_action_links(hyp_id, labels)`.
fn format_hypothesis_action_links(hyp_id: &str, labels: &Value) -> String {
    let hid = if hyp_id.is_empty() { "h1" } else { hyp_id };
    [
        ("supported", "support_action", "Support"),
        ("rejected", "reject_action", "Reject"),
        ("need_evidence", "need_evidence_action", "Need evidence"),
        ("test", "test_action", "Test"),
    ]
    .iter()
    .map(|(a, k, fb)| format!("[{}]({})", lab(labels, k, fb), btf_hyp_href(a, hid)))
    .collect::<Vec<_>>()
    .join(" · ")
}

/// `format_scope_action_links(interpreted, labels)`.
fn format_scope_action_links(data: &Value, labels: &Value) -> String {
    let scopes: Vec<String> = py_list(data.get("scope")).iter().filter(|x| truthy(x)).map(pystr).collect();
    let mut options: Vec<String> = spec_strs("investigation_scope_options").iter().map(|x| x.to_string()).collect();
    for sc in &scopes {
        if !options.contains(sc) {
            options.push(sc.clone());
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let question = strip(&s(data, "interpreted_question")).to_string();
    if !question.is_empty() {
        lines.push(format!("**{}:** {question}", lab(labels, "interpreted", "Interpreted question")));
    }
    lines.push(String::new());
    lines.push(format!("**{}**", lab(labels, "scope", "Investigation scope")));
    let on_lab = lab(labels, "scope_on", "on");
    let off_lab = lab(labels, "scope_off", "off");
    for opt in &options {
        let active = scopes.contains(opt);
        let mark = if active { "✓" } else { "○" };
        lines.push(format!(
            "- {mark} {opt} [{}]({})",
            if active { &off_lab } else { &on_lab },
            btf_scope_href("toggle", opt)
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "[{}]({}) [{}]({})",
        lab(labels, "run_investigation", "Run investigation"),
        btf_scope_href("run", "all"),
        lab(labels, "edit_scope", "Edit scope"),
        btf_scope_href("edit", "all")
    ));
    lines.join("\n")
}

// ---- folds ------------------------------------------------------------------------

/// `_wrap_evidence_fold(summary, body_lines, open=, nested=)`.
fn wrap_fold(summary: &str, body_lines: &[String], open: bool, nested: bool) -> Vec<String> {
    let kept: Vec<&str> = body_lines.iter().map(String::as_str).filter(|l| !l.is_empty()).collect();
    let body = strip(&kept.join("\n")).to_string();
    if body.is_empty() {
        return Vec::new();
    }
    let title = {
        let tt = strip(summary).to_string();
        if tt.is_empty() { "Details".to_string() } else { tt }
    };
    let level = if nested { "ai-ev-fold-l2" } else { "ai-ev-fold-l1" };
    vec![
        format!("<details class=\"ai-ev-fold {level}\"{}>", if open { " open" } else { "" }),
        format!("<summary>{title}</summary>"),
        String::new(),
        body,
        String::new(),
        "</details>".into(),
    ]
}

/// `_evidence_fold_id(title, body)`.
/// `_evidence_fold_id(title, body)` / `ai_assistant._ev_fold_id`.
pub fn evidence_fold_id(title: &str, body: &str) -> String {
    let rawv = format!("{}\n{}", strip(title), head(strip(body), 160));
    sha1_hex(rawv.as_bytes())[..12].to_string()
}

/// `_parse_evidence_fold_blocks(text)` → `(summary, body, default_open)`.
fn parse_fold_blocks(text: &str) -> Vec<(String, String, bool)> {
    let norm = text.replace("\r\n", "\n");
    let lines: Vec<&str> = norm.split('\n').collect();
    let mut blocks = Vec::new();
    let n = lines.len();
    let mut i = 0;
    while i < n {
        let stripped = strip(lines[i]);
        if DETAILS_RE.is_match(stripped) && stripped.contains("ai-ev-fold") {
            let default_open = OPEN_RE.is_match(stripped);
            i += 1;
            let mut summary = String::new();
            let mut body: Vec<&str> = Vec::new();
            let mut depth = 1;
            while i < n && depth > 0 {
                let st = strip(lines[i]);
                if DETAILS_RE.is_match(st) {
                    depth += 1;
                    body.push(lines[i]);
                    i += 1;
                    continue;
                }
                if END_DETAILS_RE.is_match(st) {
                    depth -= 1;
                    if depth > 0 {
                        body.push(lines[i]);
                    }
                    i += 1;
                    continue;
                }
                if summary.is_empty() && SUMMARY_RE.is_match(st) {
                    let a = SUMMARY_RE.replace(st, "").to_string();
                    summary = strip(&END_SUMMARY_RE.replace(&a, "")).to_string();
                    i += 1;
                    continue;
                }
                body.push(lines[i]);
                i += 1;
            }
            let body_text = strip(&body.join("\n")).to_string();
            let title = if summary.is_empty() { "Details".to_string() } else { summary };
            blocks.push((title, body_text.clone(), default_open));
            blocks.extend(parse_fold_blocks(&body_text));
            continue;
        }
        i += 1;
    }
    blocks
}

/// `evidence_panel_inner_fold_ids(text)`.
pub fn evidence_panel_inner_fold_ids(text: &str) -> Vec<String> {
    parse_fold_blocks(text).iter().map(|(tt, b, _)| evidence_fold_id(tt, b)).collect()
}

/// `evidence_panel_default_closed_fold_ids(text)`.
pub fn evidence_panel_default_closed_fold_ids(text: &str) -> Vec<String> {
    parse_fold_blocks(text).iter().filter(|(_, _, o)| !o).map(|(tt, b, _)| evidence_fold_id(tt, b)).collect()
}

// ---- pieces -------------------------------------------------------------------------

/// `conclusion_status_from_payload(data)`.
pub(crate) fn conclusion_status(payload: &Value) -> &'static str {
    let quality = obj_or_empty(payload, "evidence_quality");
    let band = lower(strip(&s(&quality, "band")));
    let flags = obj_or_empty(&quality, "flags");
    let evidence = dicts(payload.get("evidence"));
    let checks = dicts(payload.get("checks"));
    let validation = obj_or_empty(payload, "validation");
    let conf = lower(strip(&s(payload, "confidence")));
    let has_conclusion = !strip(&s(payload, "conclusion")).is_empty();
    // The check of the final reply replaces the validation, not the verdict.
    let val_failed = truthy(&validation) && validation.get("ok") == Some(&Value::Bool(false))
        || super::payload::failed_verdict(payload.get("verification"));
    if band == "insufficient" {
        return "insufficient";
    }
    if evidence.is_empty() && !has_conclusion {
        return "insufficient";
    }
    if evidence.is_empty()
        && !checks.is_empty()
        && checks.iter().all(|c| matches!(lower(&s(c, "status")).as_str(), "not observed" | "not_observed" | "absent" | "none" | ""))
    {
        return "not_observed";
    }
    if band == "strong" && (t(&flags, "direct_evidence") || !evidence.is_empty()) {
        return if val_failed { "suspected" } else { "confirmed" };
    }
    if (band == "medium-high" || band == "medium") && !evidence.is_empty() {
        return "correlated";
    }
    if conf == "high" && !evidence.is_empty() && matches!(band.as_str(), "strong" | "medium-high" | "") {
        if val_failed {
            return "correlated";
        }
        return if band == "strong" { "confirmed" } else { "correlated" };
    }
    if !evidence.is_empty() || has_conclusion {
        return "suspected";
    }
    "insufficient"
}

/// `format_evidence_duration(delta, time_unit)`: a time span in the trace's
/// own unit. Evidence saved by earlier versions does not name its unit: the
/// bare number.
fn format_duration(delta: f64, time_unit: &str) -> Option<String> {
    if !(delta > 0.0 && delta.is_finite()) {
        return None;
    }
    Some(match time_unit {
        "" if delta >= 1000.0 => fixed(delta, 0),
        "" => g(delta),
        unit => crate::timefmt::format_time_trim(delta, unit),
    })
}

/// `evidence_duration(ev, label, time_unit)`: the Duration column of an
/// evidence row.
pub(crate) fn evidence_duration(ev: &Value, label: &str, time_unit: &str) -> Option<String> {
    let num = |k: &str| py_float(&raw(ev, k));
    let given = if contains(ev, "duration") { "duration" } else { "gap" };
    let in_label = || DUR_IN_LABEL_RE.captures(label)?[1].parse().ok();
    let format = |d| format_duration(d, time_unit);
    num("stop").zip(num("start")).and_then(|(b, a)| format(b - a))
        .or_else(|| num(given).and_then(format))
        .or_else(|| in_label().and_then(format))
}

/// `_evidence_jump_token(value)`.
pub(crate) fn evidence_jump_token(v: &Value) -> String {
    match py_float(v) {
        Some(x) => int_or_float_str(x),
        None => {
            if truthy(v) {
                pystr(v)
            } else {
                String::new()
            }
        }
    }
}

/// `_evidence_row_fields(ev)` → `(time, label, task, core, duration)`.
fn evidence_row_fields(ev: &Value, time_unit: &str) -> [String; 5] {
    let label = {
        let l = strip(&s(ev, "label")).to_string();
        if l.is_empty() { "item".to_string() } else { l }
    };
    let mut task = strip(&s(ev, "task")).to_string();
    let mut core = strip(&s(ev, "core")).to_string();
    if task.is_empty() {
        if let Some(c) = TASK_NAME_RE.captures(&label) {
            task = c[1].to_string();
        }
    }
    if core.is_empty() {
        if let Some(c) = CORE_IN_LABEL_RE.captures(&label) {
            let n = c.get(1).or_else(|| c.get(2)).map(|m| m.as_str()).unwrap_or("");
            core = format!("Core {n}");
        }
    }
    let (start, stop, tm) = (raw(ev, "start"), raw(ev, "stop"), raw(ev, "time"));
    let dur = evidence_duration(ev, &label, time_unit).unwrap_or_default();
    let lo = if start.is_null() { Some(None) } else { py_float(&start).map(Some) };
    let hi = if stop.is_null() { Some(None) } else { py_float(&stop).map(Some) };
    let (s_lo, s_hi) = match (lo, hi) {
        (Some(a), Some(b)) => (a, b),
        _ => (None, None),
    };
    let time_cell = match (s_lo, s_hi) {
        (Some(a), Some(b)) if b > a => format!("jump:{}–jump:{}", int_or_float_str(a), int_or_float_str(b)),
        _ => {
            if tm.is_null() {
                "—".to_string()
            } else {
                format!("jump:{}", evidence_jump_token(&tm))
            }
        }
    };
    let dash = |x: String| if x.is_empty() { "—".to_string() } else { x };
    [time_cell, label, dash(task), dash(core), dash(dur)]
}

/// `_format_direct_evidence_table(evidence, labels)` → `(lines, timeline_only, count)`.
fn direct_evidence_table(evidence: &Value, labels: &Value, time_unit: &str) -> (Vec<String>, bool, usize) {
    let rows = dicts(Some(evidence));
    if rows.is_empty() {
        return (Vec::new(), false, 0);
    }
    let mut fields: Vec<[String; 5]> = Vec::new();
    for ev in rows.iter().take(20) {
        let mut f = evidence_row_fields(ev, time_unit);
        let origin = lower(strip(&s_or(ev, &["origin", "source", "result_kind"], "")));
        let tag = match origin.as_str() {
            "measured" | "observed" | "direct" => "[measured] ",
            "derived" | "computed" => "[derived] ",
            "heuristic" | "estimate" => "[heuristic] ",
            "simulated" | "simulation" | "what_if" => "[simulated] ",
            _ => "",
        };
        f[1] = format!("{tag}{}", f[1]);
        fields.push(f);
    }
    let has_task = fields.iter().any(|r| r[2] != "—");
    let has_core = fields.iter().any(|r| r[3] != "—");
    let has_dur = fields.iter().any(|r| r[4] != "—");
    if !has_task && !has_core && !has_dur {
        let mut lines = vec![format!("| {} |", lab(labels, "col_time", "Time")), "| --- |".to_string()];
        for f in &fields {
            lines.push(format!("| {} |", f[0]));
        }
        return (lines, true, fields.len());
    }
    let mut headers = vec![lab(labels, "col_time", "Time"), lab(labels, "col_event", "Observed event")];
    let mut idxs = vec![0usize, 1];
    if has_task {
        headers.push(lab(labels, "col_task", "Task"));
        idxs.push(2);
    }
    if has_core {
        headers.push(lab(labels, "col_core", "Core"));
        idxs.push(3);
    }
    if has_dur {
        headers.push(lab(labels, "col_duration", "Duration"));
        idxs.push(4);
    }
    let sep: Vec<&str> = idxs.iter().map(|i| if *i == 4 { "---:" } else { "---" }).collect();
    let mut lines = vec![format!("| {} |", headers.join(" | ")), format!("| {} |", sep.join(" | "))];
    for f in &fields {
        let cells: Vec<String> = idxs.iter().map(|i| table_cell(&f[*i])).collect();
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    (lines, false, fields.len())
}

/// `_coverage_check_rows(coverage, checks, labels)`.
fn coverage_check_rows(cov: &Value, checks: &[Value], labels: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let flags = obj_or_empty(cov, "flags");
    for c in checks {
        if !c.is_object() {
            continue;
        }
        let name = s_or(c, &["label", "metric"], &lab(labels, "check", "check"));
        let status = localize(&s(c, "status"), labels);
        let detail = strip(&s(c, "detail")).to_string();
        let cell = if detail.is_empty() { status } else { format!("{status} — {detail}") };
        out.push((name, if cell.is_empty() { lab(labels, "not_evaluated", "Not evaluated") } else { cell }));
    }
    if !out.is_empty() {
        return out;
    }
    let observed = lab(labels, "observed", "Observed");
    let not_obs = lab(labels, "not_observed", "Not observed");
    let insuff = lab(labels, "insufficient_evidence", "Insufficient evidence");
    if cov.get("directly_observed").map_or(false, |v| !v.is_null()) || truthy(&flags) {
        for (key, title) in [
            ("directly_observed", lab(labels, "coverage_observed", "Directly observed")),
            ("timeline_verified", lab(labels, "coverage_timeline", "Timeline verified")),
            ("metric_verified", lab(labels, "coverage_metric", "Metric verified")),
            ("unverified_assumptions", lab(labels, "coverage_unverified", "Unverified assumptions")),
        ] {
            let val = raw(cov, key);
            if val.is_null() {
                continue;
            }
            let Some(n) = py_int(&val) else {
                out.push((title, pystr(&val)));
                continue;
            };
            let cell = if key == "unverified_assumptions" {
                if n > 0 { &insuff } else { &observed }
            } else if n > 0 {
                &observed
            } else {
                &not_obs
            };
            out.push((title, cell.clone()));
        }
    }
    out
}

/// `_format_tool_usage_fold(tool_usage, labels)`.
fn tool_usage_fold(tool_usage: Option<&Value>, labels: &Value) -> Vec<String> {
    let su = summarize_tool_usage(tool_usage);
    if su.total == 0 {
        return Vec::new();
    }
    let mut title = format!(
        "{} · {} {} / {} {} · ✓ {}",
        lab(labels, "tool_usage", "Tool Usage"),
        su.total,
        lab(labels, "calls", "calls"),
        su.unique,
        lab(labels, "uniq_tools", "tools"),
        su.ok
    );
    if su.failed != 0 {
        title.push_str(&format!(" · ✗ {}", su.failed));
    }
    let cat_label = |c: &str| {
        let key = match c {
            "Evidence" => "cat_evidence",
            "Analysis" => "cat_analysis",
            "Verification" => "cat_verification",
            "Viewer" => "cat_viewer",
            _ => "",
        };
        lab(labels, key, c)
    };
    let cats = tool_usage_categories();
    let count_of = |c: &str| su.by_category.iter().find(|(k, _)| k == c).map(|(_, n)| *n).unwrap_or(0);
    let cat_parts: Vec<String> =
        cats.iter().filter(|c| count_of(c) > 0).map(|c| format!("{} {}", cat_label(c), count_of(c))).collect();
    let mut body: Vec<String> = Vec::new();
    if !cat_parts.is_empty() {
        body.push(cat_parts.join(" · "));
    }
    body.push(format!("{} {}", lab(labels, "trace_queries", "Trace queries"), su.trace_queries));
    for cat in &cats {
        let rows: Vec<_> = su.groups.iter().filter(|g| g.category == *cat).collect();
        if rows.is_empty() {
            continue;
        }
        body.push(String::new());
        body.push(format!("**{}**", cat_label(cat)));
        for gr in rows {
            let times = if gr.count > 1 { format!(" ×{}", gr.count) } else { String::new() };
            let fail = if gr.failed != 0 { format!(" ({} ✗)", gr.failed) } else { String::new() };
            body.push(format!("- {}{times}{fail}", gr.name));
            if !gr.brief.is_empty() {
                body.push(format!("  {}", gr.brief));
            }
        }
    }
    if su.total > su.unique {
        let calls = tool_usage.filter(|u| u.is_object()).and_then(|u| u.get("calls")).cloned();
        let raw_lines: Vec<String> = py_list(calls.as_ref())
            .iter()
            .map(|c| {
                format!(
                    "- {} ({}){}",
                    get_pystr(c, "name"),
                    get_pystr(c, "category"),
                    if c.get("ok") == Some(&Value::Bool(false)) { " — ✗" } else { "" }
                )
            })
            .collect();
        body.push(String::new());
        body.extend(wrap_fold(&format!("{} · {}", lab(labels, "raw_calls", "Raw calls"), su.total), &raw_lines, false, true));
    }
    wrap_fold(&title, &body, false, false)
}

/// `_next_action_markdown_lines(data, labels)`.
fn next_action_lines(data: &Value, labels: &Value) -> Vec<String> {
    let mut structured = normalize_next_steps(data.get("next_steps"), None);
    let mut stop = strip(&s(data, "stop_reason")).to_string();
    if structured.is_empty() && data.get("next_steps").map_or(true, Value::is_null) {
        let (steps, st) = compute_next_steps(data, None, 1, None);
        structured = steps;
        if stop.is_empty() {
            stop = strip(&if truthy(&st) { pystr(&st) } else { String::new() }).to_string();
        }
    }
    let run_lab = lab(labels, "run_next", "Run");
    let next_lab = lab(labels, "next_check", &lab(labels, "next_action", "Next check"));
    let mut lines: Vec<String> = Vec::new();
    if let Some(primary) = structured.first() {
        lines.push(String::new());
        lines.push(format!(
            "**▶ {next_lab}:** {} [{run_lab}]({})",
            get_pystr(primary, "label"),
            btf_next_href("run", "0")
        ));
        let extra = &structured[1..];
        if !extra.is_empty() {
            let body: Vec<String> = extra
                .iter()
                .enumerate()
                .map(|(i, st)| format!("- {} [{run_lab}]({})", get_pystr(st, "label"), btf_next_href("run", &(i + 1).to_string())))
                .collect();
            lines.extend(wrap_fold(&lab(labels, "more_next_steps", "More next steps…"), &body, false, false));
        }
        return lines;
    }
    if !stop.is_empty() {
        lines.push(String::new());
        lines.push(format!("**{}** · {stop}", lab(labels, "investigation_complete", "Investigation complete")));
        return lines;
    }
    let falsify = obj_or_empty(data, "falsify");
    let nxt = strip(&first_of(&[(&falsify, "next_check"), (data, "recommended_action")]).map(pystr).unwrap_or_default()).to_string();
    if !nxt.is_empty() {
        lines.push(String::new());
        lines.push(format!("**▶ {next_lab}:** {nxt} [{run_lab}]({})", btf_next_href("run", "0")));
    }
    lines
}

/// ai_investigation flavour of `_mermaid_safe_label` (fallback "Step").
fn mermaid_safe_label_step(text: &str) -> String {
    let replaced = text.replace('\n', " ");
    let cleaned = MERMAID_STRIP_RE.replace_all(&replaced, "");
    let cleaned = strip(&cleaned).to_string();
    let cleaned = WS_RUN_RE.replace_all(&cleaned, " ").to_string();
    head(if cleaned.is_empty() { "Step" } else { &cleaned }, 96)
}

/// `investigation_tree_mermaid(chain, hypotheses)`.
fn investigation_tree_mermaid(chain: &[Value], hyps: &[Value]) -> String {
    let chain_items: Vec<&Value> = chain.iter().filter(|c| c.is_object()).collect();
    let hyp_items: Vec<&Value> = hyps.iter().filter(|h| h.is_object()).collect();
    if chain_items.is_empty() && hyp_items.is_empty() {
        return String::new();
    }
    let mut lines = vec!["graph TD".to_string()];
    let mut ids: Vec<String> = Vec::new();
    for (i, step) in chain_items.iter().enumerate() {
        let nid = format!("S{i}");
        let text = s_or(step, &["label"], &format!("Step {}", i + 1));
        let label = icase::mermaid_label_with_time(&text, step.get("time"));
        lines.push(format!("{nid}[{label}]"));
        ids.push(nid);
    }
    for i in 1..ids.len() {
        lines.push(format!("{} --> {}", ids[i - 1], ids[i]));
    }
    let anchor = ids.first().cloned();
    for (j, h) in hyp_items.iter().enumerate() {
        let nid = format!("H{j}");
        let label = mermaid_safe_label_step(&s_or(h, &["hypothesis"], &format!("Hypothesis {}", j + 1)));
        lines.push(format!("{nid}({label})"));
        if let Some(a) = &anchor {
            lines.push(format!("{a} --> {nid}"));
        }
    }
    lines.join("\n")
}

/// Python `f"{x:g}"` for a JSON number.
fn gfmt(v: &Value) -> String {
    match py_float(v) {
        Some(x) => g(x),
        None => pystr(v),
    }
}

/// `format_evidence_panel_markdown(data, response_language)`.
pub fn format_evidence_panel_markdown(data: &Value, language: &str) -> String {
    if !data.is_object() {
        return String::new();
    }
    let labels = ui_model::evidence_labels(language);
    let mut lines: Vec<String> = Vec::new();
    let mut details: Vec<String> = Vec::new();
    let status_key = conclusion_status(data);
    let status_label = match status_key {
        "confirmed" => lab(labels, "status_confirmed", "Confirmed"),
        "correlated" => lab(labels, "status_correlated", "Correlated"),
        "not_observed" => lab(labels, "status_not_observed", "Not observed"),
        "insufficient" => lab(labels, "status_insufficient", "Insufficient data"),
        _ => lab(labels, "status_suspected", "Suspected"),
    };
    let coverage = obj_or_empty(data, "coverage");
    let quality = obj_or_empty(data, "evidence_quality");
    let conf_raw = strip(&s(data, "confidence")).to_string();
    let mut conf_label = if conf_raw.is_empty() { String::new() } else { localize(&conf_raw, labels) };
    if status_key == "insufficient" && lower(&conf_label) == lower(&lab(labels, "high", "High")) {
        conf_label = lab(labels, "low", "Low");
    }
    let cov_pct = match coverage.get("percent").filter(|v| truthy(v)) {
        None => 0,
        Some(v) => py_int(v).unwrap_or(0),
    };
    let cov_label = if cov_pct >= 80 {
        lab(labels, "coverage_complete", "Complete")
    } else if cov_pct >= 40 {
        lab(labels, "coverage_partial", "Partial")
    } else if truthy(&coverage) || truthy(&quality) {
        lab(labels, "coverage_missing", "Missing")
    } else {
        "—".to_string()
    };
    let band = lower(strip(&s(&quality, "band")));
    let evidence_label = match band.as_str() {
        "strong" => lab(labels, "quality_direct", "Direct"),
        "medium-high" | "medium" => lab(labels, "status_correlated", "Correlated"),
        "weak" => lab(labels, "quality_possible", "Possible"),
        "insufficient" => lab(labels, "status_insufficient", "Insufficient"),
        _ => {
            if truthy(&quality) {
                lab(labels, "quality_possible", "Possible")
            } else {
                "—".to_string()
            }
        }
    };
    lines.push(format!(
        "**{}:** {status_label} · **{}:** {cov_label} · **{}:** {evidence_label} · **{}:** {}",
        lab(labels, "verdict", "Verdict"),
        lab(labels, "coverage_short", "Coverage"),
        lab(labels, "evidence_short", "Evidence"),
        lab(labels, "confidence", "Confidence"),
        if conf_label.is_empty() { "—" } else { &conf_label }
    ));
    let conclusion = localize(strip(&s(data, "conclusion")), labels);
    if !conclusion.is_empty() {
        lines.push(String::new());
        let mut finding_hdr = lab(labels, "finding", "Finding");
        if status_key == "confirmed" && lower(strip(&s(data, "confidence"))) == "high" {
            finding_hdr = lab(labels, "root_cause", "Root cause");
        } else if matches!(status_key, "confirmed" | "correlated" | "suspected") {
            finding_hdr = lab(labels, "leading_explanation", "Leading explanation");
        }
        lines.push(format!("**{finding_hdr}**"));
        lines.push(conclusion);
    }
    let subtitle = strip(&s(data, "subtitle")).to_string();
    if !subtitle.is_empty() && !t(data, "evidence_chain") {
        lines.push(head(&subtitle, 320));
    }
    if let Some(interp) = get_obj(data, "interpreted") {
        if t(interp, "interpreted_question") || t(interp, "scope") {
            lines.push(String::new());
            lines.push(format_scope_action_links(interp, labels));
        }
    }
    if let Some(exp) = get_obj(data, "experiment") {
        if t(exp, "result") {
            lines.push(String::new());
            lines.push(format!("**{}:** {}", lab(labels, "experiment_result", "Experiment result"), get_pystr(exp, "result")));
            let verdict = strip(&match truthy_get(exp, "verdict") {
                Some(v) => pystr(v),
                None => format_experiment_verdict(exp),
            })
            .to_string();
            if !verdict.is_empty() {
                lines.push(format!("**{verdict}**"));
            }
            lines.push(format!("[{}]({})", lab(labels, "save_knowledge", "Save to knowledge"), btf_exp_href("save", "all")));
        }
    }
    let evidence = if t(data, "evidence") { raw(data, "evidence") } else { json!([]) };
    let graph_src = strip(&s(data, "graph_mermaid")).to_string();
    let (tlines, timeline_only, count) = direct_evidence_table(&evidence, labels, &s(data, "trace_time_unit"));
    if !tlines.is_empty() {
        let title = if timeline_only {
            format!("{} · {count}", lab(labels, "timeline_evidence", "Timeline evidence"))
        } else {
            format!(
                "{} · {count} {}",
                lab(labels, "direct_evidence", &li(labels, "evidence")),
                lab(labels, "rows_label", "rows")
            )
        };
        lines.push(String::new());
        lines.extend(wrap_fold(&title, &tlines, false, false));
    }
    if !graph_src.is_empty() {
        lines.push(String::new());
        lines.extend(wrap_fold(
            &lab(labels, "graph", "Evidence graph"),
            &["```mermaid".to_string(), graph_src.clone(), "```".to_string()],
            false,
            false,
        ));
    }
    let chain = strip(&s(data, "evidence_chain")).to_string();
    if !chain.is_empty() {
        lines.push(String::new());
        lines.push(format!("**{}**", lab(labels, "interpretation", &li(labels, "evidence_chain"))));
        lines.push(chain);
    }
    let checks = dicts(data.get("checks").filter(|v| truthy(v)));
    let mut check_rows = coverage_check_rows(&coverage, &checks, labels);
    if check_rows.is_empty() {
        let qflags = obj_or_empty(&obj_or_empty(data, "evidence_quality"), "flags");
        if truthy(&qflags) {
            let observed = lab(labels, "observed", "Observed");
            let not_obs = lab(labels, "not_observed", "Not observed");
            for (fk, title) in [
                ("direct_evidence", lab(labels, "quality_direct", "Direct evidence")),
                ("timeline_correlation", lab(labels, "quality_timeline", "Timeline correlation")),
                ("metric_correlation", lab(labels, "quality_metric", "Metric correlation")),
            ] {
                match qflags.get(fk) {
                    Some(Value::Bool(true)) => check_rows.push((title, observed.clone())),
                    Some(Value::Bool(false)) => check_rows.push((title, not_obs.clone())),
                    Some(Value::Null) | None => {}
                    Some(v) => check_rows.push((title, localize(&pystr(v), labels))),
                }
            }
        }
    }
    if !check_rows.is_empty() {
        let mut body = vec![
            format!("| {} | {} |", lab(labels, "check_header", "Check"), lab(labels, "status", "Status")),
            "| --- | --- |".to_string(),
        ];
        for (name, cell) in check_rows.iter().take(12) {
            body.push(format!("| {} | {} |", table_cell(name), table_cell(cell)));
        }
        lines.push(String::new());
        lines.extend(wrap_fold(
            &format!("{} · {}", lab(labels, "checks", &lab(labels, "checklist", "Checks")), check_rows.len()),
            &body,
            false,
            false,
        ));
    }
    let hyps_m = dicts(data.get("hypotheses_managed").filter(|v| truthy(v)));
    let alts = dicts(data.get("alternatives").filter(|v| truthy(v)));
    let alt_src = if !hyps_m.is_empty() { &hyps_m } else { &alts };
    if !alt_src.is_empty() {
        let mut alt_lines: Vec<String> = Vec::new();
        for h in alt_src.iter().take(8) {
            let hyp = strip(&s(h, "hypothesis")).to_string();
            if hyp.is_empty() {
                continue;
            }
            let status = localize(&s_or(h, &["status"], "needs_evidence"), labels);
            let why = strip(&s(h, "why")).to_string();
            let hid = s(h, "id");
            let actions = if hid.is_empty() { String::new() } else { format_hypothesis_action_links(&hid, labels) };
            let mut bit = format!("- *{hyp}* ({status})");
            if !why.is_empty() {
                bit.push_str(&format!(" — {why}"));
            }
            if !actions.is_empty() {
                bit.push_str(&format!(" {actions}"));
            }
            alt_lines.push(bit);
        }
        if !hyps_m.is_empty() {
            alt_lines.push(format!("[{}]({})", lab(labels, "compare_action", "Compare hypotheses"), btf_hyp_href("compare", "all")));
        }
        lines.push(String::new());
        lines.extend(wrap_fold(&format!("{} · {}", li(labels, "alternatives"), alt_src.len()), &alt_lines, false, false));
    }
    let tool_usage = match truthy_get(data, "tool_usage") {
        Some(u) => Some(u.clone()),
        None => get_obj(data, "investigation_case").and_then(|c| c.get("tool_usage")).cloned(),
    };
    let tu = tool_usage_fold(tool_usage.as_ref(), labels);
    if !tu.is_empty() {
        lines.push(String::new());
        lines.extend(tu);
    }
    let falsify = obj_or_empty(data, "falsify");
    let truthy_items = |v: Option<&Value>| -> Vec<String> { py_list(v).iter().filter(|x| truthy(x)).map(pystr).collect() };
    let supporting = truthy_items(truthy_get(&falsify, "supporting"));
    let disprove = truthy_items(first_of(&[(&falsify, "disprove"), (&falsify, "would_disprove")]));
    let contradicting = truthy_items(first_of(&[(&falsify, "contradicting"), (&falsify, "contradictions"), (data, "contradictions")]));
    if !supporting.is_empty() {
        let support_lines: Vec<String> = supporting.iter().take(8).map(|x| format!("- {x}")).collect();
        lines.push(String::new());
        lines.extend(wrap_fold(&format!("{} · {}", lab(labels, "supporting", "Supporting"), supporting.len()), &support_lines, false, false));
    }
    if !contradicting.is_empty() {
        lines.push(String::new());
        lines.push(format!("**{}**", lab(labels, "contradicting", "Contradicting")));
        for x in contradicting.iter().take(8) {
            lines.push(format!("- {x}"));
        }
    }
    if !disprove.is_empty() {
        lines.push(String::new());
        lines.push(format!("**{}**", lab(labels, "missing_evidence", "Missing evidence")));
        for x in &disprove {
            lines.push(format!("- {x}"));
        }
    }
    lines.extend(next_action_lines(data, labels));

    // Investigation details.
    if let Some(conf) = truthy_get(data, "confidence") {
        let cl = lower(strip(&pystr(conf)));
        let show = !(status_key == "insufficient" && (cl == "high" || cl == lower(&lab(labels, "high", "High"))));
        if show {
            details.push(format!("**{}:** {}", li(labels, "confidence"), localize(&pystr(conf), labels)));
        }
    }
    let score = raw(data, "evidence_score");
    match data.get("evidence_quality") {
        Some(q) if q.is_object() && t(q, "bar") => {
            details.push(format!("**{}:** {}", lab(labels, "quality", &li(labels, "score")), get_pystr(q, "bar")));
            details.extend(format_quality_flag_lines(q, labels));
        }
        _ => {
            if !score.is_null() {
                details.push(format!("**{}:** {}", li(labels, "score"), s(data, "evidence_score_bar")));
            }
        }
    }
    if t(&coverage, "bar") {
        details.push(format!("**{}:** {}", lab(labels, "coverage", "Evidence Coverage"), get_pystr(&coverage, "bar")));
        details.extend(format_coverage_count_lines(&coverage, labels));
    }
    if let Some(hk) = get_obj(data, "historical_knowledge") {
        if t(hk, "previous_issue") || t(hk, "message") || t(hk, "flags") {
            details.push(format!("**{}**", lab(labels, "historical", "Historical knowledge")));
            let issue = strip(&s(hk, "previous_issue")).to_string();
            if !issue.is_empty() {
                details.push(format!("- {}: {issue}", lab(labels, "previous_issue", "Previous issue")));
            }
            let fix = strip(&s(hk, "known_fix")).to_string();
            if !fix.is_empty() {
                details.push(format!("- {}: {fix}", lab(labels, "known_fix", "Known fix")));
            }
            let occ = strip(&s(hk, "last_occurrence")).to_string();
            if !occ.is_empty() {
                details.push(format!("- {}: {occ}", lab(labels, "last_occurrence", "Last occurrence")));
            }
            for flag in py_list(truthy_get(hk, "flags")).iter().take(4) {
                details.push(format!("- {}", pystr(flag)));
            }
            let typical = obj_or_empty(hk, "typical");
            let current = obj_or_empty(hk, "current");
            for key in ["migrations", "migration_rate", "blocking", "wcet"] {
                if contains(&typical, key) || contains(&current, key) {
                    let tv = raw(&typical, key);
                    let cv = raw(&current, key);
                    if !tv.is_null() {
                        details.push(format!("- {} ({key}): {}", lab(labels, "typical_rate", "Typical rate"), gfmt(&tv)));
                    }
                    if !cv.is_null() {
                        details.push(format!("- {} ({key}): {}", lab(labels, "current_rate", "Current"), gfmt(&cv)));
                    }
                }
            }
            let msg = strip(&s(hk, "message")).to_string();
            if !msg.is_empty() && msg != "No historical match" && msg != "Within historical range" {
                details.push(format!("- {msg}"));
            }
        }
    }
    if let Some(val) = get_obj(data, "validation") {
        let ok = match val.get("ok") {
            Some(v) => truthy(v),
            None => true,
        };
        if !ok {
            let n = match truthy_get(val, "unverified") {
                Some(v) => py_int(v).unwrap_or(0),
                None => py_list(truthy_get(val, "issues")).len() as i64,
            };
            details.push(format!("**{}:** {n} {}", lab(labels, "validation", "Validation"), lab(labels, "unverified", "unverified claims")));
            for issue in py_list(truthy_get(val, "issues")).iter().take(6) {
                if issue.is_object() {
                    details.push(format!("- {}: {}", get_pystr(issue, "kind"), get_pystr(issue, "detail")));
                }
            }
            for flag in py_list(truthy_get(val, "flags")).iter().take(6) {
                details.push(format!("- {}", pystr(flag)));
            }
        }
    }
    let cost = strip(&s(data, "cost")).to_string();
    if !cost.is_empty() {
        details.push(format!("**{}:** {cost}", lab(labels, "cost", "Investigation cost")));
    }
    let evo = strip(&s(data, "confidence_evolution")).to_string();
    if !evo.is_empty() {
        let evo_lines: Vec<String> =
            splitlines(&evo, false).iter().map(|l| strip(l).to_string()).filter(|l| !l.is_empty()).map(|l| format!("- {l}")).collect();
        details.extend(wrap_fold(&lab(labels, "evolution", "Confidence evolution"), &evo_lines, false, true));
    }
    let root_chain = py_list(truthy_get(data, "root_cause_chain"));
    let hyps = py_list(truthy_get(data, "hypotheses"));
    if !root_chain.is_empty() || !hyps.is_empty() {
        let tree = investigation_tree_mermaid(&root_chain, &hyps);
        if !tree.is_empty() {
            details.extend(wrap_fold(
                &li(labels, "tree"),
                &["```mermaid".to_string(), rstrip(&tree).to_string(), "```".to_string()],
                false,
                true,
            ));
        }
    }
    if !details.is_empty() {
        lines.push(String::new());
        lines.extend(wrap_fold(&lab(labels, "investigation_details", "Investigation details"), &details, true, false));
    }
    strip(&lines.join("\n")).to_string()
}

/// `format_sns_fallback_reply(payload, language)`.
pub(crate) fn format_sns_fallback_reply(payload: Option<&Value>, language: &str) -> String {
    let empty = new_obj();
    let data = payload.filter(|p| p.is_object()).unwrap_or(&empty);
    let labels = ui_model::evidence_labels(language);
    let finding = obj_or_empty(data, "finding");
    let conclusion = strip(&s(data, "conclusion")).to_string();
    let title = strip(&s(&finding, "title")).to_string();
    let mut lines: Vec<String> = Vec::new();
    if !conclusion.is_empty() {
        lines.push(localize(&conclusion, labels));
    } else if !title.is_empty() {
        lines.push(localize(&title, labels));
    }
    let evidence: Vec<Value> = get_arr(data, "evidence").cloned().unwrap_or_default();
    if lower(&conclusion).starts_with("critical path") && !evidence.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        for item in evidence.iter().take(8) {
            if !item.is_object() {
                continue;
            }
            let l = strip(&s(item, "label")).to_string();
            if l.is_empty() {
                continue;
            }
            let tm = raw(item, "time");
            if tm.is_null() {
                lines.push(format!("- {l}"));
            } else {
                lines.push(format!("- {l} (jump:{})", evidence_jump_token(&tm)));
            }
        }
    }
    let steps: Vec<Value> = get_arr(data, "next_steps").cloned().unwrap_or_default();
    let step_labels: Vec<String> = steps
        .iter()
        .take(3)
        .filter(|it| it.is_object())
        .map(|it| strip(&s_or(it, &["label", "prompt"], "")).to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if !step_labels.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        for l in step_labels {
            lines.push(format!("nextstep:{{{l}}}"));
        }
    }
    if lines.is_empty() {
        let key = ui_model::normalize_response_language(language);
        let m = &spec()["sns_empty_message"];
        return m.get(&key).or_else(|| m.get("English")).and_then(Value::as_str).unwrap_or("").to_string();
    }
    lines.join("\n")
}
