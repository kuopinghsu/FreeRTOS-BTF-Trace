//! Trace identity, broken-reference detection and conclusion → evidence
//! chains (`investigation_notebook.py`).
use super::model::empty_investigation;
use super::py::*;
use super::sha256::Sha256;
use super::*;
use crate::BtfTrace;
use indexmap::{IndexMap, IndexSet};
use serde_json::{json, Value};
use std::collections::HashSet;

/// `trace_identity(trace, filename="")`: stable fingerprint of a parsed trace
/// (`{file, hash, time_scale, event_count, span}`) for broken-reference
/// detection; `trace=None` gives an empty identity.
pub fn trace_identity(trace: Option<&BtfTrace>, filename: &str) -> Value {
    let Some(t) = trace else {
        return obj(vec![
            ("file", json!(filename)),
            ("hash", json!("")),
            ("time_scale", json!("")),
            ("event_count", json!(0)),
            ("span", Value::Null),
        ]);
    };
    let mut h = Sha256::new();
    h.update(t.time_scale.as_bytes());
    h.update(format!("|{}|{}|{}|{}", t.time_min, t.time_max, t.segments.len(), t.sti_events.len()).as_bytes());
    let mut names: Vec<&str> = t.tasks.iter().map(String::as_str).collect();
    names.sort();
    for name in names.into_iter().take(200) {
        h.update(b"|");
        h.update(name.as_bytes());
    }
    let hex = h.hexdigest();
    obj(vec![
        ("file", json!(filename)),
        ("hash", json!(&hex[..16])),
        ("time_scale", json!(t.time_scale)),
        ("event_count", json!(t.segments.len() + t.sti_events.len())),
        ("span", json!({"start": t.time_min, "end": t.time_max})),
    ])
}

/// `_ref_in_range(rng, span)`.
fn ref_in_range(rng: &Value, span: &Value) -> PyResult<bool> {
    if !rng.is_object() || !span.is_object() {
        return Ok(true);
    }
    if py_int(idx(rng, "start")?)? < py_int(idx(span, "start")?)? {
        return Ok(false);
    }
    Ok(py_int(idx(rng, "end")?)? <= py_int(idx(span, "end")?)?)
}

/// `_entity_bare(name)` for `str(name or "")`: `[0/1]Worker`, `Worker[8]`,
/// `Worker(0x9)` and the merge key `\x001\x00Worker` all reduce to `Worker`.
pub(crate) fn entity_bare(name: &str) -> String {
    let mut s: &str = name;
    if s.starts_with('\0') {
        if let Some(j) = s.rfind('\0') {
            if j > 0 {
                s = &s[j + 1..];
            }
        }
    }
    // re.sub(r"^\[[^\]]*\]", "", s)
    let mut s = s.to_string();
    if s.starts_with('[') {
        if let Some(j) = s.find(']') {
            s = s[j + 1..].to_string();
        }
    }
    // re.sub(r"[\[(][^\])]*[\])]$", "", s) — `$` also matches before a final "\n".
    let end = if s.ends_with(']') || s.ends_with(')') {
        Some(s.len())
    } else if s.ends_with("]\n") || s.ends_with(")\n") {
        Some(s.len() - 1)
    } else {
        None
    };
    if let Some(e) = end {
        let close = e - 1; // byte index of the closing ] / )
        let body = &s[..close];
        // The match starts at the first [ / ( after the last ] / ) before `close`.
        let floor = body.rfind([']', ')']).map(|i| i + 1).unwrap_or(0);
        if let Some(rel) = body[floor..].find(['[', '(']) {
            let start = floor + rel;
            s = format!("{}{}", &s[..start], &s[e..]);
        }
    }
    strip(&s).to_string()
}

/// `_entity_vocabulary(trace, known_entities)`.
fn entity_vocabulary(trace: Option<&BtfTrace>, known: Option<&[String]>) -> HashSet<String> {
    let mut ents = HashSet::new();
    let add = |form: &str, ents: &mut HashSet<String>| {
        ents.insert(form.to_string());
        let b = entity_bare(form);
        if !b.is_empty() {
            ents.insert(b);
        }
    };
    for e in known.unwrap_or(&[]) {
        add(e, &mut ents);
    }
    if let Some(t) = trace {
        if !t.task_repr.is_empty() {
            for (mk, raw) in &t.task_repr {
                add(mk, &mut ents);
                add(raw, &mut ents);
            }
        } else {
            for mk in &t.tasks {
                add(mk, &mut ents);
            }
        }
        for c in &t.core_names {
            ents.insert(c.clone());
        }
    }
    ents
}

