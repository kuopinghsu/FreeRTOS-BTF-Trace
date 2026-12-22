//! The measured sections of the Statistics report, one function per card, in
//! the wording and column order of `_StatsPanel.write_statistics_html_report`.
//! Row data comes from the ported Statistics sections (`crate::stats`).

use super::html::{self, pct, Heat, Kpi};
use super::{detail, Report};
use crate::compare::pyfmt::{fixed_commas, html_escape, int_commas};
use crate::model::SyncIssue;
use crate::stats::overview::{self as ov, ConcurrencyRow, CoreUtilRow, LoadBalance, TaskCpuRow, TickHealth};
use crate::stats::sched::{self, DeadlineViolations, MigrationRow};
use crate::stats::syncs::{self, SyncObjectRow};
use crate::stats::timing::{self, ExecRow, SampleStats, TimingKind};
use crate::stats::triage::{self, Episode, ResponseRow, TaskHealthRow};

const LATE: &str = "color:#c0392b;font-weight:600";

/// `<tr>` of the given cells, each already HTML.
fn tr(cells: &[String]) -> String {
    let mut out = String::from("<tr>");
    for c in cells {
        out += "<td>";
        out += c;
        out += "</td>";
    }
    out + "</tr>"
}

/// `body or '<tr><td colspan=N class="empty">…</td></tr>'`.
fn or_empty(body: String, cols: usize, text: &str) -> String {
    if body.is_empty() {
        format!("<tr><td colspan=\"{cols}\" class=\"empty\">{text}</td></tr>")
    } else {
        body
    }
}

fn table(headers: &[&str], body: &str) -> String {
    let th: String = headers.iter().map(|h| format!("<th>{h}</th>")).collect();
    format!("<table><thead><tr>{th}</tr></thead><tbody>{body}</tbody></table>")
}

/// `_note_p(text)`.
fn note_p(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("<p class=\"detail-note\">{}</p>", html_escape(text))
    }
}

