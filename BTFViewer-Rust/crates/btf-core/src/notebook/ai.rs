//! Collaborate-with-AI entry point + AI proposal review for the
//! Investigation Notebook (`investigation_ai.py`).
//!
//! Pure functions. Nothing here mutates durable investigation state on its
//! own — [`apply_proposal`] is the explicit-acceptance entry point. Like the
//! model, each fallible function has a `try_*` form returning [`PyResult`]
//! (raises where Python raises) and an infallible form with a documented
//! fallback.
use super::model::{
    try_add_bookmark, try_add_evidence, try_guard_evidence_changes, try_link_bookmarks, try_load_investigation,
    try_normalize_evidence_card, try_remove_bookmark, try_set_conclusion, try_set_status,
    try_update_evidence_explanation, AddEvidenceArgs,
};
use super::present::{py_len_or_zero, try_investigation_header, try_investigation_sections};
use super::py::*;
use super::*;
use crate::compare::pyfmt::str_repr;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// §9 — one Notebook-level "Collaborate with AI" entry point
// ---------------------------------------------------------------------------
pub const NB_AI_DISABLED_REASON: &str = "Enable AI Assistant in Settings → AI";

macro_rules! nb_proposal_reply_format {
    () => {
        concat!(
            "Reply with ONE ```json fenced block and NOTHING before or after it — no\n",
            "commentary, no \"next steps\", no links, and do NOT put it inside a markdown\n",
            "list or numbered step. The block is exactly:\n",
            "{\"schema\":\"btf-viewer-nb-proposal/1\",\"summary\":\"<1-2 plain sentences>\",\n",
            " \"notes\":[\"<short point>\", ...],\"operations\":[<op>, ...]}\n",
            "Each op is exactly one of:\n",
            " {\"op\":\"add\",\"role\":\"observation|supporting|contradicting|hypothesis\",\"title\":\"...\",\"note\":\"<your words>\",\"evidence_ids\":[\"E1\"]}\n",
            " {\"op\":\"update\",\"bookmark_id\":\"E1\",\"changes\":{\"note\":\"...\"}}  or  {\"op\":\"update\",\"changes\":{\"conclusion\":\"...\"}}\n",
            " {\"op\":\"link\",\"from\":\"E1\",\"to\":\"H1\",\"relation\":\"supports|contradicts|verifies|relates\"}\n",
            " {\"op\":\"change_status\",\"status\":\"open|closed\"}\n",
            "Use \"operations\":[] when you are only reviewing. Cite only evidence ids shown in the\n",
            "context; never use kind \"measured\" or a \"supported\" status; every hypothesis stays \"open\"."
        )
    };
}

/// The reply contract every collaborate action except `refine_question` follows.
pub const NB_PROPOSAL_REPLY_FORMAT: &str = nb_proposal_reply_format!();

macro_rules! nb_task {
    ($($s:expr),+ $(,)?) => {
        concat!($($s),+, "\n\n", nb_proposal_reply_format!())
    };
}

const P_REVIEW: &str = nb_task!(
    "Review this investigation for unsupported claims, contradictions and weak or ",
    "missing evidence; put each finding in \"notes\". Where the evidence is too thin ",
    "to support a conclusion, ALSO return \"add\" operations naming the specific next ",
    "evidence to collect — which BTFViewer Statistics section or tool would produce ",
    "it and what it would show — so the investigation can reach at least ",
    "Derived-strength evidence. Otherwise \"operations\":[].",
);
const P_GATHER: &str = nb_task!(
    "Collect evidence for the open question by CALLING BTFViewer tools. Call tools ",
    "as many times as needed — one round per gap — until every claim you would make ",
    "is backed by measured tool output. Then return \"add\" operations (role ",
    "\"supporting\" or \"observation\") whose \"note\" cites the exact tool and the ",
    "numbers it returned; list anything you still could not substantiate in \"notes\".",
);
const P_NEXT: &str = nb_task!(
    "Recommend exactly one evidence-producing next action (a BTFViewer tool call or a ",
    "Statistics/Timeline step). Put it and the reason in \"summary\"; \"operations\":[].",
);
const P_HYP: &str = nb_task!(
    "Propose up to three hypotheses for the open question as \"add\" operations with ",
    "role \"hypothesis\", each citing in evidence_ids the id(s) it rests on.",
);
const P_CONCL: &str = nb_task!(
    "Draft a conclusion from the accepted Notebook evidence as one \"update\" operation ",
    "with changes.conclusion. State the limitations and verification state in it.",
);
const P_FINDINGS: &str = nb_task!(
    "Propose evidence cards from the listed Analysis Findings as \"add\" operations ",
    "(role \"supporting\" or \"observation\"); each \"note\" must reference the finding.",
);
const P_COMPARE: &str = nb_task!(
    "Compare with the other open trace (Baseline A vs Candidate B, current Compare ",
    "Scope) and propose \"add\" operations for the notable differences.",
);
const P_REFINE: &str = concat!(
    "Suggest one clearer, more specific rewording of this investigation ",
    "question. Return only the improved question text on its own line, ",
    "prefixed with \"Suggested question: \". No JSON, no other operations."
);

/// `(action_id, label, prompt)` for every collaborate action.
pub const NB_AI_ACTIONS: &[(&str, &str, &str)] = &[
    ("review_investigation", "Review investigation", P_REVIEW),
    ("gather_evidence", "Gather evidence", P_GATHER),
    ("suggest_next_check", "Suggest next check", P_NEXT),
    ("draft_hypotheses", "Draft hypotheses", P_HYP),
    ("draft_conclusion", "Draft conclusion", P_CONCL),
    ("update_from_findings", "Update from Findings", P_FINDINGS),
    ("compare_trace", "Compare with another trace", P_COMPARE),
    ("refine_question", "Help refine question", P_REFINE),
];
/// `{action_id: label}`.
pub const NB_AI_ACTION_LABELS: &[(&str, &str)] = &[
    ("review_investigation", "Review investigation"),
    ("gather_evidence", "Gather evidence"),
    ("suggest_next_check", "Suggest next check"),
    ("draft_hypotheses", "Draft hypotheses"),
    ("draft_conclusion", "Draft conclusion"),
    ("update_from_findings", "Update from Findings"),
    ("compare_trace", "Compare with another trace"),
    ("refine_question", "Help refine question"),
];
/// `{action_id: prompt}`.
pub const NB_AI_ACTION_PROMPTS: &[(&str, &str)] = &[
    ("review_investigation", P_REVIEW),
    ("gather_evidence", P_GATHER),
    ("suggest_next_check", P_NEXT),
    ("draft_hypotheses", P_HYP),
    ("draft_conclusion", P_CONCL),
    ("update_from_findings", P_FINDINGS),
    ("compare_trace", P_COMPARE),
    ("refine_question", P_REFINE),
];

