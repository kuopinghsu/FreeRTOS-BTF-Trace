//! Investigation Notebook (`_InvestigationNotebookDialog`): the 4-step guided
//! flow **Question → Evidence → Verify → Conclusion** over a working
//! investigation dict plus an undo/redo history (model:
//! `btf_core::notebook`, AI proposal envelope: `btf_core::notebook::ai`).
//!
//! Layout mirrors the Qt dialog:
//!   header        : caption + title + status pill · [⋯ More][✕]
//!   step nav      : Question / Evidence / Verify / Conclusion tabs
//!   context strip : trace · Scope · Filters · Context details
//!   working area  : current step's content | AI assistance side card (300 px)
//!   footer        : save-state note · Undo scope restore · Undo/Redo · Back/Next
//!
//! Every edit goes through [`NotebookDialog::commit`] (`_commit`): reload,
//! push one history state, emit [`NbEvent::Changed`] (`on_change`).
use crate::theme::{control_h, Tokens, R_LG, R_MD, R_SM};
use btf_core::notebook::{self as nb, ai as nbai};
use btf_core::BtfTrace;
use crate::compare_dialog::{elide_f, qt_fm, qt_layout_f, qt_line_h, qt_text, qt_text_dy};
use egui::{Align, Color32, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Left and right of the content.
const SIDE: f32 = 18.0;
/// Menu width beyond its widest item.
const MENU_EXTRA_W: f32 = 44.0;
/// Combo box width beyond its widest item.
const COMBO_EXTRA_W: f32 = 42.0;
/// Combo popup row height.
const COMBO_ITEM_H: f32 = 28.0;
const RADIO_CX: f32 = 9.0;
const RADIO_TEXT_X: f32 = 25.0;
pub(crate) const TITLE_H: f32 = crate::win::TITLE_H;

pub const STEPS: [&str; 4] = ["question", "evidence", "verify", "conclusion"];

fn step_label(s: &str) -> &'static str {
    match s {
        "question" => "Question",
        "evidence" => "Evidence",
        "verify" => "Verify",
        _ => "Conclusion",
    }
}

/// Per-frame inputs from the main window (ctor args + `set_context`).
pub struct NbInput<'a> {
    pub findings: &'a [Value],
    pub cursor_range: Option<(i64, i64)>,
    pub trace: Option<&'a BtfTrace>,
    pub trace_name: &'a str,
    /// `format_ns` (`_format_time(ns, time_scale, decimals)`).
    pub fmt: &'a dyn Fn(i64) -> String,
    pub ai_enabled: bool,
    pub has_second_trace: bool,
    /// `request_status()` of the AI panel.
    pub ai_busy: bool,
    pub ai_status: String,
    /// Settings → UI font size in px (the dialog font's pixel size).
    pub font_px: f32,
    /// Settings → UI font size in pt (`_ui_px` scale).
    pub ui_pt: f32,
    pub tk: &'a Tokens,
}

/// Callbacks of the Qt dialog, returned to the main window.
pub enum NbEvent {
    /// `on_change(new_inv)`.
    Changed(Value),
    /// `on_status(msg)`.
    Status(String),
    /// `on_ref_jump(lo, hi)` — the dialog has closed itself first.
    RefJump(i64, i64),
    /// `on_open_stats(metric)` — the dialog has closed itself first.
    OpenStats(String),
    /// `on_evidence_package(question)`.
    EvidencePackage(String),
    /// `on_collaborate(action_id, context, source_step)`.
    Collaborate { action: String, context: Value, step: String },
    /// `on_restore_scope(lo, hi)`.
    RestoreScope(i64, i64),
    /// `on_undo_restore_scope()`.
    UndoRestoreScope,
    /// `_ask_ai_about(prompt)` — the dialog has closed itself first.
    AskAi(String),
    /// `_cancel_ai_request`.
    CancelAi,
}

/// Qt message boxes / input dialogs, drawn as egui modals.
enum Modal {
    None,
    ConfirmDelete(String),
    ConfirmNew,
    ConfirmClose,
    RestoreScope(Value),
    NewCheck { explanation: String, text: String },
    EvidencePack(String),
    LinkEvidence { explanation: String, picked: Vec<String>, contradicts: bool },
    ContextDetails(String),
    History,
    Warning(String, String),
}

#[derive(Clone)]
struct EvDraft {
    kind: String,
    title: String,
    note: String,
    use_range: bool,
    finding_rule_id: String,
}

impl Default for EvDraft {
    fn default() -> Self {
        EvDraft {
            kind: nb::EVIDENCE_BOOKMARK_TYPES[1].to_string(),
            title: String::new(),
            note: String::new(),
            use_range: false,
            finding_rule_id: String::new(),
        }
    }
}

pub struct NotebookDialog {
    pub open: bool,
    /// `Doc::id` of the trace the investigation belongs to (Python's
    /// `owner_tab`).
    pub owner: u64,
    inv: Value,
    history: Value,
    step: &'static str,
    selected_ev: Vec<String>,
    expanded_ev: HashSet<String>,
    question_editing: bool,
    selected_finding: String,
    last_ai_reply: Option<(String, String)>,
    proposal: Option<Value>,
    prop_selected: BTreeSet<i64>,
    prop_confirmed: BTreeSet<i64>,
    ev_form_open: bool,
    ev_draft: EvDraft,
    undo_scope_visible: bool,
    modal: Modal,
    /// Text buffers of the focus-out-committed editors, keyed by editor id.
    bufs: HashMap<String, String>,
    /// Key of the editor that has the keyboard.
    editing: Option<String>,
    question_buf: String,
    events: Vec<NbEvent>,
    reposition: bool,
    win_rect: Option<egui::Rect>,
    /// Title-bar height correction measured on the first frame.
    title_fix: f32,
    title_checked: bool,
    /// The side scroll area's viewport size last frame.
    side_vp: Option<Vec2>,
    /// `BTF_VIEWER_TEST_NOTEBOOK_SIZE`.
    pub test_size: Option<Vec2>,
    /// `BTF_VIEWER_TEST_NOTEBOOK_MENU=more|add`: pop that menu up once.
    pub test_menu: Option<String>,
}

impl NotebookDialog {
    /// `_InvestigationNotebookDialog(investigation=…, history=…)`.
    pub fn new(owner: u64, investigation: &Value, history: Option<&Value>) -> Self {
        let inv = nb::load_investigation(investigation);
        let history = match history {
            Some(h) => h.clone(),
            None => nb::push_notebook_state(None, &inv, 100),
        };
        let mut d = NotebookDialog {
            open: true,
            owner,
            question_buf: get_s(&inv, "title"),
            inv,
            history,
            step: "question",
            selected_ev: vec![],
            expanded_ev: HashSet::new(),
            question_editing: false,
            selected_finding: String::new(),
            last_ai_reply: None,
            proposal: None,
            prop_selected: BTreeSet::new(),
            prop_confirmed: BTreeSet::new(),
            ev_form_open: false,
            ev_draft: EvDraft::default(),
            undo_scope_visible: false,
            modal: Modal::None,
            bufs: HashMap::new(),
            editing: None,
            events: vec![],
            reposition: true,
            win_rect: None,
            title_fix: 0.0,
            title_checked: false,
            side_vp: None,
            test_size: None,
            test_menu: None,
        };
        d.question_editing = !d.has_content();
        d
    }

    pub fn investigation(&self) -> &Value {
        &self.inv
    }

    pub fn history(&self) -> &Value {
        &self.history
    }

    /// Lets go of the text field being typed in: the next `show` returns its
    /// text.
    pub fn end_edit(&self, ctx: &egui::Context) {
        if let Some(id) = ctx.memory(|m| m.focused()) {
            if self.bufs.keys().any(|k| egui::Id::unique(("nb_edit", k.as_str())) == id) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    /// Something else changed the investigation (Analysis Findings).
    pub fn set_investigation(&mut self, inv: &Value, history: Value) {
        self.inv = nb::load_investigation(inv);
        self.history = history;
        self.forget_lost_evidence();
    }

    /// Evidence that is gone is not selected any more.
    fn forget_lost_evidence(&mut self) {
        let known: HashSet<String> = arr(&self.inv, "bookmarks").iter().map(|b| py_str(b.get("id"))).collect();
        self.selected_ev.retain(|id| known.contains(id));
        self.expanded_ev.retain(|id| known.contains(id));
    }

    /// `_save_texts`: saves what is being typed. A field that is gone in the
    /// next frame never tells that it lost the focus.
    fn save_texts(&mut self) {
        let Some(key) = self.editing.take() else { return };
        if let Some(text) = self.bufs.get(&key).cloned() {
            self.save_text(&key, &text);
        }
    }

    /// Saves the text of the field `key` if it was changed.
    fn save_text(&mut self, key: &str, text: &str) {
        if key == "conclusion" {
            let text = text.trim();
            if text != get_s(&self.inv, "conclusion") {
                self.commit(nb::set_conclusion(&self.inv, text));
            }
            return;
        }
        let Some((kind, bid)) = key.split_once(':') else { return };
        let Some(b) = arr(&self.inv, "bookmarks").iter().find(|b| py_str(b.get("id")) == bid) else { return };
        if kind == "hyp_title" {
            // An empty title is not taken.
            if !text.trim().is_empty() && text.trim() != py_str(b.get("title")) {
                self.commit(nb::update_bookmark(&self.inv, bid, &json!({"title": text})));
            }
        } else if text != py_str(b.get("note")) {
            self.commit(nb::update_evidence_explanation(&self.inv, bid, text, ""));
        }
    }

    /// Goes to another step; what is being typed is saved first.
    fn show_step(&mut self, step: &'static str) {
        self.save_texts();
        self.step = step;
    }

    /// `set_last_ai_reply(step, text)`.
    pub fn set_last_ai_reply(&mut self, step: &str, text: &str) {
        self.last_ai_reply = Some((step.to_string(), text.to_string()));
    }

    /// `set_ai_proposal(proposal)`: review it inline (ok ops pre-selected).
    pub fn set_ai_proposal(&mut self, proposal: Option<Value>, has_second_trace: bool) {
        self.proposal = proposal.filter(Value::is_object);
        self.prop_selected.clear();
        self.prop_confirmed.clear();
        if let Some(p) = &self.proposal {
            let v = nbai::validate_proposal(&self.inv, p, None, has_second_trace);
            for op in arr(&v, "operations") {
                if op.get("status").and_then(Value::as_str) == Some("ok") {
                    self.prop_selected.insert(op_index(op));
                }
            }
        }
    }

    /// Test hook: jump to a step (`_select_step`).
    pub fn select_step(&mut self, sid: &str) {
        if let Some(s) = STEPS.iter().find(|s| **s == sid) {
            self.step = s;
        }
    }

    /// Test hook: tick every evidence item (the "Select all evidence" action).
    pub fn test_select_all(&mut self, findings: &[Value]) {
        self.selected_ev = self.evidence_ids_with(findings);
    }

    /// Test hook: expand an evidence card's Details by index (0-based).
    pub fn test_expand(&mut self, index: usize, findings: &[Value]) {
        if let Some(id) = self.evidence_ids_with(findings).get(index) {
            self.expanded_ev.insert(id.clone());
        }
    }

    /// Evidence ids without a full `NbInput` (broken refs need only findings).
    fn evidence_ids_with(&self, findings: &[Value]) -> Vec<String> {
        let known: Vec<String> = findings
            .iter()
            .filter_map(|f| {
                let r = py_str(f.get("rule_id"));
                let r = if r.is_empty() { py_str(f.get("id")) } else { r };
                let r = r.trim().to_string();
                (!r.is_empty()).then_some(r)
            })
            .collect();
        let broken = nb::detect_broken_references(&self.inv, None, Some(&known), None, None);
        let secs = nb::investigation_sections(&self.inv, Some(&broken));
        secs.as_array()
            .into_iter()
            .flatten()
            .filter(|s| py_str(s.get("id")) == "evidence")
            .flat_map(|s| arr(s, "items").iter().map(|it| py_str(it.get("bookmark_id"))).collect::<Vec<_>>())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// Test hook: open the shared Add-evidence form (`_open_evidence_form`).
    pub fn open_evidence_form(&mut self, kind: &str) {
        self.ev_form_open = true;
        if kind == "measurement" {
            self.ev_draft.use_range = true;
        } else if kind == "finding" {
            self.ev_draft.kind = nb::EVIDENCE_BOOKMARK_TYPES[1].to_string();
        }
    }

    // ------------------------------------------------------------ helpers

    fn has_content(&self) -> bool {
        !arr(&self.inv, "bookmarks").is_empty()
            || !get_s(&self.inv, "title").trim().is_empty()
            || !get_s(&self.inv, "conclusion").trim().is_empty()
    }

    /// `_finding_options`: `(rule_id, finding, "severity · title")`, deduped.
    fn finding_options<'a>(&self, input: &NbInput<'a>) -> Vec<(String, &'a Value, String)> {
        let mut seen = HashSet::new();
        let mut out = vec![];
        for f in input.findings {
            let rid = {
                let r = py_str(f.get("rule_id"));
                let r = if r.is_empty() { py_str(f.get("id")) } else { r };
                r.trim().to_string()
            };
            if rid.is_empty() || !seen.insert(rid.clone()) {
                continue;
            }
            let sev = f.get("severity").map(|v| py_str(Some(v))).unwrap_or_else(|| "info".into());
            let title = f.get("title").map(|v| py_str(Some(v))).unwrap_or_else(|| rid.clone());
            out.push((rid, f, format!("{sev} · {title}")));
        }
        out
    }

    /// `_broken`.
    fn broken(&self, input: &NbInput) -> Value {
        let known: Vec<String> = self.finding_options(input).into_iter().map(|(r, _, _)| r).collect();
        nb::detect_broken_references(&self.inv, input.trace, Some(&known), None, None)
    }

    /// `_sections` keyed by section id.
    fn sections(&self, input: &NbInput) -> HashMap<String, Value> {
        let broken = self.broken(input);
        let secs = nb::investigation_sections(&self.inv, Some(&broken));
        secs.as_array()
            .map(|a| a.iter().map(|s| (py_str(s.get("id")), s.clone())).collect())
            .unwrap_or_default()
    }

    fn section_items(&self, input: &NbInput, id: &str) -> Vec<Value> {
        self.sections(input).get(id).map(|s| arr(s, "items").to_vec()).unwrap_or_default()
    }

    fn evidence_ids(&self, input: &NbInput) -> Vec<String> {
        self.section_items(input, "evidence")
            .iter()
            .map(|it| py_str(it.get("bookmark_id")))
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// `_commit(new_inv)`.
    fn commit(&mut self, new_inv: Value) {
        self.inv = nb::load_investigation(&new_inv);
        self.forget_lost_evidence();
        self.history = nb::push_notebook_state(Some(&self.history), &self.inv, 100);
        self.events.push(NbEvent::Changed(self.inv.clone()));
    }

    fn status(&mut self, msg: impl Into<String>) {
        self.events.push(NbEvent::Status(msg.into()));
    }

    /// `_bm_label(bid)`: "Type: title".
    fn bm_label(&self, bid: &str) -> String {
        for b in arr(&self.inv, "bookmarks") {
            if py_str(b.get("id")) == bid {
                let t = py_str(b.get("type"));
                return format!("{}: {}", bm_type_label(&t), py_str(b.get("title")));
            }
        }
        bid.to_string()
    }

    fn cursor_range_dict(input: &NbInput) -> Option<Value> {
        input.cursor_range.map(|(lo, hi)| json!({"start": lo, "end": hi}))
    }

    /// `_collaborate(action_id, selected_evidence_ids=…)`.
    fn collaborate(&mut self, input: &NbInput, action: &str, selected: &[String]) {
        let reason = nbai::nb_ai_action_reason(action, &self.inv, input.ai_enabled, input.has_second_trace);
        if !reason.is_empty() {
            self.status(reason);
            return;
        }
        let ctx = nbai::collaborate_context(&self.inv, action, Some(input.findings), Some(selected), None);
        self.events.push(NbEvent::Collaborate { action: action.to_string(), context: ctx, step: self.step.to_string() });
    }

    fn action_reason(&self, input: &NbInput, action: &str) -> String {
        nbai::nb_ai_action_reason(action, &self.inv, input.ai_enabled, input.has_second_trace)
    }

    /// `_ask_ai_about(prompt)`.
    fn ask_ai_about(&mut self, input: &NbInput, prompt: String) {
        if !input.ai_enabled {
            self.status(nbai::NB_AI_DISABLED_REASON);
            return;
        }
        self.open = false;
        self.events.push(NbEvent::AskAi(prompt));
        self.status("Asked the AI Assistant.");
    }

    fn clear_ai_proposal(&mut self) {
        self.proposal = None;
        self.prop_selected.clear();
        self.prop_confirmed.clear();
    }

    /// `_restore_snapshot(history)`.
    fn restore_snapshot(&mut self, history: Value) {
        self.clear_ai_proposal();
        self.history = history;
        let st = nb::notebook_history_state(Some(&self.history));
        if let Some(snap) = st.get("current").filter(|v| !v.is_null()) {
            self.inv = nb::load_investigation(snap);
            self.forget_lost_evidence();
            self.events.push(NbEvent::Changed(self.inv.clone()));
        }
        self.bufs.clear();
        self.editing = None;
        self.question_buf = get_s(&self.inv, "title");
    }

    // ------------------------------------------------------------ show

    /// Draw the dialog; returns the callbacks fired this frame.
    pub fn show(&mut self, ctx: &egui::Context, input: &NbInput) -> Vec<NbEvent> {
        if !self.open {
            return std::mem::take(&mut self.events);
        }
        let tk = input.tk;
        let base = input.font_px;
        let mut open = true;
        let client = self.test_size.unwrap_or(Vec2::new(1040.0, 800.0));
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 2.0);
        let id = egui::Id::unique("investigation_notebook_dialog");
        crate::win::activate(ctx, egui::Order::Middle, id, false);
        // The snapshot list is a menu: Esc closes that first.
        let esc = matches!(self.modal, Modal::None) && crate::win::esc(ctx, id);
        let mut win = crate::win::framed(ctx, id, "Investigation Notebook", tk.win_bg)
            .default_size(crate::win::fit(ctx, size))
            .min_size(crate::win::fit(ctx, Vec2::new(720.0, 480.0)));
        if self.reposition {
            let sz = crate::win::fit(ctx, size);
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Investigation Notebook", None, sz);
            self.title_checked |= o.resized || sz.y < size.y; // else its height is not the one to check
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let crect = crate::win::title(ui, "Investigation Notebook", &mut open);
            client_h = Some(crect.height());
            if std::env::var_os("BTF_VIEWER_TEST_NOTEBOOK").is_some() {
                eprintln!("NOTEBOOK_RECT {} {} {} {}", crect.left(), crect.top(), crect.width(), crect.height());
            }
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.header(ui, input, base, crect);
            self.step_nav(ui, input, base, crect);
            self.context_strip(ui, input, base, crect);
            // Working area (margins 16, 6, 16, 6; spacing 16) above the
            // footer (14 px around a row of buttons).
            let work = Rect::from_min_max(
                Pos2::new(crect.left() + SIDE, ui.cursor().top() + 12.0),
                Pos2::new(crect.right() - SIDE, (crect.bottom() - (control_h(base) + 28.0) - 12.0).max(ui.cursor().top() + 126.0)),
            );
            // As wide as its longest button, but never more than the page beside it.
            let side_w = if input.ai_enabled { (base * 14.0 + 118.0).round().clamp(300.0, (work.width() * 0.38).max(300.0)) } else { 0.0 };
            let main_r = Rect::from_min_max(work.min, Pos2::new(work.right() - if input.ai_enabled { side_w + 16.0 } else { 0.0 }, work.bottom()));
            let mut mu = ui.new_child(egui::UiBuilder::new().max_rect(main_r).layout(Layout::top_down(Align::Min)));
            mu.set_clip_rect(main_r);
            qt_scroll_style(&mut mu, tk);
            let out = egui::ScrollArea::vertical().id_salt(("nb_main", self.step)).auto_shrink([false, false]).show(&mut mu, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 0, right: 12, top: 0, bottom: 8 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 10.0);
                    match self.step {
                        "question" => self.question_step(ui, input, base),
                        "evidence" => self.evidence_step(ui, input, base),
                        "verify" => self.verify_step(ui, input, base),
                        _ => self.conclusion_step(ui, input, base),
                    }
                });
            });
            qt_scroll_bars(&mu, &out, tk);
            if input.ai_enabled {
                let side_r = Rect::from_min_max(Pos2::new(work.right() - side_w, work.top()), work.max);
                let mut su = ui.new_child(egui::UiBuilder::new().max_rect(side_r).layout(Layout::top_down(Align::Min)));
                su.set_clip_rect(side_r);
                qt_scroll_style(&mut su, tk);
                // `setWidgetResizable(True)`: the nb_side frame fills the
                // viewport, and grows past it (with a horizontal bar) when
                // a row cannot shrink.
                let vp = self.side_vp.unwrap_or(side_r.size());
                let min_w = self.side_min_width(&su, input, base);
                let content_w = vp.x.max(min_w);
                let sa = if min_w > vp.x + 0.5 { egui::ScrollArea::both() } else { egui::ScrollArea::vertical() };
                let out = sa.id_salt("nb_side").auto_shrink([false, false]).show(&mut su, |ui| {
                    egui::Frame::new().fill(tk.view_alt).stroke(Stroke::new(1.0, tk.sep)).corner_radius(R_LG).inner_margin(Margin::same(14)).show(ui, |ui| {
                        ui.set_width(content_w - 30.0);
                        ui.set_min_height(vp.y - 30.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
                        self.ai_side(ui, input, base);
                    });
                });
                qt_scroll_bars(&su, &out, tk);
                if self.side_vp != Some(out.inner_rect.size()) {
                    self.side_vp = Some(out.inner_rect.size());
                    ui.ctx().request_repaint();
                }
            }
            let foot_r = Rect::from_min_max(Pos2::new(crect.left() + SIDE, crect.bottom() - 14.0 - control_h(base)), Pos2::new(crect.right() - SIDE, crect.bottom() - 14.0));
            ui.painter().hline(crect.x_range(), crect.bottom() - (control_h(base) + 28.0) + 0.5, Stroke::new(1.0, tk.sep));
            let mut fu = ui.new_child(egui::UiBuilder::new().max_rect(foot_r).layout(Layout::top_down(Align::Min)));
            self.footer(&mut fu, input, base, foot_r);
            // Claim exactly the client rect.
            let rest = Rect::from_min_max(Pos2::new(crect.left(), ui.cursor().top()), crect.max);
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
        self.modals(ctx, input, base);
        if !open || esc {
            self.save_texts();
            self.open = false;
        }
        std::mem::take(&mut self.events)
    }

