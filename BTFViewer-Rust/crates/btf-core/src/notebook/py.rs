//! Python value semantics — *with Python's exceptions* — over
//! `serde_json::Value`, for the Investigation Notebook port.
//!
//! The Python model is duck-typed: `int(x)`, `dict(x)`, `for y in x`,
//! `k in x`, `d[k]` and `d.get(k)` raise on the wrong type. The `try_*`
//! notebook functions propagate a [`PyErr`] wherever Python would raise, so
//! a malformed input fails (or not) exactly like Python; the infallible
//! wrappers then pick a documented fallback.
use crate::ai::evidence::pyv;
use crate::ai::investigation::py::py_float_str;
use serde_json::{Map, Value};
use std::collections::HashSet;

/// The Python exception a call would raise (only its class is modelled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PyErr {
    TypeError,
    ValueError,
    KeyError,
    AttributeError,
    OverflowError,
    IndexError,
}

impl PyErr {
    /// The Python class name (`"KeyError"`, ...).
    pub fn name(self) -> &'static str {
        match self {
            PyErr::TypeError => "TypeError",
            PyErr::ValueError => "ValueError",
            PyErr::KeyError => "KeyError",
            PyErr::AttributeError => "AttributeError",
            PyErr::OverflowError => "OverflowError",
            PyErr::IndexError => "IndexError",
        }
    }
}

impl std::fmt::Display for PyErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::error::Error for PyErr {}

/// `Result` of a call that may raise like Python.
pub type PyResult<T> = Result<T, PyErr>;

pub(crate) static NULL: Value = Value::Null;

pub(crate) use crate::ai::truthy;
pub(crate) use crate::compare::pyfmt::{lower, strip};

/// Python `str(x)`.
pub(crate) fn pystr(v: &Value) -> String {
    pyv::pystr(v)
}

/// `str(x or "")`.
pub(crate) fn s_or(v: &Value) -> String {
    if truthy(v) {
        pystr(v)
    } else {
        String::new()
    }
}

/// `str(d.get(k1) or d.get(k2) or ... or default)`.
pub(crate) fn s_chain(d: &Value, keys: &[&str], default: &str) -> String {
    for k in keys {
        let v = g(d, k);
        if truthy(v) {
            return pystr(v);
        }
    }
    default.to_string()
}

/// `d.get(k)` for a value known to be a dict (a non-dict reads as empty).
pub(crate) fn g<'a>(d: &'a Value, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&NULL)
}

/// `d.get(k)`: `AttributeError` unless `d` is a dict; missing → `None`.
pub(crate) fn get<'a>(d: &'a Value, k: &str) -> PyResult<&'a Value> {
    match d {
        Value::Object(m) => Ok(m.get(k).unwrap_or(&NULL)),
        _ => Err(PyErr::AttributeError),
    }
}

/// `d[k]` for a string key: `KeyError` on a dict without `k`, `TypeError`
/// on anything else (a list / str index must be an int; `None[k]`).
pub(crate) fn idx<'a>(d: &'a Value, k: &str) -> PyResult<&'a Value> {
    match d {
        Value::Object(m) => m.get(k).ok_or(PyErr::KeyError),
        _ => Err(PyErr::TypeError),
    }
}

/// `k in d` for a dict (no error for a non-dict: callers check first).
pub(crate) fn has_key(d: &Value, k: &str) -> bool {
    d.as_object().is_some_and(|m| m.contains_key(k))
}

/// `d[k] = v` (keeps the position of an existing key, like a Python dict).
pub(crate) fn set(d: &mut Value, k: &str, v: Value) {
    if let Value::Object(m) = d {
        m.insert(k.to_string(), v);
    }
}

/// `x is not None`.
pub(crate) fn not_none(v: &Value) -> bool {
    !v.is_null()
}

/// `x == "s"`.
pub(crate) fn eq_str(v: &Value, s: &str) -> bool {
    matches!(v, Value::String(x) if x == s)
}

/// `x in ("a", "b", ...)` (tuple membership is `==`, so never raises).
pub(crate) fn in_strs(v: &Value, opts: &[&str]) -> bool {
    matches!(v, Value::String(x) if opts.contains(&x.as_str()))
}

