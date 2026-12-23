//! The overview map (`_NavigatorPopup`): the whole trace in 260×130 points
//! at the bottom right of the timeline, with an orange frame around the part
//! in view. It appears when the view moves and fades away after a while. A
//! press outside the frame jumps there, dragging the frame moves the view.
//!
//! The picture is painted pixel by pixel the way Qt does it without
//! antialiasing, so both apps show the same map. Its time runs from left to
//! right in both layouts of the timeline.

use crate::app::ViewCfg;
use crate::doc::Doc;
use crate::theme::sti_color;
use crate::timeline::{ColorCache, Row, RowKind};
use btf_core::plot::misc;
use btf_core::TaskSegment;
use egui::{Color32, ColorImage, CursorIcon, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2};
use std::hash::{Hash, Hasher};

const W: usize = 260;
const H: usize = 130;
/// The gap to the edge of the timeline.
const MARGIN: f32 = 8.0;
const FADE_IN: f64 = 0.08;
const FADE_OUT: f64 = 0.35;
/// How long the map stays once nothing moves.
const STAY: f64 = 1.8;
/// The map waits for a movement to pause before it appears.
const AFTER_ZOOM: f64 = 0.08;
const AFTER_TIME: f64 = 0.04;
const AFTER_ROWS: f64 = 0.12;

// ------------------------------------------------------------------ painting

/// A premultiplied colour (`QImage::Format_ARGB32_Premultiplied`).
type Px = [u8; 4];

/// `qPremultiply` and `BYTE_MUL` of Qt: `v / 255`, rounded.
fn div255(v: u32) -> u8 {
    ((v + (v >> 8) + 128) >> 8) as u8
}

fn premul(c: Color32, a: u8) -> Px {
    let m = |v: u8| div255(u32::from(v) * u32::from(a));
    [m(c.r()), m(c.g()), m(c.b()), a]
}

fn over(dst: Px, src: Px) -> Px {
    let k = 255 - u32::from(src[3]);
    std::array::from_fn(|i| src[i].wrapping_add(div255(u32::from(dst[i]) * k)))
}

/// `qRound`
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Coordinates in 1/64 pixels, as Qt's rasteriser has them.
fn fixed(v: f64) -> i32 {
    round(v * 64.0)
}

#[derive(Clone)]
struct Canvas(Vec<Px>);

/// The colours of the map, but those of the tasks.
struct Ink {
    back: Px,
    /// The events of an open channel, and of a closed one.
    wave: Px,
    dot: Px,
    /// The line around the part in view, and its fill.
    pen: Px,
    fill: Px,
}

impl Ink {
    fn new(dark: bool) -> Ink {
        let tk = crate::theme::tokens(dark);
        let line = premul(tk.accent_ui, 255);
        Ink { back: premul(tk.menu_bg, 240), wave: line, dot: line, pen: line, fill: premul(tk.accent_ui, 46) }
    }
}

