//! `ai_causal.py`: the causal / temporal engines behind the ten tools of the
//! group. Each returns the engine's dict (`ok`, `message`, …) for
//! `_planner_payload` to wrap; `Err` is the text of the exception Python
//! raises on the way (`int(nan)`, an overflowing `** 2`).
//!
//! Trace records (`dependency_trace_context`, `periodicity_trace_context`)
//! come in typed, since only the main window feeds them; findings, tool
//! arguments and the stored memory are JSON as the model or the settings
//! file gave them.
use crate::names::NumOrd;
use super::pytext::{cmp_int, int_str, msg_num, percentile_index, repr_str, square, text, text_or, text_or2};
use crate::ai::investigation::planner::{bucket_of, items, BUCKETS};
use crate::ai::investigation::py::{float_str, int_of_float_str, py_float, py_float_str};
use crate::ai::truthy;
use crate::compare::pyfmt::{lower, strip, take_chars};
use crate::model::StiEvent;
use crate::stats::common::py_fsum;
use crate::stats::triage::round_to;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub(crate) type Dict = Map<String, Value>;

/// `_TASK_RE`; `\w` and `\s` spelled out as Python's `re` reads them for a
/// `str` pattern.
static TASK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"([A-Za-z_][\p{L}\p{N}_.-]*[\s\x1c-\x1f]*\[[^\]]+\])").unwrap());
/// `_JUMP_RE` (case-sensitive).
static JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"jump:([0-9]+(?:\.[0-9]+)?)").unwrap());
/// `_NUM_RE` (`re.I`).
static NUM_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)([-+]?[0-9]*\.?[0-9]+)[\s\x1c-\x1f]*(ms|us|µs|ns|%)?").unwrap());
/// `re.findall(r"[a-z]{4,}", …)`.
static WORD_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z]{4,}").unwrap());

/// `_EDGE_KINDS`.
const EDGE_KINDS: [(&str, &[&str]); 7] = [
    ("blocks", &["block", "wait", "held by"]),
    ("preempts", &["preempt"]),
    ("migrates-to", &["migrat", "affinity"]),
    ("owns", &["mutex", "lock", "owns"]),
    ("wakes", &["wake", "notify", "give"]),
    ("inherits-priority-from", &["inherit", "inversion"]),
    ("depends-on", &["depend", "after", "caused"]),
];

/// `_CAUSAL_EDGE_KINDS`.
const CAUSAL_EDGE_KINDS: [&str; 8] =
    ["blocks", "preempts", "depends-on", "owns", "waits-for", "wakes", "signals", "inherits-priority-from"];

/// `_GRAPH_MAX_NODES`, `_GRAPH_MAX_EDGES`.
const GRAPH_MAX_NODES: usize = 24;
const GRAPH_MAX_EDGES: usize = 40;

const SCHED_KEYS: [&str; 4] = ["preempt", "migrat", "isr", "interrupt"];

fn dict(pairs: Vec<(&str, Value)>) -> Dict {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

// ------------------------------------------------------------- finding readers

/// `_blob(finding)` (not lowered).
pub(crate) fn blob(f: &Value) -> String {
    format!("{} {}", text_or(f, "title", ""), text_or(f, "text", ""))
}

/// `" ".join(_blob(f) for f in items).lower()`.
fn blob_all(items: &[&Value]) -> String {
    lower(&items.iter().map(|f| blob(f)).collect::<Vec<_>>().join(" "))
}

/// `_task_of(finding)`: the `task` field, else the first `Name[id]` of the
/// title and text.
pub(crate) fn task_of(f: &Value) -> String {
    let t = text_or(f, "task", "");
    let t = strip(&t);
    if !t.is_empty() {
        return t.to_string();
    }
    TASK_RE.captures(&blob(f)).map(|m| m[1].replace(' ', "")).unwrap_or_default()
}

/// `_time_of(finding)`.
pub(crate) fn time_of(f: &Value) -> Option<f64> {
    for key in ["time", "ns", "t", "start", "when"] {
        if let Some(x) = f.get(key).and_then(py_float) {
            return Some(x);
        }
    }
    JUMP_RE.captures(&blob(f)).and_then(|m| m[1].parse().ok())
}

/// `_jumps(text)`.
fn jumps(s: &str) -> Vec<f64> {
    JUMP_RE.captures_iter(s).filter_map(|m| m[1].parse().ok()).collect()
}

/// `_kind_of(text)`.
fn kind_of(s: &str) -> &'static str {
    let b = lower(s);
    EDGE_KINDS.iter().find(|(_, keys)| keys.iter().any(|k| b.contains(k))).map_or("correlates-with", |e| e.0)
}

/// `_magnitude(finding)`.
pub(crate) fn magnitude(f: &Value) -> f64 {
    for key in ["delta_ms", "ms", "duration", "value", "pct"] {
        if let Some(x) = f.get(key).and_then(py_float) {
            return x.abs();
        }
    }
    let b = blob(f);
    let Some(m) = NUM_RE.captures(&b) else { return 1.0 };
    let Ok(n) = m[1].parse::<f64>() else { return 1.0 };
    let n = n.abs();
    match lower(m.get(2).map_or("", |u| u.as_str())).as_str() {
        "us" | "µs" => n / 1000.0,
        "ns" => n / 1e6,
        _ => n,
    }
}

/// The task filter of `analyze_temporal_causality` / `decompose_response_time`:
/// a finding about another task is kept only when its wording names `want`.
fn other_task(want: &str, name: &str, f: &Value) -> bool {
    !want.is_empty()
        && !name.is_empty()
        && !name.contains(want)
        && !want.contains(name)
        && !lower(&blob(f)).contains(&lower(want))
}

/// `str(f.get("title") or f.get("id") or "")`.
fn title_of(f: &Value) -> String {
    text_or2(f, "title", "id", "")
}

fn has_sched_word(blob: &str) -> bool {
    SCHED_KEYS.iter().any(|k| blob.contains(k))
}

// ------------------------------------------------- analyze_temporal_causality

