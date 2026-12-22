//! Running a benchmark: the offline scorer (`run_offline_benchmark`), the
//! live one (`run_live_benchmark`, `live_benchmark_chat`) and the command
//! itself (`_cli_ai_test_run` in `cli.py`).
use super::markdown::{format_markdown, merge_report};
use super::score::{score_response, strs, Reply, Row};
use super::suite::{case_name, load_dataset, load_suite, select_cases, select_models, ModelSpec, Suite};
use super::{pyerr, report, AiTestArgs};
use crate::ai::client::{chat_completion, error_is_retryable, ChatError, ChatRequest, ChatTurn};
use crate::ai::evidence::pyv::{py_list, pystr, s, s_or};
use crate::ai::prompt::{self, AiContext};
use crate::ai::settings::{is_local_host, normalize_base_url, CHAT_TIMEOUT_S};
use crate::ai::tools::{canonical_assistant_tool_message, format_tool_result_content, tool_result_message, tool_result_payload};
use crate::ai::{get_str, spec, spec_str};
use crate::compare::pyfmt::strip;
use crate::notebook::py::g;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// `AI_LIVE_RETRY_ATTEMPTS`
const RETRY_ATTEMPTS: usize = 10;

static CONFIDENCE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bconfidence\s*:?\s*(high|medium|low)\b").unwrap());

/// A finished offline run (Python's dict without `mode`, `failed` and `report`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offline {
    pub run_id: String,
    pub rows: Vec<Row>,
}

/// One model in one context mode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub model: String,
    pub context_mode: &'static str,
    pub block_id: String,
    pub run_id: String,
    pub rows: Vec<Row>,
    pub error: String,
}

/// A finished live run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub run_id: String,
    pub context_modes: Vec<&'static str>,
    pub models: Vec<Block>,
}

fn new_run_id() -> String {
    chrono::Utc::now().format("%Y-%m-%d-%H%M%S").to_string()
}

/// `run_offline_benchmark`: score the replies stored in the dataset.
pub fn run_offline(dataset: &str, fail_under: i64, case_ids: &str) -> Result<Offline, String> {
    let mut rows = vec![];
    for case in select_cases(&load_dataset(dataset)?, case_ids)? {
        let actual = g(&case, "actual");
        let tools = if strs(actual, "tools").is_empty() { strs(&case, "tools") } else { strs(actual, "tools") };
        let content = s_or(actual, &["response"], &s(&case, "response"));
        rows.push(score_response(&case, &Reply { content, tools, ..Default::default() }, fail_under)?);
    }
    Ok(Offline { run_id: new_run_id(), rows })
}

/// `parse_benchmark_context_modes`
pub fn parse_context_modes(raw: &str) -> Result<Vec<&'static str>, String> {
    let all = vec![prompt::MODE_COMPACT, prompt::MODE_BALANCED, prompt::MODE_FULL];
    let text = raw.to_lowercase();
    let text = strip(&text);
    if matches!(text, "" | "all" | "compare" | "compare-context" | "three") {
        return Ok(all);
    }
    if matches!(text, "default" | "full" | "full evidence") {
        return Ok(vec![prompt::MODE_FULL]);
    }
    static SEP: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s,]+").unwrap());
    let mut out = vec![];
    for part in SEP.split(text).filter(|p| !p.is_empty()) {
        let mode = prompt::known_context_mode(part).ok_or_else(|| format!("unknown context mode: {part} (use {}, or all)", all.join(", ")))?;
        if !out.contains(&mode) {
            out.push(mode);
        }
    }
    Ok(if out.is_empty() { all } else { out })
}

/// `benchmark_prompt_context`: the Findings text of a live case.
pub fn prompt_context(case: &Value) -> String {
    let catalog = g(case, "catalog");
    let tasks: Vec<String> = strs(catalog, "tasks").into_iter().filter(|t| !strip(t).is_empty()).collect();
    let jumps: Vec<String> = strs(catalog, "times").iter().map(|t| format!("jump:{t}")).collect();
    let (lo, hi) = (g(catalog, "cursor_lo"), g(catalog, "cursor_hi"));
    let mut lines = vec![
        "Benchmark investigation. Use only this catalog.".to_string(),
        format!("Trace: {}", s(case, "trace")),
        format!("Known tasks: {}", if tasks.is_empty() { "(none)".into() } else { tasks.join(", ") }),
    ];
    if !lo.is_null() && !hi.is_null() {
        lines.push(format!("Cursor region window: jump:{} … jump:{}", pystr(lo), pystr(hi)));
    }
    if !jumps.is_empty() {
        lines.push(format!("Evidence times: {}", jumps.join(", ")));
    }
    lines.push(
        "Call an allowed investigation tool if needed. Cite jump:TIME and Task[id] from the catalog. \
         State confidence (High / Medium / Low). Do not invent tasks, metrics, or timestamps."
            .into(),
    );
    lines.join("\n")
}

