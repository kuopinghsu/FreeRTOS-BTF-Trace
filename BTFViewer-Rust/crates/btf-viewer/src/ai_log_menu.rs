//! The right-click menu of the AI conversation (`_show_log_menu`).

use crate::ai_panel::{ai_enabled, AiPanel};
use crate::app::BtfApp;
use crate::timeline_menu::{popup, Menu};
use btf_core::ai::report::{self, entry_value, format_ai_conversation_html, format_ai_conversation_markdown, format_ai_conversation_text};
use btf_core::ai::ui_model::{ask_ai_selection_can_ask, ask_ai_selection_menu_label, Entry};
use egui::{text_selection::LabelSelectionState, Event, OutputCommand, PointerButton, Pos2, Rect, Ui};

/// What is selected in the conversation. egui tells the selected text only
/// when a selection is made, and a right click on it would end it; so this
/// remembers the one and keeps the other from the labels.
#[derive(Default)]
struct Watch {
    /// Where the conversation is, and its layer.
    log: Option<(Rect, egui::LayerId)>,
    /// The selection now being made began there.
    ours: bool,
    selected: String,
    /// A right click there, for the next [`show`].
    clicked: Option<Pos2>,
}

impl egui::Plugin for Watch {
    fn debug_name(&self) -> &'static str {
        "ai_log_menu"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // Set anew each time the conversation is drawn.
        let log = self.log.take();
        let here = |p: Pos2| log.is_some_and(|(rect, layer)| rect.contains(p) && ctx.layer_id_at(p) == Some(layer));
        input.events.retain(|e| match e {
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers } => {
                self.ours = here(*pos);
                if !modifiers.shift {
                    self.selected.clear();
                }
                true
            }
            Event::PointerButton { pos, button: PointerButton::Secondary, pressed, .. } if here(*pos) => {
                if !pressed {
                    self.clicked = Some(*pos);
                }
                false
            }
            _ => true,
        });
    }

    fn output_hook(&mut self, _: &egui::Context, output: &mut egui::FullOutput) {
        for c in &output.platform_output.commands {
            if let OutputCommand::TextSelectionSettled(text) = c {
                self.selected = if self.ours { text.trim().to_string() } else { String::new() };
            }
        }
    }
}

/// Is any text highlighted? After a plain click egui has a selection of no
/// length, and gives the whole label as its text. Only its Debug form tells.
fn highlighted(ctx: &egui::Context) -> bool {
    let state = ctx.plugin::<LabelSelectionState>();
    let state = state.lock();
    if !state.has_selection() {
        return false;
    }
    let s = format!("{:?}", *state);
    let ends = s.split_once("primary: ").and_then(|s| s.1.split_once(", secondary: "));
    ends.is_none_or(|(a, rest)| !rest.starts_with(a))
}

/// An open menu: where, and what was selected.
#[derive(Clone)]
struct Open {
    at: Pos2,
    selected: String,
}

