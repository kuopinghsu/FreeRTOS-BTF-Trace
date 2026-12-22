//! Statistics page of the right panel — port of `stats._StatsPanel` chrome:
//! scope header, symptom guide, category pills + section find, summary lines,
//! collapsible / pinnable / reorderable sections and the compact stats tables.
//! Section bodies are produced by `stats_view::build_section` as `Block`s.

use crate::stats_catalog as cat;
use crate::theme::*;
use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, bld, btn_w, check_box_at, combo_w, label_h, line_edit_at, paint_wrapped, qbtn_at, qt_scroll, qwrap, reg, semi, text_at, wrap_galley};
use egui::{Align, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What a click inside the Statistics panel asks the main window to do.
#[derive(Clone, Debug, PartialEq)]
pub enum StatsAction {
    /// Scroll the timeline to this native-unit time.
    JumpNs(i64),
    /// Select / lock a task (merge key) in the timeline + Legend.
    SelectTask(String),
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
    /// Rounded badge (bg, fg, border) with tooltip.
    /// The tick mode, with the button for the tick distribution.
    Badge {
        text: String,
        bg: Color32,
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
    model: Option<(
        (usize, usize, usize),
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
    /// Footer "Anonymize": redact the exported HTML report.
    pub export_anonymize: bool,
    pub sort: HashMap<String, (usize, bool)>,
    /// No trace was shown since the last time none was open.
    needs_defaults: bool,
    cache_key: (u64, Option<i64>, Option<i64>),
    cache_thresholds: crate::settings::Thresholds,
    cache: HashMap<String, Arc<Vec<Block>>>,
    /// The columns of the tables shown, at a font size.
    widths: HashMap<String, (f32, Vec<f32>)>,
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
    (if matches!(id, "cores" | "tasks") { 18.0 } else { 80.0 }, 480.0)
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
    }

    /// What is in section `sid`.
    fn blocks(&mut self, sid: &str, cx: &btf_core::stats::StatsCtx, dark: bool) -> Arc<Vec<Block>> {
        if !self.cache.contains_key(sid) {
            self.cache.insert(sid.to_string(), Arc::new(crate::stats_view::build_section(sid, cx, dark)));
        }
        self.cache[sid].clone()
    }

    fn height(&self, key: &str) -> f32 {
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
        let order = rc.get("stats", "section_order");
        let mut o: Vec<String> = order
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| cat::SECTIONS.contains(&x.as_str()))
            .collect();
        for sid in cat::SECTIONS {
            if !o.iter().any(|x| x == sid) {
                o.push(sid.to_string());
            }
        }
        s.order = o;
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
                // Old sessions kept the height of Core Utilization without its gauge.
                let h = if *id == "cores" && (h as f32) < cat::LB_GAUGE_H { cat::default_height(id) } else { h as f32 };
                let (lo, hi) = height_bounds(id);
                s.heights.insert(id.to_string(), h.clamp(lo, hi));
            }
        }
        s
    }

    pub fn save(&self, rc: &mut crate::settings::Rc) {
        rc.set("stats", "pinned_sections", self.pins.join(","));
        rc.set("stats", "section_order", self.order.join(","));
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

    /// `move_stats_section`: puts `src` before `dst`.
    fn move_section(&mut self, src: &str, dst: &str) {
        let has = |s: &str| self.order.iter().any(|o| o == s);
        if src != dst && has(src) && has(dst) {
            self.order.retain(|s| s != src);
            let at = self.order.iter().position(|s| s == dst).expect("still there");
            self.order.insert(at, src.to_string());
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
    let c = if dark { [0xFFCC80, 0xFFB74D, 0x3A2E15, 0x4A3820] } else { [0xBF360C, 0xE65100, 0xFFF4E5, 0xFFE8CC] };
    let [fg, line, bg, hover] = c.map(hex);
    let r = Rect::from_min_size(at, Vec2::new(adv(ui, NAME, &semi(px)).ceil() + 38.0, h));
    let resp = ui.interact(r, ui.scope_id().with("tick_dist"), Sense::click());
    crate::demo_host::mark(ui.ctx(), "stats:tick_dist", r);
    ui.painter().rect(r.shrink(0.5), 4.0, if resp.hovered() { hover } else { bg }, Stroke::new(1.0, line), egui::StrokeKind::Middle);
    let icon = Rect::from_min_size(Pos2::new(r.left() + 8.0, r.center().y - 7.0), Vec2::splat(14.0));
    crate::icons::ic("tick_dist", crate::icons_gen::IC_TICK_DIST, line, 14.0).paint_at(ui, icon);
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
    if dark {
        hex(0x3C3C3C)
    } else {
        hex(0xDDDDDD)
    }
}

/// Behind the rows, and behind the header.
fn table_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (hex(0x121212), hex(0x2D2D2D))
    } else {
        (hex(0xFFFFFF), hex(0xE0E0E0))
    }
}

/// `pt` points in pixels, as Qt draws them here.
fn pt(v: f32) -> f32 {
    if cfg!(target_os = "macos") {
        v
    } else {
        v * 96.0 / 72.0
    }
}

const GREY: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);

/// The blue of links, and of what the pointer is over.
fn link_color(dark: bool) -> Color32 {
    if dark {
        hex(0x5B9BD5)
    } else {
        hex(0x2A6FB2)
    }
}

/// The frame of the pills, cards and the list of found sections.
fn line_color(dark: bool) -> Color32 {
    if dark {
        hex(0x3A4658)
    } else {
        hex(0xC0C0C0)
    }
}

/// One line of text on the baseline Qt would use, cut with "…" at `w`.
fn line_at(ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32) {
    let cut = crate::timeline::elide(ui.painter(), s, f.clone(), c, r.width());
    let shown = cut.rows.first().map(|r| r.row.text()).unwrap_or_default();
    text_at(ui, r, &shown, f, c);
}

