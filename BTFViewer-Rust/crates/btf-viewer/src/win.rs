//! The windows inside the main window: which one is active, whether one
//! covers the pointer, and where they open (centred, then where the user
//! last left them).
//!
//! Python's dialogs are windows of the desktop, so Qt already sends the
//! wheel, presses and keys to the front one only. Here they are drawn over
//! the main window: code that reads `ctx.input` directly has to ask first
//! ([`pointer`], [`over`], [`main_active`]). Widgets need no check, egui
//! does it for them.

use crate::notebook_dialog::{adv, qbtn_at, qprimary_at, semi, text_at};
use crate::theme::{control_h, tokens, R_MD};
use egui::{Context, Id, LayerId, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2, Window};
use std::collections::HashMap;

/// `q` is on `ui`'s own layer: no other window, menu or modal is on top.
pub fn over(ui: &Ui, q: Pos2) -> bool {
    ui.ctx().layer_id_at(q) == Some(ui.layer_id())
}

/// `PointerState::hover_pos`, unless another window covers it.
pub fn pointer(ui: &Ui) -> Option<Pos2> {
    ui.input(|i| i.pointer.hover_pos()).filter(|q| over(ui, *q))
}

fn layer(order: Order, id: Id) -> LayerId {
    LayerId::new(order, id)
}

#[derive(Clone, Default)]
struct Active {
    /// The active window; None = the main window.
    layer: Option<LayerId>,
    /// Those active before it, the latest last.
    before: Vec<Option<LayerId>>,
    windows: Vec<LayerId>,
}

impl Active {
    fn switch(&mut self, to: Option<LayerId>) {
        if to != self.layer {
            self.before.retain(|l| *l != to && *l != self.layer);
            self.before.push(self.layer);
            self.layer = to;
        }
    }
}

fn active_key() -> Id {
    Id::unique("win_active")
}

/// Call once at the start of every frame: a window becomes active when it
/// opens or is pressed, and when the active one closes, the one before it.
pub fn track_active(ctx: &Context) {
    let mut a: Active = ctx.data(|d| d.get_temp(active_key())).unwrap_or_default();
    let mut windows: Vec<LayerId> = ctx.memory(|m| m.areas().visible_layer_ids()).into_iter().filter(|l| l.order == Order::Middle).collect();
    windows.sort_by_key(|l| l.id.value());
    if let Some(l) = windows.iter().find(|l| !a.windows.contains(l)) {
        a.switch(Some(*l));
    }
    let shown = |l: &Option<LayerId>| l.is_none_or(|l| windows.contains(&l));
    a.before.retain(shown);
    if !shown(&a.layer) {
        a.layer = a.before.pop().flatten();
    }
    a.windows = windows;
    if ctx.input(|i| i.pointer.any_pressed()) {
        match ctx.input(|i| i.pointer.interact_pos()).and_then(|q| ctx.layer_id_at(q)) {
            Some(l) if l.order == Order::Middle => a.switch(Some(l)),
            Some(l) if l.order == Order::Background => a.switch(None),
            // A menu or combo popup belongs to the window it came from.
            _ => {}
        }
    }
    ctx.data_mut(|d| d.insert_temp(active_key(), a));
}

/// The main window takes the keys (no dialog is modal or in front).
pub fn main_active(ctx: &Context) -> bool {
    ctx.memory(|m| m.top_modal_layer()).is_none() && ctx.data(|d| d.get_temp::<Active>(active_key())).unwrap_or_default().layer.is_none()
}

/// The window `id` takes the keys.
pub fn is_active(ctx: &Context, id: Id) -> bool {
    match ctx.memory(|m| m.top_modal_layer()) {
        Some(l) => l.id == id,
        None => ctx.data(|d| d.get_temp::<Active>(active_key())).unwrap_or_default().layer.is_some_and(|l| l.id == id),
    }
}

/// Esc closes the window `id` (`QDialog::reject`): it takes the keys, and no
/// menu or combo popup is open that Esc closes first. Ask before showing the
/// window: a popup in it is closed by the time it has been shown.
pub fn esc(ctx: &Context, id: Id) -> bool {
    is_active(ctx, id) && !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Call before showing the window `id`: a newly opened window takes the
/// keyboard focus from whatever is behind it, and a modal one keeps all
/// input from the windows below (`QDialog.setModal(True)`).
pub fn activate(ctx: &Context, order: Order, id: Id, modal: bool) {
    let l = layer(order, id);
    if !ctx.memory(|m| m.areas().visible_last_frame(&l)) {
        if let Some(f) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(f));
        }
    }
    if modal {
        ctx.memory_mut(|m| m.set_modal_layer(l));
    }
}

