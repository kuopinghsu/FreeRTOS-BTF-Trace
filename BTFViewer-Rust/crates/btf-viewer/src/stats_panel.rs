//! Statistics page of the right panel — port of `stats._StatsPanel` chrome:
//! scope header, symptom guide, category pills + section find, summary lines,
//! collapsible / pinnable / reorderable sections and the compact stats tables.
//! Section bodies are produced by `stats_view::build_section` as `Block`s.

use crate::stats_catalog as cat;
use crate::theme::*;
use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, chevron, bld, btn_w, check_box_at, combo_w, label_h, line_edit_at, paint_wrapped, qbtn_at, qt_scroll, qwrap, reg, semi, text_at, wrap_galley};
use egui::{Align, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What a click inside the Statistics panel asks the main window to do.
#[derive(Clone, Debug, PartialEq)]
pub enum StatsAction {
    /// Scroll the timeline to this native-unit time.
    JumpNs(i64),
    /// Select / lock a task (merge key) in the timeline + Legend, or let go
    /// of it if it is selected: a click on its name.
    SelectTask(String),
    /// `task_select_requested`: select a task, also when it is selected already.
    ShowTask(String),
    /// Select a task and centre its segment at `ns`.
    JumpTask { mk: String, ns: i64 },
    /// `plot_point_clicked(payload, ns, note)`: go to what was measured,
    /// highlight it and annotate `ns`.
    Point {
        payload: btf_core::plot::Payload,
        ns: i64,
        note: String,
    },
    /// `stats_reference_requested(section)`: the "i" of a section.
    Reference(String),
    /// `open_settings_requested(page)`.
    OpenSettings(&'static str),
    /// Show a core (Core View, expanded).
    ShowCore(String),
    /// Zoom the timeline to a range.
    Range(i64, i64),
    /// `_navigate_ux_event`: place C1–C2 on [lo, hi], zoom there, highlight
    /// `mk`, centre `ns` and scroll Statistics to `section`.
    Explore {
        lo: i64,
        hi: i64,
        mk: String,
        section: String,
        ns: i64,
        note: String,
    },
    /// `_open_plot(trace, key, kind)` — metrics plot dialog.
    Plot { kind: String, key: String },
    /// The buttons above the Task × Core table act on this cell.
    PickCore(CoreCell),
    /// The buttons above the core pairs act on this pair.
    PickPair(String, String),
    /// The settings of a tag channel; `at` is the lower left corner of the
    /// cell that was clicked.
    TagMenu { channel: String, at: Pos2 },
    /// Expand Statistics section `sid` and scroll it to the top.
    Section(String),
    /// `filter_timeline_requested(mks, label)`: show only these tasks.
    FilterTimeline { mks: Vec<String>, label: String },
    /// `open_pair_heatmap(from, to, bounce_only)`: Migration & Corridor
    /// Inspector focused on a core pair.
    PairInspector {
        from: String,
        to: String,
        bounce: bool,
    },
    /// Several actions in order (e.g. select a task, then open its section).
    Multi(Vec<StatsAction>),
    /// `query_ai_requested(template_id, extra)` → the AI tab.
    AskAi { template: String, extra: String },
}

/// A cell of the Task × Core table; the task's own without a core.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreCell {
    pub mk: String,
    pub task: String,
    pub core: String,
}

/// One table cell.
#[derive(Clone, Debug)]
pub struct TCell {
    pub text: String,
    pub sort: SortKey,
    pub color: Option<Color32>,
    /// Cell background (heatmap matrices, status colouring).
    pub bg: Option<Color32>,
    pub right: bool,
    pub centered: bool,
    pub tip: Option<String>,
    /// Click on this specific cell (overrides the row action).
    pub action: Option<StatsAction>,
    /// The cell is a button (`setCellWidget`).
    pub button: bool,
}

#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub enum SortKey {
    Num(f64),
    Text(String),
}

impl TCell {
    pub fn text(s: impl Into<String>) -> Self {
        let s = s.into();
        Self {
            sort: SortKey::Text(s.to_lowercase()),
            text: s,
            color: None,
            bg: None,
            right: false,
            centered: false,
            tip: None,
            action: None,
            button: false,
        }
    }
    /// Right-aligned number-ish cell with a numeric sort key.
    pub fn num(s: impl Into<String>, key: f64) -> Self {
        Self {
            text: s.into(),
            sort: SortKey::Num(key),
            color: None,
            bg: None,
            right: true,
            centered: false,
            tip: None,
            action: None,
            button: false,
        }
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn center(mut self) -> Self {
        self.right = false;
        self.centered = true;
        self
    }
    pub fn left(mut self) -> Self {
        self.right = false;
        self
    }
    pub fn tip(mut self, t: impl Into<String>) -> Self {
        self.tip = Some(t.into());
        self
    }
    pub fn on_click(mut self, a: StatsAction) -> Self {
        self.action = Some(a);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct STable {
    pub headers: Vec<String>,
    pub header_tips: Vec<String>,
    pub rows: Vec<Vec<TCell>>,
    pub row_actions: Vec<Option<StatsAction>>,
    pub row_tips: Vec<Option<String>>,
    /// Height key for the resizer (`default_section_table_heights` id).
    pub height_key: String,
    pub empty_hint: String,
    pub sortable: bool,
}

impl STable {
    pub fn new(height_key: &str, headers: &[&str]) -> Self {
        Self {
            headers: headers.iter().map(|s| s.to_string()).collect(),
            height_key: height_key.into(),
            sortable: true,
            ..Default::default()
        }
    }
    pub fn push(&mut self, cells: Vec<TCell>, action: Option<StatsAction>) {
        self.rows.push(cells);
        self.row_actions.push(action);
        self.row_tips.push(None);
    }
    /// The rows in the order shown: as they were added until a header is
    /// clicked, then by that column (`_StatsSortItem.__lt__`), ascending first.
    pub fn sorted(&self, by: Option<(usize, bool)>) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.rows.len()).collect();
        if let Some((c, asc)) = by {
            idx.sort_by(|a, b| {
                let key = |r: usize| self.rows[r].get(c).map(|x| &x.sort);
                let o = key(*a).partial_cmp(&key(*b)).unwrap_or(std::cmp::Ordering::Equal);
                if asc {
                    o
                } else {
                    o.reverse()
                }
            });
        }
        idx
    }
}

/// A util bar row (`_add_utilisation_row`).
#[derive(Clone, Debug)]
pub struct UtilRow {
    pub label: String,
    pub pct: f64,
    pub action: Option<StatsAction>,
}

/// Load-balance gauges (`_LoadBalanceGaugeWidget`).
#[derive(Clone, Debug)]
pub struct LbMetrics {
    pub score: f64,
    pub stddev: f64,
    pub gini: f64,
}

/// Section body building blocks.
#[derive(Clone, Debug)]
pub enum Block {
    /// Muted note / caption line.
    Note(String),
    /// A muted sentence with a link in it: before, link, after, action.
    Link(String, String, String, StatsAction),
    /// Coloured line (warnings, status).
    Colored(String, Color32),
    /// Bold label line.
    Label(String),
    Table(STable),
    Util {
        rows: Vec<UtilRow>,
        height_key: String,
        gauge: Option<LbMetrics>,
        chunk: Color32,
        pct_color: Color32,
    },
    /// The tick mode in a rounded badge of the colour `fg`, with the button for the tick distribution.
    Badge {
        text: String,
        fg: Color32,
        tip: String,
        tick_dist: bool,
    },
    /// A sentence with push buttons beside it: (label, tooltip, action).
    Strip {
        text: String,
        color: Color32,
        buttons: Vec<(String, String, StatsAction)>,
    },
    /// The strip above the core pairs: (from, to, what it says).
    CorePairs(Vec<(String, String, String)>),
    /// The strip above the Task × Core table.
    TaskCore,
    /// One small button, disabled when `action` is `None`, with a tooltip.
    Button {
        label: String,
        action: Option<StatsAction>,
        tip: String,
    },
    /// Distribution Explorer pickers + inline histogram.
    Distrib(std::sync::Arc<DistribModel>),
}

/// Data behind the Distribution Explorer (`_populate_distrib`).
#[derive(Debug)]
pub struct DistribModel {
    /// Build generation: a rebuilt section resets the pickers (Python
    /// recreates the combos at their first item).
    gen: u64,
    /// `(kind, label)` in `DISTRIBUTION_KINDS` order.
    kinds: Vec<(&'static str, &'static str)>,
    /// `(label, mk)` of the Task combo.
    names: Vec<(String, String)>,
    /// Per kind: `mk → samples`.
    samples: Vec<HashMap<String, Vec<i64>>>,
    ts: String,
}

impl DistribModel {
    pub fn new(
        kinds: Vec<(&'static str, &'static str)>,
        names: Vec<(String, String)>,
        samples: Vec<HashMap<String, Vec<i64>>>,
        ts: String,
    ) -> Self {
        static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            gen: GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            kinds,
            names,
            samples,
            ts,
        }
    }
}

/// Distribution Explorer widget state.
#[derive(Default)]
pub struct DistribUi {
    gen: u64,
    kind: usize,
    task: usize,
    scale: usize,
    hover: Option<usize>,
    zoom: crate::plot_dialog::PlotZoom,
    /// Of what `zoom` is: the metric, the task and the scale.
    zoomed: (usize, usize, usize),
    model: Option<(
        ((usize, usize, usize), Option<btf_core::plot::hist::View>),
        Option<btf_core::plot::hist::HistModel>,
    )>,
}

pub struct StatsPanelState {
    pub collapsed: HashMap<String, bool>,
    pub pins: Vec<String>,
    pub order: Vec<String>,
    pub hidden_cats: HashSet<String>,
    pub heights: HashMap<String, f32>,
    pub find: String,
    /// The text the list below "Find section…" was made for.
    find_seen: String,
    find_open: bool,
    find_sel: usize,
    /// The line picked has to be brought into view.
    find_moved: bool,
    pub guide_open: bool,
    /// The symptom that fits the most severe finding, and whether the
    /// findings may be others now.
    guide_rec: Option<&'static str>,
    guide_rec_old: bool,
    /// Footer "Anonymize": redact the exported HTML report.
    pub export_anonymize: bool,
    pub sort: HashMap<String, (usize, bool)>,
    /// No trace was shown since the last time none was open.
    needs_defaults: bool,
    cache_key: (u64, Option<i64>, Option<i64>),
    cache_thresholds: crate::settings::Thresholds,
    cache: HashMap<String, Arc<Vec<Block>>>,
    /// The columns of the tables shown, at a font size.
    widths: HashMap<String, (f32, Vec<f32>, Vec<bool>)>,
    /// The labels beside the bars, at a font size.
    util_label_w: Option<(f32, f32)>,
    /// How high the table was whose grip is held.
    grip_from: f32,
    /// The section whose handle is held (`_dragging_sid`).
    drag: Option<String>,
    /// The section under the pointer meanwhile (`_drop_target_sid`).
    drop_on: Option<String>,
    scroll_to: Option<String>,
    /// Header rect of the section to bring to the top. The scroll request is
    /// issued after every body is drawn so nested table scroll areas (which
    /// end earlier) cannot swallow it.
    scroll_rect: Option<Rect>,
    /// Frames left to keep re-pinning `scroll_to` (bodies above may change
    /// height for a frame or two after they are first built).
    scroll_frames: u8,
    /// Scroll to the very top on the next frame.
    scroll_top: bool,
    /// Blank space below the last section, so that any section can be at
    /// the top (`_update_scroll_tail_height`); gone after a rebuild.
    tail: bool,
    /// Put the text cursor in "Find section…".
    pub find_focus: bool,
    distrib: DistribUi,
    /// The Task × Core cell clicked last in this trace. A click on a cell
    /// limits Statistics to its slice; Python forgets the cell there, so that
    /// its buttons are never of use for a core.
    pub core_cell: Option<CoreCell>,
    /// The core pair clicked last.
    pub pair_sel: Option<(String, String)>,
}

