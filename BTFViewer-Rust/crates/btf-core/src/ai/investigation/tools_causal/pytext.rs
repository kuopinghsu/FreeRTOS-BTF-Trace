//! Python text and number semantics the causal engines lean on: `str(x)`
//! and `repr(x)` of any JSON value, `_msg_num`, `int(float)`, `float ** 2`,
//! and exact float-vs-int comparison.
use crate::ai::investigation::py::{float_str, int_of_float_str};
use crate::ai::truthy;
use crate::timefmt::round_half_up;
use serde_json::Value;
use std::cmp::Ordering;

pub(crate) use crate::ai::evidence::pyv::pystr as text;
pub(crate) use crate::compare::pyfmt::str_repr as repr_str;

/// `str(d.get(k) or default)`.
pub(crate) fn text_or(d: &Value, k: &str, default: &str) -> String {
    match d.get(k) {
        Some(x) if truthy(x) => text(x),
        _ => default.to_string(),
    }
}

/// `str(d.get(a) or d.get(b) or default)`.
pub(crate) fn text_or2(d: &Value, a: &str, b: &str, default: &str) -> String {
    for k in [a, b] {
        if let Some(x) = d.get(k).filter(|x| truthy(x)) {
            return text(x);
        }
    }
    default.to_string()
}

/// `Decimal(v).adjusted()`: the decimal exponent of the leading digit of the
/// exact value (`v` finite and not zero).
fn adjusted(v: f64) -> i32 {
    let e = format!("{:.40e}", v.abs());
    e.split_once('e').and_then(|(_, x)| x.parse().ok()).unwrap_or(0)
}