/// Brings the open window `id` to the front and gives it the keys
/// (`QWidget::raise`, `activateWindow`).
pub fn raise(ctx: &Context, id: Id) {
    let l = layer(Order::Middle, id);
    ctx.move_to_top(l);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Active>(active_key()).switch(Some(l)));
}

/// Where the user left a window.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    min: Pos2,
    /// Outer size; None = never resized, so it opens at its usual size.
    size: Option<Vec2>,
}

impl Place {
    /// `x,y` or `x,y,w,h`, in points.
    fn parse(s: &str) -> Option<Place> {
        let v: Vec<f32> = s.split(',').map(|x| x.trim().parse().ok().filter(|f: &f32| f.is_finite())).collect::<Option<_>>()?;
        match v[..] {
            [x, y] => Some(Place { min: Pos2::new(x, y), size: None }),
            [x, y, w, h] if w >= 1.0 && h >= 1.0 => Some(Place { min: Pos2::new(x, y), size: Some(Vec2::new(w, h)) }),
            _ => None,
        }
    }

    fn text(&self) -> String {
        let mut s = format!("{:.1},{:.1}", self.min.x, self.min.y);
        if let Some(z) = self.size {
            s += &format!(",{:.1},{:.1}", z.x, z.y);
        }
        s
    }
}

/// A window being dragged by its title bar, an edge or a corner.
#[derive(Clone, Copy)]
struct Drag {
    layer: LayerId,
    from: Rect,
    /// It left `from`: a click alone is not a move.
    moved: bool,
    sized: bool,
    /// Frames to go on watching once released: the content can still push
    /// a window that was made too small.
    left: u8,
}

#[derive(Clone, Default)]
struct Places {
    saved: HashMap<String, Place>,
    /// Every window opened so far.
    windows: HashMap<LayerId, String>,
    drag: Option<Drag>,
}

fn places<R>(ctx: &Context, f: impl FnOnce(&mut Places) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Places>(Id::unique("win_places"))))
}

/// The key of a window in the `[dialogs]` settings.
fn place_key(name: &str) -> String {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join("_").to_ascii_lowercase()
}

/// The places saved by an earlier run (`[dialogs]`).
pub fn load_places<'a>(ctx: &Context, saved: impl IntoIterator<Item = (&'a String, &'a String)>) {
    let saved = saved.into_iter().filter_map(|(k, v)| Some((k.clone(), Place::parse(v)?))).collect();
    places(ctx, |p| p.saved = saved);
}

/// Call once at the start of every frame: remembers where the user drags a
/// window, and returns the settings that changed. Only a drag counts, so a
/// window that was pushed in by a smaller main window goes back later.
pub fn track_places(ctx: &Context) -> Option<(String, String)> {
    let rect = |l: LayerId| ctx.memory(|m| if m.areas().visible_last_frame(&l) { m.area_rect(l.id) } else { None });
    let dragged = ctx.dragged_id();
    let (drag, windows) = places(ctx, |p| (p.drag, if dragged.is_some() { p.windows.keys().copied().collect() } else { vec![] }));
    let mut out = None;
    let mut next = None;
    if let Some(d) = drag {
        if let Some(r) = rect(d.layer) {
            let sized = d.sized || (r.size() - d.from.size()).length() > 0.5;
            let moved = d.moved || sized || (r.min - d.from.min).length() > 0.5;
            out = places(ctx, |p| {
                let key = p.windows.get(&d.layer).filter(|_| moved)?.clone();
                let old = p.saved.get(&key).copied();
                let new = Place { min: r.min, size: if sized { Some(r.size()) } else { old.and_then(|o| o.size) } };
                p.saved.insert(key.clone(), new);
                (old != Some(new)).then(|| (key, new.text()))
            });
            next = (d.left > 0).then(|| Drag { moved, sized, left: d.left - 1, ..d });
        }
    }
    if let Some(id) = dragged {
        // The ids egui gives the title bar and the edges of a window.
        const EDGES: [&str; 8] = ["left", "right", "top", "bottom", "left_top", "right_top", "left_bottom", "right_bottom"];
        let grabbed = |l: &LayerId| l.id.with("__title_click") == id || l.id.with("move") == id || EDGES.iter().any(|e| Id::unique(*l).with("edge_drag").with(*e) == id);
        if let Some(l) = windows.into_iter().find(grabbed) {
            next = match next {
                Some(d) if d.layer == l => Some(Drag { left: 2, ..d }),
                _ => rect(l).map(|from| Drag { layer: l, from, moved: false, sized: false, left: 2 }),
            };
        }
    }
    places(ctx, |p| p.drag = next);
    out
}