impl Default for StatsPanelState {
    fn default() -> Self {
        Self {
            collapsed: cat::SECTIONS
                .iter()
                .map(|s| (s.to_string(), true))
                .collect(),
            pins: vec![],
            order: cat::SECTIONS.iter().map(|s| s.to_string()).collect(),
            hidden_cats: HashSet::new(),
            heights: HashMap::new(),
            find: String::new(),
            find_seen: String::new(),
            find_open: false,
            find_sel: 0,
            find_moved: false,
            guide_open: false,
            guide_rec: None,
            guide_rec_old: true,
            export_anonymize: false,
            sort: HashMap::new(),
            needs_defaults: true,
            cache_key: (0, None, None),
            cache_thresholds: Default::default(),
            cache: HashMap::new(),
            widths: HashMap::new(),
            util_label_w: None,
            grip_from: 0.0,
            drag: None,
            drop_on: None,
            scroll_to: None,
            scroll_rect: None,
            scroll_frames: 0,
            scroll_top: false,
            tail: false,
            find_focus: false,
            distrib: DistribUi::default(),
            core_cell: None,
            pair_sel: None,
        }
    }
}

/// `_section_height_bounds`
fn height_bounds(id: &str) -> (f32, f32) {
    (if matches!(id, "cores" | "tasks") { 24.0 } else { 80.0 }, 640.0)
}

/// `STATS_SECTION_ORDER_VERSION`: saved with the section order.
const SECTION_ORDER_VERSION: &str = "2";

/// `stats_section_order_from_rc`: the section order of the settings file.
///
/// Older versions put new sections after all others. Such an order, without
/// the current `version`, becomes the default one. A section dragged to the
/// end looks the same, so an order saved since then stays as it is.
fn section_order_from_rc(raw: &str, version: &str) -> Vec<String> {
    let place = |sid: &str| cat::SECTIONS.iter().position(|s| *s == sid);
    let mut order: Vec<usize> = vec![];
    for i in raw.split([',', ';']).filter_map(|s| place(s.trim())) {
        if !order.contains(&i) {
            order.push(i);
        }
    }
    let all = cat::SECTIONS.len();
    if version.trim() != SECTION_ORDER_VERSION && order.len() == all && order[..all - 5].is_sorted() {
        order.sort();
    }
    // New sections go into their own group, unless the user moved some.
    let by_default = order.is_sorted();
    order.extend((0..all).filter(|i| !order.contains(i)).collect::<Vec<_>>());
    if by_default {
        order.sort();
    }
    order.into_iter().map(|i| cat::SECTIONS[i].to_string()).collect()
}

/// Which sections are pinned, in what order, open and how high.
pub struct Layout {
    pins: Vec<String>,
    order: Vec<String>,
    collapsed: HashMap<String, bool>,
    heights: HashMap<String, f32>,
}

impl StatsPanelState {
    /// `_snapshot_stats_layout`
    pub fn layout(&self) -> Layout {
        Layout { pins: self.pins.clone(), order: self.order.clone(), collapsed: self.collapsed.clone(), heights: self.heights.clone() }
    }

    /// `_restore_stats_layout_snapshot`
    pub fn set_layout(&mut self, l: Layout) {
        (self.pins, self.order, self.collapsed, self.heights) = (l.pins, l.order, l.collapsed, l.heights);
    }

    /// `_apply_stats_layout_defaults`
    pub fn reset_layout(&mut self, trace: Option<&btf_core::BtfTrace>) {
        let d = Self::default();
        (self.order, self.heights) = (d.order, d.heights);
        self.default_sections(trace);
    }

    /// `default_stats_presentation`: everything closed, but Core Utilization
    /// when cores share the load.
    fn default_sections(&mut self, trace: Option<&btf_core::BtfTrace>) {
        self.collapsed = Self::default().collapsed;
        self.pins.clear();
        let active = trace.map_or(0, |t| t.core_names.iter().filter(|c| t.core_util_pct.get(*c).copied().unwrap_or(0.0) > 0.01).count());
        if active > 1 {
            self.pins = vec!["cores".into()];
            self.collapsed.insert("cores".into(), false);
        }
    }

    /// Works every section out again when it is drawn next (`rebuild`).
    pub fn rebuild(&mut self) {
        self.cache.clear();
        self.widths.clear();
        self.util_label_w = None;
        self.pair_sel = None;
        self.guide_rec_old = true;
    }

    /// What is in section `sid`.
    fn blocks(&mut self, sid: &str, cx: &btf_core::stats::StatsCtx, dark: bool) -> Arc<Vec<Block>> {
        if !self.cache.contains_key(sid) {
            self.cache.insert(sid.to_string(), Arc::new(crate::stats_view::build_section(sid, cx, dark)));
        }
        self.cache[sid].clone()
    }

    pub(crate) fn height(&self, key: &str) -> f32 {
        self.heights.get(key).copied().unwrap_or_else(|| cat::default_height(key))
    }

    /// The labels of the cores and the tasks share one width.
    fn util_label_width(&mut self, ui: &Ui, cx: &btf_core::stats::StatsCtx, dark: bool, px: f32) -> f32 {
        if let Some((_, w)) = self.util_label_w.filter(|w| w.0 == px) {
            return w;
        }
        let mut widest = 0.0f32;
        for sid in ["cores", "tasks"] {
            for b in self.blocks(sid, cx, dark).iter() {
                if let Block::Util { rows, .. } = b {
                    widest = rows.iter().map(|r| adv(ui, &r.label, &reg(px))).fold(widest, f32::max);
                }
            }
        }
        let w = (widest.ceil() + 6.0).clamp(cat::UTIL_LABEL_MIN_W, cat::UTIL_LABEL_W);
        self.util_label_w = Some((px, w));
        w
    }

    /// Restore pins / order / collapse map from `btf_viewer.rc` `[stats]`.
    pub fn load(rc: &crate::settings::Rc) -> Self {
        let mut s = Self::default();
        let pins = rc.get("stats", "pinned_sections");
        s.pins = pins
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| cat::SECTIONS.contains(&x.as_str()))
            .collect();
        s.order = section_order_from_rc(&rc.get("stats", "section_order"), &rc.get("stats", "section_order_version"));
        for part in rc.get("stats", "section_collapsed").split(',') {
            if let Some((k, v)) = part.split_once(':') {
                if cat::SECTIONS.contains(&k.trim()) {
                    s.collapsed.insert(k.trim().to_string(), v.trim() == "1");
                }
            }
        }
        for p in &s.pins {
            s.collapsed.insert(p.clone(), false);
        }
        for id in cat::HEIGHT_IDS {
            let h = rc.get_int("stats", &format!("table_height_{id}"), -1);
            if h >= 0 {
                let h = h as f32;
                // All heights are written, also those nobody chose. And old
                // sessions kept that of Core Utilization without its gauge.
                if h == cat::default_height(id) || h == cat::python_height(id) || *id == "cores" && h < cat::LB_GAUGE_H {
                    continue;
                }
                let (lo, hi) = height_bounds(id);
                s.heights.insert(id.to_string(), h.clamp(lo, hi));
            }
        }
        s
    }

    pub fn save(&self, rc: &mut crate::settings::Rc) {
        rc.set("stats", "pinned_sections", self.pins.join(","));
        rc.set("stats", "section_order", self.order.join(","));
        rc.set("stats", "section_order_version", SECTION_ORDER_VERSION);
        let c: Vec<String> = cat::SECTIONS
            .iter()
            .map(|s| format!("{s}:{}", if self.is_collapsed(s) { 1 } else { 0 }))
            .collect();
        rc.set("stats", "section_collapsed", c.join(","));
        for id in cat::HEIGHT_IDS {
            let h = self.heights.get(*id).copied().unwrap_or_else(|| cat::default_height(id));
            rc.set("stats", &format!("table_height_{id}"), h.round() as i64);
        }
    }

    pub fn is_collapsed(&self, sid: &str) -> bool {
        !self.pins.iter().any(|p| p == sid) && self.collapsed.get(sid).copied().unwrap_or(true)
    }

    pub fn scroll_to_section(&mut self, sid: &str) {
        self.collapsed.insert(sid.to_string(), false);
        self.hidden_cats.remove(cat::category(sid));
        self.scroll_to = Some(sid.to_string());
        self.scroll_frames = 4;
        self.scroll_top = false;
        self.tail = true;
    }

    /// `scroll_stats_to_top`
    pub fn scroll_to_top(&mut self) {
        self.scroll_top = true;
        self.scroll_to = None;
        self.tail = false;
    }

    /// `move_stats_section`: `src` takes the place of `dst`, which moves
    /// towards where `src` was.
    fn move_section(&mut self, src: &str, dst: &str) {
        let place = |s: &str| self.order.iter().position(|o| o == s);
        if let (Some(from), Some(to)) = (place(src), place(dst)) {
            let s = self.order.remove(from);
            self.order.insert(to, s);
        }
    }

    /// Folds or unfolds the sections `ids`; `others` folds and unpins the
    /// rest (`_demo_stats_section`).
    pub fn fold(&mut self, ids: &[String], expand: bool, others: bool) {
        if others {
            self.pins.retain(|p| ids.contains(p));
            for s in cat::SECTIONS.iter().filter(|s| !ids.iter().any(|i| i == **s)) {
                self.collapsed.insert(s.to_string(), true);
            }
        }
        for s in ids.iter().filter(|s| cat::SECTIONS.contains(&s.as_str())) {
            self.collapsed.insert(s.clone(), !expand);
            if expand {
                self.hidden_cats.remove(cat::category(s));
            }
        }
    }

    /// Enter in "Find section…": opens the first match.
    pub fn pick_found(&mut self) {
        if let Some((id, _)) = find_sections(&self.find).into_iter().next() {
            self.open_found(&id);
        }
    }

    /// `_jump_section_from_find`: a section, or `cat:…` for all of a category.
    fn open_found(&mut self, id: &str) {
        self.find.clear();
        let Some(c) = id.strip_prefix("cat:") else { return self.scroll_to_section(id) };
        let of_cat: Vec<String> = cat::SECTIONS.iter().filter(|s| cat::category(s) == c).map(|s| s.to_string()).collect();
        self.fold(&of_cat, true, false);
        if let Some(first) = of_cat.first() {
            self.scroll_to_section(first);
        }
    }
}

/// "Tick Distribution…" (`_make_tick_dist_button`). True when pressed.
fn tick_dist_button(ui: &mut Ui, px: f32, dark: bool, at: Pos2, h: f32) -> bool {
    const NAME: &str = "Tick Distribution…";
    let tk = tokens(dark);
    let warn = tk.sem_warn;
    let (line, bg, hover) = (tk.wash_border(warn), tk.wash(warn), mix(tk.wash(warn), warn, 0.15));
    let fg = readable_on(bg, warn, 4.5);
    let r = Rect::from_min_size(at, Vec2::new(adv(ui, NAME, &semi(px)).ceil() + 38.0, h));
    let resp = ui.interact(r, ui.scope_id().with("tick_dist"), Sense::click());
    crate::demo_host::mark(ui.ctx(), "stats:tick_dist", r);
    ui.painter().rect(r, R_MD, if resp.hovered() { hover } else { bg }, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let icon = Rect::from_min_size(Pos2::new(r.left() + 8.0, r.center().y - 7.0), Vec2::splat(14.0));
    crate::icons::ic("tick_dist", crate::icons_gen::IC_TICK_DIST, fg, 14.0).paint_at(ui, icon);
    text_at(ui, r.with_min_x(r.left() + 28.0), NAME, semi(px), fg);
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Open tick interval distribution chart").clicked()
}

/// `find_stats_sections`: whole categories first, then sections by title or id.
pub(crate) fn find_sections(query: &str) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for c in cat::CATEGORIES.iter().filter(|c| cat::category_label(c).to_lowercase().contains(&q)) {
        let n = cat::SECTIONS.iter().filter(|s| cat::category(s) == *c).count();
        if n > 0 {
            out.push((format!("cat:{c}"), format!("{} (all {n})", cat::category_label(c))));
        }
    }
    let hits = cat::SECTIONS.iter().filter(|s| cat::title(s).to_lowercase().contains(&q) || s.to_lowercase().contains(&q));
    out.extend(hits.map(|s| (s.to_string(), cat::title(s).to_string())));
    out
}

pub struct StatsInput<'a> {
    pub trace: &'a std::sync::Arc<btf_core::BtfTrace>,
    /// Cursor scope when "Limit to C1–Cn" applies.
    pub scope: Option<(i64, i64)>,
    pub n_cursors: usize,
    pub has_two_cursors: bool,
    pub filter_label: Option<String>,
    pub thresholds: crate::settings::Thresholds,
}