    #[cfg(test)]
    pub fn go(&mut self, step: &'static str) {
        self.step = step;
    }

    // ------------------------------------------------------------ header

    /// The question, how far the investigation is, and the menu with the rest.
    fn header(&mut self, ui: &mut Ui, input: &NbInput, base: f32, crect: Rect) {
        let tk = input.tk;
        let broken = self.broken(input);
        let hdr = nb::investigation_header(&self.inv, Some(&broken));
        let (l, r) = (crect.left() + SIDE, crect.right() - SIDE);
        let big = (base * 1.25).round();
        let title = get_s(&self.inv, "title");
        let title = if title.is_empty() { "Untitled investigation".to_string() } else { title };
        let pill_txt = py_str(hdr.get("status_label"));
        let pill_w = chip_w(ui, base, &pill_txt) + 12.0;
        let more_l = r - control_h(base);
        let pill_l = more_l - 8.0 - pill_w;
        let tg = wrap_galley(ui, &title, bld(big), tk.fg, (pill_l - 14.0 - l).max(10.0), 0.0);
        let th = tg.size().y.round().max(label_h(ui, big));
        let row_h = th.max(control_h(base));
        let (hr, _) = ui.allocate_exact_size(Vec2::new(crect.width(), 14.0 + row_h + 8.0), Sense::hover());
        let row = Rect::from_min_size(Pos2::new(l, hr.top() + 14.0), Vec2::new(r - l, row_h));
        paint_wrapped(ui, Pos2::new(l, row.top() + ((row_h - th) / 2.0).floor()), tg, big, tk.fg);
        let at = |x: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(x, row.top() + ((control_h(base) - h) / 2.0).floor()), Vec2::new(w, h));
        let pill = at(pill_l, pill_w, pill_h(base) + 2.0);
        ui.painter().rect(pill, pill.height() / 2.0, tk.view_alt, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
        ui.painter().circle_filled(Pos2::new(pill.left() + 13.0, pill.center().y), 3.5, tk.accent_ui);
        text_at(ui, pill.with_min_x(pill.left() + 22.0), &pill_txt, reg(base), tk.fg);
        let more_r = at(more_l, control_h(base), control_h(base));
        let more = qtool_at(ui, tk, base, more_r, "", true, false, ui.scope_id().with("nb_more")).on_hover_text("More");
        crate::win::mark(ui.ctx(), "nb/more", more_r);
        for d in [-5.0, 0.0, 5.0] {
            ui.painter().circle_filled(more_r.center() + Vec2::new(d, 0.0), 1.6, tk.fg);
        }
        if self.test_menu.as_deref() == Some("more") && self.title_checked {
            self.test_menu = None;
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&more));
        }
        self.more_menu(&more, input, base);
    }

    /// The menu of the three dots.
    fn more_menu(&mut self, resp: &egui::Response, input: &NbInput, base: f32) {
        let tk = input.tk;
        let has_findings = !self.finding_options(input).is_empty();
        let hs = nb::notebook_history_state(Some(&self.history));
        let count = hs.get("count").and_then(Value::as_i64).unwrap_or(0);
        let labels = [
            "Add from Findings",
            "History…",
            "Import investigation…",
            "Export JSON",
            "Evidence package…",
            "New investigation…",
            "Close investigation",
        ];
        let w = qmenu_width(resp.ctx.clone(), base, &labels);
        qmenu(resp, tk, |ui| {
            let tip = if has_findings { "Seed observations from the current Analysis findings" } else { "No Analysis findings to seed from" };
            if qmenu_item(ui, tk, base, labels[0], has_findings, w).on_hover_text(tip).clicked() {
                self.add_from_findings_bulk(input);
                ui.close();
            }
            if qmenu_item(ui, tk, base, labels[1], count >= 2, w).clicked() {
                self.modal = Modal::History;
                ui.close();
            }
            if qmenu_item(ui, tk, base, labels[2], true, w).clicked() {
                ui.close();
                self.import_json();
            }
            if qmenu_item(ui, tk, base, labels[3], true, w).clicked() {
                ui.close();
                self.export_json(input);
            }
            if qmenu_item(ui, tk, base, labels[4], true, w).clicked() {
                self.modal = Modal::EvidencePack(get_s(&self.inv, "title"));
                ui.close();
            }
            qmenu_sep(ui, tk, w);
            if qmenu_item(ui, tk, base, labels[5], true, w).clicked() {
                ui.close();
                if self.has_content() {
                    self.modal = Modal::ConfirmNew;
                } else {
                    self.start_new_investigation();
                }
            }
            if qmenu_item(ui, tk, base, labels[6], true, w).clicked() {
                self.modal = Modal::ConfirmClose;
                ui.close();
            }
        });
    }

    // ------------------------------------------------------------ step nav

    fn step_done(&self, input: &NbInput, sid: &str) -> bool {
        match sid {
            "question" => !get_s(&self.inv, "title").trim().is_empty(),
            "evidence" => !self.section_items(input, "evidence").is_empty(),
            "verify" => !self.section_items(input, "hypotheses").is_empty(),
            _ => !get_s(&self.inv, "conclusion").trim().is_empty(),
        }
    }

    /// The four steps: a number, or a tick when there is something in it.
    fn step_nav(&mut self, ui: &mut Ui, input: &NbInput, base: f32, crect: Rect) {
        const H: f32 = 34.0;
        let tk = input.tk;
        let (row, _) = ui.allocate_exact_size(Vec2::new(crect.width(), H), Sense::hover());
        let mut x = row.left() + SIDE - 4.0;
        for (i, sid) in STEPS.iter().enumerate() {
            let active = *sid == self.step;
            let done = self.step_done(input, sid);
            let label = step_label(sid);
            let lf = if active { semi(base) } else { reg(base) };
            let lw = adv(ui, label, &semi(base)).ceil();
            let tab = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(7.0 + 20.0 + 8.0 + lw + 14.0, H));
            let resp = ui.interact(tab, ui.scope_id().with(("nb_step", *sid)), Sense::click());
            let p = ui.painter();
            if active || resp.hovered() {
                p.rect_filled(tab, H / 2.0, if active { tk.selected } else { tk.hover });
            }
            let c = Pos2::new(tab.left() + 17.0, tab.center().y);
            let num = |ink: Color32| {
                let r = Rect::from_center_size(c, Vec2::splat(20.0));
                qt_text(ui, p, c.x, r, Align::Center, &(i + 1).to_string(), semi((base * 0.92).round()), ink);
            };
            if done && !active {
                p.circle_filled(c, 10.0, tk.wash(tk.accent_ui));
                let tick = [Vec2::new(-4.0, 0.2), Vec2::new(-1.2, 3.0), Vec2::new(4.2, -3.0)].map(|v| c + v);
                p.add(egui::Shape::line(tick.to_vec(), Stroke::new(1.8, tk.accent_ui)));
            } else if active {
                p.circle_filled(c, 10.0, tk.accent);
                num(tk.on_accent);
            } else {
                p.circle_stroke(c, 9.4, Stroke::new(1.2, tk.control_border));
                num(tk.fg_dim);
            }
            let ink = if active { tk.on_selected } else if done { tk.fg } else { tk.fg_dim };
            text_at(ui, tab.with_min_x(tab.left() + 35.0), label, lf, ink);
            if resp.clicked() && !active {
                self.show_step(sid);
            }
            x = tab.right() + 6.0;
        }
    }

    // ------------------------------------------------------------ context strip

    /// What the investigation is about: the trace, the range, the filters.
    fn context_strip(&mut self, ui: &mut Ui, input: &NbInput, base: f32, crect: Rect) {
        let tk = input.tk;
        let broken = self.broken(input);
        let hdr = nb::investigation_header(&self.inv, Some(&broken));
        let (row, _) = ui.allocate_exact_size(Vec2::new(crect.width(), 8.0 + control_h(base) + 10.0), Sense::hover());
        ui.painter().hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, tk.sep));
        let top = row.top() + 8.0;
        let small = (base * 0.92).round();
        let line = Rect::from_min_size(Pos2::new(row.left() + SIDE, top), Vec2::new(row.width() - 2.0 * SIDE, control_h(base)));
        let bw = btn_w(ui, base, "Context details");
        let mut x = line.left();
        let said = [("Trace", py_str(hdr.get("trace"))), ("Scope", py_str(hdr.get("scope"))), ("Filters", "None".to_string())].map(|(k, v)| (k, if v.is_empty() { "—".to_string() } else { v }));
        // The name of the trace, which can be long, takes what the others leave.
        let need: f32 = said.iter().map(|(k, v)| adv(ui, k, &reg(small)) + adv(ui, v, &reg(small)) + 26.0).sum();
        let over = (need - (line.width() - bw)).max(0.0);
        for (i, (k, v)) in said.iter().enumerate() {
            let k = text_at(ui, line.with_min_x(x), k, reg(small), tk.fg_dim);
            let full = adv(ui, v, &reg(small)).ceil();
            let room = if i == 0 { full - over } else { line.right() - bw - 10.0 - k.right() - 6.0 };
            let shown = elide_f(ui, v, reg(small), room.clamp(3.0 * small, full.max(3.0 * small)));
            let r = text_at(ui, line.with_min_x(k.right() + 6.0), &shown, reg(small), tk.fg);
            if shown != *v {
                ui.interact(r, ui.scope_id().with(("nb_context", i)), Sense::hover()).on_hover_text(v);
            }
            x = r.right() + 20.0;
        }
        let br = Rect::from_min_size(Pos2::new(line.right() - bw, top), Vec2::new(bw, control_h(base)));
        if qbtn_at(ui, tk, base, br, "Context details", true, ui.scope_id().with("nb_ctx_details"))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            let c = nbai::collaborate_context(&self.inv, "review_investigation", Some(input.findings), None, None);
            self.modal = Modal::ContextDetails(nbai::collaborate_digest(&c));
        }
    }

    // ------------------------------------------------------------ footer

    fn footer(&mut self, ui: &mut Ui, input: &NbInput, base: f32, row: Rect) {
        let tk = input.tk;
        let hs = nb::notebook_history_state(Some(&self.history));
        let can_undo = hs.get("can_undo").and_then(Value::as_bool).unwrap_or(false);
        let can_redo = hs.get("can_redo").and_then(Value::as_bool).unwrap_or(false);
        let i = STEPS.iter().position(|s| *s == self.step).unwrap_or(0);
        let btns = [
            ("Undo", can_undo, Some("Undo (notebook)")),
            ("Redo", can_redo, Some("Redo (notebook)")),
            ("Back", i > 0, None),
            ("Next", i < STEPS.len() - 1, None),
        ];
        let total: f32 = btns.iter().map(|(s, _, _)| btn_w(ui, base, s).max(72.0)).sum::<f32>() + 8.0 * (btns.len() - 1) as f32;
        // Where the row is narrow the note goes first, then a part of the name.
        let mut room = row.width() - total - 16.0;
        let long = "Undo scope restore";
        let scope = if btn_w(ui, base, long) <= room { long } else { "Undo scope" };
        let scope_w = if self.undo_scope_visible { btn_w(ui, base, scope) } else { 0.0 };
        room -= scope_w;
        let mut left = row.left();
        let note = "Changes kept in this session";
        let nw = adv(ui, note, &reg(base)).ceil() + 8.0;
        if nw <= room {
            text_at(ui, Rect::from_min_size(row.min, Vec2::new(nw, control_h(base))), note, reg(base), tk.fg_dim);
            left += nw;
        }
        if self.undo_scope_visible {
            let r = Rect::from_min_size(Pos2::new(left, row.top()), Vec2::new(scope_w, control_h(base)));
            if qbtn_at(ui, tk, base, r, scope, true, ui.scope_id().with("nb_undo_scope")).on_hover_text(long).clicked() {
                self.events.push(NbEvent::UndoRestoreScope);
                self.undo_scope_visible = false;
                self.status("Scope restore undone.");
            }
        }
        let mut x = row.right() - total;
        for (k, (s, en, tip)) in btns.iter().enumerate() {
            let w = btn_w(ui, base, s).max(72.0);
            let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(w, control_h(base)));
            let id = ui.scope_id().with(("nb_footer", k));
            let mut resp = if k == 3 { qprimary_at(ui, tk, base, r, s, *en, id) } else { qbtn_at(ui, tk, base, r, s, *en, id) };
            if let Some(t) = tip {
                resp = resp.on_hover_text(*t);
            }
            if resp.clicked() {
                self.save_texts();
                match k {
                    0 => {
                        let h = nb::notebook_undo(Some(&self.history));
                        self.restore_snapshot(h);
                    }
                    1 => {
                        let h = nb::notebook_redo(Some(&self.history));
                        self.restore_snapshot(h);
                    }
                    2 => self.step = STEPS[i - 1],
                    _ => self.step = STEPS[i + 1],
                }
            }
            x += w + 8.0;
        }
    }

    // ------------------------------------------------------------ Question

    fn question_step(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        qh2(ui, tk, base, "What do you want to understand?");
        if self.has_content() && !self.question_editing {
            // Card VBox / button row without explicit spacing: the macOS
            // style's Label→PushButton and PushButton–PushButton gaps (14).
            let mut edit = None;
            card(ui, tk, CardKind::Plain, |ui| {
                qwrap(ui, &get_s(&self.inv, "title"), bld(base), tk.fg);
                ui.add_space(14.0);
                edit = qbtn_row(ui, tk, base, &[("Edit question", true), ("Continue investigation", true)], 8.0);
            });
            match edit {
                Some(0) => {
                    self.question_editing = true;
                    self.question_buf = get_s(&self.inv, "title");
                }
                Some(_) => self.step = "evidence",
                None => {}
            }
            return;
        }
        qhint(ui, tk, base, "Start with a question about this trace.");
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.0), Sense::hover());
        let id = ui.scope_id().with("nb_question_edit");
        plain_text_edit_at(ui, tk, r, &mut self.question_buf, id, "What do you want to understand about this trace?", base);
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "RECORDED SCOPE");
            ui.add_space(8.0);
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), label_h(ui, base)), Sense::hover());
            let name = if input.trace_name.is_empty() { "—" } else { input.trace_name };
            let nw = adv(ui, name, &reg(base)).ceil();
            text_at(ui, row, name, reg(base), tk.fg);
            let scope = py_str(nb::investigation_header(&self.inv, None).get("scope"));
            let rr = Rect::from_min_max(Pos2::new(row.left() + nw + 8.0, row.top()), row.max);
            text_at(ui, rr, &format!("Range: {scope}"), reg(base), tk.fg);
        });
        let top = nb::top_findings_for_start(Some(input.findings), 3);
        if !top.is_empty() {
            card(ui, tk, CardKind::Plain, |ui| {
                qcaption(ui, tk, base, "START FROM A FINDING");
                for f in &top {
                    ui.add_space(8.0);
                    let rid = {
                        let r = py_str(f.get("rule_id"));
                        if r.is_empty() { py_str(f.get("id")) } else { r }
                    };
                    let sev = f.get("severity").map(|v| py_str(Some(v))).unwrap_or_else(|| "info".into());
                    let title = f.get("title").map(|v| py_str(Some(v))).unwrap_or_else(|| rid.clone());
                    if qradio(ui, tk, base, &format!("{sev} · {title}"), rid == self.selected_finding).clicked() {
                        self.selected_finding = rid;
                    }
                }
            });
        }
        let label = if self.has_content() { "Save question" } else { "Start investigation" };
        let clicked = next_action_row(ui, tk, base, &json!({"id": "go", "label": label}));
        if clicked.is_some() {
            self.start_or_save_question(input);
        }
    }

    /// `_start_or_save_question`.
    fn start_or_save_question(&mut self, input: &NbInput) {
        let text = self.question_buf.trim().to_string();
        if text.is_empty() {
            return;
        }
        let was_empty = !self.has_content();
        let mut next = self.inv.clone();
        next["title"] = json!(text);
        let mut next = nb::load_investigation(&next);
        if was_empty {
            let rid = self.selected_finding.clone();
            if !rid.is_empty() {
                let opts = self.finding_options(input);
                if let Some((_, f, _)) = opts.iter().find(|(r, _, _)| *r == rid) {
                    let rng = Self::cursor_range_dict(input);
                    next = nb::scaffold_investigation_from_findings(&next, Some(&[(*f).clone()]), rng.as_ref(), 1, true);
                }
            }
            self.question_editing = false;
            self.commit(next);
            self.step = "evidence";
        } else {
            self.question_editing = false;
            self.commit(next);
        }
    }

    // ------------------------------------------------------------ Evidence

    fn evidence_step(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        qh2(ui, tk, base, "Review the evidence");
        let has_findings = !self.finding_options(input).is_empty();
        let s = "Add evidence";
        let tw = menu_btn_w(ui, base, s);
        let w = ui.available_width();
        let said = wrap_galley(ui, "Check what the trace shows before choosing an explanation.", reg(base), tk.fg_dim, (w - tw - 10.0).max(1.0), 0.0);
        let h = said.size().y.round();
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, h.max(control_h(base))), Sense::hover());
        paint_wrapped(ui, Pos2::new(row.left(), (row.center().y - h / 2.0).round()), said, base, tk.fg_dim);
        let br = Rect::from_min_size(Pos2::new(row.right() - tw, row.top()), Vec2::new(tw, control_h(base)));
        let add = menu_btn_at(ui, tk, base, br, s, true, ui.scope_id().with("nb_add_evidence"));
        if self.test_menu.as_deref() == Some("add") && self.title_checked {
            self.test_menu = None;
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&add));
        }
        let labels = ["From Findings", "Current measurement", "Note"];
        let w = qmenu_width(ui.ctx().clone(), base, &labels);
        let has_range = input.cursor_range.is_some();
        qmenu(&add, tk, |ui| {
            if qmenu_item(ui, tk, base, labels[0], has_findings, w).clicked() {
                self.open_evidence_form("finding");
                ui.close();
            }
            let tip = "Place at least two cursors to record a current measurement";
            let r = qmenu_item(ui, tk, base, labels[1], has_range, w);
            let r = if has_range { r } else { r.on_hover_text(tip) };
            if r.clicked() {
                self.open_evidence_form("measurement");
                ui.close();
            }
            if qmenu_item(ui, tk, base, labels[2], true, w).clicked() {
                self.open_evidence_form("note");
                ui.close();
            }
        });
        if self.ev_form_open {
            self.evidence_form(ui, input, base);
        }
        let items = self.section_items(input, "evidence");
        for (i, it) in items.iter().enumerate() {
            self.evidence_card(ui, input, base, it, i + 1);
        }
        let action = self.evidence_next_action(input);
        if let Some(id) = next_action_row(ui, tk, base, &action) {
            self.on_evidence_next_action(input, &id);
        }
    }

    fn evidence_card(&mut self, ui: &mut Ui, input: &NbInput, base: f32, item: &Value, index: usize) {
        let tk = input.tk;
        let bid = py_str(item.get("bookmark_id"));
        let kind = py_str(item.get("kind"));
        let stale = truthy(item.get("stale"));
        let ck = if stale {
            CardKind::Warn
        } else if kind == "measured" {
            CardKind::Measured
        } else {
            CardKind::Plain
        };
        let card_data = item.get("card").filter(|v| v.is_object()).cloned().unwrap_or(json!({}));
        let role = py_str(item.get("role"));
        let src = {
            let s = py_str(card_data.get("source"));
            if !s.is_empty() {
                s
            } else if role == "contradicting" {
                "Contradicting".into()
            } else if role == "supporting" {
                "Supporting".into()
            } else {
                "Observation".into()
            }
        };
        let nav = item.get("nav").filter(|v| v.is_object()).cloned().unwrap_or(json!({}));
        let expanded = self.expanded_ev.contains(&bid);
        card(ui, tk, ck, |ui| {
            // top: checkbox · 4 px · badge · title (wrapped) [· ⚠ stale];
            // spacing 10, row 23 px (the macOS check-box layout item).
            let w = ui.available_width();
            let badge_txt = format!("E{index}");
            let bw = badge_w(ui, base, &badge_txt);
            let title_x = 27.0 + bw + 10.0;
            let stale_w = if stale { chip_w(ui, base, "Stale") + 10.0 } else { 0.0 };
            let title = py_str(item.get("text"));
            let tg = wrap_galley(ui, &title, bld(base), tk.fg, w - title_x - stale_w, 0.0);
            let th = tg.size().y.round().max(16.0);
            let row_h = (th).max(23.0);
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
            let mid = |h: f32| row.top() + ((row_h - h) / 2.0).floor();
            let checked = self.selected_ev.contains(&bid);
            if qcheck_at(ui, tk, Pos2::new(row.left(), mid(18.0) + 0.0), checked, ui.scope_id().with(("ev_sel", &bid))).clicked() {
                if checked {
                    self.selected_ev.retain(|x| *x != bid);
                } else {
                    self.selected_ev.push(bid.clone());
                }
            }
            let bcol = match kind.as_str() {
                "measured" => tk.accent_ui,
                "estimate" => tk.sem_warn,
                _ => tk.fg_dim,
            };
            badge_at(ui, Rect::from_min_size(Pos2::new(row.left() + 27.0, mid(20.0)), Vec2::new(bw, 20.0)), &badge_txt, bcol, base);
            paint_wrapped(ui, Pos2::new(row.left() + title_x, mid(th) + ((th - tg.size().y.round()) / 2.0).floor()), tg, base, tk.fg);
            if stale {
                let sr = Rect::from_min_size(Pos2::new(row.right() - stale_w + 10.0, mid(16.0)), Vec2::new(stale_w - 10.0, 16.0));
                chip_at(ui, Rect::from_center_size(sr.center(), Vec2::new(sr.width(), pill_h(base))), "Stale", tk.sem_warn, base);
            }
            ui.add_space(6.0);
            let kind_label = nb::label(nb::EVIDENCE_KIND_LABELS, &kind).unwrap_or("User note");
            qwrap(ui, &format!("{kind_label} · {src}"), reg(base), tk.fg_dim);
            ui.add_space(6.0);
            // Always-visible explanation, committed on focus-out.
            let note = py_str(item.get("note"));
            let (er, _) = ui.allocate_exact_size(Vec2::new(w, 3.0 * label_h(ui, base) + 18.0), Sense::hover());
            if let Some(v) = self.focus_edit_at(ui, tk, &format!("ev_note:{bid}"), &note, er, true, "Explanation (your words)", base) {
                self.save_text(&format!("ev_note:{bid}"), &v);
            }
            ui.add_space(6.0);
            // actions: [View source] [Open Statistics] Ask AI · Details ▾ · stretch · 🗑
            // (flat push buttons; the row inherits the card's spacing 6).
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, control_h(base)), Sense::hover());
            let mut x = row.left();
            let mut place = |ui: &mut Ui, s: &str, en: bool, key: &str| -> bool {
                let bw = btn_w(ui, base, s);
                let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(bw, control_h(base)));
                x += bw + 6.0;
                qbtn_at(ui, tk, base, r, s, en, ui.scope_id().with((key, bid.as_str()))).clicked()
            };
            if (nav.get("jump").is_some_and(|v| !v.is_null()) || truthy(nav.get("range"))) && place(ui, "View source", true, "ev_src") {
                self.ev_jump(&nav);
            }
            let metric = py_str(nav.get("stats_metric"));
            if !metric.is_empty() && place(ui, "Open Statistics", true, "ev_stats") {
                self.open = false;
                self.events.push(NbEvent::OpenStats(metric.clone()));
            }
            if place(ui, "Ask AI about this", input.ai_enabled, "ev_ask") {
                let p = format!("About this evidence: {}\n{}", py_str(item.get("text")), py_str(item.get("note")));
                self.ask_ai_about(input, p);
            }
            if place(ui, if expanded { "Hide details" } else { "Details" }, true, "ev_details") && !self.expanded_ev.remove(&bid) {
                self.expanded_ev.insert(bid.clone());
            }
            let tw = control_h(base);
            let tr = Rect::from_min_size(Pos2::new(row.right() - tw, row.top()), Vec2::new(tw, control_h(base)));
            if trash_at(ui, tk, base, tr, ui.scope_id().with(("ev_rm", bid.as_str()))).on_hover_text(format!("Delete evidence E{index}")).clicked() {
                self.modal = Modal::ConfirmDelete(bid.clone());
            }
            if expanded {
                let hdr = nb::investigation_header(&self.inv, None);
                let author = {
                    let a = py_str(card_data.get("author"));
                    if a.is_empty() { "user".to_string() } else { a }
                };
                let author_label = match author.as_str() {
                    "ai" => "AI",
                    "btfviewer" => "BTFViewer",
                    _ => "User",
                };
                let mut rows: Vec<(&str, String)> = vec![("Trace", py_str(hdr.get("trace")))];
                let task = py_str(card_data.get("task"));
                let core = py_str(card_data.get("core"));
                if truthy(card_data.get("task")) {
                    rows.push(("Task / core", if truthy(card_data.get("core")) { format!("{task} · {core}") } else { task.clone() }));
                }
                rows.push(("Recorded scope", py_str(hdr.get("scope"))));
                if truthy(card_data.get("created_at")) {
                    rows.push(("Timestamp", py_str(card_data.get("created_at"))));
                }
                rows.push(("Source", src.clone()));
                rows.push(("Added", author_label.to_string()));
                let prov = card_data.get("ai_provenance");
                let by = ["provider", "model"].map(|k| py_str(prov.and_then(|p| p.get(k))));
                rows.push(("Proposed by", by.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")));
                for (k, v) in rows {
                    if v.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    qwrap(ui, &format!("{k}: {v}"), reg(base), tk.fg_dim);
                }
                let cur = Self::cursor_range_dict(input);
                if let Some(plan) = nb::evidence_scope_restore_plan(Some(&card_data), cur.as_ref(), Some(input.fmt)) {
                    ui.add_space(6.0);
                    if qbtn_full(ui, tk, base, "Restore evidence scope…", true).clicked() {
                        self.modal = Modal::RestoreScope(plan);
                    }
                }
            }
        });
    }

    /// `_ev_jump(nav)`.
    fn ev_jump(&mut self, nav: &Value) {
        self.open = false;
        if let Some(r) = nav.get("range").and_then(Value::as_array).filter(|a| a.len() == 2) {
            let lo = r[0].as_f64().unwrap_or(0.0) as i64;
            let hi = r[1].as_f64().unwrap_or(0.0) as i64;
            self.events.push(NbEvent::RefJump(lo, hi));
        } else if let Some(j) = nav.get("jump").and_then(Value::as_f64) {
            self.events.push(NbEvent::RefJump(j as i64, j as i64));
        }
    }

    /// `_build_evidence_form`: card VBox spacing 6 — [type ▾][title][Add]
    /// (row 31 px, the combo's height), note (46 px), the cursor-range check
    /// box, then "Link finding" [finding ▾].
    fn evidence_form(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        let opts = self.finding_options(input);
        let mut add = false;
        card(ui, tk, CardKind::Plain, |ui| {
            let w = ui.available_width();
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, control_h(base)), Sense::hover());
            let type_labels: Vec<String> = nb::EVIDENCE_BOOKMARK_TYPES.iter().map(|t| bm_type_label(t)).collect();
            let cw = combo_w(ui, base, &type_labels);
            let cr = Rect::from_min_size(row.min, Vec2::new(cw, control_h(base)));
            let sel = nb::EVIDENCE_BOOKMARK_TYPES.iter().position(|t| *t == self.ev_draft.kind).unwrap_or(0);
            if let Some(k) = qcombo_at(ui, tk, base, cr, &type_labels, sel, ui.scope_id().with("nb_ev_type")) {
                self.ev_draft.kind = nb::EVIDENCE_BOOKMARK_TYPES[k].to_string();
            }
            let aw = btn_w(ui, base, "Add");
            let ar = Rect::from_min_size(Pos2::new(row.right() - aw, row.top()), Vec2::new(aw, control_h(base)));
            let tr = Rect::from_min_max(
                Pos2::new(cr.right() + 6.0, row.top()),
                Pos2::new(ar.left() - 6.0, row.bottom()),
            );
            let r = line_edit_at(ui, tk, tr, &mut self.ev_draft.title, ui.scope_id().with("nb_ev_title"), "Evidence title", base);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
            let can_add = !self.ev_draft.title.trim().is_empty();
            if qbtn_at(ui, tk, base, ar, "Add", can_add, ui.scope_id().with("nb_ev_add")).clicked() {
                add = true;
            }
            ui.add_space(6.0);
            let (nr, _) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
            plain_text_edit_at(ui, tk, nr, &mut self.ev_draft.note, ui.scope_id().with("nb_ev_draft_note"), "Note (optional)", base);
            if let Some((lo, hi)) = input.cursor_range {
                ui.add_space(6.0);
                let txt = format!("Attach current cursor range ({} – {})", (input.fmt)(lo), (input.fmt)(hi));
                if qcheck_text(ui, tk, &txt, tk.fg, self.ev_draft.use_range, base).clicked() {
                    self.ev_draft.use_range = !self.ev_draft.use_range;
                }
            }
            if !opts.is_empty() {
                ui.add_space(6.0);
                let (row, _) = ui.allocate_exact_size(Vec2::new(w, control_h(base)), Sense::hover());
                let lw = adv(ui, "Link finding", &reg(base)).ceil();
                text_at(ui, Rect::from_min_size(row.min, Vec2::new(lw, control_h(base))), "Link finding", reg(base), tk.fg);
                let mut items = vec!["— none —".to_string()];
                items.extend(opts.iter().map(|(_, _, l)| l.clone()));
                let sel = opts.iter().position(|(r, _, _)| *r == self.ev_draft.finding_rule_id).map(|i| i + 1).unwrap_or(0);
                let fr = Rect::from_min_max(Pos2::new(row.left() + lw + 6.0, row.top()), row.max);
                if let Some(k) = qcombo_at(ui, tk, base, fr, &items, sel, ui.scope_id().with("nb_ev_finding")) {
                    self.ev_draft.finding_rule_id = if k == 0 { String::new() } else { opts[k - 1].0.clone() };
                }
            }
        });
        if add {
            self.add_evidence_draft(input);
        }
    }

    /// `_add_evidence_draft`.
    fn add_evidence_draft(&mut self, input: &NbInput) {
        let d = self.ev_draft.clone();
        let title = d.title.trim().to_string();
        if title.is_empty() {
            return;
        }
        let mut refs = vec![];
        if let (true, Some(cur)) = (d.use_range, Self::cursor_range_dict(input)) {
            refs.push(json!({"kind": "range", "range": cur}));
        }
        if !d.finding_rule_id.is_empty() {
            refs.push(json!({"kind": "finding", "rule_id": d.finding_rule_id}));
        }
        let n = nb::add_bookmark(&self.inv, &d.kind, &title, &d.note, Some(&Value::Array(refs)), "", None);
        self.commit(n);
        self.ev_draft = EvDraft::default();
        self.ev_form_open = false;
    }

    /// `_add_from_findings_bulk`.
    pub(crate) fn add_from_findings_bulk(&mut self, input: &NbInput) {
        let rng = Self::cursor_range_dict(input);
        let before = arr(&self.inv, "bookmarks").len();
        let next = nb::scaffold_investigation_from_findings(&self.inv, Some(input.findings), rng.as_ref(), 8, false);
        let added = arr(&next, "bookmarks").len() as i64 - before as i64;
        if added <= 0 {
            self.status("Nothing new to add — every finding is already in the notebook.");
            return;
        }
        self.commit(next);
        self.status(format!("Added {added} bookmark{} from findings", if added == 1 { "" } else { "s" }));
    }

    fn evidence_next_action(&self, input: &NbInput) -> Value {
        let n = self.section_items(input, "evidence").len();
        let sel = self.selected_ev.len();
        if n == 0 {
            json!({"id": "none", "label": "Add evidence to continue", "disabled": true})
        } else if sel == 0 {
            json!({"id": "select", "label": "Select all evidence"})
        } else {
            json!({"id": "check", "label": "Check evidence with AI"})
        }
    }

    fn on_evidence_next_action(&mut self, input: &NbInput, id: &str) {
        if id == "check" {
            let sel = self.selected_ev.clone();
            self.collaborate(input, "review_investigation", &sel);
        } else if id == "select" {
            self.selected_ev = self.evidence_ids(input);
        }
    }

    // ------------------------------------------------------------ Verify

    fn links_to(&self, bid: &str, relations: &[&str]) -> Vec<String> {
        let mut out = vec![];
        for l in arr(&self.inv, "links") {
            let rel = py_str(l.get("relation"));
            if !relations.contains(&rel.as_str()) {
                continue;
            }
            if py_str(l.get("to")) == bid {
                out.push(py_str(l.get("from")));
            } else if py_str(l.get("from")) == bid {
                out.push(py_str(l.get("to")));
            }
        }
        out
    }

    fn checks_for(&self, explanation: &str) -> Vec<Value> {
        let ids: HashSet<String> = self.links_to(explanation, &["verifies"]).into_iter().collect();
        arr(&self.inv, "bookmarks")
            .iter()
            .filter(|b| ids.contains(&py_str(b.get("id"))) && py_str(b.get("type")) == nb::BM_VERIFICATION)
            .cloned()
            .collect()
    }

    fn unassigned_checks(&self) -> Vec<Value> {
        let assigned: HashSet<String> = arr(&self.inv, "links")
            .iter()
            .filter(|l| py_str(l.get("relation")) == "verifies")
            .map(|l| py_str(l.get("from")))
            .collect();
        arr(&self.inv, "bookmarks")
            .iter()
            .filter(|b| py_str(b.get("type")) == nb::BM_VERIFICATION && !assigned.contains(&py_str(b.get("id"))))
            .cloned()
            .collect()
    }

    fn verify_step(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        qh2(ui, tk, base, "Test possible explanations");
        qhint(ui, tk, base, "Use evidence to support, contradict, or leave each explanation unresolved.");
        // top_row inherits the main layout's spacing (10).
        let ok = self.action_reason(input, "draft_hypotheses").is_empty();
        match qbtn_row(ui, tk, base, &[("Add explanation", true), ("Suggest explanations", ok)], 8.0) {
            Some(0) => {
                let n = nb::add_bookmark(
                    &self.inv,
                    nb::BM_HYPOTHESIS,
                    "Likely cause — edit this",
                    "What single explanation best fits the observations above? Link the observations that support it.",
                    None,
                    "",
                    None,
                );
                self.commit(n);
            }
            Some(_) => self.collaborate(input, "draft_hypotheses", &[]),
            None => {}
        }
        let items = self.section_items(input, "hypotheses");
        for it in &items {
            self.explanation_card(ui, input, base, it);
        }
        let unassigned = self.unassigned_checks();
        if !unassigned.is_empty() {
            card(ui, tk, CardKind::Plain, |ui| {
                qcaption(ui, tk, base, "OTHER CHECKS");
                for c in &unassigned {
                    ui.add_space(8.0);
                    qwrap(ui, &format!("Action: {}", py_str(c.get("title"))), reg(base), tk.fg);
                }
            });
        }
        let action = if items.is_empty() {
            json!({"id": "none", "label": "Add an explanation to continue", "disabled": true})
        } else {
            json!({"id": "conclude", "label": "Go to Conclusion"})
        };
        if let Some(id) = next_action_row(ui, tk, base, &action) {
            if id == "conclude" {
                self.show_step("conclusion");
            }
        }
    }

    /// `_build_explanation_card`: no explicit spacing, so the macOS style's
    /// pairwise gaps apply (line edit → text 10, text → label 10, label →
    /// label 8, label → push buttons 14, push button pairs 14).
    fn explanation_card(&mut self, ui: &mut Ui, input: &NbInput, base: f32, it: &Value) {
        let tk = input.tk;
        let bid = py_str(it.get("bookmark_id"));
        card(ui, tk, CardKind::Plain, |ui| {
            let w = ui.available_width();
            let status = {
                let s = py_str(it.get("status"));
                if s.is_empty() { "open".to_string() } else { s }
            }
            .to_uppercase();
            // [title line edit (stretch)] · status pill (stretched to 26)
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, control_h(base)), Sense::hover());
            let pw = chip_w(ui, base, &status);
            let er = Rect::from_min_max(row.min, Pos2::new(row.right() - pw - 10.0, row.bottom()));
            if let Some(v) = self.focus_edit_at(ui, tk, &format!("hyp_title:{bid}"), &py_str(it.get("text")), er, false, "", base) {
                self.save_text(&format!("hyp_title:{bid}"), &v);
            }
            chip_at(ui, Rect::from_min_max(Pos2::new(row.right() - pw, row.top()), row.max), &status, tk.fg_dim, base);
            ui.add_space(10.0);
            let (rr, _) = ui.allocate_exact_size(Vec2::new(w, 3.0 * label_h(ui, base) + 18.0), Sense::hover());
            if let Some(v) = self.focus_edit_at(ui, tk, &format!("hyp_reason:{bid}"), &py_str(it.get("note")), rr, true, "Reasoning", base) {
                self.save_text(&format!("hyp_reason:{bid}"), &v);
            }
            let supp = self.links_to(&bid, &["supports"]);
            let contra = self.links_to(&bid, &["contradicts"]);
            ui.add_space(10.0);
            qcaption(ui, tk, base, "SUPPORTING EVIDENCE");
            ui.add_space(8.0);
            self.ref_list(ui, tk, base, &supp);
            ui.add_space(8.0);
            qcaption(ui, tk, base, "CONTRADICTING EVIDENCE");
            ui.add_space(8.0);
            self.ref_list(ui, tk, base, &contra);
            let checks = self.checks_for(&bid);
            ui.add_space(8.0);
            qcaption(ui, tk, base, &format!("CHECKS TO COMPLETE ({})", checks.len()));
            for c in &checks {
                ui.add_space(8.0);
                qwrap(ui, &format!("Action: {}", py_str(c.get("title"))), reg(base), tk.fg);
            }
            ui.add_space(14.0);
            match qbtn_row(ui, tk, base, &[("Add a check", true), ("Link evidence", true)], 8.0) {
                Some(0) => self.modal = Modal::NewCheck { explanation: bid.clone(), text: String::new() },
                Some(_) => {
                    if self.section_items(input, "evidence").is_empty() {
                        self.status("Add evidence before linking it.");
                    } else {
                        self.modal = Modal::LinkEvidence { explanation: bid.clone(), picked: vec![], contradicts: false };
                    }
                }
                None => {}
            }
        });
    }

    /// `_evidence_ref_list`.
    fn ref_list(&self, ui: &mut Ui, tk: &Tokens, base: f32, ids: &[String]) {
        if ids.is_empty() {
            qwrap(ui, "None linked yet", reg(base), tk.fg_dim);
        } else {
            let s = ids.iter().map(|i| self.bm_label(i)).collect::<Vec<_>>().join(" · ");
            qwrap(ui, &s, reg(base), tk.fg);
        }
    }

    // ------------------------------------------------------------ Conclusion

    fn conclusion_step(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        qh2(ui, tk, base, "Summarize what the evidence supports");
        qhint(ui, tk, base, "Write a conclusion you can export, even if some checks are still open.");
        let (cr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 90.0), Sense::hover());
        if let Some(v) = self.focus_edit_at(
            ui,
            tk,
            "conclusion",
            &get_s(&self.inv, "conclusion"),
            cr,
            true,
            "What does the evidence support? Leave blank until it does.",
            base,
        ) {
            self.save_text("conclusion", &v);
        }
        let ok = self.action_reason(input, "draft_conclusion").is_empty();
        match qbtn_row(ui, tk, base, &[("Draft conclusion", ok), ("Review conclusion", true)], 8.0) {
            Some(0) => self.collaborate(input, "draft_conclusion", &[]),
            Some(_) => self.collaborate(input, "review_investigation", &[]),
            None => {}
        }
        let ev_n = self.section_items(input, "evidence").len();
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "CITED EVIDENCE");
            ui.add_space(8.0);
            // A flow of E-chips (spacing 8).
            let w = ui.available_width();
            let chips: Vec<String> = (0..ev_n).map(|i| format!("E{}", i + 1)).collect();
            let mut lines: Vec<Vec<(String, f32)>> = vec![vec![]];
            let mut x = 0.0;
            for c in &chips {
                let cw = chip_w(ui, base, c);
                if x > 0.0 && x + cw > w {
                    lines.push(vec![]);
                    x = 0.0;
                }
                lines.last_mut().unwrap().push((c.clone(), cw));
                x += cw + 8.0;
            }
            for (li, line) in lines.iter().enumerate() {
                if li > 0 {
                    ui.add_space(8.0);
                }
                let (row, _) = ui.allocate_exact_size(Vec2::new(w, pill_h(base)), Sense::hover());
                let mut x = row.left();
                for (c, cw) in line {
                    chip_at(ui, Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(*cw, pill_h(base))), c, tk.fg_dim, base);
                    x += cw + 8.0;
                }
            }
        });
        let open_checks: Vec<Value> = self
            .section_items(input, "open_checks")
            .into_iter()
            .filter(|it| py_str(it.get("source")) == "verification")
            .collect();
        if !open_checks.is_empty() {
            card(ui, tk, CardKind::Plain, |ui| {
                qcaption(ui, tk, base, &format!("UNRESOLVED CHECKS ({})", open_checks.len()));
                for it in &open_checks {
                    ui.add_space(8.0);
                    let w = ui.available_width();
                    let pw = chip_w(ui, base, "Not checked");
                    let g = wrap_galley(ui, &py_str(it.get("text")), reg(base), tk.fg, w - pw - 8.0, 0.0);
                    // The first line is level with the chip.
                    let dy = ((pill_h(base) - label_h(ui, base)) / 2.0).round();
                    let h = pill_h(base).max(g.size().y + 2.0 * dy).round();
                    let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                    chip_at(ui, Rect::from_min_size(row.min, Vec2::new(pw, pill_h(base))), "Not checked", tk.fg_dim, base);
                    paint_wrapped(ui, row.min + Vec2::new(pw + 8.0, dy), g, base, tk.fg);
                }
            });
        }
        let broken = self.broken(input);
        let n_issues = arr(&broken, "issues").len();
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "STALE REFERENCES");
            ui.add_space(8.0);
            let t = if n_issues == 0 {
                "None — every citation still resolves to current evidence.".to_string()
            } else {
                format!("{n_issues} reference(s) no longer resolve.")
            };
            qwrap(ui, &t, reg(base), tk.fg);
        });
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "LIMITATIONS");
            ui.add_space(8.0);
            if open_checks.is_empty() {
                qwrap(ui, "None recorded.", reg(base), tk.fg);
            } else {
                let t = format!("{} unresolved check(s) — the export will label them explicitly.", open_checks.len());
                qwrap(ui, &t, reg(base), tk.sem_warn);
            }
        });
        let mut export = false;
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "EXPORT REPORT");
            ui.add_space(8.0);
            qhint(
                ui,
                tk,
                base,
                "Exports this investigation as a JSON data file (Question, Scope, Hypotheses, Evidence, Open checks, Conclusion) — which the menu at the top can import again.",
            );
            ui.add_space(8.0);
            qhint(
                ui,
                tk,
                base,
                "For a formatted HTML report you can open in a browser or share, use the Statistics panel's “Export HTML” — it bundles the statistics tables and the Analysis Findings for the current scope.",
            );
            ui.add_space(14.0);
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(base)), Sense::hover());
            let bw = btn_w(ui, base, "Export report");
            let r = Rect::from_min_size(Pos2::new(row.right() - bw, row.top()), Vec2::new(bw, control_h(base)));
            if qbtn_at(ui, tk, base, r, "Export report", true, ui.scope_id().with("nb_export_report")).clicked() {
                export = true;
            }
        });
        if export {
            self.export_json(input);
        }
    }

    // ------------------------------------------------------------ AI side

    /// Minimum content width of the side card: Qt grows the scroll widget
    /// (and shows a horizontal scroll bar) when a row cannot shrink, e.g.
    /// the proposal card's three buttons.
    fn side_min_width(&self, ui: &Ui, input: &NbInput, base: f32) -> f32 {
        if input.ai_busy {
            return 0.0;
        }
        let Some(p) = self.proposal.as_ref() else { return 0.0 };
        let v = nbai::validate_proposal(&self.inv, p, None, input.has_second_trace);
        let mut w = btn_w(ui, base, "Dismiss");
        if truthy(v.get("ok")) {
            let n = self.applicable_count(&v);
            w += 8.0 + btn_w(ui, base, &format!("Add selected ({n})")) + 8.0 + btn_w(ui, base, "Add all");
        }
        // The margins of the card and of the side.
        w + 30.0 + 30.0
    }

    /// `_render_ai_side`: side layout margins 10, spacing 8.
    fn ai_side(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), label_h(ui, base)), Sense::hover());
        text_at(ui, row, "AI assistance", bld(base), tk.fg);
        let mut reply = match &self.last_ai_reply {
            Some((s, t)) if s == self.step && !t.is_empty() => t.clone(),
            _ => String::new(),
        };
        if input.ai_busy {
            let s = if input.ai_status.is_empty() { "Working…".to_string() } else { input.ai_status.clone() };
            qwrap(ui, &s, reg(base), tk.fg);
            if qbtn_full(ui, tk, base, "Cancel request", true).clicked() {
                self.events.push(NbEvent::CancelAi);
            }
            return;
        }
        if self.proposal.is_some() {
            self.proposal_card(ui, input, base);
            reply.clear();
        }
        match self.step {
            "question" => {
                qwrap(ui, "AI can help you word a clearer, more specific question. This step never requires AI.", reg(base), tk.fg);
                if qbtn_full(ui, tk, base, "Help refine question", true).clicked() {
                    self.collaborate(input, "refine_question", &[]);
                }
                if !reply.is_empty() {
                    let sug = nbai::parse_question_suggestion(&reply);
                    if !sug.is_empty() {
                        let mut use_it = false;
                        card(ui, tk, CardKind::Plain, |ui| {
                            qcaption(ui, tk, base, "REVISE QUESTION");
                            ui.add_space(8.0);
                            qwrap(ui, &sug, reg(base), tk.fg);
                            ui.add_space(14.0);
                            use_it = qbtn_full(ui, tk, base, "Use this question", true).clicked();
                        });
                        if use_it {
                            let mut n = self.inv.clone();
                            n["title"] = json!(sug);
                            let n = nb::load_investigation(&n);
                            self.commit(n);
                            self.question_buf = sug.clone();
                        }
                    } else {
                        self.reply_blocks(ui, tk, base, &reply);
                    }
                }
            }
            "evidence" => {
                let n = self.section_items(input, "evidence").len();
                let sel = self.selected_ev.len();
                qwrap(ui, &format!("{n} evidence item(s), {sel} selected."), reg(base), tk.fg);
                if qbtn_full(ui, tk, base, "Gather evidence with AI", input.ai_enabled && !input.ai_busy).clicked() {
                    self.collaborate(input, "gather_evidence", &[]);
                }
                qhint(
                    ui,
                    tk,
                    base,
                    "Calls trace tools across several rounds, then proposes measured evidence cards for you to review and add.",
                );
                self.reply_blocks(ui, tk, base, &reply);
            }
            "verify" => {
                let items = self.section_items(input, "hypotheses");
                let checks: usize = items.iter().map(|it| self.checks_for(&py_str(it.get("bookmark_id"))).len()).sum();
                qwrap(ui, &format!("{checks} open check(s) across {} explanation(s).", items.len()), reg(base), tk.fg);
                let ok = self.action_reason(input, "draft_hypotheses").is_empty();
                if qbtn_full(ui, tk, base, "Suggest explanations", ok).clicked() {
                    self.collaborate(input, "draft_hypotheses", &[]);
                }
                self.reply_blocks(ui, tk, base, &reply);
            }
            _ => {
                qhint(ui, tk, base, "Ask for a review to see gaps and contradictions here.");
                if qbtn_full(ui, tk, base, "Review investigation", true).clicked() {
                    self.collaborate(input, "review_investigation", &[]);
                }
                self.reply_blocks(ui, tk, base, &reply);
            }
        }
    }

    /// `_render_ai_reply_blocks`: titled sections + bullets (card spacing
    /// 4); leaked JSON fences and `btfnext:` / `btfstats:` link lines are
    /// stripped.
    fn reply_blocks(&self, ui: &mut Ui, tk: &Tokens, base: f32, reply: &str) {
        if reply.is_empty() {
            return;
        }
        let cleaned = REPLY_FENCE_RE.replace_all(reply, "");
        let cleaned: Vec<&str> = cleaned.split('\n').filter(|ln| !REPLY_LINK_RE.is_match(ln)).collect();
        let blocks = nbai::parse_reply_blocks(&cleaned.join("\n"));
        let blocks = blocks.as_array().cloned().unwrap_or_default();
        if blocks.is_empty() {
            return;
        }
        card(ui, tk, CardKind::Plain, |ui| {
            qcaption(ui, tk, base, "AI REPLY");
            for b in &blocks {
                let t = py_str(b.get("title"));
                if !t.is_empty() {
                    ui.add_space(4.0);
                    qwrap(ui, &t, bld(base), tk.fg);
                }
                for it in arr(b, "items") {
                    ui.add_space(4.0);
                    qwrap(ui, &format!("•  {}", py_str(Some(it))), reg(base), tk.fg);
                }
            }
        });
    }

    /// `_proposal_op_summary`.
    fn op_summary(&self, op: &Value) -> String {
        let kind = py_str(op.get("op"));
        let role = {
            let r = py_str(op.get("role"));
            if r.is_empty() { py_str(op.get("type")) } else { r }
        };
        match kind.as_str() {
            "add" => {
                let l = if role.is_empty() { "evidence".to_string() } else { bm_type_label(&role).to_string() };
                let t = py_str(op.get("title"));
                format!("Add {l}: “{}”", if t.is_empty() { "(untitled)".into() } else { t })
            }
            "update" => {
                if op.get("changes").and_then(Value::as_object).is_some_and(|m| m.contains_key("conclusion")) {
                    "Replace the conclusion text".into()
                } else {
                    format!("Edit explanation of “{}”", self.bm_label(&py_str(op.get("bookmark_id"))))
                }
            }
            "link" => {
                let rel = py_str(op.get("relation"));
                format!(
                    "Link “{}” —{}→ “{}”",
                    self.bm_label(&py_str(op.get("from"))),
                    if rel.is_empty() { "relates".into() } else { rel },
                    self.bm_label(&py_str(op.get("to")))
                )
            }
            "change_status" => {
                let s = {
                    let a = py_str(op.get("status_value"));
                    if a.is_empty() { py_str(op.get("status")) } else { a }
                };
                format!("Set status to {}", nb::label(nb::NOTEBOOK_STATUS_LABELS, &s).unwrap_or(&s))
            }
            "remove" => format!("Remove “{}”", self.bm_label(&py_str(op.get("bookmark_id")))),
            "" => "operation".into(),
            k => k.to_string(),
        }
    }

    fn applicable_count(&self, v: &Value) -> usize {
        arr(v, "operations")
            .iter()
            .filter(|op| {
                let i = op_index(op);
                if !self.prop_selected.contains(&i) {
                    return false;
                }
                match op.get("status").and_then(Value::as_str) {
                    Some("ok") => true,
                    Some("needs_confirmation") => self.prop_confirmed.contains(&i),
                    _ => false,
                }
            })
            .count()
    }

    /// `_render_ai_proposal_card`: card spacing 8.
    fn proposal_card(&mut self, ui: &mut Ui, input: &NbInput, base: f32) {
        let tk = input.tk;
        let Some(p) = self.proposal.clone() else { return };
        let v = nbai::validate_proposal(&self.inv, &p, None, input.has_second_trace);
        let d = nbai::proposal_diff(&self.inv, &v);
        let mut action: Option<bool> = None; // Some(all_ops)
        let mut dismiss = false;
        let px10 = ui_px(input, 10.0);
        let px11 = ui_px(input, 11.0);
        card(ui, tk, CardKind::Plain, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            qcaption(ui, tk, base, "AI PROPOSAL");
            let summary = py_str(v.get("summary")).trim().to_string();
            if !summary.is_empty() {
                qwrap(ui, &summary, reg(base), tk.fg);
            }
            let notes: Vec<String> = arr(&v, "notes").iter().map(|x| py_str(Some(x)).trim().to_string()).filter(|x| !x.is_empty()).collect();
            for n in &notes {
                // `setContentsMargins(6, 0, 0, 0)`.
                let w = ui.available_width();
                let s = format!("•\u{2002}{n}");
                let g = wrap_galley(ui, &s, reg(base), tk.fg, w - 6.0, 0.0);
                let h = g.size().y.max(label_h(ui, base)).round();
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                paint_wrapped(ui, r.min + Vec2::new(6.0, 0.0), g, base, tk.fg);
            }
            let ok = truthy(v.get("ok"));
            if !ok && summary.is_empty() && notes.is_empty() {
                qwrap(ui, "Nothing in this suggestion applies to the current investigation.", reg(base), tk.fg);
            }
            if ok {
                let by = d.get("by_section").cloned().unwrap_or(json!({}));
                for (gid, glabel) in [("hypotheses", "Hypotheses"), ("evidence", "Evidence"), ("conclusion", "Conclusion"), ("status", "Status"), ("links", "Links")] {
                    let ops = arr(&by, gid).to_vec();
                    if ops.is_empty() {
                        continue;
                    }
                    ui.add_space(2.0);
                    let g = spaced_galley(ui, glabel, bld(px10), tk.fg_dim, 0.05);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), label_h(ui, px10)), Sense::hover());
                    paint_wrapped(ui, r.min, g, px10, tk.fg_dim);
                    for op in &ops {
                        self.proposal_op_row(ui, input, base, op);
                    }
                }
            }
            let rej = arr(&d, "rejected").to_vec();
            if !rej.is_empty() {
                qlabel(ui, &format!("Not applicable ({})", rej.len()), bld(px10), tk.fg_dim, None);
                for op in &rej {
                    qwrap(ui, &format!("{} — {}", self.op_summary(op), py_str(op.get("reason"))), reg(px11), tk.fg_dim);
                }
            }
            let model = v.get("model").cloned().unwrap_or(json!({}));
            if ok && (truthy(model.get("model")) || truthy(model.get("provider"))) {
                let prov = {
                    let p = py_str(model.get("provider"));
                    if p.is_empty() { "AI".to_string() } else { p }
                };
                let m = if truthy(model.get("model")) { format!(" · {}", py_str(model.get("model"))) } else { String::new() };
                qwrap(ui, &format!("Proposed by {prov}{m}. Added cards keep this provenance."), reg(px10), tk.fg_dim);
            }
            // Dismiss · stretch · [Add selected (n)] [Add all] (spacing 8,
            // inherited from the card layout).
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(base)), Sense::hover());
            let dw = btn_w(ui, base, "Dismiss");
            if qbtn_at(ui, tk, base, Rect::from_min_size(row.min, Vec2::new(dw, control_h(base))), "Dismiss", true, ui.scope_id().with("nb_prop_dismiss")).clicked() {
                dismiss = true;
            }
            if ok {
                let n = self.applicable_count(&v);
                let sel = format!("Add selected ({n})");
                let aw = btn_w(ui, base, "Add all");
                let sw = btn_w(ui, base, &sel);
                let ar = Rect::from_min_size(Pos2::new(row.right() - aw, row.top()), Vec2::new(aw, control_h(base)));
                let sr = Rect::from_min_size(Pos2::new(ar.left() - 8.0 - sw, row.top()), Vec2::new(sw, control_h(base)));
                if qbtn_at(ui, tk, base, sr, &sel, n > 0, ui.scope_id().with("nb_prop_sel")).clicked() {
                    action = Some(false);
                }
                if qbtn_at(ui, tk, base, ar, "Add all", true, ui.scope_id().with("nb_prop_all")).clicked() {
                    action = Some(true);
                }
            }
        });
        if dismiss {
            self.clear_ai_proposal();
        }
        if let Some(all) = action {
            self.apply_ai_proposal(&v, all);
        }
    }

    /// `_proposal_op_row`: margins 4, spacing 0 — the check box (top
    /// aligned), 8 px, then a column (spacing 4) of the summary and the
    /// confirm check box or the reason. Offsets are Qt's measured layout-item
    /// rects (the macOS check box item is inset from its widget).
    fn proposal_op_row(&mut self, ui: &mut Ui, input: &NbInput, base: f32, op: &Value) {
        let tk = input.tk;
        let i = op_index(op);
        let w = ui.available_width();
        let px11 = ui_px(input, 11.0);
        let confirm = op.get("status").and_then(Value::as_str) == Some("needs_confirmation");
        let reason = py_str(op.get("reason"));
        // A column holding a check box is inset (2 left, 9 right).
        let (lx, lw) = if confirm { (23.0, w - 34.0) } else { (21.0, w - 25.0) };
        let summary = self.op_summary(op);
        let sg = wrap_galley(ui, &summary, reg(base), tk.fg, lw, 0.0);
        let sh = sg.size().y.max(label_h(ui, base)).round();
        let rg = (!confirm && !reason.is_empty()).then(|| wrap_galley(ui, &reason, reg(px11), tk.fg_dim, w - 25.0, 0.0));
        let rh = rg.as_ref().map(|g| g.size().y.max(label_h(ui, px11)).round()).unwrap_or(0.0);
        let body_h = if confirm {
            sh + 1.0 + 18.0
        } else if rg.is_some() {
            sh + 4.0 + rh
        } else {
            sh
        };
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, 4.0 + body_h + 4.0), Sense::hover());
        let checked = self.prop_selected.contains(&i);
        if qcheck_at(ui, tk, Pos2::new(row.left() + 2.0, row.top() + 1.0), checked, ui.scope_id().with(("prop_sel", i))).clicked() {
            if checked {
                self.prop_selected.remove(&i);
            } else {
                self.prop_selected.insert(i);
            }
        }
        let top = row.top() + 4.0;
        paint_wrapped(ui, Pos2::new(row.left() + lx, top), sg, base, tk.fg);
        if confirm {
            let cr = Rect::from_min_size(Pos2::new(row.left() + 21.0, top + sh + 1.0), Vec2::new(w - 25.0, 18.0));
            let conf = self.prop_confirmed.contains(&i);
            let txt = format!("Confirm — {reason}");
            let tw = adv(ui, &txt, &reg(px11));
            let hit = Rect::from_min_size(cr.min, Vec2::new((24.0 + tw).min(cr.width()), 18.0));
            if ui.interact(hit, ui.scope_id().with(("prop_conf", i)), Sense::click()).clicked() {
                if conf {
                    self.prop_confirmed.remove(&i);
                } else {
                    self.prop_confirmed.insert(i);
                    self.prop_selected.insert(i);
                }
            }
            check_box_at(ui, tk, cr.min, conf);
            text_at(ui, Rect::from_min_max(Pos2::new(cr.left() + 24.0, cr.top()), cr.max), &txt, reg(px11), tk.sem_warn);
        } else if let Some(g) = rg {
            paint_wrapped(ui, Pos2::new(row.left() + 21.0, top + sh + 4.0), g, px11, tk.fg_dim);
        }
    }

    /// `_apply_ai_proposal(v, all_ops=…)`.
    fn apply_ai_proposal(&mut self, v: &Value, all_ops: bool) {
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false);
        let (inv, applied, _) = if all_ops {
            let confirmed: Vec<i64> = arr(v, "operations")
                .iter()
                .filter(|op| op.get("status").and_then(Value::as_str) == Some("needs_confirmation"))
                .map(op_index)
                .collect();
            nbai::apply_proposal(&self.inv, v, None, true, Some(&confirmed), &now)
        } else {
            let sel: Vec<i64> = self.prop_selected.iter().cloned().collect();
            let conf: Vec<i64> = self.prop_confirmed.iter().cloned().collect();
            nbai::apply_proposal(&self.inv, v, Some(&sel), false, Some(&conf), &now)
        };
        self.clear_ai_proposal();
        if applied.is_empty() {
            self.status("No proposal changes applied.");
            return;
        }
        let n = applied.len();
        self.commit(nb::load_investigation(&inv));
        self.status(format!("Applied {n} AI proposal change{}", if n == 1 { "" } else { "s" }));
    }

    // ------------------------------------------------------------ More menu actions

    /// `_start_new_investigation` (after the confirmation).
    fn start_new_investigation(&mut self) {
        self.save_texts();
        self.clear_ai_proposal();
        let ti = self.inv.get("trace_identity").cloned();
        let ar = self.inv.get("analysis_range").cloned().filter(|v| !v.is_null());
        let n = nb::new_investigation("", ti.as_ref(), ar.as_ref());
        self.commit(n);
        self.step = "question";
        self.selected_ev.clear();
        self.expanded_ev.clear();
        self.question_editing = true;
        self.selected_finding.clear();
        self.question_buf.clear();
        self.bufs.clear();
    }

    fn import_json(&mut self) {
        let Some(path) = crate::outside::pick_file(rfd::FileDialog::new().set_title("Import investigation").add_filter("JSON", &["json"]).add_filter("All files", &["*"])) else {
            return;
        };
        let res = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|data| nb::parse_investigation_file(&data));
        match res {
            Ok(n) => {
                self.save_texts();
                self.clear_ai_proposal();
                self.commit(n);
                self.bufs.clear();
                self.question_buf = get_s(&self.inv, "title");
            }
            Err(e) => self.modal = Modal::Warning("Import investigation".into(), format!("Could not import:\n{e}")),
        }
    }

    fn export_json(&mut self, input: &NbInput) {
        let base = {
            let n = if input.trace_name.is_empty() { "investigation" } else { input.trace_name };
            let b = match n.rfind(".btf") {
                Some(i) => &n[..i],
                None => n,
            };
            if b.is_empty() { "investigation".to_string() } else { b.to_string() }
        };
        let dialog = rfd::FileDialog::new()
            .set_title("Export investigation")
            .set_file_name(format!("{base}-investigation.json"))
            .add_filter("JSON", &["json"])
            .add_filter("All files", &["*"]);
        let Some(path) = crate::outside::save_file(dialog) else { return };
        if let Err(e) = std::fs::write(&path, nb::dump_investigation(&self.inv)) {
            self.modal = Modal::Warning("Export investigation".into(), format!("Could not export:\n{e}"));
        }
    }

    // ------------------------------------------------------------ modals

    fn qinput_dialog(&mut self, ctx: &egui::Context, tk: &Tokens, base: f32, title: &str, label: &str, text: &mut String) -> Option<bool> {
        qinput_dialog(ctx, tk, base, self.title_fix, self.win_rect, title, label, text)
    }

    /// Test hook: the ⋯ → "Evidence package…" prompt, as if just chosen.
    pub fn test_open_evidence_pack(&mut self) {
        self.modal = Modal::EvidencePack(get_s(&self.inv, "title"));
    }

    #[cfg(test)]
    pub fn test_open_context(&mut self, text: String) {
        self.modal = Modal::ContextDetails(text);
    }

    #[cfg(test)]
    pub fn test_open_confirm_new(&mut self) {
        self.modal = Modal::ConfirmNew;
    }

    #[cfg(test)]
    pub fn test_open_new_check(&mut self) {
        self.modal = Modal::NewCheck { explanation: String::new(), text: String::new() };
    }

    fn modals(&mut self, ctx: &egui::Context, input: &NbInput, base: f32) {
        let tk = input.tk;
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        let mut keep = true;
        let id = egui::Id::unique("nb_modal");
        match modal {
            Modal::None => return,
            Modal::ConfirmDelete(bid) => {
                let r = confirm(ctx, id, self.win_rect, "Delete evidence", "Delete this evidence item? (Undo restores it.)", "Yes", "No");
                match r {
                    Some(true) => {
                        self.selected_ev.retain(|x| *x != bid);
                        let n = nb::remove_bookmark(&self.inv, &bid);
                        self.commit(n);
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => self.modal = Modal::ConfirmDelete(bid),
                }
            }
            Modal::ConfirmNew => match confirm(
                ctx,
                id,
                self.win_rect,
                "New investigation",
                "Start a new investigation? The current one will be replaced (Undo restores it).",
                "Yes",
                "No",
            ) {
                Some(true) => {
                    self.start_new_investigation();
                    keep = false;
                }
                Some(false) => keep = false,
                None => self.modal = Modal::ConfirmNew,
            },
            Modal::ConfirmClose => match confirm(
                ctx,
                id,
                self.win_rect,
                "Close investigation",
                "Close this investigation? You can reopen it later from the workspace.",
                "Yes",
                "No",
            ) {
                Some(true) => {
                    self.clear_ai_proposal();
                    let n = nb::set_status(&self.inv, nb::NB_STATUS_CLOSED, "");
                    self.commit(n);
                    keep = false;
                }
                Some(false) => keep = false,
                None => self.modal = Modal::ConfirmClose,
            },
            Modal::RestoreScope(plan) => {
                let summary = py_str(plan.get("summary"));
                let changes: Vec<String> = arr(&plan, "changes").iter().map(|c| format!("•  {}", py_str(Some(c)))).collect();
                let text = format!("{summary}\n\nRestoring will:\n{}", changes.join("\n"));
                match confirm(ctx, id, self.win_rect, "Restore evidence scope", &text, "Restore scope", "Cancel") {
                    Some(true) => {
                        let lo = plan.get("start").and_then(Value::as_f64).unwrap_or(0.0) as i64;
                        let hi = plan.get("end").and_then(Value::as_f64).unwrap_or(0.0) as i64;
                        self.events.push(NbEvent::RestoreScope(lo, hi));
                        self.undo_scope_visible = true;
                        self.status("Evidence scope restored — use “Undo scope restore”.");
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => self.modal = Modal::RestoreScope(plan),
                }
            }
            Modal::NewCheck { explanation, mut text } => {
                match self.qinput_dialog(ctx, tk, base, "New check", "What will you do?", &mut text) {
                    Some(true) => {
                        let t = text.trim().to_string();
                        if !t.is_empty() {
                            let n = nb::add_bookmark(&self.inv, nb::BM_VERIFICATION, &t, "", None, "", None);
                            let new_id = arr(&n, "bookmarks").last().map(|b| py_str(b.get("id"))).unwrap_or_default();
                            let n = nb::link_bookmarks(&n, &new_id, &explanation, "verifies");
                            self.commit(n);
                        }
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => self.modal = Modal::NewCheck { explanation, text },
                }
            }
            Modal::EvidencePack(mut text) => match self.qinput_dialog(ctx, tk, base, "Evidence pack", "Question the AI evidence package should answer:", &mut text) {
                Some(true) => {
                    self.events.push(NbEvent::EvidencePackage(text.trim().to_string()));
                    keep = false;
                }
                Some(false) => keep = false,
                None => self.modal = Modal::EvidencePack(text),
            },
            Modal::LinkEvidence { explanation, mut picked, mut contradicts } => {
                let evidence = self.section_items(input, "evidence");
                let mut done: Option<bool> = None;
                let mut open = true;
                crate::win::dialog(ctx, id.with("link"), "Link evidence", &mut open, 420.0, self.win_rect, |ui| {
                    qcaption(ui, tk, base, "EVIDENCE");
                    let area = egui::ScrollArea::vertical().max_height((ui.available_height() - 130.0).max(64.0));
                    qt_scroll(ui, |ui, look| area.show(ui, |ui| for it in &evidence {
                        ui.set_style(look.clone());
                        let bid = py_str(it.get("bookmark_id"));
                        let on = picked.contains(&bid);
                        let said = elide_f(ui, &py_str(it.get("text")), reg(base), ui.available_width() - 30.0);
                        ui.add_space(3.0);
                        if ui.push_id(&bid, |ui| qcheck_text(ui, tk, &said, tk.fg, on, base)).inner.clicked() {
                            if on {
                                picked.retain(|x| *x != bid);
                            } else {
                                picked.push(bid.clone());
                            }
                        }
                    }));
                    ui.add_space(6.0);
                    qcaption(ui, tk, base, "RELATION");
                    let names = ["Supports", "Contradicts"];
                    let (r, _) = ui.allocate_exact_size(Vec2::new(crate::form::segmented_w(ui, base, &names), control_h(base)), Sense::hover());
                    let sid = ui.scope_id().with("nb_relation");
                    if let Some(i) = crate::form::segmented_at(ui, tk, base, r, &names, usize::from(contradicts), sid) {
                        contradicts = i == 1;
                    }
                    done = crate::win::buttons(ui, &["Cancel"], "OK").map(|i| i == 1);
                });
                if !open {
                    done = Some(false);
                }
                match done {
                    Some(true) => {
                        let relation = if contradicts { "contradicts" } else { "supports" };
                        let mut n = self.inv.clone();
                        // Dialog order (evidence list), like the Qt checkbox loop.
                        for it in &evidence {
                            let bid = py_str(it.get("bookmark_id"));
                            if picked.contains(&bid) {
                                n = nb::link_bookmarks(&n, &bid, &explanation, relation);
                            }
                        }
                        self.commit(n);
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => self.modal = Modal::LinkEvidence { explanation, picked, contradicts },
                }
            }
            Modal::ContextDetails(digest) => {
                let (mut open, mut close) = (true, false);
                crate::win::dialog(ctx, id.with("context"), "Context details", &mut open, 560.0, self.win_rect, |ui| {
                    ui.label(RichText::new("Exactly what would be sent to the AI:").size(base));
                    crate::win::body(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&digest).size(base - 1.0).color(tk.fg)).wrap().selectable(true));
                    });
                    close = crate::win::buttons(ui, &[], "OK").is_some();
                });
                if close || !open {
                    keep = false;
                } else {
                    self.modal = Modal::ContextDetails(digest);
                }
            }
            Modal::History => {
                // QMenu popped up at the dialog's centre.
                let st = nb::notebook_history_state(Some(&self.history));
                let n = st.get("count").and_then(Value::as_i64).unwrap_or(0);
                let cur = st.get("index").and_then(Value::as_i64).unwrap_or(-1);
                let mut pick: Option<i64> = None;
                let mut close = n < 2;
                if !close {
                    let at = self.win_rect.map(|r| r.center()).unwrap_or_else(|| ctx.content_rect().center());
                    let area = egui::Area::new(id.with("history"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(at)
                        .show(ctx, |ui| {
                            menu_frame(ctx, tk).show(ui, |ui| {
                                ui.set_width(210.0);
                                qt_scroll(ui, |ui, look| egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                                    ui.set_style(look);
                                    for i in 0..n {
                                        let t = format!("Snapshot {} of {n}", i + 1);
                                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), crate::theme::row_h(base) + 2.0), Sense::click());
                                        if i == cur || resp.hovered() {
                                            ui.painter().rect_filled(r, R_SM, if i == cur { tk.selected } else { tk.hover });
                                        }
                                        text_at(ui, r.with_min_x(r.left() + 10.0), &t, reg(base), if i == cur { tk.on_selected } else { tk.fg });
                                        if resp.clicked() {
                                            pick = Some(i);
                                        }
                                    }
                                }));
                            });
                        });
                    let clicked_out = ctx.input(|i| i.pointer.any_pressed())
                        && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
                    if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                }
                if let Some(i) = pick {
                    let h = nb::notebook_goto(Some(&self.history), i);
                    self.restore_snapshot(h);
                    keep = false;
                } else if close {
                    keep = false;
                } else {
                    self.modal = Modal::History;
                }
            }
            Modal::Warning(title, text) => {
                let (mut open, mut close) = (true, false);
                crate::win::dialog(ctx, id.with("warning"), &title, &mut open, 440.0, self.win_rect, |ui| {
                    crate::win::body(ui, |ui| {
                        ui.label(RichText::new(&text).size(base));
                    });
                    close = crate::win::buttons(ui, &[], "OK").is_some();
                });
                if close || !open {
                    keep = false;
                } else {
                    self.modal = Modal::Warning(title, text);
                }
            }
        }
        let _ = keep;
    }

    // ------------------------------------------------------------ editors

    /// A focus-out-committed editor in `rect` (`_wrap_focus_out` /
    /// `editingFinished`): shows the model value while unfocused and returns
    /// the editor's text every time it loses focus (callers compare, like
    /// the Qt handlers). `multiline` = a fixed-height QPlainTextEdit, else a
    /// QLineEdit.
    #[allow(clippy::too_many_arguments)]
    fn focus_edit_at(&mut self, ui: &mut Ui, tk: &Tokens, key: &str, model: &str, rect: Rect, multiline: bool, placeholder: &str, base: f32) -> Option<String> {
        let id = egui::Id::unique(("nb_edit", key));
        let focused = ui.memory(|m| m.has_focus(id));
        let buf = self.bufs.entry(key.to_string()).or_insert_with(|| model.to_string());
        // Focus that moved on by itself (Tab key) is only seen here one frame
        // later: the text is still to be returned below.
        if focused {
            self.editing = Some(key.to_string());
        } else if self.editing.as_deref() != Some(key) {
            *buf = model.to_string();
        }
        let r = if multiline {
            plain_text_edit_at(ui, tk, rect, buf, id, placeholder, base)
        } else {
            line_edit_at(ui, tk, rect, buf, id, placeholder, base)
        };
        if r.lost_focus() {
            self.editing = None;
            return self.bufs.get(key).cloned();
        }
        None
    }
}

