//! Sync-group bodies: Preemption Chain Analysis, Preemption Matrix, Priority
//! Inheritance, Mutex / Semaphore (+ pairing issues), Queue, Queue Backlog /
//! Semaphore Level, Waiter × Owner, Mutex Blocking, Interval Analysis and Tag
//! Analysis (`_populate_*` closures in stats.py `rebuild()`).
//!
//! Table builders mirror the Python helpers they come from:
//! - `_build_click_rows_table`: every cell left-aligned (Qt default), column 0
//!   link-coloured with the row tooltip, row click → `on_row` or
//!   `_activate_ux_event` (→ [`StatsAction::Explore`]).
//! - `_build_stats_table(include_variability=True)`: label column left, the
//!   rest right-aligned, every cell carries the "Click to view distribution
//!   chart for …" tooltip, small-sample percentile caption below.

use super::common::*;
use crate::stats_panel::{Block, STable, SortKey, StatsAction, TCell};
use crate::theme::hex;
use btf_core::io::fmt_thousands;
use btf_core::names::{is_idle_task_name, parse_task_name, task_merge_key};
use btf_core::stats::common::nearest_rank;
use btf_core::stats::syncs as sy;
use btf_core::stats::StatsCtx;
use btf_core::{BtfTrace, TaskSegment};
use egui::Color32;
use indexmap::IndexMap;
use std::collections::HashMap;

/// Warning / bounce highlight (`#F39C12`).
const ORANGE: Color32 = hex(0xF39C12);
/// Error / L/M/H highlight (`#E74C3C`).
const RED: Color32 = hex(0xE74C3C);

/// `parser.PERCENTILE_METHOD_NOTE`
const PERCENTILE_METHOD_NOTE: &str =
    "Percentiles use nearest rank: the value at position ⌈n·p⌉ of the sorted samples.";

pub fn applies(sid: &str, cx: &StatsCtx) -> Option<bool> {
    match sid {
        // Python mounts these only with the matching STI instrumentation.
        "priority" => Some(cx.t.has_priority_instrumentation),
        "sync" | "queue" | "sync_level" => Some(cx.t.has_sync_object_instrumentation),
        "preemption" | "preempt_matrix" | "wait_owner" | "mutex_block" | "intervals" | "tags" => {
            Some(true)
        }
        _ => None,
    }
}

