//! Drive `btf_core::ai::session::Session` through scripted scenarios against a
//! local mock LLM (see tools/ai_session_parity.py).
//!
//!     btf-ai-session-dump IN.json -o OUT.json
use btf_core::ai::client::{self, ChatError};
use btf_core::ai::prompt::AiContext;
use btf_core::ai::session::{Effect, HostState, Session};
use btf_core::ai::settings::AiSettingsMap;
use btf_core::ai::tools::tool_result_payload;
use btf_core::ai::ui_model::{self, ToolCard};
use btf_core::ai::{get_str, pyjson};
use serde_json::{json, Value};

/// Deterministic stand-in for `MainWindow._ai_execute_tools` (same as the
/// Python harness).
fn fake_execute(tools: &[ToolCard]) -> Vec<Value> {
    tools
        .iter()
        .map(|t| {
            if !t.error.is_empty() {
                tool_result_payload(false, &t.error)
            } else if t.name == "highlight_task" {
                json!({"ok": false, "message": "No such task"})
            } else {
                json!({"ok": true, "message": format!("ran {}", t.name), "data": {"rows": [{"label": format!("row {}", t.name)}]}})
            }
        })
        .collect()
}

fn context(v: &Value) -> AiContext {
    let strs = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().map(pyjson::py_str).collect()).unwrap_or_default() };
    AiContext {
        findings_text: get_str(v, "findings_text"),
        findings: v["findings"].as_array().cloned().unwrap_or_default(),
        span: get_str(v, "span"),
        cores: v["cores"].as_i64(),
        scope: get_str(v, "scope"),
        metrics: None,
        cursors: v["cursors"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default(),
        filters: strs("filters"),
        trace_time_unit: btf_core::ai::first_truthy_str(v, &["trace_time_unit", "time_scale"]),
        selection: None,
        selected_finding: String::new(),
        workflow_stage: String::new(),
        tasks: strs("tasks"),
    }
}

/// Trace Compare tabs of a scenario: `(display name, trace, cursor range)`.
type CmpTab = (String, btf_core::model::BtfTrace, Option<(i64, i64)>);

