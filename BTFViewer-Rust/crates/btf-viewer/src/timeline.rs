//! Timeline widget: port of `TimelineScene` + `TimelineView`.
//!
//! Both layouts share this code. It works in layout coordinates, where time
//! goes right and rows go down. In the vertical layout the two directions are
//! swapped on the way in (the pointer) and out ([`Ink`]); only text needs a
//! branch of its own.

use crate::measure::{self, Measurement};
use crate::app::ViewCfg;
use crate::doc::*;
use crate::theme::*;
use btf_core::names::*;
use btf_core::plot::misc::{self, TagPrefs};
use btf_core::timefmt::format_time;
use btf_core::{BtfTrace, TaskSegment};
use egui::epaint::TextShape;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CursorIcon, FontId, Galley, Painter, PointerButton, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

pub const MIN_SEG_WIDTH: f32 = 1.0;
pub const STI_MARKER_H: f32 = 3.0;
/// Gap between the end of a turned label and the timeline: 10 px
/// (`LABEL_BOTTOM_MARGIN`) and the 4 px a `QGraphicsTextItem` adds.
const TURNED_LABEL_GAP: f32 = 14.0;

const GRID_STEPS: [i64; 21] = [
    1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 50_000, 100_000,
    200_000, 500_000, 1_000_000, 5_000_000, 10_000_000,
];

/// `_nice_grid_step`
pub fn nice_grid_step(tpp: f64, target_px: f64) -> i64 {
    let ideal = (tpp * target_px).max(1.0);
    if ideal <= *GRID_STEPS.last().unwrap() as f64 {
        return *GRID_STEPS.iter().find(|s| **s as f64 >= ideal).unwrap();
    }
    let mag = 10f64.powf(ideal.log10().floor());
    for mult in [1.0, 2.0, 5.0, 10.0] {
        let step = (mag * mult).round() as i64;
        if step as f64 >= ideal {
            return step.max(1);
        }
    }
    ((mag * 10.0).round() as i64).max(1)
}

/// Elide right with `…` to `max_w` px (Qt `elidedText(ElideRight)`).
pub fn elide(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = TextWrapping {
        max_width: max_w.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    p.layout_job(job)
}

/// Layout coordinates to the screen, and back.
fn turn(vertical: bool, q: Pos2) -> Pos2 {
    if vertical { Pos2::new(q.y, q.x) } else { q }
}

fn turn_rect(vertical: bool, r: Rect) -> Rect {
    Rect { min: turn(vertical, r.min), max: turn(vertical, r.max) }
}

fn turn_shape(s: Shape) -> Shape {
    match s {
        Shape::Vec(v) => Shape::Vec(v.into_iter().map(turn_shape).collect()),
        Shape::LineSegment { points, stroke } => Shape::LineSegment { points: points.map(|q| turn(true, q)), stroke },
        Shape::Path(mut p) => {
            p.points.iter_mut().for_each(|q| *q = turn(true, *q));
            Shape::Path(p)
        }
        other => other,
    }
}

/// A painter for layout coordinates. What it does not define itself (text)
/// comes from the [`Painter`] inside, which wants screen coordinates.
struct Ink {
    p: Painter,
    vertical: bool,
}

impl std::ops::Deref for Ink {
    type Target = Painter;
    fn deref(&self) -> &Painter {
        &self.p
    }
}

impl Ink {
    fn with_clip_rect(&self, r: Rect) -> Self {
        Self { p: self.p.with_clip_rect(turn_rect(self.vertical, r)), vertical: self.vertical }
    }
    fn rect_filled(&self, r: Rect, radius: f32, c: Color32) {
        self.p.rect_filled(turn_rect(self.vertical, r), radius, c);
    }
    fn rect_stroke(&self, r: Rect, radius: f32, s: Stroke, kind: StrokeKind) {
        self.p.rect_stroke(turn_rect(self.vertical, r), radius, s, kind);
    }
    fn circle(&self, c: Pos2, r: f32, fill: Color32, s: Stroke) {
        self.p.circle(turn(self.vertical, c), r, fill, s);
    }
    fn line_segment(&self, points: [Pos2; 2], s: Stroke) {
        self.p.line_segment(points.map(|q| turn(self.vertical, q)), s);
    }
    fn add(&self, s: Shape) {
        self.p.add(if self.vertical { turn_shape(s) } else { s });
    }
    fn extend(&self, v: Vec<Shape>) {
        v.into_iter().for_each(|s| self.add(s));
    }
}

/// Text along the time of the vertical layout, in screen coordinates: `mid`
/// is the middle of the column and `y` where the text starts. Labels run up
/// (`_make_rotated_label`), the text on segments runs down.
fn turned_text(p: &Painter, g: Arc<Galley>, mid: f32, y: f32, up: bool, color: Color32) {
    let quarter = std::f32::consts::FRAC_PI_2;
    let half = g.size().y / 2.0;
    let (x, angle) = if up { (mid - half, -quarter) } else { (mid + half, quarter) };
    // Off the pixel grid, turned letters would be blurred.
    let ppp = p.pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    p.add(TextShape::new(Pos2::new(snap(x), snap(y)), g, color).with_angle(angle));
}

fn text_w(p: &Painter, text: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
}

#[derive(Clone, Debug)]
pub enum RowKind {
    Task {
        mk: String,
    },
    CoreSum {
        core: String,
    },
    CoreSub {
        core: String,
        raw: String,
        sub_idx: usize,
    },
    Sti {
        ch: String,
    },
    Interval {
        id: String,
    },
}

#[derive(Clone, Debug)]
pub struct Row {
    pub kind: RowKind,
    /// Content y of the row top (ruler included, unscrolled).
    pub y: f32,
    pub h: f32,
}

/// The size of a row across the time, and the gap to the next one. Columns
/// have no gap, but are wide enough for a label.
pub fn row_size(vertical: bool, cfg: &ViewCfg) -> (f32, f32) {
    if vertical { ((cfg.row_h + cfg.row_gap).max(26.0), 0.0) } else { (cfg.row_h, cfg.row_gap) }
}

/// Build the row model (`_build_horizontal`, `_build_horizontal_core`,
/// `_build_vertical` and `_build_vertical_core`).
pub fn build_rows(doc: &Doc, cfg: &ViewCfg) -> (Vec<Row>, f32) {
    let t = &doc.trace;
    let (row_h, gap) = row_size(doc.vertical, cfg);
    let stride = row_h + gap;
    let mut rows = Vec::new();
    let mut y = doc.ruler();
    if doc.core_view {
        let tick_mk = task_merge_key("TICK");
        for core in &t.core_names {
            if !doc.core_filter.is_empty() && !doc.core_filter.contains(core) {
                continue;
            }
            rows.push(Row {
                kind: RowKind::CoreSum { core: core.clone() },
                y,
                h: row_h,
            });
            y += stride;
            if doc.expanded_cores.contains(core) {
                let mut sub_idx = 0;
                for raw in t
                    .core_task_order
                    .get(core)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[])
                {
                    let mk = task_merge_key(raw);
                    if mk == tick_mk || task_name_part(raw) == "TICK" {
                        continue;
                    }
                    if doc.task_filter_active() && !doc.task_matches_filter(&mk) {
                        continue;
                    }
                    rows.push(Row {
                        kind: RowKind::CoreSub {
                            core: core.clone(),
                            raw: raw.clone(),
                            sub_idx,
                        },
                        y,
                        h: row_h,
                    });
                    sub_idx += 1;
                    y += stride;
                }
            }
        }
    } else {
        for mk in &t.tasks {
            if !doc.task_matches_filter(mk) {
                continue;
            }
            rows.push(Row {
                kind: RowKind::Task { mk: mk.clone() },
                y,
                h: row_h,
            });
            y += stride;
        }
    }
    if cfg.show_sti {
        let q = doc.legend_filter.trim().to_lowercase();
        for ch in &t.sti_channels {
            if !q.is_empty() {
                let hit = ch.to_lowercase().contains(&q)
                    || t.sti_events_by_target
                        .get(ch)
                        .map(|v| v.iter().any(|e| e.note.to_lowercase().contains(&q)))
                        .unwrap_or(false);
                if !hit {
                    continue;
                }
            }
            let h = if doc.sti_expanded.contains(ch) {
                cfg.sti_waveform_h
            } else if doc.vertical {
                row_h
            } else {
                cfg.sti_row_h
            };
            rows.push(Row {
                kind: RowKind::Sti { ch: ch.clone() },
                y,
                h,
            });
            y += h + gap;
        }
        for id in &t.interval_ids {
            rows.push(Row {
                kind: RowKind::Interval { id: id.clone() },
                y,
                h: row_h,
            });
            y += stride;
        }
    }
    (rows, y)
}

// ------------------------------------------------------------------ LOD

fn bisect_clip<'a>(segs: &'a [TaskSegment], lo: f64, hi: f64) -> &'a [TaskSegment] {
    let n = segs.len();
    let a = segs
        .partition_point(|s| (s.start as f64) < lo)
        .saturating_sub(1);
    let b = (segs.partition_point(|s| (s.start as f64) <= hi) + 1).min(n);
    if a >= b {
        &segs[0..0]
    } else {
        &segs[a..b]
    }
}

fn lod_reduce<'a>(segs: &'a [TaskSegment], doc: &Doc) -> Vec<&'a TaskSegment> {
    let mut out: Vec<&TaskSegment> = Vec::with_capacity(segs.len().min(4096));
    let mut last_col = i64::MIN;
    for s in segs {
        let col = ((s.start as f64 - doc.t0) / doc.tpp).floor() as i64;
        if col == last_col {
            if s.end > out.last().unwrap().end {
                *out.last_mut().unwrap() = s;
            }
        } else {
            out.push(s);
            last_col = col;
        }
    }
    out
}

/// `_visible_segs`
pub fn visible_segs<'a>(
    doc: &Doc,
    raw: &'a [TaskSegment],
    lod: Option<&'a Vec<TaskSegment>>,
    ultra: Option<&'a Vec<TaskSegment>>,
) -> Vec<&'a TaskSegment> {
    let (lo, hi) = doc.visible_range();
    let t = &doc.trace;
    let clipped = if doc.tpp >= t.seg_lod_ultra_timescale_per_px
        && ultra.map(|u| !u.is_empty()).unwrap_or(false)
    {
        bisect_clip(ultra.unwrap(), lo, hi)
    } else if doc.tpp >= t.seg_lod_timescale_per_px && lod.map(|u| !u.is_empty()).unwrap_or(false) {
        bisect_clip(lod.unwrap(), lo, hi)
    } else {
        bisect_clip(raw, lo, hi)
    };
    let mut res = lod_reduce(clipped, doc);
    if res.len() > 512 && doc.tpp >= t.seg_lod_timescale_per_px {
        if let Some(l) = lod {
            if !l.is_empty() {
                res = lod_reduce(bisect_clip(l, lo, hi), doc);
            }
        }
    }
    res
}

pub fn row_segments<'a>(doc: &'a Doc, kind: &RowKind) -> Vec<&'a TaskSegment> {
    let t: &'a BtfTrace = &doc.trace;
    match kind {
        RowKind::Task { mk } => match t.seg_map_by_merge_key.get(mk) {
            Some(raw) => visible_segs(
                doc,
                raw,
                t.seg_lod_by_merge_key.get(mk),
                t.seg_lod_ultra_by_merge_key.get(mk),
            ),
            None => vec![],
        },
        RowKind::CoreSum { core } => match t.core_segs.get(core) {
            Some(raw) => visible_segs(
                doc,
                raw,
                t.core_seg_lod.get(core),
                t.core_seg_lod_ultra.get(core),
            ),
            None => vec![],
        },
        RowKind::CoreSub { core, raw, .. } => {
            match t.core_task_segs.get(core).and_then(|m| m.get(raw)) {
                Some(segs) => visible_segs(
                    doc,
                    segs,
                    t.core_task_seg_lod.get(core).and_then(|m| m.get(raw)),
                    t.core_task_seg_lod_ultra.get(core).and_then(|m| m.get(raw)),
                ),
                None => vec![],
            }
        }
        _ => vec![],
    }
}

// ------------------------------------------------------------------ colours

#[derive(Default)]
pub struct ColorCache {
    key: (bool, bool),
    task: HashMap<String, Color32>,
    blended: HashMap<(String, String), Color32>,
}

impl ColorCache {
    pub fn reset_if(&mut self, dark: bool, cb: bool) {
        if self.key != (dark, cb) {
            self.key = (dark, cb);
            self.task.clear();
            self.blended.clear();
        }
    }
    pub fn task(&mut self, raw: &str) -> Color32 {
        let (d, c) = self.key;
        if let Some(v) = self.task.get(raw) {
            return *v;
        }
        let v = task_color(raw, d, c);
        self.task.insert(raw.to_string(), v);
        v
    }
    pub fn blended(&mut self, raw: &str, core: &str) -> Color32 {
        if let Some(v) = self.blended.get(&(raw.to_string(), core.to_string())) {
            return *v;
        }
        let v = blended_color(self.task(raw), core);
        self.blended.insert((raw.to_string(), core.to_string()), v);
        v
    }
}

