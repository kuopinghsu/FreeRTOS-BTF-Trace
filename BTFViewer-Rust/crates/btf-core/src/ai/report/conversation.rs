//! The conversation as the export writes it (ai_assistant.py):
//! `format_ai_conversation_html_body`, `format_ai_conversation_text`,
//! `_tool_cards_html` and the entry helpers.
//!
//! An entry is a JSON value in the shape the Python panel keeps: an object
//! (`{"role", "text", "tools", …}`) or a two-item list (`(role, text)`, what
//! `_append` stores for a turn without extras). [`entry_value`] gives that
//! shape for a [`ui_model::Entry`](crate::ai::ui_model::Entry).
use super::markdown::{ai_message_body_html, fold_toggle_html, MdOptions};
use super::pyx::clen;
use crate::ai::evidence::evidence_fold_id;
use crate::ai::evidence::pyv::{pystr, rstrip};
use crate::ai::pyjson;
use crate::ai::tools::format_tool_action_label;
use crate::ai::truthy;
use crate::ai::ui_model::{
    analysis_status, evidence_labels, plan_query_blocks, role_label, tool_usage_from_cards, tool_usage_summary_line, Entry, ToolCard,
};
use crate::compare::export::btf_html_report_document;
use crate::compare::pyfmt::{html_escape, lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

static JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"jump:([0-9]+(?:\.[0-9]+)?)").unwrap());

/// `d.get(k) or …`: the value when it is truthy.
fn tget<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| truthy(x))
}

/// `str(d.get(k) or default)`.
fn sget(v: &Value, k: &str, default: &str) -> String {
    tget(v, k).map_or_else(|| default.to_string(), pystr)
}

/// The panel's entry for `e`: `(role, text)` for a turn without extras,
/// else the dict with its tool cards.
pub fn entry_value(e: &Entry) -> Value {
    let plain = e.tools.is_empty()
        && e.batch_id.is_empty()
        && !e.turn_complete
        && e.analysis_elapsed_s == 0.0
        && e.request_context.is_none();
    if plain {
        return json!([e.role, e.text]);
    }
    let mut m = Map::new();
    m.insert("role".into(), json!(e.role));
    m.insert("text".into(), json!(e.text));
    if !e.tools.is_empty() {
        m.insert("tools".into(), Value::Array(e.tools.iter().map(tool_value).collect()));
    }
    if !e.batch_id.is_empty() {
        m.insert("batch_id".into(), json!(e.batch_id));
    }
    if e.turn_complete {
        m.insert("turn_complete".into(), json!(true));
        m.insert("analysis_elapsed_s".into(), json!(e.analysis_elapsed_s));
    }
    Value::Object(m)
}

/// The other way round, with what [`plan_query_blocks`] looks at.
fn value_entry(v: &Value) -> Entry {
    let tools = dict_tools(ai_entry_tools(v)).into_iter().map(|t| ToolCard {
        id: sget(t, "id", ""),
        name: sget(t, "name", ""),
        arguments: t.get("arguments").cloned().unwrap_or_default(),
        error: sget(t, "error", ""),
        status: sget(t, "status", ""),
        result: sget(t, "result", ""),
    });
    Entry {
        role: ai_entry_role(v),
        text: ai_entry_text(v),
        tools: tools.collect(),
        batch_id: sget(v, "batch_id", ""),
        turn_complete: tget(v, "turn_complete").is_some(),
        analysis_elapsed_s: v.get("analysis_elapsed_s").and_then(Value::as_f64).unwrap_or(0.0),
        request_context: None,
    }
}

fn tool_value(t: &ToolCard) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(t.id));
    m.insert("name".into(), json!(t.name));
    m.insert("arguments".into(), t.arguments.clone());
    if !t.error.is_empty() {
        m.insert("error".into(), json!(t.error));
    }
    m.insert("status".into(), json!(t.status));
    if !t.result.is_empty() {
        m.insert("result".into(), json!(t.result));
    }
    Value::Object(m)
}

