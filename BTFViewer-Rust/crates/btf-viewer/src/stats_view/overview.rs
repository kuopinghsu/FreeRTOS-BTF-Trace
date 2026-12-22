//! Overview-group bodies: Core Utilization, Core Time Breakdown, Concurrent
//! Core Active, Switch Reason, Scheduling Load, Kernel Switch Overhead, Idle
//! Analysis, Top Tasks, Trace Health (`_populate_*` in stats.py rebuild()).

use super::common::*;
use crate::stats_panel::{Block, LbMetrics, STable, StatsAction, TCell, UtilRow};
use crate::theme::hex;
use btf_core::stats::overview as ov;
use btf_core::stats::StatsCtx;

pub fn applies(sid: &str, cx: &StatsCtx) -> Option<bool> {
    match sid {
        // Python mounts these only when the trace has cores.
        "cores" | "core_breakdown" | "concurrency" | "switch_reason" | "sched_load"
        | "switch_overhead" => Some(!cx.t.core_names.is_empty()),
        "idle" | "tasks" | "health" => Some(true),
        _ => None,
    }
}

pub fn build(sid: &str, cx: &StatsCtx, dark: bool) -> Option<Vec<Block>> {
    Some(match sid {
        "cores" => cores(cx),
        "core_breakdown" => core_breakdown(cx),
        "concurrency" => concurrency(cx),
        "switch_reason" => switch_reason(cx),
        "sched_load" => sched_load(cx),
        "switch_overhead" => switch_overhead(cx),
        "idle" => idle(cx),
        "tasks" => tasks(cx),
        "health" => health(cx, dark),
        _ => return None,
    })
}

fn cores(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::core_util_rows(cx);
    let pcts: Vec<f64> = rows.iter().map(|r| r.pct).collect();
    let gauge = if rows.len() >= 2 {
        ov::load_balance_metrics(&pcts).map(|lb| LbMetrics {
            score: lb.score,
            stddev: lb.stddev,
            gini: lb.gini,
        })
    } else {
        None
    };
    vec![Block::Util {
        rows: rows
            .iter()
            .map(|r| UtilRow {
                label: format!("  {}:", r.core),
                pct: r.pct,
                action: None,
            })
            .collect(),
        height_key: "cores".into(),
        gauge,
        chunk: hex(0x5FCF6F),
        pct_color: hex(0x77BB77),
    }]
}

fn core_breakdown(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::core_breakdown_rows(cx);
    if rows.is_empty() {
        return vec![note("No core segments")];
    }
    let mut tb = STable::new(
        "core_breakdown",
        &["Core", "Active %", "Idle %", "Tick %", "Gap %"],
    );
    for r in &rows {
        let cells = vec![
            TCell::text(&r.core).color(LINK).tip(format!(
                "Click to show \u{2018}{}\u{2019} in Core View",
                r.core
            )),
            pct1(r.active_pct()),
            pct1(r.idle_pct()),
            pct1(r.tick_pct()),
            pct1(r.gap_pct()),
        ];
        tb.push(cells, Some(StatsAction::ShowCore(r.core.clone())));
    }
    vec![Block::Table(tb)]
}

fn concurrency(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::concurrency_rows(cx);
    if rows.is_empty() {
        return vec![note("No active core intervals")];
    }
    let mut tb = STable::new("concurrency", &["Active Cores", "Duration", "% of Span"]);
    for r in &rows {
        let n = r.n_active;
        tb.push(
            vec![
                TCell::num(n.to_string(), n as f64).left().tip(format!(
                    "Click to open interval-duration plot for {n} active core(s)"
                )),
                time_cell(cx, r.dur_ns),
                pct1(r.pct),
            ],
            Some(StatsAction::Plot {
                kind: "concurrency".into(),
                key: n.to_string(),
            }),
        );
    }
    vec![Block::Table(tb)]
}

fn switch_reason(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::switch_reason_rows(cx);
    let mut tb = STable::new(
        "switch_reason",
        &[
            "Task",
            "Preempted",
            "Blocked",
            "Suspended",
            "Period",
            "Other",
            "Total",
            "Preempt/s",
        ],
    );
    tb.empty_hint = "No off-CPU switches in this scope".into();
    for r in &rows {
        tb.push(
            vec![
                link_cell(&r.name, "Click to view distribution chart"),
                count(r.preempted).left(),
                count(r.blocked).left(),
                count(r.suspended).left(),
                count(r.period_wait).left(),
                count(r.unknown).left(),
                count(r.total).left(),
                TCell::num(
                    ov::fmt_rate_per_s(Some(r.preempt_rate_per_s)),
                    r.preempt_rate_per_s,
                )
                .left(),
            ],
            (!r.mk.is_empty()).then(|| StatsAction::SelectTask(r.mk.clone())),
        );
    }
    vec![Block::Table(tb)]
}

fn sched_load(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::sched_load_rows(cx);
    let mut tb = STable::new(
        "sched_load",
        &[
            "Time",
            "Ctx sw",
            "Ctx sw/s",
            "Busiest core",
            "Util σ",
            "LB score",
        ],
    );
    tb.empty_hint = "No on-CPU slices in this scope".into();
    for r in &rows {
        let busiest = if r.busiest_core.is_empty() {
            "—".to_string()
        } else {
            r.busiest_core.clone()
        };
        tb.push(
            vec![
                time_cell(cx, r.start)
                    .left()
                    .color(LINK)
                    .tip("Click to jump or open the matching plot"),
                count(r.ctx).left(),
                TCell::num(commas0(r.ctx_per_s), r.ctx_per_s).left(),
                TCell::text(busiest).left(),
                pct1(r.sigma_pct).left(),
                match r.lb_score {
                    Some(v) => TCell::num(format!("{v:.0}"), v),
                    None => TCell::num("—", -1.0),
                }
                .left(),
            ],
            Some(StatsAction::Explore {
                lo: r.start,
                hi: r.stop.max(r.start + 1),
                mk: String::new(),
                section: "sched_load".into(),
                ns: r.jump_ns,
                note: format!(
                    "{} — sched_load",
                    if r.busiest_core.is_empty() {
                        "CPU"
                    } else {
                        &r.busiest_core
                    }
                ),
            }),
        );
    }
    vec![Block::Table(tb)]
}

