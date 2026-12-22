//! Undo / redo snapshot stack (`investigation_notebook.py`).
use super::model::try_load_investigation;
use super::py::*;
use serde_json::{json, Value};

/// `empty_notebook_history()`: `{"stack": [], "index": -1}`.
pub fn empty_notebook_history() -> Value {
    json!({"stack": [], "index": -1})
}

/// `dict(history or empty_notebook_history())`.
fn hist_copy(history: Option<&Value>) -> PyResult<Value> {
    match history {
        Some(h) if truthy(h) => Ok(Value::Object(dict_of(h)?)),
        _ => Ok(empty_notebook_history()),
    }
}

/// `_hist_index(out)`.
fn hist_index(out: &Value) -> PyResult<i64> {
    let raw = g(out, "index");
    if raw.is_null() {
        Ok(-1)
    } else {
        py_int(raw)
    }
}

/// Python `stack[-n:]`.
fn tail(stack: Vec<Value>, n: i64) -> Vec<Value> {
    let len = stack.len() as i64;
    let start = if -n < 0 { (len - n).max(0) } else { -n };
    let start = start.min(len) as usize;
    stack.into_iter().skip(start).collect()
}

/// `push_notebook_state(history, inv, *, limit=100)` — see [`push_notebook_state`].
pub fn try_push_notebook_state(history: Option<&Value>, inv: &Value, limit: i64) -> PyResult<Value> {
    let mut out = hist_copy(history)?;
    let mut stack = Vec::new();
    for s in iter_or_empty(g(&out, "stack"))? {
        stack.push(Value::Object(dict_of(&s)?));
    }
    let idx = hist_index(&out)?;
    if 0 <= idx && idx < stack.len() as i64 - 1 {
        stack.truncate(idx as usize + 1);
    }
    let snap = sort_keys_deep(&try_load_investigation(inv)?);
    if stack.last().is_some_and(|last| py_eq(last, &snap)) {
        let n = stack.len() as i64;
        set(&mut out, "stack", Value::Array(stack));
        set(&mut out, "index", json!(n - 1));
        return Ok(out);
    }
    stack.push(snap);
    if stack.len() as i64 > limit.max(2) {
        stack = tail(stack, limit);
    }
    let n = stack.len() as i64;
    set(&mut out, "stack", Value::Array(stack));
    set(&mut out, "index", json!(n - 1));
    Ok(out)
}

/// `push_notebook_state(history, inv, *, limit=100)`: push the
/// `json.loads(dump_investigation(inv))` snapshot (truncating any redo tail;
/// an identical top snapshot is not pushed twice). `limit` default 100.
/// Fallback when Python would raise (malformed history): a fresh history
/// holding the snapshot.
pub fn push_notebook_state(history: Option<&Value>, inv: &Value, limit: i64) -> Value {
    try_push_notebook_state(history, inv, limit)
        .or_else(|_| try_push_notebook_state(None, inv, limit))
        .unwrap_or_else(|_| empty_notebook_history())
}

/// `notebook_undo(history)` — see [`notebook_undo`].
pub fn try_notebook_undo(history: Option<&Value>) -> PyResult<Value> {
    let mut out = hist_copy(history)?;
    let v = if truthy(g(&out, "stack")) { (hist_index(&out)? - 1).max(0) } else { -1 };
    set(&mut out, "index", json!(v));
    Ok(out)
}

/// `notebook_undo(history)`: move the cursor one snapshot back. Fallback:
/// an empty history.
pub fn notebook_undo(history: Option<&Value>) -> Value {
    try_notebook_undo(history).unwrap_or_else(|_| empty_notebook_history())
}

/// `notebook_redo(history)` — see [`notebook_redo`].
pub fn try_notebook_redo(history: Option<&Value>) -> PyResult<Value> {
    let mut out = hist_copy(history)?;
    let st = g(&out, "stack");
    let n = py_len_or_zero_list(st)? as i64;
    let v = (n - 1).min(hist_index(&out)? + 1);
    set(&mut out, "index", json!(v));
    Ok(out)
}

fn py_len_or_zero_list(v: &Value) -> PyResult<usize> {
    if truthy(v) {
        py_len(v)
    } else {
        Ok(0)
    }
}

/// `notebook_redo(history)`: move the cursor one snapshot forward. Fallback:
/// an empty history.
pub fn notebook_redo(history: Option<&Value>) -> Value {
    try_notebook_redo(history).unwrap_or_else(|_| empty_notebook_history())
}

/// `notebook_goto(history, index)` — see [`notebook_goto`].
pub fn try_notebook_goto(history: Option<&Value>, index: i64) -> PyResult<Value> {
    let mut out = hist_copy(history)?;
    let st = g(&out, "stack");
    if !truthy(st) {
        set(&mut out, "index", json!(-1));
        return Ok(out);
    }
    let n = py_len(st)? as i64;
    set(&mut out, "index", json!(index.min(n - 1).max(0)));
    Ok(out)
}

/// `notebook_goto(history, index)`: jump the cursor to an absolute snapshot
/// (clamped; never truncates). Fallback: an empty history.
pub fn notebook_goto(history: Option<&Value>, index: i64) -> Value {
    try_notebook_goto(history, index).unwrap_or_else(|_| empty_notebook_history())
}

/// `notebook_history_state(history)` — see [`notebook_history_state`].
pub fn try_notebook_history_state(history: Option<&Value>) -> PyResult<Value> {
    let out = hist_copy(history)?;
    let stack = iter_or_empty(g(&out, "stack"))?;
    let idx = hist_index(&out)?;
    let n = stack.len() as i64;
    let current = if 0 <= idx && idx < n { Value::Object(dict_of(&stack[idx as usize])?) } else { Value::Null };
    Ok(obj(vec![
        ("can_undo", json!(idx > 0)),
        ("can_redo", json!(0 <= idx && idx < n - 1)),
        ("current", current),
        ("count", json!(n)),
        ("index", json!(idx)),
    ]))
}

/// `notebook_history_state(history)`: `{can_undo, can_redo, current, count,
/// index}` (`current` is the snapshot at the cursor or `None`). Fallback:
/// the state of an empty history.
pub fn notebook_history_state(history: Option<&Value>) -> Value {
    try_notebook_history_state(history)
        .unwrap_or_else(|_| try_notebook_history_state(None).expect("empty history never raises"))
}
