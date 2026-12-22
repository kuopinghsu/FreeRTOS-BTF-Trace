//! The timeline's context menu (`TimelineView.contextMenuEvent`), and menus
//! with icons in the look of a `QMenu`.

use crate::app::ViewCfg;
use crate::doc::Doc;
use crate::icons::{self, ic};
use crate::notebook_dialog::{adv, reg, text_at};
use crate::theme::Tokens;
use crate::timeline::{zoom_to_segment, Interact, TlAction};
use btf_core::names::*;
use btf_core::timefmt::format_time;
use egui::{Color32, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

const IC_CHAT: &str =
    "M0 2a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4.414l-2.707 2.707A1 1 0 0 1 0 14.586V2zm2-1a1 1 0 0 0-1 1v10.586L3.293 10.5H14a1 1 0 0 0 1-1V2a1 1 0 0 0-1-1H2z";
const IC_NEAREST: &str =
    "M2 2.5A.5.5 0 0 1 2.5 2h4a.5.5 0 0 1 0 1H3v9h9v-3.5a.5.5 0 0 1 1 0V12.5a.5.5 0 0 1-.5.5h-10a.5.5 0 0 1-.5-.5v-10zM14.854 2.854a.5.5 0 0 0-.708-.708L8 8.293 5.854 6.146a.5.5 0 1 0-.708.708l2.5 2.5a.5.5 0 0 0 .708 0l6.5-6.5z";
const IC_RIBBON: &str =
    "M2 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v13.5a.5.5 0 0 1-.74.439L8 13.069l-5.26 2.87A.5.5 0 0 1 2 15.5V2z";
const IC_BOOKMARK: &str =
    "M2 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v13.5a.5.5 0 0 1-.74.439L8 13.069l-5.26 2.87A.5.5 0 0 1 2 15.5V2zm2-1a1 1 0 0 0-1 1v12.566l4.74-2.586a.5.5 0 0 1 .48 0L13 14.566V2a1 1 0 0 0-1-1H4z";
const IC_NOTE: &str =
    "M12.854 0.146a.5.5 0 0 0-.707 0L10.5 1.793 14.207 5.5l1.647-1.646a.5.5 0 0 0 0-.708l-3-3zm.646 6.061L9.793 2.5 3.293 9H3.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.207l6.5-6.5zm-7.468 7.468A.5.5 0 0 1 6 13.5V13h-.5a.5.5 0 0 1-.5-.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.5-.5V10h-.5a.499.499 0 0 1-.175-.032l-.179.178a.5.5 0 0 0-.11.168l-2 5a.5.5 0 0 0 .65.65l5-2a.5.5 0 0 0 .168-.11l.178-.178z";

pub(crate) const AI_OFF: &str = "Enable AI Assistant in Settings → AI";

/// The look of a menu: its colors, the text size and the item width.
pub(crate) struct Menu<'a> {
    pub tk: &'a Tokens,
    pub base: f32,
    pub w: f32,
    icons: bool,
}

/// What an item needs in height: the 16 px icon and the padding.
const ITEM_H: f32 = 33.0;
/// The same without icons.
const TEXT_H: f32 = 25.0;

impl<'a> Menu<'a> {
    /// A menu as wide as the widest of `texts` needs.
    pub fn new(ui: &mut Ui, tk: &'a Tokens, base: f32, texts: &[&str]) -> Menu<'a> {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let widest = texts.iter().map(|s| adv(ui, s, &reg(base))).fold(0.0, f32::max);
        Menu { tk, base, w: widest.ceil() + 54.0, icons: true }
    }

    /// The same without icons: [`Self::text`] adds its items.
    pub fn plain(ui: &mut Ui, tk: &'a Tokens, base: f32, texts: &[&str]) -> Menu<'a> {
        let m = Menu::new(ui, tk, base, texts);
        Menu { w: m.w - 29.0, icons: false, ..m }
    }

    pub fn text(&self, ui: &mut Ui, text: &str, on: bool) -> Response {
        self.item(ui, ("", ""), text, on)
    }

    pub fn item(&self, ui: &mut Ui, icon: (&'static str, &'static str), text: &str, on: bool) -> Response {
        let (h, left) = if self.icons { (ITEM_H, 37.0) } else { (TEXT_H, 12.0) };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(self.w, h), if on { Sense::click() } else { Sense::hover() });
        let hot = on && resp.hovered();
        if hot {
            ui.painter().rect_filled(r, 4.0, self.tk.accent);
        }
        if self.icons {
            let ink = if self.tk.dark { crate::theme::hex(0xD4D4D4) } else { self.tk.icon_tint };
            let at = Rect::from_min_size(Pos2::new(r.left(), r.center().y - 8.0), Vec2::splat(16.0));
            let img = ic(icon.0, icon.1, ink, 16.0);
            if on { img } else { img.tint(Color32::from_white_alpha(128)) }.paint_at(ui, at);
        }
        let c = match (on, hot) {
            (false, _) => self.tk.tb_disabled,
            (_, true) => Color32::WHITE,
            _ => self.tk.fg,
        };
        text_at(ui, r.with_min_x(r.left() + left), text, reg(self.base), c);
        if on { resp.on_hover_cursor(egui::CursorIcon::Default) } else { resp }
    }

    pub fn sep(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(self.w, 13.0), Sense::hover());
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(r.left() + 8.0, r.top() + 6.0), Pos2::new(r.right() - 8.0, r.top() + 7.0)), 0.0, self.tk.sep);
    }
}

