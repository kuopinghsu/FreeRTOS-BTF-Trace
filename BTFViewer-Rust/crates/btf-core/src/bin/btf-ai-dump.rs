//! `btf-ai-dump TRACE --spec PY.json [--lo L --hi H] -o OUT.json`
//!
//! Rust side of tools/ai_parity.sh: reads the scenario list written by
//! tools/ai_dump.py and fills in the chat request (`messages`) and the tool
//! catalog per context mode / stage, built by `btf_core::ai`.
//!
//! `btf-ai-dump --tools-corpus PY_TOOLS.json -o OUT.json` runs the tool-layer
//! corpus of tools/ai_tools_corpus.py instead, and
//! `btf-ai-dump --chat REQS.json -o OUT.json` runs chat rounds against the
//! mock server of tools/ai_chat_mock.py.
use btf_core::ai::{self, context, prompt, tools};
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut trace, mut spec, mut out) = (None, None, None);
    let mut corpus: Option<String> = None;
    let mut chat: Option<String> = None;
    let (mut lo, mut hi) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => { spec = next; i += 1; }
            "--tools-corpus" => { corpus = next; i += 1; }
            "--chat" => { chat = next; i += 1; }
            "-o" => { out = next; i += 1; }
            "--lo" => { lo = next.and_then(|s| s.parse::<i64>().ok()); i += 1; }
            "--hi" => { hi = next.and_then(|s| s.parse::<i64>().ok()); i += 1; }
            s => trace = Some(s.to_string()),
        }
        i += 1;
    }
    if let (Some(c), Some(o)) = (&chat, &out) {
        chat_rounds(c, o);
        return;
    }
    if let (Some(c), Some(o)) = (&corpus, &out) {
        tools_corpus(c, o);
        return;
    }
    let (Some(path), Some(spec), Some(out)) = (trace, spec, out) else {
        eprintln!("usage: btf-ai-dump TRACE --spec PY.json [--lo L --hi H] -o OUT.json");
        std::process::exit(2);
    };
    let t = btf_core::parse_btf(&path, None).unwrap_or_else(|e| {
        eprintln!("error: failed to parse trace: {e}");
        std::process::exit(1)
    });
    let py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let mut vs = context::ViewerState::default();
    if let (Some(a), Some(b)) = (lo, hi) {
        vs.cursors = vec![a, b];
        if b > a {
            vs.stats_range = Some((a, b, 2));
        }
    }
    let ctx = context::build_context(Some(&t), &vs);
    let mut scenarios = vec![];
    for sc in py["scenarios"].as_array().cloned().unwrap_or_default() {
        let s = |k: &str| sc[k].as_str().unwrap_or("").to_string();
        let mut query = s("query");
        if sc["id"] == "template/explain_region" {
            let tpl = ai::template_by_id("explain_region").unwrap();
            query = prompt::append_explain_region_bounds(tpl.prompt, &ctx.cursors);
        }
        let history = sc["history"].as_array().cloned().unwrap_or_default();
        let msgs = prompt::build_chat_messages(&query, &ctx, &s("language"), &history, &s("mode"), &s("summary"));
        let mut o = sc.clone();
        o["query"] = json!(query);
        o["messages"] = Value::Array(msgs);
        scenarios.push(o);
    }
    let mut tools = vec![];
    for row in py["tools"].as_array().cloned().unwrap_or_default() {
        let mode = row["mode"].as_str().unwrap_or("");
        let stage = row["stage"].as_str().unwrap_or("");
        let tid = row["template"].as_str().unwrap_or("");
        let st = ai::elevate_guide_stage_for_template(stage, tid);
        tools.push(json!({
            "mode": mode, "stage": stage, "template": tid, "elevated": st,
            "max_rounds": ai::max_tool_rounds(tid),
            "tools": prompt::tools_for_mode(mode, &st),
        }));
    }
    let doc = json!({
        "trace": path, "lo": lo, "hi": hi,
        "context": {
            "findings_text": ctx.findings_text, "span": ctx.span, "cores": ctx.cores,
            "scope": ctx.scope, "cursors": ctx.cursors, "trace_time_unit": ctx.trace_time_unit,
        },
        "findings": ctx.findings,
        "scenarios": scenarios,
        "tools": tools,
    });
    std::fs::write(&out, ai::pyjson::dumps(&doc, ai::pyjson::Opts::INDENT2_UTF8)).expect("write");
}