/// `analyze_temporal_causality(findings, task=task)`.
pub(crate) fn analyze_temporal_causality(findings: &[Value], task: &str) -> Result<Dict, String> {
    struct Row {
        time: Option<f64>,
        task: String,
        title: String,
        kind: &'static str,
        jump: String,
    }
    let want = strip(task);
    let mut rows: Vec<Row> = Vec::new();
    for f in items(findings) {
        let time = time_of(f);
        let name = task_of(f);
        if other_task(want, &name, f) {
            continue;
        }
        let jump = match time {
            Some(t) => format!("jump:{}", int_str(t)?),
            None => String::new(),
        };
        rows.push(Row { time, task: name, title: title_of(f), kind: kind_of(&blob(f)), jump });
    }
    rows.sort_by(|a, b| {
        a.time.is_none().cmp(&b.time.is_none()).then_with(|| {
            a.time.unwrap_or(0.0).num_cmp(&b.time.unwrap_or(0.0))
        })
    });
    let label = |r: &Row, fallback: String| {
        if !r.title.is_empty() {
            r.title.clone()
        } else if !r.task.is_empty() {
            r.task.clone()
        } else {
            fallback
        }
    };
    let chain: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let when = if r.jump.is_empty() { "untimed" } else { &r.jump };
            format!("{when}  {}  {}", r.kind, label(r, format!("event {}", i + 1)))
        })
        .collect();
    let mut mermaid = String::from("flowchart TB\n");
    for (i, r) in rows.iter().take(12).enumerate() {
        let nid = format!("E{i}");
        mermaid.push_str(&format!("  {nid}[\"{}\"]\n", take_chars(&label(r, nid.clone()), 48)));
        if i > 0 {
            mermaid.push_str(&format!("  E{} --> {nid}\n", i - 1));
        }
    }
    if rows.is_empty() {
        mermaid.push_str("  empty[\"No timed findings\"]\n");
    }
    let focus = if !want.is_empty() { want.to_string() } else { rows.first().map(|r| r.task.clone()).unwrap_or_default() };
    let message = if rows.is_empty() {
        "No timed findings to order".to_string()
    } else {
        format!("Temporal chain for {}: {} events", if focus.is_empty() { "scope" } else { &focus }, rows.len())
    };
    let events: Vec<Value> = rows
        .iter()
        .map(|r| json!({"time": r.time, "task": r.task, "title": r.title, "kind": r.kind, "jump": r.jump}))
        .collect();
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("task", json!(focus)),
        ("events", Value::Array(events)),
        ("chain", json!(chain)),
        ("mermaid", json!(mermaid)),
        ("disclaimer", json!("Heuristic happens-before from Findings times, not a kernel trace replay.")),
    ]))
}

// ------------------------------------------------ build_task_dependency_graph

/// One sync hold as `dependency_trace_context` lists it.
#[derive(Clone, Debug)]
pub(crate) struct HoldRec {
    pub kind: String,
    pub key: String,
    pub holder: String,
    pub start_ns: i64,
    pub duration_ns: i64,
    pub signal: bool,
}

/// One (preemptor, victim) pair with its event count and summed duration.
#[derive(Clone, Debug)]
pub(crate) struct PreemptRec {
    pub preemptor: String,
    pub victim: String,
    pub weight: i64,
}

/// One migration: the task's display name and the core it moved to.
#[derive(Clone, Debug)]
pub(crate) struct MigrationRec {
    pub task: String,
    pub to_core: String,
}

/// One priority episode of `_gather_priority_episodes`.
#[derive(Clone, Debug)]
pub(crate) struct EpisodeRec {
    pub task: String,
    pub inherited: bool,
    pub inversion_suspect: bool,
    pub medium_tasks: Vec<String>,
}

/// `dependency_trace_context(trace, lo, hi)`.
#[derive(Clone, Debug, Default)]
pub(crate) struct DependencyContext {
    pub sync_holds: Vec<HoldRec>,
    pub preemptions: Vec<PreemptRec>,
    pub migrations: Vec<MigrationRec>,
    pub priority_episodes: Vec<EpisodeRec>,
}

/// One typed edge of the dependency graph.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Edge {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
    pub count: i64,
    pub weight: f64,
    pub from_type: String,
    pub to_type: String,
}

impl Edge {
    fn value(&self) -> Value {
        json!({
            "from": self.from, "to": self.to, "kind": self.kind, "count": self.count, "weight": self.weight,
            "from_type": self.from_type, "to_type": self.to_type,
        })
    }
}