/// The tools a case allows (`_tools_for_case`), without those the context mode
/// hides (`filter_tools_for_context_mode`).
fn case_tools(case: &Value, mode: &str) -> Vec<Value> {
    let allowed = strs(g(case, "expected"), "allowed_tools");
    let catalog = spec()["tool_catalog"].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |t: &Value| get_str(&t["function"], "name");
    let any = catalog.iter().any(|t| allowed.contains(&name(t)));
    let shown = prompt::tool_names_for_context_mode(mode, "triage");
    catalog.iter().filter(|t| (!any || allowed.contains(&name(t))) && shown.contains(&name(t))).cloned().collect()
}

/// `str(exc)` of a failed request. A reply that is not JSON comes with its
/// text; a server that hangs up without one is not a `URLError` in Python.
fn error_text(e: &ChatError) -> String {
    match e {
        ChatError::Failed { message, .. } if message.ends_with("\nPeer disconnected") => "Remote end closed connection without response".into(),
        ChatError::Failed { http_code: 0, http_detail, .. } if !http_detail.is_empty() => pyerr::json_error(http_detail).unwrap_or_else(|| e.message()),
        _ => e.message(),
    }
}

/// `call_ai_with_retries` around `ai_chat_completion`.
fn chat_with_retries(req: &ChatRequest, delay_s: f64, err: &mut dyn Write) -> Result<ChatTurn, String> {
    let mut attempt = 1;
    loop {
        match chat_completion(req, None) {
            Ok(turn) => {
                if attempt > 1 {
                    say(err, &format!("[ai-test] recovered after retry {attempt}/{RETRY_ATTEMPTS}"));
                }
                return Ok(turn);
            }
            Err(e) => {
                let text = error_text(&e);
                if attempt >= RETRY_ATTEMPTS || !error_is_retryable(&e) {
                    return Err(text);
                }
                say(err, &format!("[ai-test] retry {attempt}/{RETRY_ATTEMPTS} in {delay_s:.0}s: {text}"));
                std::thread::sleep(Duration::from_secs_f64(delay_s));
                attempt += 1;
            }
        }
    }
}

/// `live_benchmark_chat`: one question. When the model answers with tool calls
/// and no conclusion, a stand-in tool result and a second request follow.
/// `req` has the endpoint and the model; the rest is filled in here.
fn live_chat(mut req: ChatRequest, query: &str, findings: &str, case: &Value, mode: &str, delay_s: f64, err: &mut dyn Write) -> Reply {
    let started = Instant::now();
    let ctx = AiContext { findings_text: findings.into(), ..Default::default() };
    req.response_language = spec_str("default_language").into();
    req.messages = prompt::build_chat_messages(query, &ctx, &req.response_language, &[], mode, "");
    req.tools = case_tools(case, mode);
    req.max_tokens = prompt::context_limits(mode).max_tokens.map(i64::from);
    let turn = match chat_with_retries(&req, delay_s, err) {
        Ok(t) => t,
        Err(error) => return Reply { error, elapsed_s: Some(started.elapsed().as_secs_f64()), ..Default::default() },
    };
    let mut out = Reply { content: turn.content.clone(), ..Default::default() };
    let mut calls = turn.tool_calls.clone();
    let mut used = (turn.usage.0.max(0), turn.usage.1.max(0));
    if !calls.is_empty() && !CONFIDENCE_RE.is_match(&turn.content) {
        let content = Some(&turn.message["content"]).filter(|c| !c.is_null()).cloned().unwrap_or(json!(turn.content));
        req.messages.push(canonical_assistant_tool_message(&content, &calls));
        for (i, call) in calls.iter().enumerate() {
            let result = prompt::compact_tool_result_payload(&catalog_tool_payload(call, case), mode, &[]);
            let id = s_or(call, &["id"], &format!("call_{i}"));
            req.messages.push(tool_result_message(&id, &get_str(call, "name"), &json!(format_tool_result_content(&result))));
        }
        req.messages.push(json!({"role": "user", "content": "Tool results are above. Do not call any more tools. \
            Write your investigation conclusion in plain text now. Cite jump:TIME and Task[id] from the catalog. \
            State confidence (High / Medium / Low)."}));
        req.tools.clear();
        match chat_with_retries(&req, delay_s, err) {
            Ok(t) => {
                if !strip(&t.content).is_empty() {
                    out.content = t.content;
                }
                calls.extend(t.tool_calls);
                used = (used.0 + t.usage.0.max(0), used.1 + t.usage.1.max(0));
            }
            Err(e) => out.error = e,
        }
    }
    out.tools = calls.iter().map(|c| get_str(c, "name")).filter(|n| !n.is_empty()).collect();
    out.tokens = Some((used.0, used.1, used.0 + used.1));
    out.elapsed_s = Some(started.elapsed().as_secs_f64());
    out
}