fn is_action_id(aid: &str) -> bool {
    NB_AI_ACTIONS.iter().any(|a| a.0 == aid)
}

fn sections_items<'a>(secs: &'a Value, id: &str) -> &'a [Value] {
    secs.as_array()
        .and_then(|a| a.iter().find(|s| s["id"] == id))
        .and_then(|s| s["items"].as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// `nb_ai_action_reason(action_id, inv, *, ai_enabled, has_second_trace)` —
/// see [`nb_ai_action_reason`].
pub fn try_nb_ai_action_reason(action_id: &str, inv: &Value, ai_enabled: bool, has_second_trace: bool) -> PyResult<String> {
    if !ai_enabled {
        return Ok(NB_AI_DISABLED_REASON.into());
    }
    let aid = strip(action_id);
    if aid == "compare_trace" && !has_second_trace {
        return Ok("Open a second trace to compare".into());
    }
    if aid == "draft_conclusion" {
        let secs = try_investigation_sections(inv, None)?;
        if sections_items(&secs, "evidence").is_empty() {
            return Ok("Add evidence before drafting a conclusion".into());
        }
    }
    Ok(String::new())
}

/// `nb_ai_action_reason(action_id, inv, *, ai_enabled, has_second_trace=False)`:
/// `""` if the action is available, else why it is disabled. Fallback:
/// evaluated on the fallback [`load_investigation`].
pub fn nb_ai_action_reason(action_id: &str, inv: &Value, ai_enabled: bool, has_second_trace: bool) -> String {
    try_nb_ai_action_reason(action_id, &load_investigation(inv), ai_enabled, has_second_trace).unwrap_or_default()
}

/// Python's `\s` (`str.isspace()` characters) for the `regex` crate.
macro_rules! ws {
    () => {
        r"[\s\x1C-\x1F]"
    };
}

/// Models like to write the prefix, or the whole line, in bold.
static SUGGESTED_QUESTION_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!(r"(?i)Suggested question[*_`]*:[*_`]*", ws!(), r"*(.+)")).unwrap());

/// `parse_question_suggestion(reply_text)`: the text after `Suggested
/// question:` (without quotes and Markdown marks), or `""`.
pub fn parse_question_suggestion(reply_text: &str) -> String {
    let Some(c) = SUGGESTED_QUESTION_RE.captures(reply_text) else {
        return String::new();
    };
    // The title is plain text: Markdown marks would stay visible in it.
    let clean = rb_clean(&c[1]);
    let question = clean.trim_matches([' ', '*', '`', '"', '\'']);
    if question.starts_with('_') && question.ends_with('_') {
        return question.trim_matches('_').trim_matches([' ', '"', '\'']).to_string();
    }
    question.to_string()
}

