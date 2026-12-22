//! Settings → AI page model (`_SettingsDialog` AI page in stats.py) and the
//! AI settings JSON Import/Export (`parse_ai_settings_json`,
//! `build_ai_settings_json` in ai_assistant.py). UI-agnostic: the egui page
//! binds its widgets to [`AiSettingsPage`]'s public fields.

use super::prompt::normalize_context_mode;
use super::pyjson::{self, py_str, Opts};
use super::settings::{
    self, credential_source, normalize_auth_mode, normalize_base_url, normalize_preset, preset_api_key_env,
    preset_display_label, preset_info, sanitize_preset_id, AiSettingsMap, PRESET_FIELDS,
};
use super::{presets, spec_list, spec_map_str};
use crate::compare::pyfmt::{lower, str_repr, strip};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};

pub type PresetValues = IndexMap<String, String>;

fn builtin_ids() -> Vec<String> {
    presets().iter().map(|p| p.id.to_string()).collect()
}

/// `parse_ai_tls_verify(value, default=…)` for JSON values.
fn tls_verify_value(v: &Value, default: bool) -> bool {
    match v {
        Value::Null => default,
        Value::String(s) if s.is_empty() => default,
        Value::Bool(b) => *b,
        other => match lower(strip(&py_str(other))).as_str() {
            "0" | "false" | "no" | "off" | "disable" | "disabled" | "insecure" => false,
            "1" | "true" | "yes" | "on" | "enable" | "enabled" | "secure" => true,
            _ => default,
        },
    }
}

/// `format_ai_tls_verify` for a stored string.
pub fn format_tls_verify(value: &str) -> &'static str {
    if tls_verify_value(&json!(value), true) { "true" } else { "false" }
}

/// `_ai_json_str`.
fn json_str(obj: &Value, names: &[&str]) -> String {
    for n in names {
        if let Some(v) = obj.get(*n) {
            if v.is_null() || v.is_object() || v.is_array() {
                continue;
            }
            let t = strip(&py_str(v)).to_string();
            if !t.is_empty() {
                return t;
            }
        }
    }
    String::new()
}

/// `_ai_json_bool`.
fn json_bool(obj: &Value, names: &[&str]) -> Option<bool> {
    for n in names {
        let Some(v) = obj.get(*n) else { continue };
        match v {
            Value::Null => continue,
            Value::Bool(b) => return Some(*b),
            other => return Some(matches!(lower(strip(&py_str(other))).as_str(), "1" | "true" | "yes" | "on")),
        }
    }
    None
}

/// `_ai_json_tls_verify`.
fn json_tls_verify(fields: &Value) -> Option<&'static str> {
    for n in ["tls_verify", "tlsVerify", "verify_tls", "verifyTls"] {
        if let Some(v) = fields.get(n) {
            return Some(if tls_verify_value(v, true) { "true" } else { "false" });
        }
    }
    for n in ["insecure_tls", "insecureTls", "tls_insecure", "allow_insecure_tls", "allowInsecureTls"] {
        if let Some(v) = fields.get(n) {
            return Some(if tls_verify_value(v, false) { "false" } else { "true" });
        }
    }
    None
}

/// `_ai_import_preset_id`.
fn import_preset_id(raw: &str) -> Result<String, String> {
    let want = sanitize_preset_id(raw);
    if want.is_empty() {
        return Err(format!("Unknown preset {}. Use a letter-led id such as ollama or deepseek.", str_repr(raw)));
    }
    for p in presets() {
        if want == p.id || want == sanitize_preset_id(p.label) {
            return Ok(p.id.to_string());
        }
    }
    if let Some(a) = spec_map_str("import_preset_aliases", &want) {
        return Ok(a.to_string());
    }
    Ok(want)
}

/// `_ai_import_preset_from_url`.
fn import_preset_from_url(base_url: &str) -> String {
    let host = lower(&normalize_base_url(base_url));
    if settings::is_local_host(&host) {
        "ollama"
    } else if host.contains("generativelanguage") || host.contains("gemini") {
        "gemini"
    } else if host.contains("api.openai.com") {
        "openai"
    } else {
        "custom"
    }
    .into()
}

/// `strip_ai_settings_jsonc`: drop whole-line `//` comments.
pub fn strip_jsonc(text: &str) -> String {
    // str.splitlines() then "\n".join.
    let mut out = vec![];
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim_start().starts_with("//") {
            continue;
        }
        out.push(line);
    }
    out.join("\n")
}

/// `parse_extra_ai_presets` for a JSON value (list / dict / JSON text).
pub fn parse_extra_value(raw: &Value) -> Vec<(String, String)> {
    match raw {
        Value::Null => vec![],
        Value::String(s) => settings::parse_extra_presets(s),
        Value::Array(a) if a.is_empty() => vec![],
        Value::Object(m) if m.is_empty() => vec![],
        other => settings::parse_extra_presets(&pyjson::compact(other)),
    }
}

