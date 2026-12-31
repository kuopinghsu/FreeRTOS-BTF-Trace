//! MainWindow glue for the Investigation Notebook: `_ensure_investigation`,
//! `_open_investigation_notebook`, `_on_investigation_changed`,
//! `_notebook_jump_to_range`, `_notebook_restore_evidence_scope` /
//! `_notebook_undo_scope_restore`, `_notebook_collaborate`,
//! `_notebook_reply` and `_notebook_open_proposal`.
use crate::app::BtfApp;
use crate::notebook_dialog::{NbEvent, NbInput, NotebookDialog};
use btf_core::notebook::{self as nb, ai as nbai};
use serde_json::{json, Value};

/// The open dialog plus the context that is not read anew in every frame.
#[derive(Default)]
pub struct NbHost {
    pub dlg: Option<NotebookDialog>,
    /// It was open on another trace: it comes back with the next one that has
    /// a notebook.
    waiting: bool,
    findings: Vec<Value>,
    /// What `findings` were made from: trace, scope and limits.
    findings_of: Option<(u64, Option<(i64, i64)>, crate::settings::Thresholds)>,
    /// The trace whose notebook asked the AI last.
    collab_doc: Option<u64>,
    /// `BTF_VIEWER_TEST_NOTEBOOK_AI`.
    test_ai: Option<bool>,
    /// Add the findings on the next frame (`<notebook scaffold="true"/>`).
    add_findings: bool,
    /// Step the reply sink routes the plain-text reply to (`source_step`).
    reply_step: String,
    /// The sections as they were sent: E1 / H1 in the answer count their
    /// cards, and the Notebook may have changed by the time it arrives.
    sent_sections: Value,
    /// `_scope_restore_undo`: cursors + "scope to cursors" before a restore.
    scope_undo: Option<(Vec<i64>, bool)>,
}

