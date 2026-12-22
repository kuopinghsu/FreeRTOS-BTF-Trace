//! AI Assistant panel (port of `AiAssistantPanel` in `ai_assistant.py`):
//! header chips, toolbar, Start Investigation, the bordered log with the
//! empty-state intent landing, template chips + More menu, the composer with
//! the round send/stop button, and the status / usage row.  The request /
//! tool-round state machine lives in `btf_core::ai::session`; HTTP runs on a
//! worker thread.
use crate::ai_undo::GuiUndo;
use crate::ai_markdown::{self, Link, MdStyle};
use crate::app::{BtfApp, RightTab};
use crate::compare_dialog::{elide_f, qt_text};
use crate::doc::{Reveal, RevealHow};
use crate::marks_panel::fm_h;
use crate::notebook_dialog::{adv, bld, btn_w, label_h, paint_wrapped, plain_text_in, qbtn_at, qt_fm_row, reg, semi, text_at, wrap_galley};
use crate::settings::Rc;
use crate::theme::*;
use btf_core::names::time_from;
use btf_core::ai::client::{self, CancelFlag, ChatError, ChatTurn};
use btf_core::ai::context::{build_context, ViewerState};
use btf_core::ai::evidence::knowledge;
use btf_core::ai::prompt::{self, AiContext};
use btf_core::ai::report::{self, ExportFile};
use btf_core::ai::session::{CompareStart, Effect, HostState, Session};
use btf_core::ai::settings::{self as ais, AiSettingsMap};
use btf_core::ai::tools::{self, tool_result_payload};
use btf_core::ai::ui_model::{self, ToolCard};
use btf_core::ai::investigation::host;
use btf_core::ai::{self as aicore, exec_trace};
use egui::{Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

struct Worker {
    rx: Receiver<Result<ChatTurn, ChatError>>,
    cancel: CancelFlag,
}

#[derive(Default)]
pub struct AiPanel {
    pub session: Option<Session>,
    worker: Option<Worker>,
    /// The window before the last answer that did something to it.
    undo: Option<GuiUndo>,
    /// Language dialog: `Some(selected)` while open.
    pub(crate) lang_dialog: Option<String>,
    /// The diagram shown larger.
    pub(crate) diagram: Option<crate::ai_diagram::Zoom>,
    /// Request-context box `(title, body)`.
    ctx_box: Option<String>,
    /// Open "Tool usage" folds (entry index).
    open_folds: HashSet<usize>,
    stick_bottom: bool,
    /// The question box: its height once it was changed, and where the
    /// pointer holds the handle.
    split: Option<f32>,
    split_from: Option<f32>,
    /// What was analysed for the suggested question, and whether it has a finding.
    finding: Option<(String, bool)>,
    last_entry_count: usize,
    /// Tests: where the line above the question box is.
    #[cfg(test)]
    pub handle_at: Option<Pos2>,
    /// `_AiComparePickDialog`: `(prompt, combo A, combo B)` while open.
    compare_pick: Option<(String, usize, usize)>,
    /// Notebook banner: "What the AI receives" digest unfolded.
    nb_digest_open: bool,
    /// "Save as template…": the name being typed.
    recipe_name: Option<String>,
    /// "Save to knowledge": the entry and the label being typed.
    knowledge: Option<(serde_json::Value, String)>,
    /// Tests: the answer to an export tool's save dialog.
    #[cfg(test)]
    pub save_as: Option<fn(&ExportFile) -> Option<String>>,
    /// Tests: the file "Save As …" is told to write, for the name offered.
    #[cfg(test)]
    pub save_chat: Option<Box<dyn Fn(&str) -> Option<String>>>,
    /// Tests: the model's replies, instead of a request. After the last one
    /// the app is left waiting.
    #[cfg(test)]
    pub replies: Option<std::collections::VecDeque<Result<ChatTurn, ChatError>>>,
}

/// `_ai_read_settings`: the `[ai]` section with the Python defaults.
pub fn read_ai_settings(rc: &Rc) -> AiSettingsMap {
    let mut cfg = rc.section("ai");
    let def = |cfg: &mut AiSettingsMap, k: &str, v: &str| {
        if cfg.get(k).map_or(true, |s| s.is_empty()) {
            cfg.insert(k.into(), v.into());
        }
    };
    def(&mut cfg, "enabled", "true");
    def(&mut cfg, "response_language", aicore::spec_str("default_language"));
    def(&mut cfg, "mcp_log", "false");
    def(&mut cfg, "extra_presets", "[]");
    def(&mut cfg, "preset", ais::DEFAULT_PRESET);
    let p = ais::normalize_preset(cfg.get("preset").map(String::as_str).unwrap_or(""));
    cfg.insert("preset".into(), p);
    client::set_mcp_log_enabled(ais::parse_flag(cfg.get("mcp_log").map(String::as_str).unwrap_or("")));
    cfg
}

static AI_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// `self._ai_enabled` of the Statistics panel / plot dialog (Settings → AI →
/// Enable), refreshed by the main window every frame.
pub fn ai_enabled() -> bool {
    AI_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_ai_enabled(on: bool) {
    AI_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `_ai_setting_keys`: every key the `[ai]` section may hold.
pub fn ai_setting_keys(extra_ids: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = [
        "enabled", "preset", "response_language", "mcp_log", "user_investigation_templates",
        "user_historical_knowledge", "redact_task_names", "trace_sensitive", "extra_presets", "split_bottom",
        "investigation_session", "context_mode", "recent_templates", "template_usage", "baseline_profile",
        "experiment_outcomes", "investigation_memory",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut pids: Vec<String> = aicore::presets().iter().map(|p| p.id.to_string()).collect();
    for pid in extra_ids {
        if !pid.is_empty() && !pids.contains(pid) {
            pids.push(pid.clone());
        }
    }
    for pid in &pids {
        for f in ais::PRESET_FIELDS {
            keys.push(format!("{pid}_{f}"));
        }
    }
    keys
}

const SPLIT_MIN: f32 = 64.0;
const SPLIT_MAX: f32 = 400.0;

/// `clamp_ai_split_bottom`: the height of the question box in the settings.
fn split_bottom(cfg: &AiSettingsMap) -> f32 {
    let n = cfg.get("split_bottom").and_then(|s| s.trim().parse::<f64>().ok()).map_or(0.0, |n| n.trunc() as f32);
    (if n > 0.0 { n } else { 80.0 }).clamp(SPLIT_MIN, SPLIT_MAX)
}

/// Chrome colours (`_ai_chrome_colors`).
struct Chrome {
    panel: Color32,
    btn: Color32,
    text: Color32,
    muted: Color32,
    border: Color32,
    hover: Color32,
    accent: Color32,
}

fn chrome(tk: &Tokens) -> Chrome {
    if tk.dark {
        Chrome {
            panel: hex(0x1a2230),
            btn: hex(0x243044),
            text: tk.fg,
            muted: tokens(true).fg_dim,
            border: hex(0x3a4658),
            hover: hex(0x243044),
            accent: hex(0x2a6fb2),
        }
    } else {
        Chrome {
            panel: hex(0xF5F5F5),
            btn: hex(0xE8E8E8),
            text: tk.fg,
            muted: tk.fg_dim,
            border: hex(0xDDDDDD),
            hover: hex(0xE0E8F0),
            accent: hex(0x0066CC),
        }
    }
}

fn body_px(ui: &Ui) -> f32 {
    ui.style().text_styles[&egui::TextStyle::Body].size
}

/// `_ui_px(n)`: Python CSS px scaled with the UI font size (8 pt = 11 px).
fn ui_px(ui: &Ui, n: f32) -> f32 {
    let pt = (body_px(ui) * 8.0 / 11.0).round();
    (n * pt / 8.0).round_ties_even()
}

/// How a button of this page looks.
struct Pill {
    font: egui::FontId,
    fg: Color32,
    fill: Color32,
    border: (f32, Color32),
    hover: (Color32, Color32, Color32),
    radius: f32,
}

impl Pill {
    /// A see-through one with a thin border.
    fn new(c: &Chrome, font: egui::FontId, radius: f32) -> Self {
        let none = Color32::TRANSPARENT;
        Pill { font, fg: c.text, fill: none, border: (1.0, c.border), hover: (c.text, none, c.accent), radius }
    }

    /// Its width around `s`, with `pad` at both sides.
    fn width(&self, ui: &Ui, s: &str, pad: f32) -> f32 {
        let emoji = emoji_start(ui, s, self.font.size);
        let w = emoji.map_or(0.0, |(_, w, _)| w) + adv(ui, emoji.map_or(s, |(_, _, rest)| rest), &self.font);
        w.ceil() + 2.0 * (pad + 1.0)
    }

    fn show(&self, ui: &mut Ui, r: Rect, s: &str, enabled: bool, id: egui::Id) -> egui::Response {
        let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
        let (width, border) = self.border;
        let (fg, fill, border) = if enabled && resp.hovered() { (self.hover.0, self.hover.1, if width > 1.0 { border } else { self.hover.2 }) } else { (self.fg, self.fill, border) };
        ui.painter().rect(r.shrink(width / 2.0), self.radius - width / 2.0, fill, Stroke::new(width, border), StrokeKind::Middle);
        if let Some((ch, w, rest)) = emoji_start(ui, s, self.font.size) {
            let left = r.center().x - (w + adv(ui, rest, &self.font)) / 2.0;
            let (up, down) = crate::emoji::line_metrics(self.font.size);
            if !crate::emoji::draw(ui.painter(), ch, self.font.size, Pos2::new(left, r.center().y + (up - down) / 2.0 - 1.0), Color32::WHITE) {
                let color = match ch { '🟢' => hex(0x2ecc40), '🟡' => hex(0xf1c40f), _ => hex(0xe74c3c) };
                ui.painter().circle_filled(Pos2::new(left + w / 2.0, r.center().y), self.font.size / 2.0, color);
            }
            text_at(ui, r.with_min_x(left + w), rest, self.font.clone(), fg);
        } else {
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, s, self.font.clone(), fg);
        }
        if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// What a `QLabel` with a border or padding keeps free before its text.
fn indent(ui: &Ui, f: &egui::FontId) -> f32 {
    (adv(ui, "x", f).round() / 2.0).floor()
}

/// The emoji `s` starts with, its width, and what follows.
fn emoji_start<'a>(ui: &Ui, s: &'a str, px: f32) -> Option<(char, f32, &'a str)> {
    let ch = s.chars().next().filter(|c| matches!(*c, '🟢' | '🟡' | '🔴'))?;
    // The space after it is the emoji font's, too, which is a little wider.
    let w = crate::emoji::advance(ui.ctx(), ch, px).unwrap_or(px * 1.25) + (0.28 * (px - 7.0)).max(0.0);
    Some((ch, w, &s[ch.len_utf8()..]))
}

/// Places parts of these sizes in rows of `width`, each in the middle of its
/// row (`_FlowLayout`). Returns them and the height of all rows.
pub(crate) fn flow(at: Pos2, width: f32, gap: f32, sizes: &[Vec2]) -> (Vec<Rect>, f32) {
    let mut out: Vec<Rect> = vec![];
    let (mut x, mut y, mut row, mut first) = (0.0, 0.0, 0.0f32, 0);
    let middle = |parts: &mut [Rect], row: f32| {
        for r in parts {
            *r = r.translate(Vec2::new(0.0, ((row - r.height()) / 2.0).floor()));
        }
    };
    for s in sizes {
        if row > 0.0 && x + s.x > width {
            middle(&mut out[first..], row);
            (x, y, row, first) = (0.0, y + row + gap, 0.0, out.len());
        }
        out.push(Rect::from_min_size(at + Vec2::new(x, y), *s));
        x += s.x + gap;
        row = row.max(s.y);
    }
    middle(&mut out[first..], row);
    (out, y + row)
}

/// What the row of questions under the conversation shows.
struct Questions {
    /// id, text, tooltip; "More…" has no id.
    items: Vec<(&'static str, &'static str, &'static str)>,
    suggested: &'static str,
    live: bool,
}

impl Questions {
    fn pill(&self, ui: &Ui, c: &Chrome, id: &str) -> Pill {
        let mut p = Pill::new(c, reg(body_px(ui)), 6.0);
        (p.fill, p.hover.1) = (c.btn, c.btn);
        if !self.live && !id.is_empty() {
            (p.fg, p.fill) = (c.muted, c.panel);
        } else if id == self.suggested {
            p.border = (2.0, c.accent);
        }
        p
    }

    fn place(&self, ui: &Ui, c: &Chrome, at: Pos2, width: f32) -> (Vec<Rect>, f32) {
        let line = label_h(ui, body_px(ui));
        let sizes: Vec<Vec2> = self
            .items
            .iter()
            .map(|(id, text, _)| {
                let p = self.pill(ui, c, id);
                let edge = 2.0 * (p.border.0 - 1.0);
                Vec2::new(p.width(ui, text, 8.0) + edge, (line + 10.0 + edge).max(28.0))
            })
            .collect();
        flow(at, width, 4.0, &sizes)
    }
}

impl AiPanel {
    /// The language dialog, else the request context box.
    /// Test hook: More… ▸ "Save current finding…", as if just chosen.
    pub fn test_ask_knowledge(&mut self) {
        save_knowledge(self);
    }

    #[cfg(test)]
    pub fn test_open_boxes(&mut self, language: bool) {
        if language {
            self.lang_dialog = Some("English".into());
        } else {
            self.ctx_box = Some("scope: full trace\n".repeat(12));
        }
    }

    /// The Stop button.
    #[cfg(test)]
    pub fn test_stop(&mut self) {
        self.stop();
    }

    pub(crate) fn session(&mut self, rc: &Rc) -> &mut Session {
        if self.session.is_none() {
            self.session = Some(Session::new(&read_ai_settings(rc)));
        }
        self.session.as_mut().unwrap()
    }

    pub fn busy(&self) -> bool {
        self.worker.is_some() || self.session.as_ref().map_or(false, |s| s.busy)
    }

    /// The Clear button: replies, cost and the investigation go.
    pub(crate) fn clear_chat(&mut self) {
        self.stop();
        self.undo = None;
        if let Some(s) = self.session.as_mut() {
            s.clear();
        }
        self.open_folds.clear();
    }

    /// Reset to Defaults: the chat goes, and the template history with it.
    pub fn reset(&mut self) {
        self.clear_chat();
        if let Some(s) = self.session.as_mut() {
            s.recent_templates.clear();
            s.template_usage.clear();
        }
    }

    /// Before an answer's actions; its later ones are undone along with them.
    fn keep_undo(&mut self, app: &BtfApp, batch: &str) {
        let s = self.session.as_ref();
        if !self.undo.as_ref().is_some_and(|u| s.is_some_and(|s| s.answer_batches().any(|b| u.batches.iter().any(|x| x == b)))) {
            self.undo = None;
        }
        self.undo.get_or_insert_default().before(app, batch);
    }

    /// The batch to name in the "Undo" link, if there is something to undo.
    fn undoable(&self, app: &BtfApp) -> Option<String> {
        let u = self.undo.as_ref()?;
        (u.open(app) && self.session.as_ref()?.acted(&u.batches)).then(|| u.batches[0].clone())
    }

    /// Whether a finding is selected, or the analysis has one.
    fn has_finding(&mut self, app: &BtfApp) -> bool {
        if !app.analysis_selected().trim().is_empty() {
            return true;
        }
        let Some(d) = app.doc() else { return false };
        let range = app.limit_to_cursors.then(|| d.cursor_range());
        let key = format!("{} {range:?} {:?} {:?}", d.trace.uid(), app.thresholds.cpu_budget_pct, app.thresholds.task_deadlines_ns);
        if self.finding.as_ref().is_none_or(|(k, _)| *k != key) {
            let has = ai_context(app).findings.first().is_some_and(|f| !aicore::get_str(f, "id").trim().is_empty());
            self.finding = Some((key, has));
        }
        self.finding.as_ref().is_some_and(|(_, has)| *has)
    }

    fn stop(&mut self) {
        if let Some(w) = self.worker.take() {
            w.cancel.store(true, Ordering::SeqCst);
        }
        if let Some(s) = self.session.as_mut() {
            s.on_cancelled();
        }
    }
}

/// Viewer state the session reads (`_settings_dict`, cursors, tab count).
fn host_state(app: &BtfApp) -> HostState {
    HostState {
        cfg: read_ai_settings(&app.rc),
        cursors: app.doc().map(|d| d.cursors.iter().map(|&c| c as f64).collect()).unwrap_or_default(),
        loaded_tabs: app.tabs.len(),
        multi_core: app.doc().map_or(false, |d| d.trace.is_multi_core()),
    }
}

/// `_ai_redact_task_names_enabled`: `str(cfg.get("redact_task_names",
/// "false")).lower() in ("1", "true", "yes", "on")`.
pub fn redact_task_names_enabled(app: &BtfApp) -> bool {
    let cfg = read_ai_settings(&app.rc);
    let v = cfg.get("redact_task_names").cloned().unwrap_or_else(|| "false".into());
    matches!(btf_core::compare::pyfmt::lower(&v).as_str(), "1" | "true" | "yes" | "on")
}

/// `_ai_build_context` (Statistics findings for the current scope).
pub fn ai_context(app: &BtfApp) -> AiContext {
    let Some(d) = app.doc() else { return build_context(None, &ViewerState::default()) };
    let vs = ViewerState {
        cursors: d.cursors.clone(),
        stats_range: if app.limit_to_cursors { d.cursor_range().map(|(lo, hi)| (lo, hi, d.cursors.len())) } else { None },
        filters: filter_labels(d),
        selection: d.locked_task.clone(),
        selected_finding: app.analysis_selected(),
        cpu_budget_pct: app.thresholds.cpu_budget_pct,
        task_deadlines_ns: app.thresholds.task_deadlines_ns.clone(),
    };
    build_context(Some(&d.trace), &vs)
}

/// The timeline filters in force, as the AI and Analysis Findings name them.
pub(crate) fn filter_labels(d: &crate::doc::Doc) -> Vec<String> {
    let mut filters = vec![];
    if let Some((mks, label)) = &d.heatmap_filter {
        let label = if label.is_empty() { "tasks" } else { label.as_str() };
        filters.push(format!("Migration: {label} ({})", mks.len()));
    }
    if d.migrated_only {
        filters.push("Task: Migrated only".to_string());
    }
    if !d.core_filter.is_empty() {
        filters.push(format!("Core: {} of {}", d.core_filter.len(), d.trace.core_names.len()));
    }
    filters
}

/// `restore_workspace_ai_case`: show the chat a workspace carries.
pub fn restore_ai_case(app: &mut BtfApp, case: &serde_json::Value) -> bool {
    if app.ai.busy() {
        return false;
    }
    app.ai.undo = None;
    app.ai.session(&app.rc).restore_workspace_ai_case(case)
}

/// Persist `[ai]` keys (`_ai_save_settings_patch`).
fn save_patch(app: &mut BtfApp, patch: &[(String, String)]) {
    for (k, v) in patch {
        app.rc.set("ai", k, v);
    }
    app.rc.flush();
}

/// Run one effect from the session (spawn a request / run tools).
fn drive(p: &mut AiPanel, app: &mut BtfApp, mut eff: Effect) {
    loop {
        match eff {
            Effect::None => return,
            #[cfg(test)]
            Effect::Request(_) if p.replies.is_some() => {
                let (tx, rx) = std::sync::mpsc::channel();
                match p.replies.as_mut().unwrap().pop_front() {
                    Some(reply) => tx.send(reply).unwrap(),
                    None => std::mem::forget(tx),
                }
                p.worker = Some(Worker { rx, cancel: Default::default() });
                p.session.as_mut().unwrap().mark_request_started();
                return;
            }
            Effect::Request(plan) => {
                let mut req = plan.to_request();
                req.base_url = crate::outside::ai_url(req.base_url);
                let (tx, rx) = std::sync::mpsc::channel();
                let cancel: CancelFlag = Arc::new(AtomicBool::new(false));
                let c2 = cancel.clone();
                let ctx = app.egui_ctx.clone();
                std::thread::spawn(move || {
                    let out = client::chat_completion(&req, Some(&c2));
                    let _ = tx.send(out);
                    if let Some(ctx) = ctx {
                        ctx.request_repaint();
                    }
                });
                p.worker = Some(Worker { rx, cancel });
                if let Some(s) = p.session.as_mut() {
                    s.mark_request_started();
                }
                p.stick_bottom = true;
                return;
            }
            Effect::ExecuteTools { batch_id, tools } => {
                let acts = tools.iter().any(|t| t.error.is_empty() && tools::tool_mutates_gui(&t.name));
                if acts {
                    p.keep_undo(app, &batch_id);
                }
                let results = execute_batch(p, app, &tools);
                if let Some(u) = p.undo.as_mut().filter(|_| acts) {
                    u.after(app);
                }
                let host = host_state(app);
                let ctx = ai_context(app);
                let Some(s) = p.session.as_mut() else { return };
                eff = s.apply_tool_results(&batch_id, &results, &host, &ctx);
                p.stick_bottom = true;
            }
            Effect::RunCompare { prompt } => {
                eff = run_compare_template(p, app, &prompt, None, "");
            }
        }
    }
}

fn poll(p: &mut AiPanel, app: &mut BtfApp) {
    let Some(w) = p.worker.as_ref() else { return };
    let res = match w.rx.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(ChatError::Failed {
            message: "AI worker stopped unexpectedly".into(),
            http_code: 0,
            http_detail: String::new(),
        }),
    };
    p.worker = None;
    let host = host_state(app);
    let ctx = ai_context(app);
    let Some(s) = p.session.as_mut() else { return };
    match res {
        Ok(turn) => {
            let eff = s.on_ok(&turn, &host, &ctx);
            drive(p, app, eff);
        }
        Err(ChatError::Cancelled) => s.on_cancelled(),
        Err(e) => {
            let msg = e.message();
            app.status(format!("AI: {}", msg.split('\n').next().unwrap_or("").chars().take(200).collect::<String>()), 6000);
            s.on_err(&msg, &host, &ctx);
        }
    }
    // BTF_VIEWER_TEST_AI_EV_FOLDS=all | ID[,ID…] — open Evidence folds once
    // the card exists (`all` = the ⊞ Expand all button).
    if let (Ok(v), Some(s)) = (std::env::var("BTF_VIEWER_TEST_AI_EV_FOLDS"), p.session.as_mut()) {
        if s.evidence.evidence_md.is_some() && s.open_ev_folds.is_empty() {
            for id in v.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                let id = if id == "all" { btf_core::ai::evidence::EVIDENCE_SUBFOLDS_ALL } else { id };
                s.toggle_ev_fold(true, id);
            }
        }
    }
    p.stick_bottom = true;
}

// ---------------------------------------------------------------- tools

/// `_apply_tool_batch`: the window runs the viewer tools first, then the
/// panel answers the export tools itself. The results are in card order.
pub(crate) fn execute_batch(p: &mut AiPanel, app: &mut BtfApp, calls: &[ToolCard]) -> Vec<Value> {
    let host_calls: Vec<ToolCard> = calls.iter().filter(|c| !tools::is_export_tool(&c.name)).cloned().collect();
    let mut host_results = if host_calls.is_empty() { vec![] } else { execute_tools(app, &host_calls) }.into_iter();
    calls
        .iter()
        .map(|c| {
            if tools::is_export_tool(&c.name) {
                export_ai_report(p, app, &c.name, &c.arguments)
            } else {
                host_results.next().unwrap_or_else(|| tool_result_payload(false, "missing tool result"))
            }
        })
        .collect()
}

/// `_ai_gui_state_for_report`: the window's state as a report shows it.
fn gui_state_for_report(app: &BtfApp, ctx: &AiContext) -> Value {
    let d = app.doc();
    json!({
        "file": d.map_or("", |d| d.path.as_str()),
        "span": ctx.span,
        "cores": ctx.cores.map_or_else(|| json!(""), |n| json!(n)),
        "scope": ctx.scope,
        "findings": ctx.findings_text,
        "cursors": d.map_or(&[][..], |d| &d.cursors),
        "highlight": d.and_then(|d| d.locked_task.as_deref()).unwrap_or(""),
        "view_mode": if d.is_some_and(|d| d.core_view) { "core" } else { "task" },
        "orientation": if d.is_some_and(|d| d.vertical) { "vertical" } else { "horizontal" },
        "annotations": d.map_or(&[][..], |d| &d.annotations).iter().map(|a| json!({"time": a.ns, "note": a.label})).collect::<Vec<_>>(),
    })
}

/// `datetime.now().isoformat()`: no fraction when the microseconds are 0.
fn isoformat(t: chrono::DateTime<chrono::Local>) -> String {
    let fraction = if t.timestamp_subsec_micros() == 0 { "" } else { "%.6f" };
    t.format(&format!("%Y-%m-%dT%H:%M:%S{fraction}")).to_string()
}

/// `_export_ai_report` (`export_report` / `export_investigation`): asks
/// where to save the conversation and writes it.
fn export_ai_report(p: &mut AiPanel, app: &mut BtfApp, name: &str, args: &Value) -> Value {
    let ctx = ai_context(app);
    let gui = gui_state_for_report(app, &ctx);
    let now = chrono::Local::now();
    let s = p.session(&app.rc);
    let file = report::prepare_export(name, args, &report::ExportInput {
        entries: &s.entries,
        busy: s.busy,
        gui: Ok(&gui),
        findings_text: &ctx.findings_text,
        evidence_payload: s.evidence.payload.as_ref(),
        investigation_plan: s.investigation_plan.as_ref(),
        response_language: "",
        file_stamp: &now.format("%Y%m%d-%H%M%S").to_string(),
        timestamp: &isoformat(now),
        font_family: crate::fonts::family_names().0,
    });
    let mut file = match file {
        Ok(f) => f,
        Err(result) => return result,
    };
    if let Some(plan) = file.investigation_plan.take() {
        s.investigation_plan = Some(plan);
    }
    let chosen = ask_export_path(p, &file);
    let done = report::finish_export(&file, chosen.as_deref(), report::write_export_file);
    if let Some(status) = &done.status {
        p.session(&app.rc).set_status(status, false);
    }
    done.result
}

fn ask_export_path(p: &AiPanel, file: &ExportFile) -> Option<String> {
    #[cfg(test)]
    if let Some(answer) = p.save_as {
        return answer(file);
    }
    let _ = p;
    let (kind, patterns) = file.filters.first()?;
    let exts: Vec<&str> = patterns.iter().map(|x| x.trim_start_matches("*.")).collect();
    crate::export_host::ask_save(&file.dialog_title, &file.start_name, (kind, &exts)).map(|p| p.to_string_lossy().into_owned())
}

/// `_ai_execute_tools`: run validated viewer tools (undo snapshot first).
pub fn execute_tools(app: &mut BtfApp, calls: &[ToolCard]) -> Vec<Value> {
    if calls.iter().any(|c| tools::tool_mutates_gui(&c.name)) {
        if let Some(d) = app.doc_mut() {
            d.push_undo();
        }
    }
    let mut ctx: Option<AiContext> = None;
    calls
        .iter()
        .map(|c| {
            if !c.error.is_empty() {
                return tool_result_payload(false, &c.error);
            }
            let norm = match tools::validate_tool_call(&c.name, &c.arguments) {
                Ok(v) => v,
                Err(e) => return tool_result_payload(false, &e),
            };
            let r = match query_tool(app, &c.name, &norm, &mut ctx) {
                Some(r) => r,
                None => dispatch_one(app, &c.name, &norm, &mut ctx),
            };
            if tools::tool_mutates_gui(&c.name) {
                // Python asks the Statistics panel again on every call: the
                // findings follow the cursors a tool just moved.
                ctx = None;
            }
            host::wrap_result(r)
        })
        .collect()
}

/// `[ai]` keys of the settings file, written without a flush like Python's
/// `self._settings.set("ai", key, value, flush=False)`.
pub(crate) struct RcAi<'a>(pub &'a mut Rc);

impl host::AiSettings for RcAi<'_> {
    fn get(&self, key: &str) -> String {
        self.0.get("ai", key)
    }
    fn set(&mut self, key: &str, value: &str) {
        self.0.set("ai", key, value);
    }
}

/// The query tools of `_ai_dispatch_one` (everything that answers from the
/// trace, the findings or the stores): run by `btf_core`, then the window
/// follows what the tool did. `None` for a viewer action.
fn query_tool(app: &mut BtfApp, name: &str, norm: &Value, ctx: &mut Option<AiContext>) -> Option<Result<Value, String>> {
    // `dispatch_one` runs these; no need to work out the findings first.
    let view_action = tools::tool_mutates_gui(name) && name != "bookmark_finding";
    if view_action || matches!(name, "query_raw_metric" | "search_timeline") {
        return None;
    }
    let active = app.active;
    app.doc()?;
    let c = ctx.get_or_insert_with(|| ai_context(app));
    let traces: Vec<Arc<btf_core::BtfTrace>> = app.tabs.iter().map(|t| t.doc.trace.clone()).collect();
    let tabs: Vec<host::TabRef> = app
        .tabs
        .iter()
        .zip(&traces)
        .enumerate()
        .map(|(i, (t, trace))| host::TabRef {
            name: if t.doc.path.is_empty() { format!("Tab {}", i + 1) } else { btf_core::io::trace_display_name(&t.doc.path) },
            trace,
            cursor_range: (t.doc.cursors.len() >= 2)
                .then(|| (*t.doc.cursors.iter().min().unwrap(), *t.doc.cursors.iter().max().unwrap())),
        })
        .collect();
    let d = &app.tabs[active].doc;
    let stats_range = if app.limit_to_cursors { d.cursor_range() } else { None };
    let cursor_range = tabs[active].cursor_range;
    let annotations: Vec<(i64, String)> = d.annotations.iter().map(|m| (m.ns, m.label.clone())).collect();
    let deadlines = app.thresholds.task_deadlines_ns.clone();
    let mut stores = std::mem::take(&mut app.ai_stores);
    let mut settings = RcAi(&mut app.rc);
    let mut h = host::ToolHost {
        trace: &traces[active],
        findings: &c.findings,
        findings_text: &c.findings_text,
        stats_range,
        cursor_range,
        annotations,
        tabs,
        task_deadlines_ns: &deadlines,
        settings: &mut settings,
        stores: &mut stores,
        effects: vec![],
    };
    let r = host::dispatch(name, norm, &mut h);
    let effects = std::mem::take(&mut h.effects);
    drop(h);
    app.ai_stores = stores;
    for e in effects {
        match e {
            host::Effect::Jump(ns) => {
                if let Some(d) = app.doc_mut() {
                    d.jump_to(ns as f64);
                }
            }
            host::Effect::Annotate(ns, note) => {
                if let Some(d) = app.doc_mut() {
                    add_annotation(d, ns, note);
                }
            }
            host::Effect::OpenCompare(a, b) => app.compare.open_with(Some(a), Some(b), app.tabs.len()),
        }
    }
    r
}

/// `_add_annotation_with_note(ns, note, show_marks_panel=False, push_undo=False)`.
fn add_annotation(d: &mut crate::doc::Doc, ns: i64, note: String) {
    let id = d.next_mark_id;
    d.next_mark_id += 1;
    d.annotations.push(crate::doc::Mark { id, ns, label: note, bookmark: false });
    d.annotations.sort_by_key(|m| m.ns);
}

fn arg_str(a: &Value, k: &str) -> String {
    aicore::get_str(a, k)
}

/// `_ai_zoom_to_range`: 5 % padding, clamped to the trace.
pub(crate) fn zoom_padded(app: &mut BtfApp, a: f64, b: f64) {
    let Some(d) = app.doc_mut() else { return };
    let (lo, hi) = (time_from(a.min(b)), time_from(a.max(b)));
    if lo == hi {
        return;
    }
    let pad = 1.max(((hi - lo).max(1) as f64 * 0.05) as i64);
    let (lo, hi) = ((lo - pad).max(d.trace.time_min), (hi + pad).min(d.trace.time_max));
    if lo < hi {
        d.zoom_to_range(lo as f64, hi as f64);
    }
}

/// `_ai_highlight_task`: lock a task row, or show a core in Core View.
pub(crate) fn highlight(app: &mut BtfApp, key: &str) {
    let Some(d) = app.doc_mut() else { return };
    let key = key.trim();
    if key.is_empty() {
        d.locked_task = None;
        d.locked_segment = None;
        return;
    }
    let mut cands: Vec<String> = d.trace.tasks.clone();
    cands.extend(d.trace.seg_map_by_merge_key.keys().cloned());
    if let Some(resolved) = exec_trace::resolve_task_key(key, &cands) {
        let mk = btf_core::names::task_merge_key(&resolved);
        d.locked_task = Some(mk.clone());
        d.locked_segment = None;
        d.show_task_row(&mk, RevealHow::IfCut);
        return;
    }
    let Some(core) = tools::resolve_core_key(key, &d.trace.core_names) else { return };
    if !d.core_view {
        app.set_view_mode(true);
    }
    let Some(d) = app.doc_mut() else { return };
    d.locked_task = None;
    d.locked_segment = None;
    d.expanded_cores.insert(core.clone());
    d.cpu_collapsed.remove(&core);
    d.reveal = Some(Reveal::Task { mk: core.clone(), core: Some(core) });
    d.reveal_how = RevealHow::IfCut;
}

pub(crate) fn open_stats_section(app: &mut BtfApp, section: &str) -> String {
    let sid = tools::resolve_stats_section_id(section);
    let target = if sid.is_empty() { section.trim().to_string() } else { sid.clone() };
    if !target.is_empty() {
        app.right_tab = RightTab::Stats;
        app.stats.scroll_to_section(&target);
    }
    target
}

fn dispatch_one(app: &mut BtfApp, name: &str, a: &Value, ctx: &mut Option<AiContext>) -> Result<Value, String> {
    if app.doc().is_none() {
        return Err("No trace loaded".into());
    }
    let max_c = app.cfg.max_cursors.max(1);
    let s = |v: String| Ok(Value::String(v));
    match name {
        "set_cursors" => {
            let times: Vec<i64> = a["timestamps"]
                .as_array()
                .map(|v| v.iter().filter_map(|t| t.as_f64().map(time_from)).collect())
                .unwrap_or_default();
            let times: Vec<i64> = times.into_iter().take(max_c).collect();
            let d = app.doc_mut().unwrap();
            d.cursors.clear();
            for &t in &times {
                d.cursors.push(t);
            }
            s(format!("Placed {} cursor(s)", times.len()))
        }
        "zoom_to_range" => {
            let (lo, hi) = (a["start_time"].as_f64().unwrap_or(0.0), a["end_time"].as_f64().unwrap_or(0.0));
            zoom_padded(app, lo, hi);
            s("Zoomed to range".into())
        }
        "highlight_task" => {
            let key = arg_str(a, "task_name_or_id");
            highlight(app, &key);
            s(if key.is_empty() { "Cleared highlight".into() } else { format!("Highlighted {key}") })
        }
        "set_view_mode" => {
            let mode = arg_str(a, "mode");
            app.set_view_mode(mode == "core");
            match a["orientation"].as_str() {
                Some("horizontal") => app.set_vertical(false),
                Some("vertical") => app.set_vertical(true),
                _ => {}
            }
            s(format!("View mode {mode}"))
        }
        "open_corridor_inspector" => {
            let cores = app.doc().unwrap().trace.core_names.clone();
            let (sr, dr) = (arg_str(a, "core_from"), arg_str(a, "core_to"));
            let src = tools::resolve_core_key(&sr, &cores).unwrap_or(sr);
            let dst = tools::resolve_core_key(&dr, &cores).unwrap_or(dr);
            if !src.is_empty() && !dst.is_empty() {
                app.open_pair_inspector(&src, &dst, false, false);
            } else {
                app.open_inspector("heatmap");
            }
            s("Opened corridor inspector".into())
        }
        "open_statistics_section" => {
            let section = {
                let v = arg_str(a, "section");
                if v.is_empty() { arg_str(a, "section_id") } else { v }
            };
            let section = section.trim().to_string();
            let sid = tools::resolve_stats_section_id(&section);
            open_stats_section(app, &section);
            if !sid.is_empty() {
                s(format!("Opened Statistics section “{}”", tools::stats_section_title(&sid)))
            } else if !section.is_empty() {
                s(format!("Opened Statistics (could not match section “{section}”)"))
            } else {
                s("Opened Statistics".into())
            }
        }
        "add_annotation" => {
            let ns = time_from(a["time"].as_f64().unwrap_or(0.0));
            let note = arg_str(a, "note");
            let d = app.doc_mut().unwrap();
            d.jump_to(ns as f64);
            if d.annotations.iter().any(|m| m.ns == ns && m.label == note) {
                return s(format!("Annotation already at {ns}"));
            }
            add_annotation(d, ns, note);
            s(format!("Annotated {ns}"))
        }
        "query_raw_metric" => {
            let (lo, hi) = match app.doc().and_then(|d| if app.limit_to_cursors { d.cursor_range() } else { None }) {
                Some((lo, hi)) => (Some(lo), Some(hi)),
                None => (None, None),
            };
            let text = ctx.get_or_insert_with(|| ai_context(app)).findings_text.clone();
            let d = app.doc().unwrap();
            Ok(exec_trace::query_raw_metric(&d.trace, &arg_str(a, "task"), &arg_str(a, "metric"), lo, hi, &text))
        }
        "clear_marks" => {
            let what = {
                let w = arg_str(a, "what").trim().to_lowercase();
                if w.is_empty() { "all".to_string() } else { w }
            };
            let d = app.doc_mut().unwrap();
            let mut cleared = vec![];
            if matches!(what.as_str(), "cursors" | "all" | "everything") {
                d.cursors.clear();
                cleared.push("cursors");
            }
            if matches!(what.as_str(), "annotations" | "all" | "everything") {
                d.annotations.clear();
                cleared.push("annotations");
            }
            if matches!(what.as_str(), "bookmarks" | "everything") {
                d.bookmarks.clear();
                cleared.push("bookmarks");
            }
            s(format!("Cleared {}", if cleared.is_empty() { what.clone() } else { cleared.join(", ") }))
        }
        "reset_view" => {
            if let Some(d) = app.doc_mut() {
                d.zoom_fit();
            }
            highlight(app, "");
            s("Reset view to full trace".into())
        }
        "search_timeline" => {
            let d = app.doc().unwrap();
            let anns: Vec<(i64, String)> = d.annotations.iter().map(|m| (m.ns, m.label.clone())).collect();
            let mode = {
                let m = arg_str(a, "mode");
                if m.is_empty() { "contains".into() } else { m }
            };
            Ok(exec_trace::search_timeline_hits(&d.trace, &arg_str(a, "query"), &mode, &anns))
        }
        other => Err(format!("unknown tool {other}")),
    }
}

// ---------------------------------------------------------------- links

/// Four-pointed star (fan from the centre: the outline is star-shaped).
fn star(mesh: &mut egui::Mesh, c: egui::Pos2, r: f32, col: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, col);
    for k in 0..8 {
        let a = std::f32::consts::FRAC_PI_4 * k as f32 - std::f32::consts::FRAC_PI_2;
        let rr = if k % 2 == 0 { r } else { r * 0.3 };
        mesh.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * rr, col);
    }
    for k in 0..8u32 {
        mesh.add_triangle(base, base + 1 + k, base + 1 + (k + 1) % 8);
    }
}

