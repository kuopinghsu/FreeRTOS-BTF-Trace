//! What the Analysis Findings window works with: the triage queue
//! (`findings_triage.py`), the recommended cursor window and the timeline
//! evidence of a finding (`ux_explore.best_finding_scope`, `evidence_nav.py`),
//! the context line (`analysis_context.py`) and the exports
//! (`evidence_pack.py`, `_format_analysis_findings_text`).
//!
//! Findings are JSON objects with the Python dicts' keys
//! (`ai::context::finding_value`).
use crate::ai::evidence::pyv::casefold;
use crate::ai::investigation::py::{py_float, str_or};
use crate::ai::pyjson::{dumps, py_str, Opts};
use crate::ai::truthy;
use crate::compare::pyfmt::{int_commas, lower, strip};
use crate::investigation_findings::{finding_category, finding_evidence_strength};
use crate::stats::triage::{detect_timeline_anomalies, MutexWait};
use crate::stats::ux::{kind_section, UxEvent};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::io::Write;

pub use crate::ai::investigation::{cluster_findings, format_analysis_story, Incident};

/// `FINDING_SECTION_MAP`: the Statistics section a finding belongs to.
pub fn finding_section(id: &str) -> Option<&'static str> {
    Some(match id {
        "load_imbalance" | "load_balance_ok" | "load_balance_moderate" => "cores",
        "top_cpu" => "tasks",
        "exec_max" | "wcet_anomaly" => "exec",
        "blocking" => "block",
        "priority_inversion" => "priority",
        "thrashing" | "migration_burst_anomaly" => "migrations",
        "hot_pairs" => "core_pairs",
        "deadlines" => "deadline",
        "tick_health" | "missed_ticks" => "health",
        "sync_bounce" | "sync_issues" => "sync",
        "irq_latency" => "irq_latency",
        _ => return None,
    })
}

fn evidence(f: &Value) -> &[Value] {
    f.get("evidence").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

// ---------------------------------------------------------------- cards, sorting

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Severity,
    Evidence,
    Title,
    Category,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Severity, Sort::Evidence, Sort::Title, Sort::Category];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Severity => "Severity",
            Sort::Evidence => "Evidence strength",
            Sort::Title => "Title",
            Sort::Category => "Category",
        }
    }
}

/// `enrich_finding_card`: the finding with its category, evidence strength,
/// evidence line and next check filled in.
pub fn finding_card(f: &Value) -> Value {
    let strength = finding_evidence_strength(f);
    let mut ev = Vec::new();
    for e in evidence(f).iter().filter(|e| e.is_object()) {
        let label = ["label", "text"].iter().map(|k| str_or(e, k, "")).find(|s| !s.is_empty()).unwrap_or("evidence".into());
        ev.push(match e.get("time") {
            Some(t) if !t.is_null() => format!("{label}: jump:{}", py_str(t)),
            _ => label,
        });
    }
    let cat = finding_category(f);
    let check = match cat {
        "migration" => "Open Core Migrations and check load balance first.",
        "blocking" => "Inspect Off-CPU Gap and Mutex Blocking around the cited time.",
        "deadline" => "Open Deadline / CPU Budget and Response Time.",
        "load" => "Open Load Balance and Task × Core.",
        "jitter" => "Open Period / Jitter and Recurring Patterns.",
        "execution" => "Open Execution and Worst Events for Max/outliers.",
        "dispatch" => "Open Dispatch latency and Execution.",
        _ => "Open Statistics for the related metric and verify on the timeline.",
    };
    let mut m: Map<String, Value> = f.as_object().cloned().unwrap_or_default();
    let mut set = |k: &str, v: String| m.insert(k.into(), json!(v));
    set("category", cat.into());
    set("evidence_strength", strength.into());
    set(
        "evidence_strength_label",
        match strength {
            "direct" => "Direct",
            "derived" => "Derived",
            _ => "Estimated / heuristic",
        }
        .into(),
    );
    set("observation", str_or(f, "title", "Finding"));
    set("evidence_text", if ev.is_empty() { "No timed evidence yet.".into() } else { ev.join("; ") });
    set("why_it_matters", str_or(f, "text", "May indicate a timing or scheduling problem in the current Scope."));
    set("check_next", str_or(f, "check_next", check));
    Value::Object(m)
}

/// `sort_findings_triage`
pub fn sorted_cards(findings: &[Value], by: Sort) -> Vec<Value> {
    let mut cards: Vec<Value> = findings.iter().filter(|f| f.is_object()).map(finding_card).collect();
    let key = |f: &Value| {
        let sev = match lower(&str_or(f, "severity", "info")).as_str() {
            "error" => 0,
            "warning" => 1,
            "info" => 2,
            "ask" => 3,
            _ => 9,
        };
        let strength = match f["evidence_strength"].as_str() {
            Some("direct") => 0,
            Some("derived") => 1,
            _ => 2,
        };
        let title = str_or(f, "title", "");
        match by {
            Sort::Severity => (String::new(), sev, strength, title),
            Sort::Evidence => (String::new(), strength, sev, title),
            Sort::Title => (lower(&title), sev, strength, String::new()),
            Sort::Category => (str_or(f, "category", ""), sev, strength, title),
        }
    };
    cards.sort_by_cached_key(key);
    cards
}