pub(crate) fn sep_color(dark: bool) -> Color32 {
    tokens(dark).sep
}

fn table_colors(dark: bool) -> (Color32, Color32) {
    let tk = tokens(dark);
    (tk.win_base, mix(tk.win_base, tk.fg, 0.07))
}

fn link_color(dark: bool) -> Color32 {
    tokens(dark).accent_ui
}

fn line_color(dark: bool) -> Color32 {
    tokens(dark).sep
}

/// One line of text on the baseline Qt would use, cut with "…" at `w`.
fn line_at(ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32) {
    let cut = crate::timeline::elide(ui.painter(), s, f.clone(), c, r.width());
    let shown = cut.rows.first().map(|r| r.row.text()).unwrap_or_default();
    text_at(ui, r, &shown, f, c);
}

/// Free room at the sides of the page.
const SIDE: f32 = 12.0;

/// The Statistics page. Returns actions for the main window.
pub fn show(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    inp: Option<StatsInput>,
    limit_to_cursors: &mut bool,
    tk: &Tokens,
) -> Vec<StatsAction> {
    let mut actions = vec![];
    let px = crate::fonts::px(ui);
    let l = label_h(ui, px);
    let page = ui.max_rect();
    let (x0, x1) = (page.left() + SIDE, (page.right() - SIDE).max(page.left() + 48.0));
    let mut y = page.top() + 10.0;
    // ---- scope row --------------------------------------------------------
    let two = inp.as_ref().map(|i| i.has_two_cursors).unwrap_or(false);
    let guide_h = control_h(px) - 2.0;
    let row_h = guide_h;
    let cy = y + (row_h / 2.0).floor();
    let limit = "Limit to C1–Cn";
    let check = Rect::from_min_size(Pos2::new(x0, cy - 9.0), Vec2::new(26.0 + adv(ui, limit, &reg(px)).ceil(), 18.0));
    let resp = ui.interact(check, ui.scope_id().with("stats_limit"), if two { Sense::click() } else { Sense::hover() });
    check_box_at(ui, tk, check.min, *limit_to_cursors);
    text_at(ui, check.with_min_x(x0 + 26.0), limit, reg(px), if two { tk.fg } else { tk.fg_dim });
    if resp.on_hover_text("Limit statistics to the time window from C1 through the last cursor").clicked() {
        *limit_to_cursors = !*limit_to_cursors;
    }
    let guide = if x1 - 3.0 * 30.0 - 6.0 - (check.right() + 12.0) < adv(ui, "Where to start?", &reg(px)).ceil() + 40.0 { "Start" } else { "Where to start?" };
    // Shorter than its text when there is no room before the three buttons.
    let room = x1 - 3.0 * 30.0 - 6.0 - (check.right() + 12.0);
    let gw = (adv(ui, guide, &reg(px)).ceil() + 40.0).min(room.max(24.0));
    let gr = Rect::from_min_size(Pos2::new(check.right() + 12.0, y), Vec2::new(gw, guide_h));
    let resp = ui.interact(gr, ui.scope_id().with("stats_guide"), Sense::click());
    let fill = if st.guide_open { tk.selected } else if resp.hovered() { tk.hover } else { tk.mid };
    ui.painter().rect(gr, R_MD, fill, Stroke::new(1.0, tk.control_border), egui::StrokeKind::Inside);
    let text = Rect::from_min_max(gr.min + Vec2::new(11.0, 0.0), gr.max - Vec2::new(23.0, 0.0));
    line_at(ui, text, guide, reg(px), if st.guide_open { tk.on_selected } else { tk.fg });
    chevron(ui.painter(), Pos2::new(gr.right() - 14.0, gr.center().y), 9.0, if st.guide_open { 0.5 } else { 0.0 }, tk.fg_dim);
    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Open a symptom shortcut to the first Statistics section").clicked() {
        st.guide_open = !st.guide_open;
    }
    let default_order = st.order.iter().map(|s| s.as_str()).eq(cat::SECTIONS.iter().copied());
    let tint = tk.fg_dim;
    let at = |i: f32| Rect::from_center_size(Pos2::new(x1 - 13.0 - 30.0 * i, y + row_h / 2.0), Vec2::splat(28.0));
    if icon_btn(ui, tk, at(2.0), "st_exp", crate::icons_gen::IC_SECTIONS_EXPAND, tint, true, "Expand all statistics sections") {
        for s in cat::SECTIONS {
            st.collapsed.insert(s.to_string(), false);
        }
    }
    if icon_btn(ui, tk, at(1.0), "st_coll", crate::icons_gen::IC_SECTIONS_COLLAPSE, tint, true, "Collapse all statistics sections") {
        for s in cat::SECTIONS {
            st.collapsed.insert(s.to_string(), true);
        }
    }
    let c = if default_order { tk.tb_disabled } else { tint };
    if icon_btn(ui, tk, at(0.0), "st_reset", crate::icons_gen::IC_SECTIONS_RESET_ORDER, c, !default_order, "Reset statistics section order to default") {
        st.order = cat::SECTIONS.iter().map(|s| s.to_string()).collect();
    }
    y += row_h + 8.0;
    let Some(inp) = inp else {
        st.needs_defaults = true;
        text_at(ui, Rect::from_min_max(Pos2::new(x0, y + 4.0), Pos2::new(x1, y + 4.0 + l)), "Open a trace file to view statistics.", reg(px), tk.fg_dim);
        return actions;
    };
    let t = inp.trace;
    let tptr = t.uid();
    // The first trace of a session without pins.
    if std::mem::take(&mut st.needs_defaults) && st.pins.is_empty() {
        st.default_sections(Some(t));
    }
    let key = (tptr, inp.scope.map(|s| s.0), inp.scope.map(|s| s.1));
    if st.cache_key != key || st.cache_thresholds != inp.thresholds {
        if st.cache_key.0 != tptr {
            st.core_cell = None;
        }
        st.cache_key = key;
        st.cache_thresholds = inp.thresholds.clone();
        st.rebuild();
    }
    let mut cx = btf_core::stats::StatsCtx::new(t, inp.scope, inp.n_cursors);
    cx.cpu_budget_pct = inp.thresholds.cpu_budget_pct;
    cx.task_deadlines_ns = inp.thresholds.task_deadlines_ns.clone();
    if st.guide_open {
        // Collecting the findings takes time: not while a cursor is dragged.
        if st.guide_rec_old && !ui.input(|i| i.pointer.any_down()) {
            st.guide_rec = cat::recommended_symptom(&cx);
            st.guide_rec_old = false;
        }
        y = symptom_guide(ui, st, t, tk, px, l, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, page.bottom())));
    }
    // ---- scope / filter labels -------------------------------------------
    let scope_text = match inp.scope {
        Some((a, b)) => format!(
            "C1–C{}: {} … {}  ({})",
            inp.n_cursors,
            btf_core::timefmt::format_time(a as f64, &t.time_scale, 3),
            btf_core::timefmt::format_time(b as f64, &t.time_scale, 3),
            btf_core::timefmt::format_time((b - a) as f64, &t.time_scale, 3)
        ),
        None if inp.has_two_cursors => "Not limited to cursors".into(),
        None => "Place 2+ cursors to measure a time window".into(),
    };
    let filter = inp.filter_label.as_ref().map(|f| (format!("Filtered: {f}"), tk.accent_ui));
    for (s, c) in std::iter::once((scope_text, tk.fg_dim)).chain(filter) {
        let g = wrap_galley(ui, &s, reg(px), c, x1 - x0, 0.0);
        let h = g.size().y.max(l).round();
        paint_wrapped(ui, Pos2::new(x0, y), g, px, c);
        y += h + 8.0;
    }
    y = categories(ui, st, tk, px, l, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, page.bottom())));
    // ---- scrolling body ---------------------------------------------------
    let view = Rect::from_min_max(Pos2::new(page.left(), (y + 10.0).min(page.bottom())), page.max);
    let mut area = egui::ScrollArea::vertical().id_salt("stats_scroll").auto_shrink([false, false]);
    if std::mem::take(&mut st.scroll_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(view));
    qt_scroll(&mut body, |ui, look| {
        area.show(ui, |ui| {
            ui.set_style(look);
            egui::Frame::new().inner_margin(egui::Margin { left: SIDE as i8, right: SIDE as i8, top: 2, bottom: 0 }).show(ui, |ui| {
                sections(ui, st, &cx, &inp, tk, view.height(), &mut actions);
            });
        })
    });
    actions
}

/// The cards of "Where should I start?"; returns where the next row starts.
fn symptom_guide(ui: &mut Ui, st: &mut StatsPanelState, t: &btf_core::BtfTrace, tk: &Tokens, px: f32, l: f32, area: Rect) -> f32 {
    let has_sti = !t.sti_events.is_empty();
    let single = t.core_names.len() <= 1;
    let card = Vec2::new((area.width() - 8.0) / 2.0, 2.0 * l + 20.0);
    let rows = cat::SYMPTOM_CARDS.len().div_ceil(2) as f32;
    let mut top = area.min;
    if let Some(title) = st.guide_rec {
        let g = wrap_galley(ui, &format!("Recommended from Findings: {title}"), reg(px), tk.fg_dim, area.width(), 0.0);
        let h = g.size().y.max(l).round();
        paint_wrapped(ui, top, g, px, tk.fg_dim);
        top.y += h + 6.0;
    }
    let panel = Rect::from_min_size(top, Vec2::new(area.width(), rows * (card.y + 8.0)));
    for (i, c) in cat::SYMPTOM_CARDS.iter().enumerate() {
        let off = (c.requires_sti && !has_sti) || (c.id == "migration" && single);
        let tip = if c.requires_sti && !has_sti {
            "STI instrumentation unavailable".to_string()
        } else if off {
            "Single-core trace".to_string()
        } else {
            c.path.join(" → ")
        };
        let at = panel.min + Vec2::new((i % 2) as f32 * (card.x + 8.0), (i / 2) as f32 * (card.y + 8.0));
        let r = Rect::from_min_size(at, card);
        let resp = ui.interact(r, ui.scope_id().with(("stats_card", i)), if off { Sense::hover() } else { Sense::click() });
        let hot = resp.hovered() && !off;
        ui.painter().rect(r, R_LG, if hot { tk.hover } else { tk.menu_bg }, Stroke::new(1.0, if hot { tk.control_border } else { tk.sep }), egui::StrokeKind::Inside);
        let fg = if off { tk.tb_disabled } else { tk.fg };
        let inner = r.shrink2(Vec2::new(12.0, 10.0));
        let clip = ui.painter().with_clip_rect(inner.intersect(ui.clip_rect()));
        for (n, line) in [c.title.to_string(), c.path[..c.path.len().min(2)].join(" → ")].into_iter().enumerate() {
            let row = Rect::from_min_size(inner.min + Vec2::new(0.0, n as f32 * l), Vec2::new(inner.width(), l));
            let (font, ink) = if n == 0 { (semi(px), fg) } else { (reg(px), if off { fg } else { tk.fg_dim }) };
            let line = crate::compare_dialog::elide_f(ui, &line, font.clone(), inner.width());
            qt_text(ui, &clip, row.left(), row, Align::Min, &line, font, ink);
        }
        let resp = if off { resp } else { resp.on_hover_cursor(CursorIcon::PointingHand) };
        if resp.on_hover_text(tip).clicked() {
            st.guide_open = false;
            st.scroll_to_section(c.section);
        }
    }
    panel.bottom() + 4.0
}