/// The ✨ emoji: one large and two small gold stars inside *r*.
fn paint_sparkle(painter: &egui::Painter, r: egui::Rect) {
    let (gold, light) = (hex(0xf5b82e), hex(0xffd75e));
    let s = r.width().min(r.height());
    let mut mesh = egui::Mesh::default();
    star(&mut mesh, r.min + egui::vec2(s * 0.42, s * 0.58), s * 0.40, gold);
    star(&mut mesh, r.min + egui::vec2(s * 0.80, s * 0.22), s * 0.20, light);
    star(&mut mesh, r.min + egui::vec2(s * 0.84, s * 0.80), s * 0.14, light);
    painter.add(egui::Shape::mesh(mesh));
}

/// `_save_user_knowledge`: asks what to call the finding shown.
fn save_knowledge(p: &mut AiPanel) {
    let entry = knowledge::entry_of(p.session.as_ref().and_then(|s| s.evidence.payload.as_ref()));
    let label = entry["issue"].as_str().unwrap_or_default().to_string();
    p.knowledge = Some((entry, label));
}

fn handle_link(p: &mut AiPanel, app: &mut BtfApp, link: Link) {
    match link {
        Link::Url(u) => {
            let _ = crate::outside::open(&u);
        }
        Link::Jump(v) => {
            // `_ai_jump_time_unit`: jump + "AI jump:T" annotation.
            let ns = time_from(v);
            let note = if v.fract() == 0.0 { format!("AI jump:{ns}") } else { format!("AI jump:{v}") };
            if let Some(d) = app.doc_mut() {
                d.jump_to(ns as f64);
                d.ensure_annotation(ns, &note);
            }
            app.record_evidence(ns, "", "AI evidence");
        }
        Link::Range(a, b) => {
            // `_ai_zoom_range_unit` → `_on_explore_range`.
            let max = app.cfg.max_cursors;
            if let Some(d) = app.doc_mut() {
                let (lo, hi) = (time_from(a.min(b)), time_from(a.max(b)));
                d.ensure_annotation(lo, &format!("AI range:{}/{}", a as i64, b as i64));
                let hi = hi.max(lo + 1);
                d.cursors.clear();
                d.add_cursor(lo, max);
                d.add_cursor(hi, max);
                let pad = ((hi - lo) as f64 * 0.05).max(1.0);
                let (tmin, tmax) = (d.trace.time_min as f64, d.trace.time_max as f64);
                d.zoom_to_range((lo as f64 - pad).max(tmin), (hi as f64 + pad).min(tmax));
            }
        }
        Link::Highlight(n) => highlight(app, &n),
        Link::Stats(sid) => {
            open_stats_section(app, &sid);
        }
        Link::Fold { open, id } => {
            if let Some(s) = p.session.as_mut() {
                s.toggle_ev_fold(open, &id);
            }
            p.stick_bottom = false;
        }
        Link::Next { action, index } => {
            let host = host_state(app);
            let ctx = ai_context(app);
            if let Some(s) = p.session.as_mut() {
                let eff = s.run_next_step(&action, index, &host, &ctx);
                drive(p, app, eff);
            }
        }
        Link::SaveKnowledge => save_knowledge(p),
        Link::Diagram(source) => p.diagram = Some(crate::ai_diagram::Zoom::new(source)),
        Link::Undo(batch) => {
            if let Some(u) = p.undo.take_if(|u| u.batches.contains(&batch)) {
                if let Some(s) = p.session.as_mut() {
                    s.mark_undone(&u.batches);
                }
                u.restore(app);
            }
        }
        Link::Context(i) => {
            let s = p.session.as_ref();
            match s.and_then(|s| s.entries.get(i)).and_then(|e| e.request_context.as_ref()) {
                Some(ctx) => p.ctx_box = Some(format_request_context_text(ctx)),
                None => {
                    if let Some(s) = p.session.as_mut() {
                        s.status = ui_model::ui_str("request_context_missing_note").to_string();
                        s.status_is_error = false;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
impl AiPanel {
    pub(crate) fn asks_recipe_name(&self) -> bool {
        self.recipe_name.is_some()
    }
}

/// Asks the model, which answers with `replies`.
#[cfg(test)]
pub(crate) fn test_ask(app: &mut BtfApp, question: &str, replies: Vec<Result<ChatTurn, ChatError>>) {
    let mut p = std::mem::take(&mut app.ai);
    let (host, ctx) = (host_state(app), ai_context(app));
    p.replies = Some(replies.into());
    let eff = p.session(&app.rc).ask(question, &host, &ctx);
    drive(&mut p, app, eff);
    app.ai = p;
}

/// The model goes on after the last reply of `test_ask`.
#[cfg(test)]
pub(crate) fn test_go_on(p: &mut AiPanel, replies: Vec<Result<ChatTurn, ChatError>>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut replies = std::collections::VecDeque::from(replies);
    tx.send(replies.pop_front().unwrap()).unwrap();
    p.replies = Some(replies);
    p.worker = Some(Worker { rx, cancel: Default::default() });
}

/// A click on a link of the conversation.
#[cfg(test)]
pub(crate) fn test_link(app: &mut BtfApp, href: &str) {
    let mut p = std::mem::take(&mut app.ai);
    handle_link(&mut p, app, ai_markdown::parse_href(href).expect("a known link"));
    app.ai = p;
}

/// `format_request_context_text`.
fn format_request_context_text(ctx: &Value) -> String {
    let pick = |k: &str| -> String {
        match ctx.get(k) {
            None | Some(Value::Null) => String::new(),
            Some(v) => aicore::pyjson::py_str(v),
        }
    };
    let or = |s: String| if s.is_empty() { "—".to_string() } else { s };
    let filters = ctx["filters"]
        .as_array()
        .filter(|a| !a.is_empty())
        .map(|a| a.iter().map(aicore::pyjson::py_str).collect::<Vec<_>>().join(" · "))
        .unwrap_or_else(|| "None".into());
    let mut lines = vec![
        format!("Mode: {}", or(pick("mode"))),
        format!("Language: {}", or(pick("language"))),
        format!("Scope: {}", or(pick("scope"))),
        format!("Filters: {filters}"),
        format!("Findings: {}", if ctx.get("finding_count").map_or(true, Value::is_null) { "—".into() } else { pick("finding_count") }),
        format!("Trace unit: {}", or(pick("trace_time_unit"))),
        format!("Privacy: {}", or(pick("privacy"))),
        format!("Endpoint: {}", or(pick("endpoint"))),
        format!("Template: {}", or(pick("template"))),
    ];
    let summary = pick("summary");
    if !summary.is_empty() {
        lines.push(format!("Investigation summary:\n{summary}"));
    }
    lines.join("\n")
}

// ---------------------------------------------------------------- UI

pub fn show(ui: &mut Ui, app: &mut BtfApp) {
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    page(&mut p, ui, app);
    dialogs(&mut p, ui, app);
    app.ai = p;
}

/// Takes in what the model answered. Once per frame, whichever page is shown:
/// a tool of the model can open another one.
pub fn tick(app: &mut BtfApp, ctx: &egui::Context) {
    if app.ai.worker.is_none() {
        return;
    }
    let mut p = std::mem::take(&mut app.ai);
    poll(&mut p, app);
    if p.worker.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    } else {
        app.settle = 3;
    }
    app.ai = p;
}

fn page(p: &mut AiPanel, ui: &mut Ui, app: &mut BtfApp) {
    let tk = app.tokens();
    let c = chrome(&tk);
    let host = host_state(app);
    let lang = host.language();
    let active = ais::resolve_settings(&host.cfg, None);
    let local = ais::is_local_host(&active.base_url);
    let flag = |k: &str| ais::parse_flag(host.cfg.get(k).map(String::as_str).unwrap_or(""));
    let privacy = ui_model::classify_privacy(local, flag("redact_task_names"), flag("trace_sensitive"));
    let auth = ui_model::auth_status(&active);
    let busy = p.busy();
    let live = !busy && ais::enabled(&host.cfg);
    let mut effect = Effect::None;
    let mut link: Option<Link> = None;
    let undo = p.undoable(app);
    let (px, small) = (body_px(ui), ui_px(ui, 11.0));
    let (line, small_line) = (label_h(ui, px), label_h(ui, small));
    let page = ui.available_rect_before_wrap();
    ui.allocate_rect(page, Sense::hover());
    let area = page.shrink(7.0);
    let (left, w) = (area.left(), area.width());
    let at = |y: f32, h: f32| Rect::from_min_size(Pos2::new(left, y), Vec2::new(w, h));
    let id = ui.scope_id().with("ai");

    // -- header ------------------------------------------------------------
    let mut y = area.top();
    {
        let title = semi(px);
        let mut pill = Pill::new(&c, reg(small), 9.0);
        (pill.fg, pill.hover.0) = (c.muted, c.text);
        let chips = [
            (ui_model::auth_chip_text(&active), "Open Settings → AI to sign in or change the API key"),
            (ui_model::privacy_chip(&privacy), privacy.note),
            (prompt::context_mode_label(host.context_mode()).to_string(), "Context mode — change in Settings → AI"),
        ];
        let mut sizes = vec![Vec2::new(adv(ui, "AI Assistant", &title).ceil(), line)];
        for (text, _) in &chips {
            let tall = match emoji_start(ui, text, small) {
                Some(_) => (small * 1.3125).round().max(small_line),
                None => small_line,
            };
            sizes.push(Vec2::new(pill.width(ui, text, 8.0), tall + 4.0));
        }
        let (rects, h) = flow(area.min, w, 8.0, &sizes);
        text_at(ui, rects[0], "AI Assistant", title, tk.fg);
        for (i, (text, tip)) in chips.iter().enumerate() {
            if pill.show(ui, rects[i + 1], text, true, id.with(("chip", i))).on_hover_text(*tip).clicked() {
                app.open_settings_at("AI");
            }
        }
        y += h + 6.0;
    }

    // -- toolbar -----------------------------------------------------------
    {
        let pill = Pill::new(&c, reg(px), 6.0);
        let tall = (line + 6.0).max(24.0);
        let size = |s: &str| Vec2::new(pill.width(ui, s, 8.0), tall);
        let value = elide_f(ui, &lang, reg(small), 160.0);
        let sizes = [size("Language…"), Vec2::new(adv(ui, &value, &reg(small)).ceil(), small_line), size("Settings…"), size("Clear")];
        let (rects, h) = flow(Pos2::new(left, y), w, 6.0, &sizes);
        let tip = format!("Reply language: {lang}\nPreferred language for assistant replies");
        if pill.show(ui, rects[0], "Language…", true, id.with("language")).on_hover_text(tip).clicked() {
            p.lang_dialog = Some(lang.clone());
        }
        text_at(ui, rects[1], &value, reg(small), c.muted);
        ui.interact(rects[1], id.with("language_value"), Sense::hover()).on_hover_text(&lang);
        if pill.show(ui, rects[2], "Settings…", true, id.with("settings")).on_hover_text("Configure the AI preset, endpoint, and model").clicked() {
            app.open_settings_at("AI");
        }
        if pill.show(ui, rects[3], "Clear", true, id.with("clear")).on_hover_text("Clear replies, usage cost, and current investigation issues").clicked() {
            p.clear_chat();
        }
        y += h + 6.0;
    }

    // -- from the bottom: sign-in row, status row, question box --------------
    let forced = p.session.as_ref().map_or(false, |s| s.auth_forced);
    let mut bottom = area.bottom();
    if auth.needs_auth || forced {
        let tall = line + 14.0;
        let signin = aicore::spec_map_str("preset_signin_labels", &active.preset).unwrap_or("Open provider sign-in…");
        let url = aicore::spec_map_str("preset_key_urls", &active.preset).unwrap_or("");
        let mut x = left;
        let mut button = |ui: &mut Ui, s: &str| {
            let r = Rect::from_min_size(Pos2::new(x, bottom - tall), Vec2::new(btn_w(ui, px, s), tall));
            x = r.right() + 6.0;
            qbtn_at(ui, &tk, px, r, s, true, id.with(("sign_in", s)))
        };
        if (auth.mode == "browser" || !url.is_empty()) && button(ui, signin).on_hover_text("Open the provider sign-in page").clicked() && !url.is_empty() {
            let _ = crate::outside::open(url);
        }
        if button(ui, "Settings…").clicked() {
            app.open_settings_at("AI");
        }
        bottom -= tall + 6.0;
    }
    {
        let (status, err, usage, tip) = p
            .session
            .as_ref()
            .map(|s| (s.status.clone(), s.status_is_error, ui_model::context_usage_status(&s.cost, host.context_mode()), s.cost.tooltip()))
            .unwrap_or_default();
        let row = at(bottom - small_line - 2.0, small_line + 2.0);
        ui.painter().rect_filled(row.with_max_y(row.top() + 1.0), 0.0, c.border);
        let text = row.with_min_y(row.top() + 2.0);
        let uw = adv(ui, &usage, &reg(small)).ceil();
        let r = text.with_min_x(text.right() - uw);
        // It can be selected to copy it.
        let galley = ui.painter().layout_no_wrap(usage, reg(small), c.muted);
        let top = qt_fm_row(ui, r, &reg(small)).top();
        ui.put(Rect::from_min_size(Pos2::new(r.left(), top), galley.size()), egui::Label::new(galley).selectable(true)).on_hover_text(&tip);
        let first = status.split('\n').next().unwrap_or_default();
        let shown = elide_f(ui, first, reg(small), (r.left() - 8.0 - left).max(0.0));
        let said = text_at(ui, text, &shown, reg(small), if err { tk.sem_err } else { tk.fg_dim });
        if shown != status {
            ui.interact(said, id.with("status"), Sense::hover()).on_hover_text(&status);
        }
        bottom = row.top() - 6.0;
    }

    // -- above the conversation ----------------------------------------------
    let guide = p.session.as_ref().map(|s| s.guide(&host)).unwrap_or_default();
    if p.session.as_ref().is_some_and(|s| s.nb_collab.is_some()) {
        let mut b = ui.new_child(egui::UiBuilder::new().id_salt("ai_collab").max_rect(area.with_min_y(y)).layout(Layout::top_down(Align::Min)));
        nb_collab_banner(p, &mut b, &c, &tk);
        y += b.min_rect().height() + 6.0;
    }
    let mut parts = 0;
    let mut next = |y: &mut f32, h: f32| {
        parts += 1;
        let r = at(*y + if parts > 1 { 4.0 } else { 0.0 }, h);
        *y = r.bottom();
        r
    };
    if guide.start {
        let mut pill = Pill::new(&c, semi(px), 6.0);
        (pill.fg, pill.fill, pill.border.1) = if busy { (hex(0xbbbbbb), hex(0x555555), hex(0x555555)) } else { (Color32::WHITE, hex(0x2a6fb2), hex(0x1a5a9a)) };
        pill.hover = (Color32::WHITE, hex(0x1a5a9a), hex(0x1a5a9a));
        let bw = pill.width(ui, "Start Investigation", 10.0);
        let r = next(&mut y, (line + 10.0).max(24.0));
        let tip = "Triage findings, scope the top issue, gather evidence, and verify the cause.";
        if pill.show(ui, r.with_max_x(left + bw), "Start Investigation", !busy, id.with("start")).on_hover_text(tip).clicked() {
            let ctx = ai_context(app);
            effect = p.session.as_mut().unwrap().start_investigation(&host, &ctx);
        }
    }
    let note = |ui: &mut Ui, y: &mut f32, next: &mut dyn FnMut(&mut f32, f32) -> Rect, s: &str, px: f32, color: Color32, look: Option<(Color32, Color32, f32)>| {
        let pad = if look.is_some() { Vec2::new(7.0 + indent(ui, &reg(px)), 5.0) } else { Vec2::ZERO };
        let g = wrap_galley(ui, s, reg(px), color, w - pad.x - if look.is_some() { 7.0 } else { 0.0 }, 0.0);
        let r = next(y, g.size().y.round() + 2.0 * pad.y);
        if let Some((fill, border, radius)) = look {
            ui.painter().rect(r.shrink(0.5), radius, fill, Stroke::new(1.0, border), StrokeKind::Middle);
        }
        paint_wrapped(ui, r.min + pad, g, px, color);
    };
    if !guide.issue.is_empty() {
        note(ui, &mut y, &mut next, &guide.issue, ui_px(ui, 12.0), c.text, Some((Color32::TRANSPARENT, c.border, 5.5)));
    }
    if guide.verify {
        note(ui, &mut y, &mut next, ui_model::ui_str("verify_hint"), small, c.muted, None);
    }
    if guide.estimate {
        let look = (hex(0x2a2418), hex(0xc9a227), 0.0);
        note(ui, &mut y, &mut next, ui_model::ui_str("estimate_banner"), small, hex(0xe6d48a), Some(look));
    }
    y += 6.0;

    // -- under the conversation, measured first --------------------------------
    let questions = {
        let has_finding = p.has_finding(app);
        let s = p.session.as_ref().unwrap();
        let mut items: Vec<_> = s.visible_template_ids(&host, has_finding).iter().filter_map(|t| aicore::template_by_id(t)).map(|t| (t.id, t.label, t.prompt)).collect();
        items.push(("", "More…", "Uses Analysis Findings for the current Statistics scope. Configure the endpoint in Settings → AI."));
        Questions { items, suggested: s.suggested_primary_template_id(&host, has_finding), live }
    };
    let questions_h = questions.place(ui, &c, Pos2::ZERO, w).1;
    let plan_line = p.session.as_ref().map(|s| s.plan_status(&lang)).unwrap_or_default();
    let plan_h = if plan_line.is_empty() { 0.0 } else { small_line + 2.0 + 6.0 };
    let one_core = (live && !host.multi_core).then(|| wrap_galley(ui, ONE_CORE, reg(small), hex(0xb08900), w - 4.0 - indent(ui, &reg(small)), 0.0));
    let one_core_h = one_core.as_ref().map_or(0.0, |g| g.size().y.round() + 6.0);
    // An answer that was stopped has no "Tool usage" card for the link.
    let undo_batch = undo.clone().filter(|batch| {
        let (_, meta) = ui_model::plan_query_blocks(&p.session.as_ref().unwrap().entries);
        !busy && !meta.values().any(|m| m.batch_ids.contains(batch))
    });
    let undo_h = if undo_batch.is_some() { line + 14.0 + 6.0 } else { 0.0 };
    let under = plan_h + 6.0 + questions_h + one_core_h + undo_h;

    // The question box keeps its height; the handle above it changes it.
    let most = bottom - y - under - 82.0 - 8.0;
    let mut box_h = p.split.unwrap_or_else(|| split_bottom(&host.cfg)).min(most.max(64.0));
    let handle = at(bottom - box_h - 8.0, 8.0);
    let grip = ui.interact(handle, id.with("split"), Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
    if let Some(m) = grip.interact_pointer_pos().filter(|_| grip.dragged()) {
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(m);
        let off = p.split_from.get_or_insert(from.y - handle.top());
        box_h = (bottom - (m.y - *off) - 8.0).round().min(most).max(64.0);
        p.split = Some(box_h);
        ui.ctx().request_repaint();
    }
    if grip.drag_stopped() {
        p.split_from = None;
        save_patch(app, &[("split_bottom".into(), format!("{}", box_h.clamp(SPLIT_MIN, SPLIT_MAX) as i64))]);
    }
    let handle = at(bottom - box_h - 8.0, 8.0);
    #[cfg(test)]
    {
        p.handle_at = Some(handle.center());
    }
    let hot = grip.hovered() || grip.dragged();
    ui.painter().rect_filled(Rect::from_min_size(handle.min + Vec2::new(0.0, 4.0), Vec2::new(w, 1.0)), 0.0, if hot { hex(0x6688CC) } else { crate::stats_panel::sep_color(tk.dark) });

    // -- conversation ------------------------------------------------------
    let frame = at(y, (handle.top() - under - y).max(82.0));
    ui.painter().rect(frame.shrink(0.5), 8.5, c.panel, Stroke::new(1.0, c.border), StrokeKind::Middle);
    let n_entries = p.session.as_ref().map_or(0, |s| s.entries.len());
    {
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("ai_conversation").max_rect(frame.shrink(1.0)).layout(Layout::top_down(Align::Min)));
        let ui = &mut ui;
        ui.set_clip_rect(frame.shrink(1.0).intersect(ui.clip_rect()));
        let mut sa = egui::ScrollArea::vertical().id_salt("ai_log").auto_shrink([false, false]);
        if n_entries != p.last_entry_count || p.stick_bottom {
            sa = sa.stick_to_bottom(true);
        }
        // Beside the first page the bar has no color of its own.
        let bars = Tokens { sb_bg: if n_entries == 0 { c.panel } else { tk.sb_bg }, ..tk };
        let log = crate::notebook_dialog::qt_scroll_in(ui, &bars, |ui, look| sa.show(ui, |ui| {
            ui.set_style(look);
            if n_entries == 0 {
                if let Some(e) = intent_landing(ui, app, &c) {
                    let ctx = ai_context(app);
                    effect = p.session.as_mut().unwrap().query_template(&e, "", "", &host, &ctx);
                }
                return;
            }
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                link = log_entries(ui, p, &tk, &lang, undo.as_deref());
            });
        }));
        if let Some(question) = crate::ai_log_menu::show(ui, log.inner_rect, p, app, &lang, n_entries > 0) {
            let (host, ctx) = (host_state(app), ai_context(app));
            effect = p.session.as_mut().unwrap().ask(&question, &host, &ctx);
        }
    }
    if n_entries != p.last_entry_count {
        p.last_entry_count = n_entries;
        ui.ctx().request_repaint();
    } else {
        p.stick_bottom = false;
    }

    // -- plan, questions, notes ----------------------------------------------
    let mut y = frame.bottom() + 6.0;
    if !plan_line.is_empty() {
        let r = at(y, small_line + 2.0);
        let from = indent(ui, &reg(small));
        text_at(ui, r.with_min_x(left + from), &elide_f(ui, &plan_line, reg(small), w - from), reg(small), c.muted);
        y += plan_h;
    }
    for (r, (tid, text, tip)) in questions.place(ui, &c, Pos2::new(left, y), w).0.into_iter().zip(&questions.items) {
        let resp = questions.pill(ui, &c, tid).show(ui, r, text, live || tid.is_empty(), id.with(("question", *tid))).on_hover_text(*tip);
        if !tid.is_empty() {
            if resp.clicked() {
                let ctx = ai_context(app);
                effect = p.session.as_mut().unwrap().query_template(tid, "", "", &host, &ctx);
            }
            continue;
        }
        // Test hook: BTF_VIEWER_TEST_AI_MORE=1 holds the menu open.
        if std::env::var_os("BTF_VIEWER_TEST_AI_MORE").is_some() {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        }
        let look = egui::Frame::new().fill(c.panel).stroke(Stroke::new(1.0, c.border)).corner_radius(6).inner_margin(4);
        let place = [egui::RectAlign::TOP_END, egui::RectAlign::BOTTOM_END, egui::RectAlign::TOP, egui::RectAlign::LEFT];
        egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_END).align_alternatives(&place).gap(4.0).frame(look).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let Some(pick) = more_menu(ui, app, &c, busy, &host) else { return };
            let ctx = ai_context(app);
            let s = p.session.as_mut().unwrap();
            match pick {
                More::Template(tid) => effect = s.query_template(&tid, "", "", &host, &ctx),
                More::Recipe(r) => effect = s.run_recipe(&r, &host, &ctx),
                More::Save => p.recipe_name = Some("My Investigation".into()),
                More::Knowledge => save_knowledge(p),
            }
            ui.close();
        });
    }
    y += questions_h + 6.0;
    if let Some(g) = one_core {
        paint_wrapped(ui, Pos2::new(left + 2.0 + indent(ui, &reg(small)), y), g, small, hex(0xb08900));
        y += one_core_h;
    }
    if let Some(batch) = undo_batch {
        const TEXT: &str = "Undo last actions";
        let r = Rect::from_min_size(Pos2::new(left, y), Vec2::new(btn_w(ui, px, TEXT), line + 14.0));
        if qbtn_at(ui, &tk, px, r, TEXT, true, id.with("undo")).clicked() {
            link = Some(Link::Undo(batch));
        }
    }

    // -- question box --------------------------------------------------------
    let input_id = egui::Id::unique("ai_input");
    let mut send = false;
    if ui.memory(|m| m.has_focus(input_id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        send = true;
    }
    let rect = at(bottom - box_h, box_h);
    ui.painter().rect(rect.shrink(0.5), 5.5, c.panel, Stroke::new(1.0, c.border), StrokeKind::Middle);
    {
        let look = Tokens { input_bg: c.panel, fg: c.text, ..tk };
        let inner = rect.shrink(1.0);
        let hint = "Ask about this trace… (Enter to send, Shift+Enter for a new line)";
        let s = p.session.as_mut().unwrap();
        plain_text_in(ui, &look, inner.with_max_x(inner.right() - 44.0), &mut s.input, input_id, hint, px);
    }
    // The round button sends, or stops.
    let br = Rect::from_min_size(rect.max - Vec2::splat(34.0), Vec2::splat(28.0));
    let has_text = p.session.as_ref().map_or(false, |s| !s.input.trim().is_empty());
    let enabled = busy || has_text;
    let resp = ui.interact(br, id.with("send"), if enabled { Sense::click() } else { Sense::hover() });
    let (fill, ink) = match (enabled, resp.hovered()) {
        (false, _) => (hex(0x555555), hex(0xaaaaaa)),
        (true, true) => (hex(0x1a5a9a), Color32::WHITE),
        (true, false) => (hex(0x2a6fb2), Color32::WHITE),
    };
    let pa = ui.painter();
    pa.circle_filled(br.center(), 14.0, fill);
    let o = br.center() - Vec2::splat(8.0);
    if busy {
        pa.rect_filled(Rect::from_min_max(o + Vec2::new(5.0, 5.0), o + Vec2::new(11.0, 11.0)), 0.0, ink);
    } else {
        pa.add(egui::Shape::convex_polygon(vec![o + Vec2::new(8.0, 2.5), o + Vec2::new(12.5, 7.5), o + Vec2::new(3.5, 7.5)], ink, Stroke::NONE));
        pa.rect_filled(Rect::from_min_max(o + Vec2::new(6.75, 7.4), o + Vec2::new(9.25, 14.0)), 0.0, ink);
    }
    let resp = resp.on_hover_text(if busy { "Stop the running request" } else { "Send the question (Enter; Shift+Enter for a new line)" });
    if resp.clicked() {
        if busy {
            p.stop();
        } else {
            send = true;
        }
    }
    if send && !busy {
        let ctx = ai_context(app);
        effect = p.session.as_mut().unwrap().send_current(&host, &ctx);
    }

    if let Some(l) = link {
        handle_link(p, app, l);
    }
    if !matches!(effect, Effect::None) {
        // Persist template MRU / usage after any template run.
        if let Some(s) = p.session.as_ref() {
            let patch = s.template_history_patch();
            save_patch(app, &patch);
        }
        drive(p, app, effect);
    } else if let Some(s) = p.session.as_ref() {
        let patch = s.template_history_patch();
        if patch.iter().any(|(k, v)| app.rc.get("ai", k) != *v && !(app.rc.get("ai", k).is_empty() && v.ends_with("[]}") || v.ends_with("{}}"))) {
            save_patch(app, &patch);
        }
    }
}

/// Empty-state landing: Trace / Scope / Filters, prompt, intent chips, hint.
fn intent_landing(ui: &mut Ui, app: &BtfApp, c: &Chrome) -> Option<String> {
    let mut picked = None;
    let (file, scope, filters) = match app.doc() {
        Some(d) => {
            let mut f = vec![];
            if let Some((mks, label)) = &d.heatmap_filter {
                f.push(format!("Migration: {} ({})", if label.is_empty() { "tasks" } else { label }, mks.len()));
            }
            if d.migrated_only {
                f.push("Task: Migrated only".into());
            }
            if !d.core_filter.is_empty() {
                f.push(format!("Core: {} of {}", d.core_filter.len(), d.trace.core_names.len()));
            }
            let scope = match (app.limit_to_cursors, d.cursor_range()) {
                (true, Some(_)) => format!(" (C1–C{})", d.cursors.len()),
                _ => "full trace".into(),
            };
            (d.trace.path.clone(), scope, f)
        }
        None => ("—".into(), "Full Trace".into(), vec![]),
    };
    let filters = if filters.is_empty() { "None".to_string() } else { filters.join(" · ") };
    let (small, big) = (ui_px(ui, 11.0), ui_px(ui, 12.0));
    let line = label_h(ui, small);
    let origin = ui.cursor().min + Vec2::splat(8.0);
    let w = ui.available_width() - 16.0;
    let id = ui.scope_id().with("landing");
    let mut y = origin.y;
    let from = indent(ui, &reg(small));
    let g = facts(ui, &[("Trace", &file), ("Scope", &scope), ("Filters", &filters)], small, c.muted, w - from);
    let h = g.size().y.round();
    paint_wrapped(ui, Pos2::new(origin.x + from, y), g, small, c.muted);
    y += h + 8.0 + 6.0;
    let title = indent(ui, &semi(big));
    let g = wrap_galley(ui, ui_model::ui_str("empty_no_ai"), semi(big), c.text, w - title, 0.0);
    let h = g.size().y.round();
    paint_wrapped(ui, Pos2::new(origin.x + title, y + 4.0), g, big, c.text);
    y += h + 12.0 + 6.0;
    let pill = Pill::new(c, reg(small), 4.0);
    for (i, (group, ids)) in aicore::template_groups("template_intent_groups").into_iter().enumerate() {
        y += if i > 0 { 8.0 } else { 0.0 };
        text_at(ui, Rect::from_min_size(Pos2::new(origin.x + from, y), Vec2::new(w, line)), group, reg(small), c.muted);
        y += line + 4.0 + 8.0;
        let items: Vec<_> = ids.iter().filter_map(|t| aicore::template_by_id(t)).collect();
        let sizes: Vec<Vec2> = items.iter().map(|t| Vec2::new((adv(ui, t.label, &pill.font).round() + 20.0).max(48.0), 24.0)).collect();
        let (rects, h) = flow(Pos2::new(origin.x, y), w, 4.0, &sizes);
        for (t, r) in items.iter().zip(rects) {
            if pill.show(ui, r, t.label, true, id.with(t.id)).on_hover_text(t.prompt).clicked() {
                picked = Some(t.id.to_string());
            }
        }
        y += h;
    }
    y += 6.0;
    let g = wrap_galley(ui, "Replies use the current Analysis Findings. Set the endpoint in Settings → AI.", reg(small), c.muted, w - from, 0.0);
    let r = Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(w, g.size().y.round() + 8.0));
    paint_wrapped(ui, r.min + Vec2::new(from, 8.0), g, small, c.muted);
    ui.interact(r, id.with("hint"), Sense::hover())
        .on_hover_text("Replies use the current Analysis Findings for the Statistics scope (limit to C1–Cn by setting timeline cursors). Configure the endpoint in Settings → AI.");
    ui.allocate_space(Vec2::new(ui.available_width(), r.bottom() + 8.0 - ui.cursor().top()));
    picked
}

