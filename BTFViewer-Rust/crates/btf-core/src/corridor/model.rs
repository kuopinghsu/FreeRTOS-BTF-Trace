//! Ports of the `parser.py` corridor-inspector functions (see mod.rs).

use crate::names::NumOrd;
use super::*;
use crate::model::{BtfTrace, MigrationEvent};
use crate::names::{core_short_name, parse_task_name, task_display_name};
use crate::stats::common::{py_fsum, py_round};
use crate::stats::overview::{core_util_pct_rows, core_util_stddev, gini_coefficient};
use crate::stats::sched::migrations_in_range;
use crate::timefmt::format_time;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// Small Python-semantics helpers
// ---------------------------------------------------------------------------

/// `{"ns": 1e9, "us": 1e6, "ms": 1e3, "s": 1.0}.get(ts, 1e9)`.
fn ns_per_second(ts: &str) -> f64 {
    match ts {
        "ps" => 1e12,
        "us" => 1e6,
        "ms" => 1e3,
        "s" => 1.0,
        _ => 1e9,
    }
}

/// Python `str.isspace()` for one char (Rust `White_Space` plus U+001C..U+001F).
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()`.
fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

/// Python `str.isdigit()` (ASCII digits only; non-ASCII digits are not ported).
fn py_isdigit(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Python's default `int`↔`str` conversion limit (`sys.int_info.default_max_str_digits`).
const PY_MAX_STR_DIGITS: usize = 4300;

/// `str(int(t, 10))` for an all-digit `t` (None where Python raises).
fn py_dec_canon(t: &str) -> Option<String> {
    if t.len() > PY_MAX_STR_DIGITS {
        return None;
    }
    let s = t.trim_start_matches('0');
    Some(if s.is_empty() {
        "0".to_string()
    } else {
        s.to_string()
    })
}

/// `str(int(t, 16))` for `t` starting with `0x` (None where Python raises:
/// bad literal, or a decimal result over the str-digit limit).
fn py_hex_canon(t: &str) -> Option<String> {
    let body = t.strip_prefix("0x")?;
    // int() literal after the prefix: `(_? hexdigit)+`.
    let mut digits: Vec<u32> = Vec::with_capacity(body.len());
    let mut last_us = false;
    for ch in body.chars() {
        if ch == '_' {
            if last_us {
                return None;
            }
            last_us = true;
        } else {
            digits.push(ch.to_digit(16)?);
            last_us = false;
        }
    }
    if last_us || digits.is_empty() {
        return None;
    }
    // Base-1e9 little-endian limbs.
    let mut limbs: Vec<u64> = vec![0];
    for d in digits {
        let mut carry = d as u64;
        for l in limbs.iter_mut() {
            let v = *l * 16 + carry;
            *l = v % 1_000_000_000;
            carry = v / 1_000_000_000;
        }
        while carry > 0 {
            limbs.push(carry % 1_000_000_000);
            carry /= 1_000_000_000;
        }
    }
    let mut out = limbs.last().unwrap().to_string();
    for l in limbs.iter().rev().skip(1) {
        out.push_str(&format!("{l:09}"));
    }
    if out.len() > PY_MAX_STR_DIGITS {
        return None;
    }
    Some(out)
}

/// Index of the first maximum (`max(range(n), key=lambda b: v[b])`).
fn first_max_index(v: &[i64]) -> usize {
    let mut best = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[best] {
            best = i;
        }
    }
    best
}

/// `f"{x:.0f}"`.
fn f0(x: f64) -> String {
    format!("{x:.0}")
}

/// `f"{x:.1f}"`.
fn f1(x: f64) -> String {
    format!("{x:.1}")
}

/// `float(a or b or 0)` for two floats (0.0 is falsy).
fn or_f(a: f64, b: f64) -> f64 {
    if a != 0.0 {
        a
    } else {
        b
    }
}

/// `_net_migration_balance(incoming, outgoing)`.
fn net_balance(incoming: i64, outgoing: i64) -> i64 {
    incoming - outgoing
}

// ---------------------------------------------------------------------------
// Task-id / name matching
// ---------------------------------------------------------------------------

/// `_canon_numeric_id(token)`: decimal digit string for a task-id token
/// (`0011` / `0xB` → `11`), else None.
pub fn canon_numeric_id(token: &str) -> Option<String> {
    let t = py_strip(token).to_lowercase();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("0x") {
        return py_hex_canon(&t);
    }
    if py_isdigit(&t) {
        return py_dec_canon(&t);
    }
    None
}

static LEADING_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+)(\D.*)\n?$").unwrap());

/// `_corridor_task_ids_and_name` on explicit `task_id` / `mk` / `label` fields.
pub fn ids_and_name(task_id: Option<i64>, mk: &str, label: &str) -> (Vec<String>, String) {
    let mut ids: Vec<String> = vec![];
    let mut name = String::new();
    let add_id = |ids: &mut Vec<String>, token: &str| {
        if let Some(cid) = canon_numeric_id(token) {
            if !ids.contains(&cid) {
                ids.push(cid);
            }
        }
    };
    let consider = |ids: &mut Vec<String>, name: &mut String, raw: &str| {
        if raw.is_empty() {
            return;
        }
        let norm = raw.replace('\u{FFFD}', "\0");
        if let Some(rest) = norm.strip_prefix('\0') {
            if let Some(sep) = rest.find('\0') {
                add_id(ids, &rest[..sep]);
                if name.is_empty() {
                    *name = rest[sep + 1..].to_string();
                }
            }
        }
        let (_core, tid, nm) = parse_task_name(raw);
        if let Some(tid) = tid {
            add_id(ids, &tid.to_string());
            if name.is_empty() {
                *name = nm;
            }
        }
        let collapsed = norm.replace('\0', "");
        if let Some(c) = LEADING_ID_RE.captures(&collapsed) {
            add_id(ids, &c[1]);
            if name.is_empty() {
                *name = c[2].to_string();
            }
        }
    };
    if let Some(tid) = task_id {
        add_id(&mut ids, &tid.to_string());
    }
    consider(&mut ids, &mut name, mk);
    consider(&mut ids, &mut name, label);
    if name.is_empty() {
        name = label.to_string();
    }
    (ids, name)
}

/// `_corridor_task_ids_and_name(task)`: canonical decimal ids and bare name.
pub fn task_ids_and_name(t: &CorridorTask) -> (Vec<String>, String) {
    ids_and_name(t.task_id, &t.mk, &t.label)
}

/// `_corridor_task_query_hit(task, q)` (q already lower-cased/stripped).
pub fn task_query_hit(t: &CorridorTask, q: &str) -> bool {
    let (ids, name) = task_ids_and_name(t);
    if let Some(q_id) = canon_numeric_id(q) {
        if py_isdigit(q) {
            return ids.contains(&q_id);
        }
    }
    let ql = q.to_lowercase();
    if t.label.to_lowercase().contains(&ql) {
        return true;
    }
    if name.to_lowercase().contains(&ql) {
        return true;
    }
    if t.mk.starts_with('\0') {
        return false;
    }
    t.mk.to_lowercase().contains(&ql)
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

struct TaskAcc {
    mk: String,
    count: i64,
    bounces: i64,
    bins: Vec<i64>,
    bounce_bins: Vec<i64>,
    path: TaskPath,
}

/// Path metrics of one task on one directed pair, for the task filter.
#[derive(Clone, Default)]
struct TaskPath {
    ping_pong: i64,
    dwells: Vec<i64>,
    short_dwells: i64,
}

struct RowAcc {
    from_core: String,
    to_core: String,
    label: String,
    count: i64,
    bounces: i64,
    gap_sum: i64,
    bins: Vec<i64>,
    bounce_bins: Vec<i64>,
    tasks: IndexMap<String, TaskAcc>,
    ping_pong: i64,
    ping_pong_pct: f64,
    median_dwell_ns: i64,
    short_dwell_share: f64,
}

/// `_corridor_short_dwell_threshold(time_scale)`: 1 ms in trace units (≥ 1).
pub fn short_dwell_threshold(time_scale: &str) -> i64 {
    let ts = if time_scale.is_empty() {
        "ns"
    } else {
        time_scale
    };
    1.max(py_round(
        (ns_per_second(ts) / 1000.0) * SHORT_DWELL_MS as f64,
    ))
}

/// `_attach_corridor_path_metrics`: ping-pong and dwell per directed pair.
fn attach_path_metrics(
    by_key: &mut IndexMap<(String, String), RowAcc>,
    migrations: &[&MigrationEvent],
    time_scale: &str,
) {
    let window = MIGRATION_PING_PONG_WINDOW;
    let short_th = short_dwell_threshold(time_scale);
    let mut by_mk: IndexMap<&str, Vec<&MigrationEvent>> = IndexMap::new();
    for m in migrations {
        if m.merge_key.is_empty() {
            continue;
        }
        by_mk.entry(m.merge_key.as_str()).or_default().push(m);
    }
    let mut ping: HashMap<(&str, &str), i64> = HashMap::new();
    let mut dwells: HashMap<(&str, &str), Vec<i64>> = HashMap::new();
    let mut per_task: HashMap<(&str, &str, &str), TaskPath> = HashMap::new();
    for (mk, lst) in &by_mk {
        let mut ordered = lst.clone();
        ordered.sort_by_key(|m| m.ns);
        for (i, m) in ordered.iter().enumerate() {
            if i + 1 < ordered.len() {
                let dwell = 0.max(ordered[i + 1].ns - m.ns);
                let (from, to) = (m.from_core.as_str(), m.to_core.as_str());
                dwells.entry((from, to)).or_default().push(dwell);
                let own = per_task.entry((from, to, *mk)).or_default();
                own.dwells.push(dwell);
                own.short_dwells += (dwell < short_th) as i64;
            }
        }
        for i in 1..ordered.len() {
            let (a, b) = (ordered[i - 1], ordered[i]);
            if b.ns - a.ns > window {
                continue;
            }
            if a.to_core == b.from_core && a.from_core == b.to_core {
                let (from, to) = (a.from_core.as_str(), a.to_core.as_str());
                *ping.entry((from, to)).or_default() += 1;
                per_task.entry((from, to, *mk)).or_default().ping_pong += 1;
            }
        }
    }
    for (key, row) in by_key.iter_mut() {
        let k = (key.0.as_str(), key.1.as_str());
        for ta in row.tasks.values_mut() {
            if let Some(own) = per_task.get(&(k.0, k.1, ta.mk.as_str())) {
                ta.path = own.clone();
            }
        }
        let p = ping.get(&k).copied().unwrap_or(0);
        let samples: &[i64] = dwells.get(&k).map(|v| v.as_slice()).unwrap_or(&[]);
        row.ping_pong = p;
        row.ping_pong_pct = if row.count != 0 {
            100.0 * p as f64 / row.count as f64
        } else {
            0.0
        };
        let mut ordered = samples.to_vec();
        ordered.sort_unstable();
        row.median_dwell_ns = if ordered.is_empty() {
            0
        } else {
            ordered[ordered.len() / 2]
        };
        row.short_dwell_share = if samples.is_empty() {
            0.0
        } else {
            100.0 * samples.iter().filter(|d| **d < short_th).count() as f64 / samples.len() as f64
        };
    }
}

/// `_build_corridor_inspector_model(trace, lo, hi, bounce_only=, top_pct=, time_bins=)`.
pub fn build_inspector_model(
    t: &BtfTrace,
    lo: Option<i64>,
    hi: Option<i64>,
    bounce_only: bool,
    top_pct: Option<i64>,
    time_bins: usize,
) -> InspectorModel {
    let cores: Vec<String> = t.core_names.clone();
    let top_pct = top_pct.unwrap_or_else(|| default_top_pct(cores.len()));
    let t_min = lo.unwrap_or(t.time_min);
    let t_hi = hi.unwrap_or(t.time_max);
    let span = (t_hi - t_min).max(1);
    // Python raises ZeroDivisionError for time_bins == 0; keep going with no bins.
    let bin_w = span as f64 / time_bins as f64;
    let scope_sec = span as f64 / ns_per_second(&t.time_scale);

    let mut by_key: IndexMap<(String, String), RowAcc> = IndexMap::new();
    let n_cores_m = cores.len();
    let mut core_idx: HashMap<&str, usize> = HashMap::new();
    for (i, c) in cores.iter().enumerate() {
        core_idx.insert(c.as_str(), i);
    }
    let mut full_grid = vec![vec![0i64; n_cores_m]; n_cores_m];
    let mut scoped_migs: Vec<&MigrationEvent> = vec![];
    for m in migrations_in_range(t, lo, hi) {
        let is_bounce = t.is_lock_bounce(&m.merge_key, m.ns);
        if bounce_only && !is_bounce {
            continue;
        }
        if m.from_core == m.to_core {
            continue;
        }
        scoped_migs.push(m);
        if let (Some(&fi), Some(&ti)) = (
            core_idx.get(m.from_core.as_str()),
            core_idx.get(m.to_core.as_str()),
        ) {
            full_grid[fi][ti] += 1;
        }
        let row = by_key
            .entry((m.from_core.clone(), m.to_core.clone()))
            .or_insert_with(|| RowAcc {
                from_core: m.from_core.clone(),
                to_core: m.to_core.clone(),
                label: format!(
                    "{}→{}",
                    core_short_name(&m.from_core),
                    core_short_name(&m.to_core)
                ),
                count: 0,
                bounces: 0,
                gap_sum: 0,
                bins: vec![0; time_bins],
                bounce_bins: vec![0; time_bins],
                tasks: IndexMap::new(),
                ping_pong: 0,
                ping_pong_pct: 0.0,
                median_dwell_ns: 0,
                short_dwell_share: 0.0,
            });
        row.count += 1;
        if is_bounce {
            row.bounces += 1;
        }
        row.gap_sum += m.gap_ns;
        let bi =
            (time_bins > 0).then(|| heatmap_bin_index_for_ns(t_min, bin_w, time_bins, t_hi, m.ns));
        if let Some(bi) = bi {
            row.bins[bi] += 1;
            if is_bounce {
                row.bounce_bins[bi] += 1;
            }
        }
        let mk = &m.merge_key;
        if !mk.is_empty() {
            let ta = row.tasks.entry(mk.clone()).or_insert_with(|| TaskAcc {
                mk: mk.clone(),
                count: 0,
                bounces: 0,
                bins: vec![0; time_bins],
                bounce_bins: vec![0; time_bins],
                path: TaskPath::default(),
            });
            ta.count += 1;
            if is_bounce {
                ta.bounces += 1;
                if let Some(bi) = bi {
                    ta.bounce_bins[bi] += 1;
                }
            }
            if let Some(bi) = bi {
                ta.bins[bi] += 1;
            }
        }
    }

    attach_path_metrics(&mut by_key, &scoped_migs, &t.time_scale);

    let mut all_corridors: Vec<Corridor> = Vec::with_capacity(by_key.len());
    for row in by_key.values() {
        let rev_count = by_key
            .get(&(row.to_core.clone(), row.from_core.clone()))
            .map(|r| r.count)
            .unwrap_or(0);
        let mut tasks: Vec<&TaskAcc> = row.tasks.values().collect();
        tasks.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.mk.cmp(&b.mk)));
        let task_rows: Vec<CorridorTask> = tasks
            .iter()
            .map(|ta| {
                let raw = t
                    .task_repr
                    .get(&ta.mk)
                    .map(|s| s.as_str())
                    .unwrap_or(&ta.mk);
                let label = task_display_name(raw);
                let (id_list, _nm) = ids_and_name(None, &ta.mk, &label);
                CorridorTask {
                    mk: ta.mk.clone(),
                    task_id: id_list.first().and_then(|s| s.parse::<i64>().ok()),
                    label,
                    count: ta.count,
                    bounces: ta.bounces,
                    bounce_pct: if ta.count != 0 {
                        100.0 * ta.bounces as f64 / ta.count as f64
                    } else {
                        0.0
                    },
                    share_pct: if row.count != 0 {
                        100.0 * ta.count as f64 / row.count as f64
                    } else {
                        0.0
                    },
                    bins: ta.bins.clone(),
                    bounce_bins: ta.bounce_bins.clone(),
                    ping_pong: ta.path.ping_pong,
                    dwells: ta.path.dwells.clone(),
                    short_dwells: ta.path.short_dwells,
                }
            })
            .collect();
        let peak_bin = if time_bins > 0 {
            first_max_index(&row.bins)
        } else {
            0
        };
        let peak_val = if time_bins > 0 { row.bins[peak_bin] } else { 0 };
        let bounce_pct = if row.count != 0 {
            100.0 * row.bounces as f64 / row.count as f64
        } else {
            0.0
        };
        all_corridors.push(Corridor {
            from_core: row.from_core.clone(),
            to_core: row.to_core.clone(),
            label: row.label.clone(),
            count: row.count,
            bounces: row.bounces,
            bounce_pct,
            handoff_count: row.bounces,
            handoff_pct: bounce_pct,
            ping_pong: row.ping_pong,
            ping_pong_pct: row.ping_pong_pct,
            median_dwell_ns: row.median_dwell_ns,
            short_dwell_share: row.short_dwell_share,
            avg_gap_ns: if row.count != 0 {
                row.gap_sum.div_euclid(row.count)
            } else {
                0
            },
            rate_per_s: if scope_sec > 0.0 {
                row.count as f64 / scope_sec
            } else {
                0.0
            },
            net: net_balance(rev_count, row.count),
            rev_count,
            bins: row.bins.clone(),
            bounce_bins: row.bounce_bins.clone(),
            tasks: task_rows,
            peak_bin,
            peak_count: peak_val,
        });
    }
    all_corridors.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
    let corridors = filter_by_top_pct(&all_corridors, top_pct);

    let group_by_source = cores.len() > 16;
    let groups = if group_by_source {
        groups_by_source(&corridors)
    } else {
        vec![]
    };

    let corridor_set: HashSet<(&str, &str)> = corridors
        .iter()
        .map(|c| (c.from_core.as_str(), c.to_core.as_str()))
        .collect();
    let mut filtered_grid = Vec::with_capacity(n_cores_m);
    for (i, fc) in cores.iter().enumerate() {
        let mut row = Vec::with_capacity(n_cores_m);
        for (j, tc) in cores.iter().enumerate() {
            if i != j && corridor_set.contains(&(fc.as_str(), tc.as_str())) {
                row.push(full_grid[i][j]);
            } else {
                row.push(0);
            }
        }
        filtered_grid.push(row);
    }

    let mut task_agg: IndexMap<&str, IndexMap<&str, i64>> = IndexMap::new();
    for c in &all_corridors {
        for core in [c.from_core.as_str(), c.to_core.as_str()] {
            let agg = task_agg.entry(core).or_default();
            for tk in &c.tasks {
                if tk.mk.is_empty() {
                    continue;
                }
                *agg.entry(tk.mk.as_str()).or_default() += tk.count;
            }
        }
    }
    let mut core_stats = Vec::with_capacity(n_cores_m);
    for (i, core) in cores.iter().enumerate() {
        let (mut out_v, mut inn_v) = (0i64, 0i64);
        for j in 0..n_cores_m {
            if i == j {
                continue;
            }
            out_v += full_grid[i][j];
            inn_v += full_grid[j][i];
        }
        let mut top: Vec<(&str, i64)> = task_agg
            .get(core.as_str())
            .map(|a| a.iter().map(|(k, v)| (*k, *v)).collect())
            .unwrap_or_default();
        top.sort_by_key(|a| std::cmp::Reverse(a.1));
        top.truncate(3);
        core_stats.push(CoreStat {
            core: core.clone(),
            out: out_v,
            inn: inn_v,
            net: net_balance(inn_v, out_v),
            top_tasks: top
                .into_iter()
                .map(|(mk, n)| {
                    (
                        mk.to_string(),
                        task_display_name(t.task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk)),
                        n,
                    )
                })
                .collect(),
        });
    }

    let mut hotspot: Option<Hotspot> = None;
    for c in &all_corridors {
        let score = c.count + c.bounces * 2;
        if hotspot.as_ref().is_none_or(|h| score > h.score) {
            let offender = c.primary_task().cloned();
            let summary = match &offender {
                Some(o) => format!(
                    "Hotspot: {} on {} ({} mig, {}% ping-pong)",
                    o.label,
                    c.label,
                    c.count,
                    f0(c.ping_pong_pct)
                ),
                None => format!("Hotspot: {} ({} migrations)", c.label, c.count),
            };
            hotspot = Some(Hotspot {
                score,
                from_core: c.from_core.clone(),
                to_core: c.to_core.clone(),
                label: c.label.clone(),
                count: c.count,
                bounces: c.bounces,
                bounce_pct: c.bounce_pct,
                peak_bin: c.peak_bin,
                task: offender,
                summary,
            });
        }
    }

    let max_bin = corridors
        .iter()
        .flat_map(|c| c.bins.iter().copied())
        .fold(0i64, |a, v| if v > a { v } else { a });
    let has_data = corridors.iter().any(|c| c.count > 0);

    InspectorModel {
        cores,
        corridors,
        all_corridors,
        groups,
        group_by_source,
        top_pct,
        time_bins,
        t_min,
        t_max: t_hi,
        bin_w,
        max_bin,
        grid: full_grid,
        filtered_grid,
        core_stats,
        hotspot,
        has_data,
    }
}

// ---------------------------------------------------------------------------
// Analysis scope
// ---------------------------------------------------------------------------

/// `_inspector_viewport_is_full`.
pub fn viewport_is_full(
    lo: Option<i64>,
    hi: Option<i64>,
    t_min: i64,
    t_max: i64,
    fit_mode: bool,
) -> bool {
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return true;
    };
    if fit_mode {
        return true;
    }
    let span = (t_max - t_min).max(1);
    (hi - lo) as f64 / span as f64 >= INSPECTOR_FULL_VIEW_RATIO
}

/// `_inspector_analysis_scope(mode, cursors, time_min, time_max, time_scale, viewport=(lo, hi), fit_mode=)`.
pub fn analysis_scope(
    mode: &str,
    cursors: &[i64],
    time_min: i64,
    time_max: i64,
    time_scale: &str,
    viewport: Option<(i64, i64)>,
    fit_mode: bool,
) -> AnalysisScope {
    let placed = cursors;
    let can_cursor = placed.len() >= 2;
    let (tlo, thi) = (time_min, time_max);
    let (mut lo, mut hi): (Option<i64>, Option<i64>) = (None, None);
    let mut resolved = "full";
    let want = if mode.is_empty() { "auto" } else { mode };
    if want == "cursor" && can_cursor {
        let mut ordered = placed.to_vec();
        ordered.sort_unstable();
        let (a, b) = (ordered[0], *ordered.last().unwrap());
        if b > a {
            lo = Some(a);
            hi = Some(b);
            resolved = "cursor";
        }
    } else if want == "viewport" {
        match viewport {
            Some((vlo, vhi)) if vhi > vlo => {
                lo = Some(vlo);
                hi = Some(vhi);
            }
            _ => {
                lo = Some(tlo);
                hi = Some(thi);
            }
        }
        resolved = "viewport";
    } else if want == "full" {
        resolved = "full";
    } else {
        let (vlo, vhi) = match viewport {
            Some((a, b)) if b > a => (a, b),
            _ => (tlo, thi),
        };
        if viewport_is_full(Some(vlo), Some(vhi), tlo, thi, fit_mode) {
            resolved = "full";
        } else {
            lo = Some(vlo);
            hi = Some(vhi);
            resolved = "viewport";
        }
    }
    let scoped = resolved != "full";
    let a = lo.unwrap_or(tlo);
    let b = hi.unwrap_or(thi);
    let n = if resolved == "cursor" {
        placed.len()
    } else {
        0
    };
    let label = match resolved {
        "cursor" => format!("Cursor C1–C{n}"),
        "viewport" => "Viewport".to_string(),
        _ => "Full Trace".to_string(),
    };
    let unit = if time_scale.is_empty() {
        "ns"
    } else {
        time_scale
    };
    let detail = format!(
        "{} … {} ({}) · trace unit: {}",
        format_time(a as f64, unit, 3),
        format_time(b as f64, unit, 3),
        format_time(0.max(b - a) as f64, unit, 3),
        unit
    );
    AnalysisScope {
        mode: resolved.to_string(),
        lo: if scoped { lo } else { None },
        hi: if scoped { hi } else { None },
        n_cursors: n,
        can_cursor,
        cursor_disabled_reason: if can_cursor {
            String::new()
        } else {
            "Place at least two cursors.".to_string()
        },
        label,
        detail,
        unit: unit.to_string(),
        scoped,
    }
}

// ---------------------------------------------------------------------------
// Concern / overview / evidence / AI context
// ---------------------------------------------------------------------------

fn concern_none() -> Concern {
    Concern {
        id: "none".into(),
        label: "None".into(),
        detail: String::new(),
    }
}

/// `_classify_corridor_concern`.
pub fn classify_concern(c: Option<&Corridor>) -> Concern {
    let Some(c) = c else { return concern_none() };
    let ping = c.ping_pong_pct;
    let short = c.short_dwell_share;
    let handoff = or_f(c.handoff_pct, c.bounce_pct);
    let burst = if c.count != 0 {
        100.0 * c.peak_count as f64 / c.count as f64
    } else {
        0.0
    };
    let mut candidates: Vec<(&str, &str, f64, f64)> = vec![
        ("pingpong", "Ping-pong", ping, 40.0),
        ("dwell", "Short dwell", short, 50.0),
        ("burst", "Burst", burst, 40.0),
        ("handoff", "Handoff suspect", handoff, HANDOFF_HATCH_PCT),
    ];
    candidates.sort_by(|a, b| b.2.num_cmp(&a.2));
    let Some(best) = candidates.iter().find(|x| x.2 >= x.3) else {
        return concern_none();
    };
    let task_label = c.primary_task().map(|t| t.label.as_str()).unwrap_or("");
    let (cid, label) = (best.0, best.1);
    let detail = if cid == "pingpong" && !task_label.is_empty() {
        format!(
            "{} repeatedly moves between {} and {}",
            task_label, c.from_core, c.to_core
        )
    } else if cid == "burst" {
        format!("{} concentrates migrations in a short window", c.label)
    } else if cid == "dwell" && !task_label.is_empty() {
        format!("{} leaves {} after a short dwell", task_label, c.to_core)
    } else if cid == "handoff" {
        format!(
            "Repeated synchronization ownership changes associated with {}",
            c.label
        )
    } else if !task_label.is_empty() {
        format!("{} on {}", task_label, c.label)
    } else {
        c.label.clone()
    };
    Concern {
        id: cid.into(),
        label: label.into(),
        detail,
    }
}

/// `_corridor_load_balance_status`.
pub fn load_balance_status(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> LoadBalanceStatus {
    let pcts: Vec<f64> = core_util_pct_rows(t, lo, hi)
        .into_iter()
        .map(|r| r.pct)
        .collect();
    if pcts.len() < 2 || py_fsum(pcts.iter().copied()) <= 0.0 {
        return LoadBalanceStatus {
            label: "Not evaluated".into(),
            zone: None,
            score: None,
        };
    }
    let gini = gini_coefficient(&pcts);
    let sigma = core_util_stddev(&pcts);
    let score = 0.0f64.max(100.0 * (1.0 - gini));
    let zone = if score < 70.0 {
        "red"
    } else if sigma > 30.0 {
        "amber"
    } else {
        "ok"
    };
    LoadBalanceStatus {
        label: if zone == "ok" {
            "Balanced"
        } else {
            "Imbalanced"
        }
        .into(),
        zone: Some(zone.into()),
        score: Some(score),
    }
}

/// `_build_corridor_overview(trace, model, scope)` (`scope` gives lo/hi/label).
pub fn build_overview(t: &BtfTrace, m: &InspectorModel, scope: Option<&AnalysisScope>) -> Overview {
    let corridors = if !m.all_corridors.is_empty() {
        &m.all_corridors
    } else {
        &m.corridors
    };
    let total: i64 = corridors.iter().map(|c| c.count).sum();
    let rate = py_fsum(corridors.iter().map(|c| c.rate_per_s));
    let lb = load_balance_status(t, scope.and_then(|s| s.lo), scope.and_then(|s| s.hi));
    let mut hottest: Option<&Corridor> = None;
    for c in corridors.iter() {
        if hottest.is_none_or(|h| c.count > h.count) {
            hottest = Some(c);
        }
    }
    let mut task_totals: IndexMap<&str, (&str, i64)> = IndexMap::new();
    for c in corridors.iter() {
        for tk in &c.tasks {
            if tk.mk.is_empty() {
                continue;
            }
            task_totals
                .entry(tk.mk.as_str())
                .or_insert((tk.label.as_str(), 0))
                .1 += tk.count;
        }
    }
    let mut top_task: Option<(&str, &str, i64)> = None;
    for (mk, (label, n)) in &task_totals {
        if top_task.is_none_or(|t| *n > t.2) {
            top_task = Some((mk, label, *n));
        }
    }
    let share = match top_task {
        Some(t) if total != 0 => 100.0 * t.2 as f64 / total as f64,
        _ => 0.0,
    };
    let concern = classify_concern(hottest);
    let hottest_label = hottest
        .map(|h| format!("{} → {}", h.from_core, h.to_core))
        .unwrap_or_else(|| "—".into());
    let scope_label = scope
        .map(|s| s.label.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Full Trace")
        .to_string();
    Overview {
        headline: format!(
            "Scope: {} · Load balance: {} · {} migrations",
            scope_label,
            lb.label,
            crate::io::fmt_thousands(total)
        ),
        scope_label,
        evaluated: lb.label != "Not evaluated",
        load_balance: lb.label,
        migrations: total,
        migration_rate_label: if total != 0 {
            format!("{}/s", f1(rate))
        } else {
            "—".into()
        },
        most_affected_task: top_task.map(|(mk, label, n)| (mk.to_string(), label.to_string(), n)),
        most_affected_share: share,
        hottest_path: hottest_label,
        main_concern: concern.label,
        main_concern_detail: concern.detail,
    }
}

/// `_build_corridor_evidence(corridor, {time_scale, selected_task, bin_lo, bin_hi, scope_label})`.
pub fn build_evidence(
    c: Option<&Corridor>,
    ts: &str,
    selected_task: Option<&CorridorTask>,
    bin: Option<(i64, i64)>,
    scope_label: Option<&str>,
) -> Option<Evidence> {
    let c = c?;
    let scale = if ts.is_empty() { "ns" } else { ts };
    let task = selected_task.or(c.primary_task());
    let concern = classify_concern(Some(c));
    let median = if c.median_dwell_ns != 0 {
        format_time(c.median_dwell_ns as f64, scale, 3)
    } else {
        "—".into()
    };
    let window = match bin {
        Some((a, b)) => format!("range:{a}/{b}"),
        None => scope_label
            .filter(|s| !s.is_empty())
            .unwrap_or("full trace")
            .to_string(),
    };
    let lines: Vec<(String, String)> = vec![
        ("Migration volume".into(), c.count.to_string()),
        ("Rate".into(), format!("{}/s", f1(c.rate_per_s))),
        ("Ping-pong".into(), format!("{}%", f0(c.ping_pong_pct))),
        ("Median dwell".into(), median),
        (
            "Short-dwell share".into(),
            format!("{}%", f0(c.short_dwell_share)),
        ),
        (
            "Handoff suspects".into(),
            format!("{} ({}%)", c.bounces, f0(c.handoff_pct)),
        ),
        (
            "Top migrating task".into(),
            match task {
                Some(tk) => format!("{} · {}%", tk.label, f0(tk.share_pct)),
                None => "—".into(),
            },
        ),
        ("Evidence window".into(), window),
    ];
    Some(Evidence {
        title: format!("{} → {}", c.from_core, c.to_core),
        lines,
        assessment: if concern.detail.is_empty() {
            "No dominant migration condition on this path.".into()
        } else {
            concern.detail.clone()
        },
        direct: "migration events".into(),
        correlated: "synchronization handoffs".into(),
        limitation: "Handoff association is a heuristic, not a measured cache-line transfer."
            .into(),
        task: task.cloned(),
        concern,
    })
}

/// `_build_corridor_ai_context(...)`.
#[allow(clippy::too_many_arguments)]
pub fn build_ai_context(
    scope: Option<&AnalysisScope>,
    c: Option<&Corridor>,
    task: Option<&CorridorTask>,
    bin_label: Option<&str>,
    overview: Option<&Overview>,
    filters: Option<&str>,
    ts: Option<&str>,
) -> String {
    let scale = ts
        .filter(|s| !s.is_empty())
        .or_else(|| scope.map(|s| s.unit.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("ns");
    let mut lines = vec![
        format!(
            "Inspector scope: {}",
            scope
                .map(|s| s.label.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Full Trace")
        ),
        format!("Trace unit: {scale}"),
    ];
    if let Some(s) = scope {
        if !s.detail.is_empty() {
            lines.push(format!("Scope range: {}", s.detail));
        }
    }
    match c {
        Some(c) => lines.push(format!(
            "Selected core path: {} → {}",
            c.from_core, c.to_core
        )),
        None => lines.push("Selected core path: none".into()),
    }
    lines.push(match task {
        Some(tk) => format!("Selected task: {}", tk.label),
        None => "Selected task: none".into(),
    });
    lines.push(match bin_label.filter(|s| !s.is_empty()) {
        Some(b) => format!("Selected time bin: {b}"),
        None => "Selected time bin: none".into(),
    });
    if let Some(c) = c {
        lines.push(format!("Migrations: {} ({}/s)", c.count, f1(c.rate_per_s)));
        lines.push(format!("Ping-pong: {}%", f0(c.ping_pong_pct)));
        if c.median_dwell_ns != 0 {
            lines.push(format!(
                "Median dwell: {}",
                format_time(c.median_dwell_ns as f64, scale, 3)
            ));
        }
        lines.push(format!(
            "Handoff suspects: {} ({}%). Heuristic synchronization association, not a measured cache-line transfer.",
            c.bounces,
            f0(or_f(c.handoff_pct, c.bounce_pct))
        ));
    }
    if let Some(ov) = overview {
        lines.push(format!("Load balance: {}", ov.load_balance));
    }
    lines.push(format!(
        "Inspector filters: {}",
        filters.filter(|s| !s.is_empty()).unwrap_or("none")
    ));
    lines.push("Do not automatically filter the timeline or change cursors unless the user explicitly selects a viewer action.".into());
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Path-table cells
// ---------------------------------------------------------------------------

fn net_cell(net: i64) -> String {
    match net.cmp(&0) {
        Ordering::Greater => format!("+{net} ▲"),
        Ordering::Less => format!("{net} ▼"),
        Ordering::Equal => "0".into(),
    }
}

/// `_corridor_tree_cell(row, key, kind)` for a corridor row.
pub fn tree_cell_corridor(c: &Corridor, key: &str) -> String {
    match key {
        "label" => c.label.clone(),
        "rate" => format!("{}/s", f1(c.rate_per_s)),
        "count" => c.count.to_string(),
        "pingpong" => format!("{}%", f0(c.ping_pong_pct)),
        "dwell" => format!("{}%", f0(c.short_dwell_share)),
        "handoff" => format!("{}%", f0(c.handoff_pct)),
        "net" => net_cell(c.net),
        "share" => match c.primary_task() {
            Some(t) => format!("{}%", f0(t.share_pct)),
            None => "—".into(),
        },
        _ => "—".into(),
    }
}

/// `_corridor_tree_cell(row, key, "task")`.
pub fn tree_cell_task(t: &CorridorTask, key: &str) -> String {
    match key {
        "label" => t.label.clone(),
        "count" => t.count.to_string(),
        "handoff" => format!("{}%", f0(t.bounce_pct)),
        "share" => format!("{}%", f0(t.share_pct)),
        _ => "—".into(),
    }
}

/// `_corridor_tree_cell(row, key, "group")`.
pub fn tree_cell_group(g: &CorridorGroup, key: &str) -> String {
    match key {
        "label" => g.label.clone(),
        "count" => g.count.to_string(),
        _ => "—".into(),
    }
}

/// `_corridor_tree_col_defaults()`: default path-table column widths.
pub fn tree_col_defaults() -> Vec<i64> {
    TREE_COLS
        .iter()
        .map(|(k, _)| {
            if *k == "label" {
                CI_TREE_NAME_W
            } else {
                CI_TREE_NUM_W
            }
        })
        .collect()
}

/// `_scale_split_sizes(sizes, total, mins)`: scale the three pane sizes to
/// `total` px keeping their ratio (`sizes` of the wrong length → 1:2:1).
pub fn scale_split_sizes(sizes: Option<&[i64]>, total: i64, mins: Option<&[i64]>) -> [i64; 3] {
    let n = 3;
    let mins: Vec<i64> = match mins {
        Some(m) => m.iter().take(n).copied().collect(),
        None => vec![CI_SPLIT_PANE_MIN; n],
    };
    let raw: Vec<i64> = match sizes {
        Some(s) if s.len() == n => s.to_vec(),
        _ => CI_SPLIT_RATIO.to_vec(),
    };
    let raw: Vec<i64> = raw.into_iter().map(|v| v.max(1)).collect();
    let total = total.max(mins.iter().sum());
    let ssum = raw.iter().sum::<i64>();
    let ssum = if ssum == 0 { 1 } else { ssum };
    let mut out = [0i64; 3];
    for i in 0..n {
        // int(total * raw[i] / ssum): true division, then truncation.
        out[i] = mins[i].max(((total * raw[i]) as f64 / ssum as f64) as i64);
    }
    let extra = total - out.iter().sum::<i64>();
    let heat = 1;
    out[heat] = mins[heat].max(out[heat] + extra);
    out
}

// ---------------------------------------------------------------------------
// Filters / sort / groups
// ---------------------------------------------------------------------------

/// `_default_corridor_top_n` / `_default_corridor_top_pct`.
pub fn default_top_n(core_count: usize) -> i64 {
    if core_count > 8 {
        10
    } else {
        0
    }
}
pub fn default_top_pct(core_count: usize) -> i64 {
    if core_count > 8 {
        25
    } else {
        100
    }
}

/// `_filter_corridors_by_top_n`.
pub fn filter_by_top_n(c: &[Corridor], n: i64) -> Vec<Corridor> {
    if c.is_empty() || n <= 0 || n as usize >= c.len() {
        return c.to_vec();
    }
    let mut rows: Vec<&Corridor> = c.iter().collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
    rows.into_iter().take(n as usize).cloned().collect()
}

/// `_sort_corridors(corridors, sort_by, descending)`.
pub fn sort_corridors(c: &[Corridor], sort_by: &str, descending: Option<bool>) -> Vec<Corridor> {
    let key = if SORT_KEYS.contains(&sort_by) {
        sort_by
    } else {
        "rate"
    };
    let desc = descending.unwrap_or(key != "label");
    let mut rows: Vec<Corridor> = c.to_vec();
    if key == "label" {
        rows.sort_by_key(|r| std::cmp::Reverse(r.count));
        let mut keyed: Vec<(String, Corridor)> = rows
            .into_iter()
            .map(|r| (r.label.to_lowercase(), r))
            .collect();
        if desc {
            keyed.sort_by(|a, b| b.0.cmp(&a.0));
        } else {
            keyed.sort_by(|a, b| a.0.cmp(&b.0));
        }
        return keyed.into_iter().map(|(_, r)| r).collect();
    }
    let metric = |c: &Corridor| -> f64 {
        match key {
            "pingpong" => c.ping_pong_pct,
            "dwell" => c.short_dwell_share,
            "handoff" => or_f(c.handoff_pct, c.bounce_pct),
            "share" => c.primary_task().map(|t| t.share_pct).unwrap_or(0.0),
            "count" => c.count as f64,
            "net" => c.net as f64,
            _ => c.rate_per_s,
        }
    };
    let mut keyed: Vec<(f64, Corridor)> = rows
        .into_iter()
        .map(|r| (if desc { -metric(&r) } else { metric(&r) }, r))
        .collect();
    keyed.sort_by(|a, b| {
        a.0.num_cmp(&b.0)
            .then_with(|| b.1.count.cmp(&a.1.count))
            .then_with(|| a.1.label.cmp(&b.1.label))
    });
    keyed.into_iter().map(|(_, r)| r).collect()
}

/// `_filter_corridors_by_top_pct`.
pub fn filter_by_top_pct(c: &[Corridor], top_pct: i64) -> Vec<Corridor> {
    if c.is_empty() || top_pct >= 100 {
        return c.to_vec();
    }
    let pct = top_pct.clamp(1, 100);
    let mut counts: Vec<i64> = c.iter().map(|x| x.count).collect();
    counts.sort_by(|a, b| b.cmp(a));
    let keep = 1usize.max((counts.len() as f64 * (pct as f64 / 100.0)).ceil() as usize);
    let threshold = counts[keep - 1];
    c.iter().filter(|x| x.count >= threshold).cloned().collect()
}

/// `_filter_corridors_by_direction(corridors, mode, selected)`.
pub fn filter_by_direction(
    c: &[Corridor],
    mode: &str,
    selected: Option<&Corridor>,
) -> Vec<Corridor> {
    let Some(sel) = selected else {
        return c.to_vec();
    };
    match mode {
        "egress" => c
            .iter()
            .filter(|x| x.from_core == sel.from_core)
            .cloned()
            .collect(),
        "ingress" => c
            .iter()
            .filter(|x| x.to_core == sel.to_core)
            .cloned()
            .collect(),
        _ => c.to_vec(),
    }
}

/// `_filter_corridors_by_task_query`: keep corridors with a matching task;
/// sibling tasks are dropped from partial hits (counts narrowed), then
/// net/rev are recomputed over the result.
pub fn filter_by_task_query(c: &[Corridor], query: &str) -> Vec<Corridor> {
    let q = py_strip(query).to_lowercase();
    if q.is_empty() {
        return c.to_vec();
    }
    let mut out = vec![];
    for cor in c {
        let matched: Vec<CorridorTask> = cor
            .tasks
            .iter()
            .filter(|t| task_query_hit(t, &q))
            .cloned()
            .collect();
        if matched.is_empty() {
            continue;
        }
        if matched.len() == cor.tasks.len() {
            out.push(cor.clone());
        } else {
            out.push(restricted_to_tasks(cor, &matched));
        }
    }
    recompute_nets(&out)
}

/// `_corridor_restricted_to_tasks`: copy of `c` counting only `tasks`, also
/// in the handoff share and the path metrics.
pub fn restricted_to_tasks(c: &Corridor, tasks: &[CorridorTask]) -> Corridor {
    let n = c.bins.len();
    let mut bins = vec![0i64; n];
    let mut bounce_bins = vec![0i64; n];
    let (mut count, mut bounces) = (0i64, 0i64);
    let (mut ping, mut short_dwells) = (0i64, 0i64);
    let mut dwells: Vec<i64> = vec![];
    let mut has_task_bounce = false;
    for t in tasks {
        count += t.count;
        bounces += t.bounces;
        ping += t.ping_pong;
        short_dwells += t.short_dwells;
        dwells.extend(&t.dwells);
        if !t.bounce_bins.is_empty() {
            has_task_bounce = true;
        }
        for i in 0..n {
            bins[i] += t.bins.get(i).copied().unwrap_or(0);
            bounce_bins[i] += t.bounce_bins.get(i).copied().unwrap_or(0);
        }
    }
    if !has_task_bounce {
        if bounces == 0 {
            bounce_bins = vec![0; n];
        } else if count != 0 && bounces == count {
            bounce_bins = bins.clone();
        } else {
            bounce_bins = (0..n)
                .map(|i| c.bounce_bins.get(i).copied().unwrap_or(0).min(bins[i]))
                .collect();
        }
    }
    let new_tasks: Vec<CorridorTask> = tasks
        .iter()
        .map(|t| CorridorTask {
            share_pct: if count != 0 {
                100.0 * t.count as f64 / count as f64
            } else {
                0.0
            },
            ..t.clone()
        })
        .collect();
    let peak_bin = if n > 0 { first_max_index(&bins) } else { 0 };
    let old_count = c.count;
    let pct = |part: i64, of: i64| if of != 0 { 100.0 * part as f64 / of as f64 } else { 0.0 };
    dwells.sort_unstable();
    Corridor {
        count,
        bounces,
        bounce_pct: pct(bounces, count),
        handoff_count: bounces,
        handoff_pct: pct(bounces, count),
        ping_pong: ping,
        ping_pong_pct: pct(ping, count),
        median_dwell_ns: dwells.get(dwells.len() / 2).copied().unwrap_or(0),
        short_dwell_share: pct(short_dwells, dwells.len() as i64),
        rate_per_s: if old_count != 0 {
            c.rate_per_s * count as f64 / old_count as f64
        } else {
            0.0
        },
        peak_count: if n > 0 { bins[peak_bin] } else { 0 },
        peak_bin,
        bins,
        bounce_bins,
        tasks: new_tasks,
        ..c.clone()
    }
}

/// `_recompute_corridor_nets`: refresh `net` / `rev_count` from the set.
pub fn recompute_nets(c: &[Corridor]) -> Vec<Corridor> {
    let mut by_pair: HashMap<(&str, &str), &Corridor> = HashMap::new();
    for x in c {
        by_pair.insert((x.from_core.as_str(), x.to_core.as_str()), x);
    }
    c.iter()
        .map(|x| {
            let rev_count = by_pair
                .get(&(x.to_core.as_str(), x.from_core.as_str()))
                .map(|r| r.count)
                .unwrap_or(0);
            let net = net_balance(rev_count, x.count);
            Corridor {
                rev_count,
                net,
                ..x.clone()
            }
        })
        .collect()
}

/// `_corridor_groups_by_source`: directed corridors under their source core.
pub fn groups_by_source(c: &[Corridor]) -> Vec<CorridorGroup> {
    let mut gmap: IndexMap<&str, CorridorGroup> = IndexMap::new();
    for cor in c {
        let src = cor.from_core.as_str();
        if src.is_empty() {
            continue;
        }
        let g = gmap.entry(src).or_insert_with(|| CorridorGroup {
            source: src.to_string(),
            label: format!("{} → Destinations", core_short_name(src)),
            count: 0,
            corridors: vec![],
        });
        g.count += cor.count;
        g.corridors.push(cor.clone());
    }
    let mut out: Vec<CorridorGroup> = gmap.into_values().collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.count));
    out
}

/// `_trace_has_core_bounce_holds`: any sync-object hold crossed cores.
pub fn has_core_bounce_holds(t: &BtfTrace) -> bool {
    if !t.has_sync_object_instrumentation {
        return false;
    }
    t.sync_objects.values().any(|o| {
        o.holds.iter().any(|h| {
            !h.take_core.is_empty() && !h.give_core.is_empty() && h.take_core != h.give_core
        })
    })
}

// ---------------------------------------------------------------------------
// Heatmap bins
// ---------------------------------------------------------------------------

/// `_heatmap_bin_range(t_min, bin_w, time_bins, t_max, bin_index)`.
pub fn heatmap_bin_range(
    t_min: i64,
    bin_w: f64,
    time_bins: usize,
    t_max: i64,
    bin_index: usize,
) -> (i64, i64) {
    let lo = (t_min as f64 + bin_index as f64 * bin_w) as i64;
    let hi = if bin_index + 1 >= time_bins {
        t_max
    } else {
        (t_min as f64 + (bin_index + 1) as f64 * bin_w) as i64
    };
    (lo, hi)
}

/// `_migration_ns_in_bin`: half-open `[bin_lo, bin_hi)`, the last bin closed.
pub fn migration_ns_in_bin(
    ns: i64,
    bin_lo: i64,
    bin_hi: i64,
    bin_index: usize,
    time_bins: usize,
) -> bool {
    if ns < bin_lo {
        return false;
    }
    if bin_index + 1 >= time_bins {
        return ns <= bin_hi;
    }
    ns < bin_hi
}

/// `_heatmap_bin_index_for_ns` (0 when `time_bins` is 0; Python raises there).
pub fn heatmap_bin_index_for_ns(
    t_min: i64,
    bin_w: f64,
    time_bins: usize,
    t_max: i64,
    ns: i64,
) -> usize {
    if time_bins == 0 {
        return 0;
    }
    let raw = ((ns - t_min) as f64 / bin_w) as i64;
    let bi = ((time_bins - 1) as i64).min(raw.max(0)) as usize;
    for b in [bi, bi + 1] {
        if b >= time_bins {
            continue;
        }
        let (blo, bhi) = heatmap_bin_range(t_min, bin_w, time_bins, t_max, b);
        if migration_ns_in_bin(ns, blo, bhi, b, time_bins) {
            return b;
        }
    }
    bi
}
