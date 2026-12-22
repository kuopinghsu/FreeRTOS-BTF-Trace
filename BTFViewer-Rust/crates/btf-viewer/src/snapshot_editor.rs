//! Snapshot Editor dialog (port of `stats.py` `SnapshotEditorDialog`,
//! `_AnnotationCanvas` and `_ShortcutsDialog`). The annotation model, the
//! mouse / key state machine and the QPainter-equivalent renderer live in
//! `btf_core::snapshot`; this module draws the dialog around them with the
//! geometry Qt computes (`tools/snapshot_render.py --geom`).

use crate::compare_dialog::{qt_line_h, qt_text};
use crate::icons;
use crate::notebook_dialog::{adv, bld, qmenu, qmenu_item, qmenu_sep, qt_scroll_bars, qt_scroll_style, reg, semi, text_at, MENU_ITEM_H, TITLE_H};
use crate::theme::Tokens;
use btf_core::snapshot::model::{inspector_dims, parse_color, Kind, Rgba, Tool, PRESET_COLORS, RAIL_SEPS, TOOLS};
use btf_core::snapshot::pymath::round_int;
use btf_core::snapshot::render::{encode_png, render_canvas, render_export, Glyphs};
use btf_core::snapshot::{Cursor, Editor, Eyedrop, Image, Key, Press, Prop};
use egui::{Align, Color32, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::{Arc, OnceLock};

/// `QApplication::doubleClickInterval` / `MouseDoubleClickDistance`.
const DBL_CLICK_S: f64 = 0.5;
const DBL_CLICK_PX: f32 = 5.0;
const TOOLBAR_H: f32 = 55.0;
const RAIL_W: f32 = 47.0;
const BOTBAR_H: f32 = 57.0;
const MAT: f32 = 24.0;
const INSP_W: f32 = 250.0;
/// Corner radius of the inline text box.
const TE_RADIUS: f32 = 6.0;
/// `_toast` timings: fade 240 ms, hold 3 s.
const TOAST_FADE: f64 = 0.24;
const TOAST_HOLD: f64 = 3.0;

/// What the dialog needs from the app each frame.
pub struct SnapInput<'a> {
    pub tk: &'a Tokens,
    /// UI font px (11 at the default 8 pt).
    pub base: f32,
    /// UI font size in points (for `_ui_px`).
    pub ui_pt: f32,
}

/// `_editor_ss(dark)` colours, plus the palette text colour.
#[derive(Clone, Copy)]
struct Pal {
    surf: Color32,
    surf2: Color32,
    border: Color32,
    fg: Color32,
    fgdim: Color32,
    acc: Color32,
    acc_hi: Color32,
    hover: Color32,
    mat: Color32,
    /// `QPalette::WindowText` (widgets the editor sheet does not colour).
    text: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn pal(tk: &Tokens) -> Pal {
    if tk.dark {
        Pal {
            surf: rgb(0x252526),
            surf2: rgb(0x1E1E1E),
            border: rgb(0x3A3A3A),
            fg: rgb(0xD4D4D4),
            fgdim: rgb(0x8A8A9E),
            acc: rgb(0x0E4D80),
            acc_hi: rgb(0x1565C0),
            hover: Color32::from_white_alpha(20),
            mat: rgb(0x161619),
            text: tk.fg,
        }
    } else {
        Pal {
            surf: rgb(0xFAFAFA),
            surf2: rgb(0xF0F0F0),
            border: rgb(0xCCCCCC),
            fg: rgb(0x1E1E1E),
            fgdim: rgb(0x6A6A78),
            acc: rgb(0x005A9E),
            acc_hi: rgb(0x1472B5),
            hover: Color32::from_black_alpha(15),
            mat: rgb(0xE8E8EC),
            text: tk.fg,
        }
    }
}

const ICON_OFF: Color32 = rgb(0xB0B0CC);
const ICON_ON: Color32 = rgb(0xE3F2FD);
const SWATCH_BORDER: Color32 = rgb(0x888888);

fn hex(s: &str) -> Color32 {
    let c = parse_color(s).unwrap_or([0, 0, 0, 255]);
    Color32::from_rgb(c[0], c[1], c[2])
}

fn of_rgba(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// The bold annotation face (`QFont()` bold), loaded once.
fn glyphs() -> Option<&'static Glyphs> {
    static G: OnceLock<Option<Glyphs>> = OnceLock::new();
    G.get_or_init(Glyphs::system_bold).as_ref()
}

/// `QLabel` width: the advance rounded up (egui's hinted advances run up to
/// 0.09 px over Qt's at these sizes).
fn label_w(ui: &Ui, s: &str, f: &egui::FontId) -> f32 {
    (adv(ui, s, f) - 0.09).ceil()
}

/// Widths of `n` equal items over `total`, as `QBoxLayout` rounds them
/// (each boundary at the rounded cumulative share).
fn qt_split(total: f32, n: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(n);
    let mut prev = 0.0f32;
    for i in 1..=n {
        let edge = (total * i as f32 / n as f32).round();
        out.push(edge - prev);
        prev = edge;
    }
    out
}

/// `QStyle::sliderPositionFromValue`.
fn slider_pos(min: i64, max: i64, val: i64, span: i64) -> i64 {
    if span <= 0 || max <= min {
        return 0;
    }
    let range = max - min;
    let p = val.clamp(min, max) - min;
    if range > span {
        (2 * p * span + range) / (2 * range)
    } else {
        let div = span / range;
        let md = span % range;
        p * div + (2 * p * md + range) / (2 * range)
    }
}

/// `QStyle::sliderValueFromPosition`.
fn slider_val(min: i64, max: i64, pos: i64, span: i64) -> i64 {
    if span <= 0 || pos <= 0 {
        return min;
    }
    if pos >= span {
        return max;
    }
    let range = max - min;
    if span > range {
        min + (2 * pos * range + span) / (2 * span)
    } else {
        let div = range / span;
        let md = range % span;
        min + pos * div + (2 * pos * md + span) / (2 * span)
    }
}

struct Toast {
    msg: String,
    shown_at: f64,
}

/// `QPushButton` looks used by the editor sheet.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// `QFrame#se_group QPushButton` / rail: transparent until hovered.
    Flat,
    /// `QFrame#se_inspector QPushButton`.
    Insp,
    /// `#btn_primary`.
    Primary,
    /// `#btn_secondary`.
    Secondary,
}

struct Btn<'a> {
    rect: Rect,
    id: Id,
    look: Look,
    enabled: bool,
    checked: bool,
    label: &'a str,
    font: egui::FontId,
    /// Text colour override (otherwise the look's).
    text: Option<Color32>,
    icon: Option<(&'static str, &'static str, Color32, f32)>,
    /// Clip the text to the QSS content box (border 1 + padding 6).
    clip: bool,
    /// Extra icon x offset.
    icon_dx: f32,
}