/// The Severity / Evidence / Category menus; empty = all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub severity: String,
    pub evidence: String,
    pub category: String,
}

/// `filter_findings_triage`
pub fn filtered_cards(findings: &[Value], by: Sort, flt: &Filter) -> Vec<Value> {
    let mut cards = sorted_cards(findings, by);
    let is = |f: &Value, k: &str, want: &str| want.is_empty() || lower(&str_or(f, k, "")) == want;
    cards.retain(|f| {
        is(f, "severity", &flt.severity) && is(f, "category", &flt.category) && is(f, "evidence_strength", &flt.evidence)
    });
    cards
}

/// `finding_filter_facets(...)["categories"]`
pub fn categories(findings: &[Value]) -> Vec<&'static str> {
    let mut c: Vec<&'static str> = findings.iter().filter(|f| f.is_object()).map(finding_category).collect();
    c.sort_unstable();
    c.dedup();
    c
}

// ---------------------------------------------------------------- triage state

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Queue {
    #[default]
    Open,
    Done,
    Case,
    Dismissed,
}

/// `default_triage_state()`: what was done with each finding, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triage {
    pub reviewed: Vec<String>,
    pub dismissed: IndexMap<String, String>,
    pub case: Vec<String>,
}

impl Triage {
    /// `finding_queue_status`
    pub fn queue(&self, id: &str) -> Queue {
        let id = strip(id);
        let has = |v: &[String]| v.iter().any(|x| x == id);
        if id.is_empty() {
            Queue::Open
        } else if self.dismissed.contains_key(id) {
            Queue::Dismissed
        } else if has(&self.case) {
            Queue::Case
        } else if has(&self.reviewed) {
            Queue::Done
        } else {
            Queue::Open
        }
    }

    pub fn is_done(&self, id: &str) -> bool {
        self.reviewed.iter().any(|x| x == id)
    }

    pub fn done(&mut self, id: &str) {
        if !id.is_empty() {
            if !self.is_done(id) {
                self.reviewed.push(id.into());
            }
            self.dismissed.shift_remove(id);
        }
    }

    pub fn undo_done(&mut self, id: &str) {
        self.reviewed.retain(|x| x != id);
    }

    pub fn dismiss(&mut self, id: &str, reason: &str) {
        if !id.is_empty() {
            self.dismissed.insert(id.into(), if reason.is_empty() { "Dismissed".into() } else { reason.into() });
            self.reviewed.retain(|x| x != id);
            self.case.retain(|x| x != id);
        }
    }

    pub fn restore(&mut self, id: &str) {
        self.dismissed.shift_remove(id);
    }

    /// `format_triage_audit_text`
    fn audit_text(&self, findings: &[Value]) -> String {
        let title = |id: &String| {
            // A later finding with the same id wins, as in the Python dict.
            let f = findings.iter().rev().find(|f| f.is_object() && strip(&str_or(f, "id", "")) == id);
            f.map(|f| str_or(f, "title", id)).unwrap_or_else(|| id.clone())
        };
        let mut lines: Vec<String> = Vec::new();
        for (head, ids) in [("Done:", &self.reviewed), ("In case:", &self.case)] {
            if !ids.is_empty() {
                lines.push(head.into());
                lines.extend(ids.iter().map(|id| format!("  - {} (id={id})", title(id))));
                lines.push(String::new());
            }
        }
        if !self.dismissed.is_empty() {
            lines.push("Dismissed:".into());
            lines.extend(self.dismissed.iter().map(|(id, why)| format!("  - {} (id={id}): {why}", title(id))));
        }
        lines.join("\n").trim_end().to_string()
    }
}

/// `queue_counts` for one queue.
pub fn queue_count(cards: &[Value], t: &Triage, q: Queue) -> usize {
    cards.iter().filter(|f| t.queue(&str_or(f, "id", "")) == q).count()
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Header { id: String, label: String, count: usize },
    /// `incident` is empty for a finding outside any group.
    Finding { card: Value, incident: String },
}

