//! Trace Compare — port of `parser._build_trace_compare_rows` (+ helpers),
//! `ux_explore.compare_*`, `compare_evidence.py`, `parser._build_compare_csv`
//! and `parser._build_compare_html`.
//!
//! CONTRACT: the viewer's Trace Compare dialog builds against the public items
//! below. Keep every public name, field and signature; add private helpers or
//! extra public items freely. The implementations live in the submodules.
use crate::model::BtfTrace;
use indexmap::IndexMap;

mod build;
pub(crate) use build::trace_summary_snapshot;
pub mod cli;
pub(crate) mod export;
pub mod pyfmt;
pub mod ux;
#[cfg(test)]
mod tests;

/// One Trace Compare table cell — the Python row value before `str()`.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// Evidence `cores` lists.
    List(Vec<String>),
}

impl Cell {
    pub fn s(v: impl Into<String>) -> Cell {
        Cell::Str(v.into())
    }

    /// Python `str(value)` — the text a Qt compare table shows.
    pub fn text(&self) -> String {
        match self {
            Cell::None => "None".into(),
            Cell::Bool(b) => if *b { "True" } else { "False" }.into(),
            Cell::Int(i) => i.to_string(),
            Cell::Float(f) => pyfmt::py_float_repr(*f),
            Cell::Str(s) => s.clone(),
            Cell::List(v) => pyfmt::list_repr(v),
        }
    }

    /// Python truthiness of the raw value.
    pub fn truthy(&self) -> bool {
        match self {
            Cell::None => false,
            Cell::Bool(b) => *b,
            Cell::Int(i) => *i != 0,
            Cell::Float(f) => *f != 0.0,
            Cell::Str(s) => !s.is_empty(),
            Cell::List(v) => !v.is_empty(),
        }
    }

    /// Python `str(value or "")`.
    pub fn truthy_text(&self) -> String {
        if self.truthy() {
            self.text()
        } else {
            String::new()
        }
    }

    /// `ux_explore.compare_cell_sort_key(value)`.
    pub fn sort_key(&self) -> SortKey {
        match self {
            Cell::Bool(b) => SortKey::Str(if *b { "true" } else { "false" }.into()),
            Cell::Int(i) => SortKey::Num(*i as f64),
            Cell::Float(f) => SortKey::Num(if f.is_finite() { *f } else { f64::NEG_INFINITY }),
            _ => {
                let text = self.truthy_text();
                if let Some((signed, _)) = ux::parse_signed_delta(&text) {
                    return SortKey::Num(signed);
                }
                let s = pyfmt::strip(&text);
                if s.is_empty() || s == "—" || s == "–" || s == "-" {
                    SortKey::Num(f64::NEG_INFINITY)
                } else {
                    SortKey::Str(pyfmt::lower(s))
                }
            }
        }
    }
}

/// A `_StatsSortItem` sort key: numeric, or a lower-cased string.
#[derive(Clone, Debug, PartialEq)]
pub enum SortKey {
    Num(f64),
    Str(String),
}

impl SortKey {
    /// `_StatsSortItem.__lt__`: numeric when both keys are numbers, else
    /// `str(a).lower() < str(b).lower()` (Python `str()` of a float key).
    pub fn lt(&self, other: &SortKey) -> bool {
        match (self, other) {
            (SortKey::Num(a), SortKey::Num(b)) => a < b,
            _ => self.py_str() < other.py_str(),
        }
    }

    fn py_str(&self) -> String {
        match self {
            SortKey::Num(f) => pyfmt::lower(&pyfmt::py_float_repr(*f)),
            SortKey::Str(s) => pyfmt::lower(s),
        }
    }
}

pub type Rows = Vec<Vec<Cell>>;

/// `{label, a, b}` chart input (`evidence['_charts'][key]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairItem {
    pub label: String,
    pub a: f64,
    pub b: f64,
}

/// `tables["shape"]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub cores_a: usize,
    pub cores_b: usize,
    pub task_names_a: Vec<String>,
    pub task_names_b: Vec<String>,
    pub span_a_ns: i64,
    pub span_b_ns: i64,
    /// Unit of the raw times in the evidence tables (the finer of the two).
    pub time_scale: String,
}

/// One `compare_analysis_tables(...)["shared_patterns"]` entry (raw values).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SharedPattern {
    pub fields: IndexMap<String, Cell>,
}

/// The dict `_build_trace_compare_rows` returns.
#[derive(Clone, Debug, Default)]
pub struct CompareTables {
    pub summary: Rows,
    pub top: Rows,
    pub core_util: Rows,
    pub migrations: Rows,
    pub execution: Rows,
    pub blocking: Rows,
    pub inter_arrival: Rows,
    pub preemption: Rows,
    pub sync: Rows,
    pub response: Rows,
    pub mutex_block: Rows,
    pub shared_patterns: Vec<SharedPattern>,
    pub trends: Rows,
    /// `evidence[key]` raw rows for every COMPARE_EVIDENCE key, in that order.
    pub evidence: IndexMap<String, Rows>,
    /// `evidence['_charts'][key]`: top, core_util, execution, blocking,
    /// inter_arrival, mutex_block.
    pub charts: IndexMap<String, Vec<PairItem>>,
    pub shape: Shape,
}

