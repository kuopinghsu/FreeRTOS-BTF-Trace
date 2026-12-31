//! The right panel's Marks page: the Cursors, Cursor Range and Marks cards
//! (`_CollapsibleCard`, `_CursorListWidget`, `_CoreFilterChips`,
//! `_MarkRowWidget`).

use crate::app::BtfApp;
use crate::compare_dialog::{elide_f, qt_fm, qt_layout_f, qt_text, qt_text_dy};
use crate::doc::{Doc, Mark};
use crate::measure::{self, Measurement};
use crate::notebook_dialog::{adv, bld, btn_w, chevron, label_h, qbtn_at, qt_scroll, reg, semi};
use crate::theme::*;
use btf_core::names::*;
use btf_core::timefmt::format_time_web;
use egui::{Align, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::PathBuf;

const MARGIN: f32 = 10.0;
/// The page keeps clear of the line around it.
const EDGE: f32 = 12.0;
const PAD: f32 = 12.0;
/// Least height of the list of marks before the page scrolls (`QListWidget`'s
/// size hint).
const LIST_MIN: f32 = 192.0;
const MARK_ROW: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Bookmark,
    Annotation,
    Measurement,
}

/// A row of the list.
struct Entry {
    kind: Kind,
    id: u64,
    ns: i64,
    /// Of a measurement.
    end: Option<i64>,
    label: String,
    color: Color32,
}

impl Entry {
    fn key(&self) -> (Kind, u64) {
        (self.kind, self.id)
    }
}

/// All marks by time.
fn entries(d: &Doc) -> Vec<Entry> {
    let mark = |m: &Mark| Entry { kind: if m.bookmark { Kind::Bookmark } else { Kind::Annotation }, id: m.id, ns: m.ns, end: None, label: m.label.clone(), color: m.color() };
    let span = |m: &Measurement| Entry { kind: Kind::Measurement, id: m.id, ns: m.ns, end: Some(m.end), label: m.label.clone(), color: measure::COLOR };
    let mut v: Vec<Entry> = d.bookmarks.iter().chain(&d.annotations).map(mark).chain(d.measurements.iter().map(span)).collect();
    v.sort_by_key(|e| e.ns);
    v
}

type FileAction = fn(&mut BtfApp, Option<PathBuf>);

/// What the page keeps between frames.
pub struct MarksState {
    /// Cursors, Cursor Range, Marks.
    open: [bool; 3],
    /// The row picked in the list (kind, id): Delete removes it.
    picked: Option<(Kind, u64)>,
    /// Where the page was drawn.
    #[cfg_attr(not(test), allow(dead_code))]
    rect: Rect,
}

impl Default for MarksState {
    fn default() -> Self {
        MarksState { open: [true; 3], picked: None, rect: Rect::NOTHING }
    }
}

fn mono(px: f32) -> FontId {
    FontId::monospace(px)
}

pub(crate) fn fm_h(ui: &Ui, f: &FontId) -> f32 {
    qt_fm(ui, f).1
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}

/// One line of text in `r`, left-aligned.
fn put(ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32) -> Rect {
    qt_text(ui, ui.painter(), r.left(), r, Align::Min, s, f, c)
}

fn put_right(ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32) -> Rect {
    qt_text(ui, ui.painter(), r.right(), r, Align::Max, s, f, c)
}

