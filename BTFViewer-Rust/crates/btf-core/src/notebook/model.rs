//! Construction / editing / status / migration / (de)serialisation of an
//! investigation (`investigation_notebook.py`, first half).
use super::py::*;
use super::*;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// Evidence cards
// ---------------------------------------------------------------------------

/// `_measured_ref(refs)`: the strongest measured-output ref kind, or "".
pub(crate) fn measured_ref(refs: &Value) -> PyResult<&'static str> {
    let mut kinds: HashSet<String> = HashSet::new();
    for r in iter_or_empty(refs)? {
        if r.is_object() {
            kinds.insert(pystr(g(&r, "kind")));
        }
    }
    Ok(if kinds.contains(REF_FINDING) {
        EV_SOURCE_FINDINGS
    } else if kinds.contains(REF_METRIC) {
        EV_SOURCE_STATISTICS
    } else if kinds.contains(REF_RANGE) || kinds.contains(REF_EVIDENCE) {
        EV_SOURCE_TIMELINE
    } else {
        ""
    })
}

/// `normalize_evidence_card(card, refs=refs)` — see [`normalize_evidence_card`].
pub fn try_normalize_evidence_card(card: &Value, refs: Option<&Value>) -> PyResult<Option<Value>> {
    if !card.is_object() {
        return Ok(None);
    }
    let refs = refs.unwrap_or(&NULL);
    let mut src = strip(&s_or(g(card, "source"))).to_string();
    if !EVIDENCE_SOURCES.contains(&src.as_str()) {
        let m = measured_ref(refs)?;
        src = if m.is_empty() { EV_SOURCE_USER } else { m }.to_string();
    }
    let mut author = lower(strip(&s_or(g(card, "author"))));
    if !EVIDENCE_AUTHORS.contains(&author.as_str()) {
        author = if src == EV_SOURCE_AI { EV_AUTHOR_AI } else { EV_AUTHOR_USER }.to_string();
    }
    if src == EV_SOURCE_AI {
        author = EV_AUTHOR_AI.to_string();
    }
    let mut kind = lower(strip(&s_or(g(card, "kind"))));
    if !EVIDENCE_KINDS.contains(&kind.as_str()) {
        kind = String::new();
    }
    if kind == EV_KIND_MEASURED && (author == EV_AUTHOR_AI || measured_ref(refs)?.is_empty()) {
        kind = if author != EV_AUTHOR_AI { EV_KIND_DERIVED.to_string() } else { String::new() };
    }
    let mut out = obj(vec![
        ("source", json!(src)),
        ("kind", json!(kind)),
        ("author", json!(author)),
        ("trace_id", json!(s_or(g(card, "trace_id")))),
        ("task", json!(s_or(g(card, "task")))),
        ("core", json!(s_or(g(card, "core")))),
        ("unit", json!(s_or(g(card, "unit")))),
        ("hypothesis_id", json!(s_or(g(card, "hypothesis_id")))),
        ("created_at", json!(s_or(g(card, "created_at")))),
        ("updated_at", json!(s_or(g(card, "updated_at")))),
    ]);
    let val = g(card, "value");
    let value = match val {
        Value::Number(_) => val.clone(),
        _ => {
            if strip(&pystr(val)).is_empty() {
                Value::Null
            } else {
                // float("nan") / float("inf") have no JSON value: stored as None.
                py_float(val).ok().and_then(serde_json::Number::from_f64).map(Value::Number).unwrap_or(Value::Null)
            }
        }
    };
    set(&mut out, "value", value);
    let sc = g(card, "scope");
    let scope = if sc.is_object() && not_none(g(sc, "start")) && not_none(g(sc, "end")) {
        json!({"start": py_int(idx(sc, "start")?)?, "end": py_int(idx(sc, "end")?)?})
    } else {
        Value::Null
    };
    set(&mut out, "scope", scope);
    let prov = g(card, "ai_provenance");
    if author == EV_AUTHOR_AI && prov.is_object() {
        let ids = g(prov, "source_evidence_ids").as_array();
        let ids: Vec<String> = ids.into_iter().flatten().map(pystr).collect();
        let kept = json!({
            "model": s_or(g(prov, "model")),
            "provider": s_or(g(prov, "provider")),
            "source_evidence_ids": ids,
        });
        set(&mut out, "ai_provenance", kept);
    }
    Ok(Some(out))
}

/// `normalize_evidence_card(card, *, refs=None)`: coerce a raw evidence card
/// to a valid one, enforcing provenance rules (AI-authored cards are never
/// `measured`; `measured` needs a finding / metric / range ref). `None` for
/// a non-dict card — and when Python would raise (a non-integer `scope`).
pub fn normalize_evidence_card(card: &Value, refs: Option<&Value>) -> Option<Value> {
    try_normalize_evidence_card(card, refs).unwrap_or(None)
}

/// `evidence_card_is_measured(card)`.
pub fn evidence_card_is_measured(card: &Value) -> bool {
    card.is_object() && eq_str(g(card, "kind"), EV_KIND_MEASURED)
}

/// `guard_evidence_changes(card, changes)` — see [`guard_evidence_changes`].
pub fn try_guard_evidence_changes(card: &Value, changes: Option<&Value>) -> PyResult<(Value, Vec<String>)> {
    let ch = dict_or_empty(changes.unwrap_or(&NULL))?;
    let mut allowed = Map::new();
    let mut rejected = Vec::new();
    let measured = evidence_card_is_measured(card);
    for (key, val) in ch {
        if key == "kind" && lower(strip(&pystr(&val))) == EV_KIND_MEASURED && !measured {
            rejected.push(key);
            continue;
        }
        if measured && EVIDENCE_PROTECTED_FIELDS.contains(&key.as_str()) {
            rejected.push(key);
            continue;
        }
        allowed.insert(key, val);
    }
    Ok((Value::Object(allowed), rejected))
}