// ------------------------------------------------------------------ interaction state

#[derive(Default, Clone)]
pub enum Drag {
    #[default]
    None,
    Pending {
        start: Pos2,
    },
    Pan {
        start: Pos2,
        t0: f64,
        scroll: f32,
    },
    /// Moves once the pointer went a little: a click removes it.
    Cursor {
        idx: usize,
        press: Pos2,
        moves: bool,
    },
    Measure {
        press_ns: f64,
        row: String,
    },
    /// A kept measurement, as it was, and what of it is held. It moves once
    /// the pointer went a little: a click is one on the timeline.
    Held {
        was: Measurement,
        part: measure::Part,
        press: Pos2,
        /// Where that is in the rows, scrolled or not.
        press_row: f32,
        moves: bool,
    },
    /// A bookmark or an annotation.
    Mark {
        id: u64,
        press: Pos2,
        moves: bool,
    },
    Middle {
        press_ns: f64,
    },
    LabelResize {
        start_x: f32,
        start_w: f32,
    },
    VScroll {
        start_y: f32,
        start_scroll: f32,
    },
    HScroll {
        start_x: f32,
        start_t0: f64,
    },
}

#[derive(Default)]
pub struct Interact {
    /// The layout the drag began in.
    vertical: bool,
    pub drag: Drag,
    pub measure_cur: Option<f64>,
    pub middle_cur: Option<f64>,
    pub last_click_cursor: Option<i64>,
    pub ctx_ns: i64,
    pub ctx_seg: Option<TaskSegment>,
    /// The lowest and highest value of the open tag channels, if they have any.
    pub tag_bounds: HashMap<String, Option<(f64, f64)>>,
    pub nav: crate::navigator::Nav,
}

pub enum TlAction {
    AddMark { ns: i64, bookmark: bool },
    ClearAllMarks,
    ClearBookmarks,
    ClearAnnotations,
    ClearMeasurements,
    /// "Ask AI about this event": the segment, and the time clicked on.
    AskAi { seg: TaskSegment, ns: i64 },
    /// "Explain this region with AI", between the cursors.
    ExplainRegion,
    /// "Add region to investigation", between the cursors.
    AddRegion,
    /// The format pill of a tag channel was clicked at `at` (on the screen).
    TagMenu { channel: String, at: Pos2 },
}

/// `_ev_value`: what a tag event shows, None when that is no finite number.
pub(crate) fn tag_value(e: &btf_core::StiEvent, p: &TagPrefs) -> Option<f64> {
    let word = if e.note.is_empty() { &e.event } else { &e.note };
    misc::interpret_tag_bits(btf_core::parser::tag_raw_uint32(word)?, &p.format)
}

/// `_format_rect`: the format pill of a tag row, on the screen. `yt` and `h`
/// are the row's, `x0` and `lw` the name column's.
fn tag_pill(vert: bool, open: bool, yt: f32, h: f32, x0: f32, lw: f32) -> Rect {
    let right = x0 + lw;
    if vert {
        let w = 88f32.min(h - 4.0);
        return Rect::from_min_size(Pos2::new(yt + h - w - 2.0, right - 22.0), Vec2::new(w, 20.0));
    }
    let w = 88f32.min(lw - 8.0);
    let top = yt + h - 22.0 + if open { 0.0 } else { 3.0 };
    Rect::from_min_size(Pos2::new(right - w - 6.0, top), Vec2::new(w, 20f32.min(h - 2.0)))
}