fn tools_corpus(path: &str, out: &str) {
    let py: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("corpus")).expect("corpus json");
    let variants = py["arg_variants"].as_array().cloned().unwrap_or_default();
    let mut validate = vec![];
    for name in py["names"].as_array().into_iter().flatten() {
        let name = name.as_str().unwrap_or("");
        for (i, a) in variants.iter().enumerate() {
            let r = tools::validate_tool_call(name, a);
            let (ok, err) = match &r {
                Ok(v) => (v.clone(), String::new()),
                Err(e) => (Value::Null, e.clone()),
            };
            let label_args = if ok.is_null() || !ai::truthy(&ok) { a.clone() } else { ok.clone() };
            validate.push(json!({
                "name": name, "args_index": i, "ok": ok, "error": err,
                "summary_raw": tools::summarise_tool_call(name, a),
                "summary_ok": if r.is_ok() { tools::summarise_tool_call(name, &ok) } else { String::new() },
                "label": tools::format_tool_action_label(name, &label_args),
            }));
        }
    }
    let canon: Vec<Value> = py["canon_names"].as_array().into_iter().flatten().map(|n| {
        let n = n.as_str().unwrap_or("");
        json!({"name": n, "canonical": tools::canonical_tool_name(n), "nextstep": tools::looks_like_nextstep_pseudo_tool(n)})
    }).collect();
    let msgs = py["messages"].as_array().cloned().unwrap_or_default();
    let extract: Vec<Value> = msgs.iter().map(|m| {
        let calls = tools::extract_tool_calls(m);
        json!({
            "calls": calls,
            "canonical": tools::canonical_assistant_tool_message(m.get("content").unwrap_or(&Value::Null), &calls),
            "text": tools::assistant_message_text(m, &json!({})),
        })
    }).collect();
    let first = tools::extract_tool_calls(&msgs[0]);
    let texts: Vec<Value> = py["texts"].as_array().into_iter().flatten().map(|t| {
        let t = t.as_str().unwrap_or("");
        let parsed = tools::parse_tool_calls_from_text(t);
        json!({"parsed": parsed, "stripped": tools::strip_parsed_tool_markup(t), "merged": tools::merge_tool_calls(&first, &parsed)})
    }).collect();
    let convo = py["convo"].as_array().cloned().unwrap_or_default();
    let normalized = tools::normalize_tool_chat_messages(&convo);
    let gemini = tools::ensure_gemini_thought_signatures(&normalized);
    let doc = json!({
        "validate": validate, "canon": canon, "extract": extract, "text_results": texts,
        "normalized": normalized, "gemini": gemini,
    });
    std::fs::write(out, ai::pyjson::dumps(&doc, ai::pyjson::Opts::INDENT2_UTF8)).expect("write");
}

fn chat_rounds(path: &str, out: &str) {
    use btf_core::ai::client::{chat_completion, ChatRequest};
    let reqs: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("reqs")).expect("reqs json");
    let mut results = vec![];
    for r in reqs.as_array().into_iter().flatten() {
        let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let req = ChatRequest {
            base_url: s("base_url"),
            model: s("model"),
            api_key: s("api_key"),
            preset: s("preset"),
            tls_verify: true,
            timeout_s: r.get("timeout_s").and_then(Value::as_f64).unwrap_or(30.0),
            messages: r["messages"].as_array().cloned().unwrap_or_default(),
            tools: r.get("tools").and_then(Value::as_array).cloned().unwrap_or_default(),
            max_tokens: r.get("max_tokens").and_then(Value::as_i64),
            response_language: s("response_language"),
            ..Default::default()
        };
        results.push(match chat_completion(&req, None) {
            Ok(t) => json!({"turn": t.to_value()}),
            Err(e) => json!({"error": e.message()}),
        });
    }
    std::fs::write(out, ai::pyjson::dumps(&Value::Array(results), ai::pyjson::Opts::INDENT2_UTF8)).expect("write");
}