pub fn build(sid: &str, cx: &StatsCtx, _dark: bool) -> Option<Vec<Block>> {
    Some(match sid {
        "preemption" => preemption(cx),
        "preempt_matrix" => preempt_matrix(cx),
        "priority" => priority(cx),
        "sync" => sync(cx),
        "queue" => queue(cx),
        "sync_level" => sync_level(cx),
        "wait_owner" => wait_owner(cx),
        "mutex_block" => mutex_block(cx),
        "intervals" => intervals(cx),
        "tags" => tags(cx),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Left-aligned cell with a numeric sort key (click-rows tables).
fn lnum(s: impl Into<String>, key: f64) -> TCell {
    TCell::num(s, key).left()
}

/// Left-aligned formatted time with an ns sort key.
fn ltime(cx: &StatsCtx, ns: i64) -> TCell {
    lnum(ft(cx, ns), ns as f64)
}

/// `_navigate_ux_event(ev)`: C1–C2 on [start, max(stop or start, start + 1)],
/// highlight `mk`, centre `jump_ns or start`, scroll Statistics to `section`.
fn explore(
    start: i64,
    stop: i64,
    jump_ns: i64,
    mk: &str,
    section: &str,
    note: String,
) -> StatsAction {
    let stop = if stop != 0 { stop } else { start };
    StatsAction::Explore {
        lo: start,
        hi: stop.max(start + 1),
        mk: mk.to_string(),
        section: section.to_string(),
        ns: if jump_ns != 0 { jump_ns } else { start },
        note,
    }
}

/// `"Showing first N of M rows — use Export for the full list."`
fn cap_note(shown: usize, total: usize) -> String {
    format!(
        "Showing first {} of {} rows — use Export for the full list.",
        fmt_thousands(shown as i64),
        fmt_thousands(total as i64)
    )
}

/// `parser._percentile_sample_note(counts)`.
fn percentile_sample_note(counts: impl Iterator<Item = usize>) -> String {
    let (mut lt20, mut lt100) = (0i64, 0i64);
    for n in counts {
        if n > 0 && n < 20 {
            lt20 += 1;
        } else if (20..100).contains(&n) {
            lt100 += 1;
        }
    }
    let mut bits = vec![];
    if lt20 > 0 {
        bits.push(format!(
            "{} row(s) with fewer than 20 samples: p95 and p99 are the max",
            fmt_thousands(lt20)
        ));
    }
    if lt100 > 0 {
        bits.push(format!(
            "{} row(s) with 20–99 samples: p99 is the max",
            fmt_thousands(lt100)
        ));
    }
    if bits.is_empty() {
        return String::new();
    }
    format!(
        "Small samples — {}. {PERCENTILE_METHOD_NOTE}",
        bits.join("; ")
    )
}

/// `_build_stats_table(include_variability=True)` header tooltips.
fn variability_header_tips(headers: &[&str]) -> Vec<String> {
    headers
        .iter()
        .map(|h| match *h {
            "Jitter" => "Observed range: maximum minus minimum sample duration".to_string(),
            "σ" => "Population standard deviation of sample durations in scope".to_string(),
            "p50" | "p95" | "p99" => PERCENTILE_METHOD_NOTE.to_string(),
            _ => String::new(),
        })
        .collect()
}

/// `_is_background_task(trace, mk)`: idle or TICK.
fn is_background_task(t: &BtfTrace, mk: &str) -> bool {
    let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
    let name = parse_task_name(raw).2;
    is_idle_task_name(&name) || name == "TICK"
}

// ---------------------------------------------------------------------------
// Preemption Chain Analysis
// ---------------------------------------------------------------------------

fn preemption(cx: &StatsCtx) -> Vec<Block> {
    let pc = sy::preemption_rows(cx);
    let mut out = vec![];
    if pc.truncated {
        out.push(note(format!(
            "Showing top {} pairs by total preemption time.",
            fmt_thousands(sy::PREEMPTION_CHAIN_MAX_ROWS as i64)
        )));
    }
    if pc.rows.is_empty() {
        out.push(note(if cx.scoped() {
            "No preemption events in cursor range"
        } else {
            "No preemption events found (single-task or idle-only trace)"
        }));
        return out;
    }
    // `_build_preemption_table`: Victim / Preemptor left with tooltips, the
    // numbers right-aligned; a row click opens the preemption plot.
    let tip = "Click to view preemption distribution chart";
    let mut tb = STable::new(
        "preemption",
        &["Victim", "Preemptor", "Count", "Total", "Avg", "Max"],
    );
    for r in &pc.rows {
        tb.push(
            vec![
                TCell::text(&r.victim).tip(tip),
                TCell::text(&r.preemptor).tip(tip),
                count(r.count),
                TCell::num(&r.total, r.total_ns as f64),
                TCell::num(&r.avg, r.avg_ns as f64),
                TCell::num(&r.max, r.max_ns as f64),
            ],
            Some(StatsAction::Plot {
                kind: "preempt".into(),
                key: format!("{}|{}", r.victim_mk, r.preemptor),
            }),
        );
    }
    out.push(Block::Table(tb));
    out
}

// ---------------------------------------------------------------------------
// Preemption Matrix (ranking + victim × preemptor matrix)
// ---------------------------------------------------------------------------

fn preempt_matrix(cx: &StatsCtx) -> Vec<Block> {
    let d = sy::preempt_matrix_rows(cx);
    let mut out = vec![];
    if d.ranks.is_empty() {
        out.push(note("No preemption overlaps in this scope"));
    } else {
        let tip = "Click to jump or open the matching plot";
        let mut tb = STable::new(
            "preempt_matrix",
            &["Victim", "Count", "Total", "Max", "Top preemptors", "Story"],
        );
        for r in &d.ranks {
            let w = &r.worst;
            // `_activate_ux_event(r["worst"])`: the pair dict carries no
            // "mk"/"task", so Python highlights nothing (note " — preempt").
            tb.push(
                vec![
                    TCell::text(&r.task).color(LINK).tip(tip),
                    lnum(r.count.to_string(), r.count as f64),
                    ltime(cx, r.total_ns),
                    ltime(cx, r.max_ns),
                    TCell::text(&r.top_label),
                    TCell::text(&r.story),
                ],
                Some(explore(
                    w.start,
                    w.stop,
                    w.jump_ns,
                    "",
                    "preempt_matrix",
                    " — preempt".into(),
                )),
            );
        }
        out.push(Block::Table(tb));
    }
    let m = &d.matrix;
    if !m.tasks.is_empty() {
        let mut tb = STable::new("preempt_matrix", &[]);
        tb.headers = std::iter::once("Victim \\ Preemptor".to_string())
            .chain(m.tasks.iter().map(|t| t.label().to_string()))
            .collect();
        for v in &m.tasks {
            let mut cells = vec![TCell::text(&v.task)];
            for c in &m.tasks {
                let rec = m.cells.get(&format!("{}|{}", v.mk, c.mk));
                let ns = rec.map(|r| r.ns).unwrap_or(0);
                match rec {
                    Some(rec) if ns != 0 && v.mk != c.mk => {
                        // Python passes the victim display name as "mk" and the
                        // main window resolves it to the merge key; use it directly.
                        cells.push(lnum(ft(cx, ns), ns as f64).color(LINK).on_click(explore(
                            rec.start,
                            0,
                            rec.jump_ns,
                            &v.mk,
                            "preempt_matrix",
                            format!("{} — episode", rec.victim),
                        )));
                    }
                    _ => cells.push(lnum("—", ns as f64)),
                }
            }
            tb.push(cells, None);
        }
        out.push(Block::Table(tb));
    }
    out
}

// ---------------------------------------------------------------------------
// Priority Inheritance
// ---------------------------------------------------------------------------

fn priority(cx: &StatsCtx) -> Vec<Block> {
    let t = cx.t;
    let rows = sy::priority_rows(cx);
    if rows.is_empty() {
        return vec![note(if cx.scoped() {
            "No priority boosts in cursor range"
        } else {
            "No priority boosts in trace"
        })];
    }
    let mut tb = STable::new(
        "priority",
        &[
            "Task",
            "Base",
            "Peak",
            "Boosts",
            "Boosted",
            "Invert (worst)",
            "Invert (total)",
            "Pattern",
        ],
    );
    for r in &rows {
        let mut pattern = TCell::text(&r.pattern);
        if r.pattern.contains("L/M/H") {
            pattern = pattern.color(RED);
        }
        tb.push(
            vec![
                TCell::text(&r.label).tip(format!(
                    "Click to jump to the first priority boost for {}",
                    r.label
                )),
                TCell::num(r.base_pri.to_string(), r.base_pri as f64),
                TCell::num(r.peak_pri.to_string(), r.peak_pri as f64),
                count(r.boosts)
                    .color(LINK)
                    .tip(format!(
                        "Click to view boost duration distribution for {}",
                        r.label
                    ))
                    .on_click(StatsAction::Plot {
                        kind: "priority".into(),
                        key: r.mk.clone(),
                    }),
                TCell::num(&r.total, r.total_ns as f64),
                TCell::num(&r.inv_worst, r.inv_worst_ns as f64),
                TCell::num(&r.inv_total, r.inv_total_ns as f64),
                pattern,
            ],
            first_boost_action(t, &r.mk),
        );
    }
    let mut out = vec![Block::Table(tb)];
    let n = priority_holder_note(cx);
    if !n.is_empty() {
        out.push(note(n));
    }
    out
}

/// `_on_priority_click` → `_scroll_to_priority_episode(first episode)`: zoom
/// to the boost with a 10 % margin, lock the task and centre on the boost.
fn first_boost_action(t: &BtfTrace, mk: &str) -> Option<StatsAction> {
    let ep = t
        .priority_episodes_by_mk
        .get(mk)?
        .iter()
        .min_by_key(|e| e.start_ns)?;
    let margin = ((ep.stop_ns - ep.start_ns).div_euclid(10)).max(1);
    let lo = (ep.start_ns - margin).max(t.time_min);
    let hi = (ep.stop_ns + margin).min(t.time_max);
    let jump = StatsAction::JumpTask {
        mk: mk.to_string(),
        ns: ep.start_ns,
    };
    Some(if hi > lo {
        StatsAction::Multi(vec![StatsAction::Range(lo, hi), jump])
    } else {
        jump
    })
}

/// `parser._priority_holder_note(trace, lo, hi)`.
fn priority_holder_note(cx: &StatsCtx) -> String {
    let t = cx.t;
    let (mut on_t, mut off_t, mut never) = (0i64, 0i64, 0i64);
    let mut b2r: Vec<i64> = vec![];
    for ep in &t.priority_episodes {
        if ep.truncated {
            continue;
        }
        if let (Some(lo), Some(hi)) = (cx.lo, cx.hi) {
            if !(lo <= ep.start_ns && ep.stop_ns <= hi) {
                continue;
            }
        }
        // _priority_episode_cpu_split
        let mut on = 0i64;
        let mut first: Option<i64> = None;
        for s in t
            .seg_map_by_merge_key
            .get(&ep.mk)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            let a = s.start.max(ep.start_ns);
            let b = s.end.min(ep.stop_ns);
            if b > a {
                on += b - a;
                if first.map_or(true, |f| a < f) {
                    first = Some(a);
                }
            }
        }
        let dur = (ep.stop_ns - ep.start_ns).max(0);
        on_t += on;
        off_t += (dur - on).max(0);
        match first {
            Some(f) => b2r.push(f - ep.start_ns),
            None => never += 1,
        }
    }
    let total = on_t + off_t;
    if total <= 0 {
        return String::new();
    }
    let mut s = format!(
        "While boosted, tasks were on-CPU {} ({:.0}%) and off-CPU {}",
        ft(cx, on_t),
        100.0 * on_t as f64 / total as f64,
        ft(cx, off_t)
    );
    if !b2r.is_empty() {
        b2r.sort_unstable();
        s.push_str(&format!(
            "; boost→run median {}, max {} over {} episode(s)",
            ft(cx, nearest_rank(&b2r, 0.5)),
            ft(cx, *b2r.last().unwrap()),
            fmt_thousands(b2r.len() as i64)
        ));
    }
    if never > 0 {
        s.push_str(&format!(
            "; {} episode(s) ended before the task ran",
            fmt_thousands(never)
        ));
    }
    s.push('.');
    s
}

// ---------------------------------------------------------------------------
// Mutex / Semaphore, Queue
// ---------------------------------------------------------------------------

/// The 12-column object table shared by Mutex / Semaphore and Queue.
fn sync_object_table(key: &str, rows: &[sy::SyncObjectRow]) -> STable {
    let mut tb = STable::new(
        key,
        &[
            "Object", "Kind", "Holds", "Issues", "Bounces", "Bounce %", "Avg hold", "p95 hold",
            "p99 hold", "Overlap", "MaxNest", "Status",
        ],
    );
    for r in rows {
        let mut kind = TCell::text(r.kind_display());
        kind.sort = SortKey::Text(r.kind.to_lowercase());
        let mut bounces = count(r.bounces);
        if r.bounces > 0 {
            bounces = bounces.color(ORANGE);
        }
        let mut bpct = TCell::num(r.bounce_pct_text(), r.bounce_pct);
        if r.holds > 0 && r.bounce_pct >= sy::WF_PAIR_BOUNCE_PCT {
            bpct = bpct.color(ORANGE);
        }
        let rank = match r.status {
            "error" => 0.0,
            "warning" => 1.0,
            "ok" => 2.0,
            _ => 3.0,
        };
        let mut status = lnum(r.status_label, rank);
        if r.status != "ok" {
            status = status.color(if r.status == "error" { RED } else { ORANGE });
        }
        tb.push(
            vec![
                TCell::text(&r.label)
                    .color(LINK)
                    .tip("Click to view hold-duration distribution chart"),
                kind,
                count(r.holds),
                count(r.issues),
                bounces,
                bpct,
                TCell::num(&r.avg, r.avg_ns as f64),
                TCell::num(&r.p95, r.p95_ns as f64),
                TCell::num(&r.p99, r.p99_ns as f64),
                count(r.waiters),
                count(r.max_nest),
                status,
            ],
            Some(StatsAction::Plot {
                kind: "sync_hold".into(),
                key: r.key.clone(),
            }),
        );
    }
    tb
}

fn sync(cx: &StatsCtx) -> Vec<Block> {
    let rows = sy::sync_rows(cx);
    if rows.is_empty() {
        return vec![note(if cx.scoped() {
            "No mutex/sem activity in cursor range"
        } else {
            "No mutex/sem STI events in trace"
        })];
    }
    let mut out = vec![Block::Table(sync_object_table("sync", &rows))];
    let ex = sy::sync_exclusion_note(&rows);
    if !ex.is_empty() {
        out.push(note(ex));
    }
    // Pairing issues (capped like `cap_stats_table_rows`: first N in trace
    // order, sorting applies to the shown rows only).
    let issues = sy::sync_issues_in_scope(cx);
    if issues.is_empty() {
        return out;
    }
    let cap = crate::stats_catalog::TABLE_ROW_CAP;
    let shown = &issues[..issues.len().min(cap)];
    let mut tb = STable::new(
        "sync_issues",
        &["Object", "Time", "Detail", "Issue", "Task", "Core"],
    );
    for iss in shown {
        let tip = format!("Jump, zoom, and annotate at {}", ft(cx, iss.time_ns));
        let obj = iss.obj_key.clone().filter(|s| !s.is_empty());
        let mut obj_cell = TCell::text(obj.clone().unwrap_or_else(|| "—".into()));
        obj_cell.sort = SortKey::Text(obj.unwrap_or_default().to_lowercase());
        let mut task_cell = TCell::text(if iss.task_label.is_empty() {
            "—".to_string()
        } else {
            iss.task_label.clone()
        });
        task_cell.sort = SortKey::Text(iss.task_label.to_lowercase());
        let mut kind_cell = TCell::text(&iss.kind);
        match iss.severity {
            "error" => kind_cell = kind_cell.color(RED),
            "warning" => kind_cell = kind_cell.color(ORANGE),
            _ => {}
        }
        tb.push(
            vec![
                obj_cell.tip(&tip),
                time_cell(cx, iss.time_ns).tip(&tip),
                TCell::text(&iss.detail).tip(&tip),
                kind_cell.tip(&tip),
                task_cell.tip(&tip),
                TCell::text(&iss.core).tip(&tip),
            ],
            Some(sync_issue_action(cx.t, &iss.core, iss.time_ns)),
        );
    }
    out.push(Block::Table(tb));
    if issues.len() > cap {
        out.push(note(cap_note(cap, issues.len())));
    }
    out
}

/// `parser._segment_at_core_time`.
fn segment_at_core_time<'a>(t: &'a BtfTrace, core: &str, time_ns: i64) -> Option<&'a TaskSegment> {
    let segs = t.core_segs.get(core)?;
    let lo = segs
        .partition_point(|s| s.start < time_ns)
        .saturating_sub(1);
    for s in &segs[lo.min(segs.len())..] {
        if s.start > time_ns {
            break;
        }
        if s.end >= time_ns {
            return Some(s);
        }
    }
    None
}

