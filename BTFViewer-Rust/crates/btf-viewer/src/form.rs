//! The controls of the Settings dialog, each at a place given by the caller:
//! number field, combo box, text field, switch, slider, segmented choice.

use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, chevron, edit_row, field_at, focus_ring, label_h, line_edit_text, menu_frame, paint_wrapped, placeholder_color, reg, semi, text_at, wrap_galley};
use crate::theme::{mix, row_h, Tokens, R_MD, R_SM};
use egui::{Align, Color32, CursorIcon, Event, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

/// The width of the two buttons of a number field.
const STEP_W: f32 = 22.0;
/// A switch without its text.
pub(crate) const SWITCH: Vec2 = Vec2::new(36.0, 20.0);

/// A tooltip that wraps.
pub(crate) fn tip(resp: egui::Response, text: &str) -> egui::Response {
    if text.is_empty() {
        return resp;
    }
    resp.on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.label(text);
    })
}

/// A switch with its text, `h` high; a click turns it.
pub(crate) fn switch_at(ui: &mut Ui, tk: &Tokens, px: f32, at: Pos2, h: f32, on: &mut bool, text: &str) -> egui::Response {
    let r = Rect::from_min_size(at, Vec2::new(SWITCH.x + 10.0 + adv(ui, text, &reg(px)).ceil(), h));
    let mut resp = ui.interact(r, ui.scope_id().with(("switch", text)), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
    let track = Rect::from_center_size(Pos2::new(r.left() + SWITCH.x / 2.0, r.center().y), SWITCH);
    let p = ui.painter();
    let off = mix(tk.win_bg, tk.fg_dim, if resp.hovered() { 0.75 } else { 0.6 });
    p.rect_filled(track, 10.0, mix(off, if resp.hovered() { tk.accent_hover } else { tk.accent }, t));
    if resp.has_focus() {
        focus_ring(p, tk, track.expand(1.0), 11.0);
    }
    let knob = mix(tk.win_bg, tk.on_accent, t);
    p.circle_filled(Pos2::new(track.left() + 10.0 + 16.0 * t, track.center().y), 7.0, knob);
    text_at(ui, r.with_min_x(track.right() + 10.0), text, reg(px), tk.fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Dim text that wraps; returns its height.
pub(crate) fn help_at(ui: &Ui, tk: &Tokens, px: f32, at: Pos2, w: f32, text: &str) -> f32 {
    let g = wrap_galley(ui, text, reg(px), tk.fg_dim, w, 0.0);
    let h = g.size().y.round();
    paint_wrapped(ui, at, g, px, tk.fg_dim);
    h
}

/// The width of [`segmented_at`].
pub(crate) fn segmented_w(ui: &Ui, px: f32, items: &[&str]) -> f32 {
    items.iter().map(|s| adv(ui, s, &semi(px)).ceil() + 26.0).sum::<f32>() + 6.0
}

/// A choice of a few in a row; returns the one that was picked.
pub(crate) fn segmented_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, items: &[&str], sel: usize, id: Id) -> Option<usize> {
    segmented_tips_at(ui, tk, px, r, items, &[], sel, id)
}

/// [`segmented_at`] with a tip for each choice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn segmented_tips_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, items: &[&str], tips: &[String], sel: usize, id: Id) -> Option<usize> {
    let track = mix(tk.win_bg, tk.fg, if tk.dark { 0.09 } else { 0.07 });
    ui.painter().rect_filled(r, R_MD, track);
    let mut x = r.left() + 3.0;
    let mut out = None;
    // Narrower choices where there is no room.
    let k = (r.width() / segmented_w(ui, px, items)).min(1.0);
    for (i, s) in items.iter().enumerate() {
        let w = (adv(ui, s, &semi(px)).ceil() + 26.0) * k;
        let b = Rect::from_min_max(Pos2::new(x, r.top() + 3.0), Pos2::new(x + w, r.bottom() - 3.0));
        x += w;
        let resp = ui.interact(b, id.with(i), Sense::click());
        let on = i == sel;
        let p = ui.painter();
        if on {
            let card = if tk.dark { mix(tk.win_bg, tk.fg, 0.22) } else { tk.win_base };
            p.rect(b, R_SM, card, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect_filled(b, R_SM, tk.hover);
        }
        if resp.has_focus() {
            focus_ring(p, tk, b, R_SM);
        }
        let (f, c) = if on { (semi(px), crate::theme::readable_on(if tk.dark { mix(tk.win_bg, tk.fg, 0.22) } else { tk.win_base }, tk.fg, 4.5)) } else { (reg(px), tk.fg_dim) };
        let s = if k < 1.0 { crate::compare_dialog::elide_f(ui, s, f.clone(), w - 4.0) } else { s.to_string() };
        qt_text(ui, ui.painter(), b.center().x, b, Align::Center, &s, f, c);
        let resp = tip(resp, tips.get(i).map_or("", |t| t.as_str()));
        if resp.clicked() && !on {
            out = Some(i);
        }
    }
    out
}

/// A slider over whole numbers. Returns the value it was let go at; while it
/// is dragged, `shown` follows the pointer.
pub(crate) fn slider_at(ui: &mut Ui, tk: &Tokens, r: Rect, id: Id, value: f32, shown: &mut Option<f32>, (min, max): (f32, f32)) -> Option<f32> {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let mut picked = None;
    if let Some(q) = resp.interact_pointer_pos() {
        let v = (min + (max - min) * ((q.x - x0) / (x1 - x0)).clamp(0.0, 1.0)).round();
        *shown = Some(v);
        ui.memory_mut(|m| m.request_focus(id));
    }
    if resp.drag_stopped() || resp.clicked() {
        picked = shown.take();
    }
    if resp.has_focus() && !resp.dragged() {
        let by = ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::ArrowRight) as f32 - i.count_and_consume_key(Modifiers::NONE, Key::ArrowLeft) as f32);
        if by != 0.0 {
            picked = Some((value + by).clamp(min, max));
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
    }
    let v = shown.unwrap_or(value).clamp(min, max);
    let x = x0 + (x1 - x0) * (v - min) / (max - min);
    let y = r.center().y;
    let bar = |a: f32, b: f32| Rect::from_min_max(Pos2::new(a, y - 2.0), Pos2::new(b, y + 2.0));
    let p = ui.painter();
    p.rect_filled(bar(x0, x1), 2.0, tk.control_border);
    p.rect_filled(bar(x0, x), 2.0, tk.accent);
    let hot = resp.hovered() || resp.dragged();
    p.circle(Pos2::new(x, y), if hot { 8.0 } else { 7.0 }, tk.win_base, Stroke::new(2.0, tk.accent));
    if resp.has_focus() {
        p.circle_stroke(Pos2::new(x, y), 10.0, Stroke::new(2.0, tk.focus.gamma_multiply(0.5)));
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    picked.filter(|v| *v != value && resp.enabled())
}

/// How high [`stop_slider_at`] is.
pub(crate) fn stop_slider_h(ui: &Ui, px: f32) -> f32 {
    20.0 + label_h(ui, (px * 0.92).round())
}

/// A slider that stops only at the ticks named by `labels`. `at` places its
/// handle, in stops: 1.5 is halfway between the second and the third, and a
/// value past an end stop is drawn past it. Returns the stop that was picked
/// with a click, the arrow keys or, once it is let go, by dragging: a new text
/// size moves the slider itself.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stop_slider_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, id: Id, labels: &[String], tips: &[String], at: f32) -> Option<usize> {
    // A window's first frame may have no room at all.
    let r = r.with_max_x(r.right().max(r.left() + 100.0));
    let resp = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    let small = (px * 0.92).round();
    let last = labels.len() - 1;
    // Room at the ends for half of a label, and for a handle past the stop.
    let inset = labels.iter().map(|s| adv(ui, s, &semi(small)).ceil() / 2.0).fold(12.0, f32::max);
    let (x0, x1) = (r.left() + inset, r.right() - inset);
    let x_of = |stop: f32| x0 + (x1 - x0) * stop / last as f32;
    let mut held = ui.data(|d| d.get_temp::<usize>(id));
    let mut picked = None;
    if let Some(q) = resp.interact_pointer_pos() {
        held = Some(((q.x - x0) / (x1 - x0) * last as f32).round().clamp(0.0, last as f32) as usize);
        ui.memory_mut(|m| m.request_focus(id));
    }
    if resp.drag_stopped() || resp.clicked() {
        picked = held;
    }
    if !resp.is_pointer_button_down_on() && !resp.dragged() {
        held = None;
    }
    ui.data_mut(|d| match held {
        Some(i) => {
            d.insert_temp(id, i);
        }
        None => d.remove::<usize>(id),
    });
    if resp.has_focus() && held.is_none() && picked.is_none() {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        let count = |k| ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, k)) > 0;
        let back = count(Key::ArrowLeft) | count(Key::ArrowDown);
        let on = count(Key::ArrowRight) | count(Key::ArrowUp);
        // The next stop that way, also from between two of them.
        if back && at > 0.001 {
            picked = Some(((at - 0.001).floor() as usize).min(last));
        } else if on && at < last as f32 - 0.001 {
            picked = Some((at + 0.001).ceil().max(0.0) as usize);
        }
    }
    let at = held.or(picked).map_or(at, |i| i as f32);
    let y = r.top() + 9.0;
    let hx = x_of(at).clamp(r.left() + 8.0, r.right() - 8.0);
    let bar = |a: f32, b: f32| Rect::from_min_max(Pos2::new(a, y - 2.0), Pos2::new(b, y + 2.0));
    let p = ui.painter();
    p.rect_filled(bar(x0, x1), 2.0, tk.control_border);
    p.rect_filled(bar(x0, hx.clamp(x0, x1)), 2.0, tk.accent);
    let names = Rect::from_min_max(Pos2::new(r.left(), r.top() + 20.0), r.right_bottom());
    for (i, s) in labels.iter().enumerate() {
        let (x, on) = (x_of(i as f32), (at - i as f32).abs() < 0.001);
        p.circle_filled(Pos2::new(x, y), 3.5, if i as f32 <= at + 0.001 { tk.accent } else { tk.fg_dim });
        let (f, c) = if on { (semi(small), tk.accent_ui) } else { (reg(small), tk.fg_dim) };
        qt_text(ui, p, x, names, Align::Center, s, f, c);
    }
    let hot = resp.hovered() || resp.dragged();
    p.circle(Pos2::new(hx, y), if hot { 8.0 } else { 7.0 }, tk.win_base, Stroke::new(2.0, tk.accent));
    if resp.has_focus() {
        p.circle_stroke(Pos2::new(hx, y), 10.0, Stroke::new(2.0, tk.focus.gamma_multiply(0.5)));
    }
    // What the stop under the pointer is.
    let near = crate::win::pointer(ui).map(|q| ((q.x - x0) / (x1 - x0) * last as f32).round().clamp(0.0, last as f32) as usize);
    tip(resp, near.and_then(|i| tips.get(i)).map_or("", |t| t.as_str()));
    picked
}

