//! Canonical JSON summary used by the Python↔Rust parser parity test
//! (`tools/parity_dump.py` emits the same shape from the Python parser).

use crate::model::BtfTrace;
use serde_json::{json, Value};

fn seg_list(v: &[crate::TaskSegment]) -> Value {
    Value::Array(
        v.iter()
            .map(|s| json!([&*s.task, s.start, s.end, &*s.core]))
            .collect(),
    )
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}

pub fn trace_summary(t: &BtfTrace) -> Value {
    let mut seg_hash: u64 = 1469598103934665603;
    for s in &t.segments {
        for b in format!("{}|{}|{}|{};", s.task, s.start, s.end, s.core).bytes() {
            seg_hash ^= b as u64;
            seg_hash = seg_hash.wrapping_mul(1099511628211);
        }
    }
    let round = |x: f64| (x * 1e6).round() / 1e6;
    json!({
        "time_scale": t.time_scale,
        "time_min": t.time_min,
        "time_max": t.time_max,
        "meta": t.meta,
        "tasks": t.tasks,
        "n_segments": t.segments.len(),
        "segments_fnv": format!("{:016x}", seg_hash),
        "first_segments": seg_list(&t.segments[..t.segments.len().min(50)]),
        "n_sti": t.sti_events.len(),
        "sti_channels": t.sti_channels,
        "core_names": t.core_names,
        "core_task_order": t.core_task_order,
        "core_seg_counts": t.core_segs.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "task_repr": t.task_repr,
        "seg_counts_by_mk": t.seg_map_by_merge_key.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "lod_counts_by_mk": t.seg_lod_by_merge_key.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "lod_ultra_counts_by_core": t.core_seg_lod_ultra.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "task_create_times": t.task_create_times,
        "n_ticks": t.tick_sti_times.len(),
        "tick_counts_head": t.tick_sti_counts.iter().take(20).collect::<Vec<_>>(),
        "n_migrations": t.migrations.len(),
        "migrations_head": t.migrations.iter().take(30).map(|m| json!([m.ns, m.merge_key, m.from_core, m.to_core, m.gap_ns])).collect::<Vec<_>>(),
        "interval_ids": t.interval_ids,
        "n_interval_instances": t.interval_instances.len(),
        "interval_culled_counts": t.interval_instances_culled_by_id.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "interval_unmatched": [t.interval_unmatched_starts, t.interval_unmatched_stops],
        "core_util_pct": t.core_util_pct.iter().map(|(k, v)| (k.clone(), round(*v))).collect::<std::collections::BTreeMap<_,_>>(),
        "open_at_end": sorted(t.open_at_end_tasks.iter().cloned().collect()),
        "tag_channels": t.tag_channels,
        "tag_counts": t.tag_samples_by_channel.iter().map(|(k, v)| (k.clone(), v.len())).collect::<std::collections::BTreeMap<_,_>>(),
        "task_base_priority": t.task_base_priority,
        "priority_episodes": t.priority_episodes.iter().map(|e| json!([e.mk, e.task_label, e.base_pri, e.peak_pri, e.start_ns, e.stop_ns, e.inherited, e.inversion_suspect, e.pattern, e.truncated])).collect::<Vec<_>>(),
        "sync_object_keys": t.sync_objects.keys().collect::<Vec<_>>(),
        "sync_hold_counts": t.sync_objects.values().map(|o| o.holds.len()).collect::<Vec<_>>(),
        "sync_issues": t.sync_issues.iter().map(|i| json!([i.time_ns, i.kind, i.obj_key, i.detail])).collect::<Vec<_>>(),
        "lock_bounce": sorted(t.lock_bounce_migration_ns.iter().flat_map(|(mk, v)| v.iter().map(move |ns| (mk, *ns))).collect()),
        "task_cpu_ns": t.task_cpu_ns,
        "sched_ctx_switches": t.sched_ctx_switches,
        "sched_gap_sum": t.sched_core_gaps.iter().sum::<i64>(),
    })
}
