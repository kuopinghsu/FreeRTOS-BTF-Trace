//! `btf-ai-report-dump --spec PY.json [--scratch DIR] -o OUT.json`
//!
//! Rust side of tools/ai_report_parity.sh: reads the cases written by
//! tools/ai_report_dump.py (inputs + what Python produced) and runs every
//! case's inputs through `btf_core::ai::report`, writing the same structure
//! with its own outputs. "export" cases write their file where the case
//! says (always under the scratch folder of the Python run), read it back
//! and remove it.
use btf_core::ai::pyjson;
use btf_core::ai::report::{self, mermaid, ExportInput, HtmlReport, MdOptions, PackageInput};
use btf_core::ai::ui_model::{Entry, ToolCard};
use serde_json::{json, Value};
use std::collections::HashSet;

/// A JSON list as Python's `set(...)` (`null`: `None`).
fn set(v: &Value) -> Option<HashSet<String>> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// A case's numbers: `"inf"` / `"-inf"` / `"nan"` stand for the floats JSON
/// cannot carry.
fn floats(v: &Value) -> Vec<f64> {
    list(v)
        .iter()
        .filter_map(|x| match x {
            Value::String(s) => s.parse::<f64>().ok(),
            other => other.as_f64(),
        })
        .collect()
}

fn opt(v: &Value) -> Option<&Value> {
    (!v.is_null()).then_some(v)
}

