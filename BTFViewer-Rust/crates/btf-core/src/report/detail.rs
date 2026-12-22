//! Row sources only the HTML report shows: boost episodes, mutex hold
//! episodes, interval instances and tag samples (`parser._*_detail_rows`),
//! with the captions under them.

use super::html::TagSampleRow;
use crate::model::{BtfTrace, IntervalInstance, PriorityEpisode, SyncObject, TaskSegment};
use crate::names::{task_display_name, task_merge_key};
use crate::plot::misc::{format_tag_value, tag_channel_label, tag_chart_preferences, tag_sample_value};
use crate::stats::common::{commas, ft, is_background_task, nearest_rank, repr};
use crate::stats::StatsCtx;
use std::collections::HashMap;

fn fti(v: i64, ts: &str) -> String {
    ft(v as f64, ts)
}

fn overlaps(start: i64, stop: i64, cx: &StatsCtx) -> bool {
    match (cx.lo, cx.hi) {
        (Some(lo), Some(hi)) => stop > lo && start < hi,
        _ => true,
    }
}

// ---------------------------------------------------------------------------
// Priority boost episodes
// ---------------------------------------------------------------------------

pub(super) struct BoostRow {
    pub task: String,
    pub pri: String,
    pub start: String,
    pub stop: String,
    pub duration: String,
    pub boost_to_run: String,
    pub on_cpu: String,
    pub off_cpu: String,
    pub pattern: String,
}

/// `_priority_episode_cpu_split`: (on-CPU, off-CPU, boost→first run).
fn episode_cpu_split(t: &BtfTrace, ep: &PriorityEpisode) -> (i64, i64, Option<i64>) {
    let mut on = 0i64;
    let mut first: Option<i64> = None;
    for s in t.seg_map_by_merge_key.get(&ep.mk).map(Vec::as_slice).unwrap_or(&[]) {
        let a = s.start.max(ep.start_ns);
        let b = s.end.min(ep.stop_ns);
        if b > a {
            on += b - a;
            first = Some(first.map_or(a, |f| f.min(a)));
        }
    }
    let dur = (ep.stop_ns - ep.start_ns).max(0);
    (on, (dur - on).max(0), first.map(|f| f - ep.start_ns))
}

/// `_priority_episode_detail_rows(trace, lo, hi)` (limit 200).
pub(super) fn boost_rows(cx: &StatsCtx) -> Vec<BoostRow> {
    let (t, ts) = (cx.t, cx.ts());
    if !t.has_priority_instrumentation {
        return vec![];
    }
    let stop_text = |ep: &PriorityEpisode| {
        if ep.truncated {
            "open at trace end".to_string()
        } else {
            fti(ep.stop_ns, ts)
        }
    };
    let mut eps: Vec<(&PriorityEpisode, String)> = t
        .priority_episodes
        .iter()
        .filter(|ep| overlaps(ep.start_ns, ep.stop_ns, cx))
        .map(|ep| (ep, stop_text(ep)))
        .collect();
    // Ties on the start are ordered by the *formatted* stop, as in Python.
    eps.sort_by(|a, b| a.0.start_ns.cmp(&b.0.start_ns).then_with(|| a.1.cmp(&b.1)));
    eps.truncate(200);
    eps.into_iter()
        .map(|(ep, stop)| {
            let dur = fti(ep.stop_ns - ep.start_ns, ts);
            let (on, off, first) = episode_cpu_split(t, ep);
            BoostRow {
                task: ep.task_label.clone(),
                pri: format!("{}→{}", ep.base_pri, ep.peak_pri),
                start: fti(ep.start_ns, ts),
                stop,
                duration: if ep.truncated { format!("≥ {dur}") } else { dur },
                boost_to_run: first.map_or_else(|| "did not run".into(), |b| fti(b, ts)),
                on_cpu: fti(on, ts),
                off_cpu: fti(off, ts),
                pattern: if ep.pattern.is_empty() { "—".into() } else { ep.pattern.clone() },
            }
        })
        .collect()
}