/// "**Name:** value" lines, broken where Qt breaks them.
fn facts(ui: &Ui, lines: &[(&str, &str)], px: f32, color: Color32, w: f32) -> Arc<egui::Galley> {
    let look = |font_id| egui::TextFormat { font_id, color, line_height: Some(label_h(ui, px)), ..Default::default() };
    // The name ends with the first colon.
    let add = |job: &mut egui::text::LayoutJob, s: &str| {
        let (name, value) = s.split_at(s.find(':').map_or(0, |i| i + 1));
        job.append(name, 0.0, look(bld(px)));
        job.append(value, 0.0, look(reg(px)));
    };
    let ends = |s: &str| {
        let mut job = egui::text::LayoutJob::default();
        add(&mut job, s);
        ui.painter().layout_job(job).rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.pos.x + g.advance_width)).collect::<Vec<f32>>()
    };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = w;
    for (i, (name, value)) in lines.iter().enumerate() {
        let s = format!("{}{name}: {value}", if i > 0 { "\n" } else { "" });
        let (nl, s) = s.split_at(usize::from(i > 0));
        job.append(nl, 0.0, look(reg(px)));
        add(&mut job, crate::compare_dialog::qt_lines(s, w, ends).as_deref().unwrap_or(s));
    }
    ui.painter().layout_job(job)
}

