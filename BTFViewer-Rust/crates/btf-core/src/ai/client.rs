//! OpenAI-compatible `/chat/completions` client (`ai_chat_completion`,
//! `ai_list_models`), blocking — the viewer runs it on a worker thread.
use super::prompt::with_language_reminder;
use super::pyjson::{self, Opts};
use super::settings::{self, normalize_base_url, resolve_api_key};
use super::tools;
use super::{get_str, prompt_text};
use crate::compare::pyfmt::{lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const MCP_LOG_FILENAME: &str = "ai_mcp_messages.log";
static MCP_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static MCP_LOG_LOCK: Mutex<()> = Mutex::new(());

/// Settings → AI → "Log MCP messages" (`set_ai_mcp_log_enabled`).
pub fn set_mcp_log_enabled(on: bool) {
    MCP_LOG_ENABLED.store(on, Ordering::Relaxed);
}

pub fn mcp_log_enabled() -> bool {
    MCP_LOG_ENABLED.load(Ordering::Relaxed)
}

/// `ai_mcp_log_path`: `ai_mcp_messages.log` in the process cwd.
pub fn mcp_log_path() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_default().join(MCP_LOG_FILENAME)
}

/// `append_ai_mcp_log`.
pub fn append_mcp_log(kind: &str, data: &Value) {
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z");
    let label = if strip(kind).is_empty() { "message" } else { strip(kind) };
    let block = format!("======== {stamp} {label} ========\n{}\n\n", pyjson::dumps(data, Opts::INDENT2_UTF8));
    let _g = MCP_LOG_LOCK.lock();
    use std::io::Write;
    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(mcp_log_path()) {
        let _ = fh.write_all(block.as_bytes());
    }
}

fn log_mcp(kind: &str, data: &Value, enabled: bool) {
    if enabled {
        append_mcp_log(kind, data);
    }
}

/// Request failure: the user pressed Stop, or a one-line message for the log.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatError {
    Cancelled,
    Failed { message: String, http_code: u16, http_detail: String },
}

impl ChatError {
    fn msg(m: impl Into<String>) -> Self {
        ChatError::Failed { message: m.into(), http_code: 0, http_detail: String::new() }
    }
    pub fn message(&self) -> String {
        match self {
            ChatError::Cancelled => "Stopped".into(),
            ChatError::Failed { message, .. } => message.clone(),
        }
    }
}

impl std::fmt::Display for ChatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

/// Shared Stop flag for an in-flight request.
pub type CancelFlag = Arc<AtomicBool>;

/// One chat round's inputs (`ai_chat_completion` keyword arguments).
#[derive(Clone, Debug, Default)]
pub struct ChatRequest {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub api_key_env: String,
    pub preset: String,
    pub tls_verify: bool,
    pub timeout_s: f64,
    pub messages: Vec<Value>,
    pub tools: Vec<Value>,
    pub max_tokens: Option<i64>,
    pub response_language: String,
    pub log_mcp: bool,
}

impl ChatRequest {
    pub fn from_settings(s: &settings::ActiveSettings) -> Self {
        ChatRequest {
            base_url: s.base_url.clone(),
            model: s.model.clone(),
            api_key: s.api_key.clone(),
            api_key_env: s.api_key_env.clone(),
            preset: s.preset.clone(),
            tls_verify: s.tls_verify,
            timeout_s: settings::CHAT_TIMEOUT_S,
            ..Default::default()
        }
    }
}

/// `{"content", "tool_calls", "message", "usage"}`.
#[derive(Clone, Debug, Default)]
pub struct ChatTurn {
    pub content: String,
    pub tool_calls: Vec<Value>,
    pub message: Value,
    pub usage: (i64, i64, i64),
}

impl ChatTurn {
    pub fn to_value(&self) -> Value {
        json!({
            "content": self.content,
            "tool_calls": self.tool_calls,
            "message": self.message,
            "usage": {"prompt_tokens": self.usage.0, "completion_tokens": self.usage.1, "total_tokens": self.usage.2},
        })
    }
}

// ---- error text -----------------------------------------------------------

static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static MESSAGE_FIELD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#""message"\s*:\s*"((?:\\.|[^"\\])*)""#).unwrap());