static RB_HEADING_HASH_RE: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"^#{1,6}", ws!(), "+")).unwrap());
static RB_HEADING_BOLD_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!(r"^\*\*[^*]+\*\*:?", ws!(), r"*$")).unwrap());
static RB_BULLET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"^(?:[-*•]|\d+[.)])", ws!(), "+")).unwrap());
static RB_BOLD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*\*(.+?)\*\*").unwrap());
static RB_CODE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`([^`]+)`").unwrap());
static RB_HASH_RE: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"^#{1,6}", ws!(), "*")).unwrap());

/// `_rb_clean(s)`.
fn rb_clean(s: &str) -> String {
    let s = RB_BOLD_RE.replace_all(s, "${1}");
    let s = RB_CODE_RE.replace_all(&s, "${1}");
    let s = RB_HASH_RE.replace_all(&s, "");
    strip(&s).to_string()
}

/// `parse_reply_blocks(reply_text)`: a prose AI reply as `[{title, items}]`
/// (markdown headings / a lone `**Bold:**` line start a section; bullets,
/// numbers and plain lines become items).
pub fn parse_reply_blocks(reply_text: &str) -> Value {
    if reply_text.is_empty() {
        return json!([]);
    }
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let mut cur: Option<usize> = None;
    for raw_line in reply_text.split('\n') {
        let line = strip(raw_line);
        if line.is_empty() {
            continue;
        }
        if RB_HEADING_HASH_RE.is_match(line) || RB_HEADING_BOLD_RE.is_match(line) {
            let mut t = rb_clean(line);
            if t.ends_with(':') {
                t.pop();
            }
            blocks.push((t, Vec::new()));
            cur = Some(blocks.len() - 1);
            continue;
        }
        let i = match cur {
            Some(i) => i,
            None => {
                blocks.push((String::new(), Vec::new()));
                blocks.len() - 1
            }
        };
        cur = Some(i);
        let item = rb_clean(&RB_BULLET_RE.replace(line, ""));
        blocks[i].1.push(item);
    }
    Value::Array(
        blocks
            .into_iter()
            .filter(|(t, items)| !t.is_empty() || !items.is_empty())
            .map(|(t, items)| json!({"title": t, "items": items}))
            .collect(),
    )
}

static NB_FENCE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"(?i)```(?:json)?", ws!(), r"*([\s\S]*?)```")).unwrap());
static NB_LIST_MARKER_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!(r"^", ws!(), r"*(?:[*+\-]|\d+[.)])", ws!(), "+")).unwrap());

/// `_strip_list_markers(s)`.
fn strip_list_markers(s: &str) -> String {
    let joined: Vec<String> = s.split('\n').map(|ln| NB_LIST_MARKER_RE.replace(ln, "").into_owned()).collect();
    strip(&joined.join("\n")).to_string()
}

/// `extract_notebook_proposal(text)`: the `btf-viewer-nb-proposal/…` object
/// of a model reply (fenced, in a markdown list, or surrounded by prose), with
/// `operations` defaulted to `[]`; `None` when there is none.
pub fn extract_notebook_proposal(text: &str) -> Option<Value> {
    let raw = text;
    let mut candidates: Vec<&str> = NB_FENCE_RE.captures_iter(raw).map(|c| c.get(1).map_or("", |m| m.as_str())).collect();
    candidates.push(raw);
    if let Some(s_idx) = raw.find("btf-viewer-nb-proposal/") {
        if let Some(open_i) = raw[..s_idx].rfind('{') {
            let mut depth = 0i64;
            for (i, ch) in raw[open_i..].char_indices() {
                if ch == '{' {
                    depth += 1;
                } else if ch == '}' {
                    depth -= 1;
                    if depth == 0 {
                        candidates.push(&raw[open_i..open_i + i + 1]);
                        break;
                    }
                }
            }
        }
    }
    for c in candidates {
        let Some(mut obj) = json_loads(&strip_list_markers(c)) else {
            continue;
        };
        if !obj.is_object() {
            continue;
        }
        let schema_ok = s_or(g(&obj, "schema")).starts_with("btf-viewer-nb-proposal/");
        let shaped = g(&obj, "operations").is_array() || truthy(g(&obj, "summary")) || g(&obj, "notes").is_array();
        if schema_ok && shaped {
            if !g(&obj, "operations").is_array() {
                set(&mut obj, "operations", json!([]));
            }
            return Some(obj);
        }
    }
    None
}

/// Explicit reply budget (max_tokens) for a Notebook collaboration turn.
pub const NB_PROPOSAL_REPLY_TOKENS: i64 = 4096;

/// Hint shown when a proposal reply was cut off mid-JSON.
pub const NB_PROPOSAL_TRUNCATED_HINT: &str = concat!(
    "The AI’s reply was cut off before the Notebook proposal finished. The ",
    "model likely hit its output limit or stopped early — try a larger / ",
    "stronger model, shrink the request (narrower Scope, fewer findings, ",
    "clear a long chat), and for a local server make sure its context window ",
    "is large (Ollama: `OLLAMA_CONTEXT_LENGTH` / `num_ctx` ≥ 8192, and ",
    "restart it). Then run this action again."
);

/// `looks_like_truncated_proposal(text)`: a proposal marker is present,
/// extraction failed and the braces from the marker onward stay unbalanced.
pub fn looks_like_truncated_proposal(text: &str) -> bool {
    let raw = text;
    if strip(raw).is_empty() || !raw.contains("btf-viewer-nb-proposal") {
        return false;
    }
    if extract_notebook_proposal(raw).is_some() {
        return false;
    }
    let s_idx = raw.find("btf-viewer-nb-proposal").unwrap_or(0);
    let Some(open_i) = raw[..s_idx].rfind('{') else {
        return false;
    };
    let mut depth = 0i64;
    for ch in raw[open_i..].chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return false;
            }
        }
    }
    depth > 0
}

static NB_FENCE_ANY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"(?i)```(?:json)?", ws!(), r"*[\s\S]*?```")).unwrap());
static NB_LINK_LINE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\]\((?:btfnext|btfstats):").unwrap());
static NB_SCHEMA_LINE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!(r#""schema""#, ws!(), "*:", ws!(), r#"*"btf-viewer-nb-proposal"#)).unwrap());

/// `summarize_notebook_proposal_for_chat(text)` — see
/// [`summarize_notebook_proposal_for_chat`].
pub fn try_summarize_notebook_proposal_for_chat(text: &str) -> PyResult<String> {
    let raw = text;
    let Some(obj) = extract_notebook_proposal(raw) else {
        return Ok(raw.to_string());
    };
    let mut rest_lines: Vec<String> = Vec::new();
    let without = NB_FENCE_ANY_RE.replace_all(raw, "");
    for ln in without.split('\n') {
        let s = NB_LIST_MARKER_RE.replace(strip(ln), "").into_owned();
        if s.is_empty() || s == "`" || s == "```" {
            continue;
        }
        if NB_SCHEMA_LINE_RE.is_match(&s) || NB_LINK_LINE_RE.is_match(&s) {
            continue;
        }
        rest_lines.push(s);
    }
    let rest = strip(&rest_lines.join("\n")).to_string();
    let n_ops = g(&obj, "operations").as_array().map_or(0, Vec::len);
    let mut out: Vec<String> = vec!["**AI proposal for the Investigation Notebook**".into()];
    let summary = strip(&s_or(g(&obj, "summary"))).to_string();
    if !summary.is_empty() {
        out.push(String::new());
        out.push(summary);
    }
    let notes: Vec<String> =
        iter_or_empty(g(&obj, "notes"))?.iter().map(|n| strip(&s_or(n)).to_string()).filter(|n| !n.is_empty()).collect();
    if !notes.is_empty() {
        out.push(String::new());
        out.extend(notes.iter().map(|n| format!("- {n}")));
    }
    out.push(String::new());
    out.push(if n_ops > 0 {
        format!("_{n_ops} change{} proposed._", if n_ops == 1 { "" } else { "s" })
    } else {
        "_No Notebook changes proposed._".into()
    });
    if !rest.is_empty() {
        out.push(String::new());
        out.push(rest);
    }
    Ok(out.join("\n"))
}

/// `summarize_notebook_proposal_for_chat(text)`: a readable summary of a
/// reply that carries a proposal (no-op without one). Fallback when Python
/// would raise (`"notes"` is a number): the text unchanged.
pub fn summarize_notebook_proposal_for_chat(text: &str) -> String {
    try_summarize_notebook_proposal_for_chat(text).unwrap_or_else(|_| text.to_string())
}

/// `collaborate_header(inv, *, broken=None, selected_count=0)` — see
/// [`collaborate_header`].
pub fn try_collaborate_header(inv: &Value, broken: Option<&Value>, selected_count: i64) -> PyResult<Value> {
    let inv = try_load_investigation(inv)?;
    let hdr = try_investigation_header(&inv, broken)?;
    let sr = g(&hdr, "stale_ref_count");
    let stale = if truthy(sr) { py_int(sr)? } else { 0 };
    Ok(obj(vec![
        ("investigation_title", json!(s_chain(&inv, &["title"], "Untitled investigation"))),
        ("status_label", hdr["status_label"].clone()),
        ("trace", hdr["trace"].clone()),
        ("scope", hdr["scope"].clone()),
        ("evidence_count", hdr["evidence_count"].clone()),
        ("selected_count", json!(selected_count)),
        ("stale_warning", json!(if stale != 0 { format!("{stale} reference(s) no longer resolve") } else { String::new() })),
    ]))
}

/// `collaborate_header(inv, *, broken=None, selected_count=0)`: compact
/// context header for the AI panel. Fallback: computed on the fallback
/// [`load_investigation`] with a malformed `broken` ignored.
pub fn collaborate_header(inv: &Value, broken: Option<&Value>, selected_count: i64) -> Value {
    let loaded = load_investigation(inv);
    try_collaborate_header(&loaded, broken, selected_count)
        .or_else(|_| try_collaborate_header(&loaded, None, selected_count))
        .unwrap_or(Value::Null)
}

/// `collaborate_context(inv, *, action="", ...)` — see [`collaborate_context`].
pub fn try_collaborate_context(
    inv: &Value,
    action: &str,
    findings: Option<&[Value]>,
    selected_evidence_ids: Option<&[String]>,
    broken: Option<&Value>,
) -> PyResult<Value> {
    let inv = try_load_investigation(inv)?;
    let mut aid = strip(action).to_string();
    if !aid.is_empty() && !is_action_id(&aid) {
        aid.clear();
    }
    let sections = try_investigation_sections(&inv, broken)?;
    let ev_items = sections_items(&sections, "evidence");
    let want: HashSet<&str> = selected_evidence_ids.unwrap_or(&[]).iter().map(String::as_str).collect();
    let selected: Vec<Value> = ev_items
        .iter()
        .filter(|it| want.is_empty() || want.contains(pystr(g(it, "bookmark_id")).as_str()))
        .cloned()
        .collect();
    let header = try_collaborate_header(&inv, broken, selected.len() as i64)?;
    let ti = Value::Object(dict_or_empty(g(&inv, "trace_identity"))?);
    let mut ctx = obj(vec![
        ("action", json!(aid)),
        ("prompt", json!(label(NB_AI_ACTION_PROMPTS, &aid).unwrap_or(""))),
        ("header", header),
        (
            "investigation",
            obj(vec![
                ("title", json!(s_or(g(&inv, "title")))),
                ("status", json!(s_or(g(&inv, "status")))),
                ("trace_identity", ti),
                ("sections", sections.clone()),
            ]),
        ),
        ("selected_evidence", Value::Array(selected)),
    ]);
    if aid == "update_from_findings" {
        let rows: Vec<Value> = findings
            .unwrap_or(&[])
            .iter()
            .filter(|f| f.is_object())
            .map(|f| {
                obj(vec![
                    ("rule_id", json!(s_chain(f, &["rule_id", "id"], ""))),
                    ("title", json!(s_or(g(f, "title")))),
                    ("severity", json!(s_or(g(f, "severity")))),
                    ("task", json!(s_or(g(f, "task")))),
                ])
            })
            .take(20)
            .collect();
        set(&mut ctx, "findings", Value::Array(rows));
    }
    Ok(ctx)
}

/// `collaborate_context(inv, *, action="", findings=None,
/// selected_evidence_ids=None, broken=None)`: exactly what the AI receives —
/// `{action, prompt, header, investigation: {title, status, trace_identity,
/// sections}, selected_evidence[, findings]}`. Fallback: computed on the
/// fallback [`load_investigation`] with a malformed `broken` ignored.
pub fn collaborate_context(
    inv: &Value,
    action: &str,
    findings: Option<&[Value]>,
    selected_evidence_ids: Option<&[String]>,
    broken: Option<&Value>,
) -> Value {
    let loaded = load_investigation(inv);
    try_collaborate_context(&loaded, action, findings, selected_evidence_ids, broken)
        .or_else(|_| try_collaborate_context(&loaded, action, findings, selected_evidence_ids, None))
        .unwrap_or(Value::Null)
}

/// `x[0]` for `x` truthy (list item, first char of a str, `KeyError` for a
/// dict, `TypeError` otherwise).
fn index0(v: &Value) -> PyResult<Value> {
    match v {
        Value::Array(a) => a.first().cloned().ok_or(PyErr::IndexError),
        Value::String(s) => s.chars().next().map(|c| json!(c.to_string())).ok_or(PyErr::IndexError),
        Value::Object(_) => Err(PyErr::KeyError),
        _ => Err(PyErr::TypeError),
    }
}

/// `[i.get(key) for i in items if cond(i)]` over `items or []` (each item
/// must be a dict).
fn texts(items: &[Value], cond: impl Fn(&Value) -> PyResult<bool>) -> PyResult<Vec<&Value>> {
    let mut out = Vec::new();
    for i in items {
        let t = get(i, "text")?;
        if cond(i)? && truthy(t) {
            out.push(t);
        }
    }
    Ok(out)
}

/// `_numbered_bookmarks(sections)`: `("E1", bookmark id)`, `("H1", …)` as the
/// Notebook numbers its cards. The AI sees and cites these numbers, not the
/// bookmark ids.
fn numbered_bookmarks(sections: &Value) -> PyResult<Vec<(String, String)>> {
    let mut out = Vec::new();
    for s in iter_or_empty(sections)? {
        let id = get(&s, "id")?;
        let letter = match id.as_str() {
            Some("evidence") => 'E',
            Some("hypotheses") => 'H',
            _ => continue,
        };
        for (i, it) in iter_or_empty(g(&s, "items"))?.iter().enumerate() {
            out.push((format!("{letter}{}", i + 1), s_or(get(it, "bookmark_id")?)));
        }
    }
    Ok(out)
}

/// `proposal_with_bookmark_ids(proposal, sections)`: `proposal` with the
/// numbers it cites (E1, H1) replaced by the bookmark ids they stand for in
/// `sections`; ids that match nothing stay as they are.
pub fn proposal_with_bookmark_ids(proposal: &Value, sections: &Value) -> Value {
    let mut raw = if proposal.is_object() { proposal.clone() } else { json!({}) };
    let Some(Value::Array(ops)) = raw.get_mut("operations") else { return raw };
    let numbered = numbered_bookmarks(sections).unwrap_or_default();
    let known: HashSet<String> = sections
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| g(s, "items").as_array())
        .flatten()
        .map(|it| s_or(g(it, "bookmark_id")))
        .filter(|id| !id.is_empty())
        .collect();
    let real_id = |value: &Value| {
        let text = if value.is_null() { String::new() } else { strip(&pystr(value)).to_string() };
        if !known.contains(&text) {
            let number = text.trim_matches(['[', ']', ' ']).to_uppercase();
            if let Some((_, id)) = numbered.iter().rev().find(|(n, id)| *n == number && !id.is_empty()) {
                return json!(id);
            }
        }
        json!(text)
    };
    for op in ops.iter_mut().filter(|op| op.is_object()) {
        for key in ["bookmark_id", "from", "to", "hypothesis_id"] {
            if truthy(g(op, key)) {
                let id = real_id(g(op, key));
                set(op, key, id);
            }
        }
        let ids = match g(op, "evidence_ids") {
            Value::Null => continue,
            Value::Array(ids) => ids.iter().map(real_id).collect(),
            id @ Value::String(_) => vec![real_id(id)],
            _ => vec![],
        };
        set(op, "evidence_ids", Value::Array(ids));
    }
    raw
}

