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
//! budget that is not an object, a baseline statistic `int()` / `float()`
//! cannot read, a bookmark time of ±infinity.
use crate::names::NumOrd;
use super::findings::{
    build_root_cause_chain, default_investigation_plan, detect_anomalies, enrich_findings_with_ids,
    guess_task_name, mark_plan_steps_from_tools, resolve_finding,
};
use super::host::{arg_int_or, arg_list, arg_str, arg_str_list, arg_str_or, Effect, ToolHost};
use super::py::{py_float, py_float_str, raw};
use super::wrap;
use crate::ai::evidence::pyv::{get_pystr, py_int_str, pystr, rstrip, s as sv};
use crate::ai::exec_trace::query_raw_metric;
use crate::ai::truthy;
use crate::compare::pyfmt::{fixed, g, lower, py_isspace, str_repr, strip, take_chars};
use crate::stats::common::py_round;
use crate::stats::findings::finding_section;
use crate::stats::overview::core_util_pct_rows;
use crate::stats::triage::round_to;
use crate::BtfTrace;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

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

/// `_CORE_TOKEN_RE.search(blob)` → `int(m.group(1) or m.group(2) or
/// m.group(3))`: `core 1` / `c1` / a bare number, never the id inside a
/// task's `Name[id]`. The pattern needs look-around, so it is matched by
/// hand: `\bcore[_\s-]*(\d+)\b|\bc(\d+)\b|(?<![\[\w])(\d+)\b(?!\])`.
fn core_token(blob: &str) -> Option<i64> {
    let cs: Vec<char> = blob.chars().collect();
    let n = cs.len();
    let word_at = |i: usize| i < n && is_word(cs[i]);
    let digits_end = |i: usize| {
        let mut j = i;
        while j < n && is_digit(cs[j]) {
            j += 1;
        }
        j
    };
    for i in 0..n {
        let prev_word = i > 0 && is_word(cs[i - 1]);
        if !prev_word && cs[i] == 'c' {
            if cs[i..].starts_with(&['c', 'o', 'r', 'e']) {
                let mut j = i + 4;
                while j < n && (cs[j] == '_' || cs[j] == '-' || py_isspace(cs[j])) {
                    j += 1;
                }
                let k = digits_end(j);
                if k > j && !word_at(k) {
                    return Some(digits_int(&cs[j..k]));
                }
            }
            let k = digits_end(i + 1);
            if k > i + 1 && !word_at(k) {
                return Some(digits_int(&cs[i + 1..k]));
            }
        }
        if is_digit(cs[i]) && !prev_word && !(i > 0 && cs[i - 1] == '[') {
            let k = digits_end(i);
            if !word_at(k) && !(k < n && cs[k] == ']') {
                return Some(digits_int(&cs[i..k]));
            }
        }
    }
    None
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

/// `bud.get(key) if key in bud else bud.get(key.replace("_max", ""))` for
/// the budget entry Python found (`None`: the `{}` default). A truthy entry
/// that is not an object raises there.
fn budget_limit<'a>(bud: Option<&'a Value>, key: &str) -> Result<Option<&'a Value>, String> {
    match bud {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(b)) => Ok(match b.get(key) {
            Some(v) => Some(v),
            None => b.get(&key.replace("_max", "")),
        }),
        Some(Value::String(_)) => Err("'str' object has no attribute 'get'".into()),
        Some(Value::Array(_)) => Err("'list' object has no attribute 'get'".into()),
        Some(Value::Bool(_)) => Err("argument of type 'bool' is not a container or iterable".into()),
        Some(Value::Number(n)) => Err(format!(
            "argument of type '{}' is not a container or iterable",
            if n.is_i64() || n.is_u64() { "int" } else { "float" }
        )),
    }
}

/// `check_task_budgets(metrics_by_task, budgets)`.
fn check_task_budgets(metrics_by_task: &[Value], budgets: Option<&Value>) -> Result<Map<String, Value>, String> {
    let empty = Map::new();
    let budgets = match budgets {
        Some(Value::Object(m)) => m,
        _ => &empty,
    };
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
        let base = task.split('[').next().unwrap_or("");
        let bud = budgets.get(&task).filter(|v| truthy(v)).or_else(|| budgets.get(base).filter(|v| truthy(v)));
        let mut checks: Vec<Value> = Vec::new();
        for (key, label) in BUDGET_KEYS {
            let limit = budget_limit(bud, key)?;
            let Some(mval) = item.get(key).filter(|v| !v.is_null()).and_then(py_float) else { continue };
            let mut status = "info";
            let mut detail = format!("{} µs", g(mval));
            if let Some(lim) = limit.filter(|v| !v.is_null()).and_then(py_float).filter(|l| *l > 0.0) {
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
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("tasks", Value::Array(rows)),
        ("violations", json!(violations)),
        ("budgets_applied", json!(!budgets.is_empty())),
    ]))
}