/// How a window opens.
pub struct Opening {
    pub pos: Pos2,
    /// Outer size.
    pub size: Vec2,
    /// `size` is the one the user gave it, not the usual one.
    pub resized: bool,
}

impl Opening {
    pub fn apply<'a>(&self, win: Window<'a>) -> Window<'a> {
        win.current_pos(self.pos).fixed_size(self.size)
    }
}

/// Where the user last left the window called `name`, inside the main window;
/// else centred over `parent` (the main window if None) at its usual outer
/// `size`. For the first frame: from then on the window is the user's.
pub fn opening(ctx: &Context, order: Order, id: Id, name: &str, parent: Option<Rect>, size: Vec2) -> Opening {
    let sr = ctx.content_rect();
    let key = place_key(name);
    let saved = places(ctx, |p| {
        let saved = p.saved.get(&key).copied();
        p.windows.insert(layer(order, id), key);
        saved
    });
    let Some(s) = saved else {
        return Opening { pos: (parent.unwrap_or(sr).center() - size / 2.0).round(), size, resized: false };
    };
    let size = s.size.map_or(size, |z| z.min(sr.size()));
    let pos = s.min.min(sr.max - size).max(sr.min);
    Opening { pos, size, resized: s.size.is_some() }
}

/// `size`, or what a window can have of it on this screen.
pub fn fit(ctx: &Context, size: Vec2) -> Vec2 {
    size.min(ctx.content_rect().size() - Vec2::new(40.0, 60.0))
}

/// The height of a title bar.
pub const TITLE_H: f32 = 42.0;
/// Between the edge of a window and its content.
pub const MARGIN: f32 = 18.0;

/// A window without egui's title bar: [`title`] draws the app's.
pub fn framed<'a>(ctx: &Context, id: Id, name: &str, fill: egui::Color32) -> Window<'a> {
    Window::new(name.to_string())
        .id(id)
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .fade_in(false)
        .fade_out(false)
        .frame(egui::Frame::window(&ctx.global_style()).fill(fill).inner_margin(0))
}

/// Where the close button of a window is.
#[cfg(test)]
pub fn close_button(window: Rect) -> Rect {
    Rect::from_center_size(Pos2::new(window.right() - 23.0, window.top() + TITLE_H / 2.0 + 1.0), Vec2::splat(28.0))
}

/// Notes where the control `name` is drawn, for the tests: a painted icon has
/// no text to find it by.
#[cfg(test)]
pub fn mark(ctx: &Context, name: &str, r: Rect) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(Id::unique(("win_mark", name)), (now, r)));
}
#[cfg(not(test))]
pub fn mark(_: &Context, _: &str, _: Rect) {}

/// Where the last frame drew the control `name`.
#[cfg(test)]
pub fn marked(ctx: &Context, name: &str) -> Option<Rect> {
    let (at, r): (u64, Rect) = ctx.data(|d| d.get_temp(Id::unique(("win_mark", name))))?;
    (at + 1 >= ctx.cumulative_pass_nr()).then_some(r)
}

/// The title bar at the top of `ui`, which is to be all of a [`framed`]
/// window; its close button clears `open`. Returns the room below it.
pub fn title(ui: &mut Ui, text: &str, open: &mut bool) -> Rect {
    let tk = tokens(ui.visuals().dark_mode);
    let full = ui.max_rect();
    let bar = full.with_max_y(full.top() + TITLE_H);
    ui.allocate_rect(bar, Sense::hover());
    ui.painter().rect_filled(bar.with_min_y(bar.bottom() - 1.0), 0.0, tk.sep);
    let close = Rect::from_center_size(Pos2::new(bar.right() - 22.0, bar.center().y), Vec2::splat(28.0));
    let px = crate::fonts::px(ui);
    let f = semi((px * 1.1).round());
    let room = bar.with_min_x(bar.left() + MARGIN).with_max_x(close.left() - 8.0);
    let shown = crate::compare_dialog::elide_f(ui, text, f.clone(), room.width().max(1.0));
    text_at(ui, room, &shown, f, tk.fg);
    if close_at(ui, &tk, close, ui.scope_id().with("title_close")).on_hover_text("Close  (Esc)").clicked() {
        *open = false;
    }
    let at = ui.cursor().top();
    if at < bar.bottom() {
        ui.add_space(bar.bottom() - at);
    }
    full.with_min_y(bar.bottom())
}

