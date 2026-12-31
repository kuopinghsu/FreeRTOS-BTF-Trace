//! The app's side of the Analysis Findings window
//! (`_open_analysis_findings` and what its buttons call).
use crate::analysis_dialog::{AnEvent, AnalysisDialog, Data};
use crate::app::BtfApp;
use btf_core::analysis::{self as an, Triage};
use btf_core::notebook as nb;
use btf_core::stats::triage::mutex_waits;
use btf_core::stats::ux::{self, UxEvent};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

/// The window and what was done with the findings, kept while its trace
/// tab stays in front.
#[derive(Default)]
pub struct AnalysisHost {
    pub dlg: Option<AnalysisDialog>,
    pub triage: Triage,
    trace: Option<Arc<btf_core::BtfTrace>>,
}

fn text_of<'a>(f: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter().filter_map(|k| f[*k].as_str()).find(|t| !t.is_empty()).unwrap_or("")
}

impl BtfApp {
    /// Statistics' cursor range, when it is limited to the cursors.
    pub(crate) fn analysis_range(&self) -> Option<(i64, i64)> {
        self.doc().filter(|_| self.limit_to_cursors).and_then(|d| d.cursor_range())
    }

    fn analysis_events(&self) -> Vec<UxEvent> {
        let r = self.analysis_range();
        self.doc().map(|d| ux::harvest(&d.trace, r.map(|r| r.0), r.map(|r| r.1))).unwrap_or_default()
    }

    /// `_refresh_finding_overlays`: keeps the timeline's incident markers in
    /// step with the setting, the trace and Statistics' scope. A cursor being
    /// dragged changes the scope once it is let go.
    pub(crate) fn refresh_incident_marks(&mut self, ctx: &egui::Context) {
        let want = self.cfg.incident_marks.then(|| self.analysis_range());
        let Some(d) = self.doc() else { return };
        if d.incident_scope == want || (d.incident_scope.is_some() && want.is_some() && ctx.input(|i| i.pointer.any_down())) {
            return;
        }
        let marks = match want {
            Some(r) => {
                let waits = mutex_waits(&d.trace, r.map(|r| r.0), r.map(|r| r.1));
                let events = self.analysis_events();
                let cpu = ux::harvest_cpu_slices(&d.trace, r.map(|r| r.0), r.map(|r| r.1), &events);
                let findings = crate::ai_panel::ai_context(self).findings;
                an::overlay_times(&findings, &events, &waits, &self.thresholds.task_deadlines_ns, &d.trace.time_scale, &cpu, r)
            }
            None => vec![],
        };
        if let Some(d) = self.doc_mut() {
            d.incident_marks = marks;
            d.incident_scope = want;
        }
    }

    /// The findings of the current scope and what they are computed from.
    fn analysis_data(&self) -> Data {
        let ctx = crate::ai_panel::ai_context(self);
        let Some(d) = self.doc() else { return Data::default() };
        let filters = crate::ai_panel::filter_labels(d).join(", ");
        let length = |(lo, hi): (i64, i64)| btf_core::timefmt::format_time((hi - lo) as f64, &d.trace.time_scale, self.cfg.time_decimals);
        Data {
            findings: ctx.findings,
            scope_title: Some(ctx.scope).filter(|s| s != "full trace").unwrap_or_default(),
            text: ctx.findings_text,
            context: an::Context {
                trace_name: btf_core::export::basename(&d.path).to_string(),
                scope: self.analysis_range().map(|r| (d.cursors.len(), length(r))),
                filter: Some(filters).filter(|f| !f.is_empty()),
                samples: d.trace.segments.len(),
                cursors: d.cursors.len(),
            },
        }
    }

