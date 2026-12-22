//! Triage-group bodies: Task Health, Timeline Anomalies, Worst Events,
//! Critical Path, Recurring Patterns, Period / Jitter, Response Time and
//! Unified Jitter (`_populate_*` in stats.py rebuild(), via
//! `_build_task_health_table`, `_build_ux_event_table`,
//! `_build_click_rows_table` and `_build_period_table`).
//!
//! These Python tables never set a text alignment, so every cell is
//! left-aligned (Task Health band marks are centred).

use super::common::*;
use crate::stats_panel::{Block, STable, SortKey, StatsAction, TCell};
use crate::theme::hex;
use btf_core::stats::triage::{self as tr, Episode};
use btf_core::stats::ux::kind_section;
use btf_core::stats::StatsCtx;
use egui::Color32;

pub fn applies(sid: &str, _cx: &StatsCtx) -> Option<bool> {
    match sid {
        // Python mounts all of these unconditionally.
        "task_health" | "anomalies" | "worst" | "crit_path" | "patterns" | "period"
        | "response" | "jitter" => Some(true),
        _ => None,
    }
}

pub fn build(sid: &str, cx: &StatsCtx, _dark: bool) -> Option<Vec<Block>> {
    Some(match sid {
        "task_health" => task_health(cx),
        "anomalies" => anomalies(cx),
        "worst" => worst(cx),
        "crit_path" => crit_path(cx),
        "patterns" => patterns(cx),
        "period" => period(cx),
        "response" => response(cx),
        "jitter" => jitter(cx),
        _ => return None,
    })
}

/// `_build_click_rows_table` default tip when `on_row` is None.
const JUMP_OR_PLOT_TIP: &str = "Click to jump or open the matching plot";

// ---------------------------------------------------------------------------
// Cell helpers
// ---------------------------------------------------------------------------

/// Left-aligned `_format_time(int(ns), scale)` cell with a numeric sort key.
fn tl(cx: &StatsCtx, ns: i64) -> TCell {
    time_cell(cx, ns).left()
}

/// Left-aligned integer cell (`str(n)`, sort by `int`).
fn nl(n: usize) -> TCell {
    count(n).left()
}

/// `f"{float(cv) * 100:.1f}%"`, sorted by the raw CV.
fn cv_cell(cv: f64) -> TCell {
    TCell::num(format!("{:.1}%", cv * 100.0), cv).left()
}

/// Text cell with an explicit (lower-cased) text sort key.
fn text_sorted(text: impl Into<String>, key: &str) -> TCell {
    let mut c = TCell::text(text);
    c.sort = SortKey::Text(key.to_lowercase());
    c
}

// ---------------------------------------------------------------------------
// Navigation (`_navigate_ux_event` / `_emit_explore_event`)
// ---------------------------------------------------------------------------

/// `_navigate_ux_event(trace, ev)`: place C1–C2 on `[start, max(stop,
/// start+1)]`, zoom, highlight `mk`, centre `jump_ns or start` and scroll to
/// `ev.section or KIND_SECTION[kind]`. `section` overrides the episode's
/// section (`_emit_explore_event(..., section)`).
fn explore_ep(ep: &Episode, section: Option<&str>) -> StatsAction {
    let start = ep.start;
    let stop = if ep.stop != 0 { ep.stop } else { start };
    let mut mk = ep.mk.clone();
    if section.is_some() && mk.is_empty() {
        // `_emit_explore_event`: fall back to the mutex waiter's merge key.
        if let Some(w) = &ep.mutex {
            mk = w.waiter_mk.clone();
        }
    }
    let who = if !ep.task.is_empty() {
        ep.task.as_str()
    } else {
        mk.as_str()
    };
    let what = if !ep.reason.is_empty() {
        ep.reason.as_str()
    } else if !ep.kind.is_empty() {
        ep.kind
    } else {
        "episode"
    };
    let sec = match section {
        Some(s) if !s.is_empty() => s,
        _ if !ep.section.is_empty() => ep.section,
        _ => kind_section(ep.kind),
    };
    StatsAction::Explore {
        lo: start,
        hi: stop.max(start + 1),
        note: format!("{who} — {what}"),
        mk,
        section: sec.to_string(),
        ns: if ep.jump_ns != 0 { ep.jump_ns } else { start },
    }
}

