//! The controls of the Settings dialog as Qt draws them with that dialog's
//! style sheet (`_SettingsDialog._dialog_ss`), each at a place given by the
//! caller: spin box, combo box, line edit, sliding switch, section heading.

use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, line_edit_text, paint_wrapped, qt_fm_row, reg, semi, spaced_galley, text_at, wrap_galley};
use egui::{Align, Color32, CursorIcon, Event, Id, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

/// Colors of the inputs.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub dark: bool,
    pub input: Color32,
    pub input_fg: Color32,
    pub border: Color32,
    pub focus: Color32,
    pub accent: Color32,
    pub switch_off: Color32,
    pub sep: Color32,
    pub text: Color32,
    pub help: Color32,
    /// Behind the control.
    pub page: Color32,
}

/// Sizes that follow the UI font (Settings → UI / menus, 8 to 18 points).
#[derive(Clone, Copy)]
pub(crate) struct Metrics {
    pub px: f32,
    /// A line of text (`QLabel`).
    pub label: f32,
    /// From one line of text to the next (`QFontMetrics.lineSpacing`).
    pub line: f32,
    /// A label beside a field.
    pub row_label: f32,
    /// Line edits and combo boxes.
    pub field: f32,
    /// Spin boxes with room to spare.
    pub spin: f32,
    pub switch: f32,
    /// An entry of the page list.
    pub nav: f32,
}

impl Metrics {
    pub fn new(pt: f32, px: f32) -> Self {
        const LABEL: [f32; 11] = [14.0, 15.0, 17.0, 18.0, 20.0, 22.0, 23.0, 26.0, 27.0, 28.0, 30.0];
        const FIELD: [f32; 11] = [27.0, 30.0, 32.0, 35.0, 35.0, 37.0, 40.0, 43.0, 45.0, 46.0, 50.0];
        const ROW: [f32; 11] = [24.0, 26.0, 29.0, 31.0, 35.0, 37.0, 40.0, 43.0, 45.0, 46.0, 50.0];
        const LINE: [f32; 11] = [13.0, 15.0, 17.0, 19.0, 19.0, 21.0, 23.0, 25.0, 27.0, 28.0, 31.0];
        const SWITCH: [f32; 11] = [22.0, 22.0, 22.0, 22.0, 22.0, 22.0, 23.0, 25.0, 27.0, 28.0, 31.0];
        let i = (pt.round() as i64 - 8).clamp(0, 10) as usize;
        Metrics { px, label: LABEL[i], line: LINE[i], row_label: ROW[i], field: FIELD[i], spin: FIELD[i] + 5.0, switch: SWITCH[i], nav: (pt * 2.6).floor().max(36.0) }
    }
}

/// A tooltip that wraps like `_SettingsDialog._tip`.
pub(crate) fn tip(resp: egui::Response, text: &str) -> egui::Response {
    resp.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        ui.label(text);
    })
}

/// Where this dialog's font puts a line that Qt centers in `r`.
pub(crate) fn mid(r: Rect) -> Rect {
    r.with_max_y(r.bottom() - 1.0)
}

fn frame(ui: &Ui, l: &Look, r: Rect, on: bool) {
    let (w, c) = if on { (2.0, l.focus) } else { (1.0, l.border) };
    ui.painter().rect(r, 4.0, l.input, Stroke::new(w, c), StrokeKind::Inside);
}

/// `_ToggleSwitch`; returns whether it was clicked.
pub(crate) fn switch_at(ui: &mut Ui, l: &Look, m: &Metrics, at: Pos2, on: &mut bool, text: &str) -> egui::Response {
    let w = 45.0 + adv(ui, text, &reg(m.px)).ceil();
    let r = Rect::from_min_size(at, Vec2::new(w, m.switch));
    let mut resp = ui.interact(r, ui.scope_id().with(("switch", text)), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
    let track = Rect::from_min_size(Pos2::new(r.left() + 1.0, r.center().y - 10.0), Vec2::new(36.0, 20.0));
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    let (a, b) = (l.switch_off, l.accent);
    let p = ui.painter();
    if resp.has_focus() {
        p.rect_filled(track.expand(3.0), 13.0, Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), 70));
    }
    p.rect_filled(track, 10.0, Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b())));
    p.circle_filled(Pos2::new(track.left() + 10.0 + 16.0 * t, track.center().y), 7.0, Color32::WHITE);
    text_at(ui, mid(Rect::from_min_max(Pos2::new(r.left() + 45.0, r.top()), r.max)), text, reg(m.px), l.text);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// `_section`: the heading's text, then a line to the right margin.
pub(crate) fn section_at(ui: &Ui, l: &Look, m: &Metrics, at: Pos2, right: f32, text: &str) {
    let g = spaced_galley(ui, &text.to_uppercase(), semi(m.px), l.help, 0.08);
    let w = g.size().x.ceil();
    paint_wrapped(ui, at, g, m.px, l.help);
    let y = at.y + ((m.label - 1.0) / 2.0).floor();
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(at.x + w + 10.0, y), Pos2::new(right, y + 1.0)), 0.0, l.sep);
}

