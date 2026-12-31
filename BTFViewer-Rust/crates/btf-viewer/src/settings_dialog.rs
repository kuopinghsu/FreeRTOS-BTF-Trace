//! Settings: a list of pages with a search field on the left (Appearance |
//! Display | Layout | AI), the page beside it in sections that fold, and
//! Reset, Cancel and OK below.
//! What is changed shows at once; Cancel takes it back, OK saves it.
//! The AI page binds to `btf_core::ai::settings_page::AiSettingsPage`, whose
//! behaviour is parity-checked against the Python dialog
//! (`tools/ai_settings_parity.py`).

use crate::app::{scaled_px, BtfApp, ViewCfg, FONT_PX, TEXT_SCALES, TEXT_SIZES, TIMELINE_FONT_PX, UI_FONT_PX};
use crate::compare_dialog::{elide_f, qt_text};
use crate::form::{combo_at, edit_at, edit_combo_at, help_at, plain_keys, search_at, segmented_at, segmented_w, spin_at, stop_slider_at, stop_slider_h, switch_at, tip, Range, SWITCH};
use crate::icons;
use crate::kde;
use crate::notebook_dialog::{adv, btn_w, chevron, focus_ring, label_h, plain_text_edit_at, qbtn_at, qprimary_at, qt_scroll, reg, semi, text_at};
use crate::theme::{control_h, mix, Palette, Theme, Tokens, R_LG, R_MD, R_SM};
use crate::themes::{Look, Mode, Source};
use btf_core::ai::client;
use btf_core::ai::pyjson::{self, Opts};
use btf_core::ai::settings_page::{self as sp, AiSettingsPage, StatusKind};
use egui::{Align, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::BTreeSet;
use std::sync::mpsc::{self, TryRecvError};

pub const PAGES: [(&str, &str); 4] = [
    ("Appearance", icons::IC_SET_APPEARANCE),
    ("Display", icons::IC_SET_DISPLAY),
    ("Layout", icons::IC_SET_LAYOUT),
    ("AI", icons::IC_SET_AI),
];

/// The dialog's size without its title bar, and the least it can be.
const SIZE: Vec2 = Vec2::new(860.0, 660.0);
const MIN: Vec2 = Vec2::new(640.0, 400.0);
/// Around the list of pages, the page and the buttons.
const PAD: f32 = 20.0;
/// Number fields and short combo boxes.
const INPUT_W: f32 = 116.0;
/// The box of a text size.
const SIZE_W: f32 = 76.0;
/// Between two rows.
const GAP: f32 = 10.0;

/// The labels beside a field, for the width of their column.
const LABELS: [&str; 20] = [
    "Appearance",
    "Interface text",
    "Timeline labels",
    "CPU budget",
    "Label column",
    "Row height",
    "Row gap",
    "Collapsed height",
    "Expanded height",
    "Line style",
    "1:1 zoom level",
    "Max cursors",
    "Decimals of times",
    "CPU load row height",
    "Context",
    "Preset",
    "Base URL",
    "Model",
    "Authentication",
    "Reply language",
];

enum TestMsg {
    Progress(String),
    Done(Result<String, String>),
}

/// What Cancel puts back.
struct Before {
    dark: bool,
    mode: Mode,
    look: Look,
    cfg: ViewCfg,
    ui_px: f32,
    link: bool,
    panels: [bool; 6],
    /// Statistics pins, order and folding before a Reset.
    stats: Option<crate::stats_panel::Layout>,
}

/// Open-dialog state (created by `BtfApp::open_settings_at`).
pub struct SettingsUi {
    pub page: usize,
    pub ai: AiSettingsPage,
    before: Before,
    search: String,
    /// The sections that are folded.
    folded: BTreeSet<&'static str>,
    /// The themes to choose from.
    cards: Vec<(Source, String, Theme)>,
    /// Analysis thresholds being edited: they apply on OK.
    cpu_budget: f64,
    pub(crate) deadlines: String,
    test_rx: Option<mpsc::Receiver<TestMsg>>,
    list_rx: Option<mpsc::Receiver<Result<Vec<String>, String>>>,
    open_model_popup: bool,
    /// A button had the keyboard in the last frame: Enter presses it.
    button_focus: bool,
    /// The section to scroll to.
    pub(crate) goto: Option<&'static str>,
}

/// The themes to choose from: the app's own, those of KDE Plasma, that of
/// this desktop, and one's own.
fn cards(look: &Look) -> Vec<(Source, String, Theme)> {
    let mut out = vec![(Source::App, Theme::default().name, Theme::default())];
    out.extend(kde::presets().enumerate().map(|(i, name)| (Source::Preset(i), name.to_string(), kde::preset(i))));
    if let Some(s) = kde::current() {
        out.push((Source::Plasma, "This desktop".into(), s.theme()));
    }
    if let Some(t) = &look.custom {
        out.push((Source::Custom, t.name.clone(), t.clone()));
    }
    out
}

impl SettingsUi {
    pub fn new(app: &mut BtfApp, page: &str) -> Self {
        let cfg = crate::ai_panel::read_ai_settings(&app.rc);
        let enabled = btf_core::ai::settings::enabled(&cfg);
        SettingsUi {
            page: PAGES.iter().position(|p| p.0 == page).unwrap_or(0),
            ai: AiSettingsPage::from_cfg(&cfg, enabled),
            before: Before {
                dark: app.dark,
                mode: app.mode,
                look: app.look.clone(),
                cfg: app.cfg.clone(),
                ui_px: app.ui_font_px(),
                link: app.link_viewports,
                panels: panels(app).map(|(on, _)| *on),
                stats: None,
            },
            search: String::new(),
            folded: BTreeSet::new(),
            cards: cards(&app.look),
            cpu_budget: (app.thresholds.cpu_budget_pct.clamp(0.0, 100.0) * 10.0).round() / 10.0,
            deadlines: app.rc.get("analysis", "task_deadlines"),
            test_rx: None,
            list_rx: None,
            open_model_popup: false,
            button_focus: false,
            goto: None,
        }
    }

    fn busy(&self) -> bool {
        self.test_rx.is_some() || self.list_rx.is_some()
    }

    /// The theme editor made another theme one's own.
    pub(crate) fn theme_edited(&mut self, look: &Look) {
        self.cards = cards(look);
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

/// Cancel: takes the live preview back.
pub(crate) fn cancel(app: &mut BtfApp, ctx: &egui::Context) {
    let Some(st) = app.settings_ui.take() else { return };
    let was = st.before;
    (app.dark, app.mode, app.look, app.cfg, app.link_viewports) = (was.dark, was.mode, was.look, was.cfg, was.link);
    app.set_ui_font_px(was.ui_px);
    for ((on, _), was) in panels(app).into_iter().zip(was.panels) {
        *on = was;
    }
    if let Some(s) = was.stats {
        app.stats.set_layout(s);
    }
    app.apply_theme(ctx);
}

fn deadlines_id() -> Id {
    Id::unique("settings_task_deadlines")
}

fn search_id() -> Id {
    Id::unique("settings_search")
}

/// Render the dialog; returns true when it closed.
pub fn show(app: &mut BtfApp, ctx: &egui::Context) -> bool {
    let Some(mut st) = app.settings_ui.take() else { return true };
    poll_workers(&mut st, ctx);
    let (tk, px) = (app.tokens(), app.ui_font_px());
    let before = (app.dark, app.mode, app.look.source.clone(), app.ui_font_px());
    let mut result: Option<bool> = None; // Some(true)=OK, Some(false)=Cancel
    let mut open = true;
    let mut edit_theme = false;
    let id = Id::unique("settings_dialog");
    if crate::win::is_active(ctx, id) && !egui::Popup::is_any_open(ctx) {
        keys(&mut st, ctx, &mut result);
    }
    let w = crate::win::Client { id, title: "Settings", size: SIZE * (px / UI_FONT_PX).max(1.0), min: MIN, modal: true, fill: tk.win_bg };
    crate::win::client(ctx, w, &mut open, |ui, rect| {
        let h = control_h(px) + 2.0;
        let foot = rect.with_min_y(rect.bottom() - h - 2.0 * 14.0);
        let body = Rect::from_min_max(rect.min + Vec2::new(PAD, 16.0), Pos2::new(rect.right(), foot.top()));
        let side = sidebar(ui, &tk, px, &mut st, body);
        let room = Rect::from_min_max(Pos2::new(side.right() + 24.0, body.top()), Pos2::new(body.right() - 8.0, body.bottom()));
        // Below the page: it scrolls out of sight there.
        ui.painter().rect_filled(foot.with_max_y(foot.top() + 1.0), 0.0, tk.sep);
        let query = st.search.trim().to_lowercase();
        let salt = if query.is_empty() { st.page } else { PAGES.len() };
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("settings_page", salt)).max_rect(room));
        child.set_clip_rect(room.expand2(Vec2::new(6.0, 0.0)).intersect(ui.clip_rect()));
        page(&mut child, room, |ui, room| {
            let mut folded = std::mem::take(&mut st.folded);
            let mut f = Form::new(ui, &tk, px, room, &query, &mut folded);
            f.goto = st.goto.take();
            for (i, (name, _)) in PAGES.iter().enumerate() {
                if query.is_empty() && i != st.page {
                    continue;
                }
                f.page = name;
                match i {
                    0 => edit_theme |= page_appearance(&mut f, &mut st, app),
                    1 => page_display(&mut f, &mut st, app),
                    2 => page_layout(&mut f, app),
                    _ => page_ai(&mut f, &mut st, app),
                }
            }
            let h = f.end();
            st.button_focus |= f.button_focus;
            st.folded = folded;
            h
        });

        let row = foot.shrink2(Vec2::new(PAD, 14.0));
        let sid = ui.scope_id();
        let text = "Reset to defaults";
        let r = Rect::from_min_size(row.min, Vec2::new(adv(ui, text, &reg(px)).ceil() + 46.0, h));
        let reset = ui.interact(r, sid.with("reset"), Sense::click());
        if reset.hovered() {
            ui.painter().rect_filled(r, R_MD, if reset.is_pointer_button_down_on() { tk.pressed } else { tk.hover });
        }
        if reset.has_focus() {
            focus_ring(ui.painter(), &tk, r, R_MD);
        }
        undo_icon(ui, &tk, Pos2::new(r.left() + 20.0, r.center().y), true);
        text_at(ui, r.with_min_x(r.left() + 36.0), text, reg(px), tk.fg);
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
        let w = (adv(ui, "Cancel", &semi(px)).ceil() + 34.0).max(104.0);
        let ok = Rect::from_min_size(Pos2::new(row.right() - w, row.top()), Vec2::new(w, h));
        let back = qbtn_at(ui, &tk, px, ok.translate(Vec2::new(-w - 10.0, 0.0)), "Cancel", true, sid.with("cancel"));
        st.button_focus |= back.has_focus();
        if back.clicked() {
            result = Some(false);
        }
        if qprimary_at(ui, &tk, px, ok, "OK", true, sid.with("ok")).clicked() {
            result = Some(true);
        }
    });
    if before != (app.dark, app.mode, app.look.source.clone(), app.ui_font_px()) {
        app.apply_theme(ctx);
        ctx.request_repaint();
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
            if edit_theme {
                app.open_theme_editor();
            }
            false
        }
    }
}

