//! Python semantics the report export needs beyond `compare::pyfmt` /
//! `ai::investigation::py`: `math.hypot`, `urllib.parse.quote`, base64,
//! `int()` of Unicode digits, the regex `\w` / `\b`, slicing by code point,
//! the `btf*:` hrefs of `ai_tools.py`.
use crate::ai::investigation::py::{float_str, int_of_float_str, py_float_str};
use crate::compare::pyfmt::strip;
use once_cell::sync::Lazy;
use serde_json::Value;

/// Python's regex `\s` on `str`: Unicode White_Space plus U+001C..U+001F.
pub(crate) const WS: &str = r"[\s\x1c-\x1f]";
/// Python's regex `\S`.
pub(crate) const NWS: &str = r"[^\s\x1c-\x1f]";
/// A case-insensitive `i`: Python's `re.IGNORECASE` also folds U+0130 and
/// U+0131 onto it, Unicode simple case folding (the `regex` crate) does not.
pub(crate) const CI_I: &str = "[iİı]";

/// `s[a:b]` by code points (`b = None`: to the end).
pub(crate) fn slice(s: &str, a: usize, b: Option<usize>) -> &str {
    let start = s.char_indices().nth(a).map_or(s.len(), |(i, _)| i);
    let end = match b {
        Some(b) if b > a => s[start..].char_indices().nth(b - a).map_or(s.len(), |(i, _)| start + i),
        Some(_) => start,
        None => s.len(),
    };
    &s[start..end]
}

/// `len(s)`.
pub(crate) fn clen(s: &str) -> usize {
    s.chars().count()
}

// ---- math.hypot ---------------------------------------------------------------------

/// `frexp(x)` exponent for a finite, non-zero `x`.
fn frexp_exp(x: f64) -> i32 {
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i32;
    if e == 0 {
        // Subnormal: normalise first.
        let y = x * 2f64.powi(54);
        (((y.to_bits() >> 52) & 0x7ff) as i32) - 1022 - 54
    } else {
        e - 1022
    }
}

/// CPython's `math.hypot(a, b)` (`vector_norm`): differs from libm's
/// `hypot` in the last bit now and then, and the SVG prints tenths.
pub(crate) fn py_hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = if a > b { a } else { b };
    if max == 0.0 {
        return max;
    }
    vector_norm([a, b], max)
}

