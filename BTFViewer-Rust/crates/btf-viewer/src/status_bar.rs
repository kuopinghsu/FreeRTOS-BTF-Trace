//! The status bar (`_build_status_bar`, `_CursorBarWidget`).
//!
//! As in a `QStatusBar`, every part has its own slot. When they do not all
//! fit, the short ones stay whole and the long ones (trace, cursors, scope)
//! are cut to one width.

use crate::app::{loading_stage, scope_text, trace_summary, BtfApp, Dialog};
use crate::compare_dialog::{elide_f, qt_text};
use crate::notebook_dialog::{adv, check_box_at, label_h, pill_h};
use crate::theme::*;
use btf_core::timefmt::{format_time, format_timescale_per_px};
use egui::{Align, Button, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

const GAP: f32 = 8.0;
/// The "x" of a cursor (`setFixedWidth(18)`).
const X_W: f32 = 20.0;
/// Between two cursors, and before the distances.
const PILL_GAP: f32 = 6.0;
const DELTA_GAP: f32 = 14.0;
/// A cut text is never shorter, as long as the window allows it.
const TEXT_MIN: f32 = 40.0;

enum Part {
    /// Text, colour, tooltip.
    Text(String, Color32, String),
    Cancel,
    Health,
    Cursors,
    /// Text, tooltip, what it clears.
    Filter(String, String, Filter),
    Find(String),
    Sti,
    Grid,
}

#[derive(Clone, Copy)]
enum Filter {
    Migrated,
    Cores,
    Heatmap,
}

struct Slot {
    part: Part,
    want: f32,
    least: f32,
    /// Free space on the left.
    inset: f32,
    /// Left out when the window is too narrow, the lowest first; 0 = never.
    spare: u8,
}

/// The widths of parts that want `.0` and need `.1`: the longest are cut to
/// one width. None when there is no room for what they need.
fn fit(parts: &[(f32, f32)], room: f32) -> Option<Vec<f32>> {
    let widths = |cap: f32| parts.iter().map(|(want, least)| want.min(cap.max(*least))).collect::<Vec<f32>>();
    let sum = |cap: f32| widths(cap).iter().sum::<f32>();
    let longest = parts.iter().map(|p| p.0).fold(0.0, f32::max);
    if sum(longest) <= room {
        return Some(widths(longest));
    }
    if sum(0.0) > room {
        return None;
    }
    let (mut lo, mut hi) = (0.0, longest);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if sum(mid) <= room {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(widths(lo))
}

/// `Qt::ElideMiddle`
pub(crate) fn elide_middle(ui: &Ui, text: &str, f: &FontId, max_w: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let cut = |keep: usize| -> String { chars[..keep.div_ceil(2)].iter().chain(['…'].iter()).chain(&chars[chars.len() - keep / 2..]).collect() };
    if adv(ui, text, f) <= max_w {
        return text.into();
    }
    (0..chars.len()).rev().map(cut).find(|s| adv(ui, s, f) <= max_w).unwrap_or_default()
}

/// One cursor's button and its "x".
struct Pill {
    index: usize,
    ns: i64,
    time: String,
    full: f32,
    short: f32,
}

fn pills_w(pills: &[Pill], w: impl Fn(&Pill) -> f32) -> f32 {
    pills.iter().map(|p| w(p) + X_W).sum::<f32>() + PILL_GAP * pills.len().saturating_sub(1) as f32
}

enum Act {
    Jump(i64),
    Remove(usize),
}

/// `_CursorBarWidget`: the times stay readable as long as there is room, the
/// distances are cut first; then only the names are left.
fn cursor_bar(ui: &mut Ui, slot: Rect, pills: &[Pill], deltas: &str, dark: bool, px: f32, tk: &Tokens) -> Option<Act> {
    let mono = FontId::monospace(px);
    let short = pills_w(pills, |p| p.full) > slot.width() + 0.5;
    let mut act = None;
    let mut x = slot.left();
    for (k, p) in pills.iter().enumerate() {
        let w = if short { p.short } else { p.full };
        let more = if k + 1 < pills.len() { PILL_GAP + adv(ui, "…", &mono) } else { 0.0 };
        if short && x + w + X_W + more > slot.right() + 0.5 {
            qt_text(ui, ui.painter(), x, slot, Align::Min, "…", mono.clone(), tk.fg_dim);
            let rest = pills[k..].iter().map(|p| format!("C{}: {}", p.index + 1, p.time)).collect::<Vec<_>>().join("\n");
            ui.interact(Rect::from_min_max(Pos2::new(x, slot.top()), slot.max), ui.scope_id().with("status_more"), Sense::hover()).on_hover_text(rest);
            return act;
        }
        let c = cursor_color(dark, p.index);
        let name = format!("C{}", p.index + 1);
        let body = Rect::from_center_size(Pos2::new(x + w / 2.0, slot.center().y), Vec2::new(w, pill_h(px)));
        let del = Rect::from_min_size(body.right_top(), Vec2::new(X_W, pill_h(px)));
        let r = ui.interact(body, ui.scope_id().with(("status_cursor", p.index)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let d = ui.interact(del, ui.scope_id().with(("status_cursor_x", p.index)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let left = CornerRadius { nw: R_SM as u8, sw: R_SM as u8, ne: 0, se: 0 };
        let right = CornerRadius { nw: 0, sw: 0, ne: R_SM as u8, se: R_SM as u8 };
        let pa = ui.painter();
        let line = Stroke::new(1.0, tk.wash_border(c));
        let bg = |r: &Response, c: Color32| if r.hovered() { tk.wash_border(c) } else { tk.wash(c) };
        pa.rect(body, left, bg(&r, c), line, StrokeKind::Inside);
        let dc = if d.hovered() { tk.sem_err } else { c };
        // One line between the two.
        pa.rect(del.with_min_x(del.left() - 1.0), right, bg(&d, dc), line, StrokeKind::Inside);
        let text = if short { name.clone() } else { format!("{name}: {}", p.time) };
        let ink = readable_on(bg(&r, c), c, 4.5);
        qt_text(ui, pa, body.center().x, body, Align::Center, &text, mono.clone(), ink);
        crate::win::cross(pa, del.center(), 3.2, readable_on(bg(&d, dc), dc, 4.5));
        let tip = if short { format!("{name}: {} — click to jump to this cursor", p.time) } else { format!("{name}: click to jump to this cursor") };
        if r.on_hover_text(tip).clicked() {
            act = Some(Act::Jump(p.ns));
        }
        if d.on_hover_text("Delete cursor").clicked() {
            act = Some(Act::Remove(p.index));
        }
        x += w + X_W + PILL_GAP;
    }
    x += DELTA_GAP - PILL_GAP;
    if !deltas.is_empty() && !short && slot.right() - x >= TEXT_MIN {
        let r = Rect::from_min_max(Pos2::new(x, slot.top()), slot.max);
        text(ui, r, deltas, mono, tk.fg_dim, "status_deltas", &deltas.replace("   ", "\n"));
    }
    act
}

/// A line of text, cut to its slot.
fn text(ui: &Ui, slot: Rect, s: &str, f: FontId, c: Color32, id: &str, tip: &str) {
    let shown = elide_f(ui, s, f.clone(), slot.width());
    qt_text(ui, ui.painter(), slot.left(), slot, Align::Min, &shown, f, c);
    let r = ui.interact(slot, ui.scope_id().with(id), Sense::hover());
    if !tip.is_empty() {
        r.on_hover_text(tip);
    }
}

impl BtfApp {
    /// The message that hides the left of the bar for a while (`showMessage`).
    fn status_message(&mut self, ctx: &egui::Context) -> Option<String> {
        self.status_msg.take_if(|(_, since, time)| since.elapsed() >= *time);
        if let Some((_, since, time)) = &self.status_msg {
            ctx.request_repaint_after(time.saturating_sub(since.elapsed()));
        }
        self.status_msg.as_ref().map(|m| m.0.clone())
    }

    /// Cursor buttons in time order, and the distances between them.
    fn cursor_pills(&self, ui: &Ui, px: f32) -> (Vec<Pill>, String) {
        let Some(d) = self.doc() else { return (vec![], String::new()) };
        let (ts, dec, mono) = (&d.trace.time_scale, self.cfg.time_decimals, FontId::monospace(px));
        let mut order: Vec<(usize, i64)> = d.cursors.iter().copied().enumerate().collect();
        order.sort_by_key(|c| c.1);
        let deltas = order.windows(2).enumerate().map(|(k, w)| {
            let gap = w[1].1 - w[0].1;
            let hz = btf_core::timefmt::cursor_frequency(gap, ts);
            format!("Δ{}={} ({hz})", k + 1, format_time(gap as f64, ts, dec))
        });
        let deltas = deltas.collect::<Vec<_>>().join("   ");
        let w = |s: &str| (adv(ui, s, &mono) + 18.0).ceil();
        let pills = order.iter().map(|(index, ns)| {
            let (name, time) = (format!("C{}", index + 1), format_time(*ns as f64, ts, dec));
            Pill { index: *index, ns: *ns, full: w(&format!("{name}: {time}")), short: w(&name), time }
        });
        (pills.collect(), deltas)
    }

    pub(crate) fn status_bar(&mut self, ui: &mut Ui) {
        let (tk, px) = (self.tokens(), (self.ui_font_px() * 0.94).round());
        let f = FontId::proportional(px);
        let text_w = |ui: &Ui, s: &str| adv(ui, s, &f).ceil();
        let label = |ui: &Ui, s: String, c: Color32, tip: String, extra: f32| {
            let want = text_w(ui, &s) + extra;
            Slot { want, least: want.min(TEXT_MIN), inset: 0.0, spare: 0, part: Part::Text(s, c, tip) }
        };
        let whole = |part: Part, want: f32| Slot { part, want, least: want, inset: 0.0, spare: 0 };
        // The boxes stand closer than the other parts.
        let check_w = |ui: &Ui, s: &str| adv(ui, s, &f).ceil() + 27.0;

        // Left of the pill, the pill, right of it.
        let (mut left, mut mid, mut right): (Vec<Slot>, Vec<Slot>, Vec<Slot>) = (vec![], vec![], vec![]);
        let dec = self.cfg.time_decimals;
        if let Some(m) = self.status_message(ui.ctx()) {
            left.push(label(ui, m.clone(), tk.fg_dim, m, 8.0));
        } else {
            if let Some(job) = &self.loading {
                let mut parts = vec![format!("  Loading {}…", btf_core::io::trace_display_name(&job.path)), loading_stage(&job.message).to_string()];
                if job.pct > 0 {
                    parts.push(format!("{}%", job.pct));
                }
                left.push(label(ui, parts.join(" · "), tk.fg_dim, job.path.clone(), 0.0));
                left.push(whole(Part::Cancel, text_w(ui, "Cancel") + 2.0 * ui.spacing().button_padding.x));
            } else if let Some(d) = self.doc() {
                let sum = trace_summary(d, dec);
                left.push(label(ui, format!("  {}  |  {sum}", d.name), tk.fg_dim, format!("{}\n{sum}", d.path), 0.0));
            } else {
                left.push(label(ui, "  No file loaded".into(), tk.fg_dim, String::new(), 0.0));
            }
            let line = self.task_inspector_line();
            let tip = if line == "No task selected" { "Selected task inspector".into() } else { format!("{line}\nSelected task inspector") };
            let spare = if line == "No task selected" { 3 } else { 0 };
            left.push(Slot { spare, ..label(ui, line, tk.fg_dim, tip, 0.0) });
            if self.has_trace() {
                let w = self.health_pill_w(ui);
                mid.push(whole(Part::Health, w));
            }
        }
        let (pills, deltas) = self.cursor_pills(ui, px);
        let (full, short) = (pills_w(&pills, |p| p.full), pills_w(&pills, |p| p.short));
        if !pills.is_empty() {
            let more = if deltas.is_empty() { 0.0 } else { DELTA_GAP + adv(ui, &deltas, &FontId::monospace(px)).ceil() + 1.0 };
            right.push(Slot { part: Part::Cursors, want: full + more, least: full, inset: 0.0, spare: 0 });
        }
        if let Some(d) = self.doc() {
            let mut chip = |text: String, tip: String, what: Filter| {
                let w = text_w(ui, &text) + 16.0;
                right.push(whole(Part::Filter(text, tip, what), w));
            };
            if d.migrated_only && d.heatmap_filter.is_none() {
                chip("Task: Migrated only ×".into(), "Clear this Task Filter".into(), Filter::Migrated);
            }
            if !d.core_filter.is_empty() {
                chip(format!("Core: {} of {} ×", d.core_filter.len(), d.trace.core_names.len()), "Clear this Core Filter".into(), Filter::Cores);
            }
            if let Some((mks, name)) = &d.heatmap_filter {
                let name = format!("{} ({})", if name.is_empty() { "tasks" } else { name }, mks.len());
                chip(elide_middle(ui, &format!("Migration: {name} ×"), &f, 200.0), format!("Clear this Migration Filter: {name}"), Filter::Heatmap);
            }
            let range = scope_text(d);
            right.push(Slot { inset: 6.0, spare: 4, ..label(ui, range.clone(), tk.fg_dim, range, 12.0) });
            if !d.find_hits.is_empty() {
                let s = format!(" Find {} / {} ", d.find_pos.map_or(1, |p| p + 1), d.find_hits.len());
                let w = text_w(ui, &s) + 12.0;
                right.push(whole(Part::Find(s), w));
            }
        }
        right.push(whole(Part::Sti, check_w(ui, "STI")));
        right.push(whole(Part::Grid, check_w(ui, "Grid")));
        let mut scale = Slot { inset: 8.0, ..whole(Part::Text("—".into(), tk.fg_dim, String::new()), 80.0) };
        let mut visible = None;
        if let Some(d) = self.doc() {
            let ts = &d.trace.time_scale;
            let (s, vis) = (format_timescale_per_px(d.tpp, ts), format_time((f64::from(d.vp_w - d.label_width) * d.tpp).max(1.0).trunc(), ts, 1));
            let w = (text_w(ui, &s) + 10.0).max(80.0);
            scale = Slot { inset: 8.0, spare: 2, ..whole(Part::Text(s.clone(), tk.fg_dim, format!("Zoom: {s}\nVisible: {vis}")), w) };
            let vis = format!("{vis} visible");
            let w = text_w(ui, &vis) + 8.0;
            visible = Some(Slot { spare: 1, ..whole(Part::Text(vis, tk.fg_dim, String::new()), w) });
        }
        right.push(scale);
        right.extend(visible);

        // The slots: equal room on both sides of the pill.
        let bar = ui.max_rect();
        let needs = |all: [&[Slot]; 3], cursors: f32| all.into_iter().flatten().map(|s| (s.want, if matches!(s.part, Part::Cursors) { cursors.min(s.want) } else { s.least })).collect::<Vec<_>>();
        // An empty part on each side of the pill.
        let around = if mid.is_empty() { [0.0; 2] } else { [GAP, 2.0 * GAP] };
        let room = |count: usize| bar.width() - GAP * count.saturating_sub(1) as f32 - around[0] - around[1];
        // A narrow window does without some parts, before the rest is cut: at
        // first for the times of the cursors, then for their names.
        let without = |k: u8, cursors: f32| {
            let kept = |s: &&Slot| s.spare == 0 || s.spare > k;
            let parts = left.iter().chain(&mid).chain(&right).filter(kept).map(|s| (s.want, if matches!(s.part, Part::Cursors) { cursors.min(s.want) } else { s.least }));
            let parts = parts.collect::<Vec<_>>();
            fit(&parts, room(parts.len())).is_some()
        };
        let gone = (0..=3).find(|k| without(*k, full)).or_else(|| (0..=4).find(|k| without(*k, short))).unwrap_or(4);
        for side in [&mut left, &mut right] {
            side.retain(|s| s.spare == 0 || s.spare > gone);
        }
        let count = left.len() + mid.len() + right.len();
        let room = room(count);
        let needs = |cursors: f32| needs([&left, &mid, &right], cursors);
        // Short of room, the cursors lose their times first, then some of them
        // are left out, and in a tiny window everything gets shorter.
        let least = |n: Vec<(f32, f32)>| n.into_iter().map(|p| if p.1 > 0.0 { (p.1, p.1) } else { p }).collect::<Vec<_>>();
        let none = |n: Vec<(f32, f32)>| n.into_iter().map(|p| (p.0, 0.0)).collect::<Vec<_>>();
        let widths = fit(&needs(full), room).or_else(|| fit(&needs(short), room));
        let widths = widths.or_else(|| fit(&least(needs(0.0)), room)).or_else(|| fit(&none(needs(0.0)), room.max(0.0)));
        let widths = widths.unwrap_or_else(|| vec![0.0; count]);
        let spare = ((room - widths.iter().sum::<f32>()) / if mid.is_empty() { 1.0 } else { 2.0 }).max(0.0);
        let (before, after) = (left.len(), left.len() + mid.len());

        let mut act = None;
        let mut x = bar.left();
        for (i, (slot, w)) in left.into_iter().chain(mid).chain(right).zip(widths).enumerate() {
            if i == before {
                x += spare + around[0];
            } else if i == after {
                x += spare + around[1];
            }
            let r = Rect::from_min_size(Pos2::new(x.round(), bar.top()), Vec2::new(w.floor(), bar.height()));
            x += w + GAP;
            if r.width() < 1.0 {
                continue;
            }
            match slot.part {
                Part::Text(s, c, tip) => text(ui, r.with_min_x(r.left() + slot.inset), &s, f.clone(), c, &format!("status_text_{i}"), &tip),
                Part::Cancel => {
                    if ui.put(r, Button::new("Cancel").small()).clicked() {
                        self.cancel_loading();
                        self.status("  Load cancelled", 3000);
                    }
                }
                Part::Health => {
                    if self.health_pill(ui, Rect::from_center_size(r.center(), Vec2::new(r.width(), label_h(ui, px) + 7.0))) {
                        self.dialog = Dialog::Health;
                    }
                }
                Part::Cursors => act = cursor_bar(ui, r, &pills, &deltas, self.dark, px, &tk),
                Part::Filter(s, tip, what) => {
                    if tool(ui, r, &s, &f, &tk).on_hover_text(tip).clicked() {
                        match what {
                            Filter::Heatmap => self.clear_timeline_filter(),
                            Filter::Migrated => self.doc_mut().into_iter().for_each(|d| d.migrated_only = false),
                            Filter::Cores => self.doc_mut().into_iter().for_each(|d| d.core_filter.clear()),
                        }
                    }
                }
                Part::Find(s) => {
                    if tool(ui, r, &s, &f, &tk).on_hover_text("Find matches — open the Find panel").clicked() {
                        self.focus_find();
                    }
                }
                Part::Sti => {
                    self.cfg.show_sti ^= check(ui, &tk, r, "STI", &f, self.cfg.show_sti).on_hover_text("Show or hide STI event markers").clicked();
                }
                Part::Grid => {
                    self.cfg.show_grid ^= check(ui, &tk, r, "Grid", &f, self.cfg.show_grid).on_hover_text("Show or hide the time grid").clicked();
                }
            }
        }
        let Some(d) = self.doc_mut() else { return };
        match act {
            Some(Act::Jump(ns)) => d.center_on(ns as f64),
            Some(Act::Remove(i)) => {
                d.push_undo();
                d.cursors.remove(i);
            }
            None => {}
        }
    }
}

/// A box with its text, in its slot.
fn check(ui: &Ui, tk: &Tokens, slot: Rect, s: &str, f: &FontId, on: bool) -> Response {
    let r = Rect::from_min_size(Pos2::new(slot.left() + 2.0, slot.center().y - 9.0), Vec2::new(slot.width(), 18.0));
    check_box_at(ui, tk, r.min, on);
    qt_text(ui, ui.painter(), r.left() + 24.0, slot, Align::Min, s, f.clone(), tk.fg_dim);
    ui.interact(r, ui.scope_id().with(("status_check", s)), Sense::click())
}

/// A flat `QToolButton`.
fn tool(ui: &Ui, slot: Rect, s: &str, f: &FontId, tk: &Tokens) -> Response {
    let r = ui.interact(slot, ui.scope_id().with(("status_tool", s)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if r.hovered() {
        let bg = if r.is_pointer_button_down_on() { tk.pressed } else { tk.hover };
        ui.painter().rect_filled(Rect::from_center_size(slot.center(), Vec2::new(slot.width(), pill_h(f.size))), R_SM, bg);
    }
    let shown = elide_f(ui, s, f.clone(), slot.width());
    qt_text(ui, ui.painter(), slot.center().x, slot, Align::Center, &shown, f.clone(), tk.fg);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the real `QStatusBar` shares 1100 and 1500 px out (three cursors).
    #[test]
    fn long_parts_get_one_width() {
        let parts: Vec<(f32, f32)> = [528.0, 77.0, 93.0, 754.0, 306.0, 49.0, 54.0, 80.0, 85.0].iter().map(|w| (*w, if *w > 100.0 { 40.0 } else { *w })).collect();
        let near = |a: Vec<f32>, b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0);
        assert!(near(fit(&parts, 1014.0).unwrap(), &[192.0, 77.0, 93.0, 192.0, 192.0, 49.0, 54.0, 80.0, 85.0]));
        assert!(near(fit(&parts, 1418.0).unwrap(), &[337.0, 77.0, 93.0, 337.0, 306.0, 49.0, 54.0, 80.0, 85.0]));
        assert_eq!(fit(&parts, 5000.0).unwrap()[3], 754.0);
        assert!(fit(&parts, 500.0).is_none());
    }
}