const ONE_CORE: &str = "This trace has a single core — not applicable.";

/// What was picked in the More… popup.
enum More {
    Template(String),
    Recipe(btf_core::analysis::Recipe),
    /// "Save as template…"
    Save,
    /// "Save current finding…"
    Knowledge,
}

/// More… popup grid (`AI_TEMPLATE_MENU_GROUPS`, two columns), then the
/// investigations, built-in and saved.
fn more_menu(ui: &mut Ui, app: &BtfApp, c: &Chrome, busy: bool, host: &HostState) -> Option<More> {
    /// `None` is a heading.
    type Line = (String, String, Option<(bool, More)>);
    let heading = |s: &str| (s.to_string(), String::new(), None);
    let multi = app.doc().map_or(false, |d| d.trace.is_multi_core());
    let smp = aicore::spec_list("smp_only_templates");
    let live = !busy && ais::enabled(&host.cfg);
    let mut cols: Vec<Vec<Line>> = vec![];
    for (label, ids) in aicore::template_groups("template_menu_groups") {
        let mut col = vec![heading(label)];
        for t in ids.iter().filter_map(|tid| aicore::template_by_id(tid)) {
            let one_core = live && !multi && smp.contains(&t.id);
            let ok = live && !one_core && (t.id != aicore::spec_str("compare_template") || app.tabs.len() >= 2);
            col.push((t.label.into(), if one_core { ONE_CORE } else { t.prompt }.into(), Some((ok, More::Template(t.id.to_string())))));
        }
        cols.push(col);
    }
    let mut col = vec![heading("Investigations")];
    let mut all = btf_core::analysis::builtin_recipes();
    all.extend(btf_core::analysis::saved_recipes(&app.rc.get("ai", "user_investigation_templates")));
    for r in all {
        col.push((r.label.clone(), btf_core::analysis::recipe_prompt(&r), Some((live, More::Recipe(r)))));
    }
    col.push(("Save as template…".into(), "Save the current investigation steps as a reusable template".into(), Some((!busy, More::Save))));
    col.push(heading("Knowledge"));
    col.push(("Save current finding…".into(), "Store this finding as local historical knowledge".into(), Some((!busy, More::Knowledge))));
    cols.push(col);

    let (px, small) = (body_px(ui), ui_px(ui, 11.0));
    let head_h = label_h(ui, small) + 8.0;
    let item_h = label_h(ui, px).max(22.0) + 12.0;
    let height = |col: &[Line]| col.iter().map(|l| if l.2.is_some() { item_h } else { head_h }).sum::<f32>();
    let widest = |i: usize| {
        let lines = cols.iter().skip(i).step_by(2).flatten();
        lines.map(|l| adv(ui, &l.0, &if l.2.is_some() { reg(px) } else { semi(small) }).ceil() + 20.0).fold(168.0, f32::max)
    };
    let (w0, w1) = (widest(0), widest(1));
    let rows: Vec<f32> = cols.chunks(2).map(|r| r.iter().map(|c| height(c)).fold(0.0, f32::max)).collect();
    let (all, _) = ui.allocate_exact_size(Vec2::new(w0 + 8.0 + w1, rows.iter().sum()), Sense::hover());
    let id = ui.scope_id().with("more");
    let mut picked = None;
    let mut top = all.top();
    for (i, col) in cols.into_iter().enumerate() {
        let (left, w) = if i % 2 == 0 { (all.left(), w0) } else { (all.left() + w0 + 8.0, w1) };
        let mut y = top;
        for (j, (text, tip, act)) in col.into_iter().enumerate() {
            let Some((on, act)) = act else {
                let r = Rect::from_min_size(Pos2::new(left + 10.0 + indent(ui, &semi(small)), y + 6.0), Vec2::new(w, head_h - 8.0));
                text_at(ui, r, &text, semi(small), c.muted);
                y += head_h;
                continue;
            };
            let r = Rect::from_min_size(Pos2::new(left, y), Vec2::new(w, item_h));
            y += item_h;
            let resp = ui.interact(r, id.with((i, j)), if on { Sense::click() } else { Sense::hover() });
            if on && resp.hovered() {
                ui.painter().rect_filled(r, 4.0, c.hover);
            }
            text_at(ui, r.with_min_x(left + 10.0), &text, reg(px), if on { c.text } else { c.muted });
            let resp = if on { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
            if resp.on_hover_text(tip).clicked() {
                picked = Some(act);
            }
        }
        if i % 2 == 1 {
            top += rows[i / 2];
        }
    }
    picked
}

/// Conversation turns (`_ai_log_document_html`).
fn log_entries(ui: &mut Ui, p: &mut AiPanel, tk: &Tokens, lang: &str, undo: Option<&str>) -> Option<Link> {
    let s = p.session.as_ref()?;
    let (hidden, meta) = ui_model::plan_query_blocks(&s.entries);
    let mut link = None;
    let dark = tk.dark;
    let body = body_px(ui);
    let mut first = true;
    let mut toggle: Option<usize> = None;
    for (idx, e) in s.entries.iter().enumerate() {
        if hidden.contains(&idx) {
            continue;
        }
        let small = ai_markdown::small(body);
        let small_h = crate::notebook_dialog::label_h(ui, small);
        ui.spacing_mut().item_spacing.y = 0.0;
        if !first {
            // A line in the middle of an empty one, 8 px from the text.
            let y = (ui.cursor().top() + 8.0 + crate::notebook_dialog::label_h(ui, body) / 2.0).floor() + 0.5;
            ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, if dark { hex(0x3a4658) } else { hex(0xDDDDDD) }));
            ui.add_space(16.0 + crate::notebook_dialog::label_h(ui, body));
        }
        first = false;
        let role = if meta.contains_key(&idx) { "assistant" } else { e.role.as_str() };
        let is_user = role == "user";
        let (bg, fg) = if dark {
            match role {
                "user" => (hex(0x1e3348), hex(0xe8eef7)),
                "evidence" => (hex(0x1f2430), hex(0xc5d0dc)),
                _ => (hex(0x1a2620), hex(0xd5e4f7)),
            }
        } else {
            match role {
                "user" => (hex(0xe8f1fa), hex(0x1E1E1E)),
                "evidence" => (hex(0xeef0f3), hex(0x1E1E1E)),
                _ => (hex(0xe8f6ee), hex(0x1E1E1E)),
            }
        };
        let bar = match role {
            "user" => hex(0x5b9bd5),
            "evidence" => hex(0x8a96a8),
            _ => hex(0x3d9a72),
        };
        let role_col = match (role, dark) {
            ("user", true) => hex(0x6ea8e0),
            ("user", false) => hex(0x0066CC),
            ("evidence", true) => hex(0x8a96a8),
            ("evidence", false) => hex(0x5a6a7c),
            (_, true) => hex(0x6fbf9a),
            (_, false) => hex(0x2e7d57),
        };
        // role label
        ui.add_space(if idx == 0 { 0.0 } else { 2.0 });
        let lab = RichText::new(ui_model::role_label(role, lang)).family(egui::FontFamily::Name(crate::fonts::SEMIBOLD.into())).size(small).line_height(Some(small_h)).color(role_col);
        if is_user {
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), small_h), Layout::right_to_left(Align::Min), |ui| ui.label(lab));
        } else if role == "evidence" {
            // `_sync_evidence_expand_btn`: ⊞ / ⊟ expands or collapses every fold.
            let expanded = p.session.as_ref().map_or(false, |s| s.ev_subfolds_expanded());
            ui.horizontal(|ui| {
                ui.label(lab);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let labels = ui_model::evidence_labels(lang);
                    let key = if expanded { "collapse_all" } else { "expand_all" };
                    let tip = labels[key].as_str().filter(|t| !t.is_empty()).unwrap_or(if expanded { "Collapse all" } else { "Expand all" }).to_string();
                    let (col, border, fill, hover) = if dark {
                        (hex(0x8a96a8), hex(0x3a4658), hex(0x1a2230), hex(0xc5d0dc))
                    } else {
                        (hex(0x555555), hex(0xc5ced9), hex(0xffffff), hex(0x1E1E1E))
                    };
                    let id = ui.next_auto_id();
                    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
                    let b = egui::Button::new(
                        RichText::new(if expanded { "⊟" } else { "⊞" })
                            .family(egui::FontFamily::Name(crate::fonts::BOLD.into()))
                            .size(13.0)
                            .color(if hovered { hover } else { col }),
                    )
                    .fill(fill)
                    .stroke(Stroke::new(1.0, if hovered { hex(0x5b9bd5) } else { border }))
                    .corner_radius(6);
                    if ui.add(b).on_hover_text(tip).clicked() {
                        link = Some(Link::Fold { open: !expanded, id: btf_core::ai::evidence::EVIDENCE_SUBFOLDS_ALL.to_string() });
                    }
                });
            });
        } else {
            ui.label(lab);
        }
        ui.add_space(4.0);
        // analysis line + tool usage fold
        if let Some(m) = meta.get(&idx) {
            let acc = if dark { hex(0x8b98a8) } else { hex(0x5a6a7c) };
            // `✨ {analysis_line}`: no egui font has U+2728 (Qt draws Apple
            // Color Emoji), so paint the gold sparkle.
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), small_h + 4.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(body), Sense::hover());
                paint_sparkle(ui.painter(), r);
                ui.label(RichText::new(ui_model::analysis_status(m.elapsed_s, lang)).family(egui::FontFamily::Name(crate::fonts::SEMIBOLD.into())).size(small).color(acc));
            });
            ui.add_space(4.0);
            let usage = ui_model::tool_usage_from_cards(&m.tools);
            if !usage.groups.is_empty() {
                let open = p.open_folds.contains(&idx);
                let summary = ui_model::tool_usage_summary_line(&m.tools, lang);
                let (fbg, fbar, ffg) = if dark { (hex(0x2a2418), hex(0xc9a227), hex(0xe6d48a)) } else { (hex(0xfff8e8), hex(0xc9a227), hex(0x6b5508)) };
                let st = if dark { hex(0x8b98a8) } else { hex(0x6b7280) };
                let line = crate::notebook_dialog::label_h(ui, body);
                bar_frame(ui, fbg, fbar, 6, |ui| {
                    let head = RichText::new(format!("{} {summary}", if open { "▾" } else { "▸" })).family(egui::FontFamily::Name(crate::fonts::SEMIBOLD.into()));
                    if ai_markdown::fold_title(ui, head.size(body).color(if dark { hex(0xc5d0dc) } else { hex(0x333333) }), body) {
                        toggle = Some(idx);
                    }
                    if open {
                        let failed_word = ui_model::evidence_labels(lang)["failed_word"].as_str().unwrap_or("failed").to_string();
                        for g in &usage.groups {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.label(RichText::new(format!("{} ×{}", g.name, g.count)).size(body).line_height(Some(line)).color(ffg));
                                if g.failed > 0 {
                                    ui.label(RichText::new(format!(" ({} {failed_word})", g.failed)).size(body).line_height(Some(line)).color(st));
                                }
                            });
                            if !g.brief.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(&g.brief).size(small).line_height(Some(small_h)).color(st));
                            }
                        }
                    }
                    if let Some(b) = undo.filter(|b| m.batch_ids.iter().any(|x| x == b)) {
                        ui.add_space(4.0);
                        if text_link(ui, "Undo", body, dark).clicked() {
                            link = Some(Link::Undo(b.to_string()));
                        }
                    }
                });
                ui.add_space(6.0);
            }
        }
        // bubble
        let text = e.text.trim();
        if !text.is_empty() {
            let st = MdStyle::new(dark, fg, body);
            if is_user {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let w = ui.available_width() * 0.82;
                    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
                        egui::Frame::new()
                            .fill(bg)
                            .stroke(Stroke::new(1.0, bar))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if let Some(l) = ai_markdown::show_plain(ui, text, &st) {
                                    link = Some(l);
                                }
                            });
                    });
                });
            } else {
                let none = HashSet::new();
                let folds = match p.session.as_ref() {
                    Some(s) => ai_markdown::Folds { opened: &s.open_ev_folds, closed: &s.closed_ev_folds },
                    None => ai_markdown::Folds { opened: &none, closed: &none },
                };
                // `_ai_message_body_html`: a Notebook proposal reply is
                // machine JSON — show the readable summary instead.
                let shown = if role == "assistant" || role == "evidence" {
                    btf_core::notebook::ai::summarize_notebook_proposal_for_chat(text)
                } else {
                    text.to_string()
                };
                bar_frame(ui, bg, bar, 8, |ui| {
                    if let Some(l) = ai_markdown::show_folded(ui, &shown, &st, &folds) {
                        link = Some(l);
                    }
                });
            }
        }
        if e.request_context.is_some() && role == "assistant" {
            ui.add_space(4.0);
            if text_link(ui, ui_model::ui_str("request_context_link_label"), body - 1.0, dark).clicked() {
                link = Some(Link::Context(idx));
            }
        }
    }
    if let Some(i) = toggle {
        if !p.open_folds.remove(&i) {
            p.open_folds.insert(i);
        }
    }
    link
}

