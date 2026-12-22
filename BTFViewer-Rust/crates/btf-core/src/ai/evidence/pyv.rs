//! Python value semantics over `serde_json::Value` for the evidence layer:
//! `str(x)` / `repr(x)` of any JSON value, `int(x)`, `round()`, `list(x)`,
//! `str.casefold()`, `str.splitlines()`, `str.rstrip()`, `s[:n]`.
pub(crate) use crate::ai::investigation::py::{float_str, has, obj, py_float, raw, truthy_get};
use crate::ai::truthy;
use crate::compare::pyfmt::{py_isspace, str_repr};
use serde_json::{json, Map, Value};

/// Python `str(x)` of a JSON value (`None`, `True`, `1.0`, `nan`, `[1, 'a']`,
/// `{'k': 1}`).
pub(crate) fn pystr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => pyrepr(other),
    }
}

/// Python `repr(x)` of a JSON value.
pub(crate) fn pyrepr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => (if *b { "True" } else { "False" }).into(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                float_str(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => str_repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(pyrepr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter().map(|(k, x)| format!("{}: {}", str_repr(k), pyrepr(x))).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// `str(d.get(k))` (missing → `"None"`).
pub(crate) fn get_pystr(v: &Value, k: &str) -> String {
    v.get(k).map(pystr).unwrap_or_else(|| "None".into())
}

/// `str(d.get(k) or "")` with Python `str()` of non-string values.
pub(crate) fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(x) if truthy(x) => pystr(x),
        _ => String::new(),
    }
}

/// `str(d.get(k1) or d.get(k2) or ... or default)`.
pub(crate) fn s_or(v: &Value, keys: &[&str], default: &str) -> String {
    for k in keys {
        if let Some(x) = v.get(*k).filter(|x| truthy(x)) {
            return pystr(x);
        }
    }
    default.to_string()
}

/// `a.get(k1) or b.get(k2) or ...` — the first truthy value.
pub(crate) fn first_of<'a>(pairs: &[(&'a Value, &str)]) -> Option<&'a Value> {
    pairs.iter().find_map(|(d, k)| d.get(*k).filter(|x| truthy(x)))
}

/// `d.get(k)` when it is a dict (else `None`).
pub(crate) fn get_obj<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| x.is_object())
}

/// `d.get(k) if isinstance(d.get(k), dict) else {}` (owned).
pub(crate) fn obj_or_empty(v: &Value, k: &str) -> Value {
    get_obj(v, k).cloned().unwrap_or_else(|| json!({}))
}

/// `d.get(k)` when it is a list (else `None`).
pub(crate) fn get_arr<'a>(v: &'a Value, k: &str) -> Option<&'a Vec<Value>> {
    v.get(k).and_then(Value::as_array)
}

/// `[x for x in (d.get(k) or []) if isinstance(x, dict)]` (non-list → `[]`).
pub(crate) fn dicts(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.iter().filter(|e| e.is_object()).cloned().collect(),
        _ => Vec::new(),
    }
}

/// `list(x or [])`: a list copies, a string yields its characters and a
/// dict its keys; other values give `[]`.
pub(crate) fn py_list(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(x) if !truthy(x) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(st)) => st.chars().map(|c| json!(c.to_string())).collect(),
        Some(Value::Object(m)) => m.keys().map(|k| json!(k)).collect(),
        _ => Vec::new(),
    }
}

/// Python `int(x)` (`None` on TypeError / ValueError).
pub(crate) fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else {
                let x = n.as_f64()?;
                if x.is_finite() {
                    Some(x.trunc() as i64)
                } else {
                    None
                }
            }
        }
        Value::String(st) => py_int_str(st),
        _ => None,
    }
}

/// Python `int(str)` (base 10, surrounding whitespace, `_` between digits).
pub(crate) fn py_int_str(st: &str) -> Option<i64> {
    let t = st.trim_matches(py_isspace);
    let (neg, body) = match t.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
        return None;
    }
    let mut n: i64 = 0;
    for c in body.chars() {
        if c == '_' {
            continue;
        }
        let d = c.to_digit(10)? as i64;
        n = n.checked_mul(10)?.checked_add(d)?;
    }
    Some(if neg { -n } else { n })
}

/// `_safe_int(value, default)`: `int(round(float(value)))`.
pub(crate) fn safe_int(v: &Value, default: i64) -> i64 {
    match py_float(v) {
        Some(x) if x.is_finite() => x.round_ties_even() as i64,
        _ => default,
    }
}

