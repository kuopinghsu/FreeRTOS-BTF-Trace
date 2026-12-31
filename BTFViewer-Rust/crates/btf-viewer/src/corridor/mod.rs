//! Migration & Corridor Inspector (`_CorridorInspectorDialog`): overview
//! card, toolbar (scope / show / handoff / direction / task filter), scope
//! banner, filter status, three-pane workspace (core-path tree | time-bin
//! heatmap | Topology mini-chord / Path info) and the AI footer.
//!
//! Data comes from `btf_core::corridor`; the main window applies the
//! timeline side effects ([`InspectorEvent`]).

pub mod chord_view;

use crate::compare_dialog::{elide_f, qt_text};
use crate::fonts::px;
use crate::notebook_dialog::{adv, bld, edit_row, label_h, line_edit_text, paint_wrapped, placeholder_color, qt_scroll_in, reg, semi, text_at, wrap_galley};
use crate::theme::{mix, readable_on, row_h, text_on, with_alpha, Tokens, R_LG, R_MD, R_SM};
use btf_core::corridor::{
    self as cor, AnalysisScope, Corridor, CorridorGroup, CorridorTask, InspectorModel,
};
use btf_core::model::BtfTrace;
use btf_core::timefmt::format_time;
use chord_view::{ChordEvent, ChordView};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashSet;
use std::sync::Arc;

/// `_CORRIDOR_TREE_COLS` / `_CORRIDOR_TREE_TIPS`.
const TREE_COLS: [(&str, &str, &str); 8] = [
    ("label", "Core path", "Sort by Core path"),
    ("rate", "Rate", "Sort by Migration rate"),
    ("count", "Count", "Sort by Migrations"),
    ("pingpong", "Ping", "Sort by Ping-pong"),
    ("dwell", "Dwell", "Sort by Short dwell"),
    ("handoff", "Handoff", "Sort by Handoff"),
    ("net", "Net", "Sort by Net flow"),
    ("share", "Share", "Sort by Task share"),
];
const SPLIT_RATIO: [f32; 3] = [1.0, 2.0, 1.0];
const SPLIT_PANE_MIN: f32 = 160.0;
const TREE_COL_MIN: f32 = 40.0;
const TREE_NAME_W: f32 = 140.0;
const TREE_NUM_W: f32 = 64.0;
/// The least width of the field for a task.
const TASK_W: f32 = 140.0;
/// `_CorridorTimelineCanvas` geometry.
const ROW_H: f32 = 24.0;
const LABEL_W: f32 = 78.0;
const HEAD_H: f32 = 28.0;
const FOOT_H: f32 = 16.0;
/// Before the selected time in the line above the heatmap.
const SELECTED: &str = "Selected: ";
const FOCUS_WINDOW_TIP: &str = "Focus this window — places cursors C1–C2 on the selected bin, zooms the timeline to it, sets Statistics scope to the cursor range, opens the CPU Load pane, and opens the Core Pair Summary statistics section.";
/// `_WF_PAIR_BOUNCE_PCT` / `_WF_PAIR_COUNT_MIN`.
pub const PAIR_BOUNCE_PCT: f64 = 25.0;
pub const PAIR_COUNT_MIN: usize = 5;

type Vp = (Option<(i64, i64)>, bool);

/// Timeline state the inspector reads each frame.
pub struct InspectorInput<'a> {
    pub trace: &'a Arc<BtfTrace>,
    /// Placed cursors (any order).
    pub cursors: Vec<i64>,
    /// `_visible_time_ns_range()`.
    pub viewport: Option<(i64, i64)>,
    pub fit: bool,
    /// Timeline heatmap filter `(label, task count)`.
    pub tl_filter: Option<(String, usize)>,
}

/// Timeline side effects the main window applies.
#[derive(Clone, Debug)]
pub enum InspectorEvent {
    /// `_on_corridor_jump`: cursors on the bin, zoom, CPU load, lock task,
    /// Statistics scope + Core Pair Summary.
    Jump {
        lo: i64,
        hi: i64,
        lock_mk: Option<String>,
    },
    /// `_on_corridor_spotlight` → `_on_heatmap_drill`.
    Spotlight {
        label: String,
        lo: i64,
        hi: i64,
        mks: Vec<String>,
        primary: Option<String>,
    },
    /// `_clear_heatmap_task_filter`.
    ClearTimelineFilter,
    /// `_ai_highlight_task(mk)`.
    InspectTask(String),
    /// `_open_stats_section("cores")`.
    OpenLoadBalance,
    /// `_query_with_ai(action)`: path / burst / pingpong / compare.
    AskAi(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Topology,
    Info,
}

/// One flattened tree row.
#[derive(Clone)]
enum TreeRow {
    Group(usize),
    Corridor {
        c: Corridor,
        depth: usize,
    },
    Task {
        c: Corridor,
        t: CorridorTask,
        depth: usize,
    },
}

pub struct Inspector {
    pub open: bool,
    trace_id: u64,
    bounce_only: bool,
    show_bounce_btn: bool,
    top_n: i64,
    sort_by: String,
    sort_desc: bool,
    analysis_mode: String,
    scope_lo: Option<i64>,
    scope_hi: Option<i64>,
    built: bool,
    /// Timeline viewport the scope last followed, and a pending change
    /// (debounced 120 ms like `_inspector_vp_timer`).
    last_vp: Option<Vp>,
    pending_vp: Option<(Vp, f64)>,
    /// The same for the cursors.
    last_cursors: Vec<i64>,
    pending_cursors: Option<(Vec<i64>, f64)>,
    scope: AnalysisScope,
    model: InspectorModel,
    selected: Option<Corridor>,
    selected_task: Option<CorridorTask>,
    /// The merge key of the selected task, also while the scope has nothing
    /// of it.
    selected_mk: Option<String>,
    highlight_bin: Option<usize>,
    /// The time that was selected in another scope; else it is that of
    /// `highlight_bin`.
    chosen_window: Option<(i64, i64)>,
    display: Vec<Corridor>,
    groups: Vec<CorridorGroup>,
    direction: String,
    task_query: String,
    locked_cores: Vec<usize>,
    expanded_groups: HashSet<String>,
    expanded: HashSet<(String, String)>,
    pane: Pane,
    chord: ChordView,
    split: [f32; 3],
    tree_cols: [f32; 8],
    layout_dirty: bool,
    col_drag: Option<(usize, f32, f32)>,
    split_drag: Option<usize>,
    hover_cell: Option<(usize, usize)>,
    grid_focus: bool,
    reveal_tree: bool,
    reveal_grid: bool,
    overview: cor::Overview,
    bin_summary: String,
    empty_text: String,
    tl_filter: Option<(String, usize)>,
    reposition: bool,
    /// The inspector is the active window.
    keys_ok: bool,
    time_scale: String,
    /// `_set_card(title, lines)` with no corridor (chord "Pair isolate").
    card: Option<(String, Vec<String>)>,
    /// Drawn for a picture: the table keeps to the columns that fit
    /// (`_cli_snapshot_fit_inspector_tree`).
    still: bool,
    /// Test hook: initial window size (`snapshot --width/--height`).
    pub test_size: Option<Vec2>,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            open: false,
            trace_id: 0,
            bounce_only: false,
            show_bounce_btn: false,
            top_n: 0,
            sort_by: "rate".into(),
            sort_desc: true,
            analysis_mode: "auto".into(),
            scope_lo: None,
            scope_hi: None,
            built: false,
            last_vp: None,
            pending_vp: None,
            last_cursors: vec![],
            pending_cursors: None,
            scope: AnalysisScope::default(),
            model: InspectorModel::default(),
            selected: None,
            selected_task: None,
            selected_mk: None,
            highlight_bin: None,
            chosen_window: None,
            display: vec![],
            groups: vec![],
            direction: "all".into(),
            task_query: String::new(),
            locked_cores: vec![],
            expanded_groups: HashSet::new(),
            expanded: HashSet::new(),
            pane: Pane::Topology,
            chord: ChordView::default(),
            split: SPLIT_RATIO,
            tree_cols: tree_col_defaults(),
            layout_dirty: false,
            col_drag: None,
            split_drag: None,
            hover_cell: None,
            grid_focus: false,
            reveal_tree: false,
            reveal_grid: false,
            overview: cor::Overview::default(),
            bin_summary: String::new(),
            empty_text: "No migrations in scope.".into(),
            tl_filter: None,
            reposition: false,
            keys_ok: true,
            time_scale: "ns".into(),
            still: false,
            test_size: None,
            card: None,
        }
    }
}

fn tree_col_defaults() -> [f32; 8] {
    let mut out = [TREE_NUM_W; 8];
    out[0] = TREE_NAME_W;
    out
}

/// `_parse_int_csv(text, n, fallback, lo, hi)`.
fn parse_int_csv<const N: usize>(text: &str, fallback: [f32; N], lo: i64, hi: i64) -> [f32; N] {
    if text.trim().is_empty() {
        return fallback;
    }
    let parts: Vec<&str> = text
        .split(',')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != N {
        return fallback;
    }
    let mut out = fallback;
    for (i, p) in parts.iter().enumerate() {
        match p.parse::<i64>() {
            Ok(v) => out[i] = v.clamp(lo, hi) as f32,
            Err(_) => return fallback,
        }
    }
    out
}