/// `guard_evidence_changes(card, changes) -> (allowed, rejected_field_names)`:
/// protected fields of a measured card and any change of `kind` to
/// `measured` are rejected. Fallback when Python would raise (`changes` not
/// dict-like): `({}, [])`.
pub fn guard_evidence_changes(card: &Value, changes: Option<&Value>) -> (Value, Vec<String>) {
    try_guard_evidence_changes(card, changes).unwrap_or_else(|_| (json!({}), Vec::new()))
}

/// `_slug(text, used, prefix)`.
pub(crate) fn slug(text: &str, used: &mut HashSet<String>, prefix: &str) -> String {
    let low = lower(text);
    let mut sub = String::with_capacity(low.len());
    let mut in_run = false;
    for c in low.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            sub.push(c);
            in_run = false;
        } else if !in_run {
            sub.push('-');
            in_run = true;
        }
    }
    let mut base = head(sub.trim_matches('-'), 40);
    if base.is_empty() {
        base = prefix.to_string();
    }
    let mut cand = base.clone();
    let mut n = 2;
    while used.contains(&cand) {
        cand = format!("{base}-{n}");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

// ---------------------------------------------------------------------------
// Construction / editing
// ---------------------------------------------------------------------------

/// `new_investigation(title=..., trace_identity=..., analysis_range=...)` —
/// see [`new_investigation`].
pub fn try_new_investigation(
    title: &str,
    trace_identity: Option<&Value>,
    analysis_range: Option<&Value>,
) -> PyResult<Value> {
    let ar = analysis_range.unwrap_or(&NULL);
    let rng = if ar.is_object() && not_none(g(ar, "start")) {
        json!({"start": py_int(idx(ar, "start")?)?, "end": py_int(idx(ar, "end")?)?})
    } else {
        Value::Null
    };
    let ti = dict_or_empty(trace_identity.unwrap_or(&NULL))?;
    Ok(obj(vec![
        ("schema", json!(INVESTIGATION_SCHEMA)),
        ("title", json!(strip(title))),
        ("trace_identity", Value::Object(ti)),
        ("analysis_range", rng),
        ("bookmarks", json!([])),
        ("links", json!([])),
        ("conclusion", json!("")),
        ("unresolved_questions", json!([])),
        ("status", json!(NB_STATUS_OPEN)),
        ("updated_at", json!("")),
        ("next_seq", json!(1)),
    ]))
}

/// `new_investigation(*, title="", trace_identity=None, analysis_range=None)`.
/// `analysis_range` is `{"start", "end"}` (ints). Fallback when Python would
/// raise (a range with `start` but no / a non-integer `end`): the range is
/// dropped.
pub fn new_investigation(title: &str, trace_identity: Option<&Value>, analysis_range: Option<&Value>) -> Value {
    try_new_investigation(title, trace_identity, analysis_range)
        .or_else(|_| try_new_investigation(title, trace_identity, None))
        .unwrap_or_else(|_| empty_investigation())
}

/// `new_investigation()` with every default.
pub(crate) fn empty_investigation() -> Value {
    try_new_investigation("", None, None).expect("defaults never raise")
}

/// `_clone(inv)`.
pub(crate) fn clone_inv(inv: &Value) -> PyResult<Value> {
    if !inv.is_object() {
        return Ok(empty_investigation());
    }
    let mut out = inv.clone();
    let mut bms = Vec::new();
    for b in iter_or_empty(g(inv, "bookmarks"))? {
        bms.push(Value::Object(dict_of(&b)?));
    }
    for b in bms.iter_mut() {
        let mut refs = Vec::new();
        for r in iter_or_empty(g(b, "refs"))? {
            refs.push(Value::Object(dict_of(&r)?));
        }
        set(b, "refs", Value::Array(refs));
    }
    set(&mut out, "bookmarks", Value::Array(bms));
    let mut links = Vec::new();
    for l in iter_or_empty(g(inv, "links"))? {
        links.push(Value::Object(dict_of(&l)?));
    }
    set(&mut out, "links", Value::Array(links));
    let qs = iter_or_empty(g(inv, "unresolved_questions"))?;
    set(&mut out, "unresolved_questions", Value::Array(qs));
    let ti = dict_or_empty(g(inv, "trace_identity"))?;
    set(&mut out, "trace_identity", Value::Object(ti));
    Ok(out)
}

/// The bookmark list of a cloned investigation.
pub(crate) fn bms_mut(out: &mut Value) -> &mut Vec<Value> {
    match out.get_mut("bookmarks") {
        Some(Value::Array(a)) => a,
        _ => unreachable!("clone_inv always sets a bookmark list"),
    }
}

fn links_mut(out: &mut Value) -> &mut Vec<Value> {
    match out.get_mut("links") {
        Some(Value::Array(a)) => a,
        _ => unreachable!("clone_inv always sets a link list"),
    }
}

/// `normalize_ref(ref)` — see [`normalize_ref`].
pub fn try_normalize_ref(r: &Value) -> PyResult<Option<Value>> {
    if !r.is_object() {
        return Ok(None);
    }
    let kind = lower(strip(&s_or(g(r, "kind"))));
    if !REF_KINDS.contains(&kind.as_str()) {
        return Ok(None);
    }
    let mut out = obj(vec![("kind", json!(kind)), ("label", json!(strip(&s_or(g(r, "label")))))]);
    if kind == REF_FINDING {
        set(&mut out, "rule_id", json!(strip(&s_chain(r, &["rule_id", "id"], ""))));
    } else if kind == REF_METRIC {
        set(&mut out, "metric", json!(strip(&s_chain(r, &["metric", "label"], ""))));
    } else if kind == REF_ENTITY {
        set(&mut out, "entity", json!(strip(&s_chain(r, &["entity", "label"], ""))));
    } else {
        let rng = g(r, "range");
        if rng.is_object() && not_none(g(rng, "start")) && not_none(g(rng, "end")) {
            let range = json!({"start": py_int(idx(rng, "start")?)?, "end": py_int(idx(rng, "end")?)?});
            set(&mut out, "range", range);
        }
        if not_none(g(r, "time")) {
            // `int(float(t))` inside `except (TypeError, ValueError)`.
            if let Ok(x) = py_float(g(r, "time")) {
                match float_to_int(x) {
                    Ok(t) => set(&mut out, "time", json!(t)),
                    Err(PyErr::OverflowError) => return Err(PyErr::OverflowError),
                    Err(_) => {}
                }
            }
        }
    }
    Ok(Some(out))
}

/// `normalize_ref(ref)`: a valid `{kind, label, rule_id|metric|entity|range,
/// time}` reference or `None` (also the fallback when Python would raise on
/// a non-integer range).
pub fn normalize_ref(r: &Value) -> Option<Value> {
    try_normalize_ref(r).unwrap_or(None)
}

/// `[r for r in (normalize_ref(x) for x in (refs or [])) if r]`.
pub(crate) fn clean_refs(refs: &Value) -> PyResult<Vec<Value>> {
    let mut out = Vec::new();
    for x in iter_or_empty(refs)? {
        if let Some(r) = try_normalize_ref(&x)? {
            out.push(r);
        }
    }
    Ok(out)
}

/// `add_bookmark(inv, ...)` — see [`add_bookmark`].
pub fn try_add_bookmark(
    inv: &Value,
    type_: &str,
    title: &str,
    note: &str,
    refs: Option<&Value>,
    bookmark_id: &str,
    evidence: Option<&Value>,
) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let mut btype = lower(strip(type_));
    if !BOOKMARK_TYPES.contains(&btype.as_str()) {
        btype = BM_OBSERVATION.to_string();
    }
    let mut used: HashSet<String> = bms_mut(&mut out).iter().map(|b| pystr(g(b, "id"))).collect();
    let mut bid = strip(bookmark_id).to_string();
    if bid.is_empty() || used.contains(&bid) {
        bid = slug(&format!("{btype}-{title}"), &mut used, "bm");
    } else {
        used.insert(bid.clone());
    }
    let ns = g(&out, "next_seq");
    let seq = if truthy(ns) { py_int(ns)? } else { 1 };
    set(&mut out, "next_seq", json!(seq.saturating_add(1)));
    let refs = clean_refs(refs.unwrap_or(&NULL))?;
    let t = strip(title);
    let mut row = obj(vec![
        ("id", json!(bid)),
        ("type", json!(btype)),
        ("title", json!(if t.is_empty() { label(BOOKMARK_TYPE_LABELS, &btype).unwrap_or("") } else { t })),
        ("note", json!(note)),
        ("refs", Value::Array(refs.clone())),
        ("seq", json!(seq)),
    ]);
    if let Some(ev) = evidence.filter(|e| !e.is_null()) {
        if EVIDENCE_BOOKMARK_TYPES.contains(&btype.as_str()) {
            if let Some(card) = try_normalize_evidence_card(ev, Some(&Value::Array(refs)))? {
                set(&mut row, "evidence", card);
            }
        }
    }
    bms_mut(&mut out).push(row);
    Ok(out)
}