/// `collaborate_digest(ctx)` — see [`collaborate_digest`].
pub fn try_collaborate_digest(ctx: &Value) -> PyResult<String> {
    let empty = json!({});
    let c = if ctx.is_object() { ctx } else { &empty };
    let inv = {
        let v = g(c, "investigation");
        if truthy(v) {
            v
        } else {
            &empty
        }
    };
    // by_id[s.get("id")] = s.get("items") or []
    let mut by_id: Map<String, Value> = Map::new();
    for s in iter_or_empty(get(inv, "sections")?)? {
        let id = get(&s, "id")?.clone();
        let items = g(&s, "items");
        let items = if truthy(items) { items.clone() } else { json!([]) };
        if let Value::String(k) = id {
            by_id.insert(k, items);
        } else if id.is_array() || id.is_object() {
            return Err(PyErr::TypeError);
        }
    }
    let number: HashMap<String, String> = numbered_bookmarks(g(inv, "sections"))?.into_iter().map(|(n, id)| (id, n)).collect();
    let numbered = |item: &Value| number.get(&s_or(g(item, "bookmark_id"))).map(|n| format!("{n} ")).unwrap_or_default();
    let sec_try = |k: &str| -> PyResult<Vec<Value>> {
        match by_id.get(k) {
            Some(v) => iter_or_empty(v),
            None => Ok(Vec::new()),
        }
    };
    let mut out: Vec<String> = Vec::new();
    let q = by_id.get("question").cloned().unwrap_or(Value::Null);
    let first = if truthy(&q) { index0(&q)? } else { json!({}) };
    let ft = get(&first, "text")?;
    out.push(format!("**Question** — {}", if truthy(ft) { pystr(ft) } else { "_(untitled)_".into() }));
    let scope_items = sec_try("scope")?;
    let scope = texts(&scope_items, |_| Ok(true))?;
    if !scope.is_empty() {
        out.push(format!("**Scope** — {}", join_strs(&scope, " · ")?));
    }
    let hyp = sec_try("hypotheses")?;
    if !hyp.is_empty() {
        out.push(String::new());
        out.push(format!("**Hypotheses ({})**", py_len_or_zero(by_id.get("hypotheses").unwrap_or(&NULL))?));
        for h in &hyp {
            let st = get(h, "status")?;
            let st = if truthy(st) { format!("  _({})_", pystr(st)) } else { String::new() };
            out.push(format!("- {}{}{st}", numbered(h), pystr(g(h, "text"))));
        }
    }
    let sel = g(c, "selected_evidence");
    let ev_v = if truthy(sel) {
        sel.clone()
    } else {
        match by_id.get("evidence") {
            Some(v) if truthy(v) => v.clone(),
            _ => json!([]),
        }
    };
    let ev = iter_of(&ev_v)?;
    if !ev.is_empty() {
        out.push(String::new());
        out.push(format!("**Evidence ({})**", py_len(&ev_v)?));
        for e in &ev {
            let kind = get(e, "kind")?;
            let lab = if truthy(kind) && !eq_str(kind, "note") {
                match kind {
                    Value::String(k) => label(EVIDENCE_KIND_LABELS, k),
                    Value::Array(_) | Value::Object(_) => return Err(PyErr::TypeError),
                    _ => None,
                }
            } else {
                None
            };
            let lab = lab.filter(|l| !l.is_empty()).unwrap_or("User note");
            let note_full = s_or(g(e, "note"));
            let note = strip(note_full.split('\n').next().unwrap_or("")).to_string();
            let stale = if truthy(g(e, "stale")) { "  ⚠ stale reference" } else { "" };
            let mut line = format!("- {}_[{lab}]_ {}", numbered(e), pystr(g(e, "text")));
            if !note.is_empty() {
                line.push_str(&format!(" — {note}"));
            }
            line.push_str(stale);
            out.push(line);
        }
    }
    let check_items = sec_try("open_checks")?;
    let checks = texts(&check_items, |_| Ok(true))?;
    if !checks.is_empty() {
        out.push(String::new());
        out.push(format!("**Open checks ({})**", checks.len()));
        out.extend(checks.iter().map(|t| format!("- {}", pystr(t))));
    }
    let concl_items = sec_try("conclusion")?;
    let mut verdict: Vec<&Value> = Vec::new();
    for i in &concl_items {
        if eq_str(get(i, "kind")?, "verdict") && truthy(g(i, "text")) {
            verdict.push(g(i, "text"));
        }
    }
    out.push(String::new());
    out.push(format!(
        "**Conclusion** — {}",
        if verdict.is_empty() { "_none yet_".to_string() } else { join_strs(&verdict, " ")? }
    ));
    Ok(out.join("\n"))
}