/// Dimmed text that wraps; returns its height.
pub(crate) fn help_at(ui: &Ui, m: &Metrics, at: Pos2, w: f32, text: &str, color: Color32) -> f32 {
    let g = wrap_galley(ui, text, reg(m.px), color, w, 0.0);
    let h = g.size().y.round();
    paint_wrapped(ui, at, g, m.px, color);
    h
}

/// The raised button at the right end of a combo box, with its arrow.
fn drop_down(ui: &Ui, l: &Look, r: Rect) {
    let c = Color32::from_gray;
    let (light, inner, outer, arrow) = if l.dark { (c(0x45), c(0x28), c(0x14), c(0x9B)) } else { (c(0xFF), c(0xAA), c(0x55), c(0x72)) };
    let (t, rt, b) = (r.top(), r.right(), r.bottom());
    let p = ui.painter();
    let px = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| {
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)), 0.0, c);
    };
    px(rt - 16.0, t + 2.0, rt - 3.0, t + 3.0, light);
    px(rt - 16.0, t + 2.0, rt - 15.0, b - 3.0, light);
    px(rt - 3.0, t + 2.0, rt - 2.0, b - 2.0, inner);
    px(rt - 16.0, b - 3.0, rt - 2.0, b - 2.0, inner);
    px(rt - 2.0, t + 1.0, rt - 1.0, b - 1.0, outer);
    px(rt - 17.0, b - 2.0, rt - 1.0, b - 1.0, outer);
    let y = t + ((r.height() - 5.0) / 2.0).floor();
    p.add(Shape::convex_polygon(vec![Pos2::new(rt - 14.0, y), Pos2::new(rt - 4.0, y), Pos2::new(rt - 9.0, y + 5.0)], arrow, Stroke::NONE));
}

/// Up, down and Enter for the list of the combo box `id`, if it is open. Ask
/// before the box itself: Enter would press it again.
fn list_keys(ui: &Ui, id: Id) -> [bool; 3] {
    if !egui::Popup::is_id_open(ui.ctx(), id.with("popup")) {
        return [false; 3];
    }
    ui.input_mut(|i| [Key::ArrowUp, Key::ArrowDown, Key::Enter].map(|k| i.consume_key(Modifiers::NONE, k)))
}