fn format_int_csv(v: &[f32]) -> String {
    v.iter()
        .map(|x| (x.round() as i64).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// The colours of its controls.
struct Chrome {
    tk: Tokens,
    btn_bg: Color32,
    combo_bg: Color32,
    text: Color32,
    border: Color32,
    hover: Color32,
    dim: Color32,
}

fn chrome(dark: bool) -> Chrome {
    let tk = crate::theme::tokens(dark);
    Chrome {
        tk,
        btn_bg: tk.mid,
        combo_bg: tk.mid,
        text: tk.fg,
        border: tk.control_border,
        hover: tk.hover,
        dim: tk.fg_dim,
    }
}

impl Inspector {
    /// `_open_corridor_inspector` (single shared instance).
    pub fn open_for(&mut self, inp: &InspectorInput, rc: &crate::settings::Rc, initial_mode: &str) {
        let id = inp.trace.uid();
        if self.open && self.trace_id == id {
            if initial_mode == "chord" {
                self.pane = Pane::Topology;
            }
            return;
        }
        let t = inp.trace;
        let test_size = self.test_size;
        *self = Inspector::default();
        self.test_size = test_size;
        self.open = true;
        self.reposition = true;
        self.trace_id = id;
        self.time_scale = t.time_scale.clone();
        self.top_n = cor::default_top_n(t.core_names.len());
        self.show_bounce_btn = cor::has_core_bounce_holds(t);
        self.pane = if initial_mode == "info" {
            Pane::Info
        } else {
            Pane::Topology
        };
        // `_load_inspector_layout`.
        self.split = parse_int_csv(&rc.get("inspector", "split_sizes"), SPLIT_RATIO, 1, 8000);
        self.tree_cols = parse_int_csv(
            &rc.get("inspector", "tree_cols"),
            tree_col_defaults(),
            TREE_COL_MIN as i64,
            800,
        );
        self.tl_filter = inp.tl_filter.clone();
        self.last_vp = Some((inp.viewport, inp.fit));
        self.last_cursors = inp.cursors.clone();
        self.refresh_scope(inp);
    }

    /// Opens for a picture (`_cli_snapshot_inspector`), with the path in row
    /// `drill.0` selected, at time bin `drill.1` or its peak.
    pub fn open_still(&mut self, inp: &InspectorInput, rc: &crate::settings::Rc, chord: bool, drill: Option<(i64, Option<i64>)>) -> Result<(), String> {
        self.open_for(inp, rc, if chord { "chord" } else { "info" });
        self.still = true;
        if !self.model.has_data {
            return Err("no migrations in scope for --view heatmap/chord".into());
        }
        let Some((row, bin)) = drill else { return Ok(()) };
        let last = |n: usize| n.saturating_sub(1);
        let c = usize::try_from(row).ok().and_then(|r| self.display.get(r)).cloned();
        let c = c.ok_or_else(|| format!("--drill-row {row} out of range (0..{})", last(self.display.len())))?;
        let bins = self.model.time_bins;
        let bin = match bin {
            None => None,
            Some(b) => Some(usize::try_from(b).ok().filter(|b| *b < bins).ok_or_else(|| format!("--drill-bin {b} out of range (0..{})", last(bins)))?),
        };
        self.expanded_groups.insert(c.from_core.clone());
        self.expanded.insert(c.key());
        self.select_corridor(&c, bin, true, None, inp.trace);
        Ok(())
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// `_save_inspector_layout` (called by the main window when dirty).
    pub fn save_layout(&mut self, rc: &mut crate::settings::Rc) {
        if !self.layout_dirty {
            return;
        }
        self.layout_dirty = false;
        rc.set("inspector", "split_sizes", format_int_csv(&self.split));
        rc.set("inspector", "tree_cols", format_int_csv(&self.tree_cols));
    }

    pub fn trace_id(&self) -> u64 {
        self.trace_id
    }

    /// Programmatic viewport moves (Jump / Spotlight run inside
    /// `begin_programmatic_viewport`) do not re-scope the inspector: take the
    /// new viewport as already followed.
    pub fn absorb_viewport(&mut self, viewport: Option<(i64, i64)>, fit: bool) {
        self.last_vp = Some((viewport, fit));
        self.pending_vp = None;
    }

    fn current_scope(&self, inp: &InspectorInput, mode: &str) -> AnalysisScope {
        cor::analysis_scope(
            mode,
            &inp.cursors,
            inp.trace.time_min,
            inp.trace.time_max,
            &inp.trace.time_scale,
            inp.viewport,
            inp.fit,
        )
    }

    /// `refresh_scope`.
    fn refresh_scope(&mut self, inp: &InspectorInput) {
        let mut scope = self.current_scope(inp, &self.analysis_mode.clone());
        if !scope.can_cursor && self.analysis_mode == "cursor" {
            self.analysis_mode = "auto".into();
            scope = self.current_scope(inp, "auto");
        }
        let (lo, hi) = (scope.lo, scope.hi);
        let changed = !(lo == self.scope_lo && hi == self.scope_hi && self.built);
        self.scope = scope;
        if changed {
            self.scope_lo = lo;
            self.scope_hi = hi;
            self.rebuild(inp.trace);
        } else {
            self.refresh_overview(inp.trace);
        }
    }

    /// `_rebuild`.
    fn rebuild(&mut self, t: &BtfTrace) {
        let (old, window) = ((self.model.t_min, self.model.t_max), self.selected_window());
        self.model = cor::build_inspector_model(
            t,
            self.scope_lo,
            self.scope_hi,
            self.bounce_only,
            Some(100),
            32,
        );
        self.built = true;
        self.keep_selected_window(old, window);
        self.refresh_filtered_view(t);
    }

    /// `_keep_selected_window`: in another scope the same bin is another time.
    /// Keeps the time, and marks the bin it is in now.
    fn keep_selected_window(&mut self, old: (i64, i64), window: Option<(i64, i64)>) {
        let m = &self.model;
        if self.selected.is_none() || old == (m.t_min, m.t_max) {
            return;
        }
        self.chosen_window = self.chosen_window.or(window);
        self.highlight_bin = self.chosen_window.and_then(|_| self.selected_window()).map(|(lo, hi)| {
            let m = &self.model;
            cor::heatmap_bin_index_for_ns(m.t_min, m.bin_w, m.time_bins, m.t_max, lo + (hi - lo) / 2)
        });
    }

    /// `_selected_window`: (lo, hi) of the selected bin. After a change of the
    /// scope still the time that was selected, as far as the scope has it.
    fn selected_window(&self) -> Option<(i64, i64)> {
        self.selected.as_ref()?;
        let Some((lo, hi)) = self.chosen_window else {
            return self.highlight_bin.map(|bi| self.bin_range(bi));
        };
        let (lo, hi) = (lo.max(self.model.t_min), hi.min(self.model.t_max));
        (lo < hi).then_some((lo, hi))
    }

    /// `_action_window`: the window for Focus and Filter, the selected one,
    /// else the peak.
    fn action_window(&self, c: &Corridor) -> (i64, i64) {
        self.selected_window().unwrap_or_else(|| {
            if c.peak_count > 0 { self.bin_range(c.peak_bin) } else { (self.model.t_min, self.model.t_max) }
        })
    }

    /// `_chosen_window_counts`: migrations and handoff suspects of a path from
    /// `lo` to `hi`, a time that is not one of the bins.
    fn chosen_window_counts(&self, c: &Corridor, lo: i64, hi: i64, t: &BtfTrace) -> (i64, i64) {
        let mks: HashSet<&str> = c.tasks.iter().map(|x| x.mk.as_str()).collect();
        let (mut n, mut suspects) = (0, 0);
        for m in btf_core::stats::sched::migrations_in_range(t, Some(lo), Some(hi)) {
            if m.from_core != c.from_core
                || m.to_core != c.to_core
                || (!m.merge_key.is_empty() && !mks.contains(m.merge_key.as_str()))
                // The end belongs to the next bin, except in the last one.
                || (m.ns == hi && hi < self.model.t_max)
            {
                continue;
            }
            let suspect = t.is_lock_bounce(&m.merge_key, m.ns);
            if self.bounce_only && !suspect {
                continue;
            }
            n += 1;
            suspects += i64::from(suspect);
        }
        (n, suspects)
    }

    /// `_resolve_selection`: the selected path and task with the numbers of
    /// the current model.
    fn resolve_selection(&mut self, shown: &[Corridor]) {
        let Some(sel) = &self.selected else { return };
        let now = shown.iter().chain(&self.model.all_corridors).find(|c| c.from_core == sel.from_core && c.to_core == sel.to_core);
        // No migrations here: the path stays selected for the next scope.
        let now = now.cloned().unwrap_or_else(|| Corridor {
            from_core: sel.from_core.clone(),
            to_core: sel.to_core.clone(),
            label: sel.label.clone(),
            bins: vec![0; self.model.time_bins],
            bounce_bins: vec![0; self.model.time_bins],
            ..Default::default()
        });
        self.selected_task = self.selected_mk.as_ref().and_then(|mk| now.tasks.iter().find(|x| &x.mk == mk)).cloned();
        self.selected = Some(now);
    }

    /// `_refresh_filtered_view`.
    fn refresh_filtered_view(&mut self, t: &BtfTrace) {
        let q = self.task_query.trim().to_string();
        let src: &[Corridor] = if !q.is_empty() {
            if self.model.all_corridors.is_empty() {
                &self.model.corridors
            } else {
                &self.model.all_corridors
            }
        } else {
            &self.model.corridors
        };
        let mut vis = cor::filter_by_task_query(src, &q);
        if q.is_empty() {
            vis = cor::filter_by_top_n(&vis, self.top_n);
        }
        vis = cor::filter_by_direction(&vis, &self.direction, self.selected.as_ref());
        vis = cor::sort_corridors(&vis, &self.sort_by, Some(self.sort_desc));
        self.resolve_selection(&vis);
        self.groups = if self.model.group_by_source {
            cor::groups_by_source(&vis)
        } else {
            vec![]
        };
        let has = vis.iter().any(|c| c.count > 0);
        if !has {
            self.empty_text = if !q.is_empty() {
                "No corridors match this task filter.".into()
            } else {
                "No migrations in scope.".into()
            };
        }
        let cores = self.model.cores.clone();
        let grid: Vec<Vec<i64>> = cores
            .iter()
            .enumerate()
            .map(|(i, fc)| {
                cores
                    .iter()
                    .enumerate()
                    .map(|(j, tc)| {
                        if i == j {
                            0
                        } else {
                            vis.iter()
                                .find(|c| &c.from_core == fc && &c.to_core == tc)
                                .map(|c| c.count)
                                .unwrap_or(0)
                        }
                    })
                    .collect()
            })
            .collect();
        self.display = vis;
        self.chord.set_data(&cores, &grid);
        self.chord.set_direction_mode(&self.direction);
        let sel = self.selected.clone();
        let focus: Vec<usize> = match &sel {
            Some(s) if self.direction == "egress" && cores.contains(&s.from_core) => {
                vec![cores.iter().position(|c| c == &s.from_core).unwrap()]
            }
            Some(s) if self.direction == "ingress" && cores.contains(&s.to_core) => {
                vec![cores.iter().position(|c| c == &s.to_core).unwrap()]
            }
            _ => self
                .locked_cores
                .iter()
                .copied()
                .filter(|&i| i < cores.len())
                .collect(),
        };
        self.chord.set_focus_cores(&focus);
        match &sel {
            Some(s) => self
                .chord
                .set_focus_pair(Some(&s.from_core), Some(&s.to_core)),
            None => self.chord.set_focus_pair(None, None),
        }
        if let Some(s) = sel {
            self.reveal_tree = true;
            self.fill_evidence(&s, self.highlight_bin, t);
        } else {
            self.bin_summary = "Empty bins: no migrations in that interval".into();
        }
        self.refresh_overview(t);
    }

    fn max_bin(&self) -> i64 {
        self.display
            .iter()
            .flat_map(|c| c.bins.iter().copied())
            .max()
            .unwrap_or(0)
            .max(1)
    }

    /// `_refresh_overview`.
    fn refresh_overview(&mut self, t: &BtfTrace) {
        self.overview = cor::build_overview(t, &self.model, Some(&self.scope));
    }

    /// `_inspector_filter_label`.
    fn filter_label(&self) -> String {
        let mut parts = vec![];
        if !self.task_query.trim().is_empty() {
            parts.push(format!("Task {}", self.task_query.trim()));
        }
        match self.direction.as_str() {
            "egress" => parts.push("Egress only".to_string()),
            "ingress" => parts.push("Ingress only".to_string()),
            _ => {}
        }
        if self.bounce_only {
            parts.push("Handoff suspects only".into());
        }
        if parts.is_empty() {
            "None".into()
        } else {
            parts.join(" · ")
        }
    }

    /// `_query_with_ai(action)`'s prompt extra: the corridor AI context plus
    /// the action hint.
    pub fn ai_query_extra(&self, t: &BtfTrace, action: &str) -> String {
        let task = self.selected_task.clone().or_else(|| self.selected.as_ref().and_then(|c| c.primary_task().cloned()));
        let overview = cor::build_overview(t, &self.model, Some(&self.scope));
        let filters = self.filter_label();
        let ctx = cor::build_ai_context(
            Some(&self.scope),
            self.selected.as_ref(),
            task.as_ref(),
            self.bin_summary.strip_prefix(SELECTED),
            Some(&overview),
            Some(&filters),
            Some(&t.time_scale),
        );
        let hint = match action {
            "burst" => "Explain this migration burst. Use the selected time bin if one is selected.",
            "pingpong" => "Verify possible ping-pong. Cite bidirectional movement and dwell; do not declare a root cause.",
            "compare" => "Compare with another trace if two traces are open; otherwise say another trace is required.",
            _ => "Investigate this path. Do not filter the timeline or change cursors unless asked.",
        };
        format!("{ctx}\n\n{hint}").trim().to_string()
    }

    fn bin_range(&self, bi: usize) -> (i64, i64) {
        cor::heatmap_bin_range(
            self.model.t_min,
            self.model.bin_w,
            self.model.time_bins,
            self.model.t_max,
            bi,
        )
    }

    /// `_select_corridor`.
    fn select_corridor(
        &mut self,
        c: &Corridor,
        bin: Option<usize>,
        reveal_tree: bool,
        task: Option<CorridorTask>,
        t: &BtfTrace,
    ) {
        self.select_window(c, bin, reveal_tree, task, None, t);
    }

    /// The same, with a time that is not one of the bins.
    fn select_window(
        &mut self,
        c: &Corridor,
        bin: Option<usize>,
        reveal_tree: bool,
        task: Option<CorridorTask>,
        window: Option<(i64, i64)>,
        t: &BtfTrace,
    ) {
        self.selected = Some(c.clone());
        self.selected_mk = task.as_ref().map(|x| x.mk.clone());
        self.selected_task = task;
        self.chosen_window = window;
        self.card = None;
        self.locked_cores.clear();
        if self.direction != "all" {
            self.refresh_filtered_view(t);
        }
        let bi = bin.or(Some(c.peak_bin));
        self.highlight_bin = bi;
        self.reveal_grid = true;
        self.chord
            .set_focus_pair(Some(&c.from_core), Some(&c.to_core));
        self.chord.set_focus_cores(&[]);
        self.fill_evidence(c, bi, t);
        if reveal_tree {
            self.reveal_tree = true;
        }
    }

    /// `_fill_evidence` (the bin summary line; the card is built at paint).
    fn fill_evidence(&mut self, c: &Corridor, bin: Option<usize>, t: &BtfTrace) {
        let shown = if self.chosen_window.is_some() {
            self.selected_window().map(|(lo, hi)| ((lo, hi), self.chosen_window_counts(c, lo, hi, t)))
        } else {
            let at = |v: &[i64], bi: usize| v.get(bi).copied().unwrap_or(0);
            bin.map(|bi| (self.bin_range(bi), (at(&c.bins, bi), at(&c.bounce_bins, bi))))
        };
        match shown {
            Some(((lo, hi), (n, bv))) => {
                let mut extra = format!("{n} migration{}", if n == 1 { "" } else { "s" });
                if bv != 0 {
                    extra += &format!(", {bv} handoff");
                }
                self.bin_summary = format!(
                    "{SELECTED}jump:{lo}–jump:{hi} · {}–{} · {extra}",
                    format_time(lo as f64, &self.time_scale, 3),
                    format_time(hi as f64, &self.time_scale, 3)
                );
            }
            None => self.bin_summary = "Empty bins: no migrations in that interval".into(),
        }
    }

    fn evidence(&self) -> Option<cor::Evidence> {
        let c = self.selected.as_ref()?;
        cor::build_evidence(
            Some(c),
            &self.time_scale,
            self.selected_task.as_ref(),
            self.selected_window(),
            Some(&self.scope.label),
        )
    }

    fn clear_selection(&mut self) {
        self.card = None;
        self.selected = None;
        self.selected_task = None;
        self.selected_mk = None;
        self.highlight_bin = None;
        self.chosen_window = None;
        self.bin_summary = "Empty bins: no migrations in that interval".into();
    }

    /// `_jump_corridor_bin` via `_on_show_events`.
    fn show_events(&mut self, ev: &mut Vec<InspectorEvent>) {
        let Some(c) = self.selected.clone() else {
            return;
        };
        let (lo, hi) = self.action_window(&c);
        let lock_mk = self
            .selected_task
            .as_ref()
            .or(c.primary_task())
            .map(|t| t.mk.clone());
        ev.push(InspectorEvent::Jump { lo, hi, lock_mk });
    }

    /// `_spotlight_corridor` via `_on_inspect_in_timeline`.
    fn spotlight(&mut self, ev: &mut Vec<InspectorEvent>) {
        let Some(c) = self.selected.clone() else {
            return;
        };
        let (lo, hi) = self.action_window(&c);
        let mut mks: Vec<String> = vec![];
        for t in &c.tasks {
            if !mks.contains(&t.mk) {
                mks.push(t.mk.clone());
            }
        }
        if mks.is_empty() {
            return;
        }
        let primary = c.primary_task().map(|t| t.mk.clone());
        ev.push(InspectorEvent::Spotlight {
            label: c.label.clone(),
            lo,
            hi,
            mks,
            primary,
        });
    }

    /// `focus_pair(from, to, bounce_only)`; false when the pair has no data.
    pub fn focus_pair(&mut self, t: &BtfTrace, from: &str, to: &str, bounce_only: bool) -> bool {
        self.bounce_only = bounce_only;
        self.rebuild(t);
        if let Some(c) = self
            .model
            .all_corridors
            .iter()
            .find(|c| c.from_core == from && c.to_core == to)
            .cloned()
        {
            self.pane = Pane::Topology;
            self.select_corridor(&c, None, true, None, t);
            return true;
        }
        false
    }

    /// Test hook: select heatmap row `row` (bin `bin`, default the peak) and
    /// show Path info, like a grid click.
    pub fn test_select(&mut self, t: &BtfTrace, row: usize, bin: Option<usize>) {
        if let Some(c) = self.display.get(row).cloned() {
            self.select_corridor(&c, bin, true, None, t);
            self.pane = Pane::Info;
        }
    }

    /// Can the cursors be the scope, and the range of the scope.
    #[cfg(test)]
    pub fn scope_range(&self) -> (bool, Option<(i64, i64)>) {
        (self.scope.can_cursor, self.scope_lo.zip(self.scope_hi))
    }

    /// Test hook: run a selection action (`jump` = Focus this window,
    /// `spotlight` = Filter timeline).
    pub fn test_action(&mut self, what: &str) -> Vec<InspectorEvent> {
        let mut ev = vec![];
        match what {
            "jump" => self.show_events(&mut ev),
            "spotlight" => self.spotlight(&mut ev),
            "clear" => ev.push(InspectorEvent::ClearTimelineFilter),
            // `ai:path|burst|pingpong|compare` — the Ask AI buttons.
            a if a.starts_with("ai:") => ev.push(InspectorEvent::AskAi(a[3..].to_string())),
            _ => {}
        }
        ev
    }

    /// Per-frame scope tracking (`_on_timeline_viewport_changed` →
    /// `follow_scope` + `refresh_scope`).
    fn track_scope(&mut self, ctx: &egui::Context, inp: &InspectorInput) {
        let vp = (inp.viewport, inp.fit);
        let now = ctx.input(|i| i.time);
        if self.last_vp == Some(vp) {
            self.pending_vp = None;
            return;
        }
        match self.pending_vp {
            Some((p, t)) if p == vp => {
                if now - t >= 0.12 {
                    self.last_vp = Some(vp);
                    self.pending_vp = None;
                    self.refresh_scope(inp);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                        0.12 - (now - t) + 0.005,
                    ));
                }
            }
            _ => {
                self.pending_vp = Some((vp, now));
                ctx.request_repaint_after(std::time::Duration::from_millis(125));
            }
        }
    }

    /// `refresh_cursor_scope`, 120 ms after the last change of the cursors.
    /// Another scope than Cursor C1–Cn stays as it is: Focus places cursors
    /// without moving the scope.
    fn track_cursors(&mut self, ctx: &egui::Context, inp: &InspectorInput) {
        if self.last_cursors == inp.cursors {
            self.pending_cursors = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let since = match &self.pending_cursors {
            Some((c, t)) if *c == inp.cursors => *t,
            _ => {
                self.pending_cursors = Some((inp.cursors.clone(), now));
                now
            }
        };
        if now - since < 0.12 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.125 - (now - since)));
            return;
        }
        self.last_cursors = inp.cursors.clone();
        self.pending_cursors = None;
        if self.analysis_mode == "cursor" {
            self.refresh_scope(inp);
        } else {
            let scope = self.current_scope(inp, &self.analysis_mode);
            self.scope.can_cursor = scope.can_cursor;
            self.scope.cursor_disabled_reason = scope.cursor_disabled_reason;
        }
    }

    // ------------------------------------------------------------------ UI

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        inp: &InspectorInput,
        tk: &Tokens,
        colorblind: bool,
    ) -> Vec<InspectorEvent> {
        let mut ev = vec![];
        if !self.open {
            return ev;
        }
        self.tl_filter = inp
            .tl_filter
            .clone()
            .filter(|(l, n)| !l.is_empty() && *n > 0);
        self.track_scope(ctx, inp);
        self.track_cursors(ctx, inp);
        let mut open = true;
        let id = egui::Id::unique("corridor_inspector");
        let size = self.test_size.unwrap_or(Vec2::new(1280.0, 720.0));
        let window = crate::win::Client { id, title: "Migration & Corridor Inspector", size, min: Vec2::new(960.0, 560.0), modal: false, fill: tk.win_bg };
        let mut close = false;
        crate::win::client(ctx, window, &mut open, |ui, _| {
            self.keys_ok = crate::win::is_active(ui.ctx(), id);
            close = self.body(ui, inp, tk, colorblind, &mut ev);
        });
        if !open || close {
            self.close();
        }
        ev
    }

    /// What is in the window; whether "Close" was clicked.
    pub fn body(
        &mut self,
        ui: &mut egui::Ui,
        inp: &InspectorInput,
        tk: &Tokens,
        colorblind: bool,
        ev: &mut Vec<InspectorEvent>,
    ) -> bool {
        let ch = chrome(tk.dark);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        // What the layout keeps free: around it, between its rows, below the
        // label and between the buttons. A picture has another style.
        let (margin, gap, below, between) = if self.still { (11.0, 6.0, 6.0, 6.0) } else { (16.0, 10.0, 6.0, 8.0) };
        let area = ui.max_rect().shrink(margin);
        let mut y = self.overview_ui(ui, area, tk, &ch, ev) + gap;
        self.toolbar_ui(ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), field_h(ui) + 4.0)), inp, tk, &ch);
        y += field_h(ui) + 4.0 + gap;
        // `margin-top: 2px`
        let banner = Pos2::new(area.left(), y + 2.0);
        y += 2.0 + scope_banner_at(ui, tk, banner, area.width(), self.scope.scoped, if self.scope.label.is_empty() { "Full Trace" } else { &self.scope.label }, &self.scope.detail) + below;
        y += 4.0 + self.filter_bar_ui(ui, area.with_min_y(y + 4.0), inp, tk, &ch, ev) + gap;
        let foot = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - field_h(ui).max(32.0)), area.max);
        let ws = Rect::from_min_max(Pos2::new(area.left(), y), Pos2::new(area.right(), foot.top() - 4.0 - gap));
        if self.display.iter().any(|c| c.count > 0) {
            // A low window has no room for all of it.
            let mut part = ui.new_child(egui::UiBuilder::new().max_rect(ws).id_salt("ci_workspace"));
            part.set_clip_rect(ws.expand(2.0).intersect(ui.clip_rect()));
            self.workspace_ui(&mut part, ws, inp, tk, &ch, colorblind, ev);
        } else {
            qt_text(ui, ui.painter(), ws.center().x, ws, egui::Align::Center, &self.empty_text, reg(px(ui)), dim_text(tk));
        }
        self.footer_ui(ui, foot, between, &ch, ev)
    }

    /// The buttons at the bottom; whether "Close" was clicked.
    fn footer_ui(&mut self, ui: &mut egui::Ui, r: Rect, gap: f32, ch: &Chrome, ev: &mut Vec<InspectorEvent>) -> bool {
        let f = semi(ui_px(ui, 12.0));
        let label = "Investigate with AI";
        let at = Rect::from_min_size(r.min, Vec2::new(adv(ui, label, &f).ceil() + 34.0, r.height()));
        let id = ui.scope_id().with("ci_ai");
        let resp = crate::notebook_dialog::qprimary_at(ui, &ch.tk, f.size, at, label, true, id);
        let on = crate::ai_panel::ai_enabled();
        let tip = if on { "Open the AI Assistant with structured migration context" } else { "Enable AI Assistant in Settings → AI" };
        if resp.on_hover_text(tip).clicked() {
            ev.push(InspectorEvent::AskAi("path".into()));
        }
        let row = r.shrink2(Vec2::new(0.0, (r.height() - field_h(ui)) / 2.0));
        let mut x = at.right() + gap;
        let all = [
            ("path", "Investigate this path", "This path"),
            ("burst", "Explain this migration burst", "This burst"),
            ("pingpong", "Verify possible ping-pong", "Ping-pong"),
            ("compare", "Compare with another trace", "Other trace"),
        ];
        // A narrow window has room for the short names only.
        let need = all.iter().map(|a| button_w(ui, a.1) + gap).sum::<f32>() + button_w(ui, "Close");
        let short = x + need > r.right();
        for (action, long, brief) in all {
            let b = row.with_min_x(x);
            let mut resp = button(ui, ch, b.min, if short { brief } else { long }, true, false);
            if short {
                resp = resp.on_hover_text(long);
            }
            x = resp.rect.right() + gap;
            if resp.clicked() {
                ev.push(InspectorEvent::AskAi(action.into()));
            }
        }
        let w = button_w(ui, "Close");
        let close = button(ui, ch, Pos2::new((r.right() - w).max(x), row.top()), "Close", true, false);
        crate::win::mark(ui.ctx(), "ci/close", close.rect);
        close.clicked()
    }

    /// Draws the summary at the top of `area`; where it ends.
    fn overview_ui(&mut self, ui: &mut egui::Ui, area: Rect, tk: &Tokens, ch: &Chrome, ev: &mut Vec<InspectorEvent>) -> f32 {
        let ov = self.overview.clone();
        let size = ui_px(ui, 12.0);
        let line = label_h(ui, size);
        let or = |s: &str, none: &str| if s.is_empty() { none.to_string() } else { s.to_string() };
        let task = match &ov.most_affected_task {
            Some((_, label, _)) => format!("{label} ({:.0}%)", ov.most_affected_share),
            None => "—".into(),
        };
        let cells: [(&str, String); 6] = [
            ("Scope", or(&ov.scope_label, "Full Trace")),
            ("Load balance", or(&ov.load_balance, "—")),
            ("Migrations", format!("{} ({})", thousands(ov.migrations), or(&ov.migration_rate_label, "—"))),
            ("Most affected task", task),
            ("Hottest path", or(&ov.hottest_path, "—")),
            ("Main concern", or(&ov.main_concern, "None")),
        ];
        // The button for a load balance that is not known yet makes its row higher.
        let rows = [if ov.evaluated { line } else { line.max(field_h(ui)) }, line];
        let r = Rect::from_min_size(area.min, Vec2::new(area.width(), 34.0 + line + rows[0] + rows[1]));
        ui.painter().rect(r, R_LG, tk.win_base, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
        let inner = r.shrink2(Vec2::new(14.0, 12.0));
        text_at(ui, Rect::from_min_size(inner.min, Vec2::new(inner.width(), line)), &ov.headline, semi(size), tk.fg);
        // QGridLayout: three columns of the same width, 16 px apart.
        let w = (inner.width() - 32.0) / 3.0;
        let mut y = inner.top() + line + 6.0;
        for (row, h) in rows.into_iter().enumerate() {
            for col in 0..3 {
                let (k, v) = &cells[row * 3 + col];
                let x = (inner.left() + col as f32 * (w + 16.0)).round();
                let mut cell = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                if *k == "Load balance" && !ov.evaluated {
                    let label = "Open load-balance details";
                    let b = cell.right() - button_w(ui, label);
                    if button(ui, ch, Pos2::new(b, y + (h - field_h(ui)) / 2.0), label, true, false).clicked() {
                        ev.push(InspectorEvent::OpenLoadBalance);
                    }
                    cell.max.x = b - 6.0;
                }
                let at = Rect::from_center_size(cell.center(), Vec2::new(cell.width(), line));
                let resp = rich_label(ui, at, k, v, size, ch.dim);
                if *k == "Main concern" && !ov.main_concern_detail.is_empty() {
                    resp.on_hover_text(&ov.main_concern_detail);
                }
            }
            y += h + 4.0;
        }
        r.bottom()
    }

    fn toolbar_ui(&mut self, ui: &mut egui::Ui, r: Rect, inp: &InspectorInput, tk: &Tokens, ch: &Chrome) {
        let t = inp.trace;
        let size = ui_px(ui, 12.0);
        let f = reg(size);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("ci_toolbar"));
        let ui = &mut child;
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        let mut x = r.left();
        let h = field_h(ui);
        let mut next = |w: f32| {
            let at = Rect::from_min_size(Pos2::new(x, r.top() + 2.0), Vec2::new(w, h));
            x += w + 8.0;
            at
        };
        let label = |ui: &egui::Ui, at: Rect, s: &str| {
            text_at(ui, at, s, f.clone(), tk.fg);
        };
        let label_w = |ui: &egui::Ui, s: &str| adv(ui, s, &f).ceil() + 6.0;

        let labels = ["Task filter", "Inspector Scope", "Show", "Direction"].map(|s| label_w(ui, s) + 8.0);
        // In a narrow window the labels go that can be done without: the
        // lists and the field say what they are for.
        let mut need = labels.iter().sum::<f32>() + TASK_W + 4.0 * 8.0;
        need += [(&["Follow zoom", "Full Trace", "Viewport", "Cursor C1–Cn"][..], 128.0), (&["Top 25", "All paths"], 108.0), (&["All", "Egress Only", "Ingress Only"], 108.0)]
            .map(|(l, min)| combo_w(ui, &l.iter().map(|l| (*l, None)).collect::<Vec<Item>>(), min))
            .iter()
            .sum::<f32>();
        if self.show_bounce_btn {
            need += ["All Migrations", "Handoff suspects only"].map(|l| adv(ui, l, &f).ceil()).into_iter().fold(0.0, f32::max) + 22.0;
        }
        let mut named = [true; 4];
        for (on, w) in named.iter_mut().zip(labels) {
            if need > r.width() {
                (*on, need) = (false, need - w);
            }
        }

        if named[1] {
            let w = label_w(ui, "Inspector Scope");
            label(ui, next(w), "Inspector Scope");
        }
        let scopes = [("auto", "Follow zoom"), ("full", "Full Trace"), ("viewport", "Viewport"), ("cursor", "Cursor C1–Cn")];
        let items = scopes.map(|(k, l)| (l, if k == "cursor" && !self.scope.can_cursor { Some(self.scope.cursor_disabled_reason.as_str()) } else { None }));
        let sel = scopes.iter().position(|s| s.0 == self.analysis_mode).unwrap_or(0);
        let w = combo_w(ui, &items, 128.0);
        if let Some(i) = combo(ui, tk, ch, next(w), &items, sel, "scope") {
            self.analysis_mode = scopes[i].0.into();
            self.refresh_scope(inp);
        }

        if named[2] {
            let w = label_w(ui, "Show");
            label(ui, next(w), "Show");
        }
        let tops = [(5, "Top 5"), (10, "Top 10"), (25, "Top 25"), (0, "All paths")];
        let items = tops.map(|(_, l)| (l, None));
        let sel = tops.iter().position(|x| x.0 == self.top_n).unwrap_or(3);
        let w = combo_w(ui, &items, 108.0);
        if let Some(i) = combo(ui, tk, ch, next(w), &items, sel, "top") {
            self.top_n = tops[i].0;
            self.rebuild(t);
        }

        if self.show_bounce_btn {
            let labels = ["All Migrations", "Handoff suspects only"];
            let w = labels.map(|l| adv(ui, l, &f).ceil()).into_iter().fold(0.0, f32::max) + 22.0;
            let at = next(w);
            let resp = ui.interact(at, ui.scope_id().with("ci_bounce"), Sense::click());
            let amber = readable_on(tk.wash(tk.sem_warn), tk.sem_warn, 4.5);
            let (fill, edge) = if self.bounce_only {
                (tk.wash(tk.sem_warn), tk.wash_border(tk.sem_warn))
            } else if resp.hovered() {
                (ch.hover, ch.border)
            } else {
                (ch.combo_bg, ch.border)
            };
            ui.painter().rect(at, R_MD, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            let (font, c) = if self.bounce_only { (semi(size), amber) } else { (f.clone(), ch.text) };
            qt_text(ui, ui.painter(), at.center().x, at, egui::Align::Center, labels[self.bounce_only as usize], font, c);
            if resp.clicked() {
                self.bounce_only = !self.bounce_only;
                self.rebuild(t);
            }
        }

        if named[3] {
            let w = label_w(ui, "Direction");
            label(ui, next(w), "Direction");
        }
        let dirs = [("all", "All"), ("egress", "Egress Only"), ("ingress", "Ingress Only")];
        let items = dirs.map(|(_, l)| (l, None));
        let sel = dirs.iter().position(|x| x.0 == self.direction).unwrap_or(0);
        let w = combo_w(ui, &items, 108.0);
        if let Some(i) = combo(ui, tk, ch, next(w), &items, sel, "dir") {
            self.direction = dirs[i].0.into();
            self.refresh_filtered_view(t);
        }

        if named[0] {
            let w = label_w(ui, "Task filter");
            label(ui, next(w), "Task filter");
        }
        // The field takes the rest of the row.
        let mut at = next(TASK_W);
        at.max.x = r.right().clamp(at.left() + TASK_W, at.left() + 2.0 * TASK_W);
        crate::win::mark(ui.ctx(), "ci/task", at);
        let id = ui.scope_id().with("ci_task");
        let typing = ui.memory(|m| m.has_focus(id));
        crate::notebook_dialog::field_at(ui, tk, at, typing);
        let clear = Rect::from_center_size(Pos2::new(at.right() - 12.0, at.center().y), Vec2::splat(16.0));
        let mut text = at.shrink2(Vec2::new(9.0, 0.0));
        if !self.task_query.is_empty() {
            text.max.x = clear.left() - 2.0;
        }
        let hint = elide_f(ui, "Filter paths by task name or ID", f.clone(), text.width());
        let row = edit_row(ui, text, &f);
        let mut changed = line_edit_text(ui, row, &mut self.task_query, id, &hint, size, ch.text, placeholder_color(tk), false).changed();
        if !self.task_query.is_empty() {
            if crate::win::close_at(ui, tk, clear, id.with("clear")).on_hover_text("Clear").clicked() {
                self.task_query.clear();
                changed = true;
            }
        }
        if changed {
            self.refresh_filtered_view(t);
        }
    }

    /// The filters in use and their buttons, in as many rows as they need; how
    /// high they are.
    fn filter_bar_ui(&mut self, ui: &mut egui::Ui, r: Rect, inp: &InspectorInput, tk: &Tokens, ch: &Chrome, ev: &mut Vec<InspectorEvent>) -> f32 {
        let t = inp.trace;
        let f = reg(px(ui));
        let active = self.filter_label();
        let timeline = match &self.tl_filter {
            Some((label, n)) => format!("{n} task(s): {label}"),
            None => "None".into(),
        };
        let h = field_h(ui);
        let said = [format!("Inspector filters: {active}"), format!("Timeline filter: {timeline}")].map(|s| elide_f(ui, &s, f.clone(), r.width()));
        let selected = self.selected.is_some();
        let mut clicked = "";
        let buttons = [
            ("Filter Inspector", "Filter Inspector", selected),
            ("Filter Timeline", "Filter Timeline", selected),
            ("Clear Inspector filters", "Clear filters", active != "None"),
            ("Return timeline to all tasks", "All tasks", self.tl_filter.is_some()),
        ];
        let place = |short: bool| {
            let sizes: Vec<Vec2> = said.iter().map(|s| Vec2::new(adv(ui, s, &f).ceil(), h)).chain(buttons.iter().map(|b| Vec2::new(button_w(ui, if short { b.1 } else { b.0 }), h))).collect();
            crate::ai_panel::flow(r.min, r.width(), 8.0, &sizes)
        };
        // The short names where the others need a second row.
        let (mut at, mut high) = place(false);
        let short = high > h;
        if short {
            (at, high) = place(true);
        }
        for (s, at) in said.iter().zip(&at) {
            text_at(ui, *at, s, f.clone(), tk.fg);
        }
        for ((label, brief, on), at) in buttons.into_iter().zip(&at[said.len()..]) {
            let mut resp = button(ui, ch, at.min, if short { brief } else { label }, on, false);
            if short && brief != label {
                resp = resp.on_hover_text(label);
            }
            crate::win::mark(ui.ctx(), &format!("ci/{label}"), resp.rect);
            if resp.clicked() {
                clicked = label;
            }
        }
        match clicked {
            "Filter Inspector" => {
                let task = self.selected_task.clone().or_else(|| self.selected.as_ref().and_then(|c| c.primary_task().cloned()));
                if let Some(task) = task.filter(|t| !t.label.is_empty()) {
                    self.task_query = task.label.clone();
                    self.refresh_filtered_view(t);
                }
            }
            "Filter Timeline" => self.spotlight(ev),
            "Clear Inspector filters" => {
                let rebuild = self.bounce_only;
                self.task_query.clear();
                self.direction = "all".into();
                self.bounce_only = false;
                if rebuild {
                    self.rebuild(t);
                } else {
                    self.refresh_filtered_view(t);
                }
            }
            "Return timeline to all tasks" => ev.push(InspectorEvent::ClearTimelineFilter),
            _ => {}
        }
        high
    }

    #[allow(clippy::too_many_arguments)]
    fn workspace_ui(
        &mut self,
        ui: &mut egui::Ui,
        ws: Rect,
        inp: &InspectorInput,
        tk: &Tokens,
        ch: &Chrome,
        colorblind: bool,
        ev: &mut Vec<InspectorEvent>,
    ) {
        let handle = 11.0;
        let total = (ws.width() - handle * 2.0).max(SPLIT_PANE_MIN * 3.0);
        let mut sizes = scale_split_sizes(self.split, total);
        if self.still {
            // The columns, the frame, a scroll bar and a margin.
            let more = (self.shown_cols(ui).iter().sum::<f32>() + 28.0 - sizes[0]).clamp(0.0, (sizes[1] - SPLIT_PANE_MIN).max(0.0));
            sizes[0] += more;
            sizes[1] -= more;
        }
        let x0 = ws.left();
        let r_tree = Rect::from_min_size(ws.min, Vec2::new(sizes[0], ws.height()));
        let r_grid = Rect::from_min_size(
            Pos2::new(x0 + sizes[0] + handle, ws.top()),
            Vec2::new(sizes[1], ws.height()),
        );
        let r_right = Rect::from_min_size(
            Pos2::new(r_grid.right() + handle, ws.top()),
            Vec2::new(sizes[2], ws.height()),
        );
        // splitter handles
        for (hi, hx) in [(0usize, r_tree.right()), (1usize, r_grid.right())] {
            let hr = Rect::from_min_size(Pos2::new(hx, ws.top()), Vec2::new(handle, ws.height()));
            let resp = ui.interact(hr, ui.scope_id().with(("ci_split", hi)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.drag_started() {
                self.split_drag = Some(hi);
            }
            if resp.dragged() {
                let dx = resp.drag_delta().x;
                let mut s = sizes;
                let (a, b) = (hi, hi + 1);
                let na = (s[a] + dx).max(SPLIT_PANE_MIN);
                let nb = (s[b] - (na - s[a])).max(SPLIT_PANE_MIN);
                let na = s[a] + s[b] - nb;
                s[a] = na;
                s[b] = nb;
                self.split = s;
                self.layout_dirty = true;
            }
            let hot = resp.hovered() || resp.dragged();
            if !self.still {
                ui.painter().rect_filled(Rect::from_center_size(hr.center(), Vec2::new(3.0, 36.0)), 1.5, if hot { tk.accent_ui } else { tk.control_border });
            }
        }
        let t = inp.trace.clone();
        self.tree_ui(ui, r_tree, tk, ch, &t, ev);
        self.grid_pane_ui(ui, r_grid, tk, &t, ev);
        self.right_pane_ui(ui, r_right, tk, ch, colorblind, &t, ev);
    }

    // ---------------------------------------------------------- core tree

    /// The widths of the columns in the table: what is kept is for the usual
    /// text size, numbers in larger text need more.
    fn shown_cols(&self, ui: &egui::Ui) -> Vec<f32> {
        let shown = if self.still { 3 } else { TREE_COLS.len() };
        self.tree_cols[..shown].iter().enumerate().map(|(i, w)| (w * col_scale(ui, i)).round()).collect()
    }

    fn tree_rows(&self) -> Vec<TreeRow> {
        let mut rows = vec![];
        let push_c = |rows: &mut Vec<TreeRow>,
                      c: &Corridor,
                      depth: usize,
                      exp: &HashSet<(String, String)>| {
            rows.push(TreeRow::Corridor {
                c: c.clone(),
                depth,
            });
            if exp.contains(&c.key()) {
                for t in &c.tasks {
                    rows.push(TreeRow::Task {
                        c: c.clone(),
                        t: t.clone(),
                        depth: depth + 1,
                    });
                }
            }
        };
        if !self.groups.is_empty() {
            for (gi, g) in self.groups.iter().enumerate() {
                rows.push(TreeRow::Group(gi));
                if self.expanded_groups.contains(&g.source) {
                    for c in &g.corridors {
                        push_c(&mut rows, c, 1, &self.expanded);
                    }
                }
            }
        } else {
            for c in &self.display {
                push_c(&mut rows, c, 0, &self.expanded);
            }
        }
        rows
    }

    fn tree_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        tk: &Tokens,
        ch: &Chrome,
        t: &BtfTrace,
        ev: &mut Vec<InspectorEvent>,
    ) {
        let size = px(ui);
        let line = label_h(ui, size);
        let (row_h, head_h) = if self.still { (line + 4.0, line + 8.0) } else { (line + 6.0, line + 12.0) };
        let outer = r;
        let r = r.shrink(1.0);
        ui.painter().rect_filled(outer, R_MD, tk.win_base);
        let rows = self.tree_rows();
        let cols = self.shown_cols(ui);
        let content_w: f32 = cols.iter().sum();
        let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + head_h), r.max);
        let font = reg(size);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body)
                .id_salt("ci_tree_body"),
        );
        child.set_clip_rect(body);
        let mut clicked: Option<(usize, bool, bool)> = None; // (row, double, on_arrow)
        let reveal = if self.reveal_tree {
            self.selected_row(&rows)
        } else {
            None
        };
        self.reveal_tree = false;
        let area = egui::ScrollArea::both().id_salt("ci_tree_scroll").auto_shrink([false, false]).min_scrolled_width(1.0).min_scrolled_height(1.0);
        let out = qt_scroll_in(&mut child, tk, |ui, look| {
            area.show_viewport(ui, |ui, vp| {
                ui.set_style(look);
                let content = Vec2::new(content_w, rows.len() as f32 * row_h);
                let (rect, resp) = ui.allocate_exact_size(content.max(vp.size()), Sense::click());
                if let Some(ri) = reveal {
                    let y = rect.top() + ri as f32 * row_h;
                    ui.scroll_to_rect(
                        Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(10.0, row_h)),
                        None,
                    );
                }
                let p = ui.painter_at(ui.clip_rect());
                let hover_row = resp
                    .hover_pos()
                    .map(|pp| ((pp.y - rect.top()) / row_h) as usize)
                    .filter(|&i| i < rows.len());
                let first = ((vp.top() / row_h).floor().max(0.0)) as usize;
                let last = (((vp.bottom()) / row_h).ceil() as usize).min(rows.len());
                for (ri, row) in rows.iter().enumerate().take(last).skip(first) {
                    let y = rect.top() + ri as f32 * row_h;
                    let rr = Rect::from_min_size(
                        Pos2::new(rect.left(), y),
                        Vec2::new(rect.width(), row_h),
                    );
                    let sel = self.row_selected(row);
                    let hot = hover_row == Some(ri);
                    if sel || hot {
                        p.rect_filled(rr, 0.0, if sel { tk.selected } else { tk.hover });
                    }
                    let (cells, depth, expandable, expanded): (Vec<String>, usize, bool, bool) =
                        match row {
                            TreeRow::Group(gi) => {
                                let g = &self.groups[*gi];
                                (
                                    TREE_COLS
                                        .iter()
                                        .map(|(k, _, _)| cor::tree_cell_group(g, k))
                                        .collect(),
                                    0,
                                    !g.corridors.is_empty(),
                                    self.expanded_groups.contains(&g.source),
                                )
                            }
                            TreeRow::Corridor { c, depth } => (
                                TREE_COLS
                                    .iter()
                                    .map(|(k, _, _)| cor::tree_cell_corridor(c, k))
                                    .collect(),
                                *depth,
                                !c.tasks.is_empty(),
                                self.expanded.contains(&c.key()),
                            ),
                            TreeRow::Task { t, depth, .. } => {
                                let mut v: Vec<String> = TREE_COLS
                                    .iter()
                                    .map(|(k, _, _)| cor::tree_cell_task(t, k))
                                    .collect();
                                v[0] = format!("└── {}", t.label);
                                (v, *depth, false, false)
                            }
                        };
                    let mut x = rect.left();
                    for (ci, (cell, &w)) in cells.iter().zip(&cols).enumerate() {
                        let cr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, row_h));
                        let clip = p.with_clip_rect(cr.intersect(p.clip_rect()));
                        if ci == 0 {
                            let ind = 12.0 * (depth + 1) as f32;
                            if expandable {
                                let col = if sel { tk.on_selected } else { ch.dim };
                                chevron(&clip, Pos2::new(cr.left() + ind - 6.0, cr.center().y), !expanded, col);
                            }
                            let text = cr.with_min_x(cr.left() + ind + 5.0);
                            let cell = elide_f(ui, cell, font.clone(), (text.width() - 5.0).max(4.0));
                            qt_text(ui, &clip, text.left(), text, egui::Align::Min, &cell, font.clone(), if sel { tk.on_selected } else { tk.fg });
                        } else {
                            let cell = elide_f(ui, cell, font.clone(), (w - 10.0).max(4.0));
                            qt_text(ui, &clip, cr.right() - 5.0, cr, egui::Align::Max, &cell, font.clone(), if sel { tk.on_selected } else { tk.fg });
                        }
                        x += w;
                    }
                }
                if let Some(pp) = resp.interact_pointer_pos() {
                    if resp.clicked() || resp.double_clicked() {
                        let ri = ((pp.y - rect.top()) / row_h) as usize;
                        if ri < rows.len() {
                            let depth = match &rows[ri] {
                                TreeRow::Group(_) => 0,
                                TreeRow::Corridor { depth, .. } | TreeRow::Task { depth, .. } => {
                                    *depth
                                }
                            };
                            let ax = rect.left() + depth as f32 * 12.0;
                            let on_arrow = (ax..ax + 12.0).contains(&pp.x);
                            clicked = Some((ri, resp.double_clicked(), on_arrow));
                        }
                    }
                }
            })
        });
        // header (scrolls horizontally with the body)
        let hx = out.state.clamped_offset().x;
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), head_h));
        let hp = ui.painter_at(head);
        hp.rect_filled(head, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, tk.view_alt);
        hp.hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, tk.sep));
        let mut x = r.left() - hx;
        let hfont = semi(size);
        for (ci, (key, label, tip)) in TREE_COLS.iter().enumerate().take(cols.len()) {
            let w = cols[ci];
            let cr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(w, head_h));
            let vis = cr.intersect(head);
            if vis.is_positive() {
                let resp = ui.interact(vis, ui.scope_id().with(("ci_th", ci)), Sense::click());
                if resp.clicked() && self.col_drag.is_none() {
                    // `_on_tree_header_clicked`.
                    if self.sort_by == *key {
                        self.sort_desc = !self.sort_desc;
                    } else {
                        self.sort_by = key.to_string();
                        self.sort_desc = *key != "label";
                    }
                    self.refresh_filtered_view(t);
                }
                resp.on_hover_text(*tip);
                let sorted = self.sort_by == *key;
                let label = elide_f(ui, label, hfont.clone(), (w - if sorted { 24.0 } else { 10.0 }).max(4.0));
                // It stands over the text of its column.
                let clip = hp.with_clip_rect(vis);
                let said = if ci == 0 { qt_text(ui, &clip, cr.left() + 10.0, cr, egui::Align::Min, &label, hfont.clone(), tk.fg_dim) } else { qt_text(ui, &clip, cr.right() - 5.0, cr, egui::Align::Max, &label, hfont.clone(), tk.fg_dim) };
                if sorted {
                    let x = if ci == 0 { said.right() + 8.0 } else { said.left() - 8.0 };
                    crate::notebook_dialog::chevron(&hp, Pos2::new(x, cr.center().y), 8.0, if self.sort_desc { 0.0 } else { 0.5 }, tk.accent_ui);
                }
            }
            // column resize grip
            let grip = Rect::from_center_size(
                Pos2::new(cr.right(), head.center().y),
                Vec2::new(6.0, head_h),
            )
            .intersect(head);
            if grip.is_positive() {
                let gr = ui.interact(grip, ui.scope_id().with(("ci_tcol", ci)), Sense::drag());
                if gr.hovered() || gr.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                }
                if gr.drag_started() {
                    self.col_drag = Some((ci, w, 0.0));
                }
                if gr.dragged() {
                    if let Some((c, w0, acc)) = self.col_drag {
                        let acc = acc + gr.drag_delta().x;
                        self.tree_cols[c] = ((w0 + acc) / col_scale(ui, c)).clamp(TREE_COL_MIN, 800.0);
                        self.col_drag = Some((c, w0, acc));
                        self.layout_dirty = true;
                    }
                }
                if gr.drag_stopped() {
                    self.col_drag = None;
                }
            }
            x += w;
        }
        ui.painter().rect_stroke(outer, R_MD, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
        if let Some((ri, dbl, on_arrow)) = clicked {
            self.tree_click(&rows[ri], dbl, on_arrow, t, ev);
        }
    }

    fn row_selected(&self, row: &TreeRow) -> bool {
        let Some(s) = &self.selected else {
            return false;
        };
        match row {
            TreeRow::Group(_) => false,
            TreeRow::Corridor { c, .. } => self.selected_task.is_none() && c.key() == s.key(),
            TreeRow::Task { c, t, .. } => {
                c.key() == s.key()
                    && self
                        .selected_task
                        .as_ref()
                        .map(|x| x.mk == t.mk)
                        .unwrap_or(false)
            }
        }
    }

    fn selected_row(&self, rows: &[TreeRow]) -> Option<usize> {
        rows.iter().position(|r| self.row_selected(r)).or_else(|| {
            let s = self.selected.as_ref()?;
            rows.iter()
                .position(|r| matches!(r, TreeRow::Corridor { c, .. } if c.key() == s.key()))
        })
    }

    /// `_on_tree_click` / `_on_tree_dbl` (+ the expand arrow).
    fn tree_click(
        &mut self,
        row: &TreeRow,
        dbl: bool,
        on_arrow: bool,
        t: &BtfTrace,
        ev: &mut Vec<InspectorEvent>,
    ) {
        match row {
            TreeRow::Group(gi) => {
                let src = self.groups[*gi].source.clone();
                if !self.expanded_groups.remove(&src) {
                    self.expanded_groups.insert(src);
                }
            }
            TreeRow::Corridor { c, .. } => {
                let key = c.key();
                if on_arrow && self.expanded.contains(&key) {
                    self.expanded.remove(&key);
                } else {
                    self.expanded.insert(key);
                }
                if !on_arrow || dbl {
                    self.select_corridor(c, None, false, None, t);
                    self.pane = self.pane_after_select();
                    if dbl {
                        self.show_events(ev);
                    }
                }
            }
            TreeRow::Task { c, t: task, .. } => {
                self.expanded.insert(c.key());
                self.select_corridor(c, None, false, Some(task.clone()), t);
                if dbl {
                    self.show_events(ev);
                }
            }
        }
    }

    fn pane_after_select(&self) -> Pane {
        self.pane
    }

    // ---------------------------------------------------------- heatmap pane

    fn grid_pane_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        tk: &Tokens,
        t: &BtfTrace,
        ev: &mut Vec<InspectorEvent>,
    ) {
        let size = ui_px(ui, 10.0);
        let line = label_h(ui, size);
        let pad = 8.0 + (adv(ui, "x", &reg(size)).round() / 2.0).floor();
        let unit = if self.scope.unit.is_empty() {
            self.time_scale.clone()
        } else {
            self.scope.unit.clone()
        };
        let scope_label = if self.overview.scope_label.is_empty() {
            "Full Trace".to_string()
        } else {
            self.overview.scope_label.clone()
        };
        let lines = [
            (
                format!("Migration activity over time — {scope_label}, trace unit: {unit}"),
                dim_text(tk),
            ),
            (
                format!(
                    "Color: migration count · Hatching: synchronization handoff suspects ≥ {}%",
                    cor::HANDOFF_HATCH_PCT as i64
                ),
                dim_text(tk),
            ),
            (self.bin_summary.clone(), tk.fg),
        ];
        let mut y = r.top();
        for (s, c) in &lines {
            let at = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), line));
            let text = elide_f(ui, s, reg(size), r.width());
            let p = ui.painter_at(at);
            qt_text(ui, &p, at.left() + pad, at, egui::Align::Min, &text, reg(size), *c);
            if text != *s {
                ui.interact(at, ui.scope_id().with(("ci_meta", y as i32)), Sense::hover()).on_hover_text(s);
            }
            y += line + 1.0;
        }
        // `padding: 0px 8px 2px` of the last one.
        let gr = Rect::from_min_max(Pos2::new(r.left(), y + 2.0), r.max);
        self.grid_ui(ui, gr, tk, t, ev);
    }

    /// `_CorridorTimelineCanvas` inside its scroll area.
    fn grid_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        tk: &Tokens,
        t: &BtfTrace,
        ev: &mut Vec<InspectorEvent>,
    ) {
        let corridors = self.display.clone();
        let n = corridors.len();
        let mono = FontId::monospace((px(ui) * 0.9).round());
        // Larger where the text needs it.
        let line = (mono.size * 1.25).round();
        let (row_h, head_h, foot_h) = (ROW_H.max(line + 9.0), HEAD_H.max(line + 13.0), FOOT_H.max(line + 1.0));
        let names = corridors.iter().map(|c| c.label.as_str()).chain(["src→dst"]).map(|s| adv(ui, s, &mono).ceil()).fold(0.0, f32::max);
        let label_w = LABEL_W.max((names + 12.0).min(r.width() * 0.4));
        let content_h = head_h + n as f32 * row_h + foot_h;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("ci_grid"));
        child.set_clip_rect(r);
        let reveal = if self.reveal_grid {
            self.selected
                .as_ref()
                .and_then(|s| corridors.iter().position(|c| c.key() == s.key()))
        } else {
            None
        };
        self.reveal_grid = false;
        let bins = self.model.time_bins.max(1);
        let max_bin = self.max_bin() as f32;
        let bg = tk.win_bg;
        let fg = tk.fg_dim;
        // The colour of a cell: the more, the stronger.
        let shade = |c: Color32, k: f32| mix(tk.win_bg, c, k);
        let mut action: Option<(usize, usize, bool)> = None;
        let mut new_hover: Option<(usize, usize)> = None;
        let mut tip: Option<(Pos2, String)> = None;
        let area = egui::ScrollArea::vertical().id_salt("ci_grid_scroll").auto_shrink([false, false]).min_scrolled_height(1.0);
        qt_scroll_in(&mut child, tk, |ui, look| {
            area.show_viewport(ui, |ui, vp| {
                ui.set_style(look);
                let w = ui.available_width();
                let (rect, resp) = ui
                    .allocate_exact_size(Vec2::new(w, content_h.max(vp.height())), Sense::click());
                if let Some(ri) = reveal {
                    // `_ensure_corridor_visible`: keep the row between the sticky axis and footer.
                    let y = head_h + ri as f32 * row_h;
                    let (top, bot) = (vp.top() + head_h, vp.bottom() - foot_h);
                    if y < top {
                        ui.scroll_to_rect(
                            Rect::from_min_size(
                                Pos2::new(rect.left(), rect.top() + y - head_h),
                                Vec2::new(1.0, 1.0),
                            ),
                            Some(egui::Align::Min),
                        );
                    } else if y + row_h > bot {
                        ui.scroll_to_rect(
                            Rect::from_min_size(
                                Pos2::new(rect.left(), rect.top() + y + row_h + foot_h - 1.0),
                                Vec2::new(1.0, 1.0),
                            ),
                            Some(egui::Align::Max),
                        );
                    }
                }
                let p = ui.painter_at(ui.clip_rect());
                let o = rect.min; // content origin
                let vtop = o.y + vp.top();
                let vbot = o.y + vp.bottom();
                let plot_w = (w - label_w).max(1.0);
                let cell_w = plot_w / bins as f32;
                p.rect_filled(
                    Rect::from_min_max(Pos2::new(o.x, vtop), Pos2::new(o.x + w, vbot)),
                    0.0,
                    bg,
                );
                let plot_top = vtop + head_h;
                let plot_bot = (vbot - foot_h).max(plot_top);
                let pc = p.with_clip_rect(
                    Rect::from_min_max(Pos2::new(o.x, plot_top), Pos2::new(o.x + w, plot_bot))
                        .intersect(ui.clip_rect()),
                );
                let hatch_min = cor::HANDOFF_HATCH_PCT / 100.0;
                for (ri, c) in corridors.iter().enumerate() {
                    let y = o.y + head_h + ri as f32 * row_h;
                    if y + row_h < plot_top || y > plot_bot {
                        continue;
                    }
                    let selected = self
                        .selected
                        .as_ref()
                        .map(|s| s.key() == c.key())
                        .unwrap_or(false);
                    if selected {
                        pc.rect_filled(
                            Rect::from_min_size(Pos2::new(o.x, y), Vec2::new(w, row_h)),
                            0.0,
                            tk.selected,
                        );
                    }
                    let lf = if selected { crate::fonts::mono_bold(mono.size) } else { mono.clone() };
                    let lp = Pos2::new(o.x + label_w - 8.0, y + row_h / 2.0);
                    pc.text(lp, Align2::RIGHT_CENTER, &c.label, lf, if selected { tk.on_selected } else { fg });
                    let round = if cell_w > 7.0 { 2.0 } else { 0.0 };
                    for b in 0..bins {
                        let v = c.bins.get(b).copied().unwrap_or(0);
                        let bv = c.bounce_bins.get(b).copied().unwrap_or(0);
                        let x = o.x + label_w + b as f32 * cell_w;
                        let cell = Rect::from_min_size(
                            Pos2::new(x + 0.5, y + 2.0),
                            Vec2::new(cell_w - 1.0, row_h - 4.0),
                        );
                        if v > 0 {
                            let inten = (v as f32 / max_bin).min(1.0);
                            let ratio = bv as f64 / v as f64;
                            if ratio >= hatch_min {
                                pc.rect_filled(
                                    cell,
                                    round,
                                    shade(tk.sem_warn, 0.25 + 0.6 * inten),
                                );
                                let hp = pc.with_clip_rect(cell.intersect(pc.clip_rect()));
                                let chh = row_h - 4.0;
                                let mut s = -chh;
                                let stroke = Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(
                                        20,
                                        20,
                                        20,
                                        (89.0 + 89.0 * inten) as u8,
                                    ),
                                );
                                while s < cell_w + chh {
                                    hp.line_segment(
                                        [
                                            Pos2::new(x + 0.5 + s, y + 2.0 + chh),
                                            Pos2::new(x + 0.5 + s + chh, y + 2.0),
                                        ],
                                        stroke,
                                    );
                                    s += 3.0;
                                }
                            } else {
                                pc.rect_filled(
                                    cell,
                                    round,
                                    shade(tk.accent_ui, 0.2 + 0.75 * inten),
                                );
                            }
                        } else {
                            pc.rect_filled(
                                cell,
                                round,
                                with_alpha(tk.fg, 12),
                            );
                        }
                        let outline = Rect::from_min_size(
                            Pos2::new(x + 0.5, y + 1.0),
                            Vec2::new(cell_w - 1.0, row_h - 2.0),
                        );
                        if selected && self.highlight_bin == Some(b) {
                            pc.rect_stroke(
                                outline,
                                round,
                                Stroke::new(1.5, tk.fg),
                                StrokeKind::Inside,
                            );
                        } else if self.hover_cell == Some((ri, b)) {
                            pc.rect_stroke(
                                outline,
                                round,
                                Stroke::new(1.0, tk.fg_dim),
                                StrokeKind::Inside,
                            );
                        }
                    }
                }
                // sticky time axis
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(o.x, vtop), Vec2::new(w, head_h)),
                    0.0,
                    bg,
                );
                let af = mono.clone();
                p.text(
                    Pos2::new(o.x + label_w - 8.0, vtop + 2.0),
                    Align2::RIGHT_TOP,
                    "src→dst",
                    af.clone(),
                    fg,
                );
                let ts = self.time_scale.clone();
                let sample = format_time(self.model.t_max as f64, &ts, 3);
                let tw = |s: &str| {
                    ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), af.clone(), fg).size().x)
                };
                // The first and the last label begin and end with the axis,
                // the others are centred: these need half as much again.
                let slot = 1.5 * tw(&sample) + 12.0;
                let axis_w = (plot_w - 8.0).max(1.0);
                let n_lab = (1 + (axis_w / slot.max(1.0)) as i64).clamp(2, 7);
                let pa = p.with_clip_rect(
                    Rect::from_min_size(Pos2::new(o.x + label_w, vtop), Vec2::new(plot_w, head_h))
                        .intersect(ui.clip_rect()),
                );
                for ti in 0..n_lab {
                    let frac = if n_lab > 1 {
                        ti as f64 / (n_lab - 1) as f64
                    } else {
                        0.0
                    };
                    let ns = (self.model.t_min as f64
                        + frac * (self.model.t_max - self.model.t_min) as f64)
                        as i64;
                    let x = o.x + label_w + frac as f32 * axis_w;
                    let label = format_time(ns as f64, &ts, 3);
                    let lw = tw(&label);
                    let lx = if frac < 0.05 {
                        x.trunc()
                    } else if frac > 0.95 {
                        x.trunc() - lw
                    } else {
                        x.trunc() - (lw / 2.0).floor()
                    };
                    pa.text(
                        Pos2::new(lx, vtop + 2.0),
                        Align2::LEFT_TOP,
                        &label,
                        af.clone(),
                        fg,
                    );
                }
                // footer
                let foot_y = vbot - foot_h;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(o.x, foot_y), Vec2::new(w, foot_h)),
                    0.0,
                    bg,
                );
                if let Some((_, hb)) = self.hover_cell {
                    let hx = o.x + label_w + hb as f32 * cell_w;
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(hx, foot_y), Vec2::new(cell_w, foot_h)),
                        0.0,
                        with_alpha(tk.accent_ui, 90),
                    );
                }
                p.text(
                    Pos2::new(o.x + label_w + plot_w / 2.0, foot_y + foot_h / 2.0),
                    Align2::CENTER_CENTER,
                    "Time →",
                    af,
                    fg,
                );
                // hit testing (`_hit`)
                let hit = |pp: Pos2| -> Option<(usize, usize)> {
                    if pp.y < vtop + head_h {
                        return None;
                    }
                    let y = if pp.y > vbot - foot_h {
                        vbot - foot_h - 0.01
                    } else {
                        pp.y
                    };
                    let ri = ((y - o.y - head_h) / row_h).floor();
                    let bi = ((pp.x - o.x - label_w) / cell_w).floor();
                    if ri < 0.0 || ri as usize >= n || bi < 0.0 || bi as usize >= bins {
                        return None;
                    }
                    Some((ri as usize, bi as usize))
                };
                if let Some(pp) = resp.hover_pos() {
                    if let Some((ri, bi)) = hit(pp) {
                        new_hover = Some((ri, bi));
                        tip = Some((pp, self.bin_tip(&corridors[ri], bi)));
                    }
                }
                if resp.clicked() || resp.double_clicked() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        if let Some((ri, bi)) = hit(pp) {
                            action = Some((ri, bi, resp.double_clicked()));
                        }
                    }
                }
                if resp.clicked() {
                    self.grid_focus = true;
                }
            })
        });
        if new_hover != self.hover_cell {
            self.hover_cell = new_hover;
            ui.ctx().request_repaint();
        }
        if let Some((pp, text)) = tip {
            grid_tip(ui, r, pp, &text, tk);
        }
        if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(r) {
            self.grid_focus = false;
        }
        if let Some((ri, bi, dbl)) = action {
            let c = corridors[ri].clone();
            // `_on_grid_clicked` / `_on_show_events_bin`.
            self.select_corridor(&c, Some(bi), true, None, t);
            self.pane = Pane::Info;
            if dbl && c.bins.get(bi).copied().unwrap_or(0) > 0 {
                self.show_events(ev);
            }
        }
        if self.grid_focus && self.keys_ok && !corridors.is_empty() {
            self.grid_keys(ui, &corridors, t);
        }
    }

    /// `_handle_nav_key`.
    fn grid_keys(&mut self, ui: &egui::Ui, corridors: &[Corridor], t: &BtfTrace) {
        use egui::Key;
        let keys = [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Enter,
            Key::Space,
        ];
        let Some(k) = keys
            .iter()
            .copied()
            .find(|k| ui.input(|i| i.key_pressed(*k)))
        else {
            return;
        };
        if ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let mut ri = self
            .selected
            .as_ref()
            .and_then(|s| corridors.iter().position(|c| c.key() == s.key()))
            .unwrap_or(0);
        let bins = self.model.time_bins.max(1);
        let mut bi = self
            .highlight_bin
            .unwrap_or(corridors[ri].peak_bin)
            .min(bins - 1);
        match k {
            Key::ArrowLeft => bi = bi.saturating_sub(1),
            Key::ArrowRight => bi = (bi + 1).min(bins - 1),
            Key::ArrowUp => ri = ri.saturating_sub(1),
            Key::ArrowDown => ri = (ri + 1).min(corridors.len() - 1),
            Key::Space => {
                // `corridor_toggled` → `_toggle_corridor_expand`.
                let c = corridors[ri].clone();
                let key = c.key();
                if !self.expanded.remove(&key) {
                    self.expanded.insert(key);
                }
                let same = self.highlight_bin.is_some() && self.selected.as_ref().is_some_and(|s| s.key() == c.key());
                let window = self.chosen_window.filter(|_| same);
                self.select_window(&c, self.highlight_bin, true, None, window, t);
                return;
            }
            _ => {}
        }
        let c = corridors[ri].clone();
        self.select_corridor(&c, Some(bi), true, None, t);
        self.pane = Pane::Info;
    }

    /// `_bin_tip`.
    fn bin_tip(&self, c: &Corridor, bi: usize) -> String {
        let (lo, hi) = self.bin_range(bi);
        let n = c.bins.get(bi).copied().unwrap_or(0);
        let bv = c.bounce_bins.get(bi).copied().unwrap_or(0);
        let ts = &self.time_scale;
        let mut lines = vec![
            c.label.clone(),
            format!(
                "{} – {}",
                format_time(lo as f64, ts, 3),
                format_time(hi as f64, ts, 3)
            ),
            format!("{n} migration{}", if n != 1 { "s" } else { "" }),
        ];
        if bv != 0 {
            lines.push(format!(
                "{bv} handoff suspect{}",
                if bv != 1 { "s" } else { "" }
            ));
        }
        if n != 0 {
            // The task that moved most in this cell, not on the path as a
            // whole; the first one of equals.
            let moved = |t: &CorridorTask| t.bins.get(bi).copied().unwrap_or(0);
            if let Some(t) = c.tasks.iter().rev().max_by_key(|t| moved(t)).filter(|t| moved(t) > 0) {
                lines.push(format!("top task: {}", t.label));
            }
            lines.push("click to select bin · double-click to show events".into());
        } else {
            lines.push("empty bin — no migrations in this interval".into());
        }
        lines.join("\n")
    }

    // ---------------------------------------------------------- right pane

    #[allow(clippy::too_many_arguments)]
    fn right_pane_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        tk: &Tokens,
        ch: &Chrome,
        colorblind: bool,
        t: &BtfTrace,
        ev: &mut Vec<InspectorEvent>,
    ) {
        let size = ui_px(ui, 12.0);
        let tabs = ["Topology", "Path info"];
        let bar = Rect::from_min_size(r.min, Vec2::new(crate::form::segmented_w(ui, size, &tabs).min(r.width()), field_h(ui)));
        let id = ui.scope_id().with("ci_pane");
        if let Some(i) = crate::form::segmented_at(ui, tk, size, bar, &tabs, usize::from(self.pane == Pane::Info), id) {
            self.pane = if i == 0 { Pane::Topology } else { Pane::Info };
        }
        let body = Rect::from_min_max(Pos2::new(r.left(), bar.bottom() + 6.0), r.max);
        match self.pane {
            Pane::Topology => {
                let mut cui =
                    ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt("ci_chord"));
                let events = self.chord.show(&mut cui, body, tk, colorblind);
                for e in events {
                    self.chord_event(e, t, ev);
                }
            }
            Pane::Info => self.info_ui(ui, body, tk, ch, ev),
        }
    }

    /// `_on_chord_core` / `_on_chord_pair` / `_on_chord_corridor(_dbl)`.
    fn chord_event(&mut self, e: ChordEvent, t: &BtfTrace, ev: &mut Vec<InspectorEvent>) {
        let cores = self.model.cores.clone();
        match e {
            ChordEvent::Clear => {
                self.locked_cores.clear();
                self.clear_selection();
                self.chord.set_focus_cores(&[]);
                self.chord.set_focus_pair(None, None);
                if self.direction != "all" {
                    self.refresh_filtered_view(t);
                }
            }
            ChordEvent::Core { index, .. } => {
                if index >= cores.len() {
                    return;
                }
                self.locked_cores = vec![index];
                self.clear_selection();
                self.chord.set_focus_pair(None, None);
                self.chord.set_focus_cores(&self.locked_cores.clone());
                if self.direction != "all" {
                    self.refresh_filtered_view(t);
                }
            }
            ChordEvent::Pair(index) => {
                if index >= cores.len() {
                    return;
                }
                let cur = self.locked_cores.clone();
                if cur.len() == 1 && cur[0] != index {
                    self.locked_cores = vec![cur[0], index];
                    let (a, b) = (&cores[cur[0]], &cores[index]);
                    let found = self
                        .model
                        .all_corridors
                        .iter()
                        .find(|c| &c.from_core == a && &c.to_core == b)
                        .or_else(|| {
                            self.model
                                .all_corridors
                                .iter()
                                .find(|c| &c.from_core == b && &c.to_core == a)
                        })
                        .cloned();
                    self.pane = Pane::Topology;
                    if let Some(c) = found {
                        self.select_corridor(&c, None, true, None, t);
                        return;
                    }
                    self.clear_selection();
                    self.chord.set_focus_pair(None, None);
                    self.chord.set_focus_cores(&self.locked_cores.clone());
                    self.card = Some((
                        format!(
                            "Pair isolate: {} ↔ {}",
                            core_short_name(a),
                            core_short_name(b)
                        ),
                        vec!["No directed corridor in scope.".into()],
                    ));
                    return;
                }
                self.chord_event(ChordEvent::Core { index, side: None }, t, ev);
            }
            ChordEvent::Corridor(from, to) => {
                let found = self
                    .display
                    .iter()
                    .chain(self.model.all_corridors.iter())
                    .find(|c| c.from_core == from && c.to_core == to)
                    .cloned();
                if let Some(c) = found {
                    if !self.groups.is_empty() {
                        self.expanded_groups.insert(c.from_core.clone());
                    }
                    self.pane = Pane::Topology;
                    self.select_corridor(&c, None, true, None, t);
                }
            }
            ChordEvent::CorridorDbl(from, to) => {
                if let Some(c) = self
                    .model
                    .all_corridors
                    .iter()
                    .find(|c| c.from_core == from && c.to_core == to)
                    .cloned()
                {
                    self.select_corridor(&c, None, true, None, t);
                    self.show_events(ev);
                }
            }
        }
    }

    /// Path info page: selection actions + evidence card. As high as the
    /// pane, or higher if its text needs it: then it scrolls.
    fn info_ui(&mut self, ui: &mut egui::Ui, r: Rect, tk: &Tokens, ch: &Chrome, ev: &mut Vec<InspectorEvent>) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("ci_info").layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        let area = egui::ScrollArea::vertical().id_salt("ci_info_scroll").auto_shrink([false, false]).min_scrolled_height(1.0);
        qt_scroll_in(&mut child, tk, |ui, look| {
            area.show(ui, |ui| {
                ui.set_style(look);
                let page = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.available_width(), r.height()));
                let h = self.info_page(ui, page, tk, ch, ev);
                ui.allocate_exact_size(Vec2::new(page.width(), h), Sense::hover());
            })
        });
    }

    /// Draws the page into `r`; the height it takes.
    fn info_page(&mut self, ui: &mut egui::Ui, r: Rect, tk: &Tokens, ch: &Chrome, ev: &mut Vec<InspectorEvent>) -> f32 {
        let base = px(ui);
        let size = ui_px(ui, 12.0);
        let task = self.selected_task.clone().or_else(|| self.selected.as_ref().and_then(|c| c.primary_task().cloned()));
        let mut clicked = "";
        let mut y = r.top();
        if let Some(c) = &self.selected {
            let x = r.left() + 8.0;
            y += 8.0;
            let line = label_h(ui, size);
            text_at(ui, Rect::from_min_size(Pos2::new(x, y), Vec2::new(r.width() - 16.0, line)), &format!("{} → {} selected", c.from_core, c.to_core), semi(size), tk.fg);
            y += line + 6.0;
            let buttons = [
                ("focus", "Focus this window", true, FOCUS_WINDOW_TIP),
                ("filter", "Filter timeline", true, "Filter the timeline to the selected corridor's task / core — the Inspector filter status shows what is applied"),
                ("inspect", "Inspect task", task.is_some(), ""),
                ("ai", "Ask AI", true, ""),
            ];
            let sizes = buttons.map(|b| Vec2::new(button_w(ui, b.1), field_h(ui)));
            let (at, h) = crate::ai_panel::flow(Pos2::new(x, y), r.width() - 16.0, 6.0, &sizes);
            y += h + 4.0;
            for (at, (id, label, on, tip)) in at.into_iter().zip(buttons) {
                let resp = ui.push_id("top", |ui| button(ui, ch, at.min, label, on, false)).inner;
                if (if tip.is_empty() { resp } else { resp.on_hover_text(tip) }).clicked() {
                    clicked = id;
                }
            }
        }

        // -- the card: its text at the top, what it means at the bottom -------
        let evd = self.evidence();
        let (x, w) = (r.left() + 10.0, r.width() - 20.0);
        y += 8.0;
        let (title, lines) = match (&evd, &self.card) {
            (Some(e), _) => (e.title.clone(), e.lines.iter().map(|(k, v)| format!("{k}:  {v}")).collect::<Vec<_>>()),
            (None, Some((title, lines))) => (title.clone(), lines.clone()),
            (None, None) => {
                let g = wrap_galley(ui, "Select a core path to inspect ping-pong, dwell, and handoff suspects.", reg(base), dim_text(tk), w, 0.0);
                let h = g.size().y.round();
                // Its layout gives it all of the page, and it is in the middle.
                let top = y + ((r.bottom() - 8.0 - y - h) / 2.0).max(0.0).floor();
                paint_wrapped(ui, Pos2::new(x, top), g, base, dim_text(tk));
                self.info_clicked(clicked, task, ev);
                return y + h + 8.0 - r.top();
            }
        };
        let g = wrap_galley(ui, &title, semi(size), tk.fg, w, 0.0);
        let title_h = g.size().y.round();
        paint_wrapped(ui, Pos2::new(x, y), g, size, tk.fg);
        y += title_h + 4.0;
        let g = wrap_galley(ui, &lines.join("\n"), reg(size), tk.fg, w, 0.0);
        let text_h = g.size().y.round();
        select_label(ui, Pos2::new(x, y), g, size, "card");

        let mut below = vec![];
        if let Some(e) = &evd {
            let quality = format!("Direct: {}. Correlated: {}. {}", e.direct, e.correlated, e.limitation);
            for (k, v) in [("Assessment", &e.assessment), ("Evidence quality", &quality)] {
                below.push(rich_galley(ui, k, v, base, tk.fg, w));
            }
        }
        let mut buttons = vec![("focus", "Focus this window".to_string(), FOCUS_WINDOW_TIP)];
        if let Some(t) = evd.as_ref().and_then(|e| e.task.as_ref()).filter(|t| !t.label.is_empty()) {
            buttons.push(("inspect", format!("Inspect {}", t.label), ""));
        }
        buttons.push(("ai", "Ask AI".into(), ""));
        let sizes: Vec<Vec2> = buttons.iter().map(|b| Vec2::new(button_w(ui, &b.1), field_h(ui))).collect();
        let (_, flow_h) = crate::ai_panel::flow(Pos2::ZERO, w, 6.0, &sizes);
        let below_h: f32 = below.iter().map(|g| g.size().y.round() + 4.0).sum::<f32>() + 8.0 + flow_h + 8.0;
        let end = (y + text_h + below_h).max(r.bottom());
        y = end - below_h + 4.0;
        for g in below {
            let h = g.size().y.round();
            paint_wrapped(ui, Pos2::new(x, y), g, base, tk.fg);
            y += h + 4.0;
        }
        let (at, _) = crate::ai_panel::flow(Pos2::new(x, end - 8.0 - flow_h), w, 6.0, &sizes);
        for (at, (id, label, tip)) in at.into_iter().zip(&buttons) {
            let resp = ui.push_id("card", |ui| button(ui, ch, at.min, label, true, false)).inner;
            if (if tip.is_empty() { resp } else { resp.on_hover_text(*tip) }).clicked() {
                clicked = id;
            }
        }
        self.info_clicked(clicked, task, ev);
        end - r.top()
    }

    fn info_clicked(&mut self, id: &str, task: Option<CorridorTask>, ev: &mut Vec<InspectorEvent>) {
        match id {
            "focus" => self.show_events(ev),
            "filter" => self.spotlight(ev),
            "inspect" => ev.extend(task.map(|t| InspectorEvent::InspectTask(t.mk))),
            "ai" => ev.push(InspectorEvent::AskAi("path".into())),
            _ => {}
        }
    }
}

