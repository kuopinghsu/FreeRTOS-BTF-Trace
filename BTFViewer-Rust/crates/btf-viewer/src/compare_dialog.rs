//! Trace Compare dialog — port of stats.py `_TraceCompareDialog`, its grouped
//! left rail (`_CompareNavPages`) and charts (`_CompareBarChart`).
//!
//! Data comes from `btf_core::compare` (port of `_build_trace_compare_rows`,
//! `compare_summary_strip`, the chart-row helpers and the CSV/HTML builders).

use crate::notebook_dialog::{adv, bld, btn_w, combo_w, label_h, qbtn_at, qcheck_text, qcombo_at, qprimary_at, semi, spaced_galley};
use crate::theme::{control_h, mix, readable_on, row_h, Tokens, R_LG, R_MD};
use btf_core::compare::{self as cmp, ChartRow, CompareTables, Rows, SortKey};
use btf_core::model::BtfTrace;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use indexmap::IndexMap;
use std::collections::HashMap;
use std::sync::Arc;

/// Its content at first.
const DLG_W: f32 = 1120.0;
const DLG_H: f32 = 700.0;
/// Around the content, and between its parts.
const MARGIN: f32 = 16.0;
const SPACING: f32 = 8.0;
/// egui window title bar height (outer size − client size).
const TITLE_H: f32 = crate::win::TITLE_H;
/// The height of the paired tables, which scroll.
const FIXED_TABLE_H: f32 = 260.0;

/// `set_ai_enabled(False)` tooltip (AI is always off in the Rust port).
const AI_TIP: &str = "Enable AI Assistant in Settings → AI";

/// `_pages.addTab` order.
const PAGES: [&str; 12] = [
    "Summary",
    "Top Tasks",
    "Core Utilization",
    "Core Migrations",
    "Execution",
    "Blocking",
    "Inter-Arrival",
    "Preemption",
    "Sync",
    "Response",
    "Mutex",
    "Trends",
];

/// `_CompareNavPages._GROUPS`.
fn page_group(label: &str) -> &'static str {
    match label {
        "Summary" => "Overview",
        "Top Tasks" | "Core Utilization" | "Core Migrations" => "CPU & Cores",
        "Execution" | "Blocking" | "Inter-Arrival" | "Response" => "Timing",
        "Preemption" | "Sync" | "Mutex" => "Contention",
        _ => "Cross-trace",
    }
}