/// Opens and draws the menu of the conversation in `rect`. Gives the text to
/// ask the AI about.
pub(crate) fn show(ui: &mut Ui, rect: Rect, p: &mut AiPanel, app: &mut BtfApp, lang: &str, any: bool) -> Option<String> {
    let ctx = ui.ctx().clone();
    let watch = ctx.plugin_or_default::<Watch>();
    let clicked = {
        let mut w = watch.lock();
        w.log = any.then_some((rect, ui.layer_id()));
        w.clicked.take().map(|at| (at, w.selected.clone()))
    };
    let id = egui::Id::unique("ai_log_menu");
    if let Some((at, text)) = clicked {
        let selected = if highlighted(&ctx) { text } else { String::new() };
        ctx.data_mut(|d| d.insert_temp(id, Open { at, selected }));
        egui::Popup::open_id(&ctx, id);
    }
    if !egui::Popup::is_id_open(&ctx, id) {
        return None;
    }
    let Open { at, selected } = ctx.data(|d| d.get_temp(id))?;
    let ask = ask_ai_selection_menu_label(&selected);
    let (busy, tk, base) = (p.busy(), app.tokens(), app.ui_font_px());
    let mut question = None;
    let menu = egui::Popup::new(id, ctx.clone(), at, ui.layer_id()).kind(egui::PopupKind::Menu).open_memory(None).gap(0.0);
    popup(menu, &tk, |ui| {
        let m = Menu::plain(ui, &tk, base, &[&ask, "Save As Markdown…"]);
        let mut done = false;
        let mut pick = |ui: &mut Ui, text: &str, on: bool| {
            let c = m.text(ui, text, on).clicked();
            done |= c;
            c
        };
        if pick(ui, &ask, ask_ai_selection_can_ask(&selected) && !busy && ai_enabled()) {
            question = Some(selected.clone());
        }
        m.sep(ui);
        if pick(ui, "Copy", !selected.is_empty()) {
            ui.ctx().copy_text(selected.clone());
        }
        if pick(ui, "Copy conversation", true) {
            let s = p.session(&app.rc);
            ui.ctx().copy_text(transcript(&s.entries, "md", lang, false));
            s.set_status("Copied to clipboard.", false);
        }
        m.sep(ui);
        for (text, kind) in [("Save As Markdown…", "md"), ("Save As Text…", "txt"), ("Save As HTML…", "html")] {
            if pick(ui, text, true) {
                save(p, app, lang, kind);
            }
        }
        m.sep(ui);
        if pick(ui, "Language…", true) {
            p.lang_dialog = Some(lang.to_string());
        }
        if pick(ui, "Clear", true) {
            p.clear_chat();
        }
        if done {
            ui.close();
        }
    });
    question
}

/// The conversation as Markdown, text or a page; `report`: without what the
/// tools did, as files have it.
fn transcript(entries: &[Entry], kind: &str, lang: &str, report: bool) -> String {
    let mut all: Vec<_> = entries.iter().map(entry_value).collect();
    if report {
        all = report::filter_entries_for_ai_report(&all);
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    match kind {
        "html" => format_ai_conversation_html(&all, lang, crate::fonts::family_names().0, &now),
        "txt" => format_ai_conversation_text(&all, lang, &now),
        _ => format_ai_conversation_markdown(&all, lang, &now),
    }
}

/// `save_conversation_as(kind)`.
fn save(p: &mut AiPanel, app: &mut BtfApp, lang: &str, kind: &str) {
    let name = format!("ai-conversation-{}.{kind}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let mut types = [("Markdown", &["md"][..]), ("Text files", &["txt"]), ("HTML", &["html"])];
    let first = types.iter().position(|t| t.1[0] == kind).unwrap_or(0);
    types[..=first].rotate_right(1);
    let Some(path) = ask_path(p, &name, &types, kind) else { return };
    let kind = kind_of(&path).unwrap_or(kind);
    let s = p.session(&app.rc);
    match report::write_export_file(&path, &transcript(&s.entries, kind, lang, true)) {
        Ok(()) => {
            let file = std::path::Path::new(&path).file_name().unwrap_or_default().to_string_lossy();
            s.set_status(&format!("Saved conversation to {file}"), false);
        }
        Err(e) => app.show_info("Save failed", format!("Could not write file:\n{e}")),
    }
}

/// What the ending of a file's name says.
fn kind_of(path: &str) -> Option<&'static str> {
    match path.to_lowercase().rsplit_once('.')?.1 {
        "html" | "htm" => Some("html"),
        "txt" => Some("txt"),
        "md" => Some("md"),
        _ => None,
    }
}

/// The file to write, with the ending of `kind` when it has none we know.
fn ask_path(p: &AiPanel, name: &str, types: &[(&str, &[&str])], kind: &str) -> Option<String> {
    let full = |path: String| if kind_of(&path).is_some() { path } else { format!("{path}.{kind}") };
    #[cfg(test)]
    if let Some(answer) = &p.save_chat {
        return answer(name).map(full);
    }
    let _ = p;
    let picked = crate::export_host::ask_save_full("Save AI Conversation", name, types, |p| full(p.to_string_lossy().into_owned()).into());
    picked.map(|p| p.to_string_lossy().into_owned())
}