// ---------------------------------------------------------------- free helpers

static REPLY_FENCE_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)```(?:json)?\s*[\s\S]*?```").unwrap());
static REPLY_LINK_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\]\((?:btfnext|btfstats):").unwrap());

/// `QInputDialog.getText(self, title, label, text=...)` as the app draws
/// it on macOS (measured): 20 px margins, the label (14 high) at the
/// top, the line edit at +44 (26 high, focused, its text selected),
/// Cancel / OK right-aligned at +78 with a 14 px gap; 126 high and
/// `max(200, 40 + max(label, 107, Cancel + 14 + OK))` wide. Centred on
/// *parent* like `QDialog`, and window-modal (it takes no
/// input) without dimming. Enter = OK, Esc / close = Cancel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn qinput_dialog(ctx: &egui::Context, tk: &Tokens, base: f32, title_fix: f32, parent: Option<Rect>, title: &str, label: &str, text: &mut String) -> Option<bool> {
    let id = egui::Id::unique(("nb_qinput", title));
    let edit_id = id.with("edit");
    // "placed" after the first frame; "focused" once the edit holds focus
    // (an Area's first frame is a disabled sizing pass, which drops focus, and
    // so does a frame in which the window is not the front one yet).
    let placed_key = id.with("placed");
    let focus_key = id.with("focused");
    let first = !ctx.data(|d| d.get_temp::<bool>(placed_key).unwrap_or(false));
    let need_focus = !ctx.data(|d| d.get_temp::<bool>(focus_key).unwrap_or(false));
    let mut focused_now = false;
    let measure = |s: &str| ctx.fonts_mut(|f| f.layout_no_wrap(s.to_string(), reg(base), Color32::WHITE).size().x);
    let (cancel_w, ok_w) = (measure("Cancel").ceil() + 34.0, (measure("OK").ceil() + 34.0).max(76.0));
    let label_px = ctx.fonts_mut(|f| f.row_height(&reg(base))).ceil();
    let content_w = measure(label).ceil().max(cancel_w + 8.0 + ok_w).max(300.0);
    let client = Vec2::new(2.0 * crate::win::MARGIN + content_w, 14.0 + label_px + 8.0 + control_h(base) + 16.0 + control_h(base) + 16.0);
    let size = client + Vec2::new(2.0, TITLE_H + title_fix + 2.0);
    crate::win::activate(ctx, egui::Order::Foreground, id, true);
    let mut open = true;
    let mut out = None;
    let mut win = crate::win::framed(ctx, id, title, tk.win_bg)
        .order(egui::Order::Foreground)
        .resizable([true, false])
        .default_size(size)
        .min_size(size);
    if first {
        let mut o = crate::win::opening(ctx, egui::Order::Foreground, id, &format!("box {title}"), parent, size);
        o.size = Vec2::new(o.size.x.max(size.x), size.y);
        win = o.apply(win);
    }
    win.show(ctx, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let full = crate::win::title(ui, title, &mut open);
        let client = Vec2::new(full.width().max(client.x), client.y);
        let c = Rect::from_min_size(full.min, client);
        let x0 = c.left() + crate::win::MARGIN;
        let w = client.x - 2.0 * crate::win::MARGIN;
        text_at(ui, Rect::from_min_size(Pos2::new(x0, c.top() + 14.0), Vec2::new(w, label_px)), label, reg(base), tk.fg);
        if need_focus && ui.is_enabled() && !ui.is_sizing_pass() {
            // QInputDialog selects the text (cursor at the end) and focuses the edit.
            let mut st = egui::text_edit::TextEditState::load(ctx, edit_id).unwrap_or_default();
            let n = text.chars().count();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
            st.store(ctx, edit_id);
            ctx.memory_mut(|m| m.request_focus(edit_id));
        }
        let le = Rect::from_min_size(Pos2::new(x0, c.top() + 22.0 + label_px), Vec2::new(w, control_h(base)));
        // QLineEdit draws no caret while text is selected.
        let has_sel = egui::text_edit::TextEditState::load(ctx, edit_id)
            .and_then(|st| st.cursor.char_range())
            .is_some_and(|r| !r.is_empty());
        let r = ui
            .scope(|ui| {
                if has_sel {
                    ui.visuals_mut().text_cursor.stroke.color = Color32::TRANSPARENT;
                }
                line_edit_at(ui, tk, le, text, edit_id, "", base)
            })
            .inner;
        focused_now = r.has_focus();
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            out = Some(true);
        }
        let by = le.bottom() + 16.0;
        let ok_r = Rect::from_min_size(Pos2::new(x0 + w - ok_w, by), Vec2::new(ok_w, control_h(base)));
        let cancel_r = Rect::from_min_size(Pos2::new(ok_r.left() - 8.0 - cancel_w, by), Vec2::new(cancel_w, control_h(base)));
        if qbtn_at(ui, tk, base, cancel_r, "Cancel", true, id.with("cancel")).clicked() {
            out = Some(false);
        }
        if qprimary_at(ui, tk, base, ok_r, "OK", true, id.with("ok")).clicked() {
            out = Some(true);
        }
        ui.allocate_rect(c, Sense::hover());
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || !open {
        out = Some(false);
    }
    if out.is_some() {
        ctx.data_mut(|d| {
            d.remove::<bool>(placed_key);
            d.remove::<bool>(focus_key);
        });
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(placed_key, true);
            if focused_now {
                d.insert_temp(focus_key, true);
            }
        });
        if need_focus {
            ctx.request_repaint();
        }
    }
    out
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn get_s(v: &Value, key: &str) -> String {
    py_str(v.get(key))
}

