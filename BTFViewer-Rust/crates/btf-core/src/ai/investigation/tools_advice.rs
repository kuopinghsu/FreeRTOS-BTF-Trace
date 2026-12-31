//! AI query tools, group "advice": `generate_report`, `check_budget`,
//! `optimize`, `bookmark_finding`, `investigation_replay`, `what_if`,
//! `optimize_experiment`, `baseline_score`, `recommend_experiments` and
//! `find_related_findings`.
//!
//! Each tool is the three Python layers in one place: the
//! `MainWindow._ai_dispatch_one` branch ([`dispatch`]), the `ai_tools.py`
//! wrapper (`super::wrap`) and the `ai_investigation.py` engine. The engines
//! return the context dict (`ok`, `message`, then the data keys in Python's
//! insertion order); `tools/ai_query_tools_parity.sh` compares every answer with
//! Python's (`tools/ai_query_tool_cases/advice.py`).
//!
//! Python exceptions that reach the model are returned as `Err(text)`: a
//! baseline statistic `int()` / `float()` cannot read, a bookmark time of
//! ±infinity.
use crate::names::{task_display_name, task_merge_key, NumOrd};
use super::findings::{
    build_root_cause_chain, default_investigation_plan, detect_anomalies, enrich_findings_with_ids,
    guess_task_in_prose, guess_task_name, mark_plan_steps_from_tools, resolve_finding,
};
use super::host::{arg_int_or, arg_list, arg_str, arg_str_list, arg_str_or, Effect, ToolHost};
use super::py::{py_float, py_float_str, raw};
use super::tools_compare::{baseline_task_key, upgrade_baseline_profile};
use super::wrap;
use crate::ai::evidence::pyv::{get_pystr, py_int_str, pystr, rstrip, s as sv};
use crate::ai::exec_trace::{
    query_raw_metric, query_raw_metric_rows, resolve_task_key, task_candidates_from_trace,
};
use crate::ai::truthy;
use crate::compare::pyfmt::{fixed, g, lower, str_repr, strip, take_chars};
use crate::stats::common::py_round;
use crate::stats::findings::finding_section;
use crate::stats::overview::core_util_pct_rows;
use crate::stats::triage::round_to;
use crate::timefmt::{from_ns, to_ns};
use crate::BtfTrace;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};

const SIM_DISCLAIMER: &str = "Simulation / estimate — not measured RTOS behavior";
const REPLAY_DISCLAIMER: &str =
    "Simulation / estimate — not measured RTOS behavior (heuristic slice-replay, not an RTOS kernel)";

// ------------------------------------------------------------ small helpers

/// An ordered dict from `(key, value)` pairs.
fn dict(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// Python `max(a, b)`: the first argument unless the second is greater.
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Python `min(a, b)`: the first argument unless the second is smaller.
fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// Built-in `sum(floats)`: Neumaier compensated summation (CPython 3.12+),
/// started from the int `0`.
fn py_sum<I: IntoIterator<Item = f64>>(values: I) -> f64 {
    let mut it = values.into_iter();
    let Some(first) = it.next() else { return 0.0 };
    let (mut hi, mut lo) = (0.0 + first, 0.0f64);
    for x in it {
        let t = hi + x;
        if hi.abs() >= x.abs() {
            lo += (hi - t) + x;
        } else {
            lo += (x - t) + hi;
        }
        hi = t;
    }
    if lo != 0.0 && lo.is_finite() { hi + lo } else { hi }
}

/// `detect_anomalies(findings, limit=limit)["anomalies"]`.
fn anomalies(findings: &[Value], limit: i64) -> Vec<Value> {
    match detect_anomalies(findings, limit).remove("anomalies") {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    }
}

/// `f.get("task") or _guess_task_name(str(f.get("text") or ""))`.
fn task_or_guess(f: &Value) -> Value {
    match f.get("task").filter(|t| truthy(t)) {
        Some(t) => t.clone(),
        None => json!(guess_task_name(&sv(f, "text"))),
    }
}

/// `d.get(k) or default`: the value when truthy.
fn or_value(d: &Value, k: &str, default: Value) -> Value {
    match d.get(k).filter(|x| truthy(x)) {
        Some(x) => x.clone(),
        None => default,
    }
}

static ND_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\p{Nd}$").unwrap());

/// `\d` of a Python `str` pattern (Unicode decimal digits).
fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || (!c.is_ascii() && ND_RE.is_match(c.encode_utf8(&mut [0u8; 4])))
}

/// `\w` of a Python `str` pattern.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The value of a decimal digit as `int()` reads it. Unicode digit blocks
/// are ten consecutive code points that start on a `…0` or `…6` column
/// (the mathematical digits run in fives of ten from U+1D7CE).
fn digit_value(c: char) -> u32 {
    if let Some(d) = c.to_digit(10) {
        return d;
    }
    let u = c as u32;
    if (0x1D7CE..=0x1D7FF).contains(&u) {
        return (u - 0x1D7CE) % 10;
    }
    let col = u & 0xF;
    let row_start = char::from_u32(u & !0xF).map(is_digit).unwrap_or(false);
    if col < 6 || row_start { col.min(9) } else { col - 6 }
}

/// `int(digits)` for a run of decimal digits (saturating).
fn digits_int(digits: &[char]) -> i64 {
    digits.iter().fold(0i64, |n, &c| n.saturating_mul(10).saturating_add(digit_value(c) as i64))
}

/// `re.search(r"(\d+)", s)` → `int(m.group(1))`.
fn first_int(s: &str) -> Option<i64> {
    let cs: Vec<char> = s.chars().collect();
    let start = cs.iter().position(|&c| is_digit(c))?;
    let end = cs[start..].iter().position(|&c| !is_digit(c)).map_or(cs.len(), |n| start + n);
    Some(digits_int(&cs[start..end]))
}

// `_WHAT_IF_CORE_RES`. The `regex` crate has no look-around: what the first
// one must not be followed by is `NOT_A_CORE_RE`, and a letter that may not
// come before a word is matched with it.
static CORE_TO_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(?:to|on|onto)[\s\x1c-\x1f]+(?:core|cpu|c)?[_\s\x1c-\x1f#-]*(\d+)\b").unwrap()
});
static NOT_A_CORE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:[\s\x1c-\x1f]*(?:%|cores\b)|\.\d)").unwrap());
static CORE_NAMED_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?:^|[^a-z])(?:core|cpu)[_\s\x1c-\x1f#-]*(\d+)\b").unwrap());
static CORE_SHORT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bc(\d+)\b").unwrap());

/// The core to pin to, the surest wording first ("from core 0 to core 1" → 1).
/// Any other number is a percentage, a time or a part of a task's name.
fn what_if_core(words: &str) -> Option<i64> {
    let hit = CORE_TO_RE
        .captures_iter(words)
        .find(|m| !NOT_A_CORE_RE.is_match(&words[m.get(0).unwrap().end()..]))
        .or_else(|| CORE_NAMED_RE.captures(words))
        .or_else(|| CORE_SHORT_RE.captures(words))?;
    Some(digits_int(&hit[1].chars().collect::<Vec<_>>()))
}

static TASK_WITH_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\w&&[^\d]][\w.\-]*\[[^\]]+\]").unwrap());

/// `_what_if_words(change, task)`: *change* in lower case without the names of
/// tasks: "Ping[5]" is not "pin".
fn what_if_words(change: &str, task: &str) -> String {
    let low = lower(strip(change));
    let name = lower(strip(task));
    let named = if name.contains('[') { low.replace(&name, " ") } else { low.clone() };
    let out = TASK_WITH_ID_RE.replace_all(&named, " ").into_owned();
    let base = strip(name.split('[').next().unwrap_or(""));
    if out != low || base.is_empty() || base.chars().all(is_digit) {
        return out;
    }
    // Named without its id. The first word is the verb: "pin to core 1".
    let apart = |c: Option<char>| !c.map_or(false, is_word);
    let (mut at, mut last) = (0, None);
    while let Some(i) = low[at..].find(base) {
        let (start, end) = (at + i, at + i + base.len());
        if apart(low[..start].chars().next_back()) && apart(low[end..].chars().next()) {
            last = Some((start, end));
            at = end;
        } else {
            at = start + low[start..].chars().next().map_or(1, char::len_utf8);
        }
    }
    match last {
        Some((start, end)) if start > 0 => format!("{} {}", &low[..start], &low[end..]),
        _ => out,
    }
}

// ------------------------------------------------------------ generate_report

const REPORT_TITLES: [(&str, &str); 7] = [
    ("executive", "Executive summary"),
    ("performance", "Performance analysis"),
    ("root_cause", "Root-cause analysis"),
    ("regression", "Regression report"),
    ("optimization", "Optimization report"),
    ("bug", "Bug report"),
    ("ci", "CI report"),
];

/// `_open_statistics_next_check(finding)`.
fn open_statistics_next_check(finding: &Value) -> String {
    let inspect = strip(&sv(finding, "inspect")).to_string();
    let task = strip(&sv(finding, "task")).to_string();
    let fid = strip(&sv(finding, "id")).to_string();
    let sid = finding_section(&fid);
    let section = || {
        let head = strip(inspect.split(" (").next().unwrap_or(""));
        if head.is_empty() { inspect.clone() } else { head.to_string() }
    };
    let label = if !inspect.is_empty() && !task.is_empty() {
        format!("Open {} → {task}", section())
    } else if !inspect.is_empty() {
        format!("Open {}", section())
    } else if !task.is_empty() {
        format!("Open Statistics → {task}")
    } else {
        return String::new();
    };
    if sid.is_empty() { label } else { format!("[{label}](btfstats:section/{sid})") }
}

/// `generate_structured_report(findings, report_type=, focus_id=)` (no
/// compare payload, as `_ai_dispatch_one` calls it).
fn generate_structured_report(findings: &[Value], report_type: &str, focus_id: &str) -> Map<String, Value> {
    let wanted = lower(strip(if report_type.is_empty() { "performance" } else { report_type })).replace('-', "_");
    let (rtype, heading) = REPORT_TITLES
        .iter()
        .find(|(k, _)| *k == wanted)
        .copied()
        .unwrap_or(("performance", "Performance analysis"));
    let items = enrich_findings_with_ids(findings);
    let focus = if items.is_empty() { None } else { resolve_finding(&items, focus_id) };
    let ranked = anomalies(&items, 8);
    let chain = focus.as_ref().map(build_root_cause_chain).unwrap_or_default();
    let mut lines: Vec<String> = vec![format!("# {heading}"), String::new()];
    match &focus {
        Some(f) => {
            lines.push("## Summary".into());
            lines.push(format!("**{}** ({})", get_pystr(f, "title"), get_pystr(f, "severity")));
            lines.push(String::new());
            lines.push(sv(f, "text"));
            lines.push(String::new());
        }
        None => {
            lines.push("## Summary".into());
            lines.push("No single focus finding; ranked anomalies below.".into());
            lines.push(String::new());
        }
    }
    lines.push("## Evidence".into());
    for a in ranked.iter().take(6) {
        lines.push(format!(
            "{}. [{}] {} — {}",
            get_pystr(a, "rank"),
            get_pystr(a, "band"),
            get_pystr(a, "title"),
            get_pystr(a, "id")
        ));
    }
    lines.push(String::new());
    if !chain.is_empty() {
        lines.push("## Root cause chain".into());
        for step in &chain {
            let line = format!("- **{}**: {}", get_pystr(step, "label"), sv(step, "detail"));
            lines.push(rstrip(&line).to_string());
        }
        lines.push(String::new());
    }
    lines.push("## Confidence".into());
    lines.push("Medium — structured from Analysis Findings; confirm with tool evidence.".into());
    lines.push(String::new());
    lines.push("## Next check".into());
    let open_line = focus.as_ref().map(open_statistics_next_check).unwrap_or_default();
    if !open_line.is_empty() {
        lines.push(format!("- {open_line}"));
    }
    lines.push("- Place cursors / zoom on the worst episode (`set_cursors`, `zoom_to_range`).".into());
    lines.push("- Highlight the focus task and verify on the timeline.".into());
    lines.push("- Re-run Trace Compare or `compare_performance` after a fix.".into());
    lines.push(String::new());
    let summary = focus.as_ref().map(|f| or_value(f, "text", json!(""))).unwrap_or_else(|| json!(""));
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{heading} ({} findings)", items.len()))),
        ("report_type", json!(rtype)),
        ("title", json!(heading)),
        ("markdown", json!(lines.join("\n"))),
        (
            "sections",
            Value::Object(dict(vec![
                ("summary", summary),
                ("findings", Value::Array(ranked)),
                ("root_cause_chain", Value::Array(chain)),
                ("compare", Value::Null),
            ])),
        ),
        (
            "suggested_tools",
            json!([{"name": "export_report", "arguments": {"format": "html"},
                    "reason": "Save HTML with diagrams and GUI state"}]),
        ),
    ])
}

