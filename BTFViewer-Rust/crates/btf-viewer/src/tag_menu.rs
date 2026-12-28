//! How the user wants to see a tag channel: `_tag_settings_button`,
//! `_tag_settings_menu` and `_edit_tag_alias`. Statistics, the plot window and
//! the timeline open the same menu.
use crate::app::BtfApp;
use crate::notebook_dialog::{menu_btn_at, menu_btn_w, qmenu_sep, reg, text_at};
use crate::theme::{row_h, tokens, Tokens, R_SM};
use btf_core::plot::misc::{self, TagCommand};
use btf_core::BtfTrace;
use egui::{LayerId, Order, Popup, PopupCloseBehavior, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

/// An item without its text: the column of check marks at the left, 16 at the right.
const EXTRA_W: f32 = 48.0;

#[derive(Default)]
pub struct TagUi {
    /// The channel whose menu is open, and where.
    menu: Option<(String, Pos2)>,
    /// The channel that gets a name, and what the user typed.
    rename: Option<(String, String)>,
}

#[cfg(test)]
impl TagUi {
    pub fn renaming(&self) -> bool {
        self.rename.is_some()
    }

    pub fn open(&self) -> bool {
        self.menu.is_some()
    }
}

fn popup_id() -> egui::Id {
    egui::Id::unique("tag_menu")
}

/// What the button that opens the menu says: the format in use.
pub fn button_text(t: &BtfTrace, channel: &str) -> String {
    misc::tag_format_label(&misc::tag_chart_preferences(t, channel).format).to_string()
}

/// The button of the plot window that opens the menu.
pub fn button(ui: &mut Ui, text: &str) -> Response {
    let tk = tokens(ui.visuals().dark_mode);
    let px = crate::fonts::px(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::new(menu_btn_w(ui, px, text), crate::theme::control_h(px)), Sense::hover());
    let id = ui.scope_id().with("tag_button");
    menu_btn_at(ui, &tk, px, r, text, true, id)
}

fn item(ui: &mut Ui, tk: &Tokens, base: f32, w: f32, text: &str, checked: bool, enabled: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, row_h(base) + 2.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.painter().rect_filled(r, R_SM, tk.hover);
    }
    if checked {
        let c = Pos2::new(r.left() + 16.0, r.center().y);
        let tick = [Vec2::new(-4.5, 0.2), Vec2::new(-1.4, 3.4), Vec2::new(4.5, -3.2)].map(|v| c + v);
        ui.painter().line(tick.to_vec(), Stroke::new(1.8, tk.accent_ui));
    }
    text_at(ui, r.with_min_x(r.left() + 32.0), text, reg(base), if enabled { tk.fg } else { tk.fg_dim });
    resp
}

/// The menu; returns what was picked.
fn items(ui: &mut Ui, tk: &Tokens, base: f32, t: &BtfTrace, ch: &str) -> Option<Pick> {
    let p = misc::tag_chart_preferences(t, ch);
    let about = |f: &str| match f {
        "int32" => "Signed integer",
        "float32" => "IEEE 754 bit interpretation",
        _ => "Unsigned integer",
    };
    let sample = t.tag_samples_by_channel.get(ch).and_then(|v| v.first());
    let sample = sample.map_or("No sample available".into(), |s| {
        let v = misc::tag_sample_value(s, &p.format).map_or("—".into(), misc::format_tag_value);
        format!("{} · 0x{:08X} → {v}", about(&p.format), s.raw_uint32)
    });
    let log2 = if p.format == "float32" { "Log₂ (signed log₂(|value|))" } else { "Log₂ (signed log₂(1 + |value|))" };
    let saved = if misc::has_tag_settings(t, ch) { "Saved for this trace" } else { "Default · UInt32 / Linear / Fit range" };
    const ALL: &str = "Apply these settings to all tag channels";
    let widest = [sample.as_str(), log2, saved, ALL].iter().map(|s| ui.painter().layout_no_wrap(s.to_string(), reg(base), tk.fg).size().x).fold(0.0, f32::max);
    let w = widest.ceil() + EXTRA_W;

    let mut pick = None;
    let mut add = |ui: &mut Ui, text: &str, checked: bool, tip: &str, what: Pick| {
        let r = item(ui, tk, base, w, text, checked, true);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
        if r.clicked() {
            pick = Some(what);
        }
    };
    let set = Pick::Set;
    add(ui, "Rename tag…", false, "", Pick::Rename);
    if !p.alias.is_empty() {
        add(ui, "Reset tag name", false, "", set(TagCommand::Alias(String::new())));
    }
    qmenu_sep(ui, tk, w);
    for f in misc::TAG_REPRESENTATIONS {
        add(ui, misc::tag_format_label(f), p.format == *f, about(f), set(TagCommand::Format(f)));
    }
    item(ui, tk, base, w, &sample, false, false);
    qmenu_sep(ui, tk, w);
    add(ui, "Linear", p.scale != "log2", "", set(TagCommand::Log2(false)));
    add(ui, log2, p.scale == "log2", "", set(TagCommand::Log2(true)));
    add(ui, "Include zero", p.include_zero, "", set(TagCommand::ToggleZero));
    qmenu_sep(ui, tk, w);
    add(ui, ALL, false, "", set(TagCommand::All));
    add(ui, "Reset to default", false, "", set(TagCommand::Reset));
    item(ui, tk, base, w, saved, false, false);
    pick
}