enum RailItem {
    Header(&'static str),
    Page(usize),
}

/// `addTab` appends a group header the first time a group is seen, then the
/// item — so "Response" (Timing, added after Sync) lands under CONTENTION.
fn rail_items() -> Vec<RailItem> {
    let mut out = vec![];
    let mut seen: Vec<&str> = vec![];
    for (i, p) in PAGES.iter().enumerate() {
        let g = page_group(p);
        if !seen.contains(&g) {
            seen.push(g);
            out.push(RailItem::Header(g));
        }
        out.push(RailItem::Page(i));
    }
    out
}

const MIG_VIEWS: [(&str, &str); 3] = [("Count & rate", "count"), ("Dwell & ping", "dwell"), ("Cores", "cores")];
const MIG_FILTERS: [(&str, &str); 4] = [
    ("Top 10 changes", "top"),
    ("Changed only", "changed"),
    ("Regressions only", "regressed"),
    ("Show all", "all"),
];
const MIG_SORTS: [(&str, &str); 2] = [("Sort |Δ|", "abs"), ("Sort relative", "rel")];

/// (key, title, limit, sort_by_delta) — stats.py paired charts. "top" is in
/// percent, the others are times.
const PAIRED: [(&str, &str, usize, bool); 5] = [
    ("top", "Top CPU consumers", 12, false),
    ("execution", "Largest execution-time changes", 10, true),
    ("blocking", "Largest blocking-time changes", 10, true),
    ("inter_arrival", "Largest inter-arrival changes", 10, true),
    ("mutex_block", "Largest mutex-blocking totals", 10, false),
];

/// One open trace tab offered in the A / B combos.
pub struct CompareTab {
    /// `os.path.basename(tab.path)`.
    pub name: String,
    pub trace: Arc<BtfTrace>,
    /// `_cursor_range_for_tab`: first/last cursor when 2+ are placed.
    pub range: Option<(i64, i64)>,
}

pub enum CompareEvent {
    /// `on_compare` → `MainWindow._remember_trace_compare`: these tabs were
    /// compared, each in its range.
    Compared { a: usize, b: usize, range_a: Option<(i64, i64)>, range_b: Option<(i64, i64)> },
    /// `_investigate_side("b")` → `MainWindow._investigate_compare_side`.
    Investigate {
        tab: usize,
        section_id: String,
        task: String,
        section_label: String,
        tab_name: String,
    },
    /// `_export_html`: ask for a path, write, status "Exported trace compare: …".
    ExportHtml { html: String, default_name: String },
    /// `QMessageBox.information(title, text)`.
    Info(String, String),
    /// Store the metrics of trace `a` as the baseline, or hold them against it.
    Baseline { a: usize, save: bool },
    /// "Ask AI about this" → `MainWindow._query_compare_with_ai(a, b, section)`
    /// (Settings → AI when AI is disabled; the dialog has closed).
    AskAi { a: usize, b: usize, section: String },
    /// "Validate experiment…" → `MainWindow._validate_compare_with_ai(a, b)`.
    ValidateAi { a: usize, b: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Tid {
    Summary,
    Top,
    CoreUtil,
    Mig,
    Exec,
    Block,
    Inter,
    Preempt,
    Sync,
    Response,
    Mutex,
    Trends,
    /// `COMPARE_EVIDENCE[i]`.
    Ev(usize),
}

/// How a compare table is sized inside its page.
#[derive(Clone, Copy, PartialEq)]
enum TMode {
    /// `_fit_compare_embedded_table`: content height, page scrolls.
    Fit,
    /// Embedded but never fitted: fixed height, wheel scrolls the rows.
    Fixed,
    /// The page is the table: fills the height with its own scrollbars.
    Fill(f32),
}

/// A `QTableWidget` with `_StatsSortItem` cells.
struct Table {
    headers: Vec<String>,
    cells: Vec<Vec<(String, SortKey)>>,
    /// Leading left-aligned columns (`left_cols`); evidence tables: all.
    left_cols: usize,
    /// Left cells carry a tooltip (`_fill_table`).
    tips: bool,
    /// Migrations: content-width columns + horizontal scroll.
    wide: bool,
    /// Header sort indicator: section (None = -1) and order.
    sort_col: Option<usize>,
    desc: bool,
    order: Vec<usize>,
    query: String,
    visible: Vec<usize>,
    sel: Option<(usize, usize)>,
    /// Vertical scroll offset of a Fill table (its Qt scroll bar is ours).
    scroll_y: f32,
    /// Handle-drag anchor: (pointer y, offset) at press.
    drag: Option<(f32, f32)>,
}

/// `std::stable_sort` by "less than". `SortKey::lt` takes a number beside a
/// text as text, so numbers and texts in one column have no single order:
/// `sort_by` may panic then, this only leaves them in some order.
fn stable_sort(v: &mut Vec<usize>, less: impl Fn(usize, usize) -> bool) {
    let mut width = 1;
    while width < v.len() {
        let mut out = Vec::with_capacity(v.len());
        for pair in v.chunks(2 * width) {
            let (mut a, mut b) = pair.split_at(width.min(pair.len()));
            while let (Some(x), Some(y)) = (a.first(), b.first()) {
                let from = if less(*y, *x) { &mut b } else { &mut a };
                out.push(from[0]);
                *from = &from[1..];
            }
            out.extend_from_slice(a);
            out.extend_from_slice(b);
        }
        *v = out;
        width *= 2;
    }
}

impl Table {
    fn new(headers: &[&str], left_cols: usize, tips: bool) -> Self {
        Table {
            headers: headers.iter().map(|s| s.to_string()).collect(),
            cells: vec![],
            left_cols,
            tips,
            wide: false,
            // `_enable_stats_sorting`: opens in the order it is filled.
            sort_col: None,
            desc: false,
            order: vec![],
            query: String::new(),
            visible: vec![],
            sel: None,
            scroll_y: 0.0,
            drag: None,
        }
    }

    fn set_rows(&mut self, rows: &Rows) {
        self.cells = rows
            .iter()
            .map(|r| r.iter().map(|c| (c.text(), c.sort_key())).collect())
            .collect();
        self.sel = None;
        self.resort();
    }

    /// `QTableModel::sort`: stable, descending compares `b < a`.
    fn resort(&mut self) {
        let mut order: Vec<usize> = (0..self.cells.len()).collect();
        if let Some(c) = self.sort_col.filter(|c| *c < self.headers.len()) {
            let cells = &self.cells;
            let key = |i: usize| cells[i].get(c).map(|x| &x.1);
            let less = |a: usize, b: usize| matches!((key(a), key(b)), (Some(x), Some(y)) if x.lt(y));
            stable_sort(&mut order, |a, b| if self.desc { less(b, a) } else { less(a, b) });
        }
        self.order = order;
        self.refilter();
    }

    /// Evidence search: hide rows where no cell contains the text.
    fn refilter(&mut self) {
        let q = self.query.to_lowercase();
        self.visible = if q.is_empty() {
            self.order.clone()
        } else {
            self.order
                .iter()
                .copied()
                .filter(|&i| self.cells[i].iter().any(|(t, _)| t.to_lowercase().contains(&q)))
                .collect()
        };
    }

    /// Header click (`QHeaderViewPrivate::flipSortIndicator`): same section
    /// toggles; a new section sorts up first.
    fn click_header(&mut self, col: usize) {
        if self.sort_col == Some(col) {
            self.desc = !self.desc;
        } else {
            self.sort_col = Some(col);
            self.desc = false;
        }
        self.resort();
    }
}

/// The colours of the window.
struct Pal {
    tk: Tokens,
    text: Color32,
    ink: Color32,
    muted: Color32,
    win_bg: Color32,
    win_base: Color32,
    mid: Color32,
    sep: Color32,
    accent: Color32,
    hover: Color32,
    sb_handle: Color32,
    sb_handle_hov: Color32,
}

fn pal(tk: &Tokens) -> Pal {
    Pal {
        tk: *tk,
        sb_handle: tk.sb_handle,
        sb_handle_hov: tk.sb_handle_hov,
        text: tk.fg,
        ink: tk.fg,
        muted: tk.fg_dim,
        win_bg: tk.win_bg,
        win_base: tk.win_base,
        mid: tk.view_alt,
        sep: tk.sep,
        accent: tk.accent_ui,
        hover: tk.hover,
    }
}

/// The text size of the window: that of the interface.
fn upx(ui: &egui::Ui) -> f32 {
    crate::fonts::px(ui)
}

/// The colours of Trace A and Trace B, on `bg`.
fn trace_colors(tk: &Tokens, bg: Color32) -> (Color32, Color32) {
    (readable_on(bg, tk.accent_ui, 4.5), readable_on(bg, tk.sem_warn, 4.5))
}

fn font(px: f32) -> FontId {
    FontId::proportional(px)
}

fn text_w(ui: &egui::Ui, text: &str, px: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font(px), Color32::WHITE)
        .size()
        .x
}

/// `Qt::ElideRight` with "…".
fn elide(ui: &egui::Ui, text: &str, px: f32, max_w: f32) -> String {
    elide_f(ui, text, font(px), max_w)
}

/// [`elide`] in any font.
pub(crate) fn elide_f(ui: &egui::Ui, text: &str, f: FontId, max_w: f32) -> String {
    let w = |t: &str| ui.painter().layout_no_wrap(t.to_string(), f.clone(), Color32::WHITE).size().x;
    if w(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if w(&s) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

/// Line advance of a word-wrapped `QLabel` (QTextDocument) at `px`: the
/// fractional ascent + descent, rounded up — 12 / 14 / 15 at 10 / 11 / 12 px
/// for Apple SD Gothic Neo, where egui's rows are 12.0 / 13.2 / 14.4.
pub(crate) fn qt_line_h(ui: &egui::Ui, px: f32) -> f32 {
    let row = ui.ctx().fonts_mut(|f| f.row_height(&font(px)));
    (row - 0.01).ceil()
}

/// [`qt_layout`] rows are taller than the font (Qt line spacing) and egui
/// splits the extra evenly above and below the glyphs, while Qt puts the
/// baseline at `top + ascent`: paint galleys this much higher.
pub(crate) fn qt_text_dy(ui: &egui::Ui, px: f32) -> f32 {
    let row = ui.ctx().fonts_mut(|f| f.row_height(&font(px)));
    ((qt_line_h(ui, px) - row) / 2.0).max(0.0)
}

/// `QFontMetrics` for `f`: (Qt ascent, Qt height) — Qt rounds the ascent
/// and descent to whole pixels — plus egui's own (fractional) ascent.
pub(crate) fn qt_fm(ui: &egui::Ui, f: &FontId) -> (f32, f32, f32) {
    let g = ui.painter().layout_no_wrap("Hg".into(), f.clone(), Color32::WHITE);
    let row = g.size().y;
    let asc = g
        .rows
        .first()
        .and_then(|r| r.row.glyphs.first())
        .map(|gl| gl.font_ascent)
        .unwrap_or(row * 0.75);
    (asc.round(), asc.round() + (row - asc).round(), asc)
}

/// One line of text vertically centred in `rect` the way Qt does it
/// (`qt_format_text`: top = rect.top + (h - fm.height()) / 2 in qreal, so
/// an odd difference lands on a half point; baseline at top + fm.ascent()).
/// `pos_x` and `h_align` place it horizontally. Returns the painted rect.
#[allow(clippy::too_many_arguments)]
pub(crate) fn qt_text(
    ui: &egui::Ui,
    pa: &egui::Painter,
    pos_x: f32,
    rect: Rect,
    h_align: egui::Align,
    text: &str,
    f: FontId,
    c: Color32,
) -> Rect {
    let (qasc, qh, easc) = qt_fm(ui, &f);
    let top = rect.top() + (rect.height() - qh) / 2.0;
    let g = pa.layout_no_wrap(text.to_string(), f, c);
    // The baseline inside the galley: egui rounds the row height and the
    // glyph position to pixels, so it is not always the font's ascent.
    let easc = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(easc);
    let x = match h_align {
        egui::Align::Min => pos_x,
        egui::Align::Center => pos_x - g.size().x / 2.0,
        egui::Align::Max => pos_x - g.size().x,
    };
    let at = Pos2::new(x, top + qasc - easc);
    let r = Rect::from_min_size(at, g.size());
    pa.galley(at, g, c);
    r
}

/// Word-wrapped text laid out with Qt's line spacing.
fn qt_layout(ui: &egui::Ui, text: &str, px: f32, color: Color32, wrap_w: f32, letter_spacing: f32) -> std::sync::Arc<egui::Galley> {
    qt_layout_f(ui, text, font(px), color, wrap_w, letter_spacing)
}

/// [`qt_layout`] in any font (e.g. [`crate::fonts::bold`]).
pub(crate) fn qt_layout_f(ui: &egui::Ui, text: &str, f: FontId, color: Color32, wrap_w: f32, letter_spacing: f32) -> std::sync::Arc<egui::Galley> {
    let format = egui::TextFormat { font_id: f.clone(), color, extra_letter_spacing: letter_spacing, line_height: Some(qt_line_h(ui, f.size)), ..Default::default() };
    let layout = |s: &str| {
        let mut job = egui::text::LayoutJob::default();
        job.append(s, 0.0, format.clone());
        job.wrap.max_width = wrap_w;
        ui.painter().layout_job(job)
    };
    let g = layout(text);
    if g.rows.len() <= text.split('\n').count() {
        return g;
    }
    // Where every character ends.
    let ends = |s: &str| {
        let mut job = egui::text::LayoutJob::default();
        job.append(s, 0.0, format.clone());
        ui.painter().layout_job(job).rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.pos.x + g.advance_width)).collect::<Vec<f32>>()
    };
    match qt_lines(text, wrap_w, ends) {
        Some(lines) => {
            // It still is the text that was asked for.
            let mut broken = egui::Galley::clone(&layout(&lines));
            broken.job = g.job.clone();
            std::sync::Arc::new(broken)
        }
        None => g,
    }
}

/// `text` with the line ends of Qt: after spaces, which may stick out, and
/// inside words after a hyphen, a slash or a dash. None if egui is to do it:
/// Chinese and the like, or a word that is longer than the line.
pub(crate) fn qt_lines(text: &str, wrap_w: f32, ends: impl Fn(&str) -> Vec<f32>) -> Option<String> {
    let far_east = |c: char| matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..);
    if text.chars().any(far_east) {
        return None;
    }
    let mut out = String::new();
    for (i, paragraph) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let ends = ends(paragraph);
        // The end of the last character before `n`.
        let end_of = |n: usize| n.checked_sub(1).and_then(|n| ends.get(n)).copied().unwrap_or(0.0);
        // The line, and the part of it that comes next, start at these.
        let (mut line, mut start, mut first) = (0, 0, 0);
        let mut last = ' ';
        let mut it = paragraph.char_indices().enumerate().peekable();
        while let Some((n, (at, c))) = it.next() {
            let next = it.peek().map(|n| n.1 .1);
            let end = match (c, next) {
                (_, None) => true,
                (' ', Some(n)) => n != ' ',
                (_, Some(' ')) => false,
                ('-', Some(n)) => last.is_alphanumeric() && n.is_alphabetic(),
                ('/' | '|', Some(n)) => n.is_alphabetic(),
                ('–' | '—', _) => last != ' ',
                _ => false,
            };
            last = c;
            if !end {
                continue;
            }
            let part = &paragraph[start..at + c.len_utf8()];
            let word = end_of(first + part.trim_end_matches(' ').chars().count());
            if word - end_of(first) > wrap_w {
                return None;
            }
            if first > line && word - end_of(line) > wrap_w {
                // The last space makes room for the line end.
                if out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
                line = first;
            }
            out.push_str(part);
            (start, first) = (at + c.len_utf8(), n + 1);
        }
    }
    Some(out)
}

fn wrap_label(ui: &mut egui::Ui, text: &str, px: f32, color: Color32, width: f32, pad: [f32; 4]) -> Rect {
    let [pt, pr, pb, pl] = pad;
    let g = qt_layout(ui, text, px, color, (width - pl - pr).max(10.0), 0.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, g.size().y + pt + pb), Sense::hover());
    ui.painter().galley(rect.min + Vec2::new(pl, pt - qt_text_dy(ui, px)), g, color);
    rect
}

#[derive(PartialEq, Clone)]
struct RefreshKey {
    a: usize,
    b: usize,
    range_a: Option<(i64, i64)>,
    range_b: Option<(i64, i64)>,
    scope: bool,
    names: Vec<String>,
    deadlines: IndexMap<String, i64>,
}

#[derive(Default)]
struct Charts {
    summary: Vec<ChartRow>,
    core_util: Vec<ChartRow>,
    response: Vec<ChartRow>,
    mig_heat: Vec<ChartRow>,
    paired: [Vec<ChartRow>; 5],
}

pub struct CompareDialog {
    pub open: bool,
    /// Give the Trace A combo keyboard focus on the next frame.
    focus_a: bool,
    /// Correction to [`TITLE_H`]: the egui title bar's height follows the
    /// font, so the first frame measures it and resizes once.
    title_fix: f32,
    title_checked: bool,
    /// Test hook: press Export HTML on the next frame.
    pub test_export: bool,
    reposition: bool,
    /// Bit per page (31 = the rail): scrolled to the top since the dialog
    /// was opened (Qt builds the dialog anew, egui remembers by id).
    scroll_fresh: u32,
    idx_a: usize,
    idx_b: usize,
    scope: bool,
    page: usize,
    key: Option<RefreshKey>,
    tables: Option<Arc<CompareTables>>,
    strip: Option<cmp::Strip>,
    names: Vec<String>,
    t: HashMap<Tid, Table>,
    charts: Charts,
    mig_all: Rows,
    mig_view: usize,
    mig_filter: usize,
    mig_sort: usize,
    mig_family: String,
    mig_families: Vec<String>,
    mig_hint: String,
    /// `BTF_VIEWER_TEST_COMPARE_SIZE`.
    pub test_size: Option<Vec2>,
}

