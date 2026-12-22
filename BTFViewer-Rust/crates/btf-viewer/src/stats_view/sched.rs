//! Scheduling-group bodies: Core Migrations, Core-Pair Migration Summary,
//! Task Lifecycle, Core Affinity, Task × Core, Core Utilization Over Time and
//! Deadlines / CPU budget (`_populate_mig`, `_populate_core_pairs`,
//! `_populate_lifecycle`, `_populate_affinity`, `_populate_task_core`,
//! `_populate_core_time`, `_populate_deadline` in stats.py rebuild()).

use super::common::*;
use crate::stats_panel::{Block, CoreCell, STable, StatsAction, TCell};
use crate::theme::hex;
use btf_core::plot::PAIR_PLOT_KEY_SEP;
use btf_core::stats::sched as sc;
use btf_core::stats::StatsCtx;
use btf_core::timefmt::format_time_trim;
use egui::Color32;

/// Violation / over-budget text (`#E85D5D`).
const VIOLATION: Color32 = hex(0xE85D5D);
/// Migration summary strip text (`#9a9a9a`).
const STRIP: Color32 = hex(0x9A9A9A);

pub fn applies(sid: &str, _cx: &StatsCtx) -> Option<bool> {
    match sid {
        // Python mounts every one of these unconditionally (outside the
        // `if trace.core_names:` block); each shows its own empty state.
        "migrations" | "core_pairs" | "lifecycle" | "affinity" | "task_core" | "core_time"
        | "deadline" => Some(true),
        _ => None,
    }
}