/// Main entry: paint + interact with the timeline inside `rect`.
pub fn show(
    ui: &mut Ui,
    doc: &mut Doc,
    ix: &mut Interact,
    colors: &mut ColorCache,
    tk: &Tokens,
    cfg: &ViewCfg,
    rect: Rect,
) -> Vec<TlAction> {
    let mut actions = Vec::new();
    colors.reset_if(tk.dark, cfg.colorblind);
    let vert = doc.vertical;
    if ix.vertical != vert {
        ix.vertical = vert;
        ix.drag = Drag::None;
    }
    // From here on, layout coordinates.
    let screen = rect;
    let rect = turn_rect(vert, screen);
    let ruler_h = doc.ruler();
    let x0 = rect.left();
    let y0 = rect.top();
    let lw = doc.label_width;
    let at_fit = doc.at_fit();
    let hscroll_h = time_bar(vert, at_fit);
    let canvas = Rect::from_min_max(
        rect.min,
        Pos2::new(
            rect.right() - VSCROLL_W,
            rect.bottom() - hscroll_h,
        ),
    );
    doc.vp_w = canvas.width();
    doc.vp_h = canvas.height();
    doc.update_fit();
    if let Some((lo, hi, sy)) = doc.pending_view.take() {
        // `hi` is the instant under the last pixel.
        let px = f64::from((doc.time_px() - 1.0).max(1.0));
        doc.zoom_to_range(lo, lo + (hi - lo) * (px + 1.0) / px);
        doc.scroll_y = sy;
    }

    let (rows, content_h) = build_rows(doc, cfg);
    let gutter = 12.0;
    // `_finalize_orth_size`
    let total_h = if content_h > canvas.height() - gutter + 0.5 {
        (content_h + gutter).max(canvas.height())
    } else {
        canvas.height()
    };
    let max_scroll = (total_h - canvas.height()).max(0.0);
    if let Some(rv) = doc.reveal.take() {
        use RevealHow as How;
        let how = std::mem::replace(&mut doc.reveal_how, How::Center);
        let (top, bottom) = (doc.scroll_y + ruler_h, doc.scroll_y + canvas.height());
        let row = reveal_row(&rows, &rv, doc).filter(|r| match how {
            How::Center => true,
            How::IfCut => r.y < top || r.y + r.h > bottom,
            How::IfHidden => r.y + r.h <= top || r.y >= bottom,
        });
        if let Some(r) = row {
            doc.scroll_y = r.y + r.h / 2.0 - (ruler_h + canvas.height()) / 2.0;
        }
    }
    doc.scroll_y = doc.scroll_y.clamp(0.0, max_scroll);
    let resp = ui.interact(
        screen,
        ui.scope_id().with("timeline"),
        Sense::click_and_drag(),
    );
    let space = crate::navigator::Space { canvas: turn_rect(vert, canvas), total_h };
    let on_map = matches!(ix.drag, Drag::None) && ix.nav.holds(ui, space.canvas);
    ix.nav.input(ui, doc, &space);
    let sy = doc.scroll_y;
    let row_top = |r: &Row| y0 + r.y - sy;

    let p = Ink { p: ui.painter_at(turn_rect(vert, canvas)), vertical: vert };
    let font = FontId::proportional(cfg.font_px);
    let font_big = crate::notebook_dialog::semi(cfg.font_px + 1.0);
    // Points below the timeline's font size, and the least they may be. The
    // desktop app counts in points: 8 of them are 11 pixels.
    let smaller = |by: f32, least: f32| (((cfg.font_px * 8.0 / 11.0).round() - by).max(least) * 11.0 / 8.0).round_ties_even();
    let font_sm = FontId::proportional(smaller(1.0, 6.0));
    let ts = doc.trace.time_scale.clone();
    let dec = cfg.time_decimals;
    let fmt = |v: f64| format_time(v, &ts, dec);
    let tl_left = x0 + lw;
    let tl_clip = Rect::from_min_max(Pos2::new(tl_left, y0 + ruler_h), canvas.max);
    let pt = p.with_clip_rect(tl_clip);
    let (vlo, vhi) = doc.visible_range();

    // background (row gaps show win_bg)
    p.rect_filled(canvas, 0.0, tk.win_bg);

    // ---------------- row backgrounds
    for r in &rows {
        let yt = row_top(r);
        if yt > canvas.bottom() || yt + r.h + cfg.row_gap < canvas.top() {
            continue;
        }
        let bg_rect = Rect::from_min_size(
            Pos2::new(tl_left, yt),
            Vec2::new(canvas.right() - tl_left, r.h),
        );
        let sep_y = yt + r.h + cfg.row_gap - 1.0;
        let separator = |w: f32, c: Color32| {
            if !vert {
                pt.line_segment([Pos2::new(tl_left, sep_y), Pos2::new(canvas.right(), sep_y)], Stroke::new(w, c));
            }
        };
        match &r.kind {
            RowKind::Task { .. } => {
                let i = rows.iter().position(|q| std::ptr::eq(q, r)).unwrap();
                pt.rect_filled(
                    bg_rect,
                    0.0,
                    if i % 2 == 0 {
                        tk.c_row_even
                    } else {
                        tk.c_row_odd
                    },
                );
                separator(0.5, tk.c_sep);
            }
            RowKind::CoreSum { .. } => {
                pt.rect_filled(bg_rect, 0.0, tk.c_core_sum_bg);
                separator(0.8, tk.c_core_sep);
            }
            RowKind::CoreSub { sub_idx, .. } => {
                pt.rect_filled(
                    bg_rect,
                    0.0,
                    if sub_idx % 2 == 0 {
                        tk.c_core_sub_even
                    } else {
                        tk.c_core_sub_odd
                    },
                );
                separator(0.5, tk.c_core_sub_sep);
            }
            RowKind::Sti { .. } | RowKind::Interval { .. } => {
                pt.rect_filled(bg_rect, 0.0, tk.c_sti_bg);
            }
        }
    }
    // filler below content
    if content_h < total_h {
        if let Some(last) = rows.last() {
            let yt = y0 + content_h - sy;
            if yt < canvas.bottom() {
                // Horizontal goes on with the last row's colour; vertical
                // counts on, in core view without the interval columns.
                let skipped = if doc.core_view { rows.iter().filter(|r| matches!(r.kind, RowKind::Interval { .. })).count() } else { 0 };
                let n = if vert { rows.len() - skipped } else { rows.len() - 1 };
                let c = match &last.kind {
                    k if vert || matches!(k, RowKind::Task { .. }) => {
                        if n % 2 == 0 {
                            tk.c_row_even
                        } else {
                            tk.c_row_odd
                        }
                    }
                    _ => tk.win_bg,
                };
                pt.rect_filled(
                    Rect::from_min_max(Pos2::new(tl_left, yt), canvas.max),
                    0.0,
                    c,
                );
            }
        }
    }

    // ---------------- grid
    let step = nice_grid_step(doc.tpp, 100.0);
    let step_px = step as f64 / doc.tpp;
    let tmin = doc.trace.time_min;
    let tmax = doc.trace.time_max;
    let ns_lo = ((vlo as i64) - step).max(tmin);
    let ns_hi = (vhi as i64) + step;
    let first = tmin + ((ns_lo - tmin).div_euclid(step)) * step;
    let mut ticks = Vec::new();
    let mut t = first;
    while t <= (tmax + step).min(ns_hi) {
        if t >= tmin {
            ticks.push(t);
        }
        t += step;
    }
    if cfg.show_grid && step_px >= 12.0 {
        for &t in &ticks {
            let x = doc.time_to_x(t as f64, x0);
            if x >= tl_left {
                pt.line_segment(
                    [
                        Pos2::new(x, y0 + ruler_h),
                        Pos2::new(x, canvas.bottom()),
                    ],
                    Stroke::new(if vert { 0.5 } else { 0.8 }, mix(tk.c_sep, tk.fg, if tk.dark { 0.1 } else { 0.14 })),
                );
            }
        }
    }

    // ---------------- pointer
    // A drag that began here follows the pointer anywhere. Otherwise the
    // timeline ignores a pointer that is over another window, or that is
    // dragging something else.
    let raw = ui.input(|i| i.pointer.hover_pos());
    let elsewhere = ui.ctx().dragged_id().is_some_and(|d| d != resp.id);
    let under = raw
        .filter(|q| !matches!(ix.drag, Drag::None) || (!elsewhere && crate::win::over(ui, *q)))
        .map(|q| turn(vert, q));
    // On the overview map, only the wheel is still the timeline's.
    let pointer = under.filter(|_| !on_map);
    let raw = raw.map(|q| turn(vert, q));

    // ---------------- segments & row content
    let locked = doc.locked_task.clone();
    let locked_seg = doc.locked_segment.clone();
    let dim = |c: Color32, row_mk: &str| -> Color32 {
        match &locked {
            Some(l) if l != row_mk => with_alpha(c, 45),
            _ => c,
        }
    };
    // Settings → "Highlight segments on label hover".
    let hover_mk = pointer.filter(|q| cfg.hover_highlight && q.x >= x0 && q.x < tl_left && q.y > y0 + ruler_h && q.y < canvas.bottom()).and_then(|q| {
        let row = rows.iter().find(|r| q.y >= row_top(r) && q.y < row_top(r) + r.h)?;
        match &row.kind {
            RowKind::Task { mk } => Some(mk.clone()),
            RowKind::CoreSub { raw, .. } => Some(task_merge_key(raw)),
            _ => None,
        }
    });
    let hover_mk = doc.hover_task.take().or(hover_mk);
    let gap = row_size(vert, cfg).1;
    // Ends far out of view: with a width of millions of pixels the other end
    // would be drawn beside its place.
    let cut = |x1: f32, x2: f32| (x1.max(tl_left - 50.0), x2.min(canvas.right() + 50.0));
    for r in &rows {
        let yt = row_top(r);
        let hl_h = (r.h + gap) * 1.10;
        if yt > canvas.bottom() || yt + r.h < y0 + ruler_h {
            continue;
        }
        match &r.kind {
            RowKind::Task { .. } | RowKind::CoreSum { .. } | RowKind::CoreSub { .. } => {
                let row_mk = match &r.kind {
                    RowKind::Task { mk } => mk.clone(),
                    RowKind::CoreSub { raw, .. } => task_merge_key(raw),
                    _ => String::new(),
                };
                let is_sum = matches!(r.kind, RowKind::CoreSum { .. });
                // core summary rows hide their segments while a task filter is active
                if is_sum && doc.task_filter_active() {
                    continue;
                }
                let row_color = match &r.kind {
                    RowKind::Task { mk } => colors.task(
                        doc.trace
                            .task_repr
                            .get(mk)
                            .map(|s| s.as_str())
                            .unwrap_or(mk),
                    ),
                    RowKind::CoreSub { raw, .. } => colors.task(raw),
                    _ => Color32::GRAY,
                };
                let whole_locked =
                    !is_sum && locked.as_deref() == Some(row_mk.as_str()) && locked_seg.is_none();
                let marked = !is_sum && hover_mk.as_deref() == Some(row_mk.as_str());
                // Both at once draw twice, as in Python.
                for _ in 0..usize::from(whole_locked) + usize::from(marked) {
                    let rr = Rect::from_min_size(
                        Pos2::new(tl_left, yt),
                        Vec2::new(canvas.right() - tl_left, r.h),
                    );
                    pt.rect_filled(rr, 0.0, with_alpha(row_color, 35));
                    pt.rect_stroke(
                        rr,
                        0.0,
                        Stroke::new(1.0, lighter(row_color, 160.0)),
                        StrokeKind::Inside,
                    );
                }
                let segs = row_segments(doc, &r.kind);
                let (dy, h) = if is_sum && !vert {
                    (2.0, r.h - 4.0)
                } else {
                    (1.0, r.h - 2.0)
                };
                let mut label_slots: Vec<Rect> = Vec::new();
                for s in &segs {
                    let x1 = doc.time_to_x(s.start as f64, x0);
                    let x2 = doc.time_to_x(s.end as f64, x0).max(x1 + MIN_SEG_WIDTH);
                    if x1 > canvas.right() || x2 < tl_left {
                        continue;
                    }
                    let (x1, x2) = cut(x1, x2);
                    let w = x2 - x1;
                    let base = match &r.kind {
                        RowKind::Task { .. } => colors.blended(&s.task, &s.core),
                        _ => colors.task(&s.task),
                    };
                    let fill = if is_sum { base } else { dim(base, &row_mk) };
                    let mut rc = Rect::from_min_size(Pos2::new(x1, yt + dy), Vec2::new(w, h));
                    let highlighted = !is_sum
                        && (whole_locked
                            || locked_seg
                                .as_ref()
                                .map(|k| {
                                    k.mk == row_mk
                                        && k.start == s.start
                                        && k.end == s.end
                                        && k.core == *s.core
                                })
                                .unwrap_or(false));
                    // Only wide bars have room for round corners.
                    let round = if w > 8.0 { 2.5 } else { 0.0 };
                    if highlighted {
                        let c = rc.center().y;
                        rc = Rect::from_min_max(
                            Pos2::new(rc.left(), c - hl_h / 2.0),
                            Pos2::new(rc.right(), c + hl_h / 2.0),
                        );
                        pt.rect_filled(rc, round, fill);
                        pt.rect_stroke(
                            rc,
                            round,
                            Stroke::new(2.5, complementary(row_color)),
                            StrokeKind::Middle,
                        );
                    } else {
                        pt.rect_filled(rc, round, fill);
                        pt.rect_stroke(
                            rc,
                            round,
                            Stroke::new(0.7, darker(base, 130.0)),
                            StrokeKind::Middle,
                        );
                    }
                    if !is_sum {
                        label_slots
                            .push(Rect::from_min_size(Pos2::new(x1, yt + dy), Vec2::new(w, h)));
                    }
                }
                // task create marker (task view)
                if let RowKind::Task { mk } = &r.kind {
                    if let Some(ct) = doc.trace.task_create_times.get(mk) {
                        let x = doc.time_to_x(*ct as f64, x0);
                        if x >= tl_left && x <= canvas.right() {
                            pt.line_segment(
                                [Pos2::new(x, yt), Pos2::new(x, yt + r.h)],
                                Stroke::new(1.0, row_color),
                            );
                        }
                    }
                }
                // priority boost bands
                if doc.trace.has_priority_instrumentation && !is_sum {
                    if let Some(eps) = doc.trace.priority_episodes_by_mk.get(&row_mk) {
                        let thick = (r.h * 0.30).floor().max(3.0);
                        let by = yt + r.h - thick;
                        for ep in eps {
                            if ep.stop_ns as f64 <= vlo || ep.start_ns as f64 >= vhi {
                                continue;
                            }
                            let t1 = (ep.start_ns as f64).max(vlo);
                            let t2 = (ep.stop_ns as f64).min(vhi);
                            let x = doc.time_to_x(t1, x0);
                            let w = ((t2 - t1) / doc.tpp) as f32;
                            if w < 0.5 {
                                continue;
                            }
                            let base = if ep.inversion_suspect {
                                hex(0xE74C3C)
                            } else {
                                hex(0xF39C12)
                            };
                            let rr = Rect::from_min_size(Pos2::new(x, by), Vec2::new(w, thick));
                            pt.rect_filled(
                                rr,
                                0.0,
                                with_alpha(base, if tk.dark { 184 } else { 133 }),
                            );
                            if w >= 4.0 {
                                pt.rect_stroke(
                                    rr.shrink(0.5),
                                    0.0,
                                    Stroke::new(1.0, base),
                                    StrokeKind::Middle,
                                );
                            }
                        }
                    }
                }
                // inline labels
                if !is_sum && !label_slots.is_empty() {
                    let txt = match &r.kind {
                        RowKind::Task { mk } => doc.row_label(mk, true),
                        RowKind::CoreSub { raw, .. } => doc.row_label(raw, false),
                        _ => String::new(),
                    };
                    let f = font_sm.clone();
                    let adv = text_w(&pt, &txt, &f) + 4.0;
                    let dots = text_w(&pt, "…", &f);
                    let mut drawn = false;
                    let mut best: Option<(f32, Rect)> = None;
                    for rs in &label_slots {
                        let vis = rs.intersect(tl_clip);
                        if vis.width() <= 0.0 {
                            continue;
                        }
                        if vert {
                            // No short form here: a segment too small for
                            // more than "…" has no text.
                            drawn = true;
                            let (at, room) = (vis.left() + 2.0, vis.width() - 4.0);
                            if room <= 0.0 || (room < adv && room.floor() - 4.0 < dots) {
                                continue;
                            }
                            let g = if room >= adv {
                                pt.layout_no_wrap(txt.clone(), f.clone(), Color32::WHITE)
                            } else {
                                elide(&pt, &txt, f.clone(), Color32::WHITE, room.floor() - 4.0)
                            };
                            if g.rows.first().is_some_and(|r| r.text() != "…") {
                                turned_text(&pt, g, vis.center().y, at, false, Color32::WHITE);
                            }
                            continue;
                        }
                        let tx = (vis.left() + 2.0).max(tl_left);
                        let tw = vis.right() - 2.0 - tx;
                        if tw <= 4.0 {
                            continue;
                        }
                        if best.map(|b| tw > b.0).unwrap_or(true) {
                            best = Some((
                                tw,
                                Rect::from_min_size(
                                    Pos2::new(tx, vis.top()),
                                    Vec2::new(tw, vis.height()),
                                ),
                            ));
                        }
                        if tw < adv && tw.floor() - 4.0 < dots {
                            // `elidedText` gives "" when not even "…" fits:
                            // nothing to see, but it counts as drawn.
                            drawn = true;
                            continue;
                        }
                        let g = if tw >= adv {
                            pt.layout_no_wrap(txt.clone(), f.clone(), Color32::WHITE)
                        } else {
                            elide(&pt, &txt, f.clone(), Color32::WHITE, tw.floor() - 4.0)
                        };
                        if g.rows.first().map(|r| r.text() == "…").unwrap_or(false)
                            || g.size().x < 1.0
                        {
                            continue;
                        }
                        let ty = vis.center().y - g.size().y / 2.0;
                        pt.galley(Pos2::new(tx, ty), g, Color32::WHITE);
                        drawn = true;
                    }
                    if !drawn {
                        if let Some((tw, br)) = best {
                            if tw >= 8.0 {
                                let mw = text_w(&pt, "M", &f).max(1.0);
                                let n = (((tw - 2.0) / mw).floor() as usize).max(1);
                                let s: String = txt.chars().take(n).collect();
                                pt.text(
                                    Pos2::new(br.left(), br.center().y),
                                    Align2::LEFT_CENTER,
                                    s,
                                    f.clone(),
                                    Color32::WHITE,
                                );
                            }
                        }
                    }
                }
            }
            RowKind::Sti { ch } => {
                let Some(evs) = doc.trace.sti_events_by_target.get(ch) else {
                    continue;
                };
                let starts = doc.trace.sti_starts_by_target.get(ch);
                let (a, b) = match starts {
                    Some(st) => (
                        st.partition_point(|t| (*t as f64) < vlo).saturating_sub(1),
                        (st.partition_point(|t| (*t as f64) <= vhi) + 1).min(evs.len()),
                    ),
                    None => (0, evs.len()),
                };
                let evs = &evs[a..b.max(a)];
                if doc.sti_expanded.contains(ch) {
                    // waveform; in the vertical layout high values are right
                    let top = yt + 4.0;
                    let bot = yt + r.h - 4.0;
                    let ch_h = (bot - top).max(1.0);
                    let prefs = misc::tag_chart_preferences(&doc.trace, ch);
                    let bounds = *ix.tag_bounds.entry(ch.clone()).or_insert_with(|| {
                        let vals: Vec<f64> = doc.trace.sti_events_by_target[ch].iter().filter_map(|e| tag_value(e, &prefs)).collect();
                        (!vals.is_empty()).then(|| misc::tag_axis_bounds(&vals, &prefs))
                    });
                    let Some((lo, hi)) = bounds else { continue };
                    let base = misc::tag_transform(lo, &prefs);
                    let range = misc::tag_transform(hi, &prefs) - base;
                    let axis = with_alpha(tk.fg, 40);
                    for yy in [top, bot] {
                        pt.extend(Shape::dashed_line(
                            &[Pos2::new(tl_left, yy), Pos2::new(canvas.right(), yy)],
                            Stroke::new(0.5, axis),
                            3.0,
                            3.0,
                        ));
                    }
                    let tc = tk.fg_dim;
                    let f8 = FontId::proportional(10.0);
                    // Text, its place and its anchor.
                    let notes = if vert {
                        let end = canvas.right() - 16.0;
                        [
                            (misc::format_tag_value(lo), Pos2::new(top, end), Align2::LEFT_TOP),
                            (misc::format_tag_value(hi), Pos2::new(bot, end), Align2::RIGHT_TOP),
                        ]
                    } else {
                        [
                            (misc::format_tag_value(hi), Pos2::new(canvas.right() - 4.0, top), Align2::RIGHT_TOP),
                            (misc::format_tag_value(lo), Pos2::new(canvas.right() - 4.0, bot), Align2::RIGHT_BOTTOM),
                        ]
                    };
                    for (s, at, anchor) in notes {
                        pt.text(at, anchor, s, f8.clone(), tc);
                    }
                    let pts: Vec<Pos2> = evs
                        .iter()
                        .filter_map(|e| {
                            let v = tag_value(e, &prefs)?;
                            let up = ((misc::tag_transform(v, &prefs) - base) / range) as f32 * ch_h;
                            Some(Pos2::new(doc.time_to_x(e.time as f64, x0), if vert { top + up } else { bot - up }))
                        })
                        .collect();
                    if pts.len() > 1 {
                        let line: Vec<Pos2> = if cfg.sti_step {
                            let mut v = vec![pts[0]];
                            for w in pts.windows(2) {
                                v.push(Pos2::new(w[1].x, w[0].y));
                                v.push(w[1]);
                            }
                            v
                        } else {
                            pts.clone()
                        };
                        // The vertical chart goes on to the end of the trace.
                        let end = line.last().filter(|q| vert && q.x < canvas.right()).map(|q| Pos2::new(canvas.right(), q.y));
                        let line = line.into_iter().chain(end).collect();
                        pt.add(Shape::line(line, Stroke::new(1.5, tk.accent_ui)));
                    }
                    for q in &pts {
                        pt.circle(
                            *q,
                            2.5,
                            tk.accent_ui,
                            Stroke::new(0.5, tk.c_sti_bg),
                        );
                    }
                } else {
                    let axis = yt + r.h / 2.0;
                    let h = STI_MARKER_H;
                    for e in evs {
                        let x = doc.time_to_x(e.time as f64, x0);
                        if x < tl_left - 3.0 || x > canvas.right() + 3.0 {
                            continue;
                        }
                        let c = sti_color(&e.note);
                        let pts = if &*e.note == "take_mutex" {
                            vec![
                                Pos2::new(x, axis + h),
                                Pos2::new(x + 2.0, axis - h),
                                Pos2::new(x - 2.0, axis - h),
                            ]
                        } else {
                            vec![
                                Pos2::new(x, axis - h),
                                Pos2::new(x + 2.0, axis + h),
                                Pos2::new(x - 2.0, axis + h),
                            ]
                        };
                        pt.add(Shape::convex_polygon(
                            pts,
                            c,
                            Stroke::new(0.5, darker(c, 150.0)),
                        ));
                    }
                }
            }
            RowKind::Interval { id } => {
                let col = interval_color(id);
                if let Some(insts) = doc.trace.interval_instances_culled_by_id.get(id) {
                    for inst in insts {
                        if inst.start_ns as f64 >= vhi {
                            break;
                        }
                        if (inst.stop_ns as f64) <= vlo {
                            continue;
                        }
                        let x1 = doc.time_to_x(inst.start_ns as f64, x0).floor();
                        let x2 = doc.time_to_x(inst.stop_ns as f64, x0).ceil();
                        let (x1, x2) = cut(x1, x2);
                        let w = x2 - x1;
                        if w < 0.5 {
                            continue;
                        }
                        let rr =
                            Rect::from_min_size(Pos2::new(x1, yt + 1.0), Vec2::new(w, r.h - 2.0));
                        pt.rect_filled(rr, 0.0, col);
                        if rr.intersect(tl_clip).width() >= 3.0 {
                            pt.rect_stroke(
                                rr,
                                0.0,
                                Stroke::new(1.25, darker(col, 145.0)),
                                StrokeKind::Middle,
                            );
                        }
                    }
                }
                if let Some(m) = doc.trace.interval_marker_by_id.get(id) {
                    let a = m.times.partition_point(|t| (*t as f64) < vlo);
                    let b = m.times.partition_point(|t| (*t as f64) <= vhi);
                    for (t, is_start) in &m.events[a..b.max(a)] {
                        let xi = doc.time_to_x(*t as f64, x0).round() + 0.5;
                        if *is_start {
                            pt.line_segment(
                                [Pos2::new(xi, yt + 1.0), Pos2::new(xi, yt + r.h - 1.0)],
                                Stroke::new(1.0, darker(col, 155.0)),
                            );
                        } else {
                            pt.extend(Shape::dashed_line(
                                &[Pos2::new(xi, yt + 1.0), Pos2::new(xi, yt + r.h - 1.0)],
                                Stroke::new(1.0, lighter(col, 118.0)),
                                3.0,
                                2.0,
                            ));
                        }
                    }
                }
            }
        }
    }

    // ---------------- ruler (pinned)
    let ruler = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), ruler_h));
    p.rect_filled(ruler, 0.0, tk.c_ruler_bg);
    let pr = p.with_clip_rect(Rect::from_min_max(
        Pos2::new(tl_left, y0),
        Pos2::new(canvas.right(), y0 + ruler_h),
    ));
    for &t in &ticks {
        let x = doc.time_to_x(t as f64, x0);
        if vert {
            pr.line_segment([Pos2::new(x, y0 + ruler_h - 6.0), Pos2::new(x, y0 + ruler_h)], Stroke::new(1.0, tk.tb_disabled));
            pr.text(Pos2::new(y0 + 2.0, x - 2.0), Align2::LEFT_TOP, format_time(t as f64, &ts, 3), font.clone(), tk.c_header_txt);
            continue;
        }
        // A label may begin left of the axis.
        pr.line_segment(
            [Pos2::new(x, y0 + 34.0), Pos2::new(x, y0 + 40.0)],
            Stroke::new(1.0, tk.tb_disabled),
        );
        pr.text(
            Pos2::new(x + 2.0, y0 + 2.0),
            Align2::LEFT_TOP,
            format_time(t as f64, &ts, 3),
            font.clone(),
            tk.c_header_txt,
        );
    }
    // TICK band
    let tick_mk = task_merge_key("TICK");
    let has_tick = doc.trace.seg_map_by_merge_key.contains_key(&tick_mk)
        || !doc.trace.tick_sti_times.is_empty();
    let (band_y, band_h) = if vert { (ruler_h - 18.0, 14.0) } else { (30.0, 8.0) };
    if has_tick {
        if let Some(segs) = doc.trace.seg_map_by_merge_key.get(&tick_mk) {
            for s in visible_segs(
                doc,
                segs,
                doc.trace.seg_lod_by_merge_key.get(&tick_mk),
                doc.trace.seg_lod_ultra_by_merge_key.get(&tick_mk),
            ) {
                let x = doc.time_to_x(s.start as f64, x0);
                pr.rect_filled(
                    Rect::from_min_size(Pos2::new(x - 0.5, y0 + band_y), Vec2::new(2.0, band_h)),
                    0.0,
                    TICK_COLOR,
                );
            }
        }
        let tt = &doc.trace.tick_sti_times;
        let a = tt.partition_point(|t| (*t as f64) < vlo).saturating_sub(1);
        let b = (tt.partition_point(|t| (*t as f64) <= vhi) + 1).min(tt.len());
        let mut last_x = f32::NEG_INFINITY;
        for t in &tt[a..b.max(a)] {
            let x = doc.time_to_x(*t as f64, x0);
            if x - last_x < 0.5 {
                continue;
            }
            last_x = x;
            pr.rect_filled(
                Rect::from_min_size(Pos2::new(x - 0.5, y0 + band_y), Vec2::new(2.0, band_h)),
                0.0,
                TICK_COLOR,
            );
        }
    }

    // ---------------- measurements
    // The kept ones, and the one being drawn on top of them.
    let draft = match (&ix.drag, ix.measure_cur) {
        (Drag::Measure { press_ns, row }, Some(cur)) => Some(Measurement {
            id: 0,
            ns: press_ns.min(cur).round() as i64,
            end: press_ns.max(cur).round() as i64,
            label: String::new(),
            row: row.clone(),
        }),
        _ => None,
    };
    let mut kept: Vec<measure::Shown> = vec![];
    if draft.is_some() || !doc.measurements.is_empty() {
        let by_key = measure::Rows::new(&rows);
        let view = measure::View { vertical: vert, lo: tl_left, hi: canvas.right(), rows_from: y0 + ruler_h };
        for (list, is_kept) in [(doc.measurements.as_slice(), true), (draft.as_slice(), false)] {
            let texts: Vec<_> = list
                .iter()
                .map(|m| p.layout_no_wrap(measure::badge_text(fmt((m.end - m.ns) as f64), &m.label), crate::notebook_dialog::semi(cfg.font_px), Color32::BLACK))
                .collect();
            let items: Vec<_> = list
                .iter()
                .zip(&texts)
                .map(|(m, g)| measure::Item {
                    lo: doc.time_to_x(m.ns as f64, x0),
                    hi: doc.time_to_x(m.end as f64, x0),
                    badge: (g.size() + Vec2::new(12.0, 4.0)).ceil(),
                    row: by_key.find(&m.row, &doc.trace).map(|r| row_top(r) + r.h / 2.0),
                })
                .collect();
            let placed = measure::place(&items, &view);
            if is_kept {
                kept.extend(list.iter().zip(&items).zip(&placed).filter_map(|((m, it), at)| Some(measure::Shown { id: m.id, lo: it.lo, hi: it.hi, at: (*at)? })));
            }
            let shown = || items.iter().zip(&placed).filter_map(|(it, at)| Some((it, (*at)?)));
            for (it, at) in shown() {
                // Ends far out of view: a line of millions of pixels draws badly.
                let (a, b) = (it.lo.max(view.lo - 50.0), it.hi.min(view.hi + 50.0));
                pt.line_segment([Pos2::new(a, at.y), Pos2::new(b, at.y)], Stroke::new(1.6, measure::COLOR));
                for (tip, s, on) in [(it.lo, 1.0, a == it.lo), (it.hi, -1.0, b == it.hi)] {
                    if on {
                        let pts = vec![Pos2::new(tip, at.y), Pos2::new(tip + s * 6.0, at.y - 3.0), Pos2::new(tip + s * 6.0, at.y + 3.0)];
                        pt.add(Shape::convex_polygon(pts, measure::COLOR, Stroke::NONE));
                    }
                }
            }
            for ((_, at), g) in shown().zip(texts.iter().zip(&placed).filter(|(_, at)| at.is_some()).map(|(g, _)| g)) {
                pt.rect_filled(at.badge, 4.0, measure::COLOR);
                let r = turn_rect(vert, at.badge);
                pt.galley(r.center() - g.size() / 2.0, g.clone(), Color32::BLACK);
            }
        }
    }

    // ---------------- incident markers, find hits, then marks
    // (`_draw_finding_overlays`, `_draw_find_markers`, `_draw_marks`)
    // The ruler column of the vertical layout covers its part of the lines.
    let line_top = if vert { y0 + ruler_h } else { y0 };
    let full = p.with_clip_rect(Rect::from_min_max(Pos2::new(tl_left, line_top), canvas.max));
    let column = |x: f32| [Pos2::new(x, line_top), Pos2::new(x, canvas.bottom())];
    // Where the vertical layout's labels at the lines must end.
    let scene_end = canvas.right().max(doc.time_to_x(tmax as f64, x0));
    for t in &doc.incident_marks {
        let x = doc.time_to_x(*t, x0);
        if x >= tl_left && x <= canvas.right() {
            full.extend(Shape::dashed_line(&column(x), Stroke::new(cfg.hair, hex(0xC084FC)), 4.0 * cfg.hair, 2.0 * cfg.hair));
        }
    }
    let mut last_x = f32::NEG_INFINITY;
    let first = doc.find_hits.partition_point(|h| (*h as f64) < vlo);
    for ns in &doc.find_hits[first..] {
        let x = doc.time_to_x(*ns as f64, x0);
        if x > canvas.right() {
            break;
        }
        // Hits closer than a quarter pixel look like one line.
        if x >= tl_left && x - last_x >= 0.25 {
            last_x = x;
            full.line_segment(column(x), Stroke::new(cfg.hair, hex(0xFF6B35)));
        }
    }
    let row_h = |f: &FontId| p.fonts_mut(|x| x.row_height(f)).round();
    let mark_h = row_h(&font);
    let mut mark_labels = vec![];
    let mut mark_flags = vec![];
    for (i, m) in doc.all_marks().iter().enumerate() {
        let x = doc.time_to_x(m.ns as f64, x0);
        let mut short: String = m.label.chars().take(24).collect();
        if m.label.chars().count() > 24 {
            short.push('…');
        }
        let g = p.layout_no_wrap(short, font.clone(), Color32::BLACK);
        let tw = g.size().x;
        let reach = if vert { mark_h + 3.0 } else { tw + 5.0 };
        if x + reach < tl_left || x - 4.0 > canvas.right() {
            continue;
        }
        let color = if m.bookmark { hex(0xFFD700) } else { hex(0xFF8C00) };
        if m.bookmark {
            full.line_segment(column(x), Stroke::new(1.2, color));
        } else {
            full.extend(Shape::dashed_line(&column(x), Stroke::new(1.0, color), 4.0, 2.0));
        }
        if vert {
            // The flags are under the ruler column.
            let at = Pos2::new(y0 + ruler_h + 4.0 + (i % 3) as f32 * (tw + 6.0), x + 2.0);
            full.p.rect_filled(Rect::from_min_size(at - Vec2::new(2.0, 1.0), Vec2::new(tw + 4.0, mark_h + 2.0)), 3.0, color);
            mark_labels.push((at, g));
            continue;
        }
        let lx = if x <= canvas.right() { (x + 3.0).min(canvas.right() - tw - 4.0) } else { x + 3.0 };
        let ly = y0 + 2.0 + ((i % 4) as f32 + 1.0) * (mark_h + 1.0) + ruler_h / 2.0;
        full.rect_filled(Rect::from_min_size(Pos2::new(lx - 2.0, ly - 1.0), Vec2::new(tw + 4.0, mark_h + 2.0)), 3.0, color);
        mark_labels.push((Pos2::new(lx, ly), g));
        let (base, tip) = (y0 + ruler_h - 8.0, y0 + ruler_h - 2.0);
        let mid = (base + tip) / 2.0;
        mark_flags.push(if m.bookmark {
            Shape::convex_polygon(vec![Pos2::new(x - 4.0, base), Pos2::new(x + 4.0, base), Pos2::new(x, tip)], color, Stroke::NONE)
        } else {
            let pts = vec![Pos2::new(x, base), Pos2::new(x + 4.0, mid), Pos2::new(x, tip), Pos2::new(x - 4.0, mid)];
            Shape::convex_polygon(pts, hex(0xFFA500), Stroke::NONE)
        });
    }
    for (at, g) in mark_labels {
        full.galley(at, g, Color32::BLACK);
    }

    // ---------------- hover ghost line
    let over_tl = pointer
        .map(|q| canvas.contains(q) && q.x >= tl_left)
        .unwrap_or(false);
    if over_tl
        && matches!(
            ix.drag,
            Drag::None | Drag::Pending { .. } | Drag::Measure { .. } | Drag::Held { .. }
        )
    {
        doc.hover_ns = pointer.map(|q| doc.x_to_time(q.x, x0) as i64);
    } else if !raw.is_some_and(|q| doc.load_rect.contains(turn(vert, q))) {
        doc.hover_ns = None;
    }
    if let Some(h) = doc.hover_ns {
        let x = doc.time_to_x(h as f64, x0);
        if x >= tl_left && x <= canvas.right() {
            let (c, w) = (with_alpha(tk.accent_ui, 190), 1.0);
            full.extend(Shape::dashed_line(&column(x), Stroke::new(w, c), 3.0, 3.0));
            let hf = FontId::proportional(smaller(1.0, 8.0));
            let txt = fmt(h as f64);
            let tw = text_w(&p, &txt, &hf) + 8.0;
            let th = row_h(&hf);
            let bx = (x - tw / 2.0).min(canvas.right() - tw - 4.0).max(tl_left + 2.0);
            let by = y0 + ruler_h - th - 4.0;
            let (bg, fg) = (tk.accent, tk.on_accent);
            if vert {
                // On the ruler, against the timeline.
                let y = (x - 7.0).min(scene_end - 17.0).max(doc.time_to_x(tmin as f64, x0) - lw + 3.0);
                let badge = Rect::from_min_size(Pos2::new(y0 + ruler_h - 2.0 - tw, y), Vec2::new(tw, 14.0));
                pr.p.rect_filled(badge, 4.0, bg);
                pr.text(badge.right_center() - Vec2::new(2.0, 0.0), Align2::RIGHT_CENTER, txt, hf, fg);
            } else {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(bx, by), Vec2::new(tw, th + 2.0)),
                    4.0,
                    bg,
                );
                p.text(Pos2::new(bx + 4.0, by + 1.0), Align2::LEFT_TOP, txt, hf, fg);
            }
        }
    }

    // ---------------- cursors
    let n_cur = doc.cursors.len();
    let mut order: Vec<(usize, i64)> = doc.cursors.iter().cloned().enumerate().collect();
    order.sort_by_key(|x| x.1);
    let th = row_h(&font_big);
    let halo = if tk.dark {
        rgba(0, 0, 0, 140)
    } else {
        rgba(255, 255, 255, 170)
    };
    let mut prev: Option<i64> = None;
    for (i, ns) in &order {
        let x = doc.time_to_x(*ns as f64, x0);
        if x >= tl_left && x <= canvas.right() {
            full.line_segment(column(x), Stroke::new(2.6, halo));
            full.extend(Shape::dashed_line(
                &column(x),
                Stroke::new(1.2, cursor_color(tk.dark, *i)),
                4.8,
                2.4,
            ));
        }
    }
    full.extend(mark_flags);
    for (oi, (i, ns)) in order.iter().enumerate() {
        let x = doc.time_to_x(*ns as f64, x0);
        let col = cursor_color(tk.dark, *i);
        if vert {
            // The time on the ruler, and the distance from the cursor above
            // beside it on the timeline.
            let y = (x + 2.0).min(scene_end - 16.0);
            let badge = |ink: &Ink, x: f32, pad: f32, txt: String, f: &FontId| {
                let g = ink.layout_no_wrap(txt, f.clone(), text_on(col));
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(g.size().x + pad * 2.0, 14.0));
                ink.p.rect_filled(r, 4.0, col);
                ink.galley(Pos2::new(x + pad, y + 7.0 - g.size().y / 2.0), g, text_on(col));
            };
            badge(&pr, y0 + 2.0, 4.0, format!("C{}: {}", i + 1, fmt(*ns as f64)), &font_big);
            if let Some(pv) = prev {
                badge(&full, y0 + ruler_h + 4.0, 3.0, format!("Δ {}", fmt((ns - pv) as f64)), &font);
            }
            prev = Some(*ns);
            continue;
        }
        if x >= tl_left && x <= canvas.right() {
            let txt = format!("C{}: {}", i + 1, fmt(*ns as f64));
            let g = p.layout_no_wrap(txt, font_big.clone(), text_on(col));
            let tw = g.size().x;
            let lx = (x + 3.0).min(canvas.right() - tw - 4.0);
            let oy = y0 + 2.0 + (*i as f32 + 1.0) * (th + 2.0);
            full.rect_filled(
                Rect::from_min_size(Pos2::new(lx - 2.0, oy - 1.0), Vec2::new(tw + 4.0, th + 2.0)),
                4.0,
                col,
            );
            full.galley(Pos2::new(lx, oy), g, text_on(col));
        }
        if oi > 0 {
            let pv = prev.unwrap();
            let d = ns - pv;
            let txt = format!("Δ {}", fmt(d as f64));
            let g = p.layout_no_wrap(txt, font.clone(), text_on(col));
            let mid = doc.time_to_x(((ns + pv) / 2) as f64, x0);
            let yl = y0 + 2.0 + (n_cur as f32 + 1.0) * (th + 2.0);
            let dw = g.size().x;
            let dh = g.size().y;
            full.rect_filled(
                Rect::from_min_size(
                    Pos2::new(mid - dw / 2.0 - 3.0, yl - 1.0),
                    Vec2::new(dw + 6.0, dh + 2.0),
                ),
                4.0,
                col,
            );
            full.galley(Pos2::new(mid - dw / 2.0, yl), g, text_on(col));
        }
        prev = Some(*ns);
    }
    // `_refresh_find_marker`: the current hit.
    if let Some(fm) = doc.find_marker {
        let x = doc.time_to_x(fm as f64, x0);
        if x >= tl_left && x <= canvas.right() {
            full.extend(Shape::dashed_line(&column(x), Stroke::new(1.5, tk.sem_warn), 1.5, 3.0));
            if !vert {
                let f = crate::notebook_dialog::semi(smaller(1.0, 8.0));
                full.text(Pos2::new((x + 4.0).min(canvas.right() - 36.0), y0 + 2.0), Align2::LEFT_TOP, "Find", f, tk.sem_warn);
            }
        }
    }

    // ---------------- label column
    let lc = Rect::from_min_max(canvas.min, Pos2::new(tl_left, canvas.bottom()));
    p.rect_filled(lc, 0.0, tk.c_label_bg);
    let pl = p.with_clip_rect(Rect::from_min_max(
        Pos2::new(x0, y0 + ruler_h),
        Pos2::new(tl_left, canvas.bottom()),
    ));
    let hover_label_row = pointer
        .filter(|q| lc.contains(*q) && q.y > y0 + ruler_h)
        .and_then(|q| {
            rows.iter()
                .position(|r| q.y >= row_top(r) && q.y < row_top(r) + r.h)
        });
    // Room for the arrow of a core.
    let arrow_w = 14.0;
    for (ri, r) in rows.iter().enumerate() {
        let yt = row_top(r);
        if yt > canvas.bottom() || yt + r.h < y0 + ruler_h {
            continue;
        }
        let yc = yt + r.h / 2.0;
        let hovered = hover_label_row == Some(ri);
        if vert {
            let lr = Rect::from_min_size(Pos2::new(x0, yt), Vec2::new(lw, r.h));
            let is_locked = |mk: &str| locked.as_deref() == Some(mk) && locked_seg.is_none();
            let fill = |lock: bool| match (lock, hovered) {
                (true, _) => tk.selected,
                (_, true) => tk.hover,
                _ => Color32::TRANSPARENT,
            };
            let stripe = |c: Color32| {
                pl.rect_filled(Rect::from_min_size(Pos2::new(tl_left - 4.0, yt + 3.0), Vec2::new(3.0, r.h - 6.0)), 0.0, c);
            };
            // The text with its font and colour, the length it may have and
            // how far above the timeline it starts.
            let mut fold = None;
            let (txt, f, col, room, gap) = match &r.kind {
                RowKind::Task { mk } => {
                    let lock = is_locked(mk);
                    pl.rect_filled(lr, 0.0, fill(lock));
                    let c = if lock { tk.on_selected } else { tk.c_label_txt };
                    let f = if lock { crate::notebook_dialog::semi(cfg.font_px) } else { font.clone() };
                    (doc.row_label(mk, true), f, c, lw - 14.0, TURNED_LABEL_GAP)
                }
                RowKind::CoreSum { core } => {
                    pl.rect_filled(lr, 0.0, tk.c_core_hdr_bg);
                    if hovered {
                        pl.rect_filled(lr, 0.0, tk.hover);
                    }
                    fold = Some(doc.expanded_cores.contains(core));
                    (core.clone(), font.clone(), tk.c_core_arrow, lw - 14.0, TURNED_LABEL_GAP)
                }
                RowKind::CoreSub { raw, .. } => {
                    let lock = is_locked(&task_merge_key(raw));
                    pl.rect_filled(lr, 0.0, fill(lock));
                    let c = colors.task(raw);
                    stripe(c);
                    let f = if lock { crate::notebook_dialog::semi(cfg.font_px) } else { font.clone() };
                    (doc.row_label(raw, false), f, if lock { tk.on_selected } else { tk.c_core_sub_lbl }, f32::INFINITY, TURNED_LABEL_GAP)
                }
                RowKind::Sti { ch } => {
                    if hovered {
                        pl.rect_filled(lr, 0.0, tk.hover);
                    }
                    if is_tag_sti_channel(ch) {
                        let exp = doc.sti_expanded.contains(ch);
                        let pill = tag_pill(true, exp, yt, r.h, x0, lw);
                        crate::tag_menu::paint_pill(&pl.p, tk, pill, &crate::tag_menu::button_text(&doc.trace, ch));
                        // The name stands above the pill.
                        fold = Some(exp);
                        (misc::tag_alias_or(ch, &doc.trace), font.clone(), tk.c_sti_lbl, lw - 38.0, TURNED_LABEL_GAP + 24.0)
                    } else {
                        (ch.clone(), font.clone(), tk.c_sti_lbl, lw - 14.0, TURNED_LABEL_GAP)
                    }
                }
                RowKind::Interval { id } => {
                    let c = interval_color(id);
                    stripe(c);
                    (format!("Interval {id}"), font.clone(), c, lw - 14.0, TURNED_LABEL_GAP)
                }
            };
            let mark = if fold.is_some() { 16.0 } else { 0.0 };
            if let Some(open) = fold {
                crate::notebook_dialog::chevron(&pl.p, turn(true, Pos2::new(tl_left - gap - 4.0, yc)), 9.0, if open { 0.0 } else { 0.75 }, tk.fg_dim);
            }
            turned_text(&pl, elide(&pl, &txt, f, col, room - mark), yc, tl_left - gap - mark, true, col);
            continue;
        }
        match &r.kind {
            RowKind::Task { mk } => {
                let lr = Rect::from_min_size(Pos2::new(x0, yt), Vec2::new(lw, r.h));
                let is_locked = locked.as_deref() == Some(mk.as_str()) && locked_seg.is_none();
                if is_locked {
                    pl.rect_filled(lr, 0.0, tk.selected);
                } else if hovered {
                    pl.rect_filled(lr, 0.0, tk.hover);
                }
                let (col, f) = if is_locked { (tk.on_selected, crate::notebook_dialog::semi(cfg.font_px)) } else { (tk.c_label_txt, font.clone()) };
                let g = elide(&pl, &doc.row_label(mk, true), f, col, lw - 18.0);
                pl.galley(Pos2::new(x0 + 10.0, yc - g.size().y / 2.0), g, col);
            }
            RowKind::CoreSum { core } => {
                let lr = Rect::from_min_size(Pos2::new(x0, yt), Vec2::new(lw, r.h));
                pl.rect_filled(lr, 0.0, tk.c_core_hdr_bg);
                if hovered {
                    pl.rect_filled(
                        lr,
                        0.0,
                        tk.hover,
                    );
                }
                let exp = doc.expanded_cores.contains(core);
                crate::notebook_dialog::chevron(&pl.p, Pos2::new(x0 + 13.0, yc), 9.0, if exp { 0.0 } else { 0.75 }, tk.c_core_arrow);
                pl.circle_filled(
                    Pos2::new(x0 + arrow_w + 11.0, yc),
                    5.0,
                    core_color(core, tk.dark, cfg.colorblind),
                );
                let util_w = text_w(&pl, "100%", &font_sm) + 8.0;
                let g = elide(
                    &pl,
                    core,
                    font.clone(),
                    tk.c_core_lbl,
                    lw - (arrow_w + 20.0) - 4.0 - util_w,
                );
                pl.galley(
                    Pos2::new(x0 + arrow_w + 20.0, yc - g.size().y / 2.0),
                    g,
                    tk.c_core_lbl,
                );
                let util = doc.trace.core_util_pct.get(core).copied().unwrap_or(0.0);
                pl.text(
                    Pos2::new(x0 + lw - util_w + 4.0, yc),
                    Align2::LEFT_CENTER,
                    format!("{:.0}%", util),
                    font_sm.clone(),
                    readable_on(tk.c_core_hdr_bg, tk.sem_ok, 4.5),
                );
            }
            RowKind::CoreSub { raw, .. } => {
                let mk = task_merge_key(raw);
                let lr = Rect::from_min_size(Pos2::new(x0, yt), Vec2::new(lw, r.h));
                let is_locked = locked.as_deref() == Some(mk.as_str()) && locked_seg.is_none();
                if is_locked {
                    pl.rect_filled(lr, 0.0, tk.selected);
                } else if hovered {
                    pl.rect_filled(lr, 0.0, tk.hover);
                }
                let rc = colors.task(raw);
                pl.rect_filled(
                    Rect::from_min_size(Pos2::new(x0 + 26.0, yt + 3.0), Vec2::new(3.0, r.h - 6.0)),
                    1.5,
                    rc,
                );
                let col = if is_locked {
                    tk.on_selected
                } else {
                    tk.c_core_sub_lbl
                };
                let g = elide(
                    &pl,
                    &doc.row_label(raw, false),
                    font.clone(),
                    col,
                    lw - 37.0,
                );
                pl.galley(Pos2::new(x0 + 33.0, yc - g.size().y / 2.0), g, col);
            }
            RowKind::Sti { ch } => {
                let lr = Rect::from_min_size(Pos2::new(x0, yt), Vec2::new(lw, r.h));
                if hovered {
                    pl.rect_filled(lr, 0.0, tk.hover);
                }
                if is_tag_sti_channel(ch) {
                    let exp = doc.sti_expanded.contains(ch);
                    crate::notebook_dialog::chevron(&pl.p, Pos2::new(x0 + 13.0, yc), 9.0, if exp { 0.0 } else { 0.75 }, tk.fg_dim);
                    let g = elide(
                        &pl,
                        &misc::tag_alias_or(ch, &doc.trace),
                        font.clone(),
                        tk.c_sti_lbl,
                        (if exp { lw - 8.0 } else { lw - 98.0 }) - 22.0,
                    );
                    pl.galley(Pos2::new(x0 + 22.0, yc - g.size().y / 2.0), g, tk.c_sti_lbl);
                    let pill = tag_pill(false, exp, yt, r.h, x0, lw);
                    crate::tag_menu::paint_pill(&pl.p, tk, pill, &crate::tag_menu::button_text(&doc.trace, ch));
                } else {
                    let g = elide(&pl, ch, font.clone(), tk.c_sti_lbl, lw - 18.0);
                    pl.galley(Pos2::new(x0 + 10.0, yc - g.size().y / 2.0), g, tk.c_sti_lbl);
                }
            }
            RowKind::Interval { id } => {
                let c = interval_color(id);
                let sw = Rect::from_min_size(Pos2::new(x0 + 10.0, yc - 5.0), Vec2::splat(10.0));
                pl.rect_filled(sw, 3.0, c);
                let g = elide(
                    &pl,
                    &format!("Interval {id}"),
                    font.clone(),
                    tk.c_sti_lbl,
                    lw - 32.0,
                );
                pl.galley(Pos2::new(x0 + 26.0, yc - g.size().y / 2.0), g, tk.c_sti_lbl);
            }
        }
    }
    // corner
    let corner = Rect::from_min_size(canvas.min, Vec2::new(lw, ruler_h));
    p.rect_filled(corner, 0.0, tk.c_corner_bg);
    // Only the task view labels the band, and only for a TICK task (not for
    // tick events); the core view leaves room for the band without a label.
    let tick_label = !doc.core_view && doc.trace.seg_map_by_merge_key.get(&tick_mk).is_some_and(|s| !s.is_empty());
    let hdr_band = ruler_h - if tick_label || (doc.core_view && has_tick) { 10.0 } else { 0.0 };
    if vert {
        if has_tick && !doc.core_view {
            let g = p.layout_no_wrap("TICK".into(), font.clone(), TICK_COLOR);
            turned_text(&p, g, y0 + band_y + band_h / 2.0, tl_left - TURNED_LABEL_GAP, true, TICK_COLOR);
        }
    } else {
    let head = if doc.core_view { "Core / Task" } else { "Task / TaskID" };
    let g = elide(&p, head, font.clone(), tk.c_header_txt, lw - 18.0);
    p.galley(Pos2::new(x0 + 10.0, y0 + hdr_band / 2.0 - g.size().y / 2.0), g, tk.c_header_txt);
    if tick_label {
        p.text(
            Pos2::new(x0 + 10.0, y0 + ruler_h - 5.0),
            Align2::LEFT_CENTER,
            "TICK",
            FontId::proportional(smaller(2.0, 6.0)),
            TICK_COLOR,
        );
    }
    }
    // grip (the vertical layout has none)
    let grip_hot = pointer
        .map(|q| (q.x - tl_left).abs() <= 10.0 && canvas.contains(q))
        .unwrap_or(false)
        || matches!(ix.drag, Drag::LabelResize { .. });
    if !vert {
        p.line_segment(
            [Pos2::new(tl_left, y0), Pos2::new(tl_left, canvas.bottom())],
            if grip_hot { Stroke::new(2.0, tk.accent_ui) } else { Stroke::new(1.0, tk.sep) },
        );
    }

    // middle band overlay
    if let (Drag::Middle { press_ns }, Some(cur)) = (&ix.drag, ix.middle_cur) {
        let a = doc.time_to_x(press_ns.min(cur), x0);
        let b = doc.time_to_x(press_ns.max(cur), x0);
        let band = Rect::from_min_max(Pos2::new(a, y0), Pos2::new(b, canvas.bottom()));
        full.rect_filled(band, 0.0, with_alpha(tk.accent, 45));
        full.rect_stroke(
            band,
            0.0,
            Stroke::new(1.0, with_alpha(tk.accent, 160)),
            StrokeKind::Inside,
        );
    }

    // ---------------- scrollbars
    let vsb = Rect::from_min_max(
        Pos2::new(canvas.right(), y0),
        Pos2::new(rect.right(), cfg.vbar_to.unwrap_or(canvas.bottom())),
    );
    let sbp = Ink { p: ui.painter_at(screen.union(turn_rect(vert, vsb))), vertical: vert };
    sbp.rect_filled(vsb, 0.0, tk.win_bg);
    let vhandle = if total_h > 0.0 {
        let h = (vsb.height() * canvas.height() / total_h)
            .max(20.0)
            .min(vsb.height());
        let y = vsb.top()
            + (vsb.height() - h)
                * if max_scroll > 0.0 {
                    sy / max_scroll
                } else {
                    0.0
                };
        Rect::from_min_size(
            Pos2::new(vsb.left() + 1.0, y),
            Vec2::new(vsb.width() - 2.0, h),
        )
    } else {
        vsb
    };
    let vhot = pointer.map(|q| vhandle.contains(q)).unwrap_or(false)
        || matches!(ix.drag, Drag::VScroll { .. });
    sbp.rect_filled(
        vhandle.shrink2(Vec2::new(if vhot { 0.5 } else { 2.0 }, 2.0)),
        4.0,
        if vhot { tk.sb_handle_hov } else { tk.sb_handle },
    );
    let mut hsb_rect = None;
    let mut hhandle = Rect::NOTHING;
    if hscroll_h > 0.0 {
        let hsb = Rect::from_min_max(
            Pos2::new(x0, canvas.bottom()),
            Pos2::new(canvas.right(), rect.bottom()),
        );
        sbp.rect_filled(hsb, 0.0, tk.win_bg);
        let total_px = doc.span() / doc.tpp;
        let page = doc.time_px() as f64;
        let frac = (page / total_px).min(1.0);
        let w = (hsb.width() as f64 * frac).max(20.0) as f32;
        let pos = (doc.t0 - tmin as f64) / doc.tpp / (total_px - page).max(1.0);
        let x = hsb.left() + (hsb.width() - w) * pos.clamp(0.0, 1.0) as f32;
        hhandle = Rect::from_min_size(
            Pos2::new(x, hsb.top() + 1.0),
            Vec2::new(w, hsb.height() - 2.0),
        );
        let hhot = pointer.map(|q| hhandle.contains(q)).unwrap_or(false)
            || matches!(ix.drag, Drag::HScroll { .. });
        sbp.rect_filled(
            hhandle.shrink2(Vec2::new(2.0, if hhot { 0.5 } else { 2.0 })),
            4.0,
            if hhot { tk.sb_handle_hov } else { tk.sb_handle },
        );
        hsb_rect = Some(hsb);
    }

    // ================= interaction =================
    let (mods, zoom_delta, scroll) =
        ui.input(|i| (i.modifiers, i.zoom_delta(), i.smooth_scroll_delta));
    let (along_time, along_rows) = if vert { (CursorIcon::ResizeVertical, CursorIcon::ResizeRow) } else { (CursorIcon::ResizeHorizontal, CursorIcon::ResizeColumn) };
    let row_at = |y: f32| {
        rows.iter()
            .position(|r| y >= row_top(r) && y < row_top(r) + r.h)
    };
    let seg_at = |doc: &Doc, ri: usize, x: f32| -> Option<TaskSegment> {
        let r = &rows[ri];
        // Those are not drawn.
        if matches!(r.kind, RowKind::CoreSum { .. }) && doc.task_filter_active() {
            return None;
        }
        let segs = row_segments(doc, &r.kind);
        let tns = doc.x_to_time(x, x0);
        let i = segs.partition_point(|s| doc.time_to_x(s.start as f64, x0) <= x);
        let lo = i.saturating_sub(4);
        let hi = (i + 3).min(segs.len());
        segs[lo..hi]
            .iter()
            .find(|s| {
                let x1 = doc.time_to_x(s.start as f64, x0);
                let x2 = x1
                    .max(doc.time_to_x(s.end as f64, x0))
                    .max(x1 + MIN_SEG_WIDTH);
                x1 <= x && x <= x2
            })
            .map(|s| (*s).clone())
            .or_else(|| {
                let _ = tns;
                None
            })
    };

    // wheel: Ctrl/⌘+wheel or pinch zooms; otherwise scroll rows / time
    if under.map(|q| rect.contains(q)).unwrap_or(false) {
        if zoom_delta != 1.0 {
            if let Some(q) = under {
                doc.zoom_at(zoom_delta as f64, q.x - x0);
            }
        } else if scroll != Vec2::ZERO {
            // `_wheel_gesture_plan`: only the larger direction counts, and
            // at either end of the trace the rows go first. (egui has turned
            // Shift+wheel sideways already.)
            let (dt, dy) = if vert { (scroll.y, scroll.x) } else { (scroll.x, scroll.y) };
            let (mt, mo) = (dt.abs(), dy.abs());
            let end = doc.t0 + f64::from(doc.time_px()) * doc.tpp;
            let at_end = !at_fit && (doc.t0 <= tmin as f64 || end >= tmax as f64);
            let rows_first = mo > 0.0 && mt > 0.0 && at_end && mo >= mt * 0.7;
            if mt >= mo && !rows_first {
                doc.pan_time_px(-dt as f64);
            }
            if mo >= mt || rows_first {
                doc.scroll_y = (doc.scroll_y - dy).clamp(0.0, max_scroll);
            }
        }
    }

    let press_origin = ui.input(|i| i.pointer.press_origin()).filter(|q| !on_map && crate::win::over(ui, *q)).map(|q| turn(vert, q));
    let clicked_at = resp.interact_pointer_pos().map(|q| turn(vert, q));
    let primary_pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    let middle_pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Middle));
    let primary_down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));
    let middle_down = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
    let primary_released = ui.input(|i| i.pointer.button_released(PointerButton::Primary));
    let any_released = ui.input(|i| i.pointer.any_released());

    if primary_pressed {
        if let Some(q) = press_origin.filter(|q| rect.contains(*q) || vsb.contains(*q)) {
            if vhandle.contains(q) {
                ix.drag = Drag::VScroll {
                    start_y: q.y,
                    start_scroll: doc.scroll_y,
                };
            } else if vsb.contains(q) {
                doc.scroll_y = (doc.scroll_y
                    + if q.y < vhandle.top() {
                        -canvas.height()
                    } else {
                        canvas.height()
                    })
                .clamp(0.0, max_scroll);
            } else if hhandle.contains(q) {
                ix.drag = Drag::HScroll {
                    start_x: q.x,
                    start_t0: doc.t0,
                };
            } else if hsb_rect.map(|r| r.contains(q)).unwrap_or(false) {
                doc.pan_time_px(if q.x < hhandle.left() {
                    -(doc.time_px() as f64)
                } else {
                    doc.time_px() as f64
                });
            } else if (q.x - tl_left).abs() <= 10.0 && canvas.contains(q) {
                ix.drag = Drag::LabelResize {
                    start_x: q.x,
                    start_w: doc.label_width,
                };
            } else if q.x > tl_left && (mods.ctrl || mods.command) {
                ix.drag = Drag::Measure {
                    press_ns: doc.x_to_time(q.x, x0),
                    row: measure::row_at(&rows, q.y - y0 + sy),
                };
                ix.measure_cur = Some(doc.x_to_time(q.x, x0));
            } else if q.x > tl_left {
                let ns = doc.x_to_time(q.x, x0);
                // Before the cursors and marks: their lines can be held elsewhere too.
                let held = measure::part_at(&kept, q).filter(|_| q.y >= y0 + ruler_h);
                let held = held.and_then(|(id, part)| Some((doc.measurements.iter().find(|m| m.id == id)?.clone(), part)));
                if let Some((was, part)) = held {
                    ix.drag = Drag::Held { was, part, press: q, press_row: q.y - y0 + sy, moves: false };
                } else if let Some(ci) = doc.nearest_cursor(ns, 8.0) {
                    ix.drag = Drag::Cursor { idx: ci, press: q, moves: false };
                } else if let Some(id) = doc.nearest_mark(ns, 6.0) {
                    ix.drag = Drag::Mark { id, press: q, moves: false };
                } else {
                    ix.drag = Drag::Pending { start: q };
                }
            } else {
                ix.drag = Drag::Pending { start: q };
            }
        }
    }
    if middle_pressed {
        if let Some(q) = press_origin.filter(|q| canvas.contains(*q) && q.x > tl_left) {
            ix.drag = Drag::Middle {
                press_ns: doc.x_to_time(q.x, x0),
            };
            ix.middle_cur = None;
        }
    }
    let mut was_click: Option<Pos2> = None;
    let went = |from: Pos2, to: Pos2| (to.x - from.x).abs() + (to.y - from.y).abs() > 6.0;
    if let Some(q) = pointer {
        match ix.drag.clone() {
            Drag::Pending { start } if primary_down => {
                if went(start, q) {
                    ix.drag = Drag::Pan {
                        start,
                        t0: doc.t0,
                        scroll: doc.scroll_y,
                    };
                }
            }
            Drag::Pan { start, t0, scroll } if primary_down => {
                if !doc.at_fit() {
                    doc.t0 = t0 - (q.x - start.x) as f64 * doc.tpp;
                    doc.clamp_view();
                }
                doc.scroll_y = (scroll - (q.y - start.y)).clamp(0.0, max_scroll);
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            Drag::Cursor { idx, press, moves } if primary_down => {
                if moves || went(press, q) {
                    if !moves {
                        doc.push_undo();
                        ix.drag = Drag::Cursor { idx, press, moves: true };
                    }
                    let mut ns = doc.x_to_time(q.x, x0) as i64;
                    if mods.shift {
                        ns = snap_to_boundary(doc, ns);
                    }
                    if idx < doc.cursors.len() {
                        doc.cursors[idx] = ns;
                    }
                }
                ui.ctx().set_cursor_icon(along_time);
            }
            Drag::Held { was, part, press, press_row, moves } if primary_down && (moves || went(press, q)) => {
                if !moves {
                    doc.push_undo();
                    ix.drag = Drag::Held { was: was.clone(), part, press, press_row, moves: true };
                }
                let by = (doc.x_to_time(q.x, x0) - doc.x_to_time(press.x, x0)).round() as i64;
                let (ns, end) = was.moved(part, by, (doc.trace.time_min, doc.trace.time_max), |t| if mods.shift { snap_to_boundary(doc, t) } else { t });
                let row = if part == measure::Part::Body { measure::moved_row(&rows, &was.row, &doc.trace, press_row, q.y - y0 + sy) } else { was.row };
                if let Some(m) = doc.measurements.iter_mut().find(|m| m.id == was.id) {
                    (m.ns, m.end, m.row) = (ns, end, row);
                }
                doc.measurements.sort_by_key(|m| m.ns);
                ui.ctx().set_cursor_icon(if part == measure::Part::Body { CursorIcon::Move } else { along_time });
            }
            Drag::Mark { id, press, moves } if primary_down && (moves || went(press, q)) => {
                if !moves {
                    doc.push_undo();
                    ix.drag = Drag::Mark { id, press, moves: true };
                }
                doc.move_mark(id, doc.x_to_time(q.x, x0) as i64, cfg.time_decimals);
                ui.ctx().set_cursor_icon(along_time);
            }
            // Letting go of Ctrl before the button discards it.
            Drag::Measure { .. } if primary_down && !(mods.ctrl || mods.command) => {
                ix.drag = Drag::None;
                ix.measure_cur = None;
            }
            Drag::Measure { .. } if primary_down => {
                ix.measure_cur = Some(doc.x_to_time(q.x, x0));
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            Drag::Middle { .. } if middle_down => {
                ix.middle_cur = Some(doc.x_to_time(q.x, x0));
            }
            Drag::LabelResize { start_x, start_w } if primary_down => {
                doc.label_width = (start_w + q.x - start_x).clamp(60.0, 600.0);
                ui.ctx().set_cursor_icon(along_rows);
            }
            Drag::VScroll {
                start_y,
                start_scroll,
            } if primary_down => {
                let track = (vsb.height() - vhandle.height()).max(1.0);
                doc.scroll_y =
                    (start_scroll + (q.y - start_y) / track * max_scroll).clamp(0.0, max_scroll);
            }
            Drag::HScroll { start_x, start_t0 } if primary_down => {
                let hsb = hsb_rect.unwrap_or(canvas);
                let track = (hsb.width() - hhandle.width()).max(1.0) as f64;
                let range = doc.span() - doc.time_px() as f64 * doc.tpp;
                doc.t0 = start_t0 + (q.x - start_x) as f64 / track * range;
                doc.clamp_view();
            }
            _ => {}
        }
    }
    if any_released {
        // Only the first click of the same double-click can be taken back.
        if !resp.double_clicked() {
            ix.last_click_cursor = None;
        }
        match std::mem::take(&mut ix.drag) {
            // Only a click. (The second one of a double-click removes the
            // cursor of the first below.)
            Drag::Cursor { idx, moves: false, .. } if primary_released && !resp.double_clicked() && idx < doc.cursors.len() => {
                doc.push_undo();
                doc.cursors.remove(idx);
            }
            Drag::Pending { start: at } | Drag::Held { press: at, moves: false, .. } | Drag::Mark { press: at, moves: false, .. } => was_click = Some(at),
            Drag::Middle { press_ns } => {
                if let Some(cur) = ix.middle_cur.take() {
                    if (cur - press_ns).abs() > 0.0 {
                        doc.zoom_to_range(press_ns.min(cur), press_ns.max(cur));
                    }
                }
            }
            Drag::Measure { press_ns, row } => {
                let cur = ix.measure_cur.take().unwrap_or(press_ns);
                if (cur - press_ns).abs() >= 4.0 * doc.tpp {
                    doc.add_measurement(press_ns.round() as i64, cur.round() as i64, row);
                }
            }
            _ => {}
        }
    }

    // hover cursors
    if let Some(q) = pointer.filter(|q| canvas.contains(*q)) {
        if matches!(ix.drag, Drag::None) {
            if (q.x - tl_left).abs() <= 10.0 {
                ui.ctx().set_cursor_icon(along_rows);
            } else if let Some((_, part)) = measure::part_at(&kept, q).filter(|_| q.x > tl_left && q.y >= y0 + ruler_h) {
                ui.ctx().set_cursor_icon(if part == measure::Part::Body { CursorIcon::Move } else { along_time });
            } else if q.x > tl_left && (doc.nearest_cursor(doc.x_to_time(q.x, x0), 8.0).is_some() || doc.nearest_mark(doc.x_to_time(q.x, x0), 6.0).is_some()) {
                ui.ctx().set_cursor_icon(along_time);
            } else if q.x < tl_left
                && row_at(q.y)
                    .map(|i| matches!(rows[i].kind, RowKind::CoreSum { .. }))
                    .unwrap_or(false)
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
    }

    // ---- clicks
    if resp.double_clicked() {
        if let Some(q) = clicked_at {
            if let Some(ns) = ix.last_click_cursor.take() {
                if let Some(i) = doc.cursors.iter().position(|c| *c == ns) {
                    doc.cursors.remove(i);
                }
            }
            if (q.x - tl_left).abs() <= 10.0 {
                // auto-fit label width (measures merge-key strings — Python quirk)
                let mw = doc
                    .trace
                    .tasks
                    .iter()
                    .map(|mk| text_w(&p, mk, &font))
                    .fold(0.0, f32::max);
                doc.label_width = (mw + 24.0).clamp(60.0, 600.0);
            } else if q.y < y0 + ruler_h && q.x > tl_left {
                doc.zoom_fit();
            } else if q.x > tl_left {
                if let Some(ri) = row_at(q.y) {
                    if let Some(s) = seg_at(doc, ri, q.x) {
                        let key = zoom_key(&s);
                        // Zoomed by other means since then (Fit, wheel, preset): nothing to undo.
                        if doc.zoom_history.last().is_some_and(|h| h.zoomed_tpp != doc.tpp) {
                            doc.zoom_history.clear();
                        }
                        if doc
                            .zoom_history
                            .last()
                            .map(|h| h.seg == key)
                            .unwrap_or(false)
                        {
                            let h = doc.zoom_history.pop().unwrap();
                            doc.fit_mode = h.fit;
                            doc.tpp = h.tpp;
                            doc.scroll_y = h.scroll_y;
                            if h.fit {
                                doc.zoom_fit();
                            } else {
                                doc.t0 = h.center - doc.time_px() as f64 * h.tpp / 2.0;
                                doc.clamp_view();
                            }
                        } else {
                            zoom_to_segment(doc, &s);
                        }
                    }
                }
            }
        }
    } else if let Some(q) = was_click {
        if q.x < tl_left && q.y > y0 + ruler_h {
            let row = row_at(q.y);
            let on_pill = |ch: &str| {
                let r = &rows[row.unwrap_or(0)];
                tag_pill(vert, doc.sti_expanded.contains(ch), row_top(r), r.h, x0, lw).contains(turn(vert, q))
            };
            match row.map(|i| rows[i].kind.clone()) {
                Some(RowKind::CoreSum { core }) => {
                    if !doc.expanded_cores.remove(&core) {
                        doc.expanded_cores.insert(core);
                    }
                }
                Some(RowKind::Task { mk }) => toggle_task_lock(doc, &mk),
                Some(RowKind::CoreSub { raw, .. }) => {
                    toggle_task_lock(doc, &task_merge_key(&raw))
                }
                Some(RowKind::Sti { ch }) if is_tag_sti_channel(&ch) && on_pill(&ch) => {
                    actions.push(TlAction::TagMenu { channel: ch, at: turn(vert, q) });
                }
                Some(RowKind::Sti { ch }) => {
                    if is_tag_sti_channel(&ch) && !doc.sti_expanded.remove(&ch) {
                        doc.sti_expanded.insert(ch);
                    }
                }
                Some(RowKind::Interval { .. }) => {}
                None => {
                    doc.locked_task = None;
                    doc.locked_segment = None;
                }
            }
        } else if q.x > tl_left && canvas.contains(q) {
            let seg = if q.y > y0 + ruler_h {
                row_at(q.y).and_then(|ri| seg_at(doc, ri, q.x))
            } else {
                None
            };
            if let Some(s) = seg {
                let key = SegKey {
                    mk: task_merge_key(&s.task),
                    start: s.start,
                    end: s.end,
                    core: s.core.to_string(),
                };
                if doc.locked_segment.as_ref() == Some(&key) {
                    doc.locked_segment = None;
                    doc.locked_task = None;
                } else {
                    doc.locked_task = Some(key.mk.clone());
                    doc.locked_segment = Some(key);
                }
            } else {
                let mut ns = doc.x_to_time(q.x, x0) as i64;
                if mods.shift {
                    ns = snap_to_boundary(doc, ns);
                }
                let before = doc.cursors.len();
                doc.toggle_cursor_at(ns, cfg.max_cursors);
                if doc.cursors.len() >= before && doc.cursors.last() == Some(&ns) {
                    ix.last_click_cursor = Some(ns);
                }
            }
        }
    }

    // ---- context menu
    if resp.secondary_clicked() {
        if let Some(q) = clicked_at {
            if mods.shift {
                doc.clear_cursors();
            }
            ix.ctx_ns = doc.x_to_time(q.x, x0) as i64;
            ix.ctx_seg = if q.y > y0 + ruler_h && q.x > tl_left {
                row_at(q.y).and_then(|ri| seg_at(doc, ri, q.x))
            } else {
                None
            };
        }
    }
    let ctx_allowed = clicked_at
        .map(|q| q.x > tl_left)
        .unwrap_or(true)
        && !mods.shift;
    if ctx_allowed {
        crate::timeline_menu::context(&resp, tk, |ui| crate::timeline_menu::show(ui, tk, doc, ix, cfg, &mut actions));
    }

    // ---- tooltip
    if matches!(ix.drag, Drag::None) {
        if let Some(q) = pointer.filter(|q| canvas.contains(*q) && q.y > y0 + ruler_h) {
            if let Some(ri) = row_at(q.y) {
                let r = &rows[ri];
                let html: Option<Vec<String>> = if q.x < tl_left {
                    match &r.kind {
                        RowKind::Task { mk } => Some(vec![doc.row_label(mk, true)]),
                        RowKind::CoreSub { raw, .. } => Some(vec![doc.row_label(raw, false)]),
                        RowKind::Sti { ch } if is_tag_sti_channel(ch) => {
                            Some(vec!["Click the label to expand/collapse; click the format pill to interpret the 32-bit payload".into()])
                        }
                        _ => None,
                    }
                } else {
                    match &r.kind {
                        RowKind::Sti { ch } => {
                            sti_tooltip(doc, ch, q.x, x0, &fmt, doc.sti_expanded.contains(ch))
                        }
                        RowKind::Interval { .. } => None,
                        _ => seg_at(doc, ri, q.x).map(|s| seg_tooltip(doc, &s, &fmt)),
                    }
                };
                if let Some(lines) = html {
                    info_popup(ui, tk, turn(vert, q) + Vec2::new(16.0, 8.0), &lines);
                }
            }
        }
    }

    let bar = matches!(ix.drag, Drag::HScroll { .. });
    ix.nav.paint(ui, doc, &space, &rows, colors, cfg, tk.dark, bar);
    actions
}

fn toggle_task_lock(doc: &mut Doc, mk: &str) {
    if doc.locked_task.as_deref() == Some(mk) && doc.locked_segment.is_none() {
        doc.locked_task = None;
    } else {
        doc.locked_task = Some(mk.to_string());
        doc.locked_segment = None;
    }
}

fn zoom_key(s: &TaskSegment) -> SegKey {
    SegKey { mk: task_merge_key(&s.task), start: s.start, end: s.end, core: s.core.to_string() }
}

/// `_zoom_to_segment`: a double-click on the slice afterwards goes back.
pub fn zoom_to_segment(doc: &mut Doc, s: &TaskSegment) {
    let center = doc.t0 + doc.time_px() as f64 * doc.tpp / 2.0;
    let (tpp, scroll_y, fit) = (doc.tpp, doc.scroll_y, doc.fit_mode);
    let dur = s.end - s.start;
    let margin = (dur / 10).max(1);
    doc.zoom_to_range((s.start - margin) as f64, (s.end + margin) as f64);
    doc.center_on(((s.start + s.end) / 2) as f64);
    doc.zoom_history.push(ZoomHist { tpp, center, scroll_y, fit, seg: zoom_key(s), zoomed_tpp: doc.tpp });
}

/// The row a [`Reveal`](crate::doc::Reveal) refers to.
fn reveal_row<'a>(rows: &'a [Row], rv: &crate::doc::Reveal, doc: &Doc) -> Option<&'a Row> {
    use crate::doc::Reveal;
    let core_view = doc.core_view;
    match rv {
        Reveal::Task { mk, core } => {
            if core_view {
                let core = &core.clone().or_else(|| doc.core_of_task(mk))?;
                rows.iter()
                    .find(|r| matches!(&r.kind, RowKind::CoreSub { core: c, raw, .. } if c == core && &task_merge_key(raw) == mk))
                    .or_else(|| rows.iter().find(|r| matches!(&r.kind, RowKind::CoreSum { core: c } if c == core)))
            } else {
                rows.iter()
                    .find(|r| matches!(&r.kind, RowKind::Task { mk: m } if m == mk))
            }
        }
        Reveal::Interval(id) => rows
            .iter()
            .find(|r| matches!(&r.kind, RowKind::Interval { id: i } if i == id)),
        Reveal::Sti(ch) => rows
            .iter()
            .find(|r| matches!(&r.kind, RowKind::Sti { ch: c } if c == ch)),
        Reveal::Key(k) => measure::Rows::new(rows).find(k, &doc.trace),
    }
}