/// `detect_broken_references(inv, *, trace=None, ...)` — see
/// [`detect_broken_references`].
pub fn try_detect_broken_references(
    inv: &Value,
    trace: Option<&BtfTrace>,
    known_rule_ids: Option<&[String]>,
    known_entities: Option<&[String]>,
    current_identity: Option<&Value>,
) -> PyResult<Value> {
    let fresh;
    let inv = if truthy(inv) {
        inv
    } else {
        fresh = empty_investigation();
        &fresh
    };
    let rule_ids: HashSet<String> = known_rule_ids.unwrap_or(&[]).iter().cloned().collect();
    let entities = entity_vocabulary(trace, known_entities);
    let cur = current_identity.filter(|c| truthy(c));
    let mut span = Value::Null;
    if let Some(c) = cur.filter(|c| get(c, "span").is_ok_and(Value::is_object)) {
        span = c["span"].clone();
    } else if let Some(t) = trace {
        span = json!({"start": t.time_min, "end": t.time_max});
    }
    // `current_identity.get("span")` on a truthy non-dict raises.
    if let Some(c) = cur {
        get(c, "span")?;
    }
    let mut stale_trace = false;
    let saved = get(inv, "trace_identity")?;
    let empty = json!({});
    let saved = if truthy(saved) { saved } else { &empty };
    if let Some(c) = cur {
        if truthy(get(saved, "hash")?) && truthy(get(c, "hash")?) {
            stale_trace = !py_eq(idx(saved, "hash")?, idx(c, "hash")?);
        }
    }
    let mut issues = Vec::new();
    for b in iter_or_empty(get(inv, "bookmarks")?)? {
        let bid = s_or(get(&b, "id")?);
        for (i, r) in iter_or_empty(get(&b, "refs")?)?.iter().enumerate() {
            let kind = s_or(get(r, "kind")?);
            let mut reason = String::new();
            if kind == REF_FINDING && !rule_ids.is_empty() && !in_str_set(g(r, "rule_id"), &rule_ids)? {
                reason = format!("rule '{}' is no longer produced", pystr(g(r, "rule_id")));
            } else if kind == REF_ENTITY && !entities.is_empty() {
                let ent = s_or(g(r, "entity"));
                if !entities.contains(&ent) && !entities.contains(&entity_bare(&ent)) {
                    reason = format!("entity '{ent}' is not in the trace");
                }
            } else if kind == REF_RANGE || kind == REF_EVIDENCE {
                if !ref_in_range(g(r, "range"), &span)? {
                    reason = "time range falls outside the trace span".into();
                }
                let t = g(r, "time");
                if not_none(t) && span.is_object() {
                    let lo = py_int(idx(&span, "start")?)?;
                    let tv = py_int(t)?;
                    let inside = lo <= tv && tv <= py_int(idx(&span, "end")?)?;
                    if !inside {
                        reason = "timestamp falls outside the trace span".into();
                    }
                }
            }
            if !reason.is_empty() {
                issues.push(obj(vec![
                    ("bookmark_id", json!(bid)),
                    ("ref_index", json!(i)),
                    ("kind", json!(kind)),
                    ("reason", json!(reason)),
                ]));
            }
        }
    }
    Ok(json!({"stale_trace": stale_trace, "issues": issues}))
}

/// `detect_broken_references(inv, *, trace=None, known_rule_ids=None,
/// known_entities=None, current_identity=None)`: `{stale_trace, issues:
/// [{bookmark_id, ref_index, kind, reason}]}` for references that no longer
/// resolve (missing finding rule, unknown entity, range / time outside the
/// span, a different trace hash). Fallback when Python would raise:
/// `{stale_trace: false, issues: []}`.
pub fn detect_broken_references(
    inv: &Value,
    trace: Option<&BtfTrace>,
    known_rule_ids: Option<&[String]>,
    known_entities: Option<&[String]>,
    current_identity: Option<&Value>,
) -> Value {
    try_detect_broken_references(inv, trace, known_rule_ids, known_entities, current_identity)
        .unwrap_or_else(|_| json!({"stale_trace": false, "issues": []}))
}

