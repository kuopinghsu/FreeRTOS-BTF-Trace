//! Python behaviour the planner tools lean on beyond `investigation::py`:
//! iterating a value that may not be a list, `min()` / `max()` over mixed
//! JSON values (with the `TypeError` text), `int(round(x))`.
use crate::ai::evidence::case::py_eq;
use crate::ai::truthy;
use serde_json::Value;
use std::cmp::Ordering;

/// `type(v).__name__`.
pub(super) fn type_name(v: &Value) -> &'static str {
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

/// `for x in (v or [])` / `list(v or [])` on a value that cannot be
/// iterated: the `TypeError` text, when a truthy number or bool is there.
pub(super) fn check_iterable(v: Option<&Value>) -> Result<(), String> {
    match v {
        Some(x @ (Value::Number(_) | Value::Bool(_))) if truthy(x) => {
            Err(format!("'{}' object is not iterable", type_name(x)))
        }
        _ => Ok(()),
    }
}

/// `[x for x in (v or []) if isinstance(x, dict)]`: a list gives its dicts;
/// a string (its characters) or a dict (its keys) gives none; a truthy
/// number is the `TypeError` of [`check_iterable`].
pub(super) fn dict_items(v: Option<&Value>) -> Result<Vec<&Value>, String> {
    check_iterable(v)?;
    Ok(match v {
        Some(Value::Array(a)) => a.iter().filter(|x| x.is_object()).collect(),
        _ => Vec::new(),
    })
}

/// `int(round(x))` for a finite float (ties to even).
pub(super) fn round_half_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// Python ordering of two numbers (`None`: a NaN is involved). An int and
/// a float compare by exact value, not through `float(int)`.
fn num_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    let int = |v: &Value| match v {
        Value::Bool(x) => Some(*x as i128),
        Value::Number(n) => n.as_i64().map(i128::from).or_else(|| n.as_u64().map(i128::from)),
        _ => None,
    };
    let float = |v: &Value| match v {
        Value::Number(n) => n.as_f64(),
        _ => None,
    };
    match (int(a), int(b)) {
        (Some(x), Some(y)) => Some(x.cmp(&y)),
        (Some(x), None) => int_float_cmp(x, float(b)?),
        (None, Some(y)) => int_float_cmp(y, float(a)?).map(Ordering::reverse),
        (None, None) => float(a)?.partial_cmp(&float(b)?),
    }
}

/// `i <=> f` for an int and a float.
fn int_float_cmp(i: i128, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.abs() >= 1e38 {
        return Some(if f > 0.0 { Ordering::Less } else { Ordering::Greater });
    }
    let whole = f.trunc();
    Some(i.cmp(&(whole as i128)).then(0.0f64.partial_cmp(&(f - whole)).unwrap_or(Ordering::Equal)))
}

/// `a < b` (`want` Less) or `a > b` (`want` Greater) as Python evaluates it
/// for JSON values; `Err` is the `TypeError` text.
fn py_ordered(a: &Value, b: &Value, want: Ordering) -> Result<bool, String> {
    let is_num = |v: &Value| matches!(v, Value::Bool(_) | Value::Number(_));
    match (a, b) {
        _ if is_num(a) && is_num(b) => Ok(num_cmp(a, b) == Some(want)),
        (Value::String(x), Value::String(y)) => Ok(x.cmp(y) == want),
        (Value::Array(x), Value::Array(y)) => {
            // The first pair that is not equal decides; else the lengths.
            for (p, q) in x.iter().zip(y) {
                if !py_eq(p, q) {
                    return py_ordered(p, q, want);
                }
            }
            Ok(x.len().cmp(&y.len()) == want)
        }
        _ => Err(format!(
            "'{}' not supported between instances of '{}' and '{}'",
            if want == Ordering::Less { "<" } else { ">" },
            type_name(a),
            type_name(b)
        )),
    }
}

fn extreme(vals: &[Value], want: Ordering) -> Result<Value, String> {
    let mut best = &vals[0];
    for v in &vals[1..] {
        if py_ordered(v, best, want)? {
            best = v;
        }
    }
    Ok(best.clone())
}

/// `min(vals)` for a non-empty list (the first of equal items wins).
pub(super) fn py_min(vals: &[Value]) -> Result<Value, String> {
    extreme(vals, Ordering::Less)
}

/// `max(vals)` for a non-empty list (the first of equal items wins).
pub(super) fn py_max(vals: &[Value]) -> Result<Value, String> {
    extreme(vals, Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn min_max_follow_python() {
        let v = [json!(3), json!(1.0), json!(true), json!(7.5), json!(7.5)];
        assert_eq!(py_min(&v).unwrap(), json!(1.0));
        assert_eq!(py_max(&v).unwrap(), json!(7.5));
        assert_eq!(py_min(&[json!("b"), json!("a"), json!("B")]).unwrap(), json!("B"));
        assert_eq!(py_max(&[json!([1, 2]), json!([1, 2, 0]), json!([1, 3])]).unwrap(), json!([1, 3]));
        assert_eq!(py_min(&[json!({"a": 1})]).unwrap(), json!({"a": 1}));
        // 2**53 + 1 is above the float 2**53, though float() of it is equal.
        let big = [json!(9007199254740993i64), json!(9007199254740992.0), json!(1e17)];
        assert_eq!(py_min(&big).unwrap(), json!(9007199254740992.0));
        assert_eq!(py_max(&[json!(2.5), json!(3), json!(3.0), json!(-1)]).unwrap(), json!(3));
        assert_eq!(py_min(&[json!(0), json!(-0.5), json!(false)]).unwrap(), json!(-0.5));
    }

    #[test]
    fn min_max_type_errors() {
        assert_eq!(
            py_min(&[json!(1), json!("a")]).unwrap_err(),
            "'<' not supported between instances of 'str' and 'int'"
        );
        assert_eq!(
            py_min(&[json!({}), json!({})]).unwrap_err(),
            "'<' not supported between instances of 'dict' and 'dict'"
        );
        // min() passes, max() meets the mixed pair inside the lists.
        let v = [json!([2, "a"]), json!([1, 5]), json!([2, 3])];
        assert_eq!(py_min(&v).unwrap(), json!([1, 5]));
        assert_eq!(py_max(&v).unwrap_err(), "'>' not supported between instances of 'int' and 'str'");
    }

    #[test]
    fn iteration_of_non_lists() {
        assert_eq!(dict_items(Some(&json!([{"a": 1}, 2, "x"]))).unwrap().len(), 1);
        assert!(dict_items(Some(&json!("text"))).unwrap().is_empty());
        assert!(dict_items(Some(&json!({"k": {}}))).unwrap().is_empty());
        assert!(dict_items(Some(&json!(0))).unwrap().is_empty());
        assert!(dict_items(None).unwrap().is_empty());
        assert_eq!(dict_items(Some(&json!(5))).unwrap_err(), "'int' object is not iterable");
        assert_eq!(check_iterable(Some(&json!(2.5))).unwrap_err(), "'float' object is not iterable");
        assert_eq!(check_iterable(Some(&json!(true))).unwrap_err(), "'bool' object is not iterable");
    }

    #[test]
    fn rounding_is_half_even() {
        assert_eq!(round_half_even(0.5), 0);
        assert_eq!(round_half_even(1.5), 2);
        assert_eq!(round_half_even(2.5), 2);
        assert_eq!(round_half_even(66.66666666666667), 67);
    }
}