/// `_scroll_to_sync_issue`: zoom to the segment running on the issue's core
/// (10 % margin), else to ±max(1000, span / 200) around the issue time.
fn sync_issue_action(t: &BtfTrace, core: &str, time_ns: i64) -> StatsAction {
    let (lo, hi) = match segment_at_core_time(t, core, time_ns) {
        Some(seg) => {
            let margin = ((seg.end - seg.start).div_euclid(10)).max(1);
            (
                (seg.start - margin).max(t.time_min),
                (seg.end + margin).min(t.time_max),
            )
        }
        None => {
            let span = ((t.time_max - t.time_min).div_euclid(200)).max(1000);
            (
                (time_ns - span).max(t.time_min),
                (time_ns + span).min(t.time_max),
            )
        }
    };
    if hi > lo {
        StatsAction::Range(lo, hi)
    } else {
        StatsAction::JumpNs(time_ns)
    }
}

fn queue(cx: &StatsCtx) -> Vec<Block> {
    let rows = sy::queue_rows(cx);
    if rows.is_empty() {
        return vec![note(if cx.scoped() {
            "No queue activity in cursor range"
        } else {
            "No queue send/recv STI events in trace"
        })];
    }
    vec![
        Block::Table(sync_object_table("queue", &rows)),
        note(sy::QUEUE_PAIRING_NOTE),
    ]
}