/// `dump_extra_ai_presets`.
pub fn dump_extra_presets(rows: &[(String, String)]) -> String {
    let v: Vec<Value> = rows.iter().map(|(id, label)| json!({"id": id, "label": label})).collect();
    let parsed = parse_extra_value(&Value::Array(v));
    let out: Vec<Value> = parsed.iter().map(|(id, label)| json!({"id": id, "label": label})).collect();
    pyjson::dumps(&Value::Array(out), Opts::DEFAULT_UTF8)
}

/// `parse_ai_settings_json`: settings patch from an AI settings file.
pub fn parse_settings_json(text: &str) -> Result<IndexMap<String, String>, String> {
    let data: Value = serde_json::from_str(&strip_jsonc(text)).map_err(|e| format!("Not valid JSON: {e}"))?;
    if !data.is_object() {
        return Err("AI settings file must contain a JSON object.".into());
    }
    let builtin = builtin_ids();
    let raw_preset = json_str(&data, &["preset", "aiPreset", "ai_preset", "provider"]);
    let mut preset = if raw_preset.is_empty() { String::new() } else { import_preset_id(&raw_preset)? };
    let mut per_preset: IndexMap<String, IndexMap<String, String>> = IndexMap::new();
    let mut extra_labels: IndexMap<String, String> = IndexMap::new();

    let note_extra = |target: &str, fields: &Value, extra_labels: &mut IndexMap<String, String>| {
        if builtin.iter().any(|b| b == target) {
            return;
        }
        let label = json_str(fields, &["label", "name"]);
        let prev = extra_labels.get(target).cloned().unwrap_or_default();
        let l = preset_display_label(target, if label.is_empty() { &prev } else { &label });
        extra_labels.insert(target.to_string(), l);
    };
    let collect = |target: &str,
                   fields: &Value,
                   per_preset: &mut IndexMap<String, IndexMap<String, String>>,
                   extra_labels: &mut IndexMap<String, String>|
     -> Result<(), String> {
        note_extra(target, fields, extra_labels);
        let mut base_url = json_str(fields, &["base_url", "baseUrl", "url"]);
        if !base_url.is_empty() {
            let l = lower(&base_url);
            if !l.starts_with("http://") && !l.starts_with("https://") {
                return Err(format!("Base URL must start with http:// or https:// (got {}).", str_repr(&base_url)));
            }
            base_url = normalize_base_url(&base_url);
        }
        let mut entry: IndexMap<String, String> = IndexMap::new();
        entry.insert("base_url".into(), base_url.clone());
        entry.insert("model".into(), json_str(fields, &["model", "model_id", "modelId"]));
        entry.insert("api_key".into(), settings::normalize_api_key(&json_str(fields, &["api_key", "apiKey", "key"])));
        entry.insert("api_key_env".into(), json_str(fields, &["api_key_env", "apiKeyEnv"]));
        let auth_raw = json_str(fields, &["auth_mode", "authMode", "authentication"]);
        if !auth_raw.is_empty() {
            entry.insert("auth_mode".into(), normalize_auth_mode(&auth_raw, target, &base_url).into());
        }
        if let Some(t) = json_tls_verify(fields) {
            entry.insert("tls_verify".into(), t.into());
        }
        entry.retain(|k, v| !v.is_empty() || k == "tls_verify");
        if !entry.is_empty() {
            let slot = per_preset.entry(target.to_string()).or_default();
            for (k, v) in entry {
                slot.insert(k, v);
            }
        }
        Ok(())
    };

    let presets_obj = data.get("presets").or_else(|| data.get("aiPresets"));
    if let Some(po) = presets_obj.filter(|v| !v.is_null()) {
        let Some(m) = po.as_object() else { return Err("\"presets\" must be an object keyed by preset id.".into()) };
        for (key, fields) in m {
            if !fields.is_object() {
                return Err(format!("Preset {} must be an object.", str_repr(key)));
            }
            let target = import_preset_id(key)?;
            collect(&target, fields, &mut per_preset, &mut extra_labels)?;
        }
    }
    if !preset.is_empty() {
        note_extra(&preset, &data, &mut extra_labels);
    }
    let flat_url = json_str(&data, &["base_url", "baseUrl", "url"]);
    let flat_target = if preset.is_empty() { import_preset_from_url(&flat_url) } else { preset.clone() };
    collect(&flat_target, &data, &mut per_preset, &mut extra_labels)?;
    if preset.is_empty() && !flat_url.is_empty() {
        preset = flat_target.clone();
    }
    if preset.is_empty() && per_preset.len() == 1 {
        preset = per_preset.keys().next().cloned().unwrap_or_default();
    }
    if per_preset.is_empty() {
        return Err("No AI settings found. Expected base_url / model / api_key (optionally inside a presets object).".into());
    }
    let (_id, _label, def_base, _m) = preset_info(if preset.is_empty() { settings::DEFAULT_PRESET } else { &preset });
    if !preset.is_empty()
        && def_base.is_empty()
        && per_preset.get(&preset).and_then(|f| f.get("base_url")).map_or(true, |s| s.is_empty())
    {
        return Err(format!("Preset {} needs a base_url.", str_repr(&preset)));
    }
    let mut patch: IndexMap<String, String> = IndexMap::new();
    if !preset.is_empty() {
        patch.insert("preset".into(), preset.clone());
    }
    for (target, fields) in &per_preset {
        for (f, v) in fields {
            patch.insert(format!("{target}_{f}"), v.clone());
        }
    }
    let mut extras: Vec<(String, String)> =
        extra_labels.iter().filter(|(p, _)| !builtin.contains(p)).map(|(p, l)| (p.clone(), l.clone())).collect();
    let more = data.get("extra_presets").or_else(|| data.get("extraPresets")).cloned().unwrap_or(Value::Null);
    for row in parse_extra_value(&more) {
        if !extra_labels.contains_key(&row.0) {
            extras.push(row);
        }
    }
    if !extras.is_empty() {
        patch.insert("extra_presets".into(), dump_extra_presets(&extras));
    }
    let language = json_str(&data, &["response_language", "responseLanguage", "aiResponseLanguage"]);
    if !language.is_empty() {
        patch.insert("response_language".into(), language);
    }
    let cm = json_str(&data, &["context_mode", "ai_context_mode", "aiContextMode"]);
    if !cm.is_empty() {
        patch.insert("context_mode".into(), normalize_context_mode(&cm).into());
    }
    let flags: &[(&str, &[&str])] = &[
        ("enabled", &["enabled", "ai_enabled", "aiEnabled"]),
        (
            "redact_task_names",
            &["redact_task_names", "anonymize_task_names", "ai_redact_task_names", "aiRedactTaskNames", "anonymize", "redact"],
        ),
        ("trace_sensitive", &["trace_sensitive", "ai_trace_sensitive", "aiTraceSensitive", "sensitive"]),
        ("mcp_log", &["mcp_log", "ai_mcp_log", "aiMcpLog"]),
    ];
    for (dest, names) in flags {
        if let Some(b) = json_bool(&data, names) {
            patch.insert((*dest).into(), if b { "true" } else { "false" }.into());
        }
    }
    Ok(patch)
}

