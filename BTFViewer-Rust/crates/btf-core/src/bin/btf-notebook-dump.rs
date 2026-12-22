//! `btf-notebook-dump --corpus CORPUS.json -o OUT.json`
//!
//! Rust side of tools/notebook_parity.sh: replays the programs of a corpus
//! written by tools/notebook_dump.py through `btf_core::notebook` (and
//! `btf_core::notebook::ai`) and records every step's result exactly like
//! the Python runner: `{"ok": json.dumps(result, ensure_ascii=False)}` or
//! `{"err": "<Python exception class>"}`.
//!
//! A step is `{"fn", "args"[, "set"[, "pick"]]}`; `{"$ref": REG, "path": [...]}`
//! inside `args` reads a register, `{"$trace": true}` is the corpus trace
//! (trace mode: the corpus carries `"trace": PATH`, parsed here, whose
//! Analysis Findings come from `ai::context::build_context`).
use std::cell::RefCell;
use std::collections::HashMap;

use btf_core::ai::context::{self, ViewerState};
use btf_core::ai::pyjson::{self, Opts};
use btf_core::notebook::{self as nb, ai as nai, AddEvidenceArgs, PyErr};
use btf_core::BtfTrace;
use serde_json::{json, Map, Value};

static NULL: Value = Value::Null;

struct Env {
    trace: Option<BtfTrace>,
    /// Analysis Findings per Statistics scope (`None` = full trace).
    findings: RefCell<HashMap<Option<(i64, i64)>, Value>>,
}

impl Env {
    /// `ai_dump.build_context(trace, lo, hi)["findings"]`.
    fn findings_for(&self, scope: &Value) -> Value {
        let key = scope.as_array().and_then(|a| Some((a.first()?.as_i64()?, a.get(1)?.as_i64()?)));
        let Some(t) = self.trace.as_ref() else { return Value::Null };
        self.findings
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let mut vs = ViewerState::default();
                if let Some((lo, hi)) = key {
                    vs.cursors = vec![lo, hi];
                    if hi > lo {
                        vs.stats_range = Some((lo, hi, 2));
                    }
                }
                Value::Array(context::build_context(Some(t), &vs).findings)
            })
            .clone()
    }
}

/// A step failure: a Python exception class, or a harness problem (an
/// argument shape the Rust signature cannot express) that must show as a diff.
enum Fail {
    Py(PyErr),
    Harness(String),
}

impl From<PyErr> for Fail {
    fn from(e: PyErr) -> Self {
        Fail::Py(e)
    }
}

type R = Result<Value, Fail>;

fn is_trace(v: &Value) -> bool {
    matches!(v, Value::Object(m) if m.len() == 1 && m.get("$trace") == Some(&Value::Bool(true)))
}

