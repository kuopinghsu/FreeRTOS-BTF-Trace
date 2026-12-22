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
use crate::theme::{hex, Tokens};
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
const TREE_NUM_W: f32 = 56.0;
/// `_CI_FIELD_H`: the fields of the toolbar.
const FIELD_H: f32 = 22.0;
/// The buttons: `_CI_FIELD_H` and a border.
const BTN_H: f32 = 24.0;
/// `_CorridorTimelineCanvas` geometry.
const ROW_H: f32 = 22.0;
const LABEL_W: f32 = 78.0;
const HEAD_H: f32 = 28.0;
const FOOT_H: f32 = 16.0;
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
    scope: AnalysisScope,
    model: InspectorModel,
    selected: Option<Corridor>,
    selected_task: Option<CorridorTask>,
    highlight_bin: Option<usize>,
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
            scope: AnalysisScope::default(),
            model: InspectorModel::default(),
            selected: None,
            selected_task: None,
            highlight_bin: None,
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

/// `_ci_chrome_colors`.
struct Chrome {
    btn_bg: Color32,
    combo_bg: Color32,
    text: Color32,
    border: Color32,
    hover: Color32,
    accent: Color32,
    accent_hover: Color32,
    dim: Color32,
    panel: Color32,
}

fn chrome(dark: bool) -> Chrome {
    if dark {
        Chrome {
            btn_bg: hex(0x2D2D2D),
            combo_bg: hex(0x2D2D2D),
            text: hex(0xD4D4D4),
            border: hex(0x555555),
            hover: Color32::from_rgba_unmultiplied(91, 155, 213, 56),
            accent: hex(0x2A6FB2),
            accent_hover: hex(0x1A5A9A),
            dim: hex(0x858585),
            panel: hex(0x252526),
        }
    } else {
        Chrome {
            btn_bg: hex(0xF0F0F0),
            combo_bg: hex(0xFFFFFF),
            text: hex(0x1E1E1E),
            border: hex(0xAAAAAA),
            hover: hex(0xE0E8F0),
            accent: hex(0x0066CC),
            accent_hover: hex(0x1472B5),
            dim: hex(0x666666),
            panel: hex(0xF5F5F5),
        }
    }
}