/// `build_ai_settings_json` (Export…; API keys always "").
#[allow(clippy::too_many_arguments)]
pub fn build_settings_json(
    active_preset: &str,
    values: &IndexMap<String, PresetValues>,
    extras: &[(String, String)],
    response_language: &str,
    enabled: bool,
    redact_task_names: bool,
    trace_sensitive: bool,
    context_mode: &str,
    mcp_log: bool,
) -> Value {
    let extras = parse_extra_value(&Value::Array(extras.iter().map(|(i, l)| json!({"id": i, "label": l})).collect()));
    let mut catalog: Vec<(String, String, String, String)> = presets()
        .iter()
        .map(|p| (p.id.to_string(), p.label.to_string(), p.base_url.to_string(), p.model.to_string()))
        .collect();
    catalog.extend(extras.iter().map(|(i, l)| (i.clone(), l.clone(), String::new(), String::new())));
    let builtin = builtin_ids();
    let empty = PresetValues::new();
    let mut out = Map::new();
    for (pid, label, def_base, def_model) in catalog {
        let f = values.get(&pid).unwrap_or(&empty);
        let g = |k: &str| f.get(k).cloned().unwrap_or_default();
        let mut e = Map::new();
        e.insert("base_url".into(), json!(if g("base_url").is_empty() { def_base } else { g("base_url") }));
        e.insert("model".into(), json!(if g("model").is_empty() { def_model } else { g("model") }));
        e.insert("api_key".into(), json!(""));
        e.insert("api_key_env".into(), json!(preset_api_key_env(&pid, &g("api_key_env"))));
        if !g("auth_mode").is_empty() {
            e.insert("auth_mode".into(), json!(g("auth_mode")));
        }
        let tls = f.get("tls_verify").cloned().unwrap_or_else(|| "true".into());
        if lower(strip(&tls)) == "false" {
            e.insert("tls_verify".into(), json!(false));
        }
        if !builtin.contains(&pid) {
            e.insert("label".into(), json!(if label.is_empty() { preset_display_label(&pid, "") } else { label }));
        }
        out.insert(pid, Value::Object(e));
    }
    json!({
        "preset": normalize_preset(active_preset),
        "response_language": response_language,
        "enabled": enabled,
        "redact_task_names": redact_task_names,
        "trace_sensitive": trace_sensitive,
        "context_mode": context_mode,
        "mcp_log": mcp_log,
        "presets": Value::Object(out),
    })
}

/// `ai_preset_signin_url`.
pub fn signin_url(preset_id: &str, base_url: &str) -> String {
    let pid = normalize_preset(preset_id);
    if let Some(u) = spec_map_str("preset_key_urls", &pid).filter(|u| !u.is_empty()) {
        return u.into();
    }
    let raw = strip(base_url);
    let l = lower(raw);
    if l.starts_with("http://") || l.starts_with("https://") {
        if let Some((scheme, rest)) = raw.split_once("://") {
            let netloc = rest.split(['/', '?', '#']).next().unwrap_or("");
            if !scheme.is_empty() && !netloc.is_empty() {
                return format!("{scheme}://{netloc}");
            }
        }
    }
    String::new()
}