/// `add_bookmark(inv, *, type, title, note="", refs=None, bookmark_id="",
/// evidence=None)`: append one bookmark (unknown `type_` → observation; an
/// empty / duplicate `bookmark_id` gets a slug of `"{type}-{title}"`). Fallback
/// when Python would raise (malformed `inv` / refs / card): `inv` unchanged.
pub fn add_bookmark(
    inv: &Value,
    type_: &str,
    title: &str,
    note: &str,
    refs: Option<&Value>,
    bookmark_id: &str,
    evidence: Option<&Value>,
) -> Value {
    try_add_bookmark(inv, type_, title, note, refs, bookmark_id, evidence).unwrap_or_else(|_| unchanged(inv))
}

/// The infallible wrappers' "edit failed" result: the input as-is (a
/// non-dict input becomes a fresh investigation, like `_clone`).
pub(crate) fn unchanged(inv: &Value) -> Value {
    if inv.is_object() {
        inv.clone()
    } else {
        empty_investigation()
    }
}

/// Keyword arguments of `add_evidence` (Python defaults via `Default`).
#[derive(Clone, Debug)]
pub struct AddEvidenceArgs<'a> {
    pub title: &'a str,
    /// default `""`
    pub note: &'a str,
    /// default `BM_SUPPORTING`
    pub role: &'a str,
    /// default `EV_SOURCE_USER`
    pub source: &'a str,
    /// default `""`
    pub kind: &'a str,
    /// default `EV_AUTHOR_USER`
    pub author: &'a str,
    /// default `None`
    pub refs: Option<&'a Value>,
    pub task: &'a str,
    pub core: &'a str,
    /// default `None` (`Value::Null`)
    pub value: &'a Value,
    pub unit: &'a str,
    /// default `None`; `{"start", "end"}`
    pub scope: Option<&'a Value>,
    pub trace_id: &'a str,
    pub hypothesis_id: &'a str,
    pub created_at: &'a str,
    pub bookmark_id: &'a str,
}