/// `summarize_ai_http_error_detail`.
pub fn summarize_http_error_detail(detail: &str) -> String {
    let text = strip(detail);
    if text.is_empty() {
        return String::new();
    }
    let head = lower(strip(&text.chars().take(64).collect::<String>()));
    if head.starts_with("<!doctype") || head.starts_with("<html") {
        return String::new();
    }
    let data: Option<Value> = serde_json::from_str(text).ok().or_else(|| {
        let start = [text.find('{'), text.find('[')].into_iter().flatten().min()?;
        serde_json::from_str(&text[start..]).ok()
    });
    fn walk(o: &Value) -> String {
        match o {
            Value::Array(a) if !a.is_empty() => walk(&a[0]),
            Value::Object(_) => {
                match o.get("error") {
                    Some(Value::String(s)) if !strip(s).is_empty() => return strip(s).into(),
                    Some(e @ Value::Object(_)) => {
                        let m = super::first_truthy_str(e, &["message", "msg"]);
                        if !m.is_empty() {
                            return strip(&m).into();
                        }
                    }
                    _ => {}
                }
                strip(&super::first_truthy_str(o, &["message", "msg"])).into()
            }
            Value::String(s) => strip(s).into(),
            _ => String::new(),
        }
    }
    let mut msg = data.as_ref().map(walk).unwrap_or_default();
    if msg.is_empty() {
        if let Some(c) = MESSAGE_FIELD_RE.captures(text) {
            msg = serde_json::from_str::<String>(&format!("\"{}\"", &c[1])).unwrap_or_else(|_| c[1].to_string());
        }
    }
    if msg.is_empty() {
        if text.starts_with('{') || text.starts_with('[') {
            return String::new();
        }
        msg = text.to_string();
    }
    let msg = strip(&WS_RE.replace_all(&msg, " ")).to_string();
    msg.chars().take(300).collect()
}

/// `format_ai_http_error`: `HTTP 503: <message>[. tip]`.
pub fn format_http_error(code: u16, detail: &str, reason: &str, tip: &str) -> String {
    let mut msg = summarize_http_error_detail(detail);
    if msg.is_empty() {
        msg = strip(reason).to_string();
    }
    if msg.is_empty() {
        msg = "request failed".into();
    }
    let mut text = format!("HTTP {code}: {msg}");
    let extra = strip(tip);
    if !extra.is_empty() {
        if !text.ends_with('.') {
            text.push('.');
        }
        text.push(' ');
        text.push_str(extra);
    }
    text
}

/// `_ai_http_error_tip`.
pub fn http_error_tip(code: u16, detail: &str, base_url: &str) -> String {
    let low = lower(detail);
    let host = lower(base_url);
    match code {
        401 | 403 => " Check authentication (Settings → AI → Sign in or API key, \
                      or OPENAI_API_KEY / GEMINI_API_KEY / OLLAMA_API_KEY)."
            .into(),
        400 if low.contains("valid api key")
            || (low.contains("api key") && low.contains("invalid"))
            || low.contains("multiple authentication") =>
        {
            let mut tip = String::from(
                " Paste a Gemini key from https://aistudio.google.com/apikey into \
                 Settings → AI → API key (OpenAI-compatible), without a Bearer prefix. \
                 Click OK to save, then Test again.",
            );
            if host.contains("generativelanguage") || host.contains("gemini") {
                tip.push_str(
                    " Use Bearer-only auth (AI Studio key). If the key starts with \
                     AQ., create a new key in AI Studio (non-AQ format) — Google's \
                     OpenAI-compat endpoint still rejects some AQ. keys. \
                     Do not use an OpenAI sk- key.",
                );
            }
            tip
        }
        429 => {
            let mut tip = String::from(
                " Rate/quota limit (RESOURCE_EXHAUSTED). Wait and retry, check \
                 https://aistudio.google.com/rate-limit (Gemini) or your provider dashboard.",
            );
            if host.contains("gemini") || host.contains("generativelanguage") || low.contains("gemini") {
                tip.push_str(
                    " Try model gemini-flash-lite-latest (or gemini-flash-latest). \
                     Free quota for a pinned version is often 0 or closed to new \
                     users — enable billing or switch model/project.",
                );
            }
            tip
        }
        404 => {
            let mut tip = String::from(" Check Base URL and model name for this provider.");
            if low.contains("no longer available") || low.contains("not found") {
                tip.push_str(
                    " For Gemini, prefer the rolling aliases gemini-flash-lite-latest \
                     or gemini-flash-latest; pinned versions are retired over time.",
                );
            }
            tip
        }
        _ => String::new(),
    }
}

fn ssl_error_tip(msg: &str, tls_verify: bool) -> String {
    let m = lower(msg);
    if (!m.contains("certificate") && !m.contains("ssl") && !m.contains("tls")) || !tls_verify {
        return String::new();
    }
    " The endpoint presents a self-signed or private CA certificate. \
     In Settings → AI enable Allow self-signed TLS for this preset \
     (desktop only — browsers cannot skip certificate checks; trust \
     the cert in the OS/browser, use http:// on a private LAN, or \
     use the Desktop app)."
        .into()
}

