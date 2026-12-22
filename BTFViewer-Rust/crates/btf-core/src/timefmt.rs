//! Time formatting (port of `timeline_util._format_time*` and `parser._round_half_up`).

/// Multipliers from native unit to ns (`_NS_MULTIPLIERS`); unknown → 1.
pub fn ns_multiplier(time_scale: &str) -> f64 {
    match time_scale {
        "us" => 1_000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => 1.0,
    }
}

pub fn to_ns(value: f64, ts: &str) -> f64 {
    value * ns_multiplier(ts)
}

pub fn from_ns(ns: f64, ts: &str) -> f64 {
    ns / ns_multiplier(ts)
}

/// `_cursor_delta_frequency`: how often something `delta` apart happens.
pub fn cursor_frequency(delta: i64, ts: &str) -> String {
    let ns = to_ns(delta as f64, ts);
    if ns <= 0.0 { "∞ Hz".into() } else { format!("{:.1} Hz", 1e9 / ns) }
}

/// Fixed-point text rounded half-up on the exact binary value (JS `toFixed`).
pub fn round_half_up(value: f64, places: usize) -> String {
    if !value.is_finite() {
        return format!("{:.*}", places, value);
    }
    let neg = value.is_sign_negative();
    // Exact-ish expansion with plenty of guard digits, then round manually.
    let s = format!("{:.*}", places + 40, value.abs());
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(frac.bytes().take(places))
        .map(|b| b - b'0')
        .collect();
    let round_up = frac
        .as_bytes()
        .get(places)
        .map(|d| *d >= b'5')
        .unwrap_or(false);
    if round_up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let n_int = digits.len() - places;
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    for d in &digits[..n_int] {
        out.push((b'0' + d) as char);
    }
    if places > 0 {
        out.push('.');
        for d in &digits[n_int..] {
            out.push((b'0' + d) as char);
        }
    }
    out
}

const TIERS: [(f64, f64, &str); 4] = [
    (1_000_000_000.0, 1_000_000_000.0, "s"),
    (1_000_000.0, 1_000_000.0, "ms"),
    (1_000.0, 1_000.0, "µs"),
    (0.0, 1.0, "ns"),
];

/// `_format_time`: native-unit value → "1.234 ms".
pub fn format_time(value: f64, ts: &str, decimals: usize) -> String {
    let ns = to_ns(value, ts);
    for (th, div, label) in TIERS {
        if ns >= th {
            return format!("{} {}", round_half_up(ns / div, decimals), label);
        }
    }
    format!("{} ns", round_half_up(ns, decimals))
}

/// `_format_time_trim`: drops trailing zeros.
pub fn format_time_trim(value: f64, ts: &str) -> String {
    let text = format_time(value, ts, 3);
    let Some((num, unit)) = text.rsplit_once(' ') else {
        return text;
    };
    let Some((whole, frac)) = num.split_once('.') else {
        return text;
    };
    let frac = frac.trim_end_matches('0');
    if frac.is_empty() {
        format!("{whole} {unit}")
    } else {
        format!("{whole}.{frac} {unit}")
    }
}

/// `_format_time_web` (Marks page): always with `decimals` decimals.
pub fn format_time_web(t: f64, ts: &str, decimals: usize) -> String {
    format_time(t, ts, decimals)
}

/// `_format_timescale_per_px` → "1.3 ms/px".
pub fn format_timescale_per_px(v: f64, ts: &str) -> String {
    let ns = to_ns(v, ts);
    for (th, div, label) in TIERS {
        if ns >= th {
            return format!("{:.1} {}/px", ns / div, label);
        }
    }
    format!("{:.1} ns/px", ns)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fmt() {
        assert_eq!(round_half_up(0.125, 2), "0.13");
        assert_eq!(round_half_up(2.5, 0), "3");
        assert_eq!(round_half_up(-0.0001, 2), "-0.00");
        assert_eq!(format_time(1414000.0, "us", 3), "1.414 s");
        assert_eq!(format_time(18.0, "us", 3), "18.000 µs");
        assert_eq!(format_time_trim(19.0, "us"), "19 µs");
        assert_eq!(format_timescale_per_px(1300.0, "us"), "1.3 ms/px");
    }
}
