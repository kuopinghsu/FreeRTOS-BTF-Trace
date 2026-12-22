//! Settings → AI: presets, base URL / API key resolution, auth and TLS options
//! (`resolve_ai_settings`, `normalize_ai_base_url`, `resolve_ai_api_key`, …).
use super::{presets, spec_list, spec_map_str};
use crate::compare::pyfmt::{lower, strip};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;

pub const DEFAULT_PRESET: &str = "ollama";
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434/v1";
pub const DEFAULT_MODEL: &str = "qwen3.5:9b";
pub const CHAT_TIMEOUT_S: f64 = 120.0;
pub const LIST_MODELS_TIMEOUT_S: f64 = 12.0;
pub const TEST_TIMEOUT_S: f64 = 120.0;
/// Per-preset settings fields (`AI_PRESET_FIELDS`).
pub const PRESET_FIELDS: &[&str] = &["base_url", "model", "api_key", "api_key_env", "auth_mode", "tls_verify"];

/// The `[ai]` settings section as string pairs (rc keys).
pub type AiSettingsMap = IndexMap<String, String>;

static PRESET_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,31}$").unwrap());
static NON_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z0-9_]").unwrap());
static MULTI_US_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"_+").unwrap());

/// `sanitize_ai_preset_id`.
pub fn sanitize_preset_id(raw: &str) -> String {
    let want = lower(strip(raw)).replace(['-', ' '], "_");
    let want = NON_ID_RE.replace_all(&want, "").to_string();
    let want = MULTI_US_RE.replace_all(&want, "_").trim_matches('_').to_string();
    if PRESET_ID_RE.is_match(&want) { want } else { String::new() }
}

fn builtin_ids() -> Vec<&'static str> {
    presets().iter().map(|p| p.id).collect()
}

/// `normalize_ai_preset`.
pub fn normalize_preset(id: &str) -> String {
    let want = sanitize_preset_id(id);
    if want.is_empty() {
        return DEFAULT_PRESET.into();
    }
    if builtin_ids().contains(&want.as_str()) {
        return want;
    }
    if let Some(a) = spec_map_str("import_preset_aliases", &want) {
        return a.into();
    }
    want
}

/// `ai_preset_display_label`.
pub fn preset_display_label(id: &str, explicit: &str) -> String {
    if !strip(explicit).is_empty() {
        return strip(explicit).to_string();
    }
    let pid = sanitize_preset_id(id);
    if let Some(p) = presets().into_iter().find(|p| p.id == pid) {
        return p.label.into();
    }
    if let Some(l) = spec_map_str("extra_preset_labels", &pid) {
        return l.into();
    }
    if pid.is_empty() {
        return "Custom".into();
    }
    // str.title() on an ASCII id
    pid.replace('_', " ")
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `ai_preset_info`: `(id, label, base_url, model)`.
pub fn preset_info(id: &str) -> (String, String, String, String) {
    let want = normalize_preset(id);
    if let Some(p) = presets().into_iter().find(|p| p.id == want) {
        return (p.id.into(), p.label.into(), p.base_url.into(), p.model.into());
    }
    let label = preset_display_label(&want, "");
    (want, label, String::new(), String::new())
}

/// `ai_preset_api_key_env`.
pub fn preset_api_key_env(id: &str, stored_env: &str) -> String {
    let e = strip(stored_env);
    if !e.is_empty() {
        return e.into();
    }
    spec_map_str("preset_api_key_env", &normalize_preset(id)).unwrap_or("").into()
}

/// `normalize_ai_base_url`.
pub fn normalize_base_url(url: &str) -> String {
    let src = if url.is_empty() { DEFAULT_BASE_URL } else { url };
    let mut u = strip(src).trim_end_matches('/').to_string();
    if u.is_empty() {
        return DEFAULT_BASE_URL.into();
    }
    let mut low = lower(&u);
    for suffix in ["/chat/completions", "/completions"] {
        if low.ends_with(suffix) {
            u = u[..u.len() - suffix.len()].trim_end_matches('/').to_string();
            low = lower(&u);
            break;
        }
    }
    if low.ends_with("/api") {
        u = u[..u.len() - 4].trim_end_matches('/').to_string();
        low = lower(&u);
    }
    let host_only = low.split_once("://").map(|x| x.1).unwrap_or(&low);
    if !host_only.contains('/') {
        u.push_str("/v1");
    }
    u
}

/// `is_local_ai_host`.
pub fn is_local_host(url: &str) -> bool {
    let mut u = normalize_base_url(url);
    if !u.contains("://") {
        u = format!("http://{u}");
    }
    let rest = u.split_once("://").map(|x| x.1).unwrap_or("");
    let netloc = rest.split(['/', '?', '#']).next().unwrap_or("");
    let netloc = netloc.rsplit_once('@').map(|x| x.1).unwrap_or(netloc);
    let host = if let Some(stripped) = netloc.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("").to_string()
    } else {
        netloc.split(':').next().unwrap_or("").to_string()
    };
    spec_list("local_hosts").contains(&lower(&host).as_str())
}