/// `_cycle_highlighted_task`: Tab / Shift+Tab lock the next / previous
/// segment of another task, in time order (in core view on the same core).
pub fn cycle_task(doc: &mut Doc, cfg: &ViewCfg, forward: bool) {
    let nav = doc.seg_nav();
    let cur = doc.locked_segment.as_ref().map(|s| s.mk.clone()).or_else(|| doc.locked_task.clone());
    let (lo, hi) = crate::export_host::visible_ns_range(doc);
    let (at, fwd) = match (&cur, &doc.locked_segment) {
        (Some(_), Some(s)) => (s.start, forward),
        (Some(_), None) => (((lo + hi) as f64 / 2.0) as i64, forward),
        // The first stop is the first segment from a mark in view on, so
        // the time axis stays where the user put it.
        _ => {
            let marks = doc.cursors.iter().copied().chain(doc.bookmarks.iter().chain(&doc.annotations).map(|m| m.ns));
            (marks.filter(|t| (lo..=hi).contains(t)).min().unwrap_or(lo) - 1, true)
        }
    };
    let empty = vec![];
    let events = if doc.core_view {
        let runs = |c: &str| {
            let tasks = doc.trace.core_task_order.get(c).into_iter().flatten();
            tasks.filter(|raw| doc.task_matches_filter(&task_merge_key(raw))).count() > 0
        };
        let cores: Vec<&String> = doc.trace.core_names.iter().filter(|c| doc.core_shown(c) && runs(c)).collect();
        let locked = doc.locked_segment.as_ref().and_then(|s| cores.iter().find(|c| ***c == s.core).copied());
        let own = || cur.as_ref().and_then(|mk| cores.iter().find(|c| doc.trace.core_task_order.get(**c).is_some_and(|t| t.iter().any(|raw| task_merge_key(raw) == *mk))).copied());
        let Some(core) = locked.or_else(own).or_else(|| core_at_center(doc, cfg, &cores)) else { return };
        nav.by_core.get(core.as_str()).unwrap_or(&empty)
    } else {
        &nav.all
    };
    let trace = doc.trace.clone();
    let seg = |i: &u32| &trace.segments[*i as usize];
    let ok = |i: &&u32| nav.keys.get(&seg(i).task).is_some_and(|mk| cur.as_ref() != Some(mk) && doc.task_matches_filter(mk));
    // From `at` to the end, then around from the other end.
    let next = if fwd {
        let i = events.partition_point(|i| seg(i).start <= at);
        events[i..].iter().find(ok).or_else(|| events.iter().find(ok))
    } else {
        let i = events.partition_point(|i| seg(i).start < at);
        events[..i].iter().rev().find(ok).or_else(|| events.iter().rev().find(ok))
    };
    let Some(s) = next.map(seg) else { return };
    let seg = SegKey { mk: nav.keys[&s.task].clone(), start: s.start, end: s.end, core: s.core.to_string() };
    let (a, b) = doc.visible_range();
    let (s, e) = (seg.start as f64, seg.end as f64);
    let in_view = a <= s && (e <= b || (cur.is_none() && s <= b));
    if !in_view {
        doc.center_on(s);
    }
    let core = doc.core_view.then(|| seg.core.clone());
    doc.reveal = Some(Reveal::Task { mk: seg.mk.clone(), core });
    doc.reveal_how = RevealHow::IfHidden;
    doc.locked_task = Some(seg.mk.clone());
    doc.locked_segment = Some(seg);
}

