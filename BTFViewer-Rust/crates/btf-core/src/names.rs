//! Task-name / numeric-token helpers.
//!
//! Port of the "Task-name helpers" block in `btf_viewer_pkg/parser.py`
//! (`_parse_task_name`, `_task_display_name`, `_task_merge_key`, …) and the
//! STI channel helpers from `config.py`.

use once_cell::sync::Lazy;
use regex::Regex;

pub const MAX_SAFE_INT_DIGITS: usize = 24;

static TASK_BRACKET_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^\[((?:0[xX][0-9a-fA-F]+|\d+))/((?:0[xX][0-9a-fA-F]+|\d+))\](.+)$").unwrap()
});
static TASK_SUFFIX_BRACKET_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(.+?)\[((?:0[xX][0-9a-fA-F]+|\d+))\]$").unwrap());
static TASK_SUFFIX_PAREN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(.+?)\(((?:0[xX][0-9a-fA-F]+|\d+))\)$").unwrap());
static IDLE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^idle(?:\s*(\d+))?\s*(?:\((?:0[xX][0-9a-fA-F]+|\d+)\))?$").unwrap()
});
static BTF_HEX_INT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[-+]?0[xX][0-9a-fA-F]+$").unwrap());
static BTF_DEC_INT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[-+]?\d+$").unwrap());
/// `config._STI_EXPANDABLE_RE`
pub static STI_EXPANDABLE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^tag([0-7])?_event$").unwrap());

/// The latest time taken, either way from 0. No clock gets there, and what is
/// worked out from two such times still fits.
pub const MAX_TIME: i64 = 1 << 61;

/// A time that did not come from a trace, kept to that limit.
pub fn time_from(v: f64) -> i64 {
    (v as i64).clamp(-MAX_TIME, MAX_TIME)
}

/// `_try_parse_btf_int`: decimal or `0x` / `+0x` / `-0x` hex.
pub fn try_parse_btf_int(s: &str) -> Option<i64> {
    let raw = s.trim();
    if raw.is_empty() || raw.chars().count() > MAX_SAFE_INT_DIGITS {
        return None;
    }
    if raw.bytes().all(|b| b.is_ascii_digit()) {
        return raw.parse::<i128>().ok().and_then(|v| i64::try_from(v).ok());
    }
    if BTF_HEX_INT_RE.is_match(raw) {
        let (neg, rest) = match raw.as_bytes()[0] {
            b'-' => (true, &raw[1..]),
            b'+' => (false, &raw[1..]),
            _ => (false, raw),
        };
        let v = i128::from_str_radix(&rest[2..], 16).ok()?;
        let v = if neg { -v } else { v };
        return i64::try_from(v).ok();
    }
    if BTF_DEC_INT_RE.is_match(raw) {
        return raw.parse::<i128>().ok().and_then(|v| i64::try_from(v).ok());
    }
    None
}

/// `_parse_int_token`
pub fn parse_int_token(s: &str, default: i64) -> i64 {
    try_parse_btf_int(s).unwrap_or(default)
}

/// `_safe_int` (base 10)
pub fn safe_int(s: &str, default: i64) -> i64 {
    if s.is_empty() || s.len() > MAX_SAFE_INT_DIGITS {
        return default;
    }
    s.trim().parse::<i64>().unwrap_or(default)
}

/// `_format_int_token_display`
pub fn format_int_token_display(token: &str, value: i64) -> String {
    if token.starts_with("0x") || token.starts_with("0X") {
        format!("0x{:X}", value)
    } else {
        value.to_string()
    }
}

fn task_id_display_string(raw: &str, task_id: i64) -> String {
    for re in [
        &*TASK_BRACKET_RE,
        &*TASK_SUFFIX_BRACKET_RE,
        &*TASK_SUFFIX_PAREN_RE,
    ] {
        if let Some(c) = re.captures(raw) {
            return format_int_token_display(c.get(2).unwrap().as_str(), task_id);
        }
    }
    task_id.to_string()
}

/// `_parse_task_name` → (core_id, task_id, display_name).
pub fn parse_task_name(raw: &str) -> (Option<i64>, Option<i64>, String) {
    if IDLE_RE.is_match(raw) {
        return (None, None, raw.to_string());
    }
    if let Some(c) = TASK_BRACKET_RE.captures(raw) {
        return (
            Some(parse_int_token(&c[1], 0)),
            Some(parse_int_token(&c[2], 0)),
            c[3].trim().to_string(),
        );
    }
    if let Some(c) = TASK_SUFFIX_BRACKET_RE.captures(raw) {
        return (
            None,
            Some(parse_int_token(&c[2], 0)),
            c[1].trim().to_string(),
        );
    }
    if let Some(c) = TASK_SUFFIX_PAREN_RE.captures(raw) {
        return (
            None,
            Some(parse_int_token(&c[2], 0)),
            c[1].trim().to_string(),
        );
    }
    (None, None, raw.to_string())
}

/// Just the name part of `_parse_task_name` (index 2).
pub fn task_name_part(raw: &str) -> String {
    parse_task_name(raw).2
}

pub fn is_idle_task_name(name: &str) -> bool {
    IDLE_RE.is_match(name)
}

pub fn idle_task_index(name: &str) -> i64 {
    IDLE_RE
        .captures(name)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0)
}

pub fn normalize_idle_name(name: &str) -> String {
    match IDLE_RE.captures(name) {
        Some(c) => match c.get(1) {
            Some(idx) => format!("idle{}", idx.as_str()),
            None => "idle".to_string(),
        },
        None => name.to_string(),
    }
}