fn timeout_error_tip(timeout_s: f64) -> String {
    let secs = (timeout_s.round() as i64).max(1);
    format!(
        " Waited {secs}s for a non-streaming POST /chat/completions \
         (GET /models only lists ids and does not run the model). \
         First load of a large model is often slower — wait until it is warm \
         and retry, or Ask in the AI tab. Confirm with curl to the same URL \
         and body; if curl also hangs, the gateway's chat upstream is stuck. \
         Try curl with \"stream\": true if non-stream never returns."
    )
}

/// Python-style `[Errno N] reason` for an OS error, else the error text.
fn transport_reason(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Io(io) => {
            let s = io.to_string();
            // getaddrinfo failures: Python's socket.gaierror text.
            if let Some(rest) = s.strip_prefix("failed to lookup address information: ") {
                let errno = if cfg!(target_os = "macos") { 8 } else if cfg!(windows) { 11001 } else { -2 };
                return format!("[Errno {errno}] {rest}");
            }
            match io.raw_os_error() {
                Some(n) => {
                    let base = s.split(" (os error").next().unwrap_or(&s).to_string();
                    format!("[Errno {n}] {base}")
                }
                None => s,
            }
        }
        ureq::Error::HostNotFound => "[Errno 8] nodename nor servname provided, or not known".into(),
        other => other.to_string(),
    }
}

// ---- transport --------------------------------------------------------------

fn agent(timeout_s: f64, tls_verify: bool) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().disable_verification(!tls_verify).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs_f64(timeout_s.max(1.0))))
        .http_status_as_error(false)
        .tls_config(tls)
        .build()
        .into()
}

fn read_body(resp: &mut ureq::http::Response<ureq::Body>, cancel: Option<&CancelFlag>) -> Result<Vec<u8>, ChatError> {
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut out = vec![];
    let mut buf = [0u8; 16384];
    loop {
        if cancel.map_or(false, |c| c.load(Ordering::Relaxed)) {
            return Err(ChatError::Cancelled);
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) => {
                if cancel.map_or(false, |c| c.load(Ordering::Relaxed)) {
                    return Err(ChatError::Cancelled);
                }
                return Err(ChatError::msg(e.to_string()));
            }
        }
    }
    Ok(out)
}

fn cancelled(cancel: Option<&CancelFlag>) -> bool {
    cancel.map_or(false, |c| c.load(Ordering::Relaxed))
}

/// `ai_request_headers`: JSON plus `Authorization: Bearer` when a key is set.
/// Only the given key: one found here could be that of another provider.
fn with_auth<B>(mut req: ureq::RequestBuilder<B>, key: &str) -> ureq::RequestBuilder<B> {
    req = req.header("Content-Type", "application/json");
    let k = settings::normalize_api_key(key);
    if !k.is_empty() {
        req = req.header("Authorization", format!("Bearer {k}"));
    }
    req
}

struct Poster<'a> {
    url: String,
    url_base: String,
    key: String,
    req: &'a ChatRequest,
    cancel: Option<&'a CancelFlag>,
}

impl Poster<'_> {
    fn post(&self, body: &Value) -> Result<Value, ChatError> {
        let do_log = self.req.log_mcp || mcp_log_enabled();
        log_mcp("request", &json!({"url": self.url, "body": body}), do_log);
        let payload = pyjson::dumps(body, Opts::DEFAULT);
        let a = agent(self.req.timeout_s, self.req.tls_verify);
        let sent = with_auth(a.post(&self.url), &self.key).send(payload.as_bytes());
        let mut resp = match sent {
            Ok(r) => r,
            Err(e) => {
                if cancelled(self.cancel) {
                    return Err(ChatError::Cancelled);
                }
                if matches!(e, ureq::Error::Timeout(_)) {
                    return Err(ChatError::msg(format!(
                        "OpenAI-compatible request timed out after {:.0}s ({}).{}",
                        self.req.timeout_s,
                        self.url,
                        timeout_error_tip(self.req.timeout_s)
                    )));
                }
                let reason = transport_reason(&e);
                let tip = ssl_error_tip(&reason, self.req.tls_verify);
                return Err(ChatError::msg(format!("Cannot reach OpenAI-compatible API at {}.\n{reason}{tip}", self.url)));
            }
        };
        let status = resp.status();
        if !status.is_success() {
            let raw = read_body(&mut resp, None).unwrap_or_default();
            let detail: String = String::from_utf8_lossy(&raw).chars().take(400).collect();
            let reason = status.canonical_reason().unwrap_or("");
            log_mcp(
                "response_error",
                &json!({"url": self.url, "http_code": status.as_u16(), "detail": if detail.is_empty() { reason.to_string() } else { detail.clone() }}),
                do_log,
            );
            let tip = http_error_tip(status.as_u16(), &detail, &self.url_base);
            return Err(ChatError::Failed {
                message: format_http_error(status.as_u16(), &detail, reason, &tip),
                http_code: status.as_u16(),
                http_detail: detail,
            });
        }
        if cancelled(self.cancel) {
            return Err(ChatError::Cancelled);
        }
        let raw = read_body(&mut resp, self.cancel)?;
        let text = String::from_utf8(raw).map_err(|e| ChatError::msg(e.to_string()))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| ChatError::Failed { message: format!("{e}"), http_code: 0, http_detail: text.clone() })?;
        log_mcp("response", &parsed, do_log);
        Ok(parsed)
    }
}