// ------------------------------------------------------------ check_budget

/// `budget_task_rows_from_findings(findings)`: one `{"task": name}` row per
/// task the ranked anomalies name.
fn budget_task_rows_from_findings(findings: &[Value]) -> Vec<Value> {
    let mut rows: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for a in anomalies(findings, 40) {
        let task = strip(&sv(&a, "task")).to_string();
        if task.is_empty() || seen.contains(&task) {
            continue;
        }
        seen.push(task.clone());
        rows.push(json!({"task": task}));
    }
    rows
}

const BUDGET_KEYS: [(&str, &str); 5] = [
    ("wcet_us", "WCET"),
    ("response_us", "Response"),
    ("deadline_us", "Deadline"),
    ("exec_max_us", "Exec Max"),
    ("blocking_max_us", "Blocking Max"),
];

/// `budgets.get(task) or budgets.get(task.split("[", 1)[0]) or {}`; an entry
/// that is not an object counts as empty.
fn budget_of<'a>(budgets: &'a Map<String, Value>, task: &str) -> Option<&'a Map<String, Value>> {
    let base = task.split('[').next().unwrap_or("");
    let bud = budgets.get(task).filter(|v| truthy(v)).or_else(|| budgets.get(base).filter(|v| truthy(v)));
    bud.and_then(Value::as_object)
}

/// The limit for *key*: `bud.get(key) if key in bud else
/// bud.get(key.replace("_max", ""))`, when it is a positive number.
fn budget_limit(bud: &Map<String, Value>, key: &str) -> Option<f64> {
    let limit = bud.get(key).or_else(|| bud.get(&key.replace("_max", "")))?;
    Some(limit).filter(|v| !v.is_null()).and_then(py_float).filter(|l| *l > 0.0)
}

/// `_measured_budget_rows(trace, rows, budgets, lo=, hi=)`: longest slice and
/// wait of the tasks in *budgets* and of bare *rows*. Returns the rows,
/// *budgets* also under the names of the rows, and what no measurement was
/// found for.
fn measured_budget_rows(
    t: &BtfTrace,
    rows: &[Value],
    budgets: &Map<String, Value>,
    range: Option<(i64, i64)>,
) -> (Vec<Value>, Map<String, Value>, Vec<String>) {
    let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
    let candidates = task_candidates_from_trace(t);
    let label_of = |key: &str| {
        let mk = task_merge_key(key);
        task_display_name(t.task_repr.get(&mk).filter(|s| !s.is_empty()).unwrap_or(&mk))
    };
    let (given, bare): (Vec<Value>, Vec<Value>) =
        rows.iter().cloned().partition(|r| BUDGET_KEYS.iter().any(|(k, _)| r.get(*k).map_or(false, |v| !v.is_null())));
    let mut have: HashSet<String> = given.iter().map(|r| strip(&sv(r, "task")).to_string()).collect();
    let mut out = given;
    let mut all = budgets.clone();
    let mut names: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for (key, bud) in budgets {
        // A bare name is the budget of all tasks that have it.
        let labels: Vec<String> = match resolve_task_key(key, &candidates) {
            Some(hit) => vec![label_of(&hit)],
            None => {
                let named: BTreeSet<String> = candidates
                    .iter()
                    .map(|c| label_of(c))
                    .filter(|l| l.split('[').next() == Some(strip(key)))
                    .collect();
                named.into_iter().collect()
            }
        };
        if labels.is_empty() && !have.contains(strip(key)) {
            missing.push(format!("{key} (no such task)"));
        }
        for label in labels {
            all.entry(label.clone()).or_insert_with(|| bud.clone());
            names.push(label);
        }
    }
    names.extend(bare.iter().filter_map(|r| resolve_task_key(&sv(r, "task"), &candidates)).map(|hit| label_of(&hit)));
    let us_per_unit = to_ns(1.0, &t.time_scale) / 1000.0;
    for label in names {
        if !have.insert(label.clone()) {
            continue;
        }
        let bud = budget_of(&all, &label);
        let wants = |k: &str| bud.map_or(false, |b| b.contains_key(k));
        let mut row = dict(vec![("task", json!(label))]);
        let longest = |metric: &str| {
            let d = query_raw_metric(t, &label, metric, lo, hi, "");
            let max = d["data"].get("max").and_then(py_float).unwrap_or(0.0);
            (d["data"].get("count").map_or(false, truthy), max * us_per_unit)
        };
        if let (true, wcet) = longest("execution") {
            row.insert("wcet_us".into(), json!(wcet));
            if wants("exec_max_us") || wants("exec_us") {
                row.insert("exec_max_us".into(), json!(wcet));
            }
            row.insert("blocking_max_us".into(), json!(longest("blocking").1));
        }
        // Response and deadline are not guessed: a wait may just be the period.
        for k in bud.into_iter().flat_map(Map::keys) {
            let stem: String = k.chars().take(k.chars().count().saturating_sub(3)).collect();
            if !row.contains_key(k) && !row.contains_key(&format!("{stem}_max_us")) {
                missing.push(format!("{label} {k}"));
            }
        }
        out.push(Value::Object(row));
    }
    (out, all, missing)
}

/// `check_task_budgets(metrics_by_task, budgets)`.
fn check_task_budgets(metrics_by_task: &[Value], budgets: &Map<String, Value>) -> Map<String, Value> {
    let mut rows: Vec<Value> = Vec::new();
    let mut violations = 0i64;
    for item in metrics_by_task {
        if !item.is_object() {
            continue;
        }
        let task = strip(&sv(item, "task")).to_string();
        if task.is_empty() {
            continue;
        }
        let bud = budget_of(budgets, &task);
        let mut checks: Vec<Value> = Vec::new();
        for (key, label) in BUDGET_KEYS {
            let Some(mval) = item.get(key).filter(|v| !v.is_null()).and_then(py_float) else { continue };
            let mut status = "info";
            let mut detail = format!("{} µs", g(mval));
            if let Some(lim) = bud.and_then(|b| budget_limit(b, key)) {
                let pct = 100.0 * (mval - lim) / lim;
                if mval > lim {
                    status = "fail";
                    violations += 1;
                    detail = format!("{} / {} µs (+{}%)", g(mval), g(lim), fixed(pct, 1));
                } else {
                    status = "pass";
                    detail = format!("{} / {} µs", g(mval), g(lim));
                }
            }
            checks.push(json!({"metric": key, "label": label, "status": status, "detail": detail}));
        }
        if !checks.is_empty() {
            rows.push(json!({"task": task, "checks": checks}));
        }
    }
    let message = if rows.is_empty() {
        "No budget metrics to check".to_string()
    } else {
        format!("{} task budget row(s), {violations} violation(s)", rows.len())
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("tasks", Value::Array(rows)),
        ("violations", json!(violations)),
        ("budgets_applied", json!(!budgets.is_empty())),
    ])
}

/// `check_budget_finding(tasks, budgets, findings=, trace=, lo=, hi=)` before
/// the wrap: the trace gives the measured values the rows lack.
fn check_budget(
    tasks: &[Value],
    budgets: Option<&Value>,
    findings: &[Value],
    trace: &BtfTrace,
    range: Option<(i64, i64)>,
) -> Map<String, Value> {
    let mut rows: Vec<Value> = tasks.iter().filter(|r| r.is_object()).cloned().collect();
    if rows.is_empty() {
        rows = budget_task_rows_from_findings(findings);
    }
    let empty = Map::new();
    let asked = budgets.and_then(Value::as_object).unwrap_or(&empty);
    let has_limit = |bud: &Value| {
        bud.as_object().map_or(false, |b| BUDGET_KEYS.iter().any(|(k, _)| budget_limit(b, k).is_some()))
    };
    let no_limit: Vec<&str> = asked.iter().filter(|(_, bud)| !has_limit(bud)).map(|(k, _)| k.as_str()).collect();
    let (rows, budgets, missing) = measured_budget_rows(trace, &rows, asked, range);
    let mut out = check_task_budgets(&rows, &budgets);
    let mut message = pystr(&out["message"]);
    if !missing.is_empty() {
        message.push_str(&format!("; not measured: {}", missing.join(", ")));
        out.insert("not_measured".into(), json!(missing));
    }
    if !no_limit.is_empty() {
        out.insert("budgets_applied".into(), json!(no_limit.len() < asked.len()));
        out.insert("budgets_without_limit".into(), json!(no_limit));
        message.push_str(&format!(
            "; not checked, no limit given: {} (a budget is an object with {})",
            no_limit.join(", "),
            BUDGET_KEYS.map(|(k, _)| k).join(", ")
        ));
    }
    out.insert("message".into(), json!(message));
    out
}

// ------------------------------------------------------------ optimize

/// `build_optimization_advice(findings, limit=limit)`.
fn build_optimization_advice(findings: &[Value], limit: i64) -> Map<String, Value> {
    let limit = (if limit == 0 { 5 } else { limit }).clamp(1, 20);
    let items = enrich_findings_with_ids(findings);
    let mut ideas: Vec<Value> = Vec::new();
    for a in anomalies(&items, limit) {
        let blob = lower(&format!("{} {}", get_pystr(&a, "title"), get_pystr(&a, "text")));
        let has = |k: &str| blob.contains(k);
        let task = a.get("task").filter(|t| truthy(t)).map(pystr);
        let why = match a.get("text").filter(|t| truthy(t)) {
            Some(t) => t.clone(),
            None => raw(&a, "title"),
        };
        let (title, impact, risk, why) = if has("migrat") || has("thrash") || has("bounc") {
            (format!("Pin / affinity for {}", task.as_deref().unwrap_or("hot migrator")), "High", "Low", why)
        } else if has("inversion") || has("mutex") || has("block") {
            ("Reduce shared-lock contention / shorten critical section".to_string(), "High", "Medium", why)
        } else if has("wcet") || has("spike") || has("cpu") {
            (
                format!("Profile and trim long slices on {}", task.as_deref().unwrap_or("hot task")),
                "Medium",
                "Medium",
                why,
            )
        } else if has("load") || has("balance") {
            ("Rebalance task placement across cores".to_string(), "Medium", "Low", why)
        } else {
            (format!("Investigate {}", get_pystr(&a, "title")), "Medium", "Low", or_value(&a, "text", json!("")))
        };
        ideas.push(Value::Object(dict(vec![
            ("title", json!(title)),
            ("expected_impact", json!(impact)),
            ("risk", json!(risk)),
            ("why", why),
            ("evidence_finding", raw(&a, "id")),
        ])));
        if ideas.len() as i64 >= limit {
            break;
        }
    }
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} optimization idea(s)", ideas.len()))),
        ("recommendations", Value::Array(ideas)),
        ("disclaimer", json!(SIM_DISCLAIMER)),
    ])
}

// ------------------------------------------------------------ bookmark_finding

/// `format_bookmark_label(kind, note)`: emoji + role + note, 240 characters
/// at most.
fn format_bookmark_label(kind: &str, note: &str) -> String {
    let key = lower(strip(if kind.is_empty() { "evidence" } else { kind })).replace('-', "_").replace(' ', "_");
    let (emoji, role) = match key.as_str() {
        "root_cause" | "root" | "cause" | "rca" => ("🔴", "Root cause"),
        "correlated" | "corr" | "related" => ("🟡", "Correlated event"),
        "reference" | "ok" | "normal" | "ref" => ("🟢", "Normal reference"),
        _ => ("🟠", "Important evidence"),
    };
    let note = strip(note);
    if note.is_empty() {
        format!("{emoji} {role}")
    } else {
        take_chars(&format!("{emoji} {role}: {note}"), 240).to_string()
    }
}

/// The `AI_TOOL_BOOKMARK_FINDING` branch: jump, then annotate unless the same
/// annotation is already there.
fn bookmark_finding(a: &Value, h: &mut ToolHost) -> Result<Value, String> {
    // `int(float(args["time"]))`; the validator lets ±inf through, which
    // `serde_json` cannot hold (it is null here).
    let Some(t) = a.get("time").and_then(Value::as_f64) else {
        return Err("cannot convert float infinity to integer".into());
    };
    let whole = t.trunc();
    let ns = whole as i64;
    let ns_text = if whole.abs() < 9.2e18 { ns.to_string() } else { format!("{whole:.0}") };
    let note = format_bookmark_label(&arg_str_or(a, "kind", "evidence"), &arg_str(a, "note"));
    h.effects.push(Effect::Jump(ns));
    if h.annotations.iter().any(|(at, text)| *at == ns && *text == note) {
        return Ok(json!(format!("Annotation already at {ns_text}")));
    }
    h.effects.push(Effect::Annotate(ns, note.clone()));
    Ok(json!(format!("Bookmarked {ns_text}: {note}")))
}

