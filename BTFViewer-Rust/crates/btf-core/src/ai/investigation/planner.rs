//! `ai_planner.suggest_scope`, `ai_causal.challenge_conclusion` and
//! `ai_causal.summarize_investigation_context` (hypotheses=None, as the main
//! window calls them).
use super::py::{clen, obj, py_float, py_split, raw, str_or};
use crate::ai::pyjson::py_str;
use crate::compare::pyfmt::{lower, strip, take_chars};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

/// `_FINDING_TASK_RE`: an item of the viewer's own lists ("…: Tmr Svc[3]
/// (n=5), net-rx[4] (n=2)") is a whole name (group 1), spaces included. In
/// other text a name is one word (group 2). What Python looks at around group
/// 1 is part of the match here. `\s` is widened to Python's, `\w` narrowed to
/// it (letters, numbers and `_`: no combining marks, other connectors or
/// joiners, but every kind of number).
static FINDING_TASK_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"[:;,] ([^\s\x1c-\x1f:;,()\[\]][^:;,()\[\]]{0,31}\[[^\]]+\])(?:[\s\x1c-\x1f]\(|[;,.])",
        r"|([A-Za-z_][\p{L}\p{N}_.-]*[\s\x1c-\x1f]*\[[^\]]+\])",
    ))
    .unwrap()
});
static SPACE_BEFORE_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s\x1c-\x1f]+\[").unwrap());
/// ai_causal `_JUMP_RE` (case-sensitive).
static CAUSAL_JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"jump:([0-9]+(?:\.[0-9]+)?)").unwrap());

pub(crate) const BUCKETS: [(&str, &[&str]); 5] = [
    ("mutex_blocking", &["mutex", "lock", "contention", "block", "wait"]),
    ("preemption", &["preempt", "isr", "interrupt"]),
    ("migration", &["migrat", "affinity", "bounce"]),
    ("execution", &["wcet", "execution", "runtime", "cpu"]),
    ("scheduler", &["tick", "ready", "queue"]),
];

/// `_items(findings)`: dict findings only.
pub(crate) fn items(findings: &[Value]) -> Vec<&Value> {
    findings.iter().filter(|f| f.is_object()).collect()
}

/// ai_causal `_blob` (not lowered); ai_planner's is this, lowered.
pub(crate) fn blob(f: &Value) -> String {
    format!("{} {}", str_or(f, "title", ""), str_or(f, "text", ""))
}

/// `tasks_in_finding_text(text)`: names (`Name[id]`) of the tasks that the
/// text of a finding mentions.
pub(crate) fn tasks_in_finding_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(name) = FINDING_TASK_RE.captures_at(text, pos).and_then(|m| m.get(1).or(m.get(2))) {
        out.push(SPACE_BEFORE_ID_RE.replace_all(name.as_str(), "[").into_owned());
        // Not the end of the match: the "," after a name also starts the next item.
        pos = name.end();
    }
    out
}

/// `_task_of(finding)`.
pub(crate) fn task_of(f: &Value) -> String {
    let t = strip(&str_or(f, "task", "")).to_string();
    if !t.is_empty() {
        return t;
    }
    let src = {
        let x = str_or(f, "text", "");
        if !x.is_empty() { x } else { str_or(f, "title", "") }
    };
    tasks_in_finding_text(&src).into_iter().next().unwrap_or_default()
}

