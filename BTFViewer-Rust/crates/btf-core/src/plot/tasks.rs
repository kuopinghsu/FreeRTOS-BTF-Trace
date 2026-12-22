//! Task metric plot points (`_build_plot_points` for exec, block, inter,
//! response, dispatch, activation, ready_gap, preempt, mig_* and pair_*).
//!
//! Builders ported from parser.py: `_dispatch_latency_plot_points`,
//! `_migration_dwell/rate/gap_plot_points`, `_parse_pair_plot_key`,
//! `_pair_gap/rate_plot_points`, `_activation_latency_plot_points`,
//! `_ready_gap_plot_points`, `_preemption_chain_plot_points`.

use super::{Payload, PlotColor, PlotData, PlotPoint, PlotRequest};
use crate::model::{BtfTrace, MigrationEvent, TaskSegment};
use crate::names::task_display_name;
use crate::stats::common::{py_round, seg_fully_in_range, seg_overlaps_range};
use crate::stats::sched::pair_migrations;
use crate::stats::syncs::{collect_preemption_events, preemption_pairs, preemptor_ranking};
use crate::stats::timing::{classify_offcpu_gaps, dispatch_latency_by_mk};
use crate::stats::triage::{analyze_response_times, analyze_task_periods};
use crate::stats::ux::UxEvent;
use crate::stats::StatsCtx;
use crate::timefmt::format_time;

/// `_PAIR_PLOT_KEY_SEP`.
pub const PAIR_PLOT_KEY_SEP: char = '\u{0}';
/// `_PAIR_BOUNCE_POINT_COLOR` (`#FF9800`).
const PAIR_BOUNCE_POINT_COLOR: u32 = 0xFF9800;

pub fn seg_payload(s: &TaskSegment) -> Payload {
    Payload::Segment {
        task: s.task.to_string(),
        start: s.start,
        end: s.end,
        core: s.core.to_string(),
    }
}

fn mig_payload(m: &MigrationEvent) -> Payload {
    Payload::Migration {
        ns: m.ns,
        merge_key: m.merge_key.clone(),
        from_core: m.from_core.clone(),
        to_core: m.to_core.clone(),
    }
}

fn pt(x: i64, y: i64, payload: Payload) -> PlotPoint {
    PlotPoint {
        x,
        y: y as f64,
        payload,
        color: None,
    }
}

fn in_scope(lo: Option<i64>, hi: Option<i64>, v: i64) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => lo <= v && v <= hi,
        _ => true,
    }
}

/// `trace.task_repr.get(mk, mk)`.
fn raw_name<'a>(t: &'a BtfTrace, mk: &'a str) -> &'a str {
    t.task_repr.get(mk).map(String::as_str).unwrap_or(mk)
}

/// `str(e.get("mk") or e.get("task") or "")`.
fn ux_mk(e: &UxEvent) -> &str {
    if e.mk.is_empty() {
        &e.task
    } else {
        &e.mk
    }
}

/// `_parse_pair_plot_key`.
fn parse_pair_plot_key(key: &str) -> Option<(&str, &str)> {
    if key.is_empty() {
        return None;
    }
    let (fc, tc) = key.split_once(PAIR_PLOT_KEY_SEP)?;
    if fc.is_empty() || tc.is_empty() {
        return None;
    }
    Some((fc, tc))
}

/// `_pair_migrations(trace, fc, tc, lo=None, hi=None)` (full trace).
fn pair_migrations_full<'a>(t: &'a BtfTrace, fc: &str, tc: &str) -> Vec<&'a MigrationEvent> {
    let mut out: Vec<&MigrationEvent> = t
        .migrations
        .iter()
        .filter(|m| m.from_core == fc && m.to_core == tc)
        .collect();
    out.sort_by_key(|m| m.ns);
    out
}