impl Default for AddEvidenceArgs<'_> {
    fn default() -> Self {
        AddEvidenceArgs {
            title: "",
            note: "",
            role: BM_SUPPORTING,
            source: EV_SOURCE_USER,
            kind: "",
            author: EV_AUTHOR_USER,
            refs: None,
            task: "",
            core: "",
            value: &NULL,
            unit: "",
            scope: None,
            trace_id: "",
            hypothesis_id: "",
            created_at: "",
            bookmark_id: "",
        }
    }
}

/// `add_evidence(inv, ...)` — see [`add_evidence`].
pub fn try_add_evidence(inv: &Value, a: &AddEvidenceArgs) -> PyResult<Value> {
    let mut r = lower(strip(a.role));
    if !EVIDENCE_BOOKMARK_TYPES.contains(&r.as_str()) {
        r = BM_SUPPORTING.to_string();
    }
    let ev = obj(vec![
        ("source", json!(a.source)),
        ("kind", json!(a.kind)),
        ("author", json!(a.author)),
        ("task", json!(a.task)),
        ("core", json!(a.core)),
        ("value", a.value.clone()),
        ("unit", json!(a.unit)),
        ("scope", a.scope.cloned().unwrap_or(Value::Null)),
        ("trace_id", json!(a.trace_id)),
        ("hypothesis_id", json!(a.hypothesis_id)),
        ("created_at", json!(a.created_at)),
        ("updated_at", json!(a.created_at)),
    ]);
    try_add_bookmark(inv, &r, a.title, a.note, a.refs, a.bookmark_id, Some(&ev))
}

/// `add_evidence(inv, *, title, note="", role=BM_SUPPORTING,
/// source=EV_SOURCE_USER, kind="", author=EV_AUTHOR_USER, refs=None, task="",
/// core="", value=None, unit="", scope=None, trace_id="", hypothesis_id="",
/// created_at="", bookmark_id="")`: a structured evidence card (a bookmark
/// with an `evidence` dict); `role` outside the evidence types → supporting.
/// Fallback when Python would raise: `inv` unchanged.
pub fn add_evidence(inv: &Value, args: &AddEvidenceArgs) -> Value {
    try_add_evidence(inv, args).unwrap_or_else(|_| unchanged(inv))
}

/// `update_evidence_explanation(...)` — see [`update_evidence_explanation`].
pub fn try_update_evidence_explanation(inv: &Value, bookmark_id: &str, note: &str, updated_at: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let bid = strip(bookmark_id);
    for b in bms_mut(&mut out).iter_mut() {
        if pystr(g(b, "id")) != bid {
            continue;
        }
        set(b, "note", json!(note));
        if !updated_at.is_empty() {
            if let Some(ev @ Value::Object(_)) = b.get_mut("evidence") {
                set(ev, "updated_at", json!(updated_at));
            }
        }
        break;
    }
    Ok(out)
}

/// `update_evidence_explanation(inv, bookmark_id, note, *, updated_at="")`:
/// edit only the explanation text of an evidence card. Fallback: `inv`
/// unchanged.
pub fn update_evidence_explanation(inv: &Value, bookmark_id: &str, note: &str, updated_at: &str) -> Value {
    try_update_evidence_explanation(inv, bookmark_id, note, updated_at).unwrap_or_else(|_| unchanged(inv))
}

/// `apply_evidence_edit(...)` — see [`apply_evidence_edit`].
pub fn try_apply_evidence_edit(
    inv: &Value,
    bookmark_id: &str,
    changes: Option<&Value>,
    updated_at: &str,
) -> PyResult<(Value, Vec<String>)> {
    let mut out = clone_inv(inv)?;
    let bid = strip(bookmark_id);
    let mut rejected = Vec::new();
    for b in bms_mut(&mut out).iter_mut() {
        if pystr(g(b, "id")) != bid {
            continue;
        }
        let card = match g(b, "evidence") {
            c @ Value::Object(_) => c.clone(),
            _ => json!({}),
        };
        let (allowed, rej) = try_guard_evidence_changes(&card, changes)?;
        rejected = rej;
        let mut allowed = match allowed {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        if let Some(n) = allowed.shift_remove("note") {
            set(b, "note", json!(s_or(&n)));
        }
        if !allowed.is_empty() {
            let mut merged = card.clone();
            if let Value::Object(m) = &mut merged {
                for (k, v) in allowed {
                    m.insert(k, v);
                }
            }
            let refs = g(b, "refs").clone();
            let ev = try_normalize_evidence_card(&merged, Some(&refs))?.unwrap_or(Value::Null);
            set(b, "evidence", ev);
        }
        if !updated_at.is_empty() {
            if let Some(ev @ Value::Object(_)) = b.get_mut("evidence") {
                set(ev, "updated_at", json!(updated_at));
            }
        }
        break;
    }
    Ok((out, rejected))
}

/// `apply_evidence_edit(inv, bookmark_id, changes, *, updated_at="") ->
/// (inv, rejected_fields)`: merge card `changes` for one evidence bookmark;
/// protected fields of a measured card are dropped and named. Fallback:
/// `(inv unchanged, [])`.
pub fn apply_evidence_edit(
    inv: &Value,
    bookmark_id: &str,
    changes: Option<&Value>,
    updated_at: &str,
) -> (Value, Vec<String>) {
    try_apply_evidence_edit(inv, bookmark_id, changes, updated_at).unwrap_or_else(|_| (unchanged(inv), Vec::new()))
}

/// `update_bookmark(...)` — see [`update_bookmark`].
pub fn try_update_bookmark(inv: &Value, bookmark_id: &str, changes: &Value) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let bid = strip(bookmark_id);
    for b in bms_mut(&mut out).iter_mut() {
        if pystr(g(b, "id")) != bid {
            continue;
        }
        if has_key(changes, "type") {
            let t = lower(strip(&s_or(g(changes, "type"))));
            if BOOKMARK_TYPES.contains(&t.as_str()) {
                set(b, "type", json!(t));
            }
        }
        if has_key(changes, "title") {
            let t = strip(&s_or(g(changes, "title"))).to_string();
            let v = if t.is_empty() { idx(b, "title")?.clone() } else { json!(t) };
            set(b, "title", v);
        }
        if has_key(changes, "note") {
            set(b, "note", json!(s_or(g(changes, "note"))));
        }
        if has_key(changes, "refs") {
            let r = clean_refs(g(changes, "refs"))?;
            set(b, "refs", Value::Array(r));
        }
        break;
    }
    Ok(out)
}