impl Canvas {
    fn put(&mut self, x: i32, y: i32, c: Px) {
        if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
            let p = &mut self.0[y as usize * W + x as usize];
            *p = over(*p, c);
        }
    }

    /// `fillRect(QRectF, color)`
    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, c: Px) {
        let clip = |v: f64, max: usize| round(v).clamp(0, max as i32) as usize;
        let (x1, x2) = (clip(x, W), clip(x + w, W));
        for row in clip(y, H)..clip(y + h, H) {
            for p in &mut self.0[row * W + x1.min(x2)..row * W + x2] {
                *p = over(*p, c);
            }
        }
    }

    /// `drawEllipse(center, 2, 2)` without a pen.
    fn dot(&mut self, cx: f64, cy: f64, c: Px) {
        // The circle as Qt flattens it: how far from the centre a line is,
        // and half its length there, in 1/64 pixels.
        const EDGE: [(i32, i32); 9] = [(0, 128), (12, 128), (26, 126), (50, 118), (91, 91), (118, 50), (125, 26), (127, 13), (128, 0)];
        let (fx, fy) = (fixed(cx), fixed(cy));
        for y in (fy >> 6) - 3..=(fy >> 6) + 3 {
            let off = (y * 64 + 32 - fy).abs();
            let Some(i) = EDGE.windows(2).position(|e| (e[0].0..e[1].0).contains(&off)) else { continue };
            let ((d1, w1), (d2, w2)) = (EDGE[i], EDGE[i + 1]);
            let half = f64::from(w1) + f64::from(w2 - w1) * f64::from(off - d1) / f64::from(d2 - d1);
            for x in (fx >> 6) - 3..=(fx >> 6) + 3 {
                let m = f64::from(x * 64 + 32 - fx);
                if -half < m && m <= half {
                    self.put(x, y, c);
                }
            }
        }
    }

    /// `drawPolyline` with a pen of one pixel.
    fn polyline(&mut self, pts: &[(f64, f64)], c: Px) {
        let mut last = None;
        for (i, w) in pts.windows(2).enumerate() {
            let f = |v: f64| (v * 64.0) as i64;
            let (a, b) = ((f(w[0].0), f(w[0].1)), (f(w[1].0), f(w[1].1)));
            // Along the longer side, one pixel for every step.
            let steep = (b.0 - a.0).abs() < (b.1 - a.1).abs();
            let flip = |p: (i64, i64)| if steep { (p.1, p.0) } else { p };
            let (mut p, mut q) = (flip(a), flip(b));
            let back = p.0 > q.0;
            if back {
                std::mem::swap(&mut p, &mut q);
            }
            if p.0 == q.0 {
                continue;
            }
            let inc = (q.1 - p.1) * 65536 / (q.0 - p.0);
            let mut other = p.1 << 10;
            // The square ends of the line's own two ends.
            if (i == 0 && !back) || (i + 2 == pts.len() && back) {
                p.0 -= 32;
                other -= inc >> 1;
            }
            if (i == 0 && back) || (i + 2 == pts.len() && !back) {
                q.0 += 32;
            }
            let (from, to) = ((p.0 + 32) >> 6, (q.0 + 32) >> 6);
            other += (((from << 6) + if inc > 0 { 32 } else { 0 } - p.0) * inc) >> 6;
            let mut line: Vec<(i64, i64)> = (from..to).map(|s| (s, (other + (s - from) * inc) >> 16)).map(flip).collect();
            if back {
                line.reverse();
            }
            for px in line {
                if last != Some(px) {
                    self.put(px.0 as i32, px.1 as i32, c);
                    last = Some(px);
                }
            }
        }
    }

    /// The part in view: a line of 1.5 pixels, lightly filled.
    fn frame(&mut self, r: [f64; 4], ink: &Ink) {
        const PEN: i32 = 48;
        let (x1, y1, x2, y2) = (fixed(r[0]), fixed(r[1]), fixed(r[0] + r[2]), fixed(r[1] + r[3]));
        let (pen, fill) = (ink.pen, ink.fill);
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let (cx, cy) = (x * 64 + 32, y * 64 + 32);
                let within = |by: i32| x1 - by < cx && cx <= x2 + by && y1 - by < cy && cy <= y2 + by;
                // The corners are cut (`Qt::BevelJoin`).
                let (dx, dy) = ((x1 - cx).max(cx - x2).max(0), (y1 - cy).max(cy - y2).max(0));
                let corner = dx > 0 && dy > 0;
                let outside = if corner { dx + dy > PEN || (dx + dy == PEN && cx < x2) } else { !within(PEN) };
                if outside {
                    continue;
                }
                if !within(-PEN) {
                    self.put(x, y, pen);
                } else if within(0) {
                    self.put(x, y, fill);
                }
            }
        }
    }
}