/// parser.py `_core_short_name`: `Core_3` → `c3`.
fn core_short_name(core: &str) -> String {
    btf_core::names::core_short_name(core)
}

/// `_scale_split_sizes(sizes, total, mins)` in points.
fn scale_split_sizes(raw: [f32; 3], total: f32) -> [f32; 3] {
    let raw: Vec<i64> = raw.iter().map(|v| v.round() as i64).collect();
    cor::scale_split_sizes(Some(&raw), total.floor() as i64, None).map(|v| v as f32)
}

/// `_ui_px(n)`: a size of the style sheets, scaled with the UI font size.
fn ui_px(ui: &egui::Ui, n: f32) -> f32 {
    let pt = (px(ui) * 8.0 / 11.0).round();
    (n * pt / 8.0).round_ties_even()
}

fn dim_text(tk: &Tokens) -> Color32 {
    tk.fg_dim
}

/// How much wider column `i` of the table is than at the usual text size.
fn col_scale(ui: &egui::Ui, i: usize) -> f32 {
    if i == 0 {
        return 1.0;
    }
    (px(ui) / crate::app::UI_FONT_PX).max(1.0)
}

/// The height of the fields and buttons.
fn field_h(ui: &egui::Ui) -> f32 {
    crate::theme::control_h(px(ui)).max(30.0)
}

