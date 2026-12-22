//! Python formatting semantics used by the Trace Compare port: `repr(float)`,
//! `str(list)`, `f"{x:g}"`, `f"{x:,.Nf}"`, `html.escape`, `str.strip()`.

pub use crate::stats::csv::py_float_repr;
use once_cell::sync::Lazy;
use regex::Regex;

/// Python `f"{x:.Nf}"` (Rust's fixed formatting is exact + ties-to-even,
/// like CPython's).
pub fn fixed(x: f64, n: usize) -> String {
    format!("{x:.n$}")
}

/// Python `f"{x:+.Nf}"`.
pub fn fixed_plus(x: f64, n: usize) -> String {
    format!("{x:+.n$}")
}

/// Python `f"{x:g}"` (6 significant digits, `int` values converted to float
/// first, exactly like `int.__format__("g")`).
pub fn g(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{x:.5e}");
    let (mant, ex) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = ex.parse().unwrap_or(0);
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        let dec = (5 - exp).max(0) as usize;
        strip(&format!("{x:.dec$}"))
    } else {
        format!(
            "{}e{}{:02}",
            strip(mant),
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

/// Insert `,` thousands separators into the integer part of a plain decimal
/// string (`-1234.5` → `-1,234.5`).
fn group_thousands(s: &str) -> String {
    let (sign, body) = match s.strip_prefix('-') {
        Some(b) => ("-", b),
        None => ("", s),
    };
    let (int_part, frac) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    if !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + int_part.len() / 3);
    out.push_str(sign);
    let n = int_part.len();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

/// Python `f"{x:,.Nf}"`.
pub fn fixed_commas(x: f64, n: usize) -> String {
    if !x.is_finite() {
        return fixed(x, n);
    }
    group_thousands(&fixed(x, n))
}

/// Python `f"{n:,}"` on an int.
pub fn int_commas(v: i64) -> String {
    crate::io::fmt_thousands(v)
}

/// What `str.isprintable()` is false for (categories Cc, Cf, Co, Cn, Zl, Zp,
/// Zs; the plain space is handled before this is asked).
static NONPRINTABLE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[\p{Cc}\p{Cf}\p{Co}\p{Cn}\p{Zl}\p{Zp}\p{Zs}]$").unwrap());

/// Python `repr(str)`: quote choice, and `\xNN` / `\uNNNN` / `\UNNNNNNNN`
/// for every character Python does not print as it is.
pub fn str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    let mut buf = [0u8; 4];
    for c in s.chars() {
        let u = c as u32;
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            _ if u < 0x80 => out.push_str(&format!("\\x{u:02x}")),
            _ if NONPRINTABLE_RE.is_match(c.encode_utf8(&mut buf)) => {
                if u <= 0xff {
                    out.push_str(&format!("\\x{u:02x}"));
                } else if u <= 0xffff {
                    out.push_str(&format!("\\u{u:04x}"));
                } else {
                    out.push_str(&format!("\\U{u:08x}"));
                }
            }
            _ => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python `str(list_of_str)`.
pub fn list_repr(v: &[String]) -> String {
    let parts: Vec<String> = v.iter().map(|s| str_repr(s)).collect();
    format!("[{}]", parts.join(", "))
}

/// Python `html.escape(s, quote=True)`.
pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

/// Python `str.isspace()` for one character.
pub fn py_isspace(c: char) -> bool {
    c.is_whitespace() || matches!(c as u32, 0x1c..=0x1f)
}

/// Python `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

/// Python `s[:n]` (by code points).
pub fn take_chars(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// Python `s.lower()`.
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Python `s.upper()`.
pub fn upper(s: &str) -> String {
    s.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_matches_python() {
        assert_eq!(g(0.0), "0");
        assert_eq!(g(-0.0), "-0");
        assert_eq!(g(5.0), "5");
        assert_eq!(g(-123.0), "-123");
        assert_eq!(g(123456.0), "123456");
        assert_eq!(g(1234567.0), "1.23457e+06");
        assert_eq!(g(999999.5), "1e+06");
        assert_eq!(g(0.0001), "0.0001");
        assert_eq!(g(0.00001234), "1.234e-05");
        assert_eq!(g(1e16), "1e+16");
        assert_eq!(g(12.5), "12.5");
        assert_eq!(g(1.0 / 3.0), "0.333333");
        assert_eq!(g(f64::INFINITY), "inf");
    }

    #[test]
    fn commas_and_repr() {
        assert_eq!(fixed_commas(1234567.891, 1), "1,234,567.9");
        assert_eq!(fixed_commas(-1234.5, 0), "-1,234");
        assert_eq!(fixed_commas(999.95, 1), "1,000.0");
        assert_eq!(fixed_commas(12.0, 1), "12.0");
        assert_eq!(fixed_plus(-0.0, 1), "-0.0");
        assert_eq!(fixed_plus(0.04, 1), "+0.0");
        assert_eq!(fixed_plus(-0.04, 1), "-0.0");
        assert_eq!(list_repr(&["Core_0".into(), "Core_1".into()]), "['Core_0', 'Core_1']");
        assert_eq!(list_repr(&[]), "[]");
        assert_eq!(str_repr("it's"), "\"it's\"");
        assert_eq!(str_repr("a'b\"c"), "'a\\'b\"c'");
        assert_eq!(html_escape("<a href=\"x\">'&'</a>"), "&lt;a href=&quot;x&quot;&gt;&#x27;&amp;&#x27;&lt;/a&gt;");
        assert_eq!(take_chars("µµµ", 2), "µµ");
        assert_eq!(strip("\u{1c} x \n"), "x");
    }
}