type EdgeBag = IndexMap<(String, String, &'static str), Edge>;

/// `_node_type(name, hint)`.
fn node_type(name: &str, hint: &str) -> String {
    if !hint.is_empty() {
        return hint.to_string();
    }
    let low = lower(name);
    let t = if low.starts_with("core") || name.starts_with("Core_") {
        "core"
    } else if low.starts_with("mutex") {
        "mutex"
    } else if low.starts_with("sem") {
        "sem"
    } else if low.starts_with("queue") {
        "queue"
    } else if low.contains("isr") {
        "isr"
    } else if name.contains('[') {
        "task"
    } else {
        "resource"
    };
    t.to_string()
}

/// `_matches_focus(name, want)`.
fn matches_focus(name: &str, want: &str) -> bool {
    if want.is_empty() {
        return true;
    }
    !name.is_empty() && (name.contains(want) || want.contains(name) || lower(name).contains(&lower(want)))
}

/// `_add_dep_edge(bag, src, dst, kind, weight=, src_type=, dst_type=)`.
fn add_dep_edge(bag: &mut EdgeBag, src: &str, dst: &str, kind: &'static str, weight: f64, src_type: &str, dst_type: &str) {
    let (src, dst) = (strip(src), strip(dst));
    if src.is_empty() || dst.is_empty() || src == dst {
        return;
    }
    let mut w = weight.abs();
    // `if w <= 0` (a NaN weight stays).
    if w <= 0.0 {
        w = 1.0;
    }
    match bag.get_mut(&(src.to_string(), dst.to_string(), kind)) {
        Some(rec) => {
            rec.count += 1;
            rec.weight += w;
        }
        None => {
            bag.insert(
                (src.to_string(), dst.to_string(), kind),
                Edge {
                    from: src.to_string(),
                    to: dst.to_string(),
                    kind,
                    count: 1,
                    weight: w,
                    from_type: node_type(src, src_type),
                    to_type: node_type(dst, dst_type),
                },
            );
        }
    }
}

/// `collect_dependency_edges(sync_holds=, preemptions=, migrations=,
/// priority_episodes=)`: typed edges from compact BTF records, heaviest first.
pub(crate) fn collect_dependency_edges(ctx: &DependencyContext) -> Vec<Edge> {
    struct Hold {
        kind: String,
        holder: String,
        start: f64,
        duration: f64,
        signal: bool,
    }
    let mut bag = EdgeBag::new();
    let mut by_key: IndexMap<String, Vec<Hold>> = IndexMap::new();
    for raw in &ctx.sync_holds {
        let kind = lower(&raw.kind);
        let key = if !raw.key.is_empty() {
            raw.key.clone()
        } else {
            format!("{kind}:{}", if kind.is_empty() { "sync" } else { &kind })
        };
        let dur = raw.duration_ns as f64;
        by_key.entry(key).or_default().push(Hold {
            kind,
            holder: strip(&raw.holder).to_string(),
            start: raw.start_ns as f64,
            duration: if dur > 0.0 { dur } else { 1.0 },
            signal: raw.signal,
        });
    }
    for (key, holds) in by_key.iter_mut() {
        holds.sort_by(|a, b| a.start.num_cmp(&b.start));
        let kind = if holds[0].kind.is_empty() { "resource".to_string() } else { holds[0].kind.clone() };
        let signals = kind == "sem" || kind == "queue";
        for h in holds.iter() {
            if !h.holder.is_empty() {
                add_dep_edge(&mut bag, &h.holder, key, "owns", h.duration, "task", &kind);
                if h.signal || signals {
                    add_dep_edge(&mut bag, &h.holder, key, "signals", h.duration, "task", &kind);
                }
            }
        }
        for w in holds.windows(2) {
            let (prev, cur) = (&w[0], &w[1]);
            let (a, b) = (&prev.holder, &cur.holder);
            if a.is_empty() || b.is_empty() || a == b {
                continue;
            }
            add_dep_edge(&mut bag, b, key, "waits-for", cur.duration, "task", &kind);
            add_dep_edge(&mut bag, a, b, "blocks", prev.duration, "task", "task");
            add_dep_edge(&mut bag, b, a, "depends-on", prev.duration, "task", "task");
            if prev.signal || signals {
                add_dep_edge(&mut bag, a, b, "wakes", prev.duration, "task", "task");
            }
        }
    }
    for p in &ctx.preemptions {
        add_dep_edge(&mut bag, &p.preemptor, &p.victim, "preempts", p.weight as f64, "task", "task");
    }
    for m in &ctx.migrations {
        add_dep_edge(&mut bag, &m.task, &m.to_core, "migrates-to", 1.0, "task", "core");
    }
    for ep in &ctx.priority_episodes {
        if !(ep.inherited || ep.inversion_suspect) {
            continue;
        }
        let mut donors: Vec<&str> = ep.medium_tasks.iter().map(|m| strip(m)).filter(|m| !m.is_empty()).collect();
        if donors.is_empty() {
            donors.push("priority");
        }
        for donor in donors.into_iter().take(4) {
            let dst_type = if donor.contains('[') { "task" } else { "resource" };
            add_dep_edge(&mut bag, &ep.task, donor, "inherits-priority-from", 1.0, "task", dst_type);
        }
    }
    let mut out: Vec<Edge> = bag.into_values().collect();
    out.sort_by(|a, b| {
        b.weight
            .num_cmp(&a.weight)
            .then_with(|| a.from.cmp(&b.from))
            .then_with(|| a.to.cmp(&b.to))
            .then_with(|| a.kind.cmp(b.kind))
    });
    out
}

/// `_edges_from_findings(findings)`: the wording fallback.
fn edges_from_findings(findings: &[Value]) -> Vec<Edge> {
    let mut bag = EdgeBag::new();
    for f in items(findings) {
        let src = {
            let t = task_of(f);
            if t.is_empty() { text_or2(f, "title", "id", "finding") } else { t }
        };
        let b = blob(f);
        let kind = kind_of(&b);
        let mut dsts: Vec<String> =
            TASK_RE.captures_iter(&b).map(|m| m[1].replace(' ', "")).filter(|o| *o != src).take(3).collect();
        if dsts.is_empty() {
            let low = lower(&b);
            if let Some(token) = ["Mutex", "Sem", "Queue", "ISR"].into_iter().find(|t| low.contains(&lower(t))) {
                dsts.push(token.to_string());
            }
        }
        for dst in &dsts {
            add_dep_edge(&mut bag, &src, dst, kind, 1.0, "", "");
        }
    }
    bag.into_values().collect()
}

/// `_filter_graph_neighborhood(edges, want, hops=2)`.
fn filter_graph_neighborhood(edges: Vec<Edge>, want: &str) -> Vec<Edge> {
    if want.is_empty() {
        return edges;
    }
    let mut keep: HashSet<String> = HashSet::new();
    for e in &edges {
        for name in [&e.from, &e.to] {
            if matches_focus(name, want) {
                keep.insert(name.clone());
            }
        }
    }
    if keep.is_empty() {
        return edges;
    }
    for _ in 0..2 {
        let mut extra: Vec<String> = Vec::new();
        for e in &edges {
            if keep.contains(&e.from) || keep.contains(&e.to) {
                extra.push(e.from.clone());
                extra.push(e.to.clone());
            }
        }
        keep.extend(extra);
    }
    edges.into_iter().filter(|e| keep.contains(&e.from) && keep.contains(&e.to)).collect()
}

/// `_responsible_tasks(edges, want)`: the tasks upstream of the one asked
/// about along causal edges, sorted, at most 12.
fn responsible_tasks(edges: &[Edge], want: &str) -> Vec<String> {
    if want.is_empty() {
        return Vec::new();
    }
    let mut seeds: HashSet<&str> = HashSet::new();
    for e in edges {
        for name in [&e.from, &e.to] {
            if matches_focus(name, want) {
                seeds.insert(name);
            }
        }
    }
    if seeds.is_empty() {
        return Vec::new();
    }
    let mut rev: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut types: HashMap<&str, &str> = HashMap::new();
    for e in edges {
        types.insert(&e.from, &e.from_type);
        types.insert(&e.to, &e.to_type);
        if CAUSAL_EDGE_KINDS.contains(&e.kind) {
            rev.entry(&e.to).or_default().push(&e.from);
        }
    }
    let mut seen: HashSet<&str> = seeds.clone();
    let mut stack: Vec<&str> = seeds.iter().copied().collect();
    while let Some(cur) = stack.pop() {
        for src in rev.get(cur).into_iter().flatten() {
            if seen.insert(src) {
                stack.push(src);
            }
        }
    }
    let mut out: Vec<String> = seen
        .into_iter()
        .filter(|name| !seeds.contains(name))
        .filter(|name| types.get(name).copied() == Some("task") || name.contains('['))
        .map(str::to_string)
        .collect();
    out.sort();
    out.truncate(12);
    out
}

/// `_cap_graph_edges(edges, want, max_nodes=, max_edges=)`: the largest
/// edges, those of the task asked about before all others.
fn cap_graph_edges(edges: Vec<Edge>, want: &str, max_nodes: usize, max_edges: usize) -> Vec<Edge> {
    let mut ranked = edges;
    if !want.is_empty() {
        // Stable: False (an edge of the focus) sorts before True.
        ranked.sort_by_key(|e| !(matches_focus(&e.from, want) || matches_focus(&e.to, want)));
    }
    let mut picked: Vec<Edge> = Vec::new();
    let mut nodes: HashSet<String> = HashSet::new();
    for e in ranked {
        if picked.len() >= max_edges {
            break;
        }
        let added = [&e.from, &e.to].into_iter().filter(|n| !nodes.contains(*n)).count();
        let added = if e.from == e.to { added.min(1) } else { added };
        if nodes.len() + added > max_nodes {
            continue;
        }
        nodes.insert(e.from.clone());
        nodes.insert(e.to.clone());
        picked.push(e);
    }
    picked
}

/// `build_task_dependency_graph(findings, sync_holds=, preemptions=,
/// migrations=, priority_episodes=, task=)` (no caller-made `edges`).
pub(crate) fn build_task_dependency_graph(findings: &[Value], ctx: &DependencyContext, task: &str) -> Dict {
    let want = strip(task);
    let mut source = "btf";
    let mut raw = collect_dependency_edges(ctx);
    if raw.is_empty() {
        raw = edges_from_findings(findings);
        source = "findings";
    }
    let scoped = filter_graph_neighborhood(raw, want);
    let responsible = responsible_tasks(&scoped, want);
    let capped = cap_graph_edges(scoped, want, GRAPH_MAX_NODES, GRAPH_MAX_EDGES);
    let mut nodes: IndexMap<&str, &str> = IndexMap::new();
    for e in &capped {
        nodes.entry(&e.from).or_insert(&e.from_type);
        nodes.entry(&e.to).or_insert(&e.to_type);
    }
    let mut mermaid = String::from("flowchart LR\n");
    for (i, name) in nodes.keys().enumerate() {
        mermaid.push_str(&format!("  N{i}[\"{}\"]\n", take_chars(name, 40)));
    }
    for e in &capped {
        if let (Some(a), Some(b)) = (nodes.get_index_of(e.from.as_str()), nodes.get_index_of(e.to.as_str())) {
            if a != b {
                mermaid.push_str(&format!("  N{a} -->|{}| N{b}\n", e.kind));
            }
        }
    }
    if nodes.is_empty() {
        mermaid.push_str("  empty[\"No dependency nodes\"]\n");
    }
    let focus = if !want.is_empty() { want } else { nodes.keys().next().copied().unwrap_or("") };
    let extra = if responsible.is_empty() {
        String::new()
    } else {
        format!("; {} task(s) upstream of {focus}", responsible.len())
    };
    let origin = if source == "btf" { "BTF sync/preempt/migrate" } else { "finding wording" };
    let disclaimer = if source == "btf" {
        "BTF edges from sync holds, preemption chains, migrations, and priority inheritance in the current \
         cursor (or full trace)."
    } else {
        "Edges inferred from finding wording, not from the BTF wait graph."
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} nodes, {} edges ({origin}){extra}", nodes.len(), capped.len()))),
        ("task", json!(focus)),
        ("source", json!(source)),
        ("nodes", Value::Array(nodes.iter().map(|(n, t)| json!({"id": n, "type": t})).collect())),
        ("edges", Value::Array(capped.iter().map(Edge::value).collect())),
        ("responsible", json!(responsible)),
        ("mermaid", json!(mermaid)),
        ("disclaimer", json!(disclaimer)),
    ])
}

