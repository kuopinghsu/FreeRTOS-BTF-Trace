//! Six-section presentation, header, evidence navigation and scope-restore
//! plan (`investigation_notebook.py`).
use super::model::{empty_investigation, try_load_investigation};
use super::py::*;
use super::*;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// `_evidence_kind(bookmark)`.
fn evidence_kind(b: &Value) -> &'static str {
    for r in g(b, "refs").as_array().map(Vec::as_slice).unwrap_or(&[]) {
        if in_strs(&json!(pystr(g(r, "kind"))), &[REF_FINDING, REF_METRIC, REF_RANGE]) {
            return "measured";
        }
    }
    "note"
}

/// `_hypothesis_status(inv, bid)`.
fn hypothesis_status(inv: &Value, bid: &str) -> &'static str {
    let mut rels: HashSet<String> = HashSet::new();
    for l in g(inv, "links").as_array().map(Vec::as_slice).unwrap_or(&[]) {
        if pystr(g(l, "to")) == bid || pystr(g(l, "from")) == bid {
            rels.insert(pystr(g(l, "relation")));
        }
    }
    if rels.contains("contradicts") {
        "contradicted"
    } else if rels.contains("supports") || rels.contains("verifies") {
        "supported"
    } else {
        "open"
    }
}

/// `_scope_summary(inv)` (for a loaded investigation).
pub(crate) fn scope_summary(inv: &Value) -> String {
    let rng = g(inv, "analysis_range");
    if rng.is_object() && not_none(g(rng, "start")) {
        format!("{}–{}", g(rng, "start"), g(rng, "end"))
    } else {
        "Full trace".into()
    }
}

/// `_stale_bookmark_ids(broken)`.
fn stale_bookmark_ids(broken: &Value) -> PyResult<HashSet<String>> {
    let mut out = HashSet::new();
    if !broken.is_object() {
        return Ok(out);
    }
    for i in iter_or_empty(g(broken, "issues"))? {
        if i.is_object() && truthy(g(&i, "bookmark_id")) {
            out.insert(pystr(g(&i, "bookmark_id")));
        }
    }
    Ok(out)
}

/// `evidence_nav_targets(bookmark)` — see [`evidence_nav_targets`].
pub fn try_evidence_nav_targets(bookmark: Option<&Value>) -> PyResult<Value> {
    let empty = json!({});
    let b = match bookmark {
        Some(v) if truthy(v) => v,
        _ => &empty,
    };
    let mut out = Map::new();
    for r in iter_or_empty(get(b, "refs")?)? {
        if !r.is_object() {
            continue;
        }
        if not_none(g(&r, "time")) && !out.contains_key("jump") {
            out.insert("jump".into(), json!(py_int(idx(&r, "time")?)?));
        }
        let rng = g(&r, "range");
        if rng.is_object() && not_none(g(rng, "start")) && !out.contains_key("range") {
            out.insert("range".into(), json!([py_int(idx(rng, "start")?)?, py_int(idx(rng, "end")?)?]));
        }
        let kind = pystr(g(&r, "kind"));
        if kind == REF_METRIC && truthy(g(&r, "metric")) && !out.contains_key("stats_metric") {
            out.insert("stats_metric".into(), json!(pystr(g(&r, "metric"))));
        }
        if kind == REF_FINDING && truthy(g(&r, "rule_id")) && !out.contains_key("finding") {
            out.insert("finding".into(), json!(pystr(g(&r, "rule_id"))));
        }
    }
    Ok(Value::Object(out))
}

/// `evidence_nav_targets(bookmark)`: `{jump: TIME, range: [LO, HI],
/// stats_metric: NAME, finding: RULE_ID}` for the refs that carry a target
/// (`{}` when nothing resolves — also the fallback when Python would raise).
pub fn evidence_nav_targets(bookmark: Option<&Value>) -> Value {
    try_evidence_nav_targets(bookmark).unwrap_or_else(|_| json!({}))
}

/// `evidence_scope_restore_plan(card, ...)` — see [`evidence_scope_restore_plan`].
pub fn try_evidence_scope_restore_plan(
    card: Option<&Value>,
    current_scope: Option<&Value>,
    fmt: Option<&dyn Fn(i64) -> String>,
) -> PyResult<Option<Value>> {
    let Some(card) = card.filter(|c| c.is_object()) else {
        return Ok(None);
    };
    let sc = g(card, "scope");
    if !(sc.is_object() && not_none(g(sc, "start")) && not_none(g(sc, "end"))) {
        return Ok(None);
    }
    let (lo, hi) = (py_int(idx(sc, "start")?)?, py_int(idx(sc, "end")?)?);
    if let Some(cur) = current_scope.filter(|c| c.is_object() && truthy(c)) {
        if not_none(g(cur, "start"))
            && not_none(g(cur, "end"))
            && py_int(idx(cur, "start")?)? == lo
            && py_int(idx(cur, "end")?)? == hi
        {
            return Ok(None);
        }
    }
    let f = |v: i64| -> String {
        match fmt {
            Some(f) => f(v),
            None => v.to_string(),
        }
    };
    let (a, b) = (f(lo), f(hi));
    Ok(Some(obj(vec![
        ("start", json!(lo)),
        ("end", json!(hi)),
        ("summary", json!(format!("Evidence was measured over {a} – {b}."))),
        (
            "changes",
            json!([
                format!("Place C1–C2 at {} – {}", f(lo), f(hi)),
                "Zoom the timeline to that window",
                "Limit Statistics to the cursor range",
            ]),
        ),
    ])))
}