// ------------------------------------------------------------ investigation_replay

/// `build_investigation_replay(finding=, tools_run=, conclusion=,
/// evidence_times=)` with the default plan and no export fields.
fn build_investigation_replay(
    finding: Option<&Value>,
    tools_run: &[String],
    conclusion: &str,
    evidence_times: &[Value],
) -> Map<String, Value> {
    let tools_run: Vec<&str> = tools_run.iter().map(String::as_str).filter(|t| !t.is_empty()).collect();
    let title = finding.and_then(|f| f.get("title")).filter(|t| truthy(t)).map(pystr);
    let mut plan = default_investigation_plan(&format!("Investigate: {}", title.as_deref().unwrap_or("finding")));
    if !tools_run.is_empty() {
        mark_plan_steps_from_tools(&mut plan, &tools_run);
    }
    let steps: Vec<Value> = plan["steps"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| Value::Object(dict(vec![("id", raw(s, "id")), ("label", raw(s, "label")), ("status", raw(s, "status"))])))
                .collect()
        })
        .unwrap_or_default();
    let times: Vec<f64> = evidence_times.iter().filter_map(py_float).collect();
    let mut suggested: Vec<Value> = Vec::new();
    if !times.is_empty() {
        suggested.push(json!({
            "name": "set_cursors",
            "arguments": {"timestamps": times.iter().take(8).collect::<Vec<_>>()},
            "reason": "Replay evidence cursors",
        }));
    }
    suggested.push(json!({
        "name": "generate_report",
        "arguments": {"report_type": "root_cause"},
        "reason": "Save structured RCA",
    }));
    let finding_v = match finding {
        Some(f) => Value::Object(dict(vec![("id", raw(f, "id")), ("title", raw(f, "title")), ("severity", raw(f, "severity"))])),
        None => Value::Null,
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!("Investigation replay")),
        ("trace_name", json!("")),
        ("scope", json!("")),
        ("finding", finding_v),
        ("steps", Value::Array(steps)),
        ("tools_run", json!(tools_run)),
        ("queries", json!([])),
        ("evidence", json!([])),
        ("conclusion", json!(strip(conclusion))),
        ("confidence", json!("")),
        ("alternatives", json!([])),
        ("evidence_times", json!(times.iter().take(20).collect::<Vec<_>>())),
        ("timestamp", json!("")),
        ("suggested_tools", Value::Array(suggested)),
    ])
}

/// `investigation_replay_finding(findings, finding_id, conclusion=,
/// tools_run=, evidence_times=)` before the wrap.
fn investigation_replay(
    findings: &[Value],
    finding_id: &str,
    conclusion: &str,
    tools_run: &[String],
    evidence_times: &[Value],
) -> Map<String, Value> {
    let finding = if findings.is_empty() && finding_id.is_empty() { None } else { resolve_finding(findings, finding_id) };
    build_investigation_replay(finding.as_ref(), tools_run, conclusion, evidence_times)
}

// ------------------------------------------------------------ what_if

/// `parse_what_if_change(change, task)`'s action dict.
#[derive(Clone, Debug, PartialEq)]
struct Action {
    kind: &'static str,
    task: String,
    raw: String,
    /// `pin`: the core named in the text (`None`: choose from the slices).
    core: Option<Option<i64>>,
    direction: Option<&'static str>,
    factor: Option<f64>,
}

impl Action {
    fn to_value(&self) -> Value {
        let mut m = dict(vec![("kind", json!(self.kind)), ("task", json!(self.task)), ("raw", json!(self.raw))]);
        if let Some(core) = self.core {
            m.insert("core".into(), json!(core));
        }
        if let Some(d) = self.direction {
            m.insert("direction".into(), json!(d));
        }
        if let Some(f) = self.factor {
            m.insert("factor".into(), json!(f));
        }
        Value::Object(m)
    }
}

static DIR_UP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"raise|increase|higher|boost|\bup\b").unwrap());
static DIR_DOWN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"lower|decrease|reduce|\bdown\b").unwrap());
static PERCENT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+(?:\.\d+)?)[\s\x1c-\x1f]*%").unwrap());
// `_WHAT_IF_PIN_RE` / `_WHAT_IF_LOCK_RE`, whole words: "spinlock" is not
// "pin", "clock" is not "lock".
static PIN_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"affin|(?:^|[^a-z])(?:(?:re)?pin(?:s|ned|ning)?|bind(?:s|ing)?|stick(?:s|ing|y)?)(?:$|[^a-z])",
    )
    .unwrap()
});
static LOCK_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"mutex|contention|critical|(?:^|[^a-z])(?:spin|dead|rw|b)?lock(?:s|ed|ing)?(?:$|[^a-z])").unwrap()
});
static CORE_WORD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:^|[^a-z])cores?(?:$|[^a-z])").unwrap());

/// `_what_if_factor(words)`: the reduction that a change names in %, as a
/// fraction; 50% without one.
fn what_if_factor(words: &str) -> f64 {
    let Some(m) = PERCENT_RE.captures(words) else { return 0.5 };
    let ascii: String =
        m[1].chars().map(|c| if c == '.' { c } else { char::from(b'0' + digit_value(c) as u8) }).collect();
    py_float_str(&ascii).map_or(0.5, |pct| py_max(0.05, py_min(0.95, pct / 100.0)))
}

/// `parse_what_if_change(change, task)`: a natural-language change as a
/// structured action.
fn parse_what_if_change(change: &str, task: &str) -> Action {
    let text = strip(change);
    let blob = what_if_words(text, task);
    let has = |k: &str| blob.contains(k);
    let mut action = Action {
        kind: "unknown",
        task: strip(task).to_string(),
        raw: text.to_string(),
        core: None,
        direction: None,
        factor: None,
    };
    if PIN_RE.is_match(&blob) {
        action.kind = "pin";
        action.core = Some(what_if_core(&blob));
    } else if has("priorit") {
        action.kind = "priority";
        action.direction = Some(if DIR_UP_RE.is_match(&blob) {
            "up"
        } else if DIR_DOWN_RE.is_match(&blob) {
            "down"
        } else {
            "up"
        });
    } else if LOCK_RE.is_match(&blob) {
        action.kind = "reduce_contention";
        action.factor = Some(what_if_factor(&blob));
    } else if has("migrat") {
        action.kind = "reduce_migration";
        action.factor = Some(what_if_factor(&blob));
    }
    if action.task.is_empty() {
        action.task = guess_task_in_prose(text);
    }
    action
}

/// `_gini_local(values)`.
fn gini_local(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 2 {
        return 0.0;
    }
    let total = py_sum(values.iter().copied());
    if total <= 0.0 {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.num_cmp(b));
    let (mut cumsum, mut num) = (0.0f64, 0.0f64);
    for v in sorted {
        cumsum += v;
        num += cumsum;
    }
    let nf = n as f64;
    let gini = (nf + 1.0) / nf - (2.0 * num) / (nf * total);
    py_max(0.0, py_min(1.0, gini))
}

/// `_load_balance_score_from_pcts(pcts)`.
fn load_balance_score_from_pcts(pcts: &[f64]) -> f64 {
    py_max(0.0, 100.0 * (1.0 - gini_local(pcts)))
}

/// `float(sl.get("duration") or 0)`, `None` where Python's `float()` raises.
fn slice_duration(sl: &Value) -> Option<f64> {
    match sl.get("duration").filter(|d| truthy(d)) {
        Some(d) => py_float(d),
        None => Some(0.0),
    }
}

/// `_dominant_core_from_slices(slices)`: the core with the most slice time.
fn dominant_core_from_slices(slices: &[Value]) -> Option<i64> {
    let mut by_core: IndexMap<String, f64> = IndexMap::new();
    for sl in slices {
        let core = strip(&sv(sl, "core")).to_string();
        if core.is_empty() {
            continue;
        }
        let dur = slice_duration(sl).unwrap_or(0.0);
        *by_core.entry(core).or_insert(0.0) += py_max(0.0, dur);
    }
    let mut best: Option<(&String, f64)> = None;
    for (core, ns) in &by_core {
        if best.map_or(true, |b| *ns > b.1) {
            best = Some((core, *ns));
        }
    }
    first_int(best?.0)
}

/// `_quietest_core(core_utils)` over `(core name, util %)` rows.
fn quietest_core(core_utils: &[(String, f64)]) -> Option<i64> {
    let mut best: Option<(i64, f64)> = None;
    for (name, pct) in core_utils {
        let Some(c) = first_int(name) else { continue };
        if best.map_or(true, |b| *pct < b.1) {
            best = Some((c, *pct));
        }
    }
    best.map(|b| b.0)
}

/// `_core_util_map(core_utils)`: core index → util %, in first-seen order.
fn core_util_map(core_utils: &[(String, f64)]) -> IndexMap<i64, f64> {
    let mut out = IndexMap::new();
    for (name, pct) in core_utils {
        if let Some(c) = first_int(name) {
            out.insert(c, *pct);
        }
    }
    out
}

/// What `gather_simulation_inputs` collects for the simulator.
struct SimInputs {
    task: String,
    slices: Vec<Value>,
    migrations: Vec<Value>,
    gaps: Vec<Value>,
    core_utils: Vec<(String, f64)>,
}

/// `gather_simulation_inputs(trace, task, lo=, hi=, findings_text=)`: all of
/// the task's execution slices, migrations and off-CPU gaps, and the per-core
/// utilisation of the scope. The gaps are given in ns; everything else keeps
/// the unit of the trace.
fn gather_simulation_inputs(
    trace: &BtfTrace,
    task: &str,
    range: Option<(i64, i64)>,
    findings_text: &str,
) -> SimInputs {
    let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
    let mut out = SimInputs {
        task: strip(task).to_string(),
        slices: Vec::new(),
        migrations: Vec::new(),
        gaps: Vec::new(),
        core_utils: Vec::new(),
    };
    if !out.task.is_empty() {
        for (metric, key) in [("execution", "slices"), ("migrations", "events"), ("blocking", "gaps")] {
            let res = query_raw_metric_rows(trace, &out.task, metric, lo, hi, findings_text, usize::MAX);
            if !res.get("ok").map(truthy).unwrap_or(false) {
                continue;
            }
            let mut rows = match res["data"].get(key) {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            };
            match key {
                "slices" => {
                    out.slices = rows;
                    let label = sv(&res["data"], "task");
                    if !label.is_empty() {
                        out.task = label;
                    }
                }
                "events" => out.migrations = rows,
                _ => {
                    for r in &mut rows {
                        r["gap"] = json!(to_ns(py_float(&r["gap"]).unwrap_or(0.0), &trace.time_scale));
                    }
                    out.gaps = rows;
                }
            }
        }
    }
    out.core_utils = core_util_pct_rows(trace, lo, hi).into_iter().map(|r| (r.core, r.pct)).collect();
    out
}

/// `{"task": task} if task else {}`.
fn task_args(task: &str) -> Value {
    if task.is_empty() { json!({}) } else { json!({"task": task}) }
}

/// `estimate_what_if(change=, task=, findings=)`: the keyword estimate.
fn estimate_what_if(change: &str, task: &str, findings: &[Value]) -> Map<String, Value> {
    let change = strip(change);
    let task = strip(task);
    let blob = what_if_words(change, task);
    let has = |k: &str| blob.contains(k);
    let focus = if findings.is_empty() { None } else { resolve_finding(&enrich_findings_with_ids(findings), "") };
    let (effect, reason, confidence) = if PIN_RE.is_match(&blob) || CORE_WORD_RE.is_match(&blob) {
        (
            "↓ migrations / cache miss risk",
            "Affinity reduces cross-core bounce when thrashing dominates",
            "Medium",
        )
    } else if has("priorit") {
        (
            "↓ blocking wait for higher-priority waiter (risk: starve lower)",
            "Priority changes alter preemption and inherit geometry",
            "Medium",
        )
    } else if LOCK_RE.is_match(&blob) {
        ("↓ blocking Max / response", "Shorter hold times cut waiters' off-CPU gaps", "Medium")
    } else if has("migrat") {
        ("↓ migration rate; ≈ WCET if CPU-bound", "Migration cost is overhead, not always payload", "Medium")
    } else {
        ("≈", "Insufficient correlated evidence for a directional estimate", "Low")
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!("What-if estimate (not measured)")),
        ("disclaimer", json!(SIM_DISCLAIMER)),
        ("change", json!(change)),
        ("task", json!(task)),
        ("estimated_effect", json!(effect)),
        ("reason", json!(reason)),
        ("confidence", json!(confidence)),
        ("evidence_quality", json!("Possible explanation")),
        ("related_finding", focus.as_ref().map(|f| raw(f, "id")).unwrap_or(Value::Null)),
        ("baseline_metrics", json!({})),
        (
            "suggested_tools",
            json!([
                {"name": "optimize", "arguments": {}, "reason": "Evidence-backed mitigations"},
                {"name": "correlate_events", "arguments": task_args(task), "reason": "Verify correlated window"},
            ]),
        ),
    ])
}