fn finish(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    match obj(pairs) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

/// `suggest_scope(question, findings, cursor_lo=, cursor_hi=)`.
pub fn suggest_scope(question: &str, findings: &[Value], cursor_lo: Option<i64>, cursor_hi: Option<i64>) -> Map<String, Value> {
    let items = items(findings);
    let q = strip(question);
    let empty = json!({});
    let mut focus: &Value = items.first().copied().unwrap_or(&empty);
    let qlow = lower(q);
    // The finding about a task that the question names, else one that mentions
    // such a task. The longest name wins: "LP[1]" is also a part of "HLP[1]".
    let mut named = String::new();
    let names_of: [fn(&Value) -> Vec<String>; 2] = [|f| vec![task_of(f)], |f| tasks_in_finding_text(&blob(f))];
    for names in names_of {
        for f in &items {
            for name in names(f) {
                if clen(&name) > clen(&named) && qlow.contains(&lower(&name)) {
                    named = name;
                    focus = f;
                }
            }
        }
        if !named.is_empty() {
            break;
        }
    }
    if named.is_empty() {
        let words: Vec<&str> = py_split(&qlow)
            .into_iter()
            .map(|w| w.trim_matches(|c| "?!.,;:()\"'".contains(c)))
            .filter(|w| clen(w) > 3 && !QUESTION_WORDS.contains(w))
            .collect();
        let hit = items.iter().find(|f| {
            let b = lower(&blob(f));
            words.iter().any(|w| b.contains(w))
        });
        focus = hit.copied().unwrap_or(focus);
    }
    let task = if named.is_empty() { task_of(focus) } else { named };
    let mut related: Vec<String> = Vec::new();
    for f in &items {
        let t = task_of(f);
        if !t.is_empty() && t != task && !related.contains(&t) {
            related.push(t);
        }
        if related.len() >= 3 {
            break;
        }
    }
    let mut times: Vec<f64> = Vec::new();
    if let Some(Value::Array(evs)) = focus.get("evidence") {
        for ev in evs {
            if ev.is_object() {
                if let Some(t) = ev.get("time").filter(|t| !t.is_null()) {
                    if let Some(x) = py_float(t) {
                        times.push(x);
                    }
                }
            }
        }
    }
    let fmin = |v: &[f64]| v.iter().copied().fold(None, |m: Option<f64>, x| Some(match m { Some(a) if a <= x => a, _ => x }));
    let fmax = |v: &[f64]| v.iter().copied().fold(None, |m: Option<f64>, x| Some(match m { Some(a) if a >= x => a, _ => x }));
    let (lo, hi): (Value, Value) = match (cursor_lo, cursor_hi) {
        (Some(a), Some(b)) => (json!(a.min(b)), json!(a.max(b))),
        _ if times.len() >= 2 => (json!(fmin(&times).unwrap()), json!(fmax(&times).unwrap())),
        _ if !times.is_empty() => (json!(times[0]), json!(times[0])),
        _ => (Value::Null, Value::Null),
    };
    let reason = if !task.is_empty() && !times.is_empty() {
        format!("Focus {task}; evidence clustered at {}–{}.", py_str(&lo), py_str(&hi))
    } else if !q.is_empty() {
        format!("Interpreted from: {}", take_chars(q, 120))
    } else {
        "Top finding plus evidence times.".to_string()
    };
    finish(vec![
        ("ok", json!(true)),
        ("message", json!("Recommended investigation scope")),
        ("task", json!(task)),
        ("related_tasks", json!(related)),
        ("time_lo", lo),
        ("time_hi", hi),
        ("finding_id", raw(focus, "id")),
        ("reason", json!(reason)),
        ("apply_scope", json!(true)),
    ])
}

/// ai_planner `_QUESTION_WORDS`: words of a question that say nothing about
/// which finding it means.
const QUESTION_WORDS: [&str; 75] = [
    "about", "after", "also", "analyze", "because", "been", "before", "being",
    "between", "cause", "causes", "check", "could", "does", "during", "explain",
    "find", "from", "happen", "happened", "happening", "happens", "have", "here",
    "into", "issue", "issues", "just", "look", "made", "make", "many", "more",
    "most", "much", "need", "only", "other", "over", "please", "problem",
    "problems", "reason", "same", "should", "show", "some", "such", "take",
    "task", "tasks", "tell", "than", "that", "their", "them", "then", "there",
    "these", "they", "this", "those", "trace", "very", "were", "what", "when",
    "where", "which", "while", "will", "with", "would", "wrong", "your",
];

/// ai_planner `_PATTERN_KEYS`, regular expressions: "block" and "clock" are no
/// lock, "threshold" is no hold, and neither "latency" nor a missed tick is a
/// missed deadline.
pub(crate) const PATTERN_KEYS: [(&str, &[&str]); 9] = [
    ("migration", &["migrat", "thrash", "bounce", "ping-pong"]),
    ("mutex", &["mutex", "(?:^|[^bc])lock", "contention", "sync"]),
    ("blocking", &["block", "wait", "(?:^|[^s])hold"]),
    ("deadline", &["deadline", r"\blate\b"]),
    ("load", &["imbalance", "load", "util"]),
    ("inversion", &["inversion", "inherit", "boost"]),
    ("preemption", &["preempt", "interrupt"]),
    ("wcet", &["wcet", "execution", "runtime"]),
    ("tick", &["tick", "tickless"]),
];

static PATTERN_RES: Lazy<Vec<(&'static str, Regex)>> =
    Lazy::new(|| PATTERN_KEYS.iter().map(|(name, keys)| (*name, Regex::new(&keys.join("|")).unwrap())).collect());

/// `_patterns(text)`: the pattern families whose keywords the text has.
pub(crate) fn patterns(text: &str) -> Vec<&'static str> {
    // The deadline in "deadline-to-handler" is that of the tick timer.
    let blob = lower(text).replace("deadline-to-handler", "");
    PATTERN_RES.iter().filter(|(_, re)| re.is_match(&blob)).map(|p| p.0).collect()
}

/// One incident of [`cluster_findings`].
#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    pub id: String,
    pub root_suspect: String,
    pub patterns: Vec<&'static str>,
    pub findings: Vec<String>,
    pub finding_ids: Vec<String>,
}