const UNSUPPORTED_TOOLS: &[&str] = &[
    "does not support tools",
    "does not support function",
    "tool calling is not supported",
    "unsupported tool",
    "unknown field: tools",
    "unknown field \"tools\"",
    "unknown field 'tools'",
];

fn parse_turn(body: &Value) -> (String, Vec<Value>, Value) {
    let mut msg = json!({});
    let mut choice0 = json!({});
    if let Some(c) = body.get("choices").and_then(Value::as_array).and_then(|a| a.first()).filter(|c| c.is_object()) {
        choice0 = c.clone();
        if let Some(m) = c.get("message").filter(|m| m.is_object()) {
            msg = m.clone();
        } else if let Some(m) = body.get("message").filter(|m| m.is_object()) {
            msg = m.clone();
        }
    }
    let mut content = tools::assistant_message_text(&msg, &choice0);
    let mut calls = tools::extract_tool_calls(&msg);
    if calls.is_empty() {
        if let Some(tc) = choice0.get("tool_calls").filter(|t| super::truthy(t)) {
            calls = tools::extract_tool_calls(&json!({"tool_calls": tc}));
        }
    }
    let text_calls = tools::parse_tool_calls_from_text(&content);
    let calls = tools::merge_tool_calls(&calls, &text_calls);
    if !text_calls.is_empty() {
        content = tools::strip_parsed_tool_markup(&content);
    }
    if !calls.is_empty() {
        let src = msg.get("content").cloned().unwrap_or_else(|| json!(content));
        msg = tools::canonical_assistant_tool_message(&src, &calls);
    }
    (content, calls, msg)
}

/// `ai_chat_completion`: one non-streaming round, with the tools-unsupported,
/// malformed-function-call and empty-reply retries.
pub fn chat_completion(req: &ChatRequest, cancel: Option<&CancelFlag>) -> Result<ChatTurn, ChatError> {
    let url_base = normalize_base_url(&req.base_url);
    let url = format!("{url_base}/chat/completions");
    let model = {
        let m = strip(&req.model).to_string();
        if m.is_empty() { settings::DEFAULT_MODEL.to_string() } else { m }
    };
    let key = resolve_api_key(&req.api_key, &req.preset, &req.api_key_env);
    if key.is_empty() && !settings::is_local_host(&url_base) {
        return Err(ChatError::msg(prompt_text("api_key_required")));
    }
    if cancelled(cancel) {
        return Err(ChatError::Cancelled);
    }
    let mut messages = tools::normalize_tool_chat_messages(&req.messages);
    if tools::needs_gemini_thought_signatures(&url_base, &req.preset) {
        messages = tools::ensure_gemini_thought_signatures(&messages);
    }
    let mut payload = serde_json::Map::new();
    payload.insert("model".into(), json!(model));
    payload.insert("messages".into(), json!(messages));
    payload.insert("stream".into(), json!(false));
    if let Some(cap) = req.max_tokens.filter(|c| *c > 0) {
        payload.insert("max_tokens".into(), json!(cap));
    }
    let mut use_tools = !req.tools.is_empty();
    if use_tools {
        payload.insert("tools".into(), json!(req.tools));
    }
    let mut payload = Value::Object(payload);
    let poster = Poster { url, url_base, key, req, cancel };
    let mut body = match poster.post(&payload) {
        Ok(b) => b,
        Err(ChatError::Failed { message, http_code, http_detail }) => {
            let detail = lower(if http_detail.is_empty() { &message } else { &http_detail });
            let unsupported = UNSUPPORTED_TOOLS.iter().any(|s| detail.contains(s));
            if use_tools && matches!(http_code, 400 | 404 | 422) && unsupported {
                if let Some(o) = payload.as_object_mut() {
                    o.shift_remove("tools");
                    o.shift_remove("tool_choice");
                }
                use_tools = false;
                poster.post(&payload)?
            } else {
                return Err(ChatError::Failed { message, http_code, http_detail });
            }
        }
        Err(e) => return Err(e),
    };
    let (mut content, mut calls, mut msg) = parse_turn(&body);
    let with_nudge = |base: &Value, nudge_key: &str, drop_tools: bool| {
        let mut b = base.clone();
        if drop_tools {
            if let Some(o) = b.as_object_mut() {
                o.shift_remove("tools");
                o.shift_remove("tool_choice");
            }
        }
        let mut m = messages.clone();
        m.push(json!({"role": "user", "content": with_language_reminder(&prompt_text(nudge_key), &req.response_language)}));
        b["messages"] = json!(m);
        b
    };
    if content.is_empty() && calls.is_empty() {
        if tools::is_malformed_function_call_finish(&body) && use_tools {
            let fallback = with_nudge(&payload, "malformed_function_call_nudge", true);
            body = poster.post(&fallback)?;
            use_tools = false;
        } else {
            body = poster.post(&payload)?;
        }
        (content, calls, msg) = parse_turn(&body);
    }
    if content.is_empty() && calls.is_empty() && use_tools {
        let nudge = with_nudge(&payload, "empty_reply_nudge", false);
        body = poster.post(&nudge)?;
        (content, calls, msg) = parse_turn(&body);
    }
    if content.is_empty() && calls.is_empty() {
        return Err(ChatError::msg(tools::empty_chat_completion_error(&body, use_tools)));
    }
    Ok(ChatTurn { content, tool_calls: calls, message: msg, usage: tools::chat_usage_from_response(&body) })
}