/// `collaborate_digest(ctx)`: the Markdown digest of a
/// [`collaborate_context`] payload (what the model receives, formatted for a
/// person). Fallback when Python would raise (a malformed ctx): `""`.
pub fn collaborate_digest(ctx: &Value) -> String {
    try_collaborate_digest(ctx).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// §10 — proposal review before AI changes the Notebook
// ---------------------------------------------------------------------------
pub const PROPOSAL_SCHEMA: &str = "btf-viewer-nb-proposal/1";
pub const PROPOSAL_OPS: &[&str] = &["add", "update", "link", "change_status", "remove"];
pub const OP_OK: &str = "ok";
pub const OP_CONFIRM: &str = "needs_confirmation";
pub const OP_REJECTED: &str = "rejected";

/// `strip_model_secrets(meta)`: keep `model` / `provider` / `context_mode`
/// only (as strings), never keys, tokens or prompts.
pub fn strip_model_secrets(meta: &Value) -> Value {
    let mut out = Map::new();
    if meta.is_object() {
        for k in ["model", "provider", "context_mode"] {
            let v = g(meta, k);
            if truthy(v) {
                out.insert(k.into(), json!(pystr(v)));
            }
        }
    }
    Value::Object(out)
}

/// `_bookmark_index(inv)`.
fn bookmark_index(inv: &Value) -> std::collections::HashMap<String, Value> {
    let mut m = std::collections::HashMap::new();
    for b in g(inv, "bookmarks").as_array().map(Vec::as_slice).unwrap_or(&[]) {
        m.insert(pystr(g(b, "id")), b.clone());
    }
    m
}

fn status_reason(out: &mut Value, status: &str, reason: &str) {
    set(out, "status", json!(status));
    set(out, "reason", json!(reason));
}

/// `_annotate_op(inv, op, *, trace_hash, allow_other_trace)`.
fn annotate_op(inv: &Value, op: &Value, trace_hash: &str, allow_other_trace: bool) -> PyResult<Value> {
    let kind = lower(strip(&s_or(g(op, "op"))));
    let mut out = op.clone();
    set(&mut out, "op", json!(kind));
    if !PROPOSAL_OPS.contains(&kind.as_str()) {
        status_reason(&mut out, OP_REJECTED, &format!("unknown op {}", str_repr(&kind)));
        return Ok(out);
    }
    let bidx = bookmark_index(inv);
    let op_trace = s_or(g(op, "trace_id"));
    if !op_trace.is_empty() && op_trace != trace_hash && !allow_other_trace {
        status_reason(&mut out, OP_REJECTED, "references another trace without an explicit Compare action");
        return Ok(out);
    }
    match kind.as_str() {
        "add" => {
            let role = lower(strip(&s_chain(op, &["role", "type"], "")));
            if !(EVIDENCE_BOOKMARK_TYPES.contains(&role.as_str()) || role == BM_HYPOTHESIS) {
                status_reason(&mut out, OP_REJECTED, "add needs an evidence or hypothesis role");
                return Ok(out);
            }
            set(&mut out, "role", json!(role));
            if role == BM_HYPOTHESIS {
                set(&mut out, "status", json!(OP_OK));
                let unknown: Vec<String> =
                    iter_or_empty(g(op, "evidence_ids"))?.iter().map(pystr).filter(|id| !bidx.contains_key(id)).collect();
                if !unknown.is_empty() {
                    set(&mut out, "reason", json!(format!("unknown evidence id: {}", unknown.join(", "))));
                } else if !(truthy(g(op, "evidence_ids")) || !strip(&s_or(g(op, "rationale"))).is_empty()) {
                    set(&mut out, "reason", json!("hypothesis cites no evidence id"));
                }
                return Ok(out);
            }
            let author = g(op, "author");
            let card_in = obj(vec![
                ("source", g(op, "source").clone()),
                ("kind", g(op, "kind").clone()),
                ("author", if truthy(author) { author.clone() } else { json!(EV_AUTHOR_AI) }),
                ("task", g(op, "task").clone()),
                ("unit", g(op, "unit").clone()),
                ("value", g(op, "value").clone()),
                ("scope", g(op, "scope").clone()),
            ]);
            let card = try_normalize_evidence_card(&card_in, Some(g(op, "refs")))?.unwrap_or(Value::Null);
            set(&mut out, "card", card.clone());
            if lower(&s_or(g(op, "kind"))) == EV_KIND_MEASURED && (!truthy(&card) || !eq_str(g(&card, "kind"), EV_KIND_MEASURED)) {
                set(&mut out, "reason", json!("downgraded from Measured — AI prose is not measured"));
            }
            if (role == "supporting" || role == "contradicting")
                && !(truthy(g(op, "evidence_ids")) || truthy(g(op, "rationale")))
                && !has_key(&out, "reason")
            {
                set(&mut out, "reason", json!("no supporting evidence id cited"));
            }
            set(&mut out, "status", json!(OP_OK));
            Ok(out)
        }
        "update" => {
            let changes = match g(op, "changes") {
                c @ Value::Object(_) => c.clone(),
                _ => json!({}),
            };
            set(&mut out, "changes", changes.clone());
            // The conclusion belongs to the investigation, not to a bookmark.
            let concludes = has_key(&changes, "conclusion");
            let target = match bidx.get(&s_or(g(op, "bookmark_id"))) {
                Some(t) => t,
                None if concludes => &NULL,
                None => {
                    status_reason(&mut out, OP_REJECTED, "unknown bookmark_id");
                    return Ok(out);
                }
            };
            let card = match g(target, "evidence") {
                c @ Value::Object(_) => c.clone(),
                _ => json!({}),
            };
            let (_allowed, mut rejected) = try_guard_evidence_changes(&card, Some(&changes))?;
            if !rejected.is_empty() {
                rejected.sort();
                status_reason(&mut out, OP_REJECTED, &format!("measured data not changed: {}", rejected.join(", ")));
                return Ok(out);
            }
            let replaces = concludes && !strip(&s_or(g(inv, "conclusion"))).is_empty();
            if eq_str(g(target, "type"), BM_CONCLUSION) || replaces {
                status_reason(&mut out, OP_CONFIRM, "replaces a conclusion");
                return Ok(out);
            }
            set(&mut out, "status", json!(OP_OK));
            Ok(out)
        }
        "link" => {
            let (a, b) = (s_or(g(op, "from")), s_or(g(op, "to")));
            if !bidx.contains_key(&a) || !bidx.contains_key(&b) || a == b {
                status_reason(&mut out, OP_REJECTED, "link needs two existing bookmarks");
                return Ok(out);
            }
            let rel = lower(strip(&s_chain(op, &["relation"], "relates")));
            if !LINK_RELATIONS.contains(&rel.as_str()) {
                status_reason(&mut out, OP_REJECTED, &format!("unknown relation {}", str_repr(&rel)));
                return Ok(out);
            }
            set(&mut out, "relation", json!(rel));
            set(&mut out, "status", json!(OP_OK));
            Ok(out)
        }
        "change_status" => {
            let s = lower(strip(&s_or(g(op, "status"))));
            if !NOTEBOOK_STATUSES.contains(&s.as_str()) {
                status_reason(&mut out, OP_REJECTED, &format!("unknown status {}", str_repr(&s)));
                return Ok(out);
            }
            set(&mut out, "status_value", json!(s));
            if s == NB_STATUS_CLOSED {
                status_reason(&mut out, OP_CONFIRM, "closes the investigation");
                return Ok(out);
            }
            set(&mut out, "status", json!(OP_OK));
            Ok(out)
        }
        _ => {
            // remove
            let Some(target) = bidx.get(&s_or(g(op, "bookmark_id"))) else {
                status_reason(&mut out, OP_REJECTED, "unknown bookmark_id");
                return Ok(out);
            };
            let reason =
                if in_strs(g(target, "type"), EVIDENCE_BOOKMARK_TYPES) { "removes evidence" } else { "removes a bookmark" };
            status_reason(&mut out, OP_CONFIRM, reason);
            Ok(out)
        }
    }
}

/// `validate_proposal(inv, proposal, *, findings=None, allow_other_trace=False)`
/// — see [`validate_proposal`].
pub fn try_validate_proposal(
    inv: &Value,
    proposal: &Value,
    _findings: Option<&[Value]>,
    allow_other_trace: bool,
) -> PyResult<Value> {
    let inv = try_load_investigation(inv)?;
    let trace_hash = s_or(g(g(&inv, "trace_identity"), "hash"));
    let empty = json!({});
    let raw = &proposal_with_bookmark_ids(proposal, &try_investigation_sections(&inv, None)?);
    let ops = g(raw, "operations").as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut annotated = Vec::with_capacity(ops.len());
    for op in ops {
        let o = if op.is_object() { op } else { &empty };
        annotated.push(annotate_op(&inv, o, &trace_hash, allow_other_trace)?);
    }
    for (i, op) in annotated.iter_mut().enumerate() {
        set(op, "index", json!(i));
    }
    let applicable = annotated.iter().any(|o| in_strs(g(o, "status"), &[OP_OK, OP_CONFIRM]));
    let notes: Vec<String> = g(raw, "notes")
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|n| strip(&if n.is_null() { String::new() } else { pystr(n) }).to_string())
        .filter(|n| !n.is_empty())
        .collect();
    Ok(obj(vec![
        ("schema", json!(PROPOSAL_SCHEMA)),
        ("ok", json!(applicable)),
        ("summary", json!(strip(&s_or(g(raw, "summary"))))),
        ("notes", json!(notes)),
        ("operations", Value::Array(annotated)),
        ("model", strip_model_secrets(g(raw, "model"))),
    ]))
}