/// `str(x or "")`.
fn py_str(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => btf_core::ai::pyjson::py_str(other),
    }
}

/// Python truthiness of a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn op_index(op: &Value) -> i64 {
    op.get("index").and_then(Value::as_i64).unwrap_or(-1)
}

/// `BOOKMARK_TYPE_LABELS.get(t, t)`.
fn bm_type_label(t: &str) -> String {
    nb::label(nb::BOOKMARK_TYPE_LABELS, t).unwrap_or(t).to_string()
}

fn font(px: f32, family: &str) -> egui::FontId {
    if family.is_empty() {
        egui::FontId::proportional(px)
    } else {
        egui::FontId::new(px, egui::FontFamily::Name(family.into()))
    }
}

/// `_ui_px(ref_px)`: text designed at `ref_px` at the default 8 pt UI size.
fn ui_px(input: &NbInput, ref_px: f32) -> f32 {
    (ref_px * input.ui_pt / 8.0).round().max(10.0)
}

// ---------------------------------------------------------------- shared widgets
//
// The buttons, fields, lists and menus of the whole app: one shape, one
// height and the colours of the theme.

pub(crate) fn reg(px: f32) -> FontId {
    font(px, "")
}

pub(crate) fn bld(px: f32) -> FontId {
    font(px, crate::fonts::BOLD)
}