fn text_link(ui: &mut Ui, text: &str, size: f32, dark: bool) -> egui::Response {
    let text = RichText::new(text).size(size).color(if dark { hex(0x5b9bd5) } else { hex(0x0066CC) }).underline();
    ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Bubble with a 3 px left bar (`border-left:3px solid …; padding:8px 10px`).
fn bar_frame<R>(ui: &mut Ui, bg: Color32, bar: Color32, pad: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let resp = egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(egui::Margin { left: 13, right: 10, top: pad, bottom: pad })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(Rect::from_min_max(r.min, Pos2::new(r.left() + 3.0, r.bottom())), 0.0, bar);
    resp.inner
}

fn dialogs(p: &mut AiPanel, ui: &mut Ui, app: &mut BtfApp) {
    let ctx = ui.ctx().clone();
    compare_pick_dialog(p, app, &ctx);
    if let Some(mut z) = p.diagram.take() {
        let (open, link) = z.window(&ctx, &app.tokens(), app.ui_font_px());
        if let Some(l) = link {
            handle_link(p, app, l);
        }
        if open {
            p.diagram = Some(z);
        }
    }
    if let Some(mut name) = p.recipe_name.take() {
        let done = crate::notebook_dialog::qinput_dialog(&ctx, &app.tokens(), app.ui_font_px(), 0.0, None, "Save investigation template", "Template name:", &mut name);
        match done {
            None => p.recipe_name = Some(name),
            Some(false) => {}
            Some(true) => {
                let steps = p.session.as_ref().map(|s| s.recipe_steps()).unwrap_or_default();
                let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
                let all = btf_core::analysis::add_recipe(&app.rc.get("ai", "user_investigation_templates"), &name, &steps);
                save_patch(app, &[("user_investigation_templates".into(), all)]);
            }
        }
    }
    if let Some((mut entry, mut label)) = p.knowledge.take() {
        let done = crate::notebook_dialog::qinput_dialog(&ctx, &app.tokens(), app.ui_font_px(), 0.0, None, "Save to knowledge", "Issue label:", &mut label);
        match done {
            None => p.knowledge = Some((entry, label)),
            Some(false) => {}
            Some(true) => {
                knowledge::label_entry(&mut entry, &label);
                let all = knowledge::with_entry(&app.rc.get("ai", "user_historical_knowledge"), &entry);
                save_patch(app, &[("user_historical_knowledge".into(), all)]);
                if let Some(s) = p.session.as_mut() {
                    s.status = format!("Saved knowledge “{}”.", entry["issue"].as_str().unwrap_or_default());
                    s.status_is_error = false;
                }
            }
        }
    }
    if let Some(mut sel) = p.lang_dialog.clone() {
        let mut close = false;
        let mut accept = false;
        let mut open = true;
        crate::win::dialog(&ctx, egui::Id::unique("ai_lang_dialog"), "AI response language", &mut open, 360.0, None, |ui| {
            ui.label("Preferred language for assistant replies:");
            let mut langs: Vec<String> = aicore::spec_list("languages").into_iter().map(String::from).collect();
            if !langs.contains(&sel) {
                langs.push(sel.clone());
            }
            egui::ComboBox::from_id_salt("ai_lang_combo").width(ui.available_width()).selected_text(&sel).show_ui(ui, |ui| {
                for l in &langs {
                    ui.selectable_value(&mut sel, l.clone(), l);
                }
            });
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if ui.button("OK").clicked() {
                    accept = true;
                }
            });
        });
        if !open {
            close = true;
        }
        if accept {
            let lang = if sel.trim().is_empty() { aicore::spec_str("default_language").to_string() } else { sel.trim().to_string() };
            save_patch(app, &[("response_language".into(), lang.clone())]);
            if let Some(s) = p.session.as_mut() {
                s.status = format!("Reply language: {lang}");
                s.status_is_error = false;
            }
            p.lang_dialog = None;
        } else if close {
            p.lang_dialog = None;
        } else {
            p.lang_dialog = Some(sel);
        }
    }
    if let Some(body) = p.ctx_box.clone() {
        let mut close = false;
        let mut open = true;
        crate::win::dialog(&ctx, egui::Id::unique("ai_ctx_box"), ui_model::ui_str("request_context_link_label"), &mut open, 420.0, None, |ui| {
            crate::win::body(ui, |ui| {
                ui.label(&body);
                ui.add_space(4.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.button("OK").clicked() {
                    close = true;
                }
            });
        });
        if close || !open {
            p.ctx_box = None;
        }
    }
}