/// `_priority_holder_note(trace, lo, hi)`, or `""`.
pub(super) fn priority_holder_note(cx: &StatsCtx) -> String {
    let (t, ts) = (cx.t, cx.ts());
    let (mut on_t, mut off_t, mut never) = (0i64, 0i64, 0i64);
    let mut b2r: Vec<i64> = vec![];
    for ep in t.priority_episodes.iter().filter(|e| !e.truncated) {
        if let (Some(lo), Some(hi)) = (cx.lo, cx.hi) {
            if ep.start_ns < lo || ep.stop_ns > hi {
                continue;
            }
        }
        let (on, off, first) = episode_cpu_split(t, ep);
        on_t += on;
        off_t += off;
        match first {
            Some(b) => b2r.push(b),
            None => never += 1,
        }
    }
    let total = on_t + off_t;
    if total <= 0 {
        return String::new();
    }
    let mut note = format!(
        "While boosted, tasks were on-CPU {} ({:.0}%) and off-CPU {}",
        fti(on_t, ts),
        100.0 * on_t as f64 / total as f64,
        fti(off_t, ts)
    );
    if !b2r.is_empty() {
        b2r.sort_unstable();
        note += &format!(
            "; boost→run median {}, max {} over {} episode(s)",
            fti(nearest_rank(&b2r, 0.5), ts),
            fti(b2r[b2r.len() - 1], ts),
            commas(b2r.len() as i64)
        );
    }
    if never > 0 {
        note += &format!("; {} episode(s) ended before the task ran", commas(never));
    }
    note + "."
}

// ---------------------------------------------------------------------------
// Mutex / semaphore hold episodes
// ---------------------------------------------------------------------------

pub(super) struct HoldRow {
    pub object: String,
    pub span: &'static str,
    pub holder: String,
    pub start: String,
    pub stop: String,
    pub duration: String,
    pub take_core: String,
    pub give_core: String,
}

/// `_sync_object_label(obj)`.
fn sync_object_label(o: &SyncObject) -> String {
    let mut label = format!("{} {}", o.kind, o.ptr);
    if o.generation > 1 || o.key.contains('#') {
        label += &format!(" (gen {})", o.generation.max(1));
    }
    label
}

/// `_SYNC_SPAN_LABELS.get(span_kind, "hold")`.
fn span_label(kind: &str) -> &'static str {
    match kind {
        "sem_take_give" => "take→give",
        "sem_give_take" => "give→take",
        "queue_send_recv" => "send→recv",
        _ => "hold",
    }
}

/// `_sync_object_hold_detail_rows(trace, lo, hi)` (longest 150).
pub(super) fn hold_rows(cx: &StatsCtx) -> Vec<HoldRow> {
    let (t, ts) = (cx.t, cx.ts());
    if !t.has_sync_object_instrumentation {
        return vec![];
    }
    let mut holds: Vec<_> = t
        .sync_objects
        .values()
        .flat_map(|o| o.holds.iter().map(move |h| (o, h)))
        .filter(|(_, h)| overlaps(h.start_ns, h.stop_ns, cx))
        .collect();
    holds.sort_by(|a, b| b.1.duration_ns.cmp(&a.1.duration_ns).then(a.1.start_ns.cmp(&b.1.start_ns)));
    holds.truncate(150);
    holds
        .into_iter()
        .map(|(o, h)| HoldRow {
            object: sync_object_label(o),
            span: span_label(h.span_kind),
            holder: if h.holder_label.is_empty() { "—".into() } else { h.holder_label.clone() },
            start: fti(h.start_ns, ts),
            stop: fti(h.stop_ns, ts),
            duration: fti(h.duration_ns, ts),
            take_core: h.take_core.clone(),
            give_core: h.give_core.clone(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Interval instances
// ---------------------------------------------------------------------------

pub(super) struct IntervalRow {
    pub id: String,
    pub task_id: String,
    pub start: String,
    pub stop: String,
    pub duration: String,
    pub start_core: String,
    pub stop_core: String,
    pub exec_task: String,
    pub on_cpu: String,
    pub off_cpu: String,
}

/// A task's slices sorted by start, with their starts (`_exec_cache`).
type ExecCache<'a> = HashMap<String, (Vec<&'a TaskSegment>, Vec<i64>)>;

/// `_interval_exec_split`: (merge key, on-CPU, waiting) of the task running on
/// the start core when the interval started; `None` for no / an idle task.
fn interval_exec_split<'a>(t: &'a BtfTrace, inst: &IntervalInstance, cache: &mut ExecCache<'a>) -> Option<(String, i64, i64)> {
    let segs = t.core_segs.get(&inst.start_core).filter(|s| !s.is_empty())?;
    let i = segs.partition_point(|s| s.start <= inst.start_ns);
    if i == 0 || segs[i - 1].end < inst.start_ns {
        return None;
    }
    let mk = task_merge_key(&segs[i - 1].task);
    if is_background_task(t, &mk) {
        return None;
    }
    let (own, starts) = cache.entry(mk.clone()).or_insert_with(|| {
        let mut own: Vec<&TaskSegment> = t.seg_map_by_merge_key.get(&mk).map(|v| v.iter().collect()).unwrap_or_default();
        own.sort_by_key(|s| s.start);
        let starts = own.iter().map(|s| s.start).collect();
        (own, starts)
    });
    let j = starts.partition_point(|s| *s < inst.start_ns).saturating_sub(1);
    let on: i64 = own[j..]
        .iter()
        .take_while(|s| s.start < inst.stop_ns)
        .map(|s| (s.end.min(inst.stop_ns) - s.start.max(inst.start_ns)).max(0))
        .sum();
    let dur = (inst.stop_ns - inst.start_ns).max(0);
    Some((mk, on, (dur - on).max(0)))
}

fn instances<'a>(t: &'a BtfTrace) -> impl Iterator<Item = (&'a String, &'a IntervalInstance)> {
    t.interval_ids
        .iter()
        .flat_map(|id| t.interval_instances_by_id.get(id).into_iter().flatten().map(move |i| (id, i)))
}

/// `_interval_overlaps_range`: unlike holds and boosts, an instance that only
/// touches a scope edge counts.
fn touches(i: &IntervalInstance, cx: &StatsCtx) -> bool {
    match (cx.lo, cx.hi) {
        (Some(lo), Some(hi)) => i.stop_ns >= lo && i.start_ns <= hi,
        _ => true,
    }
}

/// `_interval_instance_detail_rows(trace, lo, hi)` (longest 200).
pub(super) fn interval_instance_rows(cx: &StatsCtx) -> Vec<IntervalRow> {
    let (t, ts) = (cx.t, cx.ts());
    let mut insts: Vec<(&String, &IntervalInstance)> =
        instances(t).filter(|(_, i)| touches(i, cx)).collect();
    insts.sort_by(|a, b| (b.1.stop_ns - b.1.start_ns).cmp(&(a.1.stop_ns - a.1.start_ns)).then(a.1.start_ns.cmp(&b.1.start_ns)));
    insts.truncate(200);
    let mut cache = ExecCache::new();
    insts
        .into_iter()
        .map(|(id, i)| {
            let (exec_task, on_cpu, off_cpu) = match interval_exec_split(t, i, &mut cache) {
                Some((mk, on, off)) => (task_display_name(repr(t, &mk)), fti(on, ts), fti(off, ts)),
                None => ("—".into(), "—".into(), "—".into()),
            };
            IntervalRow {
                id: id.clone(),
                task_id: i.task_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()),
                start: fti(i.start_ns, ts),
                stop: fti(i.stop_ns, ts),
                duration: fti(i.stop_ns - i.start_ns, ts),
                start_core: i.start_core.clone(),
                stop_core: i.stop_core.clone(),
                exec_task,
                on_cpu,
                off_cpu,
            }
        })
        .collect()
}

