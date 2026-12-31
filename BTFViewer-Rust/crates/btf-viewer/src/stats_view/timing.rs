//! Timing-group bodies: Execution Time Per Slice, Off-CPU Gap, Dispatch /
//! Scheduling Latency, Interrupt Latency, Inter-Arrival Time, Fitted
//! Periodic Deviation, Ready-Gap (Starvation) and the Distribution Explorer
//! (`_populate_*` in stats.py rebuild()).
//!
//! The variability tables follow `_StatsPanel._build_stats_table(…,
//! include_variability=True)`: the task / count / avg / jitter / σ cells
//! open the metric plot, Min jumps to the shortest sample and Max / p50 /
//! p95 / p99 (marked `↗`) jump to the evidence slice (`plot_point_clicked`
//! → `_scroll_to_segment`, here `Point`). Python wires each cell separately,
//! so a link cell whose target is missing is a no-op rather than falling back
//! to the row's plot.

use super::common::*;
use crate::stats_panel::{Block, STable, StatsAction, TCell};
use crate::theme::hex;
use btf_core::model::TaskSegment;
use btf_core::stats::timing as tm;
use btf_core::stats::{syncs, triage, StatsCtx};
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

/// `evidence_nav.EVIDENCE_GLYPH`
const EVIDENCE_GLYPH: &str = "\u{2197}";
/// `evidence_nav.EVIDENCE_TOOLTIP`
const EVIDENCE_TOOLTIP: &str = "Jump to Evidence (does not change Scope or Filters)";
/// `parser.PERCENTILE_METHOD_NOTE`
const PERCENTILE_METHOD_NOTE: &str =
    "Percentiles use nearest rank: the value at position ⌈n·p⌉ of the sorted samples.";
/// `_build_stats_table` row tooltip stem.
const ROW_TIP: &str = "Click to view distribution chart";
/// `empty_state.EMPTY_STATES["stats_scoped_empty"]["hint"]`
const SCOPED_HINT: &str = "Turn off Limit to C1–Cn or widen the cursors.";

pub fn applies(sid: &str, _cx: &StatsCtx) -> Option<bool> {
    match sid {
        // Python mounts every timing section (and the explorer) unconditionally.
        "exec" | "block" | "dispatch" | "irq_latency" | "inter" | "activation" | "ready_gap"
        | "distrib" => Some(true),
        _ => None,
    }
}

pub fn build(sid: &str, cx: &StatsCtx, _dark: bool) -> Option<Vec<Block>> {
    Some(match sid {
        "exec" => exec(cx),
        "block" => block(cx),
        "dispatch" => dispatch(cx),
        "irq_latency" => irq_latency(cx),
        "inter" => inter(cx),
        "activation" => activation(cx),
        "ready_gap" => ready_gap(cx),
        "distrib" => distrib(cx),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// `_build_stats_table(include_variability=True)`
// ---------------------------------------------------------------------------

/// A clickable statistic column of the variability table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Min,
    Max,
    P50,
    P95,
    P99,
}

impl Pick {
    fn p(self) -> f64 {
        match self {
            Pick::P50 => 0.50,
            Pick::P95 => 0.95,
            _ => 0.99,
        }
    }

    /// As the annotation of a click calls it.
    fn name(self) -> &'static str {
        match self {
            Pick::Min => "min",
            Pick::Max => "max",
            Pick::P50 => "p50",
            Pick::P95 => "p95",
            Pick::P99 => "p99",
        }
    }
}

/// One variability-table row: summary strings and raw native-unit values
/// in `_summarize_samples` order (min, avg, max, jitter, σ, p50, p95, p99).
struct VarRow<'a> {
    mk: &'a str,
    name: &'a str,
    count: usize,
    cpu: Option<f64>,
    text: [String; 8],
    vals: [i64; 8],
}

impl<'a> VarRow<'a> {
    fn new(
        mk: &'a str,
        name: &'a str,
        count: usize,
        cpu: Option<f64>,
        text: [String; 8],
        st: &tm::SampleStats,
    ) -> Self {
        Self {
            mk,
            name,
            count,
            cpu,
            text,
            vals: [
                st.min, st.avg, st.max, st.jitter, st.stddev, st.p50, st.p95, st.p99,
            ],
        }
    }
}

struct VarSpec<'a> {
    /// Section id (= resizer key).
    sid: &'a str,
    count_header: &'a str,
    include_cpu: bool,
    /// `_open_plot(trace, mk, plot_kind)` for the row click.
    plot_kind: &'a str,
    empty: String,
}

