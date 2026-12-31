//! The theme editor: changes the colours of the light and the dark
//! appearance, which show at once in the whole app and in a small preview,
//! loads the colour schemes of KDE Plasma, and imports and exports themes.

use crate::app::BtfApp;
use crate::compare_dialog::{elide_f, qt_text};
use crate::form::{search_at, segmented_at, segmented_w, tip};
use crate::kde;
use crate::notebook_dialog::{adv, btn_w, check_box_at, chevron, focus_ring, label_h, line_edit_at, line_edit_text, menu_frame, qbtn_at, qprimary_at, qt_scroll, reg, semi, text_at};
use crate::settings_dialog::undo_icon;
use crate::theme::{contrast, control_h, readable_on, row_h, Palette, Theme, Tokens, PALETTE_KEYS, R_LG, R_MD, R_SM};
use crate::themes::{self, hex_text, parse_color, Look, Mode, Source};
use egui::{Align, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const SIZE: Vec2 = Vec2::new(740.0, 720.0);
const MIN: Vec2 = Vec2::new(600.0, 420.0);
const PAD: f32 = 20.0;

pub(crate) struct ThemeEditor {
    /// The theme as it is now, and as it was loaded: a reset goes back to it.
    pub theme: Theme,
    base: Theme,
    /// The theme in use when the editor opened.
    opened: Theme,
    /// The appearance being edited.
    pub dark: bool,
    /// What Cancel puts back.
    before: (Look, Mode, bool),
    section: usize,
    search: String,
    changed_only: bool,
    low_only: bool,
    /// Listed as hard to read since that filter was chosen: they stay listed
    /// once they read well.
    low_kept: HashSet<(bool, &'static str)>,
    /// Codes being typed.
    typing: HashMap<(bool, &'static str), String>,
    preview: bool,
    /// The outcome of the last import or export, and whether it is an error.
    message: Option<(bool, String)>,
    installed: Vec<(String, PathBuf)>,
    plasma: bool,
}

impl ThemeEditor {
    pub fn new(app: &BtfApp) -> Self {
        let theme = app.look.theme().unwrap_or_default();
        ThemeEditor {
            base: theme.clone(),
            opened: theme.clone(),
            theme,
            dark: app.dark,
            before: (app.look.clone(), app.mode, app.dark),
            section: 0,
            search: String::new(),
            changed_only: false,
            low_only: false,
            low_kept: HashSet::new(),
            typing: HashMap::new(),
            preview: true,
            message: None,
            installed: kde::installed(),
            plasma: kde::current().is_some(),
        }
    }

    /// Starts from `t`. A scheme of Plasma is light or `dark`: its side shows.
    fn load(&mut self, t: Theme, dark: Option<bool>) {
        self.dark = dark.unwrap_or(self.dark);
        self.message = Some((false, format!("Loaded “{}”.", t.name)));
        self.base = t.clone();
        self.theme = t;
        self.typing.clear();
        self.low_kept.clear();
    }

    fn read(&mut self, path: &std::path::Path) {
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned());
        match text.map_err(|e| e.to_string()).and_then(|text| Ok((themes::import(&text)?, kde::Scheme::parse(&text)))) {
            Ok((t, scheme)) => self.load(t, scheme.map(|s| s.dark())),
            Err(e) => self.message = Some((true, format!("Cannot read {file}: {e}"))),
        }
    }

    fn export(&mut self) {
        let dialog = rfd::FileDialog::new().set_title("Export theme").set_file_name(file_name(&self.theme.name)).add_filter("Theme files", &["json"]);
        let Some(path) = crate::outside::save_file(dialog) else { return };
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = serde_json::to_string_pretty(&themes::to_json(&self.theme)).unwrap_or_default() + "\n";
        self.message = Some(match std::fs::write(&path, text) {
            Ok(()) => (false, format!("Exported to {file}.")),
            Err(e) => (true, format!("Cannot write {file}: {e}")),
        });
    }

    fn changed(&self, dark: bool, key: &str) -> bool {
        self.theme.palette(dark).get(key) != self.base.palette(dark).get(key)
    }

    /// The look with this theme: the one from before if nothing was changed,
    /// and one of the app's or the desktop's if it is just that.
    fn look(&self) -> Look {
        if self.theme == self.opened {
            return self.before.0.clone();
        }
        let old = self.before.0.custom.clone();
        if self.theme == Theme::default() {
            return Look { source: Source::App, custom: old };
        }
        if let Some(i) = (0..kde::presets().count()).find(|i| kde::preset(*i) == self.theme) {
            return Look { source: Source::Preset(i), custom: old };
        }
        if kde::current().is_some_and(|s| s.theme() == self.theme) {
            return Look { source: Source::Plasma, custom: old };
        }
        let mut t = self.theme.clone();
        if t.name.trim().is_empty() || t.name == Theme::default().name || kde::presets().any(|p| p == t.name) {
            t.name = format!("{} (edited)", if t.name.trim().is_empty() { "Theme" } else { t.name.trim() });
        }
        Look { source: Source::Custom, custom: Some(t) }
    }
}

/// A file name for the theme `name`.
fn file_name(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).collect();
    format!("{}.json", Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or("Theme"))
}

/// The colours that are hard to read on something they are drawn on, and why.
fn hard_to_read(p: &Palette) -> HashMap<&'static str, String> {
    let on: [(&str, Color32, f32, &[(&str, Color32)]); 9] = [
        ("text", p.text, 4.5, &[("windows", p.window), ("bars", p.bar), ("lists", p.view), ("cards", p.raised), ("buttons", p.control), ("a hovered row", p.hover)]),
        ("dim", p.dim, 3.0, &[("windows", p.window), ("bars", p.bar), ("lists", p.view), ("cards", p.raised)]),
        ("link", p.link, 3.0, &[("windows", p.window), ("lists", p.view), ("cards", p.raised)]),
        ("on_accent", p.on_accent, 3.0, &[("the accent", p.accent)]),
        ("success", p.success, 3.0, &[("windows", p.window), ("lists", p.view)]),
        ("warning", p.warning, 3.0, &[("windows", p.window), ("lists", p.view)]),
        ("danger", p.danger, 3.0, &[("windows", p.window), ("lists", p.view)]),
        ("tl_text", p.tl_text, 4.5, &[("task names", p.tl_labels), ("the ruler", p.tl_ruler), ("core rows", p.tl_core), ("event rows", p.tl_sti)]),
        ("accent", p.accent, 1.5, &[("windows", p.window)]),
    ];
    let mut out = HashMap::new();
    for (key, ink, min, on) in on {
        let worst = on.iter().map(|(name, bg)| (contrast(ink, *bg), name)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((c, name)) = worst.filter(|w| w.0 < min) {
            let what = if key == "accent" { "Hard to see" } else { "Hard to read" };
            out.insert(key, format!("{what} on {name}: contrast {c:.1} : 1, should be {min} : 1"));
        }
    }
    out
}

fn search_id() -> Id {
    Id::unique("theme_search")
}

/// Cancel: the look is what it was.
pub(crate) fn cancel(app: &mut BtfApp, ctx: &egui::Context) {
    let Some(ed) = app.theme_editor.take() else { return };
    (app.look, app.mode, app.dark) = ed.before;
    app.apply_theme(ctx);
}

/// Draws the editor; true when it was closed.
pub(crate) fn show(app: &mut BtfApp, ctx: &egui::Context) -> bool {
    let Some(mut ed) = app.theme_editor.take() else { return true };
    let id = Id::unique("theme_editor");
    let (tk, px) = (app.tokens(), app.ui_font_px());
    let shown = (ed.theme.clone(), ed.dark);
    let (mut open, mut ok, mut back) = (true, false, false);
    if crate::win::is_active(ctx, id) && !egui::Popup::is_any_open(ctx) {
        if ctx.memory(|m| m.focused()).is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            ok = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(search_id()));
        }
    }
    let w = crate::win::Client { id, title: "Theme Editor", size: SIZE, min: MIN, modal: true, fill: tk.win_bg };
    crate::win::client(ctx, w, &mut open, |ui, rect| {
        let h = control_h(px) + 2.0;
        let foot = rect.with_min_y(rect.bottom() - h - 28.0);
        let body = Rect::from_min_max(rect.min + Vec2::new(PAD, 14.0), Pos2::new(rect.right() - PAD, foot.top()));
        ed.body(ui, &tk, px, body);
        ui.painter().rect_filled(foot.with_max_y(foot.top() + 1.0), 0.0, tk.sep);
        let row = foot.shrink2(Vec2::new(PAD, 14.0));
        let w = (adv(ui, "Cancel", &semi(px)).ceil() + 34.0).max(104.0);
        let r = Rect::from_min_size(Pos2::new(row.right() - w, row.top()), Vec2::new(w, h));
        let sid = ui.scope_id();
        back = qbtn_at(ui, &tk, px, r.translate(Vec2::new(-w - 10.0, 0.0)), "Cancel", true, sid.with("cancel")).clicked();
        ok |= qprimary_at(ui, &tk, px, r, "OK", true, sid.with("ok")).clicked();
    });
    if back || !open {
        app.theme_editor = Some(ed);
        cancel(app, ctx);
        return true;
    }
    if ok {
        app.look = ed.look();
        (app.mode, app.dark) = (ed.before.1, ed.before.2);
        app.apply_theme(ctx);
        match &mut app.settings_ui {
            // It is saved with the other settings.
            Some(st) => st.theme_edited(&app.look),
            None => {
                app.look.save(&mut app.rc);
                app.rc.flush();
            }
        }
        return true;
    }
    if shown != (ed.theme.clone(), ed.dark) || app.look.custom.as_ref() != Some(&ed.theme) {
        app.look = Look { source: Source::Custom, custom: Some(ed.theme.clone()) };
        app.dark = ed.dark;
        app.mode = if ed.dark { Mode::Dark } else { Mode::Light };
        app.apply_theme(ctx);
        ctx.request_repaint();
    }
    app.theme_editor = Some(ed);
    false
}

