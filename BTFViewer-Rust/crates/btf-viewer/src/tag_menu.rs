//! How the user wants to see a tag channel: `_tag_settings_button`,
//! `_tag_settings_menu` and `_edit_tag_alias`. Statistics, the plot window and
//! the timeline open the same menu.
use crate::app::BtfApp;
use crate::notebook_dialog::{qmenu_sep, reg, text_at, MENU_ITEM_H};
use crate::theme::Tokens;
use btf_core::plot::misc::{self, TagCommand};
use btf_core::BtfTrace;
use egui::{Color32, LayerId, Order, Popup, PopupCloseBehavior, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

/// `#94a3b8`
pub(crate) const BORDER: Color32 = Color32::from_rgb(0x94, 0xa3, 0xb8);
/// The menu without its widest text: frame and margin (7) and the column of
/// check marks (19) and the padding (12) on the left; 23 on the right.
const EXTRA_W: f32 = 61.0;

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

/// `{UInt32} ▾`
pub fn button_text(t: &BtfTrace, channel: &str) -> String {
    format!("{} ▾", misc::tag_format_label(&misc::tag_chart_preferences(t, channel).format))
}

/// The round button of the plot window.
pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(12.0, 3.0);
        ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, BORDER)).corner_radius(9))
    })
    .inner
}

fn item(ui: &mut Ui, tk: &Tokens, base: f32, w: f32, text: &str, checked: bool, enabled: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w - 14.0, MENU_ITEM_H), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    if hot {
        ui.painter().rect_filled(r, 4.0, tk.accent);
    }
    let c = match (enabled, hot) {
        (false, _) => tk.tb_disabled,
        (_, true) => Color32::WHITE,
        _ => tk.fg,
    };
    if checked {
        let o = Pos2::new(r.left() + 1.5, r.center().y + 3.0);
        ui.painter().line(vec![o, o + Vec2::new(3.0, 4.0), o + Vec2::new(8.0, -4.5)], Stroke::new(1.2, c));
    }
    text_at(ui, Rect::from_min_max(Pos2::new(r.left() + 31.0, r.top()), r.max), text, reg(base), c);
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
            let base = (11.0 * self.ui_font_pt() / 8.0).round();
            let frame = egui::Frame::new().fill(tk.menu_bg).stroke(Stroke::new(1.0, tk.sep)).corner_radius(9).inner_margin(6);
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
        let (mut open, mut save) = (true, false);
        let mut cancel = false;
        let id = egui::Id::unique("tag_rename");
        let edit = id.with("text");
        let fresh = !ctx.memory(|m| m.areas().visible_last_frame(&LayerId::new(Order::Middle, id)));
        let box_id = id.with("done");
        crate::win::dialog(ctx, id, "Rename tag", &mut open, 324.0, None, |ui| {
            ui.label(format!("Display name for {ch}:\nLeave blank to restore the original name. Saved for this trace."));
            ui.add_space(4.0);
            let hint = misc::tag_plain_label(ch);
            let r = ui.add(egui::TextEdit::singleline(text).id(edit).char_limit(80).hint_text(hint).desired_width(f32::INFINITY));
            if fresh {
                // `QInputDialog` starts with the text selected.
                r.request_focus();
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), edit).unwrap_or_default();
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), edit);
            }
            save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(4.0);
            ui.push_id(box_id, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    save |= ui.button("Save").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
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
        if !crate::export_host::is_staged(&path) {
            self.rc.set("tag_representations", &crate::settings::trace_key(&path), json);
            self.rc.flush();
        }
    }
}

/// `_format_rect` and `paint` of a tag row's label.
pub(crate) fn paint_pill(p: &egui::Painter, tk: &Tokens, r: Rect, text: &str) {
    p.rect_filled(r, 10.0, tk.c_sti_bg);
    p.rect_stroke(r, 10.0, Stroke::new(1.0, tk.c_sti_lbl), egui::StrokeKind::Inside);
    p.with_clip_rect(r.intersect(p.clip_rect())).text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(10.0), tk.c_sti_lbl);
}
