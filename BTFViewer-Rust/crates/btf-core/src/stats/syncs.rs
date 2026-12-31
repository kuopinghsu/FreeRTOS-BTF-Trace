//! Statistics sections: preemption, preempt_matrix, priority, sync (+ lock
//! bounce / pairing issues), wait_owner, mutex_block, queue, sync_level,
//! intervals, tags.
//!
//! Ports of `parser._preemption_chain_rows` / `_iter_preemption_events`,
//! `_priority_stats_rows` / `_priority_inversion_time`,
//! `_sync_object_stats_rows`, `_sync_level_rows`, `_interval_stats_rows`,
//! `_tag_stats_rows` and of `ux_explore.PreemptionPairs`,
//! `preemptor_ranking`, `preemption_matrix`, `harvest_mutex_holds`,
//! `pair_mutex_waits`, `waiter_owner_matrix`, `mutex_blocking_table`, plus the
//! matching blocks of `_StatsPanel.write_statistics_csv_report`.
//!
//! Every `*_rows` function returns typed rows carrying the raw values the
//! Statistics panel needs (ns values, merge keys, object keys, jump times) in
//! the exact order Python produces; the `csv_*` functions only format them.

use crate::names::NumOrd;
use super::common::{ft, nearest_rank_index, py_round, seg_fully_in_range, us};
use super::csv::{Cell, Csv};
use super::ux::UxEvent;
use super::StatsCtx;
use crate::model::{BtfTrace, SyncIssue, TaskSegment};
use crate::names::{
    is_idle_task_name, parse_task_name, task_display_name, task_merge_key,
};
use crate::parser::parse_sync_object_note;
use crate::plot::misc;
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// Small Python-semantics helpers
// ---------------------------------------------------------------------------

/// Python `sum(floats)` (CPython >= 3.12: Neumaier-compensated float sum,
/// start value int 0).
fn py_float_sum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let mut iter = it.into_iter();
    let Some(first) = iter.next() else { return 0.0 };
    let mut f = 0.0 + first;
    let mut c = 0.0f64;
    for x in iter {
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}

/// Python `f"{v:g}"` (6 significant digits, trailing zeros stripped).
fn py_g(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let e = format!("{v:.5e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        strip(&format!("{:.*}", (5 - exp) as usize, v))
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", strip(mant), sign, exp.abs())
    }
}

/// Python `f"{n:,}"`.
fn commas(n: i64) -> String {
    super::common::commas(n)
}

/// `_format_time(v, ts)` for an integer ns value.
fn fti(v: i64, ts: &str) -> String {
    ft(v as f64, ts)
}

/// Python `round(x, 1)` (correctly rounded, half-to-even on the exact value).
fn py_round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}

fn bisect_right(v: &[i64], x: i64) -> usize {
    v.partition_point(|e| *e <= x)
}

fn bisect_left(v: &[i64], x: i64) -> usize {
    v.partition_point(|e| *e < x)
}

/// Merge-key cache keyed by the raw task string (`mk_cache` in Python).
#[derive(Default)]
struct MkCache<'a>(HashMap<&'a str, String>);

impl<'a> MkCache<'a> {
    fn get(&mut self, raw: &'a str) -> &str {
        self.0.entry(raw).or_insert_with(|| task_merge_key(raw))
    }
}

/// `"Name" or mk` like Python's `x or y` on strings.
fn or_str<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() {
        b
    } else {
        a
    }
}

// ---------------------------------------------------------------------------
// Preemption Chain Analysis
// ---------------------------------------------------------------------------

/// `PREEMPTION_CHAIN_MAX_ROWS`
pub const PREEMPTION_CHAIN_MAX_ROWS: usize = 2000;

/// One raw preemption event (`_iter_preemption_events` tuple).
#[derive(Clone, Copy, Debug)]
pub struct PreemptionEvent<'a> {
    pub victim_mk: &'a str,
    /// Preemptor display name (`_task_display_name`).
    pub preemptor: &'a str,
    /// Overlap start (plot x / jump time).
    pub time_ns: i64,
    pub duration_ns: i64,
    /// The preemptor's core segment.
    pub preemptor_seg: &'a TaskSegment,
}

/// `_iter_preemption_events(trace, lo, hi)`: hands the events to `f` one at a
/// time. Nearly every slice lies in a gap of every other task, so a long trace
/// with many tasks has millions of them.
pub fn for_each_preemption_event(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
    mut f: impl FnMut(PreemptionEvent),
) {
    let mut starts_cache: HashMap<&str, Vec<i64>> = HashMap::new();
    // Raw task name -> merge key and display name (none for an idle task).
    let mut preemptors: HashMap<&str, (String, Option<String>)> = HashMap::new();
    for (mk, segs) in &t.seg_map_by_merge_key {
        if segs.len() < 2 {
            continue;
        }
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        let tname = parse_task_name(raw).2;
        if is_idle_task_name(&tname) || tname == "TICK" {
            continue;
        }
        let mut ordered: Vec<&TaskSegment> = segs.iter().collect();
        ordered.sort_by_key(|s| s.start);
        for i in 1..ordered.len() {
            let (prev, nxt) = (ordered[i - 1], ordered[i]);
            let gap_start = prev.end;
            let gap_end = nxt.start;
            if gap_end <= gap_start {
                continue;
            }
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if !(seg_fully_in_range(prev, lo, hi) && seg_fully_in_range(nxt, lo, hi)) {
                    continue;
                }
            }
            let core: &str = &prev.core;
            let Some((core_key, core_list)) = t.core_segs.get_key_value(core) else {
                continue;
            };
            if core_list.is_empty() {
                continue;
            }
            let starts: &Vec<i64> =
                starts_cache.entry(core_key.as_str()).or_insert_with(|| {
                    match t.core_seg_starts.get(core) {
                        Some(s) if s.len() == core_list.len() => s.clone(),
                        _ => core_list.iter().map(|s| s.start).collect(),
                    }
                });
            let i_start = bisect_right(starts, gap_start).saturating_sub(1);
            for cs in &core_list[i_start..] {
                if cs.start >= gap_end {
                    break;
                }
                if cs.end <= gap_start {
                    continue;
                }
                let (pre_mk, pre_name) = preemptors.entry(&cs.task).or_insert_with(|| {
                    let pre_mk = task_merge_key(&cs.task);
                    let pre_raw = t.task_repr.get(&pre_mk).map_or(&*cs.task, |s| s.as_str());
                    let idle = is_idle_task_name(&parse_task_name(pre_raw).2);
                    let name = (!idle).then(|| task_display_name(pre_raw));
                    (pre_mk, name)
                });
                if pre_mk == mk {
                    continue;
                }
                let Some(preemptor) = pre_name else {
                    continue;
                };
                let ov_lo = cs.start.max(gap_start);
                let ov_hi = cs.end.min(gap_end);
                let overlap = ov_hi - ov_lo;
                if overlap <= 0 {
                    continue;
                }
                f(PreemptionEvent {
                    victim_mk: mk,
                    preemptor,
                    time_ns: ov_lo,
                    duration_ns: overlap,
                    preemptor_seg: cs,
                });
            }
        }
    }
}

/// One Preemption Chain row (victim × preemptor).
#[derive(Clone, Debug)]
pub struct PreemptionChainRow {
    pub victim_mk: String,
    pub victim: String,
    pub preemptor: String,
    pub count: usize,
    pub total_ns: i64,
    pub avg_ns: i64,
    pub max_ns: i64,
    /// `_format_time` of the three values above.
    pub total: String,
    pub avg: String,
    pub max: String,
}

/// `_preemption_chain_rows` → (rows, truncated).
#[derive(Clone, Debug, Default)]
pub struct PreemptionChain {
    pub rows: Vec<PreemptionChainRow>,
    /// More than `PREEMPTION_CHAIN_MAX_ROWS` pairs existed.
    pub truncated: bool,
}

/// `_preemption_chain_rows(trace, lo, hi)`: sorted by total preemption time
/// desc, then victim / preemptor (case-insensitive); capped at 2000 rows.
pub fn preemption_rows(cx: &StatsCtx) -> PreemptionChain {
    let t = cx.t;
    let ts = cx.ts();
    // Victim -> preemptor -> (count, total, longest).
    let mut data: IndexMap<String, IndexMap<String, (usize, i64, i64)>> = IndexMap::new();
    for_each_preemption_event(t, cx.lo, cx.hi, |ev| {
        if !data.contains_key(ev.victim_mk) {
            data.insert(ev.victim_mk.to_string(), IndexMap::new());
        }
        let pres = &mut data[ev.victim_mk];
        if !pres.contains_key(ev.preemptor) {
            pres.insert(ev.preemptor.to_string(), (0, 0, 0));
        }
        let rec = &mut pres[ev.preemptor];
        *rec = (rec.0 + 1, rec.1 + ev.duration_ns, rec.2.max(ev.duration_ns));
    });
    let mut rows: Vec<(PreemptionChainRow, String, String)> = Vec::new();
    for (mk, pres) in &data {
        let raw = t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
        let victim = task_display_name(raw);
        for (pre, &(count, total, mx)) in pres {
            let avg = py_round(total as f64 / count as f64);
            rows.push((
                PreemptionChainRow {
                    victim_mk: mk.clone(),
                    victim: victim.clone(),
                    preemptor: pre.clone(),
                    count,
                    total_ns: total,
                    avg_ns: avg,
                    max_ns: mx,
                    total: fti(total, ts),
                    avg: fti(avg, ts),
                    max: fti(mx, ts),
                },
                victim.to_lowercase(),
                pre.to_lowercase(),
            ));
        }
    }
    rows.sort_by(|a, b| {
        b.0.total_ns
            .cmp(&a.0.total_ns)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let truncated = rows.len() > PREEMPTION_CHAIN_MAX_ROWS;
    rows.truncate(PREEMPTION_CHAIN_MAX_ROWS);
    PreemptionChain {
        rows: rows.into_iter().map(|r| r.0).collect(),
        truncated,
    }
}

pub fn csv_preemption(cx: &StatsCtx, w: &mut Csv) {
    let pc = preemption_rows(cx);
    w.blank();
    w.title(format!("Preemption Chain Analysis{}", cx.scope_suffix));
    w.row(["Victim", "Preemptor", "Count", "Total", "Avg", "Max"]);
    if pc.rows.is_empty() {
        w.row(["No preemption events found", "", "", "", "", ""]);
        return;
    }
    for r in &pc.rows {
        crate::csv_row!(w; &r.victim, &r.preemptor, r.count, us(&r.total), us(&r.avg), us(&r.max));
    }
}

// ---------------------------------------------------------------------------
// Preemption Matrix (ux_explore)
// ---------------------------------------------------------------------------

/// One victim-block × overlapping-exec pair (`PreemptionPairs` dict).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreemptPair<'a> {
    pub victim: &'a str,
    pub victim_mk: &'a str,
    pub preemptor: &'a str,
    pub preemptor_mk: &'a str,
    pub core: &'a str,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
    pub jump_ns: i64,
}

/// Exec slices of a core, start-sorted, and their starts.
type CoreExecs<'a> = (Vec<&'a UxEvent>, Vec<i64>);

