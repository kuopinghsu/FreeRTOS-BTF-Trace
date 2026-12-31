//! AI Assistant core: Rust port of the request side of `ai_assistant.py`,
//! `ai_case.py`, `ai_tools.py` and `ai_investigation.py`.
//!
//! Static text (prompts, templates, the model-visible tool catalog, presets,
//! context-mode tables) lives in `assets/ai_spec.json`, generated from the
//! Python modules by `tools/gen_ai_spec.py`, so the request text is identical
//! by construction. The logic that assembles a request is ported by hand and
//! checked against Python by `tools/ai_parity.sh`.
pub mod benchmark;
pub mod context;
pub mod evidence;
pub mod exec_trace;
pub mod investigation;
pub mod prompt;
pub mod client;
pub mod pyjson;
pub mod redact;
pub mod report;
pub mod settings;
pub mod settings_page;
pub mod session;
pub mod session_blob;
pub mod task_alias;
pub mod tools;
pub mod ui_model;

use once_cell::sync::Lazy;
use serde_json::Value;

static SPEC: Lazy<Value> = Lazy::new(|| {
    serde_json::from_str(include_str!("assets/ai_spec.json")).expect("ai_spec.json")
});

/// The generated spec (see module docs).
pub fn spec() -> &'static Value {
    &SPEC
}

/// `spec()[key]` as a string ("" when missing).
pub fn spec_str(key: &str) -> &'static str {
    SPEC.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `spec()["prompts"][key]`.
pub fn prompt_text(key: &str) -> &'static str {
    SPEC["prompts"].get(key).and_then(Value::as_str).unwrap_or("")
}

/// `spec()[key]` as a list of strings.
pub fn spec_list(key: &str) -> Vec<&'static str> {
    SPEC.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// `spec()[key][sub]` as a string (dict lookups such as labels).
pub fn spec_map_str(key: &str, sub: &str) -> Option<&'static str> {
    SPEC.get(key)?.get(sub)?.as_str()
}

/// One AI template: `(id, label, prompt)`.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub id: &'static str,
    pub label: &'static str,
    pub prompt: &'static str,
}

pub fn templates() -> Vec<Template> {
    SPEC["templates"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| Template {
                    id: r[0].as_str().unwrap_or(""),
                    label: r[1].as_str().unwrap_or(""),
                    prompt: r[2].as_str().unwrap_or(""),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn template_by_id(id: &str) -> Option<Template> {
    let want = id.trim();
    templates().into_iter().find(|t| t.id == want)
}

/// `[(group, [template ids])]` for the intent landing / More menu.
pub fn template_groups(key: &str) -> Vec<(&'static str, Vec<&'static str>)> {
    SPEC[key]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|g| {
                    let ids = g[1].as_array().map(|x| x.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                    (g[0].as_str().unwrap_or(""), ids)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `is_agent_template` (Investigate-style templates get 8 tool rounds).
pub fn is_agent_template(id: &str) -> bool {
    spec_list("agent_templates").contains(&id.trim())
}

/// `max_tool_rounds(template_id)`.
pub fn max_tool_rounds(template_id: &str) -> usize {
    if is_agent_template(template_id) { 8 } else { 4 }
}

/// `elevate_guide_stage_for_template`.
pub fn elevate_guide_stage_for_template(stage: &str, template_id: &str) -> String {
    let mut sid = stage.trim().to_lowercase();
    if sid.is_empty() || sid == "idle" || sid == "start" {
        sid = "triage".into();
    }
    if spec_list("evidence_stage_templates").contains(&template_id.trim()) && (sid == "triage" || sid == "scope") {
        return "investigate".into();
    }
    sid
}

/// Provider preset `(id, label, base_url, model)`.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
}

pub fn presets() -> Vec<Preset> {
    SPEC["presets"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| Preset {
                    id: r[0].as_str().unwrap_or(""),
                    label: r[1].as_str().unwrap_or(""),
                    base_url: r[2].as_str().unwrap_or(""),
                    model: r[3].as_str().unwrap_or(""),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Python truthiness of a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

/// `str(d.get(key) or "")` for a JSON object.
pub fn get_str(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(x) if truthy(x) => pyjson::py_str(x),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests;

/// `str(o.get(k1) or o.get(k2) or "")` over truthy values.
pub fn first_truthy_str(o: &Value, keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| o.get(*k))
        .find(|v| truthy(v))
        .map(pyjson::py_str)
        .unwrap_or_default()
}

static JUMP_RE: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"jump:([0-9]+(?:\.[0-9]+)?)").unwrap());

/// First `jump:TIME` token's number text (`_JUMP_RE.search`).
pub fn tools_jump_token(text: &str) -> Option<String> {
    JUMP_RE.captures(text).map(|c| c[1].to_string())
}
