//! Snapshot Editor dialog (after `stats.py` `SnapshotEditorDialog`). The
//! annotation model, the mouse / key state machine and the renderer live in
//! `btf_core::snapshot`; this module draws the window around them: the tools
//! at the left, the picture, and at the right one panel with the settings of
//! the tool or of the selected shape.

use crate::compare_dialog::{elide_f, qt_line_h, qt_text};
use crate::help_dialogs::{keys_w, paint_keys, scrolling};
use crate::icons;
use crate::notebook_dialog::{adv, bld, focus_ring, label_h, menu_frame, paint_wrapped, qmenu_item, qmenu_sep, qt_scroll, qt_scroll_bars, qt_scroll_style, reg, semi, text_at, wrap_galley, TITLE_H};
use crate::theme::{control_h, mix, readable_on, Tokens, R_MD, R_SM};
use btf_core::snapshot::model::{color_name, inspector_dims, parse_color, size_text, Kind, Rgba, Shape, Tool, PRESET_COLORS, TOOLS};
use btf_core::snapshot::pymath::round_int;
use btf_core::snapshot::render::{encode_png, render_export, Glyphs};
use btf_core::snapshot::{Crop, Cursor, Editor, Image, Key, Press, Prop};
use egui::{Align, Color32, CursorIcon, Id, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::{Arc, OnceLock};

/// `QApplication::doubleClickInterval` / `MouseDoubleClickDistance`.
const DBL_CLICK_S: f64 = 0.5;
const DBL_CLICK_PX: f32 = 5.0;
/// Around the picture.
const MAT: f32 = 24.0;
/// Left and right of what is in the panel.
const PAD: f32 = 16.0;
/// Corner radius of the inline text box.
const TE_RADIUS: f32 = 6.0;
/// A message: fades in 240 ms, stays 3 s.
const TOAST_FADE: f64 = 0.24;
const TOAST_HOLD: f64 = 3.0;

// The sizes of the parts of the window follow the size of the texts.

/// The buttons in the toolbar, and the tools where there is room.
fn tool_h(base: f32) -> f32 {
    control_h(base).max(34.0)
}

/// The buttons at the bottom and in the small boxes.
fn btn_h(base: f32) -> f32 {
    control_h(base).max(32.0)
}

fn icon_px(base: f32) -> f32 {
    (base * 1.25).round().max(16.0)
}

fn toolbar_h(base: f32) -> f32 {
    tool_h(base) + 17.0
}

fn rail_w(base: f32) -> f32 {
    tool_h(base) + 15.0
}

fn botbar_h(base: f32) -> f32 {
    btn_h(base) + 25.0
}

/// The panel at the right, in a window this wide.
fn panel_w(base: f32, window: f32) -> f32 {
    (base * 12.0 + 96.0).min(window * 0.42).round()
}

/// The part of the window (`c`) that shows the picture.
fn view_rect(c: Rect, base: f32) -> Rect {
    Rect::from_min_max(Pos2::new(c.left() + rail_w(base), c.top() + toolbar_h(base)), Pos2::new(c.right() - panel_w(base, c.width()), c.bottom() - botbar_h(base)))
}

/// What the dialog needs from the app each frame.
pub struct SnapInput<'a> {
    pub tk: &'a Tokens,
    /// The size of the texts.
    pub base: f32,
}

fn of_rgba(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// The bold annotation face (`QFont()` bold), loaded once.
pub(crate) fn glyphs() -> Option<&'static Glyphs> {
    static G: OnceLock<Option<Glyphs>> = OnceLock::new();
    G.get_or_init(Glyphs::system_bold).as_ref()
}

struct Toast {
    msg: String,
    shown_at: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// Without a frame until the pointer is on it.
    Flat,
    Primary,
    Secondary,
}

struct Btn<'a> {
    rect: Rect,
    /// Its id, and the name the tests find it by.
    name: &'a str,
    look: Look,
    enabled: bool,
    checked: bool,
    label: &'a str,
    font: egui::FontId,
    icon: Option<(&'static str, &'static str, f32)>,
    tip: &'a str,
}

impl<'a> Btn<'a> {
    fn new(rect: Rect, name: &'a str, look: Look, base: f32) -> Btn<'a> {
        let font = if look == Look::Primary { semi(base) } else { reg(base) };
        Btn { rect, name, look, enabled: true, checked: false, label: "", font, icon: None, tip: "" }
    }
    fn label(mut self, s: &'a str) -> Self {
        self.label = s;
        self
    }
    fn icon(mut self, (name, data): (&'static str, &'static str), size: f32) -> Self {
        self.icon = Some((name, data, size));
        self
    }
    fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    fn checked(mut self, c: bool) -> Self {
        self.checked = c;
        self
    }
    fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }

    fn id(name: &str) -> Id {
        Id::unique(("snap_btn", name))
    }

    /// The width that shows all of it.
    fn width(ui: &Ui, base: f32, look: Look, label: &str, icon: bool) -> f32 {
        let f = if look == Look::Primary { semi(base) } else { reg(base) };
        adv(ui, label, &f).ceil() + 32.0 + if icon { icon_px(base) + 7.0 } else { 0.0 }
    }

    fn show(self, ui: &mut Ui, tk: &Tokens) -> egui::Response {
        let r = self.rect;
        crate::win::mark(ui.ctx(), &format!("snap/{}", self.name), r);
        let resp = ui.interact(r, Self::id(self.name), if self.enabled { Sense::click() } else { Sense::hover() });
        let hot = self.enabled && resp.hovered();
        let down = self.enabled && resp.is_pointer_button_down_on();
        let none = Color32::TRANSPARENT;
        let (fill, stroke, ink) = match self.look {
            _ if !self.enabled && self.look == Look::Flat => (none, none, tk.tb_disabled),
            _ if !self.enabled => (mix(tk.win_bg, tk.mid, 0.5), tk.sep, tk.tb_disabled),
            Look::Primary => (if hot { tk.accent_hover } else { tk.accent }, none, tk.on_accent),
            _ if self.checked => (tk.selected, none, tk.on_selected),
            Look::Flat => (if down { tk.pressed } else if hot { tk.hover } else { none }, none, tk.fg),
            Look::Secondary => (if down { tk.pressed } else if hot { tk.hover } else { tk.mid }, tk.control_border, tk.fg),
        };
        ui.painter().rect(r, R_MD, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        if resp.has_focus() {
            focus_ring(ui.painter(), tk, r, R_MD);
        }
        let mut icon = self.icon;
        let gap = |i: &Option<(_, _, f32)>| i.map_or(0.0, |(_, _, size)| size + 7.0);
        let all = adv(ui, self.label, &self.font);
        // A label needs its room more than its icon does.
        if !self.label.is_empty() && all + gap(&icon) > r.width() - 12.0 {
            icon = None;
        }
        let label = if all > r.width() - 8.0 { elide_f(ui, self.label, self.font.clone(), r.width() - 8.0) } else { self.label.to_string() };
        let tw = if label.is_empty() { 0.0 } else { adv(ui, &label, &self.font) };
        let mut x = r.center().x - tw / 2.0;
        if let Some((name, data, size)) = icon {
            let at = if label.is_empty() { r.center() - Vec2::splat(size / 2.0) } else { Pos2::new((r.center().x - (gap(&icon) + tw) / 2.0).floor(), (r.center().y - size / 2.0).floor()) };
            let quiet = self.look != Look::Primary && self.enabled && !self.checked && !hot && !label.is_empty();
            icons::ic(name, data, if quiet { tk.icon_tint } else { ink }, size).paint_at(ui, Rect::from_min_size(at, Vec2::splat(size)));
            x = at.x + gap(&icon);
        }
        if !label.is_empty() {
            qt_text(ui, ui.painter(), x, r, Align::Min, &label, self.font.clone(), ink);
        }
        crate::form::tip(resp, self.tip)
    }
}

/// The picture follows the pointer.
struct Pan {
    from: Pos2,
    scroll: Vec2,
    /// It has not moved yet: a click, if that stays so.
    click: bool,
}

/// `_AnnotationCanvas` scroll content geometry for one frame.
struct CanvasGeo {
    canvas: Rect,
    vis: Rect,
}

pub struct SnapshotEditor {
    pub open: bool,
    pub ed: Editor,
    capture_dpr: f64,
    /// The size the dialog may use.
    avail: Vec2,
    client: Vec2,
    /// The scale at which the whole image shows, in a window that is large
    /// enough.
    fit: f64,
    reposition: bool,
    title_fix: f32,
    title_checked: bool,
    win_rect: Option<Rect>,
    shown: crate::snapshot_canvas::Canvas,
    scroll: Vec2,
    want_scroll: Option<Vec2>,
    /// Just zoomed: this point of the canvas (0 … 1) is to stay on the screen
    /// where it is.
    zoom_at: Option<(Pos2, Vec2)>,
    /// Where the last frame drew the view, and the canvas in it.
    seen: Option<(Rect, Rect)>,
    pan: Option<Pan>,
    pressed: bool,
    last_press: Option<(f64, Pos2)>,
    pub shortcuts_open: bool,
    sc_placed: bool,
    picker: Option<Color32>,
    picker_placed: bool,
    /// What is typed in the colour box.
    picker_text: Option<String>,
    error: Option<String>,
    /// Asks whether to close: the annotations are not saved.
    closing: bool,
    /// The annotations as last saved or copied.
    kept: (Vec<Shape>, Option<Crop>),
    toast: Option<Toast>,
    /// The slider that is dragged, and where it is.
    slider: Option<(&'static str, f32)>,
    te_seen: Option<(i64, u64, u64)>,
    /// The text box just opened: select its text, and hold the focus until
    /// the click that opened it is over (egui drops it on the release).
    te_select: bool,
    te_need_focus: bool,
    te_had_focus: bool,
    /// The field in the panel had the keyboard.
    was_typing: bool,
    first_frame: bool,
    /// Test hook: force the client size.
    pub test_size: Option<Vec2>,
}

impl SnapshotEditor {
    /// `avail`: the size the dialog may use (Python: the screen).
    pub fn new(img: Image, capture_dpr: f64, avail: Vec2) -> SnapshotEditor {
        let ed = Editor::new(Arc::new(img), (avail.x as f64, avail.y as f64));
        let fit = ed.fit_scale;
        SnapshotEditor {
            open: true,
            ed,
            capture_dpr,
            avail,
            client: Vec2::ZERO,
            fit,
            reposition: true,
            title_fix: 0.0,
            title_checked: false,
            win_rect: None,
            shown: Default::default(),
            scroll: Vec2::ZERO,
            // A new dialog starts at the top; egui would remember the last one's.
            want_scroll: Some(Vec2::ZERO),
            zoom_at: None,
            seen: None,
            pan: None,
            pressed: false,
            last_press: None,
            shortcuts_open: false,
            sc_placed: false,
            picker: None,
            picker_placed: false,
            picker_text: None,
            error: None,
            closing: false,
            kept: (vec![], None),
            toast: None,
            slider: None,
            te_seen: None,
            te_select: false,
            te_need_focus: false,
            te_had_focus: false,
            was_typing: false,
            first_frame: true,
            test_size: None,
        }
    }

    fn toast(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        self.toast = Some(Toast { msg: msg.into(), shown_at: ctx.input(|i| i.time) });
        ctx.request_repaint();
    }

    pub fn show_toast(&mut self, ctx: &egui::Context, msg: &str) {
        self.toast(ctx, msg);
        // Test hook: already fully faded in.
        if let Some(t) = &mut self.toast {
            t.shown_at -= TOAST_FADE;
        }
    }

    /// Closes the window, or asks first if that loses annotations.
    fn close(&mut self) {
        self.ed.commit_text_edit();
        let none = self.ed.shapes.is_empty() && self.ed.crop.is_none();
        if none || (self.ed.shapes == self.kept.0 && self.ed.crop == self.kept.1) {
            self.open = false;
        } else {
            self.closing = true;
        }
    }

    fn keep(&mut self) {
        self.kept = (self.ed.shapes.clone(), self.ed.crop.clone());
    }

    /// Zooms and keeps the middle of the view where it is.
    fn zoom(&mut self, by: impl FnOnce(&mut Editor)) {
        by(&mut self.ed);
        if let Some((view, canvas)) = self.seen {
            self.zoom_at = Some((view.center(), (view.center() - canvas.min) / canvas.size()));
        }
    }

    fn zoom_fit(&mut self) {
        self.ed.set_zoom(1.0);
        self.want_scroll = Some(Vec2::ZERO);
    }

    // ------------------------------------------------------------ keyboard

    fn keys(&mut self, ctx: &egui::Context) {
        // Taken in any case: egui would make the whole window larger.
        let zoom = ctx.input_mut(|i| {
            let mut n = |keys: &[egui::Key]| keys.iter().map(|k| i.count_and_consume_key(Modifiers::COMMAND, *k)).sum::<usize>() as i32;
            let by = n(&[egui::Key::Plus, egui::Key::Equals]) - n(&[egui::Key::Minus]);
            (by, n(&[egui::Key::Num0]) > 0)
        });
        let events = ctx.input(|i| i.events.clone());
        let te_id = Id::unique("snap_text_input");
        let insp_id = Id::unique("snap_insp_edit");
        let focus = ctx.memory(|m| m.focused());
        let overlay_focused = focus == Some(te_id) && self.ed.text_edit_active();
        let typing = focus == Some(insp_id);
        // Esc has already taken the focus from the field.
        let was_typing = std::mem::replace(&mut self.was_typing, typing);
        // A button or a slider has the keyboard: these are for it.
        let control = focus.is_some() && !overlay_focused && !typing;
        let for_control = [egui::Key::Space, egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown];
        let modal = self.picker.is_some() || self.error.is_some() || self.closing;
        let menu = egui::Popup::is_any_open(ctx);
        let free = !modal && !menu && !self.shortcuts_open;
        if free && zoom.0 != 0 {
            self.zoom(|ed| ed.zoom_by(1.25f64.powi(zoom.0)));
        }
        if free && zoom.1 {
            self.zoom_fit();
        }
        let mut save = false;
        for ev in events {
            if matches!(ev, egui::Event::Copy) && free && !typing && !overlay_focused {
                self.copy(ctx);
            }
            let egui::Event::Key { key, pressed, repeat, modifiers, .. } = ev else {
                continue;
            };
            if !pressed {
                if key == egui::Key::Space && !repeat && !typing && !overlay_focused {
                    self.ed.space_released();
                }
                continue;
            }
            if modal || menu {
                continue;
            }
            if self.shortcuts_open {
                if key == egui::Key::Escape || key == egui::Key::Questionmark {
                    self.shortcuts_open = false;
                }
                continue;
            }
            if modifiers.command && key == egui::Key::S {
                // Not while the key that opened this window is still down.
                save |= !repeat;
                continue;
            }
            if overlay_focused {
                // eventFilter / returnPressed of `_text_input`
                match key {
                    egui::Key::Escape => {
                        self.ed.cancel_text_edit();
                        self.te_had_focus = false;
                    }
                    egui::Key::Enter => {
                        self.ed.commit_text_edit();
                        self.te_had_focus = false;
                    }
                    _ => {}
                }
                continue;
            }
            if key == egui::Key::Escape && !self.ed.eyedrop && (typing || was_typing) {
                continue; // only leaves the field
            }
            if control && for_control.contains(&key) {
                continue;
            }
            if modifiers.command && !typing {
                match key {
                    egui::Key::Z if modifiers.shift => {
                        self.ed.redo();
                        continue;
                    }
                    egui::Key::Z => {
                        self.ed.undo();
                        continue;
                    }
                    egui::Key::Y => {
                        self.ed.redo();
                        continue;
                    }
                    egui::Key::D => {
                        self.ed.duplicate_selected();
                        continue;
                    }
                    _ => {}
                }
            }
            let Some(k) = map_key(key) else {
                continue;
            };
            let o = self.ed.handle_key(k, modifiers.shift, modifiers.command, modifiers.alt, repeat, typing, false);
            if o.toggle_shortcuts {
                self.shortcuts_open = true;
                self.sc_placed = false;
            }
            if o.close_dialog {
                self.close();
            }
        }
        if save {
            self.save(ctx);
        }
    }

