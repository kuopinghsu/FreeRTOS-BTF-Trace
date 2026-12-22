//! The AI panel's `export_report` / `export_investigation` tools: the
//! conversation saved as an HTML report, a CSV report or a JSON
//! investigation package (`_export_ai_report` in `ai_assistant.py` and what
//! it calls in `ai_tools.py`, `ai_mermaid.py`, `ai_investigation.py`).
//!
//! Everything up to the save dialog is [`prepare_export`]; the caller shows
//! the dialog, and [`finish_export`] writes the file and gives the tool
//! result. Parity with the real Python panel is checked by
//! `tools/ai_report_parity.sh`; the static text and Unicode tables in
//! `report/assets/` come from `tools/gen_ai_report_assets.py`.
pub mod build;
pub mod conversation;
pub(crate) mod htmlparse;
pub mod markdown;
pub mod mermaid;
pub(crate) mod pyx;

pub use build::{
    build_ai_report_csv, build_ai_report_html, build_investigation_package, investigation_package_json, HtmlReport,
    PackageInput,
};
pub use conversation::{
    ai_entry_role, ai_entry_text, ai_entry_tools, ai_role_label, entry_value, extract_jump_times,
    filter_entries_for_ai_report, format_ai_conversation_html, format_ai_conversation_html_body, format_ai_conversation_markdown,
    format_ai_conversation_text, tool_cards_html,
};
pub use markdown::{ai_message_body_html, answer_tree, markdown_to_safe_html, md_inline_to_html_escaped, sanitize_html_table_block, MdOptions, Node};
pub use mermaid::{mermaid_block_html, mermaid_to_svg};

use crate::ai::evidence::pyv::pystr;
use crate::ai::tools::tool_result_payload;
use crate::ai::truthy;
use crate::ai::ui_model::Entry;
use crate::compare::pyfmt::{lower, str_repr, strip};
use crate::export::basename;
use serde_json::{json, Map, Value};

/// What the panel holds when an export tool runs.
#[derive(Clone, Copy, Debug)]
pub struct ExportInput<'a> {
    /// The panel's `_entries`.
    pub entries: &'a [Entry],
    /// `_busy`: a request is still running (the HTML report then says
    /// "Analysis incomplete").
    pub busy: bool,
    /// `on_gui_state()` (`_ai_gui_state_for_report` of the main window):
    /// `file`, `span`, `cores`, `scope`, `findings`, `cursors`, `highlight`,
    /// `view_mode`, `orientation`, `annotations`. `Err(text)` is the text of
    /// the error it raised.
    pub gui: Result<&'a Value, &'a str>,
    /// `get_context()["findings_text"]`: used when the GUI state has no
    /// findings.
    pub findings_text: &'a str,
    /// The panel's `_evidence_payload`.
    pub evidence_payload: Option<&'a Value>,
    /// The panel's `_investigation_plan`.
    pub investigation_plan: Option<&'a Value>,
    /// The reply language. Python's export does not pass it on (the
    /// transcript's labels are always English), so it is not used.
    pub response_language: &'a str,
    /// `_ai_file_stamp()`: `datetime.now().strftime("%Y%m%d-%H%M%S")`.
    pub file_stamp: &'a str,
    /// `datetime.now().isoformat()`, e.g. `2026-01-02T03:04:05.678901`. The
    /// "Saved 2026-01-02 03:04:05" line of the reports is taken from it.
    pub timestamp: &'a str,
    /// `ai_mermaid._svg_sans_family()`: the font family named in the
    /// diagrams' SVG.
    pub font_family: &'a str,
}

/// The file an export tool is about to save: what the save dialog needs and
/// the file's text.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportFile {
    /// `"Export AI Report"` / `"Export Investigation"`.
    pub dialog_title: String,
    /// The suggested file name: `ai-report-<stamp>.html`, …
    pub start_name: String,
    /// The dialog's filters, in order: `("HTML", ["*.html"])`, `("All files", ["*"])`.
    pub filters: Vec<(String, Vec<String>)>,
    /// The file's text (UTF-8).
    pub data: String,
    /// `"html"`, `"csv"`, or `"json"` (the investigation package).
    pub format: String,
    /// The panel's investigation plan after the export, when it changed:
    /// Python marks the steps of the tools that ran in the panel's own plan.
    pub investigation_plan: Option<Value>,
}

impl ExportFile {
    /// The filters as Qt's filter string: `HTML (*.html);;All files (*)`.
    pub fn filter_string(&self) -> String {
        self.filters.iter().map(|(name, pats)| format!("{name} ({})", pats.join(" "))).collect::<Vec<_>>().join(";;")
    }
}

/// What an export tool gives once the dialog is answered.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportDone {
    /// The tool result (`{"ok", "message"}` and, when saved, `"path"`).
    pub result: Value,
    /// The panel's status line (`_set_status`), when the file was saved.
    pub status: Option<String>,
    /// The path written to (`None`: cancelled).
    pub path: Option<String>,
}