/// `ux_explore.PreemptionPairs(events)`: makes the pairs anew each time it is
/// read and keeps none. Nearly every slice lies in a gap of every other task,
/// so there can be millions.
pub struct PreemptionPairs<'a> {
    by_core: IndexMap<&'a str, CoreExecs<'a>>,
    blocks: Vec<&'a UxEvent>,
    by_victim: HashMap<&'a str, Vec<&'a UxEvent>>,
}

impl<'a> PreemptionPairs<'a> {
    pub fn new(events: &'a [UxEvent]) -> Self {
        // _index_execs: same-core exec slices, start-sorted (stable).
        let mut execs: IndexMap<&str, Vec<&UxEvent>> = IndexMap::new();
        for ev in events {
            if ev.kind == "exec" && !ev.core.is_empty() {
                execs.entry(ev.core.as_str()).or_default().push(ev);
            }
        }
        let by_core = execs
            .into_iter()
            .map(|(c, mut rows)| {
                rows.sort_by_key(|e| e.start);
                let starts = rows.iter().map(|e| e.start).collect();
                (c, (rows, starts))
            })
            .collect();
        let blocks: Vec<&UxEvent> = events.iter().filter(|e| e.kind == "block").collect();
        let mut by_victim: HashMap<&str, Vec<&UxEvent>> = HashMap::new();
        for &block in &blocks {
            by_victim.entry(block.mk.as_str()).or_default().push(block);
        }
        PreemptionPairs { by_core, blocks, by_victim }
    }

    pub fn iter(&self) -> impl Iterator<Item = PreemptPair<'a>> + '_ {
        self.scan(&self.blocks)
    }

    /// The pairs of one victim, in the order of `iter`.
    pub fn for_victim(&self, victim_mk: &str) -> impl Iterator<Item = PreemptPair<'a>> + '_ {
        self.scan(self.by_victim.get(victim_mk).map_or(&[], |b| b.as_slice()))
    }

    fn scan<'s>(&'s self, blocks: &'s [&'a UxEvent]) -> impl Iterator<Item = PreemptPair<'a>> + 's {
        blocks.iter().flat_map(move |block| self.of_block(block))
    }

    fn of_block<'s>(&'s self, block: &'a UxEvent) -> impl Iterator<Item = PreemptPair<'a>> + 's {
        let blo = block.start;
        let bhi = if block.stop != 0 { block.stop } else { blo };
        // The core the victim left, or any core if that is unknown.
        let core = or_str(&block.prev_core, &block.core);
        let own = if core.is_empty() { None } else { self.by_core.get(core) };
        let others = self.by_core.values().filter(move |_| core.is_empty());
        let pools = own.into_iter().chain(others).filter(move |_| bhi > blo);
        pools.flat_map(move |(rows, starts)| {
            // _iter_overlapping(rows, starts, blo, bhi)
            let first = bisect_right(starts, blo).saturating_sub(1);
            rows[first..].iter().take_while(move |other| other.start < bhi).filter_map(move |other| {
                let a = other.start;
                let b = if other.stop != 0 { other.stop } else { a };
                let overlap = b.min(bhi) - a.max(blo);
                (other.mk != block.mk && overlap > 0).then(|| PreemptPair {
                    victim: &block.task,
                    victim_mk: &block.mk,
                    preemptor: &other.task,
                    preemptor_mk: &other.mk,
                    core: or_str(core, &other.core),
                    start: a.max(blo),
                    stop: b.min(bhi),
                    duration: overlap,
                    jump_ns: a.max(blo),
                })
            })
        })
    }
}

/// Where a pair is: the click / jump target of a ranking row.
#[derive(Clone, Copy, Debug)]
pub struct PairSpan {
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
    pub jump_ns: i64,
}

/// Per-preemptor tally inside a victim's ranking row.
#[derive(Clone, Debug)]
pub struct PreemptorTally {
    pub task: String,
    pub mk: String,
    pub count: usize,
    pub total_ns: i64,
}

/// One `preemptor_ranking` row (a victim).
#[derive(Clone, Debug)]
pub struct PreemptorRank {
    /// Victim display name.
    pub task: String,
    pub mk: String,
    pub count: usize,
    pub total_ns: i64,
    pub max_ns: i64,
    /// Longest pair.
    pub worst: PairSpan,
    /// Top 4 preemptors by (count, total) desc.
    pub top: Vec<PreemptorTally>,
    /// `"A (3), B (2)"`
    pub top_label: String,
    /// `preemption_story(pairs, mk)`: `"Victim → B → C → resumed"`.
    pub story: String,
}

/// `ux_explore.preemption_story(pairs, victim_mk)`.
fn preemption_story(pairs: &PreemptionPairs, vmk: &str) -> String {
    let mut sel: Vec<PreemptPair> = pairs.for_victim(vmk).collect();
    sel.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then_with(|| b.duration.cmp(&a.duration))
    });
    let mut names: Vec<&str> = Vec::new();
    for p in &sel {
        let name = or_str(p.preemptor, p.preemptor_mk);
        if !name.is_empty() && names.last() != Some(&name) {
            names.push(name);
        }
        if names.len() >= 6 {
            break;
        }
    }
    let victim = or_str(sel.first().map_or("", |p| p.victim), vmk);
    if names.is_empty() {
        return if victim.is_empty() {
            String::new()
        } else {
            format!("{victim} → resumed")
        };
    }
    format!("{victim} → {} → resumed", names.join(" → "))
}

/// `ux_explore.preemptor_ranking(pairs, limit)`.
pub fn preemptor_ranking(pairs: &PreemptionPairs, limit: usize) -> Vec<PreemptorRank> {
    struct Rec<'a> {
        task: &'a str,
        count: usize,
        total_ns: i64,
        max_ns: i64,
        worst: PreemptPair<'a>,
        pres: IndexMap<&'a str, PreemptorTally>,
    }
    let mut by_v: IndexMap<&str, Rec> = IndexMap::new();
    for p in pairs.iter() {
        let (vmk, pmk) = (p.victim_mk, p.preemptor_mk);
        if vmk.is_empty() || pmk.is_empty() {
            continue;
        }
        let rec = by_v.entry(vmk).or_insert_with(|| Rec {
            task: p.victim,
            count: 0,
            total_ns: 0,
            max_ns: 0,
            worst: p,
            pres: IndexMap::new(),
        });
        rec.count += 1;
        rec.total_ns += p.duration;
        if p.duration > rec.max_ns {
            rec.max_ns = p.duration;
            rec.worst = p;
        }
        let pr = rec.pres.entry(pmk).or_insert_with(|| PreemptorTally {
            task: p.preemptor.to_string(),
            mk: pmk.to_string(),
            count: 0,
            total_ns: 0,
        });
        pr.count += 1;
        pr.total_ns += p.duration;
    }
    let mut rows: Vec<(&str, Rec)> = by_v.into_iter().collect();
    rows.sort_by(|a, b| {
        b.1.total_ns
            .cmp(&a.1.total_ns)
            .then_with(|| a.1.task.cmp(b.1.task))
    });
    rows.truncate(limit.clamp(1, 40));
    rows.into_iter()
        .map(|(mk, rec)| {
            let mut tops: Vec<&PreemptorTally> = rec.pres.values().collect();
            tops.sort_by(|a, b| {
                b.count
                    .cmp(&a.count)
                    .then_with(|| b.total_ns.cmp(&a.total_ns))
            });
            tops.truncate(4);
            let top_label = tops
                .iter()
                .map(|t| format!("{} ({})", t.task, t.count))
                .collect::<Vec<_>>()
                .join(", ");
            let PreemptPair { start, stop, duration, jump_ns, .. } = rec.worst;
            PreemptorRank {
                story: preemption_story(pairs, mk),
                task: rec.task.to_string(),
                mk: mk.to_string(),
                count: rec.count,
                total_ns: rec.total_ns,
                max_ns: rec.max_ns,
                worst: PairSpan { start, stop, duration, jump_ns },
                top: tops.into_iter().cloned().collect(),
                top_label,
            }
        })
        .collect()
}

/// A matrix axis entry (`{"mk", "task"}`).
#[derive(Clone, Debug)]
pub struct MatrixTask {
    pub mk: String,
    pub task: String,
}

impl MatrixTask {
    /// `t.get("task") or t.get("mk")`
    pub fn label(&self) -> &str {
        or_str(&self.task, &self.mk)
    }
}

/// One victim × preemptor cell.
#[derive(Clone, Debug)]
pub struct PreemptCell {
    pub count: usize,
    pub ns: i64,
    /// The longest overlap.
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    pub victim: String,
    pub preemptor: String,
}

/// `ux_explore.preemption_matrix` result; cells keyed `"victim_mk|preemptor_mk"`.
#[derive(Clone, Debug, Default)]
pub struct PreemptMatrix {
    pub tasks: Vec<MatrixTask>,
    pub cells: IndexMap<String, PreemptCell>,
}