// ---------------------------------------------------- decompose_response_time

/// `decompose_response_time(findings, task=task)`.
pub(crate) fn decompose_response_time(findings: &[Value], task: &str) -> Dict {
    let want = strip(task);
    let mut buckets: Vec<(&str, f64)> = BUCKETS.iter().map(|b| (b.0, 0.0)).collect();
    buckets.push(("other", 0.0));
    let mut used = 0i64;
    for f in items(findings) {
        let name = task_of(f);
        if other_task(want, &name, f) {
            continue;
        }
        let mag = magnitude(f);
        let b = bucket_of(&blob(f));
        if let Some(slot) = buckets.iter_mut().find(|s| s.0 == b) {
            slot.1 += mag;
        }
        used += 1;
    }
    let mut total = py_fsum(buckets.iter().map(|b| b.1));
    if total == 0.0 {
        total = 1.0;
    }
    // (bucket, ms, pct)
    let mut parts: Vec<(&str, f64, f64)> = buckets
        .iter()
        .filter(|b| b.1 > 0.0)
        .map(|&(k, v)| (k, round_to(v, 4), round_to(100.0 * v / total, 1)))
        .collect();
    parts.sort_by(|a, b| (-a.2).num_cmp(&-b.2));
    let leader = parts.first().map_or("unknown", |p| p.0);
    let mut tree = vec![format!("Response time ~ {total:.3} (relative units)")];
    for p in &parts {
        // JS number text: 73.0 → "73", 12.5 → "12.5".
        let pct = if p.2.is_finite() && p.2.fract() == 0.0 { int_of_float_str(p.2) } else { float_str(p.2) };
        tree.push(format!("  └─ +{pct}% {}", p.0));
    }
    let message = if parts.is_empty() { "No delay components".to_string() } else { format!("Dominant delay: {leader}") };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("task", json!(want)),
        ("parts", Value::Array(parts.iter().map(|p| json!({"bucket": p.0, "ms": p.1, "pct": p.2})).collect())),
        ("tree", json!(tree)),
        ("dominant", json!(leader)),
        ("findings_used", json!(used)),
        ("disclaimer", json!("Shares are relative magnitudes from finding text/metrics, not cycle-accurate.")),
    ])
}

// ----------------------------------------------------------- rank_root_causes

/// `rank_root_causes(findings, hypotheses=hypotheses)`. The tool passes no
/// hypotheses (its validator drops every argument), so the ranking is by
/// finding bucket.
pub(crate) fn rank_root_causes(findings: &[Value], hypotheses: &[Value]) -> Dict {
    let items = items(findings);
    let hyps: Vec<&Value> = hypotheses.iter().filter(|h| h.is_object()).collect();
    // (id, cause, score, source)
    let mut ranked: Vec<(String, String, f64, &str)> = Vec::new();
    if !hyps.is_empty() {
        for (i, h) in hyps.iter().enumerate() {
            let text = text_or2(h, "hypothesis", "description", "");
            let mag = magnitude(&json!({"title": text}));
            // `min(mag, 4)`: 4 only when it compares below.
            let mut score = 0.4 + 0.15 * if 4.0 < mag { 4.0 } else { mag };
            match lower(&text_or(h, "status", "")).as_str() {
                "supported" => score += 0.25,
                "rejected" => score -= 0.4,
                _ => {}
            }
            let bucket = bucket_of(&text);
            let overlap = items.iter().filter(|f| bucket_of(&blob(f)) == bucket).count();
            score += 0.08 * overlap as f64;
            let id = text_or(h, "id", &format!("H{}", i + 1));
            let cause = if text.is_empty() { id.clone() } else { text };
            // `max(0.01, min(0.99, score))`.
            let capped = if score < 0.99 { score } else { 0.99 };
            let capped = if capped > 0.01 { capped } else { 0.01 };
            ranked.push((id, cause, round_to(capped, 3), "hypothesis"));
        }
    } else {
        let mut by_bucket: Vec<(&str, f64)> = Vec::new();
        for f in &items {
            let b = bucket_of(&blob(f));
            let mag = magnitude(f);
            match by_bucket.iter_mut().find(|s| s.0 == b) {
                Some(slot) => slot.1 += mag,
                None => by_bucket.push((b, 0.0 + mag)),
            }
        }
        let mut total = py_fsum(by_bucket.iter().map(|b| b.1));
        if total == 0.0 {
            total = 1.0;
        }
        by_bucket.sort_by(|a, b| (-a.1).num_cmp(&-b.1));
        for (b, v) in by_bucket {
            ranked.push((b.to_string(), b.replace('_', " "), round_to(v / total, 3), "finding"));
        }
    }
    ranked.sort_by(|a, b| (-a.2).num_cmp(&-b.2));
    let rows: Vec<Value> =
        ranked.iter().map(|r| json!({"id": r.0, "cause": r.1, "score": r.2, "source": r.3})).collect();
    let leader = ranked.first().map(|r| r.1.clone()).unwrap_or_default();
    let message = if leader.is_empty() { "No causes to rank".to_string() } else { format!("Leading cause: {leader}") };
    let first = rows.first().cloned().unwrap_or(Value::Null);
    dict(vec![("ok", json!(true)), ("message", json!(message)), ("ranked", Value::Array(rows)), ("leader", first)])
}

// --------------------------------------------------------------- verify_claim