/// The category pills with "Find section…"; returns where they end.
fn categories(ui: &mut Ui, st: &mut StatsPanelState, tk: &Tokens, px: f32, l: f32, area: Rect) -> f32 {
    const GAP: f32 = 6.0;
    let dark = tk.dark;
    let f = semi((px * 0.94).round());
    let (x0, x1) = (area.left(), area.right());
    let (mut x, mut y) = (x0, area.top());
    let pill_h = control_h(px) - 3.0;
    for c in cat::CATEGORIES {
        let n = cat::SECTIONS.iter().filter(|s| cat::category(s) == *c).count();
        let name = cat::category_label(c);
        let text = format!("{name}  {n}");
        let w = adv(ui, &text, &f).ceil() + 24.0;
        if x > x0 && x + w > x1 {
            (x, y) = (x0, y + pill_h + GAP);
        }
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, pill_h));
        x += w + GAP;
        let on = !st.hidden_cats.contains(*c);
        let (bg, fg, edge) = if on {
            let (bg, fg, edge) = cat::badge_colors(c, dark);
            (hex(bg), hex(fg), hex(edge))
        } else {
            (Color32::TRANSPARENT, tk.fg_dim, line_color(dark))
        };
        ui.painter().rect(r, pill_h / 2.0, bg, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        qt_text(ui, ui.painter(), r.center().x, r, Align::Center, &text, f.clone(), fg);
        let resp = ui.interact(r, ui.scope_id().with(("stats_cat", *c)), Sense::click());
        let tip = format!("{} {name} sections", if on { "Hide" } else { "Show" });
        if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip).clicked() {
            if on {
                st.hidden_cats.insert(c.to_string());
            } else {
                st.hidden_cats.remove(*c);
            }
        }
    }
    // The field takes what is left of the line; "Show all" stays beside it.
    let all_w = if st.hidden_cats.is_empty() { 0.0 } else { adv(ui, "Show all", &f).ceil() + 14.0 };
    let beside = if all_w > 0.0 { all_w + GAP } else { 0.0 };
    let edit_h = pill_h;
    let mut line_h = pill_h;
    if x > x0 && x + 120.0 + beside > x1 {
        (x, y) = (x0, y + pill_h + GAP);
        line_h = edit_h.max(if all_w > 0.0 { l + 11.0 } else { 0.0 });
    }
    let edit = Rect::from_min_max(Pos2::new(x, y + ((line_h - edit_h) / 2.0).floor()), Pos2::new((x1 - beside).max(x + 40.0), y + ((line_h - edit_h) / 2.0).floor() + edit_h));
    find_field(ui, st, tk, px, edit);
    if all_w > 0.0 {
        let h = l + 11.0;
        let r = Rect::from_min_size(Pos2::new(x1 - all_w, y + ((line_h - h) / 2.0).floor()), Vec2::new(all_w, h));
        let resp = ui.interact(r, ui.scope_id().with("stats_cat_all"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let t = qt_text(ui, ui.painter(), r.center().x, r, Align::Center, "Show all", f, link_color(dark));
        if resp.hovered() {
            ui.painter().hline(t.x_range(), t.bottom() - 1.5, Stroke::new(1.0, link_color(dark)));
        }
        if resp.on_hover_text("Show every category").clicked() {
            st.hidden_cats.clear();
        }
    }
    y + line_h
}

/// "Find section…" and the list of what it finds.
fn find_field(ui: &mut Ui, st: &mut StatsPanelState, tk: &Tokens, px: f32, r: Rect) {
    use egui::{Key, Modifiers};
    let id = ui.scope_id().with("stats_find");
    let focused = ui.memory(|m| m.has_focus(id));
    let hits = find_sections(&st.find);
    let open = st.find_open && !hits.is_empty();
    if focused {
        let step = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if open {
            let n = hits.len();
            if step(Key::ArrowDown) {
                st.find_sel = (st.find_sel + 1) % n;
                st.find_moved = true;
            }
            if step(Key::ArrowUp) {
                st.find_sel = (st.find_sel + n - 1) % n;
                st.find_moved = true;
            }
        }
        if step(Key::Escape) {
            if open {
                st.find_open = false;
            } else {
                st.find.clear();
            }
        }
    }
    let resp = line_edit_at(ui, tk, r, &mut st.find, id, "Find section…", px);
    if focused {
        // The arrow keys and Esc are for the list.
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, ..Default::default() }));
    }
    let resp = resp.on_hover_text("Jump to a Statistics section by title");
    crate::demo_host::mark(ui.ctx(), "stats:find", r);
    if std::mem::take(&mut st.find_focus) {
        resp.request_focus();
    }
    let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !st.find.is_empty() {
        let c = Pos2::new(r.right() - 14.0, r.center().y);
        ui.painter().rect_filled(Rect::from_center_size(c, Vec2::splat(22.0)), 0.0, tk.input_bg);
        let hit = crate::win::close_at(ui, tk, Rect::from_center_size(c, Vec2::splat(20.0)), id.with("clear"));
        if hit.clicked() {
            st.find.clear();
            resp.request_focus();
        }
    }
    // A new text shows the list again, with its first line picked.
    if st.find != st.find_seen {
        st.find_seen.clone_from(&st.find);
        (st.find_open, st.find_sel, st.find_moved) = (!st.find.trim().is_empty(), 0, true);
    }
    let hits = find_sections(&st.find);
    if entered {
        if let Some((sid, _)) = hits.get(st.find_sel).or(hits.first()) {
            st.open_found(&sid.clone());
        }
        return;
    }
    if !st.find_open || hits.is_empty() {
        return;
    }
    let row = row_h(px);
    let size = Vec2::new(r.width().max(260.0), (row * hits.len().min(12) as f32 + 10.0).min(300.0));
    let mut picked = None;
    let screen = ui.ctx().content_rect();
    let at = Pos2::new(r.left().min(screen.right() - size.x), r.bottom() + 4.0);
    let list = egui::Area::new(id.with("list")).order(egui::Order::Foreground).fixed_pos(at).constrain(false).show(ui.ctx(), |ui| {
        let (all, _) = ui.allocate_exact_size(size, Sense::click());
        ui.painter().add(ui.visuals().popup_shadow.as_shape(all, R_LG));
        ui.painter().rect(all, R_LG, tk.menu_bg, Stroke::new(1.0, tk.sep), egui::StrokeKind::Inside);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(all.shrink(5.0)));
        inner.spacing_mut().item_spacing = Vec2::ZERO;
        let moved = std::mem::take(&mut st.find_moved);
        qt_scroll(&mut inner, |ui, look| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_style(look);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (i, (_, title)) in hits.iter().enumerate() {
                    let (ir, item) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row), Sense::click());
                    if i == st.find_sel && moved {
                        ui.scroll_to_rect_animation(ir, None, egui::style::ScrollAnimation::none());
                    }
                    if i == st.find_sel || item.hovered() {
                        ui.painter().rect_filled(ir, R_SM, if i == st.find_sel { tk.selected } else { tk.hover });
                    }
                    line_at(ui, ir.shrink2(Vec2::new(8.0, 0.0)), title, reg(px), if i == st.find_sel { tk.on_selected } else { tk.fg });
                    if item.on_hover_cursor(CursorIcon::PointingHand).is_pointer_button_down_on() {
                        picked = Some(i);
                    }
                }
            })
        });
    });
    if let Some(i) = picked {
        st.open_found(&hits[i].0.clone());
    } else if !focused && !resp.has_focus() && !list.response.contains_pointer() {
        st.find_open = false;
    }
}

/// Everything below the pills.
fn sections(ui: &mut Ui, st: &mut StatsPanelState, cx: &btf_core::stats::StatsCtx, inp: &StatsInput, tk: &Tokens, view_h: f32, actions: &mut Vec<StatsAction>) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let top = ui.cursor().min;
    summary(ui, tk, cx);
    crate::demo_host::mark(ui.ctx(), "stats:summary", Rect::from_min_max(top, Pos2::new(top.x + ui.available_width(), ui.cursor().top())));
    let order = st.order.clone();
    let over = std::mem::take(&mut st.drop_on);
    for sid in &order {
        if st.hidden_cats.contains(cat::category(sid)) || !crate::stats_view::section_applies(sid, cx) {
            continue;
        }
        let top = ui.cursor().top();
        let painted = ui.painter().add(egui::Shape::Noop);
        let held = st.drag.as_deref() == Some(sid);
        ui.scope(|ui| {
            if held {
                ui.multiply_opacity(0.55);
            }
            section(ui, st, sid, cx, inp, tk, actions);
        });
        let r = Rect::from_x_y_ranges(ui.max_rect().x_range(), top + 3.0..=ui.cursor().top() - 2.0);
        if st.drag.is_some() && !held && ui.rect_contains_pointer(r) {
            st.drop_on = Some(sid.clone());
        }
        if over.as_ref() == Some(sid) && st.drag.is_some() {
            ui.painter().set(painted, drop_mark(r, tk.dark));
        }
    }
    drag_sections(ui, st);
    ui.add_space(if st.tail { (view_h - 24.0).max(12.0) } else { 12.0 });
    if st.scroll_to.is_some() {
        st.scroll_frames = st.scroll_frames.saturating_sub(1);
        if st.scroll_frames == 0 {
            st.scroll_to = None;
        } else {
            ui.ctx().request_repaint();
        }
    }
    if let Some(r) = st.scroll_rect.take() {
        // Python's scroll_to_section jumps (no animation).
        ui.scroll_to_rect_animation(r, Some(egui::Align::Min), egui::style::ScrollAnimation::none());
    }
}

/// The section a dragged one would be dropped on (`_refresh_section_drag_chrome`).
fn drop_mark(r: Rect, dark: bool) -> egui::Shape {
    let accent = tokens(dark).accent_ui;
    let fill = with_alpha(accent, 38);
    let r = r.shrink(0.5);
    let edge = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    let mut shapes = vec![egui::Shape::rect_filled(r, R_MD, fill)];
    shapes.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, accent), 4.0, 2.0));
    egui::Shape::Vec(shapes)
}

/// While a section is dragged: scrolls near the top and bottom of the list,
/// and drops it when the button is released.
fn drag_sections(ui: &mut Ui, st: &mut StatsPanelState) {
    if st.drag.is_none() {
        return;
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let view = ui.clip_rect();
    let (at, down, dt) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down(), i.stable_dt.min(0.1)));
    if !down {
        let (src, dst) = (st.drag.take(), st.drop_on.take());
        if let (Some(src), Some(dst)) = (src, dst) {
            st.move_section(&src, &dst);
        }
        return;
    }
    const EDGE: f32 = 28.0;
    let past = at.map_or(0.0, |q| (view.top() + EDGE - q.y).max(0.0) - (q.y - view.bottom() + EDGE).max(0.0));
    if past != 0.0 {
        ui.scroll_with_delta_animation(Vec2::new(0.0, past.clamp(-EDGE, EDGE) * 20.0 * dt), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
}

/// A button with an icon.
#[allow(clippy::too_many_arguments)]
fn icon_btn(ui: &mut Ui, tk: &Tokens, r: Rect, name: &'static str, data: &'static str, color: Color32, enabled: bool, tip: &str) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(name), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, R_MD, tk.pressed);
    } else if enabled && resp.hovered() {
        ui.painter().rect_filled(r, R_MD, tk.hover);
    }
    crate::icons::ic(name, data, color, 16.0).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(16.0)));
    enabled & resp.on_hover_text(tip).clicked()
}

/// "1.5 / 3.0 µs": one unit is enough when both times have the same.
fn with_one_unit(a: &str, b: &str) -> String {
    match (a.rsplit_once(' '), b.rsplit_once(' ')) {
        (Some((n, u)), Some((_, v))) if u == v => format!("{n} / {b}"),
        _ => format!("{a} / {b}"),
    }
}