/// `update_bookmark(inv, bookmark_id, **changes)`: `changes` is the kwargs
/// dict (`type` / `title` / `note` / `refs`; other keys are ignored).
/// Fallback: `inv` unchanged.
pub fn update_bookmark(inv: &Value, bookmark_id: &str, changes: &Value) -> Value {
    try_update_bookmark(inv, bookmark_id, changes).unwrap_or_else(|_| unchanged(inv))
}

/// `remove_bookmark(inv, bookmark_id)` — see [`remove_bookmark`].
pub fn try_remove_bookmark(inv: &Value, bookmark_id: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let bid = strip(bookmark_id).to_string();
    bms_mut(&mut out).retain(|b| pystr(g(b, "id")) != bid);
    links_mut(&mut out).retain(|l| pystr(g(l, "from")) != bid && pystr(g(l, "to")) != bid);
    Ok(out)
}

/// `remove_bookmark(inv, bookmark_id)`: drop the bookmark and its links.
/// Fallback: `inv` unchanged.
pub fn remove_bookmark(inv: &Value, bookmark_id: &str) -> Value {
    try_remove_bookmark(inv, bookmark_id).unwrap_or_else(|_| unchanged(inv))
}

/// `_bookmark_sort_key(b)`.
fn sort_key(b: &Value) -> (i64, String) {
    let s = g(b, "seq");
    let seq = if truthy(s) { py_int(s).unwrap_or(0) } else { 0 };
    (seq, pystr(g(b, "id")))
}

/// `move_bookmark(...)` — see [`move_bookmark`].
pub fn try_move_bookmark(inv: &Value, bookmark_id: &str, delta: i64, within: Option<&[&str]>) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let bid = strip(bookmark_id).to_string();
    let bms = bms_mut(&mut out);
    let mut sibs: Vec<usize> = match within.filter(|w| !w.is_empty()) {
        Some(w) => (0..bms.len()).filter(|&i| w.contains(&pystr(g(&bms[i], "type")).as_str())).collect(),
        None => (0..bms.len()).collect(),
    };
    sibs.sort_by_cached_key(|&i| sort_key(&bms[i]));
    let Some(pos) = sibs.iter().position(|&i| pystr(g(&bms[i], "id")) == bid) else {
        return Ok(out);
    };
    let step: i64 = delta.signum();
    let npos = pos as i64 + step;
    if step == 0 || npos < 0 || npos >= sibs.len() as i64 {
        return Ok(out);
    }
    let (ia, ib) = (sibs[pos], sibs[npos as usize]);
    let seq_of = |b: &Value| -> PyResult<i64> {
        let s = g(b, "seq");
        if truthy(s) {
            py_int(s)
        } else {
            Ok(0)
        }
    };
    let (sa, mut sb) = match (seq_of(&bms[ia]), seq_of(&bms[ib])) {
        (Ok(a), Ok(b)) => (a, b),
        _ => (0, 0),
    };
    if sa == sb {
        sb = sa + step;
    }
    set(&mut bms[ia], "seq", json!(sb));
    set(&mut bms[ib], "seq", json!(sa));
    bms.sort_by_cached_key(sort_key);
    Ok(out)
}

/// `move_bookmark(inv, bookmark_id, delta, *, within=None)`: swap `seq` with
/// the previous / next sibling (`within` restricts siblings to those
/// bookmark types, e.g. `Some(EVIDENCE_BOOKMARK_TYPES)`), then re-sort.
/// Fallback: `inv` unchanged.
pub fn move_bookmark(inv: &Value, bookmark_id: &str, delta: i64, within: Option<&[&str]>) -> Value {
    try_move_bookmark(inv, bookmark_id, delta, within).unwrap_or_else(|_| unchanged(inv))
}

/// `link_bookmarks(...)` — see [`link_bookmarks`].
pub fn try_link_bookmarks(inv: &Value, from_id: &str, to_id: &str, relation: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let (a, b) = (strip(from_id).to_string(), strip(to_id).to_string());
    let rel0 = if relation.is_empty() { "relates" } else { relation };
    let mut rel = lower(strip(rel0));
    if !LINK_RELATIONS.contains(&rel.as_str()) {
        rel = "relates".into();
    }
    let ids: HashSet<String> = bms_mut(&mut out).iter().map(|x| pystr(g(x, "id"))).collect();
    if a == b || !ids.contains(&a) || !ids.contains(&b) {
        return Ok(out);
    }
    let links = links_mut(&mut out);
    for l in links.iter_mut() {
        if pystr(g(l, "from")) == a && pystr(g(l, "to")) == b {
            set(l, "relation", json!(rel));
            return Ok(out);
        }
    }
    links.push(json!({"from": a, "to": b, "relation": rel}));
    Ok(out)
}

