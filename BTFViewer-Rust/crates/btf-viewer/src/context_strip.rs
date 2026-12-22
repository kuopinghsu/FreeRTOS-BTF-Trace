//! The strip above the timeline (`_context_strip`): capture problems, the
//! evidence jump history and the offer to limit Statistics to the cursors.
use egui::{Align, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::app::BtfApp;
use crate::compare_dialog::{qt_line_h, qt_text};
use crate::notebook_dialog::{adv, bld, reg};
use crate::theme::{hex, Tokens};
use btf_core::trace_health::{trace_quality_report, QualityGroup};

/// One evidence jump (`push_evidence_entry`).
#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Evidence {
    pub ns: i64,
    pub task: String,
    pub source: String,
}

impl Evidence {
    /// `format_evidence_inspector`
    fn text(&self) -> String {
        let task = if self.task.trim().is_empty() { String::new() } else { format!("Task: {} · ", self.task) };
        let source = if self.source.trim().is_empty() { String::new() } else { format!("Source: {} · ", self.source) };
        format!("{task}{source}Time: {}", self.ns)
    }
}

#[derive(Default)]
pub(crate) struct ContextStrip {
    /// "Review details" is open.
    details: bool,
    /// The cursor count the scope helper was closed at.
    dismissed: Option<usize>,
    /// Evidence jumps, and the one shown.
    jumps: Vec<Evidence>,
    at: usize,
    /// The trace and cursors of the last frame.
    seen: Option<(u64, Vec<i64>)>,
    /// `trace_quality_report` of the trace at this address.
    quality: Option<(u64, String, Vec<QualityGroup>)>,
}

impl ContextStrip {
    pub(crate) fn record(&mut self, e: Evidence) {
        self.jumps.truncate(self.at + 1);
        self.jumps.push(e);
        self.at = self.jumps.len() - 1;
    }
}

const PAD_X: f32 = 12.0;
const GAP: f32 = 8.0;

/// `text` broken at `w`.
fn wrap(ui: &Ui, text: &str, f: &FontId, w: f32) -> Vec<String> {
    let g = ui.painter().layout(text.to_string(), f.clone(), Color32::WHITE, w.max(20.0));
    g.rows.iter().map(|r| r.row.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_string()).collect()
}

fn paint_lines(ui: &Ui, x: f32, r: Rect, lines: &[String], f: &FontId, lh: f32, c: Color32) {
    let top = r.center().y - lines.len() as f32 * lh / 2.0;
    for (i, l) in lines.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(x, top + i as f32 * lh), Vec2::new(r.width(), lh));
        qt_text(ui, ui.painter(), x, row, Align::Min, l, f.clone(), c);
    }
}

/// `helper_banner_btn` / `helper_banner_btn_primary`
fn button(ui: &Ui, tk: &Tokens, px: f32, r: Rect, text: &str, primary: bool, enabled: bool) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(("strip", text)), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let (bg, fg, line) = match (primary, hot) {
        (true, false) => (tk.tb_checked_bg, tk.tb_checked_fg, tk.accent),
        (true, true) => (tk.accent, tk.tb_checked_fg, tk.accent),
        (false, false) => (tk.mid, if enabled { tk.fg } else { tk.tb_disabled }, tk.sep),
        (false, true) => (tk.tb_hover, tk.fg, tk.sep),
    };
    ui.painter().rect(r, 4.0, bg, Stroke::new(1.0, line), StrokeKind::Inside);
    qt_text(ui, ui.painter(), r.center().x, r, Align::Center, text, reg(px), fg);
    if hot { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }.clicked()
}

impl BtfApp {
    /// `_record_evidence_jump`
    pub(crate) fn record_evidence(&mut self, ns: i64, task: &str, source: &str) {
        self.strip.record(Evidence { ns, task: task.into(), source: source.into() });
        self.suspend_report_expansion_for_evidence();
    }

    fn step_evidence(&mut self, by: isize) {
        let Some(at) = self.strip.at.checked_add_signed(by).filter(|i| *i < self.strip.jumps.len()) else { return };
        self.strip.at = at;
        let e = self.strip.jumps[at].clone();
        if let Some(d) = self.doc_mut() {
            d.jump_to(e.ns as f64);
        }
        if !e.task.trim().is_empty() {
            crate::ai_panel::highlight(self, e.task.trim());
        }
    }

    /// `set_cursor_times`: with fewer than two cursors the limit goes off, and
    /// stays off until it is turned on again.
    pub(crate) fn sync_cursor_scope(&mut self) {
        let now = self.doc().map(|d| (d.trace.uid(), d.cursors.clone()));
        if now == self.strip.seen {
            return;
        }
        match &now {
            Some((_, c)) if c.len() < 2 => self.limit_to_cursors = false,
            None => self.strip.jumps.clear(),
            _ => {}
        }
        self.strip.seen = now;
    }