/// Python `a + b` for two JSON numbers (int + int → int, else float).
pub(crate) fn py_add(a: &Value, b: &Value) -> Value {
    let ai = match a {
        Value::Bool(x) => Some(*x as i64),
        Value::Number(n) => n.as_i64(),
        _ => None,
    };
    let bi = match b {
        Value::Bool(x) => Some(*x as i64),
        Value::Number(n) => n.as_i64(),
        _ => None,
    };
    if let (Some(x), Some(y)) = (ai, bi) {
        if let Some(sum) = x.checked_add(y) {
            return json!(sum);
        }
    }
    match (py_float(a), py_float(b)) {
        (Some(x), Some(y)) if a.is_number() || b.is_number() => json!(x + y),
        _ => Value::Null,
    }
}

/// `str(int(x)) if x.is_integer() else str(x)` for a float.
pub(crate) fn int_or_float_str(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 {
        if x == 0.0 {
            "0".into()
        } else {
            format!("{x:.0}")
        }
    } else {
        float_str(x)
    }
}

/// `s[:n]` by code points.
pub(crate) fn head(st: &str, n: usize) -> String {
    st.chars().take(n).collect()
}

/// Code-point length.
pub(crate) fn clen(st: &str) -> usize {
    st.chars().count()
}

/// Python `str.rstrip()`.
pub(crate) fn rstrip(st: &str) -> &str {
    st.trim_end_matches(py_isspace)
}

/// Python `str.casefold()` (lowercase plus the full case-folding specials
/// that differ from `lower()`).
pub(crate) fn casefold(st: &str) -> String {
    let mut out = String::with_capacity(st.len());
    for c in st.to_lowercase().chars() {
        match c {
            'ß' => out.push_str("ss"),
            'ς' => out.push('σ'),
            'ſ' => out.push('s'),
            'µ' => out.push('μ'),
            'ϐ' => out.push('β'),
            'ϑ' => out.push('θ'),
            'ϕ' => out.push('φ'),
            'ϖ' => out.push('π'),
            'ϰ' => out.push('κ'),
            'ϱ' => out.push('ρ'),
            'ϵ' => out.push('ε'),
            'ẛ' => out.push('ṡ'),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            'ŉ' => out.push_str("ʼn"),
            'ǰ' => out.push_str("ǰ"),
            'ͅ' => out.push('ι'),
            c => out.push(c),
        }
    }
    out
}

/// Python `str.splitlines(keepends)`.
pub(crate) fn splitlines(st: &str, keepends: bool) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = st.chars().collect();
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let brk = matches!(
            c,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if brk {
            let mut end = String::from(c);
            if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                end.push('\n');
                i += 1;
            }
            if keepends {
                cur.push_str(&end);
            }
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Insert / replace `k` in an object value (Python `d[k] = v`).
pub(crate) fn set(d: &mut Value, k: &str, v: Value) {
    if let Value::Object(m) = d {
        m.insert(k.to_string(), v);
    }
}

/// `d.pop(k, None)` keeping the order of the other keys.
pub(crate) fn pop(d: &mut Value, k: &str) {
    if let Value::Object(m) = d {
        m.shift_remove(k);
    }
}

/// `k in d`.
pub(crate) fn contains(d: &Value, k: &str) -> bool {
    d.as_object().map_or(false, |m| m.contains_key(k))
}

/// `d.get(k)` truthy.
pub(crate) fn t(d: &Value, k: &str) -> bool {
    d.get(k).map_or(false, truthy)
}

/// An empty object.
pub(crate) fn new_obj() -> Value {
    Value::Object(Map::new())
}

/// `x in (a, b, ...)` for a JSON value against string literals (`==`).
pub(crate) fn is_one_of(v: Option<&Value>, opts: &[&str]) -> bool {
    matches!(v, Some(Value::String(st)) if opts.contains(&st.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_str_and_repr() {
        assert_eq!(pystr(&json!(null)), "None");
        assert_eq!(pystr(&json!(1.0)), "1.0");
        assert_eq!(pystr(&json!([1, "a", null, 2.5])), "[1, 'a', None, 2.5]");
        assert_eq!(pystr(&json!({"k": "it's"})), "{'k': \"it's\"}");
        assert_eq!(py_int(&json!("  42 ")), Some(42));
        assert_eq!(py_int(&json!("4.2")), None);
        assert_eq!(py_int(&json!(4.9)), Some(4));
        assert_eq!(safe_int(&json!(2.5), 0), 2);
        assert_eq!(casefold("Straße"), "strasse");
        assert_eq!(splitlines("a\r\nb\rc\n", true), vec!["a\r\n", "b\r", "c\n"]);
        assert_eq!(splitlines("a\n\nb", false), vec!["a", "", "b"]);
        assert_eq!(int_or_float_str(1205000.0), "1205000");
        assert_eq!(int_or_float_str(2.5), "2.5");
    }
}