/// `link_bookmarks(inv, from_id, to_id, relation="relates")`: add (or
/// re-label) a link between two existing bookmarks. Fallback: `inv` unchanged.
pub fn link_bookmarks(inv: &Value, from_id: &str, to_id: &str, relation: &str) -> Value {
    try_link_bookmarks(inv, from_id, to_id, relation).unwrap_or_else(|_| unchanged(inv))
}

/// `unlink_bookmarks(inv, from_id, to_id)` — see [`unlink_bookmarks`].
pub fn try_unlink_bookmarks(inv: &Value, from_id: &str, to_id: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let (a, b) = (strip(from_id).to_string(), strip(to_id).to_string());
    links_mut(&mut out).retain(|l| !(pystr(g(l, "from")) == a && pystr(g(l, "to")) == b));
    Ok(out)
}

/// `unlink_bookmarks(inv, from_id, to_id)`. Fallback: `inv` unchanged.
pub fn unlink_bookmarks(inv: &Value, from_id: &str, to_id: &str) -> Value {
    try_unlink_bookmarks(inv, from_id, to_id).unwrap_or_else(|_| unchanged(inv))
}

/// `set_conclusion(inv, text)` — see [`set_conclusion`].
pub fn try_set_conclusion(inv: &Value, text: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    set(&mut out, "conclusion", json!(strip(text)));
    Ok(out)
}

/// `set_conclusion(inv, text)`. Fallback: `inv` unchanged.
pub fn set_conclusion(inv: &Value, text: &str) -> Value {
    try_set_conclusion(inv, text).unwrap_or_else(|_| unchanged(inv))
}

fn questions_mut(out: &mut Value) -> &mut Vec<Value> {
    match out.get_mut("unresolved_questions") {
        Some(Value::Array(a)) => a,
        _ => unreachable!("clone_inv always sets a question list"),
    }
}

/// `add_unresolved_question(inv, text)` — see [`add_unresolved_question`].
pub fn try_add_unresolved_question(inv: &Value, text: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let q = strip(text).to_string();
    let qs = questions_mut(&mut out);
    if !q.is_empty() && !qs.iter().any(|x| eq_str(x, &q)) {
        qs.push(json!(q));
    }
    Ok(out)
}

/// `add_unresolved_question(inv, text)` (stripped, de-duplicated). Fallback:
/// `inv` unchanged.
pub fn add_unresolved_question(inv: &Value, text: &str) -> Value {
    try_add_unresolved_question(inv, text).unwrap_or_else(|_| unchanged(inv))
}

/// `remove_unresolved_question(inv, text)` — see [`remove_unresolved_question`].
pub fn try_remove_unresolved_question(inv: &Value, text: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let q = strip(text).to_string();
    questions_mut(&mut out).retain(|x| !eq_str(x, &q));
    Ok(out)
}

/// `remove_unresolved_question(inv, text)`. Fallback: `inv` unchanged.
pub fn remove_unresolved_question(inv: &Value, text: &str) -> Value {
    try_remove_unresolved_question(inv, text).unwrap_or_else(|_| unchanged(inv))
}

// ---------------------------------------------------------------------------
// Durable status
// ---------------------------------------------------------------------------

/// `derive_status(inv)` — see [`derive_status`].
pub fn try_derive_status(inv: &Value) -> PyResult<&'static str> {
    let empty = json!({});
    let inv = if inv.is_object() { inv } else { &empty };
    let mut types = Vec::new();
    for b in iter_or_empty(g(inv, "bookmarks"))? {
        if b.is_object() {
            types.push(s_or(g(&b, "type")));
        }
    }
    let has = |t: &str| types.iter().any(|x| x == t);
    let has_hypothesis = has(BM_HYPOTHESIS);
    let has_evidence = types.iter().any(|t| t == BM_SUPPORTING || t == BM_VERIFICATION);
    let has_conclusion = !strip(&s_or(g(inv, "conclusion"))).is_empty() || has(BM_CONCLUSION);
    let has_open = truthy(g(inv, "unresolved_questions"));
    Ok(if has_conclusion {
        NB_STATUS_READY
    } else if (has_hypothesis && !has_evidence) || has_open {
        NB_STATUS_NEEDS_EVIDENCE
    } else {
        NB_STATUS_OPEN
    })
}

/// `derive_status(inv)`: best-effort durable status for an upgraded
/// investigation (never `closed`). Fallback: `"open"`.
pub fn derive_status(inv: &Value) -> &'static str {
    try_derive_status(inv).unwrap_or(NB_STATUS_OPEN)
}

/// `set_status(inv, status, *, updated_at="")` — see [`set_status`].
pub fn try_set_status(inv: &Value, status: &str, updated_at: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    let s = lower(strip(status));
    let s = if NOTEBOOK_STATUSES.contains(&s.as_str()) { s } else { NB_STATUS_OPEN.to_string() };
    set(&mut out, "status", json!(s));
    if !updated_at.is_empty() {
        set(&mut out, "updated_at", json!(updated_at));
    }
    Ok(out)
}

/// `set_status(inv, status, *, updated_at="")` (unknown status → open).
/// Fallback: `inv` unchanged.
pub fn set_status(inv: &Value, status: &str, updated_at: &str) -> Value {
    try_set_status(inv, status, updated_at).unwrap_or_else(|_| unchanged(inv))
}