/// `_msg_num(value, sig)`: whole values in full, otherwise `sig` significant
/// digits rounded half-up on the exact value, never in exponent form.
pub(crate) fn msg_num(v: f64, sig: i32) -> String {
    if !v.is_finite() {
        return float_str(v);
    }
    if v.fract() == 0.0 {
        return int_of_float_str(v);
    }
    let places = (sig - 1 - adjusted(v)).max(0) as usize;
    let mut out = round_half_up(v, places);
    if out.contains('.') {
        out = out.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if out == "-0" || out.is_empty() {
        "0".into()
    } else {
        out
    }
}

/// `str(int(t))`; `Err` is the text of the exception `int()` raises for a
/// NaN or an infinity.
pub(crate) fn int_str(t: f64) -> Result<String, String> {
    if t.is_nan() {
        return Err("cannot convert float NaN to integer".into());
    }
    if t.is_infinite() {
        return Err("cannot convert float infinity to integer".into());
    }
    Ok(int_of_float_str(t.trunc()))
}

/// `x ** 2` on a float: the C library's `pow`, which is not always the
/// correctly rounded `x * x`; an overflow raises `OverflowError(errno,
/// strerror)`, whose text is the `Err`.
pub(crate) fn square(x: f64) -> Result<f64, String> {
    if x.is_nan() || x == 0.0 {
        return Ok(if x.is_nan() { x } else { 0.0 });
    }
    if x.is_infinite() {
        return Ok(f64::INFINITY);
    }
    // black_box: keep the compiler from folding pow(x, 2.0) into x * x.
    let r = x.abs().powf(std::hint::black_box(2.0));
    if r.is_infinite() {
        return Err(format!("(34, {})", repr_str(&erange_text())));
    }
    Ok(r)
}

/// `os.strerror(errno.ERANGE)`.
fn erange_text() -> String {
    #[cfg(unix)]
    {
        let s = std::io::Error::from_raw_os_error(libc::ERANGE).to_string();
        if let Some(i) = s.rfind(" (os error") {
            return s[..i].to_string();
        }
    }
    "Result too large".to_string()
}

/// A float against a Python int, compared exactly (`None`: the float is NaN).
pub(crate) fn cmp_int(t: f64, i: i64) -> Option<Ordering> {
    if t.is_nan() {
        return None;
    }
    if t >= 9.3e18 {
        return Some(Ordering::Greater);
    }
    if t <= -9.3e18 {
        return Some(Ordering::Less);
    }
    let whole = t.trunc();
    Some((whole as i64).cmp(&i).then_with(|| (t - whole).partial_cmp(&0.0).unwrap_or(Ordering::Equal)))
}

/// `min(n - 1, max(0, int(round((p / 100.0) * (n - 1)))))` — the index both
/// percentile helpers of ai_causal use (`n` ≥ 1).
pub(crate) fn percentile_index(n: usize, p: f64) -> usize {
    let raw = ((p / 100.0) * (n - 1) as f64).round_ties_even();
    if raw.is_nan() || raw <= 0.0 {
        0
    } else {
        (raw as usize).min(n - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn msg_num_matches_python() {
        // (value, sig, python `_msg_num`)
        for (v, sig, want) in [
            (1234.5678, 4, "1235"),
            (12345.5, 4, "12346"),
            (12344.5, 4, "12345"),
            (0.000123456, 4, "0.0001235"),
            (9.9996, 4, "10"),
            (2.5, 1, "3"),
            (0.125, 2, "0.13"),
            (1e-7, 4, "0.0000001"),
            (-0.00001234, 3, "-0.0000123"),
            (1.0005, 4, "1"),
            (1.5e16, 4, "15000000000000000"),
            (-3.0, 4, "-3"),
            (-0.0, 4, "0"),
            (33.333333333333336, 3, "33.3"),
            (0.30000000000000004, 4, "0.3"),
            (99.95, 3, "100"),
            (1e22, 4, "10000000000000000000000"),
            (f64::INFINITY, 4, "inf"),
            (f64::NEG_INFINITY, 4, "-inf"),
            (f64::NAN, 4, "nan"),
        ] {
            assert_eq!(msg_num(v, sig), want, "{v} sig {sig}");
        }
        assert_eq!(adjusted(1e-7), -8);
        assert_eq!(adjusted(0.1), -1);
        assert_eq!(adjusted(999.9999999999999), 2);
    }

    #[test]
    fn repr_matches_python() {
        assert_eq!(repr_str("a\u{a0}b\u{200b}c\u{1f600}\u{7f}\u{85}\u{ad}"), "'a\\xa0b\\u200bc\u{1f600}\\x7f\\x85\\xad'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a'b\"c\\\n"), "'a\\'b\"c\\\\\\n'");
        assert_eq!(repr_str("\u{e000}\u{2028}\u{3000}é"), "'\\ue000\\u2028\\u3000é'");
        assert_eq!(repr_str("\u{e0001}"), "'\\U000e0001'");
        let v = json!(["a", 1, 1.5, null, true, {"k": "v'"}, 1e16, []]);
        assert_eq!(text(&v), "['a', 1, 1.5, None, True, {'k': \"v'\"}, 1e+16, []]");
        assert_eq!(text(&json!("plain")), "plain");
        assert_eq!(text_or(&json!({"t": 0}), "t", "d"), "d");
        assert_eq!(text_or2(&json!({"a": "", "b": 7}), "a", "b", "d"), "7");
    }

    #[test]
    fn int_and_compare() {
        assert_eq!(int_str(-0.5).unwrap(), "0");
        assert_eq!(int_str(1205000.9).unwrap(), "1205000");
        assert_eq!(int_str(-7.9).unwrap(), "-7");
        assert_eq!(int_str(1e22).unwrap(), "10000000000000000000000");
        assert_eq!(int_str(f64::NAN).unwrap_err(), "cannot convert float NaN to integer");
        assert_eq!(int_str(f64::NEG_INFINITY).unwrap_err(), "cannot convert float infinity to integer");
        assert_eq!(cmp_int(5.0, 5), Some(Ordering::Equal));
        assert_eq!(cmp_int(5.5, 5), Some(Ordering::Greater));
        assert_eq!(cmp_int(-5.5, -5), Some(Ordering::Less));
        assert_eq!(cmp_int(9007199254740992.0, 9007199254740993), Some(Ordering::Less));
        assert_eq!(cmp_int(f64::INFINITY, i64::MAX), Some(Ordering::Greater));
        assert_eq!(cmp_int(f64::NAN, 0), None);
    }

    #[test]
    fn squares_and_percentiles() {
        assert_eq!(square(3.0).unwrap(), 9.0);
        assert_eq!(square(-1.5).unwrap(), 2.25);
        assert_eq!(square(1e-200).unwrap(), 0.0);
        assert_eq!(square(f64::NEG_INFINITY).unwrap(), f64::INFINITY);
        assert!(square(f64::NAN).unwrap().is_nan());
        let e = square(1e200).unwrap_err();
        assert!(e.starts_with("(34, '") && e.ends_with("')"), "{e}");
        // n, p → index
        assert_eq!(percentile_index(1, 99.0), 0);
        assert_eq!(percentile_index(2, 50.0), 0); // round(0.5) → 0
        assert_eq!(percentile_index(4, 50.0), 2); // round(1.5) → 2
        assert_eq!(percentile_index(6, 50.0), 2); // round(2.5) → 2
        assert_eq!(percentile_index(101, 99.9), 100);
        assert_eq!(percentile_index(1000, 99.9), 998);
    }
}