/// The arrow of buttons that put something back.
pub(crate) fn undo_icon(ui: &Ui, tk: &Tokens, c: Pos2, enabled: bool) {
    let line = Stroke::new(1.5, if enabled { tk.fg } else { tk.tb_disabled });
    let p = ui.painter();
    // A shaft that bends back below, and the head at its left end.
    let tip = c + Vec2::new(-6.0, -2.5);
    let mut points = vec![tip, c + Vec2::new(2.0, -2.5)];
    points.extend((0..=8).map(|k| c + Vec2::new(2.0, 1.0) + 3.5 * Vec2::angled((k as f32 / 8.0 - 0.5) * std::f32::consts::PI)));
    points.push(c + Vec2::new(-2.5, 4.5));
    p.add(egui::Shape::line(points, line));
    p.add(egui::Shape::line(vec![tip + Vec2::new(3.2, -3.2), tip, tip + Vec2::new(3.2, 3.2)], line));
}

/// Enter is OK unless something has the keyboard that takes it: a control, the
/// search or the text box; the arrow keys change the page as long as nothing
/// on it has. Ctrl+F searches.
fn keys(st: &mut SettingsUi, ctx: &egui::Context, result: &mut Option<bool>) {
    let focus = ctx.memory(|x| x.focused());
    let button = std::mem::take(&mut st.button_focus);
    let field = ctx.text_edit_focused() && focus != Some(deadlines_id()) && focus != Some(search_id());
    if (focus.is_none() || field) && !button && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        *result = Some(true);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
        ctx.memory_mut(|m| m.request_focus(search_id()));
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

/// The search field and the list of pages; returns the place they take.
fn sidebar(ui: &mut Ui, tk: &Tokens, px: f32, st: &mut SettingsUi, body: Rect) -> Rect {
    let rect = Rect::from_min_size(body.min, Vec2::new((9.0 * px + 82.0).round().min(body.width() * 0.32), body.height()));
    let h = control_h(px);
    search_at(ui, tk, px, rect.with_max_y(rect.top() + h), search_id(), &mut st.search, "Search settings");
    let mut y = rect.top() + h + 12.0;
    for (i, (name, icon)) in PAGES.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), h + 4.0));
        y = r.bottom() + 3.0;
        let resp = ui.interact(r, ui.scope_id().with(("settings_nav", i)), Sense::click());
        let sel = st.page == i && st.search.trim().is_empty();
        if sel {
            ui.painter().rect_filled(r, R_MD, tk.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, R_MD, tk.hover);
        }
        if resp.has_focus() {
            focus_ring(ui.painter(), tk, r, R_MD);
        }
        let ink = if sel { tk.accent_ui } else { tk.icon_tint };
        icons::ic(name, icon, ink, 16.0).paint_at(ui, Rect::from_center_size(Pos2::new(r.left() + 21.0, r.center().y), Vec2::splat(16.0)));
        let (f, c) = if sel { (semi(px), tk.on_selected) } else { (reg(px), tk.fg) };
        text_at(ui, r.with_min_x(r.left() + 40.0), name, f, c);
        if resp.clicked() {
            ui.memory_mut(|x| x.stop_text_input());
            st.page = i;
            st.search.clear();
        }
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