/// `_interval_exec_note(trace, lo, hi)`, or `""`.
pub(super) fn interval_exec_note(cx: &StatsCtx) -> String {
    let (t, ts) = (cx.t, cx.ts());
    let (mut on_t, mut wait_t, mut n) = (0i64, 0i64, 0i64);
    let mut cache = ExecCache::new();
    for (_, i) in instances(t) {
        if let (Some(lo), Some(hi)) = (cx.lo, cx.hi) {
            if i.start_ns < lo || i.stop_ns > hi {
                continue;
            }
        }
        if let Some((_, on, wait)) = interval_exec_split(t, i, &mut cache) {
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
        "The task running when each interval started was on-CPU {:.0}% of interval time (avg on-CPU {}, \
avg off-CPU {} over {} instance(s)); the rest is preemption, blocking or work done by other tasks.",
        100.0 * on_t as f64 / total as f64,
        fti(on_t / n, ts),
        fti(wait_t / n, ts),
        commas(n)
    )
}

// ---------------------------------------------------------------------------
// Tag samples
// ---------------------------------------------------------------------------

/// `_tag_sample_detail_rows(trace, lo, hi, limit=0)`: highest value first.
pub(super) fn tag_sample_rows(cx: &StatsCtx) -> Vec<TagSampleRow> {
    let (t, ts) = (cx.t, cx.ts());
    let mut rows = Vec::new();
    for ch in &t.tag_channels {
        let label = tag_channel_label(ch, t);
        let prefs = tag_chart_preferences(t, ch);
        for s in t.tag_samples_by_channel.get(ch).into_iter().flatten() {
            if cx.lo.is_some_and(|lo| s.time_ns < lo) || cx.hi.is_some_and(|hi| s.time_ns > hi) {
                continue;
            }
            let Some(value) = tag_sample_value(s, &prefs.format) else { continue };
            rows.push(TagSampleRow {
                channel: ch.clone(),
                label: label.clone(),
                time_ns: s.time_ns,
                time: fti(s.time_ns, ts),
                value: format_tag_value(value),
                value_num: value,
                prefs: prefs.clone(),
                core: s.core.clone(),
            });
        }
    }
    rows.sort_by(|a, b| b.value_num.total_cmp(&a.value_num).then(a.time_ns.cmp(&b.time_ns)));
    rows
}