/// The Statistics page. Returns actions for the main window.
pub fn show(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    inp: Option<StatsInput>,
    limit_to_cursors: &mut bool,
    tk: &Tokens,
) -> Vec<StatsAction> {
    let mut actions = vec![];
    let dark = tk.dark;
    let px = crate::fonts::px(ui);
    let l = label_h(ui, px);
    let page = ui.max_rect();
    let (x0, x1) = (page.left() + 8.0, (page.right() - 8.0).max(page.left() + 48.0));
    let mut y = page.top() + 6.0;
    // ---- scope row --------------------------------------------------------
    let two = inp.as_ref().map(|i| i.has_two_cursors).unwrap_or(false);
    let guide_h = l + if px > 13.0 { 7.0 } else { 6.0 };
    let row_h = guide_h.max(26.0);
    let cy = y + (row_h / 2.0).floor();
    let limit = "Limit to C1–Cn";
    let check = Rect::from_min_size(Pos2::new(x0, cy - 9.0), Vec2::new(24.0 + adv(ui, limit, &reg(px)).ceil(), 18.0));
    let resp = ui.interact(check, ui.scope_id().with("stats_limit"), if two { Sense::click() } else { Sense::hover() });
    check_box_at(ui, tk, check.min, *limit_to_cursors);
    text_at(ui, check.with_min_x(x0 + 24.0), limit, reg(px), tk.fg);
    if resp.on_hover_text("Limit statistics to the time window from C1 through the last cursor").clicked() {
        *limit_to_cursors = !*limit_to_cursors;
    }
    let guide = if st.guide_open { "Where should I start?  ▴" } else { "Where should I start?  ▾" };
    // Shorter than its text when there is no room before the three buttons.
    let room = x1 - 90.0 - 6.0 - (check.right() + 6.0);
    let gw = (adv(ui, guide, &reg(px)).ceil() + 18.0).min(room.max(24.0));
    let gr = Rect::from_min_size(Pos2::new(check.right() + 6.0, y + ((row_h - guide_h) / 2.0).floor()), Vec2::new(gw, guide_h));
    let resp = ui.interact(gr, ui.scope_id().with("stats_guide"), Sense::click());
    let edge = if resp.hovered() { link_color(dark) } else { line_color(dark) };
    ui.painter().rect(gr.shrink(0.5), 3.5, tk.mid, Stroke::new(1.0, edge), egui::StrokeKind::Middle);
    qt_text(ui, &ui.painter().with_clip_rect(gr.shrink(1.0).intersect(ui.clip_rect())), gr.center().x, gr, Align::Center, guide, reg(px), link_color(dark));
    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Open a symptom shortcut to the first Statistics section").clicked() {
        st.guide_open = !st.guide_open;
    }
    let default_order = st.order.iter().map(|s| s.as_str()).eq(cat::SECTIONS.iter().copied());
    let tint = if dark { hex(0x9E9E9E) } else { hex(0x666666) };
    let at = |i: f32| Rect::from_min_size(Pos2::new(x1 - 26.0 - 32.0 * i, y), Vec2::splat(26.0));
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
    let faded = if dark { hex(0x555555) } else { hex(0xB0B0B0) }.gamma_multiply(0.5);
    let c = if default_order { faded } else { tint };
    if icon_btn(ui, tk, at(0.0), "st_reset", crate::icons_gen::IC_SECTIONS_RESET_ORDER, c, !default_order, "Reset statistics section order to default") {
        st.order = cat::SECTIONS.iter().map(|s| s.to_string()).collect();
    }
    y += row_h + 4.0;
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
    if st.guide_open {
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
    let filter = inp.filter_label.as_ref().map(|f| (format!("Filtered: {f}"), hex(0x5B9BD5)));
    for (s, c) in std::iter::once((scope_text, GREY)).chain(filter) {
        let g = wrap_galley(ui, &s, reg(px), c, x1 - x0, 0.0);
        let h = g.size().y.max(l).round();
        paint_wrapped(ui, Pos2::new(x0, y), g, px, c);
        y += h + 4.0;
    }
    y = categories(ui, st, tk, px, l, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, page.bottom())));
    // ---- scrolling body ---------------------------------------------------
    let mut cx = btf_core::stats::StatsCtx::new(t, inp.scope, inp.n_cursors);
    cx.cpu_budget_pct = inp.thresholds.cpu_budget_pct;
    cx.task_deadlines_ns = inp.thresholds.task_deadlines_ns.clone();
    let view = Rect::from_min_max(Pos2::new(page.left(), (y + 6.0).min(page.bottom())), page.max);
    let mut area = egui::ScrollArea::vertical().id_salt("stats_scroll").auto_shrink([false, false]);
    if std::mem::take(&mut st.scroll_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(view));
    qt_scroll(&mut body, |ui, look| {
        area.show(ui, |ui| {
            ui.set_style(look);
            egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 0 }).show(ui, |ui| {
                sections(ui, st, &cx, &inp, tk, view.height(), &mut actions);
            });
        })
    });
    actions
}