/// Opens a menu where `resp` was right-clicked.
pub(crate) fn context(resp: &Response, tk: &Tokens, add: impl FnOnce(&mut Ui)) {
    popup(egui::Popup::context_menu(resp), tk, add);
}

/// The frame of a menu around `popup`.
pub(crate) fn popup(popup: egui::Popup, tk: &Tokens, add: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new().fill(tk.menu_bg).stroke(Stroke::new(1.0, tk.sep)).corner_radius(9).inner_margin(6);
    // A click on a grey entry leaves it open.
    popup.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).frame(frame).show(add);
}

pub(crate) fn show(ui: &mut Ui, tk: &Tokens, doc: &mut Doc, ix: &mut Interact, cfg: &ViewCfg, actions: &mut Vec<TlAction>) {
    let ns = ix.ctx_ns;
    let when = format_time(ns as f64, &doc.trace.time_scale, cfg.time_decimals);
    let place = format!("Place cursor here  ({when})");
    let (add_b, add_a) = (format!("Add Bookmark here  ({when})"), format!("Add Annotation here  ({when})"));
    let seg = ix.ctx_seg.clone();
    let name = seg.as_ref().map(|s| task_display_name(&s.task)).unwrap_or_default();
    let copy = format!("Copy task name  \"{name}\"");
    let mut texts = vec![place.as_str(), &add_b, &add_a, "Clear all marks"];
    if seg.is_some() {
        texts.push(&copy);
    }
    if !doc.cursors.is_empty() {
        texts.push("Remove nearest cursor");
    }
    if doc.cursors.len() >= 2 {
        texts.push("Add region to investigation");
    }
    let m = Menu::new(ui, tk, cfg.ui_px, &texts);
    let clear = ("clear", icons::IC_CLEAR);
    let some = !doc.cursors.is_empty() || !doc.bookmarks.is_empty() || !doc.annotations.is_empty();
    let tip = if some { "Clear all cursors, bookmarks, and annotations" } else { "No cursors, bookmarks, or annotations to clear" };
    let ai_tip = |r: Response| if cfg.ai { r } else { r.on_hover_text(AI_OFF) };
    let mut done = false;
    let mut pick = |r: Response| {
        done |= r.clicked();
        r.clicked()
    };
    if pick(m.item(ui, clear, "Clear all marks", some).on_hover_text(tip)) {
        actions.push(TlAction::ClearAllMarks);
    }
    m.sep(ui);
    if let Some(s) = seg {
        if pick(m.item(ui, ("copy", icons::IC_COPY), &copy, true)) {
            ui.ctx().copy_text(name);
        }
        if pick(m.item(ui, ("zoom_in", icons::IC_ZIN), "Zoom to this segment", true)) {
            zoom_to_segment(doc, &s);
        }
        if pick(m.item(ui, ("legend", icons::IC_LEGEND), "Select in Legend", true)) {
            let mk = task_merge_key(&s.task);
            doc.locked_task = Some(mk.clone());
            doc.locked_segment = None;
        }
        if pick(ai_tip(m.item(ui, ("chat", IC_CHAT), "Ask AI about this event", cfg.ai))) {
            actions.push(TlAction::AskAi { seg: s, ns });
        }
        m.sep(ui);
    }
    if pick(m.item(ui, ("cursor", icons::IC_CURSOR), &place, true)) {
        doc.add_cursor(ns, cfg.max_cursors);
    }
    if !doc.cursors.is_empty() {
        if pick(m.item(ui, ("nearest", IC_NEAREST), "Remove nearest cursor", true)) {
            if let Some(i) = (0..doc.cursors.len()).min_by_key(|i| (doc.cursors[*i] - ns).abs()) {
                doc.push_undo();
                doc.cursors.remove(i);
            }
        }
        if pick(m.item(ui, clear, "Clear all cursors", true)) {
            doc.clear_cursors();
        }
    }
    if doc.cursors.len() >= 2 {
        if pick(ai_tip(m.item(ui, ("chat", IC_CHAT), "Explain this region with AI", cfg.ai))) {
            actions.push(TlAction::ExplainRegion);
        }
        if pick(m.item(ui, ("ribbon", IC_RIBBON), "Add region to investigation", true)) {
            actions.push(TlAction::AddRegion);
        }
    }
    m.sep(ui);
    if pick(m.item(ui, ("bookmark", IC_BOOKMARK), &add_b, true)) {
        actions.push(TlAction::AddMark { ns, bookmark: true });
    }
    if pick(m.item(ui, ("note", IC_NOTE), &add_a, true)) {
        actions.push(TlAction::AddMark { ns, bookmark: false });
    }
    let (bm, an) = (!doc.bookmarks.is_empty(), !doc.annotations.is_empty());
    if bm || an {
        m.sep(ui);
    }
    if bm && pick(m.item(ui, clear, "Clear all bookmarks", true)) {
        actions.push(TlAction::ClearBookmarks);
    }
    if an && pick(m.item(ui, clear, "Clear all annotations", true)) {
        actions.push(TlAction::ClearAnnotations);
    }
    if done {
        ui.close();
    }
}
