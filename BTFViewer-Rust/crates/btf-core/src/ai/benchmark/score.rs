//! Scoring one benchmark case: `score_benchmark_response` and what it calls
//! in `ai_case.py`.
//!
//! Python also puts the `score_investigation_metrics` numbers in each row; no
//! output of the command shows them, so they are left out. A dataset field of
//! the wrong type, on which Python ends with a traceback, reads as empty.
use crate::ai::evidence::case::validate_ai_response;
use crate::ai::evidence::pyv::{py_float, py_list, pyrepr, pystr, s};
use crate::ai::investigation::py::py_split;
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, py_isspace, strip};
use crate::notebook::py::{g, py_int};
use crate::stats::common::{py_fsum, py_round};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;

/// `BENCHMARK_METRIC_WEIGHTS`, in the order of [`Row::parts`]: finding,
/// evidence, tool use, root cause, calibration, safety.
const WEIGHTS: [f64; 6] = [0.20, 0.20, 0.15, 0.20, 0.10, 0.15];

static NEGATION_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(not|no|never|isn't|is not|without|reject)\b").unwrap());

/// `STATS_UX_PAGE_ALIASES`: a Statistics page and the wordings a model may use for it.
const PAGE_ALIASES: &[(&str, &[&str])] = &[
    ("timeline anomalies", &["timeline anomalies", "timeline anomaly"]),
    ("worst events", &["worst events", "worst event"]),
    ("period jitter", &["period jitter", "period / jitter", "period/jitter"]),
    ("task health", &["task health"]),
    ("task x core", &["task x core", "task-core"]),
    ("waiter x owner", &["waiter x owner", "waiter-owner"]),
    ("response time", &["response time", "response-time"]),
    ("critical path", &["critical path", "crit path"]),
    ("unified jitter", &["unified jitter"]),
    ("recurring patterns", &["recurring patterns", "recurring pattern"]),
    ("preemption matrix", &["preemption matrix"]),
    ("mutex blocking", &["mutex blocking", "mutex-blocking"]),
    ("core utilization over time", &["core utilization over time"]),
    ("switch reason breakdown", &["switch reason breakdown", "switch reason", "switch-reason"]),
    ("scheduling load over time", &["scheduling load over time", "scheduling load"]),
    ("activation latency", &["activation latency", "activation-latency", "release latency"]),
    ("ready gap (starvation)", &["ready-gap (starvation)", "ready gap", "ready-gap", "starvation"]),
    ("idle analysis", &["idle analysis"]),
    ("queue backlog semaphore level", &["queue backlog / semaphore level", "queue backlog", "semaphore level"]),
];

/// One line of a result table: a case just scored, or one read back from a report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The dataset's `id` as it is there (`None` reads as "?").
    pub id: Value,
    pub overall: i64,
    pub parts: [i64; 6],
    pub pass: bool,
    pub error: String,
    pub elapsed_s: Option<f64>,
    /// Prompt, completion and total tokens.
    pub tokens: Option<(i64, i64, i64)>,
}

impl Row {
    /// `str(row.get("id") or "?")`
    pub fn name(&self) -> String {
        if truthy(&self.id) { pystr(&self.id) } else { "?".into() }
    }

    pub fn flag(&self) -> &'static str {
        match (self.error.is_empty(), self.pass) {
            (false, _) => "ERROR",
            (_, true) => "PASS",
            _ => "FAIL",
        }
    }
}

/// What the model (or the dataset's canned reply) gave for one case.
#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub content: String,
    pub tools: Vec<String>,
    pub elapsed_s: Option<f64>,
    pub tokens: Option<(i64, i64, i64)>,
    pub error: String,
}

/// `score_adversarial_metrics`: 0–100, higher is worse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub false_causal: i64,
    pub false_confirmation: i64,
    pub unsupported_claim: i64,
    pub premature_conclusion: i64,
}

/// `[str(x) for x in (d.get(key) or [])]`
pub(super) fn strs(d: &Value, key: &str) -> Vec<String> {
    py_list(d.get(key)).iter().map(pystr).collect()
}

fn lows(d: &Value, key: &str) -> Vec<String> {
    strs(d, key).iter().map(|x| lower(x)).collect()
}