/// Public entry for other panels (Stats / inspector "Ask AI"): run a built-in
/// template on the AI tab.
pub fn query_template(app: &mut BtfApp, template_id: &str, finding_id: &str, extra: &str) {
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    if !p.busy() {
        let host = host_state(app);
        let ctx = ai_context(app);
        let eff = p.session.as_mut().unwrap().query_template(template_id, finding_id, extra, &host, &ctx);
        if let Some(s) = p.session.as_ref() {
            let patch = s.template_history_patch();
            save_patch(app, &patch);
        }
        drive(&mut p, app, eff);
    }
    app.ai = p;
    app.show_ai = true;
    app.right_tab = RightTab::Ai;
}

/// "Ask AI about this event" of the timeline (`ask_event`).
pub fn ask_event(app: &mut BtfApp, seg: &btf_core::TaskSegment, ns: i64) {
    let prompt = aicore::prompt::ask_event(&btf_core::names::task_display_name(&seg.task), &seg.core, ns, seg.start, seg.end);
    send(app, "ask_event", &prompt);
}

/// `_ai_build_compare_context(idx_a, idx_b, section)`.
pub fn compare_context(app: &BtfApp, idx_a: usize, idx_b: usize, section: &str) -> Result<AiContext, String> {
    let (Some(ta), Some(tb)) = (app.tabs.get(idx_a), app.tabs.get(idx_b)) else {
        return Err("Invalid tab index for Trace Compare".into());
    };
    let name = |d: &crate::doc::Doc, i: usize| {
        if d.path.is_empty() {
            format!("Tab {}", i + 1)
        } else {
            btf_core::io::trace_display_name(&d.path)
        }
    };
    let range = |d: &crate::doc::Doc| {
        (d.cursors.len() >= 2).then(|| (*d.cursors.iter().min().unwrap(), *d.cursors.iter().max().unwrap()))
    };
    let (da, db) = (&ta.doc, &tb.doc);
    Ok(aicore::prompt::trace_compare_context(
        &da.trace,
        &db.trace,
        range(da),
        range(db),
        &name(da, idx_a),
        &name(db, idx_b),
        &app.thresholds.task_deadlines_ns,
        section,
    ))
}