pub(crate) fn semi(px: f32) -> FontId {
    font(px, crate::fonts::SEMIBOLD)
}

pub(crate) fn adv(ui: &Ui, s: &str, f: &FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_string(), f.clone(), Color32::WHITE).size().x
}

/// The height of a status pill or chip.
pub(crate) fn pill_h(base: f32) -> f32 {
    (base * 1.25 + 6.0).round().max(22.0)
}

/// Buttons without a frame.
const TOOL_H: f32 = 28.0;

/// One-line `QLabel` height: `ceil(ascent + descent)` (14 at 11 px).
pub(crate) fn label_h(ui: &Ui, px: f32) -> f32 {
    qt_line_h(ui, px)
}

/// One line of text in `r`, left-aligned and vertically centred like a
/// `QLabel` (AlignLeft | AlignVCenter).
pub(crate) fn text_at(ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32) -> Rect {
    qt_text(ui, ui.painter(), r.left(), r, Align::Min, s, f, c)
}

/// A full-width one-line `QLabel` row (`h` = its height in the layout).
fn qlabel(ui: &mut Ui, s: &str, f: FontId, c: Color32, h: Option<f32>) -> Rect {
    let h = h.unwrap_or_else(|| label_h(ui, f.size));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    text_at(ui, r, s, f, c);
    r
}