    // ------------------------------------------------------------ show

    pub fn show(&mut self, ctx: &egui::Context, inp: &SnapInput) {
        let now = ctx.input(|i| i.time);
        self.ed.tick(now * 1000.0);
        if self.ed.timer_active() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.first_frame {
            self.first_frame = false;
            self.client = golden_size(&self.ed, self.avail, inp.base);
            // `QTimer.singleShot(0, self._canvas.setFocus)`
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        // Enter is for a box that was there before: on a button, it opens one.
        let boxed = self.picker.is_some() || self.error.is_some() || self.closing;
        let enter = boxed && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        self.keys(ctx);

        let tk = inp.tk;
        let id = Id::unique("snapshot_editor_dialog");
        let client = self.test_size.unwrap_or(self.client);
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 2.0);
        crate::win::activate(ctx, egui::Order::Middle, id, true);
        let mut open = true;
        let mut win = crate::win::framed(ctx, id, "Snapshot Editor", tk.win_bg)
            .default_size(if self.test_size.is_some() { size } else { crate::win::fit(ctx, size) })
            .min_size(crate::win::fit(ctx, Vec2::new(640.0, 480.0)));
        if self.reposition {
            let sz = if self.test_size.is_some() { size } else { crate::win::fit(ctx, size) };
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Snapshot Editor", None, sz);
            self.title_checked |= o.resized || sz.y < size.y; // else its height is not the one to check
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let c = crate::win::title(ui, "Snapshot Editor", &mut open);
            client_h = Some(c.height());
            if std::env::var_os("BTF_VIEWER_TEST_SNAPSHOT").is_some() {
                eprintln!("SNAPSHOT_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.toolbar(ui, inp, c);
            self.rail(ui, inp, c);
            self.canvas_area(ui, inp, c);
            self.panel(ui, inp, c);
            self.bottom_bar(ui, inp, c);
            self.paint_toast(ui, inp, c, now);
            let rest = Rect::from_min_max(Pos2::new(c.left(), ui.cursor().top()), c.max);
            if rest.height() > 0.0 {
                ui.allocate_rect(rest, Sense::hover());
            }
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
        if let Some(r) = shown {
            self.win_rect = Some(r.response.rect);
        }
        if self.shortcuts_open {
            self.shortcuts_window(ctx, inp);
        }
        if self.picker.is_some() {
            self.picker_window(ctx, inp, enter);
        }
        self.boxes(ctx, inp, enter);
        if !open {
            self.close();
        }
    }

    // ------------------------------------------------------------ toolbar

    fn toolbar(&mut self, ui: &mut Ui, inp: &SnapInput, c: Rect) {
        let (tk, base) = (inp.tk, inp.base);
        let bar = c.with_max_y(c.top() + toolbar_h(base));
        ui.painter().rect_filled(bar.with_min_y(bar.bottom() - 1.0), 0.0, tk.sep);
        let (h, ic) = (tool_h(base), icon_px(base));
        let item = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, bar.top() + 8.0), Vec2::new(w, h));
        let line = |ui: &Ui, x: f32| ui.painter().vline(x, bar.top() + 14.0..=bar.bottom() - 15.0, Stroke::new(1.0, tk.sep));

        let mut x = c.left() + 8.0;
        let (undo, redo) = (self.ed.undo_enabled, self.ed.redo_enabled);
        if Btn::new(item(x, h), "undo", Look::Flat, base).enabled(undo).icon(UNDO, ic).tip("Undo  (Ctrl+Z)").show(ui, tk).clicked() {
            self.ed.undo();
        }
        x += h + 2.0;
        if Btn::new(item(x, h), "redo", Look::Flat, base).enabled(redo).icon(REDO, ic).tip("Redo  (Ctrl+Shift+Z)").show(ui, tk).clicked() {
            self.ed.redo();
        }
        x += h + 8.0;
        line(ui, x);
        x += 8.0;
        let some = !self.ed.shapes.is_empty() || self.ed.crop.is_some();
        let w = Btn::width(ui, base, Look::Flat, "Clear All", true) - 8.0;
        if Btn::new(item(x, w), "clear", Look::Flat, base).enabled(some).label("Clear All").icon(TRASH, ic).tip("Remove all annotations and the crop. Undo brings them back.").show(ui, tk).clicked() {
            self.ed.clear_all();
        }
        let left = x + w;

        // From the right: help, then the zoom.
        let mut x = c.right() - 10.0 - h;
        if Btn::new(item(x, h), "help", Look::Flat, base).icon(HELP, ic).tip("Keyboard and mouse shortcuts  (?)").show(ui, tk).clicked() {
            self.shortcuts_open = !self.shortcuts_open;
            self.sc_placed = false;
        }
        x -= 8.0;
        line(ui, x);
        x -= 8.0;
        let (fit, can_in) = self.ed.zoom_states();
        let pct = format!("{}%", round_int(self.ed.scale * 100.0));
        let pct_w = adv(ui, "0000%", &reg(base)).ceil() + 12.0;
        let fit_w = adv(ui, "Fit", &reg(base)).ceil() + 22.0;
        x -= fit_w;
        if x - 2.0 * h - pct_w - 8.0 < left {
            return; // no room: the keys and the wheel zoom as well
        }
        if Btn::new(item(x, fit_w), "fit", Look::Flat, base).label("Fit").enabled(!fit).tip("Show all of the picture  (Ctrl+0)").show(ui, tk).clicked() {
            self.zoom_fit();
        }
        x -= h + 2.0;
        if Btn::new(item(x, h), "zoom_in", Look::Flat, base).enabled(can_in).icon(("snap_zin", icons::IC_ZIN), ic).tip("Zoom in  (Ctrl++)").show(ui, tk).clicked() {
            self.zoom(|ed| ed.zoom_by(1.25));
        }
        x -= pct_w;
        if Btn::new(item(x, pct_w), "zoom_100", Look::Flat, base).label(&pct).tip("Show it at 100%").show(ui, tk).clicked() {
            self.zoom(Editor::zoom_actual);
        }
        x -= h;
        if Btn::new(item(x, h), "zoom_out", Look::Flat, base).enabled(!fit).icon(("snap_zout", icons::IC_ZOUT), ic).tip("Zoom out  (Ctrl+-)").show(ui, tk).clicked() {
            self.zoom(|ed| ed.zoom_by(1.0 / 1.25));
        }
    }

    // ------------------------------------------------------------ rail

    fn rail(&mut self, ui: &mut Ui, inp: &SnapInput, c: Rect) {
        let (tk, base) = (inp.tk, inp.base);
        let r = Rect::from_min_max(Pos2::new(c.left(), c.top() + toolbar_h(base)), Pos2::new(c.left() + rail_w(base), c.bottom() - botbar_h(base)));
        ui.painter().rect_filled(r.with_min_x(r.right() - 1.0), 0.0, tk.sep);
        const GAP: f32 = 3.0;
        const SEP: f32 = 9.0;
        let w = tool_h(base);
        // Lower where the window is.
        let room = r.height() - 14.0 - SEP * RAIL_SEPS.len() as f32;
        let h = (room / TOOLS.len() as f32 - GAP).floor().clamp(18.0, w);
        let icon = icon_px(base).min(h - 6.0);
        let mut y = r.top() + 8.0;
        for (i, t) in TOOLS.iter().enumerate() {
            if RAIL_SEPS.contains(&i) {
                ui.painter().hline(r.left() + 10.0..=r.left() + 4.0 + w, y + 2.0, Stroke::new(1.0, tk.sep));
                y += SEP - GAP;
            }
            let br = Rect::from_min_size(Pos2::new(r.left() + 7.0, y), Vec2::new(w, h));
            let tip = format!("{}  ({})\n{}", tool_name(*t), tool_key(*t), self.hint(*t));
            let name = format!("tool/{}", t.name());
            if Btn::new(br, &name, Look::Flat, base).checked(self.ed.tool == *t).icon(tool_icon(*t), icon).tip(&tip).show(ui, tk).clicked() {
                self.ed.select_tool(*t);
            }
            y += h + GAP;
        }
    }

    /// What to do with a tool.
    fn hint(&self, t: Tool) -> String {
        match t {
            Tool::Select => "Click a shape to change it, or pick a tool to add one. When zoomed in, drag the picture to move it.",
            Tool::Arrow => "Drag from the tail to the tip. Shift snaps the angle.",
            Tool::DblArrow | Tool::Line => "Drag from end to end. Shift snaps the angle.",
            Tool::Rect => "Drag to draw one. Shift makes it a square.",
            Tool::Circle => "Drag to draw one. Shift makes it a circle.",
            Tool::Text => "Click where the text is to be, type, then press Enter.",
            Tool::Highlight => "Drag along what is to stand out.",
            Tool::Badge => return format!("Click to place number {}.", self.ed.next_badge_number()),
            Tool::Blur => "Drag over what nobody is to read.",
            Tool::Crop if self.ed.crop.is_some() => "Drag again to keep another part.",
            Tool::Crop => "Drag over the part to keep.",
        }
        .into()
    }

    // ------------------------------------------------------------ bottom bar

    fn bottom_bar(&mut self, ui: &mut Ui, inp: &SnapInput, c: Rect) {
        let (tk, base) = (inp.tk, inp.base);
        let r = c.with_min_y(c.bottom() - botbar_h(base));
        ui.painter().rect_filled(r.with_max_y(r.top() + 1.0), 0.0, tk.sep);
        let (h, ic) = (btn_h(base), icon_px(base));
        let room = r.width() - 28.0;
        let mut labels = ["Close", "Save PNG…", "Copy to Clipboard"];
        let widths = |ui: &Ui, l: [&str; 3]| [Btn::width(ui, base, Look::Secondary, l[0], false), Btn::width(ui, base, Look::Secondary, l[1], true), Btn::width(ui, base, Look::Primary, l[2], true)];
        let mut w = widths(ui, labels);
        if w.iter().sum::<f32>() + 16.0 > room {
            labels = ["Close", "Save…", "Copy"];
            w = widths(ui, labels);
        }
        let mut x = r.right() - 14.0;
        let mut place = |w: f32| {
            x -= w + 8.0;
            Rect::from_min_size(Pos2::new(x + 8.0, r.top() + 13.0), Vec2::new(w, h))
        };
        let (copy, save, close) = (place(w[2]), place(w[1]), place(w[0]));
        // What comes out.
        let said = self.ed.size_info();
        let info = r.with_min_x(r.left() + 16.0).with_max_x(close.left() - 12.0);
        let f = reg(small(base));
        if adv(ui, &said, &f) <= info.width() {
            text_at(ui, info, &said, f, tk.fg_dim);
        }
        if Btn::new(close, "close", Look::Secondary, base).label(labels[0]).show(ui, tk).clicked() {
            self.close();
        }
        if Btn::new(save, "save", Look::Secondary, base).label(labels[1]).icon(("snap_save", icons::IC_SAVE), ic).tip("Save the picture with its annotations  (Ctrl+S)").show(ui, tk).clicked() {
            self.save(ui.ctx());
        }
        if Btn::new(copy, "copy", Look::Primary, base).label(labels[2]).icon(("snap_copy", icons::IC_COPY), ic).tip("Copy the picture with its annotations  (Ctrl+C)").show(ui, tk).clicked() {
            self.copy(ui.ctx());
        }
    }

    fn copy(&mut self, ctx: &egui::Context) {
        let img = render_export(&mut self.ed, glyphs());
        ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &img.px));
        self.keep();
        self.toast(ctx, "Copied to clipboard!");
    }

    /// `_on_save`
    fn save(&mut self, ctx: &egui::Context) {
        let dialog = rfd::FileDialog::new()
            .set_title("Save Annotated Image")
            .set_file_name("annotated-snapshot.png")
            .add_filter("PNG images", &["png"])
            .add_filter("All files", &["*"]);
        if let Some(path) = crate::outside::save_file(dialog) {
            self.save_to(ctx, &path);
        }
    }

    fn save_to(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let img = render_export(&mut self.ed, glyphs());
        let res = encode_png(&img, self.capture_dpr).and_then(|b| std::fs::write(path, b).map_err(|e| e.to_string()));
        match res {
            Ok(()) => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.keep();
                self.toast(ctx, format!("Saved: {name}"));
            }
            Err(e) => self.error = Some(format!("Could not save the picture to\n{}\n\n{e}", path.display())),
        }
    }

    // ------------------------------------------------------------ toast

    fn paint_toast(&mut self, ui: &Ui, inp: &SnapInput, c: Rect, now: f64) {
        let Some(t) = &self.toast else {
            return;
        };
        let el = now - t.shown_at;
        if el >= TOAST_HOLD + TOAST_FADE {
            self.toast = None;
            return;
        }
        let a = if el < TOAST_FADE {
            el / TOAST_FADE
        } else if el < TOAST_HOLD {
            1.0
        } else {
            1.0 - (el - TOAST_HOLD) / TOAST_FADE
        };
        let view = view_rect(c, inp.base);
        self.pill(ui, inp, view, &t.msg, false, a.clamp(0.0, 1.0) as f32);
        ui.ctx().request_repaint();
    }