impl Default for CompareDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl CompareDialog {
    pub fn new() -> Self {
        let mut t = HashMap::new();
        t.insert(Tid::Summary, Table::new(&["Metric", "Baseline A", "Candidate B", "Δ"], 1, true));
        t.insert(Tid::Top, Table::new(&["Task", "CPU A (%)", "CPU B (%)", "Δ (pp)"], 1, true));
        t.insert(Tid::CoreUtil, Table::new(&["Core", "Util A (%)", "Util B (%)", "Δ (pp)"], 1, true));
        let mut mig = Table::new(
            &[
                "Task", "Migr A", "Migr B", "Δ", "Rate A", "Rate B", "Rate Δ", "Dwell A", "Dwell B", "Dwell Δ",
                "Ping A", "Ping B", "Cores A", "Cores B", "Primary A", "Primary B",
            ],
            1,
            true,
        );
        mig.wide = true;
        t.insert(Tid::Mig, mig);
        let nine = |d: &str, gaps: bool| -> Vec<String> {
            let runs = if gaps { "Gaps" } else { "Runs" };
            vec![
                "Task".into(),
                format!("{runs} A"),
                format!("{runs} B"),
                "Avg A".into(),
                "Avg B".into(),
                "Max A".into(),
                "Max B".into(),
                d.into(),
                "Shape Δ".into(),
            ]
        };
        for (id, h) in [
            (Tid::Exec, nine("Δ max", false)),
            (Tid::Block, nine("Δ avg", true)),
            (Tid::Inter, nine("Δ avg", false)),
        ] {
            let refs: Vec<&str> = h.iter().map(|s| s.as_str()).collect();
            t.insert(id, Table::new(&refs, 1, true));
        }
        t.insert(
            Tid::Preempt,
            Table::new(&["Victim", "Count A", "Count B", "Δ", "Total A", "Total B"], 1, true),
        );
        t.insert(Tid::Sync, Table::new(&["Metric", "Baseline A", "Candidate B", "Δ"], 1, true));
        t.insert(Tid::Response, Table::new(&["Task", "P99 A", "P99 B", "Δ"], 1, true));
        t.insert(Tid::Mutex, Table::new(&["Task", "Total A", "Total B", "Δ"], 1, true));
        t.insert(
            Tid::Trends,
            Table::new(&["Trace", "Tasks", "Migrations", "Load balance", "Tick health", "Span"], 1, true),
        );
        for (i, spec) in cmp::COMPARE_EVIDENCE.iter().enumerate() {
            t.insert(Tid::Ev(i), Table::new(spec.headers, usize::MAX, false));
        }
        CompareDialog {
            open: false,
            test_export: false,
            focus_a: false,
            title_fix: 0.0,
            title_checked: false,
            reposition: false,
            scroll_fresh: 0,
            idx_a: 0,
            idx_b: 1,
            scope: true,
            page: 0,
            key: None,
            tables: None,
            strip: None,
            names: vec![],
            t,
            charts: Charts::default(),
            mig_all: vec![],
            mig_view: 0,
            mig_filter: 0,
            mig_sort: 0,
            mig_family: String::new(),
            mig_families: vec![],
            mig_hint: String::new(),
            test_size: None,
        }
    }

    /// `_open_trace_compare`: a fresh dialog (A = tab 0, B = tab 1).
    pub fn open_with(&mut self, idx_a: Option<usize>, idx_b: Option<usize>, n_tabs: usize) {
        let (test_size, title_fix) = (self.test_size, self.title_fix);
        *self = Self::new();
        self.test_size = test_size;
        self.title_fix = title_fix;
        let last = n_tabs.saturating_sub(1);
        self.idx_a = idx_a.unwrap_or(0).min(last);
        self.idx_b = idx_b.unwrap_or(1.min(last)).min(last);
        self.open = true;
        self.reposition = true;
        // QDialog gives the first focusable widget (Trace A combo) focus.
        self.focus_a = true;
    }

    /// Test hook: the tabs picked as Trace A and Trace B.
    #[cfg(test)]
    pub fn picked(&self) -> (usize, usize) {
        (self.idx_a, self.idx_b)
    }

    /// Test hook: show page `i`.
    pub fn set_page(&mut self, i: usize) {
        self.page = i.min(PAGES.len() - 1);
    }

    fn tbl(&mut self, id: Tid) -> &mut Table {
        self.t.get_mut(&id).expect("compare table")
    }

    // -------------------------------------------------------------- data

    fn refresh(&mut self, tabs: &[CompareTab], deadlines: &IndexMap<String, i64>) {
        let (Some(ta), Some(tb)) = (tabs.get(self.idx_a), tabs.get(self.idx_b)) else {
            self.tables = None;
            self.strip = None;
            for t in self.t.values_mut() {
                t.cells.clear();
                t.order.clear();
                t.visible.clear();
            }
            self.charts = Charts::default();
            self.mig_all.clear();
            self.mig_families.clear();
            self.apply_mig_view();
            return;
        };
        let scope = self.scope;
        let rng = move |t: &CompareTab| if scope { t.range } else { None };
        let (ra, rb) = (rng(ta), rng(tb));
        let tables = cmp::build_trace_compare_rows(
            &ta.trace,
            &tb.trace,
            ra.map(|r| r.0),
            ra.map(|r| r.1),
            rb.map(|r| r.0),
            rb.map(|r| r.1),
            deadlines,
            None,
            None,
        );
        for (i, (key, _, limit, delta)) in PAIRED.iter().enumerate() {
            self.charts.paired[i] = tables
                .charts
                .get(*key)
                .map(|items| cmp::paired_bar_items(items, *limit, *delta))
                .unwrap_or_default();
        }
        for (i, spec) in cmp::COMPARE_EVIDENCE.iter().enumerate() {
            let raw = tables.evidence.get(spec.key).cloned().unwrap_or_default();
            let tb = self.tbl(Tid::Ev(i));
            tb.cells = raw
                .iter()
                .map(|row| {
                    row.iter()
                        .enumerate()
                        .map(|(ci, v)| (cmp::format_evidence_cell(spec.key, v, ci), v.sort_key()))
                        .collect()
                })
                .collect();
            // `_enable_stats_sorting` after every fill.
            tb.sort_col = None;
            tb.desc = false;
            tb.sel = None;
            tb.resort();
        }
        let (na, nb) = (ta.name.clone(), tb.name.clone());
        self.strip = Some(cmp::compare_summary_strip(&tables, 4, &na, &nb));
        for (id, rows) in [
            (Tid::Summary, &tables.summary),
            (Tid::Top, &tables.top),
            (Tid::CoreUtil, &tables.core_util),
            (Tid::Exec, &tables.execution),
            (Tid::Block, &tables.blocking),
            (Tid::Inter, &tables.inter_arrival),
            (Tid::Preempt, &tables.preemption),
            (Tid::Sync, &tables.sync),
            (Tid::Response, &tables.response),
            (Tid::Mutex, &tables.mutex_block),
        ] {
            self.tbl(id).set_rows(rows);
        }
        self.mig_all = tables.migrations.clone();
        let fams = cmp::filter_compare_migration_rows(&self.mig_all, "count", "all", "", 10, "abs").families;
        if !fams.contains(&self.mig_family) {
            self.mig_family.clear();
        }
        self.mig_families = fams;
        self.apply_mig_view();
        let trend_tabs: Vec<(String, &BtfTrace, Option<i64>, Option<i64>)> = tabs
            .iter()
            .map(|t| {
                let r = rng(t);
                (t.name.clone(), t.trace.as_ref(), r.map(|r| r.0), r.map(|r| r.1))
            })
            .collect();
        let trends = cmp::current_trend_rows(&trend_tabs);
        self.tbl(Tid::Trends).set_rows(&trends);
        self.charts.core_util = cmp::compare_core_util_chart_rows(&tables);
        self.charts.response = cmp::compare_p99_delta_chart_rows(&tables, 12);
        self.charts.summary = cmp::compare_summary_change_bar_rows(&tables, 8);
        self.tables = Some(Arc::new(tables));
    }

    /// `_apply_mig_view`.
    fn apply_mig_view(&mut self) {
        let v = cmp::filter_compare_migration_rows(
            &self.mig_all,
            MIG_VIEWS[self.mig_view].1,
            MIG_FILTERS[self.mig_filter].1,
            &self.mig_family,
            10,
            MIG_SORTS[self.mig_sort].1,
        );
        let t = self.tbl(Tid::Mig);
        t.headers = v.headers.clone();
        t.set_rows(&v.rows);
        self.mig_hint = format!("{} of {} tasks", v.shown, v.total);
        self.charts.mig_heat = cmp::compare_migration_heatmap_rows(&self.mig_all, 12);
    }

    /// `_export_html` (the save dialog and write happen in the app).
    fn export_event(&self, tabs: &[CompareTab]) -> CompareEvent {
        let Some(t) = self.tables_for_export(tabs) else {
            return CompareEvent::Info("Export HTML".into(), "Select two loaded traces to export.".into());
        };
        let html = cmp::build_compare_html(&self.names[self.idx_a], &self.names[self.idx_b], self.scope, &t);
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        CompareEvent::ExportHtml {
            html,
            default_name: format!("trace-compare-{stamp}.html"),
        }
    }

    fn tables_for_export(&self, tabs: &[CompareTab]) -> Option<CompareTables> {
        let tables = self.tables.as_ref()?;
        let mut t = (**tables).clone();
        let trend_tabs: Vec<(String, &BtfTrace, Option<i64>, Option<i64>)> = tabs
            .iter()
            .map(|tb| {
                let r = if self.scope { tb.range } else { None };
                (tb.name.clone(), tb.trace.as_ref(), r.map(|r| r.0), r.map(|r| r.1))
            })
            .collect();
        t.trends = cmp::current_trend_rows(&trend_tabs);
        Some(t)
    }