/// `_build_nav_bg`: every row of the timeline and its events, without the
/// frame.
fn background(doc: &Doc, rows: &[Row], colors: &mut ColorCache, cfg: &ViewCfg, ink: &Ink) -> Canvas {
    let t = &doc.trace;
    let mut img = Canvas(vec![ink.back; W * H]);
    let x_of = |ns: i64| (ns - t.time_min) as f64 / doc.span() * W as f64;

    enum Paint<'a> {
        Task,
        Blend,
        Fixed(&'a str),
    }
    fn ultra<'a>(a: Option<&'a Vec<TaskSegment>>, b: Option<&'a Vec<TaskSegment>>) -> Option<&'a Vec<TaskSegment>> {
        a.filter(|v| !v.is_empty()).or(b).filter(|v| !v.is_empty())
    }
    let filtered = doc.task_filter_active();
    let lines: Vec<(&Vec<TaskSegment>, Paint)> = rows
        .iter()
        .filter_map(|r| match &r.kind {
            RowKind::Task { mk } => Some((ultra(t.seg_lod_ultra_by_merge_key.get(mk), t.seg_map_by_merge_key.get(mk))?, Paint::Blend)),
            RowKind::CoreSum { core } if !filtered => Some((ultra(t.core_seg_lod_ultra.get(core), t.core_segs.get(core))?, Paint::Task)),
            RowKind::CoreSub { core, raw, .. } => {
                let lod = t.core_task_seg_lod_ultra.get(core).and_then(|m| m.get(raw));
                Some((ultra(lod, t.core_task_segs.get(core).and_then(|m| m.get(raw)))?, Paint::Fixed(raw)))
            }
            _ => None,
        })
        .collect();
    let channels: Vec<_> = t.sti_channels.iter().filter(|_| cfg.show_sti).collect();
    let events: Vec<_> = channels.iter().filter_map(|ch| t.sti_events_by_target.get(*ch).filter(|v| !v.is_empty()).map(|v| (*ch, v))).collect();

    // The height is shared out as in the timeline.
    let sti_h: f64 = channels.iter().map(|ch| f64::from(if doc.sti_expanded.contains(*ch) { cfg.sti_waveform_h } else { cfg.sti_row_h } + cfg.row_gap)).sum();
    let task_h = lines.len() as f64 * f64::from(cfg.row_h + cfg.row_gap);
    let sti_total = if events.is_empty() && lines.is_empty() { 0.0 } else { sti_h / (task_h + sti_h).max(1.0) * H as f64 };
    let task_area = H as f64 - sti_total;
    let row_h = task_area / lines.len().max(1) as f64;
    for (i, (segs, paint)) in lines.iter().enumerate() {
        let y = i as f64 * row_h;
        let h = (row_h - 0.5).max(1.0);
        for s in *segs {
            let c = match paint {
                Paint::Task => premul(colors.task(&s.task), 200),
                Paint::Blend => premul(colors.blended(&s.task, &s.core), 200),
                Paint::Fixed(raw) => premul(colors.task(raw), 210),
            };
            let (x1, x2) = (x_of(s.start), x_of(s.end));
            img.fill(x1, y, (x2 - x1).max(0.5), h, c);
        }
    }
    let sti_row = sti_total / events.len().max(1) as f64;
    for (i, (ch, evs)) in events.iter().enumerate() {
        let y = task_area + i as f64 * sti_row;
        let h = (sti_row - 0.5).max(2.0);
        if !doc.sti_expanded.contains(*ch) {
            for e in *evs {
                img.dot(x_of(e.time), y + h / 2.0, premul(sti_color(&e.note), 255));
            }
            continue;
        }
        let prefs = misc::tag_chart_preferences(t, ch);
        let vals: Vec<(i64, f64)> = evs
            .iter()
            .filter_map(|e| Some((e.time, crate::timeline::tag_value(e, &prefs)?)))
            .collect();
        let (lo, hi) = misc::tag_axis_bounds(&vals.iter().map(|v| v.1).collect::<Vec<_>>(), &prefs);
        if lo.is_finite() && lo != hi {
            let base = misc::tag_transform(lo, &prefs);
            let range = misc::tag_transform(hi, &prefs) - base;
            let mut pts: Vec<(f64, f64)> = vec![];
            for (time, v) in vals {
                let p = (x_of(time), y + h - (misc::tag_transform(v, &prefs) - base) / range * h);
                if let Some(q) = pts.last().filter(|_| cfg.sti_step) {
                    pts.push((p.0, q.1));
                }
                pts.push(p);
            }
            img.polyline(&pts, ink.wave);
        } else {
            for e in *evs {
                img.dot(x_of(e.time), y + h / 2.0, ink.dot);
            }
        }
    }
    img
}

// ------------------------------------------------------------------ geometry

/// The timeline as the map needs it.
pub struct Space {
    /// The timeline without its scroll bars, on the screen.
    pub canvas: Rect,
    /// The rows' whole height, with the ruler.
    pub total_h: f32,
}