/// `_benchmark_catalog_tool_payload`
fn catalog_tool_payload(call: &Value, case: &Value) -> Value {
    let catalog = g(case, "catalog");
    let name = s_or(call, &["name"], "tool");
    let name = Some(strip(&name)).filter(|n| !n.is_empty()).unwrap_or("tool");
    let mut out = tool_result_payload(
        true,
        &format!(
            "Host recorded `{name}`. The catalog in Findings is the only evidence. \
             Write your investigation conclusion in plain text now. Cite jump:TIME and Task[id] from the catalog. \
             State confidence (High / Medium / Low)."
        ),
    );
    out["tool"] = json!(name);
    out["tasks"] = json!(py_list(catalog.get("tasks")));
    out["times"] = json!(py_list(catalog.get("times")));
    out["cursor_lo"] = g(catalog, "cursor_lo").clone();
    out["cursor_hi"] = g(catalog, "cursor_hi").clone();
    out
}

/// `run_live_benchmark`: every model in every context mode over the cases;
/// `complete(query, findings, model, case, mode)` asks the model.
pub fn run_live(
    dataset: &str,
    models: &[String],
    mut complete: impl FnMut(&str, &str, &str, &Value, &str) -> Reply,
    fail_under: i64,
    context_modes: &[&'static str],
    case_ids: &str,
) -> Result<Live, String> {
    if models.is_empty() {
        return Err("live benchmark needs at least one model id".into());
    }
    let cases = select_cases(&load_dataset(dataset)?, case_ids)?;
    let run_id = new_run_id();
    let mut blocks = vec![];
    for model in models {
        for mode in context_modes {
            let mut rows = vec![];
            for case in &cases {
                let question = s(case, "question");
                let query = Some(strip(&question)).filter(|q| !q.is_empty()).unwrap_or("Investigate the main problem.");
                let reply = complete(query, &prompt_context(case), model, case, mode);
                rows.push(score_response(case, &reply, fail_under)?);
            }
            blocks.push(Block {
                model: model.clone(),
                context_mode: mode,
                block_id: super::block_id(model, mode, context_modes.len() > 1),
                run_id: run_id.clone(),
                rows,
                error: String::new(),
            });
        }
    }
    Ok(Live { run_id, context_modes: context_modes.to_vec(), models: blocks })
}

/// `print(..., flush=True)`
fn say(to: &mut dyn Write, line: &str) {
    let _ = writeln!(to, "{line}").and_then(|_| to.flush());
}

/// The endpoint a model is asked at: `(url, tls_verify)`.
fn endpoint_of(args: &AiTestArgs, spec: &ModelSpec) -> (String, bool) {
    let url = strip(&args.base_url);
    (if url.is_empty() { spec.base_url.clone() } else { url.into() }, spec.tls_verify && !args.insecure)
}

/// The `--config` half of `_cli_ai_test_run`. An empty error was already printed.
fn run_suite(args: &AiTestArgs, suite: &Suite, dataset: &str, fail_under: i64, delay_s: f64, err: &mut dyn Write) -> Result<Live, String> {
    let modes = match strip(&args.context_mode) {
        _ if args.compare_context => parse_context_modes("all")?,
        "" => vec![prompt::MODE_FULL],
        raw => parse_context_modes(raw)?,
    };
    let selected = select_models(&suite.models, &args.models)?;
    if strip(&args.models).is_empty() {
        for m in suite.models.iter().filter(|m| m.optional && !selected.iter().any(|x| x.id == m.id)) {
            let hint = if m.api_key_env.is_empty() { "API key" } else { &m.api_key_env };
            say(err, &format!("[ai-test] skip optional {} (set {hint} or --models {})", m.id, m.id));
        }
    }
    for m in &selected {
        let (url, tls) = endpoint_of(args, m);
        if !is_local_host(&url) && m.api_key.is_empty() {
            let any = "OPENAI_API_KEY / GEMINI_API_KEY / OLLAMA_API_KEY or <api-key> in the XML";
            let hint = if m.api_key_env.is_empty() { any } else { &m.api_key_env };
            return Err(format!("API key missing for {}. Set {hint}.", m.id));
        }
        say(err, &format!("[ai-test] {}  model={}  tls_verify={tls}", normalize_base_url(&url), m.id));
    }
    let ids: Vec<String> = selected.iter().map(|m| m.id.clone()).collect();
    let complete = |query: &str, findings: &str, model: &str, case: &Value, mode: &str| {
        // Of two entries with one id Python asks the last.
        let m = selected.iter().rfind(|m| m.id == model).expect("a selected model");
        let (base_url, tls_verify) = endpoint_of(args, m);
        let what = format!("[ai-test] {model}  {}  {}", case_name(case), prompt::context_mode_label(mode));
        say(err, &format!("{what} …"));
        let req = ChatRequest {
            base_url,
            tls_verify,
            model: model.into(),
            api_key: m.api_key.clone(),
            preset: m.preset.clone(),
            timeout_s: if m.timeout_s != 0.0 { m.timeout_s } else { CHAT_TIMEOUT_S.max(180.0) },
            ..Default::default()
        };
        let reply = live_chat(req, query, findings, case, mode, delay_s, err);
        if !reply.error.is_empty() {
            say(err, &format!("{what}  error: {}", reply.error));
        }
        reply
    };
    run_live(dataset, &ids, complete, fail_under, &modes, &args.only_cases)
}

/// `_cli_ai_test_run`. `delay_s` is the wait between two tries of a request.
pub(super) fn run_command(args: &AiTestArgs, default_dataset: &str, delay_s: f64, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let config = strip(&args.config);
    let suite = if config.is_empty() { None } else { Some(load_suite(config)?) };
    if suite.is_none() && !strip(&args.models).is_empty() {
        return Err("live --models requires --config <suite.xml> (see examples/ai/benchmark.xml)".into());
    }
    let given = args.dataset.as_deref().filter(|d| !d.is_empty());
    let dataset = given.or(suite.as_ref().map(|s| s.dataset.as_str())).unwrap_or(default_dataset);
    let dataset = crate::demo::abspath(Path::new(dataset)).to_string_lossy().into_owned();
    if !Path::new(&dataset).exists() {
        return Err(format!("dataset not found: {dataset}"));
    }
    let fail_under = args.fail_under.or(suite.as_ref().and_then(|s| s.fail_under)).unwrap_or(70);

    let offline = run_offline(&dataset, if suite.is_none() { fail_under } else { 0 }, &args.only_cases)?;
    let live = match &suite {
        Some(s) => Some(run_suite(args, s, &dataset, fail_under, delay_s, err)?),
        None => None,
    };
    let text = match &live {
        Some(live) => live.models.iter().map(|b| report(&format!("{}-{}", b.run_id, b.block_id), &b.rows)).collect(),
        None => report(&offline.run_id, &offline.rows),
    };
    let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());

    let output = Some(strip(&args.output)).filter(|o| !o.is_empty()).or(suite.as_ref().map(|s| s.output.as_str())).unwrap_or("");
    if !output.is_empty() {
        write_report(args, &dataset, output, &offline, live.as_ref(), err)?;
    }
    let passed = match &live {
        // Without a floor only an API error fails the run.
        Some(live) => live.models.iter().flat_map(|b| &b.rows).all(|r| if fail_under == 0 { r.error.is_empty() } else { r.pass }),
        None => offline.rows.iter().all(|r| r.pass),
    };
    Ok(i32::from(!passed))
}