/// Resolves a Min / Max / percentile click to an action (`None` = no-op).
type JumpFn<'a> = &'a dyn Fn(&str, Pick) -> Option<StatsAction>;

fn var_table(spec: &VarSpec, rows: &[VarRow], jump: Option<JumpFn>) -> Vec<Block> {
    if rows.is_empty() {
        return vec![note(spec.empty.clone())];
    }
    let mut headers = vec!["Task", spec.count_header];
    if spec.include_cpu {
        headers.push("CPU%");
    }
    headers.extend(["Min", "Avg", "Max", "Jitter", "σ", "p50", "p95", "p99"]);
    let mut tb = STable::new(spec.sid, &headers);
    tb.header_tips = headers
        .iter()
        .map(|h| match *h {
            "Jitter" => "Observed range: maximum minus minimum sample duration",
            "σ" => "Population standard deviation of sample durations in scope",
            "p50" | "p95" | "p99" => PERCENTILE_METHOD_NOTE,
            _ => "",
        })
        .map(String::from)
        .collect();
    let tip_kind = if spec.include_cpu {
        "slice"
    } else {
        match spec.sid {
            "block" => "gap",
            "inter" => "inter-arrival",
            _ => "sample",
        }
    };
    for r in rows {
        let plot = StatsAction::Plot {
            kind: spec.plot_kind.into(),
            key: r.mk.into(),
        };
        let row_tip = format!("{ROW_TIP} for {}", r.name);
        let mut cells = vec![
            TCell::text(r.name).tip(&row_tip).on_click(plot.clone()),
            TCell::num(r.count.to_string(), r.count as f64)
                .tip(&row_tip)
                .on_click(plot.clone()),
        ];
        if let Some(c) = r.cpu {
            cells.push(
                TCell::num(format!("{c:.1}%"), c)
                    .tip(&row_tip)
                    .on_click(plot.clone()),
            );
        }
        for (i, (txt, v)) in r.text.iter().zip(r.vals).enumerate() {
            let pick = match i {
                0 => Some(Pick::Min),
                2 => Some(Pick::Max),
                5 => Some(Pick::P50),
                6 => Some(Pick::P95),
                7 => Some(Pick::P99),
                _ => None,
            };
            let cell = match (pick, jump) {
                (Some(p), Some(j)) => {
                    let (text, tip) = if p == Pick::Min {
                        (
                            txt.clone(),
                            format!("Click to jump to shortest {tip_kind} for {}", r.name),
                        )
                    } else {
                        (
                            format!("{txt} {EVIDENCE_GLYPH}"),
                            EVIDENCE_TOOLTIP.to_string(),
                        )
                    };
                    let c = TCell::num(text, v as f64).color(LINK).tip(tip);
                    match j(r.mk, p) {
                        Some(a) => c.on_click(a),
                        None => c,
                    }
                }
                _ => TCell::num(txt.clone(), v as f64)
                    .tip(&row_tip)
                    .on_click(plot.clone()),
            };
            cells.push(cell);
        }
        tb.push(cells, None);
    }
    let mut out = vec![Block::Table(tb)];
    let pn = percentile_sample_note(rows.iter().map(|r| r.count));
    if !pn.is_empty() {
        out.push(note(pn));
    }
    out
}

