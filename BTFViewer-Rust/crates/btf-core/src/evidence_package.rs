//! Compact AI evidence package (`ai_evidence_package.py`).
//!
//! Assembles only the evidence needed to answer one question (question and
//! range, trace-health status + limitations, entities, statistics, event
//! context, findings / bookmarks) plus stable identifiers and the
//! fact / inference / missing-evidence instruction. Pure and deterministic;
//! the package is the Python dict as a `serde_json::Value`.
use crate::ai::evidence::pyv::pystr;
use crate::ai::pyjson::{dumps, Opts};
use crate::ai::task_alias::{is_system_task, trace_task_names, TaskNameSwap};
use crate::ai::truthy;
use crate::compare::pyfmt::py_isspace;
use crate::compare::trace_summary_snapshot;
use crate::model::BtfTrace;
use crate::names::task_display_name;
use crate::stats::common::commas;
use indexmap::IndexMap;
use serde_json::{json, Map, Value};

pub const EVIDENCE_PACKAGE_SCHEMA: &str = "btf-viewer-evidence/1";

pub const RESPONSE_CONTRACT: [&str; 5] = [
    "Confirmed observations",
    "Possible explanations",
    "Contradicting or missing evidence",
    "Recommended verification steps",
    "Evidence references",
];

const INSTRUCTIONS: &str = "Answer only from the evidence below. Separate confirmed observations from \
inferences, and name missing evidence explicitly. Every claim must cite an \
evidence id or a time/value from this package; mark any uncited statement \
as unverified. If the evidence is insufficient, say so.";

/// `METRIC_DEFINITIONS` (parser.py): key, term, definition, keywords.
pub const METRIC_DEFINITIONS: &[(&str, &str, &str, &[&str])] = &[
    ("exec", "Execution time",
     "Duration of one continuous on-CPU slice of a task. A preempted operation appears as several slices; Max is an observed maximum, not a proven WCET.",
     &["exec", "execution"]),
    ("off_cpu_gap", "Off-CPU gap",
     "Time from the end of one task slice to the start of the same task’s next slice. It covers preemption, sleep, waiting and suspension alike, so it is not proof of blocking.",
     &["off-cpu", "off_cpu", "gap", "block"]),
    ("response", "Response time (heuristic)",
     "Estimated ready-to-completion window: from the end of the previous slice to the end of the current one. Not a recorded release/completion pair.",
     &["response"]),
    ("dispatch", "Dispatch latency",
     "Time from a recorded ready point (task create or STI resume) to the task’s next switch-in. Wakeups without a task ID are not covered; when several ready events precede one switch-in, only the earliest is kept.",
     &["dispatch", "scheduling latency"]),
    ("migration", "Core migration",
     "A task’s consecutive slices running on different cores. The gap between them is compared against the same task’s same-core gaps as a baseline.",
     &["migration", "migrate"]),
    ("affinity", "Affinity change to run",
     "Time from an affinity_set note to the task’s next slice on a core the new mask allows.",
     &["affinity"]),
    ("priority", "Priority inheritance episode",
     "Span from a priority_inherit note to the matching priority_restore (or the end of the trace). On-CPU and off-CPU split the span by the holder’s slices; boost→run is the delay until the holder first runs after the boost.",
     &["priority", "inherit", "boost"]),
    ("sync_hold", "Mutex / semaphore span",
     "Time from a take to the paired give on the same object generation. Spans are labelled by kind (owned hold, binary/counting token, or cross-task give); a recreated handle starts a new generation.",
     &["mutex", "semaphore", "hold", "sync"]),
    ("queue", "Queue residence",
     "Time from a send to the receive it is paired with. Pairing assumes FIFO order, which the trace does not record directly.",
     &["queue"]),
    ("interval", "Interval instance",
     "Span between instrumented start and stop markers. On-CPU and off-CPU split the span by the task running on the start core.",
     &["interval"]),
    ("suspended", "Suspended time",
     "Time from a task’s suspend note to its resume note; spans still open at the end of the trace are counted separately.",
     &["suspend"]),
    ("percentile", "Percentiles (p50/p95/p99)",
     "Nearest-rank: the value at position ⌈n·p⌉ of the sorted samples. Below 20 samples p95 and p99 equal the max; below 100 samples p99 equals the max.",
     &["p50", "p95", "p99", "percentile"]),
];