/// The cards of "Where should I start?"; returns where the next row starts.
fn symptom_guide(ui: &mut Ui, st: &mut StatsPanelState, t: &btf_core::BtfTrace, tk: &Tokens, px: f32, l: f32, area: Rect) -> f32 {
    let dark = tk.dark;
    let has_sti = !t.sti_events.is_empty();
    let single = t.core_names.len() <= 1;
    let card = Vec2::new((area.width() - 8.0) / 2.0, 2.0 * l + 18.0);
    let rows = cat::SYMPTOM_CARDS.len().div_ceil(2) as f32;
    let panel = Rect::from_min_size(area.min, Vec2::new(area.width(), 4.0 + rows * (card.y + 8.0) - 8.0 + 6.0));
    ui.painter().rect_filled(panel, 0.0, if dark { hex(0x1A1A1A) } else { hex(0xF0F0F0) });
    ui.painter().rect_filled(panel.with_min_y(panel.bottom() - 1.0), 0.0, line_color(dark));
    for (i, c) in cat::SYMPTOM_CARDS.iter().enumerate() {
        let off = (c.requires_sti && !has_sti) || (c.id == "migration" && single);
        let tip = if c.requires_sti && !has_sti {
            "STI instrumentation unavailable".to_string()
        } else if off {
            "Single-core trace".to_string()
        } else {
            c.path.join(" → ")
        };
        let at = panel.min + Vec2::new((i % 2) as f32 * (card.x + 8.0), 4.0 + (i / 2) as f32 * (card.y + 8.0));
        let r = Rect::from_min_size(at, card);
        let resp = ui.interact(r, ui.scope_id().with(("stats_card", i)), if off { Sense::hover() } else { Sense::click() });
        let edge = if resp.hovered() && !off { hex(0x5B9BD5) } else { line_color(dark) };
        ui.painter().rect(r.shrink(0.5), 5.5, tk.mid, Stroke::new(1.0, edge), egui::StrokeKind::Middle);
        let fg = if off { tk.tb_disabled } else { tk.fg };
        let inner = r.shrink(9.0);
        let clip = ui.painter().with_clip_rect(inner.intersect(ui.clip_rect()));
        for (n, line) in [c.title.to_string(), c.path[..c.path.len().min(2)].join(" → ")].into_iter().enumerate() {
            let row = Rect::from_min_size(inner.min + Vec2::new(0.0, n as f32 * l), Vec2::new(inner.width(), l));
            qt_text(ui, &clip, row.left(), row, Align::Min, &line, reg(px), fg);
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
    const GAP: f32 = 5.0;
    let dark = tk.dark;
    let f = semi(px);
    let (x0, x1) = (area.left(), area.right());
    let (mut x, mut y) = (x0, area.top());
    let pill_h = l + 13.0;
    let space = adv(ui, " ", &f);
    for c in cat::CATEGORIES {
        let n = cat::SECTIONS.iter().filter(|s| cat::category(s) == *c).count();
        let name = cat::category_label(c);
        let text = format!("{name}  {n}");
        let w = (adv(ui, &text, &f) + 2.0 * space).ceil() + 21.0;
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
            (Color32::TRANSPARENT, if dark { hex(0x9AA0A6) } else { hex(0x5F6368) }, line_color(dark))
        };
        ui.painter().rect(r.shrink(0.5), 8.5, bg, Stroke::new(1.0, edge), egui::StrokeKind::Middle);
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
    let edit_h = px + 15.0;
    let mut line_h = pill_h;
    if x > x0 && x + 40.0 + beside > x1 {
        (x, y) = (x0, y + pill_h + GAP);
        line_h = edit_h.max(if all_w > 0.0 { l + 11.0 } else { 0.0 });
    }
    let edit = Rect::from_min_max(Pos2::new(x, y + ((line_h - edit_h) / 2.0).floor()), Pos2::new((x1 - beside).max(x + 40.0), y + ((line_h - edit_h) / 2.0).floor() + edit_h));
    find_field(ui, st, tk, px, l, edit);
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
fn find_field(ui: &mut Ui, st: &mut StatsPanelState, tk: &Tokens, px: f32, l: f32, r: Rect) {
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
        let c = Pos2::new(r.right() - 15.0, r.center().y);
        let hit = ui.interact(Rect::from_center_size(c, Vec2::new(22.0, 18.0)), id.with("clear"), Sense::click());
        let p = ui.painter();
        p.rect_filled(Rect::from_center_size(c, Vec2::new(20.0, 18.0)), 0.0, tk.input_bg);
        crate::panels::clear_mark(p, c);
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
    let row = l + 10.0;
    let size = Vec2::new(r.width().max(200.0), (row * hits.len().min(12) as f32 + 4.0).min(280.0));
    let (bg, fg, sel) = if tk.dark { (hex(0x252526), hex(0xDDDDDD), hex(0x2A4A6A)) } else { (Color32::WHITE, hex(0x222222), hex(0xD0E4F7)) };
    let mut picked = None;
    let screen = ui.ctx().content_rect();
    let at = Pos2::new(r.left().min(screen.right() - size.x), r.bottom() - 1.0);
    let list = egui::Area::new(id.with("list")).order(egui::Order::Foreground).fixed_pos(at).constrain(false).show(ui.ctx(), |ui| {
        let (all, _) = ui.allocate_exact_size(size, Sense::click());
        ui.painter().rect(all.shrink(0.5), 0.0, bg, Stroke::new(1.0, line_color(tk.dark)), egui::StrokeKind::Middle);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(all.shrink(1.0)));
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
                        ui.painter().rect_filled(ir, 0.0, sel);
                    }
                    text_at(ui, ir.with_min_x(ir.left() + 8.0), title, reg(px), fg);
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
    summary(ui, cx);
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
    let (accent, fill) = if dark {
        (hex(0x7EC8E3), Color32::from_rgba_unmultiplied(126, 200, 227, 40))
    } else {
        (hex(0x2A6FB2), Color32::from_rgba_unmultiplied(42, 111, 178, 35))
    };
    let r = r.shrink(0.5);
    let edge = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    let mut shapes = vec![egui::Shape::rect_filled(r, 4.0, fill)];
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

/// A 26 px button with a 14 px icon.
#[allow(clippy::too_many_arguments)]
fn icon_btn(ui: &mut Ui, tk: &Tokens, r: Rect, name: &'static str, data: &'static str, color: Color32, enabled: bool, tip: &str) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(name), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 3.0, tk.tb_pressed);
    } else if enabled && resp.hovered() {
        ui.painter().rect_filled(r, 3.0, tk.tb_hover);
    }
    crate::icons::ic(name, data, color, 14.0).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(14.0)));
    enabled & resp.on_hover_text(tip).clicked()
}

fn summary(ui: &mut Ui, cx: &btf_core::stats::StatsCtx) {
    let sc = btf_core::stats::summary_counts(cx);
    let num = |v: usize| btf_core::io::fmt_thousands(v as i64);
    let px = crate::fonts::px(ui);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        qwrap(ui, &format!("Span: {} | Tasks: {}", sc.span_str, num(sc.task_count)), reg(px), GREY);
        qwrap(ui, &format!("Segments: {} | STI events: {}", num(sc.seg_count), num(sc.sti_count)), reg(px), GREY);
        let (ctx, gaps) = btf_core::parser::scheduling_stats(cx.t, cx.lo, cx.hi);
        if ctx == 0 {
            return;
        }
        sep_line(ui, ui.visuals().dark_mode);
        let mut parts = vec![format!("Context switches: {}", btf_core::io::fmt_thousands(ctx))];
        if let Some(max) = gaps.iter().max() {
            let avg = btf_core::stats::common::py_round(btf_core::stats::common::int_mean(&gaps));
            parts.push(format!("Core gap avg: {}", btf_core::timefmt::format_time(avg as f64, cx.ts(), 3)));
            parts.push(format!("max: {}", btf_core::timefmt::format_time(*max as f64, cx.ts(), 3)));
        }
        qwrap(ui, &parts.join(" | "), reg(px), GREY);
    });
}

fn sep_line(ui: &mut Ui, dark: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, sep_color(dark));
}