/// `_task_display_name`: `Name[id]` for regular tasks; bare name for IDLE/TICK.
pub fn task_display_name(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix('\0') {
        if let Some(sep) = rest.find('\0') {
            if sep > 0 {
                let task_id = &rest[..sep];
                let name = &rest[sep + 1..];
                if name == "TICK" {
                    return name.to_string();
                }
                if is_idle_task_name(name) {
                    return normalize_idle_name(name);
                }
                return format!("{}[{}]", name, task_id);
            }
        }
    }
    if IDLE_RE.is_match(raw) {
        return normalize_idle_name(raw);
    }
    let (_, task_id, name) = parse_task_name(raw);
    if is_idle_task_name(&name) {
        return normalize_idle_name(&name);
    }
    if let Some(tid) = task_id {
        if name != "TICK" {
            return format!("{}[{}]", name, task_id_display_string(raw, tid));
        }
    }
    name
}

/// `_task_sort_key`: user tasks first, then IDLE, then TICK.
pub fn task_sort_key(raw: &str) -> (u8, i64, String) {
    let (_, task_id, name) = parse_task_name(raw);
    let group = if is_idle_task_name(&name) {
        2
    } else if name == "TICK" {
        3
    } else {
        1
    };
    (group, task_id.unwrap_or(0), name)
}

/// `_task_merge_key`: ignores core id so cross-core rows merge in task view.
pub fn task_merge_key(raw: &str) -> String {
    let (_, task_id, name) = parse_task_name(raw);
    match task_id {
        Some(tid) => format!("\0{}\0{}", tid, name),
        None => raw.to_string(),
    }
}

pub fn is_core_entity(name: &str) -> bool {
    name.starts_with("Core_")
}

/// Core id from a task entity such as `[1/3]Foo` → `Core_1`.
pub fn core_from_task_entity(entity: &str) -> Option<String> {
    parse_task_name(entity).0.map(|c| format!("Core_{}", c))
}

/// `parser._core_sort_key` (inside `_parse_btf`) / `_core_sort_key_tuple`.
pub fn core_sort_key(c: &str) -> (u8, i64, String) {
    if let Some(tail) = c.strip_prefix("Core_") {
        let n = if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            tail.parse::<i64>().unwrap_or(i64::MAX)
        } else {
            i64::MAX
        };
        return (0, n, c.to_string());
    }
    (1, i64::MAX, c.to_string())
}

/// `_core_short_name`: `Core_3` → `c3` (only when the tail is all digits).
pub fn core_short_name(core: &str) -> String {
    match core.strip_prefix("Core_") {
        Some(t) if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) => format!("c{}", t),
        _ => core.to_string(),
    }
}

pub fn is_tag_sti_channel(channel: &str) -> bool {
    STI_EXPANDABLE_RE.is_match(channel)
}

/// `config._sti_channel_sort_key`
pub fn sti_channel_sort_key(channel: &str) -> (u8, i64, String) {
    if let Some(c) = STI_EXPANDABLE_RE.captures(channel) {
        let d = c
            .get(1)
            .map(|m| m.as_str().parse::<i64>().unwrap())
            .unwrap_or(-1);
        return (0, d, channel.to_lowercase());
    }
    (1, 0, channel.to_lowercase())
}

/// An order for numbers that a sort can rely on: NaN, which a tool call or a
/// file can bring in, comes last. `sort_by` may panic when the order it is
/// given contradicts itself.
pub trait NumOrd {
    fn num_cmp(&self, other: &Self) -> std::cmp::Ordering;
}

impl NumOrd for f64 {
    fn num_cmp(&self, other: &f64) -> std::cmp::Ordering {
        self.partial_cmp(other).unwrap_or_else(|| self.is_nan().cmp(&other.is_nan()))
    }
}

impl NumOrd for (f64, f64, f64) {
    fn num_cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.num_cmp(&o.0).then(self.1.num_cmp(&o.1)).then(self.2.num_cmp(&o.2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_with_nan_have_an_order() {
        let mut v: Vec<f64> = (0..200u32).map(|i| i.wrapping_mul(2_654_435_761) >> 24).map(|n| if n % 4 == 0 { f64::NAN } else { n.into() }).collect();
        v.sort_by(|a, b| a.num_cmp(b));
        let n = v.iter().position(|x| x.is_nan()).unwrap();
        assert!(v[..n].is_sorted() && v[n..].iter().all(|x| x.is_nan()));
        assert_eq!((-0.0f64).num_cmp(&0.0), std::cmp::Ordering::Equal);
    }

    #[test]
    fn names() {
        assert_eq!(
            parse_task_name("[0/0001]MainCtrl"),
            (Some(0), Some(1), "MainCtrl".into())
        );
        assert_eq!(
            parse_task_name("Worker[0x8]"),
            (None, Some(8), "Worker".into())
        );
        assert_eq!(
            parse_task_name("trace_test(42)"),
            (None, Some(42), "trace_test".into())
        );
        assert_eq!(task_display_name("Worker[0x8]"), "Worker[0x8]");
        assert_eq!(task_display_name("IDLE[2]"), "idle");
        assert_eq!(task_display_name("idle 3(0x10)"), "idle3");
        assert_eq!(task_merge_key("[1/1]MyTask"), task_merge_key("[0/1]MyTask"));
        assert_eq!(task_display_name(&task_merge_key("SR[271]")), "SR[271]");
        assert_eq!(try_parse_btf_int("-0x10"), Some(-16));
        assert_eq!(try_parse_btf_int("+12"), Some(12));
        assert_eq!(try_parse_btf_int("1.5"), None);
    }
}