/// The width of a [`button`].
fn button_w(ui: &egui::Ui, label: &str) -> f32 {
    adv(ui, label, &reg(ui_px(ui, 12.0))).ceil() + 24.0
}

/// A `_ci_button_qss` button at `at`.
fn button(ui: &mut egui::Ui, ch: &Chrome, at: Pos2, label: &str, enabled: bool, checked: bool) -> egui::Response {
    let r = Rect::from_min_size(at, Vec2::new(button_w(ui, label), field_h(ui)));
    let resp = ui.interact(r, ui.scope_id().with(("ci_btn", label)), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let tk = &ch.tk;
    let fill = match (enabled, checked) {
        (false, _) => mix(tk.win_bg, ch.btn_bg, 0.5),
        (_, true) => tk.selected,
        _ if down => tk.pressed,
        _ if hot => ch.hover,
        _ => ch.btn_bg,
    };
    ui.painter().rect(r, R_MD, fill, Stroke::new(1.0, if enabled { ch.border } else { tk.sep }), StrokeKind::Inside);
    let size = ui_px(ui, 12.0);
    let font = if checked { semi(size) } else { reg(size) };
    let c = if !enabled { tk.tb_disabled } else if checked { tk.on_selected } else { ch.text };
    qt_text(ui, &ui.painter_at(r.shrink2(Vec2::new(1.0, 0.0))), r.center().x, r, egui::Align::Center, label, font, c);
    resp
}

/// `_paint_chevron`: a small arrow around `c` that points down, or right.
pub(crate) fn chevron(p: &egui::Painter, c: Pos2, right: bool, color: Color32) {
    let pts = [(-3.5, -1.75), (0.0, 1.75), (3.5, -1.75)].map(|(x, y)| c + if right { Vec2::new(y, x) } else { Vec2::new(x, y) });
    p.add(egui::Shape::line(pts.to_vec(), Stroke::new(1.5, color)));
}

/// What a [`combo`] can show: its text, and why it can't be picked.
type Item<'a> = (&'a str, Option<&'a str>);

/// The width `_pin_inspector_combo` gives a [`combo`].
fn combo_w(ui: &egui::Ui, items: &[Item], min: f32) -> f32 {
    let f = reg(ui_px(ui, 12.0));
    (items.iter().map(|i| adv(ui, i.0, &f)).fold(0.0, f32::max).ceil() + 44.0).max(min)
}

/// `_CiComboBox`: its list is a menu; returns a newly picked row.
fn combo(ui: &mut egui::Ui, tk: &Tokens, ch: &Chrome, r: Rect, items: &[Item], sel: usize, name: &str) -> Option<usize> {
    let f = reg(ui_px(ui, 12.0));
    let resp = ui.interact(r, ui.scope_id().with(("ci_combo", name)), Sense::click());
    let p = ui.painter();
    p.rect(r, R_MD, if resp.hovered() { ch.hover } else { ch.combo_bg }, Stroke::new(1.0, ch.border), StrokeKind::Inside);
    crate::notebook_dialog::chevron(p, Pos2::new(r.right() - 14.0, r.center().y), 9.0, 0.0, ch.dim);
    let text = Rect::from_min_max(Pos2::new(r.left() + 11.0, r.top()), Pos2::new(r.right() - 24.0, r.bottom()));
    let clip = p.with_clip_rect(text.intersect(ui.clip_rect()));
    qt_text(ui, &clip, text.left(), text, egui::Align::Min, items.get(sel).map_or("", |i| i.0), f.clone(), ch.text);

    let mut picked = None;
    let frame = crate::notebook_dialog::menu_frame(ui.ctx(), tk);
    egui::Popup::menu(&resp).frame(frame).gap(4.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let w = (items.iter().map(|i| adv(ui, i.0, &f)).fold(0.0, f32::max).ceil() + 24.0).max(r.width() - 10.0);
        let h = row_h(f.size) + 2.0;
        let over = ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, Vec2::new(w, h * items.len() as f32)));
        for (i, (label, off)) in items.iter().enumerate() {
            let (at, it) = ui.allocate_exact_size(Vec2::new(w, h), if off.is_none() { Sense::click() } else { Sense::hover() });
            let hot = off.is_none() && (it.hovered() || (i == sel && !over));
            if hot {
                ui.painter().rect_filled(at, R_SM, if i == sel { tk.selected } else { tk.hover });
            }
            let c = if off.is_some() { tk.tb_disabled } else if hot && i == sel { tk.on_selected } else { ch.text };
            text_at(ui, at.with_min_x(at.left() + 10.0), label, f.clone(), c);
            if it.clicked() {
                picked = Some(i);
            }
            if let Some(why) = off.filter(|s| !s.is_empty()) {
                it.on_hover_text(why);
            }
        }
    });
    if picked.is_some() {
        egui::Popup::close_all(ui.ctx());
    }
    picked.filter(|i| *i != sel)
}