/// `group_findings_by_incident`: groups of two or more first, then the rest.
pub fn rows(cards: Vec<Value>, incidents: &[Incident], group: bool) -> Vec<Row> {
    let plain = |card| Row::Finding { card, incident: String::new() };
    if !group {
        return cards.into_iter().map(plain).collect();
    }
    let mut buckets: IndexMap<&str, (&Incident, Vec<Value>)> = IndexMap::new();
    let mut rest = Vec::new();
    for f in cards {
        let id = str_or(&f, "id", "");
        let title = str_or(&f, "title", "");
        // The last incident that names it wins, as in the Python dicts.
        let by_id = incidents.iter().rev().find(|i| !id.is_empty() && i.finding_ids.contains(&id));
        let inc = by_id.or_else(|| incidents.iter().rev().find(|i| !title.is_empty() && i.findings.contains(&title)));
        match inc.filter(|i| i.findings.len() >= 2) {
            Some(i) => buckets.entry(&i.id).or_insert_with(|| (i, Vec::new())).1.push(f),
            None => rest.push(f),
        }
    }
    let mut out = Vec::new();
    for (id, (inc, members)) in buckets {
        if members.len() < 2 {
            out.extend(members.into_iter().map(plain));
            continue;
        }
        let root = if inc.root_suspect.is_empty() { "mixed" } else { &inc.root_suspect };
        out.push(Row::Header { id: id.into(), label: format!("{id} · {root}"), count: members.len() });
        out.extend(members.into_iter().map(|card| Row::Finding { card, incident: id.into() }));
    }
    out.extend(rest.into_iter().map(plain));
    out
}

/// The incident shown in front of a finding's title.
pub fn incident_of<'a>(incidents: &'a [Incident], id: &str, title: &str) -> &'a str {
    let by_id = incidents.iter().find(|i| !id.is_empty() && i.finding_ids.iter().any(|x| x == id));
    by_id.or_else(|| incidents.iter().find(|i| i.findings.iter().any(|x| x == title))).map(|i| i.id.as_str()).unwrap_or("")
}

// ---------------------------------------------------------------- scope and evidence

static JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)jump:([0-9]+(?:\.[0-9]+)?)").unwrap());
static TASK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b([A-Za-z_][\w.-]*\[\d+\])").unwrap());

/// Cursor window that covers a finding's evidence or its worst episode.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub lo: i64,
    pub hi: i64,
    pub reason: String,
    pub task: String,
    pub section: &'static str,
    pub mk: String,
}

/// The first of the largest, like Python's `max(key=)`.
fn longest<'a>(it: impl Iterator<Item = &'a UxEvent>) -> Option<&'a UxEvent> {
    it.fold(None, |best: Option<&UxEvent>, e| match best {
        Some(b) if b.duration >= e.duration => Some(b),
        _ => Some(e),
    })
}

fn matches_task(e: &UxEvent, task: &str) -> bool {
    let t = lower(strip(task));
    !t.is_empty() && (lower(&e.task).contains(&t) || lower(strip(&e.mk)) == t)
}

fn scope_reason<'a>(events: impl Iterator<Item = &'a UxEvent>, task: &str, fallback: &str) -> String {
    let (mut exec, mut block, mut inter, mut mig) = (0, 0, 0, 0);
    for e in events {
        match e.kind {
            "exec" => exec += 1,
            "block" => block += 1,
            "inter" => inter += 1,
            "migration" => mig += 1,
            _ => {}
        }
    }
    let s = |n: i32| if n == 1 { "" } else { "s" };
    let mut bits = Vec::new();
    if exec > 0 {
        bits.push(if inter > 0 { "activation".to_string() } else { "execution".into() });
    }
    if block > 0 {
        bits.push(format!("{block} preemption/wait gap{}", s(block)));
    }
    if mig > 0 {
        bits.push(format!("{mig} migration{}", s(mig)));
    }
    if bits.is_empty() {
        return fallback.into();
    }
    let who = if task.is_empty() { String::new() } else { format!(" for {task}") };
    format!("Contains{who}: {}", bits.join(", "))
}

fn evidence_times(f: &Value, keys: &[&str]) -> Vec<f64> {
    let mut out = Vec::new();
    for e in evidence(f).iter().filter(|e| e.is_object()) {
        out.extend(keys.iter().filter_map(|k| e.get(*k).and_then(py_float)));
    }
    out
}

/// `finding_overlay_times`: the findings' own times, 80 at most.
fn finding_times(findings: &[Value]) -> Vec<f64> {
    const MAX: usize = 80;
    let mut out = Vec::new();
    for f in findings.iter().filter(|f| f.is_object()) {
        out.extend(evidence_times(f, &["time", "start", "stop"]));
        let blob = format!("{} {}", str_or(f, "title", ""), str_or(f, "text", ""));
        out.extend(JUMP_RE.captures_iter(&blob).filter_map(|c| c[1].parse::<f64>().ok()));
        out = unique(out, MAX);
        if out.len() == MAX {
            break;
        }
    }
    out
}