/// Mixes a colour: how strong and how bright it is in the square, its hue in
/// the bar below. The arrow keys move the knob that has the keyboard. `r` is
/// on `ground`. Returns whether `col` is another one now.
pub(crate) fn mixer_at(ui: &mut Ui, tk: &Tokens, r: Rect, ground: Color32, id: Id, col: &mut Color32) -> bool {
    use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
    const BAR: f32 = 14.0;
    let mix_of = |hsv: [f32; 3]| {
        let c = rgb_from_hsv((hsv[0], hsv[1], hsv[2])).map(|v| (v * 255.0).round() as u8);
        Color32::from_rgb(c[0], c[1], c[2])
    };
    // A gray has no hue, and black is not strong either: these stay as they were.
    let last = ui.data(|d| d.get_temp::<(Color32, [f32; 3])>(id));
    let was = match last {
        Some((c, hsv)) if c == *col => hsv,
        _ => {
            let (h, s, v) = hsv_from_rgb([col.r(), col.g(), col.b()].map(|v| f32::from(v) / 255.0));
            let old = last.map_or([0.0; 3], |l| l.1);
            [if s > 0.0 && v > 0.0 { h } else { old[0] }, if v > 0.0 { s } else { old[1] }, v]
        }
    };
    let mut hsv = was;
    let bar = r.with_min_y(r.bottom() - BAR);
    let square = r.with_max_y(bar.top() - 14.0);
    let part = |at: Rect, name: &str, across: bool| {
        crate::win::mark(ui.ctx(), &format!("mixer/{name}"), at);
        let id = id.with(name);
        let resp = ui.interact(at, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::Crosshair);
        let to = resp.interact_pointer_pos().map(|q| ((q - at.min) / at.size()).clamp(Vec2::ZERO, Vec2::splat(1.0)));
        if to.is_some() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut by = Vec2::ZERO;
        if resp.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: !across, ..Default::default() }));
            let n = |k| ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, k)) as f32;
            by.x = n(Key::ArrowRight) - n(Key::ArrowLeft);
            if !across {
                by.y = n(Key::ArrowDown) - n(Key::ArrowUp);
            }
        }
        (to, by, resp.has_focus())
    };
    let (to, by, square_focus) = part(square, "square", false);
    if let Some(q) = to {
        (hsv[1], hsv[2]) = (q.x, 1.0 - q.y);
    }
    hsv[1] = (hsv[1] + by.x / 100.0).clamp(0.0, 1.0);
    hsv[2] = (hsv[2] - by.y / 100.0).clamp(0.0, 1.0);
    let (to, by, bar_focus) = part(bar, "hue", true);
    // Its right end is red as well, but a hue of 1 would be that of 0.
    if let Some(q) = to {
        hsv[0] = q.x.min(0.9999);
    }
    hsv[0] = (hsv[0] + by.x / 360.0).clamp(0.0, 0.9999);

    let grid = |at: Rect, (nx, ny): (u32, u32), color: &dyn Fn(f32, f32) -> Color32| {
        let mut m = egui::Mesh::default();
        for y in 0..=ny {
            for x in 0..=nx {
                let (u, v) = (x as f32 / nx as f32, y as f32 / ny as f32);
                m.colored_vertex(at.min + Vec2::new(u, v) * at.size(), color(u, v));
            }
        }
        for y in 0..ny {
            for x in 0..nx {
                let i = y * (nx + 1) + x;
                m.add_triangle(i, i + 1, i + nx + 1);
                m.add_triangle(i + 1, i + nx + 1, i + nx + 2);
            }
        }
        egui::Shape::mesh(m)
    };
    let p = ui.painter();
    p.add(grid(square, (24, 24), &|u, v| mix_of([hsv[0], u, 1.0 - v])));
    p.add(grid(bar, (36, 1), &|u, _| mix_of([u, 1.0, 1.0])));
    for (at, round) in [(square, R_MD), (bar, BAR / 2.0)] {
        // Takes the corners away.
        p.rect_stroke(at, round, Stroke::new(round * 0.5, ground), StrokeKind::Outside);
        p.rect_stroke(at, round, Stroke::new(1.0, mix(ground, tk.fg, 0.25)), StrokeKind::Inside);
    }
    let knob = |at: Pos2, fill: Color32, focus: bool| {
        p.circle(at, 8.0, fill, Stroke::new(1.0, Color32::from_black_alpha(140)));
        p.circle_stroke(at, 6.5, Stroke::new(2.0, Color32::WHITE));
        if focus {
            p.circle_stroke(at, 10.5, Stroke::new(2.0, tk.focus));
        }
    };
    let now = if hsv == was { *col } else { mix_of(hsv) };
    knob(square.min + Vec2::new(hsv[1], 1.0 - hsv[2]) * square.size(), now, square_focus);
    knob(Pos2::new((bar.left() + hsv[0] * bar.width()).clamp(bar.left() + 7.0, bar.right() - 7.0), bar.center().y), mix_of([hsv[0], 1.0, 1.0]), bar_focus);
    ui.data_mut(|d| d.insert_temp(id, (now, hsv)));
    std::mem::replace(col, now) != now
}