fn basename(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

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

impl BtfApp {
    /// `_notebook_cursor_range`.
    fn notebook_cursor_range(&self) -> Option<(i64, i64)> {
        self.doc().and_then(|d| d.cursor_range())
    }

    /// `_ensure_investigation`: a per-tab investigation + history, created on
    /// first use (title = trace file name, analysis range = cursors).
    pub fn ensure_investigation(&mut self) -> bool {
        let rng = self.notebook_cursor_range();
        let Some(d) = self.doc_mut() else { return false };
        if d.investigation.is_none() {
            let base = basename(&d.path);
            let ident = nb::trace_identity(Some(&d.trace), &base);
            let ar = rng.map(|(lo, hi)| json!({"start": lo, "end": hi}));
            let title = if base.is_empty() { "Investigation".to_string() } else { base };
            let inv = nb::new_investigation(&title, Some(&ident), ar.as_ref());
            d.notebook_history = Some(nb::push_notebook_state(None, &inv, 100));
            d.investigation = Some(inv);
        }
        true
    }

    /// `_open_investigation_notebook`.
    pub fn open_investigation_notebook(&mut self) {
        if self.doc().is_none() {
            self.status("Open a trace before starting an investigation.", 3000);
            return;
        }
        self.ensure_investigation();
        self.refresh_notebook_findings();
        if self.nb.dlg.as_ref().is_some_and(|d| d.open) {
            return;
        }
        let d = self.doc().unwrap();
        let dlg = NotebookDialog::new(d.id, d.investigation.as_ref().unwrap(), d.notebook_history.as_ref());
        self.nb.dlg = Some(dlg);
        self.nb.waiting = false;
    }

    /// `_sync_notebook_context`: the findings again if what they are made from
    /// has changed. The rest is read in every frame.
    fn refresh_notebook_findings(&mut self) {
        let of = self.doc().map(|d| (d.id, self.analysis_range(), self.thresholds.clone()));
        if self.nb.findings_of != of {
            self.nb.findings = crate::ai_panel::ai_context(self).findings;
            self.nb.findings_of = of;
        }
    }

    /// The undo steps of the notebook: an open one has newer ones than the tab.
    pub(crate) fn notebook_history(&self) -> Option<Value> {
        let d = self.doc()?;
        match self.nb.dlg.as_ref().filter(|x| x.open && x.owner == d.id) {
            Some(dlg) => Some(dlg.history().clone()),
            None => d.notebook_history.clone(),
        }
    }

    /// `_on_add_region_to_investigation`: the range between the cursors as an
    /// observation in the notebook.
    pub(crate) fn add_region_to_investigation(&mut self) {
        let Some((lo, hi)) = self.notebook_cursor_range() else { return };
        self.ensure_investigation();
        let dec = self.cfg.time_decimals;
        let before = self.notebook_history();
        let Some(d) = self.doc_mut() else { return };
        let time = |v: i64| btf_core::timefmt::format_time(v as f64, &d.trace.time_scale, dec);
        let title = format!("Region {} – {}", time(lo), time(hi));
        let refs = json!([{"kind": "range", "range": {"start": lo, "end": hi}}]);
        let Some(old) = &d.investigation else { return };
        let inv = nb::add_bookmark(old, "observation", &title, "", Some(&refs), "", None);
        let history = nb::push_notebook_state(before.as_ref(), &inv, 100);
        d.notebook_history = Some(history.clone());
        d.investigation = Some(inv.clone());
        if let Some(dlg) = self.nb.dlg.as_mut().filter(|x| x.open) {
            dlg.set_investigation(&inv, history);
        }
        self.status("Region added to investigation notebook", 3000);
        self.open_investigation_notebook();
    }

    /// Fills the open notebook from the findings; false when none is open.
    pub(crate) fn notebook_add_findings(&mut self) -> bool {
        self.nb.add_findings = self.nb.dlg.as_ref().is_some_and(|d| d.open);
        self.nb.add_findings
    }

    /// Per frame: route the AI panel's Notebook sinks, then draw the dialog
    /// and run its callbacks.
    pub(crate) fn notebook_window(&mut self, ctx: &egui::Context) {
        // `_maybe_emit_notebook_proposal` runs before `_notify_notebook_reply`.
        let (proposal, reply) = crate::ai_panel::take_notebook_outputs(self);
        let front = self.doc().map(|d| d.id);
        // `_notebook_follow_tab`: an open notebook shows the trace in front.
        let leaving = self.nb.dlg.as_ref().is_some_and(|d| d.open && Some(d.owner) != front);
        // Also with the notebook closed meanwhile.
        let asked_elsewhere = self.nb.collab_doc.is_some_and(|id| Some(id) != front);
        if leaving || asked_elsewhere {
            // An answer still on its way belongs to the trace that is left.
            crate::ai_panel::end_notebook_collab(self);
            self.nb.collab_doc = None;
        }
        if !leaving {
            let (proposal, reply) = if asked_elsewhere { (None, None) } else { (proposal, reply) };
            if let Some(p) = proposal {
                self.notebook_open_proposal(p);
            }
            if let Some(t) = reply {
                self.notebook_reply(t);
            }
            // It comes back with the first trace that has a notebook.
            if self.nb.waiting && self.nb.dlg.is_none() && self.doc().is_some_and(|d| d.investigation.is_some()) {
                self.open_investigation_notebook();
            }
        }
        // A cursor being dragged changes the scope once it is let go.
        if !leaving && self.nb.dlg.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.refresh_notebook_findings();
        }
        let Some(mut dlg) = self.nb.dlg.take() else { return };
        if !dlg.open {
            self.notebook_closed(dlg);
            return;
        }
        if leaving {
            // The text being typed is saved on this last frame.
            dlg.end_edit(ctx);
            ctx.request_repaint();
        }
        let owner = dlg.owner;
        let events = self.notebook_draw(ctx, &mut dlg);
        self.nb.dlg = Some(dlg);
        for e in events {
            if !leaving || matches!(e, NbEvent::Changed(_)) {
                self.notebook_event(e, owner);
            }
        }
        if let Some(dlg) = self.nb.dlg.take_if(|d| leaving || !d.open) {
            self.nb.waiting = leaving && dlg.open;
            self.notebook_closed(dlg);
        }
    }

    /// Draws the dialog with the trace it belongs to.
    fn notebook_draw(&mut self, ctx: &egui::Context, dlg: &mut NotebookDialog) -> Vec<NbEvent> {
        let Some(d) = self.tabs.iter().map(|t| &t.doc).find(|d| d.id == dlg.owner) else { return vec![] };
        let ts = d.trace.time_scale.clone();
        let dec = self.cfg.time_decimals;
        let fmt = move |ns: i64| btf_core::timefmt::format_time(ns as f64, &ts, dec);
        let tk = self.tokens();
        let trace = d.trace.clone();
        let trace_name = basename(&d.path);
        let (busy, status) = crate::ai_panel::request_status(self);
        let input = NbInput {
            findings: &self.nb.findings,
            cursor_range: d.cursor_range(),
            trace: Some(&trace),
            trace_name: &trace_name,
            fmt: &fmt,
            ai_enabled: self.nb.test_ai.unwrap_or_else(|| self.ai_feature_enabled()),
            has_second_trace: self.tabs.len() > 1,
            ai_busy: busy,
            ai_status: status,
            font_px: self.ui_font_px(),
            ui_pt: self.ui_font_pt(),
            tk: &tk,
        };
        if std::mem::take(&mut self.nb.add_findings) {
            dlg.add_from_findings_bulk(&input);
        }
        dlg.show(ctx, &input)
    }

    /// `_on_closed`: keep the dialog's history on the tab it was opened for.
    fn notebook_closed(&mut self, dlg: NotebookDialog) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.doc.id == dlg.owner) {
            t.doc.notebook_history = Some(dlg.history().clone());
        }
    }

    fn notebook_event(&mut self, e: NbEvent, owner: u64) {
        match e {
            // `_on_investigation_changed(inv, tab)`.
            NbEvent::Changed(inv) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.doc.id == owner) {
                    t.doc.investigation = Some(inv);
                }
            }
            NbEvent::Status(msg) => self.status(msg, 3000),
            // `_notebook_jump_to_range` → `scroll_to_ns(lo)`.
            NbEvent::RefJump(lo, _hi) => {
                if let Some(d) = self.doc_mut() {
                    d.jump_to(lo as f64);
                }
            }
            // `_ai_open_stats_section`.
            NbEvent::OpenStats(metric) => {
                crate::ai_panel::open_stats_section(self, &metric);
            }
            NbEvent::EvidencePackage(q) => self.notebook_evidence_package(&q),
            NbEvent::Collaborate { action, context, step } => self.notebook_collaborate(&action, &context, &step),
            NbEvent::RestoreScope(lo, hi) => self.notebook_restore_evidence_scope(lo, hi),
            NbEvent::UndoRestoreScope => self.notebook_undo_scope_restore(),
            NbEvent::AskAi(prompt) => crate::ai_panel::ask(self, &prompt),
            NbEvent::CancelAi => crate::ai_panel::cancel_request(self),
        }
    }

    /// `_notebook_restore_evidence_scope` → `_on_explore_range({lo, hi})`:
    /// C1/C2 at the evidence range, Statistics scoped to the cursors, zoom.
    fn notebook_restore_evidence_scope(&mut self, lo: i64, hi: i64) {
        let lim = self.limit_to_cursors;
        let Some(d) = self.doc_mut() else { return };
        let prev = d.cursors.clone();
        let hi = if hi <= lo { lo + 1 } else { hi };
        d.set_range_cursors(lo, hi);
        self.nb.scope_undo = Some((prev, lim));
        self.limit_to_cursors = true;
        crate::ai_panel::zoom_padded(self, lo as f64, hi as f64);
    }

    /// `_notebook_undo_scope_restore`.
    fn notebook_undo_scope_restore(&mut self) {
        let Some((cursors, lim)) = self.nb.scope_undo.take() else { return };
        let max = self.cfg.max_cursors;
        if let Some(d) = self.doc_mut().filter(|d| d.cursors != cursors) {
            d.push_undo();
            d.cursors = cursors;
            d.keep_cursors(max);
        }
        self.limit_to_cursors = lim;
    }

    /// `_notebook_collaborate(action_id, context, source_step)`.
    pub(crate) fn notebook_collaborate(&mut self, _action: &str, context: &Value, step: &str) {
        if !self.ai_feature_enabled() {
            return;
        }
        let header = match context.get("header") {
            h if truthy(h) => h.unwrap().clone(),
            _ => {
                let inv = self.doc().and_then(|d| d.investigation.clone()).unwrap_or(Value::Null);
                nbai::collaborate_header(&inv, None, 0)
            }
        };
        let digest = nbai::collaborate_digest(context);
        self.nb.collab_doc = self.doc().map(|d| d.id);
        self.nb.reply_step = step.to_string();
        self.nb.sent_sections = context.pointer("/investigation/sections").cloned().unwrap_or_default();
        let prompt = match context.get("prompt") {
            Some(Value::String(p)) if !p.is_empty() => p.clone(),
            _ => "Help with this investigation.".to_string(),
        };
        crate::ai_panel::notebook_collaborate(self, header, &digest, &prompt);
    }

    /// `_notebook_reply(source_step, text)`.
    fn notebook_reply(&mut self, text: String) {
        let mut text = text;
        if nbai::looks_like_truncated_proposal(&text) {
            text = nbai::NB_PROPOSAL_TRUNCATED_HINT.to_string();
            self.status(nbai::NB_PROPOSAL_TRUNCATED_HINT, 8000);
        }
        let step = self.nb.reply_step.clone();
        if let Some(dlg) = self.nb.dlg.as_mut().filter(|d| d.open) {
            dlg.set_last_ai_reply(&step, &text);
        }
    }

    /// `_notebook_open_proposal(proposal)`: review inline, opening the
    /// Notebook first when it is closed.
    fn notebook_open_proposal(&mut self, proposal: Value) {
        if self.doc().and_then(|d| d.investigation.as_ref()).is_none() {
            return;
        }
        if !self.nb.dlg.as_ref().is_some_and(|d| d.open) {
            self.open_investigation_notebook();
        }
        let proposal = nbai::proposal_with_bookmark_ids(&proposal, &self.nb.sent_sections);
        let second = self.tabs.len() > 1;
        if let Some(dlg) = self.nb.dlg.as_mut() {
            dlg.set_ai_proposal(Some(proposal), second);
        }
    }

    /// `_notebook_evidence_package(question)`: ask for a path (default
    /// `<trace without extension>-evidence.json`), build the compact AI
    /// evidence package and save it (`json.dump(..., indent=2,
    /// sort_keys=True, ensure_ascii=False)`).
    /// `BTF_VIEWER_TEST_NOTEBOOK_EVPACK=path` skips the save dialog.
    fn notebook_evidence_package(&mut self, question: &str) {
        let Some(d) = self.doc() else { return };
        let current = d.path.clone();
        let (dir, default_name) = evidence_default_path(&current);
        let path = std::env::var("BTF_VIEWER_TEST_NOTEBOOK_EVPACK").ok().map(std::path::PathBuf::from).or_else(|| {
            let mut fd = rfd::FileDialog::new()
                .set_title("Save AI evidence package")
                .set_file_name(&default_name)
                .add_filter("JSON", &["json"])
                .add_filter("All files", &["*"]);
            if let Some(dir) = dir {
                fd = fd.set_directory(dir);
            }
            crate::outside::save_file(fd)
        });
        let Some(path) = path else { return };
        let rng = self.notebook_cursor_range();
        let raw = crate::ai_panel::ai_context(self).findings;
        let redact = crate::ai_panel::redact_task_names_enabled(self);
        let Some(d) = self.doc() else { return };
        let pkg = btf_core::evidence_package::notebook_evidence_package(&btf_core::evidence_package::NotebookPackageArgs {
            trace: &d.trace,
            trace_path: &current,
            cursor_range: rng,
            n_cursors: d.cursors.len(),
            raw_findings: &raw,
            investigation: d.investigation.as_ref(),
            question,
            redact_names: redact,
        });
        match std::fs::write(&path, btf_core::evidence_package::file_json(&pkg)) {
            Ok(()) => {
                let tokens = btf_core::evidence_package::estimate_tokens(&pkg);
                self.status(format!("AI evidence package saved — ~{tokens} tokens"), 4000);
            }
            Err(err) => self.show_info("Evidence pack", format!("Could not write file:\n{err}")),
        }
    }
}