/// `_run_compare_template(prompt, idx_a, idx_b, section)`.
fn run_compare_template(p: &mut AiPanel, app: &mut BtfApp, prompt: &str, idx: Option<(usize, usize)>, section: &str) -> Effect {
    let host = host_state(app);
    let n = app.tabs.len();
    let Some(s) = p.session.as_mut() else { return Effect::None };
    let mut build = |a: usize, b: usize| compare_context(app, a, b, section);
    match s.run_compare_template(prompt, n, idx, &mut build, &host) {
        CompareStart::Effect(e) => e,
        CompareStart::Pick => {
            p.compare_pick = Some((prompt.to_string(), 0, 1));
            Effect::None
        }
    }
}

/// `query_trace_compare(idx_a, idx_b, section)`.
pub fn query_trace_compare(app: &mut BtfApp, idx_a: usize, idx_b: usize, section: &str) {
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    if !p.busy() {
        let host = host_state(app);
        let n = app.tabs.len();
        let sec = section.trim().to_string();
        let mut build = |a: usize, b: usize| compare_context(app, a, b, &sec);
        let eff = p.session.as_mut().unwrap().query_trace_compare(idx_a, idx_b, &sec, n, &mut build, &host);
        drive(&mut p, app, eff);
    }
    app.ai = p;
}