/// `ai_entry_role(entry)`.
pub fn ai_entry_role(entry: &Value) -> String {
    match entry {
        Value::Object(_) => sget(entry, "role", "assistant"),
        Value::Array(a) => a.first().map(pystr).unwrap_or_default(),
        Value::String(s) => s.chars().next().map(String::from).unwrap_or_default(),
        _ => String::new(),
    }
}

/// `ai_entry_text(entry)`.
pub fn ai_entry_text(entry: &Value) -> String {
    match entry {
        Value::Object(_) => tget(entry, "text").or_else(|| tget(entry, "content")).map(pystr).unwrap_or_default(),
        Value::Array(a) if a.len() > 1 && truthy(&a[1]) => pystr(&a[1]),
        _ => String::new(),
    }
}

/// `ai_entry_tools(entry)`.
pub fn ai_entry_tools(entry: &Value) -> &[Value] {
    match entry {
        Value::Object(m) => m.get("tools").and_then(Value::as_array).map_or(&[], Vec::as_slice),
        _ => &[],
    }
}

/// `ai_role_label(role, response_language)`.
pub fn ai_role_label(role: &str, response_language: &str) -> String {
    role_label(role, response_language)
}

/// `extract_jump_times(text)`: every `jump:TIME` of the text.
pub fn extract_jump_times(text: &str) -> Vec<f64> {
    JUMP_RE.captures_iter(text).filter_map(|m| m[1].parse::<f64>().ok()).collect()
}

/// `filter_entries_for_ai_report(entries)`: prose and Evidence turns only,
/// without their tool cards.
pub fn filter_entries_for_ai_report(entries: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for entry in entries {
        let has_tools = entry.is_object() && tget(entry, "tools").is_some();
        let (role, text) = match entry {
            Value::Object(_) => (sget(entry, "role", ""), ai_entry_text(entry)),
            Value::Array(a) if a.len() >= 2 => {
                let part = |x: &Value| if truthy(x) { pystr(x) } else { String::new() };
                (part(&a[0]), part(&a[1]))
            }
            _ => (String::new(), String::new()),
        };
        // A tools-only assistant bubble (no prose) is left out.
        if has_tools && strip(&text).is_empty() && role != "evidence" {
            continue;
        }
        let low = lower(&text);
        if (low.contains("export html report") || low.contains("export_report"))
            && low.contains("pending")
            && clen(strip(&text)) < 80
        {
            continue;
        }
        match entry {
            Value::Object(m) if m.contains_key("tools") => {
                let mut m = m.clone();
                m.shift_remove("tools");
                out.push(Value::Object(m));
            }
            other => out.push(other.clone()),
        }
    }
    out
}

// ---- tool cards ---------------------------------------------------------------------

fn dict_tools(tools: &[Value]) -> Vec<&Value> {
    tools.iter().filter(|t| t.is_object()).collect()
}

fn tool_args(t: &Value) -> Value {
    match t.get("arguments") {
        Some(a) if a.is_object() => a.clone(),
        _ => json!({}),
    }
}

/// `_tool_batch_summary(tools, batch_id)`.
pub(crate) fn tool_batch_summary(tools: &[Value], batch_id: &str) -> String {
    let tl = dict_tools(tools);
    let n = tl.len();
    let noun = if n == 1 { format!("{n} tool") } else { format!("{n} tools") };
    if !batch_id.is_empty() && tl.iter().any(|t| sget(t, "status", "pending") == "pending") {
        return format!("{noun} — review, then Apply");
    }
    let failed = tl.iter().filter(|t| sget(t, "status", "") == "failed").count();
    if failed > 0 {
        return format!("{noun} · {failed} failed");
    }
    if tl.iter().any(|t| sget(t, "status", "") == "skipped") {
        return format!("{noun} · skipped");
    }
    format!("{noun} · done")
}

