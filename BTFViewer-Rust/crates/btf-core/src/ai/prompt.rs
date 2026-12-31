//! Request assembly: system prompt, user turn, findings / history compaction and
//! the context-mode tool filter (`build_ai_system_prompt`, `build_ai_user_message`,
//! `_build_chat_messages`, `compact_*`, `tool_names_for_context_mode`).
use crate::names::NumOrd;
use super::pyjson::{self, py_str};
use super::{get_str, prompt_text, spec, spec_list, truthy};
use crate::compare::pyfmt::{lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

pub const MODE_COMPACT: &str = "compact";
pub const MODE_BALANCED: &str = "balanced";
pub const MODE_FULL: &str = "full";

/// `normalize_ai_context_mode`.
pub fn normalize_context_mode(value: &str) -> &'static str {
    known_context_mode(value).unwrap_or(MODE_BALANCED)
}

/// `_known_ai_context_mode`: the mode of this name.
pub fn known_context_mode(value: &str) -> Option<&'static str> {
    let raw = lower(strip(value)).replace(['-', '_'], " ");
    match raw.as_str() {
        "compact" | "reduced" | "reduce" | "low" => Some(MODE_COMPACT),
        "balanced" | "balance" | "medium" | "default balanced" => Some(MODE_BALANCED),
        "full" | "full evidence" | "fullevidence" | "complete" | "max" => Some(MODE_FULL),
        _ => None,
    }
}

/// `ai_context_mode_label`.
pub fn context_mode_label(mode: &str) -> &'static str {
    super::spec_map_str("context_mode_labels", normalize_context_mode(mode)).unwrap_or("Balanced")
}

/// `ai_context_limits`.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub findings: Option<usize>,
    pub tool_rows: usize,
    pub history_user_turns: usize,
    pub max_tokens: Option<u32>,
    pub what_if: usize,
}

pub fn context_limits(mode: &str) -> Limits {
    match normalize_context_mode(mode) {
        MODE_COMPACT => Limits { findings: Some(3), tool_rows: 10, history_user_turns: 2, max_tokens: Some(500), what_if: 3 },
        MODE_FULL => Limits { findings: None, tool_rows: 40, history_user_turns: 20, max_tokens: None, what_if: 12 },
        _ => Limits { findings: Some(12), tool_rows: 20, history_user_turns: 6, max_tokens: None, what_if: 5 },
    }
}

fn lang_or_english(language: &str) -> String {
    let l = strip(language);
    if l.is_empty() { "English".into() } else { l.to_string() }
}

fn is_trad_chinese(lang: &str, low: &str) -> bool {
    low.contains("traditional chinese") || lang.contains("繁體") || lang.contains("繁体")
}
fn is_simp_chinese(lang: &str, low: &str) -> bool {
    low.contains("simplified chinese") || lang.contains("简体") || lang.contains("簡體")
}
fn is_korean(lang: &str, low: &str) -> bool {
    lang.contains("한국") || low.contains("korean")
}

/// `ai_language_prompt`.
pub fn language_prompt(language: &str) -> String {
    let lang = lang_or_english(language);
    let mut text = prompt_text("language_template").replace("{language}", &lang).trim_end().to_string();
    let low = lower(&lang);
    if is_trad_chinese(&lang, &low) {
        text = format!("{text}\n{}", prompt_text("language_traditional_chinese").trim_end());
    } else if is_simp_chinese(&lang, &low) {
        text = format!("{text}\n{}", prompt_text("language_simplified_chinese").trim_end());
    } else if is_korean(&lang, &low) {
        text = format!("{text}\n{}", prompt_text("language_korean").trim_end());
    } else if low != "english" {
        text = format!(
            "{text}\nDo not answer in English unless the user explicitly asks for English. \
             All headings, bullets, and explanations must be in {lang}."
        );
    }
    text
}

/// `ai_language_reminder`.
pub fn language_reminder(language: &str) -> String {
    let lang = lang_or_english(language);
    let low = lower(&lang);
    if low == "english" {
        return String::new();
    }
    let marker = prompt_text("language_reminder_marker");
    let keep = "Keep task/core names, jump:TIME, range:LO/HI, tool names, and UI labels unchanged.";
    if is_trad_chinese(&lang, &low) {
        return format!(
            "{marker}: Traditional Chinese (繁體中文) / 台灣用語. Write all user-facing prose and section \
             headings in 繁體中文. Do not answer in English or Simplified Chinese. {keep}"
        );
    }
    if is_simp_chinese(&lang, &low) {
        return format!(
            "{marker}: Simplified Chinese (简体中文). Write all user-facing prose and section headings in \
             简体中文. Do not answer in English or Traditional Chinese. {keep}"
        );
    }
    if is_korean(&lang, &low) {
        return format!(
            "{marker}: Korean (한국어). Write all user-facing prose and section headings in 한국어. \
             Do not answer in English or Chinese. {keep}"
        );
    }
    format!(
        "{marker}: {lang}. Write all user-facing prose and section headings in {lang}. \
         Do not answer in English unless the user explicitly asks for English. {keep}"
    )
}