/// `_metric_definitions_for(names)` (case-insensitive keyword match).
pub fn metric_definitions_for(names: &[String]) -> Vec<Value> {
    let low: Vec<String> = names.iter().map(|n| crate::compare::pyfmt::lower(n)).collect();
    METRIC_DEFINITIONS
        .iter()
        .filter(|(_, _, _, kws)| kws.iter().any(|kw| low.iter().any(|n| n.contains(kw))))
        .map(|(key, term, text, _)| json!({"key": key, "term": term, "definition": text}))
        .collect()
}

/// `_trace_summary_snapshot(trace, lo, hi)` as the Python dict.
pub fn trace_summary_json(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Value {
    let s = trace_summary_snapshot(t, lo, hi);
    let f = |x: Option<f64>| x.and_then(serde_json::Number::from_f64).map(Value::Number).unwrap_or(Value::Null);
    json!({
        "span_ns": s.span_ns,
        "tasks": s.tasks,
        "segments": s.segments,
        "sti_events": s.sti_events,
        "context_switches": s.context_switches,
        "gap_avg_ns": s.gap_avg_ns,
        "gap_max_ns": s.gap_max_ns,
        "migrations": s.migrations,
        "migrated_tasks": s.migrated_tasks,
        "time_scale": t.time_scale,
        "load_balance_score": f(s.load_balance_score),
        "load_balance_sigma": f(s.load_balance_sigma),
        "tick_health": s.tick_health,
        "tick_mode": s.tick_mode,
        "tick_count": s.tick_count,
        "missed_ticks": s.missed_ticks,
    })
}

const SUMMARY_KEYS: [&str; 14] = [
    "span_ns", "tasks", "segments", "sti_events", "context_switches",
    "gap_avg_ns", "gap_max_ns", "migrations", "migrated_tasks",
    "load_balance_score", "load_balance_sigma", "tick_health", "missed_ticks",
    "time_scale",
];

fn compact_summary(summary: Option<&Value>) -> Value {
    let mut out = Map::new();
    if let Some(Value::Object(m)) = summary {
        for k in SUMMARY_KEYS {
            if let Some(v) = m.get(k).filter(|v| !v.is_null()) {
                out.insert(k.into(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// Everything `build_evidence_package(...)` takes.
#[derive(Default)]
pub struct PackageInput<'a> {
    pub question: &'a str,
    pub scope: &'a str,
    /// `analysis_range={"start": lo, "end": hi}`.
    pub analysis_range: Option<(i64, i64)>,
    pub trace_name: &'a str,
    pub trace_summary: Option<&'a Value>,
    pub health: Option<&'a Value>,
    pub findings: &'a [Value],
    pub investigation: Option<&'a Value>,
    pub entities: &'a [String],
    pub cores: &'a [String],
    pub statistics: &'a [Value],
    pub event_context: &'a [Value],
    pub redact_names: bool,
    /// The display names of all tasks of the trace, which `redact_names` looks
    /// for in the texts (`entities` are only the first few).
    pub task_names: &'a [String],
}

/// The aliases of the tasks (first-seen order → `task_N`), and what finds
/// their names in texts.
struct Redactor {
    on: bool,
    alias: IndexMap<String, String>,
    names: TaskNameSwap,
    typed_names: TaskNameSwap,
}

impl Redactor {
    fn new(p: &PackageInput) -> Self {
        let known: Vec<String> = if p.redact_names { [p.task_names, p.entities].concat() } else { vec![] };
        Self {
            on: p.redact_names,
            alias: IndexMap::new(),
            names: TaskNameSwap::new(&known, false, "task_"),
            typed_names: TaskNameSwap::new(&known, true, "task_"),
        }
    }

    /// `red(v)` = `_redact_name(str(v or ""), redact_names, alias_map)`.
    fn red(&mut self, v: &Value) -> String {
        let name = if truthy(v) { pystr(v) } else { String::new() };
        if !self.on || name.is_empty() || is_system_task(&name) {
            return name;
        }
        let next = self.alias.len() + 1;
        self.alias.entry(name).or_insert_with(|| format!("task_{next}")).clone()
    }

    /// `text(v)`: the names in a text of the viewer.
    fn text(&mut self, v: &Value) -> String {
        let s = if truthy(v) { pystr(v) } else { String::new() };
        if self.on { self.names.swap(&s, &mut self.alias) } else { s }
    }

    /// `text(v, typed=True)`: the user wrote it, who may leave out the id of a
    /// task.
    fn typed(&mut self, v: &Value) -> String {
        let s = if truthy(v) { pystr(v) } else { String::new() };
        if self.on { self.typed_names.swap(&s, &mut self.alias) } else { s }
    }

    /// `texts_in(v)`: every string value.
    fn texts_in(&mut self, v: Value) -> Value {
        match v {
            Value::String(_) => json!(self.text(&v)),
            Value::Array(a) => a.into_iter().map(|x| self.texts_in(x)).collect(),
            Value::Object(m) => Value::Object(m.into_iter().map(|(k, x)| (k, self.texts_in(x))).collect()),
            other => other,
        }
    }
}

static NULL: Value = Value::Null;

fn g<'a>(d: &'a Value, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&NULL)
}

/// `str(d.get(k) or default)`.
fn s_or(d: &Value, k: &str, default: &str) -> String {
    let v = g(d, k);
    if truthy(v) {
        pystr(v)
    } else {
        default.to_string()
    }
}

/// `list(x or [])` of a JSON value.
fn list_or_empty(v: &Value) -> Vec<Value> {
    match v {
        _ if !truthy(v) => vec![],
        Value::Array(a) => a.clone(),
        Value::String(s) => s.chars().map(|c| json!(c.to_string())).collect(),
        Value::Object(m) => m.keys().map(|k| json!(k)).collect(),
        _ => vec![],
    }
}

/// `str.strip()` with Python's whitespace set.
fn py_strip(s: &str) -> String {
    s.trim_matches(py_isspace).to_string()
}

/// `build_evidence_package(...)`.
pub fn build_evidence_package(p: &PackageInput) -> Value {
    // The aliases are numbered in the order of the calls below, as in Python.
    let mut r = Redactor::new(p);

    let mut fnd: Vec<Value> = vec![];
    for (i, f) in p.findings.iter().enumerate() {
        if !f.is_object() {
            continue;
        }
        let rule = ["rule_id", "id"].iter().map(|k| g(f, k)).find(|v| truthy(v)).map(pystr).unwrap_or_default();
        let obs = r.text(["observation", "title", "text"].iter().map(|k| g(f, k)).find(|v| truthy(v)).unwrap_or(&NULL));
        let ents: Vec<Value> = list_or_empty(g(f, "entities")).iter().map(|e| json!(r.red(e))).collect();
        let measured = r.texts_in(Value::Array(list_or_empty(g(f, "measured_values"))));
        let basis = r.text(g(f, "comparison_basis"));
        let limitations = r.texts_in(Value::Array(list_or_empty(g(f, "limitations"))));
        fnd.push(json!({
            "id": format!("F{}", i + 1),
            "rule_id": rule,
            "severity": s_or(f, "severity", "info"),
            "observation": obs,
            "entities": ents,
            "measured_values": measured,
            "comparison_basis": basis,
            "limitations": limitations,
        }));
    }

    let inv = p.investigation.filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    let mut bms: Vec<Value> = vec![];
    for b in list_or_empty(g(&inv, "bookmarks")) {
        if !b.is_object() {
            continue;
        }
        let mut refs: Vec<Value> = list_or_empty(g(&b, "refs")).into_iter().filter(Value::is_object).collect();
        for x in refs.iter_mut().filter(|_| p.redact_names) {
            for key in ["label", "entity", "metric"] {
                if truthy(g(x, key)) {
                    let text = if key == "metric" { r.text(g(x, key)) } else { r.typed(g(x, key)) };
                    x[key] = json!(text);
                }
            }
        }
        // The id of a bookmark is made of its title.
        let id = if p.redact_names { format!("B{}", bms.len() + 1) } else { s_or(&b, "id", "") };
        let title = r.typed(g(&b, "title"));
        let note = r.typed(g(&b, "note"));
        bms.push(json!({
            "id": id,
            "type": s_or(&b, "type", "observation"),
            "title": title,
            "note": note,
            "refs": refs,
        }));
    }

    let mut stats: Vec<Value> = vec![];
    for s in p.statistics {
        if !s.is_object() {
            continue;
        }
        let ent = r.red(g(s, "entity"));
        stats.push(json!({
            "name": s_or(s, "name", ""),
            "value": g(s, "value").clone(),
            "unit": s_or(s, "unit", ""),
            "sample_count": g(s, "sample_count").clone(),
            "entity": ent,
        }));
    }

    let mut evc: Vec<Value> = vec![];
    for e in p.event_context {
        if !e.is_object() {
            continue;
        }
        let detail_src = if truthy(g(e, "detail")) { g(e, "detail") } else { g(e, "task") };
        let detail = r.red(detail_src);
        evc.push(json!({
            "time": g(e, "time").clone(),
            "kind": s_or(e, "kind", ""),
            "detail": detail,
            "core": s_or(e, "core", ""),
        }));
    }

    let health_block = match p.health {
        Some(h) if h.is_object() => {
            let ic = h.get("issue_count").or_else(|| h.get("issueCount")).cloned().unwrap_or(json!(0));
            // `int(x or 0)` (a non-numeric string raises in Python; 0 here).
            let issue_count = if truthy(&ic) { crate::investigation_findings::py_int(&ic).unwrap_or(0) } else { 0 };
            let limits = ["metric_limitations", "metricLimitations"].iter().map(|k| g(h, k)).find(|v| truthy(v)).cloned().unwrap_or(json!([]));
            let avail_src = ["metric_availability", "metricAvailability"].iter().map(|k| g(h, k)).find(|v| truthy(v)).cloned().unwrap_or(json!([]));
            let availability: Vec<Value> = list_or_empty(&avail_src)
                .into_iter()
                .filter(|a| a.is_object() && g(a, "state").as_str() != Some("available"))
                .map(|a| json!({"metric": s_or(&a, "metric", ""), "state": s_or(&a, "state", ""), "reason": s_or(&a, "reason", "")}))
                .collect();
            json!({
                "status": s_or(h, "status", ""),
                "issue_count": issue_count,
                "limitations": list_or_empty(&limits),
                "availability": availability,
            })
        }
        _ => Value::Null,
    };

    let question = r.typed(&json!(p.question));
    let scope = r.text(&json!(p.scope));
    let entities: Vec<Value> = p.entities.iter().map(|e| json!(r.red(&json!(e)))).collect();
    let conclusion = r.typed(g(&inv, "conclusion"));
    let unresolved: Vec<Value> =
        list_or_empty(g(&inv, "unresolved_questions")).iter().map(|q| json!(r.typed(q))).collect();
    let stat_names: Vec<String> = stats.iter().map(|s| s_or(s, "name", "")).collect();

    let mut pkg = Map::new();
    pkg.insert("schema".into(), json!(EVIDENCE_PACKAGE_SCHEMA));
    pkg.insert("question".into(), json!(py_strip(&question)));
    pkg.insert("scope".into(), json!(py_strip(&scope)));
    pkg.insert(
        "analysis_range".into(),
        p.analysis_range.map(|(a, b)| json!({"start": a, "end": b})).unwrap_or(Value::Null),
    );
    pkg.insert(
        "trace".into(),
        json!({
            "name": if p.redact_names { "(redacted)".to_string() } else { p.trace_name.to_string() },
            "summary": compact_summary(p.trace_summary),
        }),
    );
    pkg.insert("trace_health".into(), health_block);
    pkg.insert("entities".into(), Value::Array(entities));
    pkg.insert("cores".into(), json!(p.cores));
    pkg.insert("statistics".into(), Value::Array(stats));
    pkg.insert("definitions".into(), Value::Array(metric_definitions_for(&stat_names)));
    pkg.insert("event_context".into(), Value::Array(evc));
    pkg.insert("findings".into(), Value::Array(fnd));
    pkg.insert("bookmarks".into(), Value::Array(bms));
    pkg.insert("conclusion_so_far".into(), json!(conclusion));
    pkg.insert("unresolved_questions".into(), Value::Array(unresolved));
    pkg.insert("instructions".into(), json!(INSTRUCTIONS));
    pkg.insert("response_contract".into(), json!(RESPONSE_CONTRACT));
    pkg.insert("redacted".into(), json!(p.redact_names));
    if p.redact_names && !r.alias.is_empty() {
        pkg.insert("alias_note".into(), json!("Task names replaced with task_N aliases for privacy."));
    }
    Value::Object(pkg)
}

/// Every dict's keys sorted (`sort_keys=True`).
fn sort_keys(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sort_keys(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

/// `json.dumps(pkg, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`.
pub fn compact_json(pkg: &Value) -> String {
    dumps(&sort_keys(pkg), Opts::COMPACT_UTF8)
}

/// `json.dump(pkg, fh, ensure_ascii=False, indent=2, sort_keys=True)` — the
/// saved file's bytes (no trailing newline, like `json.dump`).
pub fn file_json(pkg: &Value) -> String {
    dumps(&sort_keys(pkg), Opts::INDENT2_UTF8)
}

/// `estimate_tokens(package)` (~4 chars per token).
pub fn estimate_tokens(pkg: &Value) -> i64 {
    let n = compact_json(pkg).chars().count() as i64;
    ((n + 3) / 4).max(1)
}

fn arr_len(pkg: &Value, k: &str) -> i64 {
    g(pkg, k).as_array().map_or(0, Vec::len) as i64
}

/// `evidence_package_size(package)`.
pub fn evidence_package_size(pkg: &Value) -> Value {
    let text = compact_json(pkg);
    json!({
        "bytes": text.len(),
        "chars": text.chars().count(),
        "approx_tokens": estimate_tokens(pkg),
        "findings": arr_len(pkg, "findings"),
        "bookmarks": arr_len(pkg, "bookmarks"),
        "statistics": arr_len(pkg, "statistics"),
        "event_context": arr_len(pkg, "event_context"),
    })
}

/// `format_evidence_package_preview(package)`.
pub fn format_evidence_package_preview(pkg: &Value) -> String {
    let mut lines: Vec<String> = vec![];
    let size = evidence_package_size(pkg);
    let redacted = if truthy(g(pkg, "redacted")) { "  (task names redacted)" } else { "" };
    lines.push(format!(
        "Evidence package — ~{} tokens, {} bytes{redacted}",
        size["approx_tokens"],
        commas(size["bytes"].as_i64().unwrap_or(0))
    ));
    lines.push(String::new());
    lines.push(format!("Question: {}", s_or(pkg, "question", "(none)")));
    if truthy(g(pkg, "scope")) {
        lines.push(format!("Scope: {}", pystr(g(pkg, "scope"))));
    }
    let rng = g(pkg, "analysis_range");
    if truthy(rng) {
        lines.push(format!("Range: {} – {}", pystr(g(rng, "start")), pystr(g(rng, "end"))));
    }
    let th = g(pkg, "trace_health");
    if truthy(th) {
        let lims: Vec<String> = list_or_empty(g(th, "limitations")).iter().map(pystr).collect();
        let lim = if truthy(g(th, "limitations")) { format!("; limited: {}", lims.join(", ")) } else { String::new() };
        lines.push(format!("Trace health: {} ({} issue(s)){lim}", pystr(g(th, "status")), pystr(g(th, "issue_count"))));
        for a in list_or_empty(g(th, "availability")) {
            let reason = if truthy(g(&a, "reason")) { format!(" — {}", pystr(g(&a, "reason"))) } else { String::new() };
            lines.push(format!("  {}: {}{reason}", pystr(g(&a, "metric")), pystr(g(&a, "state"))));
        }
    }
    if truthy(g(pkg, "entities")) {
        let ents: Vec<String> = list_or_empty(g(pkg, "entities")).iter().take(20).map(pystr).collect();
        lines.push(format!("Entities: {}", ents.join(", ")));
    }
    if truthy(g(pkg, "statistics")) {
        let st = list_or_empty(g(pkg, "statistics"));
        lines.push(format!("Statistics ({}):", st.len()));
        for s in st.iter().take(20) {
            let sc = if g(s, "sample_count").is_null() { String::new() } else { format!(", n={}", pystr(g(s, "sample_count"))) };
            let ent = if truthy(g(s, "entity")) { format!(" [{}]", pystr(g(s, "entity"))) } else { String::new() };
            let line = format!("  - {}{ent} = {} {}{sc}", pystr(g(s, "name")), pystr(g(s, "value")), pystr(g(s, "unit")));
            lines.push(line.trim_end_matches(py_isspace).to_string());
        }
    }
    if truthy(g(pkg, "definitions")) {
        let defs = list_or_empty(g(pkg, "definitions"));
        lines.push(format!("Definitions ({}):", defs.len()));
        for d in &defs {
            lines.push(format!("  - {}: {}", pystr(g(d, "term")), pystr(g(d, "definition"))));
        }
    }
    if truthy(g(pkg, "findings")) {
        let fs = list_or_empty(g(pkg, "findings"));
        lines.push(format!("Findings ({}):", fs.len()));
        for f in &fs {
            lines.push(format!("  [{}] {}: {}", pystr(g(f, "id")), pystr(g(f, "severity")), pystr(g(f, "observation"))));
        }
    }
    if truthy(g(pkg, "bookmarks")) {
        let bs = list_or_empty(g(pkg, "bookmarks"));
        lines.push(format!("Bookmarks ({}):", bs.len()));
        for b in &bs {
            lines.push(format!("  ({}) {}", pystr(g(b, "type")), pystr(g(b, "title"))));
        }
    }
    if truthy(g(pkg, "event_context")) {
        lines.push(format!("Event context: {} event(s) around the range", arr_len(pkg, "event_context")));
    }
    if truthy(g(pkg, "conclusion_so_far")) {
        lines.push(format!("Conclusion so far: {}", pystr(g(pkg, "conclusion_so_far"))));
    }
    lines.push(String::new());
    let contract: Vec<String> = list_or_empty(g(pkg, "response_contract")).iter().map(pystr).collect();
    lines.push(format!("Response contract: {}", contract.join(" · ")));
    lines.push(pkg.get("instructions").map(pystr).unwrap_or_default());
    lines.join("\n") + "\n"
}

/// The `entities` of a package: the first 40 tasks by the names shown in the
/// viewer (`trace.tasks` holds merge keys).
pub fn package_entities(t: &BtfTrace) -> Vec<String> {
    t.tasks.iter().take(40).map(|mk| task_display_name(t.task_repr.get(mk).unwrap_or(mk))).collect()
}

/// What `MainWindow._notebook_evidence_package(question)` builds once the
/// save path is chosen.
pub struct NotebookPackageArgs<'a> {
    pub trace: &'a BtfTrace,
    /// `self._current_file` (`""` when unknown).
    pub trace_path: &'a str,
    /// `_notebook_cursor_range()`.
    pub cursor_range: Option<(i64, i64)>,
    /// `len(self._view._scene.cursor_times())`.
    pub n_cursors: usize,
    /// `self._stats_panel.build_analysis_findings()[0]`.
    pub raw_findings: &'a [Value],
    /// The tab's `_investigation`.
    pub investigation: Option<&'a Value>,
    pub question: &'a str,
    /// Settings → AI "redact task names".
    pub redact_names: bool,
}

/// `MainWindow._notebook_evidence_package` without the dialogs: findings
/// through the Investigation Findings pipeline, structural trace health and
/// the summary snapshot over the cursor range, then `build_evidence_package`.
pub fn notebook_evidence_package(a: &NotebookPackageArgs) -> Value {
    use crate::investigation_findings::{build_investigation_findings, investigation_finding_export};
    let (lo, hi) = (a.cursor_range.map(|r| r.0), a.cursor_range.map(|r| r.1));
    let findings: Vec<Value> =
        build_investigation_findings(a.raw_findings, None, true).iter().map(investigation_finding_export).collect();
    let health = crate::trace_health::build_trace_health_result(Some(a.trace), lo, hi, None);
    let summary = trace_summary_json(a.trace, lo, hi);
    let scope = if a.cursor_range.is_some() { format!("C1–C{}", a.n_cursors) } else { "Full trace".to_string() };
    let path = if a.trace_path.is_empty() { "trace.btf" } else { a.trace_path };
    let name = std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    build_evidence_package(&PackageInput {
        question: a.question,
        scope: &scope,
        analysis_range: a.cursor_range,
        trace_name: &name,
        trace_summary: Some(&summary),
        health: Some(&health),
        findings: &findings,
        investigation: a.investigation,
        entities: &package_entities(a.trace),
        cores: &a.trace.core_names,
        statistics: &[],
        event_context: &[],
        redact_names: a.redact_names,
        task_names: &trace_task_names(a.trace),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::investigation_findings::{build_investigation_findings, parse_measured_values};
    use crate::trace_health::build_trace_health_result;

    #[test]
    fn no_trace_health_is_insufficient() {
        let r = build_trace_health_result(None, None, None, None);
        assert_eq!(r["status"], "insufficient");
        assert_eq!(r["issue_count"], 1);
        assert_eq!(r["checks"][0]["id"], "empty_trace");
    }

    #[test]
    fn measured_values_canonicalise_and_dedupe() {
        let v = parse_measured_values("Max 10us Max 10µs n 42 rate=1.5%");
        let names: Vec<&str> = v.iter().map(|m| m["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Max", "n", "rate"]);
        assert_eq!(v[0]["unit"], "µs");
        assert!(v[0]["value"].is_i64());
        assert!(v[2]["value"].is_f64());
    }

    #[test]
    fn suffixed_rule_ids_fold_and_merge() {
        let raw = vec![
            json!({"id": "thrashing", "severity": "warning", "title": "t", "text": "x", "task": "A"}),
            json!({"id": "thrashing-2", "severity": "warning", "title": "t", "text": "y", "task": "A"}),
        ];
        let out = build_investigation_findings(&raw, None, true);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["rule_id"], "thrashing");
        assert_eq!(out[0]["merged_count"], 2);
    }

    #[test]
    fn package_redacts_in_first_seen_order_and_sorts_on_save() {
        let findings = vec![json!({"rule_id": "r", "entities": ["B", "A"]})];
        let entities = vec!["A".to_string(), "C".to_string()];
        let pkg = build_evidence_package(&PackageInput {
            question: "  q  ",
            findings: &findings,
            entities: &entities,
            redact_names: true,
            ..Default::default()
        });
        assert_eq!(pkg["question"], "q");
        assert_eq!(pkg["findings"][0]["entities"], json!(["task_1", "task_2"]));
        assert_eq!(pkg["entities"], json!(["task_2", "task_3"]));
        assert_eq!(pkg["trace"]["name"], "(redacted)");
        assert!(pkg.get("alias_note").is_some());
        let file = file_json(&pkg);
        assert!(file.starts_with("{\n  \"alias_note\":") && !file.ends_with('\n'));
        assert!(estimate_tokens(&pkg) >= 1);
    }

    #[test]
    fn redaction_reaches_the_texts() {
        let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let findings = vec![json!({
            "observation": "Slow: Runner[1] (Max=3), High load, IDLE short",
            "entities": ["Runner[1]"], "comparison_basis": "against CS[13]",
            "measured_values": [{"name": "Max of Runner[1]", "value": 3}],
            "limitations": ["no exit of Logger"]})];
        let investigation = json!({
            "bookmarks": [{"id": "observation-runner-1-is-late", "type": "observation",
                "title": "Runner[1] is late", "note": "Net waits for CS",
                "refs": [{"kind": "entity", "entity": "CS", "label": "CS[13]"}]}],
            "conclusion": "Logger blocks Runner", "unresolved_questions": ["Net[3]?"]});
        let mut input = PackageInput {
            question: "Why is Runner late?",
            scope: "Runner[1]",
            entities: &strs(&["CS[13]", "IDLE"]),
            task_names: &strs(&["CS[13]", "Runner[1]", "Net[2]", "Net[3]", "Logger", "IDLE"]),
            findings: &findings,
            investigation: Some(&investigation),
            redact_names: true,
            ..Default::default()
        };
        let p = build_evidence_package(&input);
        let everything = file_json(&p) + &format_evidence_package_preview(&p);
        for name in ["Runner", "runner", "CS", "Net", "Logger", "Task-"] {
            assert!(!everything.contains(name), "{name}: {everything}");
        }
        let (runner, cs) = (p["findings"][0]["entities"][0].as_str().unwrap(), p["entities"][0].as_str().unwrap());
        assert_eq!(p["entities"], json!([cs, "IDLE"]));
        assert_eq!(p["findings"][0]["observation"], format!("Slow: {runner} (Max=3), High load, IDLE short"));
        assert_eq!(p["question"], format!("Why is {runner} late?"));
        assert_eq!(p["bookmarks"][0]["id"], "B1");
        assert_eq!(p["bookmarks"][0]["title"], format!("{runner} is late"));
        assert_eq!(p["bookmarks"][0]["refs"], json!([{"kind": "entity", "entity": cs, "label": cs}]));
        // Without the option everything stays as it is.
        input.redact_names = false;
        let p = build_evidence_package(&input);
        assert_eq!(p["bookmarks"], investigation["bookmarks"]);
        assert_eq!(p["findings"][0]["measured_values"], findings[0]["measured_values"]);
    }

    #[test]
    fn a_notebook_package_names_the_tasks() {
        let text = "#timeScale us\n0,Core_0,0,T,[0/7]Alpha,0,resume,\n9,Core_0,0,T,[0/7]Alpha,0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let mut args = NotebookPackageArgs {
            trace: &t,
            trace_path: "/x/t.btf",
            cursor_range: None,
            n_cursors: 0,
            raw_findings: &[],
            investigation: None,
            question: "Is Alpha late?",
            redact_names: false,
        };
        assert_eq!(notebook_evidence_package(&args)["entities"], json!(["Alpha[7]"]));
        args.redact_names = true;
        let p = notebook_evidence_package(&args);
        assert_eq!((&p["entities"], &p["question"]), (&json!(["task_1"]), &json!("Is task_1 late?")));
    }
}
