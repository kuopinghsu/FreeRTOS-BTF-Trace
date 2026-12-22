//! Settings dialog (`stats._SettingsDialog`): page list on the left
//! (Appearance | Display | Layout | AI), Reset / Cancel / OK below.
//! What is changed shows at once; Cancel takes it back, OK saves it.
//! The AI page binds to `btf_core::ai::settings_page::AiSettingsPage`, whose
//! behaviour is parity-checked against the Qt dialog
//! (`tools/ai_settings_parity.py`).

use crate::app::{font_px, BtfApp, ViewCfg};
use crate::compare_dialog::qt_text;
use crate::form::{combo_at, edit_at, edit_combo_at, help_at, mid, section_at, spin_at, switch_at, tip, Look, Metrics, Range};
use crate::icons;
use crate::notebook_dialog::{adv, plain_text_edit_at, qbtn_at, qt_scroll, reg, semi, text_at};
use btf_core::ai::client;
use btf_core::ai::pyjson::{self, Opts};
use btf_core::ai::settings_page::{self as sp, AiSettingsPage, StatusKind};
use egui::{Align, Color32, CornerRadius, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::mpsc::{self, TryRecvError};

pub const PAGES: [(&str, &str); 4] = [
    ("Appearance", icons::IC_SET_APPEARANCE),
    ("Display", icons::IC_SET_DISPLAY),
    ("Layout", icons::IC_SET_LAYOUT),
    ("AI", icons::IC_SET_AI),
];

/// The dialog's size without its title bar, and the least it can be.
const SIZE: Vec2 = Vec2::new(768.0, 700.0);
const MIN: Vec2 = Vec2::new(640.0, 400.0);
const FOOTER_H: f32 = 50.0;
/// `_INPUT_W`: spin boxes and short combo boxes.
const INPUT_W: f32 = 110.0;
/// Page margins: left, top, right, bottom.
const MARGIN: [f32; 4] = [20.0, 16.0, 20.0, 12.0];

enum TestMsg {
    Progress(String),
    Done(Result<String, String>),
}

/// Open-dialog state (created by `BtfApp::open_settings_at`).
pub struct SettingsUi {
    pub page: usize,
    pub ai: AiSettingsPage,
    snap_dark: bool,
    snap_cfg: ViewCfg,
    snap_ui_pt: f32,
    snap_link: bool,
    snap_panels: [bool; 6],
    /// Statistics pins, order and folding before a Reset.
    snap_stats: Option<crate::stats_panel::Layout>,
    /// Analysis thresholds being edited: they apply on OK.
    cpu_budget: f64,
    pub(crate) deadlines: String,
    test_rx: Option<mpsc::Receiver<TestMsg>>,
    list_rx: Option<mpsc::Receiver<Result<Vec<String>, String>>>,
    open_model_popup: bool,
    /// A button had the keyboard in the last frame: Enter presses it.
    button_focus: bool,
}

impl SettingsUi {
    pub fn new(app: &mut BtfApp, page: &str) -> Self {
        let cfg = crate::ai_panel::read_ai_settings(&app.rc);
        let enabled = btf_core::ai::settings::enabled(&cfg);
        SettingsUi {
            page: PAGES.iter().position(|p| p.0 == page).unwrap_or(0),
            ai: AiSettingsPage::from_cfg(&cfg, enabled),
            snap_dark: app.dark,
            snap_cfg: app.cfg.clone(),
            snap_ui_pt: app.ui_font_pt(),
            snap_link: app.link_viewports,
            snap_panels: panels(app).map(|(on, _)| *on),
            snap_stats: None,
            cpu_budget: (app.thresholds.cpu_budget_pct.clamp(0.0, 100.0) * 10.0).round() / 10.0,
            deadlines: app.rc.get("analysis", "task_deadlines"),
            test_rx: None,
            list_rx: None,
            open_model_popup: false,
            button_focus: false,
        }
    }

    fn busy(&self) -> bool {
        self.test_rx.is_some() || self.list_rx.is_some()
    }
}

/// The panels one can switch off, in the dialog's order.
fn panels(app: &mut BtfApp) -> [(&mut bool, &'static str); 6] {
    [
        (&mut app.show_legend, "Legend panel"),
        (&mut app.show_stats, "Statistics panel"),
        (&mut app.show_marks, "Marks panel"),
        (&mut app.show_find, "Find panel"),
        (&mut app.show_ai, "AI Assistant panel"),
        (&mut app.show_cpu_load, "CPU load graph"),
    ]
}

/// `_dialog_ss` colours.
struct Pal {
    footer: Color32,
    side: Color32,
    side_text: Color32,
    side_sel: Color32,
    side_sel_text: Color32,
    side_hover: Color32,
    accent_hover: Color32,
    nav_icon: Color32,
    cancel_fg: Color32,
    cancel_border: Color32,
    cancel_hover: Color32,
    cancel_hover_fg: Color32,
    look: Look,
}

fn pal(dark: bool) -> Pal {
    let h = |s: &str| Color32::from_hex(s).unwrap_or(Color32::GRAY);
    let tk = crate::theme::tokens(dark);
    if dark {
        Pal {
            footer: h("#252526"),
            side: h("#1E1E1E"),
            side_text: h("#AAAAAA"),
            side_sel: h("#37373D"),
            side_sel_text: h("#FFFFFF"),
            side_hover: h("#2A2D2E"),
            accent_hover: h("#1565C0"),
            nav_icon: h("#9E9E9E"),
            cancel_fg: h("#AAAAAA"),
            cancel_border: h("#555555"),
            cancel_hover: h("#2A2D2E"),
            cancel_hover_fg: h("#CCCCCC"),
            look: Look {
                dark,
                input: h("#3C3C3C"),
                input_fg: h("#D4D4D4"),
                border: h("#555555"),
                focus: h("#4A9EFF"),
                accent: h("#0E4D80"),
                switch_off: h("#555555"),
                sep: h("#3A3A3A"),
                text: tk.fg,
                help: h("#888888"),
                page: tk.win_bg,
            },
        }
    } else {
        Pal {
            footer: h("#FAFAFA"),
            side: h("#F0F0F0"),
            side_text: h("#555555"),
            side_sel: h("#E8ECF0"),
            side_sel_text: h("#1E1E1E"),
            side_hover: h("#EBEBEB"),
            accent_hover: h("#1472B5"),
            nav_icon: h("#6B6B6B"),
            cancel_fg: h("#555555"),
            cancel_border: h("#AAAAAA"),
            cancel_hover: h("#E5E5E5"),
            cancel_hover_fg: h("#1E1E1E"),
            look: Look {
                dark,
                input: h("#FFFFFF"),
                input_fg: h("#1E1E1E"),
                border: h("#AAAAAA"),
                focus: h("#005A9E"),
                accent: h("#005A9E"),
                switch_off: h("#B8B8B8"),
                sep: h("#CCCCCC"),
                text: tk.fg,
                help: h("#888888"),
                page: tk.win_bg,
            },
        }
    }
}

/// A button below the pages, `w` wide at least.
fn footer_btn(ui: &mut Ui, p: &Pal, m: &Metrics, r: Rect, text: &str, primary: bool) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(text), Sense::click());
    let (hot, focus) = (resp.hovered(), resp.has_focus());
    let l = &p.look;
    let (fill, fg, line) = match (primary, hot) {
        (true, _) => (if hot || focus { p.accent_hover } else { l.accent }, Color32::WHITE, Stroke::NONE),
        (_, true) => (p.cancel_hover, p.cancel_hover_fg, Stroke::new(1.0, l.help)),
        _ => (Color32::TRANSPARENT, p.cancel_fg, Stroke::new(1.0, p.cancel_border)),
    };
    let line = if focus && !primary { Stroke::new(2.0, l.focus) } else { line };
    ui.painter().rect(r, CornerRadius::same(9), fill, line, StrokeKind::Inside);
    let f = if primary { semi(m.px) } else { reg(m.px) };
    qt_text(ui, ui.painter(), r.center().x, mid(r), Align::Center, text, f, fg);
    resp
}

