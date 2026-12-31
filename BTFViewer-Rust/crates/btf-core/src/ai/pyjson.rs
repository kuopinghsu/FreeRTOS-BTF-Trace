//! Python `json.dumps` byte-compatible serializer for `serde_json::Value`.
//!
//! The Python app builds its request text with `json.dumps(...)`; the model sees
//! those bytes, so the Rust port writes the same separators, float repr and
//! escaping (ensure_ascii on/off).
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// `(",", ":")` when true, else Python's default `(", ", ": ")`
    /// (`(",", ": ")` when `indent` is set).
    pub compact: bool,
    pub indent: Option<usize>,
    pub ensure_ascii: bool,
}

impl Opts {
    /// `json.dumps(x, separators=(",", ":"), ensure_ascii=False)`
    pub const COMPACT_UTF8: Opts = Opts { compact: true, indent: None, ensure_ascii: false };
    /// `json.dumps(x)` (default separators, ensure_ascii=True)
    pub const DEFAULT: Opts = Opts { compact: false, indent: None, ensure_ascii: true };
    /// `json.dumps(x, ensure_ascii=False)`
    pub const DEFAULT_UTF8: Opts = Opts { compact: false, indent: None, ensure_ascii: false };
    /// `json.dumps(x, indent=2, ensure_ascii=False)`
    pub const INDENT2_UTF8: Opts = Opts { compact: false, indent: Some(2), ensure_ascii: false };
}

pub fn dumps(v: &Value, o: Opts) -> String {
    let mut out = String::new();
    write(&mut out, v, o, 0);
    out
}

/// `json.loads(text)`, with U+FFFD for each half of a surrogate pair that stands
/// alone. Python writes these for the bytes of a file name that is not UTF-8,
/// and serde refuses them.
pub fn loads(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text).or_else(|e| serde_json::from_str(&without_lone_surrogates(text)).map_err(|_| e))
}

fn without_lone_surrogates(text: &str) -> String {
    let code = |at: usize| u32::from_str_radix(text.get(at..at + 6)?.strip_prefix("\\u")?, 16).ok();
    let mut out = String::with_capacity(text.len());
    let (mut at, mut copied) = (0, 0);
    while let Some(i) = text[at..].find('\\') {
        at += i;
        match code(at) {
            Some(0xD800..=0xDBFF) if matches!(code(at + 6), Some(0xDC00..=0xDFFF)) => at += 12,
            Some(0xD800..=0xDFFF) => {
                out += &text[copied..at];
                out += "\\ufffd";
                at += 6;
                copied = at;
            }
            _ => at += 1 + text[at + 1..].chars().next().map_or(0, char::len_utf8),
        }
    }
    out + &text[copied..]
}

/// `json.dumps(x, separators=(",", ":"), ensure_ascii=False)`
pub fn compact(v: &Value) -> String {
    dumps(v, Opts::COMPACT_UTF8)
}

/// Python `repr(float)` (shortest round-trip, scientific outside 1e-4..1e16).
pub fn float_repr(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    // Rust's LowerExp is the shortest round-trip digit string: d.ddde±x
    let e = format!("{:e}", x);
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if (-4..16).contains(&exp) {
        let n = digits.len() as i32;
        if exp >= n - 1 {
            // integer-valued: digits followed by zeros, then ".0"
            let zeros = (exp - (n - 1)) as usize;
            format!("{sign}{digits}{}.0", "0".repeat(zeros))
        } else if exp >= 0 {
            let p = (exp + 1) as usize;
            format!("{sign}{}.{}", &digits[..p], &digits[p..])
        } else {
            format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize))
        }
    } else {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.clone() };
        let es = if exp < 0 { format!("-{:02}", -exp) } else { format!("+{:02}", exp) };
        format!("{sign}{m}e{es}")
    }
}

/// Python `str(value)` the way `f"{x}"` prints it: a list or dict comes out as
/// its Python repr (`['a']`, `{'k': 1}`), not as JSON.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True".into() } else { "False".into() },
        Value::Number(n) => num_repr(n),
        Value::String(s) => s.clone(),
        other => super::evidence::pyv::pyrepr(other),
    }
}

fn num_repr(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        i.to_string()
    } else if let Some(u) = n.as_u64() {
        u.to_string()
    } else {
        float_repr(n.as_f64().unwrap_or(0.0))
    }
}

pub(crate) fn write_str(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ascii && (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(out: &mut String, v: &Value, o: Opts, level: usize) {
    let (item_sep, key_sep) = if o.compact {
        (",", ":")
    } else if o.indent.is_some() {
        (",", ": ")
    } else {
        (", ", ": ")
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&num_repr(n)),
        Value::String(s) => write_str(out, s, o.ensure_ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                if let Some(ind) = o.indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(ind * (level + 1)));
                }
                write(out, x, o, level + 1);
            }
            if let Some(ind) = o.indent {
                out.push('\n');
                out.push_str(&" ".repeat(ind * level));
            }
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                if let Some(ind) = o.indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(ind * (level + 1)));
                }
                write_str(out, k, o.ensure_ascii);
                out.push_str(key_sep);
                write(out, x, o, level + 1);
            }
            if let Some(ind) = o.indent {
                out.push('\n');
                out.push_str(&" ".repeat(ind * level));
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn floats_match_python_repr() {
        for (x, want) in [
            (1000000.0, "1000000.0"),
            (1205000.5, "1205000.5"),
            (0.1, "0.1"),
            (1e16, "1e+16"),
            (1.5e-5, "1.5e-05"),
            (0.0001, "0.0001"),
            (123456789012345.6, "123456789012345.6"),
            (-2.5, "-2.5"),
            (2.0f64.powi(60), "1.152921504606847e+18"),
        ] {
            assert_eq!(float_repr(x), want, "{x}");
        }
    }

    #[test]
    fn str_of_containers_is_python_repr() {
        assert_eq!(py_str(&json!(["x", null, true, 1, 2.0, "it's"])), "['x', None, True, 1, 2.0, \"it's\"]");
        assert_eq!(py_str(&json!({"t": 1, "k": ["a\n"]})), "{'t': 1, 'k': ['a\\n']}");
        assert_eq!(py_str(&json!([])), "[]");
        assert_eq!(py_str(&json!({})), "{}");
        assert_eq!(py_str(&json!("plain")), "plain");
    }

    #[test]
    fn lone_surrogates_are_replaced() {
        for (text, want) in [
            (r#""\udcfcberlauf""#, "\u{fffd}berlauf"),
            (r#""\ud83d\ude00 \ud83d x \uD83D\ud83d\uDE00""#, "😀 \u{fffd} x \u{fffd}😀"),
            (r#""\\udcfc é\ud83d""#, "\\udcfc é\u{fffd}"),
        ] {
            assert_eq!(loads(text).unwrap(), want, "{text}");
        }
        assert!(loads(r#"{"a": "\udcfc""#).is_err());
        assert!(loads("\\").is_err());
    }

    #[test]
    fn separators_and_escapes() {
        let v = json!({"a": [1, 2.0, "é\n"], "b": {}});
        assert_eq!(compact(&v), "{\"a\":[1,2.0,\"é\\n\"],\"b\":{}}");
        assert_eq!(dumps(&v, Opts::DEFAULT), "{\"a\": [1, 2.0, \"\\u00e9\\n\"], \"b\": {}}");
        assert_eq!(
            dumps(&json!({"k": [1]}), Opts::INDENT2_UTF8),
            "{\n  \"k\": [\n    1\n  ]\n}"
        );
    }
}