/// `QComboBox`; returns the item picked, if it is another one.
pub(crate) fn combo_at(ui: &mut Ui, l: &Look, m: &Metrics, r: Rect, name: &str, items: &[String], sel: Option<usize>) -> (egui::Response, Option<usize>) {
    let id = ui.scope_id().with(("combo", name));
    let keys = list_keys(ui, id);
    let resp = ui.interact(r, id, Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    frame(ui, l, r, open || resp.has_focus());
    let tr = Rect::from_min_max(Pos2::new(r.left() + 9.0, r.top()), Pos2::new(r.right() - 25.0, r.bottom()));
    let clip = ui.painter().with_clip_rect(tr.intersect(ui.clip_rect()));
    if let Some(s) = sel.and_then(|i| items.get(i)) {
        qt_text(ui, &clip, tr.left(), mid(tr), Align::Min, s, reg(m.px), l.input_fg);
    }
    drop_down(ui, l, r);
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
    let listed = list_popup(ui, l, m, &resp, r.width(), items, sel, keys);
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
fn list_popup(ui: &mut Ui, l: &Look, m: &Metrics, resp: &egui::Response, width: f32, items: &[String], sel: Option<usize>, [up, down, enter]: [bool; 3]) -> Option<usize> {
    let key = resp.id.with("list");
    if !egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(resp)) && !resp.clicked() {
        ui.data_mut(|d| d.remove::<usize>(key));
    }
    let row = (1.5 * m.px).round() + 12.0;
    let edge = if l.dark { l.border } else { Color32::from_gray(0xCC) };
    let mut picked = None;
    egui::Popup::menu(resp)
        .frame(egui::Frame::new().fill(l.input).stroke(Stroke::new(1.0, edge)).corner_radius(4).inner_margin(4))
        .gap(0.0)
        .width(width)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let widest = items.iter().map(|s| adv(ui, s, &reg(m.px))).fold(0.0, f32::max).ceil() + 16.0;
            let w = (width - 10.0).max(widest);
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
                            ui.painter().rect_filled(ir, 0.0, l.accent);
                            if up || down {
                                ui.scroll_to_rect(ir, None);
                            }
                        }
                        let c = if on { Color32::WHITE } else { l.input_fg };
                        text_at(ui, Rect::from_min_max(Pos2::new(ir.left() + 8.0, ir.top()), ir.max), s, reg(m.px), c);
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

/// `QLineEdit`.
pub(crate) fn edit_at(ui: &mut Ui, l: &Look, m: &Metrics, r: Rect, id: Id, text: &mut String, hint: &str, password: bool) -> egui::Response {
    let on = ui.memory(|x| x.has_focus(id));
    frame(ui, l, r, on);
    let faint = l.input.lerp_to_gamma(l.input_fg, 0.5);
    let inner = qt_fm_row(ui, r.shrink2(Vec2::new(11.0, 0.0)), &reg(m.px));
    line_edit_text(ui, inner, text, id, hint, m.px, l.input_fg, faint, password)
}

/// The editable combo box of the model names: the line edit, the arrow, and
/// the name picked from the list.
pub(crate) fn edit_combo_at(ui: &mut Ui, l: &Look, m: &Metrics, r: Rect, id: Id, text: &mut String, hint: &str, items: &[String], open: bool) -> egui::Response {
    let on = ui.memory(|x| x.has_focus(id));
    frame(ui, l, r, on);
    let faint = l.input.lerp_to_gamma(l.input_fg, 0.5);
    let area = Rect::from_min_max(Pos2::new(r.left() + 11.0, r.top()), Pos2::new(r.right() - 20.0, r.bottom()));
    let inner = qt_fm_row(ui, area, &reg(m.px));
    let edit = line_edit_text(ui, inner, text, id, hint, m.px, l.input_fg, faint, false);
    drop_down(ui, l, r);
    let keys = list_keys(ui, id.with("arrow"));
    let arrow = ui.interact(Rect::from_min_max(Pos2::new(r.right() - 17.0, r.top()), r.max), id.with("arrow"), Sense::click());
    if open {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&arrow));
    }
    // The list is as wide as the box and starts at its left edge.
    let mut anchor = arrow.clone();
    anchor.rect = r;
    anchor.interact_rect = r;
    if !items.is_empty() {
        let sel = items.iter().position(|s| s == text);
        if let Some(i) = list_popup(ui, l, m, &anchor, r.width(), items, sel, keys) {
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

/// `QSpinBox` / `QDoubleSpinBox`: typing, the two buttons (they repeat when
/// held), the arrow and page keys, and the wheel.
pub(crate) fn spin_at(ui: &mut Ui, l: &Look, m: &Metrics, r: Rect, name: &str, v: &mut f64, range: Range) -> egui::Response {
    let key = ui.scope_id().with(("spin", name));
    let id = key.with("edit");
    let mut st: SpinState = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let mut resp = ui.interact(r, key, Sense::click()).on_hover_cursor(CursorIcon::Text);
    let focused = ui.memory(|x| x.has_focus(id));
    frame(ui, l, r, focused || resp.has_focus());

    // The buttons.
    let (x, h) = (r.right() - 19.0, r.height() - 6.0);
    let mid = r.top() + 3.0 + (h / 2.0).floor();
    let up = Rect::from_min_max(Pos2::new(x, r.top() + 3.0), Pos2::new(x + 18.0, mid));
    let down = Rect::from_min_max(Pos2::new(x, mid), Pos2::new(x + 18.0, r.bottom() - 3.0));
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
        step_button(ui, l, b, is_up, on);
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
    let area = Rect::from_min_max(Pos2::new(r.left() + 2.0, r.top()), Pos2::new(x, r.bottom()));
    let f = reg(m.px);
    let width = (adv(ui, &text, &f).ceil() + 1.0).min(area.width());
    let row = qt_fm_row(ui, area, &f);
    let row = Rect::from_min_size(row.min, Vec2::new(width, row.height()));
    let edit = line_edit_text(ui, row, &mut text, id, "", m.px, l.input_fg, l.input_fg, false);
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
    qt_text(ui, &clip, end, area, Align::Min, range.suffix, f, l.input_fg);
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

/// One of a spin box's buttons: raised, with a 5 px wide arrow.
fn step_button(ui: &Ui, l: &Look, b: Rect, up: bool, pressed: bool) {
    let c = Color32::from_gray;
    let (light, inner, outer) = if l.dark { (c(0x45), c(0x28), c(0x14)) } else { (c(0xFF), c(0xAA), c(0x55)) };
    let (light, inner) = if pressed { (inner, light) } else { (light, inner) };
    let p = ui.painter();
    let px = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| {
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)), 0.0, c);
    };
    let (x, t, e) = (b.left(), b.top(), b.bottom());
    px(x, e - 1.0, x + 18.0, e, outer);
    px(x + 17.0, t, x + 18.0, e, outer);
    px(x + 1.0, e - 2.0, x + 17.0, e - 1.0, inner);
    px(x + 16.0, t + 1.0, x + 17.0, e - 1.0, inner);
    px(x + 1.0, t + 1.0, x + 16.0, t + 2.0, light);
    px(x + 1.0, t + 1.0, x + 2.0, e - 2.0, light);
    let y = t + ((b.height() - 5.0) / 2.0).floor();
    for i in 0..3 {
        let n = i as f32;
        let row = if up { y + n } else { y + 1.0 + (2.0 - n) };
        px(x + 8.0 - n, row, x + 9.0 + n, row + 1.0, l.input_fg);
    }
}