/// `ai_list_models`: ids from `GET /models`.
pub fn list_models(base_url: &str, api_key: &str, timeout_s: f64, tls_verify: bool, log: bool) -> Result<Vec<String>, String> {
    let url = format!("{}/models", normalize_base_url(base_url));
    let do_log = log || mcp_log_enabled();
    log_mcp("request", &json!({"method": "GET", "url": url}), do_log);
    let a = agent(timeout_s, tls_verify);
    let res = with_auth(a.get(&url), api_key).call();
    let fail = |e: String| {
        log_mcp("response_error", &json!({"method": "GET", "url": url, "error": e}), do_log);
        let tip = ssl_error_tip(&e, tls_verify);
        format!("Cannot list models at {url}: {e}{tip}")
    };
    // urllib wraps transport failures: "<urlopen error [Errno 61] Connection refused>".
    let mut resp = res.map_err(|e| fail(format!("<urlopen error {}>", transport_reason(&e))))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(fail(format!("HTTP Error {}: {}", status.as_u16(), status.canonical_reason().unwrap_or(""))));
    }
    let raw = read_body(&mut resp, None).map_err(|e| fail(e.message()))?;
    let body: Value = serde_json::from_slice(&raw).map_err(|e| fail(e.to_string()))?;
    log_mcp("response", &json!({"url": url, "body": body}), do_log);
    Ok(body
        .get("data")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(|m| get_str(m, "id")).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default())
}

fn model_id(name: &str) -> &str {
    let n = strip(name);
    if n.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("models/")) { &n[7..] } else { n }
}

/// `match_model_name`: served name for *requested* (`name` ↔ `name:tag`, `models/` prefix).
pub fn match_model_name(requested: &str, available: &[String]) -> Option<String> {
    let want = model_id(requested);
    if want.is_empty() {
        return None;
    }
    let names: Vec<&String> = available.iter().filter(|n| !n.is_empty()).collect();
    if names.iter().any(|n| n.as_str() == want) {
        return Some(want.to_string());
    }
    let want_base = want.split(':').next().unwrap_or(want);
    for n in names {
        let served = model_id(n);
        if served == want || served.starts_with(&format!("{want}:")) {
            return Some(n.clone());
        }
        let served_base = served.split(':').next().unwrap_or(served);
        if served_base == want || (!want.contains(':') && served_base == want_base) {
            return Some(n.clone());
        }
    }
    None
}

/// `ai_error_is_retryable` (live benchmark retries).
pub fn error_is_retryable(err: &ChatError) -> bool {
    let ChatError::Failed { message, http_code, .. } = err else { return false };
    let low = lower(message);
    if low.contains(&lower(&prompt_text("api_key_required"))) {
        return false;
    }
    if matches!(http_code, 401 | 403 | 404) || ["http 401", "http 403", "http 404"].iter().any(|s| low.contains(s)) {
        return false;
    }
    if matches!(http_code, 408 | 409 | 425 | 429 | 500 | 502 | 503 | 504) {
        return true;
    }
    const T: &[&str] = &[
        "try again", "high demand", "unavailable", "overloaded", "temporarily", "resource_exhausted", "rate limit",
        "timed out", "timeout", "cannot reach", "connection", "reset by peer", "empty reply", "empty (no text",
    ];
    if T.iter().any(|s| low.contains(s)) {
        return true;
    }
    *http_code != 400
}

