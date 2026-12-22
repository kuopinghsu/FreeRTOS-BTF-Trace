#!/usr/bin/env python3
"""Emit the same parity JSON summary as `btf-dump` using the Python parser.

Usage: python3 tools/parity_dump.py <trace>
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "BTFViewer"))
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.parser import _parse_btf  # noqa: E402


def segs(v):
    return [[s.task, s.start, s.end, s.core] for s in v]


def main(path):
    t = _parse_btf(path)
    h = 1469598103934665603
    for s in t.segments:
        for b in f"{s.task}|{s.start}|{s.end}|{s.core};".encode():
            h ^= b
            h = (h * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    r = lambda x: round(x * 1e6) / 1e6
    out = {
        "time_scale": t.time_scale,
        "time_min": t.time_min,
        "time_max": t.time_max,
        "meta": t.meta,
        "tasks": t.tasks,
        "n_segments": len(t.segments),
        "segments_fnv": f"{h:016x}",
        "first_segments": segs(t.segments[:50]),
        "n_sti": len(t.sti_events),
        "sti_channels": t.sti_channels,
        "core_names": t.core_names,
        "core_task_order": t.core_task_order,
        "core_seg_counts": {k: len(v) for k, v in sorted(t.core_segs.items())},
        "task_repr": t.task_repr,
        "seg_counts_by_mk": {k: len(v) for k, v in sorted(t.seg_map_by_merge_key.items())},
        "lod_counts_by_mk": {k: len(v) for k, v in sorted(t.seg_lod_by_merge_key.items())},
        "lod_ultra_counts_by_core": {k: len(v) for k, v in sorted(t.core_seg_lod_ultra.items())},
        "task_create_times": t.task_create_times,
        "n_ticks": len(t.tick_sti_times),
        "tick_counts_head": t.tick_sti_counts[:20],
        "n_migrations": len(t.migrations),
        "migrations_head": [[m.ns, m.merge_key, m.from_core, m.to_core, m.gap_ns] for m in t.migrations[:30]],
        "interval_ids": t.interval_ids,
        "n_interval_instances": len(t.interval_instances),
        "interval_culled_counts": {k: len(v) for k, v in sorted(t.interval_instances_culled_by_id.items())},
        "interval_unmatched": [t.interval_unmatched_starts, t.interval_unmatched_stops],
        "core_util_pct": {k: r(v) for k, v in sorted(t.core_util_pct.items())},
        "open_at_end": sorted(t.open_at_end_tasks),
        "tag_channels": t.tag_channels,
        "tag_counts": {k: len(v) for k, v in sorted(t.tag_samples_by_channel.items())},
        "task_base_priority": t.task_base_priority,
        "priority_episodes": [[e.mk, e.task_label, e.base_pri, e.peak_pri, e.start_ns, e.stop_ns,
                               e.inherited, e.inversion_suspect, e.pattern, e.truncated]
                              for e in t.priority_episodes],
        "sync_object_keys": list(t.sync_objects.keys()),
        "sync_hold_counts": [len(o["holds"]) for o in t.sync_objects.values()],
        "sync_issues": [[i["time_ns"], i["kind"], i.get("obj_key"), i.get("detail")] for i in t.sync_issues],
        "lock_bounce": sorted(t.lock_bounce_migration_ns),
        "task_cpu_ns": t.task_cpu_ns,
        "sched_ctx_switches": t.sched_ctx_switches,
        "sched_gap_sum": sum(t.sched_core_gaps),
    }
    print(json.dumps(out, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main(sys.argv[1])