fn summary(ui: &mut Ui, tk: &Tokens, cx: &btf_core::stats::StatsCtx) {
    use btf_core::stats::common::{int_mean, py_round};
    let sc = btf_core::stats::summary_counts(cx);
    let num = |v: i64| btf_core::io::fmt_thousands(v);
    let mut items = vec![
        ("Span", sc.span_str.to_string(), ""),
        ("Tasks", num(sc.task_count as i64), ""),
        ("Segments", num(sc.seg_count as i64), ""),
        ("STI events", num(sc.sti_count as i64), ""),
    ];
    let (ctx, gaps) = btf_core::parser::scheduling_stats(cx.t, cx.lo, cx.hi);
    if ctx > 0 {
        items.push(("Switches", num(ctx), "Context switches"));
        if let Some(max) = gaps.iter().max() {
            let time = |v: i64| btf_core::timefmt::format_time(v as f64, cx.ts(), 1);
            let (avg, max) = (time(py_round(int_mean(&gaps)) as i64), time(*max));
            items.push(("Core gap", with_one_unit(&avg, &max), "Gap between two tasks on a core: average / maximum"));
        }
    }
    let px = crate::fonts::px(ui);
    let row = label_h(ui, px) + 5.0;
    let w = ui.available_width();
    const GAP: f32 = 20.0;
    let mut cols = ((w / (13.5 * px)) as usize).clamp(1, items.len());
    // As many columns as show every number whole.
    let need = items.iter().map(|(name, value, _)| adv(ui, name, &reg(px)).ceil() + 9.0 + adv(ui, value, &semi(px)).ceil()).fold(0.0, f32::max);
    while cols > 1 && (w - 24.0 - GAP * (cols - 1) as f32) / (cols as f32) < need {
        cols -= 1;
    }
    let rows = items.len().div_ceil(cols);
    let (card, _) = ui.allocate_exact_size(Vec2::new(w, rows as f32 * row + 16.0), Sense::hover());
    ui.painter().rect(card, R_LG, tk.win_base, Stroke::new(1.0, tk.sep), egui::StrokeKind::Inside);
    let inner = card.shrink2(Vec2::new(12.0, 8.0));
    let cw = (inner.width() - GAP * (cols - 1) as f32) / cols as f32;
    for (i, (name, value, tip)) in items.iter().enumerate() {
        let at = inner.min + Vec2::new((i % cols) as f32 * (cw + GAP), (i / cols) as f32 * row);
        let r = Rect::from_min_size(at, Vec2::new(cw, row));
        let t = text_at(ui, r, name, reg(px), tk.fg_dim);
        let room = r.with_min_x(t.right() + 8.0);
        let shown = crate::compare_dialog::elide_f(ui, value, semi(px), room.width());
        qt_text(ui, ui.painter(), r.right(), r, Align::Max, &shown, semi(px), tk.fg);
        if !tip.is_empty() {
            ui.interact(r, ui.scope_id().with(("stats_summary", i)), Sense::hover()).on_hover_text(*tip);
        }
    }
    ui.add_space(8.0);
}

fn sep_line(ui: &mut Ui, dark: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, sep_color(dark));
}

fn tag_font(px: f32) -> FontId {
    bld((px * 0.76).round().max(9.0))
}

/// The width of a [`tag`].
fn tag_w(ui: &Ui, px: f32, s: &str) -> f32 {
    crate::compare_dialog::qt_layout_f(ui, s, tag_font(px), Color32::WHITE, f32::INFINITY, 0.3).size().x.ceil() + 12.0
}

/// A tag in a section's header, its right edge at `right`.
fn tag(ui: &Ui, px: f32, right: f32, row: Rect, s: &str, bg: Color32, fg: Color32) -> Rect {
    let g = crate::compare_dialog::qt_layout_f(ui, s, tag_font(px), fg, f32::INFINITY, 0.3);
    let size = Vec2::new(g.size().x.ceil() + 12.0, (px * 1.4).round());
    let r = Rect::from_min_size(Pos2::new(right - size.x, (row.center().y - size.y / 2.0).round()), size);
    ui.painter().rect_filled(r, R_SM, bg);
    ui.painter().galley(Pos2::new(r.left() + 6.0, r.center().y - g.size().y / 2.0), g, fg);
    r
}

/// The "i" in a circle that opens the reference of a section.
fn info_mark(p: &egui::Painter, c: Pos2, ink: Color32) {
    p.circle_stroke(c, 6.5, Stroke::new(1.2, ink));
    p.circle_filled(c - Vec2::new(0.0, 2.8), 0.9, ink);
    p.line_segment([c - Vec2::new(0.0, 0.7), c + Vec2::new(0.0, 3.2)], Stroke::new(1.4, ink));
}

fn section(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    sid: &str,
    cx: &btf_core::stats::StatsCtx,
    inp: &StatsInput,
    tk: &Tokens,
    actions: &mut Vec<StatsAction>,
) {
    let dark = tk.dark;
    sep_line(ui, dark);
    let collapsed = st.is_collapsed(sid);
    let pinned = st.pins.iter().any(|p| p == sid);
    let px = crate::fonts::px(ui);
    let l = label_h(ui, px);
    let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (l + 18.0).round()), Sense::click_and_drag());
    if st.scroll_to.as_deref() == Some(sid) {
        st.scroll_rect = Some(row.translate(Vec2::new(0.0, -8.0)));
    }
    if sid == "health" {
        crate::demo_host::mark(ui.ctx(), "stats:health", row);
    }
    let p = ui.painter().clone();
    let hovered = resp.hovered();
    if hovered {
        p.rect_filled(row.shrink2(Vec2::new(0.0, 2.0)), R_MD, tk.hover);
    }
    // "⠿", painted: not every system font has it.
    let grip = Rect::from_min_size(row.min + Vec2::new(2.0, 0.0), Vec2::new(14.0, row.height()));
    for gx in [-1.25f32, 1.25] {
        for gy in [-2.6f32, 0.0, 2.6] {
            p.circle_filled(grip.center() + Vec2::new(gx * px / 11.0 - 1.5, gy * px / 11.0 - 0.7), 0.9 * px / 11.0, if hovered { tk.fg_dim } else { tk.tb_disabled });
        }
    }
    let c = Pos2::new(row.left() + 25.0, row.center().y);
    chevron(&p, c, 9.0, if collapsed { 0.75 } else { 0.0 }, tk.fg_dim);
    // From the right: the pin, the help, the category and the chips.
    let mut x = row.right() - 4.0;
    let pin_r = Rect::from_center_size(Pos2::new(x - 10.0, row.center().y), Vec2::new(20.0, 22.0));
    x -= 22.0;
    if pinned || hovered {
        let fg = if pinned { tk.accent_ui } else { tk.fg_dim };
        if ui.rect_contains_pointer(pin_r) {
            p.rect_filled(pin_r, R_SM, tk.pressed);
        }
        let (name, data) = if pinned { ("pin_f", crate::icons_gen::IC_PIN_FILLED) } else { ("pin", crate::icons_gen::IC_PIN) };
        crate::icons::ic(name, data, fg, 14.0).paint_at(ui, Rect::from_center_size(pin_r.center(), Vec2::splat(14.0)));
    }
    let help = cat::help(sid);
    let mut help_r = Rect::NOTHING;
    if !help.is_empty() {
        let w = 22.0;
        help_r = Rect::from_min_max(Pos2::new(x - w, row.top()), Pos2::new(x, row.bottom()));
        let c = if ui.rect_contains_pointer(help_r) { link_color(dark) } else { tk.fg_dim };
        info_mark(&p, help_r.center(), c);
        crate::win::mark(ui.ctx(), &format!("info/{sid}"), help_r);
        x -= w + 2.0;
    }
    let catg = cat::category(sid);
    if inp.filter_label.is_some() {
        let bg = tk.wash(tk.sem_warn);
        x = tag(ui, px, x, row, "Filtered", bg, readable_on(bg, tk.sem_warn, 4.5)).left() - 4.0;
    }
    if inp.scope.is_some() {
        let bg = tk.wash(tk.accent_ui);
        x = tag(ui, px, x, row, &format!("C1–C{}", inp.n_cursors), bg, readable_on(bg, tk.accent_ui, 4.5)).left() - 4.0;
    }
    let title = crate::stats_view::section_title(sid, cx);
    // The category goes before the title is cut.
    let mut badge = Rect::NOTHING;
    if row.left() + 36.0 + adv(ui, &title, &semi(px)) + tag_w(ui, px, catg) + 10.0 <= x {
        let (bg, fg, _) = cat::badge_colors(catg, dark);
        badge = tag(ui, px, x, row, catg, hex(bg), hex(fg));
        x = badge.left() - 4.0;
    }
    let title_r = Rect::from_min_max(Pos2::new(row.left() + 36.0, row.top()), Pos2::new((x - 2.0).max(row.left() + 46.0), row.bottom()));
    line_at(ui, title_r, &title, semi(px), tk.fg);
    // interactions
    let ptr = ui.input(|i| i.pointer.interact_pos());
    // Where it was pressed: a drag only starts some points further on.
    if resp.drag_started() && ui.input(|i| i.pointer.press_origin()).is_some_and(|q| grip.contains(q)) {
        st.drag = Some(sid.to_string());
    }
    if ptr.is_some_and(|q| grip.contains(q)) && hovered {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if resp.clicked() {
        let q = ptr.unwrap_or_default();
        if pin_r.contains(q) {
            if pinned {
                st.pins.retain(|p| p != sid);
            } else {
                st.pins.push(sid.to_string());
                st.collapsed.insert(sid.to_string(), false);
            }
        } else if help_r.contains(q) {
            actions.push(StatsAction::Reference(sid.to_string()));
        } else if !grip.contains(q) && !pinned {
            st.collapsed.insert(sid.to_string(), !collapsed);
        }
    }
    if ui.rect_contains_pointer(help_r) {
        let tip = format!("Open in Statistics Reference — {help}");
        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
    } else if ui.rect_contains_pointer(badge) && !help.is_empty() {
        resp.on_hover_text(help);
    } else if ui.rect_contains_pointer(pin_r) {
        resp.on_hover_text(if pinned { "Pinned — stays open with Collapse All" } else { "Pin open" });
    } else if ui.rect_contains_pointer(grip) {
        resp.on_hover_cursor(CursorIcon::Grab).on_hover_text("Drag to reorder this section");
    }
    if st.is_collapsed(sid) {
        return;
    }
    let blocks = st.blocks(sid, cx, dark);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (bi, b) in blocks.iter().enumerate() {
            if bi > 0 {
                ui.add_space(gap_between(&blocks[bi - 1], b));
            }
            block(ui, st, sid, bi, b, cx, tk, actions);
        }
        ui.add_space(6.0);
    });
}

fn gap_between(above: &Block, below: &Block) -> f32 {
    match (above, below) {
        (Block::Note(_), Block::Note(_)) => 4.0,
        _ => 8.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn block(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    sid: &str,
    bi: usize,
    b: &Block,
    cx: &btf_core::stats::StatsCtx,
    tk: &Tokens,
    actions: &mut Vec<StatsAction>,
) {
    let dark = tk.dark;
    let px = crate::fonts::px(ui);
    match b {
        Block::Note(s) => {
            qwrap(ui, s, reg(px), tk.fg_dim);
        }
        Block::Link(before, link, after, action) => {
            if link_line(ui, tk, px, before, link, after) {
                actions.push(action.clone());
            }
        }
        Block::Colored(s, c) => {
            qwrap(ui, s, reg(px), ink(tk, tk.win_bg, *c));
        }
        Block::Label(s) => {
            qwrap(ui, s, semi(px), tk.fg);
        }
        Block::Distrib(m) => distrib_block(ui, &mut st.distrib, m, tk, actions),
        Block::Strip { text, color, buttons } => {
            let names: Vec<(&str, bool, &str)> = buttons.iter().map(|b| (b.0.as_str(), true, b.1.as_str())).collect();
            if let Some(i) = strip(ui, tk, px, text, ink(tk, tk.win_bg, *color), &names, 8.0, (0.0, 0.0)) {
                actions.push(buttons[i].2.clone());
            }
        }
        Block::TaskCore => actions.extend(task_core_strip(ui, tk, px, st.core_cell.as_ref())),
        Block::CorePairs(pairs) => {
            const NAMES: [&str; 3] = ["Show Events", "Filter Timeline", "Open Statistics"];
            let sel = st.pair_sel.as_ref().and_then(|s| pairs.iter().find(|p| (&p.0, &p.1) == (&s.0, &s.1)));
            let text = sel.map_or("Select a core pair for investigation actions", |p| p.2.as_str());
            let hit = strip(ui, tk, px, text, tk.fg_dim, &NAMES.map(|n| (n, sel.is_some(), "")), 6.0, (0.0, 0.0));
            if let (Some(i), Some(p)) = (hit, sel) {
                actions.extend(crate::stats_view::pair_action(cx, &p.0, &p.1, i));
            }
        }
        Block::Button { label, action, tip } => {
            let size = Vec2::new(btn_w(ui, px, label), control_h(px));
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let resp = tool_btn(ui, tk, px, r, label, action.is_some()).on_hover_text(tip.as_str());
            if let (true, Some(a)) = (resp.clicked(), action) {
                actions.push(a.clone());
            }
        }
        Block::Badge { text, fg, tip, tick_dist } => {
            let h = control_h(px) - 3.0;
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let w = adv(ui, text, &semi(px)).ceil() + 20.0;
            let r = Rect::from_min_size(row.min, Vec2::new(w, h));
            let bg = tk.wash(*fg);
            ui.painter().rect(r, R_MD, bg, Stroke::new(1.0, tk.wash_border(*fg)), egui::StrokeKind::Inside);
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, text, semi(px), readable_on(bg, *fg, 4.5));
            ui.interact(r, ui.scope_id().with("tick_mode"), Sense::hover()).on_hover_text(tip);
            if *tick_dist && tick_dist_button(ui, px, dark, Pos2::new(r.right() + 8.0, r.top()), h) {
                actions.push(StatsAction::Plot { kind: "tick".into(), key: "__tick_dist__".into() });
            }
        }
        Block::Util { rows, height_key, gauge, chunk, pct_color } => {
            // No higher than its rows, unless it was made so.
            let rows_h = (cat::UTIL_ROW_H.max(label_h(ui, px) + 4.0) + cat::UTIL_ROW_GAP) * rows.len() as f32;
            let all = rows_h + if gauge.is_some() { gauge_h(ui.available_width()) + 8.0 } else { 0.0 };
            let h = if st.heights.contains_key(height_key.as_str()) { st.height(height_key) } else { st.height(height_key).min(all) };
            let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let label_w = st.util_label_width(ui, cx, dark, px);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(outer).id_salt((sid, bi, "util")));
            qt_scroll(&mut child, |ui, look| {
                egui::ScrollArea::vertical().max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_style(look);
                    ui.spacing_mut().item_spacing.y = cat::UTIL_ROW_GAP;
                    if let Some(g) = gauge {
                        gauge_widget(ui, g, tk);
                        ui.add_space(6.0);
                    }
                    for r in rows {
                        if let Some(a) = util_row(ui, tk, px, label_w, r, *chunk, *pct_color) {
                            actions.push(a);
                        }
                    }
                })
            });
            grip_resizer(ui, st, height_key, h, tk);
        }
        Block::Table(tb) => table(ui, st, sid, bi, tb, tk, actions),
    }
}