/// The magnifying glass of a search field.
pub(crate) fn lens(p: &egui::Painter, c: Pos2, ink: Color32) {
    let c = c - Vec2::splat(1.2);
    p.circle_stroke(c, 4.6, Stroke::new(1.5, ink));
    p.line_segment([c + Vec2::splat(3.4), c + Vec2::splat(7.0)], Stroke::new(1.5, ink));
}

/// A search field, with a button that empties it.
pub(crate) fn search_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, id: Id, text: &mut String, hint: &str) -> egui::Response {
    field_at(ui, tk, r, ui.memory(|x| x.has_focus(id)));
    lens(ui.painter(), Pos2::new(r.left() + 16.0, r.center().y), tk.fg_dim);
    let clear = Rect::from_center_size(Pos2::new(r.right() - 15.0, r.center().y), Vec2::splat(20.0));
    let room = r.with_min_x(r.left() + 30.0).with_max_x(clear.left() - 2.0);
    let inner = edit_row(ui, room, &reg(px));
    let hint = crate::compare_dialog::elide_f(ui, hint, reg(px), room.width());
    let mut resp = line_edit_text(ui, inner, text, id, &hint, px, tk.fg, placeholder_color(tk), false);
    if !text.is_empty() && crate::win::close_at(ui, tk, clear, id.with("clear")).on_hover_text("Clear").clicked() {
        text.clear();
        resp.mark_changed();
        ui.memory_mut(|x| x.request_focus(id));
    }
    resp
}