/// `_core_at_viewport_center`: the one of `cores` whose rows are there, or
/// the next below.
fn core_at_center<'a>(doc: &Doc, cfg: &ViewCfg, cores: &[&'a String]) -> Option<&'a String> {
    let mid = doc.scroll_y + doc.vp_h / 2.0;
    let gap = row_size(doc.vertical, cfg).1;
    let (rows, _) = build_rows(doc, cfg);
    let below = rows.iter().filter(|r| mid < r.y + r.h + gap);
    let mut found = below.filter_map(|r| match &r.kind {
        RowKind::CoreSum { core } | RowKind::CoreSub { core, .. } => cores.iter().find(|c| **c == core).copied(),
        _ => None,
    });
    found.next().or(cores.last().copied())
}

/// `_snap_to_boundary`: nearest segment start/end within 8 px.
pub fn snap_to_boundary(doc: &Doc, ns: i64) -> i64 {
    let thr = 8.0 * doc.tpp;
    let mut best = ns;
    let mut bd = f64::INFINITY;
    for segs in doc.trace.seg_map_by_merge_key.values() {
        let i = segs.partition_point(|s| (s.start as f64) < ns as f64 - thr);
        // Some that began before may end in reach.
        let lo = i.saturating_sub(32);
        let hi = segs.partition_point(|s| (s.start as f64) <= ns as f64 + thr);
        for s in &segs[lo..hi] {
            for b in [s.start, s.end] {
                let d = (b - ns).abs() as f64;
                if d <= thr && d < bd {
                    bd = d;
                    best = b;
                }
            }
        }
    }
    best
}