/// `verify_claim(claim, claim_type=, subject=, object=, evidence=,
/// findings=, cursor_lo=, cursor_hi=)`.
pub(crate) fn verify_claim(
    claim: &str,
    claim_type: &str,
    subject: &str,
    object: &str,
    evidence: &[Value],
    findings: &[Value],
    cursors: Option<(i64, i64)>,
) -> Dict {
    let (claim, subj, obj) = (strip(claim), strip(subject), strip(object));
    let items = items(findings);
    let mut ev: Vec<f64> = Vec::new();
    for e in evidence {
        match e {
            // `isinstance(e, (int, float))`: a bool is an int.
            Value::Number(n) => ev.push(n.as_f64().unwrap_or(0.0)),
            Value::Bool(b) => ev.push(if *b { 1.0 } else { 0.0 }),
            other => {
                let s = text(other);
                ev.extend(jumps(&s));
                if let Some(x) = py_float_str(&s.replace("jump:", "")) {
                    ev.push(x);
                }
            }
        }
    }
    let blob_low = blob_all(&items);
    let mut checks: Vec<(&str, bool, String)> = Vec::new();
    if !subj.is_empty() {
        let ok = blob_low.contains(&lower(subj)) || items.iter().any(|f| task_of(f).contains(subj));
        checks.push(("subject", ok, format!("subject {}", repr_str(subj))));
    }
    if !obj.is_empty() {
        checks.push(("object", blob_low.contains(&lower(obj)), format!("object {}", repr_str(obj))));
    }
    let claim_low = lower(claim);
    if !claim.is_empty() {
        let keys: Vec<&str> = WORD_RE
            .find_iter(&claim_low)
            .map(|m| m.as_str())
            .filter(|w| !matches!(*w, "this" | "that" | "with" | "from" | "task"))
            .collect();
        let hit = keys.iter().filter(|k| blob_low.contains(**k)).count();
        checks.push((
            "evidence_lookup",
            hit >= (keys.len() / 3).max(1),
            format!("{hit}/{} claim tokens in findings", keys.len().max(1)),
        ));
    }
    if !ev.is_empty() {
        match cursors {
            Some((a, b)) => {
                let (lo, hi) = (a.min(b), a.max(b));
                let inside = ev.iter().all(|&t| {
                    matches!(cmp_int(t, lo), Some(Ordering::Greater | Ordering::Equal))
                        && matches!(cmp_int(t, hi), Some(Ordering::Less | Ordering::Equal))
                });
                checks.push(("scope", inside, "evidence times inside cursors".to_string()));
            }
            None => checks.push(("temporal", true, format!("{} jump times", ev.len()))),
        }
    }
    let mut contradicted = false;
    if claim_low.contains("mutex") && blob_low.contains("migrat") && !blob_low.contains("mutex") {
        contradicted = true;
        checks.push(("contradiction", false, "Findings emphasise migration, not mutex".to_string()));
    }
    let any = checks.iter().any(|c| c.1);
    let all = !checks.is_empty() && checks.iter().all(|c| c.1);
    let verdict = if contradicted || !any {
        "rejected"
    } else if all {
        "confirmed"
    } else {
        "inconclusive"
    };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(verdict)),
        ("claim", json!(claim)),
        ("type", json!(if claim_type.is_empty() { "causal" } else { claim_type })),
        ("subject", json!(subj)),
        ("object", json!(obj)),
        ("verdict", json!(verdict)),
        ("checks", Value::Array(checks.iter().map(|c| json!({"check": c.0, "ok": c.1, "detail": c.2})).collect())),
        ("evidence_times", json!(ev)),
    ])
}

// ------------------------------------------------------- investigation_memory

/// `investigation_memory(action, record=, findings=, limit=)` on the module
/// list `_MEMORY` (`memory`).
pub(crate) fn investigation_memory(
    action: &str,
    record: Option<&Dict>,
    findings: &[Value],
    limit: i64,
    memory: &mut Vec<Value>,
) -> Dict {
    let action = if action.is_empty() { "recall" } else { action };
    let act = lower(strip(action));
    if let (true, Some(record)) = (matches!(act.as_str(), "store" | "save" | "add"), record) {
        let mut entry = record.clone();
        if !findings.is_empty() && !entry.get("finding").is_some_and(truthy) {
            let title = items(findings).first().map(|f| text_or(f, "title", "")).unwrap_or_default();
            entry.insert("finding".to_string(), json!(title));
        }
        memory.push(Value::Object(entry.clone()));
        return dict(vec![
            ("ok", json!(true)),
            ("message", json!(format!("Stored memory ({} entries)", memory.len()))),
            ("entry", Value::Object(entry)),
            ("count", json!(memory.len())),
        ]);
    }
    let blob_low = blob_all(&items(findings));
    let tokens: HashSet<&str> = WORD_RE.find_iter(&blob_low).map(|m| m.as_str()).collect();
    let mut ranked: Vec<(f64, Dict)> = Vec::new();
    for row in memory.iter() {
        let row_text = lower(
            &["finding", "root_cause", "pattern", "fix"].map(|k| text_or(row, k, "")).join(" "),
        );
        let score = round_to(tokens.iter().filter(|t| row_text.contains(**t)).count() as f64, 2);
        let mut out = row.as_object().cloned().unwrap_or_default();
        out.insert("score".to_string(), json!(score));
        ranked.push((score, out));
    }
    ranked.sort_by(|a, b| (-a.0).num_cmp(&-b.0));
    let hits: Vec<Value> = ranked
        .into_iter()
        .filter(|r| r.0 > 0.0)
        .take(limit.max(1) as usize)
        .map(|r| Value::Object(r.1))
        .collect();
    let message =
        if hits.is_empty() { "No similar memories".to_string() } else { format!("Seen this pattern before ({} hits)", hits.len()) };
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("matches", Value::Array(hits)),
        ("count", json!(memory.len())),
    ])
}

// ---------------------------------------------------------- cluster_incidents