/// The rows of a page, from top to bottom, in sections that fold: labels on
/// the left, the fields from a common edge. In a search, only the rows whose
/// name has the words, from all pages.
struct Form<'a> {
    ui: &'a mut Ui,
    tk: Tokens,
    px: f32,
    top: f32,
    left: f32,
    right: f32,
    /// Where the fields begin: beside the labels, or at `left` when they go
    /// below them.
    field: f32,
    /// The top of the last row, with its label.
    row_top: f32,
    y: f32,
    query: &'a str,
    page: &'static str,
    folded: &'a mut BTreeSet<&'static str>,
    section: &'static str,
    /// The section's heading is still to be drawn (in a search).
    head: bool,
    hidden: bool,
    /// Where the line beside the section starts.
    guide: Option<f32>,
    found: bool,
    button_focus: bool,
    goto: Option<&'static str>,
}

impl<'a> Form<'a> {
    fn new(ui: &'a mut Ui, tk: &Tokens, px: f32, room: Rect, query: &'a str, folded: &'a mut BTreeSet<&'static str>) -> Self {
        let left = room.left() + 20.0;
        let right = room.right() - 14.0;
        let widest = LABELS.iter().map(|s| adv(ui, s, &reg(px))).fold(0.0, f32::max).ceil();
        let beside = left + widest + 20.0;
        // With large text in a small window, the place beside the labels may
        // be too narrow: below them, the whole width is free.
        let field = if right - beside < field_need(ui, px) { left } else { beside };
        Form {
            ui,
            tk: *tk,
            px,
            top: room.top(),
            left,
            right,
            field,
            row_top: room.top(),
            y: room.top(),
            query,
            page: "",
            folded,
            section: "",
            head: false,
            hidden: false,
            guide: None,
            found: false,
            goto: None,
            button_focus: false,
        }
    }

    fn small(&self) -> f32 {
        (self.px * 0.92).round()
    }

    fn h(&self) -> f32 {
        control_h(self.px)
    }

