//! Statistics: Analysis Findings.
//!
//! Ports of `_StatsPanel.build_analysis_findings` (stats.py) →
//! `_build_workflow_analysis_findings` + `_finding`, then
//! `_StatsPanel._append_exec_anomaly_findings` → `append_wcet_anomaly_finding`,
//! `append_migration_burst_anomaly` and `enrich_findings_with_ids` /
//! `slug_finding_id` / `_promote_jump_times_from_text` (ai_investigation.py),
//! and of the "Analysis Findings" block of `write_statistics_csv_report`.
//!
//! [`analysis_findings`] feeds the rule engine exactly what the panel does
//! (core utilisation, exec / off-CPU rows, migrations, core pairs, priority
//! inheritance, sync objects + in-scope pairing issues, TICK health, interrupt
//! latency, and deadline violations only when Settings → Analysis has a CPU
//! budget or per-task deadlines). [`build_workflow_analysis_findings`] is the
//! pure rule engine over pre-computed rows (no WCET spike pass).

use crate::names::NumOrd;
use std::collections::HashSet;

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

use super::common::{exec_slice_samples, ft, fx, is_background_name, repr, us};
use super::csv::{py_float_repr, Csv};
use super::overview::{self, CoreUtilRow, TickHealth};
use super::sched::{self, CorePairRow, DeadlineViolations, MigrationRow};
use super::syncs::{self, PriorityRow, SyncObjectRow};
use super::timing::{self, BlockRow, ExecRow, IrqLatencyRow};
use super::triage::{int_div, round_to};
use super::StatsCtx;
use crate::model::SyncIssue;
use crate::names::task_display_name;

/// `NO_FINDINGS_UNDER_RULES` (investigation_findings.py).
pub const NO_FINDINGS_UNDER_RULES: &str = "No findings under the current rules";

// `_WF_*` thresholds (stats.py).
pub const WF_FINDING_CAP: usize = 5;
pub const WF_LOAD_SIGMA_WARN: f64 = 30.0;
/// Load Balance Score = 100×(1−Gini): warn below this.
pub const WF_LOAD_SCORE_WARN: f64 = 70.0;
/// Only call the cores "balanced" at or above this score.
pub const WF_LOAD_SCORE_OK: f64 = 85.0;
pub const WF_THRASH_PING_MIN: usize = 3;
pub const WF_THRASH_RATE_PER_S: f64 = 1.0;
pub const WF_THRASH_MIG_MIN: usize = 10;
pub const WF_PAIR_BOUNCE_PCT: f64 = 25.0;
pub const WF_PAIR_COUNT_MIN: usize = 5;
pub const WF_WCET_MAX_AVG_RATIO: f64 = 5.0;
pub const WF_MIG_BURST_RATE: f64 = 10.0;

/// Finding severity (`"info"` / `"warning"` / `"error"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    /// The Python severity string.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }

    /// `str(severity).upper()` (CSV "Severity" column, text export).
    pub fn upper(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Warning => "WARNING",
            Severity::Error => "ERROR",
        }
    }

    /// Warning or error (the "actionable" set of the no-findings rule).
    pub fn is_actionable(self) -> bool {
        self != Severity::Info
    }
}

/// One `evidence` entry with a jump time (`{"label", "time"}`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FindingEvidence {
    pub label: String,
    /// Jump time in native trace units (Python int when integral, else float).
    pub time: f64,
}

impl FindingEvidence {
    /// Python `f"{time}"` (int → digits, float → `repr`).
    pub fn time_text(&self) -> String {
        if self.time.is_finite() && self.time.fract() == 0.0 {
            format!("{:.0}", self.time)
        } else {
            py_float_repr(self.time)
        }
    }
}

/// One `measured_values` entry (`{"name", "value", "unit", "threshold"?, "sample_count"?}`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MeasuredValue {
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
    pub threshold: Option<f64>,
    pub sample_count: Option<usize>,
}

fn mv(name: &'static str, value: f64, unit: &'static str) -> MeasuredValue {
    MeasuredValue {
        name,
        value,
        unit,
        threshold: None,
        sample_count: None,
    }
}

/// One Analysis Finding: the `_finding(...)` dict after `enrich_findings_with_ids`.
/// The two anomaly rules (`wcet_anomaly`, `migration_burst_anomaly`) build
/// bare dicts in Python; their extra fields stay empty here.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    /// Unique per report (rule id, else a title slug with `_2`… suffixes).
    pub id: String,
    /// Stable rule identity (`""` for the anomaly rules, as in Python).
    pub rule_id: String,
    pub severity: Severity,
    pub title: String,
    pub text: String,
    pub task: String,
    /// Jump evidence (only `jump:TIME` citations promoted from the text here).
    pub evidence: Vec<FindingEvidence>,
    pub impact: String,
    /// Title of the Statistics section to inspect (`""` when none).
    pub inspect: String,
    pub inspect_href: String,
    pub confidence: String,
    pub evidence_text: String,
    pub comparison_basis: String,
    pub measured_values: Vec<MeasuredValue>,
    pub limitations: Vec<String>,
    /// Statistics section id to open (`FINDING_SECTION_MAP[id]`, `""` = none).
    pub section: &'static str,
}

