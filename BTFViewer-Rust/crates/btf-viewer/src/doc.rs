//! Per-tab document state: the trace plus its view model (zoom/scroll, rows,
//! cursors, marks, selection, filters, undo) — `TimelineScene` + `TimelineView`
//! state in the Python app.

use crate::measure::Measurement;
use crate::cpuload::{compute_bins, CpuBins};
use btf_core::names::*;
use btf_core::BtfTrace;
use egui::Color32;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const RULER_HEIGHT: f32 = 40.0;
/// The ruler of the vertical layout is a column.
pub const RULER_WIDTH: f32 = 120.0;
pub const VSCROLL_W: f32 = 10.0;
/// The size of the scroll bar for the time. Only the vertical layout shows
/// one when the whole trace is in view.
pub fn time_bar(vertical: bool, at_fit: bool) -> f32 {
    match (vertical, at_fit) {
        (false, true) => 0.0,
        (true, true) => VSCROLL_W,
        _ => 12.0,
    }
}
pub const AUTO_EXPAND_CORES_MAX: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: u64,
    pub ns: i64,
    pub label: String,
    pub bookmark: bool,
}

fn bookmark_label(ns: i64, time_scale: &str, decimals: usize) -> String {
    format!("Bookmark @{}", btf_core::timefmt::format_time_web(ns as f64, time_scale, decimals))
}