/// `_build_plot_points` for the task kinds listed in the module doc.
pub fn build(cx: &StatsCtx, req: &PlotRequest) -> Option<PlotData> {
    let t = cx.t;
    let (lo, hi) = (cx.lo, cx.hi);
    let kind = req.kind.as_str();
    let mk = req.mk.as_str();
    let ts = t.time_scale.as_str();
    let raw = raw_name(t, mk);
    let name = task_display_name(raw);
    let task_color = || PlotColor::Task(raw.to_string());
    let data = |title: String, color: PlotColor, points: Vec<PlotPoint>| PlotData {
        kind: kind.to_string(),
        mk: mk.to_string(),
        title,
        color,
        points,
        preemptor: None,
    };

    match kind {
        "mig_dwell" | "mig_rate" | "mig_gap" => {
            let (title, points) = match kind {
                "mig_dwell" => (
                    format!("{name} — On-Core Dwell Time"),
                    mig_dwell_points(t, mk, lo, hi),
                ),
                "mig_rate" => (
                    format!("{name} — Time Between Migrations"),
                    mig_rate_points(t, mk, lo, hi),
                ),
                _ => (
                    format!("{name} — Migration Gap"),
                    mig_gap_points(t, mk, lo, hi),
                ),
            };
            return Some(data(title, task_color(), points));
        }
        "pair_gap" | "pair_rate" => {
            let (fc, tc) = parse_pair_plot_key(mk)?;
            let migs = pair_migrations(cx, fc, tc);
            if migs.is_empty() {
                return None;
            }
            let bounce_ns = &t.lock_bounce_migration_ns;
            let bounces = migs.iter().filter(|m| bounce_ns.contains(&m.ns)).count();
            let bounce_pct = 100.0 * bounces as f64 / migs.len() as f64;
            let gap_sum: i128 = migs.iter().map(|m| m.gap_ns as i128).sum();
            let avg_gap = gap_sum.div_euclid(migs.len() as i128) as i64;
            let hdr = format!(
                "{fc} → {tc} · {} migr · Bounce {bounce_pct:.1}% · Avg Gap {}",
                migs.len(),
                format_time(avg_gap as f64, ts, 3)
            );
            let color = PlotColor::Core(fc.to_string());
            let (title, points) = if kind == "pair_gap" {
                (format!("{hdr} — Migration Gap"), pair_gap_points(t, &migs))
            } else {
                (
                    format!("{hdr} — Time Between Pair Migrations"),
                    pair_rate_points(t, fc, tc, lo, hi),
                )
            };
            if points.is_empty() {
                return None;
            }
            return Some(data(title, color, points));
        }
        "dispatch" => {
            if t.seg_map_by_merge_key.get(mk).is_none_or(|s| s.is_empty()) {
                return None;
            }
            let by_mk = dispatch_latency_by_mk(t, lo, hi);
            let points: Vec<PlotPoint> = by_mk
                .get(mk)
                .map(|d| {
                    d.points
                        .iter()
                        .map(|(x, lat, seg)| pt(*x, *lat, seg_payload(seg)))
                        .collect()
                })
                .unwrap_or_default();
            if points.is_empty() {
                return None;
            }
            return Some(data(
                format!("{name} — Dispatch Latency"),
                task_color(),
                points,
            ));
        }
        "activation" => {
            let points = activation_points(cx.ux_events(), mk, lo, hi);
            if points.is_empty() {
                return None;
            }
            return Some(data(
                format!("{name} — Fitted Periodic Deviation"),
                task_color(),
                points,
            ));
        }
        "ready_gap" => {
            let gaps = classify_offcpu_gaps(t, lo, hi);
            let points: Vec<PlotPoint> = gaps
                .get(mk)
                .map(|v| {
                    v.iter()
                        .filter(|(gap, k, _)| k.is_ready() && *gap > 0)
                        .map(|(gap, _, at)| pt(*at, *gap, Payload::None))
                        .collect()
                })
                .unwrap_or_default();
            if points.is_empty() {
                return None;
            }
            return Some(data(
                format!("{name} — Ready-Gap Duration"),
                task_color(),
                points,
            ));
        }
        _ => {}
    }

    let segs = t
        .seg_map_by_merge_key
        .get(mk)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if segs.is_empty() {
        return None;
    }
    let scope = match (lo, hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let mut preemptor_out = None;
    let (title, points) = match kind {
        "exec" => {
            let points = segs
                .iter()
                .filter(|s| scope.is_none_or(|(a, b)| seg_fully_in_range(s, a, b)))
                .filter(|s| s.end > s.start)
                .map(|s| pt(s.start, s.end - s.start, seg_payload(s)))
                .collect();
            (format!("{name} — Execution Time"), points)
        }
        "block" => {
            let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
            ordered.sort_by_key(|s| s.start); // stable
            let mut points = Vec::new();
            for w in ordered.windows(2) {
                let (prev, nxt) = (w[0], w[1]);
                if let Some((a, b)) = scope {
                    if !(seg_fully_in_range(prev, a, b) && seg_fully_in_range(nxt, a, b)) {
                        continue;
                    }
                }
                let gap = nxt.start - prev.end;
                if gap > 0 {
                    points.push(pt(nxt.start, gap, seg_payload(nxt)));
                }
            }
            (format!("{name} — Off-CPU Gap"), points)
        }
        "inter" => {
            let mut starts: Vec<i64> = segs.iter().map(|s| s.start).collect();
            starts.sort_unstable();
            // `{s.start: s for s in segs}`: the last segment with a start wins.
            let mut start_to_seg: std::collections::HashMap<i64, &TaskSegment> =
                std::collections::HashMap::new();
            for s in segs {
                start_to_seg.insert(s.start, s);
            }
            let mut points = Vec::new();
            for i in 1..starts.len() {
                if starts[i] <= starts[i - 1] {
                    continue;
                }
                if let Some((a, b)) = scope {
                    if starts[i] < a || starts[i] > b {
                        continue;
                    }
                }
                let payload = start_to_seg
                    .get(&starts[i])
                    .map(|s| seg_payload(s))
                    .unwrap_or(Payload::None);
                points.push(pt(starts[i], starts[i] - starts[i - 1], payload));
            }
            (format!("{name} — Inter-Arrival Time"), points)
        }
        "response" => {
            let evs: Vec<UxEvent> = cx
                .ux_events()
                .iter()
                .filter(|e| e.mk == mk && e.kind == "exec")
                .cloned()
                .collect();
            let model = analyze_response_times(&evs);
            let points = model
                .events
                .iter()
                .filter(|e| e.duration > 0)
                .map(|e| {
                    pt(
                        e.start,
                        e.duration,
                        Payload::Other {
                            class: "dict",
                            ends: None,
                        },
                    )
                })
                .collect();
            (format!("{name} — Response Time (heuristic)"), points)
        }
        "preempt" => {
            let mut preemptor = req.preemptor.clone().filter(|p| !p.is_empty());
            if preemptor.is_none() {
                let ranks = preemptor_ranking(&preemption_pairs(cx.ux_events()), 16);
                if let Some(top) = ranks
                    .iter()
                    .find(|r| r.mk == mk)
                    .and_then(|r| r.top.first())
                {
                    let p = if !top.task.is_empty() {
                        top.task.clone()
                    } else {
                        top.mk.clone()
                    };
                    // `self._plot_preemptor = preemptor` (even when empty).
                    preemptor = Some(p);
                }
            }
            let pre = preemptor.clone().filter(|p| !p.is_empty())?;
            let points = collect_preemption_events(t, lo, hi)
                .into_iter()
                .filter(|e| e.victim_mk == mk && e.preemptor == pre)
                .map(|e| pt(e.time_ns, e.duration_ns, seg_payload(&e.preemptor_seg)))
                .collect();
            preemptor_out = Some(pre.clone());
            (format!("{name} ← preempted by {pre}"), points)
        }
        _ => return None,
    };
    let mut d = data(title, task_color(), points);
    d.preemptor = preemptor_out;
    Some(d)
}

/// `_migration_dwell_plot_points`.
fn mig_dwell_points(t: &BtfTrace, mk: &str, lo: Option<i64>, hi: Option<i64>) -> Vec<PlotPoint> {
    let segs = t
        .seg_map_by_merge_key
        .get(mk)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut out = Vec::new();
    for s in segs {
        let (ov_lo, ov_hi) = match (lo, hi) {
            (Some(lo), Some(hi)) => {
                if !seg_overlaps_range(s, lo, hi) {
                    continue;
                }
                (s.start.max(lo), s.end.min(hi))
            }
            _ => (s.start, s.end),
        };
        let dur = (ov_hi - ov_lo).max(0);
        if dur > 0 {
            out.push(pt(ov_lo, dur, seg_payload(s)));
        }
    }
    out
}

/// `_migration_rate_plot_points`.
fn mig_rate_points(t: &BtfTrace, mk: &str, lo: Option<i64>, hi: Option<i64>) -> Vec<PlotPoint> {
    let mut migs: Vec<&MigrationEvent> = t
        .migrations_by_mk
        .get(mk)
        .map(|v| v.iter().collect())
        .unwrap_or_default();
    migs.sort_by_key(|m| m.ns); // stable
    let mut out = Vec::new();
    for i in 1..migs.len() {
        let cur = migs[i];
        if !in_scope(lo, hi, cur.ns) {
            continue;
        }
        let gap = cur.ns - migs[i - 1].ns;
        if gap > 0 {
            out.push(pt(cur.ns, gap, mig_payload(cur)));
        }
    }
    out
}

/// `_migration_gap_plot_points` (zero gaps kept).
fn mig_gap_points(t: &BtfTrace, mk: &str, lo: Option<i64>, hi: Option<i64>) -> Vec<PlotPoint> {
    t.migrations_by_mk
        .get(mk)
        .map(|migs| {
            migs.iter()
                .filter(|m| in_scope(lo, hi, m.ns) && m.gap_ns >= 0)
                .map(|m| pt(m.ns, m.gap_ns, mig_payload(m)))
                .collect()
        })
        .unwrap_or_default()
}

fn bounce_color(t: &BtfTrace, ns: i64) -> Option<u32> {
    t.lock_bounce_migration_ns
        .contains(&ns)
        .then_some(PAIR_BOUNCE_POINT_COLOR)
}

/// `_pair_gap_plot_points` over the scoped `_pair_migrations`.
fn pair_gap_points(t: &BtfTrace, migs: &[&MigrationEvent]) -> Vec<PlotPoint> {
    migs.iter()
        .filter(|m| m.gap_ns > 0)
        .map(|m| PlotPoint {
            color: bounce_color(t, m.ns),
            ..pt(m.ns, m.gap_ns, mig_payload(m))
        })
        .collect()
}

/// `_pair_rate_plot_points`: gaps over the full-trace corridor, kept in scope.
fn pair_rate_points(
    t: &BtfTrace,
    fc: &str,
    tc: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let migs = pair_migrations_full(t, fc, tc);
    let mut out = Vec::new();
    for i in 1..migs.len() {
        let cur = migs[i];
        if !in_scope(lo, hi, cur.ns) {
            continue;
        }
        let gap = cur.ns - migs[i - 1].ns;
        if gap <= 0 {
            continue;
        }
        out.push(PlotPoint {
            color: bounce_color(t, cur.ns),
            ..pt(cur.ns, gap, mig_payload(cur))
        });
    }
    out
}

/// `_activation_latency_plot_points(trace, mk, events, lo, hi)`.
fn activation_points(
    events: &[UxEvent],
    mk: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    // `analyze_task_periods` groups by mk, so the task's own events give the
    // same row as the full list.
    let own: Vec<UxEvent> = events
        .iter()
        .filter(|e| e.kind == "inter" && ux_mk(e) == mk)
        .cloned()
        .collect();
    let period = analyze_task_periods(&own, 3)
        .iter()
        .find(|r| r.mk == mk)
        .map(|r| r.expected_ns)
        .unwrap_or(0);
    if period <= 0 {
        return Vec::new();
    }
    let mut starts: Vec<i64> = own
        .iter()
        .map(|e| e.start)
        .filter(|&s| in_scope(lo, hi, s))
        .collect();
    if starts.len() < 3 {
        return Vec::new();
    }
    starts.sort_unstable();
    let anchor = starts[0];
    starts
        .iter()
        .map(|&x| {
            let k = py_round((x - anchor) as f64 / period as f64);
            pt(x, (x - (anchor + k * period)).abs(), Payload::None)
        })
        .collect()
}
