//! Trace data model (port of the dataclasses + `BtfTrace` in parser.py).

use indexmap::IndexMap;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

pub type Sym = Arc<str>;

/// One contiguous execution slice of a task on a core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSegment {
    pub task: Sym,
    pub start: i64,
    pub end: i64,
    pub core: Sym,
}

impl TaskSegment {
    #[inline]
    pub fn dur(&self) -> i64 {
        self.end - self.start
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MigrationEvent {
    pub ns: i64,
    pub merge_key: String,
    pub from_core: String,
    pub to_core: String,
    pub gap_ns: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct StiEvent {
    pub time: i64,
    pub core: Sym,
    pub target: Sym,
    pub event: Sym,
    pub note: Sym,
    /// For a mutex, sem or queue event right after a task switch, in the same
    /// tick: the task switched in, as only the order in the file tells.
    #[serde(skip)]
    pub runner: Sym,
}

#[derive(Clone, Debug, Serialize)]
pub struct IntervalInstance {
    pub id: String,
    pub start_ns: i64,
    pub stop_ns: i64,
    pub start_core: String,
    pub stop_core: String,
    pub task_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TagSample {
    pub channel: String,
    pub time_ns: i64,
    pub value: f64,
    pub core: String,
    pub raw_value: String,
    pub raw_uint32: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PriorityEpisode {
    pub mk: String,
    pub task_label: String,
    pub base_pri: i64,
    pub peak_pri: i64,
    pub start_ns: i64,
    pub stop_ns: i64,
    pub inherited: bool,
    pub inversion_suspect: bool,
    pub medium_tasks: Vec<String>,
    pub pattern: String,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct IntervalMarkerRow {
    /// (time, is_start)
    pub events: Vec<(i64, bool)>,
    pub times: Vec<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncHold {
    pub start_ns: i64,
    pub stop_ns: i64,
    pub duration_ns: i64,
    pub holder_mk: Option<String>,
    pub holder_label: String,
    pub take_core: String,
    pub give_core: String,
    pub signal: bool,
    pub span_kind: &'static str,
    pub cross_task: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncIssue {
    pub kind: String,
    pub severity: &'static str,
    pub time_ns: i64,
    pub core: String,
    pub task_mk: Option<String>,
    pub task_label: String,
    pub detail: String,
    /// Filled when flattened into `BtfTrace::sync_issues`.
    pub obj_key: Option<String>,
    pub ptr: String,
    pub kind_label: String,
    pub objects: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncObject {
    pub key: String,
    pub kind: String,
    pub ptr: String,
    pub create_ns: Option<i64>,
    pub delete_ns: Option<i64>,
    pub holds: Vec<SyncHold>,
    pub issues: Vec<SyncIssue>,
    pub waiters: BTreeSet<String>,
    pub max_nest: usize,
    pub generation: u32,
    pub post_create_gives: u32,
}

/// Another number for each trace. Its address does not do as a key: a trace
/// opened after another was closed often gets the same one.
pub struct TraceId(u64);

impl Default for TraceId {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        TraceId(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

/// Parsed result of a .btf file (`BtfTrace`).
#[derive(Default)]
pub struct BtfTrace {
    pub id: TraceId,
    pub path: String,
    pub time_scale: String,
    /// Ordered merge-key list (task view rows).
    pub tasks: Vec<String>,
    pub segments: Vec<TaskSegment>,
    pub sti_events: Vec<StiEvent>,
    pub sti_channels: Vec<String>,
    pub sti_events_by_target: IndexMap<String, Vec<StiEvent>>,
    pub time_min: i64,
    pub time_max: i64,
    pub meta: IndexMap<String, String>,
    pub seg_map_by_merge_key: IndexMap<String, Vec<TaskSegment>>,
    pub core_names: Vec<String>,
    pub core_segs: IndexMap<String, Vec<TaskSegment>>,
    pub core_task_order: IndexMap<String, Vec<String>>,
    pub core_task_segs: IndexMap<String, IndexMap<String, Vec<TaskSegment>>>,
    pub task_repr: IndexMap<String, String>,

    pub seg_start_by_merge_key: HashMap<String, Vec<i64>>,
    pub core_seg_starts: HashMap<String, Vec<i64>>,
    pub core_task_seg_starts: HashMap<String, HashMap<String, Vec<i64>>>,
    pub sti_starts_by_target: HashMap<String, Vec<i64>>,

    pub seg_lod_timescale_per_px: f64,
    pub seg_lod_by_merge_key: HashMap<String, Vec<TaskSegment>>,
    pub seg_lod_starts_by_merge_key: HashMap<String, Vec<i64>>,
    pub seg_lod_ultra_timescale_per_px: f64,
    pub seg_lod_ultra_by_merge_key: HashMap<String, Vec<TaskSegment>>,
    pub seg_lod_ultra_starts_by_merge_key: HashMap<String, Vec<i64>>,
    pub core_seg_lod: HashMap<String, Vec<TaskSegment>>,
    pub core_seg_lod_starts: HashMap<String, Vec<i64>>,
    pub core_seg_lod_ultra: HashMap<String, Vec<TaskSegment>>,
    pub core_seg_lod_ultra_starts: HashMap<String, Vec<i64>>,
    pub core_task_seg_lod: HashMap<String, HashMap<String, Vec<TaskSegment>>>,
    pub core_task_seg_lod_starts: HashMap<String, HashMap<String, Vec<i64>>>,
    pub core_task_seg_lod_ultra: HashMap<String, HashMap<String, Vec<TaskSegment>>>,
    pub core_task_seg_lod_ultra_starts: HashMap<String, HashMap<String, Vec<i64>>>,

    pub task_create_times: IndexMap<String, i64>,
    pub task_create_repr: IndexMap<String, String>,
    /// Filled by [`crate::ai::task_alias::trace_task_names`].
    pub task_names: std::sync::OnceLock<Vec<String>>,
    pub tick_sti_times: Vec<i64>,
    pub tick_sti_counts: Vec<Option<i64>>,
    pub sti_event_times: Vec<i64>,
    pub migrations: Vec<MigrationEvent>,
    pub migrations_by_mk: IndexMap<String, Vec<MigrationEvent>>,
    pub migration_times: Vec<i64>,
    pub migrated_mks: HashSet<String>,
    pub task_cpu_ns: IndexMap<String, i64>,
    pub sched_ctx_switches: i64,
    pub sched_core_gaps: Vec<i64>,

    pub interval_instances: Vec<IntervalInstance>,
    pub interval_ids: Vec<String>,
    pub interval_instances_by_id: IndexMap<String, Vec<IntervalInstance>>,
    pub interval_instances_culled_by_id: IndexMap<String, Vec<IntervalInstance>>,
    pub core_util_pct: IndexMap<String, f64>,
    pub interval_marker_by_id: IndexMap<String, IntervalMarkerRow>,
    pub interval_unmatched_starts: usize,
    pub interval_unmatched_stops: usize,
    pub open_at_end_tasks: HashSet<String>,
    pub tag_channels: Vec<String>,
    pub tag_samples_by_channel: IndexMap<String, Vec<TagSample>>,
    /// `tag_representations`: how the user wants to see each tag channel, in
    /// the order they were set. The only part that changes after parsing.
    pub tag_representations: std::sync::RwLock<IndexMap<String, crate::plot::misc::TagPrefs>>,
    pub task_base_priority: IndexMap<String, i64>,
    pub priority_episodes: Vec<PriorityEpisode>,
    pub priority_episodes_by_mk: IndexMap<String, Vec<PriorityEpisode>>,
    pub has_priority_instrumentation: bool,
    pub sync_objects: IndexMap<String, SyncObject>,
    pub sync_issues: Vec<SyncIssue>,
    pub has_sync_object_instrumentation: bool,
    /// Merge key -> times of migrations of a mutex holder while it held the mutex
    /// across cores. The time alone would also match other tasks migrating at
    /// that tick. Ask with [`BtfTrace::is_lock_bounce`].
    pub lock_bounce_migration_ns: HashMap<String, HashSet<i64>>,
    pub task_affinity_mask: IndexMap<String, i64>,
}

impl BtfTrace {
    pub fn is_lock_bounce(&self, mk: &str, ns: i64) -> bool {
        self.lock_bounce_migration_ns.get(mk).is_some_and(|times| times.contains(&ns))
    }

    /// What to keep results of this trace under; never 0.
    pub fn uid(&self) -> u64 {
        self.id.0
    }

    pub fn span(&self) -> i64 {
        (self.time_max - self.time_min).max(0)
    }

    /// Display label for a merge key (`task_repr` → `_task_display_name`).
    pub fn task_label(&self, mk: &str) -> String {
        let raw = self
            .task_repr
            .get(mk)
            .or_else(|| self.task_create_repr.get(mk))
            .map(|s| s.as_str())
            .unwrap_or(mk);
        crate::names::task_display_name(raw)
    }

    pub fn is_multi_core(&self) -> bool {
        self.core_names.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trace_has_its_own_id() {
        let first = BtfTrace::default().uid();
        assert!(first > 0 && BtfTrace::default().uid() > first);
    }
}