/// The arrow at the right end of a combo box.
fn drop_down(ui: &Ui, tk: &Tokens, r: Rect) {
    chevron(ui.painter(), Pos2::new(r.right() - 15.0, r.center().y), 9.0, 0.0, tk.fg_dim);
}

/// Up, down and Enter for the list of the combo box `id`, if it is open. Ask
/// before the box itself: Enter would press it again.
fn list_keys(ui: &Ui, id: Id) -> [bool; 3] {
    if !egui::Popup::is_id_open(ui.ctx(), id.with("popup")) {
        return [false; 3];
    }
    ui.input_mut(|i| [Key::ArrowUp, Key::ArrowDown, Key::Enter].map(|k| i.consume_key(Modifiers::NONE, k)))
}

/// A combo box; returns the item picked, if it is another one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combo_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, name: &str, items: &[String], sel: Option<usize>) -> (egui::Response, Option<usize>) {
    let id = ui.scope_id().with(("combo", name));
    let keys = list_keys(ui, id);
    let resp = ui.interact(r, id, Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    field_at(ui, tk, r, open || resp.has_focus());
    let tr = Rect::from_min_max(Pos2::new(r.left() + 11.0, r.top()), Pos2::new(r.right() - 27.0, r.bottom()));
    if let Some(s) = sel.and_then(|i| items.get(i)) {
        let s = crate::compare_dialog::elide_f(ui, s, reg(px), tr.width());
        text_at(ui, tr, &s, reg(px), tk.fg);
    }
    drop_down(ui, tk, r);
    let mut picked = None;
    if resp.has_focus() && !open && !items.is_empty() {
        let (up, down) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown)));
        let at = sel.unwrap_or(0);
        if up {
            picked = Some(at.saturating_sub(1));
        } else if down {
            picked = Some((at + 1).min(items.len() - 1));
        }
    }
    let listed = list_popup(ui, tk, px, &resp, r.width(), items, sel, keys);
    if resp.clicked() || listed.is_some() {
        resp.request_focus();
    }
    if resp.has_focus() {
        // The arrow keys are its own, they do not go to the next control.
        ui.memory_mut(|x| x.set_focus_lock_filter(resp.id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
    }
    (resp, listed.or(picked).filter(|i| Some(*i) != sel))
}

/// The list under a combo box; returns the item picked.
#[allow(clippy::too_many_arguments)]
fn list_popup(ui: &mut Ui, tk: &Tokens, px: f32, resp: &egui::Response, width: f32, items: &[String], sel: Option<usize>, [up, down, enter]: [bool; 3]) -> Option<usize> {
    let key = resp.id.with("list");
    if !egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(resp)) && !resp.clicked() {
        ui.data_mut(|d| d.remove::<usize>(key));
    }
    let row = row_h(px) + 2.0;
    let mut picked = None;
    egui::Popup::menu(resp)
        .frame(menu_frame(ui.ctx(), tk))
        .gap(4.0)
        .width(width)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let widest = items.iter().map(|s| adv(ui, s, &reg(px))).fold(0.0, f32::max).ceil() + 20.0;
            let w = (width - 12.0).max(widest);
            let last = items.len().saturating_sub(1);
            let mut hot = ui.data(|d| d.get_temp::<usize>(key)).or(sel).unwrap_or(0).min(last);
            if up {
                hot = hot.saturating_sub(1);
            } else if down {
                hot = (hot + 1).min(last);
            }
            let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
            crate::notebook_dialog::qt_scroll(ui, |ui, look| {
                egui::ScrollArea::vertical().max_height(row * 10.0).show(ui, |ui| {
                    ui.set_style(look);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (i, s) in items.iter().enumerate() {
                        let (ir, item) = ui.allocate_exact_size(Vec2::new(w, row), Sense::click());
                        if item.hovered() && moved {
                            hot = i;
                        }
                        let on = i == hot;
                        if on {
                            ui.painter().rect_filled(ir, R_SM, if sel == Some(i) { tk.selected } else { tk.hover });
                            if up || down {
                                ui.scroll_to_rect(ir, None);
                            }
                        }
                        if !on && sel == Some(i) {
                            ui.painter().rect_filled(ir, R_SM, tk.selected);
                        }
                        let c = if sel == Some(i) { tk.on_selected } else { tk.fg };
                        text_at(ui, ir.with_min_x(ir.left() + 10.0), s, reg(px), c);
                        if item.clicked() || (on && enter) {
                            picked = Some(i);
                        }
                    }
                })
            });
            if picked.is_some() {
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(key, hot));
        });
    picked
}