/// `c`, made readable on `bg` in every theme.
fn ink(tk: &Tokens, bg: Color32, c: Color32) -> Color32 {
    if c == crate::stats_view::common::LINK { tk.accent_ui } else { readable_on(bg, c, 4.5) }
}

/// One bar of Core Utilization or Top Tasks.
fn util_row(ui: &mut Ui, tk: &Tokens, px: f32, label_w: f32, u: &UtilRow, chunk: Color32, pct_color: Color32) -> Option<StatsAction> {
    let w = ui.available_width();
    let sense = if u.action.is_some() { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, cat::UTIL_ROW_H.max(label_h(ui, px) + 4.0)), sense);
    let label_w = label_w.min(w - cat::UTIL_PCT_W - 12.0 - cat::UTIL_BAR_MIN_W).max(cat::UTIL_LABEL_MIN_W);
    if resp.hovered() {
        ui.painter().rect_filled(r, R_SM, tk.hover);
    }
    line_at(ui, Rect::from_min_size(r.min + Vec2::new(4.0, 0.0), Vec2::new(label_w - 4.0, r.height())), &u.label, reg(px), tk.fg);
    let bar = Rect::from_min_max(Pos2::new(r.left() + label_w + 8.0, r.center().y - cat::UTIL_BAR_H / 2.0), Pos2::new(r.right() - cat::UTIL_PCT_W - 6.0, r.center().y + cat::UTIL_BAR_H / 2.0));
    let round = cat::UTIL_BAR_H / 2.0;
    ui.painter().rect_filled(bar, round, mix(tk.win_bg, tk.fg, 0.13));
    let part = (u.pct.clamp(0.0, 100.0) * 10.0).round_ties_even() as f32 / 1000.0;
    let done = bar.with_max_x(bar.left() + (bar.width() * part).round());
    if done.width() > 0.0 {
        ui.painter().rect_filled(done, round.min(done.width() / 2.0), chunk);
    }
    qt_text(ui, ui.painter(), r.right() - 4.0, r, Align::Max, &format!("{:.1}%", u.pct), reg(px), ink(tk, tk.win_bg, pct_color));
    let action = u.action.as_ref()?;
    let tip = format!("Click to highlight ‘{}’ in the timeline", u.label.trim());
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip).clicked().then(|| action.clone())
}

/// A muted sentence with a link in it. True when the link is clicked.
fn link_line(ui: &mut Ui, tk: &Tokens, px: f32, before: &str, link: &str, after: &str) -> bool {
    let w = ui.available_width();
    let mut job = egui::text::LayoutJob::default();
    for (s, c) in [(before, tk.fg_dim), (link, tk.accent_ui), (after, tk.fg_dim)] {
        job.append(s, 0.0, egui::TextFormat { font_id: reg(px), color: c, line_height: Some(label_h(ui, px)), ..Default::default() });
    }
    job.wrap.max_width = w;
    let g = ui.painter().layout_job(job);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, g.size().y.round()), Sense::hover());
    let from = before.chars().count();
    let to = from + link.chars().count();
    let (mut n, mut hit) = (0, vec![]);
    for row in &g.rows {
        let mut part = Rect::NOTHING;
        for gl in &row.row.glyphs {
            if (from..to).contains(&n) {
                part = part.union(Rect::from_min_size(r.min + row.pos.to_vec2() + Vec2::new(gl.pos.x, 0.0), Vec2::new(gl.advance_width, row.row.size.y)));
            }
            n += 1;
        }
        n += row.ends_with_newline as usize;
        if part.is_positive() {
            hit.push(part);
        }
    }
    paint_wrapped(ui, r.min, g, px, tk.fg_dim);
    let mut clicked = false;
    for (i, h) in hit.into_iter().enumerate() {
        clicked |= ui.interact(h, ui.scope_id().with(("stats_link", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    clicked
}

/// A small button of a section.
fn tool_btn(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, s: &str, enabled: bool) -> egui::Response {
    let id = ui.scope_id().with(("stats_tool", s));
    qbtn_at(ui, tk, px, r, s, enabled, id)
}

/// [`strip`] where there is little room: the buttons are below the sentence.
fn strip_below(ui: &mut Ui, tk: &Tokens, px: f32, text: &str, color: Color32, btns: &[(&str, bool, &str)]) -> Option<usize> {
    const GAP: f32 = 6.0;
    qwrap(ui, text, reg(px), color);
    ui.add_space(6.0);
    let (w, h) = (ui.available_width(), control_h(px) - 2.0);
    let small = (px * 0.94).round();
    let mut at = vec![];
    let (mut x, mut y) = (0.0, 0.0);
    for b in btns {
        let bw = (btn_w(ui, small, b.0) - 8.0).min(w);
        if x > 0.0 && x + bw > w {
            (x, y) = (0.0, y + h + GAP);
        }
        at.push(Rect::from_min_size(Pos2::new(x, y), Vec2::new(bw, h)));
        x += bw + GAP;
    }
    let (all, _) = ui.allocate_exact_size(Vec2::new(w, y + h), Sense::hover());
    let mut hit = None;
    for (i, (b, r)) in btns.iter().zip(at).enumerate() {
        let resp = qbtn_at(ui, tk, small, r.translate(all.min.to_vec2()), b.0, b.1, ui.scope_id().with(("stats_strip", b.0)));
        let resp = if b.2.is_empty() { resp } else { resp.on_hover_text(b.2) };
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

/// A sentence with buttons `(text, enabled, tip)` to its right; the sentence
/// takes what the buttons leave. Returns the button pressed.
#[allow(clippy::too_many_arguments)]
fn strip(ui: &mut Ui, tk: &Tokens, px: f32, text: &str, color: Color32, btns: &[(&str, bool, &str)], gap: f32, (top, bottom): (f32, f32)) -> Option<usize> {
    let w = ui.available_width();
    let l = label_h(ui, px);
    let wide: f32 = btns.iter().map(|b| btn_w(ui, px, b.0) + gap).sum();
    if !btns.is_empty() && w - wide < 16.0 * px {
        return strip_below(ui, tk, px, text, color, btns);
    }
    let mut widths: Vec<f32> = btns.iter().map(|b| btn_w(ui, px, b.0)).collect();
    let word = text.split_whitespace().map(|s| adv(ui, s, &reg(px)).ceil()).fold(0.0, f32::max);
    let room = w - gap * btns.len() as f32;
    // Too little room: the widest buttons give way first.
    let mut over = (widths.iter().sum::<f32>() + word - room).ceil();
    while over > 0.0 {
        let widest = widths.iter().copied().fold(0.0, f32::max);
        if widest <= 24.0 {
            break;
        }
        if let Some(b) = widths.iter_mut().find(|b| **b == widest) {
            *b -= 1.0;
        }
        over -= 1.0;
    }
    let label_w = (room - widths.iter().sum::<f32>()).max(10.0);
    let g = wrap_galley(ui, text, reg(px), color, label_w, 0.0);
    let bh = control_h(px) - 2.0;
    let h = g.size().y.round().max(if btns.is_empty() { l } else { bh });
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, top + h + bottom), Sense::hover());
    let mid = r.top() + top + h / 2.0;
    let text_h = g.size().y;
    paint_wrapped(ui, Pos2::new(r.left(), mid - (text_h / 2.0).round()), g, px, color);
    let mut x = r.left() + label_w;
    let mut hit = None;
    for (i, (b, bw)) in btns.iter().zip(widths).enumerate() {
        x += gap;
        let br = Rect::from_min_size(Pos2::new(x, mid - (bh / 2.0).round()), Vec2::new(bw, bh));
        let resp = qbtn_at(ui, tk, px, br, b.0, b.1, ui.scope_id().with(("stats_strip", b.0)));
        let resp = if b.1 { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        let resp = if b.2.is_empty() { resp } else { resp.on_hover_text(b.2) };
        if resp.clicked() {
            hit = Some(i);
        }
        x += bw;
    }
    hit
}

/// The radius of a gauge in a card `w` wide.
fn gauge_radius(w: f32) -> f32 {
    ((w - 40.0) * 0.17).clamp(34.0, 84.0)
}

/// The height of the card with the gauges.
fn gauge_h(w: f32) -> f32 {
    gauge_radius(w) + 90.0
}

/// Load Balance Score and σ in one card.
fn gauge_widget(ui: &mut Ui, g: &LbMetrics, tk: &Tokens) {
    const SIGMA_SCALE: f64 = 60.0;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, gauge_h(w)), Sense::hover());
    resp.on_hover_text("Load Balance Score = 100% × (1 − Gini); σ = population stddev of core util %. Score red when < 70%. σ amber when > 30%.");
    let score = g.score.clamp(0.0, 100.0);
    let color = |bad: bool, warn: bool| if bad { tk.sem_err } else if warn { tk.sem_warn } else { tk.sem_ok };
    let all = color(score < 70.0, g.stddev > 30.0);
    let line = if all == tk.sem_ok { tk.sep } else { tk.wash_border(all) };
    ui.painter().rect(rect, R_LG, tk.win_base, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let small = (crate::fonts::px(ui) * 0.86).round();
    let half = Vec2::new((w - 24.0) / 2.0, rect.height() - 26.0);
    let left = Rect::from_min_size(rect.min + Vec2::new(12.0, 6.0), half);
    let right = left.translate(Vec2::new(half.x, 0.0));
    one_gauge(ui, tk, left, score / 100.0, color(score < 70.0, false), ["Load Balance Score", &format!("{score:.0}%"), "100 = even · 0 = uneven"]);
    one_gauge(ui, tk, right, g.stddev / SIGMA_SCALE, color(g.stddev > 50.0, g.stddev > 30.0), ["Std Deviation (σ)", &format!("{:.1}%", g.stddev), &format!("0–{SIGMA_SCALE:.0}% · warn > 30%")]);
    let foot = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 24.0), rect.max - Vec2::new(0.0, 4.0));
    let (text, c) = if all == tk.sem_err {
        ("Load is unbalanced: score below 70%".to_string(), tk.sem_err)
    } else {
        (format!("Score = 100 × (1 − Gini), G = {:.3}", g.gini), tk.fg_dim)
    };
    qt_text(ui, ui.painter(), foot.center().x, foot, Align::Center, &text, reg(small), readable_on(tk.win_base, c, 4.5));
}

/// Half a dial: `frac` of it is filled. `texts` = title, value and caption.
fn one_gauge(ui: &Ui, tk: &Tokens, r: Rect, frac: f64, color: Color32, texts: [&str; 3]) {
    const LINE: f32 = 9.0;
    let p = ui.painter();
    let px = crate::fonts::px(ui);
    let small = (px * 0.86).round();
    let line = |y: f32, h: f32, s: &str, mut f: FontId, c: Color32| {
        let b = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), h));
        // Smaller where there is no room for it.
        while f.size > 11.0 && adv(ui, s, &f) > r.width() - 6.0 {
            f.size -= 1.0;
        }
        let s = crate::compare_dialog::elide_f(ui, s, f.clone(), r.width());
        qt_text(ui, p, b.center().x, b, Align::Center, &s, f, c);
    };
    line(r.top(), 20.0, texts[0], semi(px), tk.fg);
    let rad = gauge_radius(2.0 * r.width() + 24.0);
    let hub = Pos2::new(r.center().x, r.top() + 28.0 + rad);
    let arc = |to: f32| -> Vec<Pos2> {
        let at = |k: i32| std::f32::consts::PI * (1.0 + to * k as f32 / 64.0);
        (0..=64).map(|k| hub + rad * Vec2::angled(at(k))).collect()
    };
    let draw = |to: f32, c: Color32| {
        let points = arc(to);
        for q in [points[0], points[64]] {
            p.circle_filled(q, LINE / 2.0, c);
        }
        if to > 0.0 {
            p.add(egui::Shape::line(points, Stroke::new(LINE, c)));
        }
    };
    draw(1.0, mix(tk.win_base, tk.fg, 0.13));
    draw(frac.clamp(0.0, 1.0) as f32, color);
    let big = (px * 1.55).round();
    line(hub.y - big, big * 1.2, texts[1], semi(big), readable_on(tk.win_base, color, 4.5));
    line(hub.y + 7.0, 16.0, texts[2], reg(small), tk.fg_dim);
}