/// Python `int(x)`.
///
/// Limitations: an integer outside `i64` (Python would return a big int)
/// raises `OverflowError`, and non-ASCII decimal digits in a string raise
/// `ValueError` (Python accepts them).
pub(crate) fn py_int(v: &Value) -> PyResult<i64> {
    match v {
        Value::Null | Value::Array(_) | Value::Object(_) => Err(PyErr::TypeError),
        Value::Bool(b) => Ok(*b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if n.is_u64() {
                Err(PyErr::OverflowError)
            } else {
                float_to_int(n.as_f64().unwrap_or(f64::NAN))
            }
        }
        Value::String(s) => pyv::py_int_str(s).ok_or(PyErr::ValueError),
    }
}

/// Python `int(f)` of a float.
pub(crate) fn float_to_int(x: f64) -> PyResult<i64> {
    if x.is_nan() {
        return Err(PyErr::ValueError);
    }
    if x.is_infinite() {
        return Err(PyErr::OverflowError);
    }
    let t = x.trunc();
    if (i64::MIN as f64..-(i64::MIN as f64)).contains(&t) {
        Ok(t as i64)
    } else {
        Err(PyErr::OverflowError)
    }
}

/// Python `float(x)`.
pub(crate) fn py_float(v: &Value) -> PyResult<f64> {
    match v {
        Value::Null | Value::Array(_) | Value::Object(_) => Err(PyErr::TypeError),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => py_float_str(s).ok_or(PyErr::ValueError),
    }
}

/// `for x in v` (no `or []`): a list yields its items, a str its
/// characters, a dict its keys; anything else raises `TypeError`.
pub(crate) fn iter_of(v: &Value) -> PyResult<Vec<Value>> {
    match v {
        Value::Array(a) => Ok(a.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        Value::Object(m) => Ok(m.keys().map(|k| Value::String(k.clone())).collect()),
        _ => Err(PyErr::TypeError),
    }
}

/// `for x in (v or [])` / `list(v or [])`.
pub(crate) fn iter_or_empty(v: &Value) -> PyResult<Vec<Value>> {
    if truthy(v) {
        iter_of(v)
    } else {
        Ok(Vec::new())
    }
}

/// A scalar dict key the way `json.dumps` writes a non-str key.
fn key_text(k: &Value) -> PyResult<String> {
    match k {
        Value::String(s) => Ok(s.clone()),
        Value::Null => Ok("null".into()),
        Value::Bool(b) => Ok(if *b { "true".into() } else { "false".into() }),
        Value::Number(_) => Ok(pystr(k)),
        _ => Err(PyErr::TypeError), // unhashable
    }
}

/// Python `dict(v)`: a dict copies; a list must hold 2-item iterables
/// (`[k, v]`, a 2-char str, a 2-key dict); anything else raises.
/// Non-str keys are stored as their `json.dumps` key text.
pub(crate) fn dict_of(v: &Value) -> PyResult<Map<String, Value>> {
    match v {
        Value::Object(m) => Ok(m.clone()),
        Value::Array(items) => {
            let mut out = Map::new();
            for it in items {
                let pair = iter_of(it)?;
                if pair.len() != 2 {
                    return Err(PyErr::ValueError);
                }
                out.insert(key_text(&pair[0])?, pair[1].clone());
            }
            Ok(out)
        }
        Value::String(s) => {
            if s.is_empty() {
                Ok(Map::new())
            } else {
                Err(PyErr::ValueError)
            }
        }
        _ => Err(PyErr::TypeError),
    }
}

/// `dict(v or {})`.
pub(crate) fn dict_or_empty(v: &Value) -> PyResult<Map<String, Value>> {
    if truthy(v) {
        dict_of(v)
    } else {
        Ok(Map::new())
    }
}

/// `"key" in (v or {})`: dict keys, list items (`==`), substrings of a str;
/// `TypeError` for a truthy number / `True`.
pub(crate) fn contains_or_empty(v: &Value, key: &str) -> PyResult<bool> {
    if !truthy(v) {
        return Ok(false);
    }
    match v {
        Value::Object(m) => Ok(m.contains_key(key)),
        Value::Array(a) => Ok(a.iter().any(|x| eq_str(x, key))),
        Value::String(s) => Ok(s.contains(key)),
        _ => Err(PyErr::TypeError),
    }
}

/// `x in set_of_str` (`TypeError` for an unhashable list / dict).
pub(crate) fn in_str_set(v: &Value, set: &HashSet<String>) -> PyResult<bool> {
    match v {
        Value::String(s) => Ok(set.contains(s)),
        Value::Array(_) | Value::Object(_) => Err(PyErr::TypeError),
        _ => Ok(false),
    }
}

/// Python `len(x)` (`TypeError` for a number / bool / None).
pub(crate) fn py_len(v: &Value) -> PyResult<usize> {
    match v {
        Value::Array(a) => Ok(a.len()),
        Value::String(s) => Ok(s.chars().count()),
        Value::Object(m) => Ok(m.len()),
        _ => Err(PyErr::TypeError),
    }
}

fn num_pair(a: &Value, b: &Value) -> Option<bool> {
    let int_of = |v: &Value| -> Option<i128> {
        match v {
            Value::Bool(x) => Some(*x as i128),
            Value::Number(n) => n.as_i64().map(i128::from).or_else(|| n.as_u64().map(i128::from)),
            _ => None,
        }
    };
    let f_of = |v: &Value| -> Option<f64> {
        match v {
            Value::Bool(x) => Some(if *x { 1.0 } else { 0.0 }),
            Value::Number(n) => n.as_f64(),
            _ => None,
        }
    };
    if let (Some(x), Some(y)) = (int_of(a), int_of(b)) {
        return Some(x == y);
    }
    Some(f_of(a)? == f_of(b)?)
}

/// Python `a == b` (`1 == 1.0 == True`, dicts compare regardless of order).
pub(crate) fn py_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| py_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| py_eq(v, w)))
        }
        (Value::Bool(_) | Value::Number(_), Value::Bool(_) | Value::Number(_)) => num_pair(a, b).unwrap_or(false),
        _ => false,
    }
}