/// `_CoreFilterChips`: one toggle per core and, while some are off, "All".
/// Paints at (`x0`, `y0`), wraps at `x1` and returns the bottom.
pub(crate) fn core_chips(ui: &mut Ui, tk: &Tokens, base: f32, d: &mut Doc, x0: f32, y0: f32, x1: f32, salt: &str) -> f32 {
    let names = d.trace.core_names.clone();
    let small = semi((base * 0.94).round());
    let font = small.clone();
    let (sp, lw) = (6.0, adv(ui, "Cores", &reg(base)).ceil());
    let h = control_h(base) - 6.0;
    put(ui, at(x0, y0, lw, h), "Cores", reg(base), tk.fg_dim);
    let (mut x, mut y) = (x0 + lw + 10.0, y0);
    let place = |x: &mut f32, y: &mut f32, w: f32| {
        if *x + w > x1 && *x > x0 {
            *x = x0;
            *y += h + sp;
        }
        let r = at(*x, *y, w, h);
        *x += w + sp;
        r
    };
    let mut toggled = None;
    for c in &names {
        let s = c.strip_prefix("Core_").or_else(|| c.strip_prefix("Core ")).unwrap_or(c);
        let r = place(&mut x, &mut y, 28f32.max(adv(ui, s, &font).ceil() + 16.0));
        let on = d.core_filter.is_empty() || d.core_filter.contains(c);
        let resp = ui.interact(r, ui.scope_id().with((salt, "core", c)), Sense::click()).on_hover_text(c);
        let (fill, ink) = if on { (tk.selected, tk.on_selected) } else { (tk.mid, tk.fg_dim) };
        let edge = if resp.hovered() { tk.accent_ui } else if on { fill } else { tk.control_border };
        ui.painter().rect(r, R_SM, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        qt_text(ui, ui.painter(), r.center().x, r, Align::Center, s, font.clone(), ink);
        if resp.clicked() {
            toggled = Some((c.clone(), on));
        }
    }
    if !d.core_filter.is_empty() {
        let w = adv(ui, "All", &small).ceil() + 20.0;
        let r = place(&mut x, &mut y, w);
        let resp = ui.interact(r, ui.scope_id().with((salt, "all")), Sense::click()).on_hover_text("Show every core");
        let t = qt_text(ui, ui.painter(), r.center().x, r, Align::Center, "All", small, tk.accent_ui);
        if resp.hovered() {
            ui.painter().hline(t.x_range(), t.bottom() - 1.0, Stroke::new(1.0, tk.accent_ui));
        }
        if resp.clicked() {
            d.core_filter.clear();
        }
    }
    if let Some((c, was_on)) = toggled {
        let mut keep: std::collections::HashSet<String> = if d.core_filter.is_empty() { names.iter().cloned().collect() } else { d.core_filter.clone() };
        if was_on {
            keep.remove(&c);
        } else {
            keep.insert(c);
        }
        // None left, or all of them: no filter.
        if keep.len() >= names.len() {
            keep.clear();
        }
        d.core_filter = keep;
    }
    y + h
}

/// `_task_at_time`: the tasks running at `ns`, of the cores the filter shows.
fn tasks_at(d: &Doc, ns: i64) -> String {
    let t = &d.trace;
    let mut found: Vec<String> = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        let Some(s) = segs.partition_point(|s| s.start <= ns).checked_sub(1).map(|i| &segs[i]) else { continue };
        if s.end < ns || (!d.core_filter.is_empty() && !d.core_filter.contains(&*s.core)) {
            continue;
        }
        let name = task_display_name(t.task_repr.get(mk).map_or(mk.as_str(), |r| r.as_str()));
        if !found.contains(&name) {
            found.push(name);
        }
    }
    if found.is_empty() { "—".into() } else { found.join(", ") }
}

/// The Cursor Range card: (label, value) rows, from
/// `_range_stats_over_segments`.
pub(crate) fn range_rows(d: &Doc, lo: i64, hi: i64, dec: usize) -> Vec<(&'static str, String)> {
    let t = &d.trace;
    let time = |v: i64| format_time_web(v as f64, &t.time_scale, dec);
    let mut durs: Vec<i64> = vec![];
    let mut acc: Vec<(String, i64)> = vec![];
    for (mk, segs) in &t.seg_map_by_merge_key {
        let from = segs.partition_point(|s| s.start < lo).saturating_sub(1);
        let mut sum = 0;
        for s in &segs[from..] {
            if s.start >= hi {
                break;
            }
            let over = s.end.min(hi) - s.start.max(lo);
            if over > 0 {
                durs.push(s.end - s.start);
                sum += over;
            }
        }
        if sum > 0 {
            let name = task_display_name(t.task_repr.get(mk).map_or(mk.as_str(), |r| r.as_str()));
            match acc.iter_mut().find(|(n, _)| *n == name) {
                Some(a) => a.1 += sum,
                None => acc.push((name, sum)),
            }
        }
    }
    let mut rows = vec![("Span", time(hi - lo)), ("Slices", durs.len().to_string())];
    // The first of equals, as Python's max().
    if let Some((name, ns)) = acc.iter().rev().max_by_key(|a| a.1) {
        let pct = if hi > lo { 100.0 * *ns as f64 / (hi - lo) as f64 } else { 0.0 };
        rows.push(("Top task", format!("{name} ({pct:.1}%)")));
    }
    if let (Some(min), Some(max)) = (durs.iter().min(), durs.iter().max()) {
        let avg = (durs.iter().sum::<i64>() as f64 / durs.len() as f64).round_ties_even();
        rows.push(("Seg min", time(*min)));
        rows.push(("Seg avg", time(avg as i64)));
        rows.push(("Seg max", time(*max)));
    }
    rows
}