    fn close_section(&mut self) {
        if let Some(top) = self.guide.take().filter(|t| self.y > *t) {
            let x = self.left - 13.0;
            self.ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + 1.0, self.y - GAP)), 0.0, self.tk.sep);
        }
    }

    fn section(&mut self, name: &'static str) {
        self.close_section();
        self.section = name;
        if !self.query.is_empty() {
            (self.head, self.hidden) = (true, false);
            return;
        }
        if self.y > self.top {
            self.y += 8.0;
        }
        let h = label_h(self.ui, self.px) + 10.0;
        let r = Rect::from_min_max(Pos2::new(self.left - 20.0, self.y), Pos2::new(self.right, self.y + h));
        let r = r.with_max_x(r.left() + 30.0 + adv(self.ui, name, &semi(self.px)).ceil());
        let resp = self.ui.interact(r, self.ui.scope_id().with(("section", name)), Sense::click());
        if resp.clicked() && !self.folded.remove(name) {
            self.folded.insert(name);
        }
        self.hidden = self.folded.contains(name);
        if self.goto == Some(name) {
            self.ui.scroll_to_rect_animation(r, Some(egui::Align::TOP), egui::style::ScrollAnimation::none());
        }
        if resp.hovered() {
            self.ui.painter().rect_filled(r, R_SM, self.tk.hover);
        }
        if resp.has_focus() {
            focus_ring(self.ui.painter(), &self.tk, r, R_SM);
        }
        self.button_focus |= resp.has_focus();
        let turn = if self.hidden { 0.75 } else { 0.0 };
        chevron(self.ui.painter(), Pos2::new(r.left() + 7.5, r.center().y), 9.0, turn, self.tk.fg_dim);
        text_at(self.ui, r.with_min_x(self.left), name, semi(self.px), self.tk.fg);
        self.y += h + 6.0;
        self.guide = (!self.hidden).then_some(self.y);
    }

    /// Whether the row called `words` is shown.
    fn begin(&mut self, words: &str) -> bool {
        if self.query.is_empty() {
            return !self.hidden;
        }
        let all = format!("{} {} {words}", self.page, self.section).to_lowercase();
        if !self.query.split_whitespace().all(|q| all.contains(q)) {
            return false;
        }
        self.found = true;
        if std::mem::take(&mut self.head) {
            if self.y > self.top {
                self.y += 8.0;
            }
            let h = label_h(self.ui, self.px) + 4.0;
            let r = Rect::from_min_max(Pos2::new(self.left - 14.0, self.y), Pos2::new(self.right, self.y + h));
            text_at(self.ui, r, &format!("{}  ›  {}", self.page, self.section), semi(self.px), self.tk.fg_dim);
            self.y += h + 6.0;
        }
        true
    }

    /// The label of a row; returns the place for its field.
    fn row(&mut self, label: &str, words: &str) -> Option<Rect> {
        if !self.begin(&format!("{label} {words}")) {
            return None;
        }
        self.row_top = self.y.round();
        let below = self.field == self.left;
        let (w, h) = if below { (self.right - self.left, label_h(self.ui, self.px) + 4.0) } else { (self.field - 12.0 - self.left, self.h()) };
        let r = Rect::from_min_size(Pos2::new(self.left, self.row_top), Vec2::new(w, h));
        let s = elide_f(self.ui, label, reg(self.px), r.width());
        text_at(self.ui, r, &s, reg(self.px), self.tk.fg);
        let top = if below { r.bottom().round() + 2.0 } else { r.top() };
        self.y = top + self.h() + GAP;
        Some(Rect::from_min_max(Pos2::new(self.field, top), Pos2::new(self.right, top + self.h())))
    }

    /// Dim text below the row above, from `x` on.
    fn hint(&mut self, x: f32, text: &str) {
        self.y += 5.0 - GAP;
        let h = help_at(self.ui, &self.tk, self.small(), Pos2::new(x, self.y.round()), self.right - x, text);
        self.y += h + GAP;
    }

    fn switch(&mut self, on: &mut bool, text: &str, hint: &str) {
        if self.begin(text) {
            let h = (self.px * 1.25 + 6.0).round().max(24.0);
            let r = switch_at(self.ui, &self.tk, self.px, Pos2::new(self.left, self.y.round()), h, on, text);
            self.button_focus |= r.has_focus();
            self.y += h + GAP;
            if !hint.is_empty() {
                self.hint(self.left + SWITCH.x + 10.0, hint);
            }
        }
    }

    fn spin(&mut self, label: &str, v: &mut f64, range: Range, hint: &str) -> bool {
        let Some(r) = self.row(label, hint) else { return false };
        let r = r.with_max_x((r.left() + (INPUT_W * self.px / UI_FONT_PX).round().max(INPUT_W)).min(r.right()));
        crate::win::mark(self.ui.ctx(), &format!("settings/{label} number"), r);
        let name = format!("{} {label}", self.section);
        tip(spin_at(self.ui, &self.tk, self.px, r, &name, v, range), hint).changed()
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

    fn combo(&mut self, label: &str, width: f32, items: &[String], sel: Option<usize>, hint: &str) -> Option<usize> {
        let r = self.row(label, hint)?;
        let r = r.with_max_x(r.right().min(r.left() + width));
        let (resp, picked) = combo_at(self.ui, &self.tk, self.px, r, label, items, sel);
        tip(resp, hint);
        picked
    }

    /// A button at `x` in the row that begins at `y`; moves `x` on.
    fn button(&mut self, x: &mut f32, y: f32, text: &str, enabled: bool, hint: &str) -> bool {
        let r = Rect::from_min_size(Pos2::new(*x, y), Vec2::new(btn_w(self.ui, self.px, text), self.h()));
        *x = r.right() + 8.0;
        let id = self.ui.scope_id().with(("button", text));
        let resp = tip(qbtn_at(self.ui, &self.tk, self.px, r, text, enabled, id), hint);
        self.button_focus |= resp.has_focus();
        enabled && resp.clicked()
    }

    /// Ends the page; returns its height.
    fn end(&mut self) -> f32 {
        self.close_section();
        if !self.query.is_empty() && !self.found {
            let r = Rect::from_min_size(Pos2::new(self.left - 14.0, self.y), Vec2::new(self.right - self.left, self.h()));
            text_at(self.ui, r, "No setting has this name.", reg(self.px), self.tk.fg_dim);
            self.y = r.bottom();
        }
        self.y + 16.0 - self.top
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// A small picture of the window in the colours `p`.
fn theme_card(ui: &Ui, r: Rect, p: &Palette) {
    let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(r.min + Vec2::new(x0, y0), r.min + Vec2::new(x1, y1));
    let (w, h) = (r.width(), r.height());
    let top = egui::CornerRadius { nw: R_MD as u8, ne: R_MD as u8, sw: 0, se: 0 };
    q.rect_filled(r, R_MD, p.view);
    q.rect_filled(at(0.0, 0.0, w, 14.0), top, p.bar);
    for (x, c) in [(8.0, p.accent), (20.0, p.dim), (32.0, p.dim)] {
        q.rect_filled(at(x, 5.0, x + 8.0, 9.0), 2.0, c);
    }
    q.rect_filled(at(0.0, 14.0, w * 0.27, h), egui::CornerRadius { sw: R_MD as u8, ..Default::default() }, p.tl_labels);
    q.rect_filled(at(0.0, 13.0, w, 14.0), 0.0, p.border);
    let segments: [&[(f32, f32, usize)]; 4] = [&[(0.32, 0.52, 0), (0.66, 0.74, 0)], &[(0.52, 0.66, 1)], &[(0.36, 0.42, 2), (0.74, 0.92, 2)], &[(0.42, 0.5, 3), (0.8, 0.86, 3)]];
    let step = (h - 20.0) / 4.0;
    for (i, row) in segments.iter().enumerate() {
        let y = 18.0 + i as f32 * step;
        q.rect_filled(at(8.0, y + 3.0, w * 0.27 - 8.0, y + 6.0), 1.5, if i == 0 { p.link } else { mix(p.tl_text, p.tl_labels, 0.45) });
        for (a, b, c) in *row {
            let c = [p.accent, p.success, p.warning, p.danger][*c];
            q.rect_filled(at(w * a, y, w * b, y + step - 4.0), 2.0, c);
        }
    }
    q.rect_stroke(r, R_MD, Stroke::new(1.0, mix(p.window, p.text, 0.25)), StrokeKind::Inside);
}

/// Returns true to edit the theme.
fn page_appearance(f: &mut Form, st: &mut SettingsUi, app: &mut BtfApp) -> bool {
    let mut edit = false;
    f.section("Theme");
    if let Some(r) = f.row("Appearance", "dark light system mode") {
        const MODES: [(Mode, &str); 3] = [(Mode::System, "System"), (Mode::Light, "Light"), (Mode::Dark, "Dark")];
        let names = MODES.map(|m| m.1);
        let sel = MODES.iter().position(|m| m.0 == app.mode).unwrap_or(0);
        let w = segmented_w(f.ui, f.px, &names);
        // Large text needs a line of its own.
        let r = if r.left() + w > f.right {
            let below = r.translate(Vec2::new(f.left - r.left(), r.height() + 6.0));
            f.y = below.bottom() + GAP;
            below
        } else {
            r
        };
        let r = r.with_max_x((r.left() + w).min(f.right));
        crate::win::mark(f.ui.ctx(), "settings/mode", r);
        if let Some(i) = segmented_at(f.ui, &f.tk, f.px, r, &names, sel, f.ui.scope_id().with("mode")) {
            app.mode = MODES[i].0;
            app.dark = match app.mode {
                Mode::System => crate::themes::desktop_is_dark(f.ui.ctx()).unwrap_or(app.dark),
                m => m == Mode::Dark,
            };
        }
    }
    if f.begin("Color theme KDE Plasma Breeze Oxygen Zion colors") {
        let h = label_h(f.ui, f.px);
        text_at(f.ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(200.0, h)), "Color theme", reg(f.px), f.tk.fg);
        f.y += h + 8.0;
        let room = f.right - f.left;
        let n = ((room + 14.0) / 136.0).floor().clamp(2.0, 6.0);
        let w = ((room + 14.0) / n - 14.0).floor();
        let name_h = label_h(f.ui, f.small()) + 6.0;
        let size = Vec2::new(w, (w * 0.6).round() + 6.0 + name_h);
        for (i, (source, name, theme)) in st.cards.iter().enumerate() {
            let (col, line) = (i as f32 % n, (i as f32 / n).floor());
            let r = Rect::from_min_size(Pos2::new(f.left + col * (w + 14.0), f.y + line * (size.y + 8.0)), size);
            let resp = f.ui.interact(r, f.ui.scope_id().with(("theme_card", i)), Sense::click());
            f.button_focus |= resp.has_focus();
            let pic = r.with_max_y(r.top() + size.y - name_h - 6.0);
            theme_card(f.ui, pic, theme.palette(app.dark));
            let on = app.look.source == *source;
            let p = f.ui.painter();
            if on {
                p.rect_stroke(pic.expand(3.0), R_LG, Stroke::new(2.0, f.tk.accent), StrokeKind::Inside);
            } else if resp.hovered() || resp.has_focus() {
                p.rect_stroke(pic.expand(3.0), R_LG, Stroke::new(2.0, f.tk.control_border), StrokeKind::Inside);
            }
            let (font, c) = if on { (semi(f.small()), f.tk.fg) } else { (reg(f.small()), f.tk.fg_dim) };
            let text = elide_f(f.ui, name, font.clone(), w);
            qt_text(f.ui, p, r.center().x, r.with_min_y(pic.bottom() + 6.0), Align::Center, &text, font, c);
            if tip(resp.on_hover_cursor(egui::CursorIcon::PointingHand), match source {
                Source::App => "The colors of BTFViewer",
                Source::Preset(_) => "A color scheme of KDE Plasma, light and dark",
                Source::Plasma => "The color scheme that KDE Plasma uses on this computer; it is read again at each start",
                Source::Custom => "Your own theme",
            })
            .clicked()
            {
                app.look.source = source.clone();
            }
        }
        f.y += (st.cards.len() as f32 / n).ceil() * (size.y + 8.0) + 4.0;
        let (mut x, y) = (f.left, f.y);
        edit = f.button(&mut x, y, "Edit theme colors…", true, "Change single colors, import and export themes, and load the color schemes of KDE Plasma");
        f.y += f.h() + GAP;
    }
    f.switch(
        &mut app.cfg.colorblind,
        "Colorblind-safe palette (Okabe-Ito)",
        "For task and core colors. Status always shows as text or symbols as well.",
    );
    f.section("Text size");
    let mut px = app.ui_font_px();
    if text_size(f, "Interface text", "Menus, panels, dialogs and lists", &mut px, UI_FONT_PX) {
        app.set_ui_font_px(px);
    }
    text_size(f, "Timeline labels", "Names of tasks and cores on the timeline", &mut app.cfg.font_px, TIMELINE_FONT_PX);
    edit
}

fn stop_names() -> [String; TEXT_SCALES.len()] {
    TEXT_SCALES.map(|k| format!("{k}×"))
}

/// The width that the fields need: the box of a text size with its button,
/// and the names of the stops below it, side by side.
fn field_need(ui: &Ui, px: f32) -> f32 {
    let k = (px / UI_FONT_PX).max(1.0);
    let size = (SIZE_W * k).round() + 8.0 + adv(ui, "px", &reg(px)).ceil() + 10.0 + control_h(px);
    let small = semi((px * 0.92).round());
    size.max(stop_names().iter().map(|n| adv(ui, n, &small).ceil() + 10.0).sum())
}

/// A text size: a box to type it or pick it from a list, a button that brings
/// the usual one back, and a slider that stops at [`TEXT_SCALES`].
fn text_size(f: &mut Form, label: &str, hint: &str, v: &mut f32, usual: f32) -> bool {
    let Some(r) = f.row(label, &format!("{hint} font size scale zoom slider restore px")) else { return false };
    let was = *v;
    let k = (f.px / UI_FONT_PX).max(1.0);
    let sid = f.ui.scope_id().with(("size", label));

    // What is typed lasts while the box has the keyboard. It counts as soon as
    // it is a size, like the other numbers here.
    let (edit, typed) = (sid.with("edit"), sid.with("typed"));
    let shown = format!("{was}");
    let focused = f.ui.memory(|m| m.has_focus(edit));
    let mut text = f.ui.data(|d| d.get_temp::<String>(typed)).filter(|_| focused).unwrap_or_else(|| shown.clone());
    if focused {
        let step = f.ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as f32 - i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as f32);
        if step != 0.0 {
            *v = (*v + step).clamp(*FONT_PX.start(), *FONT_PX.end());
            text = format!("{v}");
        }
    }
    let field = r.with_max_x(r.left() + (SIZE_W * k).round());
    crate::win::mark(f.ui.ctx(), &format!("settings/{label} size"), field);
    let before = text.clone();
    let resp = edit_combo_at(f.ui, &f.tk, f.px, field, edit, &mut text, "", &TEXT_SIZES.map(|s| s.to_string()), false);
    plain_keys(f.ui, &resp);
    tip(resp, &format!("The size in pixels, from {} to {}", FONT_PX.start(), FONT_PX.end()));
    if text != before {
        text.retain(|c| c.is_ascii_digit());
        text.truncate(2);
        if let Some(px) = text.parse().ok().filter(|px| FONT_PX.contains(px)) {
            *v = px;
        }
    }
    f.ui.data_mut(|d| d.insert_temp(typed, text));
    let mut x = field.right() + 8.0;
    text_at(f.ui, Rect::from_min_max(Pos2::new(x, r.top()), r.right_bottom()), "px", reg(f.px), f.tk.fg_dim);
    x += adv(f.ui, "px", &reg(f.px)).ceil() + 10.0;
    let button = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::splat(r.height()));
    crate::win::mark(f.ui.ctx(), &format!("settings/{label} restore"), button);
    let on = *v != usual;
    let resp = qbtn_at(f.ui, &f.tk, f.px, button, "", on, sid.with("restore"));
    f.button_focus |= resp.has_focus();
    undo_icon(f.ui, &f.tk, button.center(), on);
    if tip(resp, &format!("Back to the usual size, {usual} px")).clicked() {
        *v = usual;
    }

    let sizes = TEXT_SCALES.map(|k| scaled_px(usual, k));
    let bar = Rect::from_min_size(Pos2::new(f.field, f.y - GAP + 8.0), Vec2::new((300.0 * k).min(f.right - f.field), stop_slider_h(f.ui, f.px)));
    crate::win::mark(f.ui.ctx(), &format!("settings/{label}"), bar);
    let names = stop_names();
    let tips: Vec<String> = names.iter().zip(sizes).map(|(n, px)| format!("{n}: {px} px")).collect();
    if let Some(i) = stop_slider_at(f.ui, &f.tk, f.px, bar, sid.with("slider"), &names, &tips, stop_of(*v, &sizes)) {
        *v = sizes[i];
    }
    f.y = bar.bottom() + GAP;
    f.hint(f.field, hint);
    f.y += 6.0;
    // Another size of the interface makes the page longer or shorter: what
    // sets it stays in sight. The next frame has the new size, and scrolling
    // shows one frame later: every other frame asks for what is still missing.
    let changed = *v != was;
    let moving = sid.with("moving");
    let left = if changed { 6 } else { f.ui.data(|d| d.get_temp::<u8>(moving)).unwrap_or(0) };
    if left > 0 {
        if left % 2 == 1 {
            let all = Rect::from_min_max(Pos2::new(f.left, f.row_top), Pos2::new(f.right, f.y));
            f.ui.scroll_to_rect_animation(all, None, egui::style::ScrollAnimation::none());
        }
        f.ui.data_mut(|d| d.insert_temp(moving, left - 1));
        f.ui.ctx().request_repaint();
    }
    changed
}