/// A word-wrapped `QLabel` galley (QTextDocument line spacing).
pub(crate) fn wrap_galley(ui: &Ui, s: &str, f: FontId, c: Color32, w: f32, letter_spacing: f32) -> std::sync::Arc<egui::Galley> {
    qt_layout_f(ui, s, f, c, w.max(10.0), letter_spacing)
}

/// One line laid out with Qt's QSS `letter-spacing: <n>em`, which Qt turns
/// into `QFont::PercentageSpacing` (100 + 100·n %): every glyph's advance
/// grows by `pct` of itself.
pub(crate) fn spaced_galley(ui: &Ui, s: &str, f: FontId, c: Color32, pct: f32) -> std::sync::Arc<egui::Galley> {
    let lh = qt_line_h(ui, f.size);
    let mut job = egui::text::LayoutJob::default();
    let mut b = [0u8; 4];
    for ch in s.chars() {
        let cs = ch.encode_utf8(&mut b);
        let a = adv(ui, cs, &f);
        job.append(cs, 0.0, egui::TextFormat { font_id: f.clone(), color: c, extra_letter_spacing: a * pct, line_height: Some(lh), ..Default::default() });
    }
    ui.painter().layout_job(job)
}

/// Paints a [`wrap_galley`] with its first line box at `top_left`.
pub(crate) fn paint_wrapped(ui: &Ui, top_left: Pos2, g: std::sync::Arc<egui::Galley>, px: f32, c: Color32) {
    ui.painter().galley(top_left - Vec2::new(0.0, qt_text_dy(ui, px)), g, c);
}