/// `ux_explore.preemption_matrix(pairs, limit)`.
pub fn preemption_matrix(pairs: &PreemptionPairs, limit: usize) -> PreemptMatrix {
    struct Rec<'a> {
        count: usize,
        ns: i64,
        worst: PreemptPair<'a>,
    }
    let mut totals: IndexMap<(&str, &str), Rec> = IndexMap::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut invol: IndexMap<&str, i64> = IndexMap::new();
    for p in pairs.iter() {
        let (vk, pk) = (p.victim_mk, p.preemptor_mk);
        if vk.is_empty() || pk.is_empty() {
            continue;
        }
        let rec = totals.entry((vk, pk)).or_insert(Rec {
            count: 0,
            ns: 0,
            worst: p,
        });
        rec.count += 1;
        rec.ns += p.duration;
        if p.duration > rec.worst.duration {
            rec.worst = p;
        }
        names.insert(vk, or_str(p.victim, vk));
        names.insert(pk, or_str(p.preemptor, pk));
        *invol.entry(vk).or_insert(0) += p.duration;
        *invol.entry(pk).or_insert(0) += p.duration;
    }
    let lim = (if limit == 0 { 12 } else { limit }).clamp(2, 16);
    let name = |k: &str| -> String { names.get(k).copied().unwrap_or(k).to_string() };
    let mut tasks: Vec<(&str, i64)> = invol.into_iter().collect();
    tasks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| name(a.0).cmp(&name(b.0))));
    tasks.truncate(lim);
    let task_set: HashSet<&str> = tasks.iter().map(|t| t.0).collect();
    let mut cells = IndexMap::new();
    for ((vk, pk), rec) in &totals {
        if !task_set.contains(vk) || !task_set.contains(pk) {
            continue;
        }
        let w = rec.worst;
        let jump = if w.jump_ns != 0 { w.jump_ns } else { w.start };
        cells.insert(
            format!("{vk}|{pk}"),
            PreemptCell {
                count: rec.count,
                ns: rec.ns,
                start: w.start,
                stop: w.stop,
                jump_ns: jump,
                victim: name(vk),
                preemptor: name(pk),
            },
        );
    }
    PreemptMatrix {
        tasks: tasks
            .iter()
            .map(|(mk, _)| MatrixTask {
                mk: mk.to_string(),
                task: name(mk),
            })
            .collect(),
        cells,
    }
}

/// Everything the Preemption Matrix section shows.
#[derive(Clone, Debug, Default)]
pub struct PreemptMatrixData {
    /// `preemptor_ranking(pairs, 16)` (the CSV table).
    pub ranks: Vec<PreemptorRank>,
    /// `preemption_matrix(pairs, 12)` (panel heat-map).
    pub matrix: PreemptMatrix,
}

/// Preemption Matrix section data from the scope's harvested UX events.
pub fn preempt_matrix_rows(cx: &StatsCtx) -> PreemptMatrixData {
    let pairs = PreemptionPairs::new(cx.ux_events());
    PreemptMatrixData {
        ranks: preemptor_ranking(&pairs, 16),
        matrix: preemption_matrix(&pairs, 12),
    }
}

pub fn csv_preempt_matrix(cx: &StatsCtx, w: &mut Csv) {
    let ranks = preemptor_ranking(&PreemptionPairs::new(cx.ux_events()), 16);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Preemption Matrix{}", cx.scope_suffix));
    w.row(["Victim", "Count", "Total", "Max", "Top preemptors"]);
    if ranks.is_empty() {
        w.row(["No preemption overlaps in this scope", "", "", "", ""]);
        return;
    }
    for r in &ranks {
        crate::csv_row!(w; &r.task, r.count, us(&fti(r.total_ns, ts)), us(&fti(r.max_ns, ts)), &r.top_label);
    }
}

// ---------------------------------------------------------------------------
// Priority Inheritance
// ---------------------------------------------------------------------------

/// One `_priority_stats_rows` row (per boosted task).
#[derive(Clone, Debug)]
pub struct PriorityRow {
    pub mk: String,
    pub label: String,
    pub base_pri: i64,
    pub peak_pri: i64,
    /// Episodes overlapping the scope.
    pub boosts: usize,
    /// `_format_time(total_ns)`
    pub total: String,
    /// `_format_time(inv_worst_ns)` or `"—"`.
    pub inv_worst: String,
    /// `_format_time(inv_total_ns)` or `"—"`.
    pub inv_total: String,
    /// "Mutex inherit + L/M/H" / "Mutex inherit" / "L/M/H pattern" / "Boost only".
    pub pattern: String,
    /// Boosted time clipped to the scope.
    pub total_ns: i64,
    pub inv_worst_ns: i64,
    pub inv_total_ns: i64,
}

fn merge_intervals(mut iv: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    if iv.is_empty() {
        return iv;
    }
    iv.sort();
    let mut out: Vec<(i64, i64)> = vec![iv[0]];
    for &(a, b) in &iv[1..] {
        let last = out.last_mut().unwrap();
        if a <= last.1 {
            if b > last.1 {
                last.1 = b;
            }
        } else {
            out.push((a, b));
        }
    }
    out
}

fn intervals_overlap_measure(a: &[(i64, i64)], b: &[(i64, i64)]) -> i64 {
    let (mut i, mut j, mut total) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        let lo = a[i].0.max(b[j].0);
        let hi = a[i].1.min(b[j].1);
        if hi > lo {
            total += hi - lo;
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    total
}

/// `_priority_inversion_time(trace, ep, med_mks, mk_cache, lo, hi)`, where
/// `(lo, hi)` is the part of the episode that counts.
fn priority_inversion_time<'a>(
    t: &'a BtfTrace,
    ep: &crate::model::PriorityEpisode,
    (lo, hi): (i64, i64),
    med_mks: &HashSet<&str>,
    mk_cache: &mut MkCache<'a>,
    starts_cache: &mut HashMap<&'a str, Vec<i64>>,
) -> i64 {
    if med_mks.is_empty() || hi <= lo {
        return 0;
    }
    let mut med_iv = Vec::new();
    for (core, segs) in &t.core_segs {
        let starts = starts_cache
            .entry(core.as_str())
            .or_insert_with(|| segs.iter().map(|s| s.start).collect());
        let k = bisect_left(starts, lo).saturating_sub(1);
        for s in &segs[k.min(segs.len())..] {
            if s.start >= hi {
                break;
            }
            if s.end <= lo {
                continue;
            }
            if med_mks.contains(mk_cache.get(&s.task)) {
                med_iv.push((s.start.max(lo), s.end.min(hi)));
            }
        }
    }
    if med_iv.is_empty() {
        return 0;
    }
    let med_union = merge_intervals(med_iv);
    let hold_union = merge_intervals(
        t.seg_map_by_merge_key
            .get(&ep.mk)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter(|s| s.end.min(hi) > s.start.max(lo))
            .map(|s| (s.start.max(lo), s.end.min(hi)))
            .collect(),
    );
    let med_total: i64 = med_union.iter().map(|(a, b)| b - a).sum();
    med_total - intervals_overlap_measure(&med_union, &hold_union)
}