fn switch_overhead(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::switch_overhead_rows(cx);
    if rows.is_empty() {
        return vec![note("No context switches")];
    }
    let mut tb = STable::new(
        "switch_overhead",
        &[
            "Core",
            "Switches",
            "Min",
            "Avg",
            "Max",
            "Total Overhead",
            "% of Core",
        ],
    );
    for r in &rows {
        tb.push(
            vec![
                TCell::text(&r.core)
                    .tip(format!("Click to open switch-overhead plot for {}", r.core)),
                count(r.switches),
                time_cell(cx, r.min_ns),
                time_cell(cx, r.avg_ns),
                time_cell(cx, r.max_ns),
                time_cell(cx, r.total_ns),
                TCell::num(format!("{:.2}%", r.pct), r.pct),
            ],
            Some(StatsAction::Plot {
                kind: "switch_overhead".into(),
                key: r.core.clone(),
            }),
        );
    }
    vec![Block::Table(tb)]
}

fn idle(cx: &StatsCtx) -> Vec<Block> {
    let ia = ov::idle_rows(cx);
    let mut out = vec![];
    if ia.all_idle_span_ns > 0 {
        out.push(note(format!(
            "Longest all-cores-idle window: {} at {}",
            ft(cx, ia.all_idle_span_ns),
            ft(cx, ia.all_idle_start_ns)
        )));
    }
    let mut tb = STable::new("idle", &["Core", "Idle total", "Longest", "Frags", "p95"]);
    tb.empty_hint = "No idle time in this scope".into();
    for r in &ia.rows {
        tb.push(
            vec![
                link_cell(&r.core, "Click to view idle-fragment distribution chart"),
                time_cell(cx, r.total_ns).left(),
                time_cell(cx, r.longest_ns).left(),
                count(r.frags).left(),
                time_cell(cx, r.p95_ns).left(),
            ],
            Some(StatsAction::Plot {
                kind: "idle".into(),
                key: r.core.clone(),
            }),
        );
    }
    out.push(Block::Table(tb));
    out
}

fn tasks(cx: &StatsCtx) -> Vec<Block> {
    let rows = ov::task_cpu_rows(cx);
    if rows.is_empty() {
        return vec![note("No user tasks found")];
    }
    vec![Block::Util {
        rows: rows
            .iter()
            .map(|r| UtilRow {
                label: format!("  {}", r.name),
                pct: r.pct,
                action: Some(StatsAction::SelectTask(r.mk.clone())),
            })
            .collect(),
        height_key: "tasks".into(),
        gauge: None,
        chunk: hex(0x5B9BD5),
        pct_color: hex(0x6AAADD),
    }]
}

fn health(cx: &StatsCtx, dark: bool) -> Vec<Block> {
    let th = ov::tick_health_rows(cx);
    if th.tick_count == 0 {
        return vec![note("No STI TICK events")];
    }
    let col = match th.health {
        "good" => hex(0x5FCF6F),
        "warning" => hex(0xE8C84A),
        "critical" => hex(0xE85D5D),
        _ => hex(0x888888),
    };
    let cv_pct = th.tick_cv * 100.0;
    let mut out = vec![Block::Colored(
        format!(
            "{}  ·  {} ticks  ·  avg {}  ·  max gap {}",
            th.health.to_uppercase(),
            btf_core::io::fmt_thousands(th.tick_count as i64),
            ft(cx, th.avg_period),
            ft(cx, th.max_gap)
        ),
        col,
    )];
    // `_tick_mode_badge_style`
    let (bg, fg) = match (dark, th.is_tickless) {
        (true, true) => (0x3A2E15, 0xFFB74D),
        (true, false) => (0x162336, 0x64B5F6),
        (false, true) => (0xFFF4E5, 0xFFB74D),
        (false, false) => (0xE8F4FC, 0x64B5F6),
    };
    out.push(Block::Badge {
        text: format!(
            "{} · CV {cv_pct:.1}%",
            if th.is_tickless { "TICKLESS" } else { "TICK" }
        ),
        bg: hex(bg),
        fg: hex(fg),
        tip: format!(
            "{} mode detected (interval CV={cv_pct:.1}%): {}",
            if th.is_tickless { "Tickless" } else { "Tick" },
            if th.is_tickless {
                "tick intervals vary because the scheduler suppresses ticks during idle."
            } else {
                "tick intervals are constant."
            }
        ),
        tick_dist: th.tick_count >= 2,
    });
    if th.is_tickless {
        out.push(note("Tickless mode: tick intervals vary."));
    }
    if !th.large_gaps.is_empty() {
        out.push(note(format!(
            "{} large gap(s) · ~{} missed ticks",
            th.large_gaps.len(),
            th.missed_estimate
        )));
        let mut tb = STable::new("health", &["Start", "End", "Gap", "Missed"]);
        for g in &th.large_gaps {
            tb.push(
                vec![
                    time_cell(cx, g.start),
                    time_cell(cx, g.end),
                    time_cell(cx, g.gap),
                    count(g.missed as usize),
                ],
                None,
            );
        }
        out.push(Block::Table(tb));
    }
    out
}