/// Where `px` is among the `sizes` of the stops: 1.5 is halfway between the
/// second and the third, and what is past an end is half a stop past it.
fn stop_of(px: f32, sizes: &[f32]) -> f32 {
    let i = sizes.partition_point(|s| *s < px);
    match (i.checked_sub(1).map(|i| sizes[i]), sizes.get(i)) {
        (_, Some(s)) if *s == px => i as f32,
        (Some(a), Some(b)) => (i - 1) as f32 + (px - a) / (b - a),
        (None, _) => -0.5,
        (_, None) => i as f32 - 0.5,
    }
}

fn page_display(f: &mut Form, st: &mut SettingsUi, app: &mut BtfApp) {
    f.section("Panels");
    for (on, text) in panels(app) {
        f.switch(on, text, "");
    }
    f.section("Timeline");
    f.switch(&mut app.cfg.show_sti, "STI events", "");
    f.switch(&mut app.cfg.show_grid, "Grid lines", "");
    f.switch(&mut app.cfg.incident_marks, "Incident markers", "Findings and anomalies, marked where they happen.");
    f.switch(&mut app.cfg.hover_highlight, "Highlight a task while the pointer is on its label", "Leave it off for large traces: the timeline draws faster.");
    f.switch(&mut app.link_viewports, "Link A/B timeline zoom when switching compare tabs", "");
    f.section("Analysis thresholds");
    let range = Range { min: 0.0, max: 100.0, step: 0.1, decimals: 1, suffix: " %" };
    let had = f.y;
    f.spin("CPU budget", &mut st.cpu_budget, range, "Tasks that take more of the CPU than this in the current scope are flagged.");
    if f.y > had {
        f.hint(f.field, "Tasks that take more than this are flagged. 0 turns it off.");
    }
    if f.begin("Task deadlines (ns) execution slice") {
        let h = label_h(f.ui, f.px);
        text_at(f.ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(300.0, h)), "Task deadlines (ns)", reg(f.px), f.tk.fg);
        f.y += h + 6.0;
        let rect = Rect::from_min_max(Pos2::new(f.left, f.y), Pos2::new(f.right, f.y + (f.px * 8.5).round()));
        tip(
            plain_text_edit_at(f.ui, &f.tk, rect, &mut st.deadlines, deadlines_id(), "Runner1=1000000\nWorker=500000", f.px),
            "Per-task execution deadline in nanoseconds.\n\
             Any execution slice longer than the limit will be flagged.\n\
             Use the task display name (e.g. 'Runner1') or 'TaskName[id]' form.",
        );
        f.y = rect.bottom() + GAP;
        f.hint(f.left, "One task per line: its name, “=”, and the longest slice allowed in nanoseconds.");
    }
}

