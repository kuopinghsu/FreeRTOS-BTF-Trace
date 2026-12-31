//! Migration & Corridor Inspector model (`parser.py`
//! `_build_corridor_inspector_model` and friends): directed core-to-core
//! migration corridors with time bins, per-task breakdown, path metrics,
//! filters, overview / evidence cards, analysis scope and the chord layout.
//!
//! Field names follow the Python dict keys. Every function must match Python
//! exactly (`tools/corridor_parity.sh`).

pub mod chord;
mod model;

pub use model::*;

/// One task's share of a corridor (`task_rows` entries).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CorridorTask {
    pub mk: String,
    pub label: String,
    pub task_id: Option<i64>,
    pub count: i64,
    pub bounces: i64,
    pub bounce_pct: f64,
    pub share_pct: f64,
    pub bins: Vec<i64>,
    pub bounce_bins: Vec<i64>,
    pub ping_pong: i64,
    pub dwells: Vec<i64>,
    pub short_dwells: i64,
}

/// One directed corridor (`all_corridors` entries). `primary_task` is
/// `tasks.first()`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corridor {
    pub from_core: String,
    pub to_core: String,
    pub label: String,
    pub count: i64,
    pub bounces: i64,
    pub bounce_pct: f64,
    pub handoff_count: i64,
    pub handoff_pct: f64,
    pub ping_pong: i64,
    pub ping_pong_pct: f64,
    pub median_dwell_ns: i64,
    pub short_dwell_share: f64,
    pub avg_gap_ns: i64,
    pub rate_per_s: f64,
    pub net: i64,
    pub rev_count: i64,
    pub bins: Vec<i64>,
    pub bounce_bins: Vec<i64>,
    pub tasks: Vec<CorridorTask>,
    pub peak_bin: usize,
    pub peak_count: i64,
}

impl Corridor {
    pub fn primary_task(&self) -> Option<&CorridorTask> {
        self.tasks.first()
    }
    pub fn key(&self) -> (String, String) {
        (self.from_core.clone(), self.to_core.clone())
    }
}

/// `_corridor_groups_by_source` entry (large-core tree).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CorridorGroup {
    pub source: String,
    pub label: String,
    pub count: i64,
    pub corridors: Vec<Corridor>,
}

/// `core_stats` entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoreStat {
    pub core: String,
    pub out: i64,
    pub inn: i64,
    pub net: i64,
    /// `(mk, label, count)`, at most 3.
    pub top_tasks: Vec<(String, String, i64)>,
}

/// `hotspot`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hotspot {
    pub score: i64,
    pub from_core: String,
    pub to_core: String,
    pub label: String,
    pub count: i64,
    pub bounces: i64,
    pub bounce_pct: f64,
    pub peak_bin: usize,
    pub task: Option<CorridorTask>,
    pub summary: String,
}

/// `_build_corridor_inspector_model(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectorModel {
    pub cores: Vec<String>,
    pub corridors: Vec<Corridor>,
    pub all_corridors: Vec<Corridor>,
    pub groups: Vec<CorridorGroup>,
    pub group_by_source: bool,
    pub top_pct: i64,
    pub time_bins: usize,
    pub t_min: i64,
    pub t_max: i64,
    pub bin_w: f64,
    pub max_bin: i64,
    /// `matrix.grid` (all migrations, `cores × cores`).
    pub grid: Vec<Vec<i64>>,
    /// `filtered_matrix.grid` (only the kept corridors).
    pub filtered_grid: Vec<Vec<i64>>,
    pub core_stats: Vec<CoreStat>,
    pub hotspot: Option<Hotspot>,
    pub has_data: bool,
}

/// `_inspector_analysis_scope(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnalysisScope {
    /// Resolved mode: `full`, `viewport` or `cursor`.
    pub mode: String,
    pub lo: Option<i64>,
    pub hi: Option<i64>,
    pub n_cursors: usize,
    pub can_cursor: bool,
    pub cursor_disabled_reason: String,
    pub label: String,
    pub detail: String,
    pub unit: String,
    pub scoped: bool,
}

/// `_classify_corridor_concern(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Concern {
    pub id: String,
    pub label: String,
    pub detail: String,
}

/// `_corridor_load_balance_status(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadBalanceStatus {
    pub label: String,
    pub zone: Option<String>,
    pub score: Option<f64>,
}

/// `_build_corridor_overview(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub scope_label: String,
    pub load_balance: String,
    pub migrations: i64,
    pub migration_rate_label: String,
    /// `(mk, label, count)`.
    pub most_affected_task: Option<(String, String, i64)>,
    pub most_affected_share: f64,
    pub hottest_path: String,
    pub main_concern: String,
    pub main_concern_detail: String,
    pub headline: String,
    pub evaluated: bool,
}

/// `_build_corridor_evidence(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evidence {
    pub title: String,
    pub lines: Vec<(String, String)>,
    pub assessment: String,
    pub direct: String,
    pub correlated: String,
    pub limitation: String,
    pub task: Option<CorridorTask>,
    pub concern: Concern,
}

/// Python `_CORRIDOR_HANDOFF_HATCH_PCT`, `_INSPECTOR_FULL_VIEW_RATIO`.
pub const HANDOFF_HATCH_PCT: f64 = 15.0;
pub const INSPECTOR_FULL_VIEW_RATIO: f64 = 0.92;

/// `_MIGRATION_PING_PONG_WINDOW` (trace units).
pub use crate::stats::sched::MIGRATION_PING_PONG_WINDOW;
/// `_CORRIDOR_SHORT_DWELL_MS`.
pub const SHORT_DWELL_MS: i64 = 1;
/// `_CORRIDOR_TOP_N_OPTIONS` (0 = all).
pub const TOP_N_OPTIONS: [i64; 4] = [5, 10, 25, 0];
/// `_CORRIDOR_SORT_KEYS`.
pub const SORT_KEYS: [&str; 8] = [
    "rate", "pingpong", "dwell", "handoff", "share", "count", "net", "label",
];
/// `_CORRIDOR_TREE_COLS`: path-table `(key, header)`, Core path first.
pub const TREE_COLS: [(&str, &str); 8] = [
    ("label", "Core path"),
    ("rate", "Rate"),
    ("count", "Count"),
    ("pingpong", "Ping"),
    ("dwell", "Dwell"),
    ("handoff", "Handoff"),
    ("net", "Net"),
    ("share", "Share"),
];
/// `_CORRIDOR_TREE_TIPS` (header tooltips, same order as `TREE_COLS`).
pub const TREE_TIPS: [(&str, &str); 8] = [
    ("label", "Sort by Core path"),
    ("rate", "Sort by Migration rate"),
    ("count", "Sort by Migrations"),
    ("pingpong", "Sort by Ping-pong"),
    ("dwell", "Sort by Short dwell"),
    ("handoff", "Sort by Handoff"),
    ("net", "Sort by Net flow"),
    ("share", "Sort by Task share"),
];
/// `_CI_SPLIT_RATIO`: Core path | heatmap | Topology panes (1:2:1).
pub const CI_SPLIT_RATIO: [i64; 3] = [1, 2, 1];
/// `_CI_SPLIT_PANE_MIN`, `_CI_TREE_COL_MIN`, `_CI_TREE_NAME_W`, `_CI_TREE_NUM_W` (px).
pub const CI_SPLIT_PANE_MIN: i64 = 160;
pub const CI_TREE_COL_MIN: i64 = 40;
pub const CI_TREE_NAME_W: i64 = 140;
pub const CI_TREE_NUM_W: i64 = 56;

#[cfg(test)]
mod tests;