    /// A message over the picture, at the top or bottom of the view.
    fn pill(&self, ui: &Ui, inp: &SnapInput, view: Rect, msg: &str, top: bool, a: f32) {
        let tk = inp.tk;
        let f = semi(inp.base);
        let msg = elide_f(ui, msg, f.clone(), (view.width() - 60.0).max(40.0));
        let size = Vec2::new(adv(ui, &msg, &f).ceil() + 36.0, qt_line_h(ui, f.size) + 16.0);
        let y = if top { view.top() + 14.0 } else { view.bottom() - 18.0 - size.y };
        let r = Rect::from_min_size(Pos2::new((view.center().x - size.x / 2.0).floor(), y), size);
        let pa = ui.painter();
        pa.rect(r, r.height() / 2.0, tk.menu_bg.gamma_multiply(a), Stroke::new(1.0, tk.control_border.gamma_multiply(a)), StrokeKind::Inside);
        qt_text(ui, pa, r.center().x, r, Align::Center, &msg, f, tk.fg.gamma_multiply(a));
    }

    // ------------------------------------------------------------ canvas

    fn canvas_area(&mut self, ui: &mut Ui, inp: &SnapInput, c: Rect) {
        let tk = inp.tk;
        let area = view_rect(c, inp.base);
        let mat = mix(tk.win_base, tk.fg, 0.05);
        ui.painter().rect_filled(area, 0.0, mat);
        // "Fit" goes with the size of the window.
        if self.test_size.is_none() && self.ed.zoom_states().0 && !self.pressed && self.ed.text_edit.is_none() {
            let (iw, ih) = self.ed.img_size();
            let room = (area.size() - Vec2::splat(2.0 * MAT)).max(Vec2::splat(40.0));
            let fit = self.fit.min(room.x as f64 / iw.max(1.0)).min(room.y as f64 / ih.max(1.0));
            if (fit - self.ed.fit_scale).abs() > 1e-6 {
                self.ed.set_fit_scale(fit);
            }
        }
        let (dw, dh) = (self.ed.disp_w as f32, self.ed.disp_h as f32);
        let (cw, ch) = (dw + 2.0 * MAT, dh + 2.0 * MAT);
        let need_x0 = cw > area.width();
        let need_y = ch > area.height() || (need_x0 && ch > area.height() - 10.0);
        let need_x = need_x0 || (need_y && cw > area.width() - 10.0);
        self.ed.can_pan = need_x || need_y;
        let vp = Vec2::new(area.width() - if need_y { 10.0 } else { 0.0 }, area.height() - if need_x { 10.0 } else { 0.0 });
        let content = Vec2::new(vp.x.max(cw), vp.y.max(ch));
        let cpos = Vec2::new(MAT + ((content.x - 2.0 * MAT - dw) / 2.0).floor(), MAT + ((content.y - 2.0 * MAT - dh) / 2.0).floor());

        let mut su = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(Align::Min)));
        su.set_clip_rect(area);
        qt_scroll_style(&mut su, inp.tk);
        // Only the axes that need it scroll (`ScrollBarAsNeeded`): a bar that
        // appeared for one frame would otherwise shrink the viewport and stay.
        let mut sa = egui::ScrollArea::new([need_x, need_y]).id_salt("snap_canvas").auto_shrink([false, false]).scroll_source(egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() });
        if let Some((pos, part)) = self.zoom_at.take() {
            self.want_scroll = Some(area.min + cpos + part * Vec2::new(dw, dh) - pos);
        }
        // egui takes only Cmd for a zoom on a Mac.
        if ui.input(|i| i.modifiers.ctrl) {
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        if let Some(o) = self.want_scroll.take() {
            let o = Vec2::new(if need_x { o.x } else { 0.0 }, if need_y { o.y } else { 0.0 });
            sa = sa.scroll_offset(o.max(Vec2::ZERO));
        }
        let ppp = ui.ctx().pixels_per_point();
        let out = sa.show_viewport(&mut su, |ui, _| {
            let origin = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(origin, content), Sense::hover());
            let snap = |v: f32| (v * ppp).round() / ppp;
            let cmin = origin + cpos;
            let canvas = Rect::from_min_size(Pos2::new(snap(cmin.x), snap(cmin.y)), Vec2::new(dw, dh));
            let geo = CanvasGeo { canvas, vis: canvas.intersect(ui.clip_rect()) };
            self.seen = Some((area, canvas));
            crate::win::mark(ui.ctx(), "snap/view", area);
            crate::win::mark(ui.ctx(), "snap/canvas", canvas);
            self.canvas(ui, inp, &geo);
            canvas
        });
        self.zoom_gestures(ui, area, out.inner);
        qt_scroll_bars(&su, &out, inp.tk);
        self.scroll = out.state.clamped_offset();
        if self.ed.eyedrop {
            self.pill(ui, inp, area, "Click a color in the picture, or press Esc", true, 1.0);
        }
    }

    /// `_place_text_edit`: where the text field is, as wide as the text needs,
    /// within the canvas. The letters stay where they are when it closes.
    fn text_rect(&self, ctx: &egui::Context, geo: &CanvasGeo) -> Option<Rect> {
        let te = self.ed.text_edit.as_ref()?;
        let (px, all, k) = (self.ed.text_edit_px() as f32, geo.canvas.size(), self.ed.scale);
        let text = ctx.fonts_mut(|f| f.layout_no_wrap(te.text.clone(), bld(px), Color32::WHITE).size());
        let size = Vec2::new((text.x.ceil() + px + 16.0).max(80.0).min(all.x), text.y.ceil() + 8.0);
        let at = Vec2::new((te.img_x * k) as f32, (te.img_y * k) as f32) - if te.center { size / 2.0 } else { Vec2::new(7.0, 4.0) };
        Some(Rect::from_min_size(geo.canvas.min + at.min(all - size).max(Vec2::ZERO), size))
    }

    fn canvas(&mut self, ui: &mut Ui, inp: &SnapInput, geo: &CanvasGeo) {
        let ctx = ui.ctx().clone();
        let blocked = self.blocked(&ctx);
        // The canvas takes part in egui's hover / layer logic.
        let resp = ui.interact(geo.vis, Id::unique("snap_canvas_hit"), Sense::click_and_drag());
        let text_box = self.text_rect(&ctx, geo);
        // A drag that has begun also ends under a window that has opened.
        if !blocked || self.pressed {
            self.canvas_events(ui, geo, text_box, !blocked && (resp.hovered() || resp.is_pointer_button_down_on()));
        }
        if self.pan.is_some() || self.pressed {
            ctx.request_repaint();
        }

        if geo.vis.is_positive() {
            self.shown.show(ui, &mut self.ed, glyphs(), geo.canvas, geo.vis);
        }

        // Children of the canvas widget.
        self.text_overlay(ui, geo, inp.tk);
        self.shape_menu(&resp, inp);
        if self.ed.eyedrop {
            self.loupe(ui, inp, geo);
        }

        // Cursor over the canvas (not over its child widgets).
        if let Some(pos) = ctx.pointer_hover_pos() {
            if !blocked && resp.hovered() && geo.vis.contains(pos) && !text_box.is_some_and(|r| r.contains(pos)) {
                ctx.set_cursor_icon(match self.ed.cursor {
                    _ if self.ed.eyedrop => CursorIcon::Crosshair,
                    Cursor::Arrow => CursorIcon::Default,
                    Cursor::Cross => CursorIcon::Crosshair,
                    Cursor::IBeam => CursorIcon::Text,
                    Cursor::SizeAll => CursorIcon::Move,
                    Cursor::SizeFDiag => CursorIcon::ResizeNwSe,
                    Cursor::SizeBDiag => CursorIcon::ResizeNeSw,
                    Cursor::SizeVer => CursorIcon::ResizeVertical,
                    Cursor::SizeHor => CursorIcon::ResizeHorizontal,
                    Cursor::OpenHand => CursorIcon::Grab,
                    Cursor::ClosedHand => CursorIcon::Grabbing,
                });
            }
        }
    }

    /// `_gesture_zoom_factor`: zooms by a pinch, or the wheel with Ctrl (on a
    /// Mac also with Cmd), on the picture and on the space around it.
    fn zoom_gestures(&mut self, ui: &Ui, area: Rect, canvas: Rect) {
        let ctx = ui.ctx();
        if self.blocked(ctx) || !ui.rect_contains_pointer(area) {
            return;
        }
        // A notch of a wheel, or 60 pixels on a touch pad, are 15 %.
        let steps = |unit, y: f32| match unit {
            egui::MouseWheelUnit::Point => y / 60.0,
            // macOS counts more, or less, the faster the wheel turns.
            _ if cfg!(target_os = "macos") && y != 0.0 => y.signum(),
            _ => y,
        };
        let (factor, pos) = ctx.input(|i| {
            let events = i.events.iter().map(|ev| match ev {
                egui::Event::Zoom(f) => f64::from(*f),
                egui::Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.command || modifiers.ctrl => 1.15f64.powf(steps(*unit, delta.y).into()),
                _ => 1.0,
            });
            let fingers = i.multi_touch().map_or(1.0, |t| f64::from(t.zoom_delta));
            (events.product::<f64>() * fingers, i.pointer.hover_pos())
        });
        if let Some(pos) = pos.filter(|_| factor != 1.0) {
            self.ed.zoom_by(factor);
            self.zoom_at = Some((pos, (pos - canvas.min) / canvas.size()));
            ctx.request_repaint();
        }
    }

    fn blocked(&self, ctx: &egui::Context) -> bool {
        self.shortcuts_open || self.picker.is_some() || self.error.is_some() || self.closing || egui::Popup::is_any_open(ctx) || !self.open
    }

    /// `_AnnotationCanvas` mouse events, in arrival order.
    fn canvas_events(&mut self, ui: &Ui, geo: &CanvasGeo, text_box: Option<Rect>, interactive: bool) {
        let ctx = ui.ctx().clone();
        let (events, time, mods) = ctx.input(|i| (i.events.clone(), i.time, i.modifiers));
        let over = |p: Pos2| geo.vis.contains(p) && !text_box.is_some_and(|r| r.contains(p));
        let local = |p: Pos2| ((p.x - geo.canvas.left()) as f64, (p.y - geo.canvas.top()) as f64);
        for ev in events {
            match ev {
                egui::Event::PointerMoved(pos) => {
                    if let Some(pan) = &mut self.pan {
                        let by = pos - pan.from;
                        pan.click &= by.length() < 3.0;
                        if !pan.click {
                            self.want_scroll = Some(pan.scroll - by);
                        }
                        continue;
                    }
                    if self.pressed || (interactive && over(pos)) {
                        let (x, y) = local(pos);
                        self.ed.mouse_move(x, y, mods.shift);
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers } => {
                    if !interactive || !over(pos) {
                        continue;
                    }
                    // `setFocus(MouseFocusReason)`: line edits lose the focus.
                    let te_id = Id::unique("snap_text_input");
                    if let Some(id) = ctx.memory(|m| m.focused()) {
                        if id != te_id || self.ed.tool != Tool::Text {
                            ctx.memory_mut(|m| m.surrender_focus(id));
                        }
                    }
                    let (x, y) = local(pos);
                    let dbl = self.last_press.is_some_and(|(t0, p0)| time - t0 <= DBL_CLICK_S && (pos - p0).length() <= DBL_CLICK_PX);
                    self.pressed = true;
                    let press = if dbl {
                        self.last_press = None;
                        self.ed.double_click(x, y)
                    } else {
                        self.last_press = Some((time, pos));
                        self.ed.mouse_press(x, y, modifiers.command)
                    };
                    if press != Press::Done {
                        self.pan = Some(Pan { from: pos, scroll: self.scroll, click: press == Press::PanOrClick });
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } => {
                    if !self.pressed {
                        continue;
                    }
                    self.pressed = false;
                    if let Some(pan) = self.pan.take() {
                        self.ed.end_pan(pan.click);
                        if !pan.click {
                            // The next press is no double click.
                            self.last_press = None;
                        }
                    } else {
                        let (x, y) = local(pos);
                        self.ed.mouse_release(x, y, mods.shift);
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: true, .. } => {
                    if interactive && !self.pressed && over(pos) {
                        let (x, y) = local(pos);
                        self.ed.commit_text_edit();
                        self.ed.mouse_move(x, y, false);
                        self.ed.context_click(x.trunc(), y.trunc());
                    }
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ menu of a shape

    fn shape_menu(&mut self, resp: &egui::Response, inp: &SnapInput) {
        // The press has selected the shape under the pointer, if there is one.
        if resp.secondary_clicked() && (self.pressed || self.ed.hover_idx != self.ed.selected) {
            return;
        }
        let Some(s) = self.ed.sel_shape() else {
            return;
        };
        let (tk, base) = (inp.tk, inp.base);
        let write = match s.kind {
            Kind::Text => Some("Edit Text"),
            k if k.is_dashable() => Some(if s.label_str().is_some() { "Edit Label" } else { "Add Label" }),
            _ => None,
        };
        let more = self.ed.shapes.len() > 1;
        let mut items = vec![];
        items.extend(write.map(|w| (w, true)));
        items.extend([("Duplicate", true), ("", true), ("Bring to Front", more), ("Send to Back", more), ("", true), ("Delete", true)]);
        let mut picked = None;
        egui::Popup::context_menu(resp).id(Id::unique("snap_shape_menu")).frame(menu_frame(&resp.ctx, tk)).show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let w = items.iter().map(|i| adv(ui, i.0, &reg(base))).fold(0.0, f32::max).ceil() + 60.0;
            for (name, on) in &items {
                if name.is_empty() {
                    qmenu_sep(ui, tk, w);
                } else if qmenu_item(ui, tk, base, name, *on, w).clicked() {
                    picked = Some(*name);
                    ui.close();
                }
            }
        });
        match picked {
            Some("Duplicate") => self.ed.duplicate_selected(),
            Some("Bring to Front") => self.ed.z_selected("front"),
            Some("Send to Back") => self.ed.z_selected("back"),
            Some("Delete") => self.ed.delete_selected(),
            Some(_) => self.ed.begin_edit_shape_text(self.ed.selected as usize),
            None => {}
        }
    }

    /// The colour under the pointer, while one is picked from the picture.
    fn loupe(&self, ui: &Ui, inp: &SnapInput, geo: &CanvasGeo) {
        let Some(pos) = ui.ctx().pointer_hover_pos().filter(|q| geo.vis.contains(*q)) else {
            return;
        };
        let (x, y) = self.ed.to_img((pos.x - geo.canvas.left()) as f64, (pos.y - geo.canvas.top()) as f64);
        let Some(c) = self.ed.sample_image_color(x, y) else {
            return;
        };
        let tk = inp.tk;
        let f = egui::FontId::monospace(small(inp.base));
        let text = color_name(c);
        let h = control_h(inp.base);
        let size = Vec2::new(h + adv(ui, &text, &f).ceil() + 14.0, h);
        let mut at = pos + Vec2::splat(16.0);
        if at.x + size.x > geo.vis.right() {
            at.x = pos.x - 16.0 - size.x;
        }
        if at.y + size.y > geo.vis.bottom() {
            at.y = pos.y - 16.0 - size.y;
        }
        let r = Rect::from_min_size(at, size);
        ui.painter().rect(r, R_MD, tk.menu_bg, Stroke::new(1.0, tk.control_border), StrokeKind::Inside);
        let sw = Rect::from_min_size(r.min, Vec2::splat(h)).shrink(5.0);
        ui.painter().rect(sw, R_SM, of_rgba([c[0], c[1], c[2], 255]), Stroke::new(1.0, mix(tk.win_bg, tk.fg, 0.35)), StrokeKind::Inside);
        text_at(ui, r.with_min_x(sw.right() + 7.0), &text, f, tk.fg);
    }

    // ------------------------------------------------------------ panel

    /// The settings of the selected shape, else of the tool: what is set here
    /// also goes for the shapes drawn next.
    fn panel(&mut self, ui: &mut Ui, inp: &SnapInput, c: Rect) {
        let (tk, base) = (inp.tk, inp.base);
        let w = panel_w(base, c.width());
        let r = Rect::from_min_max(Pos2::new(c.right() - w, c.top() + toolbar_h(base)), Pos2::new(c.right(), c.bottom() - botbar_h(base)));
        crate::win::mark(ui.ctx(), "snap/panel", r);
        ui.painter().rect_filled(r.with_max_x(r.left() + 1.0), 0.0, tk.sep);
        let shape = self.shown_shape();
        let inner = w - 1.0 - 2.0 * PAD;
        let part = |ui: &mut Ui, r: Rect| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.with_min_x(r.left() + 1.0)).layout(egui::Layout::top_down(Align::Min)));
            child.set_clip_rect(r.intersect(ui.clip_rect()));
            child.spacing_mut().item_spacing = Vec2::ZERO;
            child
        };
        // What can be done with the shape stays in sight.
        let (mut r, mut actions) = (r, None);
        if shape.is_some() {
            let rows = if self.ed.shapes.len() > 1 { 2.0 } else { 1.0 };
            let foot = r.with_min_y(r.bottom() - (rows * (btn_h(base) + 8.0) + 17.0));
            r.max.y = foot.top();
            ui.painter().rect_filled(foot.with_max_y(foot.top() + 1.0).with_min_x(foot.left() + 1.0), 0.0, tk.sep);
            actions = Some(part(ui, foot));
        }
        let mut child = part(ui, r);
        qt_scroll(&mut child, |ui, look| {
            egui::ScrollArea::vertical().id_salt("snap_panel").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_style(look);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                self.settings(ui, inp, inner, shape);
                ui.add_space(12.0);
            })
        });
        if let Some(mut ui) = actions {
            self.actions(&mut ui, inp, inner);
        }
    }

    /// The shape that the panel is about.
    fn shown_shape(&self) -> Option<Shape> {
        // A text that is new belongs to no shape yet.
        let new_text = self.ed.text_edit.as_ref().is_some_and(|t| t.shape_idx < 0);
        self.ed.sel_shape().filter(|_| !new_text && self.ed.drawing.is_none()).cloned()
    }

    /// The buttons for the selected shape, `w` wide.
    fn actions(&mut self, ui: &mut Ui, inp: &SnapInput, w: f32) {
        let (tk, base) = (inp.tk, inp.base);
        let (i, n) = (self.ed.selected, self.ed.shapes.len() as i64);
        ui.add_space(13.0);
        if n > 1 {
            let r = row(ui, w, btn_h(base));
            let bw = (w - 3.0 * 6.0) / 4.0;
            let all = [(TO_BACK, "back", "Send to the back", i > 0), (BACKWARD, "backward", "Send backward  ([)", i > 0), (FORWARD, "forward", "Bring forward  (])", i < n - 1), (TO_FRONT, "front", "Bring to the front", i < n - 1)];
            for (k, (icon, to, tip, on)) in all.into_iter().enumerate() {
                let b = Rect::from_min_size(r.min + Vec2::new(k as f32 * (bw + 6.0), 0.0), Vec2::new(bw, r.height()));
                if Btn::new(b, to, Look::Secondary, base).enabled(on).icon(icon, icon_px(base)).tip(tip).show(ui, tk).clicked() {
                    self.ed.z_selected(to);
                }
            }
            ui.add_space(8.0);
        }
        let (a, b) = row(ui, w, btn_h(base)).split_left_right_at_fraction(0.5);
        if Btn::new(a.with_max_x(a.right() - 4.0), "duplicate", Look::Secondary, base).label("Duplicate").icon(DUPLICATE, icon_px(base)).tip("Duplicate  (Ctrl+D)").show(ui, tk).clicked() {
            self.ed.duplicate_selected();
        }
        if Btn::new(b.with_min_x(b.left() + 4.0), "delete", Look::Secondary, base).label("Delete").icon(TRASH, icon_px(base)).tip("Delete  (Del)").show(ui, tk).clicked() {
            self.ed.delete_selected();
        }
    }

    /// The settings, `w` wide.
    fn settings(&mut self, ui: &mut Ui, inp: &SnapInput, w: f32, shape: Option<Shape>) {
        let (tk, base) = (inp.tk, inp.base);
        let tool = self.ed.tool;
        let (title, hint) = match &shape {
            Some(s) => {
                let hint = match s.kind {
                    Kind::Text => "Drag to move it, double-click to edit it.",
                    Kind::Badge => "Drag to move it.",
                    Kind::Blur => "Drag its handles to change the size.",
                    Kind::Highlight => "Drag its ends to change it.",
                    k if k.is_line() => "Drag its ends to change it, double-click to label it.",
                    _ => "Drag its handles to change the size, double-click to label it.",
                };
                (s.kind.label(), hint.to_string())
            }
            None => (tool_name(tool), self.hint(tool)),
        };
        ui.add_space(12.0);
        let head = self::row(ui, w, label_h(ui, base) + 6.0);
        let cropping = tool == Tool::Crop && shape.is_none();
        let dims = match self.ed.drawing.as_ref().or(shape.as_ref()) {
            Some(s) => inspector_dims(s),
            None => self.ed.crop.as_ref().filter(|_| cropping).map(|c| size_text(c.w, c.h)).unwrap_or_default(),
        };
        let said = text_at(ui, head, title, bld(base), tk.fg);
        let f = reg(small(base));
        if said.right() + 10.0 + adv(ui, &dims, &f) <= head.right() {
            qt_text(ui, ui.painter(), head.right(), head, Align::Max, &dims, f.clone(), tk.fg_dim);
        }
        // Two lines in any case: what follows stays where it is.
        let g = wrap_galley(ui, &hint, f.clone(), tk.fg_dim, w, 0.0);
        let at = self::row(ui, w, g.size().y.max(2.0 * label_h(ui, f.size)).ceil() + 4.0);
        paint_wrapped(ui, at.min, g, f.size, tk.fg_dim);
        ui.add_space(8.0);

        let kind = shape.as_ref().map(|s| s.kind);
        // For the tool: "Select" has the settings of all.
        let on = |shape: fn(Kind) -> bool| kind.or(tool.kind()).is_none_or(shape);
        if on(|k| !matches!(k, Kind::Blur | Kind::Crop)) {
            self.colors(ui, inp, w, shape.as_ref());
            ui.add_space(10.0);
        }
        let labels: Vec<&str> = [
            on(Kind::is_stroke).then_some("Thickness"),
            on(Kind::is_dashable).then_some("Line"),
            (kind.or(tool.kind()) == Some(Kind::Badge)).then_some("Size"),
            (kind == Some(Kind::Blur)).then_some("Strength"),
            kind.is_some_and(|k| k != Kind::Blur).then_some("Opacity"),
            kind.is_some_and(|k| k.is_dashable()).then_some("Label"),
            on(|k| k == Kind::Text).then_some("Text size"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let col = labels.iter().map(|l| adv(ui, l, &reg(base))).fold(0.0, f32::max).ceil() + 12.0;
        let mut form = Form { ui, tk, base, w, col, slider: &mut self.slider };
        if on(Kind::is_stroke) {
            let v = shape.as_ref().map_or(self.ed.line_width, |s| s.width.unwrap_or(3));
            if let Some(v) = form.slider("Thickness", v, (1, 20), "") {
                self.ed.set_default_width(v);
            }
        }
        if on(Kind::is_dashable) {
            let dashed = shape.as_ref().map_or(self.ed.dashed, Shape::is_dashed);
            let r = form.row("Line");
            crate::win::mark(form.ui.ctx(), "snap/dash", r);
            if let Some(i) = crate::form::segmented_at(form.ui, tk, base, r, &["Solid", "Dashed"], dashed as usize, Id::unique("snap_dash")) {
                self.ed.set_dashed(i == 1);
                if kind.is_some() {
                    self.ed.set_shape_prop(Prop::Dashed(i == 1));
                }
            }
        }
        if kind.or(tool.kind()) == Some(Kind::Badge) {
            let v = shape.as_ref().map_or(self.ed.badge_size, |s| round_int(2.0 * s.r_or_15()));
            if let Some(v) = form.slider("Size", v, (16, 100), "") {
                self.ed.set_badge_size(v);
            }
        }
        if let Some(s) = &shape {
            if s.kind == Kind::Blur {
                if let Some(v) = form.slider("Strength", s.strength.unwrap_or(4), (1, 10), "") {
                    self.ed.set_shape_prop(Prop::Strength(v));
                }
            } else if let Some(v) = form.slider("Opacity", round_int(s.opacity.unwrap_or(1.0) * 100.0), (10, 100), "%") {
                self.ed.set_shape_prop(Prop::Opacity(v as f64 / 100.0));
            }
            let words = match s.kind {
                Kind::Text => Some(("Text", &s.text)),
                k if k.is_dashable() => Some(("Label", &s.label)),
                _ => None,
            };
            if let Some((name, now)) = words {
                let mut text = now.clone().unwrap_or_default();
                let r = form.row(name);
                crate::win::mark(form.ui.ctx(), "snap/words", r);
                if crate::form::edit_at(form.ui, tk, base, r, Id::unique("snap_insp_edit"), &mut text, if name == "Label" { "None" } else { "" }, false).changed() {
                    self.ed.inspector_text(&text);
                }
            }
        }
        // The size of a label shows once there is one.
        let labelled = shape.as_ref().is_some_and(|s| s.label_str().is_some());
        if labelled || on(|k| k == Kind::Text) {
            let v = match &shape {
                Some(s) if s.kind == Kind::Text => s.font_size,
                Some(s) => s.label_font_size,
                None => None,
            };
            if let Some(v) = form.slider("Text size", v.unwrap_or(self.ed.font_size), (10, 72), "") {
                self.ed.set_font_size(v);
            }
        }
        let ui = form.ui;
        if let Some(k) = self.ed.crop.clone() {
            if !cropping {
                ui.add_space(10.0);
                let line = self::row(ui, w, 1.0);
                ui.painter().rect_filled(line, 0.0, tk.sep);
                ui.add_space(10.0);
                let r = self::row(ui, w, label_h(ui, base) + 8.0);
                let said = text_at(ui, r, "Crop", semi(base), tk.fg);
                let size = size_text(k.w, k.h);
                if said.right() + 8.0 + adv(ui, &size, &f) <= r.right() {
                    qt_text(ui, ui.painter(), r.right(), r, Align::Max, &size, f, tk.fg_dim);
                }
                ui.add_space(4.0);
            }
            let r = self::row(ui, w, btn_h(base));
            if Btn::new(r, "uncrop", Look::Secondary, base).label("Remove Crop").tip("Show and save all of the picture again").show(ui, tk).clicked() {
                self.ed.clear_crop();
            }
        }
    }

    /// The colours: bright, dark, gray, then the last ones that are not here.
    fn colors(&mut self, ui: &mut Ui, inp: &SnapInput, w: f32, shape: Option<&Shape>) {
        let (tk, base) = (inp.tk, inp.base);
        let now = shape.map_or(self.ed.color, Shape::color_or_white);
        let r = self::row(ui, w, label_h(ui, base) + 8.0);
        let said = text_at(ui, r, "Color", reg(base), tk.fg);
        let mono = egui::FontId::monospace(small(base));
        let code = color_name(now);
        let tw = adv(ui, &code, &mono).ceil();
        if said.right() + 40.0 + tw <= r.right() {
            qt_text(ui, ui.painter(), r.right(), r, Align::Max, &code, mono, tk.fg_dim);
        }
        ui.add_space(2.0);

        const GAP: f32 = 6.0;
        let side = ((w - 7.0 * GAP) / 8.0).floor();
        let step = (w - side) / 7.0;
        let recent: Vec<String> = self.ed.recent_colors.iter().filter(|c| !PRESET_COLORS.contains(&c.as_str())).take(4).cloned().collect();
        let all = SHOWN.iter().map(|i| (PRESET_COLORS[*i].to_string(), COLOR_NAMES[*i])).chain(recent.into_iter().map(|c| (c, "Used before")));
        let area = self::row(ui, w, 3.0 * side + 2.0 * GAP);
        let mut pick = None;
        for (i, (code, name)) in all.enumerate() {
            let sr = Rect::from_min_size(area.min + Vec2::new((i % 8) as f32 * step, (i / 8) as f32 * (side + GAP)), Vec2::splat(side));
            crate::win::mark(ui.ctx(), &format!("snap/color/{code}"), sr);
            let c = parse_color(&code).unwrap_or_default();
            let resp = ui.interact(sr, Id::unique(("snap_color", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let fill = of_rgba(c);
            let p = ui.painter();
            p.rect(sr, R_SM, fill, Stroke::new(1.0, mix(tk.win_bg, tk.fg, if resp.hovered() { 0.7 } else { 0.28 })), StrokeKind::Inside);
            if c[..3] == now[..3] {
                p.rect_stroke(sr.expand(2.5), R_SM + 2.0, Stroke::new(1.5, tk.accent_ui), StrokeKind::Inside);
                let (m, k) = (sr.center(), side / 22.0);
                let ink = readable_on(fill, Color32::WHITE, 3.0);
                p.add(egui::Shape::line([Vec2::new(-4.5, 0.3), Vec2::new(-1.4, 3.4), Vec2::new(4.6, -3.4)].map(|v| m + v * k).to_vec(), Stroke::new(1.8 * k, ink)));
            }
            if resp.has_focus() {
                focus_ring(p, tk, sr.expand(1.5), R_SM);
            }
            if crate::form::tip(resp, &format!("{name}  {code}")).clicked() {
                pick = Some(c);
            }
        }
        if let Some(c) = pick {
            self.ed.set_color(c);
        }
        ui.add_space(10.0);
        let (a, b) = self::row(ui, w, btn_h(base)).split_left_right_at_fraction(0.5);
        if Btn::new(a.with_max_x(a.right() - 4.0), "custom", Look::Secondary, base).label("Custom…").tip("Mix a color, or type its code").show(ui, tk).clicked() {
            self.picker = Some(of_rgba([now[0], now[1], now[2], 255]));
            self.picker_placed = false;
            self.picker_text = None;
        }
        let armed = self.ed.eyedrop;
        if Btn::new(b.with_min_x(b.left() + 4.0), "eyedrop", Look::Secondary, base).label("Pick").icon(PIPETTE, icon_px(base)).checked(armed).tip("Take a color from the picture").show(ui, tk).clicked() {
            self.ed.set_eyedrop(!armed);
        }
    }

    // ------------------------------------------------------------ inline text

    /// `_text_input` over the canvas.
    fn text_overlay(&mut self, ui: &mut Ui, geo: &CanvasGeo, tk: &Tokens) {
        let id = Id::unique("snap_text_input");
        let Some(te) = &self.ed.text_edit else {
            self.te_seen = None;
            self.te_had_focus = false;
            return;
        };
        let key = (te.shape_idx, te.img_x.to_bits(), te.img_y.to_bits());
        if self.te_seen != Some(key) {
            self.te_seen = Some(key);
            self.te_select = true;
            self.te_need_focus = true;
            self.te_had_focus = false;
        }
        let ctx = ui.ctx().clone();
        let focused = ctx.memory(|m| m.has_focus(id));
        if self.te_had_focus && !focused && !self.te_need_focus {
            // FocusOut → `_deferred_commit_text_edit`
            self.ed.commit_text_edit();
            self.te_seen = None;
            self.te_had_focus = false;
            return;
        }
        let r = self.text_rect(&ctx, geo).unwrap();
        crate::win::mark(&ctx, "snap/text", r);
        let px = self.ed.text_edit_px();
        let te = self.ed.text_edit.as_mut().unwrap();
        let pa = ui.painter().clone();
        // The app-wide QLineEdit rule supplies the corner radius.
        // Readable on every picture: dark letters on light, and light on dark.
        let light = 0.299 * te.color[0] as f32 + 0.587 * te.color[1] as f32 + 0.114 * te.color[2] as f32 > 90.0;
        pa.rect_filled(r, TE_RADIUS, if light { Color32::from_black_alpha(120) } else { Color32::from_white_alpha(190) });
        let b = tk.focus;
        let (o, rad, st) = (r.shrink(0.5), TE_RADIUS - 0.5, Stroke::new(1.0, b));
        // Qt dashes the sides (4 on, 2 off) and keeps the corner arcs solid.
        for (a, z) in [
            (Pos2::new(o.left() + rad, o.top()), Pos2::new(o.right() - rad, o.top())),
            (Pos2::new(o.right(), o.top() + rad), Pos2::new(o.right(), o.bottom() - rad)),
            (Pos2::new(o.left() + rad, o.bottom()), Pos2::new(o.right() - rad, o.bottom())),
            (Pos2::new(o.left(), o.top() + rad), Pos2::new(o.left(), o.bottom() - rad)),
        ] {
            pa.extend(egui::Shape::dashed_line(&[a, z], st, 4.0, 2.0));
        }
        for arc in corner_arcs(o, rad) {
            pa.add(egui::Shape::line(arc, st));
        }
        let f = bld(px as f32);
        let rowh = ctx.fonts_mut(|fo| fo.row_height(&f));
        let inner = Rect::from_min_size(Pos2::new(r.left() + 7.0, r.center().y - rowh / 2.0), Vec2::new((r.width() - 14.0).max(1.0), rowh));
        let col = of_rgba([te.color[0], te.color[1], te.color[2], 255]);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(Align::Min)));
        child.set_clip_rect(r.shrink(1.0).intersect(ui.clip_rect()));
        let n = te.text.chars().count();
        child.visuals_mut().text_cursor.stroke = Stroke::new(1.0, col);
        child.add(
            egui::TextEdit::singleline(&mut te.text)
                .id(id)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(f)
                .text_color(col)
                .desired_width(inner.width()),
        );
        if self.te_select {
            // `setFocus` + `selectAll`
            self.te_select = false;
            let mut st = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
            st.store(&ctx, id);
        }
        if self.te_need_focus {
            ctx.memory_mut(|m| m.request_focus(id));
            let busy = ctx.input(|i| i.pointer.any_down() || i.pointer.any_released());
            if focused && !busy {
                self.te_need_focus = false;
                self.te_had_focus = true;
            }
            ctx.request_repaint();
        } else if focused {
            self.te_had_focus = true;
        }
    }

    // ------------------------------------------------------------ modals

    fn modal_frame(&self, ctx: &egui::Context, tk: &Tokens, id: Id, client: Vec2, title: &str, placed: bool) -> egui::Window<'static> {
        let size = crate::win::fit(ctx, client + Vec2::new(2.0, TITLE_H + self.title_fix + 2.0));
        crate::win::activate(ctx, egui::Order::Foreground, id, true);
        let mut win = crate::win::framed(ctx, id, title, tk.win_bg)
            .order(egui::Order::Foreground)
            .default_size(size)
            .min_size(size.min(Vec2::new(300.0, 240.0)));
        if !placed {
            win = crate::win::opening(ctx, egui::Order::Foreground, id, &format!("box {title}"), self.win_rect, size).apply(win);
        }
        win
    }

    #[cfg(test)]
    pub fn test_open_box(&mut self, which: &str) {
        match which {
            "error" => self.error = Some("Could not save the picture to\n/tmp/a.png\n\nPermission denied (os error 13)".into()),
            "closing" => self.closing = true,
            "color" => {
                self.picker = Some(of_rgba(self.ed.color));
                self.picker_placed = false;
            }
            _ => {
                self.shortcuts_open = true;
                self.sc_placed = false;
            }
        }
    }

    fn shortcuts_window(&mut self, ctx: &egui::Context, inp: &SnapInput) {
        let (tk, base) = (inp.tk, inp.base);
        const GAP: f32 = 36.0;
        const AFTER: f32 = 12.0;
        let probe = Ui::new(ctx.clone(), Id::unique("snap_keys_measure"), egui::UiBuilder::new().invisible());
        let line = qt_line_h(&probe, base);
        let (pitch, head_h) = (line + 8.0, line + 14.0);
        // Of each column: its keys, all of it, its height.
        let cols = [&SHORTCUTS[..2], &SHORTCUTS[2..]].map(|side| {
            let rows = || side.iter().flat_map(|s| s.1);
            let keys = (rows().map(|r| keys_w(&probe, base, r.0)).fold(0.0, f32::max) + 14.0).round();
            let w = (keys + rows().map(|r| adv(&probe, r.1, &reg(base))).fold(0.0, f32::max)).ceil() + 2.0;
            (side, keys, w, side.iter().map(|s| head_h + s.1.len() as f32 * pitch + AFTER).sum::<f32>())
        });
        drop(probe);
        let need = Vec2::new(40.0 + cols[0].2 + GAP + cols[1].2, 12.0 + cols[0].3.max(cols[1].3) + 4.0);
        let mut open = true;
        let id = Id::unique("snapshot_shortcuts");
        self.modal_frame(ctx, tk, id, need, "Snapshot Editor Shortcuts", self.sc_placed).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let c = crate::win::title(ui, "Snapshot Editor Shortcuts", &mut open);
            if std::env::var_os("BTF_VIEWER_TEST_SNAPSHOT").is_some() {
                eprintln!("SHORTCUTS_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            scrolling(ui, tk, c, need, |ui, r| {
                let mut x = r.left() + 20.0;
                for (side, keys, w, _) in cols {
                    let mut y = r.top() + 12.0;
                    for (name, rows) in side {
                        let head = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, head_h));
                        text_at(ui, head, name, bld(base), tk.fg);
                        ui.painter().hline(head.x_range(), head.bottom() - 2.0, Stroke::new(1.0, tk.sep));
                        y = head.bottom() + 2.0;
                        for (k, what) in *rows {
                            let at = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, pitch));
                            paint_keys(ui, tk, base, at, k);
                            text_at(ui, at.with_min_x(x + keys), what, reg(base), tk.fg);
                            y += pitch;
                        }
                        y += AFTER - 2.0;
                    }
                    x += w + GAP;
                }
            });
            ui.allocate_rect(c, Sense::hover());
        });
        self.sc_placed = true;
        if !open {
            self.shortcuts_open = false;
        }
    }

    /// `QColorDialog.getColor`: mixes a colour, or takes its code.
    fn picker_window(&mut self, ctx: &egui::Context, inp: &SnapInput, enter: bool) {
        let Some(mut col) = self.picker else {
            return;
        };
        let (tk, base) = (inp.tk, inp.base);
        const MIXER_H: f32 = 208.0;
        let button_w = {
            let probe = Ui::new(ctx.clone(), Id::unique("snap_picker_measure"), egui::UiBuilder::new().invisible());
            Btn::width(&probe, base, Look::Secondary, "Cancel", false).max(Btn::width(&probe, base, Look::Primary, "Use Color", false))
        };
        let w = (2.0 * button_w + 8.0).max(280.0);
        let field_h = control_h(base);
        let client = Vec2::new(w + 40.0, 16.0 + MIXER_H + 14.0 + field_h + 18.0 + btn_h(base) + 16.0);
        let id = Id::unique("snapshot_picker");
        let mut open = true;
        let mut done: Option<bool> = None;
        self.modal_frame(ctx, tk, id, client, "Pick a Color", self.picker_placed).show(ctx, |ui| {
            let c = crate::win::title(ui, "Pick a Color", &mut open);
            scrolling(ui, tk, c, client - Vec2::splat(8.0), |ui, r| {
                let x = r.left() + 20.0;
                let top = Rect::from_min_size(Pos2::new(x, r.top() + 16.0), Vec2::new(w, MIXER_H));
                if crate::form::mixer_at(ui, tk, top, tk.win_bg, Id::unique("snap_mixer"), &mut col) {
                    self.picker_text = None;
                }
                let row = Rect::from_min_size(Pos2::new(x, top.bottom() + 14.0), Vec2::new(w, field_h));
                let sw = row.with_max_x(row.left() + field_h * 1.6);
                ui.painter().rect(sw, R_MD, col, Stroke::new(1.0, mix(tk.win_bg, tk.fg, 0.3)), StrokeKind::Inside);
                let mut text = self.picker_text.clone().unwrap_or_else(|| color_name([col.r(), col.g(), col.b(), 255]));
                let field = row.with_min_x(sw.right() + 10.0);
                crate::win::mark(ui.ctx(), "snap/code", field);
                if crate::form::edit_at(ui, tk, base, field, Id::unique("snap_code"), &mut text, "#1e90ff", false).changed() {
                    if let Some(c) = parse_color(&format!("#{}", text.trim().trim_start_matches('#'))) {
                        col = of_rgba([c[0], c[1], c[2], 255]);
                    }
                    self.picker_text = Some(text);
                }
                let (h, by) = (btn_h(base), row.bottom() + 18.0);
                let bw = (w - 8.0) / 2.0;
                if Btn::new(Rect::from_min_size(Pos2::new(x, by), Vec2::new(bw, h)), "picker_cancel", Look::Secondary, base).label("Cancel").show(ui, tk).clicked() {
                    done = Some(false);
                }
                if Btn::new(Rect::from_min_size(Pos2::new(x + bw + 8.0, by), Vec2::new(bw, h)), "picker_ok", Look::Primary, base).label("Use Color").show(ui, tk).clicked() {
                    done = Some(true);
                }
            });
            ui.allocate_rect(c, Sense::hover());
        });
        self.picker_placed = true;
        self.picker = Some(col);
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = Some(false);
        } else if enter {
            done = done.or(Some(true));
        }
        if let Some(ok) = done {
            self.picker = None;
            self.picker_text = None;
            if ok {
                self.ed.set_color([col.r(), col.g(), col.b(), 255]);
            }
        }
    }

    /// The boxes with a message.
    fn boxes(&mut self, ctx: &egui::Context, inp: &SnapInput, enter: bool) {
        let width = (inp.base * 26.0 + 60.0).max(380.0);
        if let Some(msg) = self.error.clone() {
            let (mut open, mut done) = (true, enter);
            crate::win::dialog(ctx, Id::unique("snapshot_error"), "Not Saved", &mut open, width, self.win_rect, |ui| {
                crate::win::body(ui, |ui| {
                    ui.add(egui::Label::new(&msg).wrap());
                });
                done |= crate::win::buttons(ui, &[], "OK").is_some();
            });
            if done || !open {
                self.error = None;
            }
        }
        if self.closing {
            let mut open = true;
            let mut pick = None;
            crate::win::dialog(ctx, Id::unique("snapshot_closing"), "Discard the Annotations?", &mut open, width, self.win_rect, |ui| {
                crate::win::body(ui, |ui| {
                    ui.add(egui::Label::new("They are neither saved nor copied, and are lost when this window closes.").wrap());
                });
                pick = crate::win::buttons(ui, &["Discard"], "Keep Editing");
            });
            if pick == Some(0) {
                self.open = false;
            }
            if pick.is_some() || !open || enter {
                self.closing = false;
            }
        }
    }
}