/// `with_ai_language_reminder`.
pub fn with_language_reminder(text: &str, language: &str) -> String {
    let body = strip(text).to_string();
    let rem = language_reminder(language);
    if rem.is_empty() {
        return body;
    }
    if body.is_empty() {
        return rem;
    }
    if body.contains(&rem) {
        return body;
    }
    format!("{body}\n\n{rem}")
}

/// `build_ai_system_prompt`.
pub fn system_prompt(language: &str, context_mode: &str) -> String {
    let mode = normalize_context_mode(context_mode);
    let ctx = spec()["prompts"]["context"].get(mode).and_then(Value::as_str).unwrap_or("");
    let parts = [prompt_text("core").to_string(), prompt_text("tool").to_string(), ctx.to_string(), language_prompt(language)];
    parts
        .iter()
        .filter(|p| !strip(p).is_empty())
        .map(|p| p.trim_end())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// `format_jump_time_token`.
pub fn format_jump_time_token(v: f64) -> String {
    if !v.is_finite() {
        return pyjson::float_repr(v);
    }
    if v.fract() == 0.0 && v.abs() < 9.0e18 {
        return format!("{}", v as i64);
    }
    pyjson::float_repr(v)
}

/// `placed_cursor_times`.
pub fn placed_cursor_times(cursors: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = cursors.to_vec();
    out.sort_by(|a, b| a.num_cmp(b));
    out
}

/// `compose_ask_event_prompt`: the question about one segment of the timeline.
pub fn ask_event(task: &str, core: &str, time: i64, start: i64, stop: i64) -> String {
    let or = |s: &str, d: &str| if s.trim().is_empty() { d.to_string() } else { s.trim().to_string() };
    super::prompt_text("ask_event")
        .replace("{task}", &or(task, "the selected task"))
        .replace("{core}", &or(core, "its core"))
        .replace("{time}", &time.to_string())
        .replace("{start}", &start.to_string())
        .replace("{stop}", &stop.to_string())
}

/// `cursor_region_bounds`.
pub fn cursor_region_bounds(cursors: &[f64]) -> Option<(f64, f64)> {
    let p = placed_cursor_times(cursors);
    if p.len() < 2 {
        return None;
    }
    let (lo, hi) = (p[0], p[p.len() - 1]);
    if hi <= lo { None } else { Some((lo, hi)) }
}

/// `append_explain_region_bounds`.
pub fn append_explain_region_bounds(prompt: &str, cursors: &[f64]) -> String {
    let Some((lo, hi)) = cursor_region_bounds(cursors) else {
        return prompt.to_string();
    };
    let extra = format!(
        "Cursor region window: jump:{} … jump:{}. ONLY cite jump:TIME evidence inside this window. \
         If tools return no in-window events, say the region has no matching evidence — do not invent \
         timestamps or task names.",
        format_jump_time_token(lo),
        format_jump_time_token(hi)
    );
    let base = prompt.trim_end();
    if base.is_empty() { extra } else { format!("{base}\n\n{extra}") }
}

/// The normalized AI context (`normalize_ai_context`) the panel builds from.
#[derive(Clone, Debug, Default)]
pub struct AiContext {
    pub findings_text: String,
    pub findings: Vec<Value>,
    pub span: String,
    /// `None` when no trace is loaded (Python sends `""`).
    pub cores: Option<i64>,
    pub scope: String,
    pub metrics: Option<Value>,
    pub cursors: Vec<f64>,
    pub filters: Vec<String>,
    pub trace_time_unit: String,
    pub selection: Option<String>,
    pub selected_finding: String,
    pub workflow_stage: String,
    /// Display names of all tasks (Compare: of both traces), to redact them.
    pub tasks: Vec<String>,
}

/// `build_ai_runtime_metadata`.
pub fn runtime_metadata(
    trace_time_unit: &str,
    cursors: &[f64],
    cores: Option<i64>,
    scope: &str,
    context_mode: &str,
    reply_language: &str,
) -> Map<String, Value> {
    let mut meta = Map::new();
    let unit = strip(trace_time_unit);
    if !unit.is_empty() {
        meta.insert("trace_time_unit".into(), json!(unit));
    }
    if let Some((lo, hi)) = cursor_region_bounds(cursors) {
        meta.insert("active_scope".into(), json!({"kind": "cursor", "start": lo, "end": hi}));
    } else if !strip(scope).is_empty() {
        meta.insert("active_scope".into(), json!({"kind": "full", "start": null, "end": null}));
    }
    if let Some(n) = cores {
        meta.insert("smp_enabled".into(), json!(n > 1));
    }
    if !strip(context_mode).is_empty() {
        meta.insert("context_mode".into(), json!(normalize_context_mode(context_mode)));
    }
    let lang = strip(reply_language);
    if !lang.is_empty() {
        meta.insert("reply_language".into(), json!(lang));
    }
    let pages: Vec<Value> = spec_list("available_statistics_pages")
        .into_iter()
        .map(strip)
        .filter(|p| !p.is_empty())
        .map(|p| json!(p))
        .collect();
    if !pages.is_empty() {
        meta.insert("available_statistics_pages".into(), Value::Array(pages));
    }
    meta
}

/// `build_ai_user_message`.
#[allow(clippy::too_many_arguments)]
pub fn user_message(
    query: &str,
    findings_text: &str,
    metrics: Option<&Value>,
    span: &str,
    cores: Option<i64>,
    scope: &str,
    cursors: &[f64],
    trace_time_unit: &str,
    context_mode: &str,
    reply_language: &str,
) -> String {
    let mut parts: Vec<String> = vec!["### System Trace Context".into()];
    if !span.is_empty() {
        parts.push(format!("- Trace Span: {span}"));
    }
    if let Some(c) = cores {
        parts.push(format!("- Cores: {c}"));
    }
    if !scope.is_empty() {
        parts.push(format!("- Statistics scope: {scope}"));
    }
    let placed = placed_cursor_times(cursors);
    if !placed.is_empty() {
        let labels: Vec<String> = placed
            .iter()
            .enumerate()
            .map(|(i, t)| format!("C{}=jump:{}", i + 1, format_jump_time_token(*t)))
            .collect();
        parts.push(format!("- Timeline cursors: {}", labels.join(", ")));
        if let Some((lo, hi)) = cursor_region_bounds(&placed) {
            parts.push(format!(
                "- Cursor region window: jump:{} … jump:{} (only cite jump:TIME evidence inside this window \
                 when explaining the region)",
                format_jump_time_token(lo),
                format_jump_time_token(hi)
            ));
        }
    }
    let meta = runtime_metadata(trace_time_unit, cursors, cores, scope, context_mode, reply_language);
    if !meta.is_empty() {
        parts.push(format!("- Runtime metadata: {}", pyjson::compact(&Value::Object(meta))));
    }
    parts.push(String::new());
    parts.push("### Analysis Findings".into());
    let ft = if findings_text.is_empty() { "No findings for the current scope." } else { findings_text };
    parts.push(ft.trim_end().to_string());
    parts.push(String::new());
    if let Some(m) = metrics.filter(|m| truthy(m)) {
        parts.push("### Extracted Relevant Metrics".into());
        parts.push(pyjson::dumps(m, pyjson::Opts::INDENT2_UTF8));
        parts.push(String::new());
    }
    parts.push("### User Question".into());
    parts.push(strip(query).to_string());
    let rem = with_language_reminder("", reply_language);
    if !rem.is_empty() {
        parts.push(String::new());
        parts.push(rem);
    }
    parts.join("\n")
}

static FINDING_ITEM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^(\d+)\. \[([A-Z]+)\]").unwrap());
static FINDING_HEAD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+\. \[[A-Z]+\](?: id=\S+)?\s*(.*)$").unwrap());
static FINDING_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bid=(\S+)").unwrap());
static TIMED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bjump:\s*\S+").unwrap());

fn sev_rank(sev: &str) -> u8 {
    match sev {
        "error" | "critical" => 0,
        "warning" => 1,
        "info" => 2,
        _ => 3,
    }
}

/// `focus_titles_from_summary`.
pub fn focus_titles_from_summary(summary: &str) -> Vec<String> {
    let mut out = vec![];
    for line in py_splitlines(summary) {
        let raw = strip(line);
        if lower(raw).starts_with("focus:") {
            let title = strip(raw.split_once(':').map(|x| x.1).unwrap_or(""));
            if !title.is_empty() {
                out.push(title.to_string());
            }
        }
    }
    out
}

/// Python `str.splitlines()` for the line breaks the app produces.
pub fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let b: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < b.len() {
        let (pos, c) = b[i];
        let is_break = matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if is_break {
            out.push(&s[start..pos]);
            let mut next = pos + c.len_utf8();
            if c == '\r' && i + 1 < b.len() && b[i + 1].1 == '\n' {
                next += 1;
                i += 1;
            }
            start = next;
        }
        i += 1;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn text_has_timed_evidence(text: &str) -> bool {
    TIMED_RE.is_match(text)
}

fn finding_dict_has_timed_evidence(f: &Value) -> bool {
    if !f.is_object() {
        return false;
    }
    if text_has_timed_evidence(&get_str(f, "text")) {
        return true;
    }
    f.get("evidence").and_then(Value::as_array).map_or(false, |evs| {
        evs.iter().any(|ev| {
            ev.is_object()
                && ev.get("time").map_or(false, |t| !t.is_null() && !strip(&py_str(t)).is_empty())
        })
    })
}

/// `compact_findings_text`.
pub fn compact_findings_text(text: &str, mode: &str, findings: &[Value], exclude_titles: &[String]) -> String {
    let cap = context_limits(mode).findings;
    let raw = text.trim_end();
    let exclude: Vec<String> = exclude_titles.iter().map(|x| lower(strip(x))).filter(|x| !x.is_empty()).collect();
    let Some(cap) = cap else { return raw.to_string() };
    if raw.is_empty() {
        return raw.to_string();
    }
    // _finding_blocks
    let ms: Vec<regex::Captures> = FINDING_ITEM_RE.captures_iter(raw).collect();
    if !ms.is_empty() {
        let header = raw[..ms[0].get(0).unwrap().start()].trim_end().to_string();
        let mut items: Vec<(String, String)> = vec![];
        for (i, m) in ms.iter().enumerate() {
            let st = m.get(0).unwrap().start();
            let end = if i + 1 < ms.len() { ms[i + 1].get(0).unwrap().start() } else { raw.len() };
            items.push((lower(&m[2]), raw[st..end].trim_end().to_string()));
        }
        if !exclude.is_empty() {
            let filtered: Vec<(String, String)> = items
                .iter()
                .filter(|(_, block)| {
                    let head = block.lines().next().unwrap_or("");
                    let title = FINDING_HEAD_RE
                        .captures(head)
                        .map(|c| strip(&c[1]).to_string())
                        .unwrap_or_else(|| head.to_string());
                    let fid = FINDING_ID_RE.captures(head).map(|c| c[1].to_string()).unwrap_or_default();
                    let hit = exclude.contains(&lower(&title)) || (!fid.is_empty() && exclude.contains(&lower(&fid)));
                    !(hit && !text_has_timed_evidence(block))
                })
                .cloned()
                .collect();
            if !filtered.is_empty() {
                items = filtered;
            }
        }
        let mut ranked: Vec<(usize, &(String, String))> = items.iter().enumerate().collect();
        ranked.sort_by_key(|(i, it)| (sev_rank(&it.0), *i));
        let kept: Vec<&str> = ranked.iter().take(cap).map(|(_, it)| it.1.as_str()).collect();
        let omitted = items.len().saturating_sub(kept.len());
        let mut lines: Vec<String> = vec![];
        if !header.is_empty() {
            lines.push(header);
            lines.push(String::new());
        }
        lines.extend(kept.iter().map(|s| s.to_string()));
        if omitted > 0 {
            lines.push(String::new());
            lines.push(format!(
                "{omitted} more finding(s) omitted ({}). Ask for Full evidence or a specific finding id if needed.",
                context_mode_label(mode)
            ));
        }
        return format!("{}\n", lines.join("\n").trim_end());
    }
    if !findings.is_empty() {
        let mut ranked: Vec<(u8, usize, &Value)> = vec![];
        for (i, f) in findings.iter().enumerate() {
            if !f.is_object() {
                continue;
            }
            let title = strip(&get_str(f, "title")).to_string();
            let fid = strip(&get_str(f, "id")).to_string();
            let hit = !exclude.is_empty()
                && (exclude.contains(&lower(&title)) || (!fid.is_empty() && exclude.contains(&lower(&fid))));
            if hit && !finding_dict_has_timed_evidence(f) {
                continue;
            }
            let sev = {
                let s = get_str(f, "severity");
                lower(if s.is_empty() { "info" } else { &s })
            };
            ranked.push((sev_rank(&sev), i, f));
        }
        ranked.sort_by_key(|r| (r.0, r.1));
        let kept: Vec<&Value> = ranked.iter().take(cap).map(|r| r.2).collect();
        let omitted = ranked.len().saturating_sub(kept.len());
        let mut lines: Vec<String> = vec!["Analysis Findings".into(), String::new()];
        for (i, f) in kept.iter().enumerate() {
            let sev = {
                let s = get_str(f, "severity");
                crate::compare::pyfmt::upper(if s.is_empty() { "info" } else { &s })
            };
            let fid = strip(&get_str(f, "id")).to_string();
            let id_bit = if fid.is_empty() { String::new() } else { format!(" id={fid}") };
            let title = get_str(f, "title");
            lines.push(format!("{}. [{sev}]{id_bit} {}", i + 1, if title.is_empty() { "Finding" } else { &title }));
            lines.push(format!("   {}", get_str(f, "text")));
            if let Some(evs) = f.get("evidence").and_then(Value::as_array) {
                for ev in evs {
                    if ev.is_object() && ev.get("time").map_or(false, |t| !t.is_null()) {
                        let label = get_str(ev, "label");
                        lines.push(format!(
                            "   evidence: {} jump:{}",
                            if label.is_empty() { "event" } else { &label },
                            py_str(&ev["time"])
                        ));
                    } else if truthy(ev) {
                        lines.push(format!("   evidence: {}", py_str(ev)));
                    }
                }
            }
            lines.push(String::new());
        }
        if omitted > 0 {
            lines.push(format!("{omitted} more finding(s) omitted ({}).", context_mode_label(mode)));
        }
        return format!("{}\n", lines.join("\n").trim_end());
    }
    let n = raw.chars().count();
    let m = normalize_context_mode(mode);
    if n > 8000 && m == MODE_COMPACT {
        let cut: String = raw.chars().take(8000).collect();
        return format!("{}\n… (truncated for Compact context)\n", cut.trim_end());
    }
    if n > 20000 && m == MODE_BALANCED {
        let cut: String = raw.chars().take(20000).collect();
        return format!("{}\n… (truncated for Balanced context)\n", cut.trim_end());
    }
    if raw.ends_with('\n') { raw.to_string() } else { format!("{raw}\n") }
}

fn row_keys() -> Vec<&'static str> {
    spec_list("context_tool_row_keys")
}

fn truncate_tool_lists(obj: &Value, row_cap: usize, what_if_cap: usize) -> Value {
    match obj {
        Value::Array(a) => {
            if a.len() > row_cap {
                Value::Array(a[..row_cap].to_vec())
            } else {
                Value::Array(a.iter().map(|v| truncate_tool_lists(v, row_cap, what_if_cap)).collect())
            }
        }
        Value::Object(m) => {
            let keys = row_keys();
            let mut out = Map::new();
            for (k, v) in m {
                let list = v.as_array();
                if (k == "experiments" || k == "candidates") && list.is_some() {
                    let a = list.unwrap();
                    let cap = row_cap.min(what_if_cap);
                    if a.len() > cap {
                        out.insert(k.clone(), Value::Array(a[..cap].iter().map(|v| truncate_tool_lists(v, row_cap, what_if_cap)).collect()));
                        out.entry("truncated").or_insert(json!(true));
                        let prev = out.get("omitted").map(py_int).unwrap_or(0);
                        out.insert("omitted".into(), json!(prev.max((a.len() - cap) as i64)));
                    } else {
                        out.insert(k.clone(), Value::Array(a.iter().map(|v| truncate_tool_lists(v, row_cap, what_if_cap)).collect()));
                    }
                } else if keys.contains(&k.as_str()) && list.is_some() {
                    let a = list.unwrap();
                    if a.len() > row_cap {
                        out.insert(k.clone(), Value::Array(a[..row_cap].iter().map(|v| truncate_tool_lists(v, row_cap, what_if_cap)).collect()));
                        out.entry("truncated").or_insert(json!(true));
                        let prev = out.get("omitted").map(py_int).unwrap_or(0);
                        out.insert("omitted".into(), json!(prev.max((a.len() - row_cap) as i64)));
                    } else {
                        out.insert(k.clone(), Value::Array(a.iter().map(|v| truncate_tool_lists(v, row_cap, what_if_cap)).collect()));
                    }
                } else {
                    out.insert(k.clone(), truncate_tool_lists(v, row_cap, what_if_cap));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// `int(x or 0)` for a JSON value.
fn py_int(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Value::Bool(b) => *b as i64,
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn strip_excluded_finding_titles(payload: &Value, exclude: &[String]) -> Value {
    match payload {
        Value::Array(a) => {
            let mut out = vec![];
            for item in a {
                if item.is_object() {
                    let title = lower(strip(&get_str(item, "title")));
                    let fid = lower(strip(&get_str(item, "id")));
                    let hit = exclude.contains(&title) || (!fid.is_empty() && exclude.contains(&fid));
                    if hit && !finding_dict_has_timed_evidence(item) {
                        continue;
                    }
                }
                out.push(strip_excluded_finding_titles(item, exclude));
            }
            Value::Array(out)
        }
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, v)| (k.clone(), strip_excluded_finding_titles(v, exclude))).collect())
        }
        other => other.clone(),
    }
}

/// `compact_tool_result_payload` for a tool message's content.
pub fn compact_tool_result_payload(result: &Value, mode: &str, exclude_titles: &[String]) -> Value {
    let lim = context_limits(mode);
    let row_cap = if lim.tool_rows == 0 { 40 } else { lim.tool_rows };
    let what_if_cap = if lim.what_if == 0 { 12 } else { lim.what_if };
    let mut payload = result.clone();
    let mut parsed_json = false;
    if let Value::String(s) = result {
        let t = strip(s);
        if t.starts_with('{') || t.starts_with('[') {
            if let Ok(v) = serde_json::from_str::<Value>(t) {
                payload = v;
                parsed_json = true;
            }
        }
    }
    if !payload.is_object() && !payload.is_array() {
        return result.clone();
    }
    let exclude: Vec<String> = exclude_titles.iter().map(|x| lower(strip(x))).filter(|x| !x.is_empty()).collect();
    if !exclude.is_empty() {
        payload = strip_excluded_finding_titles(&payload, &exclude);
    }
    let mut compacted = truncate_tool_lists(&payload, row_cap, what_if_cap);
    if let Value::Object(m) = &mut compacted {
        if m.get("omitted").map_or(false, truthy) {
            let msg = get_str(&Value::Object(m.clone()), "message").trim_end().to_string();
            let extra = format!("{} more row(s) omitted ({}).", py_str(&m["omitted"]), context_mode_label(mode));
            let new = if msg.is_empty() { extra } else { strip(&format!("{msg} {extra}")).to_string() };
            m.insert("message".into(), json!(new));
        }
    }
    if parsed_json {
        return Value::String(pyjson::compact(&compacted));
    }
    compacted
}

/// `compact_chat_history`.
pub fn compact_chat_history(messages: &[Value], mode: &str, investigation_summary: &str) -> Vec<Value> {
    let keep_turns = context_limits(mode).history_user_turns.max(1);
    let mut system: Vec<Value> = vec![];
    let mut rest: Vec<Value> = vec![];
    for m in messages.iter().filter(|m| m.is_object()) {
        if get_str(m, "role") == "system" && rest.is_empty() {
            system.push(m.clone());
        } else {
            rest.push(m.clone());
        }
    }
    // Messages of the viewer itself are no turn. A question may end with the
    // language reminder, so only the start of the message counts.
    let own = ["language_reminder_marker", "tool_round_limit", "empty_reply_nudge"].map(prompt_text);
    let user_idxs: Vec<usize> = rest
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            let content = get_str(m, "content");
            get_str(m, "role") == "user" && !own.iter().any(|o| strip(&content).starts_with(o))
        })
        .map(|(i, _)| i)
        .collect();
    let mut omitted = 0;
    if user_idxs.len() > keep_turns {
        omitted = user_idxs.len() - keep_turns;
        rest = rest.split_off(user_idxs[user_idxs.len() - keep_turns]);
    }
    let mut extra: Vec<Value> = vec![];
    if omitted > 0 {
        let summary = strip(investigation_summary);
        if !summary.is_empty() {
            extra.push(json!({"role": "user", "content": format!("### Investigation summary\n{summary}")}));
        } else {
            extra.push(json!({"role": "user", "content": format!(
                "[{omitted} earlier turn(s) omitted for {} context.]", context_mode_label(mode))}));
        }
        extra.push(json!({"role": "assistant", "content": "Understood. Continue from the recent turns."}));
    }
    let exclude = focus_titles_from_summary(investigation_summary);
    let compacted: Vec<Value> = rest
        .into_iter()
        .map(|mut m| {
            if get_str(&m, "role") == "tool" {
                let c = m.get("content").cloned().unwrap_or(Value::Null);
                m["content"] = compact_tool_result_payload(&c, mode, &exclude);
            }
            m
        })
        .collect();
    system.into_iter().chain(extra).chain(compacted).collect()
}

/// `_build_chat_messages`.
pub fn build_chat_messages(
    query: &str,
    ctx: &AiContext,
    response_language: &str,
    history: &[Value],
    context_mode: &str,
    investigation_summary: &str,
) -> Vec<Value> {
    let mode = normalize_context_mode(context_mode);
    let mut messages = vec![json!({"role": "system", "content": system_prompt(response_language, mode)})];
    for m in history {
        if !m.is_object() || get_str(m, "role") == "system" {
            continue;
        }
        messages.push(m.clone());
    }
    let exclude = focus_titles_from_summary(investigation_summary);
    let content = user_message(
        query,
        &compact_findings_text(&ctx.findings_text, mode, &ctx.findings, &exclude),
        ctx.metrics.as_ref(),
        &ctx.span,
        ctx.cores,
        &ctx.scope,
        &ctx.cursors,
        &ctx.trace_time_unit,
        mode,
        response_language,
    );
    messages.push(json!({"role": "user", "content": content}));
    compact_chat_history(&messages, mode, investigation_summary)
}

/// `tool_names_for_context_mode`.
pub fn tool_names_for_context_mode(mode: &str, stage: &str) -> Vec<String> {
    let key = normalize_context_mode(mode);
    let sp = spec();
    let stage_tools = |s: &str| -> Vec<&'static str> {
        sp["stage_tools"].get(s).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
    };
    let on_request = |s: &str| -> Vec<&'static str> {
        sp["on_request_tools"].get(s).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
    };
    let mut names: Vec<String> = vec![];
    let mut add = |seq: Vec<&str>| {
        for n in seq {
            let n = strip(n);
            if !n.is_empty() && !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
        }
    };
    let mut sid = lower(strip(stage));
    if sid.is_empty() || sid == "idle" || sid == "start" {
        sid = "triage".into();
    }
    let stage_names = |s: &str| -> Vec<&'static str> {
        let s = if s.is_empty() || s == "idle" || s == "start" { "triage" } else { s };
        let v = stage_tools(s);
        if v.is_empty() && sp["stage_tools"].get(s).is_none() { stage_tools("triage") } else { v }
    };
    let hidden = spec_list("model_hidden_tools");
    let guided = spec_list("guided_stages");
    if key == MODE_FULL {
        for core in ["triage", "scope", "investigate", "verify", "compare"] {
            add(stage_tools(core));
        }
        add(spec_list("always_tools"));
        add(spec_list("balanced_extra_tools"));
        add(spec_list("full_extra_tools"));
        if sid == "experiment" {
            add(on_request("experiment"));
        }
        if sid == "report" {
            add(stage_tools("report"));
            add(on_request("export"));
        }
        if sid == "verify" || sid == "report" {
            add(on_request("memory"));
        }
        return names.into_iter().filter(|n| !hidden.contains(&n.as_str())).collect();
    }
    add(stage_names(&sid));
    add(spec_list("always_tools"));
    if key == MODE_BALANCED {
        if let Some(idx) = guided.iter().position(|g| *g == sid) {
            if idx > 0 {
                add(stage_names(guided[idx - 1]));
            }
            if idx + 1 < guided.len() {
                add(stage_names(guided[idx + 1]));
            }
        }
        add(spec_list("balanced_extra_tools"));
        if sid == "report" {
            add(stage_tools("report"));
        } else if let Some(idx) = guided.iter().position(|g| *g == sid) {
            for j in [idx as i64 - 1, idx as i64 + 1] {
                if j >= 0 && (j as usize) < guided.len() && guided[j as usize] == "report" {
                    add(stage_tools("report"));
                    break;
                }
            }
        }
    }
    names.into_iter().filter(|n| !hidden.contains(&n.as_str())).collect()
}