fn compare_tabs(v: &Value) -> Vec<CmpTab> {
    let Some(arr) = v["compare_tabs"].as_array() else { return vec![] };
    arr.iter()
        .map(|t| {
            let path = get_str(t, "path");
            let tr = btf_core::parse_btf(&path, None).expect("compare trace");
            let cur: Vec<i64> = t["cursors"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            let range = (cur.len() >= 2).then(|| (*cur.iter().min().unwrap(), *cur.iter().max().unwrap()));
            (btf_core::io::trace_display_name(&path), tr, range)
        })
        .collect()
}

fn compare_builder<'a>(tabs: &'a [CmpTab], section: &'a str) -> impl FnMut(usize, usize) -> Result<AiContext, String> + 'a {
    move |a, b| {
        let (Some(ta), Some(tb)) = (tabs.get(a), tabs.get(b)) else {
            return Err("Invalid tab index for Trace Compare".into());
        };
        Ok(btf_core::ai::prompt::trace_compare_context(&ta.1, &tb.1, ta.2, tb.2, &ta.0, &tb.0, &Default::default(), section))
    }
}

fn run(s: &mut Session, host: &HostState, ctx: &AiContext, mut eff: Effect, log: &mut Vec<Value>, tabs: &[CmpTab]) {
    loop {
        match eff {
            Effect::Request(plan) => {
                s.mark_request_started();
                match client::chat_completion(&plan.to_request(), None) {
                    Ok(t) => eff = s.on_ok(&t, host, ctx),
                    Err(ChatError::Cancelled) => {
                        s.on_cancelled();
                        return;
                    }
                    Err(e) => {
                        s.on_err(&e.message(), host, ctx);
                        return;
                    }
                }
            }
            Effect::ExecuteTools { batch_id, tools } => {
                log.push(json!(tools.iter().map(|t| json!({"name": t.name, "arguments": t.arguments, "error": t.error})).collect::<Vec<_>>()));
                let res = fake_execute(&tools);
                eff = s.apply_tool_results(&batch_id, &res, host, ctx);
            }
            Effect::RunCompare { prompt } => {
                let mut build = compare_builder(tabs, "");
                eff = match s.run_compare_template(&prompt, tabs.len(), None, &mut build, host) {
                    btf_core::ai::session::CompareStart::Effect(e) => e,
                    btf_core::ai::session::CompareStart::Pick => return,
                };
            }
            Effect::None => return,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let inp = &args[1];
    let out = args.iter().position(|a| a == "-o").map(|i| args[i + 1].clone()).expect("-o OUT");
    let spec: Value = serde_json::from_str(&std::fs::read_to_string(inp).unwrap()).unwrap();
    let mut results = vec![];
    for sc in spec["scenarios"].as_array().unwrap() {
        let cfg: AiSettingsMap = sc["cfg"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), pyjson::py_str(v))).collect();
        let ctx = context(&sc["context"]);
        let host = HostState {
            cfg: cfg.clone(),
            cursors: ctx.cursors.clone(),
            loaded_tabs: sc["loaded_tabs"].as_u64().unwrap_or(1) as usize,
            multi_core: ctx.cores.unwrap_or(0) > 1,
            task_names: ctx.tasks.clone(),
            ..Default::default()
        };
        let tabs = compare_tabs(sc);
        let host = HostState {
            loaded_tabs: if tabs.is_empty() { host.loaded_tabs } else { tabs.len() },
            ..host
        };
        let mut s = Session::new(&cfg);
        let mut tool_log = vec![];
        let (mut nb_props, mut nb_replies): (Vec<Value>, Vec<String>) = (vec![], vec![]);
        for st in sc["steps"].as_array().unwrap() {
            let eff = match get_str(st, "kind").as_str() {
                "template" => s.query_template(&get_str(st, "id"), &get_str(st, "finding_id"), &get_str(st, "extra"), &host, &ctx),
                "start" => s.start_investigation(&host, &ctx),
                "ask" => s.ask(&get_str(st, "text"), &host, &ctx),
                "trace_compare" => {
                    let sec = get_str(st, "section");
                    let mut build = compare_builder(&tabs, &sec);
                    let (a, b) = (st["a"].as_u64().unwrap_or(0) as usize, st["b"].as_u64().unwrap_or(1) as usize);
                    s.query_trace_compare(a, b, &sec, tabs.len(), &mut build, &host)
                }
                "nb_collab" => {
                    s.set_notebook_collab(Some(st["header"].clone()), &get_str(st, "digest"));
                    Effect::None
                }
                "nb_clear" => {
                    s.set_notebook_collab(None, "");
                    Effect::None
                }
                "ask_notebook" => s.ask_notebook(&get_str(st, "text"), &get_str(st, "context"), &host, &ctx),
                "next" => s.run_next_step(&get_str(st, "action"), st["index"].as_u64().unwrap_or(0) as usize, &host, &ctx),
                "validate" => {
                    let mut build = compare_builder(&tabs, "");
                    let (a, b) = (st["a"].as_u64().unwrap_or(0) as usize, st["b"].as_u64().unwrap_or(1) as usize);
                    s.query_validate_experiment(a, b, tabs.len(), &mut build, &host)
                }
                _ => {
                    s.input = get_str(st, "text");
                    s.send_current(&host, &ctx)
                }
            };
            run(&mut s, &host, &ctx, eff, &mut tool_log, &tabs);
            nb_props.extend(s.nb_proposal_out.take());
            nb_replies.extend(s.nb_reply_out.take());
        }
        let lang = host.language();
        results.push(json!({
            "name": sc["name"],
            "entries": s.entries.iter().map(|e| json!({
                "role": e.role,
                "text": e.text,
                "tools": e.tools.iter().map(|t| json!({"name": t.name, "status": t.status, "result": t.result, "error": t.error})).collect::<Vec<_>>(),
                "turn_complete": e.turn_complete,
                "has_ctx": e.request_context.is_some(),
            })).collect::<Vec<_>>(),
            "status": s.status,
            "status_is_error": s.status_is_error,
            "cost": {"prompt_tokens": s.cost.prompt_tokens, "completion_tokens": s.cost.completion_tokens,
                     "total_tokens": s.cost.total_tokens, "tool_calls": s.cost.tool_calls, "trace_queries": s.cost.trace_queries},
            "usage_status": ui_model::context_usage_status(&ui_model::CostMeter { model_time_s: 0.0, ..s.cost.clone() }, host.context_mode()),
            "plan": s.plan_status(&lang),
            "recent": ui_model::dump_recent(&s.recent_templates),
            "usage": ui_model::dump_usage(&s.template_usage),
            "input": s.input,
            "tool_log": tool_log,
            "nb_proposals": nb_props,
            "nb_replies": nb_replies,
        }));
    }
    std::fs::write(out, pyjson::dumps(&json!(results), pyjson::Opts::INDENT2_UTF8)).unwrap();
}