/// The first `max` different times, in their order. -0.0 and 0.0 are one time.
fn unique(times: impl IntoIterator<Item = f64>, max: usize) -> Vec<f64> {
    let mut seen = std::collections::HashSet::new();
    times.into_iter().filter(|t| seen.insert((t + 0.0).to_bits())).take(max).collect()
}

/// `finding_task`: the task a finding is about, or else the one it names first.
fn finding_task(f: &Value) -> String {
    let task = strip(&str_or(f, "task", "")).to_string();
    if !task.is_empty() {
        return task;
    }
    let blob = format!("{} {}", str_or(f, "title", ""), str_or(f, "text", ""));
    TASK_RE.captures(&blob).map(|c| c[1].to_string()).unwrap_or_default()
}

/// `finding_worst_event`: the longest slice or off-CPU gap of the task a
/// finding names first. None for findings about anything else: a share or rate
/// over the whole scope has no single moment.
fn worst_event<'a>(f: &Value, events: &'a [UxEvent]) -> Option<&'a UxEvent> {
    let kind = finding_section(&str_or(f, "id", "")).filter(|k| matches!(*k, "exec" | "block"))?;
    let task = finding_task(f);
    longest(events.iter().filter(|e| e.kind == kind && matches_task(e, &task)))
}

/// `incident_overlay_times`: the times the timeline marks, the findings' first,
/// then those of the Timeline Anomalies table; 120 at most. `cpu_slices` and
/// `range` are as for `detect_timeline_anomalies`.
pub fn overlay_times(
    findings: &[Value],
    events: &[UxEvent],
    waits: &[MutexWait],
    deadlines: &IndexMap<String, i64>,
    time_scale: &str,
    cpu_slices: &[UxEvent],
    range: Option<(i64, i64)>,
) -> Vec<f64> {
    let mut out = finding_times(findings);
    let untimed = findings.iter().filter(|f| f.is_object() && finding_times(std::slice::from_ref(f)).is_empty());
    out.extend(untimed.filter_map(|f| worst_event(f, events)).map(|e| e.jump_ns as f64));
    let anomalies = detect_timeline_anomalies(events, Some(12), waits, deadlines, time_scale, cpu_slices, range);
    out.extend(anomalies.iter().map(|e| e.jump_ns as f64));
    unique(out, 120)
}

/// `best_finding_scope(finding, events, time_min, time_max)`
pub fn best_finding_scope(f: &Value, events: &[UxEvent], time_min: i64, time_max: i64) -> Option<Scope> {
    let (tmin, tmax) = (time_min as f64, time_max as f64);
    if !f.is_object() || tmax <= tmin {
        return None;
    }
    let mut times = evidence_times(f, &["time", "start", "stop"]);
    let blob = format!("{} {}", str_or(f, "title", ""), str_or(f, "text", ""));
    times.extend(JUMP_RE.captures_iter(&blob).filter_map(|c| c[1].parse::<f64>().ok()));
    let mut task = finding_task(f);
    let within = |e: &&UxEvent, lo: f64, hi: f64| e.start as f64 <= hi && e.stop as f64 >= lo;
    let bounds = times.iter().fold(None, |b: Option<(f64, f64)>, t| Some(b.map_or((*t, *t), |(a, z)| (a.min(*t), z.max(*t)))));
    let mut reason = "Evidence times from the selected finding".to_string();
    let mut matched: Option<&UxEvent> = None;
    if let Some((lo, hi)) = bounds {
        if !task.is_empty() {
            matched = longest(events.iter().filter(|e| matches_task(e, &task) && within(e, lo, hi)));
        }
        if matched.is_none() {
            let mid = (lo + hi) / 2.0;
            matched = events.iter().fold(None, |best: Option<&UxEvent>, e| match best {
                Some(b) if (b.start as f64 - mid).abs() <= (e.start as f64 - mid).abs() => Some(b),
                _ => Some(e),
            });
        }
    } else if !task.is_empty() {
        matched = longest(events.iter().filter(|e| matches_task(e, &task)));
        if matched.is_some() {
            reason = format!("Worst episode for {task}");
        }
    }
    if matched.is_none() {
        matched = longest(events.iter());
        if matched.is_some() {
            reason = "Longest episode in scope".into();
        }
    }
    let (mut lo, mut hi) = bounds.or(matched.map(|m| (m.start as f64, m.stop as f64)))?;
    let mut section = "exec";
    if let Some(m) = matched {
        section = kind_section(m.kind);
        if task.is_empty() {
            task = m.task.clone();
        }
        lo = lo.min(m.start as f64);
        hi = hi.max(m.stop as f64);
        reason = scope_reason(events.iter().filter(|e| within(e, lo, hi)), &task, &reason);
    }
    let pad = (hi - lo).max((tmax - tmin).max(1.0) * 0.01).max(1000.0);
    lo = tmin.max(lo - pad);
    hi = tmax.min(hi + pad);
    if lo >= hi {
        hi = tmax.min(lo + pad);
        if lo >= hi {
            return None;
        }
    }
    let mk = matched.map(|m| m.mk.clone()).unwrap_or_default();
    Some(Scope { lo: lo as i64, hi: hi as i64, reason, task, section, mk })
}