// ---- Settings → AI → Test connection ----------------------------------------

/// `CAPABILITY_CHAT_PROBE`.
pub const CAPABILITY_CHAT_PROBE: &str = r#"Reply with JSON only: {"ok":true}"#;

/// `capability_probe_body`.
pub fn capability_probe_body(model: &str) -> Value {
    let tool = |name: &str, desc: &str| {
        json!({"type": "function", "function": {"name": name, "description": desc,
            "parameters": {"type": "object", "properties": {}}}})
    };
    json!({
        "model": strip(model),
        "stream": false,
        "messages": [{"role": "user", "content": "If you can call tools, call btf_ping then btf_pong. Otherwise reply PONG."}],
        "tools": [
            tool("btf_ping", "Capability probe. Call this once if you support tools."),
            tool("btf_pong", "Second capability probe. Call after btf_ping if you can chain tools."),
        ],
        "max_tokens": 64,
    })
}

fn first_message(body: &Value) -> Option<&serde_json::Map<String, Value>> {
    body.get("choices")?.as_array()?.first()?.get("message")?.as_object()
}

/// `tool_calling_from_chat_response`.
pub fn tool_calling_from_chat_response(body: &Value) -> Option<bool> {
    let msg = first_message(body)?;
    let calls = msg.get("tool_calls").filter(|v| super::truthy(v)).or_else(|| msg.get("function_call"));
    if calls.map_or(false, super::truthy) {
        return Some(true);
    }
    let content = msg.get("content").map(pyjson::py_str).unwrap_or_default();
    if !msg.get("content").map_or(false, super::truthy) || strip(&content).is_empty() {
        return None;
    }
    Some(false)
}

fn count_tool_calls(body: &Value) -> Option<usize> {
    let msg = first_message(body)?;
    let mut n = msg.get("tool_calls").and_then(Value::as_array).map_or(0, Vec::len);
    if msg.get("function_call").map_or(false, super::truthy) {
        n = n.max(1);
    }
    if n > 0 {
        return Some(n);
    }
    let content = msg.get("content").filter(|v| super::truthy(v)).map(pyjson::py_str).unwrap_or_default();
    if !strip(&content).is_empty() {
        return Some(0);
    }
    None
}

static FENCE_OPEN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^```(?:json)?\s*").unwrap());
static FENCE_CLOSE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*```$").unwrap());
static BRACE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\{[^{}]+\}").unwrap());

fn structured_output_from_text(text: &str) -> bool {
    let mut src = strip(text).to_string();
    if src.starts_with("```") {
        src = FENCE_OPEN_RE.replace(&src, "").into_owned();
        src = FENCE_CLOSE_RE.replace(&src, "").into_owned();
    }
    match serde_json::from_str::<Value>(&src) {
        Ok(v) => v.is_object(),
        Err(_) => BRACE_RE
            .find(&src)
            .and_then(|m| serde_json::from_str::<Value>(m.as_str()).ok())
            .map_or(false, |v| v.is_object()),
    }
}

/// `merge_live_capability`.
fn merge_live_capability(cap: &mut serde_json::Map<String, Value>, chat_text: &str, tool_body: Option<&Value>, tool_ok: Option<bool>) {
    if structured_output_from_text(chat_text) {
        cap.insert("structured_output".into(), json!("yes"));
        cap.insert("source".into(), json!("live"));
    } else if !strip(chat_text).is_empty() {
        cap.insert("structured_output".into(), json!("no"));
        cap.insert("source".into(), json!("live"));
    }
    let n = tool_body.and_then(count_tool_calls);
    if tool_ok == Some(true) || n.map_or(false, |n| n >= 1) {
        cap.insert("tool_calling".into(), json!("yes"));
        cap.insert("multi_tool_chaining".into(), json!(if n.unwrap_or(0) >= 2 { "yes" } else { "partial" }));
        cap.insert("source".into(), json!("live"));
    } else if tool_ok == Some(false) || n == Some(0) {
        cap.insert("tool_calling".into(), json!("no"));
        cap.insert("multi_tool_chaining".into(), json!("no"));
        cap.insert("source".into(), json!("live"));
    }
}

static SMALL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(^|[^\d])([1-3]b)\b").unwrap());
static LARGE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"([7-9]b|\d{2,}b)\b").unwrap());