/// `check_budget_finding(tasks, budgets, findings=findings)` before the wrap.
fn check_budget(tasks: &[Value], budgets: Option<&Value>, findings: &[Value]) -> Result<Map<String, Value>, String> {
    if tasks.is_empty() {
        check_task_budgets(&budget_task_rows_from_findings(findings), budgets)
    } else {
        check_task_budgets(tasks, budgets)
    }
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

/// `parse_what_if_change(change, task)`: a natural-language change as a
/// structured action.
fn parse_what_if_change(change: &str, task: &str) -> Action {
    let text = strip(change);
    let blob = lower(text);
    let has = |k: &str| blob.contains(k);
    let mut action = Action {
        kind: "unknown",
        task: strip(task).to_string(),
        raw: text.to_string(),
        core: None,
        direction: None,
        factor: None,
    };
    if has("pin") || has("affin") || has("bind") || has("stick") {
        action.kind = "pin";
        action.core = Some(core_token(&blob));
    } else if has("priorit") {
        action.kind = "priority";
        action.direction = Some(if DIR_UP_RE.is_match(&blob) {
            "up"
        } else if DIR_DOWN_RE.is_match(&blob) {
            "down"
        } else {
            "up"
        });
    } else if has("mutex") || has("lock") || has("contention") || has("critical") {
        action.kind = "reduce_contention";
        action.factor = Some(0.5);
        if let Some(m) = PERCENT_RE.captures(&blob) {
            let ascii: String =
                m[1].chars().map(|c| if c == '.' { c } else { char::from(b'0' + digit_value(c) as u8) }).collect();
            if let Some(pct) = py_float_str(&ascii) {
                action.factor = Some(py_max(0.05, py_min(0.95, pct / 100.0)));
            }
        }
    } else if has("migrat") {
        action.kind = "reduce_migration";
        action.factor = Some(0.5);
    }
    if action.task.is_empty() {
        action.task = guess_task_name(text);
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

/// `gather_simulation_inputs(trace, task, lo=, hi=, findings_text=)`: the
/// task's execution slices, migrations and off-CPU gaps as
/// `query_raw_metric` lists them (40 rows at most each), and the per-core
/// utilisation of the scope.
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
            let res = query_raw_metric(trace, &out.task, metric, lo, hi, findings_text);
            if !res.get("ok").map(truthy).unwrap_or(false) {
                continue;
            }
            let rows = match res["data"].get(key) {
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
                _ => out.gaps = rows,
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
    let blob = lower(&format!("{change} {task}"));
    let has = |k: &str| blob.contains(k);
    let focus = if findings.is_empty() { None } else { resolve_finding(&enrich_findings_with_ids(findings), "") };
    let (effect, reason, confidence) = if has("pin") || has("affin") || has("core") {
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
    } else if has("mutex") || has("lock") || has("contention") {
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
        if task.is_empty() {
            task = guess_task_name(&change);
        }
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
        if res.get("simulator").and_then(Value::as_str) == Some("none") {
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
fn score_against_baseline(profile: &Value, snapshot: &Value) -> Result<Map<String, Value>, String> {
    let z_threshold = 2.0f64;
    let empty = Map::new();
    let tasks_profile = profile.get("tasks").and_then(Value::as_object).unwrap_or(&empty);
    let tasks_in = snapshot.get("tasks").and_then(Value::as_object).unwrap_or(&empty);
    let mut scores: Vec<Value> = Vec::new();
    let mut flagged: Vec<(f64, Value)> = Vec::new();
    for (task, metrics) in tasks_in {
        if !metrics.is_object() {
            continue;
        }
        let task = strip(task);
        let base_bucket = tasks_profile.get(task).filter(|b| b.is_object());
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
                    } else {
                        z_v = json!(0.0);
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
    // `flagged.sort(key=lambda r: -abs(r.get("z") or 0.0))`, stable.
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
                "{} metric score(s); {} flagged (|z|>{})",
                scores.len(),
                flagged.len(),
                g(z_threshold)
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
/// a task, only the snapshot entry whose key is exactly that text is scored.
fn baseline_score(snapshot: &Value, profile: &Value, task: &str) -> Result<Map<String, Value>, String> {
    let task = strip(task);
    if task.is_empty() {
        return score_against_baseline(profile, snapshot);
    }
    let mut only = Map::new();
    if let Some(v) = snapshot.get("tasks").and_then(Value::as_object).and_then(|t| t.get(task)) {
        only.insert(task.to_string(), v.clone());
    }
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
    let mut tasks = Map::new();
    for t in names.iter().take(12) {
        let mut metrics = Map::new();
        let mut label = t.clone();
        if let Some(d) = data_of("execution", t) {
            if let Some(max) = number(&d, "max") {
                metrics.insert("wcet_us".into(), json!(max / 1000.0));
            }
            let named = sv(&d, "task");
            if !named.is_empty() {
                label = named;
            }
        }
        if let Some(max) = data_of("blocking", t).and_then(|d| number(&d, "max")) {
            metrics.insert("blocking_us".into(), json!(max / 1000.0));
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
/// rewritten first (only in text serde_json has already accepted).
fn parse_baseline_profile(raw: &str) -> Value {
    match serde_json::from_str::<Value>(raw) {
        Ok(v) if v.is_object() => {
            if raw.contains("-0") {
                serde_json::from_str::<Value>(&unsigned_integer_zeros(raw)).unwrap_or(v)
            } else {
                v
            }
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
        "check_budget" => check_budget(&arg_list(a, "tasks"), a.get("budgets"), h.findings).map(wrap),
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
            a.get("window").filter(|w| !w.is_null()).and_then(py_float),
            arg_int_or(a, "limit", 10),
        ))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_token_follows_the_python_pattern() {
        assert_eq!(core_token("pin cs[7] to core 1"), Some(1));
        assert_eq!(core_token("pin cs[7] to core_12"), Some(12));
        assert_eq!(core_token("bind runner[3] c2"), Some(2));
        assert_eq!(core_token("pin 5 to preferred core"), Some(5));
        // The id inside Name[id] never counts; nor a number glued to a word.
        assert_eq!(core_token("pin cs[7] to preferred core"), None);
        assert_eq!(core_token("pin task7 somewhere"), None);
        assert_eq!(core_token("pin x to core12a"), None);
        assert_eq!(core_token("reduce mutex contention 50% for spinner[3]"), Some(50));
        // `scores` is not `\bcore`, `abc3` is not `\bc3`.
        assert_eq!(core_token("stick to scores abc3"), None);
        assert_eq!(core_token("pin to core - 3]"), Some(3));
        assert_eq!(core_token("pin to 3]"), None);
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
    fn bookmark_labels() {
        assert_eq!(format_bookmark_label("root-cause", " held 3 ms "), "🔴 Root cause: held 3 ms");
        assert_eq!(format_bookmark_label("", ""), "🟠 Important evidence");
        assert_eq!(format_bookmark_label("REF", ""), "🟢 Normal reference");
        assert_eq!(format_bookmark_label("related", "x"), "🟡 Correlated event: x");
        let long = format_bookmark_label("evidence", &"é".repeat(400));
        assert_eq!(long.chars().count(), 240);
    }

    #[test]
    fn budgets_and_their_python_errors() {
        let rows = vec![json!({"task": "CS[7]", "wcet_us": 150, "exec_max_us": "80", "response_us": null})];
        let r = check_task_budgets(&rows, Some(&json!({"CS": {"wcet_us": 100, "exec_us": 80.0}}))).unwrap();
        assert_eq!(r["message"], json!("1 task budget row(s), 1 violation(s)"));
        assert_eq!(
            r["tasks"][0]["checks"],
            json!([
                {"metric": "wcet_us", "label": "WCET", "status": "fail", "detail": "150 / 100 µs (+50.0%)"},
                {"metric": "exec_max_us", "label": "Exec Max", "status": "pass", "detail": "80 / 80 µs"},
            ])
        );
        let err = |b: Value| check_task_budgets(&rows, Some(&json!({"CS[7]": b}))).unwrap_err();
        assert_eq!(err(json!(5)), "argument of type 'int' is not a container or iterable");
        assert_eq!(err(json!(1.5)), "argument of type 'float' is not a container or iterable");
        assert_eq!(err(json!("x")), "'str' object has no attribute 'get'");
        assert_eq!(err(json!([1])), "'list' object has no attribute 'get'");
        let none = check_task_budgets(&[], None).unwrap();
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
        // With a task, only the snapshot key that is exactly the task is scored.
        let only = baseline_score(&snap, &profile, "A").unwrap();
        assert_eq!(only["message"], json!("0 metric score(s); 0 flagged (|z|>2)"));
        assert_eq!(only["has_baseline"], json!(true));
    }

    #[test]
    fn stored_profile_reads_as_python_json() {
        assert_eq!(unsigned_integer_zeros(r#"{"a-0": "x\"-0", "b": [-0, -0.0, -0e1, -0], "c\\": -0}"#),
                   r#"{"a-0": "x\"-0", "b": [0, -0.0, -0e1, 0], "c\\": 0}"#);
        let p = parse_baseline_profile(r#" {"tasks": {"A": {"wcet_us": {"n": 3, "mean": -0, "m2": -0.0}}}} "#);
        let stat = &p["tasks"]["A"]["wcet_us"];
        assert_eq!(stat["mean"], json!(0));
        assert!(stat["mean"].is_i64() || stat["mean"].is_u64());
        assert!(stat["m2"].as_f64().unwrap().is_sign_negative());
        for bad in ["", " ", "[1, 2]", "5", "null", "{not json", "{'tasks': {}}", r#"{"a": --0}"#, "\u{feff}{}"] {
            assert_eq!(parse_baseline_profile(bad), json!({}), "{bad:?}");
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