/// `os.path.splitext(self._current_file or "trace")[0] + "-evidence.json"`,
/// split into the save dialog's start folder and file name.
fn evidence_default_path(current: &str) -> (Option<std::path::PathBuf>, String) {
    let cur = if current.is_empty() { "trace" } else { current };
    let p = std::path::Path::new(cur);
    let file = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // splitext: the last '.' of the file name, unless the name starts with it.
    let stem = match file.rfind('.') {
        Some(i) if file[..i].chars().any(|c| c != '.') => file[..i].to_string(),
        _ => file.clone(),
    };
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).map(|d| d.to_path_buf());
    (dir, format!("{stem}-evidence.json"))
}

impl BtfApp {
    /// Test hooks (`BTF_VIEWER_TEST_NOTEBOOK=step` opens the Notebook):
    /// `_INV=inv.json` seeds the tab's investigation, `_SIZE=WxH`,
    /// `_AI=1|0` forces the AI-enabled flag, `_SELECT=all`, `_EXPAND=i`,
    /// `_FORM=finding|measurement|note`, `_REPLY=step:file`,
    /// `_PROPOSAL=proposal.json`, `_MENU=more|add` pops a menu up,
    /// `_PROMPT=evpack` opens the "Evidence pack" prompt,
    /// `_EVPACK=out.json` + `_EVPACK_Q=question` saves an evidence package,
    /// `_DUMP=out.json` writes the dialog inputs
    /// for `tools/notebook_render.py`.
    pub(crate) fn notebook_test_hooks(&mut self) {
        let Ok(step) = std::env::var("BTF_VIEWER_TEST_NOTEBOOK") else { return };
        let env = |k: &str| std::env::var(format!("BTF_VIEWER_TEST_NOTEBOOK_{k}")).ok();
        if let Some(p) = env("INV") {
            if let (Ok(txt), Some(d)) = (std::fs::read_to_string(&p), self.doc_mut()) {
                let inv = nb::load_investigation_str(&txt);
                d.notebook_history = Some(nb::push_notebook_state(None, &inv, 100));
                d.investigation = Some(inv);
            }
        }
        self.open_investigation_notebook();
        if let Some(v) = env("AI") {
            self.nb.test_ai = Some(v != "0");
        }
        let findings = self.nb.findings.clone();
        let cr = self.notebook_cursor_range();
        let has_second = self.tabs.len() > 1;
        let trace_name = self.doc().map(|d| basename(&d.path)).unwrap_or_default();
        if let (true, Some(q)) = (env("EVPACK").is_some(), env("EVPACK_Q")) {
            // The save path comes from BTF_VIEWER_TEST_NOTEBOOK_EVPACK.
            self.notebook_evidence_package(&q);
        }
        let Some(dlg) = self.nb.dlg.as_mut() else { return };
        if env("PROMPT").as_deref() == Some("evpack") {
            dlg.test_open_evidence_pack();
        }
        if let Some((w, h)) = env("SIZE").and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
        }) {
            dlg.test_size = Some(egui::Vec2::new(w, h));
        }
        if !step.is_empty() {
            dlg.select_step(&step);
        }
        if env("SELECT").as_deref() == Some("all") {
            dlg.test_select_all(&findings);
        }
        if let Some(i) = env("EXPAND").and_then(|s| s.parse::<usize>().ok()) {
            dlg.test_expand(i, &findings);
        }
        dlg.test_menu = env("MENU");
        if let Some(k) = env("FORM") {
            dlg.open_evidence_form(&k);
        }
        if let Some((s, path)) = env("REPLY").as_deref().and_then(|v| v.split_once(':')) {
            if let Ok(t) = std::fs::read_to_string(path) {
                dlg.set_last_ai_reply(s, &t);
            }
        }
        if let Some(p) = env("PROPOSAL") {
            if let Ok(v) = std::fs::read_to_string(&p).map(|t| serde_json::from_str::<Value>(&t)) {
                if let Ok(v) = v {
                    dlg.set_ai_proposal(Some(v), has_second);
                }
            }
        }
        if let Some(p) = env("DUMP") {
            let out = json!({
                "findings": findings,
                "cursor_range": cr.map(|(a, b)| json!([a, b])),
                "investigation": dlg.investigation(),
                "trace_name": trace_name,
            });
            let _ = std::fs::write(&p, serde_json::to_string_pretty(&out).unwrap_or_default());
        }
    }
}