/// A rounded tag in a section's header, its right edge at `right`.
fn tag(ui: &Ui, right: f32, row: Rect, s: &str, [bg, fg, edge]: [u32; 3]) -> Rect {
    let f = bld(pt(7.0));
    let g = crate::compare_dialog::qt_layout_f(ui, s, f, hex(fg), f32::INFINITY, 0.4);
    let r = Rect::from_min_size(Pos2::new(right, row.center().y - 10.0), Vec2::ZERO);
    let r = Rect::from_min_size(r.min - Vec2::new(g.size().x.ceil() + 14.0, 0.0), Vec2::new(g.size().x.ceil() + 14.0, 20.0));
    ui.painter().rect(r.shrink(0.5), 8.5, hex(bg), Stroke::new(1.0, hex(edge)), egui::StrokeKind::Middle);
    ui.painter().galley(Pos2::new(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, hex(fg));
    r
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
    let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (l + 4.0).max(22.0) + 4.0), Sense::click_and_drag());
    if st.scroll_to.as_deref() == Some(sid) {
        st.scroll_rect = Some(row.translate(Vec2::new(0.0, -8.0)));
    }
    if sid == "health" {
        crate::demo_host::mark(ui.ctx(), "stats:health", row);
    }
    let p = ui.painter().clone();
    let hovered = resp.hovered();
    // "⠿", painted: not every system font has it.
    let grip = Rect::from_min_size(row.min + Vec2::new(2.0, 0.0), Vec2::new(14.0, row.height()));
    for gx in [-1.25f32, 1.25] {
        for gy in [-2.6f32, 0.0, 2.6] {
            p.circle_filled(grip.center() + Vec2::new(gx * px / 11.0 - 1.5, gy * px / 11.0 - 0.7), 0.8 * px / 11.0, GREY);
        }
    }
    let c = Pos2::new(row.left() + 25.0, row.center().y);
    let arrow = [Vec2::new(-1.875, -3.125), Vec2::new(1.875, 0.0), Vec2::new(-1.875, 3.125)];
    let pts = arrow.map(|v| c + if collapsed { v } else { Vec2::new(v.y, v.x) });
    p.add(egui::Shape::line(pts.to_vec(), Stroke::new(0.94, if dark { hex(0x9E9E9E) } else { hex(0x666666) })));
    // From the right: the pin, the help, the category and the chips.
    let mut x = row.right() - 2.0;
    let pin_r = Rect::from_center_size(Pos2::new(x - 7.0, row.center().y), Vec2::new(14.0, 22.0));
    x -= 16.0;
    if pinned || hovered {
        let fg = tk.fg;
        if ui.rect_contains_pointer(pin_r) {
            p.rect_filled(pin_r.shrink(1.0), 3.0, Color32::from_rgba_unmultiplied(128, 128, 128, 70));
        }
        let (name, data) = if pinned { ("pin_f", crate::icons_gen::IC_PIN_FILLED) } else { ("pin", crate::icons_gen::IC_PIN) };
        crate::icons::ic(name, data, fg, 14.0).paint_at(ui, Rect::from_center_size(pin_r.center(), Vec2::splat(14.0)));
    }
    let help = cat::help(sid);
    let mut help_r = Rect::NOTHING;
    if !help.is_empty() {
        let w = adv(ui, "ⓘ", &reg(px)).ceil() + 8.0;
        help_r = Rect::from_min_max(Pos2::new(x - w, row.top()), Pos2::new(x, row.bottom()));
        let c = if ui.rect_contains_pointer(help_r) { link_color(dark) } else { GREY };
        qt_text(ui, &p, help_r.center().x, help_r, Align::Center, "ⓘ", reg(px), c);
        x -= w + 2.0;
    }
    let catg = cat::category(sid);
    let (bg, fg, bd) = cat::badge_colors(catg, dark);
    let badge = tag(ui, x, row, catg, [bg, fg, bd]);
    x = badge.left() - 2.0;
    if inp.filter_label.is_some() {
        let c = if dark { [0x3A3420, 0xE0C070, 0x8A7040] } else { [0xF9E79F, 0x7D6608, 0xD4AC0D] };
        x = tag(ui, x, row, "Filtered", c).left() - 2.0;
    }
    if inp.scope.is_some() {
        let c = if dark { [0x283A47, 0x9EC5E8, 0x3A6A8A] } else { [0xD6EAF8, 0x1A5276, 0x85C1E9] };
        x = tag(ui, x, row, &format!("C1–C{}", inp.n_cursors), c).left() - 2.0;
    }
    let title_r = Rect::from_min_max(Pos2::new(row.left() + 34.0, row.top()), Pos2::new(x.max(row.left() + 44.0), row.bottom()));
    let tcol = if hovered && ui.rect_contains_pointer(title_r) { link_color(dark) } else { tk.fg };
    // A QLabel with a style has an indent of half an "x".
    let indent = (adv(ui, "x", &reg(px)).round() / 2.0).floor();
    line_at(ui, title_r.with_min_x(title_r.left() + 2.0 + indent), &crate::stats_view::section_title(sid, cx), semi(px), tcol);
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
        let mut tables = 0;
        for (bi, b) in blocks.iter().enumerate() {
            if bi > 0 {
                ui.add_space(gap_between(sid, &blocks[bi - 1], b));
            }
            let nth = tables;
            tables += matches!(b, Block::Table(_)) as usize;
            block(ui, st, sid, (bi, nth), b, cx, tk, actions);
        }
    });
}

/// The room between two parts of a section.
fn gap_between(sid: &str, above: &Block, below: &Block) -> f32 {
    match (above, below) {
        _ if matches!(sid, "priority" | "sync") => 6.0,
        (Block::TaskCore, _) => 4.0,
        (Block::Table(_), Block::Note(s)) if s.starts_with("Small samples") => 4.0,
        _ => 2.0,
    }
}