/// `is_encrypted_secret`: a value the Python app has encrypted in its settings
/// file. It cannot be read here, and must not be sent as if it were the key.
pub fn is_encrypted(value: &str) -> bool {
    value.starts_with("enc1:") || value.starts_with("enc2:")
}

/// `normalize_api_key`: strip paste noise; placeholders → "".
pub fn normalize_api_key(key: &str) -> String {
    let mut k = strip(key).to_string();
    if k.is_empty() {
        return String::new();
    }
    for ch in ['\u{feff}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{a0}'] {
        k = k.replace(ch, "");
    }
    let q = |s: &str| strip(strip(s).trim_matches(['"', '\''])).to_string();
    k = q(&k);
    k = k.chars().filter(|c| (0x20..=0x7e).contains(&(*c as u32))).collect();
    k = q(&k);
    if lower(&k).starts_with("bearer ") {
        k = q(&k[7..]);
    }
    if is_encrypted(&k) {
        return String::new();
    }
    if matches!(
        lower(&k).as_str(),
        "gemini_api_key" | "your-api-key" | "your_api_key" | "api_key" | "openai_api_key" | "<api-key>" | "xxx"
    ) {
        return String::new();
    }
    k
}

/// `read_ai_env_key`.
pub fn read_env_key(names: &[&str]) -> String {
    for n in names {
        let n = strip(n);
        if n.is_empty() {
            continue;
        }
        let k = normalize_api_key(&std::env::var(n).unwrap_or_default());
        if !k.is_empty() {
            return k;
        }
    }
    String::new()
}

/// `resolve_ai_api_key`: the saved key, else the preset's env var.
pub fn resolve_api_key(api_key: &str, preset_id: &str, api_key_env: &str) -> String {
    let k = normalize_api_key(api_key);
    if !k.is_empty() {
        return k;
    }
    if !preset_id.is_empty() || !api_key_env.is_empty() {
        let env = preset_api_key_env(preset_id, api_key_env);
        return if env.is_empty() { String::new() } else { read_env_key(&[&env]) };
    }
    read_env_key(&spec_list("api_key_env_names"))
}

/// Where the resolved key came from (Settings UI): `saved` / `environment` / `none`.
pub fn credential_source(api_key: &str, preset_id: &str, api_key_env: &str) -> (&'static str, String, bool) {
    let saved = normalize_api_key(api_key);
    let env = preset_api_key_env(preset_id, api_key_env);
    let env_val = if env.is_empty() { String::new() } else { read_env_key(&[&env]) };
    if !saved.is_empty() {
        ("saved", env, !env_val.is_empty())
    } else if !env_val.is_empty() {
        ("environment", env, true)
    } else {
        ("none", env, false)
    }
}

/// `default_ai_auth_mode`.
pub fn default_auth_mode(preset_id: &str, base_url: &str) -> &'static str {
    let pid = if preset_id.is_empty() { String::new() } else { normalize_preset(preset_id) };
    if pid == "ollama" || (!base_url.is_empty() && is_local_host(base_url)) {
        "none"
    } else {
        "api_key"
    }
}

/// `normalize_ai_auth_mode`.
pub fn normalize_auth_mode(value: &str, preset_id: &str, base_url: &str) -> &'static str {
    let want = lower(strip(value)).replace(['-', ' '], "_");
    match want.as_str() {
        "none" | "local" | "no" | "off" => "none",
        "api_key" | "apikey" | "api" | "key" | "token" => "api_key",
        "browser" | "sign_in" | "signin" | "login" | "oauth" => "browser",
        _ => default_auth_mode(preset_id, base_url),
    }
}

/// `parse_ai_tls_verify` (default on).
pub fn parse_tls_verify(value: &str) -> bool {
    match lower(strip(value)).as_str() {
        "0" | "false" | "no" | "off" | "disable" | "disabled" | "insecure" => false,
        _ => true,
    }
}

/// `parse_ai_auto_apply` / `parse_ai_mcp_log` style flags (default off).
pub fn parse_flag(value: &str) -> bool {
    matches!(lower(strip(value)).as_str(), "1" | "true" | "yes" | "on")
}