/// `FINDING_SECTION_MAP` (config.py): finding id → Statistics section id.
pub fn finding_section(id: &str) -> &'static str {
    match id {
        "load_imbalance" | "load_balance_ok" | "load_balance_moderate" => "cores",
        "top_cpu" => "tasks",
        "exec_max" | "wcet_anomaly" => "exec",
        "blocking" => "block",
        "priority_inversion" => "priority",
        "thrashing" | "migration_burst_anomaly" => "migrations",
        "hot_pairs" => "core_pairs",
        "deadlines" => "deadline",
        "tick_health" | "missed_ticks" => "health",
        "sync_bounce" | "sync_issues" => "sync",
        "irq_latency" => "irq_latency",
        _ => "",
    }
}

/// Builder for `_finding(severity, title, text, *, fid=…, …)`.
struct F {
    f: Finding,
}

impl F {
    fn new(
        severity: Severity,
        title: impl Into<String>,
        text: impl Into<String>,
        fid: &str,
    ) -> Self {
        Self {
            f: Finding {
                id: fid.to_string(),
                rule_id: fid.to_string(),
                severity,
                title: title.into(),
                text: text.into(),
                task: String::new(),
                evidence: vec![],
                impact: String::new(),
                inspect: String::new(),
                inspect_href: String::new(),
                confidence: String::new(),
                evidence_text: String::new(),
                comparison_basis: String::new(),
                measured_values: vec![],
                limitations: vec![],
                section: "",
            },
        }
    }

    /// The bare anomaly dicts (`{"id", "severity", "title", "text", "evidence"}`).
    fn bare(severity: Severity, title: &str, text: String, fid: &str) -> Finding {
        let mut f = Self::new(severity, title, text, fid).f;
        f.rule_id.clear();
        f
    }

    fn impact(mut self, s: &str) -> Self {
        self.f.impact = s.into();
        self
    }
    fn inspect(mut self, s: &str) -> Self {
        self.f.inspect = s.into();
        self
    }
    fn confidence(mut self, s: &str) -> Self {
        self.f.confidence = s.into();
        self
    }
    fn evidence_text(mut self, s: impl Into<String>) -> Self {
        self.f.evidence_text = s.into();
        self
    }
    fn basis(mut self, s: impl Into<String>) -> Self {
        self.f.comparison_basis = s.into();
        self
    }
    fn measured(mut self, v: Vec<MeasuredValue>) -> Self {
        self.f.measured_values = v;
        self
    }
    fn limitations(mut self, v: Vec<String>) -> Self {
        self.f.limitations = v;
        self
    }
    fn done(self) -> Finding {
        self.f
    }
}

/// Everything `_build_workflow_analysis_findings` takes (rows as the
/// Statistics panel builds them for the current scope).
pub struct FindingInputs<'a> {
    pub core_rows: &'a [CoreUtilRow],
    pub exec_rows: &'a [ExecRow],
    pub block_rows: &'a [BlockRow],
    pub mig_rows: &'a [MigrationRow],
    pub pair_rows: &'a [CorePairRow],
    pub priority_rows: &'a [PriorityRow],
    pub sync_rows: &'a [SyncObjectRow],
    pub sync_issues: &'a [&'a SyncIssue],
    pub tick: Option<&'a TickHealth>,
    /// `None` unless a CPU budget or task deadlines are configured.
    pub deadline_viols: Option<&'a DeadlineViolations>,
    pub irq_latency_rows: &'a [IrqLatencyRow],
    pub irq_latency_rejected: usize,
    pub time_scale: &'a str,
}