fn plot(kind: &str, mk: &str) -> StatsAction {
    StatsAction::Plot {
        kind: kind.into(),
        key: mk.into(),
    }
}

// ---------------------------------------------------------------------------
// Task Health
// ---------------------------------------------------------------------------

fn band_color(band: &str) -> Color32 {
    match band {
        "ok" => hex(0x3CB371),
        "warn" => hex(0xE0A020),
        "fail" => hex(0xE07070),
        _ => hex(0x888888),
    }
}

fn task_health(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::task_health(cx);
    let mut tb = STable::new(
        "task_health",
        &[
            "Task", "Score", "Exec", "Block", "Period", "Mig", "Deadline", "CPU",
        ],
    );
    tb.empty_hint = "No task slices in this scope".into();
    for r in &rows {
        let tone = if r.score >= 80 {
            "ok"
        } else if r.score >= 60 {
            "warn"
        } else {
            "fail"
        };
        let mut cells = vec![
            TCell::text(&r.task),
            TCell::num(r.score.to_string(), r.score as f64)
                .left()
                .color(band_color(tone)),
        ];
        let marks = r.marks();
        for (i, key) in tr::HEALTH_BAND_KEYS.iter().enumerate() {
            let band = r.bands[i];
            // `_cell_clicked`: select the task, then scroll to the band's
            // section (`HEALTH_BAND_SECTION`).
            let sid = match *key {
                "execution" => "exec",
                "blocking" => "block",
                "period" => "period",
                "migration" => "migrations",
                "deadline" => "deadline",
                "cpu" => "tasks",
                _ => "task_health",
            };
            let mut act = vec![];
            if !r.mk.is_empty() {
                act.push(StatsAction::SelectTask(r.mk.clone()));
            }
            act.push(StatsAction::Section(sid.into()));
            cells.push(
                text_sorted(marks[i], band)
                    .center()
                    .color(band_color(band))
                    .tip(format!("Open the {key} statistics for this task"))
                    .on_click(StatsAction::Multi(act)),
            );
        }
        tb.push(
            cells,
            (!r.mk.is_empty()).then(|| StatsAction::SelectTask(r.mk.clone())),
        );
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Timeline Anomalies / Worst Events (`_build_ux_event_table`)
// ---------------------------------------------------------------------------

fn ux_event_table(cx: &StatsCtx, rows: &[Episode], empty_hint: &str, section_id: &str) -> STable {
    let mut tb = STable::new(section_id, &["Time", "Kind", "Task", "Duration", "Why"]);
    tb.empty_hint = empty_hint.into();
    for ev in rows {
        let kind = tr::kind_label_or(ev.kind);
        let why = if ev.reason.is_empty() {
            kind.to_string()
        } else {
            ev.reason.clone()
        };
        tb.push(
            vec![
                tl(cx, ev.start)
                    .color(LINK)
                    .tip("Click to zoom, place C1–C2, and open the matching table"),
                text_sorted(kind, ev.kind),
                TCell::text(&ev.task),
                tl(cx, ev.duration),
                text_sorted(why, &ev.reason),
            ],
            Some(explore_ep(ev, None)),
        );
    }
    tb
}

fn anomalies(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::timeline_anomalies(cx);
    // `_investigate_anomaly` / `_sync_anomaly_investigate_btn`: "Investigate…"
    // hands the top anomaly to the AI tab.
    let on = crate::ai_panel::ai_enabled();
    let (action, tip) = match rows.first() {
        _ if !on => (None, "Enable AI Assistant in Settings → AI"),
        None => (None, "No timeline anomalies in this scope"),
        Some(ev) => (
            Some(StatsAction::AskAi {
                template: "investigate".into(),
                extra: format!(
                    "Investigate this timeline anomaly: kind={} task={} jump:{} duration={} why={}.",
                    ev.kind,
                    if ev.task.is_empty() { &ev.mk } else { &ev.task },
                    if ev.jump_ns != 0 { ev.jump_ns } else { ev.start },
                    ev.duration,
                    ev.reason
                ),
            }),
            "Open the AI Assistant and investigate the selected or top anomaly",
        ),
    };
    vec![
        Block::Button {
            label: "Investigate…".into(),
            action,
            tip: tip.into(),
        },
        Block::Table(ux_event_table(
            cx,
            &rows,
            "No timeline anomalies in this scope",
            "anomalies",
        )),
    ]
}

fn worst(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::worst_events(cx);
    vec![Block::Table(ux_event_table(
        cx,
        &rows,
        "No episodes in this scope",
        "worst",
    ))]
}

// ---------------------------------------------------------------------------
// Critical Path
// ---------------------------------------------------------------------------

fn crit_path(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::critical_path(cx);
    let mut tb = STable::new(
        "crit_path",
        &[
            "Task", "Duration", "Exec", "Preempt", "Wait", "Mig", "Other",
        ],
    );
    tb.empty_hint = "Need at least one on-CPU slice".into();
    for r in &rows {
        let win = r.window();
        let row_act = explore_ep(&win, None);
        let comp = |ev: Option<&Episode>| -> StatsAction {
            ev.map(|e| explore_ep(e, None))
                .unwrap_or_else(|| row_act.clone())
        };
        let link = |c: TCell, a: StatsAction| c.color(LINK).tip(JUMP_OR_PLOT_TIP).on_click(a);
        let cells = vec![
            link(TCell::text(&r.task), row_act.clone()),
            link(tl(cx, r.duration), row_act.clone()),
            link(tl(cx, r.exec_ns), comp(Some(&r.exec_ev))),
            link(tl(cx, r.preempt_ns), comp(r.preempt_ev.as_ref())),
            link(tl(cx, r.wait_ns), comp(r.wait_ev.as_ref())),
            link(tl(cx, r.migration_ns), comp(r.mig_ev.as_ref())),
            link(tl(cx, r.other_ns), comp(Some(&r.other_ev))),
        ];
        tb.push(cells, Some(row_act));
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Recurring Patterns
// ---------------------------------------------------------------------------

fn patterns(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::patterns(cx);
    let mut tb = STable::new("patterns", &["Task", "Kind", "Count", "Worst", "Why"]);
    tb.empty_hint = "No repeating anomaly kinds in this scope".into();
    for r in &rows {
        // The pattern dict itself is navigated: worst instance's window,
        // section "patterns", note "<task> — N× <kind> for <task>".
        let ev = Episode {
            kind: r.kind,
            task: r.task.clone(),
            mk: r.mk.clone(),
            start: r.start,
            stop: r.stop,
            duration: r.duration,
            jump_ns: r.jump_ns,
            section: "patterns",
            reason: r.reason.clone(),
            ..Default::default()
        };
        tb.push(
            vec![
                TCell::text(&r.task).color(LINK).tip(JUMP_OR_PLOT_TIP),
                text_sorted(tr::kind_label_or(r.kind), r.kind),
                nl(r.count),
                tl(cx, r.duration),
                TCell::text(&r.reason),
            ],
            Some(explore_ep(&ev, None)),
        );
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Period / Jitter (`_build_period_table`)
// ---------------------------------------------------------------------------

fn period(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::periods(cx);
    let mut tb = STable::new(
        "period",
        &[
            "Task", "N", "Expected", "Min", "Avg", "Max", "p95", "p99", "RMS", "CV", "Missed",
            "Extra", "Burst", "Spark",
        ],
    );
    tb.empty_hint = "Need at least 3 inter-arrival gaps per task".into();
    const TIP: &str = "Click to jump to that activation gap";
    for r in &rows {
        let gap = |ev: &Episode| explore_ep(ev, Some("period"));
        let link = |c: TCell, a: StatsAction| c.color(LINK).tip(TIP).on_click(a);
        let cells = vec![
            link(TCell::text(&r.task), plot("inter", &r.mk)),
            nl(r.n),
            link(tl(cx, r.expected_ns), gap(&r.p50_ev)),
            link(tl(cx, r.min_ns), gap(&r.min_ev)),
            link(tl(cx, r.avg_ns), gap(&r.p50_ev)),
            link(tl(cx, r.max_ns), gap(&r.max_ev)),
            link(tl(cx, r.p95_ns), gap(&r.p95_ev)),
            link(tl(cx, r.p99_ns), gap(&r.p99_ev)),
            tl(cx, r.rms_ns),
            cv_cell(r.cv),
            link(nl(r.missed), gap(&r.miss_ev)),
            nl(r.extra),
            nl(r.burst),
            TCell::text(&r.spark),
        ];
        // Unlinked columns (N, RMS, CV, Extra, Burst, Spark) open the worst gap.
        tb.push(cells, Some(gap(&r.worst_ev)));
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Response Time
// ---------------------------------------------------------------------------

fn response(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::response_times(cx);
    let mut tb = STable::new(
        "response",
        &[
            "Task", "N", "Min", "Avg", "Max", "p50", "p90", "p95", "p99", "p99.9", "Jitter", "CV",
        ],
    );
    tb.empty_hint = "Need at least one on-CPU slice".into();
    for r in &rows {
        let s = &r.stats;
        let worst = explore_ep(&r.worst_ev, None);
        let link = |c: TCell, a: StatsAction| c.color(LINK).tip(JUMP_OR_PLOT_TIP).on_click(a);
        let cells = vec![
            link(TCell::text(&r.task), plot("response", &r.mk)),
            link(nl(s.n), worst.clone()),
            link(tl(cx, s.min_ns), explore_ep(&r.min_ev, None)),
            link(tl(cx, s.avg_ns), worst.clone()),
            link(tl(cx, s.max_ns), explore_ep(&r.max_ev, None)),
            link(tl(cx, s.p50_ns), explore_ep(&r.p50_ev, None)),
            link(tl(cx, s.p90_ns), explore_ep(&r.p90_ev, None)),
            link(tl(cx, s.p95_ns), explore_ep(&r.p95_ev, None)),
            link(tl(cx, s.p99_ns), explore_ep(&r.p99_ev, None)),
            link(tl(cx, s.p999_ns), explore_ep(&r.p999_ev, None)),
            link(tl(cx, s.jitter_ns), worst.clone()),
            link(cv_cell(s.cv), worst.clone()),
        ];
        tb.push(cells, Some(worst));
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Unified Jitter
// ---------------------------------------------------------------------------

fn jitter(cx: &StatsCtx) -> Vec<Block> {
    let rows = tr::jitter(cx);
    let mut tb = STable::new(
        "jitter",
        &[
            "Task", "Exec", "Exec CV", "Block", "Block CV", "Inter", "Inter CV", "Response",
            "Resp CV", "Dispatch", "Disp CV", "Wake", "Wake CV",
        ],
    );
    tb.empty_hint = "No timing samples in this scope".into();
    // `_on_jitter_cell` plot kind per metric pair; Wake (stand-in) opens the
    // blocking plot.
    const PLOT_KIND: [&str; 6] = ["exec", "block", "inter", "response", "dispatch", "block"];
    for r in &rows {
        let has_mk = !r.mk.is_empty();
        let cell = |c: TCell, kind: &str| {
            let c = c.color(LINK).tip(JUMP_OR_PLOT_TIP);
            if has_mk {
                c.on_click(plot(kind, &r.mk))
            } else {
                c
            }
        };
        let mut cells = vec![cell(TCell::text(&r.task), "exec")];
        for k in 0..6 {
            cells.push(cell(tl(cx, r.jitter_ns[k]), PLOT_KIND[k]));
            cells.push(cell(cv_cell(r.cv[k]), PLOT_KIND[k]));
        }
        tb.push(cells, None);
    }
    vec![Block::Table(tb)]
}