/// `validate_proposal(inv, proposal, *, findings=None, allow_other_trace=False)`:
/// `{schema, ok, summary, notes, operations: [annotated op + status (ok /
/// needs_confirmation / rejected), reason, index], model}`; `findings` is
/// reserved (unused, as in Python). Fallback when Python would raise (a
/// malformed op): validated against the fallback [`load_investigation`]
/// with every op rejected as malformed.
pub fn validate_proposal(inv: &Value, proposal: &Value, findings: Option<&[Value]>, allow_other_trace: bool) -> Value {
    let loaded = load_investigation(inv);
    try_validate_proposal(&loaded, proposal, findings, allow_other_trace).unwrap_or_else(|_| {
        let ops = g(proposal, "operations").as_array().map(Vec::as_slice).unwrap_or(&[]);
        let annotated: Vec<Value> = ops
            .iter()
            .enumerate()
            .map(|(i, op)| {
                let mut o = if op.is_object() { op.clone() } else { json!({}) };
                status_reason(&mut o, OP_REJECTED, "malformed operation");
                set(&mut o, "index", json!(i));
                o
            })
            .collect();
        obj(vec![
            ("schema", json!(PROPOSAL_SCHEMA)),
            ("ok", json!(false)),
            ("summary", json!(strip(&s_or(g(proposal, "summary"))))),
            ("notes", json!([])),
            ("operations", Value::Array(annotated)),
            ("model", strip_model_secrets(g(proposal, "model"))),
        ])
    })
}