/// A full-width word-wrapped `QLabel`.
pub(crate) fn qwrap(ui: &mut Ui, s: &str, f: FontId, c: Color32) -> Rect {
    let px = f.size;
    let w = ui.available_width();
    let g = wrap_galley(ui, s, f, c, w, 0.0);
    let h = g.size().y.max(label_h(ui, px)).round();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    paint_wrapped(ui, r.min, g, px, c);
    r
}

/// The small heading over a part of a card.
fn qcaption(ui: &mut Ui, tk: &Tokens, base: f32, s: &str) -> Rect {
    let px = (base * 0.82).round();
    let g = spaced_galley(ui, s, bld(px), tk.fg_dim, 0.05);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), label_h(ui, px)), Sense::hover());
    paint_wrapped(ui, r.min, g, px, tk.fg_dim);
    r
}

/// The heading of a step.
fn qh2(ui: &mut Ui, tk: &Tokens, base: f32, s: &str) -> Rect {
    qwrap(ui, s, bld((base * 1.15).round()), tk.fg)
}

/// `QLabel#nb_hint` (dim), word-wrapped.
fn qhint(ui: &mut Ui, tk: &Tokens, base: f32, s: &str) -> Rect {
    qwrap(ui, s, reg(base), tk.fg_dim)
}

/// The width of a button with this text.
pub(crate) fn btn_w(ui: &Ui, base: f32, s: &str) -> f32 {
    adv(ui, s, &reg(base)).ceil() + 30.0
}

/// The frame of a button or field that has the keyboard.
pub(crate) fn focus_ring(p: &egui::Painter, tk: &Tokens, r: Rect, radius: f32) {
    p.rect_stroke(r.expand(1.0), radius + 1.0, Stroke::new(2.0, tk.focus.gamma_multiply(0.75)), StrokeKind::Inside);
}

/// A button in `r`.
pub(crate) fn qbtn_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, s: &str, enabled: bool, id: egui::Id) -> egui::Response {
    button_at(ui, tk, base, r, s, enabled, false, id)
}

/// The main button of a page or window in `r`, in the accent colour.
pub(crate) fn qprimary_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, s: &str, enabled: bool, id: egui::Id) -> egui::Response {
    button_at(ui, tk, base, r, s, enabled, true, id)
}

#[allow(clippy::too_many_arguments)]
fn button_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, s: &str, enabled: bool, primary: bool, id: egui::Id) -> egui::Response {
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let down = enabled && resp.is_pointer_button_down_on();
    let hot = enabled && resp.hovered();
    let (fill, line, ink) = match (enabled, primary) {
        (false, _) => (crate::theme::mix(tk.win_bg, tk.mid, 0.5), tk.sep, tk.tb_disabled),
        (true, true) => {
            let fill = if down || hot { tk.accent_hover } else { tk.accent };
            (fill, fill, tk.on_accent)
        }
        (true, false) => (if down { tk.pressed } else if hot { tk.hover } else { tk.mid }, tk.control_border, tk.fg),
    };
    let p = ui.painter();
    p.rect(r, R_MD, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    if resp.has_focus() {
        focus_ring(p, tk, r, R_MD);
    }
    let f = if primary { semi(base) } else { reg(base) };
    qt_text(ui, &p.with_clip_rect(r.shrink2(Vec2::new(6.0, 0.0)).intersect(p.clip_rect())), r.center().x, r, Align::Center, s, f, ink);
    resp
}

/// A full-width `QPushButton` (stretched by its layout).
pub(crate) fn qbtn_full(ui: &mut Ui, tk: &Tokens, base: f32, s: &str, enabled: bool) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(base)), Sense::hover());
    let id = ui.scope_id().with(("qbtnf", s, (r.top() * 4.0) as i32));
    qbtn_at(ui, tk, base, r, s, enabled, id)
}

/// A row of push buttons with `gap` between them (left-aligned, the rest
/// of the row a stretch). Returns the index of the clicked button.
fn qbtn_row(ui: &mut Ui, tk: &Tokens, base: f32, items: &[(&str, bool)], gap: f32) -> Option<usize> {
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(base)), Sense::hover());
    let mut x = row.left();
    let mut out = None;
    for (i, (s, en)) in items.iter().enumerate() {
        let w = btn_w(ui, base, s);
        let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(w, control_h(base)));
        let id = ui.scope_id().with(("qbtnrow", *s, (row.top() * 4.0) as i32));
        if qbtn_at(ui, tk, base, r, s, *en, id).clicked() {
            out = Some(i);
        }
        x += w + gap;
    }
    out
}

/// The width of a frameless button with this text.
pub(crate) fn tool_w(ui: &Ui, base: f32, s: &str) -> f32 {
    (adv(ui, s, &reg(base)).ceil() + 18.0).max(TOOL_H)
}

/// A frameless button in `r`; `menu` adds the small arrow of a menu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn qtool_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, s: &str, enabled: bool, menu: bool, id: egui::Id) -> egui::Response {
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if enabled && resp.is_pointer_button_down_on() {
        p.rect_filled(r, R_MD, tk.pressed);
    } else if enabled && resp.hovered() {
        p.rect_filled(r, R_MD, tk.hover);
    }
    if resp.has_focus() {
        focus_ring(p, tk, r, R_MD);
    }
    let c = if enabled { tk.fg } else { tk.tb_disabled };
    qt_text(ui, p, r.center().x, r, Align::Center, s, reg(base), c);
    if menu {
        chevron(p, Pos2::new(r.right() - 5.0, r.bottom() - 5.0), 4.0, 0.0, c);
    }
    resp
}

/// The width of a [`menu_btn_at`].
pub(crate) fn menu_btn_w(ui: &Ui, base: f32, s: &str) -> f32 {
    btn_w(ui, base, s) + 14.0
}

/// A button that opens a menu, or shows more: with an arrow behind its text.
pub(crate) fn menu_btn_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, s: &str, enabled: bool, id: egui::Id) -> egui::Response {
    let resp = qbtn_at(ui, tk, base, r, "", enabled, id);
    let ink = if enabled { tk.fg } else { tk.tb_disabled };
    text_at(ui, r.with_min_x(r.left() + 14.0), s, reg(base), ink);
    chevron(ui.painter(), Pos2::new(r.right() - 16.0, r.center().y), 9.0, 0.0, if enabled { tk.fg_dim } else { ink });
    resp
}

/// The arrow of combo boxes, menus and folding sections: `turn` is a share of
/// a full turn, 0 = down, 0.75 = right.
pub(crate) fn chevron(p: &egui::Painter, c: Pos2, width: f32, turn: f32, ink: Color32) {
    let (w, h) = (width / 2.0, width / 4.0);
    let rot = egui::emath::Rot2::from_angle(turn * std::f32::consts::TAU);
    let points = [Vec2::new(-w, -h), Vec2::new(0.0, h), Vec2::new(w, -h)].map(|v| c + rot * v);
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(1.5, ink)));
}

/// The width of a chip or pill.
fn chip_w(ui: &Ui, base: f32, s: &str) -> f32 {
    adv(ui, s, &reg(base)).ceil() + 20.0
}

/// A chip or pill in `r`.
fn chip_at(ui: &Ui, r: Rect, s: &str, col: Color32, base: f32) {
    let tk = crate::theme::tokens(ui.visuals().dark_mode);
    let p = ui.painter();
    p.rect(r, r.height().min(24.0) / 2.0, tk.wash(col), Stroke::new(1.0, tk.wash_border(col)), StrokeKind::Inside);
    qt_text(ui, p, r.left() + 10.0, r, Align::Min, s, reg(base), crate::theme::readable_on(tk.wash(col), col, 4.5));
}

/// The width of a badge.
fn badge_w(ui: &Ui, base: f32, s: &str) -> f32 {
    adv(ui, s, &semi(base)).ceil() + 14.0
}

/// A badge in `r`.
fn badge_at(ui: &Ui, r: Rect, s: &str, col: Color32, base: f32) {
    let tk = crate::theme::tokens(ui.visuals().dark_mode);
    let p = ui.painter();
    p.rect_filled(r, R_SM, tk.wash(col));
    qt_text(ui, p, r.left() + 7.0, r, Align::Min, s, semi(base), crate::theme::readable_on(tk.wash(col), col, 4.5));
}

/// The box of a check box, 18 × 18 at `pos`.
pub(crate) fn check_box_at(ui: &Ui, tk: &Tokens, pos: Pos2, checked: bool) {
    let b = Rect::from_min_size(pos, Vec2::splat(18.0)).shrink(1.0);
    let hot = crate::win::pointer(ui).is_some_and(|q| b.expand(3.0).contains(q));
    let p = ui.painter();
    if checked {
        p.rect_filled(b, 4.5, if hot { tk.accent_hover } else { tk.accent });
        let tick = [Vec2::new(-3.6, 0.2), Vec2::new(-1.1, 2.7), Vec2::new(3.8, -2.7)].map(|v| b.center() + v);
        p.add(egui::Shape::line(tick.to_vec(), Stroke::new(1.8, tk.on_accent)));
    } else {
        p.rect(b, 4.5, tk.input_bg, Stroke::new(1.25, if hot { tk.fg_dim } else { tk.control_border }), StrokeKind::Inside);
    }
}

/// A label-less `QCheckBox` (20 × 18) at `pos`; returns the response
/// (toggle on `clicked()`).
fn qcheck_at(ui: &mut Ui, tk: &Tokens, pos: Pos2, checked: bool, id: egui::Id) -> egui::Response {
    let r = Rect::from_min_size(pos, Vec2::new(20.0, 18.0));
    let resp = ui.interact(r, id, Sense::click());
    check_box_at(ui, tk, pos, checked);
    resp
}

/// A `QCheckBox` with text, full width, 18 px tall.
pub(crate) fn qcheck_text(ui: &mut Ui, tk: &Tokens, text: &str, color: Color32, checked: bool, px: f32) -> egui::Response {
    let w = ui.available_width();
    let line = label_h(ui, px).max(18.0);
    // A text that is too long goes on in the next line.
    let long = adv(ui, text, &reg(px)) > w - 24.0;
    let g = long.then(|| wrap_galley(ui, text, reg(px), color, (w - 24.0).max(40.0), 0.0));
    let h = g.as_ref().map_or(line, |g| g.size().y.round().max(line));
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let id = ui.scope_id().with(("qcheckt", text, (r.top() * 4.0) as i32));
    let tw = g.as_ref().map_or_else(|| adv(ui, text, &reg(px)), |g| g.size().x);
    let resp = ui.interact(r.with_max_x((r.left() + 24.0 + tw).min(r.right())), id, Sense::click());
    check_box_at(ui, tk, Pos2::new(r.left(), r.top() + ((line - 18.0) / 2.0).floor()), checked);
    let at = r.with_min_x(r.left() + 24.0);
    match g {
        Some(g) => paint_wrapped(ui, at.min, g, px, color),
        None => {
            text_at(ui, at, text, reg(px), color);
        }
    }
    resp
}

#[derive(Clone, Copy, PartialEq)]
enum CardKind {
    Plain,
    /// `measured="true"`: 3 px accent left border.
    Measured,
    /// `stale` / `broken`: warning border.
    Warn,
}

/// A card. The caller sets the inner spacing.
fn card<R>(ui: &mut Ui, tk: &Tokens, kind: CardKind, add: impl FnOnce(&mut Ui) -> R) -> R {
    let border = match kind {
        CardKind::Warn => tk.wash_border(tk.sem_warn),
        _ => tk.sep,
    };
    let r = egui::Frame::new()
        .fill(tk.win_base)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(R_LG)
        .inner_margin(Margin { left: 14 + if kind == CardKind::Measured { 3 } else { 0 }, right: 14, top: 12, bottom: 12 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add(ui)
        });
    if kind == CardKind::Measured {
        accent_edge(ui.painter(), r.response.rect, tk.accent_ui);
    }
    r.inner
}

/// The coloured bar at the left edge of a card.
pub(crate) fn accent_edge(p: &egui::Painter, r: Rect, c: Color32) {
    let bar = Rect::from_min_max(r.min + Vec2::new(4.0, 8.0), Pos2::new(r.left() + 7.0, r.bottom() - 8.0));
    p.rect_filled(bar, 1.5, c);
}