/// Lets a text field take the keys as they are, for what is no language, such
/// as digits. An input method would keep them for itself: with the one for
/// Chinese in Windows, 2 and 8 are sounds.
pub(crate) fn plain_keys(ui: &Ui, field: &egui::Response) {
    if field.has_focus() {
        ui.ctx().output_mut(|o| o.ime = None);
    }
}

/// A text field.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, id: Id, text: &mut String, hint: &str, password: bool) -> egui::Response {
    field_at(ui, tk, r, ui.memory(|x| x.has_focus(id)));
    let inner = edit_row(ui, r.shrink2(Vec2::new(11.0, 0.0)), &reg(px));
    let edit = line_edit_text(ui, inner, text, id, hint, px, tk.fg, placeholder_color(tk), password);
    if password {
        plain_keys(ui, &edit);
    }
    edit
}

/// A text field with a list of names to pick from.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_combo_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, id: Id, text: &mut String, hint: &str, items: &[String], open: bool) -> egui::Response {
    field_at(ui, tk, r, ui.memory(|x| x.has_focus(id)));
    let area = Rect::from_min_max(Pos2::new(r.left() + 11.0, r.top()), Pos2::new(r.right() - 28.0, r.bottom()));
    let inner = edit_row(ui, area, &reg(px));
    let edit = line_edit_text(ui, inner, text, id, hint, px, tk.fg, placeholder_color(tk), false);
    drop_down(ui, tk, r);
    let keys = list_keys(ui, id.with("arrow"));
    let arrow = ui.interact(r.with_min_x(r.right() - 28.0), id.with("arrow"), Sense::click());
    if open {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&arrow));
    }
    // The list is as wide as the box and starts at its left edge.
    let mut anchor = arrow.clone();
    anchor.rect = r;
    anchor.interact_rect = r;
    if !items.is_empty() {
        let sel = items.iter().position(|s| s == text);
        if let Some(i) = list_popup(ui, tk, px, &anchor, r.width(), items, sel, keys) {
            text.clone_from(&items[i]);
        }
    }
    edit
}