/// `simulate_what_if(change=, task=, slices=, migrations=, blocking_gaps=,
/// core_utils=, findings=)`: heuristic replay of a change against the
/// measured slices. `task` is a JSON value because an experiment candidate
/// can carry a finding's raw `task`.
fn simulate_what_if(change: &str, task: &Value, sim: &SimInputs, findings: &[Value]) -> Map<String, Value> {
    let task_text = if truthy(task) { pystr(task) } else { String::new() };
    let mut action = parse_what_if_change(change, &task_text);
    // `action.get("task") or task`
    let task = if action.task.is_empty() { task_text } else { action.task.clone() };

    let base_mig = sim.migrations.len() as i64;
    let mut base_block = 0.0f64;
    for gap in &sim.gaps {
        let v = match gap.get("gap").filter(|x| !x.is_null()) {
            Some(x) => py_float(x),
            None => match gap.get("duration").filter(|x| truthy(x)) {
                Some(x) => py_float(x),
                None => Some(0.0),
            },
        };
        if let Some(v) = v {
            base_block += v;
        }
    }
    let util_map = core_util_map(&sim.core_utils);
    let base_pcts: Vec<f64> = if util_map.is_empty() { vec![0.0] } else { util_map.values().copied().collect() };
    let base_lb = load_balance_score_from_pcts(&base_pcts);
    let mut task_ns = 0.0f64;
    for sl in &sim.slices {
        if let Some(d) = slice_duration(sl) {
            task_ns += d;
        }
    }

    let mut sim_mig = base_mig;
    let mut sim_block = base_block;
    let mut sim_util = util_map.clone();
    let mut notes: Vec<String> = Vec::new();
    let confidence;
    match action.kind {
        "pin" => {
            if let Some(core) = action.core.flatten().filter(|c| !util_map.is_empty() && !util_map.contains_key(c)) {
                let mut cores: Vec<i64> = util_map.keys().copied().collect();
                cores.sort_unstable();
                let cores: Vec<String> = cores.iter().map(i64::to_string).collect();
                return dict(vec![
                    ("ok", json!(false)),
                    ("message", json!(format!("No core {core} in this trace (cores: {})", cores.join(", ")))),
                    ("change", json!(change)),
                    ("task", json!(task)),
                ]);
            }
            let core = action
                .core
                .flatten()
                .or_else(|| dominant_core_from_slices(&sim.slices))
                .or_else(|| quietest_core(&sim.core_utils));
            action.core = Some(core);
            let Some(core) = core else {
                return estimate_what_if(change, &task, findings);
            };
            sim_mig = 0;
            let mut by_core_ns: IndexMap<i64, f64> = IndexMap::new();
            for sl in &sim.slices {
                let Some(c) = first_int(&sv(sl, "core")) else { continue };
                if let Some(d) = slice_duration(sl) {
                    *by_core_ns.entry(c).or_insert(0.0) += d;
                }
            }
            if task_ns > 0.0 && !sim_util.is_empty() {
                let summed = py_sum(sim_util.values().copied());
                let total_util = if summed != 0.0 { summed } else { 1.0 };
                let task_util_est = py_min(total_util, py_max(1.0, total_util * 0.05));
                for (c, ns) in &by_core_ns {
                    let share = task_util_est * (ns / task_ns);
                    if let Some(u) = sim_util.get_mut(c) {
                        *u = py_max(0.0, *u - share);
                    }
                }
                *sim_util.entry(core).or_insert(0.0) += task_util_est;
            }
            notes.push(format!(
                "Pinned {} → Core_{core}; migrations set to 0",
                if task.is_empty() { "task" } else { &task }
            ));
            confidence = if !sim.slices.is_empty() || !sim.migrations.is_empty() { "Medium" } else { "Low" };
        }
        "reduce_contention" => {
            let factor = action.factor.filter(|f| *f != 0.0).unwrap_or(0.5);
            sim_block = base_block * (1.0 - factor);
            notes.push(format!(
                "Scaled blocking by ×{} (contention −{}%)",
                fixed(1.0 - factor, 2),
                fixed(factor * 100.0, 0)
            ));
            confidence = if sim.gaps.is_empty() { "Low" } else { "Medium" };
        }
        "priority" => {
            if action.direction == Some("up") {
                sim_block = base_block * 0.75;
                notes.push("Raised priority: estimated −25% blocking wait (risk: starve lower)".into());
            } else {
                sim_block = base_block * 1.15;
                notes.push("Lowered priority: estimated +15% blocking wait".into());
            }
            confidence = "Low";
        }
        "reduce_migration" => {
            let factor = action.factor.filter(|f| *f != 0.0).unwrap_or(0.5);
            sim_mig = py_round(base_mig as f64 * (1.0 - factor));
            notes.push(format!("Migration count scaled by ×{}", fixed(1.0 - factor, 2)));
            confidence = if sim.migrations.is_empty() { "Low" } else { "Medium" };
        }
        _ => {
            let mut fallback = estimate_what_if(change, &task, findings);
            fallback.insert("simulator".into(), json!("none"));
            fallback.insert(
                "disclaimer".into(),
                json!(
                    "Heuristic estimate only — no slice replay \
                     (phrase change as pin/affinity/priority/mutex to run simulator)"
                ),
            );
            return fallback;
        }
    }

    let sim_pcts: Vec<f64> = if sim_util.is_empty() { base_pcts.clone() } else { sim_util.values().copied().collect() };
    let sim_lb = load_balance_score_from_pcts(&sim_pcts);
    let d_mig = sim_mig - base_mig;
    let d_block = sim_block - base_block;
    let d_lb = sim_lb - base_lb;
    let cost = |mig: i64, block: f64, lb: f64| 1.0 * mig as f64 + 0.000001 * block + 0.5 * py_max(0.0, 100.0 - lb);
    let cost_base = cost(base_mig, base_block, base_lb);
    let cost_sim = cost(sim_mig, sim_block, sim_lb);
    dict(vec![
        ("ok", json!(true)),
        ("message", json!("What-if heuristic simulation")),
        ("disclaimer", json!(REPLAY_DISCLAIMER)),
        ("simulator", json!("slice_replay_v1")),
        ("change", json!(change)),
        ("task", json!(task)),
        ("action", action.to_value()),
        (
            "baseline",
            Value::Object(dict(vec![
                ("migrations", json!(base_mig)),
                ("blocking_ns", json!(base_block)),
                ("load_balance_score", json!(round_to(base_lb, 2))),
                ("slices", json!(sim.slices.len())),
            ])),
        ),
        (
            "simulated",
            Value::Object(dict(vec![
                ("migrations", json!(sim_mig)),
                ("blocking_ns", json!(sim_block)),
                ("load_balance_score", json!(round_to(sim_lb, 2))),
            ])),
        ),
        (
            "deltas",
            Value::Object(dict(vec![
                ("migrations", json!(d_mig)),
                ("blocking_ns", json!(d_block)),
                ("load_balance_score", json!(round_to(d_lb, 2))),
                ("cost", json!(round_to(cost_sim - cost_base, 3))),
            ])),
        ),
        ("cost", json!({"baseline": round_to(cost_base, 3), "simulated": round_to(cost_sim, 3)})),
        ("notes", json!(notes)),
        ("confidence", json!(confidence)),
        (
            "evidence_quality",
            json!(if confidence == "Medium" { "Strong correlation" } else { "Possible explanation" }),
        ),
        ("estimated_effect", json!(format!("Δmig={d_mig:+}, Δblock_ns={d_block:+.0}, ΔLB={d_lb:+.1}"))),
        (
            "suggested_tools",
            json!([
                {"name": "optimize_experiment", "arguments": task_args(&task),
                 "reason": "Try ranked automatic experiments"},
                {"name": "correlate_events", "arguments": task_args(&task), "reason": "Verify on timeline"},
            ]),
        ),
    ])
}

/// `what_if_estimate(change, task=, findings=, slices=, …)` before the wrap:
/// the slice replay when any metric was gathered, else the keyword estimate.
fn what_if_estimate(change: &str, task: &str, findings: &[Value], sim: &SimInputs) -> Map<String, Value> {
    let has_metrics =
        !(sim.slices.is_empty() && sim.migrations.is_empty() && sim.gaps.is_empty() && sim.core_utils.is_empty());
    if has_metrics {
        simulate_what_if(change, &json!(task), sim, findings)
    } else {
        estimate_what_if(change, task, findings)
    }
}

/// The `AI_TOOL_WHAT_IF` branch.
fn what_if(a: &Value, h: &ToolHost) -> Map<String, Value> {
    let mut task = strip(&arg_str(a, "task")).to_string();
    let change = arg_str(a, "change");
    if task.is_empty() {
        task = strip(&parse_what_if_change(&change, "").task).to_string();
    }
    let sim = gather_simulation_inputs(h.trace, &task, h.stats_range, h.findings_text);
    let task = if sim.task.is_empty() { task } else { sim.task.clone() };
    what_if_estimate(&change, &task, h.findings, &sim)
}

// ------------------------------------------------------------ optimize_experiment

/// One candidate of `propose_optimization_experiments`.
#[derive(Clone, Debug, PartialEq)]
struct Candidate {
    change: String,
    /// The task as Python carries it (a finding's raw `task` in the
    /// finding-derived candidates).
    task: Value,
    rationale: String,
}