/// Where "Show on timeline" goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    pub ns: i64,
    pub task: String,
    pub mk: String,
    pub note: String,
    /// One of several moments.
    pub multi: bool,
}

/// `resolve_finding_evidence`: the finding's own time (evidence or a `jump:`
/// link; every other number in it is a duration, a count or a share), else the
/// slice or gap it reports, else the longest episode of the task it names.
/// `None` when it is about the whole range.
pub fn finding_evidence(f: &Value, events: &[UxEvent], time_min: i64, time_max: i64) -> Option<Evidence> {
    let mut times = evidence_times(f, &["time", "start", "stop", "ns"]);
    for text in ["evidence_text", "title", "text"].map(|k| str_or(f, k, "")) {
        times.extend(JUMP_RE.captures_iter(&text).filter_map(|c| c[1].parse::<f64>().ok()));
    }
    let scope = best_finding_scope(f, events, time_min, time_max);
    let own = |s: String| strip(&s).to_string();
    let mut task = own(scope.as_ref().map(|s| s.task.clone()).unwrap_or_default());
    if task.is_empty() {
        task = own(str_or(f, "task", ""));
    }
    let mk = own(scope.as_ref().map(|s| s.mk.clone()).unwrap_or_default());
    let mut distinct: Vec<i64> = times.iter().map(|t| *t as i64).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let multi = distinct.len() > 1;
    let (ns, note) = if let Some(last) = distinct.last() {
        let note = if multi { "Representative (latest) Evidence among multiple samples" } else { "Evidence timestamp from finding" };
        (*last, note.to_string())
    } else if let Some(e) = worst_event(f, events) {
        let what = if e.kind == "exec" { "slice" } else { "off-CPU gap" };
        let ns = if time_max > time_min { e.jump_ns.clamp(time_min, time_max) } else { e.jump_ns };
        return Some(Evidence { ns, task: e.task.clone(), mk: e.mk.clone(), note: format!("Longest {what} of {}", e.task), multi });
    } else {
        let s = scope.filter(|_| !finding_task(f).is_empty())?;
        ((s.lo + s.hi).div_euclid(2), if s.reason.is_empty() { "Representative moment in finding episode".into() } else { s.reason })
    };
    let ns = if time_max > time_min { ns.clamp(time_min, time_max) } else { ns };
    Some(Evidence { ns, task, mk, note, multi })
}

// ---------------------------------------------------------------- context line

/// `build_analysis_context`: what the findings were computed for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    pub trace_name: String,
    /// `C1–Cn` and its length when the cursors limit the analysis.
    pub scope: Option<(usize, String)>,
    pub filter: Option<String>,
    pub samples: usize,
    pub cursors: usize,
}

impl Context {
    /// `format_analysis_context_lines`
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !strip(&self.trace_name).is_empty() {
            out.push(strip(&self.trace_name).to_string());
        }
        out.push(match &self.scope {
            Some((n, dur)) => format!("Scope: C1–C{n} · {dur}"),
            None => "Scope: Full Trace".into(),
        });
        if let Some(f) = &self.filter {
            out.push(format!("Filters: {f}"));
        }
        out.push(format!("Samples: {}", int_commas(self.samples as i64)));
        if self.cursors >= 2 && self.scope.is_none() {
            out.push("Not limited to cursors".into());
        }
        out
    }
}

// ---------------------------------------------------------------- exports

/// `_format_analysis_findings_text` with the triage record at the end.
/// `base` is the text without it (`AiContext::findings_text`).
pub fn findings_text(base: &str, findings: &[Value], t: &Triage) -> String {
    let audit = t.audit_text(findings);
    if audit.is_empty() {
        return base.to_string();
    }
    let gap = if findings.is_empty() { "\n\n" } else { "\n\n\n" };
    format!("{}{gap}{audit}\n", base.trim_end())
}

const PACK_README: &str = "BTFViewer evidence pack
----------------------
analysis-findings.txt — Analysis Findings snapshot
session.json — portable session (marks, cursors, layout)
statistics-report.html — optional HTML stats export
Open the matching .btf in BTFViewer to verify events.
";