/// One `compare_evidence.COMPARE_EVIDENCE` entry.
#[derive(Clone, Copy, Debug)]
pub struct EvidenceSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub page: &'static str,
    pub headers: &'static [&'static str],
}

pub const COMPARE_EVIDENCE: [EvidenceSpec; 6] = [
    EvidenceSpec {
        key: "task_presence",
        title: "New / Missing Tasks",
        page: "summary",
        headers: &["Task", "Present in A", "Present in B", "CPU A", "CPU B", "Runs A", "Runs B", "Notes"],
    },
    EvidenceSpec {
        key: "relative_changes",
        title: "Largest Relative Changes",
        page: "summary",
        headers: &["Metric / Task", "Baseline A", "Candidate B", "Absolute Δ", "Relative Δ %", "Direction"],
    },
    EvidenceSpec {
        key: "core_distribution",
        title: "Core Distribution Change",
        page: "migrations",
        headers: &["Task", "Cores A", "Cores B", "Primary A", "Primary B", "Distribution Δ"],
    },
    EvidenceSpec {
        key: "migration_concentration",
        title: "Migration Concentration",
        page: "migrations",
        headers: &["Task", "Migr A", "Migr B", "Share A %", "Share B %", "Share Δ"],
    },
    EvidenceSpec {
        key: "timing_change_candidates",
        title: "Timing Change Candidates",
        page: "response",
        headers: &["Task", "Execution Max Δ", "Blocking Max Δ", "Response P99 Δ", "Migration Δ", "Reason to inspect"],
    },
    EvidenceSpec {
        key: "trace_comparability",
        title: "Trace Quality / Comparability",
        page: "summary",
        headers: &["Item", "Baseline A", "Candidate B", "Difference", "Compare Risk"],
    },
];

pub const COMPARE_DELTA_FORMULA: &str = "Δ = Baseline A − Candidate B (positive means A is larger). — = unavailable (not zero). pp = percentage points.";
pub const COMPARE_METRIC_GLOSSARY: &str = "STI = software trace item; σ = util stddev; Dwell = avg on-CPU slice; Ping = A↔B core ping-pong; P99 = 99th percentile; /tick = per TICK period.";
pub const COMPARE_NOTE_SIGMA: &str = "σ = util stddev.";
pub const COMPARE_NOTE_MIGRATION: &str = "Dwell = avg on-CPU slice; Ping = A↔B core ping-pong; /tick = per TICK period.";
pub const COMPARE_NOTE_STI: &str = "STI = software trace item.";
pub const COMPARE_NOTE_P99: &str = "P99 = 99th percentile.";

/// `compare_evidence.format_evidence_cell(key, value, column)`.
pub fn format_evidence_cell(key: &str, v: &Cell, column: usize) -> String {
    let num = |x: f64| {
        let percent = (key == "task_presence" && (column == 3 || column == 4))
            || (key == "relative_changes" && column == 4)
            || (key == "migration_concentration" && column >= 3);
        if percent {
            return pyfmt::fixed(x, 1);
        }
        // `g` alone keeps six digits: 1234567 would become 1.23457e+06.
        if x.fract() == 0.0 {
            pyfmt::fixed(x + 0.0, 0) // "0" for -0.0
        } else if x.abs() >= 1000.0 {
            let text = pyfmt::fixed(x, 3);
            if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').into() } else { text }
        } else {
            pyfmt::g(x)
        }
    };
    match v {
        Cell::None => if key == "relative_changes" && column == 4 { "new" } else { "—" }.into(),
        Cell::List(l) => {
            if l.is_empty() {
                "—".into()
            } else {
                l.join(", ")
            }
        }
        Cell::Bool(b) => if *b { "Yes" } else { "No" }.into(),
        Cell::Int(i) => num(*i as f64),
        Cell::Float(f) => num(*f),
        Cell::Str(s) => s.clone(),
    }
}

/// `parser._build_trace_compare_rows(...)`. `deadlines`: task display name →
/// deadline ns (the Statistics panel's `_task_deadlines_ns`).
#[allow(clippy::too_many_arguments)]
pub fn build_trace_compare_rows(
    a: &BtfTrace,
    b: &BtfTrace,
    lo_a: Option<i64>,
    hi_a: Option<i64>,
    lo_b: Option<i64>,
    hi_b: Option<i64>,
    deadlines: &IndexMap<String, i64>,
    row_limit: Option<usize>,
    top_limit: Option<usize>,
) -> CompareTables {
    build::build(a, b, lo_a, hi_a, lo_b, hi_b, deadlines, row_limit, top_limit)
}