/// `_nav_popup_metrics`: the frame's x, y, width and height on the map.
fn indicator(doc: &Doc, total_h: f32) -> [f64; 4] {
    let (w, h) = (W as f64, H as f64);
    let (tmin, span) = (doc.trace.time_min as f64, doc.span());
    // From the timeline's left edge on, with the part behind the labels.
    let at = |px: f32| ((doc.t0 - tmin + f64::from(px - doc.label_width) * doc.tpp).trunc() / span).clamp(0.0, 1.0) * w;
    let (x1, x2) = (at(0.0), at(doc.vp_w - 1.0));
    let total = f64::from(total_h - doc.ruler()).max(1.0);
    let visible = f64::from(doc.vp_h - doc.ruler()).max(1.0);
    let (y, vh) = if total <= visible {
        (0.0, h)
    } else {
        let size = (visible / total * h).max(2.0);
        (f64::from(doc.scroll_y) / (total - visible) * (h - size).max(0.0), size)
    };
    let y = y.clamp(0.0, h);
    [x1, y, (x2 - x1).max(1.5), vh.min(h - y).max(1.5)]
}

/// Moves the view to a part of the way through the trace and the rows, each
/// from 0 to 1 (`_nav_popup_jump_to`, `_nav_popup_apply_from_indicator_pos`).
fn go(doc: &mut Doc, total_h: f32, x: f64, y: f64) {
    if !doc.at_fit() {
        let tmin = doc.trace.time_min as f64;
        let vis = (f64::from((doc.vp_w - doc.label_width).max(100.0)) * doc.tpp).trunc();
        let lo = tmin + (x * (doc.span() - vis).max(0.0)).trunc();
        // The middle of this span comes to the middle of the time area.
        let mid = f64::from((doc.vp_w - doc.label_width) / 2.0) * doc.tpp;
        doc.t0 = lo + (vis / 2.0).floor() - mid;
        doc.clamp_view();
    }
    let hidden = (total_h - doc.ruler()).max(1.0) - (doc.vp_h - doc.ruler()).max(1.0);
    doc.scroll_y = (y as f32 * hidden.max(0.0)).round().clamp(0.0, hidden.max(0.0));
}

// ------------------------------------------------------------------ the window

#[derive(Clone, Copy, Default, PartialEq)]
enum Fade {
    #[default]
    Hidden,
    Shown,
    /// Since when, and from which opacity.
    In(f64, f32),
    Out(f64, f32),
}

/// What the timeline showed: its scale, its first instant, its first row.
type View = (f64, f64, f32, bool);

#[derive(Default)]
pub struct Nav {
    fade: Fade,
    show_at: Option<f64>,
    hide_at: Option<f64>,
    view: Option<View>,
    /// The frame this was last drawn in: a tab that comes back shows its map.
    pass: u64,
    /// The time scroll bar is held.
    bar: bool,
    /// Where in the orange frame the drag holds it.
    grab: Option<Vec2>,
    bg: Option<(u64, Canvas)>,
    /// The picture on the screen, and what it shows.
    tex: Option<(TextureHandle, u64, [f64; 4])>,
}

impl Nav {
    fn opacity(&self, now: f64) -> f32 {
        let part = |at: f64, len: f64| ((now - at) / len).clamp(0.0, 1.0) as f32;
        match self.fade {
            Fade::Hidden => 0.0,
            Fade::Shown => 1.0,
            Fade::In(at, from) => from + (1.0 - from) * (1.0 - (1.0 - part(at, FADE_IN)).powi(3)),
            Fade::Out(at, from) => from * (1.0 - part(at, FADE_OUT).powi(3)),
        }
    }

    /// `_refresh_nav_pan_window(force_show=True)`
    fn show(&mut self, now: f64) {
        self.show_at = None;
        self.hide_at = self.grab.is_none().then_some(now + STAY);
        if !matches!(self.fade, Fade::Shown | Fade::In(..)) {
            self.fade = Fade::In(now, self.opacity(now));
        }
    }

    pub fn visible(&self) -> bool {
        self.fade != Fade::Hidden
    }

    /// The orange frame as last drawn.
    #[cfg(test)]
    pub fn frame(&self) -> [f64; 4] {
        self.tex.as_ref().unwrap().2
    }