    // ---------------------------------------------------------------- UI

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        tabs: &[CompareTab],
        deadlines: &IndexMap<String, i64>,
        tk: &Tokens,
    ) -> Vec<CompareEvent> {
        let mut ev = vec![];
        if !self.open {
            return ev;
        }
        if tabs.len() < 2 {
            self.open = false;
            return ev;
        }
        let id = egui::Id::unique("trace_compare_dialog");
        crate::win::activate(ctx, egui::Order::Middle, id, true);
        if crate::win::esc(ctx, id) {
            self.open = false;
            return ev;
        }
        self.idx_a = self.idx_a.min(tabs.len() - 1);
        self.idx_b = self.idx_b.min(tabs.len() - 1);
        self.names = tabs.iter().map(|t| t.name.clone()).collect();
        let key = RefreshKey {
            a: self.idx_a,
            b: self.idx_b,
            range_a: tabs[self.idx_a].range,
            range_b: tabs[self.idx_b].range,
            scope: self.scope,
            names: self.names.clone(),
            deadlines: deadlines.clone(),
        };
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.refresh(tabs, deadlines);
            let range = |i: usize| if self.scope { tabs[i].range } else { None };
            ev.push(CompareEvent::Compared { a: self.idx_a, b: self.idx_b, range_a: range(self.idx_a), range_b: range(self.idx_b) });
        }
        let p = pal(tk);
        let mut open = true;
        // Outer size: the content, the frame and the title bar.
        let client = self.test_size.unwrap_or(Vec2::new(DLG_W, DLG_H));
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 2.0);
        let mut win = crate::win::framed(ctx, id, "Trace Compare", p.win_bg)
            .default_size(crate::win::fit(ctx, size))
            .min_size(crate::win::fit(ctx, Vec2::new(860.0, 480.0)));
        if self.reposition {
            let sz = crate::win::fit(ctx, size);
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Trace Compare", None, sz);
            self.title_checked |= o.resized || sz.y < size.y; // else its height is not the one to check
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut close = false;
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let c = crate::win::title(ui, "Trace Compare", &mut open);
            client_h = Some(c.height());
            if std::env::var_os("BTF_VIEWER_TEST_COMPARE").is_some() {
                eprintln!("COMPARE_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            ui.allocate_rect(c, Sense::hover());
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(c.shrink2(Vec2::new(MARGIN, 14.0))));
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::new(SPACING, SPACING);
            self.header_ui(ui, &p);
            self.scope_ui(ui, &p);
            wrap_label(
                ui,
                cmp::COMPARE_DELTA_FORMULA,
                (upx(ui) * 0.92).round(),
                p.muted,
                ui.available_width(),
                [0.0, 0.0, 2.0, 0.0],
            );
            let foot_h = foot_h(ui, ui.available_width());
            // Text rows have fractional heights: snap the page area to a whole point.
            let snap = ui.cursor().top().ceil() - ui.cursor().top();
            if snap > 0.01 {
                ui.add_space(snap);
            }
            let avail = ui.available_size();
            let pages = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(avail.x, (avail.y - foot_h - SPACING).max(120.0)),
            );
            ui.allocate_rect(pages, Sense::hover());
            self.pages_ui(ui, pages, &p, &mut ev);
            self.footer_ui(ui, tabs, &p, &mut ev, &mut close);
        });
        if let (false, Some(h)) = (self.title_checked, client_h) {
            self.title_checked = true;
            let err = client.y - h;
            if err.abs() > 0.01 && err.abs() < 20.0 {
                self.title_fix += err;
                self.reposition = true;
                ctx.request_repaint();
            }
        }
        if std::env::var_os("BTF_VIEWER_TEST_COMPARE").is_some() {
            if let Some(r) = shown.as_ref().map(|s| s.response.rect) {
                eprintln!("COMPARE_WIN {} {} {} {}", r.left(), r.top(), r.width(), r.height());
            }
        }
        if !open || close {
            self.open = false;
        }
        ev
    }

    /// The two traces to compare.
    fn header_ui(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let (w, px) = (ui.available_width(), upx(ui));
        let h = control_h(px);
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let la = "Trace A (Baseline)";
        let lb = "Trace B (Candidate)";
        let (wa, wb) = (adv(ui, la, &semi(px)).ceil(), adv(ui, lb, &semi(px)).ceil());
        let combo_w = ((w - wa - wb - 2.0 * 10.0 - 20.0) / 2.0).max(60.0);
        let (ca, cb) = trace_colors(&p.tk, p.win_bg);
        let pa = ui.painter().clone();
        qt_text(ui, &pa, row.left(), row, egui::Align::Min, la, semi(px), ca);
        let ra = Rect::from_min_size(Pos2::new(row.left() + wa + 10.0, row.top()), Vec2::new(combo_w, h));
        let xb = ra.right() + 20.0;
        qt_text(ui, &pa, xb, row, egui::Align::Min, lb, semi(px), cb);
        let rb = Rect::from_min_size(Pos2::new(xb + wb + 10.0, row.top()), Vec2::new(combo_w, h));
        let names = self.names.clone();
        let (ida, idb) = (ui.scope_id().with("cmp_combo_a"), ui.scope_id().with("cmp_combo_b"));
        // Keep asking until it sticks (the window's first, sizing pass
        // does not take focus).
        if self.focus_a {
            if ui.memory(|m| m.has_focus(ida)) {
                self.focus_a = false;
            } else {
                ui.memory_mut(|m| m.request_focus(ida));
            }
        }
        if let Some(i) = qcombo_at(ui, &p.tk, px, ra, &names, self.idx_a, ida) {
            self.idx_a = i;
        }
        if let Some(i) = qcombo_at(ui, &p.tk, px, rb, &names, self.idx_b, idb) {
            self.idx_b = i;
        }
    }

    /// The check box that limits both to their cursors.
    fn scope_ui(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let label = "Limit to each tab's cursor range (C1–Cn, when 2+ cursors are placed)";
        let px = upx(ui);
        if qcheck_text(ui, &p.tk, label, p.text, self.scope, px).clicked() {
            self.scope = !self.scope;
        }
    }

    fn footer_ui(
        &mut self,
        ui: &mut egui::Ui,
        tabs: &[CompareTab],
        p: &Pal,
        ev: &mut Vec<CompareEvent>,
        close: &mut bool,
    ) {
        let (w, px) = (ui.available_width(), upx(ui));
        let h = control_h(px);
        let two = foot_h(ui, w) > h + 4.0;
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, foot_h(ui, w)), Sense::hover());
        let mut y = row.bottom() - h;
        let button = |ui: &mut egui::Ui, r: Rect, s: &str, main: bool| {
            let id = ui.scope_id().with(("cmp_btn", s));
            if main { qprimary_at(ui, &p.tk, px, r, s, true, id) } else { qbtn_at(ui, &p.tk, px, r, s, true, id) }
        };
        let r = Rect::from_min_size(Pos2::new(row.left(), row.top() + 4.0), Vec2::new(btn_w(ui, px, FOOT[0]), h));
        let resp = button(ui, r, "Export HTML", false)
            .on_hover_text("Export compare report as HTML (tables include Search / Show all / CSV)");
        crate::win::mark(ui.ctx(), "compare/Export HTML", r);
        if resp.clicked() || std::mem::take(&mut self.test_export) {
            ev.push(self.export_event(tabs));
        }
        // `set_ai_enabled`: tooltips follow Settings → AI → Enable.
        let ai_on = crate::ai_panel::ai_enabled();
        let ask_tip = if ai_on { "Open the AI Assistant and walk through these Trace Compare tables" } else { AI_TIP };
        let val_tip = if ai_on { "Score expected vs actual deltas from this Trace Compare" } else { AI_TIP };
        let btns: [(&str, &str); 5] = [
            ("Ask AI about this", ask_tip),
            ("Close", "Close"),
            ("Validate experiment…", val_tip),
            ("Score vs baseline", "Z-score Trace A metrics against the stored baseline"),
            ("Save baseline", "Store Trace A per-task metrics as the regression baseline"),
        ];
        let mut x = row.right();
        for (label, tip) in btns {
            let main = label == "Ask AI about this";
            let bw = btn_w(ui, px, label) + if main { 6.0 } else { 0.0 };
            if two && label == FOOT[4] {
                (x, y) = (row.right(), row.top() + 4.0);
            }
            let r = Rect::from_min_size(Pos2::new(x - bw, y), Vec2::new(bw, h));
            crate::win::mark(ui.ctx(), &format!("compare/{label}"), r);
            x -= bw + 8.0;
            if button(ui, r, label, main).on_hover_text(tip).clicked() {
                match label {
                    "Close" => *close = true,
                    // `_query_with_ai` / `_validate_with_ai`: accept, then the
                    // main window runs the AI template (or opens Settings → AI).
                    "Ask AI about this" => {
                        *close = true;
                        ev.push(CompareEvent::AskAi {
                            a: self.idx_a,
                            b: self.idx_b,
                            section: PAGES.get(self.page).copied().unwrap_or("").to_string(),
                        });
                    }
                    "Validate experiment…" => {
                        *close = true;
                        ev.push(CompareEvent::ValidateAi { a: self.idx_a, b: self.idx_b });
                    }
                    "Save baseline" | "Score vs baseline" => ev.push(CompareEvent::Baseline { a: self.idx_a, save: label == "Save baseline" }),
                    _ => {}
                }
            }
        }
    }

    /// Grouped rail + current page.
    fn first_scroll(&mut self, bit: u32) -> bool {
        let m = 1u32 << bit.min(31);
        let first = self.scroll_fresh & m == 0;
        self.scroll_fresh |= m;
        first
    }

    fn pages_ui(&mut self, ui: &mut egui::Ui, area: Rect, p: &Pal, ev: &mut Vec<CompareEvent>) {
        let px = upx(ui);
        let rail_w = PAGES.iter().map(|s| adv(ui, s, &semi(px))).fold(0.0, f32::max).ceil() + 38.0;
        let rail = Rect::from_min_size(area.min, Vec2::new(rail_w, area.height()));
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(rail).id_salt("cmp_rail"));
        rui.set_clip_rect(rail.intersect(ui.clip_rect()));
        qt_scroll_style(&mut rui);
        let mut rail_sa = egui::ScrollArea::vertical().id_salt("cmp_rail_scroll").auto_shrink([false, false]);
        if self.first_scroll(31) {
            rail_sa = rail_sa.scroll_offset(Vec2::ZERO);
        }
        let rail_out = rail_sa
            .show(&mut rui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let items = rail_items();
                let w = ui.available_width();
                for it in items {
                    let h = match it {
                        RailItem::Header(_) => label_h(ui, px) + 14.0,
                        RailItem::Page(_) => row_h(px) + 2.0,
                    };
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                    let pa = ui.painter();
                    match it {
                        RailItem::Header(g) => {
                            let small = (px * 0.82).round();
                            let g = spaced_galley(ui, &g.to_uppercase(), bld(small), p.muted, 0.06);
                            pa.galley(Pos2::new(r.left() + 10.0, r.bottom() - 4.0 - g.size().y), g, p.muted);
                        }
                        RailItem::Page(i) => {
                            let ir = Rect::from_min_max(r.min + Vec2::new(0.0, 1.0), Pos2::new(r.right() - 8.0, r.bottom() - 1.0));
                            let sel = self.page == i;
                            if sel || resp.hovered() {
                                pa.rect_filled(ir, R_MD, if sel { p.tk.selected } else { p.hover });
                            }
                            let (f, ink) = if sel { (semi(px), p.tk.on_selected) } else { (font(px), p.ink) };
                            qt_text(ui, pa, ir.left() + 10.0, ir, egui::Align::Min, PAGES[i], f, ink);
                            if resp.clicked() {
                                self.page = i;
                            }
                        }
                    }
                }
            });
        qt_scroll_bars(&rui, &rail_out, p, None);
        let stack = Rect::from_min_max(Pos2::new(rail.right() + 8.0, area.top()), area.max);
        let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(stack).id_salt(("cmp_page", self.page)));
        sui.set_clip_rect(stack.intersect(ui.clip_rect()));
        sui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
        match self.page {
            7 => {
                sui.add_space(0.0);
                let h = stack.height();
                table_ui(&mut sui, self.t.get_mut(&Tid::Preempt).unwrap(), TMode::Fill(h), p, "cmp_t_pre");
            }
            8 => {
                sui.add_space(4.0);
                let note_h = label_h(ui, upx(ui)) + 6.0;
                let h = (stack.height() - 4.0 - note_h - 4.0).max(60.0);
                table_ui(&mut sui, self.t.get_mut(&Tid::Sync).unwrap(), TMode::Fill(h), p, "cmp_t_sync");
                page_note(&mut sui, cmp::COMPARE_NOTE_STI, p);
            }
            11 => {
                let h = stack.height();
                table_ui(&mut sui, self.t.get_mut(&Tid::Trends).unwrap(), TMode::Fill(h), p, "cmp_t_trends");
            }
            _ => {
                qt_scroll_style(&mut sui);
                let mut page_sa = egui::ScrollArea::both().id_salt(("cmp_page_scroll", self.page)).auto_shrink([false, false]);
                if self.first_scroll(self.page as u32) {
                    page_sa = page_sa.scroll_offset(Vec2::ZERO);
                }
                let out = page_sa
                    .show(&mut sui, |ui| {
                        // `_make_compare_scroll_page`: margins (0, 4, 0, 0), spacing 4.
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
                        self.scroll_page(ui, p, ev);
                    });
                qt_scroll_bars(&sui, &out, p, None);
            }
        }
    }

    fn evidence_block(&mut self, ui: &mut egui::Ui, key: &str, p: &Pal) {
        let Some(i) = cmp::COMPARE_EVIDENCE.iter().position(|s| s.key == key) else {
            return;
        };
        let spec = cmp::COMPARE_EVIDENCE[i];
        let w = ui.available_width();
        ui.add_space(8.0);
        let px = upx(ui);
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, label_h(ui, px)), Sense::hover());
        qt_text(ui, ui.painter(), r.left(), r, egui::Align::Min, spec.title, semi(px), p.text);
        let tb = self.t.get_mut(&Tid::Ev(i)).unwrap();
        if search_field(ui, &mut tb.query, &format!("Search {}", spec.title), ("cmp_ev_q", i), p) {
            tb.refilter();
        }
        table_ui(ui, tb, TMode::Fit, p, &format!("cmp_ev_{i}"));
    }

    fn scroll_page(&mut self, ui: &mut egui::Ui, p: &Pal, ev: &mut Vec<CompareEvent>) {
        let w = ui.available_width();
        match self.page {
            0 => {
                self.decision_ui(ui, p, ev);
                self.evidence_block(ui, "trace_comparability", p);
                self.evidence_block(ui, "task_presence", p);
                chart_ui(ui, ChartKind::Summary, "", None, &self.charts.summary, p);
                self.evidence_block(ui, "relative_changes", p);
                table_ui(ui, self.t.get_mut(&Tid::Summary).unwrap(), TMode::Fit, p, "cmp_t_sum");
                page_note(ui, cmp::COMPARE_NOTE_SIGMA, p);
            }
            2 => {
                chart_ui(ui, ChartKind::Util, "Core Utilization", None, &self.charts.core_util, p);
                table_ui(ui, self.t.get_mut(&Tid::CoreUtil).unwrap(), TMode::Fit, p, "cmp_t_util");
            }
            3 => {
                self.mig_controls(ui, p);
                chart_ui(ui, ChartKind::Heatmap, "", None, &self.charts.mig_heat, p);
                table_ui(ui, self.t.get_mut(&Tid::Mig).unwrap(), TMode::Fit, p, "cmp_t_mig");
                page_note(ui, cmp::COMPARE_NOTE_MIGRATION, p);
                self.evidence_block(ui, "core_distribution", p);
                self.evidence_block(ui, "migration_concentration", p);
            }
            9 => {
                chart_ui(ui, ChartKind::P99, "", None, &self.charts.response, p);
                table_ui(ui, self.t.get_mut(&Tid::Response).unwrap(), TMode::Fit, p, "cmp_t_resp");
                page_note(ui, cmp::COMPARE_NOTE_P99, p);
                self.evidence_block(ui, "timing_change_candidates", p);
            }
            pg => {
                let (pi, tid) = match pg {
                    1 => (0, Tid::Top),
                    4 => (1, Tid::Exec),
                    5 => (2, Tid::Block),
                    6 => (3, Tid::Inter),
                    _ => (4, Tid::Mutex),
                };
                chart_ui(ui, ChartKind::Util, PAIRED[pi].1, self.chart_time_scale(pi), &self.charts.paired[pi], p);
                table_ui(ui, self.t.get_mut(&tid).unwrap(), TMode::Fixed, p, &format!("cmp_t_pair{pi}"));
            }
        }
        let _ = w;
    }

    /// The unit of a paired chart's times: the common one of both traces.
    fn chart_time_scale(&self, pi: usize) -> Option<&str> {
        let tables = self.tables.as_ref().filter(|_| PAIRED[pi].0 != "top")?;
        Some(&tables.shape.time_scale)
    }

    /// Migrations view / filter / sort / family combos + "N of M tasks".
    fn mig_controls(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let w = ui.available_width();
        let px = upx(ui);
        let h = control_h(px);
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let mut x = row.left();
        let mut changed = false;
        let fams: Vec<String> = std::iter::once("All families".to_string())
            .chain(self.mig_families.iter().cloned())
            .collect();
        let fam_idx = self.mig_families.iter().position(|f| *f == self.mig_family).map(|i| i + 1).unwrap_or(0);
        let lists: [(Vec<String>, usize, &str); 4] = [
            (MIG_VIEWS.iter().map(|v| v.0.to_string()).collect(), self.mig_view, "cmp_mig_view"),
            (MIG_FILTERS.iter().map(|v| v.0.to_string()).collect(), self.mig_filter, "cmp_mig_filter"),
            (MIG_SORTS.iter().map(|v| v.0.to_string()).collect(), self.mig_sort, "cmp_mig_sort"),
            (fams.clone(), fam_idx, "cmp_mig_family"),
        ];
        for (k, (items, sel, id)) in lists.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(combo_w(ui, px, items), h));
            x = r.right() + SPACING;
            let id = ui.scope_id().with(*id);
            if let Some(i) = qcombo_at(ui, &p.tk, px, r, items, *sel, id) {
                changed = true;
                match k {
                    0 => self.mig_view = i,
                    1 => self.mig_filter = i,
                    2 => self.mig_sort = i,
                    _ => self.mig_family = if i == 0 { String::new() } else { fams[i].clone() },
                }
            }
        }
        qt_text(ui, ui.painter(), x + 4.0, row, egui::Align::Min, &self.mig_hint, font(px), p.muted);
        if changed {
            self.apply_mig_view();
        }
    }

    /// `_update_compare_strip`: status cards, verdict banner, next step,
    /// comparability warning, identity line and significance note.
    fn decision_ui(&mut self, ui: &mut egui::Ui, p: &Pal, ev: &mut Vec<CompareEvent>) {
        let Some(strip) = self.strip.clone() else {
            return;
        };
        let n = &strip.notable;
        let name_a = self.names.get(self.idx_a).cloned().unwrap_or_else(|| "Trace".into());
        let name_b = self.names.get(self.idx_b).cloned().unwrap_or_else(|| "Trace".into());
        let w = ui.available_width();
        let inner_w = w - 28.0;
        let px = upx(ui);
        let small = (px * 0.9).round();
        let frame_resp = egui::Frame::NONE
            .fill(p.win_base)
            .stroke(Stroke::new(1.0, p.sep))
            .corner_radius(R_LG)
            .inner_margin(egui::Margin { left: 13, right: 13, top: 13, bottom: 11 })
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                // Cards: Regressions | Improvements | Warnings | Biggest mover (2×).
                let n_reg = if n.cards.regressions > 0 { n.cards.regressions } else { strip.regressions.len() };
                let n_imp = if n.cards.improvements > 0 { n.cards.improvements } else { strip.improvements.len() };
                let n_warn = if n.cards.warnings > 0 { n.cards.warnings } else { strip.warnings.len() };
                let mover = strip.regressions.first().or(strip.improvements.first());
                let mover_txt = mover.map(|m| format!("{}: {}", m.label, m.change)).unwrap_or_else(|| "—".into());
                let unit = (inner_w - 3.0 * 8.0) / 5.0;
                let value = semi((px * 1.35).round());
                let card_h = label_h(ui, small) + label_h(ui, value.size) + 22.0;
                let (cards, _) = ui.allocate_exact_size(Vec2::new(inner_w, card_h), Sense::hover());
                let mut x = cards.left();
                let defs: [(&str, String, Option<Color32>, f32); 4] = [
                    ("Regressions", n_reg.to_string(), Some(p.tk.sem_err), 1.0),
                    ("Improvements", n_imp.to_string(), Some(p.tk.sem_ok), 1.0),
                    ("Warnings", n_warn.to_string(), Some(p.tk.sem_warn), 1.0),
                    ("Biggest mover", mover_txt, None, 2.0),
                ];
                for (title, text, color, stretch) in defs {
                    let cw = unit * stretch + if stretch > 1.0 { 8.0 } else { 0.0 };
                    let r = Rect::from_min_size(Pos2::new(x, cards.top()), Vec2::new(cw, card_h));
                    x += cw + 8.0;
                    let pa = ui.painter();
                    // One with nothing to tell stays grey.
                    let color = color.map(|c| if text == "0" { p.muted } else { c });
                    let bg = p.tk.wash(color.unwrap_or(p.muted));
                    pa.rect(r, R_MD, bg, Stroke::new(1.0, p.tk.wash_border(color.unwrap_or(p.muted))), StrokeKind::Inside);
                    let top = Rect::from_min_size(r.min + Vec2::new(12.0, 9.0), Vec2::new(cw - 24.0, label_h(ui, small)));
                    let title = elide_f(ui, title, font(small), top.width());
                    qt_text(ui, pa, top.left(), top, egui::Align::Min, &title, font(small), readable_on(bg, p.muted, 4.5));
                    let f = if color.is_some() { value.clone() } else { semi(px) };
                    let low = Rect::from_min_max(Pos2::new(top.left(), top.bottom() + 4.0), Pos2::new(top.right(), r.bottom() - 9.0));
                    let shown = elide_f(ui, &text, f.clone(), low.width());
                    qt_text(ui, pa, low.left(), low, egui::Align::Min, &shown, f, readable_on(bg, color.unwrap_or(p.text), 4.5));
                    if color.is_none() {
                        let resp = ui.interact(r, ui.scope_id().with("cmp_mover"), Sense::click());
                        if !strip.regressions.is_empty() {
                            let resp = resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Open Statistics for this regression on the Candidate tab");
                            if resp.clicked() {
                                let t = &n.investigate;
                                ev.push(CompareEvent::Investigate {
                                    tab: self.idx_b,
                                    section_id: if t.section_id.is_empty() { "response".into() } else { t.section_id.clone() },
                                    task: t.task.clone(),
                                    section_label: t.section_label.clone(),
                                    tab_name: name_b.clone(),
                                });
                                self.open = false;
                            }
                        }
                    }
                }
                // Verdict banner.
                let accent = match n.verdict_tone.as_str() {
                    "regressed" => p.tk.sem_err,
                    "improved" => p.tk.sem_ok,
                    "mixed" => p.tk.sem_warn,
                    _ => p.muted,
                };
                let bg = p.tk.wash(accent);
                let label = if n.verdict_label.is_empty() { "SIMILAR".to_string() } else { n.verdict_label.clone() };
                let sentence = n.verdict.strip_prefix("Overall:").unwrap_or(&n.verdict).trim().to_string();
                let ink = readable_on(bg, accent, 4.5);
                let head_g = qt_layout_f(ui, &label, bld(px), ink, f32::INFINITY, 0.6);
                let head_h = head_g.size().y;
                let sent_g = (!sentence.is_empty()).then(|| qt_layout(ui, &sentence, px, p.text, inner_w - 24.0, 0.0));
                let vh = 9.0 + head_h + sent_g.as_ref().map(|g| 4.0 + g.size().y).unwrap_or(0.0) + 9.0;
                let (vr, _) = ui.allocate_exact_size(Vec2::new(inner_w, vh), Sense::hover());
                let pa = ui.painter();
                pa.rect(vr, R_MD, bg, Stroke::new(1.0, p.tk.wash_border(accent)), StrokeKind::Inside);
                let tp = vr.min + Vec2::new(12.0, 9.0 - qt_text_dy(ui, px));
                pa.circle_filled(Pos2::new(tp.x + 4.0, vr.top() + 9.0 + head_h / 2.0), 4.0, ink);
                pa.galley(tp + Vec2::new(15.0, 0.0), head_g, ink);
                if let Some(g) = sent_g {
                    pa.galley(tp + Vec2::new(0.0, head_h + 4.0), g, p.text);
                }
                let nxt = n.next_investigation.trim();
                if !nxt.is_empty() {
                    wrap_label(ui, nxt, px, p.text, inner_w, [0.0; 4]);
                }
                if !n.comparability_warnings.is_empty() {
                    comparability_ui(ui, &n.comparability_warnings, inner_w, p);
                }
                let scope_a = if n.identity_a.span.is_empty() { "Full Trace".to_string() } else { n.identity_a.span.clone() };
                let scope_b = if n.identity_b.span.is_empty() { "Full Trace".to_string() } else { n.identity_b.span.clone() };
                wrap_label(
                    ui,
                    &format!("Baseline: {name_a} · Scope {scope_a}   |   Candidate: {name_b} · Scope {scope_b}"),
                    small,
                    p.muted,
                    inner_w,
                    [0.0; 4],
                );
                if n.cards.significant > 0 || n.small_omitted_count > 0 {
                    wrap_label(
                        ui,
                        "Showing engineering-significant deltas only (small changes omitted)",
                        small,
                        p.muted,
                        inner_w,
                        [0.0; 4],
                    );
                }
            });
        let _ = frame_resp;
    }
}