/// The frame and the header of a card whose body is `body_h` high.
/// Returns the top of the body's content.
#[allow(clippy::too_many_arguments)]
fn card(ui: &mut Ui, tk: &Tokens, base: f32, x: f32, y: f32, w: f32, open: &mut bool, title: &str, count: Option<String>, body_h: f32) -> f32 {
    let head = card_head_h(ui, base) - 1.0;
    let r = at(x, y, w, if *open { head + 1.0 + body_h } else { head });
    ui.painter().rect(r, R_LG, tk.win_base, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
    let badge = count.map(|c| {
        let small = semi((base * 0.92).round());
        let bw = adv(ui, &c, &small).ceil() + 14.0;
        let bh = label_h(ui, base) + 2.0;
        (c, small, at(r.right() - 10.0 - bw, y + ((head - bh) / 2.0).floor(), bw, bh))
    });
    let hr = at(x, y, badge.as_ref().map_or(w, |b| b.2.left() - 4.0 - x), head);
    let resp = ui.interact(hr, ui.scope_id().with(("marks_card", title)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(hr.shrink(3.0), R_MD, tk.hover);
    }
    chevron(ui.painter(), Pos2::new(x + 18.0, y + head / 2.0), 9.0, if *open { 0.0 } else { 0.75 }, tk.fg_dim);
    let title = elide_f(ui, title, semi(base), hr.right() - x - 30.0);
    put(ui, at(x + 30.0, y, w, head), &title, semi(base), tk.fg);
    if let Some((c, small, b)) = badge {
        ui.painter().rect_filled(b, b.height() / 2.0, tk.selected);
        qt_text(ui, ui.painter(), b.center().x, b, Align::Center, &c, small, tk.on_selected);
    }
    if resp.clicked() {
        *open = !*open;
    }
    y + head + 1.0
}

fn card_head_h(ui: &Ui, base: f32) -> f32 {
    16f32.max(label_h(ui, base)) + 20.0
}

/// The height of the buttons.
fn btn_h(base: f32) -> f32 {
    control_h(base) - 1.0
}

/// The side of the "×" buttons.
fn cross_w(base: f32) -> f32 {
    (base * 1.7).round()
}

/// The "×" at the end of a row.
fn del_button(ui: &mut Ui, tk: &Tokens, r: Rect, id: egui::Id, tip: &str) -> bool {
    crate::win::close_at(ui, tk, r, id).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

/// What an empty card says.
fn hint_text(ui: &Ui, s: &str, base: f32, c: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    qt_layout_f(ui, s, reg(base), c, w, 0.0)
}

/// The rows of buttons at the foot of the Marks card (`_StatsFlowHost`).
fn flow(ui: &Ui, base: f32, items: &[&str], x0: f32, x1: f32) -> (Vec<Rect>, f32) {
    let (mut x, mut y, mut out) = (x0, 0.0, vec![]);
    let h = btn_h(base);
    for s in items {
        let w = btn_w(ui, base, s);
        if x + w > x1 && x > x0 {
            x = x0;
            y += h + 6.0;
        }
        out.push(at(x, y, w, h));
        x += w + 6.0;
    }
    (out, y + h)
}

pub fn show(ui: &mut Ui, app: &mut BtfApp) {
    let tk = app.tokens();
    let base = app.ui_font_px();
    let dec = app.cfg.time_decimals;
    let mut st = std::mem::take(&mut app.panels.marks);
    let mut file: Option<FileAction> = None;
    if let Some(d) = app.tabs.get_mut(app.active).map(|t| &mut t.doc) {
        let view_h = ui.available_height();
        st.rect = ui.available_rect_before_wrap();
        qt_scroll(ui, |ui, look| {
            egui::ScrollArea::vertical().id_salt("marks_page").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_style(look);
                file = page(ui, &tk, base, dec, d, &mut st, view_h);
            })
        });
    }
    app.panels.marks = st;
    if let Some(run) = file {
        run(app, None);
    }
}

fn page(ui: &mut Ui, tk: &Tokens, base: f32, dec: usize, d: &mut Doc, st: &mut MarksState, view_h: f32) -> Option<FileAction> {
    let origin = ui.max_rect().min;
    let page_w = ui.available_width();
    let (x, w) = (origin.x + EDGE, page_w - 2.0 * EDGE);
    let (l, r) = (x + PAD, x + w - PAD);
    let ts = d.trace.time_scale.clone();
    let time = |v: i64| format_time_web(v as f64, &ts, dec);
    let line = label_h(ui, base);
    let mono_h = fm_h(ui, &mono(base));
    let mut y = origin.y + EDGE;

    // ---- Cursors
    let sorted = {
        let mut v = d.cursors.clone();
        v.sort_unstable();
        v
    };
    let n = d.cursors.len();
    let cur_row = line + 11.0;
    let empty_g = hint_text(ui, "Click the timeline to place cursors", base, tk.fg_dim, r - l);
    let body = {
        let list = if n == 0 { empty_g.size().y.max(line) + 4.0 } else { 4.0 + n as f32 * (cur_row + 4.0) - 4.0 + if n > 1 { 5.0 + (n - 1) as f32 * (line + 4.0) } else { 0.0 } };
        let chips = if n > 0 && d.trace.core_names.len() > 1 { Some(()) } else { None };
        (list, chips)
    };
    // The chips may wrap, so the height is known only once they are laid
    // out: keep it from the last frame.
    let chips_id = ui.scope_id().with("marks_chips_h");
    let chips_h: f32 = ui.data(|m| m.get_temp(chips_id)).unwrap_or(20.0);
    let (row_h, hdr_h) = (row_h(base) - 2.0, row_h(base));
    let task_h = if n > 0 { line + 8.0 + 4.0 + body.1.map_or(0.0, |_| chips_h + 8.0) + hdr_h + n as f32 * row_h + 4.0 } else { 0.0 };
    let body_h = body.0 + 8.0 + task_h + if n > 0 { 6.0 } else { 0.0 } + btn_h(base) + PAD;
    let top = card(ui, tk, base, x, y, w, &mut st.open[0], "Cursors", (n > 0).then(|| n.to_string()), body_h);
    let mut remove = None;
    let mut jump = None;
    if st.open[0] {
        let mut cy = top + 2.0;
        if n == 0 {
            let h = empty_g.size().y.max(line);
            ui.painter().galley(Pos2::new(l, cy + (h - empty_g.size().y) / 2.0), empty_g, tk.fg_dim);
            cy += h + 2.0;
        }
        for (i, c) in d.cursors.iter().enumerate() {
            let row = at(l, cy, r - l, cur_row);
            let name = format!("C{}", i + 1);
            let small = bld((base * 0.92).round());
            let bw = 28f32.max(adv(ui, &name, &small).ceil() + 14.0);
            let bh = line + 3.0;
            let badge = at(row.left(), row.top() + ((cur_row - bh) / 2.0).floor(), bw, bh);
            let c0 = cursor_color(tk.dark, i);
            ui.painter().rect_filled(badge, R_SM, c0);
            qt_text(ui, ui.painter(), badge.center().x, badge, Align::Center, &name, small, text_on(c0));
            let dw = cross_w(base);
            let del = Rect::from_center_size(Pos2::new(row.right() - dw / 2.0, row.center().y), Vec2::splat(dw));
            let hit = Rect::from_min_max(Pos2::new(badge.right() + 8.0, row.center().y - mono_h / 2.0), Pos2::new(del.left() - 6.0, row.center().y + mono_h / 2.0));
            let resp = ui.interact(hit, ui.scope_id().with(("cursor_jump", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Jump to cursor");
            let col = if resp.hovered() { tk.accent_ui } else { tk.fg };
            let t = put(ui, hit.with_min_x(hit.left() + 2.0), &time(*c), reg(base), col);
            if resp.hovered() {
                ui.painter().hline(t.x_range(), t.bottom() - 1.0, Stroke::new(1.0, col));
            }
            if resp.clicked() {
                jump = Some(*c);
            }
            if del_button(ui, tk, del, ui.scope_id().with(("cursor_del", i)), "Remove cursor") {
                remove = Some(i);
            }
            cy += cur_row + 4.0;
        }
        if n > 1 {
            ui.painter().rect_filled(at(l, cy, r - l, 1.0), 0.0, tk.sep);
            cy += 5.0;
            for (i, p) in sorted.windows(2).enumerate() {
                let dt = p[1] - p[0];
                put(ui, at(l, cy, 48.0, line), &format!("Δ{}", i + 1), reg(base), tk.fg_dim);
                let v = put(ui, at(l + 36.0, cy, 200.0, line), &time(dt), reg(base), tk.fg);
                let f = btf_core::timefmt::cursor_frequency(dt, &ts);
                put(ui, at(v.right().ceil() + 6.0, cy, 200.0, line), &format!("({f})"), reg(base), tk.fg_dim);
                cy += line + 4.0;
            }
        }
        if n > 0 {
            cy += if n > 1 { 2.0 } else { -4.0 + 2.0 + 4.0 };
            put(ui, at(l, cy + 4.0, w, line), "Task at cursor", semi(base), tk.fg);
            cy += line + 8.0 + 4.0;
            if body.1.is_some() {
                let tip = ui.interact(at(l, cy, r - l, chips_h), ui.scope_id().with("cores_tip"), Sense::hover());
                let end = core_chips(ui, tk, base, d, l, cy, r, "marks");
                tip.on_hover_text("Same Core Filter as the Legend — also filters the timeline");
                if end - cy != chips_h {
                    ui.data_mut(|m| m.insert_temp(chips_id, end - cy));
                    ui.ctx().request_repaint();
                }
                cy = end + 8.0;
            }
            let mut placed: Vec<(i64, usize)> = d.cursors.iter().copied().zip(1..).collect();
            placed.sort_unstable();
            if let Some(ns) = task_table(ui, tk, base, d, &placed, dec, l, cy, r, hdr_h, row_h) {
                jump = Some(ns);
            }
            cy += hdr_h + n as f32 * row_h + 10.0;
        } else {
            cy += 6.0;
        }
        let b = qbtn_at(ui, tk, base, at(l, cy, r - l, btn_h(base)), "Clear All", n > 0, ui.scope_id().with("clear_cursors"));
        if b.on_hover_text("Clear all cursors (Shift+C)").clicked() {
            d.clear_cursors();
        }
        y = top + body_h + MARGIN;
    } else {
        y = top - 1.0 + MARGIN;
    }
    if let Some(i) = remove.filter(|i| *i < d.cursors.len()) {
        d.push_undo();
        d.cursors.remove(i);
    }

    // ---- Cursor Range
    let rng = sorted.first().zip(sorted.last()).filter(|_| n > 1).map(|(a, b)| (*a, *b));
    let rows = rng.map(|(a, b)| range_rows(d, a, b, dec));
    let hint = "Place 2 or more cursors to measure a range";
    let hint_g = hint_text(ui, hint, base, tk.fg_dim, r - l);
    let body_h = match &rows {
        Some(v) => v.len() as f32 * (line + 5.0) - 5.0 + 2.0 + PAD,
        None => hint_g.size().y + 2.0 + PAD,
    };
    let top = card(ui, tk, base, x, y, w, &mut st.open[1], "Cursor Range", rows.as_ref().map(|_| "A–B".into()), body_h);
    if st.open[1] {
        match &rows {
            Some(v) => {
                let mut cy = top + 2.0;
                for (k, val) in v {
                    let row = at(l, cy, r - l, line);
                    let name = put(ui, row, k, reg(base), tk.fg_dim);
                    let val = elide_f(ui, val, reg(base), row.right() - name.right() - 12.0);
                    put_right(ui, row, &val, reg(base), tk.fg);
                    cy += line + 5.0;
                }
            }
            None => ui.painter().galley(Pos2::new(l, top + 2.0 - qt_text_dy(ui, base)), hint_g, tk.fg_dim),
        }
        y = top + body_h + MARGIN;
    } else {
        y = top - 1.0 + MARGIN;
    }

    // ---- Marks: takes what is left of the page
    let marks = entries(d);
    let items = ["Export Marks", "Import Marks", "Clear B", "Clear A", "Clear M", "Session", "Import Session"];
    let (rects, flow_h) = flow(ui, base, &items, l, r);
    let empty = hint_text(ui, "No bookmarks or annotations yet, and no measurements. Right-click the Timeline or press B / A to add a mark; Ctrl+drag to measure.", base, tk.fg_dim, r - l);
    let least = if marks.is_empty() { empty.size().y } else { LIST_MIN };
    let around = card_head_h(ui, base) + 2.0 + 10.0 + flow_h + PAD;
    let list_h = (origin.y + view_h - EDGE - y - around).max(least).floor();
    let body_h = 2.0 + list_h + 10.0 + flow_h + PAD;
    let top = card(ui, tk, base, x, y, w, &mut st.open[2], "Marks", (!marks.is_empty()).then(|| marks.len().to_string()), body_h);
    let mut run: Option<FileAction> = None;
    let bottom = if st.open[2] {
        let list = at(l, top + 2.0, r - l, list_h);
        if marks.is_empty() {
            ui.painter().galley(list.min - Vec2::new(0.0, qt_text_dy(ui, base)), empty, tk.fg_dim);
        } else {
            jump = mark_list(ui, tk, base, d, st, &marks, list, dec).or(jump);
        }
        let fy = list.bottom() + 10.0;
        let on = [!marks.is_empty(), true, !d.bookmarks.is_empty(), !d.annotations.is_empty(), !d.measurements.is_empty(), true, true];
        let tips = [
            "Export Marks (bookmarks + annotations + measurements) to a CSV file",
            "Import Marks (bookmarks + annotations + measurements) from a CSV file",
            "Clear all bookmarks (Shift+B)",
            "Clear all annotations (Shift+A)",
            "Clear all measurements",
            "Export portable session JSON (cursors, marks, viewport — Web compatible)",
            "Import portable session JSON",
        ];
        for (i, s) in items.iter().enumerate() {
            let b: Response = qbtn_at(ui, tk, base, rects[i].translate(Vec2::new(0.0, fy)), s, on[i], ui.scope_id().with(("marks_btn", i)));
            if !b.on_hover_text(tips[i]).clicked() {
                continue;
            }
            match i {
                0 => run = Some(BtfApp::export_marks),
                1 => run = Some(BtfApp::import_marks),
                2 => {
                    d.push_undo();
                    d.bookmarks.clear();
                }
                3 => {
                    d.push_undo();
                    d.annotations.clear();
                }
                4 => d.clear_measurements(),
                5 => run = Some(BtfApp::export_session),
                _ => run = Some(BtfApp::import_session),
            }
        }
        top + body_h
    } else {
        top - 1.0
    };
    if let Some(ns) = jump {
        d.jump_to(ns as f64);
    }
    ui.allocate_rect(Rect::from_min_max(origin, Pos2::new(origin.x + page_w, bottom + EDGE)), Sense::hover());
    run
}

/// "Task at cursor": the cursors by time, each with its number on the
/// timeline (in the order they were placed). Returns the time of a clicked row.
#[allow(clippy::too_many_arguments)]
fn task_table(ui: &mut Ui, tk: &Tokens, base: f32, d: &Doc, placed: &[(i64, usize)], dec: usize, l: f32, y: f32, r: f32, hdr_h: f32, row_h: f32) -> Option<i64> {
    let ts = &d.trace.time_scale;
    let time = |v: i64| format_time_web(v as f64, ts, dec);
    let f = reg(base);
    let &(first, first_no) = placed.first()?;
    let rows: Vec<[String; 4]> = placed
        .iter()
        .enumerate()
        .map(|(i, (ns, no))| [format!("C{no}"), time(*ns), tasks_at(d, *ns), if i == 0 { "—".into() } else { format!("+{}", time(ns - first)) }])
        .collect();
    let delta = format!("Δ C{first_no}");
    let heads = ["#", "Time", "Task", delta.as_str()];
    let fit = |c: usize| {
        let cell = rows.iter().map(|v| adv(ui, &v[c], &f).ceil() + 14.0).fold(0.0, f32::max);
        cell.max(adv(ui, heads[c], &semi(base)).ceil() + 14.0)
    };
    let (w0, w1, w3) = (fit(0), fit(1), fit(3));
    // Without room for the task the last column is told by the tip instead.
    let deltas = r - l - w0 - w1 - w3 >= 4.0 * base;
    let task_w = (r - l - w0 - w1 - if deltas { w3 } else { 0.0 }).max(30.0);
    let clip = Rect::from_min_max(Pos2::new(l, y), Pos2::new(r, y + hdr_h + rows.len() as f32 * row_h));
    let pa = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    pa.rect_filled(at(l, y, r - l, hdr_h), R_SM, mix(tk.win_base, tk.fg, 0.07));
    let xs = [l, l + w0, l + w0 + w1, l + w0 + w1 + task_w];
    for (c, h) in heads.iter().enumerate() {
        let line = at(xs[c], y, 0.0, hdr_h);
        if c == 3 {
            if !deltas {
                continue;
            }
            qt_text(ui, &pa, xs[3] + w3 - 7.0, line, Align::Max, h, semi(base), tk.fg_dim);
        } else {
            qt_text(ui, &pa, xs[c] + 7.0, line, Align::Min, h, semi(base), tk.fg_dim);
        }
    }
    let mut out = None;
    for (i, v) in rows.iter().enumerate() {
        let line = at(l, y + hdr_h + i as f32 * row_h, r - l, row_h);
        if ui.rect_contains_pointer(line) {
            pa.rect_filled(line, R_SM, tk.hover);
        }
        for c in 0..3 {
            let s = if c == 2 { elide_f(ui, &v[2], f.clone(), task_w - 14.0) } else { v[c].clone() };
            qt_text(ui, &pa, xs[c] + 7.0, line, Align::Min, &s, f.clone(), tk.fg);
        }
        if deltas {
            qt_text(ui, &pa, xs[3] + w3 - 7.0, line, Align::Max, &v[3], f.clone(), tk.fg);
        }
        let resp = ui.interact(line, ui.scope_id().with(("task_at", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let over_task = resp.hover_pos().is_some_and(|p| p.x >= xs[2] && p.x < xs[3]);
        if resp.clicked() {
            out = Some(placed[i].0);
        }
        if over_task {
            resp.on_hover_text(if deltas { v[2].clone() } else { format!("{}\n{delta}: {}", v[2], v[3]) });
        }
    }
    out
}

/// The list of marks (`_MarkRowWidget` rows). Returns the time of a clicked
/// one; a measurement is shown right away.
#[allow(clippy::too_many_arguments)]
fn mark_list(ui: &mut Ui, tk: &Tokens, base: f32, d: &mut Doc, st: &mut MarksState, marks: &[Entry], list: Rect, dec: usize) -> Option<i64> {
    let ts = d.trace.time_scale.clone();
    ui.painter().rect(list, R_MD, tk.input_bg, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
    let inner = list.shrink(4.0);
    let row_h = MARK_ROW.max(crate::theme::row_h(base).round() + 4.0);
    let edit_h = (fm_h(ui, &reg(base)) + 8.0).min(row_h - 4.0);
    let edit_y = ((row_h - edit_h) / 2.0).floor();
    let cross = cross_w(base).min(row_h - 2.0);
    let mut jump = None;
    let mut del = None;
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("mark_list").max_rect(inner));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    let area = egui::ScrollArea::vertical().id_salt("mark_rows").auto_shrink([false, false]);
    qt_scroll(&mut child, |ui, _| area.show_viewport(ui, |ui, view| {
        let (all, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), marks.len() as f32 * row_h), Sense::hover());
        let row_at = |i: usize| at(all.left(), all.top() + i as f32 * row_h, all.width(), row_h);
        let first = (view.top() / row_h).floor().max(0.0) as usize;
        let last = ((view.bottom() / row_h).ceil() as usize).min(marks.len());
        for (i, m) in marks.iter().enumerate().take(last).skip(first) {
            let row = row_at(i);
            let key = m.key();
            let resp = ui.interact(row, ui.scope_id().with(("mark", key)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let picked = st.picked == Some(key);
            if picked {
                ui.painter().rect_filled(row, R_SM, tk.selected);
            } else if resp.contains_pointer() {
                ui.painter().rect_filled(row, R_SM, tk.hover);
            }
            let kind = match m.kind {
                Kind::Bookmark => "Bookmark",
                Kind::Annotation => "Annotation",
                Kind::Measurement => "Measurement",
            };
            let badge = at(row.left() + 6.0, row.top() + ((row_h - 18.0) / 2.0).floor(), 18.0, 18.0);
            ui.painter().circle_filled(badge.center(), 9.0, m.color);
            qt_text(ui, ui.painter(), badge.center().x, badge, Align::Center, &kind[..1], bld(10.0), Color32::BLACK);
            let time = |v: i64| format_time_web(v as f64, &ts, dec);
            let when = m.end.map_or_else(|| time(m.ns), |end| format!("Δ {}", time(end - m.ns)));
            let tw = 56f32.max(adv(ui, &when, &reg(base)).ceil());
            let tr = at(badge.right() + 8.0, row.top(), tw, row_h);
            let under = if picked { tk.selected } else { tk.input_bg };
            put(ui, tr, &when, reg(base), readable_on(under, if m.end.is_some() { m.color } else { tk.fg_dim }, 4.5));
            let over = resp.hover_pos();
            if resp.clicked() {
                st.picked = Some(key);
                match d.measurements.iter().find(|x| m.end.is_some() && x.id == m.id).cloned() {
                    Some(x) => d.show_measurement(&x),
                    None => jump = Some(m.ns),
                }
            }
            if let Some(p) = over {
                if badge.contains(p) {
                    resp.on_hover_text(kind);
                } else if tr.contains(p) {
                    resp.on_hover_text(match m.end {
                        Some(end) => format!("Measurement: {} → {}", time(m.ns), time(end)),
                        None => format!("{kind} @ {when}"),
                    });
                }
            }
            let x = Rect::from_center_size(Pos2::new(row.right() - 6.0 - cross / 2.0, row.center().y), Vec2::splat(cross));
            let er = Rect::from_min_max(Pos2::new(tr.right() + 4.0, row.top() + edit_y), Pos2::new(x.left() - 4.0, row.top() + edit_y + edit_h));
            label_edit(ui, tk, base, d, m, er, dec);
            crate::win::mark(ui.ctx(), &format!("mark_del/{i}"), x);
            if del_button(ui, tk, x, ui.scope_id().with(("mark_del", key)), "Delete mark") {
                del = Some(key);
            }
        }
    }));
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    if !typing && crate::win::main_active(ui.ctx()) && ui.rect_contains_pointer(list) && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
        del = del.or(st.picked);
    }
    if let Some(key) = del {
        if marks.iter().any(|m| m.key() == key) {
            d.push_undo();
            match key {
                (Kind::Bookmark, id) => d.bookmarks.retain(|m| m.id != id),
                (Kind::Annotation, id) => d.annotations.retain(|m| m.id != id),
                (Kind::Measurement, id) => d.measurements.retain(|m| m.id != id),
            }
        }
        st.picked = None;
    }
    jump
}

/// The label of a mark: plain text that gets a frame under the mouse. What is
/// typed counts at once, as the page or the tab may change before the field is
/// left. An empty bookmark gets its name back, shown when the field is left.
fn label_edit(ui: &mut Ui, tk: &Tokens, base: f32, d: &mut Doc, m: &Entry, r: Rect, dec: usize) {
    // Every trace counts its marks from 1.
    let id = ui.scope_id().with(("mark_label", d.id, m.key()));
    let draft_id = id.with("draft");
    let focused = ui.memory(|x| x.has_focus(id));
    if !focused {
        ui.data_mut(|x| x.remove::<String>(draft_id));
    }
    let mut text: String = ui.data(|x| x.get_temp(draft_id)).unwrap_or_else(|| m.label.clone());
    if focused {
        ui.painter().rect_filled(r, R_SM, tk.input_bg);
    }
    let f = reg(base);
    let row = ui.ctx().fonts_mut(|x| x.row_height(&f));
    let inner = Rect::from_min_max(Pos2::new(r.left() + 7.0, r.center().y - row / 2.0), Pos2::new(r.right() - 7.0, r.center().y + row / 2.0));
    let edit = egui::TextEdit::singleline(&mut text).id(id).font(f).text_color(tk.fg).hint_text("label…").frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(inner.width());
    let resp = ui.put(inner, edit);
    let edge = if resp.has_focus() {
        Some(tk.focus)
    } else {
        ui.rect_contains_pointer(r).then_some(tk.control_border)
    };
    if let Some(c) = edge {
        ui.painter().rect_stroke(r, R_SM, Stroke::new(1.0, c), StrokeKind::Inside);
    }
    if resp.changed() {
        d.rename_mark(m.kind, m.id, &text, dec);
        ui.data_mut(|x| x.insert_temp(draft_id, text));
    }
}

impl Doc {
    /// `_on_mark_label_edited`
    pub(crate) fn rename_mark(&mut self, kind: Kind, id: u64, text: &str, dec: usize) {
        let ts = self.trace.time_scale.clone();
        let text = text.trim();
        if kind == Kind::Measurement {
            if let Some(m) = self.measurements.iter_mut().find(|m| m.id == id) {
                m.label = text.to_string();
            }
            return;
        }
        let bookmark = kind == Kind::Bookmark;
        let list = if bookmark { &mut self.bookmarks } else { &mut self.annotations };
        let Some(m) = list.iter_mut().find(|m| m.id == id) else { return };
        let label = if text.is_empty() && bookmark { format!("Bookmark @{}", format_time_web(m.ns as f64, &ts, dec)) } else { text.to_string() };
        if m.label != label {
            m.label = label;
            // Notes are part of what Find searches.
            crate::panels::sync_find(self);
        }
    }
}

#[cfg(test)]
impl MarksState {
    pub(crate) fn shut_all(&mut self) {
        self.open = [false; 3];
    }

    pub(crate) fn page_rect(&self) -> Rect {
        self.rect
    }
}