/// A copy of `v` with every dict's keys sorted (`json.loads(json.dumps(v,
/// sort_keys=True))`).
pub(crate) fn sort_keys_deep(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), sort_keys_deep(&m[k]));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys_deep).collect()),
        other => other.clone(),
    }
}

/// A fresh dict from `(key, value)` pairs in order.
pub(crate) fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}

/// Python `s[:n]` by code points.
pub(crate) fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `"sep".join(items)` where every item must be a `str` (`TypeError`
/// otherwise, like Python).
pub(crate) fn join_strs(items: &[&Value], sep: &str) -> PyResult<String> {
    let mut parts = Vec::with_capacity(items.len());
    for v in items {
        match v {
            Value::String(s) => parts.push(s.as_str()),
            _ => return Err(PyErr::TypeError),
        }
    }
    Ok(parts.join(sep))
}

/// Python's `json.loads` for the notebook's text inputs.
///
/// `serde_json` with `preserve_order` keeps the first position of a
/// duplicated key and its last value, like a Python dict. Inputs Python
/// accepts but serde does not (`NaN` / `Infinity`, integers beyond 64 bits,
/// lone surrogate escapes, nesting deeper than 128) are treated as invalid.
pub(crate) fn json_loads(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_semantics() {
        assert_eq!(py_int(&json!("  -7 ")), Ok(-7));
        assert_eq!(py_int(&json!(3.9)), Ok(3));
        assert_eq!(py_int(&json!(-3.9)), Ok(-3));
        assert_eq!(py_int(&json!(true)), Ok(1));
        assert_eq!(py_int(&json!("1.5")), Err(PyErr::ValueError));
        assert_eq!(py_int(&json!(null)), Err(PyErr::TypeError));
        assert_eq!(py_float(&json!(" 1_000.5 ")), Ok(1000.5));
        assert_eq!(iter_or_empty(&json!("ab")).unwrap(), vec![json!("a"), json!("b")]);
        assert_eq!(iter_or_empty(&json!(5)), Err(PyErr::TypeError));
        assert_eq!(iter_or_empty(&json!(0)).unwrap(), Vec::<Value>::new());
        assert_eq!(dict_of(&json!([["k", 1], "xy"])).unwrap(), json!({"k": 1, "x": "y"}).as_object().unwrap().clone());
        assert_eq!(dict_of(&json!(["abc"])), Err(PyErr::ValueError));
        assert_eq!(contains_or_empty(&json!("my conclusion"), "conclusion"), Ok(true));
        assert_eq!(contains_or_empty(&json!(3), "conclusion"), Err(PyErr::TypeError));
        assert!(py_eq(&json!({"a": 1, "b": [true]}), &json!({"b": [1.0], "a": 1.0})));
        assert!(!py_eq(&json!("1"), &json!(1)));
        assert_eq!(s_or(&json!(0)), "");
        assert_eq!(s_or(&json!([1, "a"])), "[1, 'a']");
    }
}
