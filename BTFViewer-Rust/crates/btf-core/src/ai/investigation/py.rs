//! Python value semantics over `serde_json::Value` used by the investigation
//! port: `d.get(k) or default`, `str(x)`, `float(x)`, `str.split()`.
use crate::ai::pyjson::{float_repr, py_str};
use crate::ai::truthy;
use crate::compare::pyfmt::{py_isspace, strip};
use serde_json::{json, Map, Value};

/// `d.get(k)` as an owned value (`None` → JSON null).
pub(crate) fn raw(v: &Value, k: &str) -> Value {
    v.get(k).cloned().unwrap_or(Value::Null)
}

/// `d.get(k) is not None`.
pub(crate) fn has(v: &Value, k: &str) -> bool {
    matches!(v.get(k), Some(x) if !x.is_null())
}

/// `str(d.get(k) or default)`.
pub(crate) fn str_or(v: &Value, k: &str, default: &str) -> String {
    match v.get(k) {
        Some(x) if truthy(x) => py_str(x),
        _ => default.to_string(),
    }
}

/// `d.get(k) or ...` — the value when truthy.
pub(crate) fn truthy_get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| truthy(x))
}

/// `[x for x in (d.get(k) or []) if isinstance(x, dict)]`.
pub(crate) fn dict_list(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.iter().filter(|e| e.is_object()).cloned().collect(),
        _ => Vec::new(),
    }
}

/// Python `float(s)` for a `str`.
pub(crate) fn py_float_str(s: &str) -> Option<f64> {
    let t = strip(s);
    if t.is_empty() {
        return None;
    }
    let low = t.to_ascii_lowercase();
    let (neg, body) = match low.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, low.strip_prefix('+').unwrap_or(&low)),
    };
    if matches!(body, "inf" | "infinity") {
        return Some(if neg { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    if body == "nan" {
        return Some(f64::NAN);
    }
    if !body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '+' | '-' | '_')) {
        return None;
    }
    // Underscores only between digits.
    let b = body.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c == b'_' {
            let ok = i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit();
            if !ok {
                return None;
            }
        }
    }
    t.replace('_', "").parse::<f64>().ok()
}

/// Python `float(x)` for a JSON value (`None` on TypeError / ValueError).
pub(crate) fn py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => py_float_str(s),
        _ => None,
    }
}

/// Python `str(float)`.
pub(crate) fn float_str(x: f64) -> String {
    if x.is_nan() {
        "nan".into()
    } else if x.is_infinite() {
        if x > 0.0 { "inf".into() } else { "-inf".into() }
    } else {
        float_repr(x)
    }
}

/// Python `str(int(x))` for an integer-valued float.
pub(crate) fn int_of_float_str(x: f64) -> String {
    if x == 0.0 {
        "0".into()
    } else {
        format!("{x:.0}")
    }
}

/// `int(raw) if raw.is_integer() else raw` as a JSON number.
pub(crate) fn int_if_integral(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 {
        if x.abs() < 9.2e18 {
            return json!(x as i64);
        }
        if x > 0.0 && x < 1.8e19 {
            return json!(x as u64);
        }
    }
    json!(x)
}

/// Python `str.split()` (whitespace runs, no empties).
pub(crate) fn py_split(s: &str) -> Vec<&str> {
    s.split(py_isspace).filter(|t| !t.is_empty()).collect()
}

/// Character count (`len(str)`).
pub(crate) fn clen(s: &str) -> usize {
    s.chars().count()
}

/// A fresh object from `(key, value)` pairs in order.
pub(crate) fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}