impl ThemeEditor {
    fn body(&mut self, ui: &mut Ui, tk: &Tokens, px: f32, room: Rect) {
        let h = control_h(px);
        let id = ui.scope_id();
        let mut y = room.top();
        let mut line = |h: f32, gap: f32| {
            let r = Rect::from_min_max(Pos2::new(room.left(), y), Pos2::new(room.right(), y + h));
            y += h + gap;
            r
        };

        // Name and appearance.
        let r = line(h, 12.0);
        let modes = ["Light", "Dark"];
        let seg = r.with_min_x(r.right() - segmented_w(ui, px, &modes));
        if let Some(i) = segmented_at(ui, tk, px, seg, &modes, usize::from(self.dark), id.with("appearance")) {
            self.dark = i == 1;
            self.typing.clear();
        }
        text_at(ui, r, "Name", reg(px), tk.fg);
        let x = r.left() + adv(ui, "Name", &reg(px)).ceil() + 12.0;
        let field = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new((x + 260.0).min(seg.left() - 20.0), r.bottom()));
        line_edit_at(ui, tk, field, &mut self.theme.name, Id::unique("theme_name"), "Name of the theme", px);

        // Load, import, export.
        let r = line(h, 10.0);
        let mut x = r.left();
        let mut next = |ui: &Ui, s: &str, more: f32| {
            let b = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(btn_w(ui, px, s) + more, h));
            x = b.right() + 8.0;
            b
        };
        let b = next(ui, "Themes", 16.0);
        self.themes_menu(ui, tk, px, b);
        let b = next(ui, "Import…", 0.0);
        if tip(qbtn_at(ui, tk, px, b, "Import…", true, id.with("import")), "Read a theme exported here, or a .colors file of KDE Plasma").clicked() {
            let dialog = rfd::FileDialog::new().set_title("Import theme").add_filter("Themes and KDE color schemes", &["json", "colors"]).add_filter("All files", &["*"]);
            if let Some(path) = crate::outside::pick_file(dialog) {
                self.read(&path);
            }
        }
        let b = next(ui, "Export…", 0.0);
        if tip(qbtn_at(ui, tk, px, b, "Export…", true, id.with("export")), "Write this theme, light and dark, to a file").clicked() {
            self.export();
        }
        let dirty = self.theme.light != self.base.light || self.theme.dark != self.base.dark;
        let b = next(ui, "Reset all", 0.0);
        if tip(qbtn_at(ui, tk, px, b, "Reset all", dirty, id.with("reset_all")), &format!("All colors as they are in “{}”", self.base.name)).clicked() && dirty {
            self.theme = Theme { name: std::mem::take(&mut self.theme.name), ..self.base.clone() };
            self.typing.clear();
        }
        if let Some((error, text)) = &self.message {
            let r = line(label_h(ui, px), 10.0);
            let c = if *error { tk.sem_err } else { tk.sem_ok };
            ui.painter().circle_filled(Pos2::new(r.left() + 5.0, r.center().y), 4.0, c);
            let shown = elide_f(ui, text, reg(px), r.width() - 18.0);
            text_at(ui, r.with_min_x(r.left() + 18.0), &shown, reg(px), if *error { tk.sem_err } else { tk.fg_dim });
        }

        // Preview.
        if room.height() > 470.0 {
            let r = line(label_h(ui, px) + 8.0, 4.0);
            let head = r.with_max_x(r.left() + 26.0 + adv(ui, "Preview", &semi(px)).ceil());
            let resp = ui.interact(head, id.with("preview"), Sense::click());
            if resp.clicked() {
                self.preview = !self.preview;
            }
            if resp.hovered() {
                ui.painter().rect_filled(head, R_SM, tk.hover);
            }
            chevron(ui.painter(), Pos2::new(r.left() + 8.0, r.center().y), 9.0, if self.preview { 0.0 } else { 0.75 }, tk.fg_dim);
            text_at(ui, head.with_min_x(head.left() + 20.0), "Preview", semi(px), tk.fg);
            if self.preview {
                sample(ui, &Tokens::new(self.theme.palette(self.dark), self.dark), px, line(156.0, 14.0));
            }
        }

        // What is listed.
        let low = hard_to_read(self.theme.palette(self.dark));
        let changed = |s: usize| PALETTE_KEYS[s].1.iter().filter(|k| self.changed(self.dark, k.0)).count();
        let names: Vec<String> = (0..PALETTE_KEYS.len()).map(|s| match changed(s) { 0 => PALETTE_KEYS[s].0.to_string(), n => format!("{} · {n}", PALETTE_KEYS[s].0) }).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let all_changed: usize = (0..PALETTE_KEYS.len()).map(changed).sum();
        let r = line(h, 8.0);
        let picked = segmented_at(ui, tk, px, r.with_max_x(r.left() + segmented_w(ui, px, &names)), &names, self.section, id.with("section"));
        let r = line(h, 8.0);
        let field = r.with_max_x(r.left() + 230.0);
        let mut filter = search_at(ui, tk, px, field, search_id(), &mut self.search, "Filter colors").changed();
        let mut x = field.right() + 14.0;
        for (i, (on, name, n)) in [(&mut self.changed_only, "Changed", all_changed), (&mut self.low_only, "Low contrast", low.len())].into_iter().enumerate() {
            let text = format!("{name}  {n}");
            let c = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(adv(ui, &text, &reg(px)).ceil() + 34.0, h));
            x = c.right() + 8.0;
            let resp = ui.interact(c, id.with(("filter", i)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(c, R_MD, tk.hover);
            }
            check_box_at(ui, tk, Pos2::new(c.left() + 6.0, (c.center().y - 8.0).round()), *on);
            text_at(ui, c.with_min_x(c.left() + 28.0), &text, reg(px), if i == 1 && n > 0 { tk.sem_warn } else { tk.fg });
            if resp.clicked() {
                *on = !*on;
                filter = true;
                self.low_kept.clear();
            }
        }
        if let Some(s) = picked {
            self.section = s;
        }
        let query = self.search.trim().to_lowercase();
        let listed = |ed: &Self, s: usize| -> Vec<(&'static str, &'static str)> {
            let finds = |(key, name): &&(&'static str, &'static str)| {
                (query.is_empty() || name.to_lowercase().contains(&query) || key.contains(&query) || PALETTE_KEYS[s].0.to_lowercase().contains(&query))
                    && (!ed.changed_only || ed.changed(ed.dark, key))
                    && (!ed.low_only || low.contains_key(key) || ed.low_kept.contains(&(ed.dark, *key)))
            };
            PALETTE_KEYS[s].1.iter().filter(finds).copied().collect()
        };
        // A filter that finds nothing here goes where it finds something.
        if filter && listed(self, self.section).is_empty() {
            if let Some(s) = (0..PALETTE_KEYS.len()).find(|s| !listed(self, *s).is_empty()) {
                self.section = s;
            }
        }
        let rows = listed(self, self.section);
        if self.low_only {
            self.low_kept.extend(rows.iter().map(|r| (self.dark, r.0)));
        }
        let list = Rect::from_min_max(Pos2::new(room.left(), y), room.max);
        if rows.is_empty() {
            text_at(ui, list.with_max_y(list.top() + h), "No color matches.", reg(px), tk.fg_dim);
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("theme_colors", self.section)).max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        qt_scroll(&mut child, |ui, look| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_style(look);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (i, (key, name)) in rows.iter().enumerate() {
                    self.color_row(ui, tk, px, key, name, low.get(key), i % 2 == 1);
                }
                ui.add_space(8.0);
            })
        });
    }

    /// The themes to start from.
    fn themes_menu(&mut self, ui: &mut Ui, tk: &Tokens, px: f32, b: Rect) {
        let resp = qbtn_at(ui, tk, px, b, "", true, ui.scope_id().with("themes"));
        text_at(ui, b.with_min_x(b.left() + 14.0), "Themes", reg(px), tk.fg);
        chevron(ui.painter(), Pos2::new(b.right() - 15.0, b.center().y), 9.0, 0.0, tk.fg_dim);
        let resp = tip(resp, "Start from a theme of BTFViewer or a color scheme of KDE Plasma");
        let mut pick: Option<(Theme, Option<bool>)> = None;
        let mut file: Option<PathBuf> = None;
        let dark = self.dark;
        let now = self.base.name.clone();
        egui::Popup::menu(&resp).frame(menu_frame(ui.ctx(), tk)).gap(4.0).show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            const W: f32 = 290.0;
            let h = row_h(px) + 4.0;
            let head = |ui: &mut Ui, s: &str| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(W, h), Sense::hover());
                text_at(ui, r.with_min_x(r.left() + 10.0), s, semi((px * 0.92).round()), tk.fg_dim);
            };
            let entry = |ui: &mut Ui, name: &str, p: Option<&Palette>| {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(W, h), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, R_SM, tk.hover);
                } else if name == now {
                    ui.painter().rect_filled(r, R_SM, tk.selected);
                }
                let mut x = r.right() - 10.0;
                for c in p.map(|p| [p.danger, p.success, p.accent, p.text, p.view, p.window]).into_iter().flatten() {
                    x -= 13.0;
                    ui.painter().circle(Pos2::new(x + 6.0, r.center().y), 5.5, c, Stroke::new(1.0, tk.control_border));
                }
                let room = r.with_min_x(r.left() + 10.0).with_max_x(x - 8.0);
                let s = elide_f(ui, name, reg(px), room.width());
                text_at(ui, room, &s, reg(px), tk.fg);
                resp.clicked()
            };
            let own = Theme::default();
            if entry(ui, &own.name, Some(own.palette(dark))) {
                pick = Some((own, None));
            }
            head(ui, "KDE Plasma");
            for i in 0..kde::presets().count() {
                let t = kde::preset(i);
                if entry(ui, &t.name, Some(t.palette(dark))) {
                    pick = Some((t, None));
                }
            }
            if self.plasma && entry(ui, "The colors of this desktop", None) {
                pick = kde::current().map(|s| (s.theme(), Some(s.dark())));
            }
            if !self.installed.is_empty() {
                head(ui, "Installed on this computer");
                qt_scroll(ui, |ui, look| {
                    egui::ScrollArea::vertical().max_height(h * 7.0).show(ui, |ui| {
                        ui.set_style(look);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (name, path) in &self.installed {
                            if entry(ui, name, None) {
                                file = Some(path.clone());
                            }
                        }
                    })
                });
            }
        });
        if let Some((t, dark)) = pick {
            self.load(t, dark);
        }
        if let Some(path) = file {
            self.read(&path);
        }
    }

    /// A colour: its swatch and picker, its name, its code, and the button
    /// that puts back the one of the theme it was loaded from.
    #[allow(clippy::too_many_arguments)]
    fn color_row(&mut self, ui: &mut Ui, tk: &Tokens, px: f32, key: &'static str, name: &str, issue: Option<&String>, stripe: bool) {
        let dark = self.dark;
        let small = (px * 0.88).round();
        let (name_h, key_h) = (label_h(ui, px), label_h(ui, small));
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (name_h + key_h + 2.0 + 14.0).round()), Sense::hover());
        let r = r.with_max_x(r.right() - 4.0);
        if stripe {
            ui.painter().rect_filled(r, R_MD, crate::theme::mix(tk.win_bg, tk.fg, 0.035));
        }
        let id = Id::unique(("theme_color", key));
        let mut c = self.theme.palette(dark).get(key).unwrap_or_default();
        let old = c;

        let swatch = Rect::from_center_size(Pos2::new(r.left() + 26.0, r.center().y), Vec2::splat(30.0));
        crate::win::mark(ui.ctx(), &format!("theme/{key}"), swatch);
        let resp = ui.interact(swatch, id.with("swatch"), Sense::click());
        ui.painter().rect(swatch, R_MD, c, Stroke::new(1.0, crate::theme::mix(tk.win_bg, tk.fg, if resp.hovered() { 0.6 } else { 0.3 })), StrokeKind::Inside);
        if resp.has_focus() {
            focus_ring(ui.painter(), tk, swatch.expand(1.0), R_MD);
        }
        let resp = tip(resp.on_hover_cursor(egui::CursorIcon::PointingHand), "Pick a color");
        egui::Popup::menu(&resp).frame(menu_frame(ui.ctx(), tk).inner_margin(12)).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(240.0, 190.0), Sense::hover());
            crate::form::mixer_at(ui, tk, r, tk.menu_bg, id.with("mixer"), &mut c);
        });

        let changed = self.changed(dark, key);
        let back = Rect::from_center_size(Pos2::new(r.right() - 22.0, r.center().y), Vec2::splat(28.0));
        let resp = ui.interact(back, id.with("reset"), if changed { Sense::click() } else { Sense::hover() });
        if changed && resp.hovered() {
            ui.painter().rect_filled(back, R_MD, tk.hover);
        }
        undo_icon(ui, tk, back.center(), changed);
        if changed && tip(resp, &format!("As in “{}”", self.base.name)).clicked() {
            c = self.base.palette(dark).get(key).unwrap_or(c);
            self.typing.remove(&(dark, key));
        }

        let mono = egui::FontId::monospace(px);
        let h = control_h(px) - 2.0;
        let field = Rect::from_center_size(Pos2::new(back.left() - 10.0 - 50.0, r.center().y), Vec2::new(100.0, h));
        let fid = id.with("code");
        let focused = ui.memory(|m| m.has_focus(fid));
        let mut text = self.typing.get(&(dark, key)).cloned().filter(|_| focused).unwrap_or_else(|| hex_text(c));
        let valid = parse_color(&text).is_some();
        crate::notebook_dialog::field_at(ui, tk, field, focused);
        let inner = crate::notebook_dialog::edit_row(ui, field.shrink2(Vec2::new(11.0, 0.0)), &mono);
        let resp = ui
            .scope(|ui| {
                ui.style_mut().override_font_id = Some(mono.clone());
                line_edit_text(ui, inner, &mut text, fid, "", px, if valid { tk.fg } else { tk.sem_err }, tk.fg_dim, false)
            })
            .inner;
        crate::form::plain_keys(ui, &resp);
        if resp.changed() {
            if let Some(typed) = parse_color(&text) {
                c = typed;
            }
        }
        if resp.has_focus() {
            self.typing.insert((dark, key), text);
        } else if let Some(left) = self.typing.remove(&(dark, key)) {
            if parse_color(&left).is_none() {
                self.message = Some((true, format!("“{left}” is not a color: use a code like #1E90FF.")));
            }
        }

        let text = Rect::from_min_max(Pos2::new(swatch.right() + 14.0, r.top() + 7.0), Pos2::new(field.left() - 12.0, r.bottom()));
        let line = text.with_max_y(text.top() + name_h);
        let end = text_at(ui, line, name, semi(px), tk.fg).right();
        if changed {
            ui.painter().circle_filled(Pos2::new(end + 10.0, line.center().y), 3.0, tk.accent_ui);
        }
        text_at(ui, Rect::from_min_size(line.left_bottom() + Vec2::new(0.0, 2.0), Vec2::new(line.width(), key_h)), key, egui::FontId::monospace(small), tk.fg_dim);
        if let Some(issue) = issue {
            let w = Rect::from_center_size(Pos2::new(end + if changed { 30.0 } else { 16.0 }, line.center().y), Vec2::splat(18.0));
            warning(ui.painter(), w.center(), tk.sem_warn, tk.win_bg);
            tip(ui.interact(w, id.with("issue"), Sense::hover()), issue);
        }
        if c != old {
            self.theme.palette_mut(dark).set(key, c);
        }
    }
}