/// `cluster_findings(findings)["incidents"]`: findings about the same task,
/// or sharing a pattern with the first finding of the group.
pub fn cluster_findings(findings: &[Value]) -> Vec<Incident> {
    let items = items(findings);
    let pats: Vec<Vec<&'static str>> = items.iter().map(|f| patterns(&blob(f))).collect();
    let tasks: Vec<String> = items.iter().map(|f| task_of(f)).collect();
    let mut used = vec![false; items.len()];
    let mut out: Vec<Incident> = Vec::new();
    for i in 0..items.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut members = vec![items[i]];
        for j in 0..items.len() {
            if used[j] {
                continue;
            }
            if (!tasks[i].is_empty() && tasks[j] == tasks[i]) || pats[i].iter().any(|p| pats[j].contains(p)) {
                members.push(items[j]);
                used[j] = true;
            }
        }
        let mut patterns = pats[i].clone();
        patterns.sort_unstable();
        out.push(Incident {
            id: format!("I{}", out.len() + 1),
            root_suspect: tasks[i].clone(),
            patterns,
            findings: members
                .iter()
                .map(|m| {
                    let t = str_or(m, "title", "");
                    if t.is_empty() { str_or(m, "id", "") } else { t }
                })
                .collect(),
            finding_ids: members.iter().map(|m| str_or(m, "id", "")).collect(),
        });
    }
    out
}

/// `analysis_dashboard(findings, quality_warnings=)["summary"]`.
fn dashboard_summary(findings: &[Value], quality: &[String]) -> String {
    let items = items(findings);
    let incidents = cluster_findings(findings);
    let scoped = suggest_scope("", findings, None, None);
    let sev = |s: &str| items.iter().filter(|f| str_or(f, "severity", "") == s).count();
    let quality: Vec<&str> = quality.iter().map(|q| strip(q)).filter(|q| !q.is_empty()).collect();
    let mut lines = vec![if quality.is_empty() {
        "Trace quality: no integrity warnings.".to_string()
    } else {
        format!("Trace quality: {}", quality[..quality.len().min(3)].join("; "))
    }];
    lines.push(format!("Top issues: {} error, {} warning, {} finding(s).", sev("error"), sev("warning"), items.len()));
    lines.push(format!("{} incident cluster(s) from {} findings", incidents.len(), items.len()));
    for inc in &incidents {
        let root = if inc.root_suspect.is_empty() { "mixed" } else { &inc.root_suspect };
        lines.push(format!(
            "{}: {root} ({} related) — {}",
            inc.id,
            inc.findings.len(),
            inc.findings.first().map(String::as_str).unwrap_or("")
        ));
    }
    if scoped.get("time_lo").is_some_and(|t| !t.is_null()) {
        lines.push(format!("Phase window: {}", scoped["reason"].as_str().unwrap_or("")));
    }
    lines.join("\n")
}