enum Pick {
    Rename,
    Set(TagCommand),
}

impl BtfApp {
    pub(crate) fn open_tag_menu(&mut self, ctx: &egui::Context, channel: &str, at: Pos2) {
        self.tag_ui.menu = Some((channel.to_string(), at));
        Popup::open_id(ctx, popup_id());
    }

    /// The menu and the "Rename tag" dialog, when they are open.
    pub(crate) fn tag_windows(&mut self, ctx: &egui::Context) {
        let Some(trace) = self.doc().map(|d| d.trace.clone()) else {
            self.tag_ui = TagUi::default();
            return;
        };
        let tk = self.tokens();
        if let Some((ch, at)) = self.tag_ui.menu.clone() {
            let base = self.ui_font_px();
            let frame = crate::notebook_dialog::menu_frame(ctx, &tk);
            let shown = Popup::new(popup_id(), ctx.clone(), at, LayerId::new(Order::Foreground, popup_id()))
                .kind(egui::PopupKind::Menu)
                .open_memory(None)
                .frame(frame)
                .gap(0.0)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    items(ui, &tk, base, &trace, &ch)
                });
            let pick = shown.and_then(|r| r.inner);
            if pick.is_some() {
                Popup::close_id(ctx, popup_id());
            }
            if !Popup::is_id_open(ctx, popup_id()) {
                self.tag_ui.menu = None;
            }
            match pick {
                Some(Pick::Rename) => {
                    let alias = misc::tag_chart_preferences(&trace, &ch).alias;
                    self.tag_ui.rename = Some((ch, alias));
                }
                Some(Pick::Set(c)) => self.set_tag(&ch, c),
                None => {}
            }
        }
        self.rename_window(ctx);
    }

    /// `_edit_tag_alias`
    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((ch, text)) = &mut self.tag_ui.rename else { return };
        let tk = tokens(self.dark);
        let (mut open, mut save) = (true, false);
        let mut cancel = false;
        let id = egui::Id::unique("tag_rename");
        let edit = id.with("text");
        let fresh = !ctx.memory(|m| m.areas().visible_last_frame(&LayerId::new(Order::Middle, id)));
        let box_id = id.with("done");
        crate::win::dialog(ctx, id, "Rename tag", &mut open, 400.0, None, |ui| {
            ui.label(format!("Display name for {ch}:\nLeave blank to restore the original name. Saved for this trace."));
            ui.add_space(6.0);
            let hint = misc::tag_plain_label(ch);
            let px = crate::fonts::px(ui);
            let (at, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), crate::theme::control_h(px)), Sense::hover());
            let r = crate::notebook_dialog::line_edit_at(ui, &tk, at, text, edit, &hint, px);
            if text.chars().count() > 80 {
                *text = text.chars().take(80).collect();
            }
            if fresh {
                // `QInputDialog` starts with the text selected.
                r.request_focus();
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), edit).unwrap_or_default();
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), edit);
            }
            save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let hit = ui.push_id(box_id, |ui| crate::win::buttons(ui, &["Cancel"], "Save")).inner;
            save |= hit == Some(1);
            cancel = hit == Some(0);
        });
        if save || cancel || !open {
            let (ch, text) = self.tag_ui.rename.take().unwrap_or_default();
            if save {
                self.set_tag(&ch, TagCommand::Alias(text));
            }
        }
    }

    /// `_set_tag_representation`: everything that shows the channel follows,
    /// and the settings file keeps it for the trace.
    pub(crate) fn set_tag(&mut self, channel: &str, command: TagCommand) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        misc::update_tag_preferences(&tab.doc.trace, channel, &command);
        tab.ix.tag_bounds.clear();
        if !tab.doc.find_query.trim().is_empty() {
            crate::panels::recompute_find(&mut tab.doc);
        }
        let (path, json) = (tab.doc.path.clone(), misc::tag_settings_json(&tab.doc.trace));
        self.stats.rebuild();
        self.refresh_plot();
        // A package's trace sits in a temporary folder that has another name
        // the next time.
        if !crate::staged_traces::is_staged(&path) {
            self.rc.set("tag_representations", &crate::settings::trace_key(&path), json);
            self.rc.flush();
        }
    }
}

/// The button of a tag's row on the timeline.
pub(crate) fn paint_pill(p: &egui::Painter, tk: &Tokens, r: Rect, text: &str) {
    crate::win::mark(p.ctx(), "tag/pill", r);
    p.rect(r, r.height() / 2.0, tk.c_sti_bg, Stroke::new(1.0, tk.c_sti_lbl.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    let c = Pos2::new(r.center().x - 5.0, r.center().y);
    p.with_clip_rect(r.intersect(p.clip_rect())).text(c, egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.0), tk.c_sti_lbl);
    crate::notebook_dialog::chevron(p, Pos2::new(r.right() - 10.0, r.center().y + 0.5), 7.0, 0.0, tk.c_sti_lbl);
}