/// `ai_viewer_tools_for_mode`: the `tools` array sent with a request.
pub fn tools_for_mode(mode: &str, stage: &str) -> Vec<Value> {
    let want = tool_names_for_context_mode(mode, stage);
    spec()["tool_catalog"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|t| {
                    let n = t["function"]["name"].as_str().unwrap_or("");
                    want.iter().any(|w| w == strip(n))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// `ai_case.VALIDATE_EXPERIMENT_PROMPT`.
pub const VALIDATE_EXPERIMENT_PROMPT: &str = "Did this before/after capture validate the experiment? \
Call validate_experiment. Omit actual — the host fills percents from \
the last Trace Compare (Limit to C1–Cn honored when each tab has 2+ cursors). \
If expected deltas \
are known from what_if or optimize_experiment, pass them as expected; \
otherwise omit expected. Then report VALIDATED, PARTIALLY VALIDATED, \
or DISPROVED with supporting evidence and one next check.";

/// `compare_section_prompt(base, section)`: focus the Trace Compare template
/// on one section (empty / "Summary" keeps the full sweep).
pub fn compare_section_prompt(base: &str, section: &str) -> String {
    let sec = crate::compare::pyfmt::strip(section);
    if sec.is_empty() || crate::compare::pyfmt::lower(sec) == "summary" {
        return base.to_string();
    }
    format!(
        "{base}\n\nScope override: analyse ONLY the \"{sec}\" section of the \
comparison. Report every Trace A vs B delta in {sec}, classify each \
as Regression, Improvement, or Neutral, and give the likely cause \
with confidence and a jump:TIME when available. Reference another \
section only when it directly explains a {sec} delta; do not sweep \
the other sections."
    )
}

/// `MainWindow._ai_build_compare_context(idx_a, idx_b, section)`: the Trace
/// Compare tables as CSV (cursor scope on: `ra` / `rb` are each tab's
/// first/last cursor when 2+ are placed). `name_*`: `_trace_display_name(path)`
/// or `Tab N`.
#[allow(clippy::too_many_arguments)]
pub fn trace_compare_context(
    a: &crate::model::BtfTrace,
    b: &crate::model::BtfTrace,
    ra: Option<(i64, i64)>,
    rb: Option<(i64, i64)>,
    name_a: &str,
    name_b: &str,
    deadlines: &indexmap::IndexMap<String, i64>,
    section: &str,
) -> AiContext {
    let tables = crate::compare::build_trace_compare_rows(
        a,
        b,
        ra.map(|r| r.0),
        ra.map(|r| r.1),
        rb.map(|r| r.0),
        rb.map(|r| r.1),
        deadlines,
        // All rows, so that the Overview counts what the dialog counts.
        None,
        None,
    );
    let mut csv = crate::compare::build_compare_csv(name_a, name_b, true, &tables, Some(15));
    if csv.chars().count() > 60000 {
        csv = csv.chars().take(60000).collect::<String>() + "\n… (truncated for AI context)";
    }
    let sec = crate::compare::pyfmt::strip(section);
    let focus = if !sec.is_empty() && crate::compare::pyfmt::lower(sec) != "summary" {
        format!("AI focus: the engineer selected the \"{sec}\" section — lead your analysis with it.\n")
    } else {
        String::new()
    };
    AiContext {
        findings_text: format!(
            "{focus}Trace Compare tables (CSV) for {name_a} vs {name_b}.\nCursor scope per tab: yes (when 2+ cursors placed).\n\n{csv}"
        ),
        scope: format!("Trace Compare: {name_a} vs {name_b}"),
        tasks: [a, b].into_iter().flat_map(super::task_alias::trace_task_names).collect(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_shortened_in_every_reply_language() {
        for lang in ["English", "Deutsch", "Traditional Chinese (繁體中文)"] {
            let mut chat = vec![];
            for i in 0..10 {
                let q = format!("question {i}: why the tool-call limit?");
                let text = user_message(&q, "", None, "", None, "", &[], "", "balanced", lang);
                chat.push(json!({"role": "user", "content": text}));
                chat.push(json!({"role": "assistant", "content": format!("answer {i}")}));
            }
            // Messages of the viewer itself are no questions.
            for text in ["", prompt_text("tool_round_limit"), prompt_text("empty_reply_nudge")] {
                let text = with_language_reminder(text, lang);
                if !text.is_empty() {
                    chat.push(json!({"role": "user", "content": text}));
                }
            }
            for (mode, turns) in [("compact", 2), ("balanced", 6)] {
                let sent = Value::Array(compact_chat_history(&chat, mode, "")).to_string();
                let kept: Vec<usize> = (0..10).filter(|i| sent.contains(&format!("question {i}:"))).collect();
                assert_eq!(kept, (10 - turns..10).collect::<Vec<_>>(), "{lang} {mode}");
            }
        }
    }
}