/// `cluster_incidents(findings, window_ns=window_ns)`.
pub(crate) fn cluster_incidents(findings: &[Value], window_ns: f64) -> Dict {
    let mut timed: Vec<(Option<f64>, &Value)> = items(findings).into_iter().map(|f| (time_of(f), f)).collect();
    timed.sort_by(|a, b| {
        a.0.is_none()
            .cmp(&b.0.is_none())
            .then_with(|| a.0.unwrap_or(0.0).num_cmp(&b.0.unwrap_or(0.0)))
    });
    let mut clusters: Vec<Vec<&Value>> = Vec::new();
    let mut current: Vec<&Value> = Vec::new();
    let mut last_t: Option<f64> = None;
    for (t, f) in timed {
        let Some(t) = t else {
            // Untimed findings stand alone, and land before the last timed
            // cluster (which is only closed after the loop).
            clusters.push(vec![f]);
            continue;
        };
        if last_t.is_none_or(|last| (t - last).abs() > window_ns) {
            if !current.is_empty() {
                clusters.push(std::mem::take(&mut current));
            }
            current = vec![f];
        } else {
            current.push(f);
        }
        last_t = Some(t);
    }
    if !current.is_empty() {
        clusters.push(current);
    }
    let mut out: Vec<(usize, Value)> = clusters
        .iter()
        .enumerate()
        .map(|(i, group)| {
            let mut tasks: Vec<String> = group.iter().map(|f| task_of(f)).filter(|t| !t.is_empty()).collect();
            tasks.sort();
            tasks.dedup();
            let titles: Vec<String> = group.iter().take(6).map(|f| title_of(f)).collect();
            (group.len(), json!({"id": format!("I{}", i + 1), "size": group.len(), "tasks": tasks, "titles": titles}))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    dict(vec![
        ("ok", json!(true)),
        ("message", json!(format!("{} incident cluster(s)", out.len()))),
        ("incidents", Value::Array(out.into_iter().map(|o| o.1).collect())),
        ("window_ns", json!(window_ns)),
    ])
}

// -------------------------------------------------------- close_investigation

/// `close_investigation(conclusion, findings=, confidence=)` (the tool
/// passes no experiments).
pub(crate) fn close_investigation(conclusion: &str, findings: &[Value], confidence: &str) -> Dict {
    let items = items(findings);
    let conc = strip(conclusion);
    let conc = if !conc.is_empty() {
        conc.to_string()
    } else {
        items.first().map_or("unspecified".to_string(), |f| text_or(f, "title", ""))
    };
    let case = json!({
        "conclusion": conc,
        "confidence": if confidence.is_empty() { "Medium" } else { confidence },
        "finding_count": items.len(),
        "experiments": [],
        "status": "closed",
        "next": "Record outcome / recapture trace if an experiment is still open.",
    });
    dict(vec![("ok", json!(true)), ("message", json!(format!("Closed: {conc}"))), ("case", case)])
}

// ------------------------------------------------------- analyze_distribution

/// `analyze_distribution(values, findings=, metric=, source=, task=,
/// truncated=)`.
pub(crate) fn analyze_distribution(
    values: &[Value],
    findings: &[Value],
    metric: &str,
    source: &str,
    task: &str,
    truncated: bool,
) -> Result<Dict, String> {
    let mut src = lower(strip(source));
    let mut nums: Vec<f64> = values.iter().filter_map(py_float).collect();
    if !nums.is_empty() {
        if src.is_empty() {
            src = "values".to_string();
        }
    } else {
        nums = items(findings).into_iter().map(magnitude).collect();
        if !nums.is_empty() {
            src = "findings".to_string();
        }
    }
    nums.sort_by(|a, b| a.num_cmp(b));
    let n = nums.len();
    if n == 0 {
        return Ok(dict(vec![("ok", json!(false)), ("message", json!("No numeric samples"))]));
    }
    let pct = |p: f64| nums[percentile_index(n, p)];
    let mean = py_fsum(nums.iter().copied()) / n as f64;
    let (p50, p90, p95, p99, p999) = (pct(50.0), pct(90.0), pct(95.0), pct(99.0), pct(99.9));
    let tail = if p50 != 0.0 { p99 / p50 } else { 0.0 };
    let mut stddev = 0.0;
    if n >= 2 {
        let mut sq = Vec::with_capacity(n);
        for x in &nums {
            sq.push(square(x - mean)?);
        }
        stddev = (py_fsum(sq) / (n - 1) as f64).sqrt();
    }
    let cv = if mean != 0.0 { stddev / mean } else { 0.0 };
    let mut outliers = 0usize;
    if stddev > 0.0 {
        let limit = mean + 3.0 * stddev;
        outliers = nums.iter().filter(|x| **x > limit).count();
    }
    let outlier_rate = 100.0 * outliers as f64 / n as f64;
    let disclaimer = match src.as_str() {
        "findings" => "Magnitudes from finding text, not BTF samples.".to_string(),
        "btf" => format!(
            "Percentiles from BTF {} samples in the current cursor (or full trace).",
            if metric.is_empty() { "sample" } else { metric }
        ),
        _ => "Caller-supplied samples.".to_string(),
    };
    let message = format!(
        "n={n} p50={} p90={} p95={} p99={} p99.9={} cv={} outliers={}%",
        msg_num(p50, 4),
        msg_num(p90, 4),
        msg_num(p95, 4),
        msg_num(p99, 4),
        msg_num(p999, 4),
        msg_num(cv, 3),
        msg_num(outlier_rate, 3),
    );
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("metric", json!(metric)),
        ("task", json!(task)),
        ("source", json!(if src.is_empty() { "values" } else { &src })),
        ("n", json!(n)),
        ("mean", json!(round_to(mean, 6))),
        ("stddev", json!(round_to(stddev, 6))),
        ("cv", json!(round_to(cv, 4))),
        ("p50", json!(round_to(p50, 6))),
        ("p90", json!(round_to(p90, 6))),
        ("p95", json!(round_to(p95, 6))),
        ("p99", json!(round_to(p99, 6))),
        ("p99.9", json!(round_to(p999, 6))),
        ("tail_ratio", json!(round_to(tail, 3))),
        ("outlier_rate", json!(round_to(outlier_rate, 3))),
        ("min", json!(round_to(nums[0], 6))),
        ("max", json!(round_to(nums[n - 1], 6))),
        ("truncated", json!(truncated)),
        ("disclaimer", json!(disclaimer)),
    ]))
}

// -------------------------------------------------------- analyze_periodicity

/// What `periodicity_trace_context` reads from the trace, and the cursor
/// window of the call.
pub(crate) struct PeriodicityInput<'a> {
    pub tick_times: &'a [i64],
    pub sti_events: &'a [StiEvent],
    pub release_times: &'a [i64],
    pub lo: Option<i64>,
    pub hi: Option<i64>,
}

impl PeriodicityInput<'_> {
    /// `_in_window(t, lo, hi)`.
    fn in_window(&self, t: f64) -> bool {
        !(self.lo.is_some_and(|lo| cmp_int(t, lo) == Some(Ordering::Less))
            || self.hi.is_some_and(|hi| cmp_int(t, hi) == Some(Ordering::Greater)))
    }

    fn ints(&self, rows: &[i64]) -> Vec<f64> {
        rows.iter().map(|&v| v as f64).filter(|&t| self.in_window(t)).collect()
    }

    /// `_sti_match(*needles)`: times of the STI events whose target, event or
    /// note names one of the needles.
    fn sti_match(&self, needles: &[&str]) -> Vec<f64> {
        self.sti_events
            .iter()
            .filter(|ev| {
                let blob = lower(&format!("{} {} {} ", ev.target, ev.event, ev.note));
                needles.iter().any(|n| blob.contains(n))
            })
            .map(|ev| ev.time as f64)
            .filter(|&t| self.in_window(t))
            .collect()
    }
}

/// `sorted(set(xs))` (equal values keep the first seen).
fn sorted_set(xs: Vec<f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(xs.len());
    let mut seen: HashSet<u64> = HashSet::new();
    for x in xs {
        // 0.0 and -0.0 are one set member.
        let key = if x == 0.0 { 0 } else { x.to_bits() };
        if seen.insert(key) {
            out.push(x);
        }
    }
    out.sort_by(|a, b| a.num_cmp(b));
    out
}

/// `collect_periodicity_times(times, findings=, source=, tick_times=,
/// sti_events=, release_times=, lo=, hi=)`.
fn collect_periodicity_times(times: &[Value], findings: &[Value], source: &str, input: &PeriodicityInput) -> Vec<f64> {
    let src = lower(strip(if source.is_empty() { "auto" } else { source }));
    let src = if src.is_empty() { "auto" } else { src.as_str() };
    let explicit: Vec<f64> = times.iter().filter_map(py_float).filter(|&t| input.in_window(t)).collect();
    if !explicit.is_empty() {
        return sorted_set(explicit);
    }
    let ticks = input.ints(input.tick_times);
    if matches!(src, "tick" | "sti") || (src == "auto" && !ticks.is_empty()) {
        return sorted_set(ticks);
    }
    match src {
        "isr" => return sorted_set(input.sti_match(&["isr", "interrupt"])),
        "timer" => return sorted_set(input.sti_match(&["timer"])),
        "release" => return sorted_set(input.ints(input.release_times)),
        "auto" => {
            for found in [
                input.sti_match(&["isr", "interrupt"]),
                input.sti_match(&["timer"]),
                input.ints(input.release_times),
            ] {
                if !found.is_empty() {
                    return sorted_set(found);
                }
            }
        }
        _ => {}
    }
    sorted_set(items(findings).into_iter().filter_map(time_of).filter(|&t| input.in_window(t)).collect())
}