/// `build_evidence_pack_zip`: the ZIP and its suggested file name.
pub fn evidence_pack(trace_name: &str, scope_title: &str, text: &str, session: &Value) -> Result<(Vec<u8>, String), String> {
    let stem = Regex::new(r"(?i)\.btf(\.gz)?$").unwrap().replace(trace_name, "");
    let base = Regex::new(r"[^A-Za-z0-9_.-]+").unwrap().replace_all(if stem.is_empty() { "btf-evidence" } else { &stem }, "_").into_owned();
    let scope = strip(scope_title);
    let notes = format!(
        "Trace: {trace_name}\nScope: {}\nRe-open the .btf in BTFViewer and Import Session to restore cursors/marks.\n",
        if scope.is_empty() { "full trace" } else { scope }
    );
    let session = if truthy(session) {
        dumps(session, Opts { compact: false, indent: Some(2), ensure_ascii: true })
    } else {
        String::new()
    };
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(0o600);
    let members = [("analysis-findings.txt", text), ("session.json", &session), ("notes.txt", &notes), ("README.txt", PACK_README)];
    for (name, body) in members.iter().filter(|m| !m.1.is_empty()) {
        z.start_file(*name, opts).map_err(|e| e.to_string())?;
        z.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    }
    let bytes = z.finish().map_err(|e| e.to_string())?.into_inner();
    Ok((bytes, format!("{base}-evidence-{}.zip", chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S"))))
}

fn slug(label: &str) -> String {
    let re = Regex::new(r"[^a-z0-9]+").unwrap();
    re.replace_all(&lower(label), "_").trim_matches('_').to_string()
}

/// An investigation the AI panel's More… menu offers: tools in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub id: String,
    pub label: String,
    pub steps: Vec<String>,
}

/// `builtin_investigation_templates`
pub fn builtin_recipes() -> Vec<Recipe> {
    let r = |id: &str, label: &str, steps: &str| Recipe { id: id.into(), label: label.into(), steps: steps.split(' ').map(String::from).collect() };
    vec![
        r(
            "cpu_latency",
            "CPU Latency Investigation",
            "detect_anomalies investigate query_raw_metric correlate_events find_critical_path build_task_dependency_graph \
             analyze_temporal_causality decompose_response_time rank_root_causes challenge_conclusion detect_priority_inversion generate_report",
        ),
        r("migration_thrash", "Migration Thrash Investigation", "detect_anomalies investigate correlate_events query_raw_metric what_if"),
        r("regression", "A/B Regression Investigation", "compare_performance regression_explain validate_experiment generate_report"),
    ]
}

/// The saved ones: `[ai] user_investigation_templates`.
pub fn saved_recipes(saved: &str) -> Vec<Recipe> {
    let old: Value = serde_json::from_str(saved).unwrap_or(Value::Null);
    let mut out = Vec::new();
    for (i, it) in old.as_array().map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
        let label = strip(&str_or(it, "label", "")).to_string();
        let list = it.get("steps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let steps: Vec<String> = list.iter().filter(|s| truthy(s)).map(|s| strip(&py_str(s)).to_string()).filter(|s| !s.is_empty()).collect();
        if label.is_empty() || steps.is_empty() {
            continue;
        }
        let id = [strip(&str_or(it, "id", "")).to_string(), slug(&label)].into_iter().find(|s| !s.is_empty());
        out.push(Recipe { id: id.unwrap_or(format!("user_{}", i + 1)), label, steps });
    }
    out
}

/// `add_user_investigation_template`: the saved recipes with this one added,
/// which replaces one of the same name; without steps it gets those of a
/// diagnosis. Different names can give the same id (all names without Latin
/// letters do), so names are compared, and the new one gets an unused id.
pub fn add_recipe(saved: &str, name: &str, steps: &[&str]) -> String {
    let label = if strip(name).is_empty() { "My Investigation" } else { strip(name) };
    let base = Some(slug(label)).filter(|s| !s.is_empty()).unwrap_or("user".into());
    let mut steps: Vec<String> = steps.iter().map(|s| strip(s).to_string()).filter(|s| !s.is_empty()).collect();
    if steps.is_empty() {
        let plan = crate::ai::evidence::case::investigation_mode_plan("diagnose");
        steps = plan["tools"].as_array().into_iter().flatten().map(py_str).collect();
    }
    let mut out = saved_recipes(saved);
    let same = |s: &str| casefold(&s.split_whitespace().collect::<Vec<_>>().join(" "));
    out.retain(|r| same(&r.label) != same(label));
    let mut id = base.clone();
    let mut n = 2;
    while out.iter().any(|r| r.id == id) {
        id = format!("{base}_{n}");
        n += 1;
    }
    out.push(Recipe { id, label: label.into(), steps });
    let rows: Vec<Value> = out.into_iter().map(|r| json!({"id": r.id, "label": r.label, "steps": r.steps})).collect();
    dumps(&Value::Array(rows), Opts::DEFAULT_UTF8)
}

/// `investigation_template_prompt`
pub fn recipe_prompt(r: &Recipe) -> String {
    format!(
        "Run the {}. Preferred tools: {}. Start with the first applicable tool, then continue only if another \
         result could change the verdict. Do not call unavailable or irrelevant tools. Call manage_hypotheses only when a \
         hypothesis status changes. Finish with a verdict, jump:TIME evidence, what would disprove this, confidence, and one next check.",
        r.label,
        r.steps.join("; ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(id: &str, sev: &str, title: &str, text: &str, time: Option<i64>) -> Value {
        let ev = time.map(|t| vec![json!({"label": "Peak", "time": t})]).unwrap_or_default();
        json!({"id": id, "severity": sev, "title": title, "text": text, "evidence": ev})
    }

    fn sample() -> Vec<Value> {
        vec![
            f("top_cpu", "info", "Top CPU task", "CS[1] uses 40%", None),
            f("blocking", "warning", "Long wait", "MX[2] waits on a mutex", Some(5_000)),
            f("thrashing", "error", "Core thrashing", "MX[2] migrates often", None),
        ]
    }

    #[test]
    fn cards_are_sorted_and_grouped() {
        let all = sample();
        let ids = |by| sorted_cards(&all, by).iter().map(|c| c["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(Sort::Severity), ["thrashing", "blocking", "top_cpu"]);
        assert_eq!(ids(Sort::Evidence), ["blocking", "thrashing", "top_cpu"]);
        assert_eq!(ids(Sort::Title), ["thrashing", "blocking", "top_cpu"]);
        assert_eq!(categories(&all), ["blocking", "execution", "migration"]);
        let inc = cluster_findings(&all);
        assert_eq!(inc.len(), 2, "{inc:?}");
        let r = rows(sorted_cards(&all, Sort::Severity), &inc, true);
        assert_eq!(r[0], Row::Header { id: "I2".into(), label: "I2 · MX[2]".into(), count: 2 });
        assert_eq!(rows(sorted_cards(&all, Sort::Severity), &inc, false).len(), 3);
        assert_eq!(incident_of(&inc, "blocking", ""), "I2");
    }

    /// The same case as tests/test_ux_explore.py.
    #[test]
    fn markers_are_findings_and_anomalies_not_the_first_events() {
        let ev = |kind, task: &str, start, duration| UxEvent {
            kind,
            task: task.into(),
            mk: task.into(),
            start,
            stop: start + duration,
            duration,
            jump_ns: start,
            core: String::new(),
            prev_core: String::new(),
            section: "",
            reason: String::new(),
        };
        // Ordinary slices, one long slice and one long gap of A[1]; B[2] is
        // longer still, but no finding names it first.
        let mut evs: Vec<UxEvent> = (0..300).map(|i| ev("exec", "A[1]", i * 1000, 10)).collect();
        evs.extend([ev("exec", "A[1]", 500_100, 90), ev("block", "A[1]", 400_000, 700), ev("exec", "B[2]", 600_000, 5000)]);
        let findings = [
            f("exec_max", "info", "Largest execution-time maxima", "Longest observed slices: A[1] (Max 90), B[2] (Max 80)", None),
            f("blocking", "info", "Off-CPU", "A[1] (n=1, Max 700)", None),
            f("exec_max", "info", "Timed", "A[1] at jump:77", None),
            f("top_cpu", "info", "Highest CPU consumers", "B[2] (99%)", None),
            f("exec_max", "info", "Gone", "C[3] (Max 1)", None),
            json!("not a finding"),
        ];
        let none = IndexMap::new();
        let times = overlay_times(&findings, &evs, &[], &none, "ns", &evs, None);
        assert_eq!(times[..3], [77.0, 500_100.0, 400_000.0]);
        let anomalies = detect_timeline_anomalies(&evs, Some(12), &[], &none, "ns", &evs, None);
        assert!(times[3..].iter().all(|t| anomalies.iter().any(|a| a.jump_ns as f64 == *t)), "{times:?}");
        assert!(times.contains(&600_000.0) && !times.contains(&0.0), "{times:?}");
        assert!(overlay_times(&[], &[], &[], &none, "ns", &[], None).is_empty());
        let wait = MutexWait { waiter: "A[1]".into(), object: "m".into(), start: 42, duration: 9, jump_ns: 42, ..Default::default() };
        assert_eq!(overlay_times(&[], &[], &[wait], &none, "ns", &[], None), [42.0]);
        // 80 of the findings' own times, 120 in all.
        let many = [f("many", "info", "", &(0..100).map(|i| format!("jump:{i} ")).collect::<String>(), None)];
        assert_eq!(overlay_times(&many, &[], &[], &none, "ns", &[], None).len(), 80);
    }

    /// The same case as tests/test_evidence_nav.py.
    #[test]
    fn a_quoted_duration_leads_to_its_slice_or_gap() {
        let ev = |kind, task: &str, start, duration, jump_ns| UxEvent {
            kind,
            task: task.into(),
            mk: format!("mk {task}"),
            start,
            stop: start + duration,
            duration,
            jump_ns,
            core: String::new(),
            prev_core: String::new(),
            section: "",
            reason: String::new(),
        };
        let events = [
            ev("exec", "A[1]", 1000, 20, 1000),
            ev("exec", "A[1]", 5000, 90, 5000),
            ev("block", "A[1]", 7000, 300, 7300),
            ev("inter", "A[1]", 1000, 4000, 5000),
            ev("exec", "B[2]", 9000, 500, 9000),
        ];
        let resolve = |id: &str, title: &str, text: &str| {
            let f = json!({"id": id, "title": title, "text": text, "evidence_text": text});
            finding_evidence(&f, &events, 0, 10_000)
        };
        let e = resolve("exec_max", "Largest execution-time maxima", "A[1] (Max 90.000 ms), B[2] (Max 80 ms)").unwrap();
        assert_eq!((e.ns, &*e.task, &*e.mk, &*e.note, e.multi), (5000, "A[1]", "mk A[1]", "Longest slice of A[1]", false));
        let e = resolve("blocking", "Off-CPU", "A[1] (n=1, Max 300 ms)").unwrap();
        assert_eq!((e.ns, &*e.note), (7300, "Longest off-CPU gap of A[1]"));
        // Its own time wins; a finding about a task goes to one of its episodes.
        assert_eq!(resolve("exec_max", "", "A[1] at jump:1000").unwrap().ns, 1000);
        assert!((1000..=5000).contains(&resolve("top_cpu", "Highest CPU consumers", "A[1] (13.8%)").unwrap().ns));
        // About the whole range: no moment to invent.
        for (id, text) in [
            ("load_balance_ok", "Load Balance Score 93% (σ=9.7%, G=0.068)"),
            ("deadlines", "132 slice deadline violation(s)"),
            ("sync_bounce", "32 sync object(s) with Core bounce > 0"),
        ] {
            assert_eq!(resolve(id, "", text), None, "{id}");
        }
    }

    #[test]
    fn a_finding_is_in_one_queue() {
        let mut t = Triage::default();
        t.done("a");
        assert_eq!(t.queue("a"), Queue::Done);
        t.dismiss("a", "");
        assert_eq!((t.queue("a"), t.is_done("a")), (Queue::Dismissed, false));
        t.restore("a");
        assert_eq!(t.queue("a"), Queue::Open);
        t.dismiss("blocking", "known");
        let text = findings_text("Findings\n", &sample(), &t);
        assert_eq!(text, "Findings\n\n\nDismissed:\n  - Long wait (id=blocking): known\n");
        assert_eq!(findings_text("x\n", &sample(), &Triage::default()), "x\n");
    }

    #[test]
    fn recipes_replace_one_of_the_same_name() {
        const STEPS: [&str; 3] = ["investigate", "correlate", "generate_report"];
        let one = add_recipe("", "Analysis recipe", &STEPS);
        assert_eq!(one, r#"[{"id": "analysis_recipe", "label": "Analysis recipe", "steps": ["investigate", "correlate", "generate_report"]}]"#);
        assert_eq!(add_recipe(&one, "analysis  RECIPE", &STEPS).matches("\"id\"").count(), 1);
        assert_eq!(add_recipe(&one, "Other", &[]).matches("\"id\"").count(), 2);
        let two = saved_recipes(&add_recipe(&one, "Other", &[]));
        assert_eq!((two.len(), two[1].id.as_str(), two[1].steps.len()), (2, "other", 7));
        assert!(recipe_prompt(&two[0]).starts_with("Run the Analysis recipe. Preferred tools: investigate; correlate; generate_report. Start"));
    }

    /// The case of test_saved_templates_are_told_apart_by_name in BTFViewer/tests/test_ai_case.py.
    #[test]
    fn recipes_with_non_latin_names_are_told_apart() {
        let mut saved = String::new();
        for name in ["中斷延遲", "排程分析", "CPU 延遲", "CPU 分析", "cpu  分析"] {
            saved = add_recipe(&saved, name, &["investigate"]);
        }
        let all = saved_recipes(&saved);
        let labels: Vec<&str> = all.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["中斷延遲", "排程分析", "CPU 延遲", "cpu  分析"]);
        let ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["user", "user_2", "cpu", "cpu_2"]);
    }

    #[test]
    fn evidence_pack_holds_its_files() {
        let (zip, name) = evidence_pack("my trace.btf.gz", " (C1–C2)", "text\n", &json!({"version": 3})).unwrap();
        assert!(name.starts_with("my_trace-evidence-") && name.ends_with(".zip"), "{name}");
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let mut notes = String::new();
        std::io::Read::read_to_string(&mut z.by_name("notes.txt").unwrap(), &mut notes).unwrap();
        assert!(notes.contains("Scope: (C1–C2)\n"), "{notes}");
        assert_eq!(z.len(), 4);
    }
}