/// A case's entry (`{"role", "text", "tools", "batch_id"}`) as the panel's.
fn entry(v: &Value) -> Entry {
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    Entry {
        role: s(v, "role"),
        text: s(v, "text"),
        tools: list(&v["tools"])
            .iter()
            .map(|t| ToolCard {
                id: s(t, "id"),
                name: s(t, "name"),
                arguments: t["arguments"].clone(),
                error: s(t, "error"),
                status: s(t, "status"),
                result: s(t, "result"),
            })
            .collect(),
        batch_id: s(v, "batch_id"),
        ..Default::default()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut spec, mut out) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => { spec = next; i += 1; }
            "-o" => { out = next; i += 1; }
            // Paths are in the cases; the flag is accepted for symmetry.
            "--scratch" => i += 1,
            other => {
                eprintln!("unknown argument {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let (Some(spec), Some(out)) = (spec, out) else {
        eprintln!("usage: btf-ai-report-dump --spec PY.json [--scratch DIR] -o OUT.json");
        std::process::exit(2);
    };
    let py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let mut cases = vec![];
    for c in py["cases"].as_array().cloned().unwrap_or_default() {
        let kind = c["kind"].as_str().unwrap_or("");
        let result = run(kind, &c["in"]);
        cases.push(json!({"id": c["id"], "kind": kind, "in": c["in"], "out": result}));
    }
    let doc = json!({"python": py["python"], "sans": py["sans"], "cases": cases});
    std::fs::write(&out, pyjson::dumps(&doc, pyjson::Opts::INDENT2_UTF8)).expect("write");
}

/// `strftime("%Y-%m-%d %H:%M:%S")` / `strftime("%Y%m%d-%H%M%S")` of an ISO clock.
fn saved_stamp(iso: &str) -> String {
    iso.chars().take(19).collect::<String>().replace('T', " ")
}

fn file_stamp(iso: &str) -> String {
    saved_stamp(iso).replace('-', "").replace(':', "").replace(' ', "-")
}

fn run(kind: &str, a: &Value) -> Value {
    let s = |k: &str| a[k].as_str().unwrap_or("");
    let b = |k: &str| a[k].as_bool().unwrap_or(false);
    match kind {
        "mermaid_svg" => json!(report::mermaid_to_svg(s("source"), b("interactive"), b("is_dark"), s("font"))),
        "mermaid_block" => {
            json!(report::mermaid_block_html(s("source"), b("as_img"), b("zoomable"), b("is_dark"), s("font")))
        }
        "mermaid_links" => {
            json!(mermaid::mermaid_link_targets(s("source")).into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
        }
        "wrap" => json!(mermaid::wrap_node_label(s("label"), a["max_chars"].as_u64().unwrap_or(22) as usize)),
        "inline" => json!(report::md_inline_to_html_escaped(s("text"))),
        "sanitize_table" => json!(report::sanitize_html_table_block(s("block"), b("is_dark"))),
        "unescape" => report::html_unescape(s("text")).map_or(json!({"raised": true}), Value::from),
        "htmlparse" => json!(report::html_parse_events(s("text"))),
        "markdown" | "message_body" => {
            let (open, closed) = (set(&a["open_folds"]), set(&a["closed_folds"]));
            let o = MdOptions::new(b("as_img"), b("is_dark"), open.as_ref(), closed.as_ref(), s("font"));
            if kind == "markdown" {
                json!(report::markdown_to_safe_html(s("text"), &o))
            } else {
                json!(report::ai_message_body_html(s("role"), s("text"), &o))
            }
        }
        "tool_cards" => {
            let open = set(&a["open_folds"]);
            json!(report::tool_cards_html(&list(&a["tools"]), s("batch_id"), b("light"), open.as_ref()))
        }
        "conv_html" => json!(report::format_ai_conversation_html_body(&list(&a["entries"]), s("lang"), s("font"))),
        "conv_text" => json!(report::format_ai_conversation_text(&list(&a["entries"]), s("lang"), &saved_stamp(s("clock")))),
        "conv_markdown" => json!(report::format_ai_conversation_markdown(&list(&a["entries"]), s("lang"), &saved_stamp(s("clock")))),
        "conv_page" => json!(report::format_ai_conversation_html(&list(&a["entries"]), s("lang"), s("font"), &saved_stamp(s("clock")))),
        "mermaid_hits" => json!(mermaid::mermaid_hit_regions(s("source")).iter().map(|h| json!([h.x, h.y, h.w, h.h, h.kind, h.value])).collect::<Vec<_>>()),
        "ask_label" => json!(btf_core::ai::ui_model::ask_ai_selection_menu_label(s("text"))),
        "filter_entries" => json!(report::filter_entries_for_ai_report(&list(&a["entries"]))),
        "entry_parts" => json!(list(&a["entries"])
            .iter()
            .map(|e| json!([report::ai_entry_role(e), report::ai_entry_text(e), report::ai_entry_tools(e)]))
            .collect::<Vec<_>>()),
        // `repr(float)` of each time.
        "jump_times" => json!(report::extract_jump_times(s("text"))
            .iter()
            .map(|x| if x.is_finite() { pyjson::float_repr(*x) } else { "inf".to_string() })
            .collect::<Vec<_>>()),
        "report_csv" => json!(report::build_ai_report_csv(
            &a["meta"],
            &a["gui"],
            s("findings"),
            &list(&a["annotations"]),
            s("conversation")
        )),
        "report_html" => json!(report::build_ai_report_html(&HtmlReport {
            meta: &a["meta"],
            gui: &a["gui"],
            findings: s("findings"),
            annotations: &list(&a["annotations"]),
            conversation_html: s("conversation_html"),
            evidence_payload: opt(&a["evidence_payload"]),
            analysis_complete: b("analysis_complete"),
            report_mode: s("report_mode"),
            saved_stamp: &saved_stamp(s("clock")),
        })),
        "package" => {
            let tools: Vec<String> = list(&a["tools_run"]).iter().filter_map(|t| t.as_str().map(String::from)).collect();
            let times = floats(&a["evidence_times"]);
            let p = PackageInput {
                trace_name: &a["trace_name"],
                scope: &a["scope"],
                finding: opt(&a["finding"]),
                plan: opt(&a["plan"]),
                tools_run: &tools,
                conclusion: s("conclusion"),
                evidence_times: &times,
                timestamp: s("timestamp"),
            };
            let (text, plan_after) = report::investigation_package_json(&p);
            // The pure builder, where a JSON value can hold it.
            let same = times.iter().any(|t| !t.is_finite())
                || serde_json::from_str::<Value>(&text).ok() == Some(report::build_investigation_package(&p));
            json!({"json": text, "plan_after": plan_after, "value_matches": same})
        }
        "export" => export(a),
        other => json!({"error": format!("unknown case kind {other}")}),
    }
}

fn export(a: &Value) -> Value {
    let s = |k: &str| a[k].as_str().unwrap_or("");
    let entries: Vec<Entry> = list(&a["entries"]).iter().map(entry).collect();
    let input = ExportInput {
        entries: &entries,
        busy: a["busy"].as_bool().unwrap_or(false),
        gui: match a["gui_error"].as_str() {
            Some(e) => Err(e),
            None => Ok(&a["gui"]),
        },
        findings_text: s("findings_text"),
        evidence_payload: opt(&a["evidence_payload"]),
        investigation_plan: opt(&a["plan"]),
        response_language: s("lang"),
        file_stamp: &file_stamp(s("clock")),
        timestamp: s("clock"),
        font_family: s("font"),
    };
    let file = match report::prepare_export(s("name"), &a["args"], &input) {
        Ok(f) => f,
        Err(result) => return json!({"result": result}),
    };
    if let Some(dir) = a["mkdir"].as_str() {
        std::fs::create_dir_all(dir).expect("mkdir");
    }
    let chosen = a["path"].as_str();
    let done = report::finish_export(&file, chosen, report::write_export_file);
    // What was written: read back and removed, like the Python side.
    let written = match (&done.status, &done.path) {
        (Some(_), Some(p)) => {
            let text = std::fs::read_to_string(p).ok();
            let _ = std::fs::remove_file(p);
            text
        }
        _ => None,
    };
    json!({
        "dialog": [file.dialog_title, file.start_name, file.filter_string()],
        "result": done.result,
        "status": done.status,
        "written": written,
        "plan_after": file.investigation_plan,
    })
}