fn page_layout(f: &mut Form, app: &mut BtfApp) {
    let cfg = &mut app.cfg;
    f.section("Timeline rows");
    f.spin_f32("Label column", &mut cfg.label_width, Range::whole(60.0, 600.0, 10.0, " px"), "Width of the task / core label column (60–600 px)");
    f.spin_f32("Row height", &mut cfg.row_h, Range::whole(12.0, 60.0, 1.0, " px"), "Height of each task / core row (12–60 px)");
    f.spin_f32("Row gap", &mut cfg.row_gap, Range::whole(0.0, 20.0, 1.0, " px"), "Vertical gap between rows (0–20 px)");
    f.section("STI rows");
    f.spin_f32("Collapsed height", &mut cfg.sti_row_h, Range::whole(12.0, 60.0, 1.0, " px"), "Height of collapsed STI channel rows (12–60 px)");
    f.spin_f32("Expanded height", &mut cfg.sti_waveform_h, Range::whole(40.0, 300.0, 1.0, " px"), "Height of expanded STI waveform rows (40–300 px)");
    let items = strings(&["Step (hold value)", "Linear (point to point)"]);
    let hint = "How the waveform line is drawn between events:\n\
                • Step: hold the previous value until the next event (staircase)\n\
                • Linear: connect events with a straight diagonal line";
    if let Some(i) = f.combo("Line style", 14.0 * f.px + 40.0, &items, Some(usize::from(!cfg.sti_step)), hint) {
        cfg.sti_step = i == 0;
    }
    f.section("CPU load graph");
    f.spin_f32(
        "CPU load row height",
        &mut cfg.cpu_row_h,
        Range::whole(16.0, 120.0, 1.0, " px"),
        "Height of each CPU load row (16–120 px) — independent of timeline row height",
    );
    f.section("Zoom and cursors");
    let range = Range { min: 0.5, max: 200.0, step: 0.5, decimals: 1, suffix: " ns/px" };
    f.spin("1:1 zoom level", &mut cfg.tpp_ns, range, "Maximum zoom-in level (0.5–200 ns/px).\nAlso sets the target level of the 1:1 zoom button.");
    f.spin_usize("Max cursors", &mut cfg.max_cursors, Range::whole(4.0, 8.0, 1.0, ""), "Maximum number of simultaneous cursors (4–8)");
    f.spin_usize(
        "Decimals of times",
        &mut cfg.time_decimals,
        Range::whole(0.0, 9.0, 1.0, ""),
        "Decimal-digit precision for times shown throughout the UI (tooltips, cursors, bookmarks, status bar, etc.) (0–9)",
    );
}