/// `_hex_mix(fg, bg, t)`.
fn hex_mix(fg: Color32, bg: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (b as f32 + (a as f32 - b as f32) * t) as i32 as u8;
    Color32::from_rgb(m(fg.r(), bg.r()), m(fg.g(), bg.g()), m(fg.b(), bg.b()))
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
        self.model = cor::build_inspector_model(
            t,
            self.scope_lo,
            self.scope_hi,
            self.bounce_only,
            Some(100),
            32,
        );
        self.built = true;
        self.refresh_filtered_view(t);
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
            let task = self.selected_task.clone();
            self.fill_evidence(&s, self.highlight_bin, task.as_ref(), t);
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
            None,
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
        self.selected = Some(c.clone());
        self.selected_task = task.clone();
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
        self.fill_evidence(c, bi, task.as_ref(), t);
        if reveal_tree {
            self.reveal_tree = true;
        }
    }

    /// `_fill_evidence` (the bin summary line; the card is built at paint).
    fn fill_evidence(
        &mut self,
        c: &Corridor,
        bin: Option<usize>,
        _task: Option<&CorridorTask>,
        _t: &BtfTrace,
    ) {
        match bin {
            Some(bi) => {
                let (lo, hi) = self.bin_range(bi);
                let n = c.bins.get(bi).copied().unwrap_or(0);
                let bv = c.bounce_bins.get(bi).copied().unwrap_or(0);
                let mut extra = format!("{n} migration{}", if n == 1 { "" } else { "s" });
                if bv != 0 {
                    extra += &format!(", {bv} handoff");
                }
                self.bin_summary = format!(
                    "Selected: jump:{lo}–jump:{hi} · {}–{} · {extra}",
                    format_time(lo as f64, &self.time_scale, 3),
                    format_time(hi as f64, &self.time_scale, 3)
                );
            }
            None => self.bin_summary = "Empty bins: no migrations in that interval".into(),
        }
    }

    fn evidence(&self) -> Option<cor::Evidence> {
        let c = self.selected.as_ref()?;
        let bin = self.highlight_bin.map(|bi| self.bin_range(bi));
        cor::build_evidence(
            Some(c),
            &self.time_scale,
            self.selected_task.as_ref(),
            bin,
            Some(&self.scope.label),
        )
    }

    fn clear_selection(&mut self) {
        self.card = None;
        self.selected = None;
        self.selected_task = None;
        self.highlight_bin = None;
        self.bin_summary = "Empty bins: no migrations in that interval".into();
    }

    /// `_jump_corridor_bin` via `_on_show_events`.
    fn show_events(&mut self, ev: &mut Vec<InspectorEvent>) {
        let Some(c) = self.selected.clone() else {
            return;
        };
        let bi = self.highlight_bin.or(Some(c.peak_bin));
        let (lo, hi) = match bi {
            Some(b) => self.bin_range(b),
            None => (self.model.t_min, self.model.t_max),
        };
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
        let bi = self.highlight_bin.unwrap_or(c.peak_bin);
        let (lo, hi) = self.bin_range(bi);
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
        let (margin, gap, below, between) = if self.still { (11.0, 6.0, 6.0, 6.0) } else { (20.0, 10.0, 8.0, 14.0) };
        let area = ui.max_rect().shrink(margin);
        let mut y = self.overview_ui(ui, area, tk, &ch, ev) + gap;
        self.toolbar_ui(ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), FIELD_H + 4.0)), inp, tk, &ch);
        y += FIELD_H + 4.0 + gap;
        // `margin-top: 2px`
        let banner = Pos2::new(area.left(), y + 2.0);
        y += 2.0 + scope_banner_at(ui, tk, banner, area.width(), self.scope.scoped, if self.scope.label.is_empty() { "Full Trace" } else { &self.scope.label }, &self.scope.detail) + below;
        self.filter_bar_ui(ui, Rect::from_min_size(Pos2::new(area.left(), y + 4.0), Vec2::new(area.width(), BTN_H)), inp, tk, &ch, ev);
        y += 4.0 + BTN_H + gap;
        let foot = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - 32.0), area.max);
        let ws = Rect::from_min_max(Pos2::new(area.left(), y), Pos2::new(area.right(), foot.top() - 4.0 - gap));
        if self.display.iter().any(|c| c.count > 0) {
            self.workspace_ui(ui, ws, inp, tk, &ch, colorblind, ev);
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
        let resp = ui.interact(at, ui.scope_id().with("ci_ai"), Sense::click());
        let fill = if resp.hovered() { ch.accent_hover } else { ch.accent };
        ui.painter().rect(at.shrink(0.5), 5.5, fill, Stroke::new(1.0, ch.accent), StrokeKind::Middle);
        qt_text(ui, ui.painter(), at.center().x, at, egui::Align::Center, label, f, Color32::WHITE);
        let on = crate::ai_panel::ai_enabled();
        let tip = if on { "Open the AI Assistant with structured migration context" } else { "Enable AI Assistant in Settings → AI" };
        if resp.on_hover_text(tip).clicked() {
            ev.push(InspectorEvent::AskAi("path".into()));
        }
        let row = r.shrink2(Vec2::new(0.0, (r.height() - BTN_H) / 2.0));
        let mut x = at.right() + gap;
        for (action, label) in [
            ("path", "Investigate this path"),
            ("burst", "Explain this migration burst"),
            ("pingpong", "Verify possible ping-pong"),
            ("compare", "Compare with another trace"),
        ] {
            let b = row.with_min_x(x);
            let resp = button(ui, ch, b.min, label, true, false);
            x = resp.rect.right() + gap;
            if resp.clicked() {
                ev.push(InspectorEvent::AskAi(action.into()));
            }
        }
        let w = button_w(ui, "Close");
        button(ui, ch, Pos2::new((r.right() - w).max(x), row.top()), "Close", true, false).clicked()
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
        let rows = [if ov.evaluated { line } else { line.max(BTN_H) }, line];
        let r = Rect::from_min_size(area.min, Vec2::new(area.width(), 24.0 + line + rows[0] + rows[1]));
        ui.painter().rect_stroke(r.shrink(0.5), 5.5, Stroke::new(1.0, ch.border), StrokeKind::Middle);
        let inner = r.shrink(8.0);
        text_at(ui, Rect::from_min_size(inner.min, Vec2::new(inner.width(), line)), &ov.headline, semi(size), tk.fg);
        // QGridLayout: three columns of the same width, 16 px apart.
        let w = (inner.width() - 32.0) / 3.0;
        let mut y = inner.top() + line + 4.0;
        for (row, h) in rows.into_iter().enumerate() {
            for col in 0..3 {
                let (k, v) = &cells[row * 3 + col];
                let x = (inner.left() + col as f32 * (w + 16.0)).round();
                let mut cell = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                if *k == "Load balance" && !ov.evaluated {
                    let label = "Open load-balance details";
                    let b = cell.right() - button_w(ui, label);
                    if button(ui, ch, Pos2::new(b, y + (h - BTN_H) / 2.0), label, true, false).clicked() {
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
        // As in its scroll area: what does not fit is cut off.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("ci_toolbar"));
        let ui = &mut child;
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        let mut x = r.left();
        let mut next = |w: f32| {
            let at = Rect::from_min_size(Pos2::new(x, r.top() + 2.0), Vec2::new(w, FIELD_H));
            x += w + 8.0;
            at
        };
        let label = |ui: &egui::Ui, at: Rect, s: &str| {
            text_at(ui, at, s, f.clone(), tk.fg);
        };
        let label_w = |ui: &egui::Ui, s: &str| adv(ui, s, &f).ceil() + 6.0;

        let w = label_w(ui, "Inspector Scope");
        label(ui, next(w), "Inspector Scope");
        let scopes = [("auto", "Follow zoom"), ("full", "Full Trace"), ("viewport", "Viewport"), ("cursor", "Cursor C1–Cn")];
        let items = scopes.map(|(k, l)| (l, if k == "cursor" && !self.scope.can_cursor { Some(self.scope.cursor_disabled_reason.as_str()) } else { None }));
        let sel = scopes.iter().position(|s| s.0 == self.analysis_mode).unwrap_or(0);
        let w = combo_w(ui, &items, 128.0);
        if let Some(i) = combo(ui, tk, ch, next(w), &items, sel, "scope") {
            self.analysis_mode = scopes[i].0.into();
            self.refresh_scope(inp);
        }

        let w = label_w(ui, "Show");
        label(ui, next(w), "Show");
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
            let amber = hex(0xE8A020);
            let (fill, edge) = if self.bounce_only {
                (Color32::from_rgba_unmultiplied(232, 160, 32, 31), amber)
            } else if resp.hovered() {
                (ch.hover, ch.accent)
            } else {
                (ch.combo_bg, ch.border)
            };
            ui.painter().rect(at.shrink(0.5), 3.5, fill, Stroke::new(1.0, edge), StrokeKind::Middle);
            let (font, c) = if self.bounce_only { (semi(size), amber) } else { (f.clone(), ch.text) };
            qt_text(ui, ui.painter(), at.center().x, at, egui::Align::Center, labels[self.bounce_only as usize], font, c);
            if resp.clicked() {
                self.bounce_only = !self.bounce_only;
                self.rebuild(t);
            }
        }

        let w = label_w(ui, "Direction");
        label(ui, next(w), "Direction");
        let dirs = [("all", "All"), ("egress", "Egress Only"), ("ingress", "Ingress Only")];
        let items = dirs.map(|(_, l)| (l, None));
        let sel = dirs.iter().position(|x| x.0 == self.direction).unwrap_or(0);
        let w = combo_w(ui, &items, 108.0);
        if let Some(i) = combo(ui, tk, ch, next(w), &items, sel, "dir") {
            self.direction = dirs[i].0.into();
            self.refresh_filtered_view(t);
        }

        let w = label_w(ui, "Task filter");
        label(ui, next(w), "Task filter");
        let at = next(140.0);
        let id = ui.scope_id().with("ci_task");
        let edge = if ui.memory(|m| m.has_focus(id)) { tk.accent_ui } else { ch.border };
        ui.painter().rect(at.shrink(0.5), 3.5, ch.combo_bg, Stroke::new(1.0, edge), StrokeKind::Middle);
        let clear = Rect::from_center_size(Pos2::new(at.right() - 12.0, at.center().y), Vec2::splat(16.0));
        let mut text = at.shrink2(Vec2::new(9.0, 0.0));
        if !self.task_query.is_empty() {
            text.max.x = clear.left() - 2.0;
        }
        let hint = elide_f(ui, "Filter paths by task name or ID", f.clone(), text.width());
        let row = edit_row(ui, text, &f);
        let mut changed = line_edit_text(ui, row, &mut self.task_query, id, &hint, size, ch.text, placeholder_color(tk), false).changed();
        if !self.task_query.is_empty() {
            crate::panels::clear_mark(ui.painter(), clear.center());
            if ui.interact(clear, id.with("clear"), Sense::click()).on_hover_text("Clear").clicked() {
                self.task_query.clear();
                changed = true;
            }
        }
        if changed {
            self.refresh_filtered_view(t);
        }
    }

    fn filter_bar_ui(&mut self, ui: &mut egui::Ui, r: Rect, inp: &InspectorInput, tk: &Tokens, ch: &Chrome, ev: &mut Vec<InspectorEvent>) {
        let t = inp.trace;
        let f = reg(px(ui));
        let active = self.filter_label();
        let timeline = match &self.tl_filter {
            Some((label, n)) => format!("{n} task(s): {label}"),
            None => "None".into(),
        };
        let mut x = r.left();
        for s in [format!("Inspector filters: {active}"), format!("Timeline filter: {timeline}")] {
            text_at(ui, r.with_min_x(x), &s, f.clone(), tk.fg);
            x += adv(ui, &s, &f).ceil() + 8.0;
        }
        let selected = self.selected.is_some();
        let mut clicked = "";
        for (label, on) in [
            ("Filter Inspector", selected),
            ("Filter Timeline", selected),
            ("Clear Inspector filters", active != "None"),
            ("Return timeline to all tasks", self.tl_filter.is_some()),
        ] {
            let resp = button(ui, ch, Pos2::new(x, r.top()), label, on, false);
            x = resp.rect.right() + 8.0;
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
        let handle = 6.0;
        let total = (ws.width() - handle * 2.0).max(SPLIT_PANE_MIN * 3.0);
        let mut sizes = scale_split_sizes(self.split, total);
        if self.still {
            // The columns, the frame, a scroll bar and a margin.
            let more = (self.shown_cols().iter().sum::<f32>() + 28.0 - sizes[0]).clamp(0.0, (sizes[1] - SPLIT_PANE_MIN).max(0.0));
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
                ui.painter().rect_filled(hr, 0.0, if hot { tk.accent } else { tk.sep });
            }
        }
        let t = inp.trace.clone();
        self.tree_ui(ui, r_tree, tk, ch, &t, ev);
        self.grid_pane_ui(ui, r_grid, tk, &t, ev);
        self.right_pane_ui(ui, r_right, tk, ch, colorblind, &t, ev);
    }

    // ---------------------------------------------------------- core tree

    /// The widths of the columns in the table.
    fn shown_cols(&self) -> &[f32] {
        &self.tree_cols[..if self.still { 3 } else { TREE_COLS.len() }]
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
        // The native frame: a hairline, and the palette's Base inside.
        let edge = if tk.dark { [hex(0x0A0A0A), hex(0x0D0D0D)] } else { [hex(0x8E8E8E), hex(0xB6B6B6)] };
        let outer = r;
        let r = r.shrink(1.0);
        let pa = ui.painter();
        pa.rect_filled(r, 0.0, tk.win_base);
        for x in [outer.left() + 0.25, outer.right() - 0.75] {
            pa.vline(x, outer.top()..=outer.bottom() - 0.5, Stroke::new(0.5, edge[1]));
        }
        pa.hline(outer.left()..=outer.right() - 0.5, outer.top() + 0.25, Stroke::new(0.5, edge[0]));
        pa.hline(outer.left()..=outer.right() - 0.5, outer.bottom() - 0.75, Stroke::new(0.5, edge[1]));
        let rows = self.tree_rows();
        let content_w: f32 = self.shown_cols().iter().sum();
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
                    if sel {
                        // The part before the text has the palette's color below it.
                        let depth = match row {
                            TreeRow::Group(_) => 0,
                            TreeRow::Corridor { depth, .. } | TreeRow::Task { depth, .. } => *depth,
                        };
                        p.rect_filled(rr.with_max_x(rr.left() + 12.0 * (depth + 1) as f32), 0.0, tk.accent);
                        p.rect_filled(rr, 0.0, Color32::from_rgba_unmultiplied(100, 160, 255, if hot { 92 } else { 71 }));
                    } else if hot {
                        p.rect_filled(rr, 0.0, Color32::from_rgba_unmultiplied(127, 127, 127, 46));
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
                    for (ci, (cell, &w)) in cells.iter().zip(self.shown_cols()).enumerate() {
                        let cr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, row_h));
                        let clip = p.with_clip_rect(cr.intersect(p.clip_rect()));
                        if ci == 0 {
                            let ind = 12.0 * (depth + 1) as f32;
                            if expandable {
                                let col = if sel { Color32::WHITE } else { ch.dim };
                                chevron(&clip, Pos2::new(cr.left() + ind - 6.0, cr.center().y), !expanded, col);
                            }
                            let text = cr.with_min_x(cr.left() + ind + 5.0);
                            let cell = elide_f(ui, cell, font.clone(), (text.width() - 5.0).max(4.0));
                            qt_text(ui, &clip, text.left(), text, egui::Align::Min, &cell, font.clone(), tk.fg);
                        } else {
                            let cell = elide_f(ui, cell, font.clone(), (w - 10.0).max(4.0));
                            qt_text(ui, &clip, cr.right() - 5.0, cr, egui::Align::Max, &cell, font.clone(), tk.fg);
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
        hp.rect_filled(head, 0.0, if tk.dark { hex(0x2D2D2D) } else { hex(0xE0E0E0) });
        let mut x = r.left() - hx;
        let sep = Color32::from_rgba_unmultiplied(127, 127, 127, 102);
        for (ci, (key, label, tip)) in TREE_COLS.iter().enumerate().take(self.shown_cols().len()) {
            let w = self.tree_cols[ci];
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
                let label = elide_f(ui, label, font.clone(), (w - if sorted { 22.0 } else { 9.0 }).max(4.0));
                qt_text(ui, &hp.with_clip_rect(vis), cr.left() + 4.0, cr, egui::Align::Min, &label, font.clone(), tk.fg);
                if sorted {
                    let c = Pos2::new(cr.right() - 11.0, cr.center().y);
                    let v = if self.sort_desc { 2.0 } else { -2.0 };
                    let pts = vec![c + Vec2::new(-3.75, -v), c + Vec2::new(0.0, v), c + Vec2::new(3.75, -v)];
                    hp.add(egui::Shape::line(pts, Stroke::new(1.5, tk.fg)));
                }
            }
            hp.vline(cr.right() - 0.5, head.y_range(), Stroke::new(1.0, sep));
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
                        self.tree_cols[c] = (w0 + acc).clamp(TREE_COL_MIN, 800.0);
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
        let content_h = HEAD_H + n as f32 * ROW_H + FOOT_H;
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
        let fg = hex(0x888888);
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
                    let y = HEAD_H + ri as f32 * ROW_H;
                    let (top, bot) = (vp.top() + HEAD_H, vp.bottom() - FOOT_H);
                    if y < top {
                        ui.scroll_to_rect(
                            Rect::from_min_size(
                                Pos2::new(rect.left(), rect.top() + y - HEAD_H),
                                Vec2::new(1.0, 1.0),
                            ),
                            Some(egui::Align::Min),
                        );
                    } else if y + ROW_H > bot {
                        ui.scroll_to_rect(
                            Rect::from_min_size(
                                Pos2::new(rect.left(), rect.top() + y + ROW_H + FOOT_H - 1.0),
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
                let plot_w = (w - LABEL_W).max(1.0);
                let cell_w = plot_w / bins as f32;
                p.rect_filled(
                    Rect::from_min_max(Pos2::new(o.x, vtop), Pos2::new(o.x + w, vbot)),
                    0.0,
                    bg,
                );
                let plot_top = vtop + HEAD_H;
                let plot_bot = (vbot - FOOT_H).max(plot_top);
                let pc = p.with_clip_rect(
                    Rect::from_min_max(Pos2::new(o.x, plot_top), Pos2::new(o.x + w, plot_bot))
                        .intersect(ui.clip_rect()),
                );
                let hatch_min = cor::HANDOFF_HATCH_PCT / 100.0;
                for (ri, c) in corridors.iter().enumerate() {
                    let y = o.y + HEAD_H + ri as f32 * ROW_H;
                    if y + ROW_H < plot_top || y > plot_bot {
                        continue;
                    }
                    let selected = self
                        .selected
                        .as_ref()
                        .map(|s| s.key() == c.key())
                        .unwrap_or(false);
                    if selected {
                        pc.rect_filled(
                            Rect::from_min_size(Pos2::new(o.x, y), Vec2::new(w, ROW_H)),
                            0.0,
                            Color32::from_rgba_unmultiplied(100, 160, 255, 30),
                        );
                    }
                    // `_monospace_font(8)` is 11 px on macOS; bold when selected.
                    let lf = if selected { crate::fonts::mono_bold(11.0) } else { FontId::monospace(11.0) };
                    let lp = Pos2::new(o.x + LABEL_W - 4.0, y + ROW_H / 2.0);
                    pc.text(lp, Align2::RIGHT_CENTER, &c.label, lf, fg);
                    for b in 0..bins {
                        let v = c.bins.get(b).copied().unwrap_or(0);
                        let bv = c.bounce_bins.get(b).copied().unwrap_or(0);
                        let x = o.x + LABEL_W + b as f32 * cell_w;
                        let cell = Rect::from_min_size(
                            Pos2::new(x + 0.5, y + 2.0),
                            Vec2::new(cell_w - 1.0, ROW_H - 4.0),
                        );
                        if v > 0 {
                            let inten = (v as f32 / max_bin).min(1.0);
                            let ratio = bv as f64 / v as f64;
                            if ratio >= hatch_min {
                                pc.rect_filled(
                                    cell,
                                    0.0,
                                    Color32::from_rgba_unmultiplied(
                                        232,
                                        120,
                                        32,
                                        (51.0 + 140.0 * inten) as u8,
                                    ),
                                );
                                let hp = pc.with_clip_rect(cell.intersect(pc.clip_rect()));
                                let chh = ROW_H - 4.0;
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
                                    0.0,
                                    Color32::from_rgba_unmultiplied(
                                        70,
                                        130,
                                        220,
                                        (38.0 + 191.0 * inten) as u8,
                                    ),
                                );
                            }
                        } else {
                            pc.rect_filled(
                                cell,
                                0.0,
                                Color32::from_rgba_unmultiplied(127, 127, 127, 15),
                            );
                        }
                        let outline = Rect::from_min_size(
                            Pos2::new(x + 0.5, y + 1.0),
                            Vec2::new(cell_w - 1.0, ROW_H - 2.0),
                        );
                        if selected && self.highlight_bin == Some(b) {
                            pc.rect_stroke(
                                outline,
                                0.0,
                                Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(255, 220, 80, 220),
                                ),
                                StrokeKind::Inside,
                            );
                        } else if self.hover_cell == Some((ri, b)) {
                            pc.rect_stroke(
                                outline,
                                0.0,
                                Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(180, 200, 255, 180),
                                ),
                                StrokeKind::Inside,
                            );
                        }
                    }
                }
                // sticky time axis
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(o.x, vtop), Vec2::new(w, HEAD_H)),
                    0.0,
                    bg,
                );
                let af = FontId::monospace(11.0);
                p.text(
                    Pos2::new(o.x + 4.0, vtop + 2.0),
                    Align2::LEFT_TOP,
                    "src→dst",
                    af.clone(),
                    fg,
                );
                let ts = self.time_scale.clone();
                let sample = format_time(self.model.t_max as f64, &ts, 3);
                let tw = |s: &str| {
                    ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), af.clone(), fg).size().x)
                };
                let slot = tw(&sample) + 10.0;
                let axis_w = (plot_w - 8.0).max(1.0);
                let n_lab = ((axis_w / slot.max(1.0)) as i64).clamp(2, 7);
                let pa = p.with_clip_rect(
                    Rect::from_min_size(Pos2::new(o.x + LABEL_W, vtop), Vec2::new(plot_w, HEAD_H))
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
                    let x = o.x + LABEL_W + frac as f32 * axis_w;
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
                let foot_y = vbot - FOOT_H;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(o.x, foot_y), Vec2::new(w, FOOT_H)),
                    0.0,
                    bg,
                );
                if let Some((_, hb)) = self.hover_cell {
                    let hx = o.x + LABEL_W + hb as f32 * cell_w;
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(hx, foot_y), Vec2::new(cell_w, FOOT_H)),
                        0.0,
                        Color32::from_rgba_unmultiplied(91, 155, 213, 90),
                    );
                }
                p.text(
                    Pos2::new(o.x + LABEL_W + plot_w / 2.0, foot_y + FOOT_H / 2.0),
                    Align2::CENTER_CENTER,
                    "Time →",
                    af,
                    fg,
                );
                // hit testing (`_hit`)
                let hit = |pp: Pos2| -> Option<(usize, usize)> {
                    if pp.y < vtop + HEAD_H {
                        return None;
                    }
                    let y = if pp.y > vbot - FOOT_H {
                        vbot - FOOT_H - 0.01
                    } else {
                        pp.y
                    };
                    let ri = ((y - o.y - HEAD_H) / ROW_H).floor();
                    let bi = ((pp.x - o.x - LABEL_W) / cell_w).floor();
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
                self.select_corridor(&c, self.highlight_bin, true, None, t);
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
            if let Some(t) = c.tasks.first() {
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
        let first = button(ui, ch, r.min + Vec2::splat(4.0), "Topology", true, self.pane == Pane::Topology);
        if first.clicked() {
            self.pane = Pane::Topology;
        }
        if button(ui, ch, first.rect.right_top() + Vec2::new(4.0, 0.0), "Path info", true, self.pane == Pane::Info).clicked() {
            self.pane = Pane::Info;
        }
        let body = Rect::from_min_max(Pos2::new(r.left(), first.rect.bottom() + 2.0), r.max);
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
            let sizes = buttons.map(|b| Vec2::new(button_w(ui, b.1), BTN_H));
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
        let sizes: Vec<Vec2> = buttons.iter().map(|b| Vec2::new(button_w(ui, &b.1), BTN_H)).collect();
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

/// `_dim_css_color`: between the text and the window behind it.
fn dim_text(tk: &Tokens) -> Color32 {
    let m = |fg: u8, bg: u8| (bg as f32 * 0.55 + fg as f32 * 0.45) as u8;
    Color32::from_rgb(m(tk.fg.r(), tk.win_bg.r()), m(tk.fg.g(), tk.win_bg.g()), m(tk.fg.b(), tk.win_bg.b()))
}

/// The width of a [`button`].
fn button_w(ui: &egui::Ui, label: &str) -> f32 {
    adv(ui, label, &reg(ui_px(ui, 12.0))).ceil() + 22.0
}

/// A `_ci_button_qss` button at `at`.
fn button(ui: &mut egui::Ui, ch: &Chrome, at: Pos2, label: &str, enabled: bool, checked: bool) -> egui::Response {
    let r = Rect::from_min_size(at, Vec2::new(button_w(ui, label), BTN_H));
    let resp = ui.interact(r, ui.scope_id().with(("ci_btn", label)), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let fill = if down {
        ch.accent
    } else if hot || checked {
        ch.hover
    } else {
        ch.btn_bg
    };
    let edge = if hot { ch.accent } else { ch.border };
    ui.painter().rect(r.shrink(0.5), 3.5, fill, Stroke::new(1.0, edge), StrokeKind::Middle);
    let size = ui_px(ui, 12.0);
    let font = if checked { semi(size) } else { reg(size) };
    let c = if !enabled {
        hex(0x888888)
    } else if down {
        Color32::WHITE
    } else {
        ch.text
    };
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
    let edge = Stroke::new(1.0, ch.border);
    p.rect(r.shrink(0.5), 3.5, ch.combo_bg, edge, StrokeKind::Middle);
    p.vline(r.right() - 17.5, r.shrink(1.0).y_range(), edge);
    chevron(p, Pos2::new(r.right() - 9.0, r.center().y), false, ch.text);
    let text = Rect::from_min_max(Pos2::new(r.left() + 7.0, r.top()), Pos2::new(r.right() - 18.0, r.bottom()));
    let clip = p.with_clip_rect(text.intersect(ui.clip_rect()));
    qt_text(ui, &clip, text.left(), text, egui::Align::Min, items.get(sel).map_or("", |i| i.0), f.clone(), ch.text);

    let mut picked = None;
    let frame = egui::Frame::new().fill(if tk.dark { ch.panel } else { ch.combo_bg }).stroke(edge).corner_radius(8).inner_margin(2);
    egui::Popup::menu(&resp).frame(frame).gap(0.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let w = (items.iter().map(|i| adv(ui, i.0, &f)).fold(0.0, f32::max).ceil() + 12.0).max(r.width() - 6.0);
        let h = 26.0;
        let over = ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, Vec2::new(w, h * items.len() as f32)));
        for (i, (label, off)) in items.iter().enumerate() {
            let (at, it) = ui.allocate_exact_size(Vec2::new(w, h), if off.is_none() { Sense::click() } else { Sense::hover() });
            let hot = off.is_none() && (it.hovered() || (i == sel && !over));
            if hot {
                ui.painter().rect_filled(at, 4.0, tk.accent);
            }
            let c = if off.is_some() {
                hex(0x888888)
            } else if hot {
                Color32::WHITE
            } else {
                ch.text
            };
            text_at(ui, at.with_min_x(at.left() + 6.0), label, f.clone(), c);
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
    let left = r.width() - adv(ui, key, &bld(size)) - adv(ui, " ", &reg(size));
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

/// `_apply_scope_banner` at `at`; how high it is.
pub(crate) fn scope_banner_at(ui: &egui::Ui, tk: &Tokens, at: Pos2, w: f32, scoped: bool, badge: &str, detail: &str) -> f32 {
    let ch = chrome(tk.dark);
    let (bg, edge, badge_bg, badge_fg, fg) = match (scoped, tk.dark) {
        (true, true) => (hex(0x4E342E), hex(0xFF9800), hex(0xFF9800), hex(0x1A1200), hex(0xFFE0B2)),
        (true, false) => (hex(0xFFF3E0), hex(0xF57C00), hex(0xFF9800), hex(0x1A1200), hex(0x5D4037)),
        _ => (hex_mix(ch.dim, ch.panel, 0.10), ch.dim, ch.border, ch.text, ch.dim),
    };
    let size = px(ui);
    let line_height = Some(label_h(ui, size));
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat { font_id: bld(size), color: badge_fg, background: badge_bg, expand_bg: 0.0, extra_letter_spacing: 0.5, line_height, ..Default::default() };
    job.append(&format!("\u{a0}{}\u{a0}", badge.to_uppercase()), 0.0, format);
    job.append(&format!("\u{a0}\u{a0}{detail}"), 0.0, egui::TextFormat { font_id: reg(size), color: fg, line_height, ..Default::default() });
    let indent = (adv(ui, "x", &reg(size)).round() / 2.0).floor();
    job.wrap.max_width = w - 28.0 - indent;
    let g = ui.painter().layout_job(job);
    let r = Rect::from_min_size(at, Vec2::new(w, g.size().y.round() + 16.0));
    let p = ui.painter();
    p.rect_filled(r, 4.0, bg);
    // Its line on the left has the round corners cut off at an angle.
    p.rect_filled(Rect::from_min_max(Pos2::new(r.left(), r.top() + 3.8), Pos2::new(r.left() + 4.0, r.bottom() - 3.8)), 0.0, edge);
    for (y, down) in [(r.top(), 1.0), (r.bottom(), -1.0)] {
        let cap = [(0.0, 4.0), (0.3, 2.5), (1.2, 1.2), (2.7, 0.0), (5.4, 2.7), (4.0, 4.0)];
        p.add(egui::Shape::convex_polygon(cap.map(|(x, v)| Pos2::new(r.left() + x, y + v * down)).to_vec(), edge, Stroke::NONE));
    }
    paint_wrapped(ui, r.min + Vec2::new(16.0 + indent, 8.0), g, size, fg);
    r.height()
}

/// `corridorGridTip`: monospace tooltip at the pointer + 12, kept inside.
fn grid_tip(ui: &egui::Ui, r: Rect, pp: Pos2, text: &str, tk: &Tokens) {
    let font = FontId::monospace(11.0);
    let galley = ui.fonts_mut(|f| f.layout(text.to_string(), font, tk.fg, 360.0));
    let size = galley.size() + Vec2::new(16.0, 12.0);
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
        4.0,
        tk.win_bg,
        Stroke::new(1.0, tk.control_border),
        StrokeKind::Inside,
    );
    p.galley(rect.min + Vec2::new(8.0, 6.0), galley, tk.fg);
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
        .filter(|m| t.lock_bounce_migration_ns.contains(&m.ns))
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