/// A round "✕" button in `r`.
pub fn close_at(ui: &mut Ui, tk: &crate::theme::Tokens, r: Rect, id: Id) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, R_MD, tk.pressed);
    } else if resp.hovered() {
        p.rect_filled(r, R_MD, tk.hover);
    }
    if resp.has_focus() {
        crate::notebook_dialog::focus_ring(p, tk, r, R_MD);
    }
    cross(p, r.center(), r.width().min(28.0) * 0.17, if resp.hovered() { tk.fg } else { tk.fg_dim });
    resp
}

/// The two strokes of a "✕", `d` from the centre each way.
pub fn cross(p: &egui::Painter, c: Pos2, d: f32, ink: egui::Color32) {
    for d in [Vec2::new(d, d), Vec2::new(d, -d)] {
        p.line_segment([c - d, c + d], Stroke::new(1.5, ink));
    }
}

/// The buttons of a dialog, at the right: `others`, then the main one.
/// Returns which one was clicked, `others` first.
pub fn buttons(ui: &mut Ui, others: &[&str], main: &str) -> Option<usize> {
    let tk = tokens(ui.visuals().dark_mode);
    let px = crate::fonts::px(ui);
    let h = control_h(px);
    let w = |ui: &Ui, s: &str| (adv(ui, s, &semi(px)).ceil() + 34.0).max(84.0);
    ui.add_space(BUTTONS_GAP);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let mut x = row.right();
    let mut out = None;
    let all: Vec<&str> = others.iter().copied().chain([main]).collect();
    for (i, s) in all.into_iter().enumerate().rev() {
        let r = Rect::from_min_size(Pos2::new(x - w(ui, s), row.top()), Vec2::new(w(ui, s), h));
        x = r.left() - 8.0;
        let id = ui.scope_id().with(("dialog_button", i));
        let resp = if i == others.len() { qprimary_at(ui, &tk, px, r, s, true, id) } else { qbtn_at(ui, &tk, px, r, s, true, id) };
        if resp.clicked() {
            out = Some(i);
        }
    }
    out
}

/// How high the row of [`buttons`] is, with what is above it.
pub fn buttons_h(px: f32) -> f32 {
    BUTTONS_GAP + control_h(px)
}

/// Above the buttons of a dialog.
const BUTTONS_GAP: f32 = 8.0;

/// The shape of a [`client`] window.
pub struct Client<'a> {
    pub id: Id,
    pub title: &'a str,
    /// Of its content.
    pub size: Vec2,
    pub min: Vec2,
    pub modal: bool,
    pub fill: egui::Color32,
}