/// A line of the panel, `h` high: allocates it and returns the part between
/// the margins.
fn row(ui: &mut Ui, w: f32, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    Rect::from_min_size(Pos2::new(r.left() + PAD, r.top()), Vec2::new(w, h))
}

/// Settings one below the other, with their names in a column.
struct Form<'a> {
    ui: &'a mut Ui,
    tk: &'a Tokens,
    base: f32,
    w: f32,
    /// The width of the names.
    col: f32,
    slider: &'a mut Option<(&'static str, f32)>,
}

impl Form<'_> {
    /// The room for the setting `name`.
    fn row(&mut self, name: &str) -> Rect {
        let r = row(self.ui, self.w, control_h(self.base) + 2.0);
        self.ui.add_space(6.0);
        text_at(self.ui, r, name, reg(self.base), self.tk.fg);
        r.with_min_x(r.left() + self.col)
    }

    /// Returns the new value, also while it is dragged.
    fn slider(&mut self, name: &'static str, value: i64, (min, max): (i64, i64), unit: &str) -> Option<i64> {
        let r = self.row(name);
        crate::win::mark(self.ui.ctx(), &format!("snap/{name}"), r);
        let f = reg(self.base);
        let vw = adv(self.ui, "100%", &f).ceil() + 2.0;
        let mut at = self.slider.filter(|s| s.0 == name).map(|s| s.1);
        let was = at;
        // Up to the names: the knob has its own margin.
        let track = r.with_min_x(r.left() - 8.0).with_max_x(r.right() - vw - 2.0);
        let v = crate::form::slider_at(self.ui, self.tk, track, Id::unique(("snap_slider", name)), value as f32, &mut at, (min as f32, max as f32));
        if at.is_some() || was.is_some() {
            *self.slider = at.map(|v| (name, v));
        }
        let v = v.or(at).map_or(value, |v| v as i64);
        qt_text(self.ui, self.ui.painter(), r.right(), r, Align::Max, &format!("{v}{unit}"), f, self.tk.fg);
        (v != value).then_some(v)
    }
}