/// The handle below a table that changes its height.
fn grip_resizer(ui: &mut Ui, st: &mut StatsPanelState, key: &str, cur_h: f32, tk: &Tokens) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::drag());
    let hot = resp.hovered() || resp.dragged();
    ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::new(36.0, 3.0)), 1.5, if hot { tk.accent_ui } else { tk.sep });
    if resp.drag_started() {
        st.grip_from = cur_h;
    }
    if resp.dragged() {
        let (lo, hi) = height_bounds(key);
        let moved = ui.input(|i| Some(i.pointer.interact_pos()?.y - i.pointer.press_origin()?.y)).unwrap_or(0.0);
        st.heights.insert(key.to_string(), (st.grip_from + moved).round().clamp(lo, hi));
    }
    resp.on_hover_and_drag_cursor(CursorIcon::ResizeVertical).on_hover_text("Drag to resize table height");
}

/// "✓" or "✕" of a table cell, `d` from its centre each way.
fn verdict_mark(p: &egui::Painter, c: Pos2, d: f32, good: bool, tk: &Tokens) {
    let d = d * 0.82;
    if good {
        let points = [Vec2::new(-d, 0.1 * d), Vec2::new(-0.3 * d, 0.8 * d), Vec2::new(d, -0.75 * d)].map(|v| c + v);
        p.add(egui::Shape::line(points.to_vec(), Stroke::new(1.8, tk.sem_ok)));
    } else {
        for v in [Vec2::splat(d), Vec2::new(d, -d)] {
            p.line_segment([c - v, c + v], Stroke::new(1.8, tk.sem_err));
        }
    }
}

/// How wide a cell's text is; "✅" and "❌" are painted as marks.
fn cell_adv(ui: &Ui, s: &str, f: &FontId) -> f32 {
    match emoji_of(s) {
        Some(_) => f.size * 1.25,
        None => adv(ui, s, f),
    }
}

/// The colour emoji a cell shows instead of a text.
fn emoji_of(s: &str) -> Option<char> {
    let mut it = s.chars();
    it.next().filter(|c| matches!(c, '\u{274C}' | '\u{2705}') && it.next().is_none())
}

/// Whether `s` is a number, with or without its unit.
fn is_number(s: &str) -> bool {
    let mut words = s.split(' ');
    let first = words.next().unwrap_or_default();
    first.contains(|c: char| c.is_ascii_digit())
        && first.chars().all(|c| c.is_ascii_digit() || ".,%/+-−±~×".contains(c))
        && words.next().is_none_or(|unit| matches!(unit, "ns" | "µs" | "us" | "ms" | "s" | "%" | "Hz" | "kHz" | "MHz"))
        && words.next().is_none()
}

/// The columns that hold numbers, but for the first: these are aligned at
/// the right. A dash stands for no value.
fn number_columns(tb: &STable) -> Vec<bool> {
    let rows = || tb.rows.iter().take(cat::TABLE_ROW_CAP);
    let none = |s: &str| matches!(s, "" | "-" | "—" | "–");
    let number = |c: usize| {
        let cells = || rows().filter_map(move |r| r.get(c));
        cells().any(|x| is_number(&x.text)) && cells().all(|x| !x.centered && !x.button && (none(&x.text) || is_number(&x.text)))
    };
    // A matrix has columns without any value as well.
    let empty = |c: usize| rows().all(|r| r.get(c).is_some_and(|x| !x.centered && none(&x.text)));
    let numbers: Vec<bool> = (0..tb.headers.len()).map(|c| c > 0 && number(c)).collect();
    let matrix = numbers.iter().skip(1).any(|n| *n);
    numbers.iter().enumerate().map(|(c, n)| *n || (c > 0 && matrix && empty(c))).collect()
}

/// Free room at the sides of a table cell.
const CELL_PAD: f32 = 8.0;

fn table(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    sid: &str,
    bi: usize,
    tb: &STable,
    tk: &Tokens,
    actions: &mut Vec<StatsAction>,
) {
    let dark = tk.dark;
    let px = crate::fonts::px(ui);
    if tb.rows.is_empty() {
        if !tb.empty_hint.is_empty() {
            qwrap(ui, &tb.empty_hint, reg(px), tk.fg_dim);
        }
        return;
    }
    let (bg, hdr_bg) = table_colors(dark);
    let l = label_h(ui, px);
    let row_h = cat::TABLE_ROW_H.max(l + 6.0);
    let hdr_h = cat::TABLE_HEADER_H.max(l + 10.0);
    let ncol = tb.headers.len();
    let skey = format!("{sid}#{bi}");
    if st.widths.get(&skey).is_none_or(|w| w.0 != px) {
        let mut widths: Vec<f32> = tb.headers.iter().map(|h| adv(ui, h, &semi(px)).ceil() + 2.0 * CELL_PAD + if tb.sortable { 14.0 } else { 0.0 }).collect();
        for row in tb.rows.iter().take(cat::TABLE_ROW_CAP) {
            for (w, cell) in widths.iter_mut().zip(row) {
                *w = w.max(cell_adv(ui, &cell.text, &reg(px)).ceil() + 2.0 * CELL_PAD + if cell.button { 26.0 } else { 0.0 });
            }
        }
        st.widths.insert(skey.clone(), (px, widths, number_columns(tb)));
    }
    let (_, widths, numbers) = st.widths[&skey].clone();
    let left: Vec<f32> = widths.iter().scan(0.0, |x, w| Some(std::mem::replace(x, *x + w))).collect();
    let total_w: f32 = widths.iter().sum();
    let sort = st.sort.get(&skey).copied();
    let idx = tb.sorted(sort);
    let hkey = if tb.height_key.is_empty() { sid } else { &tb.height_key };
    let n = tb.rows.len().min(cat::TABLE_ROW_CAP);
    let w = ui.available_width();
    // No higher than its rows, unless it was made so.
    let all = hdr_h + n as f32 * row_h + 2.0 + if total_w > w - 2.0 { 12.0 } else { 0.0 };
    let h = if st.heights.contains_key(hkey) { st.height(hkey) } else { st.height(hkey).min(all) };
    let (frame, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter().rect_filled(frame, R_MD, bg);
    let border = ui.painter().clone();
    let outer = frame.shrink(1.0);
    let h = outer.height();
    let mut sort_click: Option<usize> = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(outer).id_salt((sid, bi, "table")));
    qt_scroll(&mut child, |ui, look| {
        let area = egui::ScrollArea::both().auto_shrink([false, false]).max_width(outer.width()).max_height(h).min_scrolled_width(1.0).min_scrolled_height(1.0);
        area.show_viewport(ui, |ui, vp| {
            ui.set_style(look);
            let size = Vec2::new(total_w.max(vp.width()), (hdr_h + n as f32 * row_h).max(vp.height()));
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            let view = Rect::from_min_size(all.min + vp.min.to_vec2(), vp.size());
            let body = view.with_min_y(view.top() + hdr_h).intersect(ui.clip_rect());
            let p = ui.painter().with_clip_rect(body);
            let first = (vp.min.y / row_h).floor().max(0.0) as usize;
            let last = (((vp.min.y + vp.height() - hdr_h) / row_h).ceil().max(0.0) as usize).min(n);
            let cell_at = |c: usize, y: f32, h: f32| Rect::from_min_size(Pos2::new(all.left() + left[c], y), Vec2::new(widths[c], h));
            for ri in first..last {
                let r = idx[ri];
                let rr = Rect::from_min_size(Pos2::new(all.left(), all.top() + hdr_h + ri as f32 * row_h), Vec2::new(size.x, row_h));
                let resp = ui.interact(rr.intersect(body), ui.scope_id().with(("row", ri)), Sense::click());
                let hov = resp.hovered();
                if hov {
                    p.rect_filled(rr, 0.0, tk.hover);
                } else if ri % 2 == 1 {
                    p.rect_filled(rr, 0.0, tk.view_alt);
                }
                let (mut act, mut tip) = (None, None);
                for (c, cell) in tb.rows[r].iter().enumerate().take(ncol) {
                    let cr = cell_at(c, rr.top(), row_h);
                    if !cr.intersects(body) {
                        continue;
                    }
                    if let Some(b) = cell.bg {
                        p.rect_filled(cr, 0.0, b);
                    }
                    if cell.button {
                        p.rect(cr.shrink2(Vec2::new(5.0, 1.0)), R_SM, tk.mid, Stroke::new(1.0, tk.control_border), egui::StrokeKind::Inside);
                    }
                    let color = cell.color.map_or(tk.fg, |c| if cell.bg.is_some() { c } else { ink(tk, bg, c) });
                    let align = if cell.button {
                        chevron(&p, Pos2::new(cr.right() - 16.0, cr.center().y), 7.0, 0.0, tk.fg_dim);
                        (cr.center().x - 6.0, Align::Center)
                    } else if cell.centered {
                        (cr.center().x, Align::Center)
                    } else if cell.right || numbers[c] {
                        (cr.right() - CELL_PAD, Align::Max)
                    } else {
                        (cr.left() + CELL_PAD, Align::Min)
                    };
                    let clip = p.with_clip_rect(cr.intersect(body));
                    if let Some(e) = emoji_of(&cell.text) {
                        let half = px * 0.35;
                        let x = match align.1 {
                            Align::Min => align.0 + half,
                            Align::Center => align.0,
                            Align::Max => align.0 - half,
                        };
                        verdict_mark(&clip, Pos2::new(x, cr.center().y), half, e == '\u{2705}', tk);
                    } else {
                        qt_text(ui, &clip, align.0, cr, align.1, &cell.text, reg(px), color);
                    }
                    if hov && ui.rect_contains_pointer(cr) {
                        act = cell.action.clone();
                        if let Some(StatsAction::TagMenu { at, .. }) = &mut act {
                            *at = cr.left_bottom();
                        }
                        tip = cell.tip.clone();
                    }
                }
                if !hov {
                    continue;
                }
                let act = act.or_else(|| tb.row_actions.get(r).cloned().flatten());
                let tip = tip.or_else(|| tb.row_tips.get(r).cloned().flatten());
                if act.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let resp = match tip {
                    Some(t) => resp.on_hover_text(t),
                    None => resp,
                };
                if resp.clicked() {
                    actions.extend(act);
                }
            }
            // The header stays where it is.
            let head = view.with_max_y(view.top() + hdr_h);
            let p = ui.painter().with_clip_rect(head.intersect(ui.clip_rect()));
            border.rect_filled(frame.with_max_y(outer.top() + hdr_h), egui::CornerRadius { nw: R_MD as u8, ne: R_MD as u8, sw: 0, se: 0 }, hdr_bg);
            for (c, name) in tb.headers.iter().enumerate() {
                let cr = cell_at(c, head.top(), hdr_h);
                let sorted = sort.is_some_and(|s| s.0 == c);
                // Above its numbers.
                let (x, align) = match tb.rows[0].get(c) {
                    Some(cell) if cell.right || numbers[c] => (cr.right() - CELL_PAD - if sorted { 12.0 } else { 0.0 }, Align::Max),
                    Some(cell) if cell.centered => (cr.center().x, Align::Center),
                    _ => (cr.left() + CELL_PAD, Align::Min),
                };
                qt_text(ui, &p, x, cr, align, name, semi(px), tk.fg_dim);
                if let Some((_, up)) = sort.filter(|s| s.0 == c) {
                    chevron(&p, Pos2::new(cr.right() - 10.0, cr.center().y), 7.0, if up { 0.5 } else { 0.0 }, tk.fg_dim);
                }
                let resp = ui.interact(cr.intersect(head).intersect(ui.clip_rect()), ui.scope_id().with(("hdr", c)), Sense::click());
                let resp = match tb.header_tips.get(c).filter(|t| !t.is_empty()) {
                    Some(t) => resp.on_hover_text(t),
                    None => resp,
                };
                if tb.sortable && resp.clicked() {
                    sort_click = Some(c);
                }
            }
        })
    });
    border.rect_stroke(frame, R_MD, Stroke::new(1.0, tk.sep), egui::StrokeKind::Inside);
    if tb.rows.len() > cat::TABLE_ROW_CAP {
        ui.add_space(2.0);
        let num = |v: usize| btf_core::io::fmt_thousands(v as i64);
        qwrap(ui, &format!("Showing first {} of {} rows — use Export for the full list.", num(cat::TABLE_ROW_CAP), num(tb.rows.len())), reg(px), tk.fg_dim);
    }
    grip_resizer(ui, st, hkey, h + 2.0, tk);
    if let Some(c) = sort_click {
        let next = match sort {
            Some((sc, asc)) if sc == c => (c, !asc),
            _ => (c, true),
        };
        st.sort.insert(skey, next);
    }
}