/// The values a spin box takes.
#[derive(Clone, Copy)]
pub(crate) struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: usize,
    pub suffix: &'static str,
}

impl Range {
    pub const fn whole(min: f64, max: f64, step: f64, suffix: &'static str) -> Self {
        Range { min, max, step, decimals: 0, suffix }
    }

    fn text(&self, v: f64) -> String {
        format!("{v:.*}", self.decimals)
    }

    /// What was typed so far: None = refuse the key, `Some(None)` = not yet
    /// a value in the range.
    fn read(&self, s: &str) -> Option<Option<f64>> {
        if s.is_empty() {
            return Some(None);
        }
        let ok = s.chars().all(|c| c.is_ascii_digit() || (c == '.' && self.decimals > 0));
        let places = s.split_once('.').map_or(0, |(_, f)| f.len());
        if !ok || places > self.decimals || s.matches('.').count() > 1 {
            return None;
        }
        let v = if s == "." { 0.0 } else { s.parse::<f64>().ok()? };
        (v <= self.max).then_some((v >= self.min).then_some(v))
    }
}

#[derive(Clone, Default)]
struct SpinState {
    /// The digits while they are being edited.
    typed: Option<String>,
    /// The button held down: up or not, and when it steps again.
    held: Option<(bool, f64)>,
    /// Wheel turned since the last step, in steps.
    wheel: f32,
}