/// Cancel: takes the live preview back (`_apply_settings_preview(_snap)`).
pub(crate) fn cancel(app: &mut BtfApp, ctx: &egui::Context) {
    let Some(st) = app.settings_ui.take() else { return };
    let look_changed = app.dark != st.snap_dark || app.ui_font_pt() != st.snap_ui_pt;
    app.dark = st.snap_dark;
    app.set_ui_font_pt(st.snap_ui_pt);
    app.cfg = st.snap_cfg;
    app.link_viewports = st.snap_link;
    for ((on, _), was) in panels(app).into_iter().zip(st.snap_panels) {
        *on = was;
    }
    if let Some(s) = st.snap_stats {
        app.stats.set_layout(s);
    }
    if look_changed {
        app.apply_theme(ctx);
    }
}

fn deadlines_id() -> Id {
    Id::unique("settings_task_deadlines")
}

/// Render the dialog; returns true when it closed.
pub fn show(app: &mut BtfApp, ctx: &egui::Context) -> bool {
    let Some(mut st) = app.settings_ui.take() else { return true };
    poll_workers(&mut st, ctx);
    let p = pal(app.dark);
    let m = Metrics::new(app.ui_font_pt(), app.ui_font_px());
    let before = (app.dark, app.ui_font_pt());
    let mut result: Option<bool> = None; // Some(true)=OK, Some(false)=Cancel
    let mut open = true;
    let id = Id::unique("settings_dialog");
    if crate::win::is_active(ctx, id) && !egui::Popup::is_any_open(ctx) {
        keys(&mut st, ctx, &mut result);
    }
    let w = crate::win::Client { id, title: "Settings", size: SIZE, min: MIN, modal: true, fill: p.look.page };
    crate::win::client(ctx, w, &mut open, |ui, rect| {
        let foot = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - FOOTER_H), rect.max);
        let body = Rect::from_min_max(rect.min, Pos2::new(rect.right(), foot.top() - 1.0));
        ui.painter().rect_filled(foot, 0.0, p.footer);
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left(), body.bottom()), Pos2::new(rect.right(), foot.top())), 0.0, p.look.sep);
        let side = sidebar(ui, &p, &m, &mut st, body);
        ui.painter().rect_filled(Rect::from_min_max(side.right_top(), Pos2::new(side.right() + 1.0, side.bottom())), 0.0, p.look.sep);
        let page = Rect::from_min_max(Pos2::new(side.right() + 1.0, body.top()), body.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("settings_page", st.page)).max_rect(page));
        child.set_clip_rect(page.intersect(ui.clip_rect()));
        match st.page {
            0 => page_appearance(&mut child, &p, &m, app),
            1 => page_display(&mut child, &p, &m, &mut st, app),
            2 => page_layout(&mut child, &p, &m, app),
            _ => page_ai(&mut child, &p, &m, &mut st, app),
        }
        let top = foot.top() + 8.0;
        let btn = |x0: f32, x1: f32| Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x1, top + 30.0));
        let wide = |ui: &Ui, s: &str, f: egui::FontId, more: f32| (adv(ui, s, &f).ceil() + more).max(88.0);
        let reset_w = wide(ui, "Reset to Defaults", reg(m.px), 50.0);
        let reset = footer_btn(ui, &p, &m, btn(foot.left() + 16.0, foot.left() + 16.0 + reset_w), "Reset to Defaults", false);
        let reset = tip(
            reset,
            "Restore built-in defaults, including Statistics pins, order, and expand/collapse. Also removes any AI presets \
             added by Import… and clears saved API keys, the AI chat, and what the AI saved (knowledge, templates, baseline, \
             experiments, memory). The Statistics panel updates immediately; OK writes them to btf_viewer.rc.",
        );
        st.button_focus |= reset.has_focus();
        if reset.clicked() {
            reset_defaults(app, &mut st);
        }
        let right = foot.right() - 16.0;
        let ok_l = right - wide(ui, "OK", semi(m.px), 48.0);
        let cancel_r = ok_l - 24.0;
        let cancel_w = wide(ui, "Cancel", reg(m.px), 50.0);
        let back = footer_btn(ui, &p, &m, btn(cancel_r - cancel_w, cancel_r), "Cancel", false);
        st.button_focus |= back.has_focus();
        if back.clicked() {
            result = Some(false);
        }
        if footer_btn(ui, &p, &m, btn(ok_l, right), "OK", true).clicked() {
            result = Some(true);
        }
    });
    if before != (app.dark, app.ui_font_pt()) {
        app.apply_theme(ctx);
    }
    if !open {
        result = Some(false);
    }
    match result {
        Some(true) => {
            accept(app, &mut st);
            true
        }
        Some(false) => {
            app.settings_ui = Some(st);
            cancel(app, ctx);
            true
        }
        None => {
            app.settings_ui = Some(st);
            false
        }
    }
}