/// A window that opens centred with room for content of exactly the size
/// given, and can be moved and resized; it opens again where it was left.
/// `add` gets the content's place. Esc and the close button clear `open`.
pub fn client(ctx: &Context, w: Client, open: &mut bool, add: impl FnOnce(&mut Ui, Rect)) {
    #[derive(Clone, Copy, Default)]
    struct Opened {
        /// What the title bar is taller than expected: only known once drawn.
        fix: f32,
        place: bool,
        checked: bool,
    }
    let key = w.id.with("client");
    activate(ctx, Order::Middle, w.id, w.modal);
    let shown = ctx.memory(|m| m.areas().visible_last_frame(&layer(Order::Middle, w.id)));
    let mut st: Opened = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    if !shown {
        (st.place, st.checked) = (true, false);
    }
    let closed = shown && esc(ctx, w.id);
    let size = w.size + Vec2::new(2.0, TITLE_H + st.fix + 2.0);
    let mut win = framed(ctx, w.id, w.title, w.fill).default_size(fit(ctx, size)).min_size(fit(ctx, w.min));
    if std::mem::take(&mut st.place) {
        let o = opening(ctx, Order::Middle, w.id, w.title, None, fit(ctx, size));
        // Not at its usual height: nothing to check.
        st.checked |= o.resized || fit(ctx, size).y < size.y;
        win = o.apply(win);
        ctx.request_repaint();
    }
    let mut height = None;
    win.show(ctx, |ui| {
        ui.style_mut().override_text_style = None;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let c = title(ui, w.title, open);
        height = Some(c.height());
        add(&mut ui.new_child(egui::UiBuilder::new().max_rect(c)), c);
        ui.allocate_rect(c, egui::Sense::hover());
    });
    if let (false, Some(h)) = (st.checked, height) {
        st.checked = true;
        let err = w.size.y - h;
        if err.abs() > 0.01 && err.abs() < 20.0 {
            st.fix += err;
            st.place = true;
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(key, st));
    if closed {
        *open = false;
    }
}

fn measuring_key() -> Id {
    Id::unique("win_measuring")
}

/// In a [`dialog`]: the body scrolls when the dialog is made smaller, and
/// the button row below it stays at the bottom when it is made larger.
pub fn body(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let row = control_h(crate::fonts::px(ui)) + BUTTONS_GAP + ui.spacing().item_spacing.y;
    let measuring = ui.data(|d| d.get_temp::<bool>(measuring_key())).unwrap_or(false);
    let mut h = (ui.available_height() - row).max(24.0);
    if measuring {
        // Long texts open at three quarters of the main window's height.
        h = h.min(ui.ctx().content_rect().height() * 0.75);
    }
    let bottom = ui.cursor().top() + h;
    let out = crate::notebook_dialog::qt_scroll(ui, |ui, look| {
        egui::ScrollArea::both().min_scrolled_height(24.0).max_height(h).show(ui, |ui| {
            ui.set_style(look);
            add(ui);
        })
    });
    mark(ui.ctx(), "body/view", out.inner_rect);
    mark(ui.ctx(), "body/content", Rect::from_min_size(out.inner_rect.min, out.content_size));
    if !measuring {
        ui.add_space((bottom - ui.cursor().top()).max(0.0));
    }
}

/// A modal dialog that opens centred over `parent` (the main window if None)
/// at the size of its content, `width` wide at most, and can be moved and
/// resized; it opens again where it was left. Esc and the close button clear
/// `open`.
pub fn dialog(ctx: &Context, id: Id, title: &str, open: &mut bool, width: f32, parent: Option<Rect>, add: impl FnOnce(&mut Ui)) {
    let sr = ctx.content_rect();
    // Passes since the dialog opened: 0 and 1 measure the content, 2 makes
    // that its size.
    let key = id.with("opening");
    let l = layer(Order::Middle, id);
    let mut n = if ctx.memory(|m| m.areas().visible_last_frame(&l)) { ctx.data(|d| d.get_temp::<u8>(key)).unwrap_or(u8::MAX) } else { 0 };
    activate(ctx, Order::Middle, id, true);
    let closed = n > 0 && esc(ctx, id);
    let fill = tokens(ctx.global_style().visuals.dark_mode).win_bg;
    let mut win = framed(ctx, id, title, fill).resizable(false);
    if n <= 2 {
        let size = ctx.memory(|m| m.area_rect(id)).map(|r| r.size());
        let mut o = opening(ctx, Order::Middle, id, &format!("box {title}"), parent, size.unwrap_or(Vec2::new(width, 120.0)));
        if o.resized {
            n = 3; // nothing to measure
        } else if n < 2 || size.is_none() {
            o.size = Vec2::new(width, sr.height() - 16.0);
        }
        win = o.apply(win);
        ctx.data_mut(|d| d.insert_temp(key, n + 1));
        ctx.request_repaint();
    } else {
        win = win.resizable(true);
    }
    ctx.data_mut(|d| d.insert_temp(measuring_key(), n < 2));
    win.show(ctx, |ui| {
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing, Vec2::ZERO);
        self::title(ui, title, open);
        egui::Frame::new().inner_margin(egui::Margin { left: MARGIN as i8, right: MARGIN as i8, top: 14, bottom: 16 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing = gap;
            add(ui);
            if n > 2 {
                // An egui window is as large as its content: fill what the user made.
                ui.expand_to_include_rect(ui.max_rect());
            }
        });
    });
    if closed {
        *open = false;
    }
}