fn seg_tooltip(doc: &Doc, s: &TaskSegment, fmt: &dyn Fn(f64) -> String) -> Vec<String> {
    let mut v = vec![
        format!("<b>{}", s.task),
        format!("Core: {}", s.core),
        format!("Start: {}", fmt(s.start as f64)),
        format!("End:   {}", fmt(s.end as f64)),
        format!("Duration: {}", fmt((s.end - s.start) as f64)),
    ];
    if let Some(cs) = doc.trace.core_segs.get(&*s.core) {
        let i = cs.partition_point(|x| x.start < s.start);
        if let Some(idx) = (i..cs.len())
            .take_while(|j| cs[*j].start == s.start)
            .find(|j| cs[*j] == *s)
        {
            v.push(format!("Slice: #{}/{} on {}", idx + 1, cs.len(), s.core));
            if idx > 0 {
                let p = &cs[idx - 1];
                v.push(format!(
                    "← Prev on core: {} ({})",
                    task_display_name(&p.task),
                    fmt(p.end as f64)
                ));
            }
            if idx + 1 < cs.len() {
                let n = &cs[idx + 1];
                v.push(format!(
                    "→ Next on core: {} ({})",
                    task_display_name(&n.task),
                    fmt(n.start as f64)
                ));
            }
            if idx > 0 && s.start > cs[idx - 1].end {
                v.push(format!(
                    "Gap before: {}",
                    fmt((s.start - cs[idx - 1].end) as f64)
                ));
            }
        }
    }
    v
}