/// `<b>key</b> value`, wrapped at `w`.
fn rich_galley(ui: &egui::Ui, key: &str, value: &str, size: f32, c: Color32, w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    let line_height = Some(label_h(ui, size));
    for (s, font_id) in [(key.to_string(), bld(size)), (format!(" {value}"), reg(size))] {
        job.append(&s, 0.0, egui::TextFormat { font_id, color: c, line_height, ..Default::default() });
    }
    job.wrap.max_width = w;
    ui.painter().layout_job(job)
}

/// A one-line label of an overview: `<b>key</b> value`; its text can be selected.
fn rich_label(ui: &mut egui::Ui, r: Rect, key: &str, value: &str, size: f32, c: Color32) -> egui::Response {
    let space = adv(ui, " ", &reg(size));
    let key = &elide_f(ui, key, bld(size), (r.width() - space - adv(ui, "…", &reg(size)) - 1.0).max(1.0));
    let left = r.width() - adv(ui, key, &bld(size)) - space;
    let g = rich_galley(ui, key, &elide_f(ui, value, reg(size), left), size, c, f32::INFINITY);
    select_label(ui, r.min, g, size, key)
}

/// Text that can be selected, its first line at `at`.
fn select_label(ui: &mut egui::Ui, at: Pos2, g: Arc<egui::Galley>, size: f32, id: &str) -> egui::Response {
    let at = at - Vec2::new(0.0, crate::compare_dialog::qt_text_dy(ui, size));
    let r = Rect::from_min_size(at, g.size() + Vec2::splat(1.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("ci_label", id)).max_rect(r));
    child.add(egui::Label::new(g).selectable(true).extend())
}