/// Enter is OK unless a button or the text box has the keyboard; the arrow
/// keys change the page as long as nothing on it has.
fn keys(st: &mut SettingsUi, ctx: &egui::Context, result: &mut Option<bool>) {
    let focus = ctx.memory(|x| x.focused());
    let button = std::mem::take(&mut st.button_focus);
    if focus != Some(deadlines_id()) && !button && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        *result = Some(true);
    }
    if focus.is_none() {
        let (up, down) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown)));
        if up {
            st.page = st.page.saturating_sub(1);
        } else if down {
            st.page = (st.page + 1).min(PAGES.len() - 1);
        }
    }
}

/// The list of pages; returns the place it takes.
fn sidebar(ui: &mut Ui, p: &Pal, m: &Metrics, st: &mut SettingsUi, body: Rect) -> Rect {
    let widest = PAGES.iter().map(|(n, _)| adv(ui, n, &reg(m.px))).fold(0.0, f32::max).round();
    let rect = Rect::from_min_size(body.min, Vec2::new((64.0 + widest).max(140.0), body.height()));
    ui.painter().rect_filled(rect, 0.0, p.side);
    let mut y = rect.top() + 8.0;
    for (i, (name, icon)) in PAGES.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), m.nav));
        let resp = ui.interact(r, ui.scope_id().with(("settings_nav", i)), Sense::click());
        let sel = st.page == i;
        if sel {
            ui.painter().rect_filled(r, 0.0, p.side_sel);
            ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, p.look.accent);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, p.side_hover);
        }
        let x0 = r.left() + if sel { 18.0 } else { 19.0 };
        // Qt tints the icon of the selected entry.
        let img = icons::ic(name, icon, if sel { p.nav_icon.lerp_to_gamma(p.look.accent, 0.3) } else { p.nav_icon }, 16.0);
        img.paint_at(ui, Rect::from_min_size(Pos2::new(x0, r.center().y - 8.0), Vec2::splat(16.0)));
        let text = Rect::from_min_max(Pos2::new(x0 + 22.0, r.top()), r.max);
        text_at(ui, mid(text), name, reg(m.px), if sel { p.side_sel_text } else { p.side_text });
        if resp.clicked() {
            ui.memory_mut(|x| x.stop_text_input());
            st.page = i;
        }
        y += m.nav;
    }
    rect
}

/// A page that scrolls when it is higher than the dialog. `add` draws it
/// into the given place (as wide as the page) and returns its height.
fn page(ui: &mut Ui, room: Rect, add: impl FnOnce(&mut Ui, Rect) -> f32) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(room));
    qt_scroll(&mut child, |ui, look| {
        egui::ScrollArea::vertical().id_salt("settings_page_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_style(look);
            let at = ui.max_rect().min;
            let r = Rect::from_min_size(at, Vec2::new(ui.available_width(), room.height()));
            let h = add(ui, r);
            ui.allocate_rect(Rect::from_min_size(at, Vec2::new(r.width(), h)), Sense::hover());
        })
    });
}

/// A form being laid out from top to bottom (`QFormLayout`): the labels end
/// at a common edge, the fields start 16 px further on.
struct Form<'a> {
    ui: &'a mut Ui,
    l: Look,
    m: Metrics,
    left: f32,
    right: f32,
    field: f32,
    y: f32,
    gap: f32,
    spin_h: f32,
    /// The heading of the rows being added.
    section: &'static str,
    button_focus: bool,
}

impl<'a> Form<'a> {
    fn new(ui: &'a mut Ui, p: &Pal, m: &Metrics, room: Rect, labels: &[&str], gap: f32) -> Self {
        let left = room.left() + MARGIN[0];
        let widest = labels.iter().map(|s| adv(ui, s, &reg(m.px))).fold(0.0, f32::max).ceil();
        Form { ui, l: p.look, m: *m, left, right: room.right() - MARGIN[2], field: left + widest + 16.0, y: room.top() + MARGIN[1], gap, spin_h: m.spin, section: "", button_focus: false }
    }

    fn label(&self, text: &str) {
        let r = Rect::from_min_max(Pos2::new(self.left, self.y), Pos2::new(self.field - 16.0, self.y + self.m.row_label));
        qt_text(self.ui, self.ui.painter(), r.right(), mid(r), Align::Max, text, reg(self.m.px), self.l.text);
    }

    fn next(&mut self, h: f32) {
        self.y += h + self.gap;
    }