/// `propose_optimization_experiments(task=, slices=, findings=, core_utils=,
/// limit=)`.
fn propose_optimization_experiments(task: &str, sim: &SimInputs, findings: &[Value], limit: i64) -> Vec<Candidate> {
    let limit = (if limit == 0 { 5 } else { limit }).clamp(1, 12) as usize;
    let mut task = strip(task).to_string();
    if task.is_empty() && !findings.is_empty() {
        for a in anomalies(findings, 3) {
            let t = task_or_guess(&a);
            if truthy(&t) {
                task = pystr(&t);
                break;
            }
        }
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    let dom = dominant_core_from_slices(&sim.slices);
    let quiet = quietest_core(&sim.core_utils);
    let mut add = |change: String, rationale: &str| {
        candidates.push(Candidate { change, task: json!(task), rationale: rationale.to_string() });
    };
    if !task.is_empty() {
        if let Some(d) = dom {
            add(format!("pin {task} to Core_{d}"), "Pin to dominant execution core");
        }
        if let Some(q) = quiet.filter(|q| Some(*q) != dom) {
            add(format!("pin {task} to Core_{q}"), "Pin to quietest core for load balance");
        }
        add(format!("reduce mutex contention 50% for {task}"), "Shorten critical sections / lock hold time");
        add(format!("raise priority of {task}"), "Reduce blocking wait (risk: starvation)");
        add(format!("reduce migrations 50% for {task}"), "Affinity / migration throttle");
    }
    for a in anomalies(findings, 3) {
        let t = or_value(&a, "task", json!(task));
        let blob = lower(&format!("{} {}", get_pystr(&a, "title"), get_pystr(&a, "text")));
        let Some(d) = dom else { continue };
        if truthy(&t) && (blob.contains("thrash") || blob.contains("migrat")) {
            let cand = Candidate {
                change: format!("pin {} to Core_{d}", pystr(&t)),
                task: t,
                rationale: format!("From finding {}", get_pystr(&a, "id")),
            };
            if !candidates.contains(&cand) {
                candidates.push(cand);
            }
        }
    }
    let mut out: Vec<Candidate> = Vec::new();
    for c in candidates {
        if out.iter().any(|o| o.change == c.change) {
            continue;
        }
        out.push(c);
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// `run_optimization_experiments(task=, slices=, …, findings=, limit=)`: a
/// few what-if simulations ranked by cost improvement.
fn run_optimization_experiments(task: &str, sim: &SimInputs, findings: &[Value], limit: i64) -> Map<String, Value> {
    let mut results: Vec<Map<String, Value>> = Vec::new();
    for c in propose_optimization_experiments(task, sim, findings, limit) {
        let cand_task = if truthy(&c.task) { c.task.clone() } else { json!(task) };
        let res = simulate_what_if(&c.change, &cand_task, sim, findings);
        if res.get("ok") != Some(&json!(true)) || res.get("simulator").and_then(Value::as_str) == Some("none") {
            continue;
        }
        let get = |k: &str| res.get(k).cloned().unwrap_or(Value::Null);
        let cost_delta = res.get("deltas").and_then(|d| d.get("cost")).cloned().unwrap_or(Value::Null);
        results.push(dict(vec![
            ("change", json!(c.change)),
            ("task", cand_task),
            ("rationale", json!(c.rationale)),
            ("deltas", get("deltas")),
            ("baseline", get("baseline")),
            ("simulated", get("simulated")),
            ("cost_delta", cost_delta),
            ("confidence", get("confidence")),
            ("notes", get("notes")),
        ]));
    }
    // `(cost_delta is None, cost_delta or 0.0)`, stable.
    let key = |r: &Map<String, Value>| match r.get("cost_delta").and_then(Value::as_f64) {
        Some(c) => (false, c),
        None => (true, 0.0),
    };
    results.sort_by(|x, y| {
        let (kx, ky) = (key(x), key(y));
        kx.0.cmp(&ky.0).then(kx.1.num_cmp(&ky.1))
    });
    for (i, r) in results.iter_mut().enumerate() {
        r.insert("rank".into(), json!(i + 1));
    }
    let best = results.first().cloned();
    let message = match &best {
        Some(b) => format!("{} experiment(s); best={}", results.len(), get_pystr(&Value::Object(b.clone()), "change")),
        None => "No runnable experiments (need task slices / metrics)".to_string(),
    };
    let mut suggested: Vec<Value> = Vec::new();
    if let Some(b) = &best {
        let b = Value::Object(b.clone());
        suggested.push(json!({
            "name": "what_if",
            "arguments": {"change": or_value(&b, "change", json!("")), "task": or_value(&b, "task", json!(task))},
            "reason": "Re-run best experiment detail",
        }));
    }
    suggested.push(json!({"name": "bookmark_finding", "arguments": {}, "reason": "Mark evidence on timeline"}));
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("disclaimer", json!(REPLAY_DISCLAIMER)),
        ("experiments", Value::Array(results.into_iter().map(Value::Object).collect())),
        ("best", best.map(Value::Object).unwrap_or(Value::Null)),
        ("suggested_tools", Value::Array(suggested)),
    ])
}

/// The `AI_TOOL_OPTIMIZE_EXPERIMENT` branch.
fn optimize_experiment(a: &Value, h: &ToolHost) -> Map<String, Value> {
    let mut task = strip(&arg_str(a, "task")).to_string();
    if task.is_empty() {
        for an in anomalies(h.findings, 3) {
            let guessed = guess_task_name(&sv(&an, "text"));
            task = match an.get("task").filter(|t| truthy(t)) {
                Some(t) => strip(&pystr(t)).to_string(),
                None => strip(&guessed).to_string(),
            };
            if !task.is_empty() {
                break;
            }
        }
    }
    let sim = gather_simulation_inputs(h.trace, &task, h.stats_range, h.findings_text);
    let task = if sim.task.is_empty() { task } else { sim.task.clone() };
    run_optimization_experiments(&task, &sim, h.findings, arg_int_or(a, "limit", 5))
}

// ------------------------------------------------------------ baseline_score

const BASELINE_METRIC_KEYS: [&str; 4] = ["wcet_us", "blocking_us", "migrations", "response_us"];

/// `type(x).__name__` for the JSON shapes `int()` / `float()` reject.
fn py_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// Python `int(x)`, with the exception text on failure.
fn py_int_checked(v: &Value) -> Result<i64, String> {
    match v {
        Value::Bool(b) => Ok(*b as i64),
        Value::Number(n) => Ok(n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0).trunc() as i64)),
        Value::String(s) => {
            py_int_str(s).ok_or_else(|| format!("invalid literal for int() with base 10: {}", str_repr(s)))
        }
        other => Err(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            py_type_name(other)
        )),
    }
}

/// Python `float(x)`, with the exception text on failure.
fn py_float_checked(v: &Value) -> Result<f64, String> {
    match v {
        Value::String(s) => py_float_str(s).ok_or_else(|| format!("could not convert string to float: {}", str_repr(s))),
        Value::Bool(_) | Value::Number(_) => Ok(py_float(v).unwrap_or(0.0)),
        other => Err(format!("float() argument must be a string or a real number, not '{}'", py_type_name(other))),
    }
}

/// `score_against_baseline(profile, snapshot)`: per-task / metric z-scores of
/// the snapshot against a running-mean baseline profile (|z| > 2 is flagged).
/// If all baseline samples were equal, a different value has no z-score, but
/// it is flagged.
fn score_against_baseline(profile: &Value, snapshot: &Value) -> Result<Map<String, Value>, String> {
    let z_threshold = 2.0f64;
    let empty = Map::new();
    let tasks_profile = profile.get("tasks").and_then(Value::as_object).unwrap_or(&empty);
    let tasks_in = snapshot.get("tasks").and_then(Value::as_object).unwrap_or(&empty);
    let mut scores: Vec<Value> = Vec::new();
    let mut flagged: Vec<(f64, Value)> = Vec::new();
    let mut constant = false;
    for (task, metrics) in tasks_in {
        if !metrics.is_object() {
            continue;
        }
        let task = strip(task);
        let base_bucket =
            baseline_task_key(task, tasks_profile).and_then(|k| tasks_profile.get(&k)).filter(|b| b.is_object());
        for key in BASELINE_METRIC_KEYS {
            let Some(x) = metrics.get(key).filter(|v| !v.is_null()).and_then(py_float) else { continue };
            let stat = base_bucket.and_then(|b| b.get(key)).filter(|s| s.is_object());
            let (mut n_v, mut mean_v, mut std_v, mut z_v, mut flag) = (json!(0), Value::Null, Value::Null, Value::Null, false);
            let mut z_abs = 0.0f64;
            if let Some(stat) = stat {
                let n = match stat.get("n") {
                    Some(v) => py_int_checked(v)?,
                    None => 0,
                };
                if n >= 2 {
                    let mean = match stat.get("mean") {
                        Some(v) => py_float_checked(v)?,
                        None => 0.0,
                    };
                    let m2 = match stat.get("m2") {
                        Some(v) => py_float_checked(v)?,
                        None => 0.0,
                    };
                    let variance = m2 / (n - 1).max(1) as f64;
                    if variance < 0.0 && variance.is_finite() {
                        // `variance ** 0.5` is a complex number there.
                        return Err("type complex doesn't define __round__ method".into());
                    }
                    // `pow(-0.0, 0.5)` is +0.0 and `pow(-inf, 0.5)` is +inf.
                    let std = if variance == 0.0 {
                        0.0
                    } else if variance == f64::NEG_INFINITY {
                        f64::INFINITY
                    } else {
                        variance.sqrt()
                    };
                    n_v = json!(n);
                    mean_v = json!(round_to(mean, 4));
                    std_v = json!(round_to(std, 4));
                    if std > 1e-9 {
                        let z = (x - mean) / std;
                        z_v = json!(round_to(z, 3));
                        z_abs = round_to(z, 3).abs();
                        flag = z.abs() > z_threshold;
                    } else if (x - mean).abs() <= 1e-9 * py_max(1.0, mean.abs()) {
                        z_v = json!(0.0);
                    } else {
                        z_abs = f64::INFINITY;
                        flag = true;
                        constant = true;
                    }
                }
            }
            let row = Value::Object(dict(vec![
                ("task", json!(task)),
                ("metric", json!(key)),
                ("value", json!(x)),
                ("n", n_v),
                ("mean", mean_v),
                ("std", std_v),
                ("z", z_v),
                ("flag", json!(flag)),
            ]));
            if flag {
                flagged.push((z_abs, row.clone()));
            }
            scores.push(row);
        }
    }
    // Changes from a constant baseline (no z) first, then by |z|; stable.
    flagged.sort_by(|a, b| b.0.num_cmp(&a.0));
    let flagged: Vec<Value> = flagged.into_iter().map(|(_, row)| row).collect();
    let suggested = if flagged.is_empty() {
        json!([])
    } else {
        json!([{"name": "investigate", "arguments": {}, "reason": "Drill into flagged task"}])
    };
    Ok(dict(vec![
        ("ok", json!(true)),
        (
            "message",
            json!(format!(
                "{} metric score(s); {} flagged (|z|>{}{})",
                scores.len(),
                flagged.len(),
                g(z_threshold),
                if constant { ", or changed from a constant baseline" } else { "" }
            )),
        ),
        ("scores", Value::Array(scores)),
        ("flagged", Value::Array(flagged)),
        ("z_threshold", json!(z_threshold)),
        ("has_baseline", json!(!tasks_profile.is_empty())),
        ("suggested_tools", suggested),
    ]))
}

/// `baseline_score_finding(snapshot, profile=, task=)` before the wrap: with
/// a task, only its entry of the snapshot is scored.
fn baseline_score(snapshot: &Value, profile: &Value, task: &str) -> Result<Map<String, Value>, String> {
    let task = strip(task);
    if task.is_empty() {
        return score_against_baseline(profile, snapshot);
    }
    let empty = Map::new();
    let tasks = snapshot.get("tasks").and_then(Value::as_object).unwrap_or(&empty);
    // The model may give an id, a bare name or "[core/id]name".
    let key = if tasks.contains_key(task) {
        Some(task.to_string())
    } else {
        let names: Vec<String> = tasks.keys().cloned().collect();
        resolve_task_key(task, &names).or_else(|| resolve_task_key(&task_display_name(task), &names))
    };
    let only: Map<String, Value> =
        tasks.iter().filter(|(k, _)| Some(*k) == key.as_ref()).map(|(k, v)| (k.clone(), v.clone())).collect();
    score_against_baseline(profile, &json!({"tasks": only}))
}

/// "Score vs baseline" of Trace Compare (`_score_baseline`): how `trace`
/// does against the stored profile.
pub fn baseline_score_message(trace: &BtfTrace, findings: &[Value], profile: &str) -> Result<String, String> {
    let snapshot = current_task_metrics_snapshot(trace, findings, "");
    score_against_baseline(&parse_baseline_profile(profile), &snapshot).map(|r| sv(&Value::Object(r), "message"))
}

/// `MainWindow._ai_current_task_metrics_snapshot(task_filter, trace=trace)`:
/// `{"tasks": {label: {wcet_us?, blocking_us?, migrations?}}}` for the named
/// task, or for the (at most 12) tasks the findings' anomalies name.
/// `findings` are the current Statistics panel's, whichever trace is read.
pub(crate) fn current_task_metrics_snapshot(trace: &BtfTrace, findings: &[Value], task_filter: &str) -> Value {
    let task_filter = strip(task_filter);
    let names: Vec<String> = if task_filter.is_empty() {
        let mut names: Vec<String> = Vec::new();
        for row in budget_task_rows_from_findings(findings) {
            let t = strip(&sv(&row, "task")).to_string();
            if !t.is_empty() && !names.contains(&t) {
                names.push(t);
            }
        }
        names
    } else {
        vec![task_filter.to_string()]
    };
    let data_of = |metric: &str, t: &str| {
        let res = query_raw_metric(trace, t, metric, None, None, "");
        res.get("ok").map(truthy).unwrap_or(false).then(|| res.get("data").cloned().unwrap_or(Value::Null))
    };
    let number = |d: &Value, key: &str| d.get(key).filter(|v| !v.is_null()).and_then(py_float);
    // query_raw_metric gives durations in the unit of the trace.
    let us_per_unit = to_ns(1.0, &trace.time_scale) / 1000.0;
    let mut tasks = Map::new();
    for t in names.iter().take(12) {
        let mut metrics = Map::new();
        let mut label = t.clone();
        if let Some(d) = data_of("execution", t) {
            if let Some(max) = number(&d, "max") {
                metrics.insert("wcet_us".into(), json!(max * us_per_unit));
            }
            let named = sv(&d, "task");
            label = task_display_name(if named.is_empty() { t } else { &named });
        }
        if let Some(max) = data_of("blocking", t).and_then(|d| number(&d, "max")) {
            metrics.insert("blocking_us".into(), json!(max * us_per_unit));
        }
        if let Some(count) = data_of("migrations", t).and_then(|d| number(&d, "count")) {
            metrics.insert("migrations".into(), json!(count));
        }
        if !metrics.is_empty() {
            tasks.insert(label, Value::Object(metrics));
        }
    }
    json!({"tasks": tasks})
}

/// `MainWindow._ai_load_baseline_profile()`: the `[ai] baseline_profile`
/// JSON object, `{}` when unset or not an object.
fn load_baseline_profile(h: &ToolHost) -> Value {
    parse_baseline_profile(&h.settings.get("baseline_profile"))
}

/// `json.loads(raw)`, kept when it is an object. Python reads the integer
/// literal `-0` as `0`, serde_json as the float `-0.0`, so that literal is
/// rewritten first (only in text serde_json has already accepted). A profile
/// of an older version loses its durations ([`upgrade_baseline_profile`]).
fn parse_baseline_profile(raw: &str) -> Value {
    match serde_json::from_str::<Value>(raw) {
        Ok(v) if v.is_object() => {
            upgrade_baseline_profile(&if raw.contains("-0") {
                serde_json::from_str::<Value>(&unsigned_integer_zeros(raw)).unwrap_or(v)
            } else {
                v
            })
        }
        _ => json!({}),
    }
}