/// `infer_model_capabilities` (heuristic card from the model id).
pub fn infer_model_capabilities(model_name: &str, endpoint_is_local: bool) -> serde_json::Map<String, Value> {
    let name = lower(strip(model_name));
    let cloud = !endpoint_is_local
        || ["gpt-", "gemini", "claude", "kimi", "moonshot", "deepseek", "grok", "o1", "o3"].iter().any(|k| name.contains(k));
    let small = SMALL_RE.is_match(&name) || name.contains("mini") || name.contains("phi");
    let large_local = LARGE_RE.is_match(&name);
    let yes = cloud || large_local;
    let v = json!({
        "ok": true,
        "model": strip(model_name),
        "chat": "yes",
        "structured_output": if yes { "yes" } else { "partial" },
        "tool_calling": if yes { "yes" } else if small { "partial" } else { "unknown" },
        "multi_tool_chaining": if yes { "yes" } else { "partial" },
        "long_context": if cloud { "yes" } else { "partial" },
        "complex_reasoning": if cloud { "yes" } else { "partial" },
        "recommended": if small { "qwen2.5:7b (or larger) for Investigation" } else { "" },
        "source": "heuristic",
    });
    v.as_object().cloned().unwrap_or_default()
}

/// `format_capability_report`.
pub fn format_capability_report(cap: &serde_json::Map<String, Value>) -> String {
    let g = |k: &str| {
        let v = cap.get(k).map(pyjson::py_str).unwrap_or_default();
        match v.as_str() {
            "yes" => "✓".to_string(),
            "partial" => "△".to_string(),
            "no" => "✗".to_string(),
            "unknown" => "?".to_string(),
            _ => v,
        }
    };
    let mut lines = vec![
        "Model capability".to_string(),
        String::new(),
        format!("{} Chat", g("chat")),
        format!("{} Structured output", g("structured_output")),
        format!("{} Tool calling", g("tool_calling")),
        format!("{} Multi-tool chaining", g("multi_tool_chaining")),
        format!("{} Long context", g("long_context")),
        format!("{} Complex reasoning", g("complex_reasoning")),
    ];
    let rec = cap.get("recommended").map(pyjson::py_str).unwrap_or_default();
    if !strip(&rec).is_empty() {
        lines.push(String::new());
        lines.push(format!("Recommended: {}", strip(&rec)));
    }
    lines.join("\n")
}