/// The size of small texts.
fn small(base: f32) -> f32 {
    (base * 0.92).round()
}

/// The four corner arcs of a rounded rectangle.
fn corner_arcs(r: Rect, rad: f32) -> [Vec<Pos2>; 4] {
    let quarter = std::f32::consts::FRAC_PI_2;
    let c = [
        Pos2::new(r.right() - rad, r.top() + rad),
        Pos2::new(r.right() - rad, r.bottom() - rad),
        Pos2::new(r.left() + rad, r.bottom() - rad),
        Pos2::new(r.left() + rad, r.top() + rad),
    ];
    std::array::from_fn(|k| (0..=8).map(|i| c[k] + rad * Vec2::angled(quarter * (k as f32 - 1.0 + i as f32 / 8.0))).collect())
}

/// A line before these tools.
const RAIL_SEPS: [usize; 3] = [1, 6, 9];

fn tool_name(t: Tool) -> &'static str {
    match t {
        Tool::Select => "Select",
        Tool::Arrow => "Arrow",
        Tool::DblArrow => "Double arrow",
        Tool::Line => "Line",
        Tool::Rect => "Rectangle",
        Tool::Circle => "Ellipse",
        Tool::Text => "Text",
        Tool::Highlight => "Highlighter",
        Tool::Badge => "Number",
        Tool::Blur => "Blur",
        Tool::Crop => "Crop",
    }
}