/// The room between a table and the grip below it.
fn grip_gap(sid: &str, nth: usize) -> f32 {
    match sid {
        "priority" | "sync" => 6.0,
        "core_time" | "core_pairs" | "affinity" | "concurrency" | "queue" | "core_breakdown" | "switch_overhead" | "lifecycle" => 2.0,
        "preempt_matrix" if nth == 1 => 2.0,
        _ => 4.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn block(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    sid: &str,
    (bi, nth): (usize, usize),
    b: &Block,
    cx: &btf_core::stats::StatsCtx,
    tk: &Tokens,
    actions: &mut Vec<StatsAction>,
) {
    let dark = tk.dark;
    let px = crate::fonts::px(ui);
    match b {
        Block::Note(s) => {
            qwrap(ui, s, reg(px), GREY);
        }
        Block::Link(before, link, after, action) => {
            if link_line(ui, px, before, link, after) {
                actions.push(action.clone());
            }
        }
        Block::Colored(s, c) => {
            qwrap(ui, s, reg(px), *c);
        }
        Block::Label(s) => {
            qwrap(ui, s, bld(px), tk.fg);
        }
        Block::Distrib(m) => distrib_block(ui, &mut st.distrib, m, tk, actions),
        Block::Strip { text, color, buttons } => {
            let names: Vec<(&str, bool, &str)> = buttons.iter().map(|b| (b.0.as_str(), true, b.1.as_str())).collect();
            if let Some(i) = strip(ui, tk, px, text, *color, &names, 8.0, (2.0, 4.0)) {
                actions.push(buttons[i].2.clone());
            }
        }
        Block::TaskCore => actions.extend(task_core_strip(ui, tk, px, st.core_cell.as_ref())),
        Block::CorePairs(pairs) => {
            const NAMES: [&str; 3] = ["Show Events", "Filter Timeline", "Open Statistics"];
            let sel = st.pair_sel.as_ref().and_then(|s| pairs.iter().find(|p| (&p.0, &p.1) == (&s.0, &s.1)));
            let text = sel.map_or("Select a core pair for investigation actions", |p| p.2.as_str());
            let hit = strip(ui, tk, px, text, GREY, &NAMES.map(|n| (n, sel.is_some(), "")), 6.0, (0.0, 2.0));
            if let (Some(i), Some(p)) = (hit, sel) {
                actions.extend(crate::stats_view::pair_action(cx, &p.0, &p.1, i));
            }
        }
        Block::Button { label, action, tip } => {
            let size = Vec2::new(adv(ui, label, &reg(px)).ceil() + 18.0, label_h(ui, px) + 10.0);
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let resp = tool_btn(ui, tk, px, r, label, action.is_some()).on_hover_text(tip.as_str());
            if let (true, Some(a)) = (resp.clicked(), action) {
                actions.push(a.clone());
            }
        }
        Block::Badge { text, bg, fg, tip, tick_dist } => {
            let h = label_h(ui, px) + 8.0;
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let w = adv(ui, text, &bld(px)).ceil() + 10.0;
            let r = Rect::from_min_size(row.min, Vec2::new(w, h));
            ui.painter().rect(r.shrink(0.5), 2.5, *bg, Stroke::new(1.0, *fg), egui::StrokeKind::Middle);
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, text, bld(px), *fg);
            ui.interact(r, ui.scope_id().with("tick_mode"), Sense::hover()).on_hover_text(tip);
            if *tick_dist && tick_dist_button(ui, px, dark, Pos2::new(r.right() + 6.0, r.top()), h) {
                actions.push(StatsAction::Plot { kind: "tick".into(), key: "__tick_dist__".into() });
            }
        }
        Block::Util { rows, height_key, gauge, chunk, pct_color } => {
            let h = st.height(height_key);
            let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let label_w = st.util_label_width(ui, cx, dark, px);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(outer).id_salt((sid, bi, "util")));
            qt_scroll(&mut child, |ui, look| {
                egui::ScrollArea::vertical().max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_style(look);
                    ui.spacing_mut().item_spacing.y = cat::UTIL_ROW_GAP;
                    if let Some(g) = gauge {
                        gauge_widget(ui, g, tk);
                    }
                    for r in rows {
                        if let Some(a) = util_row(ui, tk, px, label_w, r, *chunk, *pct_color) {
                            actions.push(a);
                        }
                    }
                })
            });
            ui.add_space(2.0);
            grip_resizer(ui, st, height_key, h, dark);
        }
        Block::Table(tb) => table(ui, st, sid, (bi, nth), tb, tk, actions),
    }
}

/// One bar of Core Utilization or Top Tasks.
fn util_row(ui: &mut Ui, tk: &Tokens, px: f32, label_w: f32, u: &UtilRow, chunk: Color32, pct_color: Color32) -> Option<StatsAction> {
    let w = ui.available_width();
    let sense = if u.action.is_some() { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, cat::UTIL_ROW_H), sense);
    let label_w = label_w.min(w - cat::UTIL_PCT_W - 12.0 - cat::UTIL_BAR_MIN_W).max(cat::UTIL_LABEL_MIN_W);
    if resp.hovered() {
        ui.painter().rect_filled(Rect::from_min_size(r.min, r.size() - Vec2::splat(1.0)), 2.0, if tk.dark { hex(0x3A3A50) } else { hex(0xE0E0EC) });
    }
    line_at(ui, Rect::from_min_size(r.min, Vec2::new(label_w - 2.0, r.height())), &u.label, reg(px), if tk.dark { hex(0xD4D4D4) } else { hex(0x1E1E1E) });
    let bar = Rect::from_min_max(Pos2::new(r.left() + label_w + 6.0, r.top() + 3.0), Pos2::new(r.right() - cat::UTIL_PCT_W - 6.0, r.top() + 3.0 + cat::UTIL_BAR_H));
    ui.painter().rect(bar.shrink(0.5), 2.5, tk.win_base, Stroke::new(1.0, GREY), egui::StrokeKind::Middle);
    let full = bar.shrink(1.0);
    let part = (u.pct.clamp(0.0, 100.0) * 10.0).round_ties_even() as f32 / 1000.0;
    let done = full.with_max_x(full.left() + (full.width() * part).round());
    if done.width() > 0.0 {
        ui.painter().rect_filled(done, 3.0f32.min(done.width() / 2.0), chunk);
    }
    text_at(ui, r.with_min_x(r.right() - cat::UTIL_PCT_W), &format!("{:.1}%", u.pct), reg(px), pct_color);
    let action = u.action.as_ref()?;
    let tip = format!("Click to highlight ‘{}’ in the timeline", u.label.trim());
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip).clicked().then(|| action.clone())
}