/// A small warning sign.
fn warning(p: &egui::Painter, c: Pos2, ink: Color32, on: Color32) {
    let tri = [Vec2::new(0.0, -7.0), Vec2::new(7.5, 6.0), Vec2::new(-7.5, 6.0)].map(|v| c + v);
    p.add(egui::Shape::convex_polygon(tri.to_vec(), ink, Stroke::NONE));
    p.line_segment([c + Vec2::new(0.0, -2.5), c + Vec2::new(0.0, 1.5)], Stroke::new(1.6, on));
    p.circle_filled(c + Vec2::new(0.0, 4.0), 1.0, on);
}

/// A piece of the window in the colours `t`: a bar, some of the timeline, and
/// a panel with a list and buttons.
fn sample(ui: &Ui, t: &Tokens, px: f32, r: Rect) {
    let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let small = (px * 0.92).round();
    let (f, fs) = (reg(px), reg(small));
    q.rect_filled(r, R_LG, t.win_bg);
    let bar = r.with_max_y(r.top() + 32.0);
    q.rect_filled(bar, egui::CornerRadius { nw: R_LG as u8, ne: R_LG as u8, sw: 0, se: 0 }, t.bar);
    q.rect_filled(bar.with_min_y(bar.bottom() - 1.0), 0.0, t.sep);
    let mut x = bar.left() + 14.0;
    for (s, on) in [("File", false), ("View", false), ("Task View", true), ("Core View", false)] {
        let w = adv(ui, s, &f).ceil() + 18.0;
        let b = Rect::from_min_size(Pos2::new(x, bar.top() + 4.0), Vec2::new(w, 24.0));
        if on {
            q.rect_filled(b, R_SM, t.selected);
        }
        qt_text(ui, &q, b.center().x, b, Align::Center, s, f.clone(), if on { t.on_selected } else { t.fg });
        x += w + 4.0;
    }
    let panel = Rect::from_min_max(Pos2::new(r.left() + r.width() * 0.6, bar.bottom()), r.max);
    let tl = Rect::from_min_max(Pos2::new(r.left(), bar.bottom()), Pos2::new(panel.left(), r.bottom()));
    let names = tl.with_max_x(tl.left() + 82.0);
    let ruler = tl.with_max_y(tl.top() + 20.0);
    q.rect_filled(tl, egui::CornerRadius { sw: R_LG as u8, ..Default::default() }, t.c_row_even);
    q.rect_filled(names, egui::CornerRadius { sw: R_LG as u8, ..Default::default() }, t.c_label_bg);
    q.rect_filled(ruler, 0.0, t.c_ruler_bg);
    for i in 0..4 {
        let x = names.right() + 12.0 + i as f32 * 74.0;
        q.rect_filled(Rect::from_min_size(Pos2::new(x, ruler.bottom() - 6.0), Vec2::new(1.0, 6.0)), 0.0, t.c_header_txt);
        qt_text(ui, &q, x + 4.0, ruler, Align::Min, &format!("{} ms", i * 5), fs.clone(), t.c_header_txt);
    }
    let rows: [(&str, &[(f32, f32)], usize); 3] = [("Runner1", &[(0.02, 0.2), (0.5, 0.62)], 0), ("Worker", &[(0.2, 0.42), (0.7, 0.9)], 3), ("IDLE", &[(0.42, 0.5), (0.62, 0.7)], 6)];
    let step = (tl.bottom() - ruler.bottom()) / 3.0;
    for (i, (name, segs, c)) in rows.iter().enumerate() {
        let row = Rect::from_min_max(Pos2::new(names.right(), ruler.bottom() + i as f32 * step), Pos2::new(tl.right(), ruler.bottom() + (i + 1) as f32 * step));
        if i % 2 == 1 {
            q.rect_filled(row, 0.0, t.c_row_odd);
        }
        q.rect_filled(Rect::from_min_max(Pos2::new(tl.left(), row.top()), Pos2::new(tl.right(), row.top() + 1.0)), 0.0, t.c_sep);
        qt_text(ui, &q, names.left() + 14.0, row, Align::Min, name, fs.clone(), t.c_label_txt);
        for (a, b) in *segs {
            let x = |v: f32| row.left() + row.width() * v;
            q.rect_filled(Rect::from_min_max(Pos2::new(x(*a), row.top() + 7.0), Pos2::new(x(*b), row.bottom() - 6.0)), 2.0, crate::theme::hex(crate::theme::PALETTE[*c]));
        }
    }
    q.rect_filled(panel.with_max_x(panel.left() + 1.0), 0.0, t.sep);
    let inner = panel.shrink2(Vec2::new(12.0, 10.0));
    let list = inner.with_max_y(inner.top() + 50.0);
    q.rect(list, R_SM, t.input_bg, Stroke::new(1.0, t.sep), StrokeKind::Inside);
    let sel = Rect::from_min_size(list.min + Vec2::splat(3.0), Vec2::new(list.width() - 6.0, 22.0));
    q.rect_filled(sel, R_SM, t.selected);
    qt_text(ui, &q, sel.left() + 8.0, sel, Align::Min, "Selected row", fs.clone(), t.on_selected);
    let second = sel.translate(Vec2::new(0.0, 22.0));
    qt_text(ui, &q, sel.left() + 8.0, second, Align::Min, "Row", fs.clone(), t.fg);
    qt_text(ui, &q, sel.right() - 8.0, second, Align::Max, "Hint", fs.clone(), t.fg_dim);
    let mut x = inner.left();
    let line = Rect::from_min_size(Pos2::new(x, list.bottom() + 7.0), Vec2::new(inner.width(), 16.0));
    for (s, c) in [("Good", t.sem_ok), ("Warning", t.sem_warn), ("Problem", t.sem_err), ("Link", t.accent_ui)] {
        qt_text(ui, &q, x, line, Align::Min, s, fs.clone(), c);
        x += adv(ui, s, &fs).ceil() + 10.0;
    }
    let y = inner.bottom() - 23.0;
    let b = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(70.0, 24.0));
    q.rect_filled(b, R_SM, t.accent);
    qt_text(ui, &q, b.center().x, b, Align::Center, "Run", semi(small), t.on_accent);
    let b = b.translate(Vec2::new(78.0, 0.0));
    q.rect(b, R_SM, t.mid, Stroke::new(1.0, t.control_border), StrokeKind::Inside);
    qt_text(ui, &q, b.center().x, b, Align::Center, "Cancel", fs, readable_on(t.mid, t.fg, 4.5));
    q.rect_stroke(r, R_LG, Stroke::new(1.0, t.control_border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_files_have_a_name() {
        for (name, file) in [("Mine 2", "Mine 2.json"), ("a/b", "a-b.json"), ("", "Theme.json"), ("  ", "Theme.json")] {
            assert_eq!(file_name(name), file);
        }
    }
}