pub fn build(sid: &str, cx: &StatsCtx, _dark: bool) -> Option<Vec<Block>> {
    Some(match sid {
        "migrations" => migrations(cx),
        "core_pairs" => core_pairs(cx),
        "lifecycle" => lifecycle(cx),
        "affinity" => affinity(cx),
        "task_core" => task_core(cx),
        "core_time" => core_time(cx),
        "deadline" => deadline(cx),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Small private helpers
// ---------------------------------------------------------------------------

/// Right-aligned cell that sorts by its lower-cased text — Python
/// `_StatsSortItem(text)` without an explicit key + `AlignRight`.
fn rtext(s: impl Into<String>) -> TCell {
    let mut c = TCell::text(s);
    c.right = true;
    c
}

/// Left-aligned cell with a numeric sort key (Qt's default alignment).
fn lnum(s: impl Into<String>, key: f64) -> TCell {
    TCell::num(s, key).left()
}

/// `timeline_util._time_label_sort_key`: formatted duration → ns (`-` → -1).
fn time_label_sort_key(text: &str) -> f64 {
    let s = text.trim();
    if s.is_empty() || s == "-" {
        return -1.0;
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 2 {
        return parts[0].parse().unwrap_or(0.0);
    }
    let Ok(v) = parts[0].parse::<f64>() else {
        return 0.0;
    };
    v * match parts[1] {
        "ns" => 1.0,
        "µs" | "us" => 1_000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => 1.0,
    }
}

/// `_pair_plot_key(from_core, to_core)`.
fn pair_plot_key(from_core: &str, to_core: &str) -> String {
    format!("{from_core}{PAIR_PLOT_KEY_SEP}{to_core}")
}

/// Core-pair row click / "Open Statistics": `_open_pair_plot` → `pair_gap` plot.
fn pair_plot(from_core: &str, to_core: &str) -> StatsAction {
    StatsAction::Plot {
        kind: "pair_gap".into(),
        key: pair_plot_key(from_core, to_core),
    }
}

/// The buttons above the core pairs: Show Events, Filter Timeline and Open
/// Statistics, on the pair selected.
pub fn pair_action(cx: &StatsCtx, from: &str, to: &str, button: usize) -> Option<StatsAction> {
    match button {
        0 => pair_show_events(cx, from, to),
        1 => {
            // Tasks that took this path, in time order.
            let mut mks: Vec<String> = vec![];
            for m in sc::pair_migrations(cx, from, to) {
                if !m.merge_key.is_empty() && !mks.contains(&m.merge_key) {
                    mks.push(m.merge_key.clone());
                }
            }
            (!mks.is_empty()).then(|| StatsAction::FilterTimeline { mks, label: format!("{from} → {to}") })
        }
        _ => Some(StatsAction::Multi(vec![StatsAction::Section("core_pairs".into()), pair_plot(from, to)])),
    }
}

/// Core-pair "Show Events": jump to the first From→To migration in scope
/// (clamped into the trace like `resolve_timestamp_evidence`) and highlight
/// its task.
fn pair_show_events(cx: &StatsCtx, from_core: &str, to_core: &str) -> Option<StatsAction> {
    let first = *sc::pair_migrations(cx, from_core, to_core).first()?;
    let (tmin, tmax) = (cx.t.time_min, cx.t.time_max);
    let ns = if tmax > tmin {
        first.ns.clamp(tmin, tmax)
    } else {
        first.ns
    };
    Some(if first.merge_key.is_empty() {
        StatsAction::JumpNs(ns)
    } else {
        StatsAction::JumpTask {
            mk: first.merge_key.clone(),
            ns,
        }
    })
}

// ---------------------------------------------------------------------------
// Core Migrations
// ---------------------------------------------------------------------------

const MIG_HEADERS: [&str; 10] = [
    "Task",
    "Migr",
    "Rate",
    "Dwell",
    "Cores",
    "Primary",
    "Ping",
    "STI±",
    "Gap after",
    "Gap (all)",
];
/// Both windows are in trace units, so their length depends on the trace.
fn mig_header_tips(time_scale: &str) -> Vec<String> {
    let t = |window: i64| format_time_trim(window as f64, time_scale);
    vec![
        "Task display name".into(),
        "Migration count in the current statistics scope".into(),
        "Migrations per second of on-CPU time; /tick = per on-CPU scheduler tick".into(),
        "Average on-CPU slice duration before block, yield, or migration".into(),
        "Distinct cores used in scope".into(),
        "Core with the most active time in scope (share %)".into(),
        format!("Ping-pong migrations (A→B→A within {})", t(sc::MIGRATION_PING_PONG_WINDOW)),
        format!("Migrations with an STI event within ±{}", t(sc::MIGRATION_STI_WINDOW)),
        "Average gap between leaving one core and running on the next (zero gaps excluded)".into(),
        "Average off-CPU gap across all of this task's slices, migrations included".into(),
    ]
}

fn migrations(cx: &StatsCtx) -> Vec<Block> {
    let rows = sc::migration_rows(cx);
    let pairs = sc::core_pair_rows(cx);
    let s = sc::migration_summary_from(cx, &rows, &pairs);
    let mut out = vec![];
    // ---- summary strip ------------------------------------------------------
    if s.has_data {
        let or_dash = |v: &str| {
            if v.is_empty() {
                "—".to_string()
            } else {
                v.to_string()
            }
        };
        let mut bits = vec![
            format!("Total {}", s.total),
            format!("Rate {}", or_dash(&s.rate_label)),
            format!("Median dwell {}", or_dash(&s.median_dwell)),
        ];
        if let Some((_, name, count)) = &s.top_task {
            bits.push(format!("Most migrated {name} ({count})"));
        }
        if let Some((f, t, count, _)) = &s.top_pair {
            bits.push(format!("Hottest {f}→{t} ({count})"));
        }
        let hint = s.thrash_hint.trim();
        if !hint.is_empty() {
            bits.push(hint.to_string());
        }
        let mut buttons: Vec<(String, String, StatsAction)> = vec![];
        // "Task × Core": highlight the most migrated task, scroll to Task × Core.
        if let Some((mk, _, _)) = s.top_task.as_ref().filter(|t| !t.0.is_empty()) {
            buttons.push((
                "Task × Core".into(),
                "Open Task × Core for the most migrated task".into(),
                StatsAction::Multi(vec![
                    StatsAction::SelectTask(mk.clone()),
                    StatsAction::Section("task_core".into()),
                ]),
            ));
        }
        // "Core pair": scroll to Core-Pair + `open_pair_heatmap` dialog.
        if s.top_pair
            .as_ref()
            .is_some_and(|p| !p.0.is_empty() && !p.1.is_empty())
        {
            let (f, t) = s
                .top_pair
                .as_ref()
                .map(|p| (p.0.clone(), p.1.clone()))
                .unwrap_or_default();
            buttons.push((
                "Core pair".into(),
                "Open Core-Pair Migration Summary / heatmap".into(),
                StatsAction::Multi(vec![
                    StatsAction::Section("core_pairs".into()),
                    StatsAction::PairInspector {
                        from: f,
                        to: t,
                        bounce: false,
                    },
                ]),
            ));
        }
        out.push(Block::Strip { text: bits.join(" · "), color: STRIP, buttons });
    }
    // ---- table ----------------------------------------------------------------
    if rows.is_empty() {
        out.push(note(if cx.scoped() {
            // stats_empty_label("stats_scoped_empty", message=…)
            "No multi-core tasks in cursor range Turn off Limit to C1–Cn or widen the cursors."
        } else {
            // empty_state_message("stats_needs_multicore")
            "No tasks ran on multiple cores. Migrations require multi-core activity in the trace."
        }));
    } else {
        let mut tb = STable::new("migrations", &MIG_HEADERS);
        tb.header_tips = mig_header_tips(&cx.t.time_scale);
        for r in &rows {
            tb.push(
                vec![
                    TCell::text(&r.name).tip(format!(
                        "Click to view migration dwell/rate/gap distribution for {}",
                        r.name
                    )),
                    lnum(r.n_mig.to_string(), r.n_mig as f64),
                    lnum(&r.migr_rate, r.rate_per_s),
                    lnum(&r.avg_dwell, r.avg_dwell_tu as f64),
                    lnum(r.n_cores.to_string(), r.n_cores as f64),
                    lnum(
                        format!("{} ({:.0}%)", r.primary, r.primary_pct),
                        r.primary_pct,
                    ),
                    lnum(r.ping_pong.to_string(), r.ping_pong as f64),
                    lnum(r.sti_near.to_string(), r.sti_near as f64),
                    lnum(&r.avg_gap_after, time_label_sort_key(&r.avg_gap_after)),
                    lnum(&r.avg_gap_other, time_label_sort_key(&r.avg_gap_other)),
                ],
                Some(StatsAction::Plot {
                    kind: "mig_dwell".into(),
                    key: r.mk.clone(),
                }),
            );
        }
        out.push(Block::Table(tb));
    }
    let base = sc::migration_gap_baseline_note(cx);
    if !base.is_empty() {
        out.push(note(base));
    }
    out
}

// ---------------------------------------------------------------------------
// Core-Pair Migration Summary
// ---------------------------------------------------------------------------

fn core_pairs(cx: &StatsCtx) -> Vec<Block> {
    let rows = sc::core_pair_rows(cx);
    if rows.is_empty() {
        return vec![note("No migrations in scope")];
    }
    let mut out = vec![];
    out.push(Block::CorePairs(
        rows.iter()
            .map(|r| {
                let text = format!(
                    "{} → {}  ·  count {}  ·  bounce {} ({:.1}%)  ·  avg gap {}",
                    r.from_core,
                    r.to_core,
                    r.count,
                    r.bounces,
                    r.bounce_pct(),
                    ft(cx, r.avg_gap)
                );
                (r.from_core.clone(), r.to_core.clone(), text)
            })
            .collect(),
    ));
    let mut tb = STable::new(
        "core_pairs",
        &["From", "To", "Count", "Bounces", "Bounce %", "Avg Gap"],
    );
    let tip =
        "Click a row to inspect this core pair (Show Events / Filter Timeline / Open Statistics)";
    for r in &rows {
        let pct = r.bounce_pct();
        tb.push(
            vec![
                TCell::text(&r.from_core),
                TCell::text(&r.to_core),
                count(r.count),
                count(r.bounces),
                TCell::num(format!("{pct:.1}%"), pct),
                time_cell(cx, r.avg_gap),
            ],
            Some(StatsAction::Multi(vec![
                StatsAction::PickPair(r.from_core.clone(), r.to_core.clone()),
                pair_plot(&r.from_core, &r.to_core),
            ])),
        );
        if let Some(t) = tb.row_tips.last_mut() {
            *t = Some(tip.to_string());
        }
    }
    out.push(Block::Table(tb));
    out
}

// ---------------------------------------------------------------------------
// Task Lifecycle
// ---------------------------------------------------------------------------

fn lifecycle(cx: &StatsCtx) -> Vec<Block> {
    let rows = sc::lifecycle_rows(cx);
    if rows.is_empty() {
        // Python keys this on `scope` (= `_scope_suffix()`), which is always
        // "" in the panel, so the unscoped wording is shown in every scope.
        return vec![note(
            "No task create/delete/suspend/resume STI events in trace",
        )];
    }
    let opt_t = |v: Option<i64>| v.map(|x| ft(cx, x)).unwrap_or_else(|| "—".into());
    let mut tb = STable::new(
        "lifecycle",
        &[
            "Task", "Created", "Deleted", "Susp/Res", "Alive", "Events", "Runs",
        ],
    );
    for r in &rows {
        // Python sorts every column but Susp/Res by its display text.
        tb.push(
            vec![
                TCell::text(&r.label).tip(format!(
                    "Click to highlight \u{2018}{}\u{2019} in the timeline",
                    r.label
                )),
                rtext(opt_t(r.create_ns)),
                rtext(opt_t(r.delete_ns)),
                TCell::num(
                    format!("{}/{}", r.suspend_count, r.resume_count),
                    (r.suspend_count + r.resume_count) as f64,
                ),
                rtext(opt_t(r.alive_ns)),
                rtext(r.event_count.to_string()),
                rtext(r.run_count.to_string()),
            ],
            Some(match r.create_ns {
                Some(ns) => StatsAction::JumpTask {
                    mk: r.mk.clone(),
                    ns,
                },
                None => StatsAction::SelectTask(r.mk.clone()),
            }),
        );
    }
    let mut out = vec![Block::Table(tb)];
    let n = sc::suspended_duration_note(cx);
    if !n.is_empty() {
        out.push(note(n));
    }
    out
}

// ---------------------------------------------------------------------------
// Core Affinity
// ---------------------------------------------------------------------------

fn affinity(cx: &StatsCtx) -> Vec<Block> {
    let rows = sc::affinity_rows(cx);
    if rows.is_empty() {
        return vec![note("No affinity_set events found")];
    }
    let mut tb = STable::new(
        "affinity",
        &["Task", "Mask", "Observed Cores", "Violations"],
    );
    for r in &rows {
        let mut viol = rtext(&r.violations);
        if r.violations != "\u{2014}" {
            viol = viol.color(VIOLATION);
        }
        tb.push(
            vec![
                TCell::text(&r.label).tip(format!(
                    "Click to highlight \u{2018}{}\u{2019} in the timeline",
                    r.label
                )),
                TCell::text(&r.mask_hex),
                TCell::text(&r.observed),
                viol,
            ],
            (!r.mk.is_empty()).then(|| StatsAction::SelectTask(r.mk.clone())),
        );
    }
    let mut out = vec![Block::Table(tb)];
    let n = sc::affinity_change_note(cx);
    if !n.is_empty() {
        out.push(note(n));
    }
    out
}

// ---------------------------------------------------------------------------
// Task × Core
// ---------------------------------------------------------------------------

fn task_core(cx: &StatsCtx) -> Vec<Block> {
    let m = sc::task_core_rows(cx);
    if m.rows.is_empty() || m.cores.is_empty() {
        return vec![note("No on-CPU slices in this scope")];
    }
    let mut out = vec![Block::TaskCore];
    let headers: Vec<&str> = std::iter::once("Task")
        .chain(m.cores.iter().map(|c| c.as_str()))
        .collect();
    let mut tb = STable::new("task_core", &headers);
    for r in &m.rows {
        let pick = |core: &str| StatsAction::PickCore(CoreCell { mk: r.mk.clone(), task: if r.task.is_empty() { r.mk.clone() } else { r.task.clone() }, core: core.into() });
        let mut cells = vec![TCell::text(&r.task)
            .color(LINK)
            .tip("Click to select / highlight this task")
            .on_click(StatsAction::Multi(vec![pick(""), StatsAction::SelectTask(r.mk.clone())]))];
        for c in &r.cells {
            if c.ns != 0 {
                cells.push(
                    TCell::num(format!("{:.1}%", c.pct_span), c.pct_span)
                        .color(LINK)
                        .tip(format!(
                            "{} on {} ({:.1}% of this task)",
                            ft(cx, c.ns),
                            c.core,
                            c.pct_task
                        ))
                        .on_click(StatsAction::Multi(vec![pick(&c.core), StatsAction::Explore {
                            lo: c.start,
                            hi: c.stop.max(c.start + 1),
                            mk: r.mk.clone(),
                            section: "task_core".into(),
                            ns: if c.jump_ns != 0 { c.jump_ns } else { c.start },
                            note: format!(
                                "{} — exec",
                                if r.task.is_empty() { &r.mk } else { &r.task }
                            ),
                        }])),
                );
            } else {
                cells.push(TCell::num("—", c.pct_span));
            }
        }
        tb.push(cells, None);
    }
    out.push(Block::Table(tb));
    out
}

// ---------------------------------------------------------------------------
// Core Utilization Over Time
// ---------------------------------------------------------------------------

fn core_time(cx: &StatsCtx) -> Vec<Block> {
    let g = sc::core_time_rows(cx);
    if g.bins.is_empty() {
        return vec![note("No on-CPU slices in this scope")];
    }
    let headers: Vec<&str> = std::iter::once("Time")
        .chain(g.cores.iter().map(|c| c.as_str()))
        .collect();
    let mut tb = STable::new("core_time", &headers);
    for b in &g.bins {
        let mut cells = vec![lnum(ft(cx, b.start), b.start as f64).color(LINK)];
        cells.extend(
            b.cells
                .iter()
                .map(|c| lnum(format!("{:.1}%", c.pct), c.pct)),
        );
        let stop = if b.stop != 0 { b.stop } else { b.start + 1 };
        let task = if b.peak_core.is_empty() {
            "CPU"
        } else {
            &b.peak_core
        };
        tb.push(
            cells,
            Some(StatsAction::Explore {
                lo: b.start,
                hi: stop.max(b.start + 1),
                // Python passes the peak core as `mk`, which its highlight
                // resolves as a core alias (Core View); the port's Explore
                // treats `mk` as a task key, so it is left empty here.
                mk: String::new(),
                section: "core_time".into(),
                ns: if b.jump_ns != 0 { b.jump_ns } else { b.start },
                note: format!("{task} — episode"),
            }),
        );
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Deadlines / CPU budget
// ---------------------------------------------------------------------------

fn deadline(cx: &StatsCtx) -> Vec<Block> {
    let configured = sc::deadline_configured(cx);
    // `_deadline_settings_link`.
    let lead = if configured {
        "Edit thresholds in"
    } else {
        "Configure deadline / CPU budget thresholds in"
    };
    let mut out = vec![Block::Link(
        format!("{lead} "),
        "Settings \u{2192} Display".into(),
        " (Analysis thresholds)".into(),
        StatsAction::OpenSettings("Display"),
    )];
    if !configured {
        return out;
    }
    let v = sc::deadline_rows(cx);
    let (sv, cv) = (&v.slice_violations, &v.cpu_violations);
    if sv.is_empty() && cv.is_empty() {
        out.push(note("No violations in scope"));
    }
    if !sv.is_empty() {
        out.push(Block::Label("Slice over deadline".into()));
        let mut tb = STable::new("deadline", &["Task", "Duration", "Limit", "Over by"]);
        for r in sv.iter().take(20) {
            tb.push(
                vec![
                    TCell::text(&r.label).tip(format!(
                        "Click to annotate \u{2018}{}\u{2019} deadline slice at {}",
                        r.label,
                        ft(cx, r.start_ns)
                    )),
                    TCell::num(&r.duration, r.dur_tu as f64),
                    TCell::num(&r.limit, r.limit_tu),
                    TCell::num(&r.over_by, r.dur_tu as f64 - r.limit_tu).color(VIOLATION),
                ],
                Some(StatsAction::Point {
                    payload: btf_core::plot::seg_payload(&r.seg),
                    ns: r.start_ns,
                    note: sc::deadline_slice_note(cx.t, &r.mk, &r.seg, &r.limit),
                }),
            );
        }
        out.push(Block::Table(tb));
    }
    if !cv.is_empty() {
        out.push(Block::Label("CPU budget exceeded".into()));
        let mut tb = STable::new("deadline_cpu", &["Task", "CPU %", "Budget"]);
        for r in cv {
            tb.push(
                vec![
                    TCell::text(&r.label).tip(format!(
                        "Click to highlight \u{2018}{}\u{2019} in the timeline",
                        r.label
                    )),
                    TCell::num(&r.cpu_pct, r.pct_raw).color(VIOLATION),
                    TCell::num(&r.budget, r.budget_pct),
                ],
                (!r.mk.is_empty()).then(|| StatsAction::SelectTask(r.mk.clone())),
            );
        }
        out.push(Block::Table(tb));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_label_sort_key_matches_python() {
        assert_eq!(time_label_sort_key("-"), -1.0);
        assert_eq!(time_label_sort_key(""), -1.0);
        assert_eq!(time_label_sort_key("1.500 µs"), 1500.0);
        assert_eq!(time_label_sort_key("2.000 ms"), 2_000_000.0);
        assert_eq!(time_label_sort_key("12"), 12.0);
        assert_eq!(time_label_sort_key("x ns"), 0.0);
    }

    /// The windows are counted in trace units: 1000 and 500 of them.
    #[test]
    fn migration_tips_name_the_windows_in_use() {
        let ends = |scale: &str| {
            let tips = mig_header_tips(scale);
            [6, 7].map(|i| tips[i].rsplit("within ").next().unwrap().to_string())
        };
        assert_eq!(ends("ns"), ["1 µs)", "±500 ns"]);
        assert_eq!(ends("us"), ["1 ms)", "±500 µs"]);
    }
}