/// `d.get(k) or …`.
fn tget<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| truthy(x))
}

/// `str(d.get(k) or default)`.
fn sget(v: &Value, k: &str, default: &str) -> String {
    tget(v, k).map_or_else(|| default.to_string(), pystr)
}

/// `strftime("%Y-%m-%d %H:%M:%S")` of an `isoformat()` text.
fn saved_stamp(timestamp: &str) -> String {
    pyx::slice(timestamp, 0, Some(19)).replace('T', " ")
}

fn filters(name: &str, pattern: &str) -> Vec<(String, Vec<String>)> {
    vec![(name.to_string(), vec![pattern.to_string()]), ("All files".to_string(), vec!["*".to_string()])]
}

/// Everything `_export_ai_report(name, args)` does before the save dialog.
/// `Err(result)` is the tool result when nothing can be saved (the GUI
/// state could not be read).
pub fn prepare_export(name: &str, args: &Value, input: &ExportInput) -> Result<ExportFile, Value> {
    let name = if name.is_empty() { "export_report" } else { name };
    let fmt = lower(strip(&sget(args, "format", "html")));
    let fmt = if matches!(fmt.as_str(), "html" | "csv" | "json") { fmt.as_str() } else { "html" };
    let mut gui: Map<String, Value> = match input.gui {
        Ok(v) => v.as_object().cloned().unwrap_or_default(),
        Err(e) => return Err(tool_result_payload(false, &format!("GUI state error: {e}"))),
    };
    // `gui.pop(k, "") or ""`
    let mut pop = |k: &str| gui.shift_remove(k).filter(truthy).unwrap_or_else(|| json!(""));
    let findings = pystr(&pop("findings"));
    let findings = if findings.is_empty() { input.findings_text.to_string() } else { findings };
    let mut meta = Map::new();
    for k in ["file", "span", "cores", "scope"] {
        meta.insert(k.to_string(), pop(k));
    }
    let meta = Value::Object(meta);
    let gui = Value::Object(gui);
    let annotations: &[Value] = gui.get("annotations").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let entries: Vec<Value> = input.entries.iter().map(entry_value).collect();

    if name == "export_investigation" || fmt == "json" {
        return Ok(investigation_file(args, &meta, &entries, input));
    }
    let report_entries = filter_entries_for_ai_report(&entries);
    let has_assistant = report_entries.iter().any(|e| ai_entry_role(e) == "assistant");
    let analysis_complete = has_assistant && !input.busy;
    let mode = tget(args, "mode").or_else(|| tget(args, "report_mode")).map_or_else(|| "summary".to_string(), pystr);
    let stamp = saved_stamp(input.timestamp);
    // Python's export passes no language: English labels.
    let language = "English";
    let (ext, label, data) = if fmt == "csv" {
        let conversation = format_ai_conversation_text(&report_entries, language, &stamp);
        ("csv", "CSV", build_ai_report_csv(&meta, &gui, &findings, annotations, &conversation))
    } else {
        let conversation_html = format_ai_conversation_html_body(&report_entries, language, input.font_family);
        let html = build_ai_report_html(&HtmlReport {
            meta: &meta,
            gui: &gui,
            findings: &findings,
            annotations,
            conversation_html: &conversation_html,
            evidence_payload: input.evidence_payload,
            analysis_complete,
            report_mode: &mode,
            saved_stamp: &stamp,
        });
        ("html", "HTML", html)
    };
    Ok(ExportFile {
        dialog_title: "Export AI Report".into(),
        start_name: format!("ai-report-{}.{ext}", input.file_stamp),
        filters: filters(label, &format!("*.{ext}")),
        data,
        format: ext.into(),
        investigation_plan: None,
    })
}