fn vector_norm(vec: [f64; 2], max: f64) -> f64 {
    let max_e = frexp_exp(max);
    if max_e < -1023 {
        let v = [vec[0] / f64::MIN_POSITIVE, vec[1] / f64::MIN_POSITIVE];
        return f64::MIN_POSITIVE * vector_norm(v, max / f64::MIN_POSITIVE);
    }
    let scale = 2f64.powi(-max_e);
    let dl_mul = |x: f64, y: f64| {
        let z = x * y;
        (z, x.mul_add(y, -z))
    };
    let dl_fast_sum = |a: f64, b: f64| {
        let x = a + b;
        (x, (a - x) + b)
    };
    let (mut csum, mut frac1, mut frac2) = (1.0f64, 0.0f64, 0.0f64);
    for x in vec {
        let x = x * scale;
        let pr = dl_mul(x, x);
        let sm = dl_fast_sum(csum, pr.0);
        csum = sm.0;
        frac1 += pr.1;
        frac2 += sm.1;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let pr = dl_mul(-h, h);
    let sm = dl_fast_sum(csum, pr.0);
    csum = sm.0;
    frac1 += pr.1;
    frac2 += sm.1;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

// ---- urllib / base64 ----------------------------------------------------------------

/// `urllib.parse.quote(s, safe="")`.
pub(crate) fn url_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `urllib.parse.unquote(s)`: the `%XX` of each ASCII run decoded as UTF-8
/// (`errors="replace"`); non-ASCII characters end a run.
pub(crate) fn url_unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let hex = |c: Option<&char>| c.and_then(|c| c.to_digit(16)).map(|d| d as u8);
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut run: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !c.is_ascii() {
            out.push_str(&String::from_utf8_lossy(&run));
            run.clear();
            out.push(c);
            i += 1;
            continue;
        }
        if c == '%' {
            if let (Some(h), Some(l)) = (hex(chars.get(i + 1)), hex(chars.get(i + 2))) {
                run.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        run.push(c as u8);
        i += 1;
    }
    out.push_str(&String::from_utf8_lossy(&run));
    out
}

fn b64(data: &[u8], table: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(table[(n >> 18) as usize & 63] as char);
        out.push(table[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(table[(n >> 6) as usize & 63] as char);
        } else if pad {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(table[n as usize & 63] as char);
        } else if pad {
            out.push('=');
        }
    }
    out
}

/// `base64.b64encode(data).decode("ascii")`.
pub(crate) fn b64encode(data: &[u8]) -> String {
    b64(data, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/", true)
}

/// `base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")`.
pub(crate) fn b64encode_urlsafe_nopad(data: &[u8]) -> String {
    b64(data, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", false)
}

// ---- hrefs (ai_tools.py) ------------------------------------------------------------

/// `str(int(n)) if n.is_integer() else str(n)` for a Python float.
pub(crate) fn num_token(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 {
        int_of_float_str(n)
    } else {
        float_str(n)
    }
}

/// `btf_jump_href(value)` for a `str` value.
pub(crate) fn btf_jump_href(value: &str) -> String {
    match py_float_str(value) {
        Some(n) => format!("btfjump:time/{}", num_token(n)),
        None => "btfjump:time/0".into(),
    }
}

/// `btf_range_href(lo, hi)` for `str` values.
pub(crate) fn btf_range_href(lo: &str, hi: &str) -> String {
    let tok = |v: &str| py_float_str(v).map_or_else(|| "0".to_string(), num_token);
    format!("btfrange:{}/{}", tok(lo), tok(hi))
}

/// `btf_highlight_href(name)`.
pub(crate) fn btf_highlight_href(name: &str) -> String {
    format!("btfhighlight:task/{}", url_quote(strip(name)))
}

// ---- Unicode tables -----------------------------------------------------------------

struct Tables {
    zeros: Vec<u32>,
    other: Vec<(u32, u32)>,
    word: Vec<(u32, u32)>,
}

static TABLES: Lazy<Tables> = Lazy::new(|| {
    let v: Value = serde_json::from_str(include_str!("assets/unicode_tables.json")).expect("unicode_tables.json");
    let nums = |x: &Value| x.as_u64().unwrap_or(0) as u32;
    let ranges = |k: &str| -> Vec<(u32, u32)> {
        v[k].as_array().map(|a| a.iter().map(|r| (nums(&r[0]), nums(&r[1]))).collect()).unwrap_or_default()
    };
    Tables {
        zeros: v["decimal_zeros"].as_array().map(|a| a.iter().map(nums).collect()).unwrap_or_default(),
        other: ranges("digit_not_decimal"),
        word: ranges("word"),
    }
});

/// Python's regex `\w` on `str`: `c.isalnum() or c == "_"`.
pub(crate) fn is_word(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    let w = &TABLES.word;
    let i = w.partition_point(|&(lo, _)| lo <= cp);
    i > 0 && cp <= w[i - 1].1
}

/// Python's `\b` at byte offset `at` of `s`.
pub(crate) fn word_boundary(s: &str, at: usize) -> bool {
    let before = s[..at].chars().next_back().is_some_and(is_word);
    let after = s[at..].chars().next().is_some_and(is_word);
    before != after
}

/// The value of a Unicode decimal digit (`str.isdecimal()` characters).
pub(crate) fn decimal_value(c: char) -> Option<u32> {
    let cp = c as u32;
    if c.is_ascii_digit() {
        return Some(cp - 48);
    }
    if cp < 0x660 {
        return None;
    }
    let z = &TABLES.zeros;
    let i = z.partition_point(|&zero| zero <= cp);
    (i > 0 && cp - z[i - 1] < 10).then(|| cp - z[i - 1])
}

/// `s` with every Unicode decimal digit replaced by its ASCII digit: what
/// `float()` and `int()` do to a string before reading it (`float("١٢")`
/// is 12.0).
pub(crate) fn ascii_decimal_digits(s: &str) -> String {
    s.chars().map(|c| decimal_value(c).and_then(|d| char::from_digit(d, 10)).unwrap_or(c)).collect()
}

/// Python `float(x)` for a JSON value (`None` on TypeError / ValueError);
/// unlike `investigation::py::py_float`, a string may be written in any
/// Unicode decimal digits.
pub(crate) fn py_float(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) if !s.is_ascii() => py_float_str(&ascii_decimal_digits(s)),
        _ => crate::ai::investigation::py::py_float(v),
    }
}

/// `c.isdigit()`.
pub(crate) fn is_digit(c: char) -> bool {
    let cp = c as u32;
    decimal_value(c).is_some() || TABLES.other.iter().any(|&(lo, hi)| (lo..=hi).contains(&cp))
}

/// `str(int(s))` for a run of Unicode decimal digits: ASCII digits without
/// leading zeros (`None` when a character is not a decimal digit).
pub(crate) fn int_text(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(char::from_digit(decimal_value(c)?, 10)?);
    }
    if out.is_empty() {
        return None;
    }
    let t = out.trim_start_matches('0');
    Some(if t.is_empty() { "0".to_string() } else { t.to_string() })
}

/// `a + n` on canonical decimal texts (`int_text` results).
pub(crate) fn dec_add(a: &str, n: usize) -> String {
    let mut digits: Vec<u8> = a.bytes().rev().map(|b| b - b'0').collect();
    let mut carry = n;
    let mut i = 0;
    while carry > 0 {
        if i == digits.len() {
            digits.push(0);
        }
        let v = digits[i] as usize + carry;
        digits[i] = (v % 10) as u8;
        carry = v / 10;
        i += 1;
    }
    digits.iter().rev().map(|d| (d + b'0') as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slicing_is_by_code_point() {
        assert_eq!(slice("añb–c", 1, Some(4)), "ñb–");
        assert_eq!(slice("añb", 2, None), "b");
        assert_eq!(slice("añb", 5, None), "");
        assert_eq!(slice("añb", 1, Some(1)), "");
        assert_eq!(clen("añb–c"), 5);
    }

    #[test]
    fn hypot_matches_cpython() {
        assert_eq!(py_hypot(3.0, 4.0), 5.0);
        assert_eq!(py_hypot(0.0, 0.0), 0.0);
        assert_eq!(py_hypot(160.0, 0.0), 160.0);
        // math.hypot(160.0, 76.0).hex() and friends, from CPython 3.15.
        assert_eq!(py_hypot(160.0, 76.0).to_bits(), 0x4066243f3b15e704);
        assert_eq!(py_hypot(1e-320, 1e-320).to_bits(), 0x0000000000000b2e);
        assert_eq!(py_hypot(0.1, 0.7).to_bits(), 0x3fe6a09e667f3bcc);
    }

    #[test]
    fn quoting_and_base64() {
        assert_eq!(url_quote("Low[266] é/~"), "Low%5B266%5D%20%C3%A9%2F~");
        assert_eq!(url_unquote("Low%5B266%5D%20%C3%A9%2F~"), "Low[266] é/~");
        assert_eq!(url_unquote("100%"), "100%");
        assert_eq!(url_unquote("a%zzb%4"), "a%zzb%4");
        assert_eq!(url_unquote("%ff%41"), "\u{fffd}A");
        assert_eq!(url_unquote("%%41"), "%A");
        assert_eq!(url_unquote("%C3é%A9"), "\u{fffd}é\u{fffd}");
        assert_eq!(b64encode(b"a"), "YQ==");
        assert_eq!(b64encode(b"ab"), "YWI=");
        assert_eq!(b64encode(b"abc"), "YWJj");
        assert_eq!(b64encode_urlsafe_nopad(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn hrefs() {
        assert_eq!(btf_jump_href("1200"), "btfjump:time/1200");
        assert_eq!(btf_jump_href("12.50"), "btfjump:time/12.5");
        assert_eq!(btf_jump_href("99999999999999999999999"), "btfjump:time/99999999999999991611392");
        assert_eq!(btf_jump_href("x"), "btfjump:time/0");
        assert_eq!(btf_range_href("1.0", "2.25"), "btfrange:1/2.25");
        assert_eq!(btf_highlight_href(" Core 0 "), "btfhighlight:task/Core%200");
    }

    #[test]
    fn digits_and_words() {
        assert_eq!(decimal_value('٣'), Some(3));
        assert_eq!(decimal_value('²'), None);
        assert!(is_digit('²') && is_digit('7') && !is_digit('x'));
        assert_eq!(int_text("007").as_deref(), Some("7"));
        assert_eq!(int_text("٣0").as_deref(), Some("30"));
        assert_eq!(int_text("²"), None);
        assert_eq!(dec_add("999", 1), "1000");
        assert_eq!(dec_add("123456789012345678901234567890", 15), "123456789012345678901234567905");
        assert_eq!(dec_add("0", 0), "0");
        assert!(is_word('é') && is_word('_') && is_word('²') && is_word('一') && !is_word('-') && !is_word('\u{301}'));
        assert!(word_boundary("open", 0) && word_boundary("a b", 1) && !word_boundary("ab", 1) && !word_boundary(" - ", 1));
    }

    #[test]
    fn floats_in_any_decimal_digits() {
        use serde_json::json;
        assert_eq!(ascii_decimal_digits("١٢.５ é"), "12.5 é");
        assert_eq!(py_float(&json!("١٣٠٠")), Some(1300.0));
        assert_eq!(py_float(&json!("\u{3000}３.５\u{a0}")), Some(3.5));
        assert_eq!(py_float(&json!(" 1_000 ")), Some(1000.0));
        assert_eq!(py_float(&json!(true)), Some(1.0));
        assert_eq!(py_float(&json!("²")), None);
        assert_eq!(py_float(&json!("0x10")), None);
        assert_eq!(py_float(&json!([1])), None);
        assert!(py_float(&json!("-Infinity")).is_some_and(|x| x == f64::NEG_INFINITY));
    }

    // The tool-card labels the transcript prints (`ai::tools`), for values
    // only this export's comparison reaches.
    #[test]
    fn tool_labels_print_numbers_as_python() {
        use crate::ai::tools::summarise_tool_call;
        use serde_json::json;
        assert_eq!(summarise_tool_call("set_cursors", &json!({"timestamps": [1e21, "١٢", "inf", 2.5]})), "Set cursors at [1000000000000000000000, 12, inf, 2.5]");
        assert_eq!(summarise_tool_call("zoom_to_range", &json!({"start_time": "inf", "end_time": "nan"})), "Zoom to range inf–nan");
        assert_eq!(summarise_tool_call("add_annotation", &json!({"time": 1e21, "note": "n"})), "Add annotation at 1000000000000000000000: n");
        assert_eq!(summarise_tool_call("set_view_mode", &json!({"mode": " ", "orientation": " h "})), "Set view mode , h");
        assert_eq!(summarise_tool_call("set_view_mode", &json!({})), "Set view mode ?");
    }
}