    fn short(&self, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(self.field, self.y), Vec2::new(INPUT_W, h))
    }

    fn wide(&self, h: f32) -> Rect {
        Rect::from_min_max(Pos2::new(self.field, self.y), Pos2::new(self.right.max(self.field + 240.0), self.y + h))
    }

    fn section(&mut self, text: &'static str) {
        self.section = text;
        section_at(self.ui, &self.l, &self.m, Pos2::new(self.left, (self.y + 16.0).round()), self.right, text);
        self.next(16.0 + self.m.label + 6.0);
    }

    fn switch(&mut self, on: &mut bool, text: &str, hint: &str) {
        let r = switch_at(self.ui, &self.l, &self.m, Pos2::new(self.field, self.y.round()), on, text);
        if !hint.is_empty() {
            tip(r, hint);
        }
        self.next(self.m.switch);
    }

    fn spin(&mut self, label: &str, v: &mut f64, range: Range, hint: &str) -> bool {
        self.label(label);
        let r = self.short(self.spin_h);
        let r = Rect::from_min_max(r.min.round(), r.max.round());
        let resp = tip(spin_at(self.ui, &self.l, &self.m, r, &format!("{} {label}", self.section), v, range), hint);
        self.next(self.spin_h);
        resp.changed()
    }

    fn spin_f32(&mut self, label: &str, v: &mut f32, range: Range, hint: &str) {
        let mut x = f64::from(*v);
        if self.spin(label, &mut x, range, hint) {
            *v = x as f32;
        }
    }

    fn spin_usize(&mut self, label: &str, v: &mut usize, range: Range, hint: &str) {
        let mut x = *v as f64;
        if self.spin(label, &mut x, range, hint) {
            *v = x as usize;
        }
    }

    fn combo(&mut self, label: &str, r: Rect, items: &[String], sel: Option<usize>, hint: &str) -> Option<usize> {
        self.label(label);
        let r = Rect::from_min_max(r.min.round(), r.max.round());
        let (resp, picked) = combo_at(self.ui, &self.l, &self.m, r, label, items, sel);
        tip(resp, hint);
        self.next(r.height());
        picked
    }

    fn end(&self, room: Rect) -> f32 {
        self.y - self.gap + MARGIN[3] - room.top()
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn page_appearance(ui: &mut Ui, p: &Pal, m: &Metrics, app: &mut BtfApp) {
    let room = ui.max_rect();
    page(ui, room, |ui, room| {
        let mut f = Form::new(ui, p, m, room, &["Theme:", "Timeline labels:", "UI / menus:"], 10.0);
        let r = f.short(m.field);
        if let Some(i) = f.combo("Theme:", r, &strings(&["Dark", "Light"]), Some(usize::from(!app.dark)), "Application colour theme") {
            app.dark = i == 0;
        }
        f.switch(
            &mut app.cfg.colorblind,
            "Colorblind-safe palette (Okabe-Ito)",
            "Use the Okabe-Ito palette for task and core colors.\n\
             Important status information also uses text, symbols, or labels so meaning does not depend on color alone.",
        );
        f.section("Font sizes");
        let mut pt = f64::from(app.cfg.font_pt);
        let hint = "Font size for task / core labels drawn on the timeline (Qt points, HiDPI-scaled). \
                    The web viewer uses CSS pixels; defaults look similar, numbers are not interchangeable.";
        if f.spin("Timeline labels:", &mut pt, Range::whole(6.0, 24.0, 1.0, " pt"), hint) {
            app.cfg.font_pt = pt as f32;
            app.cfg.font_px = font_px(pt as f32);
        }
        let mut pt = f64::from(app.ui_font_pt());
        let hint = "Font size for menus, toolbar and status bar (Qt points). The web viewer uses CSS pixels.";
        if f.spin("UI / menus:", &mut pt, Range::whole(8.0, 18.0, 1.0, " pt"), hint) {
            app.set_ui_font_pt(pt as f32);
        }
        f.end(room)
    });
}

fn page_display(ui: &mut Ui, p: &Pal, m: &Metrics, st: &mut SettingsUi, app: &mut BtfApp) {
    let room = ui.max_rect();
    page(ui, room, |ui, room| {
        let mut f = Form::new(ui, p, m, room, &[], 8.0);
        f.field = f.left + 16.0;
        f.section("Panels");
        for (on, text) in panels(app) {
            f.switch(on, text, "");
        }
        f.switch(&mut app.cfg.incident_marks, "Timeline incident markers (findings + anomalies)", "");
        f.switch(&mut app.link_viewports, "Link A/B timeline zoom when switching compare tabs", "");
        f.section("Timeline overlays");
        f.switch(&mut app.cfg.show_sti, "STI events", "");
        f.switch(&mut app.cfg.show_grid, "Grid lines", "");
        f.switch(
            &mut app.cfg.hover_highlight,
            "Highlight segments on label hover",
            "Mark the rows of a task while the pointer is on its label.\nDisable for better performance with large traces.",
        );
        f.section("Analysis thresholds");
        thresholds(&mut f, st);
        f.end(room)
    });
}

/// CPU budget and task deadlines.
fn thresholds(f: &mut Form, st: &mut SettingsUi) {
    let m = f.m;
    let h = m.field.max(29.0);
    let text = "CPU budget (0 = off):";
    let w = adv(f.ui, text, &reg(m.px)).round();
    let label = Rect::from_min_size(Pos2::new(f.field, f.y), Vec2::new(w, h));
    text_at(f.ui, label, text, reg(m.px), f.l.text);
    let r = Rect::from_min_size(Pos2::new(label.right() + 8.0, f.y), Vec2::new(INPUT_W, h));
    let range = Range { min: 0.0, max: 100.0, step: 0.1, decimals: 1, suffix: "%" };
    tip(
        spin_at(f.ui, &f.l, &m, r, text, &mut st.cpu_budget, range),
        "Global CPU budget threshold: tasks consuming more than this\n\
         percentage of CPU time in the current scope will be flagged.\n\
         Set to 0 to disable.",
    );
    f.next(h);
    text_at(f.ui, mid(Rect::from_min_size(Pos2::new(f.field, f.y), Vec2::new(400.0, m.label))), "Task deadlines (ns):", reg(m.px), f.l.text);
    f.next(m.label);
    let rect = Rect::from_min_max(Pos2::new(f.field, f.y), Pos2::new(f.right, f.y + 100.0));
    let tk = crate::theme::tokens(f.l.dark);
    let hint = "One entry per line:\n  TaskName=nanoseconds\n\nExample:\n  Runner1=1000000\n  Worker=500000";
    tip(
        plain_text_edit_at(f.ui, &tk, rect, &mut st.deadlines, deadlines_id(), hint, m.px),
        "Per-task execution deadline in nanoseconds.\n\
         Any execution slice longer than the limit will be flagged.\n\
         Use the task display name (e.g. 'Runner1') or 'TaskName[id]' form.",
    );
    f.next(100.0);
}

fn page_layout(ui: &mut Ui, p: &Pal, m: &Metrics, app: &mut BtfApp) {
    const LABELS: [&str; 9] = [
        "Label column:",
        "Row height:",
        "Row gap:",
        "STI collapsed height:",
        "STI expanded height:",
        "STI line style:",
        "1:1 zoom level:",
        "Max cursors:",
        "Time display precision:",
    ];
    let room = ui.max_rect();
    page(ui, room, |ui, room| {
        let cfg = &mut app.cfg;
        let mut f = Form::new(ui, p, m, room, &LABELS, 10.0);
        // The nine spin boxes give way before the page has to scroll.
        let all = MARGIN[1] + MARGIN[3] + 9.0 * m.spin + m.field + 3.0 * (22.0 + m.label) + 120.0;
        f.spin_h = (m.spin - (all - room.height()).max(0.0) / 9.0).max(m.field);
        f.spin_f32(LABELS[0], &mut cfg.label_width, Range::whole(60.0, 600.0, 10.0, " px"), "Width of the task / core label column (60–600 px)");
        f.spin_f32(LABELS[1], &mut cfg.row_h, Range::whole(12.0, 60.0, 1.0, " px"), "Height of each task / core row (12–60 px)");
        f.spin_f32(LABELS[2], &mut cfg.row_gap, Range::whole(0.0, 20.0, 1.0, " px"), "Vertical gap between rows (0–20 px)");
        f.section("STI rows");
        f.spin_f32(LABELS[3], &mut cfg.sti_row_h, Range::whole(12.0, 60.0, 1.0, " px"), "Height of collapsed STI channel rows (12–60 px)");
        f.spin_f32(LABELS[4], &mut cfg.sti_waveform_h, Range::whole(40.0, 300.0, 1.0, " px"), "Height of expanded STI waveform rows (40–300 px)");
        let (r, items) = (f.short(m.field), strings(&["Step (hold value)", "Linear (point to point)"]));
        let hint = "How the waveform line is drawn between events:\n\
                    • Step: hold the previous value until the next event (staircase)\n\
                    • Linear: connect events with a straight diagonal line";
        if let Some(i) = f.combo(LABELS[5], r, &items, Some(usize::from(!cfg.sti_step)), hint) {
            cfg.sti_step = i == 0;
        }
        f.section("Zoom & cursors");
        let range = Range { min: 0.5, max: 200.0, step: 0.5, decimals: 1, suffix: " ns/px" };
        f.spin(LABELS[6], &mut cfg.tpp_ns, range, "Maximum zoom-in level (0.5–200 ns/px).\nAlso sets the target level of the 1:1 zoom button.");
        f.spin_usize(LABELS[7], &mut cfg.max_cursors, Range::whole(4.0, 8.0, 1.0, ""), "Maximum number of simultaneous cursors (4–8)");
        f.spin_usize(
            LABELS[8],
            &mut cfg.time_decimals,
            Range::whole(0.0, 9.0, 1.0, ""),
            "Decimal-digit precision for times shown throughout the UI (tooltips, cursors, bookmarks, status bar, etc.) (0–9)",
        );
        f.section("CPU Load Graph");
        f.spin_f32(
            LABELS[1],
            &mut cfg.cpu_row_h,
            Range::whole(16.0, 120.0, 1.0, " px"),
            "Height of each CPU load row (16–120 px) — independent of timeline row height",
        );
        f.end(room)
    });
}

/// Python's look of the app's own push buttons on the AI page.
fn ai_button(f: &mut Form, x: &mut f32, text: &str, enabled: bool, hint: &str) -> bool {
    let tk = crate::theme::tokens(f.l.dark);
    let w = adv(f.ui, text, &reg(f.m.px)).ceil() + 34.0;
    let r = Rect::from_min_size(Pos2::new(*x, f.y), Vec2::new(w, f.m.label + 14.0));
    *x += w + 8.0;
    let id = f.ui.scope_id().with(("button", text));
    let resp = tip(qbtn_at(f.ui, &tk, f.m.px, r, "", enabled, id), hint);
    let color = match enabled {
        false => tk.tb_disabled,
        true if resp.is_pointer_button_down_on() => Color32::WHITE,
        true => tk.fg,
    };
    qt_text(f.ui, f.ui.painter(), r.center().x, mid(r), Align::Center, text, reg(f.m.px), color);
    f.button_focus |= resp.has_focus();
    enabled && resp.clicked()
}

fn page_ai(ui: &mut Ui, p: &Pal, m: &Metrics, st: &mut SettingsUi, app: &mut BtfApp) {
    let whole = ui.max_rect();
    // `p4_tail`: the test's status and the preset's hint stay in view.
    let (left, right) = (whole.left() + MARGIN[0], whole.right() - MARGIN[2]);
    let color = match st.ai.status_kind {
        StatusKind::Ok => Color32::from_hex("#1e8449").unwrap(),
        StatusKind::Error => Color32::from_hex("#c0392b").unwrap(),
        StatusKind::Info => p.look.help,
    };
    let hint = st.ai.auth_ui().hint;
    let height = |s: &str| crate::notebook_dialog::wrap_galley(ui, s, reg(m.px), color, right - left, 0.0).size().y.round().max(m.label) + 6.0;
    let (status_h, hint_h) = (height(&st.ai.status), height(&hint));
    let hint_y = whole.bottom() - MARGIN[3] - hint_h;
    let status_y = hint_y - 8.0 - status_h;
    let mut tail = ui.new_child(egui::UiBuilder::new().id_salt("ai_tail").max_rect(Rect::from_min_max(Pos2::new(left + 2.0, status_y + 4.0), Pos2::new(right, hint_y))));
    tail.add(egui::Label::new(RichText::new(&st.ai.status).font(reg(m.px)).color(color)).selectable(true).wrap());
    help_at(ui, m, Pos2::new(left, hint_y), right - left, &hint, p.look.help);

    let room = Rect::from_min_max(whole.min, Pos2::new(whole.right(), status_y));
    page(ui, room, |ui, room| ai_form(ui, p, m, st, app, room));
}

fn ai_form(ui: &mut Ui, p: &Pal, m: &Metrics, st: &mut SettingsUi, app: &mut BtfApp, room: Rect) -> f32 {
    let busy = st.busy();
    let auth = st.ai.auth_ui();
    let labels = ["Context:", "Preset:", "Base URL:", "Model:", "Authentication:", "Reply language:", if auth.show_cred { auth.cred_label.as_str() } else { "" }];
    let mut f = Form::new(ui, p, m, room, &labels, 8.0);
    let combo_h = m.field.max(28.0);
    let help = p.look.help;
    let labelled = |items: &[(String, String)]| items.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>();
    let at = |items: &[(String, String)], key: &str| items.iter().position(|(k, _)| k == key);

    let r = switch_at(f.ui, &f.l, m, Pos2::new(f.field, f.y), &mut st.ai.enabled, "Enable AI Assistant");
    tip(r, "When off, hides the AI tab. When on, the AI panel can send Analysis Findings to the configured endpoint.");
    f.y += m.switch + 4.0;
    let w = f.right - f.field;
    help_at(f.ui, m, Pos2::new(f.field, f.y), w, "When off, the AI tab is hidden.", help);
    f.next(m.line + 2.0);

    let items = sp::context_mode_labels();
    let r = f.wide(combo_h);
    let gap = std::mem::replace(&mut f.gap, 2.0);
    if let Some(i) = f.combo("Context:", r, &labelled(&items), at(&items, &st.ai.context_mode), &sp::context_mode_tooltip()) {
        st.ai.context_mode.clone_from(&items[i].0);
    }
    f.gap = gap;
    // One line per mode: cut off, not wrapped.
    let old = f.ui.clip_rect();
    f.ui.set_clip_rect(old.with_max_x(f.right));
    help_at(f.ui, m, Pos2::new(f.field, f.y), f32::INFINITY, &sp::context_mode_overview(), help);
    f.ui.set_clip_rect(old);
    f.next(3.0 * m.line + 2.0);

    f.switch(
        &mut st.ai.redact,
        "Anonymize task names for cloud",
        "When the endpoint is not local, replace task names with Task-N aliases before Findings leave the machine.",
    );
    f.switch(&mut st.ai.sensitive, "Treat this trace as sensitive", "Disables cloud AI for this machine. Local endpoints still work.");
    let log = client::mcp_log_path().file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    f.switch(&mut st.ai.mcp_log, "Log MCP messages to file", &format!("Debugging only. Appends to ./{log} (can grow large)."));

    let items: Vec<(String, String)> = st.ai.catalog.iter().map(|r| (r.0.clone(), r.1.clone())).collect();
    let r = f.wide(combo_h);
    let hint = "Ollama runs locally; OpenAI and Gemini are cloud APIs; Custom is any other OpenAI-compatible endpoint. \
                Importing a JSON file whose preset name is not in this list adds it. Each preset keeps its own base URL, model, and API key.";
    if let Some(i) = f.combo("Preset:", r, &labelled(&items), at(&items, &st.ai.combo_preset()), hint) {
        st.ai.select_preset(&items[i].0);
    }
    let (url_ph, model_ph) = st.ai.placeholders();
    f.label("Base URL:");
    let r = f.wide(m.field);
    let resp = edit_at(f.ui, &f.l, m, r, Id::unique("ai_base_url"), &mut st.ai.url, &url_ph, false);
    tip(resp, "OpenAI-compatible API root, e.g. http://localhost:11434/v1 for Ollama.");
    f.next(m.field);

    f.label("Model:");
    let mut r = f.wide(m.field);
    r.max.x -= 32.0;
    let open = std::mem::take(&mut st.open_model_popup);
    let names = st.ai.model_items.clone();
    let resp = edit_combo_at(f.ui, &f.l, m, r, Id::unique("ai_model"), &mut st.ai.model, &model_ph, &names, open);
    tip(
        resp,
        "Model id served by that endpoint (e.g. `ollama list` name, gpt-4o-mini, or gemini-flash-lite-latest). \
         Refresh to list models from GET /models.",
    );
    let br = Rect::from_min_size(Pos2::new(r.right() + 6.0, r.top() + ((m.field - 26.0) / 2.0).floor()), Vec2::splat(26.0));
    let resp = f.ui.interact(br, Id::unique("ai_refresh"), if busy { Sense::hover() } else { Sense::click() });
    let tk = crate::theme::tokens(f.l.dark);
    if !busy && resp.hovered() {
        f.ui.painter().rect_filled(br, 6.0, tk.tb_hover);
    }
    let gray = Color32::from_gray(if f.l.dark { 0xAA } else { 0x55 });
    icons::ic("refresh", icons::IC_REFRESH, if busy { gray.gamma_multiply(0.4) } else { gray }, 14.0).paint_at(f.ui, Rect::from_center_size(br.center(), Vec2::splat(14.0)));
    if tip(resp, "Refresh model list from this endpoint").clicked() {
        start_list_models(st, app);
    }
    f.next(m.field);

    let items = sp::auth_mode_labels();
    let r = f.wide(combo_h);
    let hint = "How this preset authenticates. None for a local server; API key to paste a provider key; \
                Sign in opens the vendor page so you can log in and paste the key or token.";
    if let Some(i) = f.combo("Authentication:", r, &labelled(&items), at(&items, &st.ai.auth_mode), hint) {
        st.ai.auth_mode.clone_from(&items[i].0);
    }
    if auth.show_cred {
        f.label(&auth.cred_label);
        let h = help_at(f.ui, m, Pos2::new(f.field, f.y), w, &auth.status, help);
        f.y += h.max(m.label) + 6.0 + 6.0;
        let r = f.wide(m.field);
        let resp = edit_at(f.ui, &f.l, m, r, Id::unique("ai_api_key"), &mut st.ai.api_key, &auth.key_placeholder, true);
        tip(
            resp,
            "API key or access token for this preset, or this preset's own environment variable (see the status line above). \
             Local Ollama needs none. Stored per preset in btf_viewer.rc.",
        );
        f.y += m.field + 6.0;
        let mut x = f.field;
        if auth.signin_visible || auth.logout_visible || auth.env_btn_visible {
            if auth.signin_visible
                && ai_button(&mut f, &mut x, &auth.signin_label, true, "Open the provider sign-in or API-key page in your browser, then paste the key or token above.")
            {
                if let Some(url) = st.ai.signin() {
                    let _ = crate::outside::open(&url);
                }
            }
            if auth.logout_visible && ai_button(&mut f, &mut x, "Log out", true, "Clear the saved key or token for this preset.") {
                st.ai.logout();
            }
            if auth.env_btn_visible
                && ai_button(
                    &mut f,
                    &mut x,
                    "Clear override",
                    true,
                    "Clear the saved key for this preset so its environment variable takes over. Does not change the environment itself.",
                )
            {
                st.ai.clear_override();
            }
            f.y += m.label + 14.0;
        }
        f.next(0.0);
    }
    f.switch(
        &mut st.ai.insecure_tls,
        "Allow self-signed TLS",
        "Skip HTTPS certificate checks for this preset (self-signed or private CA). Use only on networks you trust. \
         Browsers cannot skip this check — trust the cert in the OS, use http:// on a private LAN, or use this Desktop app.",
    );
    let items = st.ai.languages.clone();
    let r = f.wide(combo_h);
    let sel = items.iter().position(|l| *l == st.ai.response_language);
    let hint = "Language for AI Assistant replies (also available via Language… in the AI panel).";
    if let Some(i) = f.combo("Reply language:", r, &items, sel, hint) {
        st.ai.response_language.clone_from(&items[i]);
    }
    let mut x = f.field;
    let label = if st.test_rx.is_some() { "Testing…" } else { "Test connection" };
    let hint = "List models and run a tiny chat probe against this endpoint. Status updates appear below — first model load can take a couple of minutes.";
    if ai_button(&mut f, &mut x, label, !busy, hint) {
        start_test(st, app);
    }
    let hint = "Load preset, checkbox flags, base URL, model, and API key from a JSON file. Unknown preset names are added to the list \
                (see examples/ai/ollama.json, gemini.json, openai.json, deepseek.json, grok.json, presets.json).";
    if ai_button(&mut f, &mut x, "Import…", true, hint) {
        import_settings(st);
    }
    let hint = "Save all presets (base URL, model, auth mode), the active preset, and global settings (reply language, context mode, checkbox flags) \
                to a JSON file. API keys are not included.";
    if ai_button(&mut f, &mut x, "Export…", true, hint) {
        export_settings(st);
    }
    f.next(m.label + 14.0);
    st.button_focus |= f.button_focus;
    f.end(room)
}

fn start_test(st: &mut SettingsUi, app: &BtfApp) {
    let (url, model, key, env, tls) = st.ai.test_target();
    st.ai.set_status(format!("Starting test for {url} / {model}…"), StatusKind::Info);
    let preset = st.ai.active.clone();
    let log = st.ai.mcp_log;
    let (tx, rx) = mpsc::channel();
    let repaint = app.egui_ctx.clone();
    std::thread::spawn(move || {
        let ptx = tx.clone();
        let rp = repaint.clone();
        let progress = move |m: String| {
            let _ = ptx.send(TestMsg::Progress(m));
            if let Some(c) = &rp {
                c.request_repaint();
            }
        };
        let r = client::test_connection(&crate::outside::ai_url(url), &model, &key, &preset, &env, tls, log, &progress);
        let _ = tx.send(TestMsg::Done(r));
        if let Some(c) = &repaint {
            c.request_repaint();
        }
    });
    st.test_rx = Some(rx);
}

fn start_list_models(st: &mut SettingsUi, app: &BtfApp) {
    let (url, _model, key, env, tls) = st.ai.test_target();
    st.ai.set_status(format!("Listing models at {url}…"), StatusKind::Info);
    let preset = st.ai.active.clone();
    let log = st.ai.mcp_log;
    let (tx, rx) = mpsc::channel();
    let repaint = app.egui_ctx.clone();
    std::thread::spawn(move || {
        let k = btf_core::ai::settings::resolve_api_key(&key, &preset, &env);
        let r = client::list_models(&crate::outside::ai_url(url), &k, btf_core::ai::settings::LIST_MODELS_TIMEOUT_S, tls, log);
        let _ = tx.send(r);
        if let Some(c) = &repaint {
            c.request_repaint();
        }
    });
    st.list_rx = Some(rx);
}

fn poll_workers(st: &mut SettingsUi, ctx: &egui::Context) {
    if let Some(rx) = &st.test_rx {
        let mut done = false;
        while !done {
            let m = match rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => TestMsg::Done(Err(String::new())),
            };
            match m {
                TestMsg::Progress(s) => st.ai.set_status(s, StatusKind::Info),
                TestMsg::Done(Ok(s)) => {
                    st.ai.set_status(s, StatusKind::Ok);
                    done = true;
                }
                TestMsg::Done(Err(e)) => {
                    st.ai.set_status(if e.is_empty() { "Connection test failed.".into() } else { e }, StatusKind::Error);
                    done = true;
                }
            }
        }
        if done {
            st.test_rx = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    if let Some(rx) = &st.list_rx {
        let r = rx.try_recv();
        if r != Err(TryRecvError::Empty) {
            match r.unwrap_or_else(|_| Err(String::new())) {
                Ok(names) => {
                    st.ai.models_listed(names);
                    st.open_model_popup = !st.ai.model_items.is_empty() && st.ai.status_kind == StatusKind::Ok;
                }
                Err(e) => st.ai.set_status(if e.is_empty() { "Cannot list models.".into() } else { e }, StatusKind::Error),
            }
            st.list_rx = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

fn import_settings(st: &mut SettingsUi) {
    let Some(path) = crate::outside::pick_file(rfd::FileDialog::new().set_title("Import AI settings").add_filter("JSON files", &["json"])) else {
        return;
    };
    let base = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(e) => {
            st.ai.set_status(format!("Cannot import {base}: {e}"), StatusKind::Error);
            return;
        }
    };
    match sp::parse_settings_json(&text) {
        Ok(patch) => {
            let msg = st.ai.apply_patch(&patch);
            st.ai.set_status(msg, StatusKind::Ok);
        }
        Err(e) => st.ai.set_status(format!("Cannot import {base}: {e}"), StatusKind::Error),
    }
}

fn export_settings(st: &mut SettingsUi) {
    let doc = st.ai.export_json();
    let dialog = rfd::FileDialog::new()
        .set_title("Export AI settings")
        .set_file_name("ai_settings.json")
        .add_filter("JSON files", &["json"]);
    let Some(path) = crate::outside::save_file(dialog) else { return };
    let base = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    // json.dump(doc, fh, indent=2) — ensure_ascii on.
    match std::fs::write(&path, pyjson::dumps(&doc, Opts { indent: Some(2), ..Opts::DEFAULT })) {
        Ok(()) => st.ai.set_status(format!("Exported AI settings to {base}. API keys are not included."), StatusKind::Ok),
        Err(e) => st.ai.set_status(format!("Cannot export {base}: {e}"), StatusKind::Error),
    }
}

fn reset_defaults(app: &mut BtfApp, st: &mut SettingsUi) {
    app.dark = true;
    app.set_ui_font_pt(8.0);
    app.link_viewports = false;
    let old = &app.cfg;
    app.cfg = ViewCfg { hair: old.hair, overview_map: old.overview_map, ai: old.ai, ui_px: old.ui_px, ..ViewCfg::default() };
    for (on, _) in panels(app) {
        *on = true;
    }
    if st.snap_stats.is_none() {
        st.snap_stats = Some(app.stats.layout());
    }
    let trace = app.doc().map(|d| d.trace.clone());
    app.stats.reset_layout(trace.as_deref());
    st.cpu_budget = 0.0;
    st.deadlines.clear();
    st.ai.reset();
}

/// OK: write the view settings and the `[ai]` section (`_open_settings` accept path).
fn accept(app: &mut BtfApp, st: &mut SettingsUi) {
    app.rc.set("view", "theme", if app.dark { "dark" } else { "light" });
    app.rc.set("view", "font_size", app.cfg.font_pt as i64);
    app.rc.set("view", "ui_font_size", app.ui_font_pt() as i64);
    app.rc.set_bool("view", "colorblind_safe", app.cfg.colorblind);
    app.rc.set_bool("view", "show_incident_overlay", app.cfg.incident_marks);
    app.rc.set_bool("view", "link_compare_viewports", app.link_viewports);
    app.rc.set_bool("view", "hover_highlight", app.cfg.hover_highlight);
    app.rc.set("view", "label_width", app.cfg.label_width.round() as i64);
    app.rc.set("view", "row_height", app.cfg.row_h as i64);
    app.rc.set("view", "row_gap", app.cfg.row_gap as i64);
    app.rc.set("view", "sti_row_h", app.cfg.sti_row_h as i64);
    app.rc.set("view", "sti_waveform_h", app.cfg.sti_waveform_h as i64);
    app.rc.set("view", "timescale_per_px_default", format!("{:?}", app.cfg.tpp_ns));
    app.rc.set("view", "max_cursors", app.cfg.max_cursors);
    // Not while the dialog is open: Cancel gives the limit back.
    for tab in &mut app.tabs {
        tab.doc.keep_cursors(app.cfg.max_cursors);
    }
    app.rc.set("view", "cpu_load_row_h", app.cfg.cpu_row_h as i64);
    app.rc.set("view", "time_decimals", app.cfg.time_decimals);
    app.rc.set("view", "sti_line_style", if app.cfg.sti_step { "step" } else { "linear" });
    if st.snap_stats.is_some() {
        app.rc.clear_section("stats");
    }
    let deadlines = st.deadlines.replace("\r\n", "\n").replace('\r', "\n");
    if st.cpu_budget != app.thresholds.cpu_budget_pct || deadlines != app.rc.get("analysis", "task_deadlines") {
        app.rc.set("analysis", "cpu_budget_pct", format!("{:?}", st.cpu_budget));
        app.rc.set("analysis", "task_deadlines", deadlines);
        app.thresholds = crate::settings::Thresholds::load(&app.rc);
        // The markers show missed deadlines too.
        for t in &mut app.tabs {
            t.doc.incident_scope = None;
        }
    }
    let before = crate::ai_panel::read_ai_settings(&app.rc);
    let upd = st.ai.to_patch();
    let changed = upd.iter().any(|(k, v)| before.get(k).map(String::as_str).unwrap_or("") != v);
    if st.ai.reset_requested {
        // Factory reset: all of `[ai]` goes, saved knowledge, templates and
        // experiments included; the connection defaults are written below.
        app.rc.clear_section("ai");
        app.ai.reset();
    }
    if changed || st.ai.reset_requested {
        for (k, v) in &upd {
            app.rc.set("ai", k, v);
        }
        let extra: Vec<String> = st.ai.extra_presets().into_iter().map(|(i, _)| i).collect();
        app.rc.align_section_keys("ai", &crate::ai_panel::ai_setting_keys(&extra));
        app.rc.flush();
    }
    client::set_mcp_log_enabled(st.ai.mcp_log);
    app.rc.flush();
}