impl<'a> Btn<'a> {
    fn new(rect: Rect, id: Id, look: Look, font: egui::FontId) -> Btn<'a> {
        Btn { rect, id, look, enabled: true, checked: false, label: "", font, text: None, icon: None, clip: false, icon_dx: 0.0 }
    }
    fn label(mut self, s: &'a str) -> Self {
        self.label = s;
        self
    }
    fn icon(mut self, name: &'static str, data: &'static str, c: Color32, size: f32) -> Self {
        self.icon = Some((name, data, c, size));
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
    fn text(mut self, c: Color32) -> Self {
        self.text = Some(c);
        self
    }

    fn icon_dx(mut self, dx: f32) -> Self {
        self.icon_dx = dx;
        self
    }
    fn clip(mut self) -> Self {
        self.clip = true;
        self
    }

    fn show(self, ui: &mut Ui, p: &Pal) -> egui::Response {
        let resp = ui.interact(self.rect, self.id, if self.enabled { Sense::click() } else { Sense::hover() });
        let hot = self.enabled && resp.hovered();
        let r = self.rect;
        let pa = ui.painter().clone();
        let (fill, stroke, radius, text) = match self.look {
            Look::Flat => {
                if self.checked {
                    (p.acc, p.acc, 6.0, Color32::WHITE)
                } else if hot {
                    (p.hover, Color32::TRANSPARENT, 6.0, p.text)
                } else {
                    (Color32::TRANSPARENT, Color32::TRANSPARENT, 6.0, p.text)
                }
            }
            Look::Insp => {
                if self.checked {
                    (p.acc, p.acc, 4.0, Color32::WHITE)
                } else {
                    (p.surf2, p.border, 4.0, if hot { p.fg } else { p.fgdim })
                }
            }
            Look::Primary => (if hot { p.acc_hi } else { p.acc }, Color32::TRANSPARENT, 9.0, Color32::WHITE),
            Look::Secondary => (if hot { p.hover } else { Color32::TRANSPARENT }, p.border, 9.0, if hot { p.fg } else { p.fgdim }),
        };
        let text = self.text.unwrap_or(text);
        let text = if self.enabled { text } else { p.fgdim };
        if fill != Color32::TRANSPARENT || stroke != Color32::TRANSPARENT {
            pa.rect(r, radius, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        let tw = if self.label.is_empty() { 0.0 } else { adv(ui, self.label, &self.font) };
        let mut x = r.center().x - tw / 2.0;
        if let Some((name, data, c, size)) = self.icon {
            // Icon-only buttons centre on the half point; with a label the
            // pair is laid out as icon + 4 + text from a whole point.
            let (ix, iy) = if self.label.is_empty() {
                (r.center().x - size / 2.0 + self.icon_dx, r.center().y - size / 2.0)
            } else {
                ((r.center().x - (size + 4.0 + tw) / 2.0).floor(), (r.center().y - size / 2.0).floor())
            };
            let ir = Rect::from_min_size(Pos2::new(ix, iy), Vec2::splat(size));
            let mut img = icons::ic(name, data, c, size);
            if !self.enabled {
                // QIcon::Disabled: half opacity
                img = img.tint(Color32::from_white_alpha(128));
            }
            img.paint_at(ui, ir);
            x = ix + size + 2.0;
        }
        if !self.label.is_empty() {
            let font = self.font.clone();
            let pa = if self.clip { pa.with_clip_rect(pa.clip_rect().intersect(r.shrink2(Vec2::new(7.0, 0.0)))) } else { pa };
            qt_text(ui, &pa, x, r, Align::Min, self.label, font, text);
        }
        resp
    }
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
    client: Vec2,
    reposition: bool,
    title_fix: f32,
    title_checked: bool,
    win_rect: Option<Rect>,
    tex: Option<egui::TextureHandle>,
    tex_key: Option<(i64, i64, usize, usize, u32)>,
    scroll: Vec2,
    want_scroll: Option<Vec2>,
    /// Just zoomed: this point of the canvas (0 … 1) is to stay on the screen
    /// where it is.
    zoom_at: Option<(Pos2, Vec2)>,
    pan: Option<(Pos2, Vec2)>,
    pressed: bool,
    last_press: Option<(f64, Pos2)>,
    pub shortcuts_open: bool,
    sc_placed: bool,
    picker: Option<(Eyedrop, Color32)>,
    picker_placed: bool,
    error: Option<String>,
    error_placed: bool,
    toast: Option<Toast>,
    insp_seen: u64,
    insp_text: String,
    /// stroke, strength, opacity, font slider values
    sliders: [i64; 4],
    te_seen: Option<(i64, u64, u64)>,
    /// The text box just opened: select its text, and hold the focus until
    /// the click that opened it is over (egui drops it on the release).
    te_select: bool,
    te_need_focus: bool,
    te_had_focus: bool,
    /// The crop chip as last drawn (canvas-relative hit-testing).
    chip_last: Option<Rect>,
    first_frame: bool,
    /// Test hooks: force the client size, open the colour menu.
    pub test_size: Option<Vec2>,
    pub test_menu: bool,
    #[cfg(test)]
    test_canvas: Rect,
}

impl SnapshotEditor {
    /// `avail`: the size the dialog may use (Python: the screen).
    pub fn new(img: Image, capture_dpr: f64, avail: Vec2) -> SnapshotEditor {
        let ed = Editor::new(Arc::new(img), (avail.x as f64, avail.y as f64));
        let client = golden_size(&ed, avail);
        SnapshotEditor {
            open: true,
            ed,
            capture_dpr,
            client,
            reposition: true,
            title_fix: 0.0,
            title_checked: false,
            win_rect: None,
            tex: None,
            tex_key: None,
            scroll: Vec2::ZERO,
            // A new dialog starts at the top; egui would remember the last one's.
            want_scroll: Some(Vec2::ZERO),
            zoom_at: None,
            pan: None,
            pressed: false,
            last_press: None,
            shortcuts_open: false,
            sc_placed: false,
            picker: None,
            picker_placed: false,
            error: None,
            error_placed: false,
            toast: None,
            insp_seen: 0,
            insp_text: String::new(),
            sliders: [3, 4, 100, 20],
            te_seen: None,
            te_select: false,
            te_need_focus: false,
            te_had_focus: false,
            chip_last: None,
            first_frame: true,
            test_size: None,
            test_menu: false,
            #[cfg(test)]
            test_canvas: Rect::NOTHING,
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

    fn close(&mut self) {
        // closeEvent
        self.ed.commit_text_edit();
        self.open = false;
    }

    // ------------------------------------------------------------ keyboard

    fn keys(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        let te_id = Id::unique("snap_text_input");
        let insp_id = Id::unique("snap_insp_edit");
        let focus = ctx.memory(|m| m.focused());
        let overlay_focused = focus == Some(te_id) && self.ed.text_edit_active();
        let typing = focus == Some(insp_id);
        let modal = self.picker.is_some() || self.error.is_some();
        let menu = egui::Popup::is_any_open(ctx);
        for ev in events {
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
            if modifiers.command && !typing {
                // QShortcut Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y / Ctrl+D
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
                self.open = false;
            }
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
            // `QTimer.singleShot(0, self._canvas.setFocus)`
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        self.keys(ctx);

        let tk = inp.tk;
        let p = pal(tk);
        let id = Id::unique("snapshot_editor_dialog");
        let client = self.test_size.unwrap_or(self.client);
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 1.0);
        crate::win::activate(ctx, egui::Order::Middle, id, true);
        let mut open = true;
        let mut win = egui::Window::new("Snapshot Editor")
            .id(id)
            .order(egui::Order::Middle)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .fade_in(false)
            .fade_out(false)
            .frame(egui::Frame::window(&ctx.global_style()).fill(p.surf).inner_margin(0))
            .default_size(size)
            .min_size(Vec2::new(560.0, 560.0));
        if self.reposition {
            let sr = ctx.content_rect();
            let sz = if self.test_size.is_some() { size } else { Vec2::new(size.x.min(sr.width() - 8.0), size.y.min(sr.height() - 8.0)) };
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Snapshot Editor", None, sz);
            self.title_checked |= o.resized; // else its height is not the one to check
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            let top = ui.max_rect().top();
            let pad = top.ceil() - top;
            if pad > 0.01 {
                ui.add_space(pad);
            }
            let full = ui.max_rect();
            let c = Rect::from_min_max(Pos2::new(full.left(), full.top() + pad), full.max);
            client_h = Some(c.height());
            if std::env::var_os("BTF_VIEWER_TEST_SNAPSHOT").is_some() {
                eprintln!("SNAPSHOT_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.toolbar(ui, inp, &p, c);
            self.rail(ui, &p, c);
            self.canvas_area(ui, inp, &p, c);
            self.bottom_bar(ui, inp, &p, c);
            self.paint_toast(ui, inp, &p, c, now);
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
            self.shortcuts_window(ctx, inp, &p);
        }
        if self.picker.is_some() {
            self.picker_window(ctx, inp, &p);
        }
        if self.error.is_some() {
            self.error_window(ctx, inp);
        }
        if !open {
            self.close();
        }
    }

    // ------------------------------------------------------------ toolbar

    fn toolbar(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, c: Rect) {
        let base = inp.base;
        let pa = ui.painter().clone();
        let bar = Rect::from_min_size(c.min, Vec2::new(c.width(), TOOLBAR_H));
        pa.rect_filled(bar, 0.0, p.surf);
        pa.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), bar.bottom() - 1.0), bar.max), 0.0, p.border);
        let id = Id::unique("snap_toolbar");
        let gy = c.top() + 8.0;
        let iy = gy + 5.0;
        let f = reg(base);
        let btn_w = |ui: &Ui, s: &str| (label_w(ui, s, &f) + 34.0).max(24.0);
        let micro = bld(ui_px(inp, 9.0));
        let group = |pa: &egui::Painter, x0: f32, x1: f32| {
            let r = Rect::from_min_max(Pos2::new(x0, gy), Pos2::new(x1, gy + 38.0));
            pa.rect(r, 9.0, p.surf2, Stroke::new(1.0, p.border), StrokeKind::Inside);
        };

        // Style group: Color [swatch] − N + Dash
        let gx = c.left() + 10.0;
        let color_w = label_w(ui, "Color", &micro);
        let minus_w = btn_w(ui, "−");
        let wv = self.ed.line_width.to_string();
        let wv_w = label_w(ui, &wv, &f).max(16.0);
        let plus_w = btn_w(ui, "+");
        let dash_w = (label_w(ui, "Dash", &f) + 34.0).max(46.0);
        let x_color = gx + 7.0;
        let x_btn = x_color + color_w + 4.0;
        let x_minus = x_btn + 22.0 + 4.0;
        let x_wv = x_minus + minus_w + 4.0;
        let x_plus = x_wv + wv_w + 4.0;
        let x_dash = x_plus + plus_w + 4.0;
        let g1_end = x_dash + dash_w + 7.0;
        group(&pa, gx, g1_end);
        let item = |x: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(x, iy + ((28.0 - h) / 2.0).floor()), Vec2::new(w, h));
        text_at(ui, item(x_color, color_w, 28.0), "Color", micro.clone(), p.fgdim);
        let cb = item(x_btn, 22.0, 22.0);
        let cresp = ui.interact(cb, id.with("color"), Sense::click()).on_hover_text("Default colour");
        pa.rect(cb, 6.0, of_rgba(self.ed.color), Stroke::new(1.0, SWATCH_BORDER), StrokeKind::Inside);
        if self.test_menu {
            self.test_menu = false;
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&cresp));
        }
        self.color_menu(&cresp, inp, p);
        if Btn::new(item(x_minus, minus_w, 24.0), id.with("minus"), Look::Flat, f.clone()).label("−").show(ui, p).on_hover_text("Thinner stroke").clicked() {
            self.ed.set_default_width(self.ed.line_width - 1);
        }
        qt_text(ui, &pa, item(x_wv, wv_w, 28.0).center().x, item(x_wv, wv_w, 28.0), Align::Center, &wv, f.clone(), p.text);
        if Btn::new(item(x_plus, plus_w, 24.0), id.with("plus"), Look::Flat, f.clone()).label("+").show(ui, p).on_hover_text("Thicker stroke").clicked() {
            self.ed.set_default_width(self.ed.line_width + 1);
        }
        if Btn::new(item(x_dash, dash_w, 24.0), id.with("dash"), Look::Flat, f.clone()).label("Dash").checked(self.ed.dashed).show(ui, p).on_hover_text("Dashed by default").clicked() {
            let on = !self.ed.dashed;
            self.ed.set_dashed(on);
        }

        // Undo / redo
        let g2 = g1_end + 6.0;
        group(&pa, g2, g2 + 74.0);
        let (un, re) = (self.ed.undo_enabled, self.ed.redo_enabled);
        if Btn::new(item(g2 + 7.0, 28.0, 28.0), id.with("undo"), Look::Flat, f.clone()).enabled(un).icon("snap_undo", icons::IC_SNAP_UNDO, ICON_OFF, 15.0).show(ui, p).on_hover_text("Undo (Ctrl+Z)").clicked() {
            self.ed.undo();
        }
        if Btn::new(item(g2 + 39.0, 28.0, 28.0), id.with("redo"), Look::Flat, f.clone()).enabled(re).icon("snap_redo", icons::IC_SNAP_REDO, ICON_OFF, 15.0).show(ui, p).on_hover_text("Redo (Ctrl+Shift+Z)").clicked() {
            self.ed.redo();
        }

        // Zoom group
        let (fit, can_in) = self.ed.zoom_states();
        let pct = format!("{}%", round_int(self.ed.scale * 100.0));
        let g3 = g2 + 74.0 + 6.0;
        let pct_w = (label_w(ui, &pct, &f) + 18.0).max(52.0);
        let fit_w = (label_w(ui, "Fit", &f) + 18.0).max(40.0);
        let x_zo = g3 + 7.0;
        let x_pct = x_zo + 32.0;
        let x_zi = x_pct + pct_w + 4.0;
        let x_fit = x_zi + 32.0;
        let g3_end = x_fit + fit_w + 7.0;
        group(&pa, g3, g3_end);
        if Btn::new(item(x_zo, 28.0, 28.0), id.with("zout"), Look::Flat, f.clone()).enabled(!fit).icon("snap_zout", icons::IC_ZOUT, ICON_OFF, 15.0).show(ui, p).on_hover_text("Zoom out").clicked() {
            self.ed.zoom_by(1.0 / 1.25);
        }
        if Btn::new(item(x_pct, pct_w, 28.0), id.with("pct"), Look::Flat, f.clone()).label(&pct).show(ui, p).on_hover_text("Reset to 100%").clicked() {
            self.ed.zoom_actual();
        }
        if Btn::new(item(x_zi, 28.0, 28.0), id.with("zin"), Look::Flat, f.clone()).enabled(can_in).icon("snap_zin", icons::IC_ZIN, ICON_OFF, 15.0).show(ui, p).on_hover_text("Zoom in").clicked() {
            self.ed.zoom_by(1.25);
        }
        if Btn::new(item(x_fit, fit_w, 28.0), id.with("fit"), Look::Flat, f.clone()).label("Fit").enabled(!fit).show(ui, p).clicked() {
            self.ed.set_zoom(1.0);
            self.want_scroll = Some(Vec2::ZERO);
        }

        // Hint pill
        let hf = reg(ui_px(inp, 10.0));
        let hint = "Press ?  for shortcuts";
        // `QLabel` with a frame: indent = the width of "x" (half of it on the left)
        let xw = adv(ui, "x", &hf).round();
        let hw = label_w(ui, hint, &hf) + 26.0 + xw;
        let hr = Rect::from_min_size(Pos2::new(c.right() - 10.0 - hw, gy), Vec2::new(hw, 38.0));
        if hr.left() > g3_end + 6.0 {
            let hresp = ui.interact(hr, id.with("hint"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            pa.rect_stroke(hr, 14.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
            let col = if hresp.hovered() { p.fg } else { p.fgdim };
            qt_text(ui, &pa, hr.left() + 13.0 + (xw / 2.0).floor(), hr, Align::Min, hint, hf, col);
            if hresp.clicked() {
                self.shortcuts_open = !self.shortcuts_open;
                self.sc_placed = false;
            }
        }
    }

    /// `_build_color_menu`: 20 presets (8 per row), Custom…, Pick from image….
    fn color_menu(&mut self, resp: &egui::Response, inp: &SnapInput, _p: &Pal) {
        let tk = inp.tk;
        let base = inp.base;
        let mut pick: Option<&'static str> = None;
        let mut custom = false;
        let mut eyed = false;
        qmenu(resp, tk, |ui| {
            let w = 8.0 + 8.0 * 20.0 + 7.0 * 4.0 + 8.0;
            let rows = PRESET_COLORS.len().div_ceil(8) as f32;
            let h = 16.0 + rows * 20.0 + (rows - 1.0) * 4.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
            for (i, hx) in PRESET_COLORS.iter().enumerate() {
                let (row, col) = ((i / 8) as f32, (i % 8) as f32);
                let sr = Rect::from_min_size(r.min + Vec2::new(8.0 + col * 24.0, 8.0 + row * 24.0), Vec2::splat(20.0));
                let sresp = ui.interact(sr, ui.scope_id().with(("snap_sw", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(*hx);
                let (sw, sc) = if sresp.hovered() { (2.0, rgb(0x4A9EFF)) } else { (1.0, SWATCH_BORDER) };
                ui.painter().rect(sr, 4.0, hex(hx), Stroke::new(sw, sc), StrokeKind::Inside);
                if sresp.clicked() {
                    pick = Some(hx);
                }
            }
            qmenu_sep(ui, tk, w + 14.0);
            if qmenu_item(ui, tk, base, "Custom…", true, w + 14.0).clicked() {
                custom = true;
            }
            if qmenu_item(ui, tk, base, "Pick from image…", true, w + 14.0).clicked() {
                eyed = true;
            }
            let _ = MENU_ITEM_H;
            if pick.is_some() || custom || eyed {
                ui.close();
            }
        });
        if let Some(h) = pick {
            self.ed.pick_preset_color(h);
        }
        if custom {
            self.picker = Some((Eyedrop::Default, of_rgba(self.ed.color)));
            self.picker_placed = false;
        }
        if eyed {
            self.ed.arm_eyedrop(Eyedrop::Default);
        }
    }

    // ------------------------------------------------------------ rail

    fn rail(&mut self, ui: &mut Ui, p: &Pal, c: Rect) {
        let pa = ui.painter().clone();
        let r = Rect::from_min_max(Pos2::new(c.left(), c.top() + TOOLBAR_H), Pos2::new(c.left() + RAIL_W, c.bottom() - BOTBAR_H));
        pa.rect_filled(r, 0.0, p.surf2);
        pa.rect_filled(Rect::from_min_max(Pos2::new(r.right() - 1.0, r.top()), r.max), 0.0, p.border);
        let px = 1.0 / ui.ctx().pixels_per_point();
        let mut y = r.top() + 8.0;
        for (i, t) in TOOLS.iter().enumerate() {
            if RAIL_SEPS.contains(&i) {
                // QFrame::HLine between the buttons
                let sy = y - 1.0;
                pa.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 6.0, sy), Vec2::new(34.0, px)), 0.0, p.text);
                y = sy + 4.0;
            }
            let br = Rect::from_min_size(Pos2::new(r.left() + 6.0, y), Vec2::new(34.0, 32.0));
            let on = self.ed.tool == *t;
            let (name, data) = tool_icon(*t);
            let resp = Btn::new(br, Id::unique(("snap_tool", i)), Look::Flat, reg(11.0))
                .checked(on)
                .icon(name, data, if on { ICON_ON } else { ICON_OFF }, 16.0)
                .show(ui, p)
                .on_hover_text(t.tooltip());
            if resp.clicked() {
                self.ed.select_tool(*t);
            }
            y += 36.0;
        }
    }

    // ------------------------------------------------------------ bottom bar

    fn bottom_bar(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, c: Rect) {
        let base = inp.base;
        let pa = ui.painter().clone();
        let r = Rect::from_min_max(Pos2::new(c.left(), c.bottom() - BOTBAR_H), c.max);
        pa.rect_filled(r, 0.0, p.surf);
        pa.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), 1.0)), 0.0, p.border);
        let id = Id::unique("snap_bot");
        let sf = semi(base);
        let f = reg(base);
        let copy_w = label_w(ui, "Copy to Clipboard", &sf) + 60.0;
        let save_w = label_w(ui, "Save PNG…", &f) + 54.0;
        let close_w = label_w(ui, "Close", &f) + 34.0;
        let cr = Rect::from_min_size(Pos2::new(c.left() + 12.0, r.top() + 12.0), Vec2::new(copy_w, 32.0));
        if Btn::new(cr, id.with("copy"), Look::Primary, sf).label("Copy to Clipboard").icon("snap_copy", icons::IC_COPY, Color32::WHITE, 16.0).show(ui, p).clicked() {
            let img = render_export(&mut self.ed, glyphs());
            ui.ctx().copy_image(egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &img.px));
            self.toast(ui.ctx(), "Copied to clipboard!");
        }
        let sr = Rect::from_min_size(Pos2::new(cr.right() + 8.0, r.top() + 11.0), Vec2::new(save_w, 34.0));
        let hot = ui.rect_contains_pointer(sr);
        if Btn::new(sr, id.with("save"), Look::Secondary, f.clone()).label("Save PNG…").icon("snap_save", icons::IC_SAVE, if hot { p.fg } else { ICON_OFF }, 16.0).show(ui, p).clicked() {
            self.save(ui.ctx());
        }
        let xr = Rect::from_min_size(Pos2::new(c.right() - 12.0 - close_w, r.top() + 12.0), Vec2::new(close_w, 32.0));
        if Btn::new(xr, id.with("close"), Look::Secondary, f).label("Close").show(ui, p).clicked() {
            self.close();
        }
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
                self.toast(ctx, format!("Saved: {name}"));
            }
            Err(_) => {
                self.error = Some(format!("Could not save image:\n{}", path.display()));
                self.error_placed = false;
            }
        }
    }

    // ------------------------------------------------------------ toast

    fn paint_toast(&mut self, ui: &Ui, inp: &SnapInput, p: &Pal, c: Rect, now: f64) {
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
        let a = a.clamp(0.0, 1.0) as f32;
        let f = semi(ui_px(inp, 12.0));
        let w = label_w(ui, &t.msg, &f) + 42.0;
        let h = qt_line_h(ui, f.size) + 18.0;
        let x = c.left() + ((c.width() - w) / 2.0).floor().max(8.0);
        let y = c.top() + (c.height() - h - 88.0).max(8.0);
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        let pa = ui.painter();
        pa.rect(r, 14.0, p.surf.gamma_multiply(a), Stroke::new(1.0, p.acc.gamma_multiply(a)), StrokeKind::Inside);
        qt_text(ui, pa, r.center().x, r, Align::Center, &t.msg, f, p.fg.gamma_multiply(a));
        ui.ctx().request_repaint();
    }

    // ------------------------------------------------------------ canvas

    fn canvas_area(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, c: Rect) {
        let area = Rect::from_min_max(Pos2::new(c.left() + RAIL_W, c.top() + TOOLBAR_H), Pos2::new(c.right(), c.bottom() - BOTBAR_H));
        ui.painter().rect_filled(area, 0.0, p.mat);
        let (dw, dh) = (self.ed.disp_w as f32, self.ed.disp_h as f32);
        let (cw, ch) = (dw + 2.0 * MAT, dh + 2.0 * MAT);
        let need_x0 = cw > area.width();
        let need_y = ch > area.height() || (need_x0 && ch > area.height() - 10.0);
        let need_x = need_x0 || (need_y && cw > area.width() - 10.0);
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
            #[cfg(test)]
            {
                self.test_canvas = canvas;
            }
            self.canvas(ui, inp, p, &geo);
            canvas
        });
        self.zoom_gestures(ui, area, out.inner);
        qt_scroll_bars(&su, &out, inp.tk);
        if need_x && need_y {
            // Qt's scroll-area corner: the area's fill with a hairline
            let r = Rect::from_min_max(area.max - Vec2::splat(10.0), area.max);
            let px = 1.0 / ppp;
            let pa = su.painter();
            pa.rect_filled(r, 0.0, p.mat);
            pa.rect_filled(Rect::from_min_size(r.min, Vec2::new(px, r.height() - px)), 0.0, rgb(0xD9D9D9));
            pa.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() - px, px)), 0.0, rgb(0xD9D9D9));
        }
        self.scroll = out.state.clamped_offset();
    }

    fn overlay_rects(&self, geo: &CanvasGeo) -> Vec<Rect> {
        let mut v = Vec::new();
        if let Some(r) = self.inspector_rect(geo) {
            v.push(r);
        }
        if self.ed.crop.is_some() {
            v.push(self.chip_last.unwrap_or(Rect::from_min_size(geo.canvas.min + Vec2::splat(12.0), Vec2::new(143.0, 28.0))));
        }
        if let Some(te) = &self.ed.text_edit {
            let (x, y, w, h, _) = te.geom;
            v.push(Rect::from_min_size(geo.canvas.min + Vec2::new(x as f32, y as f32), Vec2::new(w as f32, h as f32)));
        }
        v
    }

    fn canvas(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, geo: &CanvasGeo) {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let blocked = self.blocked(&ctx);
        // The canvas takes part in egui's hover / layer logic.
        let resp = ui.interact(geo.vis, Id::unique("snap_canvas_hit"), Sense::click_and_drag());
        let overlays = self.overlay_rects(geo);
        if !blocked {
            self.canvas_events(ui, geo, &overlays, resp.hovered() || resp.is_pointer_button_down_on());
        }
        if self.pan.is_some() || self.pressed {
            ctx.request_repaint();
        }

        // Paint: only the visible part, at device resolution.
        let vis = geo.vis;
        if vis.width() > 0.0 && vis.height() > 0.0 {
            let vx = ((vis.left() - geo.canvas.left()) * ppp).floor() as i64;
            let vy = ((vis.top() - geo.canvas.top()) * ppp).floor() as i64;
            let vw = ((vis.right() - geo.canvas.left()) * ppp).ceil() as i64 - vx;
            let vh = ((vis.bottom() - geo.canvas.top()) * ppp).ceil() as i64 - vy;
            let key = (vx, vy, vw as usize, vh as usize, ppp.to_bits());
            if self.ed.dirty || self.tex_key != Some(key) || self.tex.is_none() {
                if let Some(pm) = render_canvas(&self.ed, glyphs(), ppp as f64, (vx, vy, vw as u32, vh as u32)) {
                    let img = egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
                    match &mut self.tex {
                        Some(t) => t.set(img, egui::TextureOptions::NEAREST),
                        None => self.tex = Some(ctx.load_texture("snap_canvas", img, egui::TextureOptions::NEAREST)),
                    }
                }
                self.ed.dirty = false;
                self.tex_key = Some(key);
            }
            if let Some(t) = &self.tex {
                let r = Rect::from_min_size(geo.canvas.min + Vec2::new(vx as f32, vy as f32) / ppp, Vec2::new(vw as f32, vh as f32) / ppp);
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }

        // Children of the canvas widget.
        self.crop_chip(ui, inp, p, geo);
        self.inspector(ui, inp, p, geo);
        self.text_overlay(ui, geo);

        // Cursor over the canvas (not over its child widgets).
        if let Some(pos) = ctx.pointer_hover_pos() {
            if !blocked && resp.hovered() && geo.vis.contains(pos) && !overlays.iter().any(|r| r.contains(pos)) {
                ctx.set_cursor_icon(match self.ed.cursor {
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
        self.shortcuts_open || self.picker.is_some() || self.error.is_some() || egui::Popup::is_any_open(ctx) || !self.open
    }

    /// `_AnnotationCanvas` mouse events, in arrival order.
    fn canvas_events(&mut self, ui: &Ui, geo: &CanvasGeo, overlays: &[Rect], interactive: bool) {
        let ctx = ui.ctx().clone();
        let (events, time, mods) = ctx.input(|i| (i.events.clone(), i.time, i.modifiers));
        let over = |p: Pos2| geo.vis.contains(p) && !overlays.iter().any(|r| r.contains(p));
        let local = |p: Pos2| ((p.x - geo.canvas.left()) as f64, (p.y - geo.canvas.top()) as f64);
        for ev in events {
            match ev {
                egui::Event::PointerMoved(pos) => {
                    if let Some((p0, s0)) = self.pan {
                        self.want_scroll = Some(s0 - (pos - p0));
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
                    if dbl {
                        self.last_press = None;
                        self.ed.double_click(x, y);
                        continue;
                    }
                    self.last_press = Some((time, pos));
                    if self.ed.mouse_press(x, y, modifiers.command) == Press::Pan {
                        self.pan = Some((pos, self.scroll));
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } => {
                    if !self.pressed {
                        continue;
                    }
                    self.pressed = false;
                    if self.pan.take().is_some() {
                        self.ed.end_pan();
                    } else {
                        let (x, y) = local(pos);
                        self.ed.mouse_release(x, y, mods.shift);
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: true, .. } => {
                    if interactive && over(pos) {
                        let (x, y) = local(pos);
                        self.ed.context_click(x.trunc(), y.trunc());
                    }
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ crop chip

    fn crop_chip(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, geo: &CanvasGeo) {
        let Some(t) = self.ed.crop_chip_text() else {
            self.chip_last = None;
            return;
        };
        let f = reg(ui_px(inp, 10.0));
        let tw = label_w(ui, &t, &f);
        let r = Rect::from_min_size(geo.canvas.min + Vec2::splat(12.0), Vec2::new(1.0 + 10.0 + 12.0 + 6.0 + tw + 6.0 + 18.0 + 6.0 + 1.0, 28.0));
        self.chip_last = Some(r);
        let pa = ui.painter().clone();
        pa.rect(r, 14.0, p.surf, Stroke::new(1.0, p.border), StrokeKind::Inside);
        let ir = Rect::from_min_size(Pos2::new(r.left() + 11.0, r.top() + 8.0), Vec2::splat(12.0));
        icons::ic("snap_crop_chip", icons::IC_SNAP_CROP, p.fgdim, 12.0).paint_at(ui, ir);
        let tr = Rect::from_min_size(Pos2::new(r.left() + 29.0, r.top() + 5.0), Vec2::new(tw, 18.0));
        qt_text(ui, &pa, tr.left(), tr, Align::Min, &t, f, p.fgdim);
        let xr = Rect::from_min_size(Pos2::new(tr.right() + 6.0, r.top() + 5.0), Vec2::splat(18.0));
        let resp = ui.interact(xr, Id::unique("snap_chip_x"), Sense::click()).on_hover_text("Remove crop (restore full image)");
        let ic = Rect::from_center_size(xr.center(), Vec2::splat(10.0));
        icons::ic("snap_chip_clear", icons::IC_CLEAR, p.fgdim, 10.0).paint_at(ui, ic);
        if resp.clicked() {
            self.ed.clear_crop();
        }
    }

    // ------------------------------------------------------------ inspector

    fn inspector_rect(&self, geo: &CanvasGeo) -> Option<Rect> {
        let snap = self.ed.insp.as_ref()?;
        let h = inspector_height(snap);
        let (px, py) = self.ed.position_inspector(&snap.shape, INSP_W as i64, h as i64);
        Some(Rect::from_min_size(geo.canvas.min + Vec2::new(px as f32, py as f32), Vec2::new(INSP_W, h)))
    }

    fn inspector(&mut self, ui: &mut Ui, inp: &SnapInput, p: &Pal, geo: &CanvasGeo) {
        // Re-seed the widgets at every `_update_inspector`.
        if self.insp_seen != self.ed.insp_seq {
            self.insp_seen = self.ed.insp_seq;
            if let Some(snap) = &self.ed.insp {
                let s = &snap.shape;
                let is_text = s.kind == Kind::Text;
                self.insp_text = if is_text { s.text.clone().unwrap_or_default() } else { s.label.clone().unwrap_or_default() };
                let font = if is_text { s.font_size.unwrap_or(self.ed.font_size) } else { s.label_font_size.unwrap_or(self.ed.font_size) };
                self.sliders = [
                    s.width.unwrap_or(3).clamp(1, 20),
                    s.strength.unwrap_or(4).clamp(1, 10),
                    round_int(s.opacity.unwrap_or(1.0) * 100.0).clamp(10, 100),
                    font.clamp(10, 72),
                ];
            }
        }
        let Some(rect) = self.inspector_rect(geo) else {
            return;
        };
        let snap = self.ed.insp.clone().unwrap();
        let s = &snap.shape;
        let t = s.kind;
        let id = Id::unique("snap_insp");
        let pa = ui.painter().clone();
        pa.rect(rect, 9.0, p.surf, Stroke::new(1.0, p.border), StrokeKind::Inside);
        // Swallow clicks on the panel's blank parts (it is a child widget).
        ui.interact(rect, id.with("bg"), Sense::click_and_drag());
        let cl = rect.left() + 11.0;
        let cr = rect.right() - 11.0;
        let mut y = rect.top() + 9.0;
        let f10 = reg(ui_px(inp, 10.0));
        let b10 = bld(ui_px(inp, 10.0));
        let micro = bld(ui_px(inp, 9.0));
        let row = |y: f32, h: f32| Rect::from_min_max(Pos2::new(cl, y), Pos2::new(cr, y + h));
        let mut act = InspAct::None;

        // head
        {
            let r = row(y, 20.0);
            text_at(ui, r, t.label(), b10.clone(), p.fg);
            let del = Rect::from_min_size(Pos2::new(cr - 20.0, y), Vec2::splat(20.0));
            let dims = inspector_dims(s);
            qt_text(ui, &pa, del.left() - 6.0 - label_w(ui, &dims, &micro), r, Align::Min, &dims, micro.clone(), p.fgdim);
            if Btn::new(del, id.with("del"), Look::Insp, f10.clone()).icon("snap_trash", icons::IC_SNAP_TRASH, p.fgdim, 12.0).show(ui, p).on_hover_text("Delete shape (Del)").clicked() {
                act = InspAct::Delete;
            }
            y += 20.0 + 6.0;
        }
        // colour row
        if t != Kind::Blur {
            let r = row(y, 15.0);
            let mw = label_w(ui, "Color", &micro);
            text_at(ui, r, "Color", micro.clone(), p.fg);
            let x0 = cl + mw + 4.0;
            for (i, hx) in PRESET_COLORS[..10].iter().enumerate() {
                let sr = Rect::from_min_size(Pos2::new(x0 + 17.0 * i as f32, y), Vec2::splat(15.0));
                if swatch(ui, sr, id.with(("sw", i)), hex(hx)) {
                    act = InspAct::Color(parse_color(hx).unwrap());
                }
            }
            let cur = Rect::from_min_size(Pos2::new(x0 + 170.0, y), Vec2::new(18.0, 15.0));
            if Btn::new(cur, id.with("custom"), Look::Insp, f10.clone()).label("…").clip().show(ui, p).clicked() {
                act = InspAct::Custom;
            }
            let er = Rect::from_min_size(Pos2::new(x0 + 187.0, y), Vec2::new(18.0, 15.0));
            // the row is 250 - 22 wide: the button's right end is cut off
            let clip0 = ui.clip_rect();
            ui.set_clip_rect(clip0.intersect(r));
            if Btn::new(er, id.with("eyed"), Look::Insp, f10.clone()).icon("snap_eyed", EYEDROP_SVG, ICON_OFF, 13.0).icon_dx(0.5).show(ui, p).on_hover_text("Pick a colour from the image").clicked() {
                act = InspAct::Eyedrop;
            }
            ui.set_clip_rect(clip0);
            y += 15.0 + 6.0;
        }
        // recent
        if !snap.recent.is_empty() && t != Kind::Blur {
            for (i, hx) in snap.recent.iter().enumerate() {
                let sr = Rect::from_min_size(Pos2::new(cl + 19.0 * i as f32, y), Vec2::splat(15.0));
                if swatch(ui, sr, id.with(("rc", i)), hex(hx)) {
                    act = InspAct::Color(parse_color(hx).unwrap());
                }
            }
            y += 15.0 + 6.0;
        }
        let mut slider = |ui: &mut Ui, y: f32, k: usize, label: &str, lo: i64, hi: i64, suffix: &str| -> Option<i64> {
            // 25 px row, its 18 px label / slider sitting 3 px below the top
            let r = row(y, 24.0);
            let lw = label_w(ui, label, &micro);
            text_at(ui, r, label, micro.clone(), p.fg);
            let vr = Rect::from_min_max(Pos2::new(cr - 30.0, y), Pos2::new(cr, y + 24.0));
            let sr = Rect::from_min_max(Pos2::new(cl + lw + 6.0, y), Pos2::new(cr - 36.0, y + 24.0));
            let mut v = self.sliders[k];
            let resp = ui.interact(sr, id.with(("slider", k)), Sense::click_and_drag());
            let span = (sr.width() - 15.0) as i64;
            let mut changed = None;
            if resp.is_pointer_button_down_on() || resp.dragged() || resp.clicked() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    let nv = slider_val(lo, hi, (pp.x - sr.left() - 7.5).round() as i64, span);
                    if nv != v {
                        v = nv;
                        self.sliders[k] = nv;
                        changed = Some(nv);
                    }
                }
            }
            let cy = sr.center().y;
            let hx = sr.left() + slider_pos(lo, hi, v, span) as f32;
            let g = Rect::from_min_max(Pos2::new(sr.left(), cy - 2.0), Pos2::new(sr.right(), cy + 2.0));
            pa.rect_filled(g, 0.0, p.border);
            pa.rect_filled(Rect::from_min_max(g.min, Pos2::new(hx + 7.5, g.bottom())), 0.0, p.acc);
            let hr = Rect::from_min_size(Pos2::new(hx, cy - 8.0), Vec2::new(15.0, 16.0));
            pa.rect(hr, 6.0, Color32::WHITE, Stroke::new(1.0, p.acc), StrokeKind::Inside);
            qt_text(ui, &pa, vr.right(), vr, Align::Max, &format!("{v}{suffix}"), micro.clone(), p.fgdim);
            changed
        };
        if t.is_stroke() {
            if let Some(v) = slider(ui, y, 0, "Stroke", 1, 20, "") {
                act = InspAct::Prop(Prop::Width(v));
            }
            y += 31.0;
        }
        if t.is_dashable() {
            let r = row(y, 20.0);
            let ws = qt_split(r.width() - 8.0, 3);
            text_at(ui, Rect::from_min_size(r.min, Vec2::new(ws[0], 20.0)), "Dash", micro.clone(), p.fg);
            let dashed = s.is_dashed();
            let x1 = cl + ws[0] + 4.0;
            let x2 = x1 + ws[1] + 4.0;
            if Btn::new(Rect::from_min_size(Pos2::new(x1, y), Vec2::new(ws[1], 20.0)), id.with("solid"), Look::Insp, f10.clone()).label("Solid").checked(!dashed).show(ui, p).clicked() {
                act = InspAct::Prop(Prop::Dashed(false));
            }
            if Btn::new(Rect::from_min_size(Pos2::new(x2, y), Vec2::new(ws[2], 20.0)), id.with("dashed"), Look::Insp, f10.clone()).label("Dashed").checked(dashed).show(ui, p).clicked() {
                act = InspAct::Prop(Prop::Dashed(true));
            }
            y += 26.0;
        }
        if t == Kind::Blur {
            if let Some(v) = slider(ui, y, 1, "Strength", 1, 10, "") {
                act = InspAct::Prop(Prop::Strength(v));
            }
            y += 31.0;
        } else {
            if let Some(v) = slider(ui, y, 2, "Opacity", 10, 100, "%") {
                act = InspAct::Prop(Prop::Opacity(v as f64 / 100.0));
            }
            y += 31.0;
        }
        let is_text = t == Kind::Text;
        let show_label = t.is_dashable();
        if is_text || show_label {
            let lbl = if is_text { "Text" } else { "Label" };
            let r = row(y, 26.0);
            let lw = label_w(ui, lbl, &micro);
            text_at(ui, r, lbl, micro.clone(), p.fg);
            let er = Rect::from_min_max(Pos2::new(cl + lw + 4.0, y), Pos2::new(cr, y + 26.0));
            pa.rect(er, 4.0, p.surf2, Stroke::new(1.0, p.border), StrokeKind::Inside);
            let ef = reg(ui_px(inp, 11.0));
            let rowh = ui.ctx().fonts_mut(|f| f.row_height(&ef));
            // border 1 + padding 6 + QLineEdit's 2 px text margin
            let inner = Rect::from_min_size(Pos2::new(er.left() + 9.0, er.center().y - rowh / 2.0), Vec2::new(er.width() - 18.0, rowh));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(Align::Min)));
            child.set_clip_rect(inner.intersect(ui.clip_rect()));
            let rr = child.add(
                egui::TextEdit::singleline(&mut self.insp_text)
                    .id(Id::unique("snap_insp_edit"))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .font(ef)
                    .text_color(p.fg)
                    .desired_width(inner.width()),
            );
            if rr.changed() {
                act = InspAct::Text;
            }
            y += 32.0;
        }
        let show_font = is_text || (show_label && s.label_str().is_some());
        if show_font {
            if let Some(v) = slider(ui, y, 3, "Font", 10, 72, "") {
                act = InspAct::Font(v);
            }
            y += 31.0;
        }
        // arrange
        {
            let r = row(y, 20.0);
            let lw = label_w(ui, "Arrange", &micro);
            text_at(ui, r, "Arrange", micro.clone(), p.fg);
            let ws = qt_split(r.width() - lw - 4.0 - 16.0, 5);
            let mut x = cl + lw + 4.0;
            for (i, (lbl, tip, a)) in [("⤓", "Send to back", "back"), ("‹", "Send backward", "backward"), ("›", "Bring forward", "forward"), ("⤒", "Bring to front", "front"), ("Dup", "Duplicate (Ctrl+D)", "dup")].iter().enumerate() {
                let br = Rect::from_min_size(Pos2::new(x, y), Vec2::new(ws[i], 20.0));
                if Btn::new(br, id.with(("arr", i)), Look::Insp, f10.clone()).label(lbl).show(ui, p).on_hover_text(*tip).clicked() {
                    act = InspAct::Arrange(a);
                }
                x += ws[i] + 4.0;
            }
        }

        match act {
            InspAct::None => {}
            InspAct::Delete => self.ed.delete_selected(),
            InspAct::Color(c) => self.ed.set_shape_prop(Prop::Color(c)),
            InspAct::Custom => {
                let c = self.ed.sel_shape().map(|s| s.color_or_white()).unwrap_or([255, 0, 0, 255]);
                self.picker = Some((Eyedrop::Shape, of_rgba(c)));
                self.picker_placed = false;
            }
            InspAct::Eyedrop => self.ed.arm_eyedrop(Eyedrop::Shape),
            InspAct::Prop(pr) => self.ed.set_shape_prop(pr),
            InspAct::Text => {
                let t = self.insp_text.clone();
                self.ed.inspector_text(&t);
            }
            InspAct::Font(v) => self.ed.inspector_font(v),
            InspAct::Arrange("dup") => self.ed.duplicate_selected(),
            InspAct::Arrange(d) => self.ed.z_selected(d),
        }
    }

    // ------------------------------------------------------------ inline text

    /// `_text_input` over the canvas.
    fn text_overlay(&mut self, ui: &mut Ui, geo: &CanvasGeo) {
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
        let te = self.ed.text_edit.as_mut().unwrap();
        let (x, y, w, h, px) = te.geom;
        let r = Rect::from_min_size(geo.canvas.min + Vec2::new(x as f32, y as f32), Vec2::new(w as f32, h as f32));
        let pa = ui.painter().clone();
        // The app-wide QLineEdit rule supplies the corner radius.
        pa.rect_filled(r, TE_RADIUS, Color32::from_black_alpha(90));
        let b = Color32::from_rgba_unmultiplied(255, 255, 255, 180);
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
        child.visuals_mut().text_cursor.stroke = Stroke::new(1.0, Color32::WHITE);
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

    fn modal_frame(&self, ctx: &egui::Context, id: Id, client: Vec2, fill: Color32, title: &str, placed: bool, title_fix: f32) -> egui::Window<'static> {
        let size = client + Vec2::new(2.0, TITLE_H + title_fix + 1.0);
        crate::win::activate(ctx, egui::Order::Foreground, id, true);
        let mut win = egui::Window::new(title.to_string())
            .id(id)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(true)
            .fade_in(false)
            .fade_out(false)
            .frame(egui::Frame::window(&ctx.global_style()).fill(fill).inner_margin(0))
            .default_size(size)
            .min_size(size);
        if !placed {
            win = crate::win::opening(ctx, egui::Order::Foreground, id, &format!("box {title}"), self.win_rect, size).apply(win);
        }
        win
    }

    #[cfg(test)]
    pub fn test_open_box(&mut self, error: bool) {
        if error {
            self.error = Some("Could not save image:\n/tmp/a.png".into());
            self.error_placed = false;
        } else {
            self.shortcuts_open = true;
            self.sc_placed = false;
        }
    }

    /// `_ShortcutsDialog`
    fn shortcuts_window(&mut self, ctx: &egui::Context, inp: &SnapInput, p: &Pal) {
        let base = inp.base;
        let kf = crate::fonts::generic_mono_bold(base);
        let f = reg(base);
        let mut widths = [0.0f32; 4];
        ctx.fonts_mut(|fo| {
            for (i, (k, d)) in SHORTCUTS.iter().enumerate() {
                let c = (i / 10) * 2;
                widths[c] = widths[c].max((fo.layout_job(key_job(k, &kf, Color32::WHITE)).size().x + sf_tracking(base)).ceil());
                widths[c + 1] = widths[c + 1].max((fo.layout_no_wrap(d.to_string(), f.clone(), Color32::WHITE).size().x - 0.09).ceil());
            }
        });
        let client = Vec2::new(40.0 + widths.iter().sum::<f32>() + 60.0, 268.0);
        let mut open = true;
        let mut clear = false;
        let id = Id::unique("snapshot_shortcuts");
        let win = self.modal_frame(ctx, id, client, p.surf, "Keyboard Shortcuts", self.sc_placed, self.title_fix);
        win.open(&mut open).show(ctx, |ui| {
            let c = client_rect(ui);
            if std::env::var_os("BTF_VIEWER_TEST_SNAPSHOT").is_some() {
                eprintln!("SHORTCUTS_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            let xs = [c.left() + 20.0, c.left() + 20.0 + widths[0] + 20.0, c.left() + 60.0 + widths[0] + widths[1], c.left() + 80.0 + widths[0] + widths[1] + widths[2]];
            for (i, (k, d)) in SHORTCUTS.iter().enumerate() {
                let col = (i / 10) * 2;
                let y = c.top() + 16.0 + 20.0 * (i % 10) as f32;
                key_text(ui, Pos2::new(xs[col], y), 14.0, k, &kf, p.text);
                text_at(ui, Rect::from_min_size(Pos2::new(xs[col + 1], y), Vec2::new(widths[col + 1], 14.0)), d, f.clone(), p.text);
            }
            let br = Rect::from_min_size(Pos2::new(c.left() + 20.0, c.top() + 220.0), Vec2::new(c.width() - 40.0, 32.0));
            if Btn::new(br, id.with("clear"), Look::Secondary, f.clone()).label("Clear all annotations").show(ui, p).clicked() {
                clear = true;
            }
            ui.allocate_rect(c, Sense::hover());
        });
        self.sc_placed = true;
        if clear {
            self.ed.clear_all();
            self.shortcuts_open = false;
        }
        if !open {
            self.shortcuts_open = false;
        }
    }

    /// `QColorDialog.getColor(…, "Pick Colour")` stand-in.
    fn picker_window(&mut self, ctx: &egui::Context, inp: &SnapInput, p: &Pal) {
        let Some((target, mut col)) = self.picker else {
            return;
        };
        let client = Vec2::new(300.0, 330.0);
        let id = Id::unique("snapshot_picker");
        let mut open = true;
        let mut done: Option<bool> = None;
        let win = self.modal_frame(ctx, id, client, inp.tk.win_bg, "Pick Colour", self.picker_placed, self.title_fix);
        win.open(&mut open).show(ctx, |ui| {
            let c = client_rect(ui);
            ui.scope_builder(egui::UiBuilder::new().max_rect(c.shrink2(Vec2::new(12.0, 12.0))), |ui| {
                ui.spacing_mut().slider_width = c.width().min(c.height() - 30.0) - 24.0;
                egui::widgets::color_picker::color_picker_color32(ui, &mut col, egui::widgets::color_picker::Alpha::Opaque);
            });
            let base = inp.base;
            let f = reg(base);
            let ok_w = label_w(ui, "OK", &f) + 34.0;
            let ca_w = label_w(ui, "Cancel", &f) + 34.0;
            let by = c.bottom() - 12.0 - 28.0;
            let or = Rect::from_min_size(Pos2::new(c.right() - 12.0 - ok_w, by), Vec2::new(ok_w, 28.0));
            let cr = Rect::from_min_size(Pos2::new(or.left() - 8.0 - ca_w, by), Vec2::new(ca_w, 28.0));
            if Btn::new(cr, id.with("cancel"), Look::Insp, f.clone()).label("Cancel").show(ui, p).clicked() {
                done = Some(false);
            }
            if Btn::new(or, id.with("ok"), Look::Insp, f).label("OK").show(ui, p).clicked() {
                done = Some(true);
            }
            ui.allocate_rect(c, Sense::hover());
        });
        self.picker_placed = true;
        self.picker = Some((target, col));
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = Some(false);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            done = done.or(Some(true));
        }
        if !open {
            done = Some(false);
        }
        if let Some(ok) = done {
            self.picker = None;
            if ok {
                let c: Rgba = [col.r(), col.g(), col.b(), 255];
                match target {
                    Eyedrop::Default => self.ed.apply_default_color(c),
                    Eyedrop::Shape => self.ed.set_shape_prop(Prop::Color(c)),
                }
            }
        }
    }

    fn error_window(&mut self, ctx: &egui::Context, inp: &SnapInput) {
        let Some(msg) = self.error.clone() else {
            return;
        };
        let base = inp.base;
        let f = reg(base);
        let lines: Vec<&str> = msg.lines().collect();
        let w = ctx.fonts_mut(|fo| lines.iter().map(|l| fo.layout_no_wrap(l.to_string(), f.clone(), Color32::WHITE).size().x).fold(0.0f32, f32::max));
        let client = Vec2::new((w + 40.0).clamp(240.0, 700.0), 60.0 + 16.0 * lines.len() as f32 + 36.0);
        let id = Id::unique("snapshot_error");
        let mut open = true;
        let mut close = false;
        let win = self.modal_frame(ctx, id, client, inp.tk.win_bg, "Save Error", self.error_placed, self.title_fix);
        let p = pal(inp.tk);
        win.open(&mut open).show(ctx, |ui| {
            let c = client_rect(ui);
            for (i, l) in lines.iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(c.left() + 20.0, c.top() + 20.0 + 16.0 * i as f32), Vec2::new(c.width() - 40.0, 16.0));
                text_at(ui, r, l, f.clone(), inp.tk.fg);
            }
            let ow = label_w(ui, "OK", &f) + 34.0;
            let br = Rect::from_min_size(Pos2::new(c.right() - 16.0 - ow, c.bottom() - 16.0 - 28.0), Vec2::new(ow, 28.0));
            if Btn::new(br, id.with("ok"), Look::Insp, f.clone()).label("OK").text(inp.tk.fg).show(ui, &p).clicked() {
                close = true;
            }
            ui.allocate_rect(c, Sense::hover());
        });
        self.error_placed = true;
        if close || !open || ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
            self.error = None;
        }
    }
}

/// Tracking CoreText adds after every SF glyph (fitted to `QFontMetricsF`
/// advances at 11 px).
fn sf_tracking(px: f32) -> f32 {
    if cfg!(target_os = "macos") {
        px * 0.122 / 11.0
    } else {
        0.0
    }
}

/// Shortcut key label text.
fn key_job(s: &str, f: &egui::FontId, c: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(s, 0.0, egui::TextFormat { font_id: f.clone(), color: c, extra_letter_spacing: sf_tracking(f.size), ..Default::default() });
    job
}

fn key_text(ui: &Ui, at: Pos2, h: f32, s: &str, f: &egui::FontId, c: Color32) {
    let g = ui.painter().layout_job(key_job(s, f, c));
    let (mut qasc, mut qh, easc) = crate::compare_dialog::qt_fm(ui, f);
    if cfg!(target_os = "macos") {
        // CoreText's SF metrics (ascent 10.625, descent 2.3125 at 11 px)
        qasc = f.size * 10.625 / 11.0;
        qh = qasc.round() + (f.size * 2.3125 / 11.0).round();
    }
    let base = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(easc);
    ui.painter().galley(Pos2::new(at.x, at.y + (h - qh) / 2.0 + qasc - base), g, c);
}

/// The window's client area with the top edge on a whole point.
fn client_rect(ui: &mut Ui) -> Rect {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let top = ui.max_rect().top();
    let pad = top.ceil() - top;
    if pad > 0.01 {
        ui.add_space(pad);
    }
    let full = ui.max_rect();
    Rect::from_min_max(Pos2::new(full.left(), full.top() + pad), full.max)
}

enum InspAct {
    None,
    Delete,
    Color(Rgba),
    Custom,
    Eyedrop,
    Prop(Prop),
    Text,
    Font(i64),
    Arrange(&'static str),
}

/// `_build_inspector` height for the rows `_update_inspector` shows
/// (margins 8, border 1, spacing 6).
fn inspector_height(snap: &btf_core::snapshot::InspSnap) -> f32 {
    let s = &snap.shape;
    let t = s.kind;
    let mut h = 18.0 + 20.0;
    if t != Kind::Blur {
        h += 21.0;
    }
    if !snap.recent.is_empty() && t != Kind::Blur {
        h += 21.0;
    }
    if t.is_stroke() {
        h += 31.0;
    }
    if t.is_dashable() {
        h += 26.0;
    }
    h += 31.0; // strength or opacity
    let is_text = t == Kind::Text;
    if is_text || t.is_dashable() {
        h += 32.0;
    }
    if is_text || (t.is_dashable() && s.label_str().is_some()) {
        h += 31.0;
    }
    h + 26.0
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

fn swatch(ui: &mut Ui, r: Rect, id: Id, c: Color32) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    ui.painter().rect(r, 6.0, c, Stroke::new(1.0, SWATCH_BORDER), StrokeKind::Inside);
    resp.clicked()
}

/// `_ui_px(ref_px)`.
fn ui_px(inp: &SnapInput, ref_px: f32) -> f32 {
    (ref_px * inp.ui_pt / 8.0).round().max(10.0)
}

fn tool_icon(t: Tool) -> (&'static str, &'static str) {
    match t {
        Tool::Select => ("snap_select", icons::IC_SNAP_SELECT),
        Tool::Arrow => ("snap_arrow", icons::IC_SNAP_ARROW),
        Tool::DblArrow => ("snap_dblarrow", icons::IC_SNAP_DBLARROW),
        Tool::Line => ("snap_line", icons::IC_SNAP_LINE),
        Tool::Rect => ("snap_rect", icons::IC_SNAP_RECT),
        Tool::Circle => ("snap_circle", icons::IC_SNAP_CIRCLE),
        Tool::Text => ("snap_text", icons::IC_SNAP_TEXT),
        Tool::Highlight => ("snap_highlight", icons::IC_SNAP_HIGHLIGHT),
        Tool::Badge => ("snap_badge", icons::IC_SNAP_BADGE),
        Tool::Blur => ("snap_blur", icons::IC_SNAP_BLUR),
        Tool::Crop => ("snap_crop", icons::IC_SNAP_CROP),
    }
}

/// The inspector's eyedropper glyph (`_build_inspector`).
const EYEDROP_SVG: &str = r##"<path d="M10.5 2.5a2 2 0 0 1 3 3L7 12l-3 1 1-3z" fill="none" stroke="#b0b0cc" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"##;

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

/// The dialog's golden-ratio opening size (`_build_ui` tail).
fn golden_size(ed: &Editor, avail: Vec2) -> Vec2 {
    const PHI: f64 = 1.618;
    let w0 = ed.disp_w as f64 + 96.0;
    let h0 = ed.disp_h as f64 + 150.0;
    let (mut gw, mut gh) = if w0 >= h0 * PHI { (w0, w0 / PHI) } else { (h0 * PHI, h0) };
    let max_w = (avail.x as f64 - 40.0).min(1600.0);
    let max_h = (avail.y as f64 - 80.0).min(1000.0);
    if gw > max_w {
        gw = max_w;
        gh = gw / PHI;
    }
    if gh > max_h {
        gh = max_h;
        gw = gh * PHI;
    }
    Vec2::new(round_int(gw) as f32, round_int(gh) as f32)
}

/// `_SHORTCUTS`
const SHORTCUTS: [(&str, &str); 20] = [
    ("V", "Select / move"),
    ("A / D", "Arrow / double arrow"),
    ("L", "Line"),
    ("R / O", "Rectangle / ellipse"),
    ("T", "Text"),
    ("H", "Highlighter"),
    ("S", "Numbered badge"),
    ("B", "Blur / redact"),
    ("C", "Crop"),
    ("1 - 9, 0", "Set stroke width"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+D", "Duplicate selection"),
    ("Delete", "Delete selection / crop"),
    ("Arrows", "Nudge selection (Shift = x10)"),
    ("[ / ]", "Send back / bring forward"),
    ("Ctrl+wheel / pinch", "Zoom to cursor"),
    ("Space + drag", "Pan"),
    ("Esc", "Deselect, back to Select"),
    ("?", "This panel"),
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
                let inp = SnapInput { tk: &self.tk, base: 11.0, ui_pt: 8.0 };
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
            self.ed.test_canvas.min + Vec2::new(x, y)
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

        fn insp(&self) -> Rect {
            let geo = CanvasGeo { canvas: self.ed.test_canvas, vis: self.ed.test_canvas };
            self.ed.inspector_rect(&geo).expect("inspector shown")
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
        let c = h.ed.test_canvas;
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
        // The rail's Select button (dialog client = canvas - 253, -109).
        let origin = h.ed.test_canvas.min - Vec2::new(253.0, 109.0);
        h.click(origin + Vec2::new(23.0, 79.0));
        h.step(vec![]);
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
    fn inspector_blocks_the_canvas_and_edits_the_shape() {
        let mut h = H::new();
        h.rect_selected();
        let r = h.insp();
        assert_eq!(r.width(), 250.0);
        let before = h.ed.ed.shapes.clone();
        // Blank part of the panel: neither deselects nor moves the shape.
        h.click(r.left_top() + Vec2::new(120.0, 14.0));
        assert!(h.ed.ed.insp.is_some());
        assert_eq!(h.ed.ed.shapes.len(), before.len());
        // "Dashed"
        let y = r.top() + 9.0 + 26.0 + 21.0 + 31.0 + 10.0;
        h.click(Pos2::new(r.right() - 40.0, y));
        assert!(h.ed.ed.shapes[0].is_dashed());
    }

    #[test]
    fn inspector_label_takes_letters() {
        let mut h = H::new();
        h.rect_selected();
        let r = h.insp();
        let y = r.top() + 9.0 + 26.0 + 21.0 + 31.0 + 26.0 + 31.0 + 13.0;
        h.click(Pos2::new(r.left() + 120.0, y));
        h.step(vec![]);
        h.typed("tab");
        assert_eq!(h.ed.ed.shapes[0].label.as_deref(), Some("tab"));
        assert_eq!(h.ed.ed.tool, Tool::Select);
    }

    #[test]
    fn stroke_slider_drags() {
        let mut h = H::new();
        h.rect_selected();
        let r = h.insp();
        let y = r.top() + 9.0 + 26.0 + 21.0 + 12.0;
        h.drag(Pos2::new(r.left() + 60.0, y), Pos2::new(r.right() - 48.0, y));
        assert_eq!(h.ed.ed.shapes[0].width, Some(20));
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
        let shown = |h: &H| (p - h.ed.test_canvas.min) / h.ed.ed.scale as f32;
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
        let edge = h.ed.test_canvas.min - Vec2::splat(6.0);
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
        let c = h.ed.test_canvas.min + Vec2::new(300.0, 300.0);
        h.drag(c, c - Vec2::new(80.0, 60.0));
        h.step(vec![]);
        assert_eq!(h.ed.scroll, Vec2::new(80.0, 60.0));
        h.step(vec![sp(false)]);
        assert!(h.ed.ed.shapes.is_empty() && !h.ed.ed.space_down);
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
        assert_eq!(h.ed.test_canvas.size(), Vec2::new(640.0, 480.0));
    }

    #[test]
    fn colour_menu_picks_a_preset() {
        let mut h = H::new();
        let origin = h.ed.test_canvas.min - Vec2::new(253.0, 109.0);
        h.click(origin + Vec2::new(17.0 + 24.0 + 4.0 + 11.0, 27.0));
        h.step(vec![]);
        assert!(egui::Popup::is_any_open(&h.ctx));
        // Menu under the button: 4th swatch of the first row.
        h.click(origin + Vec2::new(45.0 + 15.0 + 72.0 + 10.0, 38.0 + 15.0 + 10.0));
        h.step(vec![]);
        assert_eq!(h.ed.ed.color, parse_color(PRESET_COLORS[3]).unwrap());
        assert!(!egui::Popup::is_any_open(&h.ctx) && h.ed.ed.shapes.is_empty());
    }

    #[test]
    fn custom_picker_applies_on_enter_and_not_on_escape() {
        let mut h = H::new();
        let c0 = h.ed.ed.color;
        h.ed.picker = Some((Eyedrop::Default, Color32::from_rgb(1, 2, 3)));
        h.step(vec![]);
        h.key(egui::Key::Escape);
        assert!(h.ed.picker.is_none() && h.ed.open);
        assert_eq!(h.ed.ed.color, c0);
        h.ed.picker = Some((Eyedrop::Default, Color32::from_rgb(1, 2, 3)));
        h.step(vec![]);
        h.key(egui::Key::Enter);
        assert!(h.ed.picker.is_none());
        assert_eq!(h.ed.ed.color, [1, 2, 3, 255]);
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

        let bad = std::path::Path::new("/nonexistent-dir/x.png");
        h.ed.save_to(&ctx, bad);
        assert_eq!(h.ed.error.as_deref(), Some("Could not save image:\n/nonexistent-dir/x.png"));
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

    #[test]
    fn slider_positions_match_qstyle() {
        // Endpoints and a round trip over the inspector's ranges.
        for (lo, hi, span) in [(1, 20, 142), (10, 100, 128), (1, 10, 131), (10, 72, 149)] {
            assert_eq!(slider_pos(lo, hi, lo, span), 0);
            assert_eq!(slider_pos(lo, hi, hi, span), span);
            for v in lo..=hi {
                assert_eq!(slider_val(lo, hi, slider_pos(lo, hi, v, span), span), v);
            }
        }
        assert_eq!(qt_split(220.0, 3), vec![73.0, 74.0, 73.0]);
    }
}