/// Why the traces may not be comparable.
fn comparability_ui(ui: &mut egui::Ui, warnings: &[String], w: f32, p: &Pal) {
    let px = upx(ui);
    let bg = p.tk.wash(p.tk.sem_warn);
    let (fg, tw) = (readable_on(bg, p.text, 4.5), w - 24.0);
    let title = qt_layout_f(ui, "⚠ Traces may not be directly comparable", semi(px), readable_on(bg, p.tk.sem_warn, 4.5), tw, 0.0);
    let bullets: Vec<_> = warnings.iter().map(|t| qt_layout(ui, &format!("• {t}"), px, fg, tw - 5.0, 0.0)).collect();
    let h = 9.0 + title.size().y + bullets.iter().map(|g| 3.0 + g.size().y).sum::<f32>() + 9.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let pa = ui.painter();
    pa.rect(r, R_MD, bg, Stroke::new(1.0, p.tk.wash_border(p.tk.sem_warn)), StrokeKind::Inside);
    let mut at = r.min + Vec2::new(12.0, 9.0 - qt_text_dy(ui, px));
    for g in std::iter::once(title).chain(bullets) {
        let gh = g.size().y;
        pa.galley(at, g, fg);
        at.y += gh + 3.0;
    }
}

/// The buttons at the bottom; the first one is at the left.
const FOOT: [&str; 6] = ["Export HTML", "Ask AI about this", "Close", "Validate experiment…", "Score vs baseline", "Save baseline"];