/// The banner that tells which part of the trace is shown, at `at`; how high it is.
pub(crate) fn scope_banner_at(ui: &egui::Ui, tk: &Tokens, at: Pos2, w: f32, scoped: bool, badge: &str, detail: &str) -> f32 {
    let (bg, line, badge_bg) = if scoped { (tk.wash(tk.sem_warn), tk.wash_border(tk.sem_warn), tk.sem_warn) } else { (tk.view_alt, tk.sep, tk.mid) };
    let (size, small) = (px(ui), (px(ui) * 0.82).round());
    let badge = badge.to_uppercase();
    let badge_w = adv(ui, &badge, &bld(small)).ceil() + 16.0;
    let g = wrap_galley(ui, detail, reg(size), readable_on(bg, if scoped { tk.fg } else { tk.fg_dim }, 4.5), w - badge_w - 32.0, 0.0);
    let line_h = label_h(ui, size);
    let r = Rect::from_min_size(at, Vec2::new(w, g.size().y.round().max(line_h) + 14.0));
    let p = ui.painter();
    p.rect(r, R_MD, bg, Stroke::new(1.0, line), StrokeKind::Inside);
    let tag = Rect::from_min_size(Pos2::new(r.left() + 10.0, r.top() + 7.0 + (line_h - small - 6.0) / 2.0), Vec2::new(badge_w, small + 6.0));
    p.rect_filled(tag, R_SM, badge_bg);
    qt_text(ui, p, tag.center().x, tag, egui::Align::Center, &badge, bld(small), text_on(badge_bg));
    paint_wrapped(ui, Pos2::new(tag.right() + 10.0, r.top() + 7.0), g, size, tk.fg);
    r.height()
}