impl Report<'_> {
    /// `<section class="report-card"><h2>{title}{scope}</h2>…</section>`.
    fn card(&self, title: &str, content: &str) -> String {
        format!("<section class=\"report-card\"><h2>{title}{}</h2>{content}</section>", self.e(&self.cx.scope_suffix))
    }

    /// `_esc(note)` in a detail-note paragraph, or nothing.
    fn note(&self, text: &str) -> String {
        if text.is_empty() {
            String::new()
        } else {
            format!("<p class=\"detail-note\">{}</p>", self.e(text))
        }
    }

    // --- CPU and scheduling ------------------------------------------------

    pub(super) fn core_util(&self, rows: &[CoreUtilRow], lb: Option<&LoadBalance>) -> String {
        let gauge = lb.map(|m| super::gauge::load_balance_gauge(m, &self.sans, &self.mono)).unwrap_or_default();
        let bars: Vec<(&str, f64)> = rows.iter().map(|r| (r.core.as_str(), r.pct)).collect();
        html::util_section(&format!("Core Utilization (excl. IDLE/TICK){}", self.cx.scope_suffix), &bars, true, &gauge)
    }

    pub(super) fn task_util(&self, rows: &[TaskCpuRow]) -> String {
        let bars: Vec<(&str, f64)> = rows.iter().map(|r| (r.name.as_str(), r.pct)).collect();
        html::util_section(&format!("Top Tasks by CPU (excl. IDLE/TICK){}", self.cx.scope_suffix), &bars, false, "")
    }

    pub(super) fn tick_health(&self, tick: &TickHealth) -> String {
        let scope = self.e(&self.cx.scope_suffix);
        if tick.tick_count == 0 {
            return format!(
                "<section class=\"report-card\"><h2>Trace Health (TICK){scope}</h2><p class=\"empty\">No STI TICK events</p></section>"
            );
        }
        let gaps: String = tick
            .large_gaps
            .iter()
            .map(|g| tr(&[self.t(g.start), self.t(g.end), self.t(g.gap), g.missed.to_string()]))
            .collect();
        format!(
            r#"
    <section class="report-card">
    <h2>Trace Health (TICK){scope}</h2>
    <table>
      <tbody>
        <tr><td>Status</td><td>{}</td></tr>
        <tr><td>Mode</td><td>{}</td></tr>
        <tr><td>Interval CV</td><td>{:.2}%</td></tr>
        <tr><td>Ticks</td><td>{}</td></tr>
        <tr><td>Avg period</td><td>{}</td></tr>
        <tr><td>Max gap</td><td>{}</td></tr>
        <tr><td>Missed ticks (est.)</td><td>{}</td></tr>
      </tbody>
    </table>
    <h2 style="margin-top:12px;font-size:14px;">Large TICK gaps</h2>
    <table>
      <thead><tr><th>Start</th><th>End</th><th>Gap</th><th>Missed</th></tr></thead>
      <tbody>{}</tbody>
    </table>
  </section>"#,
            self.e(&tick.health.to_uppercase()),
            if tick.is_tickless { "TICKLESS" } else { "TICK" },
            tick.tick_cv * 100.0,
            int_commas(tick.tick_count as i64),
            self.t(tick.avg_period),
            self.t(tick.max_gap),
            tick.missed_estimate,
            or_empty(gaps, 4, "No large gaps")
        )
    }

    pub(super) fn core_breakdown(&self) -> String {
        let body: String = ov::core_breakdown_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[self.e(&r.core), pct(r.active_pct(), 1), pct(r.idle_pct(), 1), pct(r.tick_pct(), 1), pct(r.gap_pct(), 1)])
            })
            .collect();
        self.card(
            "Core Time Breakdown",
            &table(&["Core", "Active %", "Idle %", "Tick %", "Gap %"], &or_empty(body, 5, "No core data")),
        )
    }

    pub(super) fn concurrency(&self, rows: &[ConcurrencyRow]) -> String {
        let body: String = rows.iter().map(|r| tr(&[r.n_active.to_string(), self.t(r.dur_ns), pct(r.pct, 1)])).collect();
        self.card(
            "Concurrent Core Active Distribution",
            &table(&["Active Cores", "Duration", "% of Span"], &or_empty(body, 3, "No data")),
        )
    }

    pub(super) fn switch_overhead(&self) -> String {
        let rows = ov::switch_overhead_rows(&self.cx);
        let body: String = rows
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.core),
                    r.switches.to_string(),
                    self.t(r.min_ns),
                    self.t(r.avg_ns),
                    self.t(r.max_ns),
                    self.t(r.total_ns),
                    pct(r.pct, 2),
                ])
            })
            .collect();
        let agg = ov::switch_overhead_aggregate(&rows);
        let note = if agg.cores > 0 {
            format!(
                "<p class=\"detail-note\">Total: {} switches · {} scheduler overhead across {} core(s) · {:.2}% of core time on average.</p>",
                int_commas(agg.switches as i64),
                self.t(agg.overhead_ns),
                agg.cores,
                agg.mean_pct
            )
        } else {
            String::new()
        };
        let headers = ["Core", "Switches", "Min", "Avg", "Max", "Total Overhead", "% of Core"];
        self.card("Kernel Switch Overhead", &(note + &table(&headers, &or_empty(body, 7, "No data"))))
    }

    pub(super) fn switch_reason(&self) -> String {
        let body: String = ov::switch_reason_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.name),
                    r.preempted.to_string(),
                    r.blocked.to_string(),
                    r.suspended.to_string(),
                    r.period_wait.to_string(),
                    r.unknown.to_string(),
                    r.total.to_string(),
                    self.e(&ov::fmt_rate_per_s(Some(r.preempt_rate_per_s))),
                ])
            })
            .collect();
        let headers = ["Task", "Preempted", "Blocked", "Suspended", "Period", "Other", "Total", "Preempt/s"];
        self.card(
            "Switch Reason Breakdown",
            &(String::from(
                "<p class=\"detail-note\">Heuristic: Preempted = another task ran on the \
core; Blocked = STI take/recv; Suspended = STI suspend; Period = only \
IDLE ran; Other = no signal.</p>",
            ) + &table(&headers, &or_empty(body, 8, "No off-CPU switches in scope"))),
        )
    }

    pub(super) fn sched_load(&self) -> String {
        let rows = ov::sched_load_rows(&self.cx);
        let body: String = rows
            .iter()
            .map(|r| {
                tr(&[
                    self.t(r.start),
                    r.ctx.to_string(),
                    fixed_commas(r.ctx_per_s, 0),
                    self.e(if r.busiest_core.is_empty() { "—" } else { &r.busiest_core }),
                    pct(r.sigma_pct, 1),
                    r.lb_score.map_or_else(|| "—".into(), |s| format!("{s:.0}")),
                ])
            })
            .collect();
        let samples: Vec<(String, Option<f64>, f64)> =
            rows.iter().map(|r| (self.trim(r.start), r.lb_score, r.sigma_pct)).collect();
        let headers = ["Time", "Ctx sw", "Ctx sw/s", "Busiest core", "Util &#963;", "LB score"];
        self.card(
            "Scheduling Load Over Time",
            &(html::scheduling_balance_chart(&samples) + &table(&headers, &or_empty(body, 6, "No on-CPU slices in scope"))),
        )
    }

    pub(super) fn idle(&self) -> String {
        let a = ov::idle_rows(&self.cx);
        let body: String = a
            .rows
            .iter()
            .map(|r| tr(&[self.e(&r.core), self.t(r.total_ns), self.t(r.longest_ns), r.frags.to_string(), self.t(r.p95_ns)]))
            .collect();
        let note = if a.all_idle_span_ns > 0 {
            format!(
                "<p class=\"detail-note\">Longest all-cores-idle window: {} at {}.</p>",
                self.t(a.all_idle_span_ns),
                self.t(a.all_idle_start_ns)
            )
        } else {
            String::new()
        };
        let headers = ["Core", "Idle total", "Longest", "Frags", "p95"];
        self.card("Idle Analysis", &(note + &table(&headers, &or_empty(body, 5, "No idle time in scope"))))
    }

    /// `_performance_overview_html(core_rows, cc_rows, task_rows, scope)`.
    pub(super) fn performance_overview(&self, cores: &[CoreUtilRow], cc: &[ConcurrencyRow], tasks: &[TaskCpuRow]) -> String {
        let list = |items: String| {
            let items = if items.is_empty() { "<p class=\"empty\">No data</p>".to_string() } else { items };
            format!("<div class=\"util-list\">{items}</div></div>")
        };
        let core_items: String = cores.iter().map(|r| html::util_bar_row(&r.core, r.pct, true)).collect();
        let cc_items: String = cc
            .iter()
            .map(|r| html::util_bar_row(&format!("{} core{}", r.n_active, if r.n_active != 1 { "s" } else { "" }), r.pct, true))
            .collect();
        let top: Vec<(String, f64, String)> = tasks.iter().take(5).map(|r| (r.name.clone(), r.pct, pct(r.pct, 1))).collect();
        format!(
            "<section class=\"report-card\" id=\"sec-performance-overview\"><h2>Performance Overview{}</h2>\
<div class=\"perf-overview-grid\"><div class=\"perf-panel\"><h3 class=\"sub\">Core utilization</h3>{}\
<div class=\"perf-panel\"><h3 class=\"sub\">Parallel activity</h3>{}\
<div class=\"perf-panel\"><h3 class=\"sub\">Highest CPU consumers</h3>{}</div></div></section>",
            html_escape(&self.cx.scope_suffix),
            list(core_items),
            list(cc_items),
            html::rank_bars(&top)
        )
    }

    // --- Migrations and core affinity --------------------------------------

    /// `_migration_count_html(mig_rows, mig_total, scope, baseline_note)`.
    pub(super) fn migration_count(&self, rows: &[MigrationRow], total: usize) -> String {
        let mut kpis = vec![];
        if let Some(top) = rows.first() {
            let n = rows.len();
            let mut sorted: Vec<usize> = rows.iter().map(|r| r.n_mig).collect();
            sorted.sort_unstable();
            let median =
                if n % 2 == 1 { sorted[n / 2] as f64 } else { (sorted[n / 2 - 1] + sorted[n / 2]) as f64 / 2.0 };
            let top5: usize = rows.iter().take(5).map(|r| r.n_mig).sum();
            let share = if total > 0 { 100.0 * top5 as f64 / total as f64 } else { 0.0 };
            kpis = vec![
                Kpi::new("Total migrations", int_commas(total as i64)),
                Kpi::new("Highest task", top.name.as_str()).hint(format!("{} migrations", int_commas(top.n_mig as i64))),
                Kpi::new("Average / task", fixed_commas(total as f64 / n as f64, 1)),
                Kpi::new("Median", fixed_commas(median, 1)),
                Kpi::new("Top 5 share", pct(share, 0)),
            ];
        }
        let top12: Vec<(String, f64, String)> =
            rows.iter().take(12).map(|r| (r.name.clone(), r.n_mig as f64, int_commas(r.n_mig as i64))).collect();
        let esc = html_escape;
        let body: String = rows
            .iter()
            .map(|r| {
                tr(&[
                    esc(&r.name),
                    r.n_mig.to_string(),
                    esc(&r.migr_rate),
                    esc(&r.avg_dwell),
                    r.n_cores.to_string(),
                    format!("{} ({:.0}%)", esc(&r.primary), r.primary_pct),
                    r.ping_pong.to_string(),
                    r.sti_near.to_string(),
                    esc(&r.avg_gap_after),
                    esc(&r.avg_gap_other),
                ])
            })
            .collect();
        let headers = ["Task", "Migr", "Rate", "Dwell", "Cores", "Primary", "Ping", "STI±", "Gap after", "Gap (all)"];
        format!(
            "<section class=\"report-card\" id=\"sec-core-migrations\"><h2>Core Migration Count{}</h2>{}{}{}\
<p class=\"detail-note\">A high migration count alone is not \
necessarily a problem. Check migration rate, dwell time, \
ping-pong count, and the Core-Pair Migration Summary.</p>{}</section>",
            esc(&self.cx.scope_suffix),
            html::kpi_grid(&kpis),
            html::rank_bars(&top12),
            table(&headers, &or_empty(body, 10, "No migrated tasks")),
            note_p(&sched::migration_gap_baseline_note(&self.cx))
        )
    }

    /// `_core_pair_migration_summary_html(pair_rows, scope, time_scale)`.
    pub(super) fn core_pairs(&self) -> String {
        let rows = sched::core_pair_rows(&self.cx);
        let esc = html_escape;
        let mut kpis = vec![];
        if let Some(busiest) = rows.first() {
            let total: usize = rows.iter().map(|r| r.count).sum();
            let mut src: indexmap::IndexMap<&str, usize> = Default::default();
            let mut dst: indexmap::IndexMap<&str, usize> = Default::default();
            for r in &rows {
                *src.entry(&r.from_core).or_default() += r.count;
                *dst.entry(&r.to_core).or_default() += r.count;
            }
            // Python max(): the first maximum in insertion order.
            fn top<'c>(m: &indexmap::IndexMap<&'c str, usize>) -> (&'c str, usize) {
                m.iter().fold(("", 0), |best, (c, n)| if *n > best.1 { (*c, *n) } else { best })
            }
            let (s, d) = (top(&src), top(&dst));
            kpis = vec![
                Kpi::new("Total migrations", int_commas(total as i64)),
                Kpi::new("Busiest route", format!("{} → {}", busiest.from_core, busiest.to_core))
                    .hint(format!("{} transitions", int_commas(busiest.count as i64))),
                Kpi::new("Most active source", s.0).hint(format!("{} outgoing migrations", int_commas(s.1 as i64))),
                Kpi::new("Most active destination", d.0).hint(format!("{} incoming migrations", int_commas(d.1 as i64))),
            ];
        }
        let top8: Vec<(String, f64, String)> = rows
            .iter()
            .take(8)
            .map(|r| (format!("{} → {}", r.from_core, r.to_core), r.count as f64, int_commas(r.count as i64)))
            .collect();
        let body: String = rows
            .iter()
            .map(|r| {
                tr(&[
                    esc(&r.from_core),
                    esc(&r.to_core),
                    r.count.to_string(),
                    r.bounces.to_string(),
                    pct(r.bounce_pct(), 1),
                    esc(&self.trim(r.avg_gap)),
                ])
            })
            .collect();
        let mut cores: indexmap::IndexSet<String> = Default::default();
        for r in &rows {
            cores.insert(r.from_core.clone());
            cores.insert(r.to_core.clone());
        }
        let mut cells = vec![vec![Some(0.0); cores.len()]; cores.len()];
        for r in &rows {
            if let (Some(a), Some(b)) = (cores.get_index_of(&r.from_core), cores.get_index_of(&r.to_core)) {
                cells[a][b] = Some(r.count as f64);
            }
        }
        let cores: Vec<String> = cores.into_iter().collect();
        let heat = html::matrix_heatmap(
            &cores,
            &cores,
            &cells,
            &Heat {
                title: "Core migration count",
                subtitle: "source → destination · darker cells indicate more migrations",
                diagonal_dash: true,
                ..Default::default()
            },
        );
        format!(
            "<section class=\"report-card\" id=\"sec-core-pair-migration-summary\"><h2>Core-Pair Migration Summary{}</h2>{}{}{heat}{}</section>",
            esc(&self.cx.scope_suffix),
            html::kpi_grid(&kpis),
            html::rank_bars(&top8),
            table(&["From", "To", "Count", "Bounces", "Bounce %", "Avg Gap"], &or_empty(body, 6, "No migrations in scope"))
        )
    }

    pub(super) fn affinity(&self) -> String {
        let body: String = sched::affinity_rows(&self.cx)
            .iter()
            .map(|r| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td style=\"{}\">{}</td></tr>",
                    self.e(&r.label),
                    self.e(&r.mask_hex),
                    self.e(&r.observed),
                    if r.violations != "—" { LATE } else { "" },
                    self.e(&r.violations)
                )
            })
            .collect();
        self.card(
            "Core Affinity",
            &(table(&["Task", "Mask", "Observed Cores", "Violations"], &or_empty(body, 4, "No affinity_set events"))
                + &note_p(&sched::affinity_change_note(&self.cx))),
        )
    }

    pub(super) fn task_core(&self) -> String {
        let m = sched::task_core_rows(&self.cx);
        // Share of the span per core; None where the task never ran.
        let cells: Vec<Vec<Option<f64>>> = m
            .rows
            .iter()
            .map(|r| {
                m.cores
                    .iter()
                    .map(|c| r.cells.iter().find(|x| &x.core == c).filter(|x| x.ns != 0).map(|x| x.pct_span))
                    .collect()
            })
            .collect();
        let head: String = m.cores.iter().map(|c| format!("<th>{}</th>", self.e(c))).collect();
        let body: String = m
            .rows
            .iter()
            .zip(&cells)
            .map(|(r, line)| {
                let mut tds = vec![self.e(&r.task)];
                tds.extend(line.iter().map(|v| v.map_or_else(|| "—".into(), |v| pct(v, 1))));
                tr(&tds)
            })
            .collect();
        let heat_rows: Vec<String> = m.rows.iter().take(24).map(|r| r.task.clone()).collect();
        let heat_cells = &cells[..heat_rows.len()];
        // A single hot pair would flatten the rest: the colour scale stops at
        // the 90th percentile (`_hist_percentile`) of the non-zero cells.
        let mut nonzero: Vec<f64> = heat_cells.iter().flatten().flatten().copied().filter(|v| *v != 0.0).collect();
        nonzero.sort_by(f64::total_cmp);
        let cap = match nonzero.len() {
            0 => 0.0,
            n => nonzero[((0.90 * (n - 1) as f64).floor() as usize).min(n - 1)],
        };
        let subtitle = if cap > 0.0 {
            format!("Scale emphasizes normal task variation; values above {cap:.1}% use the maximum color.")
        } else {
            String::new()
        };
        let heat = html::matrix_heatmap(
            &heat_rows,
            &m.cores,
            heat_cells,
            &Heat {
                title: "Task × Core Utilization (% of span)",
                subtitle: &subtitle,
                percent: true,
                max_value: cap,
                full_labels: !self.clip,
                ..Default::default()
            },
        );
        self.card(
            "Task × Core",
            &format!(
                "{heat}<table><thead><tr><th>Task</th>{head}</tr></thead><tbody>{}</tbody></table>",
                or_empty(body, m.cores.len() + 1, "No on-CPU slices")
            ),
        )
    }

    /// `_core_utilization_over_time_html(ct, cores, time_scale, scope)`.
    pub(super) fn core_time(&self) -> String {
        let g = sched::core_time_rows(&self.cx);
        let esc = html_escape;
        let vals: Vec<Vec<f64>> = g
            .bins
            .iter()
            .map(|b| g.cores.iter().map(|c| b.cells.iter().find(|x| &x.core == c).map_or(0.0, |x| x.pct)).collect())
            .collect();
        let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let spreads: Vec<f64> = vals.iter().map(|v| if v.is_empty() { 0.0 } else { max(v) - min(v) }).collect();
        let mut kpis = vec![];
        if !g.bins.is_empty() {
            let all: Vec<f64> = vals.concat();
            let (avg, peak) = if all.is_empty() {
                (0.0, 0.0)
            } else {
                (crate::stats::common::py_fsum(all.iter().copied()) / all.len() as f64, max(&all))
            };
            let mut worst = 0;
            for (i, s) in spreads.iter().enumerate() {
                if *s > spreads[worst] {
                    worst = i;
                }
            }
            kpis = vec![
                Kpi::new("Average utilization", pct(avg, 1)),
                Kpi::new("Peak utilization", pct(peak, 0)),
                Kpi::new("Max core spread", pct(spreads[worst], 0)).hint(format!("At {}", self.trim(g.bins[worst].start))),
                Kpi::new("Samples", g.bins.len().to_string()).hint(format!("{} cores", g.cores.len())),
            ];
        }
        let head: String = g.cores.iter().map(|c| format!("<th>{}</th>", esc(c))).collect();
        let times: Vec<String> = g.bins.iter().map(|b| self.trim(b.start)).collect();
        let body: String = times
            .iter()
            .zip(&vals)
            .zip(&spreads)
            .map(|((t, line), spread)| {
                let mut tds = vec![esc(t)];
                tds.extend(line.iter().map(|v| pct(*v, 1)));
                tds.push(pct(*spread, 1));
                tr(&tds)
            })
            .collect();
        let cells: Vec<Vec<Option<f64>>> = vals.iter().map(|l| l.iter().map(|v| Some(*v)).collect()).collect();
        let heat = html::matrix_heatmap(
            &times,
            &g.cores,
            &cells,
            &Heat { title: "Core Utilization Over Time", percent: true, extra: Some(("Spread", &spreads)), ..Default::default() },
        );
        format!(
            "<section class=\"report-card\" id=\"sec-core-utilization-over-time\"><h2>Core Utilization Over Time{}</h2>{}{heat}{}\
<table><thead><tr><th>Time</th>{head}<th>Spread</th></tr></thead><tbody>{}</tbody></table></section>",
            esc(&self.cx.scope_suffix),
            html::kpi_grid(&kpis),
            html::HEAT_LEGEND,
            or_empty(body, g.cores.len() + 2, "No on-CPU slices")
        )
    }

    pub(super) fn lifecycle(&self) -> String {
        let dash = || "—".to_string();
        let body: String = sched::lifecycle_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.label),
                    r.create_ns.map_or_else(dash, |v| self.t(v)),
                    r.delete_ns.map_or_else(dash, |v| self.t(v)),
                    format!("{}/{}", r.suspend_count, r.resume_count),
                    r.alive_ns.filter(|v| *v != 0).map_or_else(dash, |v| self.t(v)),
                    r.event_count.to_string(),
                    r.run_count.to_string(),
                ])
            })
            .collect();
        let headers = ["Task", "Created", "Deleted", "Susp/Res", "Alive span", "Events", "Runs"];
        self.card(
            "Task Lifecycle",
            &(table(&headers, &or_empty(body, 7, "No lifecycle events")) + &note_p(&sched::suspended_duration_note(&self.cx))),
        )
    }

    pub(super) fn deadlines(&self, v: &DeadlineViolations) -> String {
        if !sched::deadline_configured(&self.cx) {
            return String::new();
        }
        let slices: String = v
            .slice_violations
            .iter()
            .map(|r| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td style=\"{LATE}\">{}</td></tr>",
                    self.e(&r.label),
                    self.e(&r.duration),
                    self.e(&r.limit),
                    self.e(&r.over_by)
                )
            })
            .collect();
        let cpu: String = v
            .cpu_violations
            .iter()
            .map(|r| {
                format!(
                    "<tr><td>{}</td><td style=\"{LATE}\">{}</td><td>{}</td></tr>",
                    self.e(&r.label),
                    self.e(&r.cpu_pct),
                    self.e(&r.budget)
                )
            })
            .collect();
        self.card(
            "Deadlines / CPU budget",
            &format!(
                "<h3>Slice over deadline</h3>{}<h3>CPU budget exceeded</h3>{}",
                table(&["Task", "Duration", "Limit", "Over by"], &or_empty(slices, 4, "No slice violations")),
                table(&["Task", "CPU %", "Budget"], &or_empty(cpu, 3, "No CPU budget violations"))
            ),
        )
    }

    pub(super) fn task_health(&self) -> String {
        let rows: Vec<TaskHealthRow> = triage::task_health(&self.cx);
        let body: String = rows
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.task), r.score.to_string()];
                tds.extend(r.marks().iter().map(|m| self.e(m)));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "Score", "Exec", "Block", "Period", "Mig", "Deadline", "CPU"];
        self.card(
            "Task Health",
            &format!(
                "<p class=\"detail-note\">Heuristic score from measured statistics, not an AI probability.</p>{}{}",
                html::health_bars(&rows, self.clip),
                table(&headers, &or_empty(body, 8, "No task slices"))
            ),
        )
    }

    // --- Timing, latency and jitter ----------------------------------------

    /// Timeline Anomalies / Worst Events table body.
    fn episodes(&self, rows: &[Episode], worst: bool) -> String {
        rows.iter()
            .map(|r| {
                let why = if r.reason.is_empty() && worst { triage::kind_label(r.kind).unwrap_or("") } else { &r.reason };
                tr(&[self.t(r.start), self.e(triage::kind_label_or(r.kind)), self.e(&r.task), self.t(r.duration), self.e(why)])
            })
            .collect()
    }

    /// `html_investigate_anomalies`: the four tabbed triage tables.
    pub(super) fn investigate(&self) -> String {
        let anomalies = triage::timeline_anomalies(&self.cx);
        let event_headers = ["Time", "Kind", "Task", "Duration", "Why"];
        let anomalies_table =
            table(&event_headers, &or_empty(self.episodes(&anomalies, false), 5, "No timeline anomalies in this scope"));
        let worst = triage::worst_events(&self.cx);
        let worst_table = table(&event_headers, &or_empty(self.episodes(&worst, true), 5, "No episodes in this scope"));
        let patterns: String = triage::recurring_patterns(&anomalies, 2)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.task),
                    self.e(triage::kind_label_or(r.kind)),
                    r.count.to_string(),
                    self.t(r.duration),
                    self.e(&r.reason),
                ])
            })
            .collect();
        let patterns_table = table(
            &["Task", "Kind", "Count", "Worst", "Why"],
            &or_empty(patterns, 5, "No repeating anomaly kinds in this scope"),
        );
        let crit: String = triage::critical_path(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.task),
                    self.t(r.duration),
                    self.t(r.exec_ns),
                    self.t((r.duration - r.exec_ns).max(0)),
                    self.t(r.preempt_ns),
                    self.t(r.wait_ns),
                    self.t(r.migration_ns),
                ])
            })
            .collect();
        let crit_table = table(
            &["Task", "Duration", "Exec", "Off-CPU", "Preempt (overlap)", "Wait (overlap)", "Mig (overlap)"],
            &or_empty(crit, 7, "Need at least one on-CPU slice"),
        );
        format!(
            "<section class=\"report-card\"><h2>Investigate Anomalies{}</h2>\
<p class=\"detail-note\">Timeline anomalies, longest events, repeating kinds, \
and the longest heuristic ready-to-completion windows. \
Critical Path components can overlap; they are not additive parts of Duration.</p>\
<div class=\"report-tabs\"><div class=\"tab-bar\">\
<button type=\"button\" class=\"tab-btn\" data-tab=\"anomalies\">Timeline Anomalies</button>\
<button type=\"button\" class=\"tab-btn\" data-tab=\"worst\">Worst Events</button>\
<button type=\"button\" class=\"tab-btn\" data-tab=\"patterns\">Recurring Patterns</button>\
<button type=\"button\" class=\"tab-btn\" data-tab=\"crit\">Critical Path</button></div>\
<div data-panel=\"anomalies\">{anomalies_table}</div>\
<div data-panel=\"worst\">{worst_table}</div>\
<div data-panel=\"patterns\">{patterns_table}</div>\
<div data-panel=\"crit\"><p class=\"detail-note\">Duration is the heuristic ready-to-completion window. \
Exec is own on-CPU time; Off-CPU is Duration − Exec. \
Preempt, Wait, and Migration overlap (Wait includes preemption gaps) \
and must not be stacked as a split of Duration.</p>{crit_table}</div></div></section>",
            html_escape(&self.cx.scope_suffix)
        )
    }

    /// `_summarize_samples_export` columns: Min … p95.
    fn export_cells(&self, st: &SampleStats) -> Vec<String> {
        st.export_strings(self.cx.ts()).iter().map(|v| self.e(v)).collect()
    }

    /// `_summarize_samples` columns: Min … p99.
    fn panel_cells(&self, values: &[String; 8]) -> Vec<String> {
        values.iter().map(|v| self.e(v)).collect()
    }

    pub(super) fn exec(&self, rows: &[ExecRow]) -> String {
        let body: String = rows
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.name), r.runs.to_string(), pct(r.cpu_pct, 1)];
                tds.extend(self.export_cells(&r.stats));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "Runs", "CPU%", "Min", "Avg", "TrimMean(5%)", "Max", "Jitter", "σ", "p50", "p95"];
        self.card(
            "Execution Time Per Slice",
            &(table(&headers, &or_empty(body, 11, "No data"))
                + &self.note(&timing::timing_resolution_note(&self.cx, TimingKind::Exec))),
        )
    }

    /// `_render_stats_table(title, rows, note)`: Off-CPU Gap / Inter-Arrival.
    fn sample_table(&self, title: &str, rows: impl Iterator<Item = (String, usize, SampleStats)>, note: &str) -> String {
        let body: String = rows
            .map(|(name, runs, st)| {
                let mut tds = vec![self.e(&name), runs.to_string()];
                tds.extend(self.export_cells(&st));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "Runs", "Min", "Avg", "TrimMean(5%)", "Max", "Jitter", "σ", "p50", "p95"];
        // Unlike the other cards, Python redacts this title before the heading
        // ids and the table of contents are derived from it.
        format!(
            "<section class=\"report-card\"><h2>{}</h2>{}{}</section>",
            self.e(&format!("{title}{}", self.cx.scope_suffix)),
            table(&headers, &or_empty(body, 10, "No data")),
            self.note(note)
        )
    }

    pub(super) fn off_cpu_gap(&self) -> String {
        let rows = timing::block_rows(&self.cx);
        self.sample_table(
            "Off-CPU Gap",
            rows.into_iter().map(|r| (r.name, r.gaps, r.stats)),
            &timing::timing_resolution_note(&self.cx, TimingKind::Block),
        )
    }

    pub(super) fn inter_arrival(&self) -> String {
        let rows = timing::inter_rows(&self.cx);
        self.sample_table("Inter-Arrival Time", rows.into_iter().map(|r| (r.name, r.runs, r.stats)), "")
    }

    pub(super) fn dispatch(&self) -> String {
        let by_mk = timing::dispatch_latency_by_mk(self.cx.t, self.cx.lo, self.cx.hi);
        let body: String = timing::dispatch_rows_from(self.cx.t, &by_mk)
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.name), r.activations.to_string()];
                tds.extend(self.panel_cells(&r.stats.panel_strings(self.cx.ts())));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "Activations", "Min", "Avg", "Max", "Jitter", "σ", "p50", "p95", "p99"];
        self.card(
            "Dispatch / Scheduling Latency",
            &format!(
                "<p class=\"detail-note\">Ready from STI resume / create; sync wakes not attributed.</p>{}{}",
                table(&headers, &or_empty(body, 10, "No dispatch samples (needs STI resume Name[id] or create→first-run)")),
                note_p(&timing::dispatch_source_note(self.cx.t, &by_mk))
            ),
        )
    }

    pub(super) fn irq_latency(&self) -> String {
        let body: String = timing::irq_latency_rows(&self.cx)
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.core), r.irq.to_string(), r.count.to_string()];
                for v in [r.min_ns, r.avg_ns, r.p50_ns, r.p95_ns, r.p99_ns, r.max_ns, r.jitter_ns] {
                    tds.push(self.e(&timing::format_irq_latency_ns(v)));
                }
                tr(&tds)
            })
            .collect();
        let rejected = timing::irq_latency_rejected_count(self.cx.t, self.cx.lo, self.cx.hi);
        let headers = ["Core", "IRQ", "Count", "Min", "Avg", "p50", "p95", "p99", "Max", "Jitter"];
        self.card(
            "Interrupt Latency",
            &format!(
                "<p class=\"detail-note\">Deadline-to-handler latency from STI notes. \
The marker time is the later trace write, not interrupt entry.</p>{}{}",
                self.note(&timing::format_irq_latency_rejected(rejected)),
                table(&headers, &or_empty(body, 10, "No interrupt_latency STI samples"))
            ),
        )
    }

    pub(super) fn activation(&self) -> String {
        let body: String = timing::activation_rows(&self.cx)
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.name), r.n.to_string()];
                tds.extend(self.panel_cells(&r.strings(self.cx.ts())));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "Activations", "Min", "Avg", "Max", "Jitter", "&#963;", "p50", "p95", "p99"];
        self.card(
            "Fitted Periodic Deviation",
            &(String::from(
                "<p class=\"detail-note\">Error = distance from a fitted periodic grid \
(&#966; + k&#183;T, T = p50 inter-arrival), anchored at the first \
activation in scope.</p>",
            ) + &table(&headers, &or_empty(body, 10, "Need at least 3 activations per periodic task"))),
        )
    }

    pub(super) fn ready_gap(&self) -> String {
        let body: String = timing::ready_gap_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.name),
                    r.n.to_string(),
                    self.t(r.longest),
                    self.t(r.total),
                    self.t(r.avg),
                    self.t(r.p95),
                    pct(r.preempt_pct, 0),
                ])
            })
            .collect();
        let headers = ["Task", "Gaps", "Longest", "Total", "Avg", "p95", "% preempt"];
        self.card(
            "Ready-Gap (Starvation)",
            &(String::from(
                "<p class=\"detail-note\">Off-CPU gaps where the task was arguably \
runnable: preempted, blocked on a lock, or unattributed. Sleep and \
period-wait excluded. % preempt is the preempted share of the \
total.</p>",
            ) + &table(&headers, &or_empty(body, 7, "No ready-gaps in scope"))),
        )
    }

    pub(super) fn period(&self) -> String {
        let body: String = triage::periods(&self.cx)
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.task), r.n.to_string()];
                tds.extend([r.expected_ns, r.min_ns, r.avg_ns, r.max_ns, r.p95_ns, r.p99_ns, r.rms_ns].map(|v| self.t(v)));
                tds.extend([pct(r.cv * 100.0, 1), r.missed.to_string(), r.extra.to_string(), r.burst.to_string(), self.e(&r.spark)]);
                tr(&tds)
            })
            .collect();
        let headers = [
            "Task", "N", "Expected", "Min", "Avg", "Max", "p95", "p99", "RMS", "CV", "Missed", "Extra", "Burst", "Spark",
        ];
        self.card("Period / Jitter", &table(&headers, &or_empty(body, 14, "Need at least 3 inter-arrival gaps per task")))
    }

    pub(super) fn response(&self, rows: &[ResponseRow]) -> String {
        let body: String = rows
            .iter()
            .map(|r| {
                let s = &r.stats;
                let mut tds = vec![self.e(&r.task), s.n.to_string()];
                tds.extend(
                    [s.min_ns, s.avg_ns, s.max_ns, s.p50_ns, s.p90_ns, s.p95_ns, s.p99_ns, s.p999_ns, s.jitter_ns]
                        .map(|v| self.t(v)),
                );
                tds.push(pct(s.cv * 100.0, 1));
                tr(&tds)
            })
            .collect();
        let headers = ["Task", "N", "Min", "Avg", "Max", "p50", "p90", "p95", "p99", "p99.9", "Jitter", "CV"];
        self.card(
            "Response Time",
            &format!(
                "<p class=\"detail-note\">Heuristic ready→completion from adjacent slices, \
not an explicit BTF release/completion pair.</p>{}{}{}",
                html::percentile_bars(rows, self.clip),
                html::response_p99_chart(rows, self.cx.ts()),
                table(&headers, &or_empty(body, 12, "Need at least one on-CPU slice"))
            ),
        )
    }

    pub(super) fn jitter(&self) -> String {
        let body: String = triage::jitter(&self.cx)
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.task)];
                for (jitter, cv) in r.jitter_ns.iter().zip(r.cv) {
                    tds.push(self.t(*jitter));
                    tds.push(pct(cv * 100.0, 1));
                }
                tr(&tds)
            })
            .collect();
        let headers = [
            "Task", "Exec", "Exec CV", "Block", "Block CV", "Inter", "Inter CV", "Response", "Resp CV", "Dispatch", "Disp CV",
            "Wake", "Wake CV",
        ];
        self.card("Unified Jitter", &table(&headers, &or_empty(body, 13, "No timing samples in this scope")))
    }

    // --- Synchronization and custom events ---------------------------------

    pub(super) fn preemption_chain(&self) -> String {
        let body: String = syncs::preemption_rows(&self.cx)
            .rows
            .iter()
            .map(|r| {
                tr(&[self.e(&r.victim), self.e(&r.preemptor), r.count.to_string(), self.e(&r.total), self.e(&r.avg), self.e(&r.max)])
            })
            .collect();
        format!(
            "<section class=\"report-card\"><h2>Preemption Chain Analysis{}</h2>
    <table><thead><tr><th>Victim</th><th>Preemptor</th><th>Count</th><th>Total</th><th>Avg</th><th>Max</th></tr></thead>
    <tbody>{}</tbody></table></section>",
            self.e(&self.cx.scope_suffix),
            or_empty(body, 6, "No preemption events found")
        )
    }

    pub(super) fn preempt_matrix(&self) -> String {
        let body: String = syncs::preempt_matrix_rows(&self.cx)
            .ranks
            .iter()
            .map(|r| tr(&[self.e(&r.task), r.count.to_string(), self.t(r.total_ns), self.t(r.max_ns), self.e(&r.top_label)]))
            .collect();
        self.card(
            "Preemption Matrix",
            &table(
                &["Victim", "Count", "Total", "Max", "Top preemptors"],
                &or_empty(body, 5, "No preemption overlaps in this scope"),
            ),
        )
    }

    pub(super) fn priority(&self) -> String {
        if !self.cx.t.has_priority_instrumentation {
            return String::new();
        }
        let body: String = syncs::priority_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.label),
                    r.base_pri.to_string(),
                    r.peak_pri.to_string(),
                    r.boosts.to_string(),
                    self.e(&r.total),
                    self.e(&r.inv_worst),
                    self.e(&r.inv_total),
                    self.e(&r.pattern),
                ])
            })
            .collect();
        let eps = detail::boost_rows(&self.cx);
        let ep_body: String = eps
            .iter()
            .map(|r| {
                tr(&[&r.task, &r.pri, &r.start, &r.stop, &r.duration, &r.boost_to_run, &r.on_cpu, &r.off_cpu, &r.pattern]
                    .map(|v| self.e(v)))
            })
            .collect();
        let ep_note = if eps.len() >= 200 {
            "<p class=\"detail-note\">Showing first 200 boost episodes in scope (by start time).</p>"
        } else {
            ""
        };
        format!(
            r#"
    <section class="report-card"><h2>Priority Inheritance{}</h2>
    <p class="detail-note">Invert = time a medium-priority task ran while the boosted holder did not.</p>
    <table><thead><tr><th>Task</th><th>Base</th><th>Peak</th><th>Boosts</th><th>Boosted</th><th>Invert (worst)</th><th>Invert (total)</th><th>Pattern</th></tr></thead>
    <tbody>{}</tbody></table>{}
    <h3 class="sub">Boost episodes</h3>{ep_note}
    <p class="detail-note">Boost→run = time from the boost until the task ran (0 if it was already running). On-CPU / Off-CPU split the boosted time.</p>
    <table><thead><tr><th>Task</th><th>pri</th><th>Start</th><th>End</th><th>Duration</th><th>Boost→run</th><th>On-CPU</th><th>Off-CPU</th><th>Pattern</th></tr></thead>
    <tbody>{}</tbody></table></section>"#,
            self.e(&self.cx.scope_suffix),
            or_empty(body, 8, "No priority boosts in scope"),
            self.note(&detail::priority_holder_note(&self.cx)),
            or_empty(ep_body, 9, "No boost episodes in scope")
        )
    }

    /// Body rows shared by the Mutex / Semaphore and Queue tables.
    fn sync_object_rows(&self, rows: &[SyncObjectRow]) -> String {
        rows.iter()
            .map(|r| {
                let bounce_cls = if r.bounces > 0 { "sev-warning" } else { "" };
                // _sync_bounce_pct_cell
                let bounce_pct = if r.holds == 0 {
                    "<td class=\"empty\">—</td>".to_string()
                } else {
                    let cls = if r.bounce_pct >= syncs::WF_PAIR_BOUNCE_PCT { "sev-warning" } else { "" };
                    format!("<td class=\"{cls}\">{:.1}%</td>", r.bounce_pct)
                };
                let status_cls = match r.status {
                    "error" => "sev-error",
                    "warning" => "sev-warning",
                    _ => "",
                };
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"{bounce_cls}\">{}</td>{bounce_pct}\
<td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"{status_cls}\">{}</td></tr>",
                    self.e(&r.label),
                    self.e(&r.kind_display()),
                    r.holds,
                    r.issues,
                    r.bounces,
                    self.e(&r.avg),
                    self.e(&r.p95),
                    self.e(&r.p99),
                    r.waiters,
                    r.max_nest,
                    self.e(r.status_label)
                )
            })
            .collect()
    }

    pub(super) fn sync(&self, issues: &[&SyncIssue]) -> String {
        if !self.cx.t.has_sync_object_instrumentation {
            return String::new();
        }
        let rows = syncs::sync_rows(&self.cx);
        let dash = |v: &str| self.e(if v.is_empty() { "—" } else { v });
        let issue_body: String = issues
            .iter()
            .map(|i| {
                let cls = match i.severity {
                    "error" => "sev-error",
                    "warning" => "sev-warning",
                    _ => "",
                };
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"{cls}\">{}</td><td>{}</td><td>{}</td></tr>",
                    dash(i.obj_key.as_deref().unwrap_or("")),
                    self.t(i.time_ns),
                    self.e(&i.detail),
                    self.e(&i.kind),
                    dash(&i.task_label),
                    self.e(&i.core)
                )
            })
            .collect();
        let holds = detail::hold_rows(&self.cx);
        let hold_body: String = holds
            .iter()
            .map(|h| {
                tr(&[&h.object, h.span, &h.holder, &h.start, &h.stop, &h.duration, &h.take_core, &h.give_core].map(|v| self.e(v)))
            })
            .collect();
        let hold_note = if holds.len() >= 150 {
            "<p class=\"detail-note\">Showing longest 150 hold episodes in scope.</p>"
        } else {
            ""
        };
        format!(
            r#"
    <section class="report-card"><h2>Mutex / Semaphore{}</h2>
    <p class="detail-note">Kind shows what each span measures (mutex hold, sem give→take or take→give, queue send→recv). Overlap = distinct tasks that took the object while an earlier take was still open (recursion or a missing give; STI takes do not show waiting). MaxNest = deepest simultaneously-open takes (both over the whole trace).</p>
    <table><thead><tr><th>Object</th><th>Kind</th><th>Holds</th><th>Issues</th><th>Bounces</th><th>Bounce %</th><th>Avg hold</th><th>p95 hold</th><th>p99 hold</th><th>Overlap</th><th>MaxNest</th><th>Status</th></tr></thead>
    <tbody>{}</tbody></table>
    <h3 class="sub">Pairing issues</h3>
    <table><thead><tr><th>Object</th><th>Time</th><th>Detail</th><th>Issue</th><th>Task</th><th>Core</th></tr></thead>
    <tbody>{}</tbody></table>
    <h3 class="sub">Hold episodes (longest first)</h3>{hold_note}{}
    <table><thead><tr><th>Object</th><th>Span</th><th>Holder</th><th>Start</th><th>Stop</th><th>Duration</th><th>Take core</th><th>Give core</th></tr></thead>
    <tbody>{}</tbody></table></section>"#,
            self.e(&self.cx.scope_suffix),
            or_empty(self.sync_object_rows(&rows), 12, "No mutex/sem activity in scope"),
            or_empty(issue_body, 6, "No pairing issues in scope"),
            self.note(&syncs::sync_exclusion_note(&rows)),
            or_empty(hold_body, 8, "No paired holds in scope")
        )
    }

    pub(super) fn queue(&self) -> String {
        let rows = syncs::queue_rows(&self.cx);
        if rows.is_empty() {
            return String::new();
        }
        let headers = [
            "Object", "Kind", "Holds", "Issues", "Bounces", "Bounce %", "Avg hold", "p95 hold", "p99 hold", "Overlap", "MaxNest",
            "Status",
        ];
        self.card("Queue", &(self.note(syncs::QUEUE_PAIRING_NOTE) + &table(&headers, &self.sync_object_rows(&rows))))
    }

    pub(super) fn wait_owner(&self) -> String {
        let m = syncs::wait_owner_rows(&self.cx);
        if m.tasks.is_empty() {
            return self.card("Waiter × Owner", "<p class=\"empty\">No mutex handoffs in this scope</p>");
        }
        let head: String = m.tasks.iter().map(|t| format!("<th>{}</th>", self.e(t.label()))).collect();
        let body: String = m
            .tasks
            .iter()
            .map(|w| {
                let mut tds = vec![self.e(w.label())];
                tds.extend(m.tasks.iter().map(|o| {
                    match m.cell(&w.mk, &o.mk).filter(|c| w.mk != o.mk && c.ns != 0) {
                        Some(c) => self.t(c.ns),
                        None => "—".into(),
                    }
                }));
                tr(&tds)
            })
            .collect();
        self.card(
            "Waiter × Owner",
            &format!(
                "<p class=\"detail-note\">Heuristic mutex handoff matrix, not a kernel wait queue.</p>\
<table><thead><tr><th>Waiter \\ Owner</th>{head}</tr></thead><tbody>{body}</tbody></table>"
            ),
        )
    }

    pub(super) fn mutex_blocking(&self) -> String {
        let body: String = syncs::mutex_block_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[self.e(&r.task), self.e(&r.object), self.e(&r.owner), r.count.to_string(), self.t(r.total_ns), self.t(r.max_ns)])
            })
            .collect();
        self.card(
            "Mutex Blocking",
            &table(&["Task", "Object", "Owner", "Count", "Total", "Max"], &or_empty(body, 6, "No mutex waits in this scope")),
        )
    }

    pub(super) fn sync_level(&self) -> String {
        let body: String = syncs::sync_level_rows(&self.cx)
            .iter()
            .map(|r| {
                tr(&[
                    self.e(&r.label),
                    self.e(&r.kind),
                    r.peak.to_string(),
                    self.t(r.time_at_peak_ns),
                    r.end_level.to_string(),
                    r.starved.to_string(),
                ])
            })
            .collect();
        self.card(
            "Queue Backlog / Semaphore Level",
            &(String::from(
                "<p class=\"detail-note\">Level = give/send minus take/recv, floored \
at 0. Starved = take/recv attempted on an empty object.</p>",
            ) + &table(
                &["Object", "Kind", "Peak", "Time at peak", "End level", "Starved"],
                &or_empty(body, 6, "No queue / semaphore events in scope"),
            )),
        )
    }

    pub(super) fn intervals(&self) -> String {
        let body: String = syncs::interval_rows_with(&self.cx, self.anon.is_some())
            .iter()
            .map(|r| {
                let mut tds = vec![self.e(&r.id), self.e(&r.label), r.count.to_string()];
                tds.extend([&r.min, &r.avg, &r.max, &r.jitter, &r.sigma, &r.p50, &r.p95, &r.p99].map(|v| self.e(v)));
                tr(&tds)
            })
            .collect();
        let insts = detail::interval_instance_rows(&self.cx);
        let inst_body: String = insts
            .iter()
            .map(|r| {
                tr(&[
                    &r.id,
                    &r.task_id,
                    &r.start,
                    &r.stop,
                    &r.duration,
                    &r.start_core,
                    &r.stop_core,
                    &r.exec_task,
                    &r.on_cpu,
                    &r.off_cpu,
                ]
                .map(|v| self.e(v)))
            })
            .collect();
        let inst_note = if insts.len() >= 200 {
            "<p class=\"detail-note\">Showing longest 200 interval instances in scope.</p>"
        } else {
            ""
        };
        format!(
            r#"
    <section class="report-card"><h2>Interval Analysis{}</h2>
    <table><thead><tr><th>ID</th><th>Label</th><th>Count</th><th>Min</th><th>Avg</th><th>Max</th><th>Jitter</th><th>&#963;</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>
    <tbody>{}</tbody></table>{}
    <h3 class="sub">Interval instances (longest first)</h3>{inst_note}
    <p class="detail-note">Running task = the task on the start core when the interval started; On-CPU / Off-CPU split the interval for that task.</p>
    <table><thead><tr><th>ID</th><th>Task id</th><th>Start</th><th>Stop</th><th>Duration</th><th>Start core</th><th>Stop core</th><th>Running task</th><th>On-CPU</th><th>Off-CPU</th></tr></thead>
    <tbody>{}</tbody></table></section>"#,
            self.e(&self.cx.scope_suffix),
            or_empty(body, 11, "No interval data"),
            self.note(&detail::interval_exec_note(&self.cx)),
            or_empty(inst_body, 10, "No interval instances in scope")
        )
    }

    pub(super) fn tags(&self) -> String {
        let body: String = syncs::tag_rows(&self.cx)
            .iter()
            .map(|r| {
                let mut tds = vec![
                    self.e(&r.channel),
                    self.e(&r.label),
                    format!(
                        "<span style='display:inline-block;padding:2px 8px;border:1px solid #94a3b8;border-radius:999px;font-size:12px'>{}</span>",
                        crate::plot::misc::tag_chart_preferences(self.cx.t, &r.channel).format
                    ),
                    r.count.to_string(),
                ];
                tds.extend([&r.min, &r.avg, &r.max, &r.jitter, &r.sigma, &r.p50, &r.p95, &r.p99].map(|v| self.e(v)));
                tr(&tds)
            })
            .collect();
        format!(
            r#"
    <section class="report-card"><h2>Tag Analysis{}</h2>
    <table><thead><tr><th>Channel</th><th>Label</th><th>Representation</th><th>Count</th><th>Min</th><th>Avg</th><th>Max</th><th>Jitter</th><th>&#963;</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>
    <tbody>{}</tbody></table>
    <h3 class="sub">Tag channels over time</h3>
    {}</section>"#,
            self.e(&self.cx.scope_suffix),
            or_empty(body, 12, "No tag data"),
            html::tag_overview(detail::tag_sample_rows(&self.cx))
        )
    }

    /// `_format_time_trim(v, ts)`.
    pub(super) fn trim(&self, v: i64) -> String {
        crate::timefmt::format_time_trim(v as f64, self.cx.ts())
    }

    /// `_esc(_format_time_trim(v, ts))`.
    fn t(&self, v: i64) -> String {
        self.e(&self.trim(v))
    }
}