// ---------------------------------------------------------------------------
// Queue Backlog / Semaphore Level
// ---------------------------------------------------------------------------

fn sync_level(cx: &StatsCtx) -> Vec<Block> {
    let rows = sy::sync_level_rows(cx);
    if rows.is_empty() {
        // stats_empty_label("stats_scoped_empty", message=…) adds the hint when scoped.
        return vec![note(if cx.scoped() {
            "No queue / semaphore events in this scope Turn off Limit to C1–Cn or widen the cursors."
        } else {
            "No queue / semaphore events in this scope"
        })];
    }
    let tip = "Click to jump to peak onset (or first starve)";
    let mut tb = STable::new(
        "sync_level",
        &[
            "Object",
            "Kind",
            "Peak",
            "Time at peak",
            "End level",
            "Starved",
        ],
    );
    for r in &rows {
        let jump = r.peak_start_ns.or(r.first_starve_ns);
        tb.push(
            vec![
                TCell::text(&r.label).color(LINK).tip(tip),
                TCell::text(&r.kind),
                lnum(r.peak.to_string(), r.peak as f64),
                ltime(cx, r.time_at_peak_ns),
                lnum(r.end_level.to_string(), r.end_level as f64),
                lnum(r.starved.to_string(), r.starved as f64),
            ],
            jump.map(StatsAction::JumpNs),
        );
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Waiter × Owner
// ---------------------------------------------------------------------------

fn wait_owner(cx: &StatsCtx) -> Vec<Block> {
    let m = sy::wait_owner_rows(cx);
    if m.tasks.is_empty() {
        return vec![note("No mutex handoffs in this scope")];
    }
    let mut tb = STable::new("wait_owner", &[]);
    tb.headers = std::iter::once("Waiter \\ Owner".to_string())
        .chain(m.tasks.iter().map(|t| t.label().to_string()))
        .collect();
    for w in &m.tasks {
        let mut cells = vec![TCell::text(w.label())];
        for o in &m.tasks {
            if w.mk == o.mk {
                cells.push(lnum("—", -1.0));
                continue;
            }
            match m.cell(&w.mk, &o.mk).filter(|c| c.ns != 0) {
                Some(c) => cells.push(
                    time_cell(cx, c.ns)
                        .color(LINK)
                        .tip(format!("{} handoff(s); click to zoom the longest", c.count))
                        .on_click(explore(
                            c.start,
                            c.stop,
                            c.jump_ns,
                            &c.waiter_mk,
                            "wait_owner",
                            format!("{} — episode", c.waiter),
                        )),
                ),
                None => cells.push(TCell::num("—", 0.0)),
            }
        }
        tb.push(cells, None);
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Mutex Blocking (+ top blocking contributors)
// ---------------------------------------------------------------------------

fn mutex_block(cx: &StatsCtx) -> Vec<Block> {
    let waits = sy::pair_mutex_waits(
        &sy::harvest_mutex_holds(cx.t, cx.lo, cx.hi),
        sy::mutex_handoff_slack(cx.t),
    );
    let rows = sy::mutex_blocking_table(&waits, 24);
    let mut out = vec![];
    if rows.is_empty() {
        out.push(note("No mutex waits in this scope"));
    } else {
        let tip = "Click to view mutex-wait distribution chart";
        let mut tb = STable::new(
            "mutex_block",
            &["Task", "Object", "Owner", "Count", "Total", "Max"],
        );
        for r in &rows {
            tb.push(
                vec![
                    TCell::text(&r.task).color(LINK).tip(tip),
                    TCell::text(&r.object),
                    TCell::text(&r.owner),
                    lnum(r.count.to_string(), r.count as f64),
                    ltime(cx, r.total_ns),
                    ltime(cx, r.max_ns),
                ],
                Some(StatsAction::Plot {
                    kind: "mutex_wait".into(),
                    key: format!("{}|{}", r.mk, r.object),
                }),
            );
        }
        out.push(Block::Table(tb));
    }
    let blockers = top_blocking_contributors(cx, &waits, 12);
    if !blockers.is_empty() {
        out.push(note("Top blocking contributors across mutex waits, preemption overlap, and leftover idle gaps."));
        let tip = "Click to jump or open the matching plot";
        let mut tb = STable::new(
            "mutex_block",
            &["Task", "Mutex", "Preempt", "Idle", "Total"],
        );
        for b in &blockers {
            let act = b
                .worst
                .as_ref()
                .map(|w| {
                    explore(
                        w.start,
                        w.stop,
                        w.jump_ns,
                        &b.mk,
                        "mutex_block",
                        format!("{} — {}", b.task, w.why),
                    )
                })
                .unwrap_or_else(|| {
                    explore(
                        0,
                        0,
                        0,
                        &b.mk,
                        "mutex_block",
                        format!("{} — episode", b.task),
                    )
                });
            tb.push(
                vec![
                    TCell::text(&b.task).color(LINK).tip(tip),
                    ltime(cx, b.mutex_ns),
                    ltime(cx, b.preempt_ns),
                    ltime(cx, b.idle_ns),
                    ltime(cx, b.total_ns),
                ],
                Some(act),
            );
        }
        out.push(Block::Table(tb));
    }
    out
}

/// Jump target of a blocking contributor (the longest source episode).
#[derive(Clone)]
struct Worst {
    start: i64,
    stop: i64,
    jump_ns: i64,
    duration: i64,
    /// `ev.reason or ev.kind or "episode"`
    why: String,
}

struct Tally {
    task: String,
    ns: i64,
    worst: Worst,
}

struct Blocker {
    task: String,
    mk: String,
    mutex_ns: i64,
    preempt_ns: i64,
    idle_ns: i64,
    total_ns: i64,
    worst: Option<Worst>,
}

fn tally(map: &mut IndexMap<String, Tally>, mk: &str, task: &str, w: Worst) {
    let dur = w.duration;
    let rec = map.entry(mk.to_string()).or_insert_with(|| Tally {
        task: task.to_string(),
        ns: 0,
        worst: w.clone(),
    });
    rec.ns += dur;
    if dur > rec.worst.duration {
        rec.worst = w;
    }
}

fn or<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() {
        b
    } else {
        a
    }
}

/// `ux_explore.top_blocking_contributors(events, mutex_waits, limit)`.
fn top_blocking_contributors(cx: &StatsCtx, waits: &[sy::MutexWait], limit: usize) -> Vec<Blocker> {
    let events = cx.ux_events();
    let mut preempt: IndexMap<String, Tally> = IndexMap::new();
    for p in sy::preemption_pairs(events) {
        if p.victim_mk.is_empty() {
            continue;
        }
        let w = Worst {
            start: p.start,
            stop: p.stop,
            jump_ns: p.jump_ns,
            duration: p.duration,
            why: "preempt".into(),
        };
        tally(&mut preempt, &p.victim_mk, or(&p.victim, &p.victim_mk), w);
    }
    let mut mutex: IndexMap<String, Tally> = IndexMap::new();
    for m in waits {
        if m.waiter_mk.is_empty() {
            continue;
        }
        let w = Worst {
            start: m.start,
            stop: m.stop,
            jump_ns: m.jump_ns,
            duration: m.duration,
            why: "episode".into(),
        };
        tally(&mut mutex, &m.waiter_mk, or(&m.waiter, &m.waiter_mk), w);
    }
    let mut block: IndexMap<String, Tally> = IndexMap::new();
    for ev in events.iter().filter(|e| e.kind == "block") {
        if ev.mk.is_empty() {
            continue;
        }
        let why = or(or(&ev.reason, ev.kind), "episode").to_string();
        let w = Worst {
            start: ev.start,
            stop: ev.stop,
            jump_ns: ev.jump_ns,
            duration: ev.duration,
            why,
        };
        tally(&mut block, &ev.mk, or(&ev.task, &ev.mk), w);
    }
    let mut keys: Vec<&String> = preempt.keys().collect();
    for k in mutex.keys().chain(block.keys()) {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let mut rows: Vec<Blocker> = vec![];
    for mk in keys {
        let mutex_ns = mutex.get(mk).map(|r| r.ns).unwrap_or(0);
        let preempt_ns = preempt.get(mk).map(|r| r.ns).unwrap_or(0);
        let block_ns = block.get(mk).map(|r| r.ns).unwrap_or(0);
        let idle_ns = (block_ns - preempt_ns).max(0);
        let total = mutex_ns + preempt_ns + idle_ns;
        if total <= 0 {
            continue;
        }
        let mut worst: Option<Worst> = None;
        for src in [mutex.get(mk), preempt.get(mk), block.get(mk)]
            .into_iter()
            .flatten()
        {
            if worst
                .as_ref()
                .map_or(true, |w| src.worst.duration > w.duration)
            {
                worst = Some(src.worst.clone());
            }
        }
        let task = [mutex.get(mk), preempt.get(mk), block.get(mk)]
            .into_iter()
            .flatten()
            .map(|r| r.task.as_str())
            .find(|s| !s.is_empty())
            .unwrap_or(mk)
            .to_string();
        rows.push(Blocker {
            task,
            mk: mk.clone(),
            mutex_ns,
            preempt_ns,
            idle_ns,
            total_ns: total,
            worst,
        });
    }
    rows.sort_by(|a, b| {
        b.total_ns
            .cmp(&a.total_ns)
            .then_with(|| a.task.cmp(&b.task))
    });
    rows.truncate(limit.clamp(1, 40));
    rows
}

// ---------------------------------------------------------------------------
// Interval Analysis
// ---------------------------------------------------------------------------

const VARIABILITY_HEADERS: [&str; 10] = [
    "Task", "Count", "Min", "Avg", "Max", "Jitter", "σ", "p50", "p95", "p99",
];

fn intervals(cx: &StatsCtx) -> Vec<Block> {
    let rows = sy::interval_rows(cx);
    let mut out = vec![];
    if rows.is_empty() {
        out.push(note(if cx.scoped() {
            "No interval data in cursor range"
        } else {
            "No paired interval_start / interval_stop events in trace"
        }));
    } else {
        let mut tb = STable::new("intervals", &VARIABILITY_HEADERS);
        tb.header_tips = variability_header_tips(&VARIABILITY_HEADERS);
        for r in &rows {
            let tip = format!("Click to view distribution chart for {}", r.label);
            let t = |s: &String, ns: i64| TCell::num(s, ns as f64).tip(&tip);
            tb.push(
                vec![
                    TCell::text(&r.label).tip(&tip),
                    count(r.count).tip(&tip),
                    t(&r.min, r.min_ns),
                    t(&r.avg, r.avg_ns),
                    t(&r.max, r.max_ns),
                    t(&r.jitter, r.jitter_ns),
                    t(&r.sigma, r.sigma_ns),
                    t(&r.p50, r.p50_ns),
                    t(&r.p95, r.p95_ns),
                    t(&r.p99, r.p99_ns),
                ],
                Some(StatsAction::Plot {
                    kind: "interval".into(),
                    key: r.id.clone(),
                }),
            );
        }
        out.push(Block::Table(tb));
        let pn = percentile_sample_note(rows.iter().map(|r| r.count));
        if !pn.is_empty() {
            out.push(note(pn));
        }
    }
    let bn = sy::interval_boundary_note(sy::interval_boundary_count(cx));
    if !bn.is_empty() {
        out.push(note(bn));
    }
    let en = interval_exec_note(cx);
    if !en.is_empty() {
        out.push(note(en));
    }
    out
}

/// `parser._interval_exec_note(trace, lo, hi)`.
fn interval_exec_note(cx: &StatsCtx) -> String {
    let t = cx.t;
    let (mut on_t, mut wait_t, mut n) = (0i64, 0i64, 0i64);
    let mut cache: HashMap<String, (Vec<&TaskSegment>, Vec<i64>)> = HashMap::new();
    for iid in &t.interval_ids {
        for inst in t
            .interval_instances_by_id
            .get(iid)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            if let (Some(lo), Some(hi)) = (cx.lo, cx.hi) {
                if !(inst.start_ns >= lo && inst.stop_ns <= hi) {
                    continue;
                }
            }
            let Some((on, wait)) = interval_exec_split(t, inst, &mut cache) else {
                continue;
            };
            on_t += on;
            wait_t += wait;
            n += 1;
        }
    }
    let total = on_t + wait_t;
    if n == 0 || total <= 0 {
        return String::new();
    }
    format!(
        "The task running when each interval started was on-CPU {:.0}% of interval time (avg on-CPU {}, avg off-CPU {} over {} instance(s)); the rest is preemption, blocking or work done by other tasks.",
        100.0 * on_t as f64 / total as f64,
        ft(cx, on_t.div_euclid(n)),
        ft(cx, wait_t.div_euclid(n)),
        fmt_thousands(n)
    )
}

/// `parser._interval_exec_split`: (on-CPU, waiting) ns of the task running on
/// the start core when the interval started; `None` for no / idle task.
fn interval_exec_split<'a>(
    t: &'a BtfTrace,
    inst: &btf_core::IntervalInstance,
    cache: &mut HashMap<String, (Vec<&'a TaskSegment>, Vec<i64>)>,
) -> Option<(i64, i64)> {
    let segs = t.core_segs.get(&inst.start_core)?;
    if segs.is_empty() {
        return None;
    }
    let i = match t.core_seg_starts.get(&inst.start_core) {
        Some(st) if st.len() == segs.len() => st.partition_point(|s| *s <= inst.start_ns),
        _ => segs.partition_point(|s| s.start <= inst.start_ns),
    };
    if i == 0 || segs[i - 1].end < inst.start_ns {
        return None;
    }
    let mk = task_merge_key(&segs[i - 1].task);
    if is_background_task(t, &mk) {
        return None;
    }
    let (own, own_starts) = cache.entry(mk.clone()).or_insert_with(|| {
        let mut v: Vec<&TaskSegment> = t
            .seg_map_by_merge_key
            .get(&mk)
            .map(|v| v.iter().collect())
            .unwrap_or_default();
        v.sort_by_key(|s| s.start);
        let st = v.iter().map(|s| s.start).collect();
        (v, st)
    });
    let mut on = 0i64;
    let mut j = own_starts
        .partition_point(|s| *s < inst.start_ns)
        .saturating_sub(1);
    while j < own.len() && own[j].start < inst.stop_ns {
        let a = own[j].start.max(inst.start_ns);
        let b = own[j].end.min(inst.stop_ns);
        if b > a {
            on += b - a;
        }
        j += 1;
    }
    let dur = (inst.stop_ns - inst.start_ns).max(0);
    Some((on, (dur - on).max(0)))
}

// ---------------------------------------------------------------------------
// Tag Analysis
// ---------------------------------------------------------------------------

fn tags(cx: &StatsCtx) -> Vec<Block> {
    let rows = sy::tag_rows(cx);
    if rows.is_empty() {
        return vec![note(if cx.scoped() {
            "No tag samples in cursor range"
        } else {
            "No tag0_event … tag7_event STI samples in trace"
        })];
    }
    // `_build_stats_table` + inserted Channel (0) and Representation (2) columns.
    let headers = [
        "Channel",
        "Label",
        "Representation",
        "Count",
        "Min",
        "Avg",
        "Max",
        "Jitter",
        "σ",
        "p50",
        "p95",
        "p99",
    ];
    let mut tb = STable::new("tags", &headers);
    tb.header_tips = variability_header_tips(&headers);
    for r in &rows {
        let tip = format!("Click to view distribution chart for {}", r.label);
        let v = |s: &String, x: f64| TCell::num(s, x).tip(&tip);
        tb.push(
            vec![
                TCell::text(&r.channel),
                TCell::text(&r.label).tip(&tip),
                // `_tag_settings_button`
                TCell { centered: true, button: true, ..TCell::text(crate::tag_menu::button_text(cx.t, &r.channel)) }
                    .on_click(StatsAction::TagMenu { channel: r.channel.clone(), at: Default::default() }),
                count(r.count).tip(&tip),
                v(&r.min, r.min_v),
                v(&r.avg, r.avg_v),
                v(&r.max, r.max_v),
                v(&r.jitter, r.jitter_v),
                v(&r.sigma, r.sigma_v),
                v(&r.p50, r.p50_v),
                v(&r.p95, r.p95_v),
                v(&r.p99, r.p99_v),
            ],
            Some(StatsAction::Plot {
                kind: "tag".into(),
                key: r.channel.clone(),
            }),
        );
    }
    let mut out = vec![Block::Table(tb)];
    let pn = percentile_sample_note(rows.iter().map(|r| r.count));
    if !pn.is_empty() {
        out.push(note(pn));
    }
    out
}
