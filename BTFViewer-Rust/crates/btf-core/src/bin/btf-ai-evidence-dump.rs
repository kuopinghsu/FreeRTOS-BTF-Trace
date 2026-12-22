//! `btf-ai-evidence-dump --spec PY.json -o OUT.json`
//!
//! Rust side of tools/ai_evidence_parity.sh: replays the event scenarios
//! recorded by tools/ai_evidence_dump.py (which drove the real Python
//! `AiAssistantPanel`) through `btf_core::ai::evidence::EvidenceTracker` and
//! writes the same per-event observations (payload JSON, interpreted query,
//! evidence entry text + fold ids, returned text, context summary, sync
//! count), plus the pure-function checks.
use btf_core::ai::evidence::{self as ev, EvidenceTracker};
use btf_core::ai::pyjson::{self, Opts};
use btf_core::ai::session::Session;
use btf_core::ai::ui_model::Entry;
use serde_json::{json, Value};

fn dump_opt(v: &Option<Value>) -> String {
    match v {
        Some(x) => pyjson::dumps(x, Opts::DEFAULT_UTF8),
        None => "null".into(),
    }
}

fn opt_f(v: &Value) -> Option<f64> {
    v.as_f64()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut spec, mut out) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => {
                spec = next;
                i += 1;
            }
            "-o" => {
                out = next;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let (Some(spec), Some(out)) = (spec, out) else {
        eprintln!("usage: btf-ai-evidence-dump --spec PY.json -o OUT.json");
        std::process::exit(2);
    };
    let py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let sets: Vec<Vec<Value>> = py["findings_sets"]
        .as_array()
        .map(|a| a.iter().map(|s| s.as_array().cloned().unwrap_or_default()).collect())
        .unwrap_or_default();
    let set_of = |v: &Value| -> Vec<Value> { v.as_u64().and_then(|i| sets.get(i as usize).cloned()).unwrap_or_default() };

    let mut scen_out = vec![];
    for sc in py["scenarios"].as_array().cloned().unwrap_or_default() {
        let mut tr = EvidenceTracker::new();
        let mut saved = sc["knowledge"].as_str().unwrap_or("").to_string();
        let mut events = vec![];
        for e in sc["events"].as_array().cloned().unwrap_or_default() {
            let op = e["op"].as_str().unwrap_or("");
            let known = ev::knowledge::parse(&saved);
            let a = &e["args"];
            let inp = &e["in"];
            let findings = set_of(&inp["fi"]);
            let ctx_findings = set_of(&inp["cfi"]);
            let tabs = inp["tabs"].as_u64().unwrap_or(0) as usize;
            let lang = inp["lang"].as_str().unwrap_or("").to_string();
            let findings_text = inp["findings_text"].as_str().unwrap_or("").to_string();
            let cursors: Vec<f64> = inp["cursors"].as_array().map(|c| c.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
            let (lo, hi) = match inp["lohi"].as_array() {
                Some(p) if p.len() == 2 => (opt_f(&p[0]), opt_f(&p[1])),
                _ => (None, None),
            };
            let cost = inp["cost"].as_str().unwrap_or("").to_string();
            let text = a["text"].as_str().unwrap_or("").to_string();
            let mut ret: Option<String> = None;
            match op {
                "tool" => tr.update_from_tool_result(a["name"].as_str().unwrap_or(""), &a["result"], &findings, &known, tabs, &lang),
                "finalize" => ret = Some(tr.finalize_assistant_text(&text, &findings, tabs, &lang)),
                "linkify" => ret = Some(tr.maybe_linkify(&text, &findings, tabs, &lang)),
                "sns" => ret = Some(tr.sns_fallback_reply(&lang)),
                "attach" => tr.attach_response_validation(&text, &findings_text, &cursors, &cost),
                "pin" => tr.pin(&lang),
                "final" => ret = tr.complete_final_reply(&text, &findings, tabs, &lang, &findings_text, &cursors, &cost),
                "err" => {
                    let msg = a["msg"].as_str().unwrap_or("");
                    if tr.has_payload() {
                        ret = tr.complete_final_reply("", &findings, tabs, &lang, &findings_text, &cursors, &cost);
                    } else {
                        ret = Some(format!("(Error) {msg}"));
                    }
                }
                "interpret" => {
                    let q = a["query"].as_str().unwrap_or("");
                    ret = Some(tr.interpret_and_prompt(q, &ctx_findings, lo, hi, &findings, &known, tabs, &lang));
                }
                "lang" => tr.relocalize(&lang),
                "add_finding" => {
                    let ok = tr.add_finding(&a["finding"], &lang);
                    ret = Some(if ok { "True".into() } else { "False".into() });
                }
                "save" => {
                    let mut entry = ev::knowledge::entry_of(tr.payload.as_ref());
                    let offered = json!(["Save to knowledge", "Issue label:", entry["issue"]]);
                    let mut status = vec![];
                    if let Some(name) = a["name"].as_str() {
                        ev::knowledge::label_entry(&mut entry, name);
                        saved = ev::knowledge::with_entry(&saved, &entry);
                        status.push(format!("Saved knowledge “{}”.", entry["issue"].as_str().unwrap_or("")));
                    }
                    ret = Some(pyjson::dumps(&json!([offered, saved, status]), Opts::DEFAULT_UTF8));
                }
                "share" => {
                    let mut s = Session::default();
                    s.entries = tr.evidence_md.iter().map(|md| Entry::new("evidence", md)).collect();
                    s.evidence = tr.clone();
                    ret = Some(pyjson::dumps(&s.blob(true, &lang), Opts::DEFAULT_UTF8));
                }
                "clear" => tr.clear(),
                other => {
                    eprintln!("unknown op {other}");
                    std::process::exit(2);
                }
            }
            let md = tr.evidence_md.clone();
            events.push(json!({
                "op": op,
                "payload": dump_opt(&tr.payload),
                "interpreted": dump_opt(&tr.interpreted),
                "evidence": md,
                "fold_ids": md.as_deref().map(ev::evidence_panel_inner_fold_ids).unwrap_or_default(),
                "closed_ids": md.as_deref().map(ev::evidence_panel_default_closed_fold_ids).unwrap_or_default(),
                "ret": ret,
                "summary": tr.context_summary(),
                "sync_seq": tr.sync_seq,
            }));
        }
        scen_out.push(json!({"name": sc["name"], "events": events}));
    }

    let mut pure_out = vec![];
    for p in py["pure"].as_array().cloned().unwrap_or_default() {
        let a = &p["args"];
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        let got = match p["fn"].as_str().unwrap_or("") {
            "should_confirm" => json!(ev::should_confirm_interpreted_query(
                &s("query"),
                a["already"].as_bool().unwrap_or(false),
                a["has_conv"].as_bool().unwrap_or(false)
            )),
            "is_empty_err" => json!(ev::is_empty_assistant_message_error(&s("msg"))),
            "is_evidence_tool" => json!(ev::is_evidence_panel_tool(&s("name"))),
            "interpret" => {
                let f = set_of(&a["fi"]);
                let v = ev::interpret_investigation_query(&s("query"), &f, a["lo"].as_f64(), a["hi"].as_f64());
                json!(pyjson::dumps(&v, Opts::DEFAULT_UTF8))
            }
            "run_prompt" => json!(ev::interpreted_run_prompt(&a["interpreted"])),
            "markdown" => json!(ev::format_evidence_panel_markdown(&a["data"], &s("lang"))),
            "summary" => json!(ev::investigation_context_summary(Some(&a["payload"]))),
            other => {
                eprintln!("unknown pure fn {other}");
                std::process::exit(2);
            }
        };
        pure_out.push(json!({"fn": p["fn"], "got": got}));
    }
    let doc = json!({"scenarios": scen_out, "pure": pure_out});
    std::fs::write(&out, pyjson::dumps(&doc, Opts::INDENT2_UTF8)).expect("write");
}