/// `_priority_stats_rows(trace, lo, hi)`: empty without priority
/// instrumentation; sorted by inversion total, boosted total desc, label.
pub fn priority_rows(cx: &StatsCtx) -> Vec<PriorityRow> {
    let t = cx.t;
    if !t.has_priority_instrumentation {
        return vec![];
    }
    let ts = cx.ts();
    let (lo, hi) = (cx.lo, cx.hi);
    let mut by_mk: IndexMap<&str, Vec<&crate::model::PriorityEpisode>> = IndexMap::new();
    for ep in &t.priority_episodes {
        let ok = match (lo, hi) {
            (Some(lo), Some(hi)) => ep.stop_ns > lo && ep.start_ns < hi,
            _ => true,
        };
        if ok {
            by_mk.entry(ep.mk.as_str()).or_default().push(ep);
        }
    }
    // {display name: mk} — later merge keys win on a name clash, like the
    // Python dict comprehension.
    let mut base_by_name: HashMap<String, &str> = HashMap::new();
    for m in t.task_base_priority.keys() {
        let raw = t.task_repr.get(m).map(|s| s.as_str()).unwrap_or(m);
        base_by_name.insert(task_display_name(raw), m.as_str());
    }
    let mut mk_cache = MkCache::default();
    let mut starts_cache: HashMap<&str, Vec<i64>> = HashMap::new();
    let mut rows = Vec::new();
    for (mk, eps) in &by_mk {
        let base_pri = t
            .task_base_priority
            .get(*mk)
            .copied()
            .unwrap_or(eps[0].base_pri);
        let peak_pri = eps.iter().map(|e| e.peak_pri).max().unwrap();
        let (mut total_ns, mut inv_worst, mut inv_total) = (0i64, 0i64, 0i64);
        let (mut inv_count, mut inherit_count, mut lmh_count) = (0, 0, 0);
        for ep in eps {
            let clip_lo = lo.unwrap_or(ep.start_ns).max(ep.start_ns);
            let clip_hi = hi.unwrap_or(ep.stop_ns).min(ep.stop_ns);
            if clip_hi > clip_lo {
                total_ns += clip_hi - clip_lo;
            }
            if ep.inversion_suspect {
                inv_count += 1;
            }
            if ep.inherited {
                inherit_count += 1;
            }
            if !ep.medium_tasks.is_empty() || ep.pattern.contains("L/M/H") {
                lmh_count += 1;
            }
            let med: HashSet<&str> = ep
                .medium_tasks
                .iter()
                .filter_map(|n| base_by_name.get(n).copied())
                .collect();
            let inv = priority_inversion_time(t, ep, (clip_lo, clip_hi), &med, &mut mk_cache, &mut starts_cache);
            if inv > 0 {
                inv_total += inv;
                inv_worst = inv_worst.max(inv);
            }
        }
        let pattern = if inherit_count > 0 {
            if lmh_count > 0 {
                "Mutex inherit + L/M/H"
            } else {
                "Mutex inherit"
            }
        } else if lmh_count > 0 || inv_count > 0 {
            "L/M/H pattern"
        } else {
            "Boost only"
        };
        rows.push(PriorityRow {
            mk: mk.to_string(),
            label: eps[0].task_label.clone(),
            base_pri,
            peak_pri,
            boosts: eps.len(),
            total: fti(total_ns, ts),
            inv_worst: if inv_worst != 0 {
                fti(inv_worst, ts)
            } else {
                "—".into()
            },
            inv_total: if inv_total != 0 {
                fti(inv_total, ts)
            } else {
                "—".into()
            },
            pattern: pattern.into(),
            total_ns,
            inv_worst_ns: inv_worst,
            inv_total_ns: inv_total,
        });
    }
    rows.sort_by(|a, b| {
        b.inv_total_ns
            .cmp(&a.inv_total_ns)
            .then_with(|| b.total_ns.cmp(&a.total_ns))
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

pub fn csv_priority(cx: &StatsCtx, w: &mut Csv) {
    let rows = priority_rows(cx);
    w.blank();
    w.title(format!("Priority Inheritance{}", cx.scope_suffix));
    w.row([
        "Task",
        "Base",
        "Peak",
        "Boosts",
        "Boosted",
        "Invert (worst)",
        "Invert (total)",
        "Pattern",
    ]);
    if !rows.is_empty() {
        for r in &rows {
            crate::csv_row!(w; &r.label, r.base_pri, r.peak_pri, r.boosts, us(&r.total), us(&r.inv_worst), us(&r.inv_total), &r.pattern);
        }
    } else if cx.t.has_priority_instrumentation {
        let mut v = vec![Cell::from("No priority boosts in scope")];
        v.extend((0..7).map(|_| Cell::from("")));
        w.row(v);
    }
}

// ---------------------------------------------------------------------------
// Mutex / Semaphore / Queue object table
// ---------------------------------------------------------------------------

/// `_SYNC_MIN_SAMPLE`
pub const SYNC_MIN_SAMPLE: usize = 20;
/// `_SYNC_HIGH_BOUNCE_PCT`
pub const SYNC_HIGH_BOUNCE_PCT: f64 = 25.0;
/// `_WF_PAIR_BOUNCE_PCT` (panel highlight threshold for the Bounce % cell).
pub const WF_PAIR_BOUNCE_PCT: f64 = 25.0;
/// `_QUEUE_PAIRING_NOTE` (caption under the panel's Queue table).
pub const QUEUE_PAIRING_NOTE: &str =
    "Send→recv spans pair each recv with the oldest open send (FIFO). The trace \
does not record overwrite, send-to-front or reset, so queues using those \
can pair the wrong send.";

const SYNC_SPAN_ORDER: [(&str, &str); 4] = [
    ("mutex_hold", "hold"),
    ("sem_take_give", "take→give"),
    ("sem_give_take", "give→take"),
    ("queue_send_recv", "send→recv"),
];

/// One `_sync_object_stats_rows` tuple (indices noted).
#[derive(Clone, Debug)]
pub struct SyncObjectRow {
    /// [0] object key (`kind:ptr`, `#gen` suffix for retired generations).
    pub key: String,
    /// [1] mutex / sem / queue
    pub kind: String,
    /// [2]
    pub ptr: String,
    /// [3] `_sync_object_label`
    pub label: String,
    /// [4] hold-time samples
    pub holds: usize,
    /// [5] issues in scope
    pub issues: usize,
    /// [6] `_format_time(avg_ns)` or `"—"`
    pub avg: String,
    /// [7] OK / Warning / Error
    pub status_label: &'static str,
    /// [8] ok / warning / error
    pub status: &'static str,
    /// [9] floor mean hold
    pub avg_ns: i64,
    /// [10] holds whose take / give cores differ
    pub bounces: usize,
    /// [11] `round(100 * bounces / holds, 1)`
    pub bounce_pct: f64,
    /// [12] / [13] formatted p95 / p99 hold or `"—"`
    pub p95: String,
    pub p99: String,
    /// [14] distinct waiters ("Overlap" column)
    pub waiters: usize,
    /// [15]
    pub max_nest: usize,
    /// [16] / [17]
    pub p95_ns: i64,
    pub p99_ns: i64,
    /// [18] cross-task mutex gives excluded from samples
    pub cross_task: usize,
    /// [19] spans crossing the cursor window
    pub boundary: usize,
    /// [20] `_sync_span_summary`, e.g. `give→take`
    pub span_summary: String,
    /// [21]
    pub post_create_gives: u32,
}

impl SyncObjectRow {
    /// `_sync_kind_display(row)`: `"mutex · hold"`.
    pub fn kind_display(&self) -> String {
        if self.span_summary.is_empty() {
            self.kind.clone()
        } else {
            format!("{} · {}", self.kind, self.span_summary)
        }
    }

    /// Bounce % cell text: `"12.3%"`, or `"—"` without holds.
    pub fn bounce_pct_text(&self) -> String {
        if self.holds > 0 {
            format!("{:.1}%", self.bounce_pct)
        } else {
            "—".into()
        }
    }
}

fn in_scope(time_ns: i64, lo: Option<i64>, hi: Option<i64>) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => lo <= time_ns && time_ns <= hi,
        _ => true,
    }
}

/// `_sync_object_stats_rows(trace, lo, hi, kind_filter)`.
pub fn sync_object_rows(cx: &StatsCtx, kind_filter: Option<&str>) -> Vec<SyncObjectRow> {
    let t = cx.t;
    if !t.has_sync_object_instrumentation {
        return vec![];
    }
    let ts = cx.ts();
    let (lo, hi) = (cx.lo, cx.hi);
    let scoped = cx.scoped();
    let mut rows = Vec::new();
    for obj in t.sync_objects.values() {
        if let Some(k) = kind_filter {
            if obj.kind != k {
                continue;
            }
        }
        let touching: Vec<&crate::model::SyncHold> = obj
            .holds
            .iter()
            .filter(|h| match (lo, hi) {
                (Some(lo), Some(hi)) => h.stop_ns > lo && h.start_ns < hi,
                _ => true,
            })
            .collect();
        let (mut holds, mut cross_n, mut boundary_n) = (Vec::new(), 0usize, 0usize);
        for h in &touching {
            if h.cross_task {
                cross_n += 1;
            } else if scoped && (h.start_ns < lo.unwrap() || h.stop_ns > hi.unwrap()) {
                boundary_n += 1;
            } else {
                holds.push(*h);
            }
        }
        let issues: Vec<&SyncIssue> = obj
            .issues
            .iter()
            .filter(|i| in_scope(i.time_ns, lo, hi))
            .collect();
        if scoped && touching.is_empty() && issues.is_empty() {
            match obj.create_ns {
                Some(c) if in_scope(c, lo, hi) => {}
                _ => continue,
            }
        }
        let mut status: &'static str = if issues.is_empty() {
            "ok"
        } else if issues.iter().any(|i| i.severity == "error") {
            "error"
        } else {
            "warning"
        };
        let n = holds.len();
        let avg_ns = if n > 0 {
            holds
                .iter()
                .map(|h| h.duration_ns)
                .sum::<i64>()
                .div_euclid(n as i64)
        } else {
            0
        };
        let bounces = holds
            .iter()
            .filter(|h| {
                !h.take_core.is_empty() && !h.give_core.is_empty() && h.take_core != h.give_core
            })
            .count();
        let bounce_pct = if n > 0 {
            py_round1(100.0 * bounces as f64 / n as f64)
        } else {
            0.0
        };
        if status == "ok" && n >= SYNC_MIN_SAMPLE && bounce_pct >= SYNC_HIGH_BOUNCE_PCT {
            status = "warning";
        }
        let status_label = match status {
            "ok" => "OK",
            "error" => "Error",
            _ => "Warning",
        };
        let mut hd: Vec<i64> = holds.iter().map(|h| h.duration_ns).collect();
        hd.sort();
        let (p95_ns, p99_ns) = if hd.is_empty() {
            (0, 0)
        } else {
            (
                hd[nearest_rank_index(hd.len(), 0.95)],
                hd[nearest_rank_index(hd.len(), 0.99)],
            )
        };
        let mut label = format!("{} {}", obj.kind, obj.ptr);
        let gen = if obj.generation == 0 {
            1
        } else {
            obj.generation
        };
        if gen > 1 || obj.key.contains('#') {
            label.push_str(&format!(" (gen {gen})"));
        }
        let span_kinds: HashSet<&str> = holds.iter().map(|h| h.span_kind).collect();
        let span_summary = SYNC_SPAN_ORDER
            .iter()
            .filter(|(k, _)| span_kinds.contains(k))
            .map(|(_, l)| *l)
            .collect::<Vec<_>>()
            .join(", ");
        rows.push(SyncObjectRow {
            key: obj.key.clone(),
            kind: obj.kind.clone(),
            ptr: obj.ptr.clone(),
            label,
            holds: n,
            issues: issues.len(),
            avg: if n > 0 { fti(avg_ns, ts) } else { "—".into() },
            status_label,
            status,
            avg_ns,
            bounces,
            bounce_pct,
            p95: if hd.is_empty() {
                "—".into()
            } else {
                fti(p95_ns, ts)
            },
            p99: if hd.is_empty() {
                "—".into()
            } else {
                fti(p99_ns, ts)
            },
            waiters: obj.waiters.len(),
            max_nest: obj.max_nest,
            p95_ns,
            p99_ns,
            cross_task: cross_n,
            boundary: boundary_n,
            span_summary,
            post_create_gives: obj.post_create_gives,
        });
    }
    let rank = |s: &str| match s {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    };
    rows.sort_by(|a, b| {
        rank(a.status)
            .cmp(&rank(b.status))
            .then_with(|| b.issues.cmp(&a.issues))
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

/// Mutex / Semaphore table rows (all object kinds).
pub fn sync_rows(cx: &StatsCtx) -> Vec<SyncObjectRow> {
    sync_object_rows(cx, None)
}

/// Queue table rows (`kind_filter="queue"`).
pub fn queue_rows(cx: &StatsCtx) -> Vec<SyncObjectRow> {
    sync_object_rows(cx, Some("queue"))
}

/// Pairing issues (`trace.sync_issues`) inside the scope; empty without
/// sync-object instrumentation. Fields map 1:1 to the Python issue dicts.
pub fn sync_issues_in_scope<'a>(cx: &StatsCtx<'a>) -> Vec<&'a SyncIssue> {
    if !cx.t.has_sync_object_instrumentation {
        return vec![];
    }
    cx.t.sync_issues
        .iter()
        .filter(|i| in_scope(i.time_ns, cx.lo, cx.hi))
        .collect()
}

/// `_format_sync_issue_note`: the annotation of a click on a pairing issue.
pub fn sync_issue_note(i: &SyncIssue) -> String {
    let or = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };
    if i.obj_key.as_deref().unwrap_or_default().is_empty() {
        return or(&or(&i.detail, &i.kind), "sync issue");
    }
    let kind = or(&or(&i.kind_label, &i.kind), "sync");
    format!("{kind} {}: {}", i.ptr, or(&i.detail, &i.kind)).trim().to_string()
}