fn page_ai(f: &mut Form, st: &mut SettingsUi, app: &mut BtfApp) {
    let busy = st.busy();
    let auth = st.ai.auth_ui();
    let labelled = |items: &[(String, String)]| items.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>();
    let at = |items: &[(String, String)], key: &str| items.iter().position(|(k, _)| k == key);

    f.section("Assistant");
    f.switch(&mut st.ai.enabled, "Enable AI Assistant", "It sends Analysis Findings to the endpoint below when you ask it. When off, the AI tab is hidden.");
    let items = sp::context_mode_labels();
    let had = f.y;
    if let Some(i) = f.combo("Context", 420.0, &labelled(&items), at(&items, &st.ai.context_mode), &sp::context_mode_tooltip()) {
        st.ai.context_mode.clone_from(&items[i].0);
    }
    if f.y > had {
        f.hint(f.field, &sp::context_mode_overview());
    }
    let items = st.ai.languages.clone();
    let sel = items.iter().position(|l| *l == st.ai.response_language);
    if let Some(i) = f.combo("Reply language", 240.0, &items, sel, "Language for AI Assistant replies (also available via Language… in the AI panel).") {
        st.ai.response_language.clone_from(&items[i]);
    }

    f.section("Connection");
    let items: Vec<(String, String)> = st.ai.catalog.iter().map(|r| (r.0.clone(), r.1.clone())).collect();
    let hint = "Ollama runs locally; OpenAI and Gemini are cloud APIs; Custom is any other OpenAI-compatible endpoint. \
                Importing a JSON file whose preset name is not in this list adds it. Each preset keeps its own base URL, model, and API key.";
    let had = f.y;
    if let Some(i) = f.combo("Preset", 420.0, &labelled(&items), at(&items, &st.ai.combo_preset()), hint) {
        st.ai.select_preset(&items[i].0);
    }
    if f.y > had && !auth.hint.is_empty() {
        f.hint(f.field, &auth.hint);
    }
    let (url_ph, model_ph) = st.ai.placeholders();
    if let Some(r) = f.row("Base URL", "endpoint address") {
        let resp = edit_at(f.ui, &f.tk, f.px, r, Id::unique("ai_base_url"), &mut st.ai.url, &url_ph, false);
        tip(resp, "OpenAI-compatible API root, e.g. http://localhost:11434/v1 for Ollama.");
    }
    if let Some(r) = f.row("Model", "refresh") {
        let button = Rect::from_min_size(Pos2::new(r.right() - r.height(), r.top()), Vec2::splat(r.height()));
        let open = std::mem::take(&mut st.open_model_popup);
        let names = st.ai.model_items.clone();
        let resp = edit_combo_at(f.ui, &f.tk, f.px, r.with_max_x(button.left() - 6.0), Id::unique("ai_model"), &mut st.ai.model, &model_ph, &names, open);
        tip(
            resp,
            "Model id served by that endpoint (e.g. `ollama list` name, gpt-4o-mini, or gemini-flash-lite-latest). \
             Refresh to list models from GET /models.",
        );
        let resp = qbtn_at(f.ui, &f.tk, f.px, button, "", !busy, Id::unique("ai_refresh"));
        f.button_focus |= resp.has_focus();
        let ink = if busy { f.tk.tb_disabled } else { f.tk.fg };
        icons::ic("refresh", icons::IC_REFRESH, ink, 15.0).paint_at(f.ui, Rect::from_center_size(button.center(), Vec2::splat(15.0)));
        if tip(resp, "Refresh model list from this endpoint").clicked() && !busy {
            start_list_models(st, app);
        }
    }
    let items = sp::auth_mode_labels();
    let hint = "How this preset authenticates. None for a local server; API key to paste a provider key; \
                Sign in opens the vendor page so you can log in and paste the key or token.";
    if let Some(i) = f.combo("Authentication", 240.0, &labelled(&items), at(&items, &st.ai.auth_mode), hint) {
        st.ai.auth_mode.clone_from(&items[i].0);
    }
    if auth.show_cred {
        if let Some(r) = f.row(auth.cred_label.trim_end_matches(':'), "api key token credential") {
            let resp = edit_at(f.ui, &f.tk, f.px, r, Id::unique("ai_api_key"), &mut st.ai.api_key, &auth.key_placeholder, true);
            tip(
                resp,
                "API key or access token for this preset, or this preset's own environment variable (see the status line below). \
                 Local Ollama needs none. Stored per preset in btf_viewer.rc.",
            );
            f.hint(f.field, &auth.status);
            if auth.signin_visible || auth.logout_visible || auth.env_btn_visible {
                let (mut x, y) = (f.field, f.y);
                if auth.signin_visible && f.button(&mut x, y, &auth.signin_label, true, "Open the provider sign-in or API-key page in your browser, then paste the key or token above.") {
                    if let Some(url) = st.ai.signin() {
                        let _ = crate::outside::open(&url);
                    }
                }
                if auth.logout_visible && f.button(&mut x, y, "Log out", true, "Clear the saved key or token for this preset.") {
                    st.ai.logout();
                }
                let hint = "Clear the saved key for this preset so its environment variable takes over. Does not change the environment itself.";
                if auth.env_btn_visible && f.button(&mut x, y, "Clear override", true, hint) {
                    st.ai.clear_override();
                }
                f.y += f.h() + GAP;
            }
        }
    }
    f.switch(&mut st.ai.insecure_tls, "Allow self-signed TLS", "Skips the certificate check for this preset. Use it only on networks you trust.");
    if f.begin("Test connection import export") {
        let (mut x, y) = (f.left, f.y);
        let label = if st.test_rx.is_some() { "Testing…" } else { "Test connection" };
        let hint = "List models and run a tiny chat probe against this endpoint. Status updates appear below — first model load can take a couple of minutes.";
        if f.button(&mut x, y, label, !busy, hint) {
            start_test(st, app);
        }
        let hint = "Load preset, checkbox flags, base URL, model, and API key from a JSON file. Unknown preset names are added to the list \
                    (see examples/ai/ollama.json, gemini.json, openai.json, deepseek.json, grok.json, presets.json).";
        if f.button(&mut x, y, "Import…", true, hint) {
            import_settings(st);
        }
        let hint = "Save all presets (base URL, model, auth mode), the active preset, and global settings (reply language, context mode, checkbox flags) \
                    to a JSON file. API keys are not included.";
        if f.button(&mut x, y, "Export…", true, hint) {
            export_settings(st);
        }
        f.y += f.h() + 8.0;
        if !st.ai.status.is_empty() {
            let color = match st.ai.status_kind {
                StatusKind::Ok => f.tk.sem_ok,
                StatusKind::Error => f.tk.sem_err,
                StatusKind::Info => f.tk.fg_dim,
            };
            let room = Rect::from_min_max(Pos2::new(f.left, f.y), Pos2::new(f.right, f.y + 400.0));
            let mut line = f.ui.new_child(egui::UiBuilder::new().id_salt("ai_status").max_rect(room));
            let r = line.add(egui::Label::new(RichText::new(&st.ai.status).font(reg(f.px)).color(color)).selectable(true).wrap());
            f.y = r.rect.bottom().max(f.y) + GAP;
        }
    }

    f.section("Privacy");
    f.switch(&mut st.ai.redact, "Anonymize task names for cloud", "Endpoints that are not local get Task-1, Task-2, … instead of the names.");
    f.switch(&mut st.ai.sensitive, "Treat this trace as sensitive", "Turns cloud AI off on this computer. Local endpoints still work.");
    let log = client::mcp_log_path().file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    f.switch(&mut st.ai.mcp_log, "Log MCP messages to file", &format!("For debugging. Adds to ./{log}, which can grow large."));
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
    app.mode = Mode::Dark;
    // One's own theme can be chosen again.
    app.look.source = Source::App;
    app.set_ui_font_px(UI_FONT_PX);
    app.link_viewports = false;
    let old = &app.cfg;
    app.cfg = ViewCfg { hair: old.hair, overview_map: old.overview_map, ai: old.ai, ui_px: old.ui_px, ..ViewCfg::default() };
    for (on, _) in panels(app) {
        *on = true;
    }
    if st.before.stats.is_none() {
        st.before.stats = Some(app.stats.layout());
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
    app.rc.set_bool("view", "follow_system", app.mode == Mode::System);
    app.rc.set("view", "timeline_font_px", app.cfg.font_px as i64);
    app.rc.set("view", "interface_font_px", app.ui_font_px() as i64);
    app.look.save(&mut app.rc);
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
    for d in app.tabs.iter_mut().map(|t| &mut t.doc).filter(|d| d.cursors.len() > app.cfg.max_cursors) {
        d.push_undo();
        d.keep_cursors(app.cfg.max_cursors);
    }
    app.rc.set("view", "cpu_load_row_h", app.cfg.cpu_row_h as i64);
    app.rc.set("view", "time_decimals", app.cfg.time_decimals);
    app.rc.set("view", "sti_line_style", if app.cfg.sti_step { "step" } else { "linear" });
    if st.before.stats.is_some() {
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