/// `corridorGridTip`: monospace tooltip at the pointer + 12, kept inside.
fn grid_tip(ui: &egui::Ui, r: Rect, pp: Pos2, text: &str, tk: &Tokens) {
    let font = FontId::monospace((px(ui) * 0.92).round());
    let galley = ui.fonts_mut(|f| f.layout(text.to_string(), font, tk.fg, 420.0));
    let size = galley.size() + Vec2::new(22.0, 16.0);
    let x = (pp.x + 12.0)
        .min(r.right() - size.x - 4.0)
        .max(r.left() + 4.0);
    let y = (pp.y + 12.0)
        .min(r.bottom() - size.y - 4.0)
        .max(r.top() + 4.0);
    let rect = Rect::from_min_size(Pos2::new(x, y), size);
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("ci_grid_tip"));
    let p = ui.ctx().layer_painter(layer);
    p.rect(
        rect,
        R_MD,
        tk.menu_bg,
        Stroke::new(1.0, tk.control_border),
        StrokeKind::Inside,
    );
    p.galley(rect.min + Vec2::new(11.0, 8.0), galley, tk.fg);
}

/// Python `f"{n:,}"`.
fn thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// `_pair_bounce_prefer`: default Handoff-only when the pair's bounce share
/// is high enough.
pub fn pair_bounce_prefer(
    t: &BtfTrace,
    from: &str,
    to: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> bool {
    let migs: Vec<_> = btf_core::stats::sched::migrations_in_range(t, lo, hi)
        .into_iter()
        .filter(|m| m.from_core == from && m.to_core == to)
        .collect();
    if migs.len() < PAIR_COUNT_MIN {
        return false;
    }
    let n = migs
        .iter()
        .filter(|m| t.is_lock_bounce(&m.merge_key, m.ns))
        .count();
    100.0 * n as f64 / migs.len() as f64 >= PAIR_BOUNCE_PCT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_sizes_match_python() {
        // _scale_split_sizes((1, 2, 1), 1000) == (250, 500, 250)
        assert_eq!(
            scale_split_sizes([1.0, 2.0, 1.0], 1000.0),
            [250.0, 500.0, 250.0]
        );
        // mins win: (1, 2, 1) into 480 → (160, 160, 160)
        assert_eq!(
            scale_split_sizes([1.0, 2.0, 1.0], 480.0),
            [160.0, 160.0, 160.0]
        );
    }

    /// The Inspector on a trace, with nothing selected.
    struct Page {
        trace: Arc<BtfTrace>,
        dlg: Inspector,
    }

    impl Page {
        fn new() -> Page {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example-4cores.btf.gz");
            let trace = Arc::new(btf_core::parser::parse_btf(path, None).unwrap());
            let mut p = Page { dlg: Inspector { open: true, ..Default::default() }, trace };
            p.show_range(p.trace.time_min, p.trace.time_max);
            p
        }

        fn show_range(&mut self, lo: i64, hi: i64) {
            let fit = (lo, hi) == (self.trace.time_min, self.trace.time_max);
            let inp = InspectorInput { trace: &self.trace, cursors: vec![], viewport: Some((lo, hi)), fit, tl_filter: None };
            self.dlg.refresh_scope(&inp);
        }

        fn volume(&self) -> String {
            self.dlg.evidence().unwrap().lines[0].1.clone()
        }

        fn total(&self) -> i64 {
            self.dlg.model.all_corridors.iter().map(|c| c.count).sum()
        }

        /// Where "Focus this window" and "Filter timeline" go.
        fn actions(&mut self) -> Vec<(i64, i64)> {
            let mut ev = self.dlg.test_action("jump");
            ev.extend(self.dlg.test_action("spotlight"));
            ev.iter()
                .filter_map(|e| match e {
                    InspectorEvent::Jump { lo, hi, .. } | InspectorEvent::Spotlight { lo, hi, .. } => Some((*lo, *hi)),
                    _ => None,
                })
                .collect()
        }
    }

    #[test]
    fn path_info_follows_the_scope() {
        let mut p = Page::new();
        let t = p.trace.clone();
        let c = p.dlg.model.all_corridors[0].clone();
        let task = c.tasks.last().unwrap().clone();
        p.dlg.select_corridor(&c, None, true, Some(task.clone()), &t);
        let (lo, hi) = p.dlg.selected_window().unwrap();
        p.show_range(lo, lo + 2 * (hi - lo));
        let now = p.dlg.model.all_corridors.iter().find(|x| x.label == c.label).unwrap().clone();
        assert!(now.count < c.count);
        assert_eq!(p.dlg.selected.as_ref(), Some(&now));
        assert_eq!(p.volume(), now.count.to_string());
        p.show_range(t.time_min, t.time_max);
        assert_eq!(p.dlg.selected.as_ref().unwrap().count, c.count);
        assert_eq!(p.dlg.selected_task.as_ref().unwrap().mk, task.mk);
        // The handoff suspects only, and all of them again.
        let all = p.total();
        p.dlg.bounce_only = true;
        p.dlg.rebuild(&t);
        assert!(p.total() < all);
        assert_eq!(p.volume(), p.dlg.model.all_corridors.iter().find(|x| x.label == c.label).map_or(0, |x| x.count).to_string());
    }

    #[test]
    fn a_path_without_migrations_in_the_scope_stays_selected() {
        let mut p = Page::new();
        let t = p.trace.clone();
        let c = p.dlg.model.all_corridors[0].clone();
        p.dlg.select_corridor(&c, None, true, None, &t);
        let first = t.migrations.iter().map(|m| m.ns).min().unwrap();
        p.show_range(t.time_min, first - 1);
        assert_eq!(p.volume(), "0");
        assert_eq!(p.dlg.selected_window(), None);
        assert_eq!(p.actions(), [(t.time_min, first - 1)]);
        p.show_range(t.time_min, t.time_max);
        assert_eq!(p.dlg.selected.as_ref().unwrap().count, c.count);
    }

    #[test]
    fn the_selected_time_stays_in_another_scope() {
        let mut p = Page::new();
        let t = p.trace.clone();
        let c = p.dlg.model.all_corridors[0].clone();
        p.dlg.select_corridor(&c, Some(c.peak_bin), true, None, &t);
        let (lo, hi) = p.dlg.selected_window().unwrap();
        let width = hi - lo;
        for (a, b) in [(lo - width, hi + 5 * width), (lo, hi)] {
            p.show_range(a, b);
            assert_eq!(p.dlg.selected_window(), Some((lo, hi)));
            assert!(p.dlg.bin_summary.starts_with(&format!("Selected: jump:{lo}–jump:{hi} ")), "{}", p.dlg.bin_summary);
            assert_eq!(p.actions(), [(lo, hi); 2]);
        }
        p.show_range(lo - width, hi + 5 * width);
        assert!(p.dlg.bin_summary.contains(&format!("· {} migration", c.peak_count)), "{}", p.dlg.bin_summary);
        // The marked bin is one of that time.
        let (a, b) = p.dlg.bin_range(p.dlg.highlight_bin.unwrap());
        assert!(lo <= a && b <= hi);
        // Another scope that has no part of it: there is no selected time.
        p.show_range(hi + width, hi + 9 * width);
        assert_eq!((p.dlg.selected_window(), p.dlg.highlight_bin), (None, None));
        assert!(p.dlg.ai_query_extra(&t, "burst").contains("Selected time bin: none"));
        // Choosing a bin replaces it.
        p.show_range(lo - width, hi + 5 * width);
        assert_eq!(p.dlg.selected_window(), Some((lo, hi)));
        let c = p.dlg.selected.clone().unwrap();
        p.dlg.select_corridor(&c, Some(0), true, None, &t);
        assert_eq!(p.dlg.selected_window(), Some(p.dlg.bin_range(0)));
    }

    #[test]
    fn the_ai_is_told_the_selected_bin() {
        let mut p = Page::new();
        let t = p.trace.clone();
        assert!(p.dlg.ai_query_extra(&t, "burst").contains("Selected time bin: none"));
        let c = p.dlg.display[0].clone();
        let bi = c.bins.iter().position(|n| *n > 0).unwrap();
        p.dlg.select_corridor(&c, Some(bi), true, None, &t);
        let (lo, hi) = p.dlg.bin_range(bi);
        let text = p.dlg.ai_query_extra(&t, "burst");
        assert!(text.contains(&format!("Selected time bin: jump:{lo}–jump:{hi} · ")), "{text}");
        assert!(text.contains(&format!("· {} migration", c.bins[bi])), "{text}");
        p.dlg.clear_selection();
        assert!(p.dlg.ai_query_extra(&t, "burst").contains("Selected time bin: none"));
    }

    #[test]
    fn the_tip_names_the_top_task_of_the_cell() {
        let dlg = Inspector { model: InspectorModel { time_bins: 4, t_max: 4, bin_w: 1.0, ..Default::default() }, ..Default::default() };
        let task = |label: &str, bins: Vec<i64>| CorridorTask { label: label.into(), bins, ..Default::default() };
        let c = Corridor {
            bins: vec![9, 3, 3, 2],
            tasks: vec![task("Often[1]", vec![9, 0, 2, 1]), task("Seldom[2]", vec![0, 3, 1, 1])],
            ..Default::default()
        };
        for (bi, name) in ["Often[1]", "Seldom[2]", "Often[1]", "Often[1]"].iter().enumerate() {
            assert!(dlg.bin_tip(&c, bi).contains(&format!("top task: {name}")), "{bi}");
        }
    }

    #[test]
    fn csv_parsing() {
        assert_eq!(
            parse_int_csv("1, 3 ,1", SPLIT_RATIO, 1, 8000),
            [1.0, 3.0, 1.0]
        );
        assert_eq!(parse_int_csv("1,2", SPLIT_RATIO, 1, 8000), SPLIT_RATIO);
        assert_eq!(parse_int_csv("x,2,3", SPLIT_RATIO, 1, 8000), SPLIT_RATIO);
        assert_eq!(thousands(4282), "4,282");
        assert_eq!(thousands(-1234567), "-1,234,567");
    }
}