fn resolve(x: &Value, regs: &HashMap<String, Value>) -> Value {
    match x {
        Value::Object(m) => {
            if m.contains_key("$ref") && m.keys().all(|k| k == "$ref" || k == "path") {
                let mut v = m["$ref"].as_str().and_then(|r| regs.get(r)).cloned().unwrap_or(Value::Null);
                for p in m.get("path").and_then(Value::as_array).cloned().unwrap_or_default() {
                    v = match (&v, &p) {
                        (Value::Object(d), Value::String(k)) => d.get(k).cloned().unwrap_or(Value::Null),
                        (Value::Array(a), Value::Number(n)) if n.as_i64().is_some() => {
                            let (i, len) = (n.as_i64().unwrap(), a.len() as i64);
                            if -len <= i && i < len {
                                a[if i < 0 { (len + i) as usize } else { i as usize }].clone()
                            } else {
                                Value::Null
                            }
                        }
                        _ => Value::Null,
                    };
                    if v.is_null() {
                        break;
                    }
                }
                return v;
            }
            if is_trace(x) {
                return x.clone();
            }
            Value::Object(m.iter().map(|(k, v)| (k.clone(), resolve(v, regs))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(|v| resolve(v, regs)).collect()),
        _ => x.clone(),
    }
}

// --- argument helpers ---------------------------------------------------------

struct Args<'a>(&'a Map<String, Value>);

impl<'a> Args<'a> {
    fn v(&self, k: &str) -> &'a Value {
        self.0.get(k).unwrap_or(&NULL)
    }
    /// `Optional[...]` argument: missing / `None` → `None`.
    fn opt(&self, k: &str) -> Option<&'a Value> {
        self.0.get(k).filter(|v| !v.is_null())
    }
    /// `str` argument (callers pass a str, or `None` where Python does `str(x or "")`).
    fn s(&self, k: &str, default: &'a str) -> Result<&'a str, Fail> {
        match self.0.get(k) {
            None => Ok(default),
            Some(Value::String(s)) => Ok(s),
            Some(Value::Null) => Ok(""),
            Some(o) => Err(Fail::Harness(format!("str arg {k}={o}"))),
        }
    }
    fn i(&self, k: &str, default: i64) -> Result<i64, Fail> {
        match self.0.get(k) {
            None => Ok(default),
            Some(v) => v.as_i64().ok_or_else(|| Fail::Harness(format!("int arg {k}={v}"))),
        }
    }
    fn b(&self, k: &str, default: bool) -> Result<bool, Fail> {
        match self.0.get(k) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(v) => Err(Fail::Harness(format!("bool arg {k}={v}"))),
        }
    }
    fn list(&self, k: &str) -> Result<Option<&'a [Value]>, Fail> {
        match self.opt(k) {
            None => Ok(None),
            Some(Value::Array(a)) => Ok(Some(a)),
            Some(v) => Err(Fail::Harness(format!("list arg {k}={v}"))),
        }
    }
    fn strs(&self, k: &str) -> Result<Option<Vec<String>>, Fail> {
        match self.list(k)? {
            None => Ok(None),
            Some(a) => a
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(|| Fail::Harness(format!("str list {k}"))))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
        }
    }
    fn ints(&self, k: &str) -> Result<Option<Vec<i64>>, Fail> {
        match self.list(k)? {
            None => Ok(None),
            Some(a) => a
                .iter()
                .map(|v| v.as_i64().ok_or_else(|| Fail::Harness(format!("int list {k}"))))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
        }
    }
    fn trace<'e>(&self, env: &'e Env) -> Option<&'e BtfTrace> {
        if is_trace(self.v("trace")) {
            env.trace.as_ref()
        } else {
            None
        }
    }
}

fn opt_v(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

fn strs_v(v: Vec<String>) -> Value {
    Value::Array(v.into_iter().map(Value::String).collect())
}

fn ints_v(v: Vec<i64>) -> Value {
    Value::Array(v.into_iter().map(Value::from).collect())
}

/// `_InvestigationNotebookDialog._finding_options` rule ids.
fn rule_ids_of(findings: &Value) -> Result<Vec<String>, Fail> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for f in findings.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let Value::Object(m) = f else { return Err(Fail::Py(PyErr::AttributeError)) };
        let pick = |k: &str| m.get(k).filter(|v| btf_core::ai::truthy(v));
        let rid = match pick("rule_id").or_else(|| pick("id")) {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(v) => v.to_string(),
            None => String::new(),
        };
        if rid.is_empty() || !seen.insert(rid.clone()) {
            continue;
        }
        out.push(rid);
    }
    Ok(out)
}