/// What to do next, as the main button at the right; its id when clicked.
fn next_action_row(ui: &mut Ui, tk: &Tokens, base: f32, action: &Value) -> Option<String> {
    let label = py_str(action.get("label"));
    let disabled = truthy(action.get("disabled"));
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(base)), Sense::hover());
    if disabled {
        // Nothing to click: it says what is missing.
        text_at(ui, row, &label, reg(base), tk.fg_dim);
        return None;
    }
    let w = btn_w(ui, base, &label) + 6.0;
    let r = Rect::from_min_size(Pos2::new(row.right() - w, row.top()), Vec2::new(w, control_h(base)));
    let id = ui.scope_id().with(("next_action", label.as_str()));
    qprimary_at(ui, tk, base, r, &label, true, id).clicked().then(|| py_str(action.get("id")))
}

/// The button that deletes a card.
fn trash_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, id: egui::Id) -> egui::Response {
    let resp = qtool_at(ui, tk, base, r, "", true, false, id);
    let at = Rect::from_center_size(r.center(), Vec2::splat(15.0));
    crate::icons::ic("nb_trash", crate::icons::IC_SNAP_TRASH, if resp.hovered() { tk.sem_err } else { tk.icon_tint }, 15.0).paint_at(ui, at);
    resp
}

/// The hint in an empty field.
pub(crate) fn placeholder_color(tk: &Tokens) -> Color32 {
    crate::theme::mix(tk.fg_dim, tk.input_bg, 0.2)
}

/// A TextEdit layouter with Qt's line spacing.
fn qt_layouter(px: f32, color: Color32, line_h: f32) -> impl FnMut(&Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> {
    move |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_w: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            buf.as_str(),
            0.0,
            egui::TextFormat { font_id: reg(px), color, line_height: Some(line_h), ..Default::default() },
        );
        job.wrap.max_width = wrap_w;
        ui.painter().layout_job(job)
    }
}

/// The frame of a text field.
pub(crate) fn field_at(ui: &Ui, tk: &Tokens, r: Rect, focused: bool) {
    let hot = crate::win::pointer(ui).is_some_and(|q| r.contains(q));
    let line = if focused { tk.focus } else if hot { crate::theme::mix(tk.control_border, tk.fg, 0.2) } else { tk.control_border };
    ui.painter().rect(r, R_MD, tk.input_bg, Stroke::new(if focused { 1.5 } else { 1.0 }, line), StrokeKind::Inside);
}

/// A text box of several lines in `rect`, which scrolls inside its frame.
pub(crate) fn plain_text_edit_at(ui: &mut Ui, tk: &Tokens, rect: Rect, buf: &mut String, id: egui::Id, placeholder: &str, base: f32) -> egui::Response {
    let focused = ui.memory(|m| m.has_focus(id));
    field_at(ui, tk, rect, focused);
    plain_text_in(ui, tk, rect.shrink2(Vec2::new(5.0, 3.0)), buf, id, placeholder, base)
}

/// The text of [`plain_text_edit_at`], inside its frame.
pub(crate) fn plain_text_in(ui: &mut Ui, tk: &Tokens, inner: Rect, buf: &mut String, id: egui::Id, placeholder: &str, base: f32) -> egui::Response {
    let line_h = label_h(ui, base);
    let dy = qt_text_dy(ui, base);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let mut out = None;
    let mut layouter = qt_layouter(base, tk.fg, line_h);
    let area = egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(inner.height()).auto_shrink([false, false]);
    qt_scroll(&mut child, |ui, look| {
        area.show(ui, |ui| {
            ui.set_style(look);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(4.0 - dy);
            ui.horizontal_top(|ui| {
                ui.add_space(4.0);
                let w = ui.available_width() - 4.0;
                let r = ui.add(
                    egui::TextEdit::multiline(buf)
                        .id(id)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::ZERO)
                        .hint_text(RichText::new(placeholder).size(base).line_height(Some(line_h)).color(placeholder_color(tk)))
                        .text_color(tk.fg)
                        .layouter(&mut layouter)
                        .desired_width(w)
                        .desired_rows(1)
                        .min_size(Vec2::new(w, inner.height() - 5.0 + dy)),
                );
                out = Some(r);
            });
        })
    });
    out.unwrap()
}

/// The part of `r` a line of text takes, centred the way Qt does it.
pub(crate) fn qt_fm_row(ui: &Ui, r: Rect, f: &FontId) -> Rect {
    let (qasc, qh, easc) = qt_fm(ui, f);
    let top = r.top() + ((r.height() - qh) / 2.0).floor() + qasc - easc;
    let row = ui.ctx().fonts_mut(|x| x.row_height(f));
    Rect::from_min_size(Pos2::new(r.left(), top), Vec2::new(r.width(), row))
}

/// The row of a line edit's text: half a pixel over goes above it.
pub(crate) fn edit_row(ui: &Ui, r: Rect, f: &FontId) -> Rect {
    let h = qt_fm(ui, f).1;
    let more = if (r.height() - h).rem_euclid(2.0) == 1.0 { 1.0 } else { 0.0 };
    qt_fm_row(ui, r, f).translate(Vec2::new(0.0, more))
}

/// A text field of one line in `rect`.
pub(crate) fn line_edit_at(ui: &mut Ui, tk: &Tokens, rect: Rect, buf: &mut String, id: egui::Id, placeholder: &str, base: f32) -> egui::Response {
    let focused = ui.memory(|m| m.has_focus(id));
    field_at(ui, tk, rect, focused);
    let inner = edit_row(ui, rect.shrink2(Vec2::new(11.0, 0.0)), &reg(base));
    line_edit_text(ui, inner, buf, id, placeholder, base, tk.fg, placeholder_color(tk), false)
}

/// The text of a line edit, without its frame, in the row `inner`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn line_edit_text(ui: &mut Ui, inner: Rect, buf: &mut String, id: egui::Id, placeholder: &str, px: f32, fg: Color32, faint: Color32, password: bool) -> egui::Response {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    child.add(
        egui::TextEdit::singleline(buf)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .password(password)
            .hint_text(RichText::new(placeholder).size(px).color(faint))
            .text_color(fg)
            .font(reg(px))
            .desired_width(inner.width()),
    )
}

/// The scroll bars of the app: egui keeps the interaction (a lane of 10 px)
/// and draws nothing; [`qt_scroll_bars`] paints the handle.
pub(crate) fn qt_scroll_style(ui: &mut Ui, _tk: &Tokens) {
    let sc = &mut ui.spacing_mut().scroll;
    sc.floating = false;
    sc.bar_width = 10.0;
    sc.bar_inner_margin = 0.0;
    sc.bar_outer_margin = 0.0;
    sc.handle_min_length = 28.0;
    sc.foreground_color = false;
    let v = ui.visuals_mut();
    v.extreme_bg_color = Color32::TRANSPARENT;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_fill = Color32::TRANSPARENT;
        w.corner_radius = egui::CornerRadius::ZERO;
    }
}

/// Shows a scroll area with those bars. `show` gets the look its contents
/// are to have again (`ui.set_style`), as the bars use up some of its colors.
pub(crate) fn qt_scroll<R>(ui: &mut Ui, show: impl FnOnce(&mut Ui, std::sync::Arc<egui::Style>) -> egui::scroll_area::ScrollAreaOutput<R>) -> egui::scroll_area::ScrollAreaOutput<R> {
    let tk = crate::theme::tokens(ui.visuals().dark_mode);
    qt_scroll_in(ui, &tk, show)
}

/// [`qt_scroll`] with other colors.
pub(crate) fn qt_scroll_in<R>(ui: &mut Ui, tk: &Tokens, show: impl FnOnce(&mut Ui, std::sync::Arc<egui::Style>) -> egui::scroll_area::ScrollAreaOutput<R>) -> egui::scroll_area::ScrollAreaOutput<R> {
    ui.scope(|ui| {
        let look = ui.style().clone();
        qt_scroll_style(ui, tk);
        let out = show(ui, look);
        qt_scroll_bars(ui, &out, tk);
        out
    })
    .inner
}

/// The handles of the scroll bars in both directions: thin, and wider under
/// the pointer.
pub(crate) fn qt_scroll_bars<R>(ui: &Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, tk: &Tokens) {
    let vp = out.inner_rect;
    let cs = out.content_size;
    let off = out.state.clamped_offset();
    let need = [cs.x > vp.width() + 0.5, cs.y > vp.height() + 0.5];
    for d in 0..2 {
        if !need[d] {
            continue;
        }
        let track = if d == 1 {
            Rect::from_min_max(Pos2::new(vp.right(), vp.top()), Pos2::new(vp.right() + 10.0, vp.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(vp.left(), vp.bottom()), Pos2::new(vp.right(), vp.bottom() + 10.0))
        };
        let (len, view, content, o) = if d == 1 { (track.height(), vp.height(), cs.y, off.y) } else { (track.width(), vp.width(), cs.x, off.x) };
        let hl = (len * view / content).max(28.0).min(len);
        let pos = (len - hl) * (o / (content - view).max(1.0)).clamp(0.0, 1.0);
        scroll_handle(ui, tk, track, d == 1, pos, hl, false);
    }
}

/// The handle of a scroll bar: `len` long, `pos` from the start of `track`.
pub(crate) fn scroll_handle(ui: &Ui, tk: &Tokens, track: Rect, vertical: bool, pos: f32, len: f32, dragged: bool) {
    let lane = if vertical {
        Rect::from_min_size(Pos2::new(track.left(), track.top() + pos), Vec2::new(track.width(), len))
    } else {
        Rect::from_min_size(Pos2::new(track.left() + pos, track.top()), Vec2::new(len, track.height()))
    };
    let hot = dragged || crate::win::pointer(ui).is_some_and(|q| track.contains(q));
    let side = if hot { 1.0 } else { 2.5 };
    let handle = lane.shrink2(if vertical { Vec2::new(side, 2.0) } else { Vec2::new(2.0, side) });
    ui.painter().rect_filled(handle, 4.0, if hot { tk.sb_handle_hov } else { tk.sb_handle });
}

// ---------------------------------------------------------------- menus / combos

/// The height of a menu item.
pub(crate) const MENU_ITEM_H: f32 = 28.0;

/// QMenu width for `labels` (borders 1 + padding 6 + item padding 12).
fn qmenu_width(ctx: egui::Context, base: f32, labels: &[&str]) -> f32 {
    let f = reg(base);
    let w = labels
        .iter()
        .map(|s| ctx.fonts_mut(|fo| fo.layout_no_wrap(s.to_string(), f.clone(), Color32::WHITE).size().x))
        .fold(0.0_f32, f32::max);
    w.ceil() + MENU_EXTRA_W
}

/// The frame of menus and pop-up lists.
pub(crate) fn menu_frame(ctx: &egui::Context, tk: &Tokens) -> egui::Frame {
    egui::Frame::new().fill(tk.menu_bg).stroke(Stroke::new(1.0, tk.sep)).corner_radius(R_LG).inner_margin(5).shadow(ctx.global_style().visuals.popup_shadow)
}

/// A menu under `resp`.
pub(crate) fn qmenu(resp: &egui::Response, tk: &Tokens, add: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(resp)
        .frame(menu_frame(&resp.ctx, tk))
        .gap(4.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add(ui)
        });
}

/// One item of a menu.
pub(crate) fn qmenu_item(ui: &mut Ui, tk: &Tokens, base: f32, s: &str, enabled: bool, w: f32) -> egui::Response {
    let size = Vec2::new(w - 12.0, MENU_ITEM_H.max(crate::theme::row_h(base)));
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.painter().rect_filled(r, R_SM, tk.hover);
    }
    let c = if enabled { tk.fg } else { tk.tb_disabled };
    text_at(ui, r.with_min_x(r.left() + 10.0), s, reg(base), c);
    resp
}

/// The line between groups of menu items.
pub(crate) fn qmenu_sep(ui: &mut Ui, tk: &Tokens, w: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w - 12.0, 9.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(r.left() + 6.0, r.top() + 4.0), Pos2::new(r.right() - 6.0, r.top() + 5.0)), 0.0, tk.sep);
}

/// `QComboBox::sizeHint` width for `items` (widest item + padding, border
/// and the drop-down arrow).
pub(crate) fn combo_w(ui: &Ui, base: f32, items: &[String]) -> f32 {
    let f = reg(base);
    items.iter().map(|s| adv(ui, s, &f)).fold(0.0_f32, f32::max).ceil() + COMBO_EXTRA_W
}

/// A combo box in `r` with its list; returns a newly picked index.
pub(crate) fn qcombo_at(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, items: &[String], sel: usize, id: egui::Id) -> Option<usize> {
    qcombo_padded(ui, tk, base, r, items, sel, id, Combo::default())
}

/// What a combo box says about itself.
#[derive(Clone, Copy, Default)]
pub(crate) struct Combo<'a> {
    pub tip: &'a str,
    /// A tip for each item.
    pub tips: &'a [&'a str],
}

/// [`qcombo_at`] with tips.
#[allow(clippy::too_many_arguments)]
pub(crate) fn qcombo_padded(ui: &mut Ui, tk: &Tokens, base: f32, r: Rect, items: &[String], sel: usize, id: egui::Id, look: Combo) -> Option<usize> {
    let Combo { tip, tips } = look;
    let resp = ui.interact(r, id, Sense::click());
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    let fill = if resp.hovered() || open { tk.hover } else { tk.mid };
    let line = if open || resp.has_focus() { tk.focus } else { tk.control_border };
    p.rect(r, R_MD, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let cur = items.get(sel).cloned().unwrap_or_default();
    let tr = r.with_min_x(r.left() + 10.0).with_max_x(r.right() - 24.0);
    let cur = crate::compare_dialog::elide_f(ui, &cur, reg(base), tr.width().max(1.0));
    text_at(ui, tr, &cur, reg(base), tk.fg);
    chevron(ui.painter(), Pos2::new(r.right() - 14.0, r.center().y), 8.0, 0.0, tk.fg_dim);
    let mut picked = None;
    egui::Popup::menu(&resp)
        .frame(menu_frame(ui.ctx(), tk))
        .gap(4.0)
        .width(r.width())
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Long names make the list wider than its box.
            let w = items.iter().map(|s| adv(ui, s, &reg(base))).fold(0.0_f32, f32::max).ceil() + 20.0;
            let w = w.max(r.width() - 12.0);
            let mut list = |ui: &mut Ui| {
                for (i, s) in items.iter().enumerate() {
                    let (ir, resp) = ui.allocate_exact_size(Vec2::new(w, COMBO_ITEM_H.max(crate::theme::row_h(base))), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(ir, R_SM, if i == sel { tk.selected } else { tk.hover });
                    } else if i == sel {
                        ui.painter().rect_filled(ir, R_SM, tk.selected);
                    }
                    text_at(ui, ir.with_min_x(ir.left() + 10.0), s, reg(base), if i == sel { tk.on_selected } else { tk.fg });
                    let resp = match tips.get(i) {
                        Some(tip) => resp.on_hover_text(*tip),
                        None => resp,
                    };
                    if resp.clicked() {
                        picked = Some(i);
                    }
                }
            };
            let room = (ui.ctx().content_rect().height() * 0.6).max(160.0);
            if items.len() as f32 * COMBO_ITEM_H.max(crate::theme::row_h(base)) > room {
                qt_scroll(ui, |ui, look| {
                    egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                        ui.set_style(look);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        list(ui)
                    })
                });
            } else {
                list(ui);
            }
        });
    picked.filter(|i| *i != sel)
}

/// A radio button with its text.
pub(crate) fn qradio(ui: &mut Ui, tk: &Tokens, base: f32, s: &str, checked: bool) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), crate::theme::row_h(base).max(22.0)), Sense::hover());
    let tw = adv(ui, s, &reg(base));
    let hit = Rect::from_min_size(r.min, Vec2::new((RADIO_TEXT_X + tw).min(r.width()), crate::theme::row_h(base).max(22.0)));
    let id = ui.scope_id().with(("qradio", s));
    let resp = ui.interact(hit, id, Sense::click());
    let c = Pos2::new(r.left() + RADIO_CX, r.center().y);
    let p = ui.painter();
    if checked {
        p.circle_filled(c, 8.0, tk.accent);
        p.circle_filled(c, 3.0, tk.on_accent);
    } else {
        p.circle(c, 7.4, tk.input_bg, Stroke::new(1.25, if resp.hovered() { tk.fg_dim } else { tk.control_border }));
    }
    text_at(ui, r.with_min_x(r.left() + RADIO_TEXT_X), s, reg(base), tk.fg);
    resp
}

/// A question with two answers: Some(true) = `yes`, Some(false) = `no`.
fn confirm(ctx: &egui::Context, id: egui::Id, parent: Option<Rect>, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
    let mut out = None;
    let mut open = true;
    crate::win::dialog(ctx, id.with(("confirm", title)), title, &mut open, 440.0, parent, |ui| {
        ui.add(egui::Label::new(text).wrap());
        out = crate::win::buttons(ui, &[no], yes).map(|i| i == 1);
    });
    if !open {
        out = Some(false);
    }
    out
}