/// A number field: typing, the two buttons (they repeat when
/// held), the arrow and page keys, and the wheel.
pub(crate) fn spin_at(ui: &mut Ui, tk: &Tokens, px: f32, r: Rect, name: &str, v: &mut f64, range: Range) -> egui::Response {
    let key = ui.scope_id().with(("spin", name));
    crate::win::mark(ui.ctx(), &format!("spin/{name}"), r);
    let id = key.with("edit");
    let mut st: SpinState = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let mut resp = ui.interact(r, key, Sense::click()).on_hover_cursor(CursorIcon::Text);
    let focused = ui.memory(|x| x.has_focus(id));
    field_at(ui, tk, r, focused || resp.has_focus());

    // The buttons.
    let x = r.right() - STEP_W - 2.0;
    let up = Rect::from_min_max(Pos2::new(x, r.top() + 2.0), Pos2::new(x + STEP_W, r.center().y));
    let down = Rect::from_min_max(Pos2::new(x, r.center().y), Pos2::new(x + STEP_W, r.bottom() - 2.0));
    let now = ui.input(|i| i.time);
    let mut steps = 0.0;
    let mut held = None;
    let mut pressed = false;
    for (b, is_up) in [(up, true), (down, false)] {
        let br = ui.interact(b, key.with(if is_up { "up" } else { "down" }), Sense::drag()).on_hover_cursor(CursorIcon::Default);
        let on = br.is_pointer_button_down_on();
        pressed |= on || br.drag_stopped();
        if on {
            held = match st.held {
                Some((u, at)) if u == is_up && now < at => Some((u, at)),
                Some((u, _)) if u == is_up => {
                    steps += if is_up { 1.0 } else { -1.0 };
                    Some((u, now + 0.15))
                }
                _ => {
                    steps += if is_up { 1.0 } else { -1.0 };
                    Some((is_up, now + 0.5))
                }
            };
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
        if on || br.hovered() {
            ui.painter().rect_filled(b, R_SM, if on { tk.pressed } else { tk.hover });
        }
        let nudge = if is_up { 1.0 } else { -1.0 };
        chevron(ui.painter(), b.center() + Vec2::new(0.0, nudge), 7.0, if is_up { 0.5 } else { 0.0 }, tk.fg_dim);
    }
    st.held = held;

    // Keys and the wheel.
    if focused {
        ui.input_mut(|i| {
            for (k, by) in [(Key::ArrowUp, 1.0), (Key::ArrowDown, -1.0), (Key::PageUp, 10.0), (Key::PageDown, -10.0)] {
                steps += by * i.count_and_consume_key(Modifiers::NONE, k) as f32;
            }
        });
    }
    if crate::win::pointer(ui).is_some_and(|q| r.contains(q) && ui.clip_rect().contains(q)) {
        let turned: f32 = ui.input(|i| {
            let turn = |e: &Event| match e {
                Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y / 60.0,
                Event::MouseWheel { delta, .. } => delta.y,
                _ => 0.0,
            };
            i.events.iter().map(turn).sum()
        });
        st.wheel += turned;
        steps += st.wheel.trunc();
        st.wheel = st.wheel.fract();
        // It does not scroll the page as well.
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    } else {
        st.wheel = 0.0;
    }
    let old = *v;
    if steps != 0.0 {
        *v = (*v + f64::from(steps) * range.step).clamp(range.min, range.max);
        st.typed = None;
    }

    // The digits, then the unit.
    if !focused {
        st.typed = None;
    }
    let shown = range.text(*v);
    let mut text = st.typed.clone().unwrap_or_else(|| shown.clone());
    let area = Rect::from_min_max(Pos2::new(r.left() + 11.0, r.top()), Pos2::new(x, r.bottom()));
    let f = reg(px);
    let width = (adv(ui, &text, &f).ceil() + 1.0).min(area.width());
    let row = edit_row(ui, area, &f);
    let row = Rect::from_min_size(row.min, Vec2::new(width, row.height()));
    let edit = line_edit_text(ui, row, &mut text, id, "", px, tk.fg, tk.fg, false);
    plain_keys(ui, &edit);
    if edit.changed() {
        match range.read(&text) {
            Some(value) => {
                if let Some(value) = value {
                    *v = value;
                }
                st.typed = Some(text.clone());
            }
            None => text = st.typed.clone().unwrap_or(shown),
        }
    }
    let end = area.left() + adv(ui, &text, &f);
    let clip = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    qt_text(ui, &clip, end, area, Align::Min, range.suffix, f, tk.fg_dim);
    // After the text field: it lets go of the keyboard when the pointer
    // presses anything else.
    if resp.clicked() || steps != 0.0 || pressed {
        ui.memory_mut(|x| x.request_focus(id));
    }
    let tabbed = edit.gained_focus() && !ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    if steps != 0.0 || tabbed {
        select_all(ui, id, &text);
    }
    ui.data_mut(|d| d.insert_temp(key, st));
    resp = resp.union(edit);
    if *v != old {
        resp.mark_changed();
    }
    resp
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
    st.store(ui.ctx(), id);
}