fn tool_key(t: Tool) -> char {
    ('A'..='Z').find(|c| Tool::for_key(*c) == Some(t)).unwrap_or(' ')
}

type Icon = (&'static str, &'static str);

/// Icons drawn with one thin line.
macro_rules! line_icon {
    ($name:ident, $id:literal, $d:literal $(, $more:literal)?) => {
        const $name: Icon = ($id, concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d=""#, $d, r#""/>"# $(, $more)?));
    };
}

line_icon!(ARROW, "snap2_arrow", "M2.8 13.2 13 3M6.8 2.8h6.4v6.4");
line_icon!(DOUBLE_ARROW, "snap2_double", "M3 13 13 3M8.4 2.8h4.8v4.8M7.6 13.2H2.8V8.4");
line_icon!(LINE, "snap2_line", "M2.8 13.2 13.2 2.8");
line_icon!(RECT, "snap2_rect", "M3.6 3h8.8a1.6 1.6 0 0 1 1.6 1.6v6.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 11.4V4.6A1.6 1.6 0 0 1 3.6 3z");
line_icon!(ELLIPSE, "snap2_ellipse", "M14 8a6 5 0 0 1-12 0 6 5 0 0 1 12 0z");
line_icon!(BLUR, "snap2_blur", "M3.6 2h8.8A1.6 1.6 0 0 1 14 3.6v8.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 12.4V3.6A1.6 1.6 0 0 1 3.6 2z", r#"<path fill="currentColor" d="M4.4 4.4h2.4v2.4H4.4zM9.2 4.4h2.4v2.4H9.2zM6.8 6.8h2.4v2.4H6.8zM4.4 9.2h2.4v2.4H4.4zM9.2 9.2h2.4v2.4H9.2z"/>"#);
line_icon!(UNDO, "snap2_undo", "M5.6 3 2.6 6l3 3M2.8 6h6.6a3.7 3.7 0 0 1 0 7.4H6");
line_icon!(REDO, "snap2_redo", "M10.4 3l3 3-3 3M13.2 6H6.6a3.7 3.7 0 0 0 0 7.4H10");
line_icon!(TRASH, "snap2_trash", "M2.8 4.2h10.4M6.2 4V2.6h3.6V4M4.2 4.4l.6 9h6.4l.6-9M6.8 7v3.8M9.2 7v3.8");
line_icon!(HELP, "snap2_help", "M14.2 8A6.2 6.2 0 1 1 1.8 8a6.2 6.2 0 0 1 12.4 0zM6.2 6.4a1.8 1.8 0 1 1 2.6 1.6c-.6.3-.8.6-.8 1.2M8 11.4v.1");
line_icon!(DUPLICATE, "snap2_duplicate", "M6.9 5.5h5.2a1.4 1.4 0 0 1 1.4 1.4v5.2a1.4 1.4 0 0 1-1.4 1.4H6.9a1.4 1.4 0 0 1-1.4-1.4V6.9a1.4 1.4 0 0 1 1.4-1.4zM3.4 10.4a1.3 1.3 0 0 1-.9-1.2V3.9a1.4 1.4 0 0 1 1.4-1.4h5.3c.6 0 1 .4 1.2.9");
line_icon!(PIPETTE, "snap2_pipette", "M10.4 2.6a2.1 2.1 0 0 1 3 3L6.6 12.4l-3.4.9.8-3.4zM8.6 4.2l3.2 3.2");
line_icon!(TO_BACK, "snap2_to_back", "M8 2.2v7.6M4.8 6.8 8 10l3.2-3.2M3 13.4h10");
line_icon!(BACKWARD, "snap2_backward", "M8 2.8v10M4.2 9.2 8 13l3.8-3.8");
line_icon!(FORWARD, "snap2_forward", "M8 13.2v-10M4.2 6.8 8 3l3.8 3.8");
line_icon!(TO_FRONT, "snap2_to_front", "M8 13.8V6.2M4.8 9.2 8 6l3.2 3.2M3 2.6h10");

fn tool_icon(t: Tool) -> Icon {
    match t {
        Tool::Select => ("snap_select", icons::IC_SNAP_SELECT),
        Tool::Arrow => ARROW,
        Tool::DblArrow => DOUBLE_ARROW,
        Tool::Line => LINE,
        Tool::Rect => RECT,
        Tool::Circle => ELLIPSE,
        Tool::Text => ("snap_text", icons::IC_SNAP_TEXT),
        Tool::Highlight => ("snap_highlight", icons::IC_SNAP_HIGHLIGHT),
        Tool::Badge => ("snap_badge", icons::IC_SNAP_BADGE),
        Tool::Blur => BLUR,
        Tool::Crop => ("snap_crop", icons::IC_SNAP_CROP),
    }
}

/// The order in which the panel shows `PRESET_COLORS`: a row of bright ones,
/// a row of dark ones, half a row of grays.
const SHOWN: [usize; 20] = [0, 1, 2, 3, 4, 5, 6, 7, 13, 14, 15, 16, 17, 18, 19, 12, 8, 9, 10, 11];
/// What `PRESET_COLORS` are called.
const COLOR_NAMES: [&str; 20] = [
    "Red", "Orange", "Yellow", "Green", "Sky blue", "Blue", "Purple", "Pink", "White", "Light gray", "Gray", "Dark gray", "Black", "Dark red", "Brown", "Olive", "Dark green", "Petrol", "Navy",
    "Violet",
];

fn map_key(k: egui::Key) -> Option<Key> {
    use egui::Key as E;
    Some(match k {
        E::Escape => Key::Escape,
        E::Questionmark => Key::Question,
        E::Space => Key::Space,
        E::Delete => Key::Delete,
        E::Backspace => Key::Backspace,
        E::ArrowLeft => Key::Left,
        E::ArrowRight => Key::Right,
        E::ArrowUp => Key::Up,
        E::ArrowDown => Key::Down,
        E::OpenBracket => Key::BracketLeft,
        E::CloseBracket => Key::BracketRight,
        E::Num0 => Key::Digit(0),
        E::Num1 => Key::Digit(1),
        E::Num2 => Key::Digit(2),
        E::Num3 => Key::Digit(3),
        E::Num4 => Key::Digit(4),
        E::Num5 => Key::Digit(5),
        E::Num6 => Key::Digit(6),
        E::Num7 => Key::Digit(7),
        E::Num8 => Key::Digit(8),
        E::Num9 => Key::Digit(9),
        k => {
            let n = k.name();
            let c = n.chars().next()?;
            if n.len() == 1 && c.is_ascii_alphabetic() {
                Key::Letter(c)
            } else {
                return None;
            }
        }
    })
}

/// The dialog's opening size: in the golden ratio, and with room for the whole
/// image where the screen has it.
fn golden_size(ed: &Editor, avail: Vec2, base: f32) -> Vec2 {
    const PHI: f64 = 1.618;
    let w0 = ed.disp_w as f64 + (rail_w(base) + panel_w(base, f32::MAX) + 2.0 * MAT) as f64;
    let h0 = ed.disp_h as f64 + (toolbar_h(base) + botbar_h(base) + 2.0 * MAT) as f64;
    let (mut gw, mut gh) = if w0 >= h0 * PHI { (w0, w0 / PHI) } else { (h0 * PHI, h0) };
    let max_w = (avail.x as f64 - 40.0).min(1600.0);
    let max_h = (avail.y as f64 - 80.0).min(1000.0);
    if gw > max_w {
        gw = max_w;
        gh = h0.max(gw / PHI);
    }
    if gh > max_h {
        gh = max_h;
        gw = w0.max(gh * PHI).min(max_w);
    }
    // Room for the settings of a shape also around a small picture.
    gw = gw.max(760.0f64.min(max_w));
    gh = gh.max(560.0f64.min(max_h));
    Vec2::new(round_int(gw) as f32, round_int(gh) as f32)
}

type Keys = &'static [(&'static str, &'static str)];

/// The groups of the `?` window: two at the left, two at the right.
const SHORTCUTS: [(&str, Keys); 4] = [
    (
        "Tools",
        &[
            ("V", "Select"),
            ("A / D", "Arrow, double arrow"),
            ("L", "Line"),
            ("R / O", "Rectangle, ellipse"),
            ("T", "Text"),
            ("H", "Highlighter"),
            ("S", "Number"),
            ("B", "Blur"),
            ("C", "Crop"),
            ("0 … 9", "Thickness, 0 is 10"),
            ("Esc", "Deselect, then back to Select"),
        ],
    ),
    ("View", &[("Ctrl++ / Ctrl+-", "Zoom in, out"), ("Ctrl+0", "Show all of the picture"), ("Ctrl+wheel or pinch", "Zoom at the pointer"), ("Space + drag", "Move the picture, with any tool")]),
    (
        "Edit",
        &[
            ("Ctrl+C", "Copy the picture"),
            ("Ctrl+S", "Save the picture"),
            ("Ctrl+Z", "Undo"),
            ("Ctrl+Shift+Z", "Redo"),
            ("Ctrl+D", "Duplicate the shape"),
            ("Delete", "Delete the shape, or the crop"),
            ("← / → / ↑ / ↓", "Move the shape by 1 pixel"),
            ("Shift+arrow key", "Move it by 10 pixels"),
            ("[ / ]", "Send backward, bring forward"),
        ],
    ),
    ("Mouse", &[("Shift + drag", "Square, circle, line at 45°"), ("Ctrl + drag", "Drag a copy of the shape"), ("Double-click", "Edit a text, or label a shape"), ("Right-click", "Menu of the shape")]),
];

#[cfg(test)]
mod tests {
    //! Drive the dialog through real egui input (no window): the model has
    //! its own parity suite (`tools/snapshot_parity.sh`), these cover the
    //! mouse / keyboard / focus plumbing around it.
    use super::*;
    use egui::{Event, Modifiers, PointerButton};

    struct H {
        ctx: egui::Context,
        ed: SnapshotEditor,
        tk: Tokens,
        t: f64,
    }

    impl H {
        fn new() -> H {
            let ctx = egui::Context::default();
            crate::fonts::install(&ctx);
            let tk = crate::theme::tokens(true);
            crate::theme::apply_visuals(&ctx, &tk, 11.0);
            let img = Image { w: 640, h: 480, px: [90u8, 120, 60, 255].repeat(640 * 480) };
            let mut ed = SnapshotEditor::new(img, 1.0, Vec2::new(1400.0, 900.0));
            ed.ed.set_fit_scale(1.0);
            ed.test_size = Some(Vec2::new(1100.0, 700.0));
            let mut h = H { ctx, ed, tk, t: 0.0 };
            for _ in 0..4 {
                h.step(vec![]);
            }
            h
        }

        fn step_mod(&mut self, mut events: Vec<Event>, modifiers: Modifiers) {
            self.t += 0.05;
            events.insert(0, Event::ModifiersChanged(modifiers));
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 900.0))),
                time: Some(self.t),
                events,
                focused: true,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let mut out = ctx.run_pass(raw, |ctx| {
                let inp = SnapInput { tk: &self.tk, base: 13.0 };
                if self.ed.open {
                    self.ed.show(ctx, &inp);
                }
            });
            out.textures_delta.clear(); // nothing is painted
        }

        fn step(&mut self, events: Vec<Event>) {
            self.step_mod(events, Modifiers::NONE);
        }

        fn key_mod(&mut self, key: egui::Key, m: Modifiers) {
            let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
            self.step_mod(vec![ev(true)], m);
            self.step_mod(vec![ev(false)], m);
        }

        fn key(&mut self, key: egui::Key) {
            self.key_mod(key, Modifiers::NONE);
        }

        /// Type text the way winit reports it: key events plus text events.
        fn typed(&mut self, s: &str) {
            for ch in s.chars() {
                let mut evs = vec![];
                if let Some(key) = egui::Key::from_name(&ch.to_ascii_uppercase().to_string()) {
                    evs.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
                }
                evs.push(Event::Text(ch.to_string()));
                self.step(evs);
            }
        }

        fn at(&self, x: f32, y: f32) -> Pos2 {
            self.canvas().min + Vec2::new(x, y)
        }

        fn button(pos: Pos2, pressed: bool) -> Event {
            Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
        }

        fn click(&mut self, pos: Pos2) {
            self.step(vec![Event::PointerMoved(pos)]);
            self.step(vec![Self::button(pos, true)]);
            self.step(vec![Self::button(pos, false)]);
        }

        fn drag(&mut self, a: Pos2, b: Pos2) {
            self.step(vec![Event::PointerMoved(a)]);
            self.step(vec![Self::button(a, true)]);
            for i in 1..=4 {
                self.step(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 4.0))]);
            }
            self.step(vec![Self::button(b, false)]);
        }

        fn rest(&mut self) {
            // Past the double-click interval.
            self.t += 1.0;
            self.step(vec![]);
        }

        /// Where the control `name` is.
        fn spot(&self, name: &str) -> Rect {
            crate::win::marked(&self.ctx, &format!("snap/{name}")).unwrap_or_else(|| panic!("no {name}"))
        }

        fn press(&mut self, name: &str) {
            let at = self.spot(name).center();
            self.click(at);
            self.step(vec![]);
        }

        fn canvas(&self) -> Rect {
            self.ed.seen.unwrap().1
        }

        /// Draw a rectangle and select it with the Select tool.
        fn rect_selected(&mut self) {
            self.key(egui::Key::R);
            let (a, b) = (self.at(100.0, 60.0), self.at(300.0, 160.0));
            self.drag(a, b);
            self.key(egui::Key::V);
            self.rest();
            let edge = self.at(150.0, 60.0);
            self.click(edge);
            self.rest();
        }
    }

    const CMD: Modifiers = Modifiers { alt: false, ctrl: false, shift: false, mac_cmd: true, command: true };

    #[test]
    fn opens_with_the_canvas_centred() {
        let h = H::new();
        let c = h.canvas();
        assert_eq!(c.size(), Vec2::new(640.0, 480.0));
        assert!(h.ed.open && !h.ed.shortcuts_open);
        assert_eq!(h.ed.scroll, Vec2::ZERO);
    }

    #[test]
    fn shortcut_then_drag_draws_a_shape_and_undo_redo() {
        let mut h = H::new();
        h.key(egui::Key::A);
        assert_eq!(h.ed.ed.tool, Tool::Arrow);
        let (a, b) = (h.at(50.0, 50.0), h.at(250.0, 150.0));
        h.drag(a, b);
        assert_eq!(h.ed.ed.shapes.len(), 1);
        assert_eq!(h.ed.ed.shapes[0].kind, Kind::Arrow);
        h.key_mod(egui::Key::Z, CMD);
        assert_eq!(h.ed.ed.shapes.len(), 0);
        h.key_mod(egui::Key::Z, CMD | Modifiers::SHIFT);
        assert_eq!(h.ed.ed.shapes.len(), 1);
    }

    #[test]
    fn typing_text_is_not_taken_as_shortcuts() {
        let mut h = H::new();
        h.key(egui::Key::T);
        let p = h.at(120.0, 90.0);
        h.click(p);
        h.step(vec![]);
        assert!(h.ed.ed.text_edit_active());
        // Replaces the selected placeholder; "a", "v", "?" are shortcuts elsewhere.
        h.typed("vac");
        assert_eq!(h.ed.ed.text_edit.as_ref().unwrap().text, "vac");
        assert_eq!(h.ed.ed.tool, Tool::Text);
        h.key(egui::Key::Enter);
        assert!(!h.ed.ed.text_edit_active());
        assert_eq!(h.ed.ed.shapes.len(), 1);
        assert_eq!(h.ed.ed.shapes[0].text.as_deref(), Some("vac"));
        assert!(h.ed.open);
    }

    #[test]
    fn escape_cancels_text_and_keeps_the_dialog() {
        let mut h = H::new();
        h.key(egui::Key::T);
        let p = h.at(120.0, 90.0);
        h.click(p);
        h.step(vec![]);
        h.typed("x");
        h.key(egui::Key::Escape);
        assert!(!h.ed.ed.text_edit_active());
        assert_eq!(h.ed.ed.shapes.len(), 0);
        assert!(h.ed.open);
    }

    #[test]
    fn clicking_a_toolbar_button_commits_the_open_text() {
        let mut h = H::new();
        h.key(egui::Key::T);
        let p = h.at(120.0, 90.0);
        h.click(p);
        h.step(vec![]);
        h.typed("note");
        h.press("tool/select");
        h.step(vec![]);
        assert_eq!(h.ed.ed.tool, Tool::Select);
        assert!(!h.ed.ed.text_edit_active());
        assert_eq!(h.ed.ed.shapes[0].text.as_deref(), Some("note"));
    }

    #[test]
    fn double_click_edits_a_text_shape() {
        let mut h = H::new();
        h.key(egui::Key::T);
        let p = h.at(120.0, 90.0);
        h.click(p);
        h.step(vec![]);
        h.typed("abcdef");
        h.key(egui::Key::Enter);
        h.key(egui::Key::V);
        h.rest();
        let q = h.at(135.0, 90.0);
        h.click(q);
        h.click(q);
        h.step(vec![]);
        assert!(h.ed.ed.text_edit_active());
        assert_eq!(h.ed.ed.text_edit.as_ref().unwrap().text, "abcdef");
    }

    #[test]
    fn the_panel_edits_the_shape() {
        let mut h = H::new();
        h.rect_selected();
        assert_eq!(h.ed.ed.selected, 0);
        // A blank part of it: the shape stays as it is, and selected.
        let r = h.spot("panel");
        h.click(r.left_bottom() + Vec2::new(40.0, -6.0));
        assert_eq!((h.ed.ed.selected, h.ed.ed.shapes.len()), (0, 1));
        let r = h.spot("dash");
        h.click(Pos2::new(r.right() - 20.0, r.center().y));
        assert!(h.ed.ed.shapes[0].is_dashed() && h.ed.ed.dashed, "also for the next ones");
        h.press("color/#44cc44");
        assert_eq!((h.ed.ed.shapes[0].color, h.ed.ed.color), (parse_color("#44cc44"), [0x44, 0xcc, 0x44, 255]));
        h.press("duplicate");
        assert_eq!((h.ed.ed.shapes.len(), h.ed.ed.selected), (2, 1));
        h.press("back");
        assert_eq!(h.ed.ed.selected, 0);
        h.press("delete");
        assert_eq!((h.ed.ed.shapes.len(), h.ed.ed.selected), (1, -1));
    }

    #[test]
    fn a_new_shape_shows_its_settings_at_once() {
        let mut h = H::new();
        h.press("tool/line");
        assert!(crate::win::marked(&h.ctx, "snap/delete").is_none());
        let (a, b) = (h.at(50.0, 50.0), h.at(250.0, 150.0));
        h.drag(a, b);
        h.step(vec![]);
        h.press("delete");
        assert!(h.ed.ed.shapes.is_empty());
        // Set before: the next ones have it.
        h.press("color/#4466ff");
        let r = h.spot("Thickness");
        h.click(Pos2::new(r.left() + 1.0, r.center().y));
        h.rest();
        h.drag(a, b);
        assert_eq!((h.ed.ed.shapes[0].color, h.ed.ed.shapes[0].width), (parse_color("#4466ff"), Some(1)));
    }

    #[test]
    fn the_label_field_takes_letters() {
        let mut h = H::new();
        h.rect_selected();
        h.press("words");
        h.typed("tab");
        assert_eq!(h.ed.ed.shapes[0].label.as_deref(), Some("tab"));
        assert_eq!(h.ed.ed.tool, Tool::Select);
        // Esc leaves the field only.
        h.key(egui::Key::Escape);
        assert_eq!((h.ed.ed.selected, h.ed.open), (0, true));
        h.key(egui::Key::T);
        assert_eq!(h.ed.ed.tool, Tool::Text);
    }

    #[test]
    fn a_slider_drags_and_its_keys_do_not_move_the_shape() {
        let mut h = H::new();
        h.rect_selected();
        let r = h.spot("Thickness");
        h.drag(Pos2::new(r.left() + 10.0, r.center().y), Pos2::new(r.right() - 4.0, r.center().y));
        assert_eq!(h.ed.ed.shapes[0].width, Some(20));
        let x = h.ed.ed.shapes[0].x;
        h.key(egui::Key::ArrowLeft);
        h.step(vec![]);
        assert_eq!((h.ed.ed.shapes[0].width, h.ed.ed.shapes[0].x), (Some(19), x));
        // Back on the picture, they do.
        h.rest();
        let at = h.at(150.0, 60.0);
        h.click(at);
        h.key(egui::Key::ArrowRight);
        assert_eq!(h.ed.ed.shapes[0].x, x + 1.0);
    }

    #[test]
    fn closing_asks_before_annotations_are_lost() {
        let mut h = H::new();
        h.rect_selected();
        h.key(egui::Key::Escape); // deselects
        h.key(egui::Key::Escape);
        assert!(h.ed.open && h.ed.closing);
        h.step(vec![]);
        h.key(egui::Key::Escape);
        assert!(h.ed.open && !h.ed.closing);
        // Copied: nothing is lost.
        h.step(vec![Event::Copy]);
        assert!(h.ed.toast.is_some());
        h.key(egui::Key::Escape);
        assert!(!h.ed.open);
        // Nor is it with nothing drawn.
        let mut h = H::new();
        h.press("close");
        assert!(!h.ed.open);
    }

    #[test]
    fn enter_on_a_button_opens_its_box() {
        let focus = |h: &mut H, name: &str| {
            let id = Btn::id(name);
            h.ctx.memory_mut(|m| m.request_focus(id));
            h.step(vec![]);
            assert!(h.ctx.memory(|m| m.has_focus(id)), "{name}");
        };
        let mut h = H::new();
        h.rect_selected();
        focus(&mut h, "custom");
        h.key(egui::Key::Enter);
        assert!(h.ed.picker.is_some());
        h.key(egui::Key::Escape);
        assert!(h.ed.picker.is_none() && h.ed.open);
        focus(&mut h, "close");
        h.key(egui::Key::Enter);
        assert!(h.ed.closing && h.ed.open);
        h.key(egui::Key::Enter);
        assert!(!h.ed.closing && h.ed.open, "goes on editing");
        focus(&mut h, "save");
        crate::outside::SAVE_AS.set(Some("/nonexistent-dir/x.png".into()));
        h.key(egui::Key::Enter);
        assert!(h.ed.error.is_some());
        h.key(egui::Key::Enter);
        assert!(h.ed.error.is_none());
    }

    #[test]
    fn a_drag_ends_with_the_button_whatever_opens() {
        let mut h = H::new();
        h.rect_selected();
        let (edge, to) = (h.at(150.0, 60.0), h.at(180.0, 90.0));
        let right = |pressed| Event::PointerButton { pos: to, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        for keys in [false, true] {
            h.step(vec![Event::PointerMoved(edge)]);
            h.step(vec![H::button(edge, true)]);
            h.step(vec![Event::PointerMoved(to)]);
            if keys {
                h.key(egui::Key::Questionmark);
                assert!(h.ed.shortcuts_open);
            } else {
                h.step(vec![right(true)]);
                h.step(vec![right(false)]);
                assert!(!egui::Popup::is_any_open(&h.ctx));
            }
            h.step(vec![H::button(to, false)]);
            assert!(!h.ed.pressed);
            h.ed.shortcuts_open = false;
            h.step(vec![]);
            let was = h.ed.ed.shapes.clone();
            h.step(vec![Event::PointerMoved(to + Vec2::splat(60.0))]);
            assert_eq!(h.ed.ed.shapes, was, "moves without the button");
            h.ed.ed.undo();
            h.rest();
        }
    }

    /// With its tool still on, a number that is there can be moved.
    #[test]
    fn a_number_is_dragged_right_after_it_is_placed() {
        let mut h = H::new();
        h.press("tool/badge");
        let (a, b) = (h.at(100.0, 100.0), h.at(260.0, 180.0));
        h.click(a);
        h.step(vec![Event::PointerMoved(a + Vec2::new(4.0, 3.0))]);
        assert_eq!(h.ed.ed.cursor, Cursor::SizeAll);
        h.rest();
        h.drag(a, b);
        let at = |h: &H, i: usize| (h.ed.ed.shapes[i].x as f32 * h.ed.ed.scale as f32, h.ed.ed.shapes[i].y as f32 * h.ed.ed.scale as f32);
        assert_eq!(h.ed.ed.shapes.len(), 1);
        assert!((at(&h, 0).0 - 260.0).abs() < 1.5 && (at(&h, 0).1 - 180.0).abs() < 1.5, "{:?}", at(&h, 0));
        assert_eq!(h.ed.ed.tool, Tool::Badge);
        h.rest();
        h.click(a);
        assert_eq!(h.ed.ed.shapes.len(), 2, "the next one goes where there is none");
    }

    #[test]
    fn a_number_has_a_size() {
        let mut h = H::new();
        let slide = |h: &mut H, part: f32| {
            let r = h.spot("Size");
            // The knob's way ends before the value.
            let (y, x0, x1) = (r.center().y, r.left(), r.right() - 60.0);
            h.click(Pos2::new(x0 + (x1 - x0) * part, y));
            h.step(vec![]);
        };
        let r = |h: &H, i: usize| h.ed.ed.shapes[i].r_or_15();
        h.press("tool/badge");
        let (a, b, c) = (h.at(100.0, 100.0), h.at(300.0, 100.0), h.at(300.0, 300.0));
        h.click(a);
        assert_eq!(r(&h, 0), 15.0, "as it was");
        // The one just placed, and the next.
        slide(&mut h, 0.5);
        let large = r(&h, 0);
        assert!(large > 20.0 && large < 40.0, "{large}");
        h.rest();
        h.click(b);
        assert_eq!((h.ed.ed.shapes.len(), r(&h, 1)), (2, large));
        // One of two: the other stays, and undo takes one step back.
        h.rest();
        slide(&mut h, 0.0);
        assert_eq!((r(&h, 0), r(&h, 1)), (large, 8.0));
        h.rest();
        h.key_mod(egui::Key::Z, CMD);
        assert_eq!((r(&h, 0), r(&h, 1)), (large, large));
        // Before any is placed.
        h.press("clear");
        slide(&mut h, 0.5);
        assert!(h.ed.ed.shapes.is_empty());
        h.rest();
        h.click(c);
        assert!(r(&h, 0) > 20.0 && 2.0 * r(&h, 0) == h.ed.ed.badge_size as f64, "{}", r(&h, 0));
        // Nothing else has this setting.
        h.press("tool/rect");
        h.rest();
        let (p, q) = (h.at(50.0, 200.0), h.at(150.0, 260.0));
        h.drag(p, q);
        h.step(vec![]);
        h.step(vec![]);
        assert_eq!(h.ed.shown_shape().unwrap().kind, Kind::Rect);
        assert!(crate::win::marked(&h.ctx, "snap/Size").is_none());
    }

    #[test]
    fn escape_leaves_the_crop_alone() {
        let mut h = H::new();
        h.press("tool/crop");
        let (a, b) = (h.at(50.0, 50.0), h.at(250.0, 150.0));
        h.drag(a, b);
        h.key(egui::Key::Escape);
        assert_eq!(h.ed.ed.tool, Tool::Select);
        h.key(egui::Key::Escape);
        assert!(h.ed.ed.crop.is_some() && h.ed.closing);
        h.step(vec![]);
        h.key(egui::Key::Enter);
        h.press("uncrop");
        assert!(h.ed.ed.crop.is_none() && h.ed.open);
    }

    #[test]
    fn a_color_comes_from_the_picture() {
        let mut h = H::new();
        h.press("eyedrop");
        assert!(h.ed.ed.eyedrop);
        h.key(egui::Key::Escape);
        assert!(!h.ed.ed.eyedrop && h.ed.open);
        h.press("eyedrop");
        let at = h.at(200.0, 200.0);
        h.click(at);
        assert_eq!(h.ed.ed.color, [90, 120, 60, 255]);
        h.step(vec![]);
        h.spot("color/#5a783c"); // one of the last used
    }

    #[test]
    fn a_right_click_opens_the_menu_of_a_shape() {
        let mut h = H::new();
        h.rect_selected();
        h.key(egui::Key::Escape);
        let right = |h: &mut H, at: Pos2| {
            h.step(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                h.step(vec![Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE }]);
            }
            h.step(vec![]);
        };
        let empty = h.at(400.0, 400.0);
        right(&mut h, empty);
        assert!(!egui::Popup::is_any_open(&h.ctx));
        let edge = h.at(150.0, 60.0);
        right(&mut h, edge);
        assert!(h.ed.ed.selected == 0 && egui::Popup::is_any_open(&h.ctx));
    }

    #[test]
    fn the_text_box_grows_with_the_text() {
        let mut h = H::new();
        h.key(egui::Key::T);
        let p = h.at(500.0, 90.0);
        h.click(p);
        h.step(vec![]);
        let before = h.spot("text").width();
        h.typed("a rather long text for the box");
        h.step(vec![]);
        let (r, all) = (h.spot("text"), h.canvas());
        assert!(r.width() > 2.0 * before && all.contains_rect(r), "{r:?} in {all:?}");
    }

    #[test]
    fn the_keyboard_zooms_the_picture() {
        let mut h = H::new();
        h.key_mod(egui::Key::Plus, CMD);
        h.step(vec![]);
        assert!((h.ed.ed.scale - 1.25).abs() < 1e-6 && h.ctx.zoom_factor() == 1.0);
        h.key_mod(egui::Key::Num0, CMD);
        assert!(h.ed.ed.zoom_states().0 && h.ed.ed.line_width == 3);
    }

    #[test]
    fn cmd_wheel_zooms_at_the_pointer_and_plain_wheel_scrolls() {
        let mut h = H::new();
        let p = h.at(400.0, 300.0);
        let wheel = |dy: f32, m: Modifiers| Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, dy), modifiers: m, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel };
        h.step(vec![Event::PointerMoved(p)]);
        for _ in 0..6 {
            h.step_mod(vec![wheel(1.0, CMD)], CMD);
        }
        h.step(vec![]);
        assert!((h.ed.ed.scale - 1.15f64.powi(6)).abs() < 0.02, "{}", h.ed.ed.scale);
        assert!(h.ed.scroll.x > 0.0 && h.ed.scroll.y > 0.0, "{:?}", h.ed.scroll);
        let (scale, y0) = (h.ed.ed.scale, h.ed.scroll.y);
        h.step(vec![wheel(-2.0, Modifiers::NONE)]);
        for _ in 0..10 {
            h.step(vec![]);
        }
        assert_eq!(h.ed.ed.scale, scale);
        assert!(h.ed.scroll.y > y0, "{} -> {}", y0, h.ed.scroll.y);
    }

    #[test]
    fn pinch_and_the_ctrl_key_zoom_and_the_point_under_the_pointer_stays() {
        let mut h = H::new();
        let wheel = |dy: f32| Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, dy), modifiers: Modifiers::CTRL, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel };
        let p = h.at(400.0, 300.0);
        let shown = |h: &H| (p - h.canvas().min) / h.ed.ed.scale as f32;
        // Larger than the view, so that it can be moved.
        h.ed.ed.zoom_by(2.5);
        h.ed.want_scroll = Some(Vec2::new(300.0, 200.0));
        h.step(vec![]);
        h.step(vec![]);
        let first = shown(&h);
        h.step(vec![Event::PointerMoved(p)]);
        for i in 0..4 {
            let before = h.ed.ed.scale;
            if i % 2 == 0 {
                h.step(vec![Event::Zoom(1.3)]);
                assert!((h.ed.ed.scale / before - 1.3).abs() < 1e-6);
            } else {
                h.step_mod(vec![wheel(1.0)], Modifiers::CTRL);
                assert!((h.ed.ed.scale / before - 1.15).abs() < 1e-6);
            }
            h.step_mod(vec![], Modifiers::CTRL);
            assert!((shown(&h) - first).length() < 1.5, "{i}: {:?} {first:?}", shown(&h));
        }
        // Out again, down to where all of it is seen.
        for _ in 0..20 {
            h.step(vec![Event::Zoom(0.7)]);
        }
        assert!(h.ed.ed.zoom_states().0);
        // On the space around the picture.
        let edge = h.canvas().min - Vec2::splat(6.0);
        h.step(vec![Event::PointerMoved(edge)]);
        h.step(vec![Event::Zoom(1.5)]);
        assert!(!h.ed.ed.zoom_states().0);
        // Not on the tools.
        let scale = h.ed.ed.scale;
        let rail = h.ed.win_rect.unwrap().left_center() + Vec2::new(12.0, 0.0);
        h.step(vec![Event::PointerMoved(rail)]);
        h.step(vec![Event::Zoom(1.5)]);
        assert_eq!(h.ed.ed.scale, scale);
    }

    #[test]
    fn space_drag_pans() {
        let mut h = H::new();
        for _ in 0..4 {
            h.ed.ed.zoom_by(1.25);
        }
        h.step(vec![]);
        h.step(vec![]);
        let sp = |pressed| Event::Key { key: egui::Key::Space, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        h.step(vec![sp(true)]);
        let c = h.canvas().min + Vec2::new(300.0, 300.0);
        h.drag(c, c - Vec2::new(80.0, 60.0));
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::new(80.0, 60.0));
        h.step(vec![sp(false)]);
        assert!(h.ed.ed.shapes.is_empty() && !h.ed.ed.space_down);
    }

    #[test]
    fn a_drag_pans_a_zoomed_picture() {
        let mut h = H::new();
        // All of it shows: nothing to pan.
        let c = h.canvas().min + Vec2::new(300.0, 300.0);
        h.step(vec![Event::PointerMoved(c)]);
        assert_eq!(h.ed.ed.cursor, Cursor::Arrow);
        h.drag(c, c + Vec2::new(40.0, 30.0));
        assert_eq!(h.ed.scroll, Vec2::ZERO);
        h.ed.ed.select_tool(Tool::Rect);
        let (a, b) = (h.at(60.0, 60.0), h.at(110.0, 110.0));
        h.drag(a, b);
        h.ed.ed.select_tool(Tool::Select);
        assert_eq!((h.ed.ed.shapes.len(), h.ed.ed.selected), (1, 0));
        for _ in 0..4 {
            h.ed.ed.zoom_by(1.25);
        }
        h.step(vec![]);
        h.step(vec![]);
        h.step(vec![Event::PointerMoved(c)]);
        assert_eq!(h.ed.ed.cursor, Cursor::OpenHand);
        h.drag(c, c - Vec2::new(80.0, 60.0));
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::new(80.0, 60.0));
        assert_eq!(h.ed.ed.selected, 0, "what was selected stays so");
        // A click, also with an unsteady hand, moves nothing and deselects.
        h.drag(c, c + Vec2::new(1.0, 1.0));
        h.step(vec![]);
        assert_eq!((h.ed.scroll, h.ed.ed.selected), (Vec2::new(80.0, 60.0), -1));
        // A click and then a drag, as quick as a double click.
        h.click(c);
        h.drag(c, c + Vec2::new(30.0, 20.0));
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::new(50.0, 40.0));
        h.drag(c, c - Vec2::new(30.0, 20.0));
        h.step(vec![]);
        // The shape is dragged still.
        let (s, k) = (h.ed.ed.shapes[0].clone(), h.ed.ed.scale);
        let a = h.at(((s.x + s.w / 2.0) * k) as f32, ((s.y + s.h / 2.0) * k) as f32);
        h.drag(a, a + Vec2::new(20.0, 10.0));
        h.step(vec![]);
        assert!((h.ed.ed.shapes[0].x - s.x - 20.0 / k).abs() < 1.0);
        assert_eq!(h.ed.scroll, Vec2::new(80.0, 60.0));
    }

    #[test]
    fn question_mark_opens_shortcuts_and_escape_closes_only_them() {
        let mut h = H::new();
        h.key(egui::Key::Questionmark);
        assert!(h.ed.shortcuts_open);
        // The canvas is behind a modal.
        h.ed.ed.select_tool(Tool::Rect);
        let (a, b) = (h.at(20.0, 20.0), h.at(90.0, 90.0));
        h.drag(a, b);
        assert!(h.ed.ed.shapes.is_empty());
        h.key(egui::Key::Escape);
        assert!(!h.ed.shortcuts_open && h.ed.open);
    }

    #[test]
    fn scroll_bars_go_away_when_the_image_fits_again() {
        let mut h = H::new();
        h.ed.ed.zoom_by(1.25);
        h.ed.ed.zoom_by(1.25);
        h.step(vec![]);
        h.step(vec![]);
        h.ed.ed.set_zoom(1.0);
        for _ in 0..3 {
            h.step(vec![]);
        }
        assert_eq!(h.ed.scroll, Vec2::ZERO);
        assert_eq!(h.canvas().size(), Vec2::new(640.0, 480.0));
    }

    #[test]
    fn custom_picker_applies_on_enter_and_not_on_escape() {
        let mut h = H::new();
        let c0 = h.ed.ed.color;
        h.ed.picker = Some(Color32::from_rgb(1, 2, 3));
        h.step(vec![]);
        h.key(egui::Key::Escape);
        assert!(h.ed.picker.is_none() && h.ed.open);
        assert_eq!(h.ed.ed.color, c0);
        h.ed.picker = Some(Color32::from_rgb(1, 2, 3));
        h.step(vec![]);
        h.key(egui::Key::Enter);
        assert!(h.ed.picker.is_none());
        assert_eq!(h.ed.ed.color, [1, 2, 3, 255]);
        // Its code can be typed.
        h.press("custom");
        h.press("code");
        h.key_mod(egui::Key::A, CMD);
        h.typed("#1E90FF");
        h.press("picker_ok");
        assert_eq!(h.ed.ed.color, [0x1e, 0x90, 0xff, 255]);
        // Or it is mixed. The hue outlasts gray and black.
        h.press("custom");
        let [square, hue] = ["mixer/square", "mixer/hue"].map(|n| crate::win::marked(&h.ctx, n).unwrap());
        let now = |h: &H| h.ed.picker.unwrap().to_array();
        assert_eq!(now(&h), [0x1e, 0x90, 0xff, 255], "opening it changes nothing");
        h.click(hue.lerp_inside(Vec2::new(1.0 / 3.0, 0.5)));
        h.drag(square.center(), square.left_bottom() + Vec2::new(-20.0, 20.0));
        assert_eq!(now(&h), [0, 0, 0, 255]);
        h.drag(square.center(), square.right_top() + Vec2::new(20.0, -20.0));
        let c = now(&h);
        assert!(c[1] == 255 && c[0] < 6 && c[2] < 6, "{c:?}");
        h.key(egui::Key::ArrowDown);
        assert!(now(&h)[1] == 252 && h.ed.picker.is_some(), "{:?}", now(&h));
        assert_eq!(h.ed.ed.color, [0x1e, 0x90, 0xff, 255], "not before it is confirmed");
        h.press("picker_ok");
        assert_eq!(h.ed.ed.color[1], 252);
    }

    #[test]
    fn save_writes_the_annotated_png_or_reports_the_path() {
        let mut h = H::new();
        h.key(egui::Key::R);
        let (a, b) = (h.at(100.0, 60.0), h.at(300.0, 160.0));
        h.drag(a, b);
        let ctx = h.ctx.clone();
        let path = std::env::temp_dir().join(format!("btf-snap-test-{}.png", std::process::id()));
        h.ed.save_to(&ctx, &path);
        assert!(h.ed.error.is_none());
        assert!(h.ed.toast.as_ref().unwrap().msg.starts_with("Saved: btf-snap-test-"));
        let img = btf_core::snapshot::render::decode_png(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((img.w, img.h), (640, 480));
        assert_eq!(&img.px[..3], &[90, 120, 60]);
        let edge = (60 * 640 + 200) * 4;
        assert_ne!(&img.px[edge..edge + 3], &[90, 120, 60]);

        // The same with the key, but not while it is still down from before.
        let key = |pressed, modifiers| Event::Key { key: egui::Key::S, physical_key: None, pressed, repeat: false, modifiers };
        crate::outside::SAVE_AS.set(Some(path.clone()));
        h.step(vec![key(true, Modifiers::NONE)]);
        h.step_mod(vec![key(true, CMD)], CMD);
        assert!(!path.exists());
        h.step_mod(vec![key(false, CMD)], CMD);
        h.step_mod(vec![key(true, CMD)], CMD);
        std::fs::remove_file(&path).unwrap();

        let bad = std::path::Path::new("/nonexistent-dir/x.png");
        h.ed.save_to(&ctx, bad);
        assert!(h.ed.error.as_ref().unwrap().starts_with("Could not save the picture to\n/nonexistent-dir/x.png\n"));
        h.step(vec![]);
        h.key(egui::Key::Enter);
        assert!(h.ed.error.is_none() && h.ed.open);
    }

    #[test]
    fn a_new_editor_does_not_inherit_the_scroll_position() {
        let mut h = H::new();
        for _ in 0..4 {
            h.ed.ed.zoom_by(1.25);
        }
        h.ed.want_scroll = Some(Vec2::new(120.0, 90.0));
        h.step(vec![]);
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::new(120.0, 90.0));
        let img = Image { w: 640, h: 480, px: vec![255; 640 * 480 * 4] };
        h.ed = SnapshotEditor::new(img, 1.0, Vec2::new(1400.0, 900.0));
        h.ed.test_size = Some(Vec2::new(1100.0, 700.0));
        h.ed.ed.set_fit_scale(2.0);
        h.step(vec![]);
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::ZERO);
    }
}