/// Valid JSON text with every integer token `-0` written `0` (`-0.0` and
/// `-0e1` are floats in Python too and stay).
fn unsigned_integer_zeros(raw: &str) -> String {
    let cs: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in cs.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == '-' && cs.get(i + 1) == Some(&'0') && !matches!(cs.get(i + 2), Some('.' | 'e' | 'E')) {
            continue;
        }
        out.push(c);
    }
    out
}

// ------------------------------------------------------------ recommend_experiments

/// One experiment of `recommend_validation_experiments`: title, kind, steps
/// and rationale.
type Experiment = (String, &'static str, Vec<String>, &'static str);

/// The experiments one finding suggests (`tname` is its task or "the hot
/// task"), by the first keyword family its text matches.
fn experiments_for(blob: &str, title: &str, tname: &str) -> Vec<Experiment> {
    let has = |k: &str| blob.contains(k);
    let own = |steps: &[&str]| steps.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if has("thrash") || has("migrat") || has("bounc") {
        vec![
            (
                format!("Simulate pinning {tname} to its dominant core"),
                "simulation",
                vec![format!("what_if(change='pin {tname} to Core_N')"), "Compare migrations / load-balance deltas".into()],
                "Migration/thrash finding suggests core affinity fixes the bounce",
            ),
            (
                format!("Pin {tname} in firmware (vTaskCoreAffinitySet)"),
                "firmware",
                vec![
                    format!("Call vTaskCoreAffinitySet({tname}, mask) at startup / after creation"),
                    "Re-run the same workload and re-capture a trace".into(),
                ],
                "Confirms the simulated affinity fix on real hardware",
            ),
            (
                format!("Measure migration rate for {tname} before/after the affinity fix"),
                "measurement",
                own(&[
                    "Capture baseline trace",
                    "Apply the affinity fix",
                    "Capture candidate trace",
                    "Run compare_performance A vs B",
                ]),
                "Directly measures whether thrashing is resolved",
            ),
        ]
    } else if has("block") || has("mutex") || has("inversion") || has("inherit") {
        vec![
            (
                format!("Simulate reduced lock contention for {tname}"),
                "simulation",
                vec![
                    format!("what_if(change='reduce mutex contention 50% for {tname}')"),
                    "Compare blocking Max / response deltas".into(),
                ],
                "Blocking/mutex finding suggests shortening the critical section",
            ),
            (
                format!("Shorten the critical section for {tname} (firmware)"),
                "firmware",
                own(&[
                    "Reduce work performed while the mutex is held",
                    "Or switch to a priority-inheritance mutex (xSemaphoreCreateMutex, not a binary semaphore)",
                ]),
                "Addresses priority inversion / long hold times at the source",
            ),
            (
                format!("Measure blocking Max for {tname} before/after the fix"),
                "measurement",
                vec![
                    "Capture baseline trace".into(),
                    "Apply the fix".into(),
                    "Capture candidate trace".into(),
                    format!("query_raw_metric(task={tname}, metric=blocking) on both"),
                ],
                "Confirms blocking wait actually dropped",
            ),
        ]
    } else if has("wcet") || has("spike") || has("execution") || has("cpu") {
        vec![
            (
                format!("Profile execution slices for {tname}"),
                "measurement",
                vec![
                    format!("query_raw_metric(task={tname}, metric=execution)"),
                    "Jump to the Max slice and inspect surrounding events".into(),
                ],
                "WCET/CPU spike finding needs a profiling pass before code changes",
            ),
            (
                format!("Trim or split the long slice on {tname} (firmware)"),
                "firmware",
                own(&[
                    "Break the long critical section / loop into smaller chunks",
                    "Re-measure Max execution after the change",
                ]),
                "Directly reduces WCET at the source",
            ),
        ]
    } else if has("load") || has("balance") {
        vec![
            (
                "Simulate rebalanced task placement".to_string(),
                "simulation",
                own(&["optimize_experiment() to rank candidate placements", "Compare Load Balance Score deltas"]),
                "Load-balance finding suggests a placement change",
            ),
            (
                "Measure Load Balance Score before/after static affinity".to_string(),
                "measurement",
                own(&[
                    "Capture baseline trace",
                    "Apply static core assignment",
                    "Capture candidate trace",
                    "Run analyze_traces or compare_performance",
                ]),
                "Confirms the placement change improves balance",
            ),
        ]
    } else if has("deadline") || has("budget") {
        vec![(
            format!("Re-check budget compliance for {tname} after a fix"),
            "measurement",
            own(&["check_budget() with the configured WCET/response/deadline budgets"]),
            "Deadline/budget finding needs a direct budget re-check",
        )]
    } else {
        vec![(
            format!("Investigate {} further", if title.is_empty() { "this finding" } else { title }),
            "measurement",
            own(&["investigate(finding_id) for a root-cause chain", "correlate_events for supporting evidence"]),
            "No specialised heuristic match — needs more evidence first",
        )]
    }
}

/// `recommend_validation_experiments(findings, finding_id=, task=, limit=)`.
fn recommend_validation_experiments(findings: &[Value], finding_id: &str, task: &str, limit: i64) -> Map<String, Value> {
    let limit = (if limit == 0 { 5 } else { limit }).clamp(1, 20);
    let items = enrich_findings_with_ids(findings);
    let mut focus = if finding_id.is_empty() { None } else { resolve_finding(&items, finding_id) };
    if focus.is_none() && !task.is_empty() {
        let want = lower(strip(task));
        focus = items
            .iter()
            .find(|f| {
                let t = task_or_guess(f);
                truthy(&t) && lower(&pystr(&t)) == want
            })
            .cloned();
    }
    let pool: Vec<Value> = match focus {
        Some(f) => vec![f],
        None if items.is_empty() => Vec::new(),
        None => anomalies(&items, limit.max(3)),
    };
    let mut experiments: Vec<Value> = Vec::new();
    let mut seen_titles: Vec<String> = Vec::new();
    for f in &pool {
        if experiments.len() as i64 >= limit {
            break;
        }
        let title = sv(f, "title");
        let text = sv(f, "text");
        let blob = lower(&format!("{title} {text}"));
        let t = match f.get("task").filter(|t| truthy(t)) {
            Some(t) => pystr(t),
            None => {
                let guessed = guess_task_name(&text);
                if guessed.is_empty() { task.to_string() } else { guessed }
            }
        };
        let t = strip(&t);
        let tname = if t.is_empty() { "the hot task" } else { t };
        for (exp_title, kind, steps, rationale) in experiments_for(&blob, &title, tname) {
            if seen_titles.contains(&exp_title) {
                continue;
            }
            seen_titles.push(exp_title.clone());
            experiments.push(Value::Object(dict(vec![
                ("title", json!(exp_title)),
                ("kind", json!(kind)),
                ("steps", json!(steps)),
                ("rationale", json!(rationale)),
                ("evidence_finding", raw(f, "id")),
            ])));
        }
    }
    experiments.truncate(limit as usize);
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} validation experiment(s) suggested", experiments.len()))),
        ("experiments", Value::Array(experiments)),
        (
            "disclaimer",
            json!(
                "Simulation / estimate — not measured RTOS behavior; firmware steps \
                 are suggestions to implement and re-trace, not applied automatically"
            ),
        ),
    ])
}

// ------------------------------------------------------------ find_related_findings

const STOPWORDS: [&str; 28] = [
    "the", "a", "an", "and", "or", "of", "to", "in", "on", "for", "with", "is", "are", "this", "that", "at", "by",
    "from", "into", "than", "was", "were", "has", "have", "had", "its", "it's", "task",
];

/// `_RELATED_METRIC_KEYWORDS[metric]`, sorted.
fn related_metric_keywords(metric: &str) -> &'static [&'static str] {
    match metric {
        "priority_inheritance" => &["boost", "inherit", "inversion", "l/m/h", "mutex", "priority"],
        "execution" => &["cpu", "execution", "slice", "spike", "wcet"],
        "migrations" => &["bounc", "core", "migrat", "thrash"],
        "blocking" => &["block", "dispatch", "latency", "wait"],
        "sync" => &["lock", "mutex", "semaphore", "sync"],
        _ => &[],
    }
}

static KEYWORD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z][a-z0-9_]{3,}").unwrap());

/// `sorted(_finding_keywords(f))`: the distinct words of title + text.
fn finding_keywords(f: &Value) -> Vec<String> {
    let blob = lower(&format!("{} {}", sv(f, "title"), sv(f, "text")));
    let mut out: Vec<String> = KEYWORD_RE
        .find_iter(&blob)
        .map(|m| m.as_str().to_string())
        .filter(|t| !STOPWORDS.contains(&t.as_str()) && t != "tasks")
        .collect();
    out.sort();
    out.dedup();
    out
}

/// `_finding_evidence_times(f)`.
fn finding_evidence_times(f: &Value) -> Vec<f64> {
    match f.get("evidence") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|ev| ev.is_object())
            .filter_map(|ev| ev.get("time").filter(|t| !t.is_null()).and_then(py_float))
            .collect(),
        _ => Vec::new(),
    }
}

/// `_SEV_RANK.get(str(f.get("severity") or "info").lower(), 3)`.
fn severity_rank(f: &Value) -> i64 {
    let sev = match f.get("severity").filter(|s| truthy(s)) {
        Some(s) => lower(&pystr(s)),
        None => "info".to_string(),
    };
    match sev.as_str() {
        "error" => 0,
        "warning" => 1,
        "info" => 2,
        _ => 3,
    }
}

/// `find_related_findings(findings, finding_id=, task=, metric=, window=,
/// limit=)`: findings related by shared task, keyword, evidence time or
/// severity adjacency.
fn find_related_findings(
    findings: &[Value],
    finding_id: &str,
    task: &str,
    metric: &str,
    window: Option<f64>,
    limit: i64,
) -> Map<String, Value> {
    let limit = (if limit == 0 { 10 } else { limit }).clamp(1, 40) as usize;
    let items = enrich_findings_with_ids(findings);
    if items.is_empty() {
        return dict(vec![
            ("ok", json!(false)),
            ("message", json!("No Analysis Findings in scope")),
            ("focus", Value::Null),
            ("related", json!([])),
            ("count", json!(0)),
        ]);
    }
    let focus = if finding_id.is_empty() { None } else { resolve_finding(&items, finding_id) };
    let task = strip(task);
    let keywords = related_metric_keywords(&lower(strip(metric)));
    let task_of = |f: &Value| strip(&pystr(&task_or_guess(f))).to_string();
    let (focus_task, focus_keywords, focus_times) = match &focus {
        Some(f) => (task_of(f), finding_keywords(f), finding_evidence_times(f)),
        None => (String::new(), Vec::new(), Vec::new()),
    };
    let win = window.filter(|w| *w > 0.0);
    let mut scored: Vec<(f64, &Value, Vec<String>)> = Vec::new();
    for f in &items {
        if let Some(fo) = &focus {
            if f.get("id") == fo.get("id") {
                continue;
            }
        }
        let mut reasons: Vec<String> = Vec::new();
        let mut score = 0.0f64;
        let f_task = task_of(f);
        let same_task = !task.is_empty() && !f_task.is_empty() && lower(&f_task) == lower(task);
        if same_task {
            score += 2.0;
            reasons.push(format!("shares task {f_task}"));
        }
        if !focus_task.is_empty() && !f_task.is_empty() && lower(&f_task) == lower(&focus_task) && !same_task {
            score += 2.0;
            reasons.push(format!("shares task {f_task}"));
        }
        if !keywords.is_empty() {
            let blob = lower(&format!("{} {}", get_pystr(f, "title"), get_pystr(f, "text")));
            let hits: Vec<&str> = keywords.iter().copied().filter(|k| blob.contains(k)).collect();
            if !hits.is_empty() {
                score += 1.0 * hits.len() as f64;
                reasons.push(format!("mentions {}", hits.join(", ")));
            }
        }
        if !focus_keywords.is_empty() {
            let own = finding_keywords(f);
            let shared: Vec<&str> = focus_keywords.iter().filter(|k| own.contains(k)).map(String::as_str).collect();
            if !shared.is_empty() {
                score += 0.5 * shared.len() as f64;
                reasons.push(format!("shared keyword(s): {}", shared.join(", ")));
            }
        }
        if let Some(win) = win {
            if !focus_times.is_empty() {
                let f_times = finding_evidence_times(f);
                if focus_times.iter().any(|t| f_times.iter().any(|ft| (t - ft).abs() <= win)) {
                    score += 1.0;
                    reasons.push("within time window".into());
                }
            }
        }
        if let Some(fo) = &focus {
            if reasons.is_empty() && (severity_rank(f) - severity_rank(fo)).abs() <= 1 {
                score += 0.25;
                reasons.push("adjacent severity".into());
            }
        }
        if score > 0.0 {
            scored.push((score, f, reasons));
        }
    }
    scored.sort_by(|a, b| b.0.num_cmp(&a.0));
    let related: Vec<Value> = scored
        .into_iter()
        .take(limit)
        .map(|(score, f, reasons)| {
            Value::Object(dict(vec![
                ("id", raw(f, "id")),
                ("title", raw(f, "title")),
                ("severity", raw(f, "severity")),
                ("task", task_or_guess(f)),
                ("score", json!(round_to(score, 2))),
                ("reasons", json!(reasons)),
            ]))
        })
        .collect();
    let message = match &focus {
        Some(f) => format!("{} related finding(s) for {}", related.len(), get_pystr(f, "id")),
        None => format!("{} related finding(s)", related.len()),
    };
    let focus_v = match &focus {
        Some(f) => Value::Object(dict(vec![("id", raw(f, "id")), ("title", raw(f, "title"))])),
        None => Value::Null,
    };
    let count = related.len();
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("focus", focus_v),
        ("related", Value::Array(related)),
        ("count", json!(count)),
    ])
}