/// The height of the buttons at the bottom: two rows where one is too narrow.
fn foot_h(ui: &egui::Ui, w: f32) -> f32 {
    let px = upx(ui);
    let need = FOOT.iter().map(|s| btn_w(ui, px, s) + 8.0).sum::<f32>() + 6.0;
    let h = control_h(px) + 4.0;
    if need > w { 2.0 * h + 4.0 } else { h }
}

/// A note under a table.
fn page_note(ui: &mut egui::Ui, text: &str, p: &Pal) {
    let (w, px) = (ui.available_width(), (upx(ui) * 0.92).round());
    wrap_label(ui, text, px, p.muted, w, [2.0, 4.0, 4.0, 2.0]);
}

/// The search box over a table. Returns true when the text changed.
fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, id: (&str, usize), p: &Pal) -> bool {
    let px = upx(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(380.0), control_h(px)), Sense::hover());
    crate::form::search_at(ui, &p.tk, px, r, egui::Id::unique(id), text, hint).changed()
}

/// Qt QSS scroll bars for the ScrollAreas below: egui keeps the interaction
/// (a 10 px bar, no margins) but draws it in the track colour; the handle
/// is then painted by [`qt_scroll_bars`].
fn qt_scroll_style(ui: &mut egui::Ui) {
    let sc = &mut ui.spacing_mut().scroll;
    sc.floating = false;
    sc.bar_width = 10.0;
    sc.bar_inner_margin = 0.0;
    sc.bar_outer_margin = 0.0;
    sc.handle_min_length = 20.0;
    sc.foreground_color = false;
    let v = ui.visuals_mut();
    v.extreme_bg_color = Color32::TRANSPARENT;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_fill = Color32::TRANSPARENT;
        w.corner_radius = egui::CornerRadius::ZERO;
    }
}