    /// Whether the map has the pointer: then the timeline does not, except
    /// for the wheel.
    pub fn holds(&self, ui: &Ui, canvas: Rect) -> bool {
        self.grab.is_some() || (self.visible() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| self.rect(ui, canvas).contains(q)))
    }

    fn rect(&self, ui: &Ui, canvas: Rect) -> Rect {
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let size = Vec2::new(W as f32, H as f32);
        let at = (canvas.max - size - Vec2::splat(MARGIN)).max(canvas.min);
        Rect::from_min_size(Pos2::new(snap(at.x), snap(at.y)), size)
    }

    /// Presses and drags; call it after the timeline's own `interact`, which
    /// it covers, and before anything reads the view.
    pub fn input(&mut self, ui: &mut Ui, doc: &mut Doc, sp: &Space) {
        let now = ui.input(|i| i.time);
        if !self.visible() {
            self.grab = None;
            return;
        }
        let rect = self.rect(ui, sp.canvas);
        let resp = ui.interact(rect, ui.scope_id().with("overview_map"), Sense::click_and_drag());
        let (pressed, down, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        let at = at.map(|q| q - rect.min);
        if let Some(q) = at.filter(|_| pressed && resp.is_pointer_button_down_on()) {
            self.press(doc, sp.total_h, q);
            self.show(now);
        } else if let (Some(_), Some(q)) = (self.grab, at) {
            if down && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                self.drag(doc, sp.total_h, q);
            }
            if !down {
                self.grab = None;
            }
            self.show(now);
        } else if !down {
            self.grab = None;
        }
        if self.grab.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    /// `_nav_popup_handle_press`: takes hold of the frame, or jumps.
    fn press(&mut self, doc: &mut Doc, total_h: f32, q: Vec2) {
        let f = indicator(doc, total_h);
        let (x, y) = (f64::from(q.x), f64::from(q.y));
        self.grab = None;
        if (f[0]..=f[0] + f[2]).contains(&x) && (f[1]..=f[1] + f[3]).contains(&y) {
            self.grab = Some(q - Vec2::new(f[0] as f32, f[1] as f32));
        } else {
            go(doc, total_h, (x / W as f64).clamp(0.0, 1.0), (y / H as f64).clamp(0.0, 1.0));
        }
    }

    /// `_nav_popup_handle_drag`
    fn drag(&mut self, doc: &mut Doc, total_h: f32, q: Vec2) {
        let Some(g) = self.grab else { return };
        let f = indicator(doc, total_h);
        let part = |v: f32, size: f64, frame: f64| f64::from(v).clamp(0.0, (size - frame).max(0.0)) / (size - frame).max(1.0);
        go(doc, total_h, part(q.x - g.x, W as f64, f[2]), part(q.y - g.y, H as f64, f[3]));
    }

    /// The timers, then the map itself. `bar`: the time scroll bar is held.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, ui: &mut Ui, doc: &Doc, sp: &Space, rows: &[Row], colors: &mut ColorCache, cfg: &ViewCfg, dark: bool, bar: bool) {
        let now = ui.input(|i| i.time);
        let pass = ui.ctx().cumulative_pass_nr();
        let view = (doc.tpp, doc.t0, doc.scroll_y, doc.vertical);
        let old = self.view.replace(view).filter(|_| pass <= self.pass + 1);
        self.pass = pass;
        let was_bar = std::mem::replace(&mut self.bar, bar);
        match old {
            Some(old) if old == view && was_bar == bar => {}
            Some(old) if old.3 == view.3 && !bar && !was_bar => {
                let wait = if old.0 != view.0 {
                    AFTER_ZOOM
                } else if old.1 != view.1 {
                    AFTER_TIME
                } else {
                    AFTER_ROWS
                };
                self.show_at = Some(now + wait);
                if self.visible() {
                    self.hide_at = self.grab.is_none().then_some(now + STAY);
                }
            }
            _ => self.show(now),
        }
        if self.show_at.is_some_and(|t| now >= t) {
            self.show(now);
        }
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            self.fade = Fade::Out(now, self.opacity(now));
        }
        match self.fade {
            Fade::In(at, _) if now >= at + FADE_IN => self.fade = Fade::Shown,
            Fade::Out(at, _) if now >= at + FADE_OUT => self.fade = Fade::Hidden,
            _ => {}
        }
        if matches!(self.fade, Fade::In(..) | Fade::Out(..)) {
            ui.ctx().request_repaint();
        }
        if let Some(t) = [self.show_at, self.hide_at].into_iter().flatten().reduce(f64::min) {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((t - now).max(0.0)));
        }
        if !self.visible() || !cfg.overview_map {
            return;
        }

        let key = key(doc, rows, cfg, dark);
        if self.bg.as_ref().is_none_or(|b| b.0 != key) {
            self.bg = Some((key, background(doc, rows, colors, cfg, &Ink::new(dark))));
        }
        let f = indicator(doc, sp.total_h);
        if self.tex.as_ref().is_none_or(|t| (t.1, t.2) != (key, f)) {
            let mut img = self.bg.as_ref().unwrap().1.clone();
            img.frame(f, &Ink::new(dark));
            let img = image(&img);
            match &mut self.tex {
                Some(t) => {
                    t.0.set(img, TextureOptions::NEAREST);
                    (t.1, t.2) = (key, f);
                }
                None => self.tex = Some((ui.ctx().load_texture("overview_map", img, TextureOptions::NEAREST), key, f)),
            }
        }
        let a = (self.opacity(now) * 255.0).round() as u8;
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let (r, tint) = (self.rect(ui, sp.canvas), Color32::from_rgba_premultiplied(a, a, a, a));
        let p = ui.painter_at(sp.canvas);
        p.add(egui::epaint::RectShape::filled(r, crate::theme::R_MD, tint).with_texture(self.tex.as_ref().unwrap().0.id(), uv));
        let line = crate::theme::tokens(dark).control_border.gamma_multiply(self.opacity(now) as f32);
        p.rect_stroke(r, crate::theme::R_MD, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
    }
}