/// `proposal_diff(inv, validated)` — see [`proposal_diff`].
pub fn try_proposal_diff(_inv: &Value, validated: &Value) -> PyResult<Value> {
    let empty = json!({});
    let v = if validated.is_object() { validated } else { &empty };
    let mut by: Vec<(&str, Vec<Value>)> =
        vec![("hypotheses", vec![]), ("evidence", vec![]), ("conclusion", vec![]), ("status", vec![]), ("links", vec![])];
    let mut push = |sec: &str, op: &Value| {
        if let Some(e) = by.iter_mut().find(|(k, _)| *k == sec) {
            e.1.push(op.clone());
        }
    };
    let mut needs = Vec::new();
    let mut rejected = Vec::new();
    for op in iter_or_empty(g(v, "operations"))? {
        let st = get(&op, "status")?;
        if eq_str(st, OP_REJECTED) {
            rejected.push(op.clone());
            continue;
        }
        if eq_str(st, OP_CONFIRM) {
            needs.push(op.clone());
        }
        let kind = g(&op, "op");
        if eq_str(kind, "add") {
            let role = s_chain(&op, &["role", "type"], "");
            push(if role == BM_HYPOTHESIS { "hypotheses" } else { "evidence" }, &op);
        } else if eq_str(kind, "update") {
            push(if contains_or_empty(g(&op, "changes"), "conclusion")? { "conclusion" } else { "evidence" }, &op);
        } else if eq_str(kind, "change_status") {
            push("status", &op);
        } else if eq_str(kind, "link") {
            push("links", &op);
        } else if eq_str(kind, "remove") {
            push("evidence", &op);
        }
    }
    let mut bs = Map::new();
    for (k, ops) in by {
        bs.insert(k.into(), Value::Array(ops));
    }
    Ok(obj(vec![
        ("by_section", Value::Object(bs)),
        ("needs_confirmation", Value::Array(needs)),
        ("rejected", Value::Array(rejected)),
    ]))
}

/// `proposal_diff(inv, validated)`: `{by_section: {hypotheses, evidence,
/// conclusion, status, links}, needs_confirmation, rejected}` for the review
/// UI. Fallback when Python would raise (a non-dict op): empty groups.
pub fn proposal_diff(inv: &Value, validated: &Value) -> Value {
    try_proposal_diff(inv, validated).unwrap_or_else(|_| {
        json!({
            "by_section": {"hypotheses": [], "evidence": [], "conclusion": [], "status": [], "links": []},
            "needs_confirmation": [],
            "rejected": [],
        })
    })
}

/// `op.get("index", -1)` as an int.
fn op_index(op: &Value) -> PyResult<i64> {
    match get(op, "index")? {
        _ if !has_key(op, "index") => Ok(-1),
        v => py_int(v),
    }
}

/// `apply_proposal(inv, validated, *, ...)` — see [`apply_proposal`].
pub fn try_apply_proposal(
    inv: &Value,
    validated: &Value,
    accept_indices: Option<&[i64]>,
    accept_all: bool,
    confirmed_indices: Option<&[i64]>,
    now: &str,
) -> PyResult<(Value, Vec<i64>, Vec<i64>)> {
    let empty = json!({});
    let v = if validated.is_object() { validated } else { &empty };
    let ops = iter_or_empty(g(v, "operations"))?;
    let model = strip_model_secrets(g(v, "model"));
    let want: Option<HashSet<i64>> = if accept_all { None } else { Some(accept_indices.unwrap_or(&[]).iter().copied().collect()) };
    let confirmed: HashSet<i64> = confirmed_indices.unwrap_or(&[]).iter().copied().collect();
    let mut cur = try_load_investigation(inv)?;
    let mut applied = Vec::new();
    let mut skipped = Vec::new();
    for op in &ops {
        let i = op_index(op)?;
        let st = g(op, "status");
        let mut take = eq_str(st, OP_OK) || (eq_str(st, OP_CONFIRM) && confirmed.contains(&i));
        if let Some(w) = &want {
            take = take && w.contains(&i);
        }
        if !take {
            skipped.push(i);
            continue;
        }
        cur = apply_one(&cur, op, &model, now)?;
        applied.push(i);
    }
    if !applied.is_empty() {
        let mut events = iter_or_empty(get(&cur, "proposal_events")?)?;
        let mut rej = Vec::new();
        for o in &ops {
            if eq_str(get(o, "status")?, OP_REJECTED) {
                rej.push(op_index(o)?);
            }
        }
        events.push(obj(vec![
            ("schema", json!(PROPOSAL_SCHEMA)),
            ("at", json!(now)),
            ("accepted", json!(applied)),
            ("rejected", json!(rej)),
            ("model", model.clone()),
        ]));
        set(&mut cur, "proposal_events", Value::Array(events));
    }
    Ok((cur, applied, skipped))
}