/// `QScrollBar { background: sb_bg; width: 10px }` +
/// `::handle { background: sb_handle; min-height: 20px; border-radius: 4px;
/// margin: 1px }` (hover: `sb_handle_hov`). `per_item` = the row height of
/// a `QListView` in its default `ScrollPerItem` mode, whose scroll range
/// counts items (page step = fully visible items).
fn qt_scroll_bars<R>(ui: &egui::Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, p: &Pal, per_item: Option<f32>) {
    let vp = out.inner_rect;
    let cs = out.content_size;
    let off = out.state.clamped_offset();
    let need = [cs.x > vp.width() + 0.5, cs.y > vp.height() + 0.5];
    let pa = ui.painter();
    let hover = crate::win::pointer(ui);
    for d in 0..2 {
        if !need[d] {
            continue;
        }
        let track = if d == 1 {
            Rect::from_min_max(Pos2::new(vp.right(), vp.top()), Pos2::new(vp.right() + 10.0, vp.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(vp.left(), vp.bottom()), Pos2::new(vp.right(), vp.bottom() + 10.0))
        };
        let inner = track.shrink(2.0);
        let (len, view, content, o) = if d == 1 {
            (inner.height(), vp.height(), cs.y, off.y)
        } else {
            (inner.width(), vp.width(), cs.x, off.x)
        };
        let (page, total) = match per_item {
            Some(ih) => {
                let n = (content / ih).round().max(1.0);
                ((view / ih).floor().clamp(1.0, n), n)
            }
            None => (view, content),
        };
        let hl = (len * page / total).max(18.0).min(len);
        let range = (content - view).max(1.0);
        let pos = (len - hl) * (o / range).clamp(0.0, 1.0);
        let handle = if d == 1 {
            Rect::from_min_size(Pos2::new(inner.left(), inner.top() + pos), Vec2::new(inner.width(), hl))
        } else {
            Rect::from_min_size(Pos2::new(inner.left() + pos, inner.top()), Vec2::new(hl, inner.height()))
        };
        let hot = hover.is_some_and(|h| handle.contains(h));
        pa.rect_filled(handle, 3.0, if hot { p.sb_handle_hov } else { p.sb_handle });
    }
}

/// Beside the text of a cell.
const CELL_PAD: f32 = 10.0;

/// Column widths: Stretch divides the viewport; the Migrations table sizes
/// to contents (header + indicator, widest cell) and stretches the last.
fn column_widths(ui: &egui::Ui, t: &Table, width: f32) -> Vec<f32> {
    let n = t.headers.len().max(1);
    let px = upx(ui);
    let inner = width - 2.0;
    if !t.wide || t.headers.is_empty() {
        // QHeaderView::Stretch: equal whole-pixel sections, the leftover
        // pixels going to the first sections (778 / 4 → 195 195 194 194).
        let total = inner.max(0.0).floor();
        let base = (total / n as f32).floor();
        let rem = (total - base * n as f32) as usize;
        let mut v: Vec<f32> = (0..n).map(|i| base + if i < rem { 1.0 } else { 0.0 }).collect();
        v[n - 1] += inner - total;
        return v;
    }
    let mut v: Vec<f32> = t
        .headers
        .iter()
        // QHeaderView::sectionSizeHint (text + padding + sort indicator).
        .map(|h| adv(ui, h, &semi(px)).ceil() + 38.0)
        .collect();
    for row in &t.cells {
        for (ci, (txt, _)) in row.iter().enumerate().take(n) {
            // sizeHintForColumn: text + item margins.
            v[ci] = v[ci].max(text_w(ui, txt, px).ceil() + 2.0 * CELL_PAD + 1.0);
        }
    }
    let sum: f32 = v.iter().sum();
    if sum < inner {
        v[n - 1] += inner - sum;
    }
    v
}

fn table_min_width(ui: &egui::Ui, t: &Table) -> f32 {
    if !t.wide {
        return 0.0;
    }
    column_widths(ui, t, 0.0).iter().sum::<f32>() + 2.0 + 4.0
}

/// A Qt compare table: header with sort indicator, grid lines, right-aligned
/// value columns, `…` elision, click-to-select and header sorting.
fn table_ui(ui: &mut egui::Ui, t: &mut Table, mode: TMode, p: &Pal, id: &str) {
    let width = ui.available_width().max(table_min_width(ui, t));
    let n_rows = t.visible.len();
    let px = upx(ui);
    let (hdr_h, row_h) = (row_h(px) + 3.0, row_h(px));
    let height = match mode {
        // As high as its rows; without any, it says so.
        TMode::Fit => hdr_h + n_rows.max(1) as f32 * row_h + 1.0,
        TMode::Fixed => FIXED_TABLE_H.min(hdr_h + n_rows.max(1) as f32 * row_h + 1.0),
        TMode::Fill(h) => h,
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // A Fill table whose rows overflow gets a Qt scroll bar inside the frame,
    // beside header and body (the columns stretch over the rest).
    let body_h = height - hdr_h - 1.0;
    let content_h = n_rows as f32 * row_h;
    let sb_w = if matches!(mode, TMode::Fill(_)) && content_h > body_h + 0.5 { 10.0 } else { 0.0 };
    let cols = column_widths(ui, t, width - sb_w);
    let pa = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    pa.rect_filled(rect, R_MD, p.win_base);
    // Header: 26 px band + 1 px separator under the 1 px frame.
    let hdr = Rect::from_min_size(rect.min + Vec2::splat(1.0), Vec2::new(width - 2.0 - sb_w, hdr_h - 2.0));
    pa.rect_filled(
        hdr,
        egui::CornerRadius { nw: 6, ne: if sb_w > 0.0 { 0 } else { 6 }, sw: 0, se: 0 },
        p.mid,
    );
    pa.hline(hdr.x_range(), hdr.bottom() + 0.5, Stroke::new(1.0, p.sep));
    let mut x = hdr.left();
    let mut hdr_click: Option<usize> = None;
    for (ci, h) in t.headers.iter().enumerate() {
        let cw = cols.get(ci).copied().unwrap_or(0.0);
        let cr = Rect::from_min_size(Pos2::new(x, hdr.top()), Vec2::new(cw, hdr.height()));
        let resp = ui.interact(cr, ui.scope_id().with((id, "hdr", ci)), Sense::click());
        let arrow = t.sort_col == Some(ci);
        let avail = cw - 2.0 * CELL_PAD - if arrow { 14.0 } else { 0.0 };
        let label = elide_f(ui, h, semi(px), avail.max(8.0));
        // It stands over the text of its column.
        let left = ci < t.left_cols;
        let ink = if resp.hovered() { p.text } else { p.muted };
        let said = if left { qt_text(ui, &pa, cr.left() + CELL_PAD, cr, egui::Align::Min, &label, semi(px), ink) } else { qt_text(ui, &pa, cr.right() - CELL_PAD, cr, egui::Align::Max, &label, semi(px), ink) };
        if arrow {
            let x = if left { said.right() + 9.0 } else { said.left() - 9.0 };
            crate::notebook_dialog::chevron(&pa, Pos2::new(x, cr.center().y), 8.0, if t.desc { 0.0 } else { 0.5 }, p.accent);
        }
        if resp.clicked() {
            hdr_click = Some(ci);
        }
        x += cw;
    }
    if let Some(ci) = hdr_click {
        t.click_header(ci);
    }
    // Body.
    let body = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, hdr.bottom() + 1.0),
        Pos2::new(rect.right() - 1.0 - sb_w, rect.bottom() - 1.0),
    );
    let paint_rows = |ui: &mut egui::Ui, t: &mut Table, origin: Pos2, clip: Rect| {
        let pa = ui.painter().with_clip_rect(clip);
        let first = (((clip.top() - origin.y) / row_h).floor().max(0.0)) as usize;
        let last = ((((clip.bottom() - origin.y) / row_h).ceil()) as usize).min(t.visible.len());
        let mut clicked: Option<(usize, usize)> = None;
        for vi in first..last {
            let di = t.visible[vi];
            let y = origin.y + vi as f32 * row_h;
            if vi % 2 == 1 {
                pa.rect_filled(Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(cols.iter().sum(), row_h)), 0.0, mix(p.win_base, p.mid, 0.6));
            }
            let mut x = origin.x;
            for (ci, cw) in cols.iter().enumerate() {
                let cr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(*cw, row_h));
                let txt = t.cells[di].get(ci).map(|c| c.0.clone()).unwrap_or_default();
                let selected = t.sel == Some((di, ci));
                if selected {
                    pa.rect_filled(cr, 0.0, p.tk.selected);
                }
                let color = if selected { p.tk.on_selected } else { p.text };
                let left = ci < t.left_cols;
                let shown = elide(ui, &txt, px, cw - 2.0 * CELL_PAD);
                if left {
                    qt_text(ui, &pa, cr.left() + CELL_PAD, cr, egui::Align::Min, &shown, font(px), color);
                } else {
                    qt_text(ui, &pa, cr.right() - CELL_PAD, cr, egui::Align::Max, &shown, font(px), color);
                }
                let resp = ui.interact(cr.intersect(clip), ui.scope_id().with((id, "cell", di, ci)), Sense::click());
                if resp.clicked() {
                    clicked = Some((di, ci));
                }
                if left && t.tips && resp.hovered() {
                    resp.on_hover_text(&txt);
                }
                x += cw;
            }
            if vi + 1 < t.visible.len() {
                pa.hline(origin.x..=x, y + row_h - 0.5, Stroke::new(1.0, mix(p.win_base, p.sep, 0.6)));
            }
        }
        if let Some(c) = clicked {
            t.sel = Some(c);
        }
    };
    if n_rows == 0 {
        qt_text(ui, &pa, body.left() + CELL_PAD, body, egui::Align::Min, "Nothing to show", font(px), p.muted);
    }
    match mode {
        TMode::Fit => {
            let clip = body.intersect(ui.clip_rect());
            paint_rows(ui, t, body.min, clip);
        }
        TMode::Fixed | TMode::Fill(_) => {
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt((id, "body")));
            cui.set_clip_rect(body.intersect(ui.clip_rect()));
            // Our own scroll bar (Fill + overflow): track over header + body.
            let view = body.height();
            let max_off = (content_h - view).max(0.0);
            let mut set_off: Option<f32> = None;
            if sb_w > 0.0 {
                let track = Rect::from_min_max(
                    Pos2::new(rect.right() - 1.0 - sb_w, rect.top() + 1.0),
                    Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
                );
                let inner = track.shrink(2.0);
                let len = inner.height();
                let hl = (len * view / content_h).max(18.0).min(len);
                let pos_of = |o: f32| (len - hl) * if max_off > 0.0 { (o / max_off).clamp(0.0, 1.0) } else { 0.0 };
                let off = t.scroll_y.clamp(0.0, max_off);
                let resp = ui.interact(track, ui.scope_id().with((id, "vsb")), Sense::click_and_drag());
                let handle = Rect::from_min_size(Pos2::new(inner.left(), inner.top() + pos_of(off)), Vec2::new(inner.width(), hl));
                if let Some(pp) = resp.interact_pointer_pos() {
                    if resp.drag_started() || (resp.is_pointer_button_down_on() && t.drag.is_none()) {
                        if handle.contains(pp) {
                            t.drag = Some((pp.y, off));
                        } else if resp.drag_started() || resp.clicked() {
                            // QAbstractSlider page step: one viewport.
                            let o = if pp.y < handle.top() { off - view } else { off + view };
                            set_off = Some(o.clamp(0.0, max_off));
                        }
                    }
                    if let Some((y0, o0)) = t.drag {
                        if len > hl {
                            let o = o0 + (pp.y - y0) * max_off / (len - hl);
                            set_off = Some(o.clamp(0.0, max_off));
                        }
                    }
                }
                if !resp.is_pointer_button_down_on() {
                    t.drag = None;
                }
                let shown = set_off.unwrap_or(off);
                let handle = Rect::from_min_size(Pos2::new(inner.left(), inner.top() + pos_of(shown)), Vec2::new(inner.width(), hl));
                let hot = resp.hovered() && ui.ctx().pointer_hover_pos().is_some_and(|h| handle.contains(h));
                pa.rect_filled(handle, 3.0, if hot || t.drag.is_some() { p.sb_handle_hov } else { p.sb_handle });
            }
            let mut area = egui::ScrollArea::vertical()
                .id_salt((id, "scroll"))
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let Some(o) = set_off {
                area = area.vertical_scroll_offset(o);
            }
            let out = area.show_viewport(&mut cui, |ui, vp| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), content_h.max(1.0)), Sense::hover());
                let clip = Rect::from_min_size(r.min + vp.min.to_vec2(), vp.size()).intersect(ui.clip_rect());
                paint_rows(ui, t, r.min, clip);
            });
            t.scroll_y = out.state.clamped_offset().y;
        }
    }
    pa.rect_stroke(rect, R_MD, Stroke::new(1.0, p.sep), StrokeKind::Inside);
}