/// `_time_label_sort_key(text)`: a formatted duration label back to ns.
fn time_label_sort_key(text: &str) -> f64 {
    let s = text.trim();
    if s.is_empty() || s == "-" {
        return -1.0;
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    let Ok(val) = parts[0].parse::<f64>() else {
        return 0.0;
    };
    if parts.len() < 2 {
        return val;
    }
    // `_TIME_LABEL_TO_NS` has the U+00B5 micro sign and "us" only.
    let mul = match parts[1] {
        "ns" => 1.0,
        "µs" | "us" => 1_000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => 1.0,
    };
    val * mul
}

/// `interrupt_latency_round1`: `floor(x * 10 + 0.5) / 10`.
fn irq_round1(v: f64) -> f64 {
    (v * 10.0 + 0.5).floor() / 10.0
}

/// `_build_workflow_analysis_findings(...)`: rule findings, ids enriched.
pub fn build_workflow_analysis_findings(inp: &FindingInputs) -> Vec<Finding> {
    let ts = inp.time_scale;
    let cap = WF_FINDING_CAP;
    let mut findings: Vec<Finding> = Vec::new();

    // Load balance (≥2 cores, total > 0).
    let pcts: Vec<f64> = inp.core_rows.iter().map(|r| r.pct).collect();
    if let Some(lb) = overview::load_balance_metrics(&pcts) {
        let (score, gini, sigma) = (lb.score, lb.gini, lb.stddev);
        let metrics = format!(
            "Load Balance Score {}% (σ={}%, G={})",
            fx(score, 0),
            fx(sigma, 1),
            fx(gini, 3)
        );
        if score < WF_LOAD_SCORE_WARN || sigma > WF_LOAD_SIGMA_WARN {
            let lb_mv = vec![
                MeasuredValue {
                    sample_count: Some(pcts.len()),
                    ..mv("Load Balance Score", round_to(score, 1), "%")
                },
                MeasuredValue {
                    threshold: Some(WF_LOAD_SIGMA_WARN),
                    ..mv("σ", round_to(sigma, 1), "%")
                },
                mv("G", round_to(gini, 3), ""),
            ];
            findings.push(
                F::new(
                    Severity::Warning,
                    "Load imbalance across cores",
                    format!("{metrics}. Uneven core placement — check Core Affinity and Core Migrations."),
                    "load_imbalance",
                )
                .impact("Uneven utilization can hide a hot core even when average load looks fine.")
                .inspect("Core Utilization (excl. IDLE/TICK)")
                .confidence("High — derived from measured core utilization")
                .evidence_text(metrics.clone())
                .basis(format!("Load Balance Score < {}% or σ > {}%", fx(WF_LOAD_SCORE_WARN, 0), fx(WF_LOAD_SIGMA_WARN, 0)))
                .measured(lb_mv)
                .done(),
            );
        } else if score >= WF_LOAD_SCORE_OK {
            findings.push(
                F::new(
                    Severity::Info,
                    "Core Utilization balance",
                    format!(
                        "{metrics} — cores look reasonably balanced. \
                         A high score means even distribution, not healthy utilization."
                    ),
                    "load_balance_ok",
                )
                .inspect("Core Utilization (excl. IDLE/TICK)")
                .confidence("High — derived from measured core utilization")
                .evidence_text(metrics.clone())
                .done(),
            );
        } else {
            findings.push(
                F::new(
                    Severity::Info,
                    "Core Utilization balance",
                    format!(
                        "{metrics} — moderate spread; review Core Utilization \
                         if the workload is expected to be even."
                    ),
                    "load_balance_moderate",
                )
                .inspect("Core Utilization (excl. IDLE/TICK)")
                .confidence("High — derived from measured core utilization")
                .evidence_text(metrics.clone())
                .done(),
            );
        }
    }

    // Highest CPU consumers (not the same as largest execution maxima).
    if !inp.exec_rows.is_empty() {
        let names = inp
            .exec_rows
            .iter()
            .take(cap)
            .map(|r| format!("{} ({}%)", r.name, fx(r.cpu_pct, 1)))
            .collect::<Vec<_>>()
            .join(", ");
        findings.push(
            F::new(
                Severity::Info,
                "Highest CPU consumers",
                format!("Largest share of active CPU time: {names}. High CPU share is not the same as a long worst-case slice."),
                "top_cpu",
            )
            .inspect("Top Tasks by CPU (excl. IDLE/TICK)")
            .confidence("High — measured CPU share")
            .evidence_text(names.clone())
            .done(),
        );
        // sorted(exec_rows, key=lambda r: -_time_label_sort_key(r[7])) — stable.
        let max_labels: Vec<String> = inp
            .exec_rows
            .iter()
            .map(|r| ft(r.stats.max as f64, ts))
            .collect();
        let keys: Vec<f64> = max_labels.iter().map(|s| -time_label_sort_key(s)).collect();
        let mut idx: Vec<usize> = (0..inp.exec_rows.len()).collect();
        idx.sort_by(|&a, &b| {
            keys[a]
                .num_cmp(&keys[b])
        });
        let max_names = idx
            .iter()
            .take(cap)
            .map(|&i| format!("{} (Max {})", inp.exec_rows[i].name, max_labels[i]))
            .collect::<Vec<_>>()
            .join(", ");
        if !max_names.is_empty() {
            findings.push(
                F::new(
                    Severity::Info,
                    "Largest execution-time maxima",
                    format!(
                        "Longest observed slices: {max_names}. \
                         See Execution Time Per Slice for the maximum observed slice. \
                         These are observed maxima, not proven WCET."
                    ),
                    "exec_max",
                )
                .inspect("Execution Time Per Slice")
                .confidence("High — measured slice durations")
                .evidence_text(max_names.clone())
                .done(),
            );
        }
    }

    // Blocking: sorted by (-gaps, name.lower()) — the rows' own order (stable).
    if !inp.block_rows.is_empty() {
        let lows: Vec<String> = inp
            .block_rows
            .iter()
            .map(|r| r.name.to_lowercase())
            .collect();
        let mut idx: Vec<usize> = (0..inp.block_rows.len()).collect();
        idx.sort_by(|&a, &b| {
            inp.block_rows[b]
                .gaps
                .cmp(&inp.block_rows[a].gaps)
                .then_with(|| lows[a].cmp(&lows[b]))
        });
        let top_b: Vec<&BlockRow> = idx.iter().take(cap).map(|&i| &inp.block_rows[i]).collect();
        let names = top_b
            .iter()
            .map(|r| {
                format!(
                    "{} (n={}, Max {})",
                    r.name,
                    r.gaps,
                    ft(r.stats.max as f64, ts)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let sev = if top_b.first().is_some_and(|r| r.gaps >= 20) {
            Severity::Warning
        } else {
            Severity::Info
        };
        findings.push(
            F::new(
                sev,
                "Off-CPU / scheduling-delay candidates",
                format!(
                    "Tasks with the most off-CPU gaps: {names}. \
                     Cross-check Preemption Chain and Mutex/Semaphore. \
                     Off-CPU time is not necessarily resource blocking."
                ),
                "blocking",
            )
            .inspect("Off-CPU Gap")
            .confidence("Medium — measured gaps, mixed causes")
            .evidence_text(names.clone())
            .impact("Long or frequent off-CPU gaps delay the next resume.")
            .done(),
        );
    }

    // Priority inversion (L/M/H pattern).
    let inv_rows: Vec<&PriorityRow> = inp
        .priority_rows
        .iter()
        .filter(|r| r.pattern.contains("L/M/H"))
        .collect();
    if !inv_rows.is_empty() {
        let names = inv_rows
            .iter()
            .take(cap)
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        findings.push(
            F::new(
                Severity::Warning,
                "Priority inversion (L/M/H) suspected",
                format!(
                    "Tasks with L/M/H pattern: {names}. \
                     Inspect Priority Inheritance boost episodes and the holding mutex."
                ),
                "priority_inversion",
            )
            .done(),
        );
    }

    // Core thrashing / excessive bouncing.
    let mut thrash: Vec<String> = Vec::new();
    let mut burst_rows: Vec<(String, f64, usize)> = Vec::new();
    for r in inp.mig_rows {
        let hot = r.ping_pong >= WF_THRASH_PING_MIN
            || (r.rate_per_s >= WF_THRASH_RATE_PER_S && r.n_mig >= WF_THRASH_MIG_MIN)
            || (r.n_mig >= WF_THRASH_MIG_MIN
                && r.avg_dwell_tu > 0
                && r.primary_pct < 55.0
                && r.n_cores >= 2);
        if hot {
            thrash.push(format!(
                "{} (Migr={}, Rate={}, Dwell={}, Ping={})",
                r.name, r.n_mig, r.migr_rate, r.avg_dwell, r.ping_pong
            ));
        }
        burst_rows.push((r.name.clone(), r.rate_per_s, r.n_mig));
    }
    if !thrash.is_empty() {
        let shown = thrash
            .iter()
            .take(cap)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        findings.push(
            F::new(
                Severity::Warning,
                "Excessive core migration",
                format!(
                    "High migration rate, short dwell, and/or ping-pong detected: {shown}. \
                     See Core Migrations and Core-Pair Migration Summary."
                ),
                "thrashing",
            )
            .inspect("Core Migrations")
            .confidence("Medium — heuristic threshold")
            .evidence_text(shown.clone())
            .impact("May increase cache misses and scheduling overhead.")
            .done(),
        );
    }

    let mut hot_pairs: Vec<String> = Vec::new();
    for p in inp.pair_rows {
        let bounce_pct = p.bounce_pct();
        if p.count >= WF_PAIR_COUNT_MIN && bounce_pct >= WF_PAIR_BOUNCE_PCT {
            let gap = if p.avg_gap != 0 {
                ft(p.avg_gap as f64, ts)
            } else {
                "—".into()
            };
            hot_pairs.push(format!(
                "{}→{} (Count={}, Bounce={}%, AvgGap={})",
                p.from_core,
                p.to_core,
                p.count,
                fx(bounce_pct, 0),
                gap
            ));
        } else if p.count >= (WF_PAIR_COUNT_MIN * 2).max(20) && thrash.is_empty() {
            hot_pairs.push(format!("{}→{} (Count={})", p.from_core, p.to_core, p.count));
        }
    }
    if !hot_pairs.is_empty() {
        findings.push(
            F::new(
                Severity::Warning,
                "Hot core-pair migration traffic",
                format!(
                    "Directed pairs with heavy traffic and/or lock-bounce share: {}.",
                    hot_pairs
                        .iter()
                        .take(cap)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
                "hot_pairs",
            )
            .done(),
        );
    }

    // Deadlines / CPU budget.
    if let Some(dv) = inp.deadline_viols {
        let (sv, cv) = (dv.slice_violations.len(), dv.cpu_violations.len());
        if sv > 0 || cv > 0 {
            let mut parts = vec![];
            if sv > 0 {
                parts.push(format!("{sv} slice deadline violation(s)"));
            }
            if cv > 0 {
                parts.push(format!("{cv} CPU budget violation(s)"));
            }
            let joined = parts.join(", ");
            findings.push(
                F::new(
                    Severity::Error,
                    "Deadline / CPU budget breaches",
                    format!("{joined} in scope. See Deadlines / CPU budget tables below."),
                    "deadlines",
                )
                .inspect("Deadlines / CPU budget")
                .confidence("High — compared with configured limits")
                .evidence_text(joined.clone())
                .done(),
            );
        }
    }

    // Tick health.
    if let Some(tick) = inp.tick.filter(|t| t.tick_count > 0) {
        let health = tick.health.to_lowercase();
        let missed = tick.missed_estimate;
        if !health.is_empty() && health != "good" {
            let cv_pct = tick.tick_cv * 100.0;
            findings.push(
                F::new(
                    if overview::tick_health_severity(tick) == "error" { Severity::Error } else { Severity::Warning },
                    format!("Trace Health (TICK) = {}", health.to_uppercase()),
                    format!(
                        "Mode={}, CV={}%, missed≈{missed}. {}",
                        if tick.is_tickless { "TICKLESS" } else { "TICK" },
                        fx(cv_pct, 2),
                        if tick.is_tickless {
                            "Long gaps are normal while a tickless system idles; investigate those in which tasks ran."
                        } else {
                            "Investigate large TICK gaps and long slices."
                        }
                    ),
                    "tick_health",
                )
                .inspect("Trace Health (TICK)")
                .confidence("High — measured TICK intervals")
                .basis("TICK interval CV / large gaps vs the nominal period")
                .measured(vec![
                    mv("CV", round_to(cv_pct, 2), "%"),
                    MeasuredValue { sample_count: Some(tick.tick_count), ..mv("missed", missed as f64, "") },
                ])
                .done(),
            );
        } else if missed > 0 {
            findings.push(
                F::new(
                    Severity::Warning,
                    "Estimated missed ticks",
                    format!("About {missed} missed tick(s) estimated from large gaps. See Trace Health (TICK) large-gap table."),
                    "missed_ticks",
                )
                .done(),
            );
        }
    }

    // Interrupt latency (deadline-to-handler samples).
    let irq_rejected = inp.irq_latency_rejected;
    let irq_rejected_note = timing::format_irq_latency_rejected(irq_rejected);
    if let Some(sm) = timing::irq_latency_summary(inp.irq_latency_rows) {
        let (worst_max, worst_p99) = (sm.worst_max_ns, sm.worst_p99_ns);
        let tail = worst_max >= 1_000_000.0 || worst_p99 >= 100_000.0;
        let mut text = format!(
            "{} sample(s) across {} core/IRQ group(s). Worst is {} IRQ {}: p99={}, max={}, jitter={}. \
             This is deadline-to-handler lateness, including interrupt masking. \
             The STI marker is the later trace-write time. See Interrupt Latency.",
            sm.samples,
            sm.groups,
            sm.worst_core,
            sm.worst_irq,
            timing::format_irq_latency_ns(worst_p99),
            timing::format_irq_latency_ns(worst_max),
            timing::format_irq_latency_ns(sm.worst_jitter_ns),
        );
        let mut limits = vec![
            "Marker time is the trace-write time, not the interrupt entry.".to_string(),
            "A maximum is an observed maximum, not a guaranteed bound.".to_string(),
        ];
        if !irq_rejected_note.is_empty() {
            text = format!("{text} {irq_rejected_note}");
            limits.push(irq_rejected_note.clone());
        }
        findings.push(
            F::new(
                if tail || irq_rejected > 0 { Severity::Warning } else { Severity::Info },
                if tail { "Interrupt latency tail" } else { "Interrupt latency samples" },
                text,
                "irq_latency",
            )
            .inspect("Interrupt Latency")
            .confidence(if irq_rejected > 0 {
                "Medium — some interrupt_latency notes were excluded"
            } else {
                "High — measured from interrupt_latency STI notes"
            })
            .basis("observed p99/max vs 100 us / 1 ms heuristic; not a guaranteed interrupt-latency bound")
            .measured(vec![
                mv("samples", sm.samples as f64, ""),
                mv("rejected", irq_rejected as f64, ""),
                mv("p99", irq_round1(worst_p99), "ns"),
                MeasuredValue { sample_count: Some(sm.samples), ..mv("max", irq_round1(worst_max), "ns") },
            ])
            .limitations(limits)
            .done(),
        );
    } else if !irq_rejected_note.is_empty() {
        findings.push(
            F::new(
                Severity::Warning,
                "Interrupt latency notes excluded",
                format!("{irq_rejected_note} No usable interrupt_latency samples remain. See Interrupt Latency."),
                "irq_latency",
            )
            .inspect("Interrupt Latency")
            .confidence("Low — no parseable interrupt_latency notes")
            .limitations(vec![irq_rejected_note.clone()])
            .done(),
        );
    }

    // Sync / mutex bounces.
    let bounce_objs = inp.sync_rows.iter().filter(|r| r.bounces > 0).count();
    let issue_n = inp.sync_issues.len();
    let bounce_issues = inp
        .sync_issues
        .iter()
        .filter(|i| {
            let k = i.kind.to_uppercase();
            k.contains("BOUNCE")
                || k.contains("MIGRATION_WHILE_HELD")
                || i.detail.to_lowercase().contains("bounc")
        })
        .count();
    if bounce_objs > 0 || bounce_issues > 0 {
        let issues = if bounce_issues > 0 {
            format!("; {bounce_issues} CORE_MIGRATION_WHILE_HELD-style issue(s)")
        } else {
            String::new()
        };
        findings.push(
            F::new(
                Severity::Warning,
                "Mutex / semaphore core-boundary bounces",
                format!("{bounce_objs} sync object(s) with Core bounce > 0{issues}. Cross-check Core-Pair Migration Summary Bounce %."),
                "sync_bounce",
            )
            .done(),
        );
    } else if issue_n > 0 {
        findings.push(
            F::new(
                Severity::Warning,
                "Sync pairing issues",
                format!("{issue_n} mutex/semaphore pairing issue(s) in scope (orphan give, unmatched take, etc.)."),
                "sync_issues",
            )
            .inspect("Mutex / Semaphore")
            .confidence("High — unpaired STI events")
            .done(),
        );
    }

    // Anomalies beyond the fixed thrash / load thresholds; skip names already
    // cited by a thrash entry (substring match, as in Python).
    let thrash_names: HashSet<&str> = if thrash.is_empty() {
        HashSet::new()
    } else {
        inp.mig_rows
            .iter()
            .map(|r| r.name.as_str())
            .filter(|n| thrash.iter().any(|t| t.contains(n)))
            .collect()
    };
    let remaining: Vec<&(String, f64, usize)> = burst_rows
        .iter()
        .filter(|r| !thrash_names.contains(r.0.as_str()))
        .collect();
    append_migration_burst_anomaly(&mut findings, &remaining, WF_MIG_BURST_RATE);

    let actionable = findings.iter().any(|f| f.severity.is_actionable());
    if !actionable && !findings.iter().any(|f| f.id == "top_cpu") {
        findings.push(
            F::new(
                Severity::Info,
                NO_FINDINGS_UNDER_RULES,
                "No rule produced a finding in the current scope. This is not a \
                 clean bill of health — review the tables below for detail.",
                "none",
            )
            .done(),
        );
    }

    enrich_findings_with_ids(findings)
}

/// `append_migration_burst_anomaly(findings, burst_rows, rate_threshold)`.
fn append_migration_burst_anomaly(
    findings: &mut Vec<Finding>,
    rows: &[&(String, f64, usize)],
    rate_threshold: f64,
) {
    let bursts: Vec<String> = rows
        .iter()
        .filter(|(_, rate, n)| *rate >= rate_threshold && *n >= 10)
        .map(|(name, rate, n)| format!("{name} ({}/s, Migr={n})", fx(*rate, 1)))
        .collect();
    if !bursts.is_empty() {
        findings.push(F::bare(
            Severity::Warning,
            "Anomaly: migration burst",
            format!(
                "Migration rate far above thrash heuristic: {}. \
                 Check the Migration & Corridor Inspector for a short thrash window.",
                bursts
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            "migration_burst_anomaly",
        ));
    }
}

/// One `(name, avg_ns, max_ns, runs)` spike row of `_append_exec_anomaly_findings`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpikeRow {
    pub name: String,
    pub avg_ns: f64,
    pub max_ns: f64,
    pub runs: usize,
}

/// The spike rows `_append_exec_anomaly_findings` builds: non-IDLE/TICK
/// tasks with ≥ 5 in-scope slices (open-at-end slices excluded).
pub fn exec_spike_rows(cx: &StatsCtx) -> Vec<SpikeRow> {
    let t = cx.t;
    let mut out = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.is_empty() {
            continue;
        }
        let raw = repr(t, mk);
        if is_background_name(raw) {
            continue;
        }
        let samples = exec_slice_samples(segs, cx.lo, cx.hi, Some(t));
        if samples.len() < 5 {
            continue;
        }
        let sum: i128 = samples.iter().map(|&x| x as i128).sum();
        out.push(SpikeRow {
            name: task_display_name(raw),
            avg_ns: int_div(sum, samples.len() as i128),
            max_ns: *samples.iter().max().unwrap() as f64,
            runs: samples.len(),
        });
    }
    out
}

/// `append_wcet_anomaly_finding(findings, spike_rows, ratio_threshold)`.
pub fn append_wcet_anomaly_finding(
    findings: &mut Vec<Finding>,
    rows: &[SpikeRow],
    ratio_threshold: f64,
) {
    let mut spikes = vec![];
    for r in rows {
        if r.runs < 5 || r.avg_ns <= 0.0 {
            continue;
        }
        let ratio = r.max_ns / r.avg_ns;
        if ratio >= ratio_threshold {
            spikes.push(format!(
                "{} (Max/Avg={}×, n={})",
                r.name,
                fx(ratio, 1),
                r.runs
            ));
        }
    }
    if !spikes.is_empty() {
        findings.push(F::bare(
            Severity::Warning,
            "Anomaly: max observed slice far above typical execution",
            format!(
                "Execution Max is much larger than Avg — multimodal or bursty slices: {}. \
                 Open Execution Time and jump to Max.",
                spikes
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            "wcet_anomaly",
        ));
    }
}

static FINDING_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,47}$").unwrap());
static JUMP_IN_TEXT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)jump:([0-9]+(?:\.[0-9]+)?)").unwrap());

/// `slug_finding_id(title, used)`.
pub fn slug_finding_id(title: &str, used: &mut HashSet<String>) -> String {
    let title = if title.is_empty() { "finding" } else { title };
    let mut slug = String::new();
    let mut in_run = false;
    for ch in title.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            slug.push(ch);
            in_run = false;
        } else if !in_run {
            slug.push('_');
            in_run = true;
        }
    }
    let trimmed = slug.trim_matches('_');
    let mut base: String = if trimmed.is_empty() {
        "finding".into()
    } else {
        trimmed.chars().take(40).collect()
    };
    if !FINDING_ID_RE.is_match(&base) {
        base = "finding".into();
    }
    let mut cand = base.clone();
    let mut n = 2;
    while used.contains(&cand) {
        cand = format!("{base}_{n}");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

/// `_promote_jump_times_from_text`: a `jump:TIME` citation in the title or
/// text becomes evidence when no evidence carries a time yet.
fn promote_jump_times_from_text(f: &mut Finding) {
    if !f.evidence.is_empty() {
        return;
    }
    let blob = format!("{} {}", f.title, f.text);
    let Some(m) = JUMP_IN_TEXT_RE.captures(&blob) else {
        return;
    };
    let Ok(raw) = m[1].parse::<f64>() else { return };
    f.evidence.push(FindingEvidence {
        label: "finding text".into(),
        time: raw,
    });
}

/// `enrich_findings_with_ids(findings)`: unique ids, promoted jump times,
/// plus the section id each finding opens.
pub fn enrich_findings_with_ids(findings: Vec<Finding>) -> Vec<Finding> {
    let mut used: HashSet<String> = HashSet::new();
    findings
        .into_iter()
        .map(|mut f| {
            let fid = f.id.trim().to_string();
            f.id = if fid.is_empty() || !FINDING_ID_RE.is_match(&fid) || used.contains(&fid) {
                slug_finding_id(&f.title, &mut used)
            } else {
                used.insert(fid.clone());
                fid
            };
            promote_jump_times_from_text(&mut f);
            f.section = finding_section(&f.id);
            f
        })
        .collect()
}

/// `_StatsPanel.build_analysis_findings()` for the context scope (the
/// findings list; the scope title is `cx.scope_suffix`).
pub fn analysis_findings(cx: &StatsCtx) -> Vec<Finding> {
    let core_rows = overview::core_util_rows(cx);
    let exec_rows = timing::exec_rows(cx);
    let block_rows = timing::block_rows(cx);
    let mig_rows = sched::migration_rows(cx);
    let pair_rows = sched::core_pair_rows(cx);
    let priority_rows = syncs::priority_rows(cx);
    let sync_rows = syncs::sync_rows(cx);
    let sync_issues = syncs::sync_issues_in_scope(cx);
    let tick = overview::tick_health_rows(cx);
    let dl = sched::deadline_configured(cx).then(|| sched::deadline_rows(cx));
    let irq_rows = timing::irq_latency_rows(cx);
    let findings = build_workflow_analysis_findings(&FindingInputs {
        core_rows: &core_rows,
        exec_rows: &exec_rows,
        block_rows: &block_rows,
        mig_rows: &mig_rows,
        pair_rows: &pair_rows,
        priority_rows: &priority_rows,
        sync_rows: &sync_rows,
        sync_issues: &sync_issues,
        tick: Some(&tick),
        deadline_viols: dl.as_ref(),
        irq_latency_rows: &irq_rows,
        irq_latency_rejected: timing::irq_latency_rejected_count(cx.t, cx.lo, cx.hi),
        time_scale: cx.ts(),
    });
    // `_append_exec_anomaly_findings`
    let mut findings = findings;
    append_wcet_anomaly_finding(&mut findings, &exec_spike_rows(cx), WF_WCET_MAX_AVG_RATIO);
    enrich_findings_with_ids(findings)
}

/// The CSV writer's `_us(text)`: `µs`/`μs` → `us`, then the padded-number
/// trim only when the whole cell is one duration.
fn csv_text(text: &str) -> String {
    let s = text.replace("µs", "us").replace("μs", "us");
    if s.contains(['µ', 'μ']) {
        s // a lone micro sign can never fullmatch the duration pattern
    } else {
        us(&s)
    }
}

/// CSV "Evidence" cell: `label @ time` for evidence with a time, `"; "`-joined.
pub fn evidence_cell(f: &Finding) -> String {
    f.evidence
        .iter()
        .map(|e| {
            format!(
                "{} @ {}",
                if e.label.is_empty() {
                    "event"
                } else {
                    &e.label
                },
                e.time_text()
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn csv_findings(cx: &StatsCtx, w: &mut Csv) {
    w.blank();
    w.title(format!("Analysis Findings{}", cx.scope_suffix));
    w.row(["#", "Severity", "Finding", "Detail", "Evidence"]);
    let findings = analysis_findings(cx);
    if findings.is_empty() {
        w.row(["", "", NO_FINDINGS_UNDER_RULES, "", ""]);
        return;
    }
    for (i, f) in findings.iter().enumerate() {
        crate::csv_row!(w; i + 1, f.severity.upper(), f.title.as_str(), csv_text(&f.text), evidence_cell(f));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_and_enrich() {
        let mut used = HashSet::new();
        assert_eq!(
            slug_finding_id("Anomaly: migration burst", &mut used),
            "anomaly_migration_burst"
        );
        assert_eq!(
            slug_finding_id("Anomaly: migration burst", &mut used),
            "anomaly_migration_burst_2"
        );
        assert_eq!(slug_finding_id("", &mut used), "finding");
        assert_eq!(slug_finding_id("123 go", &mut used), "finding_2");
        let a = F::new(Severity::Info, "Same", "see jump:1234 here", "dup").done();
        let b = F::new(Severity::Warning, "Same title", "x jump:12.50", "dup").done();
        let out = enrich_findings_with_ids(vec![a, b]);
        assert_eq!(out[0].id, "dup");
        assert_eq!(out[1].id, "same_title");
        assert_eq!(evidence_cell(&out[0]), "finding text @ 1234");
        assert_eq!(evidence_cell(&out[1]), "finding text @ 12.5");
    }

    #[test]
    fn label_sort_key() {
        assert_eq!(time_label_sort_key("5.100 ms"), 5.1 * 1_000_000.0);
        assert_eq!(time_label_sort_key("12.000 µs"), 12_000.0);
        assert_eq!(time_label_sort_key("12.000 μs"), 12.0);
        assert_eq!(time_label_sort_key("-"), -1.0);
        assert_eq!(csv_text("1.500 µs"), "1.5 us");
        assert_eq!(csv_text("a µ b 2.000 µs"), "a µ b 2.000 us");
    }
}