/// A muted sentence with a link in it. True when the link is clicked.
fn link_line(ui: &mut Ui, px: f32, before: &str, link: &str, after: &str) -> bool {
    let w = ui.available_width();
    let mut job = egui::text::LayoutJob::default();
    for (s, c) in [(before, GREY), (link, hex(0x5B9BD5)), (after, GREY)] {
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
    paint_wrapped(ui, r.min, g, px, GREY);
    let mut clicked = false;
    for (i, h) in hit.into_iter().enumerate() {
        clicked |= ui.interact(h, ui.scope_id().with(("stats_link", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    clicked
}

/// A small button of a section (`_stats_tool_button_style`).
fn tool_btn(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, s: &str, enabled: bool) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("stats_tool", s)), if enabled { Sense::click() } else { Sense::hover() });
    let (fg, edge) = if tk.dark { (hex(0xD4D4D4), hex(0x3C3C3C)) } else { (hex(0x1E1E1E), hex(0xC8C8C8)) };
    let fill = match (enabled && resp.hovered(), tk.dark) {
        (false, _) => Color32::TRANSPARENT,
        (_, true) => Color32::from_rgba_unmultiplied(255, 255, 255, 20),
        (_, false) => Color32::from_rgba_unmultiplied(0, 0, 0, 15),
    };
    ui.painter().rect(r.shrink(0.5), 3.5, fill, Stroke::new(1.0, edge), egui::StrokeKind::Middle);
    qt_text(ui, ui.painter(), r.center().x, r, Align::Center, s, reg(px), if enabled { fg } else { hex(0x858585) });
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A sentence with buttons `(text, enabled, tip)` to its right; the sentence
/// takes what the buttons leave. Returns the button pressed.
#[allow(clippy::too_many_arguments)]
fn strip(ui: &mut Ui, tk: &Tokens, px: f32, text: &str, color: Color32, btns: &[(&str, bool, &str)], gap: f32, (top, bottom): (f32, f32)) -> Option<usize> {
    let w = ui.available_width();
    let l = label_h(ui, px);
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
    let bh = l + 14.0;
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

/// `_LoadBalanceGaugeWidget` — Load Balance Score + σ gauges in one card.
fn gauge_widget(ui: &mut Ui, g: &LbMetrics, tk: &Tokens) {
    const SIGMA_SCALE: f64 = 60.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), cat::LB_GAUGE_H), Sense::hover());
    resp.on_hover_text("Load Balance Score = 100% × (1 − Gini); σ = population stddev of core util %. Score red when < 70%. σ amber when > 30%.");
    let score = g.score.clamp(0.0, 100.0);
    let zone = |red: bool, amber: bool| if red { "red" } else if amber { "amber" } else { "ok" };
    let all = zone(score < 70.0, g.stddev > 30.0);
    let bg = tk.win_bg;
    let muted = tk.fg.gamma_multiply(150.0 / 255.0);
    let mut border = hex(0x151515);
    let mut card = bg;
    if all == "red" {
        border = hex(0xE57373);
        let mix = |c: u8, t: f32| (c as f32 * 0.94 + t * 0.06).min(255.0) as u8;
        card = Color32::from_rgb(mix(bg.r(), 198.0), mix(bg.g(), 40.0), mix(bg.b(), 40.0));
    } else if all == "amber" {
        border = hex(0xE0A020);
    }
    ui.painter().rect(rect.shrink(0.5), 8.0, card, Stroke::new(1.0, border), egui::StrokeKind::Middle);
    let footer_h = if all == "red" { 34.0 } else { 18.0 };
    let body = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(rect.width() - 12.0, rect.height() - footer_h - 10.0));
    let half = Vec2::new((body.width() - 8.0) / 2.0, body.height());
    let look = GaugeLook { border, card, fg: tk.fg, muted };
    one_gauge(
        ui,
        &look,
        Rect::from_min_size(body.min, half),
        score / 100.0,
        zone(score < 70.0, false),
        ["Load Balance Score", &format!("{score:.0}%"), "100 = evenly distributed · 0 = highly uneven"],
    );
    one_gauge(
        ui,
        &look,
        Rect::from_min_size(Pos2::new(body.left() + half.x + 8.0, body.top()), half),
        g.stddev / SIGMA_SCALE,
        zone(g.stddev > 50.0, g.stddev > 30.0),
        ["Std Deviation (σ)", &format!("{:.1}%", g.stddev), &format!("0–{SIGMA_SCALE:.0}% · warn > 30%")],
    );
    let mut y = rect.bottom() - footer_h;
    if all == "red" {
        let alert = Rect::from_min_size(Pos2::new(rect.left() + 8.0, y), Vec2::new(rect.width() - 16.0, 14.0));
        ui.painter().rect(alert, 5.0, hex(0xFDECEA), Stroke::new(1.0, hex(0xE57373)), egui::StrokeKind::Middle);
        qt_text(ui, ui.painter(), alert.center().x, alert, Align::Center, "Red zone: score < 70% — load is unbalanced", bld(pt(8.0)), hex(0xC62828));
        y += 16.0;
    }
    let foot = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), 14.0));
    qt_text(ui, ui.painter(), foot.center().x, foot, Align::Center, &format!("G={:.3} · Score = 100 × (1 − Gini)", g.gini), FontId::monospace(pt(8.0)), muted);
}

struct GaugeLook {
    border: Color32,
    card: Color32,
    fg: Color32,
    muted: Color32,
}