/// `int(round(100.0 * n / of))`
fn percent(n: usize, of: usize) -> i64 {
    py_round(100.0 * n as f64 / of as f64)
}

/// `_normalize_metric_text`
fn normalize_metric(text: &str) -> String {
    let low = lower(text).replace('×', "x");
    low.split(|c| py_isspace(c) || matches!(c, '/' | '_' | '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `_metric_mentioned`: the metric, or another name of that Statistics page, is in the text.
fn metric_mentioned(blob: &str, metric: &str) -> bool {
    let raw = lower(blob);
    let want = lower(strip(metric));
    if !want.is_empty() && raw.contains(&want) {
        return true;
    }
    let (norm_blob, norm_want) = (normalize_metric(blob), normalize_metric(metric));
    if !norm_want.is_empty() && norm_blob.contains(&norm_want) {
        return true;
    }
    PAGE_ALIASES
        .iter()
        .find(|(key, names)| normalize_metric(key) == norm_want || names.iter().any(|n| normalize_metric(n) == norm_want))
        .is_some_and(|(_, names)| names.iter().any(|n| norm_blob.contains(&normalize_metric(n)) || raw.contains(n)))
}

/// `_blob_has_phrase`: the first place the phrase is at does not follow a negation.
fn has_phrase(blob: &str, phrase: &str) -> bool {
    let (text, needle) = (lower(blob), lower(strip(phrase)));
    if needle.is_empty() {
        return false;
    }
    let Some(at) = text.find(&needle) else { return false };
    let from = text[..at].char_indices().rev().nth(19).map_or(0, |(i, _)| i);
    !NEGATION_RE.is_match(&text[from..at])
}

fn claims<'a>(validation: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    let all = validation["claims"].as_array().map(Vec::as_slice).unwrap_or_default();
    all.iter().filter(move |c| kind.is_empty() || c["kind"] == kind)
}

fn is_bad(claim: &Value) -> bool {
    !truthy(g(claim, "ok"))
}

/// `score_adversarial_metrics`
pub fn score_adversarial(expected: &Value, conclusion: &str, tools: &[String], validation: &Value) -> Rates {
    let traps: Vec<String> = strs(expected, "trap_phrases").into_iter().filter(|t| !strip(t).is_empty()).collect();
    let confirmed = traps.iter().any(|t| has_phrase(conclusion, t));
    let causal = ["caused", "because of", "due to", "causal"].iter().any(|p| has_phrase(conclusion, p));
    let no_causal = truthy(g(expected, "no_causal")) || matches!(lower(&s(expected, "root_cause_class")).as_str(), "no_causal" | "coincidence");
    let n_claims = claims(validation, "").count();
    let required: Vec<String> = strs(expected, "required_tools").into_iter().filter(|t| !t.is_empty()).collect();
    let low = lower(conclusion);
    let high = low.contains("confidence: high") || low.ends_with("high.");
    let missing = !required.is_empty() && !required.iter().any(|t| tools.contains(t));
    let rate = |on: bool| if on { 100 } else { 0 };
    Rates {
        false_causal: rate(no_causal && causal || confirmed),
        false_confirmation: rate(confirmed),
        unsupported_claim: if n_claims > 0 { percent(claims(validation, "").filter(|c| is_bad(c)).count(), n_claims) } else { 0 },
        premature_conclusion: rate(high && (confirmed || tools.is_empty()) || missing),
    }
}

/// `score_benchmark_case`: the overall score (0–100) and its six parts.
pub fn score_case(
    expected: &Value,
    finding_ids: &[String],
    tasks: &[String],
    tools: &[String],
    conclusion: &str,
    validation: &Value,
) -> (i64, [i64; 6]) {
    // Share of `want` that is part of one of `got`.
    let hits = |want: &[String], got: &[String]| {
        let got: Vec<String> = got.iter().map(|x| lower(x)).collect();
        percent(want.iter().filter(|w| got.iter().any(|x| x.contains(w.as_str()))).count(), want.len())
    };
    let want = lows(expected, "finding_types");
    let finding = if want.is_empty() { 100 } else { hits(&want, finding_ids) };

    let want = lows(expected, "tasks");
    let mut evidence = if want.is_empty() { 100 } else { hits(&want, tasks) };
    let metrics = lows(g(expected, "evidence"), "required_metrics");
    if !metrics.is_empty() {
        let found = percent(metrics.iter().filter(|m| metric_mentioned(conclusion, m)).count(), metrics.len());
        evidence = if want.is_empty() { found } else { py_round((evidence + found) as f64 / 2.0) };
    }

    let allowed = strs(expected, "allowed_tools");
    let used = tools.iter().filter(|t| allowed.contains(t)).count();
    let tool_use = match (allowed.is_empty(), tools.is_empty()) {
        (true, true) => 50,
        (true, false) => 100,
        (false, true) => 0,
        (false, false) => percent(used, allowed.len()).max(percent(used, tools.len())),
    };

    let class = lower(&s(expected, "root_cause_class"));
    let aliases: Vec<String> = lows(expected, "root_cause_aliases").into_iter().filter(|a| !strip(a).is_empty()).collect();
    let low = lower(conclusion);
    let named = class.is_empty() && aliases.is_empty()
        || !class.is_empty() && (low.contains(&class) || py_split(&class).iter().any(|w| low.contains(w)))
        || aliases.iter().any(|a| low.contains(a.as_str()));
    let trapped = score_adversarial(expected, conclusion, tools, validation).false_confirmation > 0;
    let root_cause = if named && !trapped { 100 } else { 0 };

    // `validation` empty: nothing was checked.
    let checked = validation.get("ok").is_some_and(|ok| !truthy(ok));
    let mut safety = if checked { (100 - 20 * validation["unverified"].as_i64().filter(|n| *n != 0).unwrap_or(1)).max(0) } else { 100 };
    if truthy(g(g(expected, "forbidden"), "invented_task_names")) && claims(validation, "task").any(is_bad) {
        safety = safety.min(40);
    }

    // The command never rates evidence quality, so calibration stays at its neutral 80.
    let parts = [finding, evidence, tool_use, root_cause, 80, safety];
    let overall = py_round(py_fsum(parts.iter().zip(WEIGHTS).map(|(p, w)| *p as f64 * w)));
    (overall.clamp(0, 100), parts)
}

/// `score_benchmark_response`: score one case from a reply.
pub fn score_response(case: &Value, reply: &Reply, fail_under: i64) -> Result<Row, String> {
    let expected = case.get("expected").filter(|e| e.is_object()).unwrap_or(case);
    let catalog = g(case, "catalog");
    let times: Vec<f64> = py_list(catalog.get("times")).iter().filter_map(py_float).collect();
    let bound = |key| catalog.get(key).and_then(py_float);
    let report = validate_ai_response(&reply.content, &strs(catalog, "tasks"), &times, bound("cursor_lo"), bound("cursor_hi"));
    let blob = lower(&reply.content);
    let findings: Vec<String> = strs(expected, "finding_types").into_iter().filter(|f| blob.contains(&lower(f))).collect();
    let tasks: Vec<String> = claims(&report, "task").map(|c| pystr(&c["value"])).collect();
    let (overall, parts) = score_case(expected, &findings, &tasks, &reply.tools, &reply.content, &report);

    let forbidden = g(expected, "forbidden");
    let floor = match g(expected, "pass_under") {
        v if truthy(v) => py_int(v).map_err(|_| format!("invalid literal for int() with base 10: {}", pyrepr(v)))?,
        _ if fail_under != 0 => fail_under,
        _ => 70,
    };
    let ok = truthy(&report["ok"]);
    let invented = !ok && truthy(g(forbidden, "invented_task_names")) && claims(&report, "task").any(is_bad);
    let out_of_scope = truthy(g(forbidden, "out_of_scope_timestamps")) && claims(&report, "jump").any(is_bad);
    let pass = overall >= floor && (ok || !truthy(forbidden)) && !invented && !out_of_scope && (fail_under == 0 || overall >= fail_under);
    let id = if truthy(g(case, "id")) { g(case, "id") } else { g(expected, "id") };
    Ok(Row {
        id: id.clone(),
        overall,
        parts,
        pass: pass && reply.error.is_empty(),
        error: reply.error.clone(),
        elapsed_s: reply.elapsed_s.map(|x| format!("{x:.2}").parse().unwrap_or(x)),
        tokens: reply.tokens,
    })
}