/// Write `-o`, merged into the report that is already there.
fn write_report(args: &AiTestArgs, dataset: &str, output: &str, offline: &Offline, live: Option<&Live>, err: &mut dyn Write) -> Result<(), String> {
    let mut merged = (Some(offline.clone()), live.cloned());
    let only = strip(&args.only_cases);
    if !args.replace_report && Path::new(output).exists() {
        let prior = std::fs::read(output).map_or(Ok(String::new()), pyerr::decode).map_err(|e| format!("cannot read {output}: {e}"))?;
        if !strip(&prior).is_empty() {
            merged = merge_report(&prior, offline, live);
            say(err, &format!("[ai-test] merging this run into the existing {output} (pass --replace-report to overwrite it instead)"));
        }
    } else if !only.is_empty() {
        say(err, &format!("[ai-test] --only-cases limits {output} to: {only} (other cases are dropped from this report)"));
    }
    let slashed = dataset.replace('\\', "/");
    let label = if slashed.trim_end_matches('/').ends_with("tests/ai") { "tests/ai" } else { dataset };
    let md = format_markdown(merged.0.as_ref(), merged.1.as_ref(), label);
    crate::ai::report::write_export_file(output, &md).map_err(|e| format!("cannot write {output}: {e}"))?;
    say(err, &format!("Wrote {output}"));
    Ok(())
}