/// `apply_proposal(inv, validated, *, accept_indices=None, accept_all=False,
/// confirmed_indices=None, now="") -> (inv, applied, skipped)`: commit the
/// accepted ops of a [`validate_proposal`] result as one transaction (a
/// `needs_confirmation` op also needs its index in `confirmed_indices`) and
/// append a `proposal_events` record. Wrap the result in one
/// `push_notebook_state`. Fallback when Python would raise:
/// `(load_investigation(inv), [], every op index)`.
pub fn apply_proposal(
    inv: &Value,
    validated: &Value,
    accept_indices: Option<&[i64]>,
    accept_all: bool,
    confirmed_indices: Option<&[i64]>,
    now: &str,
) -> (Value, Vec<i64>, Vec<i64>) {
    try_apply_proposal(inv, validated, accept_indices, accept_all, confirmed_indices, now).unwrap_or_else(|_| {
        let all = g(validated, "operations")
            .as_array()
            .map(|a| a.iter().map(|o| g(o, "index").as_i64().unwrap_or(-1)).collect())
            .unwrap_or_default();
        (load_investigation(inv), Vec::new(), all)
    })
}

/// `_apply_one(inv, op, *, model, now)`.
fn apply_one(inv: &Value, op: &Value, model: &Value, now: &str) -> PyResult<Value> {
    let kind = g(op, "op");
    if eq_str(kind, "add") {
        let role = lower(strip(&s_chain(op, &["role", "type"], "supporting")));
        if role == BM_HYPOTHESIS {
            let mut out = try_add_bookmark(
                inv,
                BM_HYPOTHESIS,
                &s_chain(op, &["title"], "AI hypothesis"),
                &s_chain(op, &["note", "rationale"], ""),
                Some(g(op, "refs")),
                "",
                None,
            )?;
            let bms = g(&out, "bookmarks").as_array().cloned().unwrap_or_default();
            let new_id = bms.last().map(|b| pystr(g(b, "id"))).unwrap_or_default();
            let known: HashSet<String> = bms.iter().map(|b| pystr(g(b, "id"))).collect();
            for x in iter_or_empty(g(op, "evidence_ids"))? {
                let ev_id = pystr(&x);
                if !ev_id.is_empty() && ev_id != new_id && known.contains(&ev_id) {
                    out = try_link_bookmarks(&out, &ev_id, &new_id, "supports")?;
                }
            }
            return Ok(out);
        }
        let c = g(op, "card");
        let card = if truthy(c) { c.clone() } else { json!({}) };
        let title = s_chain(op, &["title"], "AI evidence");
        let note = s_chain(op, &["note", "rationale"], "");
        let role_s = s_chain(op, &["role", "type"], "supporting");
        get(&card, "source")?; // AttributeError for a truthy non-dict card
        let source = s_chain(&card, &["source"], "AI suggestion");
        let kind_s = s_or(get(&card, "kind")?);
        let task = s_or(get(&card, "task")?);
        let value = get(&card, "value")?.clone();
        let unit = s_or(get(&card, "unit")?);
        let scope = get(&card, "scope")?.clone();
        let hyp_id = s_or(g(op, "hypothesis_id"));
        let out = try_add_evidence(
            inv,
            &AddEvidenceArgs {
                title: &title,
                note: &note,
                role: &role_s,
                source: &source,
                kind: &kind_s,
                author: EV_AUTHOR_AI,
                refs: Some(g(op, "refs")),
                task: &task,
                value: &value,
                unit: &unit,
                scope: Some(&scope),
                hypothesis_id: &hyp_id,
                created_at: now,
                ..AddEvidenceArgs::default()
            },
        )?;
        let ids: Vec<Value> = iter_or_empty(g(op, "evidence_ids"))?.iter().map(|x| json!(pystr(x))).collect();
        let prov = obj(vec![
            ("model", g(model, "model").as_str().map(|s| json!(s)).unwrap_or_else(|| json!(""))),
            ("provider", g(model, "provider").as_str().map(|s| json!(s)).unwrap_or_else(|| json!(""))),
            ("source_evidence_ids", Value::Array(ids)),
        ]);
        return Ok(tag_ai_prov(out, &prov, now));
    }
    if eq_str(kind, "update") {
        let ch = g(op, "changes");
        if contains_or_empty(ch, "conclusion")? {
            let c = idx(idx(op, "changes")?, "conclusion")?;
            return try_set_conclusion(inv, &s_or(c));
        }
        let ch_or = if truthy(ch) { ch } else { &Value::Null };
        let note = if ch_or.is_null() { &NULL } else { get(ch_or, "note")? };
        if not_none(note) {
            return try_update_evidence_explanation(inv, &s_or(g(op, "bookmark_id")), &pystr(note), now);
        }
        return Ok(inv.clone());
    }
    if eq_str(kind, "link") {
        return try_link_bookmarks(
            inv,
            &s_or(g(op, "from")),
            &s_or(g(op, "to")),
            &s_chain(op, &["relation"], "relates"),
        );
    }
    if eq_str(kind, "change_status") {
        return try_set_status(inv, &s_chain(op, &["status_value", "status"], ""), now);
    }
    if eq_str(kind, "remove") {
        return try_remove_bookmark(inv, &s_or(g(op, "bookmark_id")));
    }
    Ok(inv.clone())
}

/// `_tag_ai_prov(inv, prov, now)`: stamp AI provenance on the just-added last
/// bookmark's evidence card.
fn tag_ai_prov(mut inv: Value, prov: &Value, now: &str) -> Value {
    if let Some(Value::Array(bms)) = inv.get_mut("bookmarks") {
        if let Some(last) = bms.last_mut() {
            if let Some(ev @ Value::Object(_)) = last.get_mut("evidence") {
                set(
                    ev,
                    "ai_provenance",
                    obj(vec![
                        ("model", json!(s_or(g(prov, "model")))),
                        ("provider", json!(s_or(g(prov, "provider")))),
                        ("source_evidence_ids", Value::Array(g(prov, "source_evidence_ids").as_array().cloned().unwrap_or_default())),
                    ]),
                );
                set(ev, "updated_at", json!(now));
            }
        }
    }
    inv
}