/// Python `max(a, b)` of two floats (`b` only when it compares above).
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// `_classify_periodicity(expected, p50, p99, max_gap, cv, findings=,
/// durations=)`.
fn classify_periodicity(
    expected: f64,
    p50: f64,
    p99: f64,
    max_gap: f64,
    cv: f64,
    findings: &[Value],
    durs: &[f64],
) -> Result<&'static str, String> {
    let blob_low = blob_all(&items(findings));
    if durs.len() >= 3 {
        let n = durs.len() as f64;
        let dmean = py_fsum(durs.iter().copied()) / n;
        let mut sq = Vec::with_capacity(durs.len());
        for d in durs {
            sq.push(square(d - dmean)?);
        }
        let dvar = py_fsum(sq) / n;
        let dcv = if dmean != 0.0 { dvar.sqrt() / dmean } else { 0.0 };
        if dcv > py_max(cv, 0.05) * 1.25 {
            return Ok("execution-time variation");
        }
    }
    let jitter = if has_sched_word(&blob_low) { "scheduler interference" } else { "release jitter" };
    if expected != 0.0 {
        let drift = (p50 - expected).abs() / expected;
        if drift > 0.12 && cv < 0.08 {
            return Ok("period drift");
        }
        if max_gap > py_max(expected * 2.0, if p99 != 0.0 { p99 * 1.4 } else { 0.0 }) {
            return Ok(jitter);
        }
    }
    if cv >= 0.08 {
        return Ok(jitter);
    }
    Ok("stable period")
}