/// `format_analysis_story(findings, quality_warnings=, scope_title=)`.
pub fn format_analysis_story(findings: &[Value], quality: &[String], scope_title: &str) -> String {
    let mut lines = vec![
        format!("Analysis story{}", strip(scope_title)),
        strip(&dashboard_summary(findings, quality)).to_string(),
        String::new(),
    ];
    for (i, f) in items(findings).iter().enumerate() {
        let (title, sev, text) = (str_or(f, "title", "Finding"), str_or(f, "severity", "info"), str_or(f, "text", ""));
        lines.push(format!("{}. [{}] {}", i + 1, strip(&sev), strip(&title)));
        if !strip(&text).is_empty() {
            lines.push(format!("   {}", strip(&text)));
        }
    }
    format!("{}\n", strip(&lines.join("\n")))
}

/// `_bucket_of(text)`.
pub(crate) fn bucket_of(text: &str) -> &'static str {
    let b = lower(text);
    for (name, keys) in BUCKETS {
        if keys.iter().any(|k| b.contains(k)) {
            return name;
        }
    }
    "other"
}

/// `_time_of(finding) is not None`.
fn has_time(f: &Value) -> bool {
    for key in ["time", "ns", "t", "start", "when"] {
        if f.get(key).and_then(py_float).is_some() {
            return true;
        }
    }
    CAUSAL_JUMP_RE.is_match(&blob(f))
}

/// `challenge_conclusion(conclusion, findings=findings)`.
pub fn challenge_conclusion(conclusion: &str, findings: &[Value]) -> Map<String, Value> {
    let items = items(findings);
    let conc = strip(conclusion);
    let leader = if !conc.is_empty() {
        bucket_of(conc)
    } else if let Some(f) = items.first() {
        bucket_of(&blob(f))
    } else {
        "other"
    };
    let mut alts: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = vec![leader];
    for f in &items {
        let b = bucket_of(&blob(f));
        if !seen.contains(&b) {
            seen.push(b);
            alts.push(b.replace('_', " "));
        }
    }
    let mut missing: Vec<&str> = Vec::new();
    if leader.contains("mutex") && !items.iter().any(|f| lower(&blob(f)).contains("preempt")) {
        missing.push("No preemption alternative was measured.");
    }
    if !items.is_empty() && !items.iter().any(|f| has_time(f)) {
        missing.push("No jump:TIME on supporting findings.");
    }
    let why_not: Vec<String> = alts.into_iter().take(4).collect();
    let msg = if why_not.is_empty() {
        format!("No strong alternative to {leader}")
    } else {
        format!("Alternatives to {leader}: {}", why_not.join(", "))
    };
    finish(vec![
        ("ok", json!(true)),
        ("message", json!(msg)),
        ("conclusion", json!(conc)),
        ("leading", json!(leader)),
        ("alternatives", json!(why_not)),
        ("missing_evidence", json!(missing)),
        ("why_not", json!(why_not)),
    ])
}

/// `summarize_investigation_context(findings, tools_run=, conclusion=)`.
pub fn summarize_investigation_context(findings: &[Value], tools_run: &[String], conclusion: &str) -> Map<String, Value> {
    let items = items(findings);
    let titles: Vec<String> = items
        .iter()
        .take(8)
        .map(|f| {
            let t = str_or(f, "title", "");
            if !t.is_empty() { t } else { str_or(f, "id", "") }
        })
        .collect();
    let summary = obj(vec![
        ("findings", json!(titles)),
        ("hypotheses", json!([])),
        ("tools_run", json!(tools_run)),
        ("conclusion", json!(conclusion)),
        ("finding_count", json!(items.len())),
    ]);
    finish(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} findings, 0 hypotheses, {} tools", items.len(), tools_run.len()))),
        ("summary", summary),
    ])
}