/// `parser._percentile_sample_note(counts)`: caption for rows whose
/// p95/p99 collapse to the max, or `""`.
fn percentile_sample_note(counts: impl Iterator<Item = usize>) -> String {
    let (mut lt20, mut lt100) = (0i64, 0i64);
    for n in counts {
        if 0 < n && n < 20 {
            lt20 += 1;
        } else if (20..100).contains(&n) {
            lt100 += 1;
        }
    }
    let mut bits = vec![];
    if lt20 > 0 {
        bits.push(format!(
            "{} row(s) with fewer than 20 samples: p95 and p99 are the max",
            btf_core::stats::common::commas(lt20)
        ));
    }
    if lt100 > 0 {
        bits.push(format!(
            "{} row(s) with 20–99 samples: p99 is the max",
            btf_core::stats::common::commas(lt100)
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

fn segs_of<'a>(cx: &StatsCtx<'a>, mk: &str) -> &'a [TaskSegment] {
    cx.t.seg_map_by_merge_key
        .get(mk)
        .map(|v| v.as_slice())
        .unwrap_or(&[])
}

/// `plot_point_clicked(seg, seg.start, note)` → `_scroll_to_segment(seg)`.
fn seg_jump(seg: &TaskSegment, note: String) -> StatsAction {
    StatsAction::Point {
        payload: btf_core::plot::seg_payload(seg),
        ns: seg.start,
        note,
    }
}

fn push_res_note(out: &mut Vec<Block>, res: String) {
    if !res.is_empty() {
        out.push(note(res));
    }
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

fn exec(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::exec_rows(cx);
    let vr: Vec<VarRow> = rows
        .iter()
        .map(|r| {
            VarRow::new(
                &r.mk,
                &r.name,
                r.runs,
                Some(r.cpu_pct),
                r.stats.panel_strings(cx.ts()),
                &r.stats,
            )
        })
        .collect();
    let spec = VarSpec {
        sid: "exec",
        count_header: "Runs",
        include_cpu: true,
        plot_kind: "exec",
        empty: if cx.scoped() {
            format!("No slices fully inside cursor range {SCOPED_HINT}")
        } else {
            "No user-task slices found".into()
        },
    };
    let jump = |mk: &str, p: Pick| -> Option<StatsAction> {
        let segs = segs_of(cx, mk);
        let (lo, hi, t) = (cx.lo, cx.hi, Some(cx.t));
        let seg = match p {
            Pick::Min => tm::find_bcet_segment(segs, lo, hi, t),
            Pick::Max => tm::find_wcet_segment(segs, lo, hi, t),
            _ => tm::find_percentile_exec_segment(segs, p.p(), lo, hi, t),
        };
        seg.map(|s| seg_jump(s, tm::segment_note(cx.t, mk, "exec", s, p.name())))
    };
    let mut out = var_table(&spec, &vr, Some(&jump));
    push_res_note(
        &mut out,
        tm::timing_resolution_note(cx, tm::TimingKind::Exec),
    );
    out
}

fn block(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::block_rows(cx);
    let vr: Vec<VarRow> = rows
        .iter()
        .map(|r| {
            VarRow::new(
                &r.mk,
                &r.name,
                r.gaps,
                None,
                r.stats.panel_strings(cx.ts()),
                &r.stats,
            )
        })
        .collect();
    let spec = VarSpec {
        sid: "block",
        count_header: "Gaps",
        include_cpu: false,
        plot_kind: "block",
        empty: if cx.scoped() {
            "No off-CPU gaps fully inside cursor range".into()
        } else {
            "Need at least 2 activations per task".into()
        },
    };
    let jump = |mk: &str, p: Pick| -> Option<StatsAction> {
        let segs = segs_of(cx, mk);
        let seg = match p {
            Pick::Min => tm::find_extreme_blocking_segment(segs, cx.lo, cx.hi, false),
            Pick::Max => tm::find_extreme_blocking_segment(segs, cx.lo, cx.hi, true),
            _ => tm::find_percentile_blocking_segment(segs, p.p(), cx.lo, cx.hi),
        };
        seg.map(|s| seg_jump(s, tm::segment_note(cx.t, mk, "block", s, p.name())))
    };
    let mut out = var_table(&spec, &vr, Some(&jump));
    push_res_note(
        &mut out,
        tm::timing_resolution_note(cx, tm::TimingKind::Block),
    );
    out
}

fn dispatch(cx: &StatsCtx) -> Vec<Block> {
    let by_mk = tm::dispatch_latency_by_mk(cx.t, cx.lo, cx.hi);
    let rows = tm::dispatch_rows_from(cx.t, &by_mk);
    let vr: Vec<VarRow> = rows
        .iter()
        .map(|r| {
            VarRow::new(
                &r.mk,
                &r.name,
                r.activations,
                None,
                r.stats.panel_strings(cx.ts()),
                &r.stats,
            )
        })
        .collect();
    let spec = VarSpec {
        sid: "dispatch",
        count_header: "Activations",
        include_cpu: false,
        plot_kind: "dispatch",
        empty: if cx.scoped() {
            "No dispatch samples in cursor range (needs STI resume Name[id] or task create → first run)".into()
        } else {
            "No dispatch samples — needs STI task resume Name[id] (vTaskResume) or create→first-run pairs".into()
        },
    };
    // `_on_dispatch_extreme_click`, `_on_percentile_click(kind="dispatch")`:
    // to the switch-in of the first sample with that latency.
    let jump = |mk: &str, p: Pick| -> Option<StatsAction> {
        let d = by_mk.get(mk)?;
        let (latency, seg) = match p {
            Pick::Min => (d.min_ns?, d.min_seg.as_ref()?),
            Pick::Max => (d.max_ns?, d.max_seg.as_ref()?),
            _ => d.at_percentile(p.p())?,
        };
        Some(seg_jump(seg, tm::dispatch_note(cx.t, mk, latency, p.name())))
    };
    let mut out = var_table(&spec, &vr, Some(&jump));
    push_res_note(&mut out, tm::dispatch_source_note(cx.t, &by_mk));
    out
}

fn inter(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::inter_rows(cx);
    let vr: Vec<VarRow> = rows
        .iter()
        .map(|r| {
            VarRow::new(
                &r.mk,
                &r.name,
                r.runs,
                None,
                r.stats.panel_strings(cx.ts()),
                &r.stats,
            )
        })
        .collect();
    let spec = VarSpec {
        sid: "inter",
        count_header: "Runs",
        include_cpu: false,
        plot_kind: "inter",
        empty: "Need at least 2 activations per task".into(),
    };
    let jump = |mk: &str, p: Pick| -> Option<StatsAction> {
        let segs = segs_of(cx, mk);
        let seg = match p {
            Pick::Min => tm::find_extreme_inter_arrival_segment(segs, cx.lo, cx.hi, false),
            Pick::Max => tm::find_extreme_inter_arrival_segment(segs, cx.lo, cx.hi, true),
            _ => tm::find_percentile_inter_arrival_segment(segs, p.p(), cx.lo, cx.hi),
        };
        seg.map(|s| seg_jump(s, tm::segment_note(cx.t, mk, "inter", s, p.name())))
    };
    var_table(&spec, &vr, Some(&jump))
}

fn activation(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::activation_rows(cx);
    let vr: Vec<VarRow> = rows
        .iter()
        .map(|r| VarRow {
            mk: &r.mk,
            name: &r.name,
            count: r.n,
            cpu: None,
            text: r.strings(cx.ts()),
            vals: [r.min, r.avg, r.max, r.jitter, r.sigma, r.p50, r.p95, r.p99],
        })
        .collect();
    let spec = VarSpec {
        sid: "activation",
        count_header: "Activations",
        include_cpu: false,
        plot_kind: "activation",
        empty: "Need at least 3 activations per periodic task".into(),
    };
    // Only on_row_click is wired: no link columns.
    var_table(&spec, &vr, None)
}

fn irq_latency(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::irq_latency_rows(cx);
    let rejected =
        tm::format_irq_latency_rejected(tm::irq_latency_rejected_count(cx.t, cx.lo, cx.hi));
    let warn = hex(0xD97706);
    let mut out = vec![];
    if rows.is_empty() {
        out.push(note(if cx.scoped() {
            "No interrupt_latency STI samples in cursor range"
        } else {
            "No interrupt_latency STI samples in this trace"
        }));
        if !rejected.is_empty() {
            out.push(Block::Colored(rejected, warn));
        }
        return out;
    }
    let mut tb = STable::new(
        "irq_latency",
        &[
            "Core", "IRQ", "Count", "Min", "Avg", "p50", "p95", "p99", "Max", "Jitter",
        ],
    );
    let ns = |v: f64| TCell::num(tm::format_irq_latency_ns(v), v);
    for r in &rows {
        tb.push(
            vec![
                TCell::text(&r.core).tip(format!(
                    "Click to open the interrupt-latency histogram for {} IRQ {}. Click a plot point to jump to that sample marker.",
                    r.core, r.irq
                )),
                TCell::num(r.irq.to_string(), r.irq as f64),
                count(r.count),
                ns(r.min_ns),
                ns(r.avg_ns),
                ns(r.p50_ns),
                ns(r.p95_ns),
                ns(r.p99_ns),
                ns(r.max_ns),
                ns(r.jitter_ns),
            ],
            // `irq_latency_plot_key(core, irq)`
            Some(StatsAction::Plot { kind: "irq_latency".into(), key: format!("{}|{}", r.core, r.irq) }),
        );
    }
    out.push(Block::Table(tb));
    out.push(note(
        "Duration is ticks × 1e9 / Hz from the STI note. Jitter is Max − Min. Scope uses the trace-write marker time. Click a row to open the histogram.",
    ));
    if !rejected.is_empty() {
        out.push(Block::Colored(rejected, warn));
    }
    out
}

/// `_build_click_rows_table(...)`: Qt default (left) alignment, only the
/// task cell is link-coloured / has the tooltip; a click opens the plot.
fn ready_gap(cx: &StatsCtx) -> Vec<Block> {
    let rows = tm::ready_gap_rows(cx);
    if rows.is_empty() {
        return vec![note(if cx.scoped() {
            format!("No ready-gaps in this scope {SCOPED_HINT}")
        } else {
            "No ready-gaps in this scope".into()
        })];
    }
    let mut tb = STable::new(
        "ready_gap",
        &[
            "Task",
            "Gaps",
            "Longest",
            "Total",
            "Avg",
            "p95",
            "% preempt",
        ],
    );
    let t = |v: i64| time_cell(cx, v).left();
    for r in &rows {
        tb.push(
            vec![
                TCell::text(&r.name)
                    .color(LINK)
                    .tip("Click to view ready-gap distribution chart"),
                count(r.n).left(),
                t(r.longest),
                t(r.total),
                t(r.avg),
                t(r.p95),
                TCell::num(format!("{:.0}%", r.preempt_pct), r.preempt_pct).left(),
            ],
            (!r.mk.is_empty()).then(|| StatsAction::Plot {
                kind: "ready_gap".into(),
                key: r.mk.clone(),
            }),
        );
    }
    vec![Block::Table(tb)]
}

// ---------------------------------------------------------------------------
// Distribution Explorer
// ---------------------------------------------------------------------------

/// `ux_explore.DISTRIBUTION_KINDS` with the panel's combo labels.
const DISTRIBUTION_KINDS: [(&str, &str); 7] = [
    ("exec", "Execution"),
    ("block", "Blocking"),
    ("inter", "Inter-arrival"),
    ("response", "Response"),
    ("dispatch", "Dispatch"),
    ("wakeup", "Wake (stand-in)"),
    ("preempt", "Preemption"),
];

/// `ux_explore.distribution_metric_samples(events, kind, mk, dispatch_by_mk)`
/// for every task at once: one `mk → samples` map per `DISTRIBUTION_KINDS`
/// entry, samples in Python's order.
fn distrib_sample_maps(
    cx: &StatsCtx,
    disp: &IndexMap<String, Vec<i64>>,
) -> Vec<HashMap<String, Vec<i64>>> {
    let evs = cx.ux_events();
    let or_task = |m: &str, t: &str| -> String {
        if m.is_empty() {
            t.to_string()
        } else {
            m.to_string()
        }
    };
    let resp = triage::analyze_response_times(evs);
    DISTRIBUTION_KINDS
        .iter()
        .map(|(kind, _)| {
            let mut m: HashMap<String, Vec<i64>> = HashMap::new();
            match *kind {
                "dispatch" => {
                    for (mk, v) in disp {
                        m.insert(mk.clone(), v.iter().copied().filter(|&x| x > 0).collect());
                    }
                }
                "response" | "wakeup" => {
                    for e in &resp.events {
                        let d = if *kind == "wakeup" {
                            e.wait_ns.unwrap_or(0)
                        } else {
                            e.duration
                        };
                        if d > 0 {
                            m.entry(or_task(&e.mk, &e.task)).or_default().push(d);
                        }
                    }
                }
                "preempt" => {
                    let mut of: HashMap<&str, Vec<i64>> = HashMap::new();
                    for p in syncs::PreemptionPairs::new(evs).iter().filter(|p| p.duration > 0) {
                        of.entry(p.victim_mk).or_default().push(p.duration);
                    }
                    m.extend(of.into_iter().map(|(mk, v)| (mk.to_string(), v)));
                }
                _ => {
                    for e in evs.iter().filter(|e| e.kind == *kind && e.duration > 0) {
                        m.entry(or_task(&e.mk, &e.task))
                            .or_default()
                            .push(e.duration);
                    }
                }
            }
            m
        })
        .collect()
}

/// `_populate_distrib`: Metric / Task pickers, summary line, histogram scale
/// and the inline `_HistogramWidget` (rendered by the panel from this model).
fn distrib(cx: &StatsCtx) -> Vec<Block> {
    let disp = tm::dispatch_sample_map(cx.t, cx.lo, cx.hi);
    let mut seen = HashSet::new();
    let mut names: Vec<(String, String)> = vec![];
    for r in triage::unified_jitter(cx.ux_events(), &disp, &cx.t.task_repr) {
        if !r.mk.is_empty() && seen.insert(r.mk.clone()) {
            let lab = if r.task.is_empty() {
                r.mk.clone()
            } else {
                r.task.clone()
            };
            names.push((lab, r.mk));
        }
    }
    let samples = distrib_sample_maps(cx, &disp);
    vec![Block::Distrib(std::sync::Arc::new(
        crate::stats_panel::DistribModel::new(
            DISTRIBUTION_KINDS.to_vec(),
            names,
            samples,
            cx.ts().to_string(),
        ),
    ))]
}