/// `analyze_periodicity(times, findings=, expected=, source=, durations=,
/// tick_times=, sti_events=, release_times=, lo=, hi=)`.
pub(crate) fn analyze_periodicity(
    times: &[Value],
    findings: &[Value],
    expected: Option<f64>,
    source: &str,
    durations: &[Value],
    input: &PeriodicityInput,
) -> Result<Dict, String> {
    let source_out = if source.is_empty() { "auto" } else { source };
    let ts = collect_periodicity_times(times, findings, source, input);
    if ts.len() < 3 {
        return Ok(dict(vec![
            ("ok", json!(false)),
            ("message", json!("Need ≥3 timestamps for periodicity")),
            ("n", json!(ts.len())),
            ("source", json!(source_out)),
        ]));
    }
    let gaps: Vec<f64> = ts.windows(2).map(|w| w[1] - w[0]).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(|a, b| a.num_cmp(b));
    let n = gaps.len();
    let mean = py_fsum(gaps.iter().copied()) / n as f64;
    let p50 = sorted[percentile_index(n, 50.0)];
    let p99 = sorted[percentile_index(n, 99.0)];
    let (min_gap, max_gap) = (sorted[0], sorted[n - 1]);
    let mut exp = expected.unwrap_or(p50);
    if exp == 0.0 {
        exp = mean;
    }
    let mean_square = |center: f64| -> Result<f64, String> {
        let mut sq = Vec::with_capacity(n);
        for g in &gaps {
            sq.push(square(g - center)?);
        }
        Ok(py_fsum(sq) / n as f64)
    };
    let rms = mean_square(exp)?.sqrt();
    let gap_std = mean_square(mean)?.sqrt();
    let p2p = max_gap - min_gap;
    let cv = if mean != 0.0 { gap_std / mean } else { 0.0 };
    let durs: Vec<f64> = durations.iter().filter_map(py_float).collect();
    let kind = classify_periodicity(exp, p50, p99, max_gap, cv, findings, &durs)?;
    let message = format!(
        "Expected period: {}  Measured p50={} p99={} max={}  Jitter RMS={} peak-to-peak={}  ({kind})",
        msg_num(exp, 4),
        msg_num(p50, 4),
        msg_num(p99, 4),
        msg_num(max_gap, 4),
        msg_num(rms, 4),
        msg_num(p2p, 4),
    );
    Ok(dict(vec![
        ("ok", json!(true)),
        ("message", json!(message)),
        ("n", json!(ts.len())),
        ("source", json!(source_out)),
        ("expected", json!(round_to(exp, 6))),
        ("period", json!(round_to(mean, 6))),
        ("p50", json!(round_to(p50, 6))),
        ("p99", json!(round_to(p99, 6))),
        ("max", json!(round_to(max_gap, 6))),
        ("jitter", json!(round_to(rms, 6))),
        ("rms", json!(round_to(rms, 6))),
        ("peak_to_peak", json!(round_to(p2p, 6))),
        ("cv", json!(round_to(cv, 4))),
        ("min_gap", json!(round_to(min_gap, 6))),
        ("max_gap", json!(round_to(max_gap, 6))),
        ("kind", json!(kind)),
        (
            "disclaimer",
            json!("Heuristic on inter-arrival gaps (tick/STI/ISR/timer/releases/findings), not a kernel period timer."),
        ),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `float("nan")` is a number to Python too.
    #[test]
    fn samples_that_are_not_numbers_do_not_stop_it() {
        let v: Vec<Value> = (0..200u32).map(|i| i.wrapping_mul(2_654_435_761) >> 24).map(|n| if n % 4 == 0 { json!("nan") } else { json!(n) }).collect();
        let _ = analyze_distribution(&v, &[], "", "", "", false);
        let _ = sorted_set(v.iter().filter_map(py_float).collect());
    }

    fn edge(from: &str, to: &str, kind: &'static str, weight: f64) -> Edge {
        Edge {
            from: from.into(),
            to: to.into(),
            kind,
            count: 1,
            weight,
            from_type: node_type(from, ""),
            to_type: node_type(to, ""),
        }
    }

    #[test]
    fn finding_readers() {
        let f = json!({"title": "Low [266] blocked", "text": "waits 250 us on Mutex, jump:1205000.5"});
        assert_eq!(task_of(&f), "Low[266]");
        assert_eq!(time_of(&f), Some(1205000.5));
        assert_eq!(magnitude(&f), 266.0);
        assert_eq!(kind_of(&blob(&f)), "blocks");
        assert_eq!(task_of(&json!({"task": "  T 1 ", "title": "A[1]"})), "T 1");
        assert_eq!(time_of(&json!({"time": null, "ns": "x", "t": "12", "start": 5})), Some(12.0));
        assert_eq!(time_of(&json!({"when": true})), Some(1.0));
        assert_eq!(time_of(&json!({"title": "Jump:5"})), None);
        assert_eq!(magnitude(&json!({"text": "took 250 US"})), 0.25);
        assert_eq!(magnitude(&json!({"text": "took 250ns"})), 0.00025);
        assert_eq!(magnitude(&json!({"text": "-.5 ms late"})), 0.5);
        assert_eq!(magnitude(&json!({"text": "no digits"})), 1.0);
        assert_eq!(magnitude(&json!({"pct": "-12.5", "text": "99 ms"})), 12.5);
        assert_eq!(kind_of("nothing special"), "correlates-with");
        assert_eq!(kind_of("Priority INVERSION"), "inherits-priority-from");
    }

    #[test]
    fn node_types_and_focus() {
        for (name, want) in [
            ("Core_1", "core"), ("core 3", "core"), ("mutex:0x10", "mutex"), ("Sem_A", "sem"), ("queue:1", "queue"),
            ("UART_ISR", "isr"), ("Low[266]", "task"), ("priority", "resource"),
        ] {
            assert_eq!(node_type(name, ""), want, "{name}");
        }
        assert_eq!(node_type("Low[266]", "sem"), "sem");
        assert!(matches_focus("Low[266]", "low"));
        assert!(matches_focus("Low", "Low[266]"));
        assert!(!matches_focus("", "Low"));
        assert!(!matches_focus("High[1]", "Low"));
        assert!(matches_focus("", ""));
    }

    #[test]
    fn graph_cap_puts_the_focus_first() {
        let mut edges: Vec<Edge> = (0..30).map(|i| edge(&format!("A[{i}]"), &format!("B[{i}]"), "preempts", 100.0 - i as f64)).collect();
        edges.push(edge("Z[9]", "A[0]", "blocks", 1.0));
        let capped = cap_graph_edges(edges.clone(), "", 24, 40);
        assert_eq!(capped.len(), 12);
        assert_eq!(capped[11].from, "A[11]");
        let capped = cap_graph_edges(edges, "Z[9]", 24, 40);
        assert_eq!(capped[0].from, "Z[9]");
        // Z[9] and A[0] are in; ten more disjoint pairs fit, then only an
        // edge between nodes already there (A[0] → B[0]) would.
        assert_eq!(capped.len(), 12);
        assert_eq!(capped[1].to, "B[0]");
    }

    #[test]
    fn upstream_tasks_follow_causal_edges_only() {
        let edges = vec![
            edge("High[1]", "Low[2]", "blocks", 5.0),
            edge("Med[3]", "High[1]", "preempts", 4.0),
            edge("Other[4]", "Low[2]", "migrates-to", 3.0),
            edge("mutex:1", "Med[3]", "owns", 2.0),
        ];
        assert_eq!(responsible_tasks(&edges, "Low[2]"), ["High[1]", "Med[3]"]);
        assert!(responsible_tasks(&edges, "").is_empty());
        assert!(responsible_tasks(&edges, "Nobody").is_empty());
        // The mutex, its owner, and what the owner touches: two edges.
        let near = filter_graph_neighborhood(edges.clone(), "mutex");
        assert_eq!(near.len(), 2);
        assert_eq!(filter_graph_neighborhood(edges.clone(), "Nobody").len(), 4);
    }

    #[test]
    fn sync_holds_make_ownership_and_blocking_edges() {
        let hold = |holder: &str, start: i64, dur: i64, signal: bool| HoldRec {
            kind: "Mutex".into(),
            key: "mutex:0x1".into(),
            holder: holder.into(),
            start_ns: start,
            duration_ns: dur,
            signal,
        };
        let ctx = DependencyContext {
            sync_holds: vec![hold("B[2]", 50, 0, false), hold("A[1]", 10, 30, true), hold("A[1]", 90, 5, false)],
            preemptions: vec![PreemptRec { preemptor: "A[1]".into(), victim: "B[2]".into(), weight: 0 }],
            migrations: vec![MigrationRec { task: "A[1]".into(), to_core: "Core_1".into() }],
            priority_episodes: vec![EpisodeRec {
                task: "B[2]".into(),
                inherited: false,
                inversion_suspect: true,
                medium_tasks: vec![" ".into()],
            }],
        };
        let got: Vec<String> = collect_dependency_edges(&ctx)
            .iter()
            .map(|e| format!("{}>{}:{}:{}:{}:{}", e.from, e.to, e.kind, e.count, e.weight, e.to_type))
            .collect();
        assert_eq!(
            got,
            [
                "A[1]>mutex:0x1:owns:2:35:mutex",
                "A[1]>B[2]:blocks:1:30:task",
                "A[1]>B[2]:wakes:1:30:task",
                "A[1]>mutex:0x1:signals:1:30:mutex",
                "B[2]>A[1]:depends-on:1:30:task",
                "A[1]>mutex:0x1:waits-for:1:5:mutex",
                "A[1]>B[2]:depends-on:1:1:task",
                "A[1]>B[2]:preempts:1:1:task",
                "A[1]>Core_1:migrates-to:1:1:core",
                "B[2]>A[1]:blocks:1:1:task",
                "B[2]>mutex:0x1:owns:1:1:mutex",
                "B[2]>mutex:0x1:waits-for:1:1:mutex",
                "B[2]>priority:inherits-priority-from:1:1:resource",
            ]
        );
    }

    #[test]
    fn hypotheses_are_scored() {
        // rank_root_causes(findings, hypotheses=...) run in Python.
        let findings = vec![json!({"title": "Mutex contention", "text": "Low[2] waits 3 ms"}), json!({"title": "WCET"})];
        let hyps = vec![
            json!({"id": "H7", "hypothesis": "mutex hold of 2 ms blocks Low", "status": "Supported"}),
            json!({"description": "wcet overrun", "status": "rejected"}),
            json!({"id": "", "hypothesis": ""}),
            json!("skipped"),
        ];
        let r = rank_root_causes(&findings, &hyps);
        assert_eq!(r["message"], json!("Leading cause: mutex hold of 2 ms blocks Low"));
        assert_eq!(
            r["ranked"],
            json!([
                {"id": "H7", "cause": "mutex hold of 2 ms blocks Low", "score": 0.99, "source": "hypothesis"},
                {"id": "H3", "cause": "H3", "score": 0.55, "source": "hypothesis"},
                {"id": "H2", "cause": "wcet overrun", "score": 0.23, "source": "hypothesis"},
            ])
        );
        assert_eq!(r["leader"], r["ranked"][0]);
        let none = rank_root_causes(&[], &[]);
        assert_eq!(none["message"], json!("No causes to rank"));
        assert_eq!(none["leader"], Value::Null);
    }

    #[test]
    fn untimed_findings_land_before_the_last_timed_cluster() {
        let findings = vec![
            json!({"title": "c", "time": 5_000_000}),
            json!({"title": "untimed"}),
            json!({"title": "a", "time": 10}),
            json!({"title": "b", "time": 20}),
        ];
        let r = cluster_incidents(&findings, 1e6);
        let ids: Vec<(&str, u64)> =
            r["incidents"].as_array().unwrap().iter().map(|i| (i["id"].as_str().unwrap(), i["size"].as_u64().unwrap())).collect();
        assert_eq!(ids, [("I1", 2), ("I2", 1), ("I3", 1)]);
        assert_eq!(r["incidents"][1]["titles"], json!(["untimed"]));
        assert_eq!(r["incidents"][2]["titles"], json!(["c"]));
    }

    #[test]
    fn sets_sort_and_dedupe() {
        assert_eq!(sorted_set(vec![3.0, 1.0, 3.0, -0.0, 0.0, 2.5]), [-0.0, 1.0, 2.5, 3.0]);
        assert!(sorted_set(vec![-0.0, 0.0])[0].is_sign_negative());
    }
}
