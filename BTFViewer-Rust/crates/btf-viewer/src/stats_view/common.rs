//! Cell / formatting helpers shared by the section-body modules.

use crate::stats_panel::{Block, TCell};
use crate::theme::hex;
use btf_core::stats::StatsCtx;
use egui::Color32;

/// Clickable-cell colour (`#88AAFF`).
pub const LINK: Color32 = hex(0x88AAFF);

pub fn note(s: impl Into<String>) -> Block {
    Block::Note(s.into())
}

/// `_format_time(ns, trace.time_scale)` (3 decimals, half-up).
pub fn ft(cx: &StatsCtx, ns: i64) -> String {
    btf_core::stats::common::ft(ns as f64, cx.ts())
}

pub fn time_cell(cx: &StatsCtx, ns: i64) -> TCell {
    TCell::num(ft(cx, ns), ns as f64)
}

pub fn pct1(v: f64) -> TCell {
    TCell::num(format!("{v:.1}%"), v)
}

pub fn count(n: usize) -> TCell {
    TCell::num(n.to_string(), n as f64)
}

pub fn link_cell(s: &str, tip: &str) -> TCell {
    TCell::text(s).color(LINK).tip(tip)
}

/// Python `f"{v:,.0f}"`.
pub fn commas0(v: f64) -> String {
    let r = format!("{v:.0}");
    let (neg, digits) = match r.strip_prefix('-') {
        Some(d) => (true, d.to_string()),
        None => (false, r),
    };
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}