/// Half a dial: `frac` of it is filled. `texts` = title, value and caption.
fn one_gauge(ui: &Ui, look: &GaugeLook, r: Rect, frac: f64, zone: &str, texts: [&str; 3]) {
    let p = ui.painter();
    let line = |x: f32, y: f32, w: f32, h: f32, align: Align, s: &str, f: FontId, c: Color32| {
        let b = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        qt_text(ui, p, if align == Align::Center { b.center().x } else { b.left() }, b, align, s, f, c);
    };
    line(r.left() + 4.0, r.top(), r.width() - 8.0, 16.0, Align::Min, texts[0], bld(pt(8.0)), look.fg);
    let chip = match zone {
        "red" => Some((74.0, "Unbalanced", 0xE57373, 0xFDECEA, 0xC62828)),
        "amber" => Some((58.0, "σ > 30%", 0xE0A020, 0xFFF6E5, 0xC47F00)),
        _ => None,
    };
    if let Some((w, s, edge, fill, fg)) = chip {
        let c = Rect::from_min_size(Pos2::new(r.right() - w - 4.0, r.top() + 1.0), Vec2::new(w, 16.0));
        p.rect(c, 8.0, hex(fill), Stroke::new(1.0, hex(edge)), egui::StrokeKind::Middle);
        line(c.left(), c.top(), w, 16.0, Align::Center, s, bld(pt(8.0)), hex(fg));
    }
    let hub = Pos2::new(r.center().x, r.bottom() - 22.0);
    let rad = (r.width() * 0.38).min((r.height() - 48.0).max(28.0));
    let on_arc = |f: f32, len: f32| {
        let a = std::f32::consts::PI * (1.0 - f);
        hub + Vec2::new(len * a.cos(), -len * a.sin())
    };
    let arc = |to: f32| -> Vec<Pos2> { (0..=90).map(|k| on_arc(to * k as f32 / 90.0, rad)).collect() };
    let track = arc(1.0);
    for q in [track[0], track[90]] {
        p.circle_filled(q, 4.0, look.border);
    }
    p.add(egui::Shape::line(track, Stroke::new(8.0, look.border)));
    let lerp = |a: Color32, b: Color32, t: f32| {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
    };
    let [c0, c1, c2] = match zone {
        "red" => [0xEF5350, 0xE53935, 0xC62828],
        "amber" => [0x3B82F6, 0x14B8A6, 0xE0A020],
        _ => [0x3B82F6, 0x14B8A6, 0x22C55E],
    }
    .map(hex);
    let shade = |x: f32| {
        let t = ((x - (hub.x - rad)) / (2.0 * rad)).clamp(0.0, 1.0);
        if t < 0.55 { lerp(c0, c1, t / 0.55) } else { lerp(c1, c2, (t - 0.55) / 0.45) }
    };
    let frac = frac.clamp(0.0, 1.0) as f32;
    let done = arc(frac);
    for q in [done[0], done[90]] {
        p.circle_filled(q, 4.0, shade(q.x));
    }
    if frac > 0.0 {
        let mut mesh = egui::Mesh::default();
        for k in 0..=90 {
            let f = frac * k as f32 / 90.0;
            for len in [rad - 4.0, rad + 4.0] {
                mesh.colored_vertex(on_arc(f, len), shade(on_arc(f, rad).x));
            }
            if k > 0 {
                let i = 2 * k as u32;
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i, i + 1);
            }
        }
        // Its edge, smoothed.
        for w in done.windows(2) {
            p.line_segment([w[0], w[1]], Stroke::new(8.0, shade((w[0].x + w[1].x) / 2.0)));
        }
        p.add(egui::Shape::mesh(mesh));
    }
    p.line_segment([hub, on_arc(frac, rad * 0.68)], Stroke::new(2.0, look.fg));
    p.circle_filled(on_arc(frac, rad * 0.68), 1.0, look.fg);
    // egui draws the line outside the circle.
    p.circle(hub, 2.625, look.card, Stroke::new(1.75, look.fg));
    let vc = hex(match zone {
        "red" => 0xC62828,
        "amber" => 0xC47F00,
        _ => 0x1A8A2A,
    });
    line(hub.x - 40.0, hub.y - rad * 0.42, 80.0, 20.0, Align::Center, texts[1], bld(pt(11.0)), vc);
    line(r.left() + 2.0, r.bottom() - 14.0, r.width() - 4.0, 12.0, Align::Center, texts[2], reg(pt(8.0)), look.muted);
}

/// The line below a table that changes its height.
fn grip_resizer(ui: &mut Ui, st: &mut StatsPanelState, key: &str, cur_h: f32, dark: bool) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::drag());
    let c = if resp.hovered() || resp.dragged() { hex(0x6688CC) } else { sep_color(dark) };
    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left(), r.center().y), Vec2::new(r.width(), 1.0)), 0.0, c);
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

/// How wide a cell's text is; emoji come from their own font.
fn cell_adv(ui: &Ui, s: &str, f: &FontId) -> f32 {
    match emoji_of(s) {
        Some(e) => crate::emoji::advance(ui.ctx(), e, f.size).unwrap_or(f.size * 1.25),
        None => adv(ui, s, f),
    }
}

/// The colour emoji a cell shows instead of a text.
fn emoji_of(s: &str) -> Option<char> {
    let mut it = s.chars();
    it.next().filter(|c| matches!(c, '\u{274C}' | '\u{2705}') && it.next().is_none())
}

