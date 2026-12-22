//! Assistant-text side of the next-step layer (ai_investigation.py):
//! `ensure_nextstep_lines` and `linkify_next_check_lines`.
use super::case::normalize_next_steps;
use super::markdown::btf_next_href;
use super::pyv::*;
use super::spec;
use crate::compare::pyfmt::{lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

/// `_NEXTSTEP_LINE_RE` (IGNORECASE; Python `\s` includes U+001C..U+001F).
static NEXTSTEP_LINE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(?P<indent>[ \t]*)nextstep:[\s\x1c-\x1f]*(?:\{(?P<braced>.*)\}|(?P<plain>.+?))[\s\x1c-\x1f]*$",
    )
    .unwrap()
});
/// `_FINDING_ID_HEADING_RE` (IGNORECASE).
static FINDING_ID_HEADING_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\(id=([A-Za-z][A-Za-z0-9_]{0,47})\)").unwrap());
/// The case-sensitive id pattern `ensure_nextstep_lines` searches prompts with.
static PROMPT_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\(id=([A-Za-z][A-Za-z0-9_]{0,47})\)").unwrap());

/// `str(m.group("braced") or m.group("plain") or "").strip()`.
fn nextstep_body(c: &regex::Captures) -> String {
    let braced = c.name("braced").map(|m| m.as_str()).filter(|x| !x.is_empty());
    let plain = c.name("plain").map(|m| m.as_str()).filter(|x| !x.is_empty());
    strip(braced.or(plain).unwrap_or("")).to_string()
}

/// `ensure_nextstep_lines(text, next_steps)` (limit `NEXT_STEP_LIMIT_MAX`).
pub(crate) fn ensure_nextstep_lines(text: &str, next_steps: Option<&Value>) -> String {
    let cap = spec()["next_step_limit_max"].as_i64().unwrap_or(3);
    let steps = normalize_next_steps(next_steps, Some(&json!(cap)));
    if steps.is_empty() || strip(text).is_empty() {
        return text.to_string();
    }
    let mut existing: Vec<String> = Vec::new();
    for line in splitlines(text, false) {
        if let Some(c) = NEXTSTEP_LINE_RE.captures(&line) {
            let body = nextstep_body(&c);
            if !body.is_empty() {
                existing.push(body);
            }
        }
    }
    if existing.len() >= steps.len() {
        return text.to_string();
    }
    let mut tagged_blob = casefold(&existing.join("\n"));
    let mut added: Vec<String> = Vec::new();
    for step in &steps {
        if (existing.len() + added.len()) as i64 >= cap {
            break;
        }
        let prompt = strip(&s(step, "prompt")).to_string();
        let label = strip(&s(step, "label")).to_string();
        let reason = strip(&s(step, "reason")).to_string();
        let action = [&prompt, &reason, &label].iter().find(|x| !x.is_empty()).map(|x| x.to_string()).unwrap_or_default();
        if action.is_empty() {
            continue;
        }
        let low = casefold(&action);
        if tagged_blob.contains(&low) {
            continue;
        }
        if !label.is_empty() && tagged_blob.contains(&casefold(&label)) {
            continue;
        }
        if let Some(m) = PROMPT_ID_RE.captures(&prompt) {
            if tagged_blob.contains(&casefold(&m[1])) {
                continue;
            }
        }
        added.push(format!("nextstep:{{{action}}}"));
        tagged_blob.push('\n');
        tagged_blob.push_str(&low);
    }
    if added.is_empty() {
        return text.to_string();
    }
    format!("{}\n\n{}\n", rstrip(text), added.join("\n"))
}

/// `_finding_stats_section(fid)`.
fn finding_stats_section(fid: &str) -> String {
    match spec()["finding_section_map"].get(strip(fid)) {
        Some(v) if crate::ai::truthy(v) => strip(&pystr(v)).to_string(),
        _ => String::new(),
    }
}

/// `_prose_stats_section(text)`.
fn prose_stats_section(text: &str) -> String {
    let blob = lower(text).replace('–', "-").replace('—', "-");
    if let Some(hints) = spec()["prose_stats_section_hints"].as_array() {
        for pair in hints {
            let needle = pair[0].as_str().unwrap_or("");
            if !needle.is_empty() && blob.contains(needle) {
                return pair[1].as_str().unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

/// `linkify_next_check_lines(text, next_steps, findings, prose_out)`.
pub(crate) fn linkify_next_check_lines(text: &str, findings: &[Value], prose_out: &mut Vec<String>) -> String {
    if strip(text).is_empty() {
        return text.to_string();
    }
    let mut by_id: Vec<(String, Value)> = Vec::new();
    for f in findings.iter().filter(|f| f.is_object()) {
        let key = lower(strip(&s(f, "id")));
        if key.is_empty() {
            continue;
        }
        match by_id.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = f.clone(),
            None => by_id.push((key, f.clone())),
        }
    }
    let mut out = String::new();
    let mut pending_id = String::new();
    for line in splitlines(text, true) {
        let (rawl, nl) = match line.strip_suffix('\n') {
            Some(r) => (r, "\n"),
            None => (line.as_str(), ""),
        };
        if let Some(m) = FINDING_ID_HEADING_RE.captures(rawl) {
            pending_id = strip(&m[1]).to_string();
        }
        if let Some(ns) = NEXTSTEP_LINE_RE.captures(rawl) {
            let body = nextstep_body(&ns);
            if body.is_empty() || body.contains("btfnext:") || body.contains("btfstats:") {
                out.push_str(&line);
                continue;
            }
            prose_out.push(body.clone());
            let mut extras = vec![format!("[Run]({})", btf_next_href("text", &(prose_out.len() - 1).to_string()))];
            let mut sid = finding_stats_section(&pending_id);
            if sid.is_empty() {
                let key = lower(&pending_id);
                if let Some((_, f)) = by_id.iter().find(|(k, _)| *k == key) {
                    sid = finding_stats_section(&s(f, "id"));
                }
            }
            if sid.is_empty() {
                sid = prose_stats_section(&body);
            }
            if !sid.is_empty() {
                extras.push(format!("[Open Statistics](btfstats:section/{sid})"));
            }
            let indent = ns.name("indent").map(|m| m.as_str()).unwrap_or("");
            out.push_str(&format!("{indent}{body} {}{nl}", extras.join(" ")));
            continue;
        }
        out.push_str(&line);
    }
    out
}