/// `public_constants()` of tools/notebook_dump.py (names sorted like `dir()`).
fn constants() -> Value {
    fn table(t: &[(&str, &str)]) -> Value {
        Value::Object(t.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect())
    }
    fn list(t: &[&str]) -> Value {
        Value::Array(t.iter().map(|v| Value::from(*v)).collect())
    }
    fn sorted(pairs: Vec<(&str, Value)>) -> Value {
        let mut pairs = pairs;
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    let s = |v: &str| Value::from(v);
    let nbc = sorted(vec![
        ("BM_CONCLUSION", s(nb::BM_CONCLUSION)),
        ("BM_CONTRADICTING", s(nb::BM_CONTRADICTING)),
        ("BM_HYPOTHESIS", s(nb::BM_HYPOTHESIS)),
        ("BM_OBSERVATION", s(nb::BM_OBSERVATION)),
        ("BM_SUPPORTING", s(nb::BM_SUPPORTING)),
        ("BM_VERIFICATION", s(nb::BM_VERIFICATION)),
        ("BOOKMARK_TYPES", list(nb::BOOKMARK_TYPES)),
        ("BOOKMARK_TYPE_LABELS", table(nb::BOOKMARK_TYPE_LABELS)),
        ("EVIDENCE_AUTHORS", list(nb::EVIDENCE_AUTHORS)),
        ("EVIDENCE_BOOKMARK_TYPES", list(nb::EVIDENCE_BOOKMARK_TYPES)),
        ("EVIDENCE_KINDS", list(nb::EVIDENCE_KINDS)),
        ("EVIDENCE_KIND_LABELS", table(nb::EVIDENCE_KIND_LABELS)),
        ("EVIDENCE_PROTECTED_FIELDS", list(nb::EVIDENCE_PROTECTED_FIELDS)),
        ("EVIDENCE_SOURCES", list(nb::EVIDENCE_SOURCES)),
        ("EV_AUTHOR_AI", s(nb::EV_AUTHOR_AI)),
        ("EV_AUTHOR_BTFVIEWER", s(nb::EV_AUTHOR_BTFVIEWER)),
        ("EV_AUTHOR_USER", s(nb::EV_AUTHOR_USER)),
        ("EV_KIND_DERIVED", s(nb::EV_KIND_DERIVED)),
        ("EV_KIND_ESTIMATE", s(nb::EV_KIND_ESTIMATE)),
        ("EV_KIND_HEURISTIC", s(nb::EV_KIND_HEURISTIC)),
        ("EV_KIND_MEASURED", s(nb::EV_KIND_MEASURED)),
        ("EV_SOURCE_AI", s(nb::EV_SOURCE_AI)),
        ("EV_SOURCE_COMPARE", s(nb::EV_SOURCE_COMPARE)),
        ("EV_SOURCE_FINDINGS", s(nb::EV_SOURCE_FINDINGS)),
        ("EV_SOURCE_STATISTICS", s(nb::EV_SOURCE_STATISTICS)),
        ("EV_SOURCE_TIMELINE", s(nb::EV_SOURCE_TIMELINE)),
        ("EV_SOURCE_USER", s(nb::EV_SOURCE_USER)),
        ("FACT_TYPES", list(nb::FACT_TYPES)),
        ("INTERPRETATION_TYPES", list(nb::INTERPRETATION_TYPES)),
        ("INVESTIGATION_SCHEMA", s(nb::INVESTIGATION_SCHEMA)),
        ("LINK_RELATIONS", list(nb::LINK_RELATIONS)),
        ("NB_EMPTY_BLANK", s(nb::NB_EMPTY_BLANK)),
        ("NB_EMPTY_FROM_FINDINGS", s(nb::NB_EMPTY_FROM_FINDINGS)),
        ("NB_SECTION_LABELS", table(nb::NB_SECTION_LABELS)),
        ("NB_SECTION_ORDER", list(nb::NB_SECTION_ORDER)),
        ("NB_STATUS_CLOSED", s(nb::NB_STATUS_CLOSED)),
        ("NB_STATUS_NEEDS_EVIDENCE", s(nb::NB_STATUS_NEEDS_EVIDENCE)),
        ("NB_STATUS_OPEN", s(nb::NB_STATUS_OPEN)),
        ("NB_STATUS_READY", s(nb::NB_STATUS_READY)),
        ("NOTEBOOK_STATUSES", list(nb::NOTEBOOK_STATUSES)),
        ("NOTEBOOK_STATUS_LABELS", table(nb::NOTEBOOK_STATUS_LABELS)),
        ("REF_ENTITY", s(nb::REF_ENTITY)),
        ("REF_EVIDENCE", s(nb::REF_EVIDENCE)),
        ("REF_FINDING", s(nb::REF_FINDING)),
        ("REF_KINDS", list(nb::REF_KINDS)),
        ("REF_METRIC", s(nb::REF_METRIC)),
        ("REF_RANGE", s(nb::REF_RANGE)),
    ]);
    let actions =
        Value::Array(nai::NB_AI_ACTIONS.iter().map(|(a, b, c)| json!([a, b, c])).collect());
    let aic = sorted(vec![
        ("NB_AI_ACTIONS", actions),
        ("NB_AI_ACTION_LABELS", table(nai::NB_AI_ACTION_LABELS)),
        ("NB_AI_ACTION_PROMPTS", table(nai::NB_AI_ACTION_PROMPTS)),
        ("NB_AI_DISABLED_REASON", s(nai::NB_AI_DISABLED_REASON)),
        ("NB_PROPOSAL_REPLY_FORMAT", s(nai::NB_PROPOSAL_REPLY_FORMAT)),
        ("NB_PROPOSAL_REPLY_TOKENS", Value::from(nai::NB_PROPOSAL_REPLY_TOKENS)),
        ("NB_PROPOSAL_TRUNCATED_HINT", s(nai::NB_PROPOSAL_TRUNCATED_HINT)),
        ("OP_CONFIRM", s(nai::OP_CONFIRM)),
        ("OP_OK", s(nai::OP_OK)),
        ("OP_REJECTED", s(nai::OP_REJECTED)),
        ("PROPOSAL_OPS", list(nai::PROPOSAL_OPS)),
        ("PROPOSAL_SCHEMA", s(nai::PROPOSAL_SCHEMA)),
    ]);
    json!({"nb": nbc, "ai": aic})
}

fn call(fname: &str, a: &Args, env: &Env) -> R {
    let angle = |v: i64| format!("<{v}>");
    let us = |v: i64| format!("{v} us");
    Ok(match fname {
        "_constants" => constants(),
        "_findings" => env.findings_for(a.v("scope")),
        "_rule_ids" => strs_v(rule_ids_of(a.v("findings"))?),
        // --- model ---
        "normalize_evidence_card" => opt_v(nb::try_normalize_evidence_card(a.v("card"), a.opt("refs"))?),
        "evidence_card_is_measured" => Value::Bool(nb::evidence_card_is_measured(a.v("card"))),
        "guard_evidence_changes" => {
            let (c, dropped) = nb::try_guard_evidence_changes(a.v("card"), a.opt("changes"))?;
            json!([c, strs_v(dropped)])
        }
        "trace_identity" => nb::trace_identity(a.trace(env), a.s("filename", "")?),
        "new_investigation" => {
            nb::try_new_investigation(a.s("title", "")?, a.opt("trace_identity"), a.opt("analysis_range"))?
        }
        "normalize_ref" => opt_v(nb::try_normalize_ref(a.v("ref"))?),
        "add_bookmark" => nb::try_add_bookmark(
            a.v("inv"),
            a.s("type", "")?,
            a.s("title", "")?,
            a.s("note", "")?,
            a.opt("refs"),
            a.s("bookmark_id", "")?,
            a.opt("evidence"),
        )?,
        "add_evidence" => {
            let d = AddEvidenceArgs::default();
            let args = AddEvidenceArgs {
                title: a.s("title", d.title)?,
                note: a.s("note", d.note)?,
                role: a.s("role", d.role)?,
                source: a.s("source", d.source)?,
                kind: a.s("kind", d.kind)?,
                author: a.s("author", d.author)?,
                refs: a.opt("refs"),
                task: a.s("task", d.task)?,
                core: a.s("core", d.core)?,
                value: a.v("value"),
                unit: a.s("unit", d.unit)?,
                scope: a.opt("scope"),
                trace_id: a.s("trace_id", d.trace_id)?,
                hypothesis_id: a.s("hypothesis_id", d.hypothesis_id)?,
                created_at: a.s("created_at", d.created_at)?,
                bookmark_id: a.s("bookmark_id", d.bookmark_id)?,
            };
            nb::try_add_evidence(a.v("inv"), &args)?
        }
        "update_evidence_explanation" => nb::try_update_evidence_explanation(
            a.v("inv"),
            a.s("bookmark_id", "")?,
            a.s("note", "")?,
            a.s("updated_at", "")?,
        )?,
        "apply_evidence_edit" => {
            let (inv, dropped) = nb::try_apply_evidence_edit(
                a.v("inv"),
                a.s("bookmark_id", "")?,
                a.opt("changes"),
                a.s("updated_at", "")?,
            )?;
            json!([inv, strs_v(dropped)])
        }
        "update_bookmark" => {
            let empty = Value::Object(Map::new());
            nb::try_update_bookmark(a.v("inv"), a.s("bookmark_id", "")?, a.opt("changes").unwrap_or(&empty))?
        }
        "remove_bookmark" => nb::try_remove_bookmark(a.v("inv"), a.s("bookmark_id", "")?)?,
        "move_bookmark" => {
            let within = a.strs("within")?;
            let within: Option<Vec<&str>> = within.as_ref().map(|w| w.iter().map(String::as_str).collect());
            nb::try_move_bookmark(a.v("inv"), a.s("bookmark_id", "")?, a.i("delta", 0)?, within.as_deref())?
        }
        "link_bookmarks" => nb::try_link_bookmarks(
            a.v("inv"),
            a.s("from_id", "")?,
            a.s("to_id", "")?,
            a.s("relation", "relates")?,
        )?,
        "unlink_bookmarks" => nb::try_unlink_bookmarks(a.v("inv"), a.s("from_id", "")?, a.s("to_id", "")?)?,
        "set_conclusion" => nb::try_set_conclusion(a.v("inv"), a.s("text", "")?)?,
        "add_unresolved_question" => nb::try_add_unresolved_question(a.v("inv"), a.s("text", "")?)?,
        "remove_unresolved_question" => nb::try_remove_unresolved_question(a.v("inv"), a.s("text", "")?)?,
        "derive_status" => Value::from(nb::try_derive_status(a.v("inv"))?),
        "set_status" => nb::try_set_status(a.v("inv"), a.s("status", "")?, a.s("updated_at", "")?)?,
        "touch_investigation" => nb::try_touch_investigation(a.v("inv"), a.s("updated_at", "")?)?,
        "migrate_investigation" => nb::try_migrate_investigation(a.v("inv"))?,
        "dump_investigation" => Value::String(nb::try_dump_investigation(a.v("inv"))?),
        "load_investigation" => nb::try_load_investigation(a.v("raw"))?,
        // --- presentation ---
        "evidence_nav_targets" => nb::try_evidence_nav_targets(a.opt("bookmark"))?,
        "evidence_scope_restore_plan" => {
            let fmt: Option<&dyn Fn(i64) -> String> = match a.s("fmt", "")? {
                "angle" => Some(&angle),
                "us" => Some(&us),
                _ => None,
            };
            opt_v(nb::try_evidence_scope_restore_plan(a.opt("card"), a.opt("current_scope"), fmt)?)
        }
        "investigation_sections" => nb::try_investigation_sections(a.v("inv"), a.opt("broken"))?,
        "investigation_header" => nb::try_investigation_header(a.v("inv"), a.opt("broken"))?,
        // --- history ---
        "empty_notebook_history" => nb::empty_notebook_history(),
        "push_notebook_state" => nb::try_push_notebook_state(a.opt("history"), a.v("inv"), a.i("limit", 100)?)?,
        "notebook_undo" => nb::try_notebook_undo(a.opt("history"))?,
        "notebook_redo" => nb::try_notebook_redo(a.opt("history"))?,
        "notebook_goto" => nb::try_notebook_goto(a.opt("history"), a.i("index", 0)?)?,
        "notebook_history_state" => nb::try_notebook_history_state(a.opt("history"))?,
        // --- references ---
        "detect_broken_references" => {
            let rules = a.strs("known_rule_ids")?;
            let ents = a.strs("known_entities")?;
            nb::try_detect_broken_references(
                a.v("inv"),
                a.trace(env),
                rules.as_deref(),
                ents.as_deref(),
                a.opt("current_identity"),
            )?
        }
        "conclusion_evidence_chains" => nb::try_conclusion_evidence_chains(a.v("inv"))?,
        // --- seeding ---
        "investigation_from_case" => {
            let ids = a.strs("case_finding_ids")?.unwrap_or_default();
            nb::try_investigation_from_case(
                &ids,
                a.list("findings")?.unwrap_or(&[]),
                a.opt("trace_identity"),
                a.opt("analysis_range"),
                a.s("title", "")?,
            )?
        }
        "top_findings_for_start" => Value::Array(nb::top_findings_for_start(a.list("findings")?, a.i("limit", 3)?)),
        "scaffold_investigation_from_findings" => nb::try_scaffold_investigation_from_findings(
            a.v("inv"),
            a.list("findings")?,
            a.opt("cursor_range"),
            a.i("limit", 8)?,
            a.b("include_info", false)?,
        )?,
        // --- AI layer ---
        "nb_ai_action_reason" => Value::String(nai::try_nb_ai_action_reason(
            a.s("action_id", "")?,
            a.v("inv"),
            a.b("ai_enabled", false)?,
            a.b("has_second_trace", false)?,
        )?),
        "parse_question_suggestion" => Value::String(nai::parse_question_suggestion(a.s("reply_text", "")?)),
        "parse_reply_blocks" => nai::parse_reply_blocks(a.s("reply_text", "")?),
        "extract_notebook_proposal" => opt_v(nai::extract_notebook_proposal(a.s("text", "")?)),
        "looks_like_truncated_proposal" => Value::Bool(nai::looks_like_truncated_proposal(a.s("text", "")?)),
        "summarize_notebook_proposal_for_chat" => {
            Value::String(nai::try_summarize_notebook_proposal_for_chat(a.s("text", "")?)?)
        }
        "collaborate_header" => {
            nai::try_collaborate_header(a.v("inv"), a.opt("broken"), a.i("selected_count", 0)?)?
        }
        "collaborate_context" => {
            let sel = a.strs("selected_evidence_ids")?;
            nai::try_collaborate_context(
                a.v("inv"),
                a.s("action", "")?,
                a.list("findings")?,
                sel.as_deref(),
                a.opt("broken"),
            )?
        }
        "collaborate_digest" => Value::String(nai::try_collaborate_digest(a.v("ctx"))?),
        "strip_model_secrets" => nai::strip_model_secrets(a.v("meta")),
        "validate_proposal" => nai::try_validate_proposal(
            a.v("inv"),
            a.v("proposal"),
            a.list("findings")?,
            a.b("allow_other_trace", false)?,
        )?,
        "proposal_diff" => nai::try_proposal_diff(a.v("inv"), a.v("validated"))?,
        "apply_proposal" => {
            let acc = a.ints("accept_indices")?;
            let conf = a.ints("confirmed_indices")?;
            let (inv, applied, skipped) = nai::try_apply_proposal(
                a.v("inv"),
                a.v("validated"),
                acc.as_deref(),
                a.b("accept_all", false)?,
                conf.as_deref(),
                a.s("now", "")?,
            )?;
            json!([inv, ints_v(applied), ints_v(skipped)])
        }
        other => return Err(Fail::Harness(format!("unknown fn {other}"))),
    })
}

fn run_program(prog: &Value, env: &Env) -> Vec<Value> {
    let mut regs: HashMap<String, Value> = HashMap::new();
    let mut out = vec![];
    for st in prog["steps"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let args = match resolve(&st["args"], &regs) {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        match call(st["fn"].as_str().unwrap_or(""), &Args(&args), env) {
            Ok(res) => {
                out.push(json!({"ok": pyjson::dumps(&res, Opts::DEFAULT_UTF8)}));
                if let Some(reg) = st["set"].as_str().filter(|s| !s.is_empty()) {
                    let v = match st["pick"].as_i64() {
                        Some(i) => res.get(i as usize).cloned().unwrap_or(Value::Null),
                        None => res,
                    };
                    regs.insert(reg.to_string(), v);
                }
            }
            Err(Fail::Py(e)) => out.push(json!({"err": e.name()})),
            Err(Fail::Harness(msg)) => out.push(json!({"err": format!("HARNESS: {msg}")})),
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut corpus, mut out) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--corpus" => {
                corpus = next;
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
    let (Some(corpus), Some(out)) = (corpus, out) else {
        eprintln!("usage: btf-notebook-dump --corpus CORPUS.json -o OUT.json");
        std::process::exit(2);
    };
    let corpus: Value =
        serde_json::from_str(&std::fs::read_to_string(&corpus).expect("corpus")).expect("corpus json");
    let env = Env {
        trace: corpus["trace"].as_str().map(|path| btf_core::parse_btf(path, None).expect("parse trace")),
        findings: RefCell::new(HashMap::new()),
    };
    let programs: Vec<Value> = corpus["programs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|p| json!({"name": p["name"], "out": run_program(p, &env)}))
        .collect();
    let doc = json!({ "programs": programs });
    std::fs::write(&out, pyjson::dumps(&doc, Opts::COMPACT_UTF8)).expect("write");
}