#[derive(Clone, Copy, PartialEq)]
enum ChartKind {
    Util,
    P99,
    Summary,
    Heatmap,
}

/// `_CompareBarChart._value_text`: a time in the unit `time_scale`, or percent.
fn value_text(v: f64, time_scale: Option<&str>) -> String {
    match time_scale {
        Some(ts) => btf_core::timefmt::format_time_trim(v, ts),
        None => format!("{}%", py_fmt1(v)),
    }
}

/// `_CompareBarChart.paintEvent`.
fn chart_ui(ui: &mut egui::Ui, kind: ChartKind, title: &str, time_scale: Option<&str>, rows: &[ChartRow], p: &Pal) {
    if rows.is_empty() {
        return;
    }
    let util = kind == ChartKind::Util;
    let n = rows.len() as f32;
    let px = upx(ui);
    let line = label_h(ui, px);
    let (row_step, bar) = if util { (2.0 * line + 8.0, 8.0) } else { (line + 8.0, 10.0) };
    let header_h = 10.0 + line + if util { 6.0 } else { line + 8.0 };
    let h = header_h + n * row_step + 8.0;
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let pa = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    pa.rect(r, R_LG, p.win_base, Stroke::new(1.0, p.sep), StrokeKind::Inside);
    let o = r.min;
    let ink = p.text;
    let muted = p.muted;
    let (base, cand) = trace_colors(&p.tk, p.win_base);
    let pad = 14.0;
    let label_w = 11.0 * px;
    let right_w = if util {
        let texts = rows.iter().flat_map(|r| [r.a, r.b]).map(|v| text_w(ui, &value_text(v.max(0.0), time_scale), px) + 8.0);
        texts.fold(5.0 * px, f32::max)
    } else {
        8.0 * px
    };
    let plot_x = pad + label_w;
    let plot_w = (w - plot_x - right_w - pad).max(40.0);
    let f = font(px);
    let title = match kind {
        ChartKind::Util => title,
        ChartKind::Summary => "Summary changes",
        ChartKind::Heatmap => "Migration Δ",
        ChartKind::P99 => "Response P99 change",
    };
    let mid_of_title = 10.0 + line / 2.0;
    pa.text(o + Vec2::new(pad, mid_of_title), Align2::LEFT_CENTER, title, semi(px), ink);
    let right_label = |text: &str| {
        pa.text(o + Vec2::new(w - pad, mid_of_title), Align2::RIGHT_CENTER, text, f.clone(), muted);
    };
    let left_vc = |x: f32, y: f32, hh: f32, text: &str, c: Color32| {
        pa.text(o + Vec2::new(x, y + hh / 2.0), Align2::LEFT_CENTER, text, f.clone(), c);
    };
    let name = |s: &str| elide(ui, s, px, label_w - 8.0);
    if util {
        right_label("Baseline A · Candidate B");
        let max_v = rows.iter().map(|r| r.a.max(r.b)).fold(f64::NEG_INFINITY, f64::max).max(1.0);
        for (i, row) in rows.iter().enumerate() {
            let y = header_h + i as f32 * row_step;
            left_vc(pad, y, row_step - 4.0, &name(&row.label), ink);
            let a_v = row.a.max(0.0);
            let b_v = row.b.max(0.0);
            let bw = |v: f64| ((plot_w as f64 * v / max_v) as f32).max(2.0);
            for (k, (v, c)) in [(a_v, base), (b_v, cand)].into_iter().enumerate() {
                let y = y + k as f32 * line;
                pa.rect_filled(Rect::from_min_size(o + Vec2::new(plot_x, y + (line - bar) / 2.0), Vec2::new(bw(v), bar)), bar / 2.0, c);
                left_vc(plot_x + plot_w + 8.0, y, line, &value_text(v, time_scale), c);
            }
        }
    } else {
        right_label(if kind == ChartKind::Heatmap { "Δ = A − B" } else { "Candidate B − Baseline A" });
        let val = |r: &ChartRow| match r.cand {
            Some(c) if c != 0.0 => c,
            _ => r.delta,
        };
        let mut max_v = rows.iter().map(|r| val(r).abs()).fold(f64::NEG_INFINITY, f64::max);
        if max_v == 0.0 || !max_v.is_finite() {
            max_v = 1.0;
        }
        let mid = plot_x + plot_w / 2.0;
        let half = plot_w / 2.0;
        let y = 10.0 + line + 2.0;
        left_vc(plot_x, y, line, "Negative Δ", base);
        pa.text(o + Vec2::new(plot_x + plot_w, y + line / 2.0), Align2::RIGHT_CENTER, "Positive Δ", f.clone(), cand);
        let mx = o.x + mid.floor() + 0.5;
        pa.vline(mx, (o.y + header_h)..=(o.y + h - 6.0), Stroke::new(1.0, p.tk.control_border));
        for (i, row) in rows.iter().enumerate() {
            let y = header_h + i as f32 * row_step;
            left_vc(pad, y, row_step, &name(&row.label), ink);
            let c = if row.cand.is_some() { row.cand.unwrap_or(0.0) } else { row.delta };
            let bar_w = (c.abs() / max_v) as f32 * half;
            let color = if c > 0.0 { cand } else { base };
            let x = if c >= 0.0 { mid } else { mid - bar_w };
            pa.rect_filled(Rect::from_min_size(o + Vec2::new(x, y + (row_step - bar) / 2.0), Vec2::new(bar_w.max(2.0), bar)), bar / 2.0, color);
            let mut change = row.change.clone();
            if change.is_empty() && kind == ChartKind::Heatmap {
                let d = row.delta;
                change = if d != 0.0 {
                    format!("{}{}", if d > 0.0 { "+" } else { "−" }, (d.abs() as i64))
                } else {
                    "0".into()
                };
            }
            left_vc(plot_x + plot_w + 8.0, y, row_step, &change, color);
        }
    }
}

/// Python `f"{v:.1f}"` (round-half-even on the binary value, like `format`).
fn py_fmt1(v: f64) -> String {
    format!("{v:.1}")
}

#[cfg(test)]
mod chart_tests {
    use super::*;

    #[test]
    fn time_charts_use_the_unit_of_the_trace() {
        let text = "#version 1.0.0\n#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n150,Core_0,0,T,A[1],0,preempt,\n";
        let trace = Arc::new(btf_core::parser::parse_btf_text(text, &mut |_, _| {}).unwrap());
        let tab = |name: &str| CompareTab { name: name.into(), trace: trace.clone(), range: None };
        let mut dlg = CompareDialog::new();
        dlg.open_with(Some(0), Some(1), 2);
        dlg.refresh(&[tab("a.btf"), tab("b.btf")], &IndexMap::new());
        for (pi, chart) in PAIRED.iter().enumerate() {
            let want = if chart.0 == "top" { "110223.0%" } else { "110.223 ms" };
            assert_eq!(value_text(110_223.0, dlg.chart_time_scale(pi)), want, "{}", chart.0);
        }
        assert_eq!(value_text(12.34, None), "12.3%");
    }
}

#[cfg(test)]
mod sort_tests {
    use super::{stable_sort, SortKey};

    #[test]
    fn a_column_of_numbers_and_texts_sorts() {
        let keys: Vec<SortKey> = (0..200u32)
            .map(|i| {
                let n = i.wrapping_mul(2_654_435_761) >> 20;
                match n % 3 {
                    0 => SortKey::Str(format!("{}x", n % 97)),
                    1 => SortKey::Num(f64::from(n % 1000) - 300.0),
                    _ => SortKey::Num(f64::NAN),
                }
            })
            .collect();
        let mut order: Vec<usize> = (0..keys.len()).collect();
        stable_sort(&mut order, |a, b| keys[a].lt(&keys[b]));
        order.sort();
        assert!(order.into_iter().eq(0..200), "every row once");
    }

    #[test]
    fn equal_rows_keep_their_order() {
        for n in 0..70usize {
            let key = |i: usize| i * 7 % 5;
            let mut order: Vec<usize> = (0..n).collect();
            stable_sort(&mut order, |a, b| key(a) < key(b));
            let mut want: Vec<usize> = (0..n).collect();
            want.sort_by_key(|i| key(*i));
            assert_eq!(order, want);
        }
    }
}

#[cfg(test)]
mod line_tests {
    use super::qt_lines;

    /// Every character is 1 wide.
    fn lines(s: &str, w: f32) -> Option<String> {
        qt_lines(s, w, |p| (1..=p.chars().count()).map(|n| n as f32).collect())
    }

    #[test]
    fn lines_end_where_qt_ends_them() {
        assert_eq!(lines("one two three", 7.0).as_deref(), Some("one two\nthree"));
        assert_eq!(lines("one two three", 6.0).as_deref(), Some("one\ntwo\nthree"), "a space may stick out");
        assert_eq!(lines("a/b cross-core", 10.0).as_deref(), Some("a/b cross-\ncore"), "after a hyphen");
        assert_eq!(lines("path/to/file", 8.0).as_deref(), Some("path/to/\nfile"), "after a slash");
        assert_eq!(lines("x -5 y", 3.0).as_deref(), Some("x\n-5\ny"), "a minus belongs to its number");
        assert_eq!(lines("one\n\ntwo", 5.0).as_deref(), Some("one\n\ntwo"));
        assert_eq!(lines("much-too-longword", 5.0), None, "a word longer than the line");
        assert_eq!(lines("中文字", 2.0), None);
    }
}