/// `query_validate_experiment(idx_a, idx_b)`.
pub fn query_validate_experiment(app: &mut BtfApp, idx_a: usize, idx_b: usize) {
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    if !p.busy() {
        let host = host_state(app);
        let n = app.tabs.len();
        let mut build = |a: usize, b: usize| compare_context(app, a, b, "");
        let eff = p.session.as_mut().unwrap().query_validate_experiment(idx_a, idx_b, n, &mut build, &host);
        drive(&mut p, app, eff);
    }
    app.ai = p;
}

/// `_AiComparePickDialog`: choose two open traces for the AI Trace Compare
/// template (3+ tabs).
fn compare_pick_dialog(p: &mut AiPanel, app: &mut BtfApp, ctx: &egui::Context) {
    let Some((prompt, mut a, mut b)) = p.compare_pick.clone() else { return };
    let names: Vec<String> = app
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| if t.doc.name.is_empty() { format!("Tab {i}") } else { t.doc.name.clone() })
        .collect();
    let mut open = true;
    let mut result: Option<bool> = None;
    crate::win::dialog(ctx, egui::Id::unique("ai_compare_pick"), "AI Trace Compare", &mut open, 460.0, None, |ui| {
            ui.label("Choose two open traces to compare:");
            ui.horizontal(|ui| {
                for (lab, sel, id) in [("Trace A:", &mut a, "ai_cmp_a"), ("Trace B:", &mut b, "ai_cmp_b")] {
                    ui.label(lab);
                    egui::ComboBox::from_id_salt(id)
                        .width(140.0)
                        .selected_text(names.get(*sel).cloned().unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(sel, i, n);
                            }
                        });
                }
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("Cancel").clicked() {
                    result = Some(false);
                }
                if ui.button("Compare").clicked() {
                    result = Some(true);
                }
            });
        });
    if !open {
        result = Some(false);
    }
    match result {
        None => p.compare_pick = Some((prompt, a, b)),
        Some(false) => p.compare_pick = None,
        Some(true) => {
            p.compare_pick = None;
            let eff = run_compare_template(p, app, &prompt, Some((a, b)), "");
            drive(p, app, eff);
        }
    }
}

/// Public entry: send a composed prompt (`ask`) — the Investigation
/// Notebook's per-card "Ask AI about this" (`_ask_ai_about`).
pub fn ask(app: &mut BtfApp, prompt_text: &str) {
    if !prompt_text.trim().is_empty() {
        send(app, "", prompt_text.trim());
    }
}

/// `_use_template(id, prompt)`: sends a composed prompt on the AI tab.
fn send(app: &mut BtfApp, id: &str, prompt: &str) {
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    if !p.busy() {
        let host = host_state(app);
        let ctx = ai_context(app);
        let eff = p.session.as_mut().unwrap().use_template(id, prompt, false, &host, &ctx);
        drive(&mut p, app, eff);
    }
    app.ai = p;
    app.show_ai = true;
    app.right_tab = RightTab::Ai;
}

/// `MainWindow._notebook_collaborate` (AI-panel half): focus the panel,
/// show the compact Notebook banner and ask the focused action's prompt with
/// the readable digest folded into the sent message only (`ask_notebook`).
/// The proposal / reply sinks are the session's `nb_proposal_out` /
/// `nb_reply_out`, drained by the app each frame.
pub fn notebook_collaborate(app: &mut BtfApp, header: Value, digest: &str, prompt: &str) {
    app.focus_ai_panel();
    let mut p = std::mem::take(&mut app.ai);
    p.session(&app.rc);
    p.nb_digest_open = false;
    let host = host_state(app);
    let ctx = ai_context(app);
    let s = p.session.as_mut().unwrap();
    s.set_notebook_collab(Some(header), digest);
    let eff = s.ask_notebook(prompt, digest, &host, &ctx);
    drive(&mut p, app, eff);
    app.ai = p;
}

/// `request_status()`: `{busy, status}` for the Notebook's AI side card.
pub fn request_status(app: &BtfApp) -> (bool, String) {
    let st = app.ai.session.as_ref().map(|s| s.status.clone()).unwrap_or_default();
    (app.ai.busy(), st)
}

/// `cancel_request()` (`stop_query`).
pub fn cancel_request(app: &mut BtfApp) {
    app.ai.stop();
}

/// Take the Notebook sinks' outputs (`_notebook_open_proposal` /
/// `_notebook_reply`) produced by the last final reply.
pub fn take_notebook_outputs(app: &mut BtfApp) -> (Option<Value>, Option<String>) {
    match app.ai.session.as_mut() {
        Some(s) => (s.nb_proposal_out.take(), s.nb_reply_out.take()),
        None => (None, None),
    }
}

/// `set_notebook_collab(None)`: the banner goes, and no reply or proposal is
/// handed to the notebook any more.
pub fn end_notebook_collab(app: &mut BtfApp) {
    if let Some(s) = app.ai.session.as_mut() {
        app.ai.nb_digest_open = false;
        s.set_notebook_collab(None, "");
    }
}

/// `.ai-nb-collab` banner (`set_notebook_collab`): caption, title, chips,
/// "What the AI receives" toggle + digest, ✕ to stop sending the context.
fn nb_collab_banner(p: &mut AiPanel, ui: &mut Ui, c: &Chrome, tk: &Tokens) {
    let Some(s) = p.session.as_ref() else { return };
    let Some(h) = s.nb_collab.clone() else { return };
    let digest = s.nb_collab_digest.clone();
    let get = |k: &str| match h.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(v)) => v.clone(),
        Some(v) => btf_core::ai::pyjson::py_str(v),
    };
    let num = |k: &str| h.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
    let title = {
        let t = get("investigation_title");
        if t.is_empty() { "Untitled".to_string() } else { t }
    };
    let mut ev = format!("{} evidence", num("evidence_count"));
    if num("selected_count") != 0 {
        ev += &format!(" · {} selected", num("selected_count"));
    }
    // text, border, ink, font
    let small = ui_px(ui, 11.0);
    let mut chips: Vec<(String, Color32, Color32, egui::FontId)> =
        [get("status_label"), get("trace"), format!("Scope: {}", get("scope")), ev].into_iter().filter(|t| !t.is_empty()).map(|t| (t, c.muted, c.muted, reg(small))).collect();
    let stale = get("stale_warning");
    if !stale.is_empty() {
        chips.push((format!("⚠ {stale}"), hex(0xc9a227), hex(0xe0a030), semi(small)));
    }

    let id = ui.scope_id().with("nb_collab");
    let outer = ui.available_rect_before_wrap();
    let under = ui.painter().add(egui::Shape::Noop);
    let bar = ui.painter().add(egui::Shape::Noop);
    let area = Rect::from_min_max(outer.min + Vec2::new(10.0, 8.0), Pos2::new(outer.right() - 10.0, outer.bottom()));
    let px = body_px(ui);

    // -- the button that ends it ---------------------------------------------
    let x_font = reg(px);
    let xw = adv(ui, "✕", &x_font).round().max(px) + 12.0;
    let xh = fm_h(ui, &x_font) + 10.0;
    let x = Rect::from_min_size(Pos2::new(area.right() - xw, area.top()), Vec2::new(xw, xh));
    let resp = ui.interact(x, id.with("clear"), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(x, 4.0, tk.tb_hover);
    }
    qt_text(ui, ui.painter(), x.center().x, x, Align::Center, "✕", x_font, c.text);
    let clear = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Stop sending Notebook context with new questions").clicked();

    // -- title and labels ----------------------------------------------------
    let w = area.width() - 8.0 - xw;
    let (cap, big) = (ui_px(ui, 10.0), ui_px(ui, 12.0));
    let mut y = area.top();
    let g = crate::notebook_dialog::spaced_galley(ui, "COLLABORATING ON", reg(cap), c.muted, 0.05);
    paint_wrapped(ui, Pos2::new(area.left(), y), g, cap, c.muted);
    y += label_h(ui, cap) + 1.0;
    let g = wrap_galley(ui, &title, semi(big), c.text, w, 0.0);
    let title_h = g.size().y.round();
    paint_wrapped(ui, Pos2::new(area.left(), y), g, big, c.text);
    y += title_h + 4.0;
    let shown: Vec<String> = chips.iter().map(|(t, _, _, f)| crate::status_bar::elide_middle(ui, t, f, 240.0)).collect();
    let sizes: Vec<Vec2> = chips.iter().zip(&shown).map(|((_, _, _, f), t)| Vec2::new(adv(ui, t, f).ceil() + 14.0 + adv(ui, "x", f).round(), fm_h(ui, f) + 5.0)).collect();
    let (rects, h) = flow(Pos2::new(area.left(), y), w, 4.0, &sizes);
    for (i, (r, ((full, border, ink, f), t))) in rects.into_iter().zip(chips.iter().zip(&shown)).enumerate() {
        ui.painter().rect_stroke(r.shrink(0.5), 8.5, Stroke::new(1.0, *border), StrokeKind::Middle);
        text_at(ui, r.with_min_x(r.left() + 7.0 + indent(ui, f)), t, f.clone(), *ink);
        if t != full {
            ui.interact(r, id.with(("chip", i)), Sense::hover()).on_hover_text(full);
        }
    }
    y += h;

    // -- what the AI gets ----------------------------------------------------
    let mut toggle = false;
    if !digest.is_empty() {
        y += 6.0;
        let f = semi(small);
        let label = format!("{} What the AI receives", if p.nb_digest_open { "▾" } else { "▸" });
        let r = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(adv(ui, &label, &f).ceil() + 2.0 * adv(ui, " ", &f).round() + 4.0, (small * 1.5).round()));
        toggle = ui.interact(r, id.with("digest"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        qt_text(ui, ui.painter(), r.center().x, r, Align::Center, &label, f, c.accent);
        y = r.bottom();
        if p.nb_digest_open {
            y += 6.0;
            let at = area.with_min_y(y);
            let mut b = ui.new_child(egui::UiBuilder::new().id_salt("nb_digest").max_rect(at).layout(Layout::top_down(Align::Min)));
            let from = indent(&b, &reg(small));
            egui::Frame::new()
                .fill(c.panel)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(&mut b, |ui| {
                    ui.set_width(ui.available_width());
                    let st = MdStyle { label: true, ..MdStyle::new(tk.dark, c.text, small) };
                    let none = HashSet::new();
                    let folds = ai_markdown::Folds { opened: &none, closed: &none };
                    ui.horizontal_top(|ui| {
                        ui.add_space(from);
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let _ = ai_markdown::show_folded(ui, &digest, &st, &folds);
                    });
                });
            y += b.min_rect().height();
        }
    }

    let r = outer.with_max_y(y + 8.0);
    ui.painter().set(under, egui::epaint::RectShape::new(r.shrink(0.5), 8.5, c.hover, Stroke::new(1.0, c.border), StrokeKind::Middle));
    // `border-left:3px solid accent` gets thinner along the round corners.
    let inside = Rect::from_min_max(r.min + Vec2::new(3.0, 1.0), r.max - Vec2::splat(1.0));
    let shapes = vec![egui::Shape::rect_filled(r, 9.0, c.accent), egui::Shape::rect_filled(inside, CornerRadius { nw: 6, sw: 6, ne: 8, se: 8 }, c.hover)];
    ui.painter().with_clip_rect(ui.clip_rect().with_max_x(r.left() + 5.0)).set(bar, egui::Shape::Vec(shapes));
    ui.allocate_rect(r, Sense::hover());
    if toggle {
        p.nb_digest_open = !p.nb_digest_open;
    }
    if clear {
        p.nb_digest_open = false;
        if let Some(s) = p.session.as_mut() {
            s.set_notebook_collab(None, "");
        }
    }
}