/// `ai_preset_signin_label`.
pub fn signin_label(preset_id: &str) -> String {
    spec_map_str("preset_signin_labels", &normalize_preset(preset_id)).unwrap_or("Sign in…").into()
}

/// `AI_AUTH_MODE_LABELS`: `[(mode, label)]`.
pub fn auth_mode_labels() -> Vec<(String, String)> {
    super::spec()["auth_mode_labels"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| Some((r.get(0)?.as_str()?.to_string(), r.get(1)?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// `AI_CONTEXT_MODES` with `AI_CONTEXT_MODE_LABELS`.
pub fn context_mode_labels() -> Vec<(String, String)> {
    spec_list("context_modes")
        .iter()
        .map(|m| (m.to_string(), spec_map_str("context_mode_labels", m).unwrap_or(m).to_string()))
        .collect()
}

/// `AI_CONTEXT_MODE_SETTINGS_TOOLTIP`.
pub fn context_mode_tooltip() -> String {
    super::spec_str("context_mode_settings_tooltip").to_string()
}

/// `ai_context_mode_settings_overview`.
pub fn context_mode_overview() -> String {
    spec_list("context_modes")
        .iter()
        .map(|m| spec_map_str("context_mode_settings_lines", m).unwrap_or("").to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `merge_ai_preset_catalog`.
pub fn preset_catalog(extra: &[(String, String)], stored: &IndexMap<String, PresetValues>) -> Vec<(String, String, String, String)> {
    let mut rows: Vec<(String, String, String, String)> = presets()
        .iter()
        .map(|p| (p.id.to_string(), p.label.to_string(), p.base_url.to_string(), p.model.to_string()))
        .collect();
    let builtin = builtin_ids();
    let mut seen: Vec<String> = builtin.clone();
    let mut extras: Vec<(String, String)> = extra.to_vec();
    for pid in stored.keys() {
        let sid = sanitize_preset_id(pid);
        if !sid.is_empty() && !seen.contains(&sid) && !builtin.contains(&sid) && !extras.iter().any(|(i, _)| *i == sid) {
            extras.push((sid.clone(), preset_display_label(&sid, "")));
        }
    }
    for (pid, label) in extras {
        if seen.contains(&pid) {
            continue;
        }
        let empty = PresetValues::new();
        let v = stored.get(&pid).unwrap_or(&empty);
        rows.push((pid.clone(), label, v.get("base_url").cloned().unwrap_or_default(), v.get("model").cloned().unwrap_or_default()));
        seen.push(pid);
    }
    rows
}

/// Status-line colour class (`_set_ai_status` kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StatusKind {
    #[default]
    Info,
    Ok,
    Error,
}

/// What the credential row shows (`_update_ai_auth_ui`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuthUi {
    pub show_cred: bool,
    pub cred_label: String,
    pub signin_visible: bool,
    pub signin_label: String,
    pub logout_visible: bool,
    pub env_btn_visible: bool,
    pub status: String,
    pub key_placeholder: String,
    pub hint: String,
}

/// The Settings → AI page state.
#[derive(Clone, Debug, Default)]
pub struct AiSettingsPage {
    pub enabled: bool,
    pub context_mode: String,
    pub redact: bool,
    pub sensitive: bool,
    pub mcp_log: bool,
    /// `(id, label, default base, default model)`, combo order.
    pub catalog: Vec<(String, String, String, String)>,
    pub values: IndexMap<String, PresetValues>,
    pub active: String,
    // Fields of the visible preset.
    pub url: String,
    pub model: String,
    pub api_key: String,
    pub auth_mode: String,
    pub insecure_tls: bool,
    pub response_language: String,
    pub languages: Vec<String>,
    pub model_lists: IndexMap<String, Vec<String>>,
    /// Model dropdown entries (`_fill_ai_model_combo`), refreshed on load / list.
    pub model_items: Vec<String>,
    pub status: String,
    pub status_kind: StatusKind,
    pub reset_requested: bool,
}

impl AiSettingsPage {
    /// Mirrors `_SettingsDialog.__init__` with mainwindow's `_open_settings` arguments.
    pub fn from_cfg(cfg: &AiSettingsMap, enabled: bool) -> Self {
        let g = |k: &str| cfg.get(k).cloned().unwrap_or_default();
        let extra = settings::parse_extra_presets(&g("extra_presets"));
        let mut stored: IndexMap<String, PresetValues> = IndexMap::new();
        let mut ids = builtin_ids();
        ids.extend(settings::extra_preset_ids(cfg));
        for pid in &ids {
            let mut v = PresetValues::new();
            for f in PRESET_FIELDS {
                v.insert((*f).into(), g(&format!("{pid}_{f}")));
            }
            stored.insert(pid.clone(), v);
        }
        let catalog = preset_catalog(&extra, &stored);
        let mut values = IndexMap::new();
        for (pid, _label, def_base, def_model) in &catalog {
            let s = stored.get(pid).cloned().unwrap_or_default();
            let sg = |k: &str| s.get(k).cloned().unwrap_or_default();
            let base = if sg("base_url").is_empty() { def_base.clone() } else { sg("base_url") };
            let mut v = PresetValues::new();
            v.insert("base_url".into(), base.clone());
            v.insert("model".into(), if sg("model").is_empty() { def_model.clone() } else { sg("model") });
            v.insert("api_key".into(), sg("api_key"));
            v.insert("api_key_env".into(), sg("api_key_env"));
            v.insert("auth_mode".into(), normalize_auth_mode(&sg("auth_mode"), pid, &base).into());
            v.insert("tls_verify".into(), format_tls_verify(&sg("tls_verify")).into());
            values.insert(pid.clone(), v);
        }
        let mut languages: Vec<String> = spec_list("languages").iter().map(|s| s.to_string()).collect();
        let lang = {
            let l = strip(&g("response_language")).to_string();
            if l.is_empty() { super::spec_str("default_language").to_string() } else { l }
        };
        if !languages.contains(&lang) {
            languages.push(lang.clone());
        }
        let model_lists = catalog.iter().map(|r| (r.0.clone(), vec![])).collect();
        let mut page = AiSettingsPage {
            enabled,
            context_mode: normalize_context_mode(&g("context_mode")).into(),
            redact: settings::parse_flag(&g("redact_task_names")),
            sensitive: settings::parse_flag(&g("trace_sensitive")),
            mcp_log: settings::parse_flag(&g("mcp_log")),
            catalog,
            values,
            active: normalize_preset(&g("preset")),
            response_language: lang,
            languages,
            model_lists,
            status: "Click Test connection to verify the endpoint and model.".into(),
            ..Default::default()
        };
        let a = page.active.clone();
        page.load(&a);
        page
    }

    pub fn set_status(&mut self, msg: impl Into<String>, kind: StatusKind) {
        self.status = msg.into();
        self.status_kind = kind;
    }

    /// `_stash_ai_preset_fields`.
    pub fn stash(&mut self) {
        let prior_env = self.values.get(&self.active).and_then(|v| v.get("api_key_env")).cloned().unwrap_or_default();
        let url = strip(&self.url).to_string();
        let mut v = PresetValues::new();
        v.insert("base_url".into(), url.clone());
        v.insert("model".into(), strip(&self.model).to_string());
        v.insert("api_key".into(), strip(&self.api_key).to_string());
        v.insert("api_key_env".into(), prior_env);
        v.insert("auth_mode".into(), normalize_auth_mode(&self.auth_mode, &self.active, &url).into());
        v.insert("tls_verify".into(), if self.insecure_tls { "false" } else { "true" }.into());
        self.values.insert(self.active.clone(), v);
    }

    /// `_load_ai_preset_fields`.
    pub fn load(&mut self, preset: &str) {
        let (pid, _label, def_base, def_model) = preset_info(preset);
        let vals = self.values.get(&pid).cloned().unwrap_or_default();
        let g = |k: &str| vals.get(k).cloned().unwrap_or_default();
        let base = if g("base_url").is_empty() { def_base } else { g("base_url") };
        self.url = base.clone();
        self.model = if g("model").is_empty() { def_model } else { g("model") };
        self.api_key = g("api_key");
        self.auth_mode = normalize_auth_mode(&g("auth_mode"), &pid, &base).into();
        let tls = g("tls_verify");
        self.insecure_tls = !(tls.is_empty() || settings::parse_tls_verify(&tls));
        self.fill_models();
    }

    /// `_on_ai_preset_changed`.
    pub fn select_preset(&mut self, pid: &str) {
        self.stash();
        self.active = normalize_preset(pid);
        let a = self.active.clone();
        self.load(&a);
    }

    pub fn preset_label(&self, pid: &str) -> String {
        self.catalog.iter().find(|r| r.0 == pid).map(|r| r.1.clone()).unwrap_or_else(|| preset_display_label(pid, ""))
    }

    /// Placeholder of the Base URL / Model fields.
    pub fn placeholders(&self) -> (String, String) {
        let (_p, _l, b, m) = preset_info(&self.active);
        (
            if b.is_empty() { settings::DEFAULT_BASE_URL.into() } else { b },
            if m.is_empty() { settings::DEFAULT_MODEL.into() } else { m },
        )
    }

    /// `_update_ai_auth_ui`.
    pub fn auth_ui(&self) -> AuthUi {
        let (pid, label, def_base, _m) = preset_info(&self.active);
        let base = if strip(&self.url).is_empty() { def_base } else { strip(&self.url).to_string() };
        let mode = normalize_auth_mode(&self.auth_mode, &pid, &base);
        let key = strip(&self.api_key).to_string();
        let stored_env = self.values.get(&pid).and_then(|v| v.get("api_key_env")).cloned().unwrap_or_default();
        let (source, env_name, env_available) = credential_source(&key, &pid, &stored_env);
        let has_key = !settings::resolve_api_key(&key, &pid, &stored_env).is_empty();
        let signed_in = mode == "browser" && has_key;
        let mut ui = AuthUi {
            show_cred: mode != "none",
            cred_label: if mode == "browser" { "Token:" } else { "API key:" }.into(),
            signin_visible: mode == "browser",
            signin_label: signin_label(&pid),
            logout_visible: mode == "browser" && !key.is_empty(),
            env_btn_visible: mode == "api_key" && source == "saved" && env_available,
            ..Default::default()
        };
        if mode == "none" {
            ui.status = "Local endpoint — no key needed.".into();
            ui.key_placeholder = "Optional — local Ollama needs none".into();
        } else if mode == "browser" {
            ui.status = if signed_in {
                "Signed in — token saved.".into()
            } else {
                "Not signed in. Open the provider page, then paste the key or token below.".into()
            };
            ui.key_placeholder = "Paste key or token after signing in".into();
        } else if source == "environment" {
            ui.status = format!("Using {env_name} from environment.");
            ui.key_placeholder = format!("Using {env_name} — paste a key to override");
        } else if source == "saved" {
            ui.status = if env_available { format!("Saved key overrides {env_name}.") } else { "Key saved for this preset.".into() };
            ui.key_placeholder = "Required — provider API key".into();
        } else if !env_name.is_empty() {
            ui.status = format!("{env_name} is not set. Paste a key or define the environment variable.");
            ui.key_placeholder = "Required — provider API key".into();
        } else {
            ui.status = "Paste a provider API key.".into();
            ui.key_placeholder = "Required — provider API key".into();
        }
        ui.hint = if pid == "ollama" && mode == "none" {
            format!(
                "Install Ollama and pull a model (`ollama pull {}`); the viewer talks to its OpenAI-compatible endpoint. \
                 Context is Analysis Findings for the current Statistics scope — not the raw BTF.",
                settings::DEFAULT_MODEL
            )
        } else {
            let key_url = spec_map_str("preset_key_urls", &pid)
                .filter(|u| !u.is_empty())
                .map(String::from)
                .unwrap_or_else(|| signin_url(&pid, &base));
            let where_ = if key_url.is_empty() { String::new() } else { format!(" ({label} keys come from {key_url})") };
            if mode == "browser" {
                format!(
                    "Sign in opens the {label} page in your browser. Paste the issued key or token here, then Test connection.{where_} \
                     Context is Analysis Findings — not the raw BTF."
                )
            } else {
                format!(
                    "{label} is an OpenAI-compatible endpoint: set Base URL, model, and an API key{where_}. \
                     Context is Analysis Findings for the current Statistics scope — not the raw BTF."
                )
            }
        };
        ui
    }

    /// `_ai_open_signin`: the URL to open (status set), or None.
    pub fn signin(&mut self) -> Option<String> {
        let (pid, _l, def_base, _m) = preset_info(&self.active);
        let base = if strip(&self.url).is_empty() { def_base } else { strip(&self.url).to_string() };
        let url = signin_url(&pid, &base);
        if url.is_empty() {
            self.set_status("This preset has no sign-in page. Paste a token or set Base URL.", StatusKind::Error);
            return None;
        }
        self.set_status(format!("Opened {url}. After you sign in, paste the key or token and Test."), StatusKind::Info);
        Some(url)
    }

    /// `_ai_logout`.
    pub fn logout(&mut self) {
        self.api_key.clear();
        self.set_status("Cleared the saved token for this preset.", StatusKind::Info);
    }

    /// `_ai_clear_override`.
    pub fn clear_override(&mut self) {
        self.api_key.clear();
        let stored = self.values.get(&self.active).and_then(|v| v.get("api_key_env")).cloned().unwrap_or_default();
        let env = preset_api_key_env(&self.active, &stored);
        let msg = if env.is_empty() {
            "Cleared the saved key for this preset.".to_string()
        } else {
            format!("Cleared the saved key — using {env} from environment.")
        };
        self.set_status(msg, StatusKind::Info);
    }

    /// `_ensure_ai_preset`.
    fn ensure_preset(&mut self, preset_id: &str, label: &str) -> String {
        let pid = sanitize_preset_id(preset_id);
        if pid.is_empty() {
            return String::new();
        }
        let builtin = builtin_ids();
        if let Some(row) = self.catalog.iter_mut().find(|r| r.0 == pid) {
            if !label.is_empty() && !builtin.contains(&pid) {
                row.1 = preset_display_label(&pid, label);
            }
            return pid;
        }
        self.catalog.push((pid.clone(), preset_display_label(&pid, label), String::new(), String::new()));
        if !self.values.contains_key(&pid) {
            let mut v = PresetValues::new();
            for (k, val) in [("base_url", ""), ("model", ""), ("api_key", ""), ("api_key_env", "")] {
                v.insert(k.into(), val.into());
            }
            v.insert("auth_mode".into(), settings::default_auth_mode(&pid, "").into());
            v.insert("tls_verify".into(), "true".into());
            self.values.insert(pid.clone(), v);
        }
        self.model_lists.entry(pid.clone()).or_default();
        pid
    }

    /// `apply_ai_settings_patch`: returns the summary line.
    pub fn apply_patch(&mut self, patch: &IndexMap<String, String>) -> String {
        self.stash();
        let g = |k: &str| patch.get(k).cloned().unwrap_or_default();
        let extras = settings::parse_extra_presets(&g("extra_presets"));
        let extra_labels: IndexMap<String, String> = extras.iter().cloned().collect();
        for (id, label) in &extras {
            self.ensure_preset(id, label);
        }
        for key in patch.keys() {
            for f in PRESET_FIELDS {
                if let Some(stem) = key.strip_suffix(&format!("_{f}")) {
                    let pid = sanitize_preset_id(stem);
                    if !pid.is_empty() {
                        let l = extra_labels.get(&pid).cloned().unwrap_or_default();
                        self.ensure_preset(&pid, &l);
                    }
                    break;
                }
            }
        }
        if !g("preset").is_empty() {
            let l = extra_labels.get(&normalize_preset(&g("preset"))).cloned().unwrap_or_default();
            self.ensure_preset(&g("preset"), &l);
        }
        let mut touched: Vec<String> = vec![];
        let ids: Vec<String> = self.catalog.iter().map(|r| r.0.clone()).collect();
        for pid in ids {
            let mut vals = self.values.get(&pid).cloned().unwrap_or_default();
            let mut changed = false;
            for f in PRESET_FIELDS {
                let v = g(&format!("{pid}_{f}"));
                if !v.is_empty() {
                    vals.insert((*f).into(), v);
                    changed = true;
                }
            }
            if changed {
                self.values.insert(pid.clone(), vals);
                touched.push(self.preset_label(&pid));
            }
        }
        let language = g("response_language");
        if !language.is_empty() {
            if !self.languages.contains(&language) {
                self.languages.push(language.clone());
            }
            self.response_language = language;
        }
        if !g("context_mode").is_empty() {
            self.context_mode = normalize_context_mode(&g("context_mode")).into();
        }
        for (key, slot) in [
            ("enabled", &mut self.enabled),
            ("redact_task_names", &mut self.redact),
            ("trace_sensitive", &mut self.sensitive),
            ("mcp_log", &mut self.mcp_log),
        ] {
            if let Some(v) = patch.get(key) {
                *slot = settings::parse_flag(v);
            }
        }
        let want = if g("preset").is_empty() { self.active.clone() } else { g("preset") };
        let mut preset = normalize_preset(&want);
        if !self.catalog.iter().any(|r| r.0 == preset) {
            let p = self.ensure_preset(&preset, "");
            preset = if p.is_empty() { settings::DEFAULT_PRESET.into() } else { p };
        }
        self.active = preset.clone();
        self.load(&preset);
        let builtin = builtin_ids();
        let added: Vec<String> = extras.iter().filter(|(i, _)| !builtin.contains(i)).map(|(_, l)| l.clone()).collect();
        let extra_note = if added.is_empty() { String::new() } else { format!(" Added {} to the preset list.", added.join(", ")) };
        format!(
            "Imported {}. Selected {} — review, then OK to save.{extra_note}",
            if touched.is_empty() { "settings".to_string() } else { touched.join(", ") },
            preset_info(&preset).1
        )
    }

    /// The preset the combo shows (`ai_preset` property): the active one, or
    /// the first row when an rc names a preset that is not in the list.
    pub fn combo_preset(&self) -> String {
        if self.catalog.iter().any(|r| r.0 == self.active) {
            self.active.clone()
        } else {
            self.catalog.first().map(|r| r.0.clone()).unwrap_or_default()
        }
    }

    /// `ai_extra_presets` property.
    pub fn extra_presets(&self) -> Vec<(String, String)> {
        let builtin = builtin_ids();
        self.catalog
            .iter()
            .filter(|r| !r.0.is_empty() && !builtin.contains(&r.0))
            .map(|r| (r.0.clone(), if r.1.is_empty() { preset_display_label(&r.0, "") } else { r.1.clone() }))
            .collect()
    }

    /// `_export_ai_settings` document.
    pub fn export_json(&mut self) -> Value {
        self.stash();
        build_settings_json(
            &self.active,
            &self.values,
            &self.extra_presets(),
            &self.response_language,
            self.enabled,
            self.redact,
            self.sensitive,
            &self.context_mode,
            self.mcp_log,
        )
    }

    /// `_ai_test_target`: `(url, model, api_key, api_key_env, tls_verify)`.
    pub fn test_target(&self) -> (String, String, String, String, bool) {
        let (_p, _l, def_base, def_model) = preset_info(&self.active);
        let stored = self.values.get(&self.active).and_then(|v| v.get("api_key_env")).cloned().unwrap_or_default();
        let url = strip(&self.url).to_string();
        let model = strip(&self.model).to_string();
        (
            if url.is_empty() { def_base } else { url },
            if model.is_empty() { def_model } else { model },
            strip(&self.api_key).to_string(),
            preset_api_key_env(&self.active, &stored),
            !self.insecure_tls,
        )
    }

    /// `_on_ai_models_ok`.
    pub fn models_listed(&mut self, mut names: Vec<String>) {
        names.retain(|n| !n.is_empty());
        names.sort_by_key(|n| n.to_lowercase());
        self.model_lists.insert(self.active.clone(), names.clone());
        self.fill_models();
        if names.is_empty() {
            self.set_status("Endpoint listed no models.", StatusKind::Error);
        } else {
            self.set_status(
                format!("{} model(s) from the endpoint. Open the Model dropdown to pick one.", names.len()),
                StatusKind::Ok,
            );
        }
    }

    /// `_fill_ai_model_combo`: listed names, the current text first when not listed.
    fn fill_models(&mut self) {
        let mut seen: Vec<String> = vec![];
        for n in self.model_lists.get(&self.active).into_iter().flatten() {
            let s = strip(n).to_string();
            if !s.is_empty() && !seen.contains(&s) {
                seen.push(s);
            }
        }
        let cur = strip(&self.model).to_string();
        if !cur.is_empty() && !seen.contains(&cur) {
            seen.insert(0, cur);
        }
        self.model_items = seen;
    }

    /// `_reset_to_defaults` (AI part): built-in presets only, no keys.
    pub fn reset(&mut self) {
        self.enabled = true;
        self.context_mode = super::prompt::MODE_BALANCED.into();
        self.redact = false;
        self.sensitive = false;
        self.mcp_log = false;
        let builtin = builtin_ids();
        let gone: Vec<String> = self.catalog.iter().filter(|r| !builtin.contains(&r.0)).map(|r| r.0.clone()).collect();
        self.catalog.retain(|r| builtin.contains(&r.0));
        for pid in gone {
            self.values.shift_remove(&pid);
            self.model_lists.shift_remove(&pid);
        }
        for p in presets() {
            let mut v = PresetValues::new();
            v.insert("base_url".into(), p.base_url.into());
            v.insert("model".into(), p.model.into());
            v.insert("api_key".into(), String::new());
            v.insert("api_key_env".into(), String::new());
            v.insert("auth_mode".into(), settings::default_auth_mode(p.id, p.base_url).into());
            v.insert("tls_verify".into(), "true".into());
            self.values.insert(p.id.into(), v);
            self.model_lists.insert(p.id.into(), vec![]);
        }
        self.active = settings::DEFAULT_PRESET.into();
        self.load(settings::DEFAULT_PRESET);
        let def = super::spec_str("default_language").to_string();
        self.response_language = if self.languages.contains(&def) { def } else { self.languages.first().cloned().unwrap_or_default() };
        self.reset_requested = true;
    }

    /// The `[ai]` rc update written on OK (`_ai_upd` in mainwindow).
    pub fn to_patch(&mut self) -> IndexMap<String, String> {
        self.stash();
        let mut upd: IndexMap<String, String> = IndexMap::new();
        upd.insert("enabled".into(), self.enabled.to_string());
        upd.insert("preset".into(), {
            let p = normalize_preset(&self.combo_preset());
            if p.is_empty() { settings::DEFAULT_PRESET.into() } else { p }
        });
        upd.insert("response_language".into(), {
            let l = strip(&self.response_language).to_string();
            if l.is_empty() { super::spec_str("default_language").into() } else { l }
        });
        upd.insert("mcp_log".into(), self.mcp_log.to_string());
        upd.insert("redact_task_names".into(), self.redact.to_string());
        upd.insert("trace_sensitive".into(), self.sensitive.to_string());
        upd.insert("context_mode".into(), normalize_context_mode(&self.context_mode).into());
        upd.insert("extra_presets".into(), dump_extra_presets(&self.extra_presets()));
        let ids: Vec<String> = self.catalog.iter().map(|r| r.0.clone()).filter(|p| !p.is_empty()).collect();
        for pid in ids {
            let v = self.values.get(&pid).cloned().unwrap_or_default();
            for f in PRESET_FIELDS {
                upd.insert(format!("{pid}_{f}"), v.get(*f).cloned().unwrap_or_default());
            }
        }
        upd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_flat_and_presets() {
        let p = parse_settings_json(
            "// comment\n{\"preset\":\"deepseek\",\"base_url\":\"https://api.deepseek.com\",\"model\":\"deepseek-chat\",\"mcp_log\":\"yes\"}",
        )
        .unwrap();
        assert_eq!(p.get("preset").map(String::as_str), Some("deepseek"));
        assert_eq!(p.get("deepseek_base_url").map(String::as_str), Some("https://api.deepseek.com/v1"));
        assert_eq!(p.get("mcp_log").map(String::as_str), Some("true"));
        assert!(parse_settings_json("[]").is_err());
        assert!(parse_settings_json("{}").is_err());
    }
}