/// `_compare_trend_table_rows(cross_trace_trends([{name, snap:
/// _trace_summary_snapshot(trace, lo, hi)} ...]))` — the dialog's
/// `_current_trend_rows` over every open tab (`name` = file basename).
pub fn current_trend_rows(tabs: &[(String, &BtfTrace, Option<i64>, Option<i64>)]) -> Rows {
    build::current_trend_rows(tabs)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotableRow {
    pub status: String,
    pub label: String,
    pub metric: String,
    pub a: String,
    pub b: String,
    pub delta: String,
    pub change: String,
    pub signed: f64,
    pub kind: String,
    pub section: String,
    pub task: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotableBullet {
    pub label: String,
    pub change: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    pub file: String,
    /// `_compare_summary_pair(tables, "Span")` cell text ("" when absent).
    pub span: String,
    pub tick_mode: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    pub regressions: usize,
    pub improvements: usize,
    pub significant: usize,
    pub warnings: usize,
    pub comparability: usize,
}

/// `compare_investigate_target(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InvestigateTarget {
    pub section_id: String,
    pub task: String,
    pub label: String,
    pub section_label: String,
}

/// `compare_notable_changes(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notable {
    pub verdict: String,
    pub verdict_label: String,
    pub verdict_tone: String,
    pub verdict_bullets: Vec<NotableBullet>,
    pub comparable: bool,
    pub comparability_warnings: Vec<String>,
    pub identity_a: Identity,
    pub identity_b: Identity,
    pub cards: Cards,
    pub rows: Vec<NotableRow>,
    /// The largest of each kind, also when `rows` has no room for them.
    pub regressions: Vec<NotableRow>,
    pub improvements: Vec<NotableRow>,
    pub warnings: Vec<String>,
    pub next_investigation: String,
    pub small_omitted_count: usize,
    pub investigate: InvestigateTarget,
}

pub fn compare_notable_changes(t: &CompareTables, limit: usize, name_a: &str, name_b: &str) -> Notable {
    ux::compare_notable_changes(t, limit, name_a, name_b)
}

/// `compare_summary_strip(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strip {
    /// (label, delta)
    pub headline: Vec<(String, String)>,
    pub regressions: Vec<NotableRow>,
    pub improvements: Vec<NotableRow>,
    pub notable: Notable,
    pub warnings: Vec<String>,
    pub why: String,
}

pub fn compare_summary_strip(t: &CompareTables, limit: usize, name_a: &str, name_b: &str) -> Strip {
    ux::compare_summary_strip(t, limit, name_a, name_b)
}

/// A `_CompareBarChart` row (union of the chart-row dicts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartRow {
    pub label: String,
    pub a: f64,
    pub b: f64,
    /// The `cand` key (p99 / summary rows); `None` when the dict has none.
    pub cand: Option<f64>,
    /// Numeric `delta` (migration heatmap rows), else 0.
    pub delta: f64,
    pub change: String,
    pub status: String,
}

/// `compare_core_util_chart_rows(tables)`.
pub fn compare_core_util_chart_rows(t: &CompareTables) -> Vec<ChartRow> {
    ux::compare_core_util_chart_rows(t)
}

/// `compare_p99_delta_chart_rows(tables, limit)`.
pub fn compare_p99_delta_chart_rows(t: &CompareTables, limit: usize) -> Vec<ChartRow> {
    ux::compare_p99_delta_chart_rows(t, limit)
}

/// `compare_summary_change_bar_rows(tables, limit)`.
pub fn compare_summary_change_bar_rows(t: &CompareTables, limit: usize) -> Vec<ChartRow> {
    ux::compare_summary_change_bar_rows(t, limit)
}

/// `compare_migration_heatmap_rows(rows, limit)`.
pub fn compare_migration_heatmap_rows(rows: &Rows, limit: usize) -> Vec<ChartRow> {
    ux::compare_migration_heatmap_rows(rows, limit)
}

/// `stats._paired_bar_items(items, limit=…, sort_by_delta=…)` on chart items.
pub fn paired_bar_items(items: &[PairItem], limit: usize, sort_by_delta: bool) -> Vec<ChartRow> {
    ux::paired_bar_items(items, limit, sort_by_delta)
}

/// `filter_compare_migration_rows(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigView {
    pub headers: Vec<String>,
    pub rows: Rows,
    pub families: Vec<String>,
    pub shown: usize,
    pub total: usize,
}

pub fn filter_compare_migration_rows(
    rows: &Rows,
    view: &str,
    filt: &str,
    family: &str,
    limit: usize,
    sort_by: &str,
) -> MigView {
    ux::filter_compare_migration_rows(rows, view, filt, family, limit, sort_by)
}

/// `parser._build_compare_csv(name_a, name_b, scope_enabled, tables, list_limit)`:
/// `list_limit` cuts the long tables; the Overview still counts all rows of `t`.
pub fn build_compare_csv(name_a: &str, name_b: &str, scope_enabled: bool, t: &CompareTables, list_limit: Option<usize>) -> String {
    export::build_compare_csv(name_a, name_b, scope_enabled, t, list_limit)
}

/// `parser._build_compare_html(name_a, name_b, scope_enabled, tables)`.
pub fn build_compare_html(name_a: &str, name_b: &str, scope_enabled: bool, t: &CompareTables) -> String {
    export::build_compare_html(name_a, name_b, scope_enabled, t)
}