/// `evidence_scope_restore_plan(card, *, current_scope=None, fmt=None)`:
/// `{start, end, summary, changes: [str, ...]}` when the card was measured
/// under a scope other than `current_scope`, else `None`. `fmt` formats a
/// time (default `str(int(v))`). Fallback when Python would raise: `None`.
pub fn evidence_scope_restore_plan(
    card: Option<&Value>,
    current_scope: Option<&Value>,
    fmt: Option<&dyn Fn(i64) -> String>,
) -> Option<Value> {
    try_evidence_scope_restore_plan(card, current_scope, fmt).unwrap_or(None)
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// `investigation_sections(inv, *, broken=None)` — see [`investigation_sections`].
pub fn try_investigation_sections(inv: &Value, broken: Option<&Value>) -> PyResult<Value> {
    let inv = try_load_investigation(inv)?;
    let broken = broken.unwrap_or(&NULL);
    let bms = arr(g(&inv, "bookmarks"));
    let ident = g(&inv, "trace_identity");
    let stale = stale_bookmark_ids(broken)?;

    let mut scope_items = Vec::new();
    if truthy(g(ident, "file")) {
        scope_items.push(json!({"kind": "trace", "text": pystr(g(ident, "file"))}));
    }
    scope_items.push(json!({"kind": "range", "text": scope_summary(&inv)}));
    if truthy(g(ident, "time_scale")) {
        scope_items.push(json!({"kind": "unit", "text": pystr(g(ident, "time_scale"))}));
    }
    let typ = |b: &Value| b["type"].as_str().unwrap_or("").to_string();
    let id_of = |b: &Value| b["id"].as_str().unwrap_or("").to_string();
    let hyp_items: Vec<Value> = bms
        .iter()
        .filter(|b| typ(b) == BM_HYPOTHESIS)
        .map(|b| {
            obj(vec![
                ("bookmark_id", b["id"].clone()),
                ("text", b["title"].clone()),
                ("note", b["note"].clone()),
                ("refs", b["refs"].clone()),
                ("status", json!(hypothesis_status(&inv, &id_of(b)))),
            ])
        })
        .collect();
    let stale_trace = broken.is_object() && truthy(g(broken, "stale_trace"));
    let mut evidence_items = Vec::new();
    for b in bms {
        let t = typ(b);
        if !EVIDENCE_BOOKMARK_TYPES.contains(&t.as_str()) {
            continue;
        }
        let card = match g(b, "evidence") {
            c @ Value::Object(_) => c.clone(),
            _ => Value::Null,
        };
        let nav = try_evidence_nav_targets(Some(b))?;
        let kind = match card.get("kind") {
            Some(k) => k.clone(),
            None => json!(evidence_kind(b)),
        };
        let bid = id_of(b);
        let is_stale = if stale.contains(&bid) {
            true
        } else if stale_trace {
            truthy(&nav)
        } else {
            false
        };
        let role = if t == BM_SUPPORTING {
            "supporting"
        } else if t == BM_CONTRADICTING {
            "contradicting"
        } else {
            "observation"
        };
        evidence_items.push(obj(vec![
            ("bookmark_id", b["id"].clone()),
            ("text", b["title"].clone()),
            ("note", b["note"].clone()),
            ("refs", b["refs"].clone()),
            ("role", json!(role)),
            ("kind", kind),
            ("card", card),
            ("stale", json!(is_stale)),
            ("nav", nav),
        ]));
    }
    let mut open_items: Vec<Value> = arr(g(&inv, "unresolved_questions"))
        .iter()
        .map(|q| json!({"source": "question", "text": q}))
        .collect();
    for b in bms.iter().filter(|b| typ(b) == BM_VERIFICATION) {
        open_items.push(obj(vec![
            ("source", json!("verification")),
            ("bookmark_id", b["id"].clone()),
            ("text", b["title"].clone()),
            ("note", b["note"].clone()),
            ("refs", b["refs"].clone()),
        ]));
    }
    let mut conclusion_items = Vec::new();
    if !strip(&s_or(g(&inv, "conclusion"))).is_empty() {
        conclusion_items.push(json!({"kind": "verdict", "text": inv["conclusion"]}));
    }
    for b in bms.iter().filter(|b| typ(b) == BM_CONCLUSION) {
        conclusion_items.push(obj(vec![
            ("kind", json!("verdict")),
            ("bookmark_id", b["id"].clone()),
            ("text", b["title"].clone()),
            ("note", b["note"].clone()),
            ("refs", b["refs"].clone()),
        ]));
    }
    let verified = bms.iter().filter(|b| typ(b) == BM_VERIFICATION).count();
    conclusion_items.push(json!({
        "kind": "verification_state",
        "text": if verified > 0 {
            format!("{verified} verification step(s) recorded")
        } else {
            "No verification steps recorded".to_string()
        },
    }));
    let question = if truthy(g(&inv, "title")) { vec![json!({"text": inv["title"]})] } else { vec![] };
    let mut by_id: Vec<(&str, Vec<Value>)> = vec![
        ("question", question),
        ("scope", scope_items),
        ("hypotheses", hyp_items),
        ("evidence", evidence_items),
        ("open_checks", open_items),
        ("conclusion", conclusion_items),
    ];
    let mut out = Vec::new();
    for sid in NB_SECTION_ORDER {
        let pos = by_id.iter().position(|(k, _)| k == sid).expect("section");
        let items = std::mem::take(&mut by_id[pos].1);
        out.push(obj(vec![
            ("id", json!(sid)),
            ("title", json!(label(NB_SECTION_LABELS, sid).unwrap_or(""))),
            ("items", Value::Array(items)),
        ]));
    }
    Ok(Value::Array(out))
}

/// `investigation_sections(inv, *, broken=None)`: the six report sections
/// (`question`, `scope`, `hypotheses`, `evidence`, `open_checks`,
/// `conclusion`) as `[{id, title, items}]`; `broken` is an optional
/// [`detect_broken_references`] result (stale evidence is flagged, never
/// hidden). Fallback when Python would raise: the sections of the fallback
/// [`load_investigation`] with `broken` ignored if it is malformed.
pub fn investigation_sections(inv: &Value, broken: Option<&Value>) -> Value {
    let loaded = load_investigation(inv);
    try_investigation_sections(&loaded, broken)
        .or_else(|_| try_investigation_sections(&loaded, None))
        .unwrap_or_else(|_| json!([]))
}

/// `investigation_header(inv, *, broken=None)` — see [`investigation_header`].
pub fn try_investigation_header(inv: &Value, broken: Option<&Value>) -> PyResult<Value> {
    let inv = try_load_investigation(inv)?;
    let secs = try_investigation_sections(&inv, None)?;
    let count = |id: &str| -> usize {
        arr(&secs).iter().find(|s| s["id"] == id).map(|s| arr(&s["items"]).len()).unwrap_or(0)
    };
    let st = g(&inv, "status");
    let status = if truthy(st) { pystr(st) } else { NB_STATUS_OPEN.to_string() };
    let ident = g(&inv, "trace_identity");
    let broken = broken.unwrap_or(&NULL);
    let stale = if truthy(broken) { py_len_or_zero(get(broken, "issues")?)? } else { 0 };
    Ok(obj(vec![
        ("status", json!(status)),
        ("status_label", json!(label(NOTEBOOK_STATUS_LABELS, &status).unwrap_or("Open"))),
        ("trace", json!(s_or(g(ident, "file")))),
        ("scope", json!(scope_summary(&inv))),
        ("hypothesis_count", json!(count("hypotheses"))),
        ("evidence_count", json!(count("evidence"))),
        ("open_check_count", json!(count("open_checks"))),
        ("stale_ref_count", json!(stale)),
        ("updated_at", json!(s_or(g(&inv, "updated_at")))),
    ]))
}

/// `len(x or [])`.
pub(crate) fn py_len_or_zero(v: &Value) -> PyResult<usize> {
    if truthy(v) {
        py_len(v)
    } else {
        Ok(0)
    }
}

/// `investigation_header(inv, *, broken=None)`: `{status, status_label,
/// trace, scope, hypothesis_count, evidence_count, open_check_count,
/// stale_ref_count, updated_at}`. Fallback: the header of the fallback
/// [`load_investigation`] with a malformed `broken` ignored.
pub fn investigation_header(inv: &Value, broken: Option<&Value>) -> Value {
    let loaded = load_investigation(inv);
    try_investigation_header(&loaded, broken)
        .or_else(|_| try_investigation_header(&loaded, None))
        .unwrap_or_else(|_| try_investigation_header(&empty_investigation(), None).unwrap_or(Value::Null))
}