    pub(crate) fn context_strip(&mut self, root: &mut Ui) {
        self.sync_cursor_scope();
        let Some(d) = self.doc() else { return };
        let key = d.trace.uid();
        if self.strip.quality.as_ref().is_none_or(|q| q.0 != key) {
            let (summary, groups) = trace_quality_report(&d.trace);
            self.strip.quality = Some((key, summary, groups));
        }
        let n = self.doc().map_or(0, |d| d.cursors.len());
        let offer = n >= 2 && !self.limit_to_cursors;
        if !offer || self.strip.dismissed.is_some_and(|k| k != n) {
            self.strip.dismissed = None;
        }
        let offer = offer && self.strip.dismissed.is_none();
        let (_, summary, groups) = self.strip.quality.clone().unwrap_or_default();
        let bad = !summary.is_empty();
        self.strip.details &= bad;
        let evidence = self.strip.jumps.get(self.strip.at).map(Evidence::text);
        if !bad && !offer && evidence.is_none() {
            return;
        }

        let tk = self.tokens();
        let pt = self.ui_font_pt();
        let px = |n: f32| (n * pt / 8.0).round_ties_even().max(9.0);
        let (f12, f11) = (reg(px(12.0)), reg(px(11.0)));
        let mono = FontId::monospace(px(11.0));
        let (lh12, lh11) = (qt_line_h(root, px(12.0)), qt_line_h(root, px(11.0)));
        let btn_h = lh11 + 6.0;
        let bw = |ui: &Ui, s: &str| adv(ui, s, &f11).ceil() + 18.0;
        let w = root.available_width();
        // Row heights first: the panel needs its size before it is drawn.
        let btns = [if self.strip.details { "Hide details" } else { "Review details" }, "Continue with limitations", "Open capture guidance"];
        let btns_w: f32 = btns.iter().map(|b| bw(root, b) + GAP).sum();
        let sum_lines = if bad { wrap(root, &format!("⚠ {summary}"), &f12, w - 2.0 * PAD_X - btns_w) } else { vec![] };
        let q_h = if bad { (sum_lines.len() as f32 * lh12).max(btn_h) + 12.0 } else { 0.0 };
        let mut details: Vec<(String, bool)> = vec![];
        if self.strip.details {
            for (i, g) in groups.iter().enumerate() {
                if i > 0 {
                    details.push((String::new(), false));
                }
                let body = g.lines.iter().map(|l| format!("• {l}")).chain((!g.affected.is_empty()).then(|| format!("Affects: {}", g.affected.join(", "))));
                details.push((g.title.clone(), true));
                details.extend(body.flat_map(|l| wrap(root, &l, &f11, w - 34.0)).map(|l| (l, false)));
            }
        }
        let d_h = if details.is_empty() { 0.0 } else { details.len() as f32 * lh11 + 19.0 };
        let nav_w = bw(root, "Back") + bw(root, "Forward") + 2.0 * GAP;
        let ev_lines = evidence.as_deref().map(|t| wrap(root, t, &mono, w - 2.0 * PAD_X - nav_w)).unwrap_or_default();
        let e_h = if ev_lines.is_empty() { 0.0 } else { (ev_lines.len() as f32 * lh11).max(btn_h) + 12.0 };
        let c_h = if offer { 30.0 + (lh12 - 15.0).max(0.0) } else { 0.0 };

        let (mut toggle, mut go_on, mut guide, mut step, mut enable, mut dismiss) = (false, false, false, 0isize, false, false);
        egui::Panel::top("context_strip").frame(egui::Frame::new().fill(tk.mid)).show_separator_line(false).resizable(false).exact_size(q_h + d_h + e_h + c_h).show(root, |ui| {
            let full = ui.max_rect();
            let hline = |ui: &Ui, y: f32| {
                ui.painter().rect_filled(Rect::from_min_size(Pos2::new(full.left(), y), Vec2::new(full.width(), 1.0)), 0.0, tk.sep);
            };
            let stripe = |ui: &Ui, r: Rect, c: Color32| {
                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, c);
            };
            hline(ui, full.bottom() - 1.0);
            let mut y = full.top();
            let mut row = |h: f32| {
                let r = Rect::from_min_size(Pos2::new(full.left(), y), Vec2::new(full.width(), h));
                y += h;
                r
            };
            let amber = hex(0xD8A13A);
            if bad {
                let r = row(q_h);
                stripe(ui, r, amber);
                paint_lines(ui, r.left() + PAD_X, r, &sum_lines, &f12, lh12, tk.fg);
                let mut x = r.right() - PAD_X - btns_w + GAP;
                for (i, b) in btns.iter().enumerate() {
                    let bwid = bw(ui, b);
                    let hit = button(ui, &tk, px(11.0), Rect::from_center_size(Pos2::new(x + bwid / 2.0, r.center().y), Vec2::new(bwid, btn_h)), b, false, true);
                    match i {
                        0 => toggle = hit,
                        1 => go_on = hit,
                        _ => guide = hit,
                    }
                    x += bwid + GAP;
                }
            }
            if !details.is_empty() {
                let r = row(d_h);
                hline(ui, r.top());
                stripe(ui, r, amber);
                for (i, (l, bold)) in details.iter().enumerate() {
                    let lr = Rect::from_min_size(Pos2::new(r.left() + 17.0, r.top() + 9.0 + i as f32 * lh11), Vec2::new(r.width() - 34.0, lh11));
                    qt_text(ui, ui.painter(), lr.left(), lr, Align::Min, l, if *bold { bld(px(11.0)) } else { f11.clone() }, tk.fg);
                }
            }
            if !ev_lines.is_empty() {
                let r = row(e_h);
                hline(ui, r.top());
                stripe(ui, r, tk.chip_accent);
                let mut x = r.left() + PAD_X;
                let (at, len) = (self.strip.at, self.strip.jumps.len());
                for (s, by, on, tip) in [("Back", -1, at > 0, "Previous evidence jump"), ("Forward", 1, at + 1 < len, "Next evidence jump")] {
                    let br = Rect::from_center_size(Pos2::new(x + bw(ui, s) / 2.0, r.center().y), Vec2::new(bw(ui, s), btn_h));
                    if button(ui, &tk, px(11.0), br, s, false, on) {
                        step = by;
                    }
                    ui.interact(br, ui.scope_id().with(("strip_tip", s)), Sense::hover()).on_hover_text(tip);
                    x = br.right() + GAP;
                }
                paint_lines(ui, x, r, &ev_lines, &mono, lh11, tk.sub_text);
            }
            if offer {
                let r = row(c_h);
                hline(ui, r.top());
                stripe(ui, r, tk.chip_accent);
                let t = format!("Use C1–C{n} as analysis Scope");
                let mut x = r.left() + PAD_X;
                paint_lines(ui, x, r, std::slice::from_ref(&t), &f12, lh12, tk.fg);
                x += adv(ui, &t, &f12).ceil() + GAP;
                const ENABLE: &str = "Enable Limit to C1–Cn";
                let br = Rect::from_center_size(Pos2::new(x + bw(ui, ENABLE) / 2.0, r.center().y), Vec2::new(bw(ui, ENABLE), c_h - 12.0));
                enable = button(ui, &tk, px(11.0), br, ENABLE, true, true);
                crate::demo_host::mark(ui.ctx(), "strip:enable", br);
                let close = Rect::from_center_size(Pos2::new(r.right() - PAD_X - 9.0, r.center().y), Vec2::splat(18.0));
                if n > 2 {
                    let warn = format!("{n} cursors define C1–C{n} as earliest-to-latest span; verify this includes the intended incident only.");
                    let area = Rect::from_x_y_ranges(br.right() + GAP..=close.left() - GAP, r.y_range());
                    qt_text(ui, &ui.painter().with_clip_rect(area), area.left(), area, Align::Min, &warn, f11.clone(), tk.sub_text);
                    ui.interact(area, ui.scope_id().with("strip_warn"), Sense::hover()).on_hover_text(warn);
                }
                let resp = ui.interact(close, ui.scope_id().with("strip_close"), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(close, 6.0, tk.list_hover);
                }
                let c = close.center();
                ui.painter().circle_filled(c, 5.7, hex(0x5E5E5E));
                for s in [-1.0, 1.0] {
                    ui.painter().line_segment([c + Vec2::new(-2.0, -2.0 * s), c + Vec2::new(2.0, 2.0 * s)], Stroke::new(1.2, tk.mid));
                }
                dismiss = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Dismiss").clicked();
            }
        });
        if toggle {
            self.strip.details = !self.strip.details;
        }
        if go_on {
            self.strip.details = false;
        }
        if guide {
            self.open_capture_guidance();
        }
        if step != 0 {
            self.step_evidence(step);
        }
        if enable {
            self.limit_to_cursors = true;
        }
        if dismiss {
            self.strip.dismissed = Some(n);
        }
    }

    /// `_open_trace_quality_guidance`: the workflow guide, when it is around.
    fn open_capture_guidance(&mut self) {
        let near = std::env::current_exe().ok().into_iter().flat_map(|p| p.ancestors().map(|a| a.join("BTFViewer").join("WORKFLOWS.md")).collect::<Vec<_>>());
        match near.into_iter().find(|p| p.is_file()) {
            Some(p) => {
                let _ = crate::outside::open(&p.to_string_lossy());
            }
            None => self.status("Open Help → WORKFLOWS for capture guidance", 5000),
        }
    }
}