fn sti_tooltip(
    doc: &Doc,
    ch: &str,
    x: f32,
    x0: f32,
    fmt: &dyn Fn(f64) -> String,
    expanded: bool,
) -> Option<Vec<String>> {
    let evs = doc.trace.sti_events_by_target.get(ch)?;
    let t = doc.x_to_time(x, x0);
    let i = evs.partition_point(|e| (e.time as f64) < t);
    let cand = [i.saturating_sub(1), i.min(evs.len().saturating_sub(1))];
    let e = cand.iter().map(|j| &evs[*j]).min_by(|a, b| {
        ((a.time as f64 - t).abs())
            .partial_cmp(&(b.time as f64 - t).abs())
            .unwrap()
    })?;
    if ((e.time as f64 - t) / doc.tpp).abs() > 8.0 {
        return None;
    }
    let mut v = vec![format!("<b>STI: {}", e.note)];
    let prefs = expanded.then(|| misc::tag_chart_preferences(&doc.trace, ch));
    if let Some(p) = &prefs {
        let val = tag_value(e, p).map_or("—".into(), misc::format_tag_value);
        v.push(format!("Value: {val} ({})", misc::tag_format_label(&p.format)));
    }
    v.push(format!("Time: {}", fmt(e.time as f64)));
    v.push(format!("Core: {}", e.core));
    v.push(format!("Target: {}", e.target));
    if let Some(p) = prefs.filter(|p| !p.alias.is_empty()) {
        v.push(format!("Name: {}", p.alias));
    }
    v.push(format!("Event: {}", e.event));
    Some(v)
}

/// `_InfoPopup`: custom tooltip at mouse + (16, 8). A leading `<b>` marks a bold first line.
pub fn info_popup(ui: &Ui, tk: &Tokens, pos: Pos2, lines: &[String]) {
    let fg = tk.fg;
    egui::Area::new(egui::Id::unique("tl_info_popup"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(tk.menu_bg)
                .stroke(Stroke::new(1.0, tk.sep))
                .corner_radius(R_MD)
                .inner_margin(egui::Margin::symmetric(12, 9))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for l in lines {
                        if let Some(b) = l.strip_prefix("<b>") {
                            ui.label(egui::RichText::new(b).font(crate::notebook_dialog::semi(egui::TextStyle::Monospace.resolve(ui.style()).size)).color(fg));
                        } else {
                            ui.label(egui::RichText::new(l).color(tk.fg_dim));
                        }
                    }
                });
        });
}