/// `_export_investigation_package(args, meta=meta)` before its save dialog.
fn investigation_file(args: &Value, meta: &Value, entries: &[Value], input: &ExportInput) -> ExportFile {
    let arg = |k: &str| {
        let s = sget(args, k, "");
        strip(&s).to_string()
    };
    let finding_id = arg("finding_id");
    let mut conclusion = arg("conclusion");
    // `[str(t) for t in (args.get("tools_run") or []) if t]`: a string gives
    // its characters and a dict its keys (a number raises in Python: none).
    let mut tools_run: Vec<String> = match tget(args, "tools_run") {
        Some(Value::Array(a)) => a.iter().filter(|t| truthy(t)).map(pystr).collect(),
        Some(Value::String(s)) => s.chars().map(String::from).collect(),
        Some(Value::Object(m)) => m.keys().filter(|k| !k.is_empty()).cloned().collect(),
        _ => Vec::new(),
    };
    // `[float(t) for t in (… or []) if isinstance(t, (int, float))]`
    let mut evidence_times: Vec<f64> = match tget(args, "evidence_times") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|t| match t {
                Value::Number(n) => n.as_f64(),
                Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    if tools_run.is_empty() {
        // `_collect_conversation_tools_run()`: the tools applied so far.
        for e in entries {
            for t in ai_entry_tools(e).iter().filter(|t| t.is_object()) {
                if t.get("status").and_then(Value::as_str) == Some("applied") {
                    let name = sget(t, "name", "");
                    if !name.is_empty() {
                        tools_run.push(name);
                    }
                }
            }
        }
    }
    if evidence_times.is_empty() {
        // `_collect_conversation_evidence_times()`
        for e in entries.iter().filter(|e| ai_entry_role(e) == "assistant") {
            evidence_times.extend(extract_jump_times(&ai_entry_text(e)));
        }
    }
    if conclusion.is_empty() {
        for e in entries.iter().rev().filter(|e| ai_entry_role(e) == "assistant") {
            let text = ai_entry_text(e);
            let text = strip(&text);
            if !text.is_empty() {
                conclusion = pyx::slice(text, 0, Some(2000)).to_string();
                break;
            }
        }
    }
    let finding = (!finding_id.is_empty()).then(|| json!({"id": finding_id, "title": finding_id}));
    let none = json!("");
    let (data, plan_after) = investigation_package_json(&PackageInput {
        trace_name: meta.get("file").unwrap_or(&none),
        scope: meta.get("scope").unwrap_or(&none),
        finding: finding.as_ref(),
        plan: input.investigation_plan,
        tools_run: &tools_run,
        conclusion: &conclusion,
        evidence_times: &evidence_times,
        timestamp: input.timestamp,
    });
    ExportFile {
        dialog_title: "Export Investigation".into(),
        start_name: format!("ai-investigation-{}.json", input.file_stamp),
        filters: filters("JSON", "*.json"),
        data,
        format: "json".into(),
        investigation_plan: plan_after,
    }
}

/// The path the file is written to: Python appends the format's extension
/// to a chosen path that lacks it (`.htm` counts for HTML; case is ignored).
pub fn final_path(file: &ExportFile, chosen: &str) -> String {
    let low = lower(chosen);
    let (ok, ext) = match file.format.as_str() {
        "csv" => (low.ends_with(".csv"), ".csv"),
        "json" => (low.ends_with(".json"), ".json"),
        _ => (low.ends_with(".html") || low.ends_with(".htm"), ".html"),
    };
    if ok {
        chosen.to_string()
    } else {
        format!("{chosen}{ext}")
    }
}

/// `str(OSError)` for a failed `open(path, "w")` (`with_path`) or write:
/// `[Errno 2] No such file or directory: '/x/y.html'`.
pub(crate) fn os_error_text(e: &std::io::Error, path: Option<&str>) -> String {
    let Some(code) = e.raw_os_error() else { return e.to_string() };
    let text = e.to_string();
    let reason = text.strip_suffix(&format!(" (os error {code})")).unwrap_or(&text);
    match path {
        Some(p) => format!("[Errno {code}] {reason}: {}", str_repr(p)),
        None => format!("[Errno {code}] {reason}"),
    }
}

/// `with open(path, "w", encoding="utf-8") as fh: fh.write(data)`; the
/// error is the text of Python's `OSError`. On Windows Python's text mode
/// writes each `\n` as `\r\n`, and so does this.
pub fn write_export_file(path: &str, data: &str) -> Result<(), String> {
    use std::io::Write;
    let mut fh = std::fs::File::create(path).map_err(|e| os_error_text(&e, Some(path)))?;
    #[cfg(windows)]
    let data = &data.replace('\n', "\r\n");
    fh.write_all(data.as_bytes()).and_then(|_| fh.flush()).map_err(|e| os_error_text(&e, None))
}

/// What `_export_ai_report` does after the save dialog: `chosen` is the
/// path the user picked (`None` or empty: cancelled); `write(path, text)`
/// writes the file ([`write_export_file`]) and gives the error text when it
/// cannot.
pub fn finish_export(
    file: &ExportFile,
    chosen: Option<&str>,
    write: impl FnOnce(&str, &str) -> Result<(), String>,
) -> ExportDone {
    let Some(chosen) = chosen.filter(|p| !p.is_empty()) else {
        return ExportDone { result: tool_result_payload(false, "Export cancelled"), status: None, path: None };
    };
    let path = final_path(file, chosen);
    if let Err(e) = write(&path, &file.data) {
        let result = tool_result_payload(false, &format!("Could not write file: {e}"));
        return ExportDone { result, status: None, path: Some(path) };
    }
    let base = basename(&path);
    let (status, message) = if file.format == "json" {
        (format!("Saved investigation to {base}"), format!("Saved investigation package to {base}"))
    } else {
        (format!("Saved report to {base}"), format!("Saved {} report to {base}", file.format))
    };
    let mut result = tool_result_payload(true, &message);
    result["path"] = json!(path);
    ExportDone { result, status: Some(status), path: Some(path) }
}

/// `html.unescape(text)`; `None` where Python raises (`int()` of a
/// reference with more than 4300 digits). For the parity tools.
#[doc(hidden)]
pub fn html_unescape(text: &str) -> Option<String> {
    htmlparse::unescape(text).ok()
}

/// What `HTMLParser(convert_charrefs=True)` calls for `text`:
/// `["S", tag, [[name, value], …]]`, `["E", tag]`, `["D", data]`, and
/// `["RAISED"]` where Python raises. For the parity tools.
#[doc(hidden)]
pub fn html_parse_events(text: &str) -> Vec<Value> {
    struct Log(Vec<Value>);
    impl htmlparse::Handler for Log {
        fn starttag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), htmlparse::Raised> {
            let attrs: Vec<_> = attrs.iter().map(|(k, v)| json!([k, v])).collect();
            self.0.push(json!(["S", tag, attrs]));
            Ok(())
        }
        fn endtag(&mut self, tag: &str) {
            self.0.push(json!(["E", tag]));
        }
        fn data(&mut self, data: &str) {
            self.0.push(json!(["D", data]));
        }
    }
    let mut log = Log(Vec::new());
    if htmlparse::parse(text, &mut log).is_err() {
        log.0.push(json!(["RAISED"]));
    }
    log.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(entries: &'a [Entry], gui: &'a Value) -> ExportInput<'a> {
        ExportInput {
            entries,
            busy: false,
            gui: Ok(gui),
            findings_text: "",
            evidence_payload: None,
            investigation_plan: None,
            response_language: "English",
            file_stamp: "20260102-030405",
            timestamp: "2026-01-02T03:04:05.000007",
            font_family: "Arial",
        }
    }

    #[test]
    fn formats_and_names() {
        let entries = [Entry::new("user", "why?"), Entry::new("assistant", "because jump:5")];
        let gui = json!({"file": "t.btf", "scope": "all", "cursors": [1, 2]});
        let html = prepare_export("export_report", &json!({}), &input(&entries, &gui)).unwrap();
        assert_eq!((html.format.as_str(), html.start_name.as_str()), ("html", "ai-report-20260102-030405.html"));
        assert_eq!(html.filter_string(), "HTML (*.html);;All files (*)");
        assert!(html.data.contains("Saved 2026-01-02 03:04:05 · mode=summary"));
        let csv = prepare_export("export_report", &json!({"format": " CSV "}), &input(&entries, &gui)).unwrap();
        assert_eq!((csv.dialog_title.as_str(), csv.start_name.as_str()), ("Export AI Report", "ai-report-20260102-030405.csv"));
        assert!(csv.data.starts_with("section,key,value\nmeta,file,t.btf\n"));
        let pkg = prepare_export("export_investigation", &json!({"format": "csv"}), &input(&entries, &gui)).unwrap();
        assert_eq!((pkg.format.as_str(), pkg.dialog_title.as_str()), ("json", "Export Investigation"));
        assert!(pkg.data.contains("\"evidence_times\": [\n    5.0\n  ]"));
        let err = prepare_export("export_report", &json!({}), &ExportInput { gui: Err("boom"), ..input(&entries, &gui) });
        assert_eq!(err, Err(json!({"ok": false, "message": "GUI state error: boom"})));
    }

    #[test]
    fn after_the_dialog() {
        let gui = json!({});
        let file = prepare_export("export_report", &json!({}), &input(&[], &gui)).unwrap();
        assert_eq!(final_path(&file, "/tmp/a"), "/tmp/a.html");
        assert_eq!(final_path(&file, "/tmp/a.HTM"), "/tmp/a.HTM");
        let cancelled = finish_export(&file, None, |_, _| Ok(()));
        assert_eq!(cancelled.result, json!({"ok": false, "message": "Export cancelled"}));
        let saved = finish_export(&file, Some("/tmp/dir/a"), |_, _| Ok(()));
        assert_eq!(saved.result, json!({"ok": true, "message": "Saved html report to a.html", "path": "/tmp/dir/a.html"}));
        assert_eq!(saved.status.as_deref(), Some("Saved report to a.html"));
        let failed = finish_export(&file, Some("/tmp/a.html"), |_, _| Err("[Errno 13] Permission denied: '/tmp/a.html'".into()));
        assert_eq!(failed.result["message"], "Could not write file: [Errno 13] Permission denied: '/tmp/a.html'");
        assert_eq!(saved_stamp("2026-01-02T03:04:05"), "2026-01-02 03:04:05");
    }
}