/// `touch_investigation(inv, updated_at)` — see [`touch_investigation`].
pub fn try_touch_investigation(inv: &Value, updated_at: &str) -> PyResult<Value> {
    let mut out = clone_inv(inv)?;
    set(&mut out, "updated_at", json!(updated_at));
    Ok(out)
}

/// `touch_investigation(inv, updated_at)`: stamp the caller-supplied time.
/// Fallback: `inv` unchanged.
pub fn touch_investigation(inv: &Value, updated_at: &str) -> Value {
    try_touch_investigation(inv, updated_at).unwrap_or_else(|_| unchanged(inv))
}

/// `migrate_investigation(inv)` — see [`migrate_investigation`].
pub fn try_migrate_investigation(inv: &Value) -> PyResult<Value> {
    let mut inv = inv.clone();
    let stored = lower(strip(&s_or(get(&inv, "status")?)));
    let status = if NOTEBOOK_STATUSES.contains(&stored.as_str()) {
        stored
    } else {
        try_derive_status(&inv)?.to_string()
    };
    set(&mut inv, "status", json!(status));
    let ua = s_or(g(&inv, "updated_at"));
    set(&mut inv, "updated_at", json!(ua));
    let bms_v = g(&inv, "bookmarks").clone();
    let items = iter_or_empty(&bms_v)?;
    let is_list = bms_v.is_array();
    let mut new_cards: Vec<(usize, Value)> = Vec::new();
    for (i, b) in items.iter().enumerate() {
        if !b.is_object() {
            continue;
        }
        if !in_strs(g(b, "type"), EVIDENCE_BOOKMARK_TYPES) || g(b, "evidence").is_object() {
            continue;
        }
        let refs = {
            let r = g(b, "refs");
            if truthy(r) {
                r.clone()
            } else {
                json!([])
            }
        };
        let m = measured_ref(&refs)?;
        let src = if m.is_empty() { EV_SOURCE_USER } else { m };
        let ti = g(&inv, "trace_identity");
        let ti = if truthy(ti) { ti } else { &NULL };
        let hash = if ti.is_null() { String::new() } else { s_or(get(ti, "hash")?) };
        let card = obj(vec![
            ("source", json!(src)),
            ("kind", json!(if src != EV_SOURCE_USER { EV_KIND_MEASURED } else { "" })),
            ("author", json!(EV_AUTHOR_USER)),
            ("trace_id", json!(hash)),
        ]);
        let c = try_normalize_evidence_card(&card, Some(&refs))?.unwrap_or(Value::Null);
        new_cards.push((i, c));
    }
    if is_list {
        if let Some(Value::Array(a)) = inv.get_mut("bookmarks") {
            for (i, c) in new_cards {
                set(&mut a[i], "evidence", c);
            }
        }
    }
    set(&mut inv, "schema", json!(INVESTIGATION_SCHEMA));
    Ok(inv)
}

/// `migrate_investigation(inv)`: bring a normalised investigation dict up to
/// the current schema (derived status for schema/1, provenance cards on
/// legacy evidence bookmarks). Returns a new dict (Python mutates and
/// returns its argument). Fallback: `inv` unchanged.
pub fn migrate_investigation(inv: &Value) -> Value {
    try_migrate_investigation(inv).unwrap_or_else(|_| inv.clone())
}

// ---------------------------------------------------------------------------
// Serialisation
// ---------------------------------------------------------------------------

/// `dump_investigation(inv)` — see [`dump_investigation`].
pub fn try_dump_investigation(inv: &Value) -> PyResult<String> {
    let v = try_load_investigation(inv)?;
    Ok(dump_sorted(&v))
}

/// `json.dumps(v, sort_keys=True, indent=2)`.
pub(crate) fn dump_sorted(v: &Value) -> String {
    use crate::ai::pyjson::{dumps, Opts};
    dumps(&sort_keys_deep(v), Opts { compact: false, indent: Some(2), ensure_ascii: true })
}

/// `dump_investigation(inv)`: `json.dumps(load_investigation(inv),
/// sort_keys=True, indent=2)` (ASCII-escaped). Fallback: the dump of the
/// fallback [`load_investigation`].
pub fn dump_investigation(inv: &Value) -> String {
    dump_sorted(&load_investigation(inv))
}

/// `parse_investigation_file(text)`: the investigation in the text of an
/// exported file. [`load_investigation`] makes an empty notebook of whatever it
/// can't read. Before one replaces the user's own, this gives an error instead.
pub fn parse_investigation_file(text: &str) -> Result<Value, String> {
    let raw = crate::ai::pyjson::loads(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("The file is damaged or not JSON ({e})."))?;
    let known = match raw.get("schema") {
        Some(s) => pystr(s).starts_with("btf-viewer-investigation/"),
        // Written by hand; the bookmarks of a session have no type.
        None => raw.get("bookmarks").and_then(Value::as_array).is_some_and(|rows| {
            let typed = |b: &Value| b.get("type").and_then(Value::as_str).is_some_and(|t| BOOKMARK_TYPES.contains(&t));
            !rows.is_empty() && rows.iter().all(typed)
        }),
    };
    if !known {
        return Err("The file is not an investigation.".into());
    }
    try_load_investigation(&raw).map_err(|_| "The investigation in the file is damaged.".into())
}