/// `_sync_exclusion_note(rows)`: caption for spans left out of hold samples.
pub fn sync_exclusion_note(rows: &[SyncObjectRow]) -> String {
    let cross: usize = rows.iter().map(|r| r.cross_task).sum();
    let boundary: usize = rows.iter().map(|r| r.boundary).sum();
    let post: i64 = rows.iter().map(|r| r.post_create_gives as i64).sum();
    let mut bits = Vec::new();
    if cross > 0 {
        bits.push(format!("{} cross-task mutex give(s)", commas(cross as i64)));
    }
    if boundary > 0 {
        bits.push(format!(
            "{} span(s) crossing the cursor window",
            commas(boundary as i64)
        ));
    }
    if post > 0 {
        bits.push(format!(
            "{} kernel give(s) right after create",
            commas(post)
        ));
    }
    if bits.is_empty() {
        return String::new();
    }
    format!("Not counted as hold-time samples: {}.", bits.join("; "))
}

fn sync_object_csv_row(w: &mut Csv, r: &SyncObjectRow) {
    crate::csv_row!(w;
        &r.label, r.kind_display(), r.holds, r.issues, r.bounces, r.bounce_pct_text(),
        us(&r.avg), us(&r.p95), us(&r.p99), r.waiters, r.max_nest, r.status_label);
}

fn padded_row(w: &mut Csv, first: &str, blanks: usize) {
    let mut v = vec![Cell::from(first)];
    v.extend((0..blanks).map(|_| Cell::from("")));
    w.row(v);
}

const SYNC_HEADERS: [&str; 12] = [
    "Object", "Kind", "Holds", "Issues", "Bounces", "Bounce %", "Avg hold", "p95 hold", "p99 hold",
    "Overlap", "MaxNest", "Status",
];

pub fn csv_sync(cx: &StatsCtx, w: &mut Csv) {
    let sfx = &cx.scope_suffix;
    let rows = sync_rows(cx);
    w.blank();
    w.title(format!("Mutex / Semaphore{sfx}"));
    w.row(SYNC_HEADERS);
    if !rows.is_empty() {
        for r in &rows {
            sync_object_csv_row(w, r);
        }
        let total_bounces: usize = rows.iter().map(|r| r.bounces).sum();
        if total_bounces > 0 {
            w.blank();
            w.title(format!("Core Affinity Violations (lock bounce){sfx}"));
            w.row(["Object", "Bounces", "Description"]);
            for r in rows.iter().filter(|r| r.bounces > 0) {
                crate::csv_row!(w; &r.label, r.bounces, format!("{} hold(s) crossed core boundaries", r.bounces));
            }
        }
    } else if cx.t.has_sync_object_instrumentation {
        padded_row(w, "No mutex/sem activity in scope", 11);
    }
    if cx.t.has_sync_object_instrumentation {
        let ts = cx.ts();
        w.blank();
        w.title(format!("Pairing Issues{sfx}"));
        w.row(["Object", "Time", "Detail", "Issue", "Task", "Core"]);
        let issues = sync_issues_in_scope(cx);
        if issues.is_empty() {
            w.row(["No pairing issues in scope", "", "", "", "", ""]);
        }
        for i in issues {
            w.row([
                i.obj_key.clone().unwrap_or_default(),
                us(&fti(i.time_ns, ts)),
                i.detail.clone(),
                i.kind.clone(),
                i.task_label.clone(),
                i.core.clone(),
            ]);
        }
    }
}

pub fn csv_queue(cx: &StatsCtx, w: &mut Csv) {
    let rows = queue_rows(cx);
    w.blank();
    w.title(format!("Queue{}", cx.scope_suffix));
    w.row(SYNC_HEADERS);
    if rows.is_empty() {
        padded_row(w, "No queue activity in scope", 11);
    }
    for r in &rows {
        sync_object_csv_row(w, r);
    }
}

// ---------------------------------------------------------------------------
// Waiter × Owner / Mutex Blocking (ux_explore mutex heuristics)
// ---------------------------------------------------------------------------

/// `ux_explore.MUTEX_HANDOFF_SLACK_NS`
pub const MUTEX_HANDOFF_SLACK_NS: i64 = 1_000_000;

/// The limit in the units of the trace (`_from_ns`).
pub fn mutex_handoff_slack(t: &crate::BtfTrace) -> i64 {
    (MUTEX_HANDOFF_SLACK_NS as f64 / crate::timefmt::ns_multiplier(&t.time_scale)) as i64
}

/// One mutex hold episode (`harvest_mutex_holds` dict).
#[derive(Clone, Debug)]
pub struct MutexHold {
    /// Object key.
    pub object: String,
    pub holder: String,
    pub holder_mk: String,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
}

/// `ux_explore.harvest_mutex_holds(trace, lo, hi)`.
pub fn harvest_mutex_holds(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<MutexHold> {
    let mut out = Vec::new();
    for obj in t.sync_objects.values() {
        if obj.kind.to_lowercase() != "mutex" {
            continue;
        }
        for h in &obj.holds {
            let (start, stop) = (h.start_ns, h.stop_ns);
            if stop <= start {
                continue;
            }
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if stop < lo || start > hi {
                    continue;
                }
            }
            out.push(MutexHold {
                object: obj.key.clone(),
                holder: h.holder_label.clone(),
                holder_mk: h.holder_mk.clone().unwrap_or_default(),
                start,
                stop,
                duration: stop - start,
            });
        }
    }
    out
}

/// One inferred mutex wait (`pair_mutex_waits` dict): `waiter` acquired the
/// mutex right after `owner`'s hold `[start, stop]`.
#[derive(Clone, Debug)]
pub struct MutexWait {
    pub waiter: String,
    pub waiter_mk: String,
    pub owner: String,
    pub owner_mk: String,
    pub object: String,
    pub start: i64,
    pub stop: i64,
    pub duration: i64,
    pub jump_ns: i64,
}

/// `ux_explore.pair_mutex_waits(holds, slack_ns)`.
pub fn pair_mutex_waits(holds: &[MutexHold], slack: i64) -> Vec<MutexWait> {
    let mut by_obj: IndexMap<&str, Vec<&MutexHold>> = IndexMap::new();
    for h in holds {
        by_obj.entry(h.object.as_str()).or_default().push(h);
    }
    let slack = slack.max(0);
    let mut waits = Vec::new();
    for (obj, mut group) in by_obj {
        group.sort_by_key(|h| h.start);
        for i in 1..group.len() {
            let (prev, nxt) = (group[i - 1], group[i]);
            let (o_mk, w_mk) = (prev.holder_mk.as_str(), nxt.holder_mk.as_str());
            if o_mk.is_empty() || w_mk.is_empty() || o_mk == w_mk {
                continue;
            }
            let gap = nxt.start - prev.stop;
            if gap < -1 || gap > slack {
                continue;
            }
            waits.push(MutexWait {
                waiter: or_str(&nxt.holder, w_mk).to_string(),
                waiter_mk: w_mk.to_string(),
                owner: or_str(&prev.holder, o_mk).to_string(),
                owner_mk: o_mk.to_string(),
                object: obj.to_string(),
                start: prev.start,
                stop: prev.stop,
                duration: (prev.stop - prev.start).max(1),
                jump_ns: prev.start,
            });
        }
    }
    waits
}

/// `ux_explore.mutex_waits_in_range`: the mutex waits of a trace, cut to the
/// range. The holds are paired before the cut, so that a wait whose handoff is
/// outside the range counts with its part inside.
pub fn mutex_waits_in_range(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> Vec<MutexWait> {
    let mut waits = pair_mutex_waits(&harvest_mutex_holds(t, None, None), mutex_handoff_slack(t));
    if let (Some(lo), Some(hi)) = (lo, hi) {
        waits.retain_mut(|w| {
            (w.start, w.stop) = (w.start.max(lo), w.stop.min(hi));
            (w.duration, w.jump_ns) = (w.stop - w.start, w.start);
            w.duration > 0
        });
    }
    waits
}

/// One waiter × owner cell.
#[derive(Clone, Debug)]
pub struct WaitOwnerCell {
    pub ns: i64,
    pub count: usize,
    /// Longest wait: hold window and jump time.
    pub start: i64,
    pub stop: i64,
    pub jump_ns: i64,
    pub waiter: String,
    pub owner: String,
    pub waiter_mk: String,
    pub owner_mk: String,
}

/// `ux_explore.waiter_owner_matrix` result; cells keyed `"waiter_mk|owner_mk"`.
#[derive(Clone, Debug, Default)]
pub struct WaitOwnerMatrix {
    pub tasks: Vec<MatrixTask>,
    pub cells: IndexMap<String, WaitOwnerCell>,
}

impl WaitOwnerMatrix {
    pub fn cell(&self, waiter_mk: &str, owner_mk: &str) -> Option<&WaitOwnerCell> {
        self.cells.get(&format!("{waiter_mk}|{owner_mk}"))
    }
}

/// `ux_explore.waiter_owner_matrix(waits, limit)`.
pub fn waiter_owner_matrix(waits: &[MutexWait], limit: usize) -> WaitOwnerMatrix {
    struct Rec<'a> {
        ns: i64,
        count: usize,
        worst: &'a MutexWait,
    }
    let mut totals: IndexMap<(&str, &str), Rec> = IndexMap::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    for w in waits {
        let (wk, ok) = (w.waiter_mk.as_str(), w.owner_mk.as_str());
        if wk.is_empty() || ok.is_empty() {
            continue;
        }
        let rec = totals.entry((wk, ok)).or_insert(Rec {
            ns: 0,
            count: 0,
            worst: w,
        });
        rec.ns += w.duration;
        rec.count += 1;
        if w.duration > rec.worst.duration {
            rec.worst = w;
        }
        names.insert(wk, or_str(&w.waiter, wk));
        names.insert(ok, or_str(&w.owner, ok));
    }
    let mut invol: IndexMap<&str, i64> = IndexMap::new();
    for ((wk, ok), rec) in &totals {
        *invol.entry(wk).or_insert(0) += rec.ns;
        *invol.entry(ok).or_insert(0) += rec.ns;
    }
    let lim = (if limit == 0 { 16 } else { limit }).clamp(2, 24);
    let name = |k: &str| -> String { names.get(k).copied().unwrap_or(k).to_string() };
    let mut tasks: Vec<(&str, i64)> = invol.into_iter().collect();
    tasks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| name(a.0).cmp(&name(b.0))));
    tasks.truncate(lim);
    let task_set: HashSet<&str> = tasks.iter().map(|t| t.0).collect();
    let mut cells = IndexMap::new();
    for ((wk, ok), rec) in &totals {
        if !task_set.contains(wk) || !task_set.contains(ok) {
            continue;
        }
        let w = rec.worst;
        cells.insert(
            format!("{wk}|{ok}"),
            WaitOwnerCell {
                ns: rec.ns,
                count: rec.count,
                start: w.start,
                stop: w.stop,
                jump_ns: if w.jump_ns != 0 { w.jump_ns } else { w.start },
                waiter: name(wk),
                owner: name(ok),
                waiter_mk: wk.to_string(),
                owner_mk: ok.to_string(),
            },
        );
    }
    WaitOwnerMatrix {
        tasks: tasks
            .iter()
            .map(|(mk, _)| MatrixTask {
                mk: mk.to_string(),
                task: name(mk),
            })
            .collect(),
        cells,
    }
}