/// `_tool_batch_resolved(tools)`.
pub(crate) fn tool_batch_resolved(tools: &[Value]) -> bool {
    let tl = dict_tools(tools);
    !tl.is_empty() && tl.iter().all(|t| sget(t, "status", "pending") != "pending")
}

/// `_tool_calls_summary(tools)`.
pub(crate) fn tool_calls_summary(tools: &[Value]) -> String {
    let tl = dict_tools(tools);
    let failed = tl.iter().filter(|t| sget(t, "status", "") == "failed").count();
    let base = format!("Tool calls · {}", tl.len());
    if failed > 0 {
        format!("{base} · {failed} failed")
    } else {
        base
    }
}

/// `_tool_params_text(args)`: `key=value, …`.
pub(crate) fn tool_params_text(args: &Value) -> String {
    fn fmt(v: &Value) -> String {
        match v {
            Value::Array(a) => format!("[{}]", a.iter().map(fmt).collect::<Vec<_>>().join(", ")),
            Value::Object(_) => pyjson::dumps(v, pyjson::Opts { compact: true, indent: None, ensure_ascii: true }),
            other => pystr(other),
        }
    }
    let Some(m) = args.as_object() else { return String::new() };
    m.iter()
        .filter(|(_, v)| !v.is_null() && v.as_str() != Some(""))
        .map(|(k, v)| format!("{k}={}", fmt(v)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn card_wrap(body: &str, light: bool) -> String {
    if light {
        format!(
            "<div class=\"ai-tool-card\" style=\"margin-top:8px;padding:8px 10px;border-left:3px solid #c9a227;background:#fff8e8;color:#6b5508;\">{body}</div>"
        )
    } else {
        format!(
            "<table width=\"100%\" cellspacing=\"0\" cellpadding=\"0\"><tr><td bgcolor=\"#2a2418\" class=\"ai-tool-card\" style=\"border-left:3px solid #c9a227;padding:8px 10px;\">{body}</td></tr></table>"
        )
    }
}

/// The fold of a card: `<details>` in the light export, a ▸/▾ toggle in the
/// (dark) chat pane.
fn card_fold(summary: &str, fold_key: &str, rows: &str, light: bool, open_folds: Option<&HashSet<String>>) -> String {
    let esc = html_escape(summary);
    if light {
        return format!("<details class=\"ai-tool-fold\"><summary>{esc}</summary>{rows}</details>");
    }
    let fold_id = evidence_fold_id(summary, fold_key);
    if open_folds.is_some_and(|o| o.contains(&fold_id)) {
        format!("{}{rows}", fold_toggle_html(&esc, &fold_id, true, true, 1))
    } else {
        fold_toggle_html(&esc, &fold_id, false, true, 1)
    }
}

/// `_tool_cards_html(tools, batch_id, light=, page=, open_folds=)`; `light`:
/// both, as an exported page has it.
pub fn tool_cards_html(tools: &[Value], batch_id: &str, light: bool, open_folds: Option<&HashSet<String>>) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let status = tools
        .iter()
        .filter(|t| t.is_object())
        .find_map(|t| tget(t, "status"))
        .map_or_else(|| "pending".to_string(), pystr);
    let (st_color, small) = if light { ("#6b7280", "x-small") } else { ("#8b98a8", "small") };
    let tool_list = dict_tools(tools);
    let detail_of = |t: &Value| -> String {
        let d = tget(t, "result").or_else(|| tget(t, "error")).map(pystr).unwrap_or_default();
        strip(&d).to_string()
    };
    let detail_row = |detail: &str| {
        format!("<p style=\"margin:2px 0 6px 1.2em;color:{st_color};font-size:{small};\">{}</p>", html_escape(detail))
    };
    let mut rows = String::new();
    for t in &tool_list {
        let args = tool_args(t);
        let label = html_escape(&format_tool_action_label(&sget(t, "name", ""), &args));
        let st_raw = sget(t, "status", &status);
        rows.push_str(&format!("<p>⚡ {label} <span style=\"color:{st_color}\">({})</span></p>", html_escape(&st_raw)));
        let params = tool_params_text(&args);
        if !params.is_empty() {
            rows.push_str(&format!(
                "<p style=\"margin:2px 0 4px 1.4em;color:{st_color};font-size:{small};\">{}</p>",
                html_escape(&params)
            ));
        }
        if st_raw == "failed" {
            let detail = detail_of(t);
            if !detail.is_empty() {
                rows.push_str(&detail_row(&detail));
            }
        }
    }

    // One action for the whole batch, outside the fold.
    let n = tool_list.len();
    let actions = if status == "pending" && !batch_id.is_empty() {
        let b = html_escape(batch_id);
        format!(
            "<p><a href=\"btfaction:apply/{b}\">Apply {n} action{}</a> · <a href=\"btfaction:skip/{b}\">Skip</a></p>",
            if n == 1 { "" } else { "s" }
        )
    } else if status == "applied" && !batch_id.is_empty() {
        format!("<p><a href=\"btfaction:undo/{}\">Undo</a></p>", html_escape(batch_id))
    } else {
        String::new()
    };

    // A finished round of tool use is one "Tool calls · N" card.
    if tool_batch_resolved(tools) {
        let summary = tool_calls_summary(tools);
        let (mut name_rows, mut fail_rows) = (String::new(), String::new());
        for t in &tool_list {
            let label = html_escape(&format_tool_action_label(&sget(t, "name", ""), &tool_args(t)));
            let failed = sget(t, "status", "") == "failed";
            let tag = if failed { format!(" <span style=\"color:{st_color}\">(failed)</span>") } else { String::new() };
            name_rows.push_str(&format!("<p>– {label}{tag}</p>"));
            let detail = detail_of(t);
            if failed && !detail.is_empty() {
                fail_rows.push_str(&detail_row(&detail));
            }
        }
        let key = if batch_id.is_empty() { summary.as_str() } else { batch_id };
        let fold = card_fold(&summary, key, &name_rows, light, open_folds);
        return card_wrap(&format!("{fold}{fail_rows}{actions}"), light);
    }

    // A batch still waiting for Apply / Skip: a lone tool is shown inline.
    if n < 2 {
        return card_wrap(&format!("{rows}{actions}"), light);
    }
    let summary = tool_batch_summary(tools, batch_id);
    let key = if batch_id.is_empty() { summary.as_str() } else { batch_id };
    let fold = card_fold(&summary, key, &rows, light, open_folds);
    card_wrap(&format!("{fold}{actions}"), light)
}

/// `_tool_transcript_lines(entry)`.
fn tool_transcript_lines(entry: &Value) -> Vec<String> {
    dict_tools(ai_entry_tools(entry))
        .into_iter()
        .map(|t| {
            let label = format_tool_action_label(&sget(t, "name", ""), &tool_args(t));
            format!("- ⚡ {label} ({})", sget(t, "status", "pending"))
        })
        .collect()
}

// ---- transcripts --------------------------------------------------------------------

/// `format_ai_conversation_text(entries, response_language)`: the plain-text
/// transcript. `saved_stamp` is Python's
/// `datetime.now().strftime("%Y-%m-%d %H:%M:%S")`.
pub fn format_ai_conversation_text(entries: &[Value], response_language: &str, saved_stamp: &str) -> String {
    let mut out: Vec<String> = vec!["BTFViewer — AI Conversation".into(), format!("Saved {saved_stamp}"), String::new()];
    for entry in entries {
        let role = ai_entry_role(entry);
        let text = ai_entry_text(entry);
        let text = strip(&text);
        out.push(format!("{}:", ai_role_label(&role, response_language)));
        if !text.is_empty() {
            out.push(text.to_string());
        }
        out.extend(tool_transcript_lines(entry));
        out.push(String::new());
    }
    format!("{}\n", rstrip(&out.join("\n")))
}

/// `format_ai_conversation_markdown(entries, response_language)`: the
/// Markdown transcript; a completed query is written as the panel shows it.
pub fn format_ai_conversation_markdown(entries: &[Value], response_language: &str, saved_stamp: &str) -> String {
    let labels = evidence_labels(response_language);
    let plan: Vec<Entry> = entries.iter().map(value_entry).collect();
    let (hidden, meta) = plan_query_blocks(&plan);
    let mut out: Vec<String> = vec!["# BTFViewer — AI Conversation".into(), String::new(), format!("_Saved {saved_stamp}_"), String::new()];
    for (i, entry) in entries.iter().enumerate() {
        if hidden.contains(&i) {
            continue;
        }
        out.extend([format!("## {}", ai_role_label(&plan[i].role, response_language)), String::new()]);
        let done = meta.get(&i);
        if let Some(m) = done {
            out.extend([analysis_status(m.elapsed_s, response_language), String::new()]);
            if !m.tools.is_empty() {
                out.push(tool_usage_summary_line(&m.tools, response_language));
                for g in tool_usage_from_cards(&m.tools).groups {
                    let failed = tget(labels, "failed_word").map_or_else(|| "failed".into(), pystr);
                    let tag = if g.failed > 0 { format!(" ({} {failed})", g.failed) } else { String::new() };
                    out.push(format!("{} ×{}{tag}", g.name, g.count));
                    if !g.brief.is_empty() {
                        out.push(g.brief);
                    }
                }
                out.push(String::new());
            }
        }
        let text = strip(&plan[i].text);
        if !text.is_empty() {
            out.extend([text.to_string(), String::new()]);
        }
        if done.is_none() {
            let tools = tool_transcript_lines(entry);
            if !tools.is_empty() {
                out.extend(tools);
                out.push(String::new());
            }
        }
    }
    format!("{}\n", rstrip(&out.join("\n")))
}

/// `format_ai_conversation_html(entries, response_language)`: the
/// transcript as a page of its own.
pub fn format_ai_conversation_html(entries: &[Value], response_language: &str, font_family: &str, saved_stamp: &str) -> String {
    let turns = format_ai_conversation_html_body(entries, response_language, font_family);
    let body = format!("<section class=\"report-card\">\n<h2>Conversation</h2>\n{turns}\n</section>");
    btf_html_report_document("AI Conversation", &body, &format!("Saved {saved_stamp}"), "", "BTFViewer — AI Conversation", "")
}

/// `format_ai_conversation_html_body(entries, response_language)`: the
/// turns' markup without the document around them. `font_family` is
/// `ai_mermaid._svg_sans_family()`, named in the diagrams' SVG.
pub fn format_ai_conversation_html_body(entries: &[Value], response_language: &str, font_family: &str) -> String {
    let o = MdOptions::export(font_family);
    let labels = evidence_labels(response_language);
    let toggle = |key: &str, fallback: &str| tget(labels, key).map_or_else(|| fallback.to_string(), pystr);
    let mut parts: Vec<String> = Vec::new();
    let mut has_evidence = false;
    for entry in entries {
        let role = ai_entry_role(entry);
        let text = ai_entry_text(entry);
        let cls = match role.as_str() {
            "user" => "user",
            "evidence" => "evidence",
            _ => "assistant",
        };
        let body = if strip(&text).is_empty() { String::new() } else { ai_message_body_html(&role, &text, &o) };
        let cards = tool_cards_html(ai_entry_tools(entry), "", true, None);
        let label = html_escape(&ai_role_label(&role, response_language));
        if role == "evidence" {
            has_evidence = true;
            let expand = toggle("expand_all", "Expand all");
            let collapse = toggle("collapse_all", "Collapse all");
            parts.push(format!(
                "<section class=\"msg {cls} ai-ev-panel\"><h3>{label} · <button type=\"button\" class=\"ai-ev-panel-toggle\" data-open=\"0\" data-expand=\"{e}\" data-collapse=\"{c}\">{e}</button></h3><div class=\"body\">{body}{cards}</div></section>",
                e = html_escape(&expand),
                c = html_escape(&collapse),
            ));
            continue;
        }
        parts.push(format!("<section class=\"msg {cls}\"><h3>{label}</h3><div class=\"body\">{body}{cards}</div></section>"));
    }
    let out = parts.join("\n");
    if has_evidence {
        format!("{out}\n{}", include_str!("assets/evidence_panel_export_script.html"))
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries() {
        assert_eq!(ai_entry_role(&json!(["user", "hi"])), "user");
        assert_eq!(ai_entry_role(&json!({"text": "x"})), "assistant");
        assert_eq!(ai_entry_text(&json!({"content": "c"})), "c");
        assert_eq!(ai_entry_text(&json!(["user"])), "");
        assert_eq!(extract_jump_times("jump:1 jump:2.50 jump:x"), vec![1.0, 2.5]);
        let e = Entry::new("user", "hi");
        assert_eq!(entry_value(&e), json!(["user", "hi"]));
    }

    #[test]
    fn report_entries_lose_their_tools() {
        let entries = vec![
            json!(["user", "q"]),
            json!({"role": "assistant", "text": "", "tools": [{"name": "set_cursors"}]}),
            json!({"role": "assistant", "text": "answer", "tools": [{"name": "set_cursors"}]}),
            json!({"role": "assistant", "text": "export_report pending"}),
        ];
        assert_eq!(filter_entries_for_ai_report(&entries), vec![json!(["user", "q"]), json!({"role": "assistant", "text": "answer"})]);
    }

    #[test]
    fn summaries() {
        let tools = vec![json!({"name": "a", "status": "applied"}), json!({"name": "b", "status": "failed"}), json!("junk")];
        assert_eq!(tool_calls_summary(&tools), "Tool calls · 2 · 1 failed");
        assert_eq!(tool_batch_summary(&tools, "b1"), "2 tools · 1 failed");
        assert!(tool_batch_resolved(&tools));
        assert_eq!(tool_params_text(&json!({"a": 1, "b": "", "c": null, "d": [1.5, "x", null], "e": {"k": "é"}, "f": true})),
                   "a=1, d=[1.5, x, None], e={\"k\":\"\\u00e9\"}, f=True");
    }

    #[test]
    fn transcript() {
        let entries = vec![json!(["user", " q "]), json!({"role": "evidence", "text": "ev"})];
        assert_eq!(format_ai_conversation_text(&entries, "English", "2026-01-02 03:04:05"),
                   "BTFViewer — AI Conversation\nSaved 2026-01-02 03:04:05\n\nYour prompt:\nq\n\nEvidence & Validation:\nev\n");
    }

    #[test]
    fn markdown_of_a_completed_query() {
        let mut q = Entry::new("user", "why?");
        (q.turn_complete, q.analysis_elapsed_s) = (true, 28.3);
        let card = ToolCard { name: "get_trace_overview".into(), status: "applied".into(), arguments: json!({}), ..Default::default() };
        let look = Entry { tools: vec![card], ..Entry::new("assistant", "Let me look.") };
        let entries: Vec<Value> = [q, look, Entry::new("assistant", "Because.")].iter().map(entry_value).collect();
        let md = format_ai_conversation_markdown(&entries, "English", "2026-01-02 03:04:05");
        assert!(md.starts_with("# BTFViewer — AI Conversation\n\n_Saved 2026-01-02 03:04:05_\n\n## Your prompt\n\nwhy?\n\n## AI Assistant\n\nAnalysis completed · 28.3 s\n\nTool Usage · 1 calls / 1 tools\nget_trace_overview ×1\n"), "{md}");
        assert!(md.ends_with("\n\nBecause.\n") && !md.contains("Let me look"), "{md}");
    }
}