/// Task × Core: the strip above the table. The buttons act on the cell the
/// user clicked last.
fn task_core_strip(ui: &mut Ui, tk: &Tokens, px: f32, sel: Option<&CoreCell>) -> Option<StatsAction> {
    use StatsAction as A;
    let name = sel.map(|c| if c.core.is_empty() { c.task.clone() } else { format!("{} @ {}", c.task, c.core) });
    let text = name.as_ref().map_or("Select a cell for investigation actions".into(), |n| format!("Selected: {n}"));
    const NAMES: [&str; 3] = ["Highlight Task", "Filter Timeline", "Show Migrations"];
    let hit = strip(ui, tk, px, &text, tk.fg_dim, &NAMES.map(|n| (n, sel.is_some(), "")), 6.0, (0.0, 0.0));
    let c = sel?;
    Some(match hit? {
        0 => A::ShowTask(c.mk.clone()),
        1 => A::FilterTimeline { mks: vec![c.mk.clone()], label: name? },
        _ => A::Multi(vec![A::ShowTask(c.mk.clone()), A::Section("migrations".into())]),
    })
}

/// `_populate_distrib`'s widgets: Metric / Task combos, Open histogram /
/// Query with AI…, the summary line, the scale and zoom of the histogram, and the histogram.
fn distrib_block(ui: &mut Ui, d: &mut DistribUi, m: &DistribModel, tk: &Tokens, actions: &mut Vec<StatsAction>) {
    if d.gen != m.gen {
        *d = DistribUi { gen: m.gen, ..Default::default() };
    }
    let px = crate::fonts::px(ui);
    let l = label_h(ui, px);
    let combo_h = control_h(px);
    let id = ui.scope_id().with("distrib");
    let w = ui.available_width();
    d.kind = d.kind.min(m.kinds.len().saturating_sub(1));
    let combo = |ui: &mut Ui, r: Rect, items: &[String], sel: usize, id: egui::Id| crate::notebook_dialog::qcombo_at(ui, tk, px, r, items, sel, id);
    // Metric and Task share the row.
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, combo_h), Sense::hover());
    let label = |ui: &Ui, x: f32, r: Rect, s: &str| {
        let lw = adv(ui, s, &reg(px)).ceil();
        text_at(ui, Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(lw, r.height())), s, reg(px), tk.fg);
        x + lw + 8.0
    };
    let labels_w = adv(ui, "Metric", &reg(px)).ceil() + adv(ui, "Task", &reg(px)).ceil() + 18.0;
    let first = ((w - labels_w) / 2.0).ceil().max(72.0);
    let x = label(ui, r.left(), r, "Metric");
    let kinds: Vec<String> = m.kinds.iter().map(|k| k.1.to_string()).collect();
    let cr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(first, combo_h));
    if let Some(i) = combo(ui, cr, &kinds, d.kind, id.with("metric")) {
        d.kind = i;
    }
    let x = label(ui, cr.right() + 6.0, r, "Task");
    let names: Vec<String> = if m.names.is_empty() { vec!["(no tasks)".into()] } else { m.names.iter().map(|n| n.0.clone()).collect() };
    let cr = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(r.right().max(x + 72.0), r.bottom()));
    if let Some(i) = combo(ui, cr, &names, d.task, id.with("task")) {
        d.task = i;
    }
    let mk = m.names.get(d.task).map(|n| n.1.clone()).unwrap_or_default();
    let kind = m.kinds.get(d.kind).map(|k| k.0).unwrap_or("exec");
    let empty: Vec<i64> = vec![];
    let samples = m.samples.get(d.kind).and_then(|s| s.get(&mk)).filter(|_| !mk.is_empty()).unwrap_or(&empty);
    let stats = btf_core::stats::triage::duration_stats(samples);
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, control_h(px)), Sense::hover());
    let half = ((w - 8.0) / 2.0).floor();
    if tool_btn(ui, tk, px, r.with_max_x(r.left() + half), "Open histogram", !mk.is_empty()).clicked() {
        // `distribution_explorer(...)["plot_kind"]`, else the metric.
        let plot_kind = if stats.is_some() && kind == "wakeup" { "block" } else { kind };
        actions.push(StatsAction::Plot { kind: plot_kind.into(), key: mk.clone() });
    }
    // `_sync_distrib_query_ai_btn`.
    let on = crate::ai_panel::ai_enabled();
    let tip = if !on {
        "Enable AI Assistant in Settings → AI"
    } else if mk.is_empty() {
        "Select a task to query this distribution"
    } else {
        "Open the AI Assistant and explain this distribution"
    };
    // `_query_distrib_explorer_ai(mk, kind)`.
    if tool_btn(ui, tk, px, r.with_min_x(r.right() - half), "Query with AI…", on && !mk.is_empty()).on_hover_text(tip).clicked() {
        actions.push(StatsAction::AskAi {
            template: "investigate".into(),
            extra: format!(
                "Explain this statistics distribution: metric={kind} task={mk} title=Distribution Explorer. \
                 Use query_raw_metric and search_timeline. Identify the tail, jitter, and the next Statistics page or timeline jump."
            ),
        });
    }
    let ts = m.ts.as_str();
    let mut spark = String::new();
    let summary = match &stats {
        _ if mk.is_empty() => "Select a task to see n / p50 / p99 / sparkline.".to_string(),
        None => "No samples for this metric × task in scope.".to_string(),
        Some(s) => {
            let f = |ns: i64| btf_core::stats::common::ft(ns as f64, ts);
            spark = btf_core::stats::triage::sparkline(samples, 16);
            let [min, p50, p99, max] = [s.min_ns, s.p50_ns, s.p99_ns, s.max_ns].map(f);
            format!("n={}  min={min}  p50={p50}  p99={p99}  max={max}  CV={:.1}%  ", s.n, s.cv * 100.0)
        }
    };
    ui.add_space(8.0);
    // A label of its own: the numbers can be copied. The font that has the
    // bars makes the lines higher.
    let more = if spark.is_empty() { 0.0 } else { (0.19 * px).round() };
    let format = egui::TextFormat { line_height: Some(l + more), ..egui::TextFormat::simple(reg(px), tk.fg_dim) };
    let text = egui::text::LayoutJob::single_section(format!("{summary}{spark}"), format);
    ui.add(egui::Label::new(text).wrap().selectable(true));
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, combo_h), Sense::hover());
    let x = label(ui, r.left(), r, "Scale");
    let scales = ["Auto", "Linear", "p5–p95", "Log duration"].map(String::from);
    let cr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(combo_w(ui, px, &scales), combo_h));
    if let Some(i) = combo(ui, cr, &scales, d.scale, id.with("scale")) {
        d.scale = i;
    }
    if d.zoomed != (d.kind, d.task, d.scale) {
        d.zoomed = (d.kind, d.task, d.scale);
        d.zoom = Default::default();
    }
    let key = (d.zoomed, d.zoom.view);
    if d.model.as_ref().map(|x| x.0) != Some(key) {
        let mut ys: Vec<f64> = samples.iter().map(|&v| v as f64).collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mode = ["auto", "linear", "percentile", "log"][d.scale.min(3)];
        d.model = Some((key, btf_core::plot::hist::build_model(&ys, ts, mode, true, true, d.zoom.view)));
        d.hover = None;
    }
    let hm = d.model.as_ref().and_then(|x| x.1.as_ref());
    // Below the scale where there is no room beside it.
    let mut at = Pos2::new(cr.right() + 8.0, r.top());
    if at.x + crate::plot_dialog::zoom_buttons_w(px) > r.right() {
        ui.add_space(6.0);
        at = ui.allocate_exact_size(Vec2::new(w, combo_h), Sense::hover()).0.min;
    }
    crate::plot_dialog::zoom_buttons(ui, tk, px, at, hm.map(|m| &m.zoom), &mut d.zoom, "distrib");
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 200.0), Sense::hover());
    crate::plot_dialog::hist_widget(ui, rect, id.with("hist"), samples.is_empty(), hm, tk.accent, tk.dark, ts, true, &mut d.hover, &mut d.zoom);
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn default() -> Vec<String> {
        StatsPanelState::default().order
    }

    #[test]
    fn a_dropped_section_takes_the_place_of_the_target() {
        let all = default();
        for (i, src) in all.iter().enumerate() {
            for (j, dst) in all.iter().enumerate() {
                let mut st = StatsPanelState::default();
                st.move_section(src, dst);
                assert_eq!(st.order.iter().position(|s| s == src), Some(j), "{src} onto {dst}");
                st.order.remove(j);
                assert_eq!(st.order, [&all[..i], &all[i + 1..]].concat());
            }
        }
    }

    #[test]
    fn loading_heals_only_the_order_of_an_old_version() {
        let all = default();
        let stale = [&all[..22], &all[24..], &all[22..24]].concat();
        assert_eq!(section_order_from_rc(&stale.join(","), ""), all);
        assert_eq!(section_order_from_rc(&stale.join(","), SECTION_ORDER_VERSION), stale);
        let far = [&all[7..8], &all[..7], &all[8..]].concat();
        assert_eq!(section_order_from_rc(&far.join(","), ""), far, "the user moved it");
        assert_eq!(section_order_from_rc("", ""), all);
        // A section that the file does not know yet.
        let older = [&all[..10], &all[11..]].concat();
        assert_eq!(section_order_from_rc(&older.join(","), SECTION_ORDER_VERSION), all);
        let mut moved = older.clone();
        moved.swap(0, 20);
        assert_eq!(section_order_from_rc(&moved.join(","), ""), [&moved[..], &all[10..11]].concat());
        assert_eq!(section_order_from_rc("tags, tags;gone,cores", "2")[..3], ["tags", "cores", "health"]);
    }
}

#[cfg(test)]
mod summary_tests {
    use super::with_one_unit;

    #[test]
    fn a_common_unit_shows_once() {
        assert_eq!(with_one_unit("1.5 µs", "3.0 µs"), "1.5 / 3.0 µs");
        assert_eq!(with_one_unit("950.0 ms", "1.2 s"), "950.0 ms / 1.2 s");
        assert_eq!(with_one_unit("0", "3"), "0 / 3");
    }
}