/// Waiter × Owner section data (`waiter_owner_matrix(mutex_waits_in_range(...))`).
pub fn wait_owner_rows(cx: &StatsCtx) -> WaitOwnerMatrix {
    let waits = mutex_waits_in_range(cx.t, cx.lo, cx.hi);
    waiter_owner_matrix(&waits, 16)
}

pub fn csv_wait_owner(cx: &StatsCtx, w: &mut Csv) {
    let m = wait_owner_rows(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Waiter × Owner{}", cx.scope_suffix));
    let mut hdr = vec!["Waiter \\ Owner".to_string()];
    hdr.extend(m.tasks.iter().map(|t| t.label().to_string()));
    w.row(hdr);
    if m.tasks.is_empty() {
        w.row(["No mutex handoffs in this scope"]);
        return;
    }
    for wt in &m.tasks {
        let mut row = vec![wt.label().to_string()];
        for o in &m.tasks {
            if wt.mk == o.mk {
                row.push(String::new());
                continue;
            }
            let ns = m.cell(&wt.mk, &o.mk).map(|c| c.ns).unwrap_or(0);
            row.push(if ns != 0 {
                us(&fti(ns, ts))
            } else {
                String::new()
            });
        }
        w.row(row);
    }
}

/// One Mutex Blocking row (waiter task × object).
#[derive(Clone, Debug)]
pub struct MutexBlockRow {
    /// Waiter display name.
    pub task: String,
    pub mk: String,
    pub object: String,
    /// Owner of the longest wait.
    pub owner: String,
    pub count: usize,
    pub total_ns: i64,
    pub max_ns: i64,
    /// Longest wait (jump target).
    pub worst: MutexWait,
}

/// `ux_explore.mutex_blocking_table(waits, limit)`.
pub fn mutex_blocking_table(waits: &[MutexWait], limit: usize) -> Vec<MutexBlockRow> {
    let mut by_key: IndexMap<(&str, &str), MutexBlockRow> = IndexMap::new();
    for w in waits {
        let (wk, obj) = (w.waiter_mk.as_str(), w.object.as_str());
        if wk.is_empty() || obj.is_empty() {
            continue;
        }
        let rec = by_key.entry((wk, obj)).or_insert_with(|| MutexBlockRow {
            task: w.waiter.clone(),
            mk: wk.to_string(),
            object: obj.to_string(),
            owner: w.owner.clone(),
            count: 0,
            total_ns: 0,
            max_ns: 0,
            worst: w.clone(),
        });
        rec.count += 1;
        rec.total_ns += w.duration;
        if w.duration > rec.max_ns {
            rec.max_ns = w.duration;
            rec.worst = w.clone();
            rec.owner = w.owner.clone();
        }
    }
    let mut rows: Vec<MutexBlockRow> = by_key.into_values().collect();
    rows.sort_by(|a, b| {
        b.total_ns
            .cmp(&a.total_ns)
            .then_with(|| a.task.cmp(&b.task))
    });
    rows.truncate(limit.clamp(1, 60));
    rows
}

/// Mutex Blocking section rows (`mutex_blocking_table(..., 24)`).
pub fn mutex_block_rows(cx: &StatsCtx) -> Vec<MutexBlockRow> {
    let waits = mutex_waits_in_range(cx.t, cx.lo, cx.hi);
    mutex_blocking_table(&waits, 24)
}

pub fn csv_mutex_block(cx: &StatsCtx, w: &mut Csv) {
    let rows = mutex_block_rows(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!("Mutex Blocking{}", cx.scope_suffix));
    w.row(["Task", "Object", "Owner", "Count", "Total", "Max"]);
    if rows.is_empty() {
        w.row(["No mutex waits in this scope", "", "", "", "", ""]);
        return;
    }
    for r in &rows {
        crate::csv_row!(w; &r.task, &r.object, &r.owner, r.count, us(&fti(r.total_ns, ts)), us(&fti(r.max_ns, ts)));
    }
}

// ---------------------------------------------------------------------------
// Queue Backlog / Semaphore Level
// ---------------------------------------------------------------------------

/// One `_sync_level_rows` tuple.
#[derive(Clone, Debug)]
pub struct SyncLevelRow {
    pub key: String,
    /// "queue" / "sem"
    pub kind: String,
    pub ptr: String,
    /// `"{kind} {ptr}"`
    pub label: String,
    pub peak: i64,
    pub time_at_peak_ns: i64,
    pub end_level: i64,
    /// take/recv issued while the level was 0
    pub starved: i64,
    /// First time the level reached `peak` (row click jump).
    pub peak_start_ns: Option<i64>,
    /// First starved take/recv (fallback jump).
    pub first_starve_ns: Option<i64>,
}

/// `_sync_level_rows(trace, lo, hi)`: highest peak first. A scope starts with
/// the level its earlier events left.
pub fn sync_level_rows(cx: &StatsCtx) -> Vec<SyncLevelRow> {
    let t = cx.t;
    let (lo, hi) = (cx.lo, cx.hi);
    let mut seq: IndexMap<String, Vec<(i64, i64)>> = IndexMap::new();
    let mut meta: HashMap<String, (&str, String)> = HashMap::new();
    for tgt in ["queue", "sem"] {
        for ev in t
            .sti_events_by_target
            .get(tgt)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            if hi.is_some_and(|hi| ev.time > hi) {
                continue;
            }
            let Some((action, ptr)) = parse_sync_object_note(&ev.note) else {
                continue;
            };
            if action == "delete" {
                continue;
            }
            let key = format!("{tgt}:{ptr}");
            meta.entry(key.clone()).or_insert((tgt, ptr));
            let delta = match action.as_str() {
                "give" | "send" => 1,
                "take" | "recv" => -1,
                _ => 0,
            };
            seq.entry(key).or_default().push((ev.time, delta));
        }
    }
    let eff_hi = hi.unwrap_or(t.time_max);
    let mut rows = Vec::new();
    for (key, mut evts) in seq {
        // By time only: on one tick the file order says whether the give or the
        // take came first.
        evts.sort_by_key(|e| e.0);
        let mut start_level = 0i64;
        if let Some(lo) = lo {
            let n_before = evts.partition_point(|e| e.0 < lo);
            for (_, d) in evts.drain(..n_before) {
                start_level = if d == 0 { 0 } else { (start_level + d).max(0) };
            }
            if evts.is_empty() {
                continue;
            }
        }
        let (mut lvl, mut max_level, mut starved) = (start_level, start_level, 0i64);
        let mut first_starve = None;
        for &(tm, d) in &evts {
            if d == 0 {
                lvl = 0;
            } else if d < 0 && lvl == 0 {
                starved += 1;
                if first_starve.is_none() {
                    first_starve = Some(tm);
                }
            } else {
                lvl = (lvl + d).max(0);
                max_level = max_level.max(lvl);
            }
        }
        lvl = start_level;
        let mut time_at_max = 0i64;
        let mut last_t = lo.unwrap_or(evts[0].0);
        let mut peak_start = (max_level > 0 && start_level == max_level).then_some(last_t);
        for &(tm, d) in &evts {
            if tm > last_t && lvl == max_level && max_level > 0 {
                time_at_max += tm - last_t;
            }
            last_t = tm;
            if d == 0 {
                lvl = 0;
            } else if d < 0 && lvl == 0 {
            } else {
                lvl = (lvl + d).max(0);
                if max_level > 0 && lvl == max_level && peak_start.is_none() {
                    peak_start = Some(tm);
                }
            }
        }
        if eff_hi > last_t && lvl == max_level && max_level > 0 {
            time_at_max += eff_hi - last_t;
        }
        let (tgt, ptr) = meta.remove(&key).unwrap();
        rows.push(SyncLevelRow {
            label: format!("{tgt} {ptr}"),
            key,
            kind: tgt.to_string(),
            ptr,
            peak: max_level,
            time_at_peak_ns: time_at_max,
            end_level: lvl,
            starved,
            peak_start_ns: peak_start,
            first_starve_ns: first_starve,
        });
    }
    rows.sort_by(|a, b| {
        b.peak
            .cmp(&a.peak)
            .then_with(|| b.starved.cmp(&a.starved))
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

pub fn csv_sync_level(cx: &StatsCtx, w: &mut Csv) {
    let rows = sync_level_rows(cx);
    let ts = cx.ts();
    w.blank();
    w.title(format!(
        "Queue Backlog / Semaphore Level{}",
        cx.scope_suffix
    ));
    w.row([
        "Object",
        "Kind",
        "Peak",
        "Time at peak",
        "End level",
        "Starved",
    ]);
    if rows.is_empty() {
        padded_row(w, "No data", 5);
    }
    for r in &rows {
        crate::csv_row!(w; &r.label, &r.kind, r.peak, us(&fti(r.time_at_peak_ns, ts)), r.end_level, r.starved);
    }
}

// ---------------------------------------------------------------------------
// Interval Analysis
// ---------------------------------------------------------------------------

/// One `_interval_stats_rows` row; `*_ns` raw, the strings `_format_time`.
#[derive(Clone, Debug)]
pub struct IntervalStatsRow {
    pub id: String,
    /// `Interval <id>` (+ ` · owner` when one task owns every instance).
    pub label: String,
    pub count: usize,
    pub min_ns: i64,
    pub avg_ns: i64,
    pub max_ns: i64,
    pub jitter_ns: i64,
    pub sigma_ns: i64,
    pub p50_ns: i64,
    pub p95_ns: i64,
    pub p99_ns: i64,
    /// Formatted min, avg, max, jitter, sigma, p50, p95, p99.
    pub min: String,
    pub avg: String,
    pub max: String,
    pub jitter: String,
    pub sigma: String,
    pub p50: String,
    pub p95: String,
    pub p99: String,
}

fn interval_fully_in_range(
    i: &crate::model::IntervalInstance,
    lo: Option<i64>,
    hi: Option<i64>,
) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => i.start_ns >= lo && i.stop_ns <= hi,
        _ => true,
    }
}

/// `_interval_stats_rows(trace, lo, hi)` (instances fully inside the scope).
pub fn interval_rows(cx: &StatsCtx) -> Vec<IntervalStatsRow> {
    interval_rows_with(cx, false)
}

/// [`interval_rows`]; `owner_ids` writes the owning task as `Name[id]`, the
/// form an anonymized report can replace.
pub fn interval_rows_with(cx: &StatsCtx, owner_ids: bool) -> Vec<IntervalStatsRow> {
    let t = cx.t;
    let ts = cx.ts();
    let mut tid_to_name: HashMap<String, String> = HashMap::new();
    for raw in t.task_repr.values() {
        let (_, tid, name) = parse_task_name(raw);
        if let Some(tid) = tid {
            let owner = if owner_ids { task_display_name(raw) } else { name };
            tid_to_name.entry(tid.to_string()).or_insert(owner);
        }
    }
    let mut rows = Vec::new();
    for iid in &t.interval_ids {
        let insts: Vec<&crate::model::IntervalInstance> = t
            .interval_instances_by_id
            .get(iid)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter(|i| interval_fully_in_range(i, cx.lo, cx.hi))
            .collect();
        let mut samples: Vec<i64> = insts.iter().map(|i| i.stop_ns - i.start_ns).collect();
        if samples.is_empty() {
            continue;
        }
        let tids: HashSet<&str> = insts.iter().filter_map(|i| i.task_id.as_deref()).collect();
        let owner = match tids.len() {
            1 => {
                let tid = *tids.iter().next().unwrap();
                tid_to_name
                    .get(tid)
                    .filter(|n| !n.is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("task {tid}"))
            }
            0 => String::new(),
            _ => "(mixed)".into(),
        };
        let label = if owner.is_empty() {
            format!("Interval {iid}")
        } else {
            format!("Interval {iid} · {owner}")
        };
        samples.sort();
        let n = samples.len();
        let total: i128 = samples.iter().map(|v| *v as i128).sum();
        let mean = total as f64 / n as f64;
        let avg = py_round(mean);
        let p95 = samples[nearest_rank_index(n, 0.95)];
        // _sample_variability
        let sigma_f = (py_float_sum(samples.iter().map(|v| {
            let d = *v as f64 - mean;
            d * d
        })) / n as f64)
            .sqrt();
        let jitter = samples[n - 1] - samples[0];
        let p50 = samples[nearest_rank_index(n, 0.50)];
        let p99 = samples[nearest_rank_index(n, 0.99)];
        let sigma = py_round(sigma_f);
        let (mn, mx) = (samples[0], samples[n - 1]);
        rows.push(IntervalStatsRow {
            id: iid.clone(),
            label,
            count: n,
            min_ns: mn,
            avg_ns: avg,
            max_ns: mx,
            jitter_ns: jitter,
            sigma_ns: sigma,
            p50_ns: p50,
            p95_ns: p95,
            p99_ns: p99,
            min: fti(mn, ts),
            avg: fti(avg, ts),
            max: fti(mx, ts),
            jitter: fti(jitter, ts),
            sigma: fti(sigma, ts),
            p50: fti(p50, ts),
            p95: fti(p95, ts),
            p99: fti(p99, ts),
        });
    }
    rows
}

/// `_interval_boundary_count`: spans crossing the window edge (shown in the
/// timeline but left out of the statistics).
pub fn interval_boundary_count(cx: &StatsCtx) -> usize {
    let (Some(lo), Some(hi)) = (cx.lo, cx.hi) else {
        return 0;
    };
    cx.t.interval_instances_by_id
        .values()
        .flatten()
        .filter(|i| i.stop_ns >= lo && i.start_ns <= hi && !(i.start_ns >= lo && i.stop_ns <= hi))
        .count()
}

/// `_interval_boundary_note(n)`.
pub fn interval_boundary_note(n: usize) -> String {
    if n == 0 {
        return String::new();
    }
    format!(
        "{} interval span(s) cross the cursor window and are left out of these statistics (both endpoints must be inside).",
        commas(n as i64)
    )
}

pub fn csv_intervals(cx: &StatsCtx, w: &mut Csv) {
    let rows = interval_rows_with(cx, w.renames());
    w.blank();
    w.title(format!("Interval Analysis{}", cx.scope_suffix));
    w.row([
        "ID", "Label", "Count", "Min", "Avg", "Max", "Jitter", "Std Dev", "p50", "p95", "p99",
    ]);
    if rows.is_empty() {
        padded_row(w, "No interval data", 10);
    }
    for r in &rows {
        crate::csv_row!(w; &r.id, &r.label, r.count, us(&r.min), us(&r.avg), us(&r.max),
            us(&r.jitter), us(&r.sigma), us(&r.p50), us(&r.p95), us(&r.p99));
    }
}

// ---------------------------------------------------------------------------
// Tag Analysis
// ---------------------------------------------------------------------------

/// One `_tag_stats_rows` row: raw values plus `_format_tag_value` strings.
#[derive(Clone, Debug)]
pub struct TagStatsRow {
    pub channel: String,
    /// `_tag_channel_label` (`Tag 0`).
    pub label: String,
    pub count: usize,
    pub min_v: f64,
    pub avg_v: f64,
    pub max_v: f64,
    pub jitter_v: f64,
    pub sigma_v: f64,
    pub p50_v: f64,
    pub p95_v: f64,
    pub p99_v: f64,
    pub min: String,
    pub avg: String,
    pub max: String,
    pub jitter: String,
    pub sigma: String,
    pub p50: String,
    pub p95: String,
    pub p99: String,
}

/// `_format_tag_value(v)`: integers with thousands separators, else `:g`.
pub fn format_tag_value(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 {
        // int(value) — tag values are 32-bit, well inside i64.
        commas(v as i64)
    } else {
        py_g(v)
    }
}

/// `_tag_stats_rows(trace, lo, hi)`
pub fn tag_rows(cx: &StatsCtx) -> Vec<TagStatsRow> {
    let t = cx.t;
    let mut rows = Vec::new();
    for ch in &t.tag_channels {
        let format = misc::tag_chart_preferences(t, ch).format;
        let mut samples: Vec<f64> = t
            .tag_samples_by_channel
            .get(ch)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter(|s| in_scope(s.time_ns, cx.lo, cx.hi))
            .filter_map(|s| misc::tag_sample_value(s, &format))
            .collect();
        if samples.is_empty() {
            continue;
        }
        samples.sort_by(|a, b| a.num_cmp(b));
        let n = samples.len();
        let total = py_float_sum(samples.iter().copied());
        let avg = total / n as f64;
        let p95 = samples[nearest_rank_index(n, 0.95)];
        // _sample_variability (recomputes the mean the same way)
        let mean = py_float_sum(samples.iter().copied()) / n as f64;
        let sigma = (py_float_sum(samples.iter().map(|v| {
            let d = v - mean;
            d * d
        })) / n as f64)
            .sqrt();
        let jitter = samples[n - 1] - samples[0];
        let p50 = samples[nearest_rank_index(n, 0.50)];
        let p99 = samples[nearest_rank_index(n, 0.99)];
        let (mn, mx) = (samples[0], samples[n - 1]);
        rows.push(TagStatsRow {
            channel: ch.clone(),
            label: misc::tag_channel_label(ch, t),
            count: n,
            min_v: mn,
            avg_v: avg,
            max_v: mx,
            jitter_v: jitter,
            sigma_v: sigma,
            p50_v: p50,
            p95_v: p95,
            p99_v: p99,
            min: format_tag_value(mn),
            avg: format_tag_value(avg),
            max: format_tag_value(mx),
            jitter: format_tag_value(jitter),
            sigma: format_tag_value(sigma),
            p50: format_tag_value(p50),
            p95: format_tag_value(p95),
            p99: format_tag_value(p99),
        });
    }
    rows
}

pub fn csv_tags(cx: &StatsCtx, w: &mut Csv) {
    let rows = tag_rows(cx);
    w.blank();
    w.title(format!("Tag Analysis{}", cx.scope_suffix));
    w.row([
        "Channel", "Label", "Count", "Min", "Avg", "Max", "Jitter", "Std Dev", "p50", "p95", "p99",
    ]);
    if rows.is_empty() {
        padded_row(w, "No tag data", 10);
    }
    for r in &rows {
        crate::csv_row!(w; &r.channel, &r.label, r.count, &r.min, &r.avg, &r.max,
            &r.jitter, &r.sigma, &r.p50, &r.p95, &r.p99);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case of BTFViewer/tests/test_ux_range_accounting.py, also for the
    /// twin in `triage`.
    #[test]
    fn mutex_waits_are_cut_to_the_range() {
        let text = "#timeScale ns\n0,Core_0,0,T,L[1],0,resume,\n0,Core_1,0,T,H[2],0,resume,\n\
                    0,Core_0,0,STI,mutex,0,trigger,create 0x10\n0,Core_0,0,STI,mutex,0,trigger,take 0x10\n\
                    10000000,Core_0,0,STI,mutex,0,trigger,give 0x10\n10000000,Core_1,0,STI,mutex,0,trigger,take 0x10\n\
                    10000500,Core_1,0,STI,mutex,0,trigger,give 0x10\n\
                    11000000,Core_0,0,T,L[1],0,preempt,\n11000000,Core_1,0,T,H[2],0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        for (range, want) in [
            (None, vec![(0, 10_000_000, 10_000_000, 0)]),
            // The handoff inside the range, and after it.
            (Some((9_999_000, 10_001_000)), vec![(9_999_000, 10_000_000, 1_000, 9_999_000)]),
            (Some((4_000, 6_000)), vec![(4_000, 6_000, 2_000, 4_000)]),
            (Some((10_000_000, 10_001_000)), vec![]),
        ] {
            let (lo, hi) = (range.map(|r| r.0), range.map(|r| r.1));
            let here: Vec<_> =
                mutex_waits_in_range(&t, lo, hi).iter().map(|w| (w.start, w.stop, w.duration, w.jump_ns)).collect();
            assert_eq!(here, want, "{range:?}");
            let twin = crate::stats::triage::mutex_waits(&t, lo, hi);
            let twin: Vec<_> = twin.iter().map(|w| (w.start, w.stop, w.duration, w.jump_ns)).collect();
            assert_eq!(twin, want, "{range:?}");
        }
    }

    /// The case of BTFViewer/tests/test_ux_explore.py.
    #[test]
    fn pairs_read_one_at_a_time_give_the_tables() {
        let ev = |kind, task: String, start: i64, dur: i64, core: &str| UxEvent {
            kind,
            mk: task.clone(),
            task,
            start,
            stop: start + dur,
            duration: dur,
            jump_ns: start,
            core: core.to_string(),
            prev_core: String::new(),
            section: "",
            reason: String::new(),
        };
        let mut evs = Vec::new();
        for i in 0..60 {
            evs.push(ev("exec", format!("P{0}[{0}]", i % 5), i * 10, 10, "Core_0"));
            evs.push(ev("exec", format!("Q{0}[9{0}]", i % 3), i * 10, 7, "Core_1"));
        }
        for v in 0..30 {
            let core = if v % 2 == 1 { "Core_0" } else { "" }; // without: every core counts
            evs.push(ev("block", format!("V{v}[{}]", v + 10), v * 15, 140 + v, core));
            evs.push(ev("block", format!("V{v}[{}]", v + 10), v * 15 + 200, 55, core));
        }
        let lazy = PreemptionPairs::new(&evs);
        let pairs: Vec<PreemptPair> = lazy.iter().collect();
        assert_eq!(pairs, lazy.iter().collect::<Vec<_>>(), "it can be read again");
        // Every pair of a gap and a slice that overlaps it, found the long way.
        let mut want = 0;
        for b in evs.iter().filter(|e| e.kind == "block") {
            let on_core = |e: &&UxEvent| e.kind == "exec" && (b.core.is_empty() || e.core == b.core);
            want += evs.iter().filter(on_core).filter(|e| e.stop.min(b.stop) > e.start.max(b.start)).count();
        }
        assert_eq!(pairs.len(), want);
        let ranks = preemptor_ranking(&lazy, 16);
        assert_eq!(ranks.len(), 16);
        for r in &ranks {
            let of: Vec<&PreemptPair> = pairs.iter().filter(|p| p.victim_mk == r.mk).collect();
            assert_eq!(of, lazy.for_victim(&r.mk).collect::<Vec<_>>().iter().collect::<Vec<_>>());
            assert_eq!((r.count, r.total_ns), (of.len(), of.iter().map(|p| p.duration).sum()));
            assert_eq!(Some(r.max_ns), of.iter().map(|p| p.duration).max());
            assert_eq!(r.worst.duration, r.max_ns);
        }
        let v3 = PreemptionPairs::new(&evs[..]).for_victim("V3[13]").map(|p| p.duration).sum::<i64>();
        assert_eq!(v3, 143 + 55);
        assert_eq!(preemption_story(&lazy, "V3[13]"), "V3[13] → P4[4] → P0[0] → P1[1] → P2[2] → P3[3] → P4[4] → resumed");
        let m = preemption_matrix(&lazy, 12);
        for (key, cell) in &m.cells {
            let of = pairs.iter().filter(|p| format!("{}|{}", p.victim_mk, p.preemptor_mk) == *key);
            assert_eq!((cell.count, cell.ns), of.fold((0, 0), |s, p| (s.0 + 1, s.1 + p.duration)), "{key}");
        }
    }

    /// The cases of PreemptorCoreTests in BTFViewer/tests/test_ux_range_accounting.py.
    #[test]
    fn preemptors_ran_on_the_core_the_victim_left() {
        // V leaves Core_0 at 100 for A, and resumes on Core_1, where B ran meanwhile.
        let text = "#timeScale us\n0,Core_0,0,T,V[1],0,resume,\n0,Core_1,0,T,B[3],0,resume,\n\
                    100,Core_0,0,T,V[1],0,preempt,\n100,Core_0,0,T,A[2],0,resume,\n\
                    200,Core_1,0,T,B[3],0,preempt,\n200,Core_1,0,T,V[1],0,resume,\n\
                    300,Core_1,0,T,V[1],0,preempt,\n400,Core_0,0,T,A[2],0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let mut evs = crate::stats::ux::harvest(&t, None, None);
        let of_v = |evs: &[UxEvent]| -> Vec<(String, String, i64)> {
            let own = |p: &PreemptPair| (p.preemptor.to_string(), p.core.to_string(), p.duration);
            PreemptionPairs::new(evs).iter().filter(|p| p.victim == "V[1]").map(|p| own(&p)).collect()
        };
        assert_eq!(of_v(&evs), [("A[2]".to_string(), "Core_0".to_string(), 100)]);
        // Nothing ran on the known core: tasks of other cores are not to blame.
        evs.retain(|e| e.task != "A[2]");
        assert!(of_v(&evs).is_empty());
    }

    #[test]
    fn matrix_and_chain_count_the_same_gaps_in_a_range() {
        let mut text = String::from("#timeScale us\n");
        for i in 0..8 {
            let task = ["V[1]", "A[2]"][i % 2];
            text += &format!("{},Core_0,0,T,{task},0,resume,\n{},Core_0,0,T,{task},0,preempt,\n", i * 100, i * 100 + 100);
        }
        let t = crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap();
        // The whole trace; V's slice 0-100 cut; its slice 600-700 cut as well.
        for (lo, hi, gaps) in [(0, 800, 3), (50, 800, 2), (50, 650, 1)] {
            let evs = crate::stats::ux::harvest(&t, Some(lo), Some(hi));
            let pairs: Vec<i64> = PreemptionPairs::new(&evs).iter().filter(|p| p.victim == "V[1]").map(|p| p.start).collect();
            let mut chain = Vec::new();
            for_each_preemption_event(&t, Some(lo), Some(hi), |e| {
                if e.preemptor == "A[2]" {
                    chain.push(e.time_ns);
                }
            });
            assert_eq!(pairs, chain, "{lo}-{hi}");
            assert_eq!(pairs.len(), gaps, "{lo}-{hi}");
        }
    }

    /// The cases of test_sync_level_* in BTFViewer/tests/test_stats_new_metrics.py:
    /// peak, time at peak, end level, starved, peak onset, first starve.
    #[test]
    fn sync_level_of_one_tick_and_of_a_range() {
        type Level = (i64, i64, i64, i64, Option<i64>, Option<i64>);
        let levels = |events: &[(i64, &str)], end: i64, scope| -> Vec<Level> {
            let mut text = String::from("#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n");
            for (at, action) in events {
                text += &format!("{at},Core_0,0,STI,queue,0,trigger,{action} 0x1\n");
            }
            text += &format!("{end},Core_0,0,T,A[1],0,preempt,\n");
            let t = crate::parser::parse_btf_text(&text, &mut |_, _| {}).unwrap();
            let rows = sync_level_rows(&StatsCtx::new(&t, scope, 2));
            rows.iter().map(|r| (r.peak, r.time_at_peak_ns, r.end_level, r.starved, r.peak_start_ns, r.first_starve_ns)).collect()
        };
        let mut pairs = vec![(0, "create")];
        pairs.extend((100..600).step_by(100).flat_map(|t| [(t, "send"), (t, "recv")]));
        assert_eq!(levels(&pairs, 1000, None), [(1, 0, 0, 0, Some(100), None)]);

        let mut queue: Vec<(i64, &str)> = (100..105).map(|t| (t, "send")).collect();
        queue.extend((600..604).map(|t| (t, "recv")));
        assert_eq!(levels(&queue, 1000, None), [(5, 496, 1, 0, Some(104), None)]);
        assert_eq!(levels(&queue, 1000, Some((500, 900))), [(5, 100, 1, 0, Some(500), None)]);
        assert_eq!(levels(&queue, 1000, Some((602, 900))), [(3, 0, 1, 0, Some(602), None)]);
        assert_eq!(levels(&queue, 1000, Some((700, 900))), []);
    }

    #[test]
    fn py_g_matches_python() {
        assert_eq!(py_g(16606.6), "16606.6");
        assert_eq!(py_g(7045.7234), "7045.72");
        assert_eq!(py_g(1234565.5), "1.23457e+06");
        assert_eq!(py_g(123456.5), "123456");
        assert_eq!(py_g(0.0001234), "0.0001234");
        assert_eq!(py_g(0.00001234), "1.234e-05");
        assert_eq!(format_tag_value(8320.0), "8,320");
    }

    #[test]
    fn neumaier_sum() {
        assert_eq!(py_float_sum(vec![0.1; 10]), 1.0);
        assert_eq!(py_float_sum(vec![1e100, 1.0, -1e100]), 1.0);
        assert_eq!(py_float_sum(Vec::<f64>::new()), 0.0);
    }

    #[test]
    fn round1_half_even() {
        assert_eq!(py_round1(0.25), 0.2);
        assert_eq!(py_round1(24.96), 25.0);
    }

    #[test]
    fn inversion_within_the_cursors() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example-2cores.btf.gz");
        let t = crate::parser::parse_btf(path, None).unwrap();
        let rows = |scope| priority_rows(&StatsCtx::new(&t, scope, 2));
        assert!(rows(None).iter().any(|r| r.inv_total_ns > 100));
        for ep in &t.priority_episodes {
            for row in rows(Some((ep.start_ns, ep.start_ns + 10))) {
                assert!(row.inv_total_ns <= 10 && row.inv_total_ns <= row.total_ns);
            }
        }
    }
}