/// `ai_test_connection`: list models, a tiny chat probe, then a tool-calling
/// probe. `on_progress` gets the "1/3 …" lines.
pub fn test_connection(
    base_url: &str,
    model: &str,
    api_key: &str,
    preset_id: &str,
    api_key_env: &str,
    tls_verify: bool,
    log: bool,
    on_progress: &dyn Fn(String),
) -> Result<String, String> {
    let timeout_s = settings::TEST_TIMEOUT_S;
    let do_log = log || mcp_log_enabled();
    let url_base = normalize_base_url(base_url);
    let model_name = {
        let m = strip(if model.is_empty() { settings::DEFAULT_MODEL } else { model }).to_string();
        if m.is_empty() { settings::DEFAULT_MODEL.to_string() } else { m }
    };
    let key = resolve_api_key(api_key, preset_id, api_key_env);
    if key.is_empty() && !settings::is_local_host(&url_base) {
        return Err(prompt_text("api_key_required").to_string());
    }
    on_progress(format!("1/3 Listing models at {url_base}…"));
    let mut listing_note = "";
    let served = match list_models(&url_base, &key, settings::LIST_MODELS_TIMEOUT_S.min(timeout_s), tls_verify, do_log) {
        Ok(s) => s,
        Err(e) => {
            if settings::is_local_host(&url_base) {
                let wrong_root = if url_base != settings::DEFAULT_BASE_URL {
                    format!(" For a default Ollama install use {} (OpenAI-compatible endpoint).", settings::DEFAULT_BASE_URL)
                } else {
                    String::new()
                };
                return Err(format!("{e} Is `ollama serve` running?{wrong_root}"));
            }
            listing_note = " (model list unavailable)";
            vec![]
        }
    };
    if !served.is_empty() && match_model_name(&model_name, &served).is_none() {
        let listing = served.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
        let more = if served.len() > 12 { format!(" … +{} more", served.len() - 12) } else { String::new() };
        return Err(format!(
            "Model {} is not served at {url_base}. Available: {listing}{more}.",
            crate::compare::pyfmt::str_repr(&model_name)
        ));
    }
    let chat_url = format!("{url_base}/chat/completions");
    on_progress(format!("2/3 Chat probe with {model_name} (first load can take a while)…"));
    let post = |body: &Value, secs: f64| -> Result<Value, String> {
        log_mcp("request", &json!({"url": chat_url, "body": body}), do_log);
        let a = agent(secs, tls_verify);
        let payload = pyjson::dumps(body, Opts::DEFAULT);
        let mut resp = match with_auth(a.post(&chat_url), &key).send(payload.as_bytes()) {
            Ok(r) => r,
            Err(e) => {
                let reason = if matches!(e, ureq::Error::Timeout(_)) { "timed out".to_string() } else { transport_reason(&e) };
                log_mcp("response_error", &json!({"url": chat_url, "error": reason}), do_log);
                let mut tip = ssl_error_tip(&reason, tls_verify);
                if matches!(e, ureq::Error::Timeout(_)) {
                    tip += &timeout_error_tip(secs);
                }
                return Err(format!("Chat probe failed at {chat_url}: <urlopen error {reason}>{tip}"));
            }
        };
        let status = resp.status();
        if !status.is_success() {
            let raw = read_body(&mut resp, None).unwrap_or_default();
            let detail: String = String::from_utf8_lossy(&raw).chars().take(300).collect();
            let reason = status.canonical_reason().unwrap_or("");
            log_mcp(
                "response_error",
                &json!({"url": chat_url, "http_code": status.as_u16(), "detail": if detail.is_empty() { reason.to_string() } else { detail.clone() }}),
                do_log,
            );
            let tip = http_error_tip(status.as_u16(), &detail, &url_base);
            return Err(format_http_error(status.as_u16(), &detail, reason, &tip));
        }
        let raw = read_body(&mut resp, None).map_err(|e| format!("Chat probe failed at {chat_url}: {}", e.message()))?;
        let body: Value = serde_json::from_slice(&raw).map_err(|e| format!("Chat probe failed at {chat_url}: {e}"))?;
        log_mcp("response", &json!({"url": chat_url, "body": body}), do_log);
        Ok(body)
    };
    let probe = json!({
        "model": model_name,
        "stream": false,
        "messages": [{"role": "user", "content": CAPABILITY_CHAT_PROBE}],
        "max_tokens": 24,
    });
    let body = post(&probe, timeout_s)?;
    let reply = first_message(&body)
        .and_then(|m| m.get("content"))
        .filter(|v| super::truthy(v))
        .map(|v| strip(&pyjson::py_str(v)).to_string())
        .unwrap_or_default();
    let note = if reply.is_empty() {
        String::new()
    } else {
        format!(" Probe reply: {}.", crate::compare::pyfmt::str_repr(&reply.chars().take(40).collect::<String>()))
    };
    on_progress(format!("3/3 Tool-calling probe with {model_name}…"));
    let probe_body = post(&capability_probe_body(&model_name), timeout_s.min(20.0)).ok();
    let tool_ok = probe_body.as_ref().and_then(tool_calling_from_chat_response);
    // infer_model_capability → merge_live_capability (twice, as in Python).
    let mut cap = infer_model_capabilities(&model_name, true);
    cap.insert("chat".into(), json!("yes"));
    match tool_ok {
        Some(true) => {
            cap.insert("tool_calling".into(), json!("yes"));
        }
        Some(false) => {
            cap.insert("tool_calling".into(), json!("partial"));
        }
        None => {}
    }
    merge_live_capability(&mut cap, &reply, probe_body.as_ref(), tool_ok);
    merge_live_capability(&mut cap, &reply, probe_body.as_ref(), tool_ok);
    let cap_txt = format_capability_report(&cap);
    Ok(format!(
        "Connected to {url_base}. Model {model_name} ready{listing_note}.{note}{}",
        if cap_txt.is_empty() { String::new() } else { format!("\n\n{cap_txt}") }
    ))
}

#[cfg(test)]
mod name_tests {
    use super::*;

    /// (Tells something when `OPENAI_API_KEY` is set.)
    #[test]
    fn no_key_of_another_provider_is_sent() {
        let auth = |key: &str| {
            let req = with_auth(agent(1.0, true).get("https://generativelanguage.googleapis.com/v1beta/openai/models"), key);
            req.headers_ref().unwrap().get("Authorization").map(|v| v.to_str().unwrap().to_string())
        };
        assert_eq!(auth(""), None);
        assert_eq!(auth(" Bearer abc ").as_deref(), Some("Bearer abc"));
    }

    #[test]
    fn model_names_in_any_script() {
        assert_eq!(model_id("模型模型"), "模型模型");
        assert_eq!(model_id(" Models/模型"), "模型");
        assert_eq!(match_model_name("模型模型", &["models/模型模型".into()]).as_deref(), Some("models/模型模型"));
    }
}