/// `load_investigation(raw)` — see [`load_investigation`].
pub fn try_load_investigation(raw: &Value) -> PyResult<Value> {
    let parsed;
    let mut raw = raw;
    if let Value::String(text) = raw {
        parsed = json_loads(text).unwrap_or_else(|| json!({}));
        raw = &parsed;
    }
    let empty = json!({});
    if !raw.is_object() {
        raw = &empty;
    }
    let ti = g(raw, "trace_identity");
    let ar = g(raw, "analysis_range");
    let base = try_new_investigation(
        &s_or(g(raw, "title")),
        Some(if ti.is_object() { ti } else { &empty }),
        if ar.is_object() { Some(ar) } else { None },
    )?;
    let mut used: HashSet<String> = HashSet::new();
    let mut bookmarks: Vec<Value> = Vec::new();
    let mut max_seq: i64 = 0;
    for b in iter_or_empty(g(raw, "bookmarks"))? {
        if !b.is_object() {
            continue;
        }
        let mut btype = lower(strip(&s_or(g(&b, "type"))));
        if !BOOKMARK_TYPES.contains(&btype.as_str()) {
            btype = BM_OBSERVATION.to_string();
        }
        let mut bid = strip(&s_or(g(&b, "id"))).to_string();
        if bid.is_empty() || used.contains(&bid) {
            bid = slug(&format!("{btype}-{}", s_or(g(&b, "title"))), &mut used, "bm");
        } else {
            used.insert(bid.clone());
        }
        let s = g(&b, "seq");
        let seq = if truthy(s) {
            match py_int(s) {
                Ok(x) => x,
                Err(PyErr::TypeError | PyErr::ValueError) => 0,
                Err(e) => return Err(e),
            }
        } else {
            0
        };
        max_seq = max_seq.max(seq);
        let refs = clean_refs(g(&b, "refs"))?;
        let t = strip(&s_or(g(&b, "title"))).to_string();
        let mut row = obj(vec![
            ("id", json!(bid)),
            ("type", json!(btype)),
            ("title", json!(if t.is_empty() { label(BOOKMARK_TYPE_LABELS, &btype).unwrap_or("").to_string() } else { t })),
            ("note", json!(s_or(g(&b, "note")))),
            ("refs", Value::Array(refs.clone())),
            ("seq", json!(if seq != 0 { seq } else { bookmarks.len() as i64 + 1 })),
        ]);
        let ev = g(&b, "evidence");
        if ev.is_object() && EVIDENCE_BOOKMARK_TYPES.contains(&btype.as_str()) {
            if let Some(card) = try_normalize_evidence_card(ev, Some(&Value::Array(refs)))? {
                set(&mut row, "evidence", card);
            }
        }
        bookmarks.push(row);
    }
    bookmarks.sort_by_cached_key(|b| (b["seq"].as_i64().unwrap_or(0), b["id"].as_str().unwrap_or("").to_string()));
    let ids: HashSet<String> = bookmarks.iter().map(|b| b["id"].as_str().unwrap_or("").to_string()).collect();
    let mut links = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for l in iter_or_empty(g(raw, "links"))? {
        if !l.is_object() {
            continue;
        }
        let (a, b) = (s_or(g(&l, "from")), s_or(g(&l, "to")));
        let r = g(&l, "relation");
        let mut rel = lower(strip(&if truthy(r) { pystr(r) } else { "relates".to_string() }));
        if !LINK_RELATIONS.contains(&rel.as_str()) {
            rel = "relates".into();
        }
        if ids.contains(&a) && ids.contains(&b) && a != b && !seen.contains(&(a.clone(), b.clone())) {
            seen.insert((a.clone(), b.clone()));
            links.push(json!({"from": a, "to": b, "relation": rel}));
        }
    }
    let mut out = raw.clone();
    if let (Value::Object(o), Value::Object(bm)) = (&mut out, &base) {
        for (k, v) in bm {
            o.insert(k.clone(), v.clone());
        }
    }
    set(&mut out, "bookmarks", Value::Array(bookmarks));
    set(&mut out, "links", Value::Array(links));
    set(&mut out, "conclusion", json!(strip(&s_or(g(raw, "conclusion")))));
    let mut qs = Vec::new();
    for q in iter_or_empty(g(raw, "unresolved_questions"))? {
        let t = strip(&pystr(&q)).to_string();
        if !t.is_empty() {
            qs.push(json!(t));
        }
    }
    set(&mut out, "unresolved_questions", Value::Array(qs));
    let st = g(raw, "status");
    set(&mut out, "status", if truthy(st) { st.clone() } else { json!("") });
    set(&mut out, "updated_at", json!(s_or(g(raw, "updated_at"))));
    set(&mut out, "next_seq", json!(1i64.max(max_seq.saturating_add(1))));
    set(&mut out, "schema", json!(INVESTIGATION_SCHEMA));
    try_migrate_investigation(&out)
}

/// `load_investigation(raw)`: coerce a dict — or JSON text passed as a
/// `Value::String` — to a valid investigation (unknown top-level keys kept).
/// See also [`load_investigation_str`]. Fallback when Python would raise (an
/// `analysis_range` with `start` but no / a non-integer `end`, a
/// non-integer ref range or card scope, a non-iterable list field): the
/// investigation is loaded again without the offending `analysis_range`,
/// else a fresh `new_investigation()`.
pub fn load_investigation(raw: &Value) -> Value {
    match try_load_investigation(raw) {
        Ok(v) => v,
        Err(_) => {
            if let Value::Object(m) = raw {
                let mut m2 = m.clone();
                m2.shift_remove("analysis_range");
                if let Ok(v) = try_load_investigation(&Value::Object(m2)) {
                    return v;
                }
            }
            empty_investigation()
        }
    }
}

/// `load_investigation(text)` for JSON text (invalid JSON → empty).
pub fn load_investigation_str(text: &str) -> Value {
    load_investigation(&Value::String(text.to_string()))
}