/// `str(cfg.get("enabled", "true")).lower() not in ("0", "false", "no", "off")`.
pub fn enabled(cfg: &AiSettingsMap) -> bool {
    let v = cfg.get("enabled").map(|s| lower(s)).unwrap_or_else(|| "true".into());
    !matches!(v.as_str(), "0" | "false" | "no" | "off")
}

/// The active preset with its stored values (`resolve_ai_settings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveSettings {
    pub preset: String,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub api_key_env: String,
    pub auth_mode: String,
    pub tls_verify: bool,
}

pub fn resolve_settings(cfg: &AiSettingsMap, preset_id: Option<&str>) -> ActiveSettings {
    let preset = normalize_preset(preset_id.unwrap_or_else(|| cfg.get("preset").map(String::as_str).unwrap_or("")));
    let (_, _, def_base, def_model) = preset_info(&preset);
    let get = |f: &str| cfg.get(&format!("{preset}_{f}")).cloned().unwrap_or_default();
    let base_url = { let b = get("base_url"); if b.is_empty() { def_base } else { b } };
    let model = { let m = get("model"); if m.is_empty() { def_model } else { m } };
    ActiveSettings {
        auth_mode: normalize_auth_mode(&get("auth_mode"), &preset, &base_url).into(),
        tls_verify: parse_tls_verify(&get("tls_verify")),
        api_key: get("api_key"),
        api_key_env: get("api_key_env"),
        preset,
        base_url,
        model,
    }
}

/// `extra_ai_preset_ids_from_settings`: imported presets (`extra_presets` JSON
/// plus `{id}_{field}` keys), in first-seen order.
pub fn extra_preset_ids(cfg: &AiSettingsMap) -> Vec<String> {
    let mut ids: Vec<String> = vec![];
    for (id, _) in parse_extra_presets(cfg.get("extra_presets").map(String::as_str).unwrap_or("")) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let builtin = builtin_ids();
    for key in cfg.keys() {
        for f in PRESET_FIELDS {
            if let Some(stem) = key.strip_suffix(&format!("_{f}")) {
                let pid = sanitize_preset_id(stem);
                if !pid.is_empty() && !builtin.contains(&pid.as_str()) && !ids.contains(&pid) {
                    ids.push(pid);
                }
                break;
            }
        }
    }
    ids
}

/// `parse_extra_ai_presets`: `[(id, label)]`.
pub fn parse_extra_presets(raw: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(strip(raw)) else { return vec![] };
    let rows: Vec<(String, String)> = match &v {
        serde_json::Value::Array(a) => a
            .iter()
            .filter_map(|it| match it {
                serde_json::Value::String(s) => Some((sanitize_preset_id(s), String::new())),
                serde_json::Value::Object(_) => {
                    let id = super::get_str(it, "id");
                    let id = if id.is_empty() { super::get_str(it, "preset") } else { id };
                    let label = super::get_str(it, "label");
                    let label = if label.is_empty() { super::get_str(it, "name") } else { label };
                    Some((sanitize_preset_id(&id), strip(&label).to_string()))
                }
                _ => None,
            })
            .collect(),
        serde_json::Value::Object(m) => m
            .iter()
            .map(|(k, val)| {
                let label = if val.is_object() { super::get_str(val, "label") } else { super::pyjson::py_str(val) };
                (sanitize_preset_id(k), label)
            })
            .collect(),
        _ => vec![],
    };
    let builtin = builtin_ids();
    let mut out: Vec<(String, String)> = vec![];
    for (id, label) in rows {
        if id.is_empty() || builtin.contains(&id.as_str()) || out.iter().any(|(i, _)| *i == id) {
            continue;
        }
        let l = preset_display_label(&id, &label);
        out.push((id, l));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls() {
        assert_eq!(normalize_base_url("http://localhost:11434"), "http://localhost:11434/v1");
        assert_eq!(normalize_base_url("http://localhost:11434/api/"), "http://localhost:11434/v1");
        assert_eq!(normalize_base_url("https://x.ai/v1/chat/completions"), "https://x.ai/v1");
        assert!(is_local_host("http://[::1]:8080/v1"));
        assert!(is_local_host("127.0.0.1:9000"));
        assert!(!is_local_host("https://api.openai.com/v1"));
    }

    #[test]
    fn keys() {
        assert_eq!(normalize_api_key(" \"Bearer abc\" "), "abc");
        assert_eq!(normalize_api_key("your_api_key"), "");
        assert_eq!(normalize_api_key(" enc1:abcd=="), "");
        assert_eq!(normalize_api_key("\"enc2:abcd\""), "");
        assert_eq!(sanitize_preset_id("Deep-Seek!"), "deep_seek");
        assert_eq!(normalize_preset("chatgpt"), "openai");
        assert_eq!(preset_display_label("my_gateway", ""), "My Gateway");
    }
}