fn table(
    ui: &mut Ui,
    st: &mut StatsPanelState,
    sid: &str,
    (bi, nth): (usize, usize),
    tb: &STable,
    tk: &Tokens,
    actions: &mut Vec<StatsAction>,
) {
    let dark = tk.dark;
    let px = crate::fonts::px(ui);
    if tb.rows.is_empty() {
        if !tb.empty_hint.is_empty() {
            qwrap(ui, &tb.empty_hint, reg(px), GREY);
        }
        return;
    }
    let (bg, hdr_bg) = table_colors(dark);
    let l = label_h(ui, px);
    let row_h = cat::TABLE_ROW_H.max(l + 1.0);
    let hdr_h = cat::TABLE_HEADER_H.max(l + 1.0);
    let ncol = tb.headers.len();
    let skey = format!("{sid}#{bi}");
    if st.widths.get(&skey).is_none_or(|w| w.0 != px) {
        // Python adds the first and the third column to this one later, and its
        // columns are wider.
        let more = |h: &str| if sid != "tags" { 0.0 } else if h == "Representation" { 1.0 } else { 2.0 };
        let mut widths: Vec<f32> = tb.headers.iter().map(|h| adv(ui, h, &bld(px)).ceil() + l + 32.0 + more(h)).collect();
        for row in tb.rows.iter().take(cat::TABLE_ROW_CAP) {
            for (w, cell) in widths.iter_mut().zip(row) {
                *w = w.max(cell_adv(ui, &cell.text, &reg(px)).ceil() + 18.0);
            }
        }
        st.widths.insert(skey.clone(), (px, widths));
    }
    let widths = st.widths[&skey].1.clone();
    let left: Vec<f32> = widths.iter().scan(0.0, |x, w| Some(std::mem::replace(x, *x + w))).collect();
    let total_w: f32 = widths.iter().sum();
    let sort = st.sort.get(&skey).copied();
    let idx = tb.sorted(sort);
    let hkey = if tb.height_key.is_empty() { sid } else { &tb.height_key };
    let h = st.height(hkey);
    let n = tb.rows.len().min(cat::TABLE_ROW_CAP);
    let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(outer, 0.0, bg);
    let mut sort_click: Option<usize> = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(outer).id_salt((sid, bi, "table")));
    let out = qt_scroll(&mut child, |ui, look| {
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
                let rr = Rect::from_min_size(Pos2::new(all.left(), all.top() + hdr_h + ri as f32 * row_h), Vec2::new(total_w, row_h));
                let resp = ui.interact(rr.intersect(body), ui.scope_id().with(("row", ri)), Sense::click());
                let hov = resp.hovered();
                if hov {
                    p.rect_filled(rr, 0.0, if dark { hex(0x3A3A50) } else { hex(0xE0E0EC) });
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
                        p.rect_stroke(cr.shrink2(Vec2::new(4.0, 0.0)), 0.0, Stroke::new(1.0, crate::tag_menu::BORDER), egui::StrokeKind::Inside);
                    }
                    let color = cell.color.unwrap_or(tk.fg);
                    let align = if cell.centered {
                        (cr.center().x, Align::Center)
                    } else if cell.right {
                        (cr.right() - 3.0, Align::Max)
                    } else {
                        (cr.left() + 3.0, Align::Min)
                    };
                    let clip = p.with_clip_rect(cr.intersect(body));
                    if let Some(e) = emoji_of(&cell.text) {
                        let w = cell_adv(ui, &cell.text, &reg(px));
                        let (asc, desc) = crate::emoji::line_metrics(px);
                        let x = match align.1 {
                            Align::Min => align.0,
                            Align::Center => align.0 - w / 2.0,
                            Align::Max => align.0 - w,
                        };
                        crate::emoji::draw(&clip, e, px, Pos2::new(x, cr.center().y + (asc - desc) / 2.0), Color32::WHITE);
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
            p.rect_filled(head, 0.0, tk.win_bg);
            for (c, name) in tb.headers.iter().enumerate() {
                let cr = cell_at(c, head.top(), hdr_h);
                p.rect_filled(cr, 0.0, hdr_bg);
                qt_text(ui, &p, cr.left() + 4.0, cr, Align::Min, name, reg(px), tk.fg_dim);
                if let Some((_, up)) = sort.filter(|s| s.0 == c) {
                    let m = Pos2::new(cr.right() - 8.0, cr.center().y);
                    let d = if up { -1.5 } else { 1.5 };
                    p.add(egui::Shape::line(vec![m + Vec2::new(-3.0, -d), m + Vec2::new(0.0, d), m + Vec2::new(3.0, -d)], Stroke::new(1.25, tk.fg_dim)));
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
    ui.painter().rect_filled(Rect::from_min_max(out.inner_rect.max, outer.max), 0.0, bg);
    if tb.rows.len() > cat::TABLE_ROW_CAP {
        ui.add_space(2.0);
        let num = |v: usize| btf_core::io::fmt_thousands(v as i64);
        qwrap(ui, &format!("Showing first {} of {} rows — use Export for the full list.", num(cat::TABLE_ROW_CAP), num(tb.rows.len())), reg(px), GREY);
    }
    ui.add_space(grip_gap(sid, nth));
    grip_resizer(ui, st, hkey, h, dark);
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
    let hit = strip(ui, tk, px, &text, GREY, &NAMES.map(|n| (n, sel.is_some(), "")), 6.0, (0.0, 2.0));
    let c = sel?;
    Some(match hit? {
        0 => A::SelectTask(c.mk.clone()),
        1 => A::FilterTimeline { mks: vec![c.mk.clone()], label: name? },
        _ => A::Multi(vec![A::SelectTask(c.mk.clone()), A::Section("migrations".into())]),
    })
}

/// `_populate_distrib`'s widgets: Metric / Task combos, Open histogram /
/// Query with AI…, the summary line, Histogram scale and the histogram.
fn distrib_block(ui: &mut Ui, d: &mut DistribUi, m: &DistribModel, tk: &Tokens, actions: &mut Vec<StatsAction>) {
    if d.gen != m.gen {
        *d = DistribUi { gen: m.gen, ..Default::default() };
    }
    let px = crate::fonts::px(ui);
    let l = label_h(ui, px);
    let combo_h = (1.8 * px + 11.2).round();
    let id = ui.scope_id().with("distrib");
    let w = ui.available_width();
    d.kind = d.kind.min(m.kinds.len().saturating_sub(1));
    let combo = |ui: &mut Ui, r: Rect, items: &[String], sel: usize, id: egui::Id| crate::notebook_dialog::qcombo_padded(ui, tk, px, r, items, sel, id, crate::notebook_dialog::Combo { pad: (9.0, 8.5), triangle: true, ..Default::default() });
    // Metric and Task share the row.
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, combo_h), Sense::hover());
    let label = |ui: &Ui, x: f32, r: Rect, s: &str| {
        let lw = adv(ui, s, &reg(px)).ceil();
        text_at(ui, Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(lw, r.height())), s, reg(px), tk.fg);
        x + lw + 6.0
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
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, l + 10.0), Sense::hover());
    let half = ((w - 6.0) / 2.0).floor();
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
    ui.add_space(2.0);
    // A label of its own: the numbers can be copied. The font that has the
    // bars makes the lines higher.
    let more = if spark.is_empty() { 0.0 } else { (0.19 * px).round() };
    let format = egui::TextFormat { line_height: Some(l + more), ..egui::TextFormat::simple(reg(px), GREY) };
    let text = egui::text::LayoutJob::single_section(format!("{summary}{spark}"), format);
    ui.add(egui::Label::new(text).wrap().selectable(true));
    ui.add_space(2.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, combo_h), Sense::hover());
    let x = label(ui, r.left(), r, "Histogram scale");
    let scales = ["Auto", "Linear", "p5–p95", "Log duration"].map(String::from);
    let cr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(combo_w(ui, px, &scales), combo_h));
    if let Some(i) = combo(ui, cr, &scales, d.scale, id.with("scale")) {
        d.scale = i;
    }
    let key = (d.kind, d.task, d.scale);
    if d.model.as_ref().map(|x| x.0) != Some(key) {
        let mut ys: Vec<f64> = samples.iter().map(|&v| v as f64).collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mode = ["auto", "linear", "percentile", "log"][d.scale.min(3)];
        d.model = Some((key, btf_core::plot::hist::build_model(&ys, ts, mode, true, true)));
        d.hover = None;
    }
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 200.0), Sense::hover());
    let hm = d.model.as_ref().and_then(|x| x.1.as_ref());
    crate::plot_dialog::hist_widget(ui, rect, id.with("hist"), samples.is_empty(), hm, hex(0x5B9BD5), tk.dark, ts, true, &mut d.hover);
}