// ------------------------------------------------------------ dispatch

/// The `_ai_dispatch_one` branches of the group.
pub(super) fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    Some(match name {
        "generate_report" => Ok(wrap(generate_structured_report(
            h.findings,
            &arg_str_or(a, "report_type", "performance"),
            &arg_str(a, "finding_id"),
        ))),
        "check_budget" => {
            Ok(wrap(check_budget(&arg_list(a, "tasks"), a.get("budgets"), h.findings, h.trace, h.stats_range)))
        }
        "optimize" => Ok(wrap(build_optimization_advice(h.findings, arg_int_or(a, "limit", 5)))),
        "bookmark_finding" => bookmark_finding(a, h),
        "investigation_replay" => Ok(wrap(investigation_replay(
            h.findings,
            &arg_str(a, "finding_id"),
            &arg_str(a, "conclusion"),
            &arg_str_list(a, "tools_run"),
            &arg_list(a, "evidence_times"),
        ))),
        "what_if" => Ok(wrap(what_if(a, h))),
        "optimize_experiment" => Ok(wrap(optimize_experiment(a, h))),
        "baseline_score" => {
            let task = strip(&arg_str(a, "task")).to_string();
            let profile = match a.get("baseline").filter(|p| p.is_object()) {
                Some(p) => p.clone(),
                None => load_baseline_profile(h),
            };
            let snapshot = match a.get("snapshot").filter(|s| s.is_object()) {
                Some(s) => s.clone(),
                None => current_task_metrics_snapshot(h.trace, h.findings, &task),
            };
            baseline_score(&snapshot, &profile, &task).map(wrap)
        }
        "recommend_experiments" => Ok(wrap(recommend_validation_experiments(
            h.findings,
            &arg_str(a, "finding_id"),
            &arg_str(a, "task"),
            arg_int_or(a, "limit", 5),
        ))),
        "find_related_findings" => Ok(wrap(find_related_findings(
            h.findings,
            &arg_str(a, "finding_id"),
            &arg_str(a, "task"),
            &arg_str(a, "metric"),
            // In ns; the evidence times are in the unit of the trace.
            a.get("window").filter(|w| !w.is_null()).and_then(py_float).map(|ns| from_ns(ns, &h.trace.time_scale)),
            arg_int_or(a, "limit", 10),
        ))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(rows: &str) -> BtfTrace {
        crate::parse_btf_text(&format!("#timeScale us\n{rows}"), &mut |_, _| {}).unwrap()
    }

    /// CS[14] runs 300 µs; Runner[1] runs 100 µs twice with a wait of 300 µs.
    fn small_trace() -> BtfTrace {
        trace(
            "0,Core_0,0,T,CS[14],0,resume,\n300,Core_0,0,T,CS[14],0,preempt,\n\
             300,Core_0,0,T,Runner[1],0,resume,\n400,Core_0,0,T,Runner[1],0,preempt,\n\
             700,Core_0,0,T,Runner[1],0,resume,\n800,Core_0,0,T,Runner[1],0,preempt,\n",
        )
    }

    #[test]
    fn what_if_takes_the_core_and_no_other_number() {
        for (text, core) in [
            ("pin Worker-2 to core 1", Some(1)),
            ("pin X from core 0 to core 1", Some(1)),
            ("pin CS[7] to Core_3", Some(3)),
            ("pin CS[7] on c3", Some(3)),
            ("pin to 2", Some(2)),
            ("bind CS[7] to CPU1", Some(1)),
            ("bind runner[3] c2", Some(2)),
            ("pin CS[7] to core ٣", Some(3)),
            ("pin 9 to preferred core", None),
            ("pin CS[7] and cut its load to 50%", None),
            ("pin CS[7] to 2 cores", None),
            ("pin CS[7] to 1.5", None),
            ("pin x to core12a", None),
            ("stick to scores abc3", None),
        ] {
            let a = parse_what_if_change(text, "");
            assert_eq!((a.kind, a.core), ("pin", Some(core)), "{text}");
        }
        assert_eq!(first_int("Core_10x7"), Some(10));
        assert_eq!(first_int("none"), None);
        assert_eq!(digit_value('٣'), 3);
        assert_eq!(digit_value('९'), 9);
        assert_eq!(digit_value('𝟗'), 9);
    }

    #[test]
    fn builtin_sum_is_compensated() {
        assert_eq!(py_sum([0.1, 0.2, 0.3]), 0.6);
        assert_eq!(0.1 + 0.2 + 0.3, 0.6000000000000001);
        assert_eq!(py_sum([1e16, 1.0, -1e16]), 1.0);
        assert_eq!(py_sum(std::iter::empty()), 0.0);
        assert_eq!(gini_local(&[25.0, 25.0, 25.0, 25.0]), 0.0);
        assert_eq!(gini_local(&[7.0]), 0.0);
        assert_eq!(gini_local(&[0.0, 0.0]), 0.0);
        assert_eq!(load_balance_score_from_pcts(&[0.0, 100.0]), 50.0);
    }

    #[test]
    fn what_if_change_parsing() {
        let a = parse_what_if_change("  Pin CS[7] to Core_2 ", "");
        assert_eq!((a.kind, a.core, a.task.as_str(), a.raw.as_str()), ("pin", Some(Some(2)), "CS[7]", "Pin CS[7] to Core_2"));
        assert_eq!(parse_what_if_change("set affinity of X[1]", "T").core, Some(None));
        assert_eq!(parse_what_if_change("lower the priority of X[1]", "").direction, Some("down"));
        // "group" is not the word "up"; no direction word means "up".
        assert_eq!(parse_what_if_change("regroup priority down", "").direction, Some("down"));
        assert_eq!(parse_what_if_change("change priority", "").direction, Some("up"));
        assert_eq!(parse_what_if_change("cut mutex hold time by 30 %", "").factor, Some(0.3));
        assert_eq!(parse_what_if_change("lock 99.5%", "").factor, Some(0.95));
        assert_eq!(parse_what_if_change("critical 1%", "").factor, Some(0.05));
        assert_eq!(parse_what_if_change("fewer migrations", "").kind, "reduce_migration");
        assert_eq!(parse_what_if_change("make it faster", "").kind, "unknown");
        assert_eq!(
            parse_what_if_change("pin A[1]", "B").to_value(),
            json!({"kind": "pin", "task": "B", "raw": "pin A[1]", "core": null})
        );
    }

    #[test]
    fn what_if_does_not_mistake_names_and_parts_of_words() {
        for (text, task, kind, factor) in [
            ("reduce spinlock contention 50% for Net[3]", "", "reduce_contention", Some(0.5)),
            ("reduce spinlock wait 30%", "", "reduce_contention", Some(0.3)),
            ("reduce blocking by 30%", "", "reduce_contention", Some(0.3)),
            ("raise priority of Ping[5]", "", "priority", None),
            ("raise priority of Pin", "Pin[5]", "priority", None),
            ("reduce migrations 50% for Block[4]", "", "reduce_migration", Some(0.5)),
            ("reduce migrations of Lock", "Lock", "reduce_migration", Some(0.5)),
            ("reduce migrations by 80%", "", "reduce_migration", Some(0.8)),
            ("raise the clock speed", "", "unknown", None),
        ] {
            let a = parse_what_if_change(text, task);
            assert_eq!((a.kind, a.factor), (kind, factor), "{text}");
        }
        for text in ["pin Pin[3] to core 1", "pin to core 1"] {
            assert_eq!(parse_what_if_change(text, "Pin[3]").core, Some(Some(1)), "{text}");
        }
    }

    fn two_cores() -> SimInputs {
        SimInputs {
            task: "Ping[5]".into(),
            slices: vec![json!({"start": 0, "stop": 100, "duration": 100, "core": "Core_0"})],
            migrations: (0..4).map(|t| json!({"time": t})).collect(),
            gaps: vec![json!({"gap": 1000})],
            core_utils: vec![("Core_0".into(), 40.0), ("Core_1".into(), 60.0)],
        }
    }

    #[test]
    fn what_if_rejects_a_core_that_the_trace_does_not_have() {
        let run = |change: &str| simulate_what_if(change, &json!(""), &two_cores(), &[]);
        let r = run("pin CS[7] to core 50");
        assert_eq!((&r["ok"], &r["message"]), (&json!(false), &json!("No core 50 in this trace (cores: 0, 1)")));
        assert_eq!(run("pin CS[7] to core 1")["ok"], json!(true));
    }

    #[test]
    fn experiments_for_a_task_named_ping() {
        let r = run_optimization_experiments("Ping[5]", &two_cores(), &[], 5);
        let of = |change: &str| {
            let all = r["experiments"].as_array().unwrap();
            all.iter().find(|e| e["change"] == json!(change)).cloned().unwrap_or_else(|| panic!("{change}"))
        };
        let cut = of("reduce mutex contention 50% for Ping[5]");
        assert_eq!((&cut["simulated"]["blocking_ns"], &cut["deltas"]["load_balance_score"]), (&json!(500.0), &json!(0.0)));
        assert_eq!(of("reduce migrations 50% for Ping[5]")["simulated"]["migrations"], json!(2));
    }

    /// More rows than the 40 that a tool result shows; the trace is in µs.
    #[test]
    fn what_if_baseline_counts_everything_in_ns() {
        let rows: String = (0..200)
            .map(|i| {
                let (at, core) = (i * 1000, i % 2);
                format!("{at},Core_{core},0,T,Runner[1],0,resume,\n{},Core_{core},0,T,Runner[1],0,preempt,\n", at + 100)
            })
            .collect();
        let t = trace(&rows);
        let sim = gather_simulation_inputs(&t, "Runner[1]", None, "");
        let r = what_if_estimate("pin Runner[1] to core 1", &sim.task, &[], &sim);
        assert_eq!((&r["baseline"]["migrations"], &r["baseline"]["slices"]), (&json!(199), &json!(200)));
        assert_eq!(r["baseline"]["blocking_ns"], json!(199.0 * 900.0 * 1000.0));
        // What the model is shown stays short.
        let shown = query_raw_metric(&t, "Runner[1]", "execution", None, None, "");
        assert_eq!(shown["data"]["slices"].as_array().unwrap().len(), 40);
        assert_eq!(shown["data"]["truncated"], json!(true));
    }

    #[test]
    fn budgets_are_checked_against_the_trace() {
        let check = |t: &BtfTrace, tasks: &[Value], budgets: Value| check_budget(tasks, Some(&budgets), &[], t, None);
        let t = small_trace();
        for name in ["CS[14]", "cs[14]", "CS", "14"] {
            let r = check(&t, &[], json!({name: {"wcet_us": 250}}));
            assert_eq!((&r["violations"], &r["tasks"][0]["task"]), (&json!(1), &json!("CS[14]")), "{name}");
        }
        let r = check(&t, &[], json!({"Runner[1]": {"wcet_us": 100, "blocking_us": 299}}));
        let checks: Vec<(&Value, &Value)> =
            r["tasks"][0]["checks"].as_array().unwrap().iter().map(|c| (&c["metric"], &c["status"])).collect();
        assert_eq!(checks, [(&json!("wcet_us"), &json!("pass")), (&json!("blocking_max_us"), &json!("fail"))]);
        // What the model measured itself is kept.
        let r = check(&t, &[json!({"task": "CS[14]", "wcet_us": 7})], json!({"CS[14]": {"wcet_us": 8}}));
        assert_eq!((&r["violations"], r["tasks"].as_array().unwrap().len()), (&json!(0), 1));
        let r = check(&t, &[], json!({"CS[14]": {"response_us": 5}, "Nope": {"wcet_us": 1}}));
        assert_eq!(r["not_measured"], json!(["Nope (no such task)", "CS[14] response_us"]));
        assert!(r["message"].as_str().unwrap().ends_with("; not measured: Nope (no such task), CS[14] response_us"));
        // A budget without a limit is no budget that was kept.
        for bad in [json!(100), json!({"wcet": 100}), json!({"wcet_us": "fast"}), json!({})] {
            let r = check(&t, &[], json!({"CS[14]": bad}));
            assert_eq!((&r["budgets_without_limit"], &r["budgets_applied"]), (&json!(["CS[14]"]), &json!(false)), "{bad}");
            let message = r["message"].as_str().unwrap();
            assert!(message.contains("not checked, no limit given: CS[14] (a budget is an object with wcet_us, "), "{message}");
        }
        let r = check(&t, &[], json!({"CS[14]": {"wcet_us": 250}, "Runner[1]": 100}));
        assert_eq!((&r["budgets_without_limit"], &r["budgets_applied"]), (&json!(["Runner[1]"]), &json!(true)));
        assert_eq!(r["violations"], json!(1));
        assert!(!check(&t, &[], json!({"Runner[1]": {"blocking_us": 299}})).contains_key("budgets_without_limit"));
        let mut ms = small_trace();
        ms.time_scale = "ms".into();
        assert_eq!(check(&ms, &[], json!({"CS[14]": {"wcet_us": 299_000}}))["violations"], json!(1));
    }

    #[test]
    fn bookmark_labels() {
        assert_eq!(format_bookmark_label("root-cause", " held 3 ms "), "🔴 Root cause: held 3 ms");
        assert_eq!(format_bookmark_label("", ""), "🟠 Important evidence");
        assert_eq!(format_bookmark_label("REF", ""), "🟢 Normal reference");
        assert_eq!(format_bookmark_label("related", "x"), "🟡 Correlated event: x");
        let long = format_bookmark_label("evidence", &"é".repeat(400));
        assert_eq!(long.chars().count(), 240);
    }

    #[test]
    fn budgets_of_given_rows() {
        let rows = vec![json!({"task": "CS[7]", "wcet_us": 150, "exec_max_us": "80", "response_us": null})];
        let check = |budgets: Value| check_task_budgets(&rows, budgets.as_object().unwrap());
        let r = check(json!({"CS": {"wcet_us": 100, "exec_us": 80.0}}));
        assert_eq!(r["message"], json!("1 task budget row(s), 1 violation(s)"));
        assert_eq!(
            r["tasks"][0]["checks"],
            json!([
                {"metric": "wcet_us", "label": "WCET", "status": "fail", "detail": "150 / 100 µs (+50.0%)"},
                {"metric": "exec_max_us", "label": "Exec Max", "status": "pass", "detail": "80 / 80 µs"},
            ])
        );
        // An entry that is not an object sets no limit.
        for bad in [json!(5), json!("x"), json!([1]), json!(true)] {
            let r = check(json!({"CS[7]": bad}));
            assert_eq!((&r["violations"], &r["tasks"][0]["checks"][0]["status"]), (&json!(0), &json!("info")), "{bad}");
        }
        let none = check_task_budgets(&[], &Map::new());
        assert_eq!(none["message"], json!("No budget metrics to check"));
        assert_eq!(none["budgets_applied"], json!(false));
    }

    #[test]
    fn baseline_scores_and_their_python_errors() {
        let profile = json!({"tasks": {"A": {"wcet_us": {"n": 5, "mean": 10.0, "m2": 16.0}}}});
        let snap = json!({"tasks": {" A ": {"wcet_us": 20, "migrations": 3}}});
        let r = score_against_baseline(&profile, &snap).unwrap();
        assert_eq!(r["message"], json!("2 metric score(s); 1 flagged (|z|>2)"));
        assert_eq!(
            r["scores"][0],
            json!({"task": "A", "metric": "wcet_us", "value": 20.0, "n": 5, "mean": 10.0, "std": 2.0, "z": 5.0, "flag": true})
        );
        assert_eq!(r["scores"][1]["n"], json!(0));
        assert_eq!(r["flagged"].as_array().unwrap().len(), 1);
        let err = |stat: Value| {
            score_against_baseline(&json!({"tasks": {"A": {"wcet_us": stat}}}), &json!({"tasks": {"A": {"wcet_us": 1}}}))
                .unwrap_err()
        };
        assert_eq!(err(json!({"n": "abc"})), "invalid literal for int() with base 10: 'abc'");
        assert_eq!(
            err(json!({"n": null})),
            "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'"
        );
        assert_eq!(
            err(json!({"n": 3, "mean": [1]})),
            "float() argument must be a string or a real number, not 'list'"
        );
        assert_eq!(err(json!({"n": 3, "m2": "x"})), "could not convert string to float: 'x'");
        assert_eq!(err(json!({"n": 3, "m2": -8})), "type complex doesn't define __round__ method");
        // With a task, only that one is scored.
        let snap = json!({"tasks": {" A ": {"wcet_us": 20}, "B": {"wcet_us": 1, "migrations": 3}}});
        for (task, scores) in [("A", 1), ("a", 1), ("B", 2), ("Z", 0)] {
            let only = baseline_score(&snap, &profile, task).unwrap();
            assert_eq!(only["scores"].as_array().unwrap().len(), scores, "{task}");
            assert_eq!(only["has_baseline"], json!(true));
        }
    }

    /// Equal samples have no spread, so any other value is a change.
    #[test]
    fn a_change_from_a_constant_baseline_is_flagged() {
        let profile = json!({"tasks": {
            "A": {"wcet_us": {"n": 3, "mean": 0.1, "m2": 0.0}, "migrations": {"n": 3, "mean": 3.0, "m2": 0.0}},
            "B": {"wcet_us": {"n": 5, "mean": 10.0, "m2": 16.0}}}});
        let score = |tasks: Value| score_against_baseline(&profile, &json!({"tasks": tasks})).unwrap();
        let same = score(json!({"A": {"wcet_us": 0.1, "migrations": 3}}));
        assert_eq!(same["message"], json!("2 metric score(s); 0 flagged (|z|>2)"));
        assert_eq!((&same["scores"][0]["z"], &same["scores"][1]["z"]), (&json!(0.0), &json!(0.0)));
        let worse = score(json!({"B": {"wcet_us": 90}, "A": {"wcet_us": 0.1, "migrations": 500}}));
        assert_eq!(
            worse["message"],
            json!("3 metric score(s); 2 flagged (|z|>2, or changed from a constant baseline)")
        );
        let flagged = &worse["flagged"];
        assert_eq!((&flagged[0]["metric"], &flagged[0]["z"], &flagged[0]["flag"]), (&json!("migrations"), &Value::Null, &json!(true)));
        assert_eq!(flagged[1]["z"], json!(40.0));
    }

    #[test]
    fn baseline_finds_the_task_by_any_name() {
        let t = trace("0,Core_0,0,T,[0/14]CS,0,resume,\n300,Core_0,0,T,[0/14]CS,0,preempt,\n");
        for name in ["CS[14]", "cs[14]", "14", "[0/14]CS"] {
            let snap = current_task_metrics_snapshot(&t, &[], name);
            assert_eq!(snap["tasks"].as_object().unwrap().keys().collect::<Vec<_>>(), ["CS[14]"], "{name}");
            // A profile stored by an older version has the raw name.
            let old = json!({"tasks": {"[0/14]CS": {"wcet_us": {"n": 2, "mean": 10.0, "m2": 2.0}}}});
            let r = baseline_score(&snap, &old, name).unwrap();
            assert_eq!((r["scores"].as_array().unwrap().len(), r["flagged"].as_array().unwrap().len()), (3, 1), "{name}");
        }
    }

    #[test]
    fn stored_profile_reads_as_python_json() {
        assert_eq!(unsigned_integer_zeros(r#"{"a-0": "x\"-0", "b": [-0, -0.0, -0e1, -0], "c\\": -0}"#),
                   r#"{"a-0": "x\"-0", "b": [0, -0.0, -0e1, 0], "c\\": 0}"#);
        let old = parse_baseline_profile(r#"{"tasks": {"A": {"wcet_us": {"n": 3}, "migrations": {"n": 3}}}}"#);
        assert_eq!(old, json!({"tasks": {"A": {"migrations": {"n": 3}}}, "version": 2}), "durations of an older version");
        let p = parse_baseline_profile(r#" {"version": 2, "tasks": {"A": {"wcet_us": {"n": 3, "mean": -0, "m2": -0.0}}}} "#);
        let stat = &p["tasks"]["A"]["wcet_us"];
        assert_eq!(stat["mean"], json!(0));
        assert!(stat["mean"].is_i64() || stat["mean"].is_u64());
        assert!(stat["m2"].as_f64().unwrap().is_sign_negative());
        for bad in ["", " ", "[1, 2]", "5", "null", "{not json", "{'tasks': {}}", r#"{"a": --0}"#, "\u{feff}{}"] {
            assert_eq!(parse_baseline_profile(bad), json!({}), "{bad:?}");
        }
    }

    #[test]
    fn baseline_durations_are_microseconds_in_every_unit() {
        for (unit, want) in [("ns", 0.3), ("us", 300.0), ("ms", 300_000.0)] {
            let text = format!("#timeScale {unit}\n0,Core_0,0,T,A[1],0,resume,\n300,Core_0,0,T,A[1],0,preempt,\n");
            let trace = crate::parse_btf_text(&text, &mut |_, _| {}).unwrap();
            let snap = current_task_metrics_snapshot(&trace, &[], "A[1]");
            let got = snap["tasks"]["A[1]"]["wcet_us"].as_f64().unwrap();
            assert!((got - want).abs() < 1e-9, "{unit}: {got}");
        }
    }

    #[test]
    fn related_findings_reasons() {
        let f = vec![
            json!({"id": "blocking", "severity": "warning", "title": "Blocking", "text": "CS[7] waits on mutex",
                   "evidence": [{"label": "gap", "time": 1000}]}),
            json!({"id": "thrashing", "severity": "warning", "title": "Thrash", "text": "CS[7] bounces between cores",
                   "evidence": [{"label": "burst", "time": 1500}]}),
            json!({"id": "top_cpu", "severity": "info", "title": "CPU", "text": "Runner[1] dominates"}),
        ];
        let r = find_related_findings(&f, "blocking", "", "migrations", Some(600.0), 10);
        assert_eq!(r["message"], json!("2 related finding(s) for blocking"));
        assert_eq!(
            r["related"][0],
            json!({"id": "thrashing", "title": "Thrash", "severity": "warning", "task": "CS[7]", "score": 6.0,
                   "reasons": ["shares task CS[7]", "mentions bounc, core, thrash", "within time window"]})
        );
        assert_eq!(r["related"][1]["reasons"], json!(["adjacent severity"]));
        assert_eq!(finding_keywords(&f[0]), ["blocking", "mutex", "waits"]);
        assert_eq!(find_related_findings(&[], "", "", "", None, 0)["ok"], json!(false));
    }

    #[test]
    fn replay_and_report_shapes() {
        let f = vec![json!({"id": "thrashing", "severity": "warning", "title": "Excessive core migration",
                            "text": "CS[7] migrated 90 times", "inspect": "Core Migrations (per task)", "task": "CS[7]"})];
        let r = investigation_replay(&f, "", " done ", &["investigate".into(), "what_if".into()], &[json!(5.0), json!(7.5)]);
        assert_eq!(r["finding"], json!({"id": "thrashing", "title": "Excessive core migration", "severity": "warning"}));
        let status: Vec<&str> = r["steps"].as_array().unwrap().iter().map(|s| s["status"].as_str().unwrap()).collect();
        assert_eq!(status, ["done", "done", "active", "pending", "pending", "pending", "done"]);
        assert_eq!(r["conclusion"], json!("done"));
        assert_eq!(r["suggested_tools"][0]["arguments"], json!({"timestamps": [5.0, 7.5]}));
        assert_eq!(investigation_replay(&[], "", "", &[], &[])["finding"], Value::Null);
        let rep = generate_structured_report(&f, "Root-Cause", "");
        assert_eq!(rep["report_type"], json!("root_cause"));
        assert_eq!(rep["message"], json!("Root-cause analysis (1 findings)"));
        let md = rep["markdown"].as_str().unwrap();
        assert!(md.contains("- [Open Core Migrations → CS[7]](btfstats:section/migrations)\n"), "{md}");
        assert!(md.contains("- **Likely affinity / lock bounce**:\n"), "{md}");
        assert_eq!(generate_structured_report(&[], "nope", "")["title"], json!("Performance analysis"));
    }
}