impl Mark {
    pub fn color(&self) -> Color32 {
        if self.bookmark {
            crate::theme::hex(0xFFD700)
        } else {
            crate::theme::hex(0xFF8C00)
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    cursors: Vec<i64>,
    bookmarks: Vec<Mark>,
    annotations: Vec<Mark>,
    measurements: Vec<Measurement>,
    next_id: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SegKey {
    pub mk: String,
    pub start: i64,
    pub end: i64,
    pub core: String,
}

/// A row to centre vertically on the next timeline frame (`centerOn(…,
/// orth)` after `task_orth_scene_span` / `interval_orth_scene_span` /
/// `sti_channel_orth_scene_span`).
#[derive(Clone, Debug)]
pub enum Reveal {
    /// A task row; in core view the core's sub-row (or the core row).
    Task {
        mk: String,
        core: Option<String>,
    },
    Interval(String),
    Sti(String),
    /// The row of a measurement.
    Key(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealHow {
    /// Always centre the row.
    Center,
    /// Only when part of it is outside the view.
    IfCut,
    /// Only when all of it is outside the view.
    IfHidden,
}

/// The task segments by start (`_ensure_seg_nav_cache`), as places in
/// `trace.segments`.
#[derive(Default)]
pub struct SegNav {
    pub all: Vec<u32>,
    pub by_core: HashMap<btf_core::Sym, Vec<u32>>,
    /// Task name → merge key; tasks that are skipped are missing.
    pub keys: HashMap<btf_core::Sym, String>,
}

pub struct ZoomHist {
    pub tpp: f64,
    pub center: f64,
    pub scroll_y: f32,
    pub fit: bool,
    pub seg: SegKey,
    /// The scale after the zoom.
    pub zoomed_tpp: f64,
}

pub struct Doc {
    /// Stays with the trace while tabs open, close and move.
    pub id: u64,
    pub trace: Arc<BtfTrace>,
    pub path: String,
    pub name: String,
    pub cpu: CpuBins,

    // zoom / scroll (native time units)
    pub tpp: f64,
    /// Settings → 1:1 zoom level, in nanoseconds per pixel, and the same in
    /// the trace's unit as far as the whole trace is wider than that.
    pub tpp_ns: f64,
    pub tpp_min: f64,
    pub tpp_fit: f64,
    pub t0: f64,
    pub fit_mode: bool,
    pub scroll_y: f32,
    pub label_width: f32,
    /// Time runs from top to bottom, and the rows are columns. Everything
    /// here is laid out the same way in both layouts: "x" and "width" follow
    /// the time, "y" and "height" the rows.
    pub vertical: bool,
    /// The timeline's size along the time (`vp_w`) and along the rows
    /// (`vp_h`), without the scroll bars; updated each frame.
    pub vp_w: f32,
    pub vp_h: f32,
    /// Where each layout was left: the instant and the row position in the
    /// middle, and the scale (`_view_pos_by_orientation`).
    left_at: [Option<(f64, f32, f64)>; 2],

    pub core_view: bool,
    pub expanded_cores: HashSet<String>,
    pub sti_expanded: HashSet<String>,
    pub cpu_collapsed: HashSet<String>,

    pub cursors: Vec<i64>,
    pub bookmarks: Vec<Mark>,
    pub annotations: Vec<Mark>,
    pub measurements: Vec<Measurement>,
    pub next_mark_id: u64,
    /// The marks as the settings file has them.
    pub marks_saved: crate::trace_memory::Marks,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,

    pub hover_ns: Option<i64>,
    /// Where the CPU load was last drawn: the pointer over it moves the hover
    /// line, too.
    pub load_rect: egui::Rect,
    pub locked_task: Option<String>,
    /// The task under the pointer in the legend.
    pub hover_task: Option<String>,
    pub locked_segment: Option<SegKey>,
    /// `(start, end, scroll_y)` to show once the viewport size is known.
    pub pending_view: Option<(f64, f64, f32)>,
    /// Row to centre vertically on the next frame.
    pub reveal: Option<Reveal>,
    /// How far `reveal` goes for a row that can be seen already.
    pub reveal_how: RevealHow,
    /// Segments in time order, for the Tab key.
    nav: Option<Arc<SegNav>>,
    pub zoom_history: Vec<ZoomHist>,

    // filters
    pub legend_filter: String,
    pub migrated_only: bool,
    pub core_filter: HashSet<String>,
    /// The cores that each task runs on (`_task_core_sets`).
    task_cores: std::sync::OnceLock<HashMap<String, HashSet<String>>>,
    /// Inspector spotlight (`_heatmap_filter_mks`, `_heatmap_filter_label`).
    pub heatmap_filter: Option<(HashSet<String>, String)>,

    // find
    pub find_query: String,
    pub find_mode: usize,
    pub find_hits: Vec<i64>,
    pub find_pos: Option<usize>,
    pub find_marker: Option<i64>,
    /// The annotations as they were searched.
    pub find_notes: Vec<(i64, String)>,

    /// Timeline incident markers, and the scope they were worked out for.
    pub incident_marks: Vec<f64>,
    pub incident_scope: Option<Option<(i64, i64)>>,

    // Investigation Notebook (`tab._investigation` / `tab._notebook_history`)
    pub investigation: Option<serde_json::Value>,
    pub notebook_history: Option<serde_json::Value>,
}

/// Timeline view captured when the inspector opens.
#[derive(Clone, Debug)]
pub struct ViewSnap {
    pub fit: bool,
    pub tpp: f64,
    pub center: f64,
    pub scroll_y: f32,
    pub vertical: bool,
    pub cursors: Vec<i64>,
}

static NEXT_DOC_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Doc {
    pub fn new(trace: Arc<BtfTrace>, tpp_default_ns: f64) -> Self {
        let mult = btf_core::timefmt::ns_multiplier(&trace.time_scale);
        let expanded = if trace.core_names.len() <= AUTO_EXPAND_CORES_MAX {
            trace.core_names.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let cpu = compute_bins(&trace);
        let path = trace.path.clone();
        Self {
            id: NEXT_DOC_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: btf_core::io::trace_display_name(&path),
            path,
            cpu,
            tpp: 1.0,
            tpp_ns: tpp_default_ns,
            tpp_min: tpp_default_ns / mult,
            tpp_fit: 1.0,
            t0: trace.time_min as f64,
            fit_mode: true,
            scroll_y: 0.0,
            label_width: 160.0,
            vertical: false,
            vp_w: 1200.0,
            vp_h: 600.0,
            left_at: [None; 2],
            core_view: false,
            expanded_cores: expanded,
            sti_expanded: HashSet::new(),
            cpu_collapsed: HashSet::new(),
            cursors: vec![],
            bookmarks: vec![],
            annotations: vec![],
            measurements: vec![],
            next_mark_id: 1,
            marks_saved: (vec![], vec![], vec![], 1),
            undo: vec![],
            redo: vec![],
            hover_ns: None,
            load_rect: egui::Rect::NOTHING,
            locked_task: None,
            locked_segment: None,
            reveal: None,
            reveal_how: RevealHow::Center,
            nav: None,
            zoom_history: vec![],
            legend_filter: String::new(),
            migrated_only: false,
            core_filter: HashSet::new(),
            task_cores: Default::default(),
            hover_task: None,
            heatmap_filter: None,
            investigation: None,
            notebook_history: None,
            pending_view: None,
            find_query: String::new(),
            find_mode: 0,
            find_hits: vec![],
            find_pos: None,
            find_marker: None,
            find_notes: vec![],
            incident_marks: vec![],
            incident_scope: None,
            trace,
        }
    }

    // ------------------------------------------------------------ layout
    /// The ruler's size across the time.
    pub fn ruler(&self) -> f32 {
        if self.vertical { RULER_WIDTH } else { RULER_HEIGHT }
    }

    /// The timeline's size on the screen, without the scroll bars.
    pub fn screen_size(&self) -> egui::Vec2 {
        if self.vertical { egui::vec2(self.vp_h, self.vp_w) } else { egui::vec2(self.vp_w, self.vp_h) }
    }

    /// `TimelineView.set_horizontal`: each layout keeps its own place.
    pub fn set_vertical(&mut self, vertical: bool) {
        if self.vertical == vertical {
            return;
        }
        let avail = |w: f32, d: &Self| f64::from((w - d.label_width).max(100.0));
        let span = avail(self.vp_w, self) * self.tpp;
        let (lo, hi) = (self.trace.time_min as f64, self.trace.time_max as f64);
        let mid = |d: &Self| f64::from(d.vp_w / 2.0 - d.label_width);
        let ns = (self.t0 + mid(self) * self.tpp).clamp(lo, hi);
        let here = (ns, self.scroll_y + self.vp_h / 2.0, self.tpp);
        self.left_at[usize::from(self.vertical)] = Some(here);
        // The same place on the screen, with the scroll bars of the other
        // layout.
        let bars = |v: bool| time_bar(v, self.at_fit());
        let (along, across) = (self.vp_w + VSCROLL_W, self.vp_h + bars(self.vertical));
        (self.vp_w, self.vp_h) = (across - VSCROLL_W, along - bars(vertical));
        self.vertical = vertical;
        self.update_fit();
        if self.fit_mode {
            self.scroll_y = 0.0;
            return;
        }
        let (ns, row, tpp) = self.left_at[usize::from(vertical)].unwrap_or((here.0, here.1, span / avail(self.vp_w, self)));
        self.tpp = tpp.min(self.tpp_fit);
        self.t0 = ns - mid(self) * self.tpp;
        self.clamp_view();
        self.scroll_y = (row - self.vp_h / 2.0).max(0.0);
    }

    // ------------------------------------------------------------ coordinates
    pub fn span(&self) -> f64 {
        (self.trace.time_max - self.trace.time_min).max(1) as f64
    }
    pub fn time_px(&self) -> f32 {
        (self.vp_w - self.label_width).max(1.0)
    }
    /// x relative to the timeline's left edge (`rect.left`).
    pub fn time_to_x(&self, t: f64, left: f32) -> f32 {
        left + self.label_width + ((t - self.t0) / self.tpp) as f32
    }
    pub fn x_to_time(&self, x: f32, left: f32) -> f64 {
        let t = self.t0 + (x - left - self.label_width) as f64 * self.tpp;
        t.clamp(self.trace.time_min as f64, self.trace.time_max as f64)
    }
    pub fn visible_range(&self) -> (f64, f64) {
        (self.t0, self.t0 + self.time_px() as f64 * self.tpp)
    }

    pub fn update_fit(&mut self) {
        self.tpp_fit = self.span() / (self.vp_w - self.label_width).max(100.0) as f64;
        self.tpp_min = (self.tpp_ns / btf_core::timefmt::ns_multiplier(&self.trace.time_scale)).min(self.tpp_fit);
        if self.fit_mode {
            self.tpp = self.tpp_fit;
            self.t0 = self.trace.time_min as f64;
        }
        self.clamp_view();
    }

    pub fn at_fit(&self) -> bool {
        self.fit_mode || self.tpp >= self.tpp_fit * 0.999
    }

    pub fn clamp_view(&mut self) {
        self.tpp = self.tpp.clamp(self.tpp_min, self.tpp_fit.max(self.tpp_min));
        let vis = self.time_px() as f64 * self.tpp;
        let lo = self.trace.time_min as f64;
        let hi = (self.trace.time_max as f64 - vis).max(lo);
        self.t0 = self.t0.clamp(lo, hi);
    }

    pub fn zoom_fit(&mut self) {
        self.fit_mode = true;
        self.tpp = self.tpp_fit;
        self.t0 = self.trace.time_min as f64;
    }

    /// `_do_zoom(factor, anchor)`: `ax` is the anchor x relative to rect.left.
    pub fn zoom_at(&mut self, factor: f64, ax: f32) {
        let lw = self.label_width;
        let ax = ax.max(lw);
        let anchor = self.t0 + (ax - lw) as f64 * self.tpp;
        let new = (self.tpp / factor).clamp(self.tpp_min, self.tpp_fit);
        if factor < 1.0 && new >= self.tpp_fit * 0.999 {
            self.zoom_fit();
            return;
        }
        self.fit_mode = false;
        self.tpp = new;
        self.t0 = anchor - (ax - lw) as f64 * new;
        self.clamp_view();
    }

    pub fn zoom_center(&mut self, factor: f64) {
        let ax = self.label_width + self.time_px() / 2.0;
        self.zoom_at(factor, ax);
    }

    pub fn zoom_1to1(&mut self) {
        let center = if self.fit_mode {
            self.trace.time_min as f64
        } else {
            self.t0 + self.time_px() as f64 * self.tpp / 2.0
        };
        self.fit_mode = false;
        self.tpp = self.tpp_min;
        self.t0 = center - self.time_px() as f64 * self.tpp / 2.0;
        self.clamp_view();
    }

    /// `zoom to range`: tpp = max(span / max(vp - lw, 100), min), centred.
    pub fn zoom_to_range(&mut self, lo: f64, hi: f64) {
        let span = (hi - lo).max(1.0);
        let tpp = (span / (self.vp_w - self.label_width).max(100.0) as f64).max(self.tpp_min);
        if tpp >= self.tpp_fit * 0.999 {
            self.zoom_fit();
            return;
        }
        self.fit_mode = false;
        self.tpp = tpp;
        let c = (lo + hi) / 2.0;
        self.t0 = c - self.time_px() as f64 * tpp / 2.0;
        self.clamp_view();
    }

    /// `Fit Cursors`: C_lo at the left edge of the timeline area.
    pub fn zoom_to_cursors(&mut self) -> bool {
        let Some((lo, hi)) = self.cursor_range() else {
            return false;
        };
        let tpp =
            ((hi - lo) as f64 / (self.vp_w - self.label_width).max(100.0) as f64).max(self.tpp_min);
        if tpp >= self.tpp_fit * 0.999 {
            self.zoom_fit();
        } else {
            self.fit_mode = false;
            self.tpp = tpp;
            self.t0 = lo as f64;
            self.clamp_view();
        }
        true
    }

    pub fn center_on(&mut self, t: f64) {
        if self.at_fit() {
            return;
        }
        self.fit_mode = false;
        self.t0 = t - self.time_px() as f64 * self.tpp / 2.0;
        self.clamp_view();
    }

    pub fn jump_to(&mut self, t: f64) {
        if self.at_fit() {
            return;
        }
        self.center_on(t);
    }

    pub fn pan_time_px(&mut self, px: f64) {
        if self.at_fit() {
            return;
        }
        self.t0 += px * self.tpp;
        self.clamp_view();
    }

    // ------------------------------------------------------------ rows
    pub fn seg_nav(&mut self) -> Arc<SegNav> {
        if let Some(n) = &self.nav {
            return n.clone();
        }
        let mut n = SegNav::default();
        let mut skip = HashSet::new();
        let segs = &self.trace.segments;
        for (i, s) in segs.iter().enumerate() {
            if skip.contains(&s.task) {
                continue;
            }
            if !n.keys.contains_key(&s.task) {
                let mk = task_merge_key(&s.task);
                if s.task.is_empty() || is_core_entity(&s.task) || mk == "TICK" {
                    skip.insert(s.task.clone());
                    continue;
                }
                n.keys.insert(s.task.clone(), mk);
            }
            n.all.push(i as u32);
        }
        n.all.sort_by_key(|i| segs[*i as usize].start);
        for i in &n.all {
            n.by_core.entry(segs[*i as usize].core.clone()).or_default().push(*i);
        }
        let n = Arc::new(n);
        self.nav = Some(n.clone());
        n
    }

    /// Whether the Core Filter leaves the core in core view.
    pub fn core_shown(&self, core: &str) -> bool {
        self.core_filter.is_empty() || self.core_filter.contains(core)
    }

    /// The first core shown that ran the task: its row in core view.
    pub fn core_of_task(&self, mk: &str) -> Option<String> {
        let runs = |c: &&String| self.core_shown(c) && self.trace.core_task_order.get(*c).is_some_and(|t| t.iter().any(|raw| task_merge_key(raw) == mk));
        self.trace.core_names.iter().find(runs).cloned()
    }

    /// `_scroll_view_to_task`
    pub fn show_task_row(&mut self, mk: &str, how: RevealHow) {
        let core = if self.core_view { self.core_of_task(mk) } else { None };
        self.reveal = Some(Reveal::Task { mk: mk.to_string(), core });
        self.reveal_how = how;
    }

    /// `_on_legend_task_clicked`: selects a task, or none if it is selected.
    pub fn toggle_task(&mut self, mk: &str) {
        let off = self.locked_task.as_deref() == Some(mk);
        self.locked_segment = None;
        self.locked_task = (!off).then(|| mk.to_string());
        if !off {
            self.show_task_row(mk, RevealHow::IfCut);
        }
    }

    /// `_select_task`: selects a task, also when it is selected already.
    pub fn select_task(&mut self, mk: &str) {
        self.locked_task = Some(mk.to_string());
        self.locked_segment = None;
        self.show_task_row(mk, RevealHow::IfCut);
    }

    // ------------------------------------------------------------ cursors
    pub fn sorted_cursors(&self) -> Vec<i64> {
        let mut v = self.cursors.clone();
        v.sort();
        v
    }
    /// `_active_filter_summary_label`
    pub fn filter_summary(&self) -> Option<String> {
        let mut parts = vec![];
        if let Some((mks, label)) = &self.heatmap_filter {
            parts.push(format!("Migration: {} ({})", if label.is_empty() { "tasks" } else { label }, mks.len()));
        }
        if self.migrated_only {
            parts.push("Task: Migrated only".to_string());
        }
        if !self.core_filter.is_empty() {
            parts.push(format!("Core: {} of {}", self.core_filter.len(), self.trace.core_names.len()));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    pub fn cursor_range(&self) -> Option<(i64, i64)> {
        if self.cursors.len() < 2 {
            return None;
        }
        let s = self.sorted_cursors();
        let (lo, hi) = (s[0], *s.last().unwrap());
        (hi > lo).then_some((lo, hi))
    }

    /// `_ensure_stats_plot_annotation`: add an annotation with `note` at `ns`
    /// unless the same one already exists.
    pub fn ensure_annotation(&mut self, ns: i64, note: &str) {
        if self
            .annotations
            .iter()
            .any(|m| m.ns == ns && m.label == note)
        {
            return;
        }
        self.push_undo();
        let id = self.next_mark_id;
        self.next_mark_id += 1;
        self.annotations.push(Mark {
            id,
            ns,
            label: note.to_string(),
            bookmark: false,
        });
        self.annotations.sort_by_key(|m| m.ns);
    }

    pub fn add_cursor(&mut self, ns: i64, max: usize) {
        self.push_undo();
        self.keep_cursors(max.max(1) - 1);
        self.cursors.push(ns);
    }

    /// C1–C2 at `lo` and `hi`; one undo step brings back the cursors they replace.
    pub fn set_range_cursors(&mut self, lo: i64, hi: i64) {
        if self.cursors != [lo, hi] {
            self.push_undo();
            self.cursors = vec![lo, hi];
        }
    }

    /// Drops the oldest cursors when there are more than `max`.
    pub fn keep_cursors(&mut self, max: usize) {
        let over = self.cursors.len().saturating_sub(max);
        self.cursors.drain(..over);
    }

    /// Click semantics: remove a cursor within 8 px, else add one.
    pub fn toggle_cursor_at(&mut self, ns: i64, max: usize) {
        let thr = 8.0 * self.tpp;
        if let Some(i) = self
            .cursors
            .iter()
            .position(|c| ((*c - ns) as f64).abs() <= thr)
        {
            self.push_undo();
            self.cursors.remove(i);
        } else {
            self.add_cursor(ns, max);
        }
    }

    pub fn nearest_cursor(&self, ns: f64, px: f64) -> Option<usize> {
        let thr = px * self.tpp;
        self.cursors
            .iter()
            .enumerate()
            .map(|(i, c)| (i, (*c as f64 - ns).abs()))
            .filter(|(_, d)| *d <= thr)
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|x| x.0)
    }

    /// The bookmark or annotation to drag at `ns`.
    pub fn nearest_mark(&self, ns: f64, px: f64) -> Option<u64> {
        let far = |m: &Mark| (m.ns as f64 - ns).abs();
        self.bookmarks.iter().chain(&self.annotations).filter(|m| far(m) <= px * self.tpp).min_by(|a, b| far(a).total_cmp(&far(b))).map(|m| m.id)
    }

    /// `_on_mark_dragging`: a bookmark that is named by its time takes the new one.
    pub fn move_mark(&mut self, id: u64, ns: i64, decimals: usize) {
        let ns = ns.min(self.trace.time_max).max(self.trace.time_min);
        for list in [&mut self.bookmarks, &mut self.annotations] {
            if let Some(m) = list.iter_mut().find(|m| m.id == id) {
                m.ns = ns;
                if m.bookmark && m.label.starts_with("Bookmark @") {
                    m.label = bookmark_label(ns, &self.trace.time_scale, decimals);
                }
                list.sort_by_key(|m| m.ns);
                return;
            }
        }
    }

    pub fn clear_cursors(&mut self) {
        if !self.cursors.is_empty() {
            self.push_undo();
            self.cursors.clear();
        }
    }

    // ------------------------------------------------------------ marks / undo
    fn snap(&self) -> Snapshot {
        Snapshot {
            cursors: self.cursors.clone(),
            bookmarks: self.bookmarks.clone(),
            annotations: self.annotations.clone(),
            measurements: self.measurements.clone(),
            next_id: self.next_mark_id,
        }
    }
    fn restore(&mut self, s: Snapshot) {
        self.cursors = s.cursors;
        self.bookmarks = s.bookmarks;
        self.annotations = s.annotations;
        self.measurements = s.measurements;
        self.next_mark_id = s.next_id;
    }
    pub fn push_undo(&mut self) {
        let s = self.snap();
        self.undo.push(s);
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            let cur = self.snap();
            self.redo.push(cur);
            self.restore(s);
        }
    }
    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let cur = self.snap();
            self.undo.push(cur);
            self.restore(s);
        }
    }

    /// The bookmarks and annotations by time.
    pub fn all_marks(&self) -> Vec<Mark> {
        let mut v: Vec<Mark> = self
            .bookmarks
            .iter()
            .chain(self.annotations.iter())
            .cloned()
            .collect();
        v.sort_by_key(|m| m.ns);
        v
    }

    /// `_add_bookmark_at_center` / `_add_annotation_at_center` (toggle near ns).
    pub fn toggle_mark(&mut self, ns: i64, bookmark: bool, decimals: usize) {
        let thr = (6.0 * self.tpp).max(1.0);
        let list = if bookmark {
            &self.bookmarks
        } else {
            &self.annotations
        };
        if let Some(i) = list.iter().position(|m| ((m.ns - ns) as f64).abs() <= thr) {
            self.push_undo();
            if bookmark {
                self.bookmarks.remove(i);
            } else {
                self.annotations.remove(i);
            }
            return;
        }
        self.add_mark(ns, bookmark, decimals);
    }

    /// `_add_bookmark_at_ns` / `_add_annotation_at_ns`
    pub fn add_mark(&mut self, ns: i64, bookmark: bool, decimals: usize) {
        let ns = if bookmark { ns } else { ns.clamp(self.trace.time_min, self.trace.time_max.max(self.trace.time_min)) };
        self.push_undo();
        let id = self.next_mark_id;
        self.next_mark_id += 1;
        let label = if bookmark {
            bookmark_label(ns, &self.trace.time_scale, decimals)
        } else {
            String::new()
        };
        let m = Mark {
            id,
            ns,
            label,
            bookmark,
        };
        if bookmark {
            self.bookmarks.push(m);
            self.bookmarks.sort_by_key(|m| m.ns);
        } else {
            self.annotations.push(m);
            self.annotations.sort_by_key(|m| m.ns);
        }
    }

    pub fn mark_anchor_ns(&self) -> i64 {
        self.hover_ns
            .or_else(|| self.cursors.first().copied())
            .unwrap_or_else(|| (self.t0 + self.time_px() as f64 * self.tpp / 2.0) as i64)
    }

    // ------------------------------------------------------------ filters
    pub fn task_filter_active(&self) -> bool {
        !self.legend_filter.trim().is_empty() || self.migrated_only || self.heatmap_filter.is_some()
    }

    pub fn task_matches_filter(&self, mk: &str) -> bool {
        if let Some((mks, _)) = &self.heatmap_filter {
            if !mks.contains(mk) {
                return false;
            }
        } else if self.migrated_only && !self.trace.migrated_mks.contains(mk) {
            return false;
        }
        if !self.runs_on_selected_core(mk) {
            return false;
        }
        let q = self.legend_filter.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let raw = self.trace.task_repr.get(mk).map_or(mk, |s| s.as_str());
        [self.trace.task_label(mk).as_str(), mk, raw].iter().any(|s| s.to_lowercase().contains(&q))
    }

    /// `_task_runs_on_selected_core`
    fn runs_on_selected_core(&self, mk: &str) -> bool {
        let on = &self.core_filter;
        if on.is_empty() || on.len() >= self.trace.core_names.len() {
            return true;
        }
        let all = self.task_cores.get_or_init(|| {
            let cores = |segs: &Vec<btf_core::TaskSegment>| segs.iter().map(|s| &*s.core).collect::<HashSet<&str>>().into_iter().map(String::from).collect();
            self.trace.seg_map_by_merge_key.iter().map(|(mk, segs)| (mk.clone(), cores(segs))).collect()
        });
        all.get(mk).is_none_or(|cores| cores.is_empty() || !cores.is_disjoint(on))
    }

    /// `set_heatmap_task_filter(mks, label)`: show only these tasks and
    /// expand just the cores that ran one of them.
    pub fn set_heatmap_filter(&mut self, mks: HashSet<String>, label: &str) {
        if mks.is_empty() {
            self.heatmap_filter = None;
            return;
        }
        self.migrated_only = false;
        self.expanded_cores = self
            .trace
            .core_task_order
            .iter()
            .filter(|(_, tasks)| {
                tasks
                    .iter()
                    .any(|t| mks.contains(&btf_core::names::task_merge_key(t)))
            })
            .map(|(c, _)| c.clone())
            .collect();
        self.heatmap_filter = Some((mks, label.to_string()));
    }

    /// `_capture_heatmap_view_snapshot`.
    pub fn view_snapshot(&self) -> ViewSnap {
        let (a, b) = self.visible_range();
        ViewSnap {
            fit: self.fit_mode,
            tpp: self.tpp,
            center: (a + b) / 2.0,
            scroll_y: self.scroll_y,
            vertical: self.vertical,
            cursors: self.cursors.clone(),
        }
    }

    /// `_clear_heatmap_task_filter`: drop the spotlight and the task lock;
    /// restore the view captured when the inspector opened.
    pub fn clear_heatmap_filter(&mut self, snap: Option<&ViewSnap>) {
        self.drop_heatmap_filter();
        match snap {
            Some(s) => {
                self.fit_mode = s.fit;
                if s.fit {
                    self.update_fit();
                } else {
                    self.tpp = s.tpp.max(self.tpp_min);
                    self.t0 = s.center - self.time_px() as f64 * self.tpp / 2.0;
                    self.clamp_view();
                    if s.vertical == self.vertical {
                        self.scroll_y = s.scroll_y;
                    }
                }
                self.cursors = s.cursors.clone();
            }
            None => {
                self.fit_mode = false;
                self.cursors.clear();
            }
        }
    }

    /// The same, and the view and the cursors stay.
    pub fn drop_heatmap_filter(&mut self) {
        self.heatmap_filter = None;
        self.locked_task = None;
        self.locked_segment = None;
    }

    pub fn filtered_task_keys(&self) -> Vec<String> {
        if !self.task_filter_active() {
            return vec![];
        }
        self.trace
            .tasks
            .iter()
            .filter(|mk| self.task_matches_filter(mk))
            .cloned()
            .collect()
    }

    pub fn priority_suffix(&self, mk: &str) -> String {
        match self.trace.task_base_priority.get(mk) {
            Some(p) => format!(" · pri {p}"),
            None => String::new(),
        }
    }

    pub fn row_label(&self, raw_or_mk: &str, is_mk: bool) -> String {
        let (mk, disp) = if is_mk {
            (raw_or_mk.to_string(), self.trace.task_label(raw_or_mk))
        } else {
            (task_merge_key(raw_or_mk), task_display_name(raw_or_mk))
        };
        format!("{}{}", disp, self.priority_suffix(&mk))
    }
}