/// `keyset(bm)` of `_shared_ref`: `(kind, id)` pairs (`TypeError` for an
/// unhashable id).
fn keyset(bm: &Value) -> PyResult<Vec<(&'static str, Value)>> {
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    for r in iter_or_empty(get(bm, "refs")?)? {
        let k = get(&r, "kind")?;
        let (tag, field) = if eq_str(k, REF_FINDING) {
            ("finding", "rule_id")
        } else if eq_str(k, REF_METRIC) {
            ("metric", "metric")
        } else if eq_str(k, REF_ENTITY) {
            ("entity", "entity")
        } else {
            continue;
        };
        let v = g(&r, field);
        if !truthy(v) {
            continue;
        }
        if v.is_array() || v.is_object() {
            return Err(PyErr::TypeError);
        }
        if !out.iter().any(|(t, x)| *t == tag && py_eq(x, v)) {
            out.push((tag, v.clone()));
        }
    }
    Ok(out)
}

/// `conclusion_evidence_chains(inv)` — see [`conclusion_evidence_chains`].
pub fn try_conclusion_evidence_chains(inv: &Value) -> PyResult<Value> {
    let fresh;
    let inv = if truthy(inv) {
        inv
    } else {
        fresh = empty_investigation();
        &fresh
    };
    let mut by_id: IndexMap<String, Value> = IndexMap::new();
    for b in iter_or_empty(get(inv, "bookmarks")?)? {
        let id = pystr(get(&b, "id")?);
        by_id.insert(id, b);
    }
    let mut adj: IndexMap<String, IndexSet<String>> = by_id.keys().map(|k| (k.clone(), IndexSet::new())).collect();
    for l in iter_or_empty(get(inv, "links")?)? {
        let (a, b) = (pystr(get(&l, "from")?), pystr(g(&l, "to")));
        if adj.contains_key(&a) && adj.contains_key(&b) {
            adj[&a].insert(b.clone());
            adj[&b].insert(a);
        }
    }
    // Python only evaluates `_shared_ref` for pairs a != b, so a lone
    // bookmark's refs are never inspected.
    let keys: Vec<Vec<(&'static str, Value)>> =
        if by_id.len() >= 2 { by_id.values().map(keyset).collect::<PyResult<_>>()? } else { vec![Vec::new(); by_id.len()] };
    let ids: Vec<String> = by_id.keys().cloned().collect();
    for (ia, a) in ids.iter().enumerate() {
        for (ib, b) in ids.iter().enumerate() {
            if a != b && keys[ia].iter().any(|(t, x)| keys[ib].iter().any(|(u, y)| t == u && py_eq(x, y))) {
                adj[a].insert(b.clone());
            }
        }
    }
    let mut chains = Vec::new();
    for (bid, bm) in &by_id {
        if !eq_str(g(bm, "type"), BM_CONCLUSION) {
            continue;
        }
        let mut seen: HashSet<String> = HashSet::from([bid.clone()]);
        let mut queue: std::collections::VecDeque<String> = adj.get(bid).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        let mut support: Vec<Value> = Vec::new();
        while let Some(nid) = queue.pop_front() {
            if !seen.insert(nid.clone()) {
                continue;
            }
            let Some(nb) = by_id.get(&nid).filter(|v| truthy(v)) else {
                continue;
            };
            support.push(obj(vec![("id", json!(nid)), ("type", g(nb, "type").clone()), ("title", g(nb, "title").clone())]));
            if let Some(s) = adj.get(&nid) {
                queue.extend(s.iter().cloned());
            }
        }
        support.sort_by_cached_key(|x| {
            let n = INTERPRETATION_TYPES.iter().filter(|t| eq_str(&x["type"], t)).count();
            (n, x["id"].as_str().unwrap_or("").to_string())
        });
        let grounded = !support.is_empty();
        chains.push(obj(vec![
            ("conclusion_id", json!(bid)),
            ("title", g(bm, "title").clone()),
            ("evidence", Value::Array(support)),
            ("grounded", json!(grounded)),
        ]));
    }
    Ok(Value::Array(chains))
}

/// `conclusion_evidence_chains(inv)`: for every conclusion bookmark, the
/// bookmarks backing it (linked either way or sharing a finding / metric /
/// entity ref, transitively): `[{conclusion_id, title, evidence: [{id, type,
/// title}], grounded}]`. Fallback when Python would raise: `[]`.
pub fn conclusion_evidence_chains(inv: &Value) -> Value {
    try_conclusion_evidence_chains(inv).unwrap_or_else(|_| json!([]))
}