fn image(c: &Canvas) -> ColorImage {
    ColorImage::new([W, H], c.0.iter().map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect())
}

/// All that the background depends on.
fn key(doc: &Doc, rows: &[Row], cfg: &ViewCfg, dark: bool) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    let tk = crate::theme::tokens(dark);
    (tk.menu_bg, tk.accent_ui).hash(&mut h);
    (doc.trace.uid(), dark, doc.core_view, doc.task_filter_active()).hash(&mut h);
    (cfg.show_sti, cfg.sti_step, cfg.colorblind).hash(&mut h);
    [cfg.row_h, cfg.row_gap, cfg.sti_row_h, cfg.sti_waveform_h].map(f32::to_bits).hash(&mut h);
    for r in rows {
        match &r.kind {
            RowKind::Task { mk } => mk.hash(&mut h),
            RowKind::CoreSum { core } => (0, core).hash(&mut h),
            RowKind::CoreSub { core, raw, .. } => (core, raw).hash(&mut h),
            _ => {}
        }
    }
    let mut open: Vec<_> = doc.sti_expanded.iter().collect();
    open.sort();
    open.hash(&mut h);
    for ch in open {
        let p = misc::tag_chart_preferences(&doc.trace, ch);
        (p.format, p.scale, p.include_zero).hash(&mut h);
    }
    h.finish()
}

/// A press on the map; or, from where `grab` takes hold of the frame, a drag.
#[cfg(test)]
pub(crate) fn test_move(doc: &mut Doc, total_h: f32, grab: Option<Vec2>, q: Vec2) {
    let mut nav = Nav { grab, ..Default::default() };
    if grab.is_some() {
        nav.drag(doc, total_h, q);
    } else {
        nav.press(doc, total_h, q);
    }
}

/// The map with its frame in the colours of the Python app, as RGBA with
/// premultiplied alpha.
#[cfg(test)]
pub(crate) fn test_map(doc: &Doc, cfg: &ViewCfg, dark: bool, total_h: f32) -> Vec<Px> {
    let mut colors = ColorCache::default();
    colors.reset_if(dark, cfg.colorblind);
    let (rows, _) = crate::timeline::build_rows(doc, cfg);
    let hex = crate::theme::hex;
    let (gray, alpha) = if dark { (30, 230) } else { (245, 235) };
    let ink = Ink {
        back: premul(Color32::from_gray(gray), alpha),
        wave: premul(hex(0x5BC8FF), 255),
        dot: premul(hex(0x80DFFF), 255),
        pen: premul(hex(0xFF8C00), 255),
        fill: premul(hex(0xFF8C00), 35),
    };
    let mut img = background(doc, &rows, &mut colors, cfg, &ink);
    img.frame(indicator(doc, total_h), &ink);
    img.0
}