    pub(crate) fn open_analysis(&mut self) {
        let Some(d) = self.doc() else { return };
        if self.analysis.dlg.is_some() {
            if let Some(ctx) = &self.egui_ctx {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("analysis_findings_dialog")));
            }
            return;
        }
        let trace = d.trace.clone();
        self.analysis_tab_changed(&trace);
        let quality = btf_core::trace_health::collect_trace_quality_warnings(&trace);
        let mut dlg = AnalysisDialog::new(self.analysis_data(), quality, self.analysis_events(), (trace.time_min, trace.time_max), &self.analysis.triage);
        let widths: Vec<f32> = self.rc.get("analysis_findings", "split_sizes").split(',').filter_map(|v| v.trim().parse().ok()).filter(|v| (1.0..=8000.0).contains(v)).collect();
        if let [a, b] = widths[..] {
            dlg.split = Some((a, b));
        }
        self.analysis.dlg = Some(dlg);
    }

    /// Closes the window; false when it was not open.
    pub(crate) fn close_analysis(&mut self) -> bool {
        self.analysis.dlg.take().is_some()
    }

    /// Another trace in front starts with a clean queue and no window.
    fn analysis_tab_changed(&mut self, trace: &Arc<btf_core::BtfTrace>) {
        if !self.analysis.trace.as_ref().is_some_and(|t| Arc::ptr_eq(t, trace)) {
            self.analysis = AnalysisHost { trace: Some(trace.clone()), ..Default::default() };
        }
    }

    /// Id of the finding selected in the open window.
    pub(crate) fn analysis_selected(&self) -> String {
        self.analysis.dlg.as_ref().map(|d| d.selected_id()).unwrap_or_default()
    }

    /// Per frame: draws the window and does what its buttons ask for.
    pub(crate) fn analysis_window(&mut self, ctx: &egui::Context) {
        match self.doc().map(|d| d.trace.clone()) {
            Some(t) => self.analysis_tab_changed(&t),
            None => self.analysis = AnalysisHost::default(),
        }
        let Some(mut dlg) = self.analysis.dlg.take() else { return };
        let mut triage = std::mem::take(&mut self.analysis.triage);
        let events = dlg.show(ctx, &self.tokens(), self.ui_font_px(), self.ai_feature_enabled(), &mut triage);
        self.analysis.triage = triage;
        self.analysis.dlg = Some(dlg);
        for e in events {
            self.analysis_event(e);
        }
        if self.analysis.dlg.as_ref().is_some_and(|d| !d.open) {
            self.analysis.dlg = None;
        }
    }

    fn analysis_event(&mut self, e: AnEvent) {
        match e {
            AnEvent::Scope(f) => {
                self.apply_finding_scope(&f);
                if let Some(d) = &mut self.analysis.dlg {
                    d.mark_stale();
                }
            }
            AnEvent::Evidence(f) => self.show_finding_evidence(&f),
            AnEvent::Statistics(section) => {
                self.focus_stats();
                self.stats.scroll_to_section(section);
            }
            AnEvent::AddToInvestigation(f) => self.add_finding_to_investigation(&f),
            AnEvent::Ask { template, finding, level } => {
                if !self.ai_feature_enabled() {
                    return self.open_settings_at("AI");
                }
                let extra = if level.is_empty() { String::new() } else { format!("level={level}") };
                self.panel_collapsed = false;
                crate::ai_panel::query_template(self, template, &finding, &extra);
            }
            AnEvent::Recalculate => {
                let data = self.analysis_data();
                if let Some(d) = &mut self.analysis.dlg {
                    d.set_data(data, &self.analysis.triage);
                }
            }
            AnEvent::Split(a, b) => {
                self.rc.set("analysis_findings", "split_sizes", &format!("{},{}", a as i64, b as i64));
                self.rc.flush();
            }
            AnEvent::SaveRecipe(name) => {
                let saved = self.rc.get("ai", "user_investigation_templates");
                self.rc.set("ai", "user_investigation_templates", &an::add_recipe(&saved, &name, &["investigate", "correlate", "generate_report"]));
                self.rc.flush();
            }
            AnEvent::SaveStory => {
                let Some(d) = &self.analysis.dlg else { return };
                let text = an::format_analysis_story(&d.data.findings, &d.quality, &d.data.scope_title);
                self.save_analysis("Save analysis story", "analysis-story.txt", ("Text files", "txt"), text.into_bytes());
            }
            AnEvent::SaveText => {
                let Some(text) = self.analysis_text() else { return };
                self.save_analysis("Save Analysis Findings", "analysis-findings.txt", ("Text files", "txt"), text.into_bytes());
            }
            AnEvent::ExportPack => {
                let (Some(text), Some(d)) = (self.analysis_text(), &self.analysis.dlg) else { return };
                let name = self.doc().map(|d| btf_core::export::basename(&d.path).to_string()).filter(|n| !n.is_empty()).unwrap_or("trace.btf".into());
                match an::evidence_pack(&name, &d.data.scope_title, &text, &self.view_payload()) {
                    Ok((zip, name)) => self.save_analysis("Save evidence pack", &name, ("Zip files", "zip"), zip),
                    Err(e) => self.show_info("Save failed", format!("Could not write file:\n{e}")),
                }
            }
        }
    }

    fn analysis_text(&self) -> Option<String> {
        let d = &self.analysis.dlg.as_ref()?.data;
        Some(an::findings_text(&d.text, &d.findings, &self.analysis.triage))
    }

    fn save_analysis(&mut self, title: &str, name: &str, (kind, ext): (&str, &str), data: Vec<u8>) {
        let full = |path: PathBuf| {
            let mut path = path.into_os_string();
            if !path.to_string_lossy().to_lowercase().ends_with(&format!(".{ext}")) {
                path.push(format!(".{ext}"));
            }
            PathBuf::from(path)
        };
        let Some(path) = crate::export_host::ask_save_full(title, name, &[(kind, &[ext])], full) else { return };
        if let Err(e) = std::fs::write(path, data) {
            self.show_info("Save failed", format!("Could not write file:\n{e}"));
        }
    }

    /// `_apply_finding_scope`: C1–C2 around the finding, Statistics limited
    /// to them, and the timeline zoomed there.
    fn apply_finding_scope(&mut self, f: &Value) {
        let events = self.analysis_events();
        let Some(d) = self.doc_mut() else { return };
        let Some(s) = an::best_finding_scope(f, &events, d.trace.time_min, d.trace.time_max) else { return };
        d.set_range_cursors(s.lo, s.hi.max(s.lo + 1));
        self.limit_to_cursors = true;
        crate::ai_panel::zoom_padded(self, s.lo as f64, s.hi as f64);
        if !s.mk.is_empty() {
            crate::ai_panel::highlight(self, &s.mk);
        }
        self.stats.scroll_to_section(s.section);
    }

    /// `_show_finding_evidence`: jumps there; scope and filters stay.
    fn show_finding_evidence(&mut self, f: &Value) {
        let events = self.analysis_events();
        let limited = self.analysis_range().is_some();
        let max = self.cfg.max_cursors.max(2);
        let decimals = self.cfg.time_decimals;
        let Some(d) = self.doc_mut() else { return };
        let Some(e) = an::finding_evidence(f, &events, d.trace.time_min, d.trace.time_max) else {
            return self.status("No locatable Timeline Evidence for this finding", 5000);
        };
        // A new cursor would change what Statistics measures.
        if !limited && d.cursors.len() < max && !d.cursors.iter().any(|t| (t - e.ns).abs() <= 1) {
            d.add_cursor(e.ns, max);
        }
        d.jump_to(e.ns as f64);
        let at = btf_core::timefmt::format_time(e.ns as f64, &d.trace.time_scale, decimals);
        let who = if e.mk.is_empty() { &e.task } else { &e.mk };
        if !who.is_empty() {
            crate::ai_panel::highlight(self, who);
        }
        let multi = if e.multi { " (one of several)" } else { "" };
        self.status(format!("Evidence{multi}: {} @ {at} — Scope/Filters unchanged", e.note), 6000);
        let title = Some(text_of(f, &["title"])).filter(|t| !t.is_empty()).unwrap_or("Finding");
        self.record_evidence(e.ns, who, title);
    }

    /// `_add_finding_to_investigation`
    fn add_finding_to_investigation(&mut self, f: &Value) {
        if !self.ensure_investigation() {
            return;
        }
        let before = self.notebook_history();
        let Some(d) = self.doc_mut() else { return };
        let mut refs = vec![json!({"kind": "finding", "rule_id": text_of(f, &["rule_id", "id"])})];
        if let Some((lo, hi)) = d.cursor_range() {
            refs.push(json!({"kind": "range", "range": {"start": lo, "end": hi}}));
        }
        let title = Some(text_of(f, &["title", "rule_id"])).filter(|t| !t.is_empty()).unwrap_or("Finding");
        let old = d.investigation.take().unwrap_or_default();
        let inv = nb::add_bookmark(&old, "observation", title, text_of(f, &["text", "impact"]), Some(&Value::Array(refs)), "", None);
        let history = nb::push_notebook_state(before.as_ref(), &inv, 100);
        d.investigation = Some(inv.clone());
        d.notebook_history = Some(history.clone());
        self.status("Added to investigation notebook", 3000);
        match self.nb.dlg.as_mut().filter(|d| d.open) {
            Some(dlg) => dlg.set_investigation(&inv, history),
            None => self.open_investigation_notebook(),
        }
    }
}
